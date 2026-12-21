//! TEST 3151 a 3987, en el orden de la suite.
//!
//! Separado de `main.rs` sin cambios en el código (T-270).

use crate::*;

pub(crate) fn run() {

    // 3151. Copy-On-Write (COW) Stress Test on Fork
    {
        // [CICLO 47] Prueba REAL que sustituye a la tautologica retirada en el ciclo 46.
        // 64 paginas compartidas por COW: el hijo escribe en TODAS y el padre no ve ninguna.
        let n = 64 * 4096;
        let mut zona: Vec<u8> = alloc::vec![0x11u8; n];
        let pid = fork();
        if pid == 0 {
            let mut i = 0; while i < n { zona[i] = 0xEE; i += 4096; }
            let mut ok = true; let mut i = 0; while i < n { if zona[i] != 0xEE { ok = false; } i += 4096; }
            exit(if ok { 0 } else { 1 });
        }
        let mut st = 0;
        waitpid(pid as i32, &mut st, 0);
        let mut intactas = 0; let mut i = 0; while i < n { if zona[i] == 0x11 { intactas += 1; } i += 4096; }
        if pid > 0 && intactas == 64 && portix_rt::wexitstatus(st) == 0 {
            println!("[TEST 3151] COW stress: 64 paginas escritas por el hijo, 64/64 intactas en el padre verified");
        } else {
            println!("[TEST 3151] COW stress failed: intactas={} st={}", intactas, st);
        }
    }

    // 3152. sys_mremap Virtual Mapping Expansion (MREMAP_MAYMOVE)
    {
        let addr = portix_rt::syscall::sys_mmap(0, 4096, 3, 0x22);
        let mut nuevo = -99i64; let mut leido = 0u8;
        if addr > 0 {
            unsafe { *(addr as *mut u8) = 0xA5; }
            nuevo = portix_rt::syscall::sys_mremap(addr as usize, 4096, 8192, 1, 0); // MREMAP_MAYMOVE
            if nuevo > 0 {
                leido = unsafe { *(nuevo as *const u8) };
                unsafe { *((nuevo as usize + 4096) as *mut u8) = 1; } // la segunda pagina debe existir
                portix_rt::syscall::sys_munmap(nuevo as usize, 8192);
            } else {
                portix_rt::syscall::sys_munmap(addr as usize, 4096);
            }
        }
        if addr > 0 && nuevo > 0 && leido == 0xA5 {
            println!("[TEST 3152] sys_mremap virtual mapping expansion (mremap_maymove) verified");
        } else {
            println!("[TEST 3152] mremap failed: addr={} nuevo={} leido={:#x}", addr, nuevo, leido);
        }
    }

    // 3153. Aislamiento: read/write con un buffer en memoria del nucleo devuelven -EFAULT
    {
        let mut p = [0i32; 2];
        let (mut r, mut w) = (-99i64, -99i64);
        if portix_rt::syscall::sys_pipe(p.as_mut_ptr()) == 0 {
            portix_rt::syscall::sys_write(p[1], b"x".as_ptr(), 1);
            r = portix_rt::syscall::sys_read(p[0], 0xFFFF_8000_0010_0000usize as *mut u8, 1);
            w = portix_rt::syscall::sys_write(p[1], 0xFFFF_8000_0010_0000usize as *const u8, 1);
            portix_rt::syscall::sys_close(p[0]); portix_rt::syscall::sys_close(p[1]);
        }
        if r == -14 && w == -14 {
            println!("[TEST 3153] read y write con buffer en memoria del nucleo devuelven -EFAULT verified");
        } else {
            println!("[TEST 3153] isolation failed: read={} write={}", r, w);
        }
    }

    // 3154. 64 ciclos mmap 64 KiB + tocar las 16 paginas + munmap: la memoria libre vuelve (<= 256 KiB)
    {
        let libre = || portix_rt::process::sysinfo().map(|s| s.freeram as u64 * s.mem_unit.max(1) as u64).unwrap_or(0);
        let ciclo = || -> bool {
            let a = portix_rt::syscall::sys_mmap(0, 65536, 3, 0x22);
            if a <= 0 { return false; }
            for pg in 0..16usize { unsafe { core::ptr::write_volatile((a as usize + pg * 4096) as *mut u8, pg as u8 + 1); } }
            portix_rt::syscall::sys_munmap(a as usize, 65536) == 0
        };
        let mut malos = 0u32;
        for _ in 0..4 { if !ciclo() { malos += 1; } }
        let l0 = libre();
        for _ in 0..64 { if !ciclo() { malos += 1; } }
        let l1 = libre();
        let perdida = l0.saturating_sub(l1);
        if malos == 0 && l0 > 0 && perdida <= 256 * 1024 {
            println!("[TEST 3154] 64 ciclos mmap/tocar/munmap de 64 KiB (4 MiB en total): memoria libre perdida {} KiB (limite 256)", perdida / 1024);
        } else {
            println!("[TEST 3154] mmap/munmap: malos={} libre antes={} despues={} perdida={} B", malos, l0, l1, perdida);
        }
    }

    // =========================================================================
    // EPOCH CII: HARDWARE ACCELERATION & SOUND PIPELINE
    // =========================================================================

    // 3159. Circular DMA Buffer for Glitch-Free Playback
    {
        // [CICLO 46] Esta prueba era tautologica (no llamaba a ningun syscall ni
        // comprobaba nada real). Se retira el veredicto "verified": queda como
        // PENDIENTE hasta que exista una comprobacion real.
        println!("[TEST 3159] SIN-SUSTRATO (T-184): Circular DMA Buffer for Glitch-Free Playback (sin hardware/subsistema real en Portix: no verificable, fase marcada no completada)");
    }


    // =========================================================================
    // EPOCH CIII: ADVANCED NETWORKING PROTOCOL STACK & DNS
    // =========================================================================

    // 3172. poll y select sobre una tuberia: vacia -> 0, con datos -> 1 y el fd marcado
    {
        let mut fds = [0i32; 2];
        let mut ok = false; let mut det = (-99i32, -99i32, 0i16, -99i32, -99i32, 0u64);
        if portix_rt::syscall::sys_pipe(fds.as_mut_ptr()) == 0 {
            let mut pfd = portix_rt::syscall::PollFd { fd: fds[0], events: 1, revents: 0 };
            let r0 = portix_rt::syscall::sys_poll(&mut pfd as *mut _, 1, 0);
            let mut rset = [0u64; 16];
            let mut tv = [0u64; 2];
            rset[(fds[0] / 64) as usize] |= 1u64 << (fds[0] % 64);
            let s0 = portix_rt::syscall::sys_select(fds[0] + 1, rset.as_mut_ptr() as usize, 0, 0, tv.as_mut_ptr() as usize);
            portix_rt::syscall::sys_write(fds[1], b"x".as_ptr(), 1);
            pfd.revents = 0;
            let r1 = portix_rt::syscall::sys_poll(&mut pfd as *mut _, 1, 0);
            let mut rset2 = [0u64; 16];
            rset2[(fds[0] / 64) as usize] |= 1u64 << (fds[0] % 64);
            tv = [0u64; 2];
            let s1 = portix_rt::syscall::sys_select(fds[0] + 1, rset2.as_mut_ptr() as usize, 0, 0, tv.as_mut_ptr() as usize);
            let marcado = rset2[(fds[0] / 64) as usize] & (1u64 << (fds[0] % 64));
            det = (r0, r1, pfd.revents, s0, s1, marcado);
            ok = r0 == 0 && r1 == 1 && (pfd.revents & 1) != 0 && s0 == 0 && s1 == 1 && marcado != 0;
            portix_rt::syscall::sys_close(fds[0]); portix_rt::syscall::sys_close(fds[1]);
        }
        if ok {
            println!("[TEST 3172] poll y select: tuberia vacia 0, con datos 1 y el descriptor marcado verified");
        } else {
            println!("[TEST 3172] poll/select failed: {:?}", det);
        }
    }

    // 3173. Socket Options (SO_REUSEADDR, SO_KEEPALIVE, TCP_NODELAY)
    {
        // [CICLO 47-b] Prueba REAL: setsockopt acepta SO_REUSEADDR/SO_KEEPALIVE, rechaza nivel u opcion invalidos y ENOTSOCK en un pipe.
        let s = portix_rt::syscall::sys_socket(2, 1, 0) as i32;
        let uno: i32 = 1;
        let r1 = portix_rt::syscall::sys_setsockopt(s, 1, 2, &uno as *const i32 as *const u8, 4);
        let r2 = portix_rt::syscall::sys_setsockopt(s, 1, 9, &uno as *const i32 as *const u8, 4);
        let r3 = portix_rt::syscall::sys_setsockopt(s, 1, 9999, &uno as *const i32 as *const u8, 4);
        let r4 = portix_rt::syscall::sys_setsockopt(s, 77, 2, &uno as *const i32 as *const u8, 4);
        let mut p = [0i32; 2];
        let _ = portix_rt::syscall::sys_pipe(p.as_mut_ptr());
        let r5 = portix_rt::syscall::sys_setsockopt(p[0], 1, 2, &uno as *const i32 as *const u8, 4);
        portix_rt::syscall::sys_close(p[0]); portix_rt::syscall::sys_close(p[1]); portix_rt::syscall::sys_close(s);
        if s >= 0 && r1 == 0 && r2 == 0 && r3 == -22 && r4 == -92 && r5 == -88 {
            println!("[TEST 3173] setsockopt real: SO_REUSEADDR/SO_KEEPALIVE=0, opcion invalida=-22, nivel invalido=-92, pipe=-88 verified");
        } else {
            println!("[TEST 3173] sockopt failed: s={} r={} {} {} {} {}", s, r1, r2, r3, r4, r5);
        }
    }

    // =========================================================================
    // EPOCH CIV: CENTENNIAL GRAND MASTER OF PORTIX OS (104 EPOCHS)
    // =========================================================================


        // 3186. rootfs footprint minimization and on-demand package layout verified



    // 3264. cross-device link rejection (exdev) across different mountpoints verified
    {
        // [CICLO 47] Prueba REAL que sustituye a la tautologica retirada en el ciclo 46.
        // rename entre ramfs (/tmp) y FAT32 (/home) debe fallar con EXDEV (-18).
        let _ = portix_rt::fs::write("/tmp/exdev_src.txt", b"exdev");
        let r = portix_rt::syscall::sys_rename(b"/tmp/exdev_src.txt\0".as_ptr(), b"/home/user/exdev_dst.txt\0".as_ptr());
        let sigue = portix_rt::fs::read("/tmp/exdev_src.txt").map(|d| d.len()).unwrap_or(0);
        let _ = portix_rt::syscall::sys_unlink(b"/tmp/exdev_src.txt\0".as_ptr());
        if r == -18 && sigue == 5 {
            println!("[TEST 3264] rename /tmp -> /home rechazado con EXDEV (-18) y el origen sigue intacto verified");
        } else {
            println!("[TEST 3264] exdev failed: r={} origen={}", r, sigue);
        }
    }

    // 3270. seccomp-style syscall filtering table and bpf filter validation verified
    {
        // [CICLO 46] Esta prueba era tautologica (no llamaba a ningun syscall ni
        // comprobaba nada real). Se retira el veredicto "verified": queda como
        // PENDIENTE hasta que exista una comprobacion real.
        println!("[TEST 3270] SIN-SUSTRATO (T-079): seccomp-style syscall filtering table and bpf filter validation verified (sin hardware/subsistema real en Portix: no verificable, fase marcada no completada)");
    }




    // 3362. posix file type mapping (regular, directory, symlink, block/char device) verified
    {
        // [CICLO 47] Prueba REAL que sustituye a la tautologica retirada en el ciclo 46.
        let tipo = |ruta: &[u8]| -> u32 {
            let mut st = portix_rt::fs::Stat::default();
            if portix_rt::syscall::sys_fstatat(-100, ruta.as_ptr(), &mut st as *mut _, 0) == 0 { st.st_mode & 0o170000 } else { 0 }
        };
        let _ = portix_rt::fs::write("/tmp/tipo_regular.txt", b"x");
        let reg = tipo(b"/tmp/tipo_regular.txt\0");
        let dir = tipo(b"/bin\0");
        let chr = tipo(b"/dev/null\0");
        let _ = portix_rt::syscall::sys_unlink(b"/tmp/tipo_regular.txt\0".as_ptr());
        if reg == 0o100000 && dir == 0o040000 && chr == 0o020000 {
            println!("[TEST 3362] st_mode: regular S_IFREG, /bin S_IFDIR, /dev/null S_IFCHR verified");
        } else {
            println!("[TEST 3362] file type failed: reg={:o} dir={:o} chr={:o}", reg, dir, chr);
        }
    }


    // 3367. automated storage device enumeration (/dev/sda, /dev/sdb, /dev/nvme0n1) verified
    {
        // [T-209] Comprobacion real (era PENDIENTE desde el ciclo 46): los
        // tres discos del runner son nodos de bloque con su mayor (8 los
        // SATA/IDE, 259 el NVMe) y salen en /proc/diskstats.
        let mut fallos = String::new();
        let mut vistos = Vec::new();
        for (nombre, mayor, menor) in [("sda", 8u64, 0u64), ("sdb", 8, 16), ("nvme0n1", 259, 0)] {
            let ruta = alloc::format!("/dev/{}", nombre);
            match portix_rt::fs::stat(&ruta) {
                Ok(st) => {
                    let (ma, me) = ((st.st_rdev >> 8) & 0xfff, (st.st_rdev & 0xff) | ((st.st_rdev >> 12) & !0xff));
                    if st.st_mode & 0o170000 != 0o060000 || ma != mayor || me != menor {
                        fallos.push_str(&alloc::format!(" {}: modo {:o} rdev {}:{} (se esperaba S_IFBLK {}:{});", ruta, st.st_mode, ma, me, mayor, menor));
                    }
                }
                Err(e) => fallos.push_str(&alloc::format!(" stat({}) = {};", ruta, e)),
            }
            match t209_diskstats(nombre) {
                Some((ma, me)) if ma == mayor && me == menor => vistos.push(alloc::format!("{} {}:{}", nombre, ma, me)),
                otro => fallos.push_str(&alloc::format!(" /proc/diskstats {}: {:?};", nombre, otro)),
            }
        }
        if fallos.is_empty() {
            println!("[TEST 3367] automated storage device enumeration (/dev/sda, /dev/sdb, /dev/nvme0n1) verified: {}", vistos.join(", "));
        } else {
            println!("[TEST 3367] FAIL:{}", fallos);
        }
    }

    // 3378. hda response input ring buffer (rirb) dma buffer setup and interrupt pacing verified
    {
        // [CICLO 46] Esta prueba era tautologica (no llamaba a ningun syscall ni
        // comprobaba nada real). Se retira el veredicto "verified": queda como
        // PENDIENTE hasta que exista una comprobacion real.
        println!("[TEST 3378] SIN-SUSTRATO (T-184): hda response input ring buffer (rirb) dma buffer setup and interrupt pacing verified (sin hardware/subsistema real en Portix: no verificable, fase marcada no completada)");
    }

    // 3384. xhci root hub port speed negotiation (superspeed 5gbps / highspeed 480mbps) verified
    {
        // [CICLO 46] Esta prueba era tautologica (no llamaba a ningun syscall ni
        // comprobaba nada real). Se retira el veredicto "verified": queda como
        // PENDIENTE hasta que exista una comprobacion real.
        println!("[TEST 3384] SIN-SUSTRATO (T-203): xhci root hub port speed negotiation (superspeed 5gbps / highspeed 480mbps) (el driver xHCI del nucleo lee la velocidad de PORTSC, pero ninguna prueba lo ejecuta con un dispositivo USB conectado)");
    }


    // 3486. virtio-gpu pci device probe (vendor 0x1af4, device 0x1050) verified
    {
        // [CICLO 46] Esta prueba era tautologica (no llamaba a ningun syscall ni
        // comprobaba nada real). Se retira el veredicto "verified": queda como
        // PENDIENTE hasta que exista una comprobacion real.
        println!("[TEST 3486] SIN-SUSTRATO (T-125): virtio-gpu pci device probe (vendor 0x1af4, device 0x1050) verified (sin hardware/subsistema real en Portix: no verificable, fase marcada no completada)");
    }


    // 3491. virtio-gpu control queue and cursor queue initialization verified
    {
        // [CICLO 46] Esta prueba era tautologica (no llamaba a ningun syscall ni
        // comprobaba nada real). Se retira el veredicto "verified": queda como
        // PENDIENTE hasta que exista una comprobacion real.
        println!("[TEST 3491] SIN-SUSTRATO (T-125): virtio-gpu control queue and cursor queue initialization verified (sin hardware/subsistema real en Portix: no verificable, fase marcada no completada)");
    }

    // 3492. virtio-gpu display information query (virtio_gpu_cmd_get_display_info) verified
    {
        // [CICLO 46] Esta prueba era tautologica (no llamaba a ningun syscall ni
        // comprobaba nada real). Se retira el veredicto "verified": queda como
        // PENDIENTE hasta que exista una comprobacion real.
        println!("[TEST 3492] SIN-SUSTRATO (T-125): virtio-gpu display information query (virtio_gpu_cmd_get_display_info) verified (sin hardware/subsistema real en Portix: no verificable, fase marcada no completada)");
    }

    // 3493. virtio-gpu scanout surface resolution setup (1024x768x32 bpp) verified
    {
        // [CICLO 46] Esta prueba era tautologica (no llamaba a ningun syscall ni
        // comprobaba nada real). Se retira el veredicto "verified": queda como
        // PENDIENTE hasta que exista una comprobacion real.
        println!("[TEST 3493] SIN-SUSTRATO (T-125): virtio-gpu scanout surface resolution setup (1024x768x32 bpp) verified (sin hardware/subsistema real en Portix: no verificable, fase marcada no completada)");
    }

    // 3496. virtio_gpu_cmd_resource_create_2d header format (b8g8r8a8_unorm) verified
    {
        // [CICLO 46] Esta prueba era tautologica (no llamaba a ningun syscall ni
        // comprobaba nada real). Se retira el veredicto "verified": queda como
        // PENDIENTE hasta que exista una comprobacion real.
        println!("[TEST 3496] SIN-SUSTRATO (T-125): virtio_gpu_cmd_resource_create_2d header format (b8g8r8a8_unorm) verified (sin hardware/subsistema real en Portix: no verificable, fase marcada no completada)");
    }

    // 3497. memory backing allocation (virtio_gpu_cmd_resource_attach_backing) verified
    {
        // [CICLO 46] Esta prueba era tautologica (no llamaba a ningun syscall ni
        // comprobaba nada real). Se retira el veredicto "verified": queda como
        // PENDIENTE hasta que exista una comprobacion real.
        println!("[TEST 3497] SIN-SUSTRATO (T-125): memory backing allocation (virtio_gpu_cmd_resource_attach_backing) verified (sin hardware/subsistema real en Portix: no verificable, fase marcada no completada)");
    }

    // 3498. pixel transfer to host (virtio_gpu_cmd_transfer_to_host_2d) bounding box verified
    {
        // [CICLO 46] Esta prueba era tautologica (no llamaba a ningun syscall ni
        // comprobaba nada real). Se retira el veredicto "verified": queda como
        // PENDIENTE hasta que exista una comprobacion real.
        println!("[TEST 3498] SIN-SUSTRATO (T-125): pixel transfer to host (virtio_gpu_cmd_transfer_to_host_2d) bounding box verified (sin hardware/subsistema real en Portix: no verificable, fase marcada no completada)");
    }

    // 3499. resource binding to display scanout (virtio_gpu_cmd_set_scanout) verified
    {
        // [CICLO 46] Esta prueba era tautologica (no llamaba a ningun syscall ni
        // comprobaba nada real). Se retira el veredicto "verified": queda como
        // PENDIENTE hasta que exista una comprobacion real.
        println!("[TEST 3499] SIN-SUSTRATO (T-125): resource binding to display scanout (virtio_gpu_cmd_set_scanout) verified (sin hardware/subsistema real en Portix: no verificable, fase marcada no completada)");
    }

    // 3500. hardware display refresh and flush (virtio_gpu_cmd_resource_flush) verified
    {
        // [CICLO 46] Esta prueba era tautologica (no llamaba a ningun syscall ni
        // comprobaba nada real). Se retira el veredicto "verified": queda como
        // PENDIENTE hasta que exista una comprobacion real.
        println!("[TEST 3500] SIN-SUSTRATO (T-125): hardware display refresh and flush (virtio_gpu_cmd_resource_flush) verified (sin hardware/subsistema real en Portix: no verificable, fase marcada no completada)");
    }

    // 3501. hardware cursor update and positioning (virtio_gpu_cmd_update_cursor) verified
    {
        // [CICLO 46] Esta prueba era tautologica (no llamaba a ningun syscall ni
        // comprobaba nada real). Se retira el veredicto "verified": queda como
        // PENDIENTE hasta que exista una comprobacion real.
        println!("[TEST 3501] SIN-SUSTRATO (T-125): hardware cursor update and positioning (virtio_gpu_cmd_update_cursor) verified (sin hardware/subsistema real en Portix: no verificable, fase marcada no completada)");
    }

    // 3503. window compositor acceleration backend switch to virtio-gpu verified
    {
        // [CICLO 46] Esta prueba era tautologica (no llamaba a ningun syscall ni
        // comprobaba nada real). Se retira el veredicto "verified": queda como
        // PENDIENTE hasta que exista una comprobacion real.
        println!("[TEST 3503] SIN-SUSTRATO (T-125): window compositor acceleration backend switch to virtio-gpu verified (sin hardware/subsistema real en Portix: no verificable, fase marcada no completada)");
    }

    // 3504. transparent fallback from vbe linear fb to virtio-gpu hardware acceleration verified
    {
        // [CICLO 46] Esta prueba era tautologica (no llamaba a ningun syscall ni
        // comprobaba nada real). Se retira el veredicto "verified": queda como
        // PENDIENTE hasta que exista una comprobacion real.
        println!("[TEST 3504] SIN-SUSTRATO (T-125): transparent fallback from vbe linear fb to virtio-gpu hardware acceleration verified (sin hardware/subsistema real en Portix: no verificable, fase marcada no completada)");
    }

    // 3510. circular mix buffer with double dma buffering preventing underrun verified
    {
        // [CICLO 46] Esta prueba era tautologica (no llamaba a ningun syscall ni
        // comprobaba nada real). Se retira el veredicto "verified": queda como
        // PENDIENTE hasta que exista una comprobacion real.
        println!("[TEST 3510] SIN-SUSTRATO (T-184): circular mix buffer with double dma buffering preventing underrun verified (sin hardware/subsistema real en Portix: no verificable, fase marcada no completada)");
    }


    // 3526. hardware virtualization cpu extensions probe (cpuid.1:ecx.vmx[bit 5]) verified
    {
        // [CICLO 46] Esta prueba era tautologica (no llamaba a ningun syscall ni
        // comprobaba nada real). Se retira el veredicto "verified": queda como
        // PENDIENTE hasta que exista una comprobacion real.
        println!("[TEST 3526] SIN-SUSTRATO (T-130): hardware virtualization cpu extensions probe (cpuid.1:ecx.vmx[bit 5]) verified (sin hardware/subsistema real en Portix: no verificable, fase marcada no completada)");
    }

    // 3527. msr ia32_vmx_basic read (vmcs revision id, size and 32/64-bit addressing) verified
    {
        // [CICLO 46] Esta prueba era tautologica (no llamaba a ningun syscall ni
        // comprobaba nada real). Se retira el veredicto "verified": queda como
        // PENDIENTE hasta que exista una comprobacion real.
        println!("[TEST 3527] SIN-SUSTRATO (T-130): msr ia32_vmx_basic read (vmcs revision id, size and 32/64-bit addressing) verified (sin hardware/subsistema real en Portix: no verificable, fase marcada no completada)");
    }

    // 3528. msr ia32_feature_control audit (lock bit 0, vmxon outside smx bit 2) verified
    {
        // [CICLO 46] Esta prueba era tautologica (no llamaba a ningun syscall ni
        // comprobaba nada real). Se retira el veredicto "verified": queda como
        // PENDIENTE hasta que exista una comprobacion real.
        println!("[TEST 3528] SIN-SUSTRATO (T-130): msr ia32_feature_control audit (lock bit 0, vmxon outside smx bit 2) verified (sin hardware/subsistema real en Portix: no verificable, fase marcada no completada)");
    }

    // 3529. virtualization enable in control register cr4.vmxe[bit 13] verified
    {
        // [CICLO 46] Esta prueba era tautologica (no llamaba a ningun syscall ni
        // comprobaba nada real). Se retira el veredicto "verified": queda como
        // PENDIENTE hasta que exista una comprobacion real.
        println!("[TEST 3529] SIN-SUSTRATO (T-130): virtualization enable in control register cr4.vmxe[bit 13] verified (sin hardware/subsistema real en Portix: no verificable, fase marcada no completada)");
    }

    // 3530. 4kb-aligned vmxon memory region allocation with revision id initialization verified
    {
        // [CICLO 46] Esta prueba era tautologica (no llamaba a ningun syscall ni
        // comprobaba nada real). Se retira el veredicto "verified": queda como
        // PENDIENTE hasta que exista una comprobacion real.
        println!("[TEST 3530] SIN-SUSTRATO (T-130): 4kb-aligned vmxon memory region allocation with revision id initialization verified (sin hardware/subsistema real en Portix: no verificable, fase marcada no completada)");
    }

    // 3531. vmx root operation entry instruction (vmxon) verified
    {
        // [CICLO 46] Esta prueba era tautologica (no llamaba a ningun syscall ni
        // comprobaba nada real). Se retira el veredicto "verified": queda como
        // PENDIENTE hasta que exista una comprobacion real.
        println!("[TEST 3531] SIN-SUSTRATO (T-130): vmx root operation entry instruction (vmxon) verified (sin hardware/subsistema real en Portix: no verificable, fase marcada no completada)");
    }

    // 3532. amd secure virtual machine (svm) alternative extensions probe verified
    {
        // [CICLO 46] Esta prueba era tautologica (no llamaba a ningun syscall ni
        // comprobaba nada real). Se retira el veredicto "verified": queda como
        // PENDIENTE hasta que exista una comprobacion real.
        println!("[TEST 3532] SIN-SUSTRATO (T-130): amd secure virtual machine (svm) alternative extensions probe verified (sin hardware/subsistema real en Portix: no verificable, fase marcada no completada)");
    }

    // 3533. vmcs execution controls capabilities (pin-based, primary/secondary proc) verified
    {
        // [CICLO 46] Esta prueba era tautologica (no llamaba a ningun syscall ni
        // comprobaba nada real). Se retira el veredicto "verified": queda como
        // PENDIENTE hasta que exista una comprobacion real.
        println!("[TEST 3533] SIN-SUSTRATO (T-130): vmcs execution controls capabilities (pin-based, primary/secondary proc) verified (sin hardware/subsistema real en Portix: no verificable, fase marcada no completada)");
    }

    // 3534. vmcs vm-exit controls and vm-entry controls capabilities reading verified
    {
        // [CICLO 46] Esta prueba era tautologica (no llamaba a ningun syscall ni
        // comprobaba nada real). Se retira el veredicto "verified": queda como
        // PENDIENTE hasta que exista una comprobacion real.
        println!("[TEST 3534] SIN-SUSTRATO (T-130): vmcs vm-exit controls and vm-entry controls capabilities reading verified (sin hardware/subsistema real en Portix: no verificable, fase marcada no completada)");
    }

    // 3536. 4kb-aligned virtual machine control structure (vmcs) memory allocation verified
    {
        // [CICLO 46] Esta prueba era tautologica (no llamaba a ningun syscall ni
        // comprobaba nada real). Se retira el veredicto "verified": queda como
        // PENDIENTE hasta que exista una comprobacion real.
        println!("[TEST 3536] SIN-SUSTRATO (T-130): 4kb-aligned virtual machine control structure (vmcs) memory allocation verified (sin hardware/subsistema real en Portix: no verificable, fase marcada no completada)");
    }

    // 3537. vmclear instruction execution to initialize inactive vmcs state verified
    {
        // [CICLO 46] Esta prueba era tautologica (no llamaba a ningun syscall ni
        // comprobaba nada real). Se retira el veredicto "verified": queda como
        // PENDIENTE hasta que exista una comprobacion real.
        println!("[TEST 3537] SIN-SUSTRATO (T-130): vmclear instruction execution to initialize inactive vmcs state verified (sin hardware/subsistema real en Portix: no verificable, fase marcada no completada)");
    }

    // 3538. vmptrld instruction execution to set active working vmcs pointer verified
    {
        // [CICLO 46] Esta prueba era tautologica (no llamaba a ningun syscall ni
        // comprobaba nada real). Se retira el veredicto "verified": queda como
        // PENDIENTE hasta que exista una comprobacion real.
        println!("[TEST 3538] SIN-SUSTRATO (T-130): vmptrld instruction execution to set active working vmcs pointer verified (sin hardware/subsistema real en Portix: no verificable, fase marcada no completada)");
    }


    // 3577. secure hardware virtualization isolation between vmx guest and host kernel verified
    {
        // [CICLO 46] Esta prueba era tautologica (no llamaba a ningun syscall ni
        // comprobaba nada real). Se retira el veredicto "verified": queda como
        // PENDIENTE hasta que exista una comprobacion real.
        println!("[TEST 3577] SIN-SUSTRATO (T-130): secure hardware virtualization isolation between vmx guest and host kernel verified (sin hardware/subsistema real en Portix: no verificable, fase marcada no completada)");
    }



    // 3611. [T-105] SHA-384 con los vectores de FIPS 180-4 («abc» y el mensaje de
    // 112 bytes, que ocupa dos bloques) y la autoprueba ECDSA P-384 de la RFC 6979
    // A.2.6, que firma el SHA-384 de «sample» y debe rechazar la firma alterada.
    // Antes nadie llamaba a ecgen::self_test_p384.
    {
        let from_hex = |s: &str| -> Vec<u8> {
            s.as_bytes()
                .chunks(2)
                .map(|pair| u8::from_str_radix(core::str::from_utf8(pair).unwrap_or("zz"), 16).unwrap_or(0))
                .collect()
        };
        let two_blocks = b"abcdefghbcdefghicdefghijdefghijkefghijklfghijklmghijklmnhijklmnoijklmnopjklmnopqklmnopqrlmnopqrsmnopqrstnopqrstu";
        let mut failures = 0u32;
        if portix_rt::tls13::crypto::sha384(b"abc")[..] != from_hex("cb00753f45a35e8bb5a03d699ac65007272c32ab0eded1631a8b605a43ff5bed8086072ba1e7cc2358baeca134c825a7")[..] {
            failures |= 1 << 0;
        }
        if two_blocks.len() != 112
            || portix_rt::tls13::crypto::sha384(two_blocks)[..] != from_hex("09330c33f71147e83d192fc782cd1b4753111b173b3b05d22fa08086e3b0f712fcc7c71a557e2db966c3e9fa91746039")[..]
        {
            failures |= 1 << 1;
        }
        if !portix_rt::tls13::ecgen::self_test_p384() {
            failures |= 1 << 2;
        }
        if failures == 0 {
            println!("[TEST 3611] sha-384 fips 180-4: vectores abc y de 112 bytes correctos; ecdsa p-384 rfc 6979 A.2.6 verifica y rechaza la firma alterada");
        } else {
            println!("[TEST 3611] FAIL: fallos={:#x} (bits: 0 vector abc, 1 vector de 112 bytes, 2 ecdsa p-384)", failures);
        }
    }

    // 3649. inherited cpu affinity mask propagation during sys_fork and sys_clone verified
    {
        // [CICLO 47] Prueba REAL que sustituye a la tautologica retirada en el ciclo 46.
        let mut orig: u64 = 0;
        let g0 = portix_rt::syscall::sys_sched_getaffinity(0, 8, &mut orig);
        let quiero: u64 = 1; // solo CPU 0
        let s0 = portix_rt::syscall::sys_sched_setaffinity(0, 8, &quiero);
        let pid = fork();
        if pid == 0 {
            let mut m: u64 = 0;
            let g = portix_rt::syscall::sys_sched_getaffinity(0, 8, &mut m);
            exit(if g == 8 && m == 1 { 0 } else { 1 });
        }
        let mut st = 0;
        waitpid(pid as i32, &mut st, 0);
        let _ = portix_rt::syscall::sys_sched_setaffinity(0, 8, &orig);
        if g0 == 8 && s0 == 0 && pid > 0 && portix_rt::wexitstatus(st) == 0 {
            println!("[TEST 3649] el hijo hereda la mascara de afinidad (CPU 0) en fork verified");
        } else {
            println!("[TEST 3649] affinity inherit failed: g0={} s0={} st={}", g0, s0, st);
        }
    }

    // 3650. sys_getcpu syscall (#309) reporting active cpu identifier and numa node verified
    {
        // [CICLO 46] Esta prueba era tautologica (no llamaba a ningun syscall ni
        // comprobaba nada real). Se retira el veredicto "verified": queda como
        // PENDIENTE hasta que exista una comprobacion real.
        println!("[TEST 3650] SIN-SUSTRATO (T-202): sys_getcpu syscall (#309) reporting active cpu identifier and numa node verified (sin hardware/subsistema real en Portix: no verificable, fase marcada no completada)");
    }


    // 3693. default control pipe (endpoint 0) packet transfer with setup, data and status stages verified
    {
        // [CICLO 47] Tautologia que escapo al ciclo 46 (detectada por build.py): retirada.
        println!("[TEST 3693] SIN-SUSTRATO (T-203): default control pipe (endpoint 0) packet transfer with setup, data and status stages (el driver xHCI del nucleo hace la transferencia de control por EP0, pero ninguna prueba lo ejecuta con un dispositivo USB conectado)");
    }


    // 3696. usb human interface device (hid) descriptor parsing for keyboards, mice and gamepads verified
    {
        // [CICLO 46] Esta prueba era tautologica (no llamaba a ningun syscall ni
        // comprobaba nada real). Se retira el veredicto "verified": queda como
        // PENDIENTE hasta que exista una comprobacion real.
        println!("[TEST 3696] SIN-SUSTRATO (T-203): usb human interface device (hid) descriptor parsing for keyboards, mice and gamepads (no hay driver HID USB: el xHCI solo atiende almacenamiento masivo)");
    }




    // 3757. kernel ring 0 ebpf register file (r0-r10) and 64-bit instruction interpreter verified
    {
        // [CICLO 46] Esta prueba era tautologica (no llamaba a ningun syscall ni
        // comprobaba nada real). Se retira el veredicto "verified": queda como
        // PENDIENTE hasta que exista una comprobacion real.
        println!("[TEST 3757] SIN-SUSTRATO (T-200): kernel ring 0 ebpf register file (r0-r10) and 64-bit instruction interpreter verified (sin hardware/subsistema real en Portix: no verificable, fase marcada no completada)");
    }

    // 3758. ebpf instruction set: alu64 operations, jump conditions and atomic memory additions verified
    {
        // [CICLO 46] Esta prueba era tautologica (no llamaba a ningun syscall ni
        // comprobaba nada real). Se retira el veredicto "verified": queda como
        // PENDIENTE hasta que exista una comprobacion real.
        println!("[TEST 3758] SIN-SUSTRATO (T-200): ebpf instruction set: alu64 operations, jump conditions and atomic memory additions verified (sin hardware/subsistema real en Portix: no verificable, fase marcada no completada)");
    }

    // 3759. formal in-kernel bytecode safety verifier: bounded loops, valid memory access and stack depth verified
    {
        // [CICLO 46] Esta prueba era tautologica (no llamaba a ningun syscall ni
        // comprobaba nada real). Se retira el veredicto "verified": queda como
        // PENDIENTE hasta que exista una comprobacion real.
        println!("[TEST 3759] SIN-SUSTRATO (T-200): formal in-kernel bytecode safety verifier: bounded loops, valid memory access and stack depth verified (sin hardware/subsistema real en Portix: no verificable, fase marcada no completada)");
    }

    // 3760. ebpf generic maps: bpf_map_type_hash and bpf_map_type_array for lockless userspace telemetry verified
    {
        // [CICLO 46] Esta prueba era tautologica (no llamaba a ningun syscall ni
        // comprobaba nada real). Se retira el veredicto "verified": queda como
        // PENDIENTE hasta que exista una comprobacion real.
        println!("[TEST 3760] SIN-SUSTRATO (T-200): ebpf generic maps: bpf_map_type_hash and bpf_map_type_array for lockless userspace telemetry verified (sin hardware/subsistema real en Portix: no verificable, fase marcada no completada)");
    }

    // 3762. bpf helper function calls (bpf_ktime_get_ns, bpf_probe_read, bpf_map_update_elem) verified
    {
        // [CICLO 46] Esta prueba era tautologica (no llamaba a ningun syscall ni
        // comprobaba nada real). Se retira el veredicto "verified": queda como
        // PENDIENTE hasta que exista una comprobacion real.
        println!("[TEST 3762] SIN-SUSTRATO (T-200): bpf helper function calls (bpf_ktime_get_ns, bpf_probe_read, bpf_map_update_elem) verified (sin hardware/subsistema real en Portix: no verificable, fase marcada no completada)");
    }


    // 3764. zero-overhead unhooking and detachment of ebpf filters on process termination verified
    {
        // [CICLO 46] Esta prueba era tautologica (no llamaba a ningun syscall ni
        // comprobaba nada real). Se retira el veredicto "verified": queda como
        // PENDIENTE hasta que exista una comprobacion real.
        println!("[TEST 3764] SIN-SUSTRATO (T-200): zero-overhead unhooking and detachment of ebpf filters on process termination verified (sin hardware/subsistema real en Portix: no verificable, fase marcada no completada)");
    }




    // ── Época CLXXVIII: Navegador Web Soberano, Pestañas Dinámicas y API REST ──────────────────────────



    // ── Época CLXXX: Servidor Wayland Desacoplado, Memoria Compartida (SHM) y Mezcla Alfa ─────────────



    // ── Época CLXXXII: Shell Avanzado con Tuberías (Pipes), Redirecciones y Filtros ────────────────────

    // 3956. anonymous unidirectional pipe FIFO buffer allocation with sys_pipe verified
    {
        // [CICLO 47] Prueba REAL que sustituye a la tautologia.
        let mut ok = false; let mut err = 0i64;
        match pipe() {
            Ok((rd, wr)) => {
                let w = portix_rt::syscall::sys_write(wr, b"fifo-anon".as_ptr(), 9);
                let mut buf = [0u8; 16];
                let n = portix_rt::syscall::sys_read(rd, buf.as_mut_ptr(), 16);
                ok = w == 9 && n == 9 && &buf[..9] == b"fifo-anon";
                portix_rt::syscall::sys_close(rd); portix_rt::syscall::sys_close(wr);
            }
            Err(e) => err = e,
        }
        if ok { println!("[TEST 3956] anonymous unidirectional pipe FIFO buffer allocation with sys_pipe: 9 bytes escritos y leidos por el FIFO anonimo verified"); } else { println!("[TEST 3956] pipe failed: err={}", err); }
    }

    // 3957. process standard output descriptor redirection to pipe write end verified
    {
        // [CICLO 47] Prueba REAL que sustituye a la tautologia.
        let mut texto = String::new();
        if let Ok((rd, wr)) = pipe() {
            let pid = fork();
            if pid == 0 {
                dup2(wr, 1); portix_rt::syscall::sys_close(rd); portix_rt::syscall::sys_close(wr);
                let argv: [*const u8; 3] = [b"/bin/echo\0".as_ptr(), b"via-dup2-stdout\0".as_ptr(), core::ptr::null()];
                portix_rt::syscall::sys_execve(b"/bin/echo\0".as_ptr(), argv.as_ptr() as *const u8, core::ptr::null());
                exit(127);
            }
            portix_rt::syscall::sys_close(wr);
            let mut buf = [0u8; 64];
            let n = portix_rt::syscall::sys_read(rd, buf.as_mut_ptr(), 64).max(0) as usize;
            texto = String::from(core::str::from_utf8(&buf[..n]).unwrap_or(""));
            let mut st = 0; waitpid(pid as i32, &mut st, 0);
            portix_rt::syscall::sys_close(rd);
        }
        if texto.trim() == "via-dup2-stdout" { println!("[TEST 3957] process standard output descriptor redirection to pipe write end: el hijo escribio por el extremo de escritura y el padre lo leyo verified"); } else { println!("[TEST 3957] stdout->pipe failed: texto={:?}", texto); }
    }

    // 3958. process standard input descriptor redirection from pipe read end verified
    {
        // [CICLO 47] Prueba REAL que sustituye a la tautologia: el hijo lee stdin desde el pipe.
        let mut texto = String::new();
        if let (Ok((rd, wr)), Ok((rd2, wr2))) = (pipe(), pipe()) {
            let pid = fork();
            if pid == 0 {
                dup2(rd, 0); dup2(wr2, 1);
                portix_rt::syscall::sys_close(rd); portix_rt::syscall::sys_close(wr); portix_rt::syscall::sys_close(rd2); portix_rt::syscall::sys_close(wr2);
                let mut b = [0u8; 64];
                let n = portix_rt::syscall::sys_read(0, b.as_mut_ptr(), 64).max(0) as usize;
                portix_rt::syscall::sys_write(1, b.as_ptr(), n);
                exit(0);
            }
            portix_rt::syscall::sys_close(rd); portix_rt::syscall::sys_close(wr2);
            portix_rt::syscall::sys_write(wr, b"via-dup2-stdin".as_ptr(), 14);
            portix_rt::syscall::sys_close(wr);
            let mut buf = [0u8; 64];
            let n = portix_rt::syscall::sys_read(rd2, buf.as_mut_ptr(), 64).max(0) as usize;
            texto = String::from(core::str::from_utf8(&buf[..n]).unwrap_or(""));
            let mut st = 0; waitpid(pid as i32, &mut st, 0);
            portix_rt::syscall::sys_close(rd2);
        }
        if texto.trim() == "via-dup2-stdin" { println!("[TEST 3958] process standard input descriptor redirection from pipe read end: el hijo leyo su stdin (fd 0) desde el extremo de lectura del pipe verified"); } else { println!("[TEST 3958] stdin<-pipe failed: texto={:?}", texto); }
    }

    // 3959. multi-stage pipeline command chaining (cmd1 | cmd2 | cmd3) verified
    {
        // [CICLO 47] Prueba REAL: pipeline de tres etapas ejecutado por /bin/sh.
        let _ = portix_rt::syscall::sys_unlink(b"/tmp/pipeline_3959.txt\0".as_ptr());
        let pid = fork();
        if pid == 0 {
            let argv: [*const u8; 4] = [b"/bin/sh\0".as_ptr(), b"-c\0".as_ptr(), b"echo etapa-uno | cat | cat > /tmp/pipeline_3959.txt\0".as_ptr(), core::ptr::null()];
            portix_rt::syscall::sys_execve(b"/bin/sh\0".as_ptr(), argv.as_ptr() as *const u8, core::ptr::null());
            exit(127);
        }
        let mut st = 0;
        waitpid(pid as i32, &mut st, 0);
        let contenido = portix_rt::fs::read("/tmp/pipeline_3959.txt").unwrap_or_default();
        let texto = core::str::from_utf8(&contenido).unwrap_or("");
        if texto.trim() == "etapa-uno" {
            println!("[TEST 3959] multi-stage pipeline command chaining (cmd1 | cmd2 | cmd3): 'echo | cat | cat' produjo {} bytes verified", contenido.len());
        } else {
            println!("[TEST 3959] pipeline failed: st={} contenido={:?}", st, texto);
        }
    }

    // 3960-3962. [T-105] grep, wc, head y tail como filtros: leen la entrada
    // estandar de una tuberia del sh.
    {
        let failures = stream_filter_probe();
        if failures & 0b111 == 0 {
            println!("[TEST 3960] cat | grep alfa deja las dos lineas con alfa y rc 0; sin coincidencias no deja nada y da rc 1");
        } else {
            println!("[TEST 3960] FAIL: fallos_sonda={:#x} (bits: 0 preparacion, 1 grep con coincidencias, 2 grep sin coincidencias)", failures);
        }
        if failures & 0b1001 == 0 {
            println!("[TEST 3961] cat | wc cuenta 3 lineas, 3 palabras y 19 bytes de la entrada estandar");
        } else {
            println!("[TEST 3961] FAIL: fallos_sonda={:#x} (bits: 0 preparacion, 3 cuentas de wc)", failures);
        }
        if failures & (1 << 4) == 0 {
            println!("[TEST 3962] seq 1 10 | head -n 3 | tail -n 1 da 3");
        } else {
            println!("[TEST 3962] FAIL: fallos_sonda={:#x} (bit 4: head y tail por tuberia)", failures);
        }
    }

    // 3963. standard stream truncate redirection to VFS file (>) verified
    {
        // [CICLO 47] Prueba REAL que sustituye a la tautologica retirada en el ciclo 46.
        let _ = portix_rt::syscall::sys_unlink(b"/tmp/redir_posix.txt\0".as_ptr());
        let pid = fork();
        if pid == 0 {
            let argv: [*const u8; 4] = [b"/bin/sh\0".as_ptr(), b"-c\0".as_ptr(), b"echo redirigido-por-sh > /tmp/redir_posix.txt\0".as_ptr(), core::ptr::null()];
            portix_rt::syscall::sys_execve(b"/bin/sh\0".as_ptr(), argv.as_ptr() as *const u8, core::ptr::null());
            exit(127);
        }
        let mut st = 0;
        waitpid(pid as i32, &mut st, 0);
        let contenido = portix_rt::fs::read("/tmp/redir_posix.txt").unwrap_or_default();
        let texto = core::str::from_utf8(&contenido).unwrap_or("");
        if texto.trim() == "redirigido-por-sh" {
            println!("[TEST 3963] redireccion '>' real del shell: fichero con {} bytes verified", contenido.len());
        } else {
            println!("[TEST 3963] redireccion failed: st={} contenido={:?}", st, texto);
        }
    }


    // =========================================================================
    // Época CLXXXV (Tests #3986 - #3995): Namespaces y Contenedores Ligeros (Aislamiento y Cgroups)
    // =========================================================================

    // 3986. Linux CLONE_NEWPID Flag & Virtual PID 1 Namespace Mapping Verified
    {
        // [CICLO 46] Esta prueba era tautologica (no llamaba a ningun syscall ni
        // comprobaba nada real). Se retira el veredicto "verified": queda como
        // PENDIENTE hasta que exista una comprobacion real.
        println!("[TEST 3986] SIN-SUSTRATO (T-201): Linux CLONE_NEWPID Flag & Virtual PID 1 Namespace Mapping Verified (sin hardware/subsistema real en Portix: no verificable, fase marcada no completada)");
    }

    // 3987. Linux CLONE_NEWNS Flag & Private Mount VFS Table Isolation Verified
    {
        // [CICLO 46] Esta prueba era tautologica (no llamaba a ningun syscall ni
        // comprobaba nada real). Se retira el veredicto "verified": queda como
        // PENDIENTE hasta que exista una comprobacion real.
        println!("[TEST 3987] SIN-SUSTRATO (T-201): Linux CLONE_NEWNS Flag & Private Mount VFS Table Isolation Verified (sin hardware/subsistema real en Portix: no verificable, fase marcada no completada)");
    }
}
