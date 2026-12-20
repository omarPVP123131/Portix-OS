//! Diagnóstico de arranque: firma y servicios de arranque, protocolos por GUID y Block I/O.
//!
//! Separado de `efi_main` (`boot/efi/src/main.rs`) sin cambios en el código (T-262); sólo escribe
//! por el puerto serie.

use super::*;

/// Prueba los servicios de arranque y los protocolos y escribe el resultado por el puerto serie.
pub(super) unsafe fn probe_boot_services(bs: *mut c_void, image: EfiHandle) {
    unsafe {
        serial_puts(b"EFI:entry\n");

        // Read the signature at bs+0
        let sig = core::ptr::read_unaligned((bs as *const u8).add(0) as *const u64);
        serial_puts(b"SIG=");
        hex64(sig);

        // Test GetNextMonotonicCount at offset 240 (index 27)
        let fn_wd_off: usize = core::ptr::read_unaligned((bs as *const u8).add(240) as *const usize);
        type FnGetCount = unsafe extern "efiapi" fn(*mut u64) -> EfiStatus;
        let get_count: FnGetCount = core::mem::transmute_copy(&fn_wd_off);
        let mut count_val: u64 = 0;
        let count_st = get_count(&mut count_val);
        serial_puts(b"CNT=");
        serial_putc(if count_st == 0 { b'Y' } else { b'0' + (count_st % 10) as u8 });
        serial_putc(b'\n');

        // Test Stall at offset 248 (index 28)
        let fn_stall: usize = core::ptr::read_unaligned((bs as *const u8).add(248) as *const usize);
        type FnStall = unsafe extern "efiapi" fn(usize) -> EfiStatus;
        let stall_fn: FnStall = core::mem::transmute_copy(&fn_stall);
        let stall_st = stall_fn(1); // 1 microsecond
        serial_puts(b"STL=");
        serial_putc(if stall_st == 0 { b'Y' } else { b'0' + (stall_st % 10) as u8 });
        serial_putc(b'\n');

        // Enhanced debug: test all LocateProtocol + OpenProtocol combos with exact codes
        let fn_lp: usize = core::ptr::read_unaligned((bs as *const u8).add(320) as *const usize);
        type FnLocP = unsafe extern "efiapi" fn(*const Guid, *mut c_void, *mut *mut c_void) -> EfiStatus;
        let lp_fn: FnLocP = core::mem::transmute_copy(&fn_lp);

        // LocateProtocol with multiple GUIDs
        let test_guids: &[(&[u8], &Guid)] = &[
            (b"LIP", &LIP_GUID),
            (b"FS_", &FS_GUID),
            (b"GOP", &GOP_GUID),
            (b"ACPI", &ACPI2_GUID),
            (b"FIN", &FILE_INFO_GUID),
        ];
        for (name, guid) in test_guids {
            let mut out: *mut c_void = core::ptr::null_mut();
            let st = lp_fn(*guid as *const Guid, core::ptr::null_mut(), &mut out);
            serial_puts(name);
            serial_putc(b'=');
            let v = st as u32;
            serial_putc(b'0' + ((v / 10) % 10) as u8);
            serial_putc(b'0' + (v % 10) as u8);
            serial_putc(b' ');
            serial_putc(if st == 0 { b'Y' } else { b'N' });
            serial_putc(b'\n');
        }

        // OpenProtocol with LIP_GUID (should work), then FS_GUID on device handle
        let fn_op: usize = core::ptr::read_unaligned((bs as *const u8).add(280) as *const usize);
        type FnOpP = unsafe extern "efiapi" fn(EfiHandle, *const Guid, *mut *mut c_void, EfiHandle, EfiHandle, u32) -> EfiStatus;
        let op_fn: FnOpP = core::mem::transmute_copy(&fn_op);
        let mut lip_buf: *mut c_void = core::ptr::null_mut();
        let op_li = op_fn(image, &LIP_GUID as *const Guid, &mut lip_buf, image, core::ptr::null_mut(), OPEN_PROTOCOL_GET_PROTOCOL);
        serial_puts(b"OP_LI=");
        let v = op_li as u32;
        serial_putc(b'0' + ((v / 10) % 10) as u8);
        serial_putc(b'0' + (v % 10) as u8);
        serial_putc(b'\n');
        if op_li == EFI_SUCCESS && !lip_buf.is_null() {
            let dev_h = (*(lip_buf as *mut LoadedImage)).device_handle;
            let mut fs_buf: *mut c_void = core::ptr::null_mut();
            let op_fs = op_fn(dev_h, &FS_GUID as *const Guid, &mut fs_buf, image, core::ptr::null_mut(), OPEN_PROTOCOL_GET_PROTOCOL);
            serial_puts(b"OP_FS=");
            let v = op_fs as u32;
            serial_putc(b'0' + ((v / 10) % 10) as u8);
            serial_putc(b'0' + (v % 10) as u8);
            serial_putc(b'\n');
        }

        // Try HandleProtocol (deprecated boot service at offset 152)
        let fn_hp: usize = core::ptr::read_unaligned((bs as *const u8).add(152) as *const usize);
        type FnHndlP = unsafe extern "efiapi" fn(EfiHandle, *const Guid, *mut *mut c_void) -> EfiStatus;
        let hp_fn: FnHndlP = core::mem::transmute_copy(&fn_hp);
        let mut hp_buf: *mut c_void = core::ptr::null_mut();
        let hp_st = hp_fn(image, &LIP_GUID as *const Guid, &mut hp_buf);
        serial_puts(b"HP_LI=");
        let v = hp_st as u32;
        serial_putc(b'0' + ((v / 10) % 10) as u8);
        serial_putc(b'0' + (v % 10) as u8);
        serial_putc(b'\n');

        // Use LocateDevicePath to find partition handle from our image's device path
        // First get DevicePath from device handle via BlockIO to read raw kernel
        const BLKIO_GUID: Guid = Guid {
            data1: 0x964E5B21, data2: 0x6459, data3: 0x11D2,
            data4: [0x8E, 0x39, 0x00, 0xA0, 0xC9, 0x69, 0x72, 0x3B],
        };
        // Open BlockIO on the device handle to read raw sectors
        if op_li == EFI_SUCCESS && !lip_buf.is_null() {
            let dev_h = (*(lip_buf as *mut LoadedImage)).device_handle;
            let fn_op2v: usize = core::ptr::read_unaligned((bs as *const u8).add(280) as *const usize);
            type FnOp2 = unsafe extern "efiapi" fn(EfiHandle, *const Guid, *mut *mut c_void, EfiHandle, EfiHandle, u32) -> EfiStatus;
            let op2_fn: FnOp2 = core::mem::transmute_copy(&fn_op2v);
            let mut bio: *mut c_void = core::ptr::null_mut();
            let bio_st = op2_fn(dev_h, &BLKIO_GUID as *const Guid, &mut bio, image, core::ptr::null_mut(), OPEN_PROTOCOL_GET_PROTOCOL);
            serial_puts(b"BIO=");
            let v = bio_st as u32;
            serial_putc(b'0' + ((v / 10) % 10) as u8);
            serial_putc(b'0' + (v % 10) as u8);
            serial_putc(b'\n');
            // Block IO should work on the disk handle even without FS
        }

        // Print bs pointer
        serial_puts(b"BS=");
        hex64(bs as u64);
    }
}
