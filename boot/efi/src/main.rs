#![no_std]
#![no_main]
// Cero avisos (RFC-0024, regla 8; T-218): un aviso nuevo rompe el build, como en el núcleo.
// Lo comprueba scripts/verificar_reglas.py. Permite el aviso concreto, nunca todos.
#![deny(warnings)]

use core::ffi::c_void;

// ═══════════════════════════════════════════════════════════════════════════════
//  UEFI types
// ═══════════════════════════════════════════════════════════════════════════════

type EfiHandle = *mut c_void;
type EfiStatus  = usize;
#[allow(unused)]
type _EfiEvent   = *mut c_void;

// ── Serial debug (COM1, I/O port 0x3F8) ──────────────────────────────────
// Must use 'out' instruction, not memory write!
const COM1_DATA: u16 = 0x3F8;
#[allow(unused)]
const _COM1_LSR:  u16 = 0x3FD; // Line Status Register, bit 5 = THRE

#[inline(never)]
unsafe fn serial_putc(c: u8) {
    core::arch::asm!("out dx, al", in("dx") COM1_DATA, in("al") c, options(nostack, preserves_flags));
}

unsafe fn serial_puts(s: &[u8]) {
    for &b in s {
        if b == b'\n' { serial_putc(b'\r'); }
        serial_putc(b);
    }
}

#[inline(never)]
unsafe fn hex64(v: u64) {
    for i in (0..16).rev() {
        let nib = ((v >> (i*4)) & 0xF) as u8;
        serial_putc(if nib < 10 { b'0' + nib } else { b'A' + nib - 10 });
    }
    serial_putc(b'\n');
}

const EFI_SUCCESS:             EfiStatus = 0;
const _EFI_BUFFER_TOO_SMALL:    EfiStatus = 5;

const _OPEN_PROTOCOL_BY_HANDLE:      u32 = 1;
const OPEN_PROTOCOL_GET_PROTOCOL:   u32 = 2;

const ALLOCATE_ADDRESS:        u32 = 2;

const EFI_LOADER_DATA:         u32 = 2;

const KERNEL_PHYS:   u64 = 0x200000;
// [T-025 E3b, Hallazgo 5] Antes 0x600000 (el .bss del núcleo lo alcanzó). Mismo valor que stage2.asm.
const BOOTINFO_BASE: u64 = 0xE00000;
const BOOTINFO_SIZE: u32 = 0x1B00; // T-025: incluye las tablas de firmware (0x1A00..0x1A60)

// ── GUID ───────────────────────────────────────────────────────────────────────

#[repr(C)]
#[derive(Clone, Copy)]
struct Guid {
    data1: u32,
    data2: u16,
    data3: u16,
    data4: [u8; 8],
}

// GOP GUID: 9042A9DE-23DC-4A38-96FB-7ADED080516A (EFI_GRAPHICS_OUTPUT_PROTOCOL_GUID de la
// especificación UEFI). [T-278] Antes ponía A531EB5E-38B9-4BCD-ADEC-4AB08A8F9E16, que no es GOP:
// LocateHandleBuffer daba EFI_NOT_FOUND («GOP=14 N»), el cargador no pasaba framebuffer y el núcleo
// programaba Bochs VBE a 1024x768 (solo en QEMU y VirtualBox; en hardware real, sin pantalla).
const GOP_GUID: Guid = Guid {
    data1: 0x9042A9DE, data2: 0x23DC, data3: 0x4A38,
    data4: [0x96, 0xFB, 0x7A, 0xDE, 0xD0, 0x80, 0x51, 0x6A],
};

// FS GUID: 0964E5B2-6459-11D2-8E39-00A0C969723B
const FS_GUID: Guid = Guid {
    data1: 0x0964E5B2, data2: 0x6459, data3: 0x11D2,
    data4: [0x8E, 0x39, 0x00, 0xA0, 0xC9, 0x69, 0x72, 0x3B],
};

// FILE INFO GUID: 0x9576E92, 0x6D3F, 0x11D2, ...
const FILE_INFO_GUID: Guid = Guid {
    data1: 0x09576E92, data2: 0x6D3F, data3: 0x11D2,
    data4: [0x8E, 0x39, 0x00, 0xA0, 0xC9, 0x69, 0x72, 0x3B],
};

// ACPI 2.0 GUID: 8868E871-E4F1-11D3-BC22-0080C73C8881
const ACPI2_GUID: Guid = Guid {
    data1: 0x8868E871, data2: 0xE4F1, data3: 0x11D3,
    data4: [0xBC, 0x22, 0x00, 0x80, 0xC7, 0x3C, 0x88, 0x81],
};

// Loaded Image Protocol GUID: 5B1B31A1-9562-11D2-8E3F-00A0C969723B
const LIP_GUID: Guid = Guid {
    data1: 0x5B1B31A1, data2: 0x9562, data3: 0x11D2,
    data4: [0x8E, 0x3F, 0x00, 0xA0, 0xC9, 0x69, 0x72, 0x3B],
};

// ── Table header ───────────────────────────────────────────────────────────────

#[repr(C)]
struct EfiTableHeader {
    signature: u64,
    revision: u32,
    header_size: u32,
    crc32: u32,
    reserved: u32,
}

// ── Memory descriptor ──────────────────────────────────────────────────────────

#[repr(C)]
struct EfiMemoryDescriptor {
    mem_type: u32,
    physical_start: u64,
    virtual_start: u64,
    num_pages: u64,
    attribute: u64,
}

// ── System table ───────────────────────────────────────────────────────────────

#[repr(C)]
struct EfiConfigurationTable {
    vendor_guid: Guid,
    vendor_table: *mut c_void,
}

#[repr(C)]
pub struct EfiSystemTable {
    hdr: EfiTableHeader,
    firmware_vendor: *mut u16,
    firmware_revision: u32,
    console_in_handle: EfiHandle,
    console_in: *mut c_void,
    console_out_handle: EfiHandle,
    console_out: *mut c_void,
    standard_error_handle: EfiHandle,
    std_err: *mut c_void,
    runtime_services: *mut c_void,
    boot_services: *mut c_void,
    number_of_table_entries: usize,
    configuration_table: *mut EfiConfigurationTable,
}

// ── Boot services (partial — solo lo que usamos) ───────────────────────────────

type FnAllocPages = unsafe extern "efiapi" fn(u32, u32, usize, *mut u64) -> EfiStatus;
#[allow(unused)]
type _FnFreePages  = unsafe extern "efiapi" fn(u64, usize) -> EfiStatus;
type FnGetMemMap  = unsafe extern "efiapi" fn(*mut usize, *mut EfiMemoryDescriptor, *mut usize, *mut usize, *mut u32) -> EfiStatus;
type FnAllocPool  = unsafe extern "efiapi" fn(u32, usize, *mut *mut c_void) -> EfiStatus;
type FnFreePool   = unsafe extern "efiapi" fn(*mut c_void) -> EfiStatus;
type FnExitBS     = unsafe extern "efiapi" fn(EfiHandle, usize) -> EfiStatus;
type _FnLocProto   = unsafe extern "efiapi" fn(*const Guid, *mut c_void, *mut *mut c_void) -> EfiStatus;
type FnOpenProto  = unsafe extern "efiapi" fn(EfiHandle, *const Guid, *mut *mut c_void, EfiHandle, EfiHandle, u32) -> EfiStatus;
type FnLocateHandleBuffer = unsafe extern "efiapi" fn(u32, *const Guid, *mut c_void, *mut usize, *mut *mut EfiHandle) -> EfiStatus;

// ── Block I/O Protocol ───────────────────────────────────────────────────────────

#[repr(C)]
struct BlockIoMedia {
    media_id: u32,
    removable_media: u8,
    media_present: u8,
    logical_partition: u8,
    read_only: u8,
    write_caching: u8,
    _pad: [u8; 3],
    block_size: u32,
    io_align: u32,
    last_block: u64,
    lowest_aligned_lba: u64,
    logical_blocks_per_physical_block: u32,
    optimal_transfer_granularity: u32,
}

type FnBlkReset = unsafe extern "efiapi" fn(*mut c_void, u8) -> EfiStatus;
type FnBlkRead  = unsafe extern "efiapi" fn(*mut c_void, u32, u64, usize, *mut c_void) -> EfiStatus;
type FnBlkWrite = unsafe extern "efiapi" fn(*mut c_void, u32, u64, usize, *mut c_void) -> EfiStatus;
type FnBlkFlush = unsafe extern "efiapi" fn(*mut c_void) -> EfiStatus;

#[repr(C)]
struct BlockIo {
    revision: u64,
    media: *mut BlockIoMedia,
    reset: FnBlkReset,
    read_blocks: FnBlkRead,
    write_blocks: FnBlkWrite,
    flush_blocks: FnBlkFlush,
}

/// Read an arbitrary byte range from UEFI Block I/O, whose transfer units may
/// be larger than the FAT logical sector (for example, 2048-byte El Torito
/// blocks carrying a FAT volume with 512-byte sectors).
unsafe fn read_block_io_bytes(
    bio: *mut BlockIo,
    media_id: u32,
    block_size: usize,
    byte_offset: u64,
    byte_len: usize,
    output: *mut u8,
    allocate_pool: FnAllocPool,
    free_pool: FnFreePool,
) -> EfiStatus {
    if bio.is_null() || output.is_null() || block_size == 0 || byte_len == 0 {
        return 2; // EFI_INVALID_PARAMETER
    }
    let within = (byte_offset % block_size as u64) as usize;
    let Some(span) = within.checked_add(byte_len) else { return 2; };
    let Some(rounded) = span.checked_add(block_size - 1) else { return 2; };
    let blocks = rounded / block_size;
    let Some(read_len) = blocks.checked_mul(block_size) else { return 2; };
    let first_lba = byte_offset / block_size as u64;

    let mut scratch: *mut c_void = core::ptr::null_mut();
    let alloc_status = unsafe { allocate_pool(EFI_LOADER_DATA, read_len, &mut scratch) };
    if alloc_status != EFI_SUCCESS || scratch.is_null() {
        if !scratch.is_null() {
            let _ = unsafe { free_pool(scratch) };
        }
        return if alloc_status != EFI_SUCCESS { alloc_status } else { 2 };
    }

    let read_status = unsafe {
        ((*bio).read_blocks)(bio as *mut c_void, media_id, first_lba, read_len, scratch)
    };
    if read_status == EFI_SUCCESS {
        unsafe {
            core::ptr::copy_nonoverlapping(
                (scratch as *const u8).add(within),
                output,
                byte_len,
            );
        }
    }
    let free_status = unsafe { free_pool(scratch) };
    if read_status != EFI_SUCCESS { read_status } else { free_status }
}

// ── GPT structures ──────────────────────────────────────────────────────────────

#[repr(C, packed)]
#[allow(unused)]
struct _GptHeader {
    signature: [u8; 8],
    revision: u32,
    header_size: u32,
    crc32: u32,
    _reserved: u32,
    my_lba: u64,
    alternate_lba: u64,
    first_usable_lba: u64,
    last_usable_lba: u64,
    disk_guid: Guid,
    partition_entry_lba: u64,
    num_partition_entries: u32,
    sizeof_partition_entry: u32,
    partition_entries_crc32: u32,
}

#[repr(C, packed)]
#[allow(unused)]
struct _GptEntry {
    partition_type_guid: Guid,
    unique_partition_guid: Guid,
    starting_lba: u64,
    ending_lba: u64,
    attributes: u64,
    name: [u16; 36],
}

// ── FAT structures (FAT32 en portix.img; [T-239] FAT16 en la ESP de la ISO) ─────

#[repr(C, packed)]
struct FatBpb {
    jump_ins: [u8; 3],
    oem_name: [u8; 8],
    bytes_per_sector: u16,
    sectors_per_cluster: u8,
    reserved_sector_count: u16,
    num_fats: u8,
    root_entry_count: u16,
    total_sectors_16: u16,
    media_descriptor: u8,
    sectors_per_fat_16: u16,
    sectors_per_track: u16,
    num_heads: u16,
    hidden_sectors: u32,
    total_sectors_32: u32,
    // FAT32 specific
    sectors_per_fat_32: u32,
    ext_flags: u16,
    fs_version: u16,
    root_cluster: u32,
    fs_info_sector: u16,
    backup_boot_sector: u16,
    _reserved: [u8; 12],
    drive_number: u8,
    _reserved1: u8,
    boot_sig: u8,
    volume_id: u32,
    volume_label: [u8; 11],
    fs_type: [u8; 8],
}

// ── Loaded Image Protocol ──────────────────────────────────────────────────────

#[repr(C)]
struct LoadedImage {
    revision: u32,
    _pad: u32,
    parent_handle: EfiHandle,
    system_table: *mut c_void,
    device_handle: EfiHandle,
}

// ── Portix BootInfo constants ────────────────────────────────────────────────

const BI_MAGIC_LO: u32 = 0x424F4F54;
const BI_MAGIC_HI: u32 = 0x50525458;
const BI_HDR_SIZE: u32 = 0xE0;
const BI_TOTAL_SIZE: u32 = 0x1B00; // T-025: antes 0x1A00 == BI_FW_OFF y el nucleo descartaba la RSDP
const BI_MMAP_OFF: u32 = 0x100;
const BI_MMAP_ESIZE: u32 = 48;
const BI_MMAP_MAX: u32 = 128;
const BI_RANGES_OFF: u32 = 0x1900;
const BI_RANGE_ESIZE: u32 = 32;
const BI_FW_OFF: u32 = 0x1A00;
const BI_FW_ESIZE: u32 = 24;

const FLAG_FB_VALID: u64 = 1;
const FLAG_MEM_VALID: u64 = 2;
const FLAG_MODULES_PRESENT: u64 = 1 << 8;

// [ISO-RAIZ] Tabla de módulos del bootinfo (misma posición que stage2.asm).
const BI_MOD_OFF: u32 = 0x1A80;
const MODULE_ROOTFS: u32 = 1;
/// Dirección preferida del blob PXRDISK1 (\PORTIX\ROOTFS.PXR): tras el back
/// buffer del núcleo y dentro de su mapa físico directo de 1 GiB.
const RAMDISK_PHYS: u64 = 0x0600_0000;
const RAMDISK_MAX: usize = 0x3000_0000;
/// Lectura por tramos: no pedir al firmware un pool del tamaño del blob.
const READ_SPAN: usize = 4 * 1024 * 1024;

const MEM_USABLE_MAPPED: u32 = 1;
const MEM_USABLE: u32 = 2;
const MEM_RESERVED: u32 = 3;
const MEM_ACPI_RECLAIM: u32 = 4;
const MEM_ACPI_NVS: u32 = 5;
// Tipo 7 del contrato de BootInfo (kernel/src/bootinfo.rs). El cargador no emite rangos de este
// tipo: el framebuffer de GOP llega al núcleo por sus campos de BootInfo (0x50 en adelante), no
// por el mapa de memoria. Se conserva para que la tabla de tipos siga entera (T-218).
#[allow(dead_code)]
const MEM_FRAMEBUFFER: u32 = 7;
const MEM_KERNEL: u32 = 8;
const MEM_LOADER_DATA: u32 = 12;
const MEM_MMIO: u32 = 6;

const OWNER_FIRMWARE: u32 = 1;
const OWNER_LOADER: u32 = 2;
const OWNER_KERNEL: u32 = 3;

const RECLAIM_NEVER: u32 = 0;
const RECLAIM_AFTER_KERNEL_INIT: u32 = 1;

const CACHE_WB: u32 = 4;
const CACHE_UC: u32 = 1;

// ── Helpers ──────────────────────────────────────────────────────────────────

fn bs_field(bs: *mut c_void, off: usize) -> usize {
    unsafe { core::ptr::read_unaligned((bs as *const u8).add(off) as *const usize) }
}

unsafe fn bs_call<T>(bs: *mut c_void, off: usize) -> T {
    let addr = bs_field(bs, off);
    core::mem::transmute_copy::<usize, T>(&addr)
}

unsafe fn zero_mem(ptr: *mut u8, len: usize) {
    for i in 0..len { core::ptr::write_volatile(ptr.add(i), 0); }
}

// ── Main ──────────────────────────────────────────────────────────────────

// `efi_main` vive en `loader.rs` y el diagnóstico de arranque en `diagnostics.rs` (T-262).
mod diagnostics;
mod loader;

#[inline(always)]
fn round_up(val: u64, align: u64) -> u64 {
    (val + align - 1) & !(align - 1)
}

fn write_range(ptr: *mut u32, base: u64, size: u64, kind: u32, owner: u32, reclaim: u32, cache: u32) {
    unsafe {
        core::ptr::write_unaligned(ptr.add(0) as *mut u64, base);
        core::ptr::write_unaligned(ptr.add(2) as *mut u64, size);
        core::ptr::write_unaligned(ptr.add(4) as *mut u32, kind);
        core::ptr::write_unaligned(ptr.add(5) as *mut u32, owner);
        core::ptr::write_unaligned(ptr.add(6) as *mut u32, reclaim);
        core::ptr::write_unaligned(ptr.add(7) as *mut u32, cache);
    }
}

#[panic_handler]
fn panic(_info: &core::panic::PanicInfo) -> ! {
    loop { core::hint::spin_loop(); }
}
