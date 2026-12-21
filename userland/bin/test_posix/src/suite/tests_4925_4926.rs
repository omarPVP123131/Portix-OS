//! TEST 4925 a 4926, en el orden de la suite.
//!
//! Separado de `main.rs` sin cambios en el código (T-270).

use crate::*;

pub(crate) fn run() {
    // 4925. MAP_SHARED de fichero como Linux: fork hereda el MISMO marco, lo escrito
    //       por un hijo que sale sin munmap llega al fichero, el final del fichero no
    //       crece, el offset del mapeo se respeta y un munmap parcial conserva el resto
    {
        use portix_rt::syscall as s;
        fn byte(fd: i32, pos: i64) -> i64 {
            let mut c = [0u8; 1];
            if s::sys_pread64(fd, c.as_mut_ptr(), 1, pos) == 1 { c[0] as i64 } else { -1 }
        }
        let path = b"/tmp/mapsh_4925\0";
        let mut r = [0i64; 9];
        let fd = s::sys_open(path.as_ptr(), 0x242) as i32; // O_RDWR|O_CREAT|O_TRUNC
        if fd >= 0 {
            let data = [b'a'; 100];
            s::sys_write(fd, data.as_ptr(), 100);
            let m = s::sys_mmap_off(0, 4096, 3, 0x01, fd, 0);
            if m > 0 {
                let m = m as usize;
                let child = portix_rt::process::fork();
                if child == 0 {
                    unsafe { core::ptr::write_volatile((m + 10) as *mut u8, b'X'); }
                    portix_rt::process::exit(3); // sin munmap: lo escribe de vuelta exit
                }
                let mut st = 0i32;
                let w = if child > 0 { portix_rt::process::waitpid(child as i32, &mut st, 0) } else { -1 };
                r[0] = if w == child && portix_rt::process::wifexited(st) { portix_rt::process::wexitstatus(st) as i64 } else { -1 };
                r[1] = unsafe { core::ptr::read_volatile((m + 10) as *const u8) } as i64;
                r[2] = byte(fd, 10);
                unsafe {
                    core::ptr::write_volatile((m + 20) as *mut u8, b'Y');
                    core::ptr::write_volatile((m + 200) as *mut u8, b'Q'); // mas alla del final
                }
                s::sys_munmap(m, 4096);
                r[3] = byte(fd, 20);
                r[4] = s::sys_lseek(fd, 0, 2);
            }
            // Offset 4096 y munmap parcial: la primera pagina se desmapea y lo que se
            // escribe despues en la segunda debe llegar a fichero[8192 + 7].
            s::sys_ftruncate(fd, 12288);
            let m2 = s::sys_mmap_off(0, 8192, 3, 0x01, fd, 4096);
            if m2 > 0 {
                let m2 = m2 as usize;
                s::sys_munmap(m2, 4096);
                unsafe { core::ptr::write_volatile((m2 + 4096 + 7) as *mut u8, b'W'); }
                s::sys_munmap(m2 + 4096, 4096);
                r[5] = byte(fd, 8192 + 7);
                r[6] = byte(fd, 7) * 1000 + byte(fd, 4096 + 7); // ni el principio ni la pagina 1
            }
            // msync con offset: llega a su sitio antes del munmap.
            let m3 = s::sys_mmap_off(0, 4096, 3, 0x01, fd, 8192);
            if m3 > 0 {
                unsafe { core::ptr::write_volatile((m3 as usize + 1) as *mut u8, b'M'); }
                let sy = s::sys_msync(m3 as usize, 4096, 4);
                r[7] = if sy == 0 { byte(fd, 8192 + 1) } else { sy };
                s::sys_munmap(m3 as usize, 4096);
            }
            r[8] = s::sys_lseek(fd, 0, 2);
            s::sys_close(fd);
            s::sys_unlink(path.as_ptr());
        }
        let expected = [3i64, b'X' as i64, b'X' as i64, b'Y' as i64, 100, b'W' as i64, 97_000, b'M' as i64, 12288];
        if fd >= 0 && r == expected {
            println!("[TEST 4925] MAP_SHARED de fichero como Linux: fork comparte el marco, exit escribe de vuelta, sin alargar el fichero, con su offset y munmap parcial");
        } else {
            println!("[TEST 4925] MAP_SHARED de fichero: fd={} r={:?} esperado={:?}", fd, r, expected);
        }
    }
    // 4926. Posicion compartida por la descripcion abierta (POSIX): dup, fork y
    //       pidfd_getfd mueven la misma posicion; un open nuevo tiene la suya. El
    //       caso real: el hijo escribe por stdout redirigido (/bin/echo) y el padre
    //       sigue escribiendo detras, no encima
    {
        use portix_rt::syscall as s;
        let path = b"/tmp/ofd_4926\0";
        let mut r = [0i64; 12];
        let mut content = [0u8; 32];
        let mut n_cont = 0i64;
        let fd = s::sys_open(path.as_ptr(), 0x242) as i32; // O_RDWR|O_CREAT|O_TRUNC
        if fd >= 0 {
            s::sys_write(fd, b"abc".as_ptr(), 3);
            let d = s::sys_dup(fd) as i32;
            r[0] = s::sys_lseek(d, 0, 1);                 // 3: la ve el dup
            s::sys_write(d, b"de".as_ptr(), 2);
            r[1] = s::sys_lseek(fd, 0, 1);                // 5: la movio el dup
            // Hijo con stdout = el fichero, como `{ /bin/echo X; ... } > f`.
            let child = portix_rt::process::fork();
            if child == 0 {
                s::sys_dup2(fd, 1);
                let argv: [*const u8; 3] = [b"/bin/echo\0".as_ptr(), b"X\0".as_ptr(), core::ptr::null()];
                s::sys_execve(b"/bin/echo\0".as_ptr(), argv.as_ptr() as *const u8, core::ptr::null());
                portix_rt::process::exit(127);
            }
            let mut st = 0i32;
            let w = if child > 0 { portix_rt::process::waitpid(child as i32, &mut st, 0) } else { -1 };
            r[2] = if w == child && portix_rt::process::wifexited(st) { portix_rt::process::wexitstatus(st) as i64 } else { -1 };
            r[3] = s::sys_lseek(fd, 0, 1);                // 7: "abcde" + "X\n"
            s::sys_write(fd, b"Z".as_ptr(), 1);
            // pidfd_getfd sobre uno mismo: misma descripcion y FD_CLOEXEC.
            let pidfd = s::sys_pidfd_open(s::sys_getpid() as i32, 0);
            let g = if pidfd >= 0 { s::sys_pidfd_getfd(pidfd as i32, fd, 0) } else { -1 };
            r[4] = if g >= 0 { s::sys_lseek(g, 0, 1) } else { g as i64 }; // 8
            r[5] = if g >= 0 { s::sys_fcntl(g, 1, 0) } else { -1 };         // F_GETFD = 1
            if g >= 0 { s::sys_lseek(g, 1, 0); }
            r[6] = s::sys_lseek(fd, 0, 1);                // 1: la movio el de pidfd_getfd
            // Lecturas alternadas por fd y por su dup avanzan la misma posicion.
            let mut a2 = [0u8; 2];
            let mut b2 = [0u8; 2];
            s::sys_read(d, a2.as_mut_ptr(), 2);
            s::sys_read(fd, b2.as_mut_ptr(), 2);
            r[7] = if &a2 == b"bc" && &b2 == b"de" { 1 } else { (a2[0] as i64) << 8 | b2[0] as i64 };
            // Un open nuevo del mismo fichero no comparte posicion.
            let other = s::sys_open(path.as_ptr(), 0) as i32;
            r[8] = if other >= 0 { s::sys_lseek(other, 0, 1) } else { other as i64 }; // 0
            n_cont = if other >= 0 { s::sys_pread64(other, content.as_mut_ptr(), 32, 0) } else { -1 };
            r[9] = s::sys_lseek(fd, 0, 1);                // 5: el open nuevo no la toco
            if other >= 0 { s::sys_close(other); }
            // Tras cerrar el original, el dup conserva la posicion.
            s::sys_close(fd);
            r[10] = s::sys_lseek(d, 0, 1);                // 5
            r[11] = s::sys_lseek(d, 0, 2);                // 8: tamano final
            s::sys_close(d);
            if g >= 0 { s::sys_close(g); }
            if pidfd >= 0 { s::sys_close(pidfd as i32); }
            s::sys_unlink(path.as_ptr());
        }
        let expected = [3i64, 5, 0, 7, 8, 1, 1, 1, 0, 5, 5, 8];
        let ok_cont = n_cont == 8 && &content[..8] == b"abcdeX\nZ";
        if fd >= 0 && r == expected && ok_cont {
            println!("[TEST 4926] posicion compartida por la descripcion abierta: dup, fork, exec y pidfd_getfd (con FD_CLOEXEC) la comparten y un open nuevo no");
        } else {
            println!("[TEST 4926] posicion compartida: fd={} r={:?} esperado={:?} contenido={:?}", fd, r, expected, &content[..n_cont.max(0).min(32) as usize]);
        }
    }
}
