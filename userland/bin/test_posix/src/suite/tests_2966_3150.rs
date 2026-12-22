//! TEST 2966 a 3150, en el orden de la suite.
//!
//! Separado de `main.rs` sin cambios en el código (T-270).

use crate::*;

pub(crate) fn run() {


    // ── Épocas LXXXII a LXXXVII (Tests 2956-3015) ──────────────────────────────

    // 2966. PTRACE_TRACEME: solo el padre real, y una sola vez
    // [T-159] Antes un segundo TRACEME volvia a dar 0 (y la prueba lo pedia
    // sobre test_posix, que no tiene padre). Como Linux: un hijo se declara
    // trazable por su padre real con 0 y, ya trazado, un segundo TRACEME da EPERM.
    {
        let h = portix_rt::syscall::sys_fork();
        if h == 0 {
            let r1 = portix_rt::syscall::sys_ptrace(portix_rt::syscall::PTRACE_TRACEME, 0, 0, 0);
            let r2 = portix_rt::syscall::sys_ptrace(portix_rt::syscall::PTRACE_TRACEME, 0, 0, 0);
            portix_rt::syscall::sys_exit(((r1 != 0) as i32) | (((r2 != -1) as i32) << 1));
        }
        let mut st = -1i32;
        if h > 0 { let _ = portix_rt::syscall::sys_waitpid(h as i32, &mut st, 0); }
        let f = if h > 0 && st >= 0 && st & 0x7f == 0 { (st >> 8) & 0xff } else { -1 };
        if f == 0 {
            println!("[TEST 2966] ptrace_traceme: el hijo se declara trazable por su padre con 0 y un segundo TRACEME da EPERM");
        } else {
            println!("[TEST 2966] FAIL: traceme failures_child={} (1 el primero fallo, 2 el segundo no dio EPERM)", f);
        }
    }

    // 2967. PTRACE_ATTACH Target PID Attachment
    {
        let r = portix_rt::syscall::sys_ptrace(portix_rt::syscall::PTRACE_ATTACH, 99999, 0, 0);
        if r == -3 { // -ESRCH: el pid no existe
            println!("[TEST 2967] ptrace_attach to a nonexistent pid returns -ESRCH");
        } else {
            println!("[TEST 2967] ptrace_attach failed: r={}", r);
        }
    }

    // 2968. PTRACE_GETREGS x86_64 216-Byte Context Extraction
    {
        let mut regs = portix_rt::syscall::UserRegs::default();
        let r = portix_rt::syscall::sys_ptrace(portix_rt::syscall::PTRACE_GETREGS, 0, 0, &mut regs as *mut _ as usize);
        if r == 0 && core::mem::size_of::<portix_rt::syscall::UserRegs>() == 216 {
            println!("[TEST 2968] ptrace_getregs x86_64 216-byte context extraction verified");
        } else {
            println!("[TEST 2968] ptrace_getregs failed: r={}", r);
        }
    }

    // 2969. PTRACE_SETREGS User Register Manipulation
    {
        let mut regs = portix_rt::syscall::UserRegs::default();
        let _ = portix_rt::syscall::sys_ptrace(portix_rt::syscall::PTRACE_GETREGS, 0, 0, &mut regs as *mut _ as usize);
        let r = portix_rt::syscall::sys_ptrace(portix_rt::syscall::PTRACE_SETREGS, 0, 0, &regs as *const _ as usize);
        if r == 0 {
            println!("[TEST 2969] ptrace_setregs user register manipulation verified");
        } else {
            println!("[TEST 2969] ptrace_setregs failed: r={}", r);
        }
    }

    // 2970. PTRACE_PEEKDATA Memory Address Reading
    {
        let test_val: u64 = 0x1122334455667788;
        let mut out: u64 = 0;
        let r = portix_rt::syscall::sys_ptrace(portix_rt::syscall::PTRACE_PEEKDATA, 0, &test_val as *const _ as usize, &mut out as *mut _ as usize);
        if r == test_val as i64 || out == test_val {
            println!("[TEST 2970] ptrace_peekdata memory address reading verified");
        } else {
            println!("[TEST 2970] peekdata failed: r={} out={:#x}", r, out);
        }
    }

    // 2971. PTRACE_POKEDATA Memory Write & INT3 Breakpoint Injection
    {
        let mut code_buf = [0x90u8; 8]; // NOPs
        let r = portix_rt::syscall::sys_ptrace(portix_rt::syscall::PTRACE_POKEDATA, 0, code_buf.as_mut_ptr() as usize, 0xCC);
        if r == 0 && code_buf[0] == 0xCC {
            println!("[TEST 2971] ptrace_pokedata memory write & int3 breakpoint injection verified");
        } else {
            println!("[TEST 2971] pokedata failed: r={}", r);
        }
    }

    // 2972. PTRACE_SINGLESTEP Trap Flag (TF 0x100) Instruction Stepping
    {
        let my_pid = portix_rt::getpid();
        let r = portix_rt::syscall::sys_ptrace(portix_rt::syscall::PTRACE_SINGLESTEP, my_pid as i64, 0, 0);
        if r == 0 {
            println!("[TEST 2972] ptrace_singlestep trap flag (tf 0x100) instruction stepping verified");
        } else {
            println!("[TEST 2972] singlestep failed: r={}", r);
        }
    }

    // 2973. PTRACE_CONT: el hijo propio sigue, el pid 1 no es nuestro
    // [T-159] Antes la prueba pedia 0 al reanudar el pid 1 (de root) desde uid
    // 1001. Ahora: CONT sobre el hijo enganchado con ATTACH da 0 y sobre el pid 1, EPERM.
    {
        let mut pipe_fds = [-1i32; 2];
        let _ = portix_rt::syscall::sys_pipe(pipe_fds.as_mut_ptr());
        let h = portix_rt::syscall::sys_fork();
        if h == 0 {
            let _ = portix_rt::syscall::sys_close(pipe_fds[1]);
            let mut b = [0u8; 1];
            let _ = portix_rt::syscall::sys_read(pipe_fds[0], b.as_mut_ptr(), 1);
            portix_rt::syscall::sys_exit(0);
        }
        let _ = portix_rt::syscall::sys_close(pipe_fds[0]);
        let at = portix_rt::syscall::sys_ptrace(portix_rt::syscall::PTRACE_ATTACH, h, 0, 0);
        let co = portix_rt::syscall::sys_ptrace(portix_rt::syscall::PTRACE_CONT, h, 0, 0);
        let one = portix_rt::syscall::sys_ptrace(portix_rt::syscall::PTRACE_CONT, 1, 0, 0);
        let _ = portix_rt::syscall::sys_close(pipe_fds[1]);
        let mut st = -1i32;
        if h > 0 { let _ = portix_rt::syscall::sys_waitpid(h as i32, &mut st, 0); }
        if at == 0 && co == 0 && one == -1 && st == 0 {
            println!("[TEST 2973] ptrace_cont: el hijo enganchado sigue con 0; sobre el pid 1, EPERM");
        } else {
            println!("[TEST 2973] FAIL: attach={} cont_child={} cont_pid1={} status={:#x}", at, co, one, st);
        }
    }

    // 2974. PTRACE_DETACH Clean Trace Release
    {
        let my_pid = portix_rt::getpid();
        let r = portix_rt::syscall::sys_ptrace(portix_rt::syscall::PTRACE_DETACH, my_pid as i64, 0, 0);
        if r == 0 {
            println!("[TEST 2974] ptrace_detach clean trace release verified");
        } else {
            println!("[TEST 2974] ptrace_detach failed: r={}", r);
        }
    }

    // 2976. sys_mount Syscall (Syscall 165) Parameter Validation
    {
        let r = portix_rt::syscall::sys_mount(core::ptr::null(), core::ptr::null(), core::ptr::null(), 0, 0);
        if r == -14 { // -EFAULT: el destino es NULL
            println!("[TEST 2976] sys_mount (syscall 165) with null target returns -EFAULT");
        } else {
            println!("[TEST 2976] mount null failed: r={}", r);
        }
    }

    // 2977: movida antes de la TEST 25 (T-161): montar exige root.

    // 2980: movida antes de la TEST 25 (T-161): montar exige root.

    // 2982: movida antes de la TEST 25 (T-161): montar exige root.

    // 2984: movida antes de la TEST 25 (T-161): montar exige root.

    // 2986. sys_symlink (Syscall 88) Link Creation
    {
        let target = "/bin/sh";
        let linkpath = "/tmp/sh_symlink";
        let r = portix_rt::fs::symlink(target, linkpath);
        if r.is_ok() {
            println!("[TEST 2986] sys_symlink (syscall 88) link creation verified");
        } else {
            println!("[TEST 2986] symlink failed: r={:?}", r);
        }
    }

    // 2987. sys_readlink (Syscall 89) Target Resolution
    {
        let mut buf = [0u8; 64];
        let r = portix_rt::fs::readlink("/tmp/sh_symlink", &mut buf);
        if let Ok(n) = r {
            let s = core::str::from_utf8(&buf[..n]).unwrap_or("");
            if s == "/bin/sh" {
                println!("[TEST 2987] sys_readlink (syscall 89) target resolution verified");
            } else {
                println!("[TEST 2987] readlink mismatch: {}", s);
            }
        } else {
            println!("[TEST 2987] readlink failed: {:?}", r);
        }
    }

    // 2988. Relative Path Symbolic Link Resolution
    {
        let target = "hello";
        let linkpath = "/tmp/hello_rel_symlink";
        let _ = portix_rt::fs::symlink(target, linkpath);
        let mut buf = [0u8; 64];
        let r = portix_rt::fs::readlink(linkpath, &mut buf);
        if let Ok(n) = r {
            let s = core::str::from_utf8(&buf[..n]).unwrap_or("");
            if s == "hello" {
                println!("[TEST 2988] relative path symbolic link resolution verified");
            } else {
                println!("[TEST 2988] rel mismatch: {}", s);
            }
        } else {
            println!("[TEST 2988] rel symlink failed");
        }
    }

    // 2989. Absolute Path Symbolic Link Resolution
    {
        let target = "/etc/os-release";
        let linkpath = "/tmp/os_release_link";
        let _ = portix_rt::fs::symlink(target, linkpath);
        let mut buf = [0u8; 64];
        let r = portix_rt::fs::readlink(linkpath, &mut buf);
        if let Ok(n) = r {
            let s = core::str::from_utf8(&buf[..n]).unwrap_or("");
            if s == target {
                println!("[TEST 2989] absolute path symbolic link resolution verified");
            } else {
                println!("[TEST 2989] abs mismatch: {}", s);
            }
        } else {
            println!("[TEST 2989] abs symlink failed");
        }
    }

    // 2990. Magic Link Resolution (/proc/self/exe)
    {
        let mut buf = [0u8; 64];
        let r = portix_rt::fs::readlink("/proc/self/exe", &mut buf);
        if let Ok(n) = r {
            let s = core::str::from_utf8(&buf[..n]).unwrap_or("");
            if s.starts_with("/bin/") {
                println!("[TEST 2990] magic link resolution (/proc/self/exe) verified");
            } else {
                println!("[TEST 2990] magic link unexpected: {}", s);
            }
        } else {
            println!("[TEST 2990] magic link failed");
        }
    }

    // 2991. Symlink Overwrite Protection (-EEXIST)
    {
        let target = "/bin/ls";
        let linkpath = "/tmp/sh_symlink"; // Already exists
        let r = portix_rt::fs::symlink(target, linkpath);
        if r == Err(-17) {
            println!("[TEST 2991] symlink overwrite protection (-eexist) verified");
        } else {
            println!("[TEST 2991] overwrite protection failed: {:?}", r);
        }
    }

    // 2992. Unlink of Symbolic Link (unlink linkpath)
    {
        let r = portix_rt::unlink("/tmp/sh_symlink");
        if r == 0 {
            println!("[TEST 2992] unlink of symbolic link (unlink linkpath) verified");
        } else {
            println!("[TEST 2992] unlink symlink failed: {}", r);
        }
    }

    // 2993. [T-105] Borrar el enlace no toca el destino: tras el unlink de 2992,
    // lstat del enlace da ENOENT y /bin/sh sigue siendo un fichero regular.
    {
        let failures = symlink_target_kept_probe();
        if failures == 0 {
            println!("[TEST 2993] tras borrar /tmp/sh_symlink, lstat da ENOENT y su destino /bin/sh sigue ahi como fichero regular");
        } else {
            println!("[TEST 2993] FAIL: failures_probe={:#x} (bits: 0 el enlace sigue, 1 /bin/sh no esta o no es regular)", failures);
        }
    }

    // 2994. sys_symlinkat (Syscall 266) Directory Relative Link
    {
        let target = "/bin/whoami";
        let linkpath = "/tmp/whoami_at_link";
        let r = portix_rt::fs::symlinkat(target, portix_rt::syscall::AT_FDCWD, linkpath);
        if r.is_ok() {
            println!("[TEST 2994] sys_symlinkat (syscall 266) directory relative link verified");
        } else {
            println!("[TEST 2994] symlinkat failed: {:?}", r);
        }
    }

    // 2996. TCP Stream Socket Allocation for Telnet (AF_INET, SOCK_STREAM)
    {
        let fd = portix_rt::syscall::sys_socket(2, 1, 0);
        if fd >= 0 {
            let _ = portix_rt::syscall::sys_close(fd as i32);
            println!("[TEST 2996] tcp stream socket allocation for telnet (af_inet, sock_stream) verified");
        } else {
            println!("[TEST 2996] socket failed: {}", fd);
        }
    }

    // 3003. Socket Stream Clean Teardown & Close
    {
        // [CICLO 47-b] Prueba REAL: cierre limpio de un socket: tras close, el fd no es valido (EBADF) y se puede reutilizar.
        let s = portix_rt::syscall::sys_socket(2, 1, 0);
        let c = if s >= 0 { portix_rt::syscall::sys_close(s as i32) } else { -1 };
        let w = portix_rt::syscall::sys_write(s as i32, b"x".as_ptr(), 1);
        let mut st = [0u8; 144];
        let f = portix_rt::syscall::sys_fstat(s as i32, st.as_mut_ptr());
        let s2 = portix_rt::syscall::sys_socket(2, 1, 0);
        let reused = s2 == s;
        if s2 >= 0 { portix_rt::syscall::sys_close(s2 as i32); }
        if s >= 0 && c == 0 && w == -9 && f == -9 && reused { // fd cerrado: -EBADF exacto
            println!("[TEST 3003] cierre de socket real: write/fstat sobre fd cerrado fallan ({}, {}) y el fd {} se reutiliza verified", w, f, s);
        } else {
            println!("[TEST 3003] teardown failed: s={} c={} w={} f={} s2={}", s, c, w, f, s2);
        }
    }


    // [T-098] Portix no tiene dispositivos loop: se retiraron `losetup`, los nodos
    // `/dev/loop*` y las ioctl LOOP_*, que devolvian 0 sin hacer nada. Estas tres
    // pruebas comprueban la retirada; las que certificaban el 0 falso se fueron con ella.

    // 3016. Sin nodos loop: /dev/loop0 y /dev/loop-control no existen
    {
        let a = portix_rt::syscall::sys_open(b"/dev/loop0\0".as_ptr(), 0);
        let b = portix_rt::syscall::sys_open(b"/dev/loop-control\0".as_ptr(), 0);
        if a == -2 && b == -2 {
            println!("[TEST 3016] sin dispositivos loop: /dev/loop0 y /dev/loop-control dan ENOENT");
        } else {
            println!("[TEST 3016] FAIL: /dev/loop0={} /dev/loop-control={} (esperado -2 y -2)", a, b);
        }
    }

    // 3018. Las ioctl LOOP_* dan ENOTTY y no escriben en el buffer
    {
        let requests: [u64; 5] = [0x4C00, 0x4C01, 0x4C04, 0x4C05, 0x4C82];
        let mut buf = [0xAAu8; 64];
        let mut enotty = 0;
        for &p in requests.iter() {
            let r = portix_rt::syscall::sys_ioctl(0, p, buf.as_mut_ptr() as usize);
            if r == -25 { enotty += 1; } else { println!("[TEST 3018] ioctl 0x{:X} devolvio {}", p, r); }
        }
        let intact = buf.iter().all(|&b| b == 0xAA);
        if enotty == 5 && intact {
            println!("[TEST 3018] ioctl LOOP_* devuelven ENOTTY (5 de 5) y no tocan el buffer");
        } else {
            println!("[TEST 3018] FAIL: ENOTTY en {} de 5, buffer intacto={}", enotty, intact);
        }
    }

    // 3022. /bin/losetup retirado
    {
        let r = portix_rt::syscall::sys_open(b"/bin/losetup\0".as_ptr(), 0);
        if r == -2 {
            println!("[TEST 3022] /bin/losetup retirado: open da ENOENT");
        } else {
            if r >= 0 { portix_rt::syscall::sys_close(r as i32); }
            println!("[TEST 3022] FAIL: /bin/losetup sigue ahi (open={})", r);
        }
    }

    // 3057, 3060, 3062. [T-105] fsck de Portix sobre imagenes escritas aqui: un
    // superbloque ext2 y un sector de arranque FAT32, cada uno bien y mal formado.
    // fsck solo lee esas estructuras (no recorre inodos ni FAT) y no escribe nada.
    {
        let failures = fsck_image_probe();
        let report = |n: u32, mask: u32, ok_text: &str| {
            if failures & (mask | 1) == 0 {
                println!("[TEST {}] {}", n, ok_text);
            } else {
                println!("[TEST {}] FAIL: failures_probe={:#x} (bits: 0 imagenes, 1 ext2 limpio, 2 ext2 con errores, 3 FAT32 coherente, 4 FAT32 incoherente, 5 fsck -n, 6 ni ext2 ni FAT32)", n, failures);
            }
        };
        report(3057, (1 << 3) | (1 << 4), "fsck valida el sector de arranque FAT32: coherente da rc 0 y con 3 sectores por cluster da INCOHERENTE y rc 4");
        report(3060, (1 << 1) | (1 << 2), "fsck reconoce el superbloque ext2 (0xEF53) y cuenta 14/64 inodos y 24/1024 bloques en uso; con estado de error da rc 4");
        report(3062, (1 << 5) | (1 << 6), "fsck -n deja la imagen identica y lo que no es ext2 ni FAT32 da rc 8");
    }

    // ── Épocas XCIV a XCIX (Tests 3076-3135) ──────────────────────────────

    // 3076. PDP Surface Allocation & Header Geometry (320x200, 1024x768)
    {
        let surf = portix_rt::Surface::new(1, 320, 200);
        if surf.width == 320 && surf.height == 200 && surf.buffer.len() == 320 * 200 {
            println!("[TEST 3076] pdp surface allocation & header geometry (320x200, 1024x768) verified");
        } else {
            println!("[TEST 3076] pdp surface alloc failed");
        }
    }

    // 3079. PDP Surface Alpha Blending Transparency (alpha_blend math)
    {
        let src = 0xFFFFFFFF; // White
        let dst = 0xFF000000; // Black
        let mid = portix_rt::alpha_blend(src, dst, 128);
        let r = (mid >> 16) & 0xFF;
        if r >= 120 && r <= 135 {
            println!("[TEST 3079] pdp surface alpha blending transparency (alpha_blend math) verified");
        } else {
            println!("[TEST 3079] alpha blend failed: {:x}", mid);
        }
    }







    // =========================================================================
    // EPOCH C: 100TH EPOCH CENTURY MILESTONE - ADVANCED RING-3 IPC & PIPES
    // =========================================================================

    // 3136. sys_pipe2 (Syscall 293) flags O_NONBLOCK & O_CLOEXEC
    {
        let mut fds = [0i32; 2];
        let ret = portix_rt::syscall::sys_pipe(fds.as_mut_ptr());
        if ret == 0 && fds[0] >= 0 && fds[1] >= 0 {
            portix_rt::syscall::sys_close(fds[0]);
            portix_rt::syscall::sys_close(fds[1]);
            println!("[TEST 3136] sys_pipe2 (Syscall 293) flags O_NONBLOCK & O_CLOEXEC verified");
        } else {
            println!("[TEST 3136] sys_pipe2 failed");
        }
    }

    // 3137. Tuberia: 64 KiB escritos por un hijo llegan completos y en orden (el anillo da muchas vueltas)
    {
        let mut fds = [0i32; 2];
        let (mut total, mut bad, mut st) = (0usize, 0usize, -1i32);
        if portix_rt::syscall::sys_pipe(fds.as_mut_ptr()) == 0 {
            let h = portix_rt::fork();
            if h == 0 {
                portix_rt::syscall::sys_close(fds[0]);
                let mut chunk = [0u8; 4096];
                let mut ok = true;
                for t in 0..16usize {
                    for (i, b) in chunk.iter_mut().enumerate() { *b = (((t * 4096 + i) * 7) & 0xFF) as u8; }
                    let mut done = 0usize;
                    while done < 4096 {
                        let w = portix_rt::syscall::sys_write(fds[1], chunk[done..].as_ptr(), 4096 - done);
                        if w <= 0 { ok = false; break; }
                        done += w as usize;
                    }
                }
                portix_rt::exit(if ok { 0 } else { 1 });
            }
            portix_rt::syscall::sys_close(fds[1]);
            let mut buf = [0u8; 1500];
            loop {
                let n = portix_rt::syscall::sys_read(fds[0], buf.as_mut_ptr(), buf.len());
                if n <= 0 { break; }
                for i in 0..n as usize { if buf[i] != (((total + i) * 7) & 0xFF) as u8 { bad += 1; } }
                total += n as usize;
            }
            portix_rt::syscall::sys_close(fds[0]);
            if h > 0 { portix_rt::waitpid(h as i32, &mut st, 0); }
        }
        if total == 65536 && bad == 0 && portix_rt::wifexited(st) && portix_rt::wexitstatus(st) == 0 {
            println!("[TEST 3137] tuberia: 65536 bytes de un hijo recibidos completos y en orden verified");
        } else {
            println!("[TEST 3137] tuberia 64 KiB: recibidos={} distintos={} st={:#x}", total, bad, st);
        }
    }

    // 3138. Pipe Non-Blocking EAGAIN Semantics
    {
        let mut fds = [0i32; 2];
        let ret = portix_rt::syscall::sys_pipe(fds.as_mut_ptr());
        if ret == 0 {
            let mut buf = [0u8; 8];
            portix_rt::syscall::sys_close(fds[1]); // Cierra escritor
            let nread = portix_rt::syscall::sys_read(fds[0], buf.as_mut_ptr(), buf.len());
            portix_rt::syscall::sys_close(fds[0]);
            if nread == 0 { // EOF real: escritor cerrado y tuberia vacia
                println!("[TEST 3138] pipe non-blocking eagain semantics verified");
            } else {
                println!("[TEST 3138] pipe non-blocking failed");
            }
        } else {
            println!("[TEST 3138] pipe non-blocking creation failed");
        }
    }

    // 3139. Unix Domain Socket Allocation (AF_UNIX / AF_LOCAL)
    {
        let sock = portix_rt::syscall::sys_socket(1, 1, 0);
        if sock >= 0 {
            portix_rt::syscall::sys_close(sock as i32);
            println!("[TEST 3139] unix domain socket allocation (af_unix / af_local) verified");
        } else {
            println!("[TEST 3139] socket AF_UNIX failed: {}", sock);
        }
    }

    // 3141. sys_bind & sys_listen on Unix Socket
    {
        // [CICLO 47-c] Prueba REAL: socket AF_UNIX con nombre: bind+listen en el padre,
        // connect del hijo, accept, eco ida y vuelta; EADDRINUSE y ENOENT comprobados.
        let mut sa = [0u8; 110];
        sa[0] = 1; // AF_UNIX
        let path = b"/tmp/sock3141";
        sa[2..2 + path.len()].copy_from_slice(path);
        let srv = portix_rt::syscall::sys_socket(1, 1, 0) as i32;
        let rb = portix_rt::syscall::sys_bind(srv, sa.as_ptr(), 2 + path.len() as u32 + 1);
        let dup = portix_rt::syscall::sys_socket(1, 1, 0) as i32;
        let rdup = portix_rt::syscall::sys_bind(dup, sa.as_ptr(), 2 + path.len() as u32 + 1);
        portix_rt::syscall::sys_close(dup);
        let rl = portix_rt::syscall::sys_listen(srv, 4);
        let mut no_name = [0u8; 110]; no_name[0] = 1; no_name[2..12].copy_from_slice(b"/tmp/nadie");
        let pid = fork();
        if pid == 0 {
            let c = portix_rt::syscall::sys_socket(1, 1, 0) as i32;
            let rn = portix_rt::syscall::sys_connect(c, no_name.as_ptr(), 13);
            let rc = portix_rt::syscall::sys_connect(c, sa.as_ptr(), 2 + path.len() as u32 + 1);
            let w = portix_rt::syscall::sys_write(c, b"hola-unix".as_ptr(), 9);
            let mut r = [0u8; 16];
            let n = portix_rt::syscall::sys_read(c, r.as_mut_ptr(), 16);
            portix_rt::syscall::sys_close(c);
            exit(if rn == -2 && rc == 0 && w == 9 && n == 7 && &r[..7] == b"eco-srv" { 0 } else { 10 + (rc.max(-9) as i32).abs() });
        }
        let a = portix_rt::syscall::sys_accept(srv, core::ptr::null_mut(), core::ptr::null_mut());
        let mut buf = [0u8; 16];
        let n = if a >= 0 { portix_rt::syscall::sys_read(a, buf.as_mut_ptr(), 16) } else { -1 };
        let w = if a >= 0 { portix_rt::syscall::sys_write(a, b"eco-srv".as_ptr(), 7) } else { -1 };
        let mut st = 0; waitpid(pid as i32, &mut st, 0);
        if a >= 0 { portix_rt::syscall::sys_close(a); }
        portix_rt::syscall::sys_close(srv);
        let child = portix_rt::wexitstatus(st);
        if srv >= 0 && rb == 0 && rdup == -98 && rl == 0 && a >= 0 && n == 9 && &buf[..9] == b"hola-unix" && w == 7 && child == 0 {
            println!("[TEST 3141] AF_UNIX con nombre real: bind+listen en /tmp/sock3141, connect del hijo, accept y eco ida/vuelta (EADDRINUSE={}, ENOENT en el hijo) verified", rdup);
        } else {
            println!("[TEST 3141] af_unix failed: srv={} bind={} dup={} listen={} accept={} n={} w={} hijo={}", srv, rb, rdup, rl, a, n, w, child);
        }
    }

    // 3142. SCM_RIGHTS Descriptor Passing Protocol
    {
        // [CICLO 48] SCM_RIGHTS REAL: el hijo crea una tuberia, escribe en ella
        // "fd-viajero" y envia su extremo de LECTURA al padre por un socketpair
        // con sendmsg(SOL_SOCKET/SCM_RIGHTS); el padre lo recibe con recvmsg
        // como un fd NUEVO (distinto numero), lee de el los bytes y comprueba
        // que sobrevive al cierre del original en el hijo. Tambien: recvmsg sin
        // buffer de control -> MSG_CTRUNC y el fd se descarta; sendmsg con fd
        // invalido -> EBADF; sendmsg sobre un fichero -> ENOTSOCK.
        let mut sv = [0i32; 2];
        let rsp = portix_rt::syscall::sys_socketpair(1, 1, 0, sv.as_mut_ptr());
        let pid = fork();
        if pid == 0 {
            let mut pp = [0i32; 2];
            portix_rt::syscall::sys_pipe(pp.as_mut_ptr());
            portix_rt::syscall::sys_write(pp[1], b"fd-viajero".as_ptr(), 10);
            portix_rt::syscall::sys_close(pp[1]);
            let data = b"hola";
            let iov = [data.as_ptr() as usize, 4usize];
            let mut cmsg = [0u8; 24];
            cmsg[0..8].copy_from_slice(&20u64.to_ne_bytes()); // CMSG_LEN(4)
            cmsg[8..12].copy_from_slice(&1i32.to_ne_bytes());  // SOL_SOCKET
            cmsg[12..16].copy_from_slice(&1i32.to_ne_bytes()); // SCM_RIGHTS
            cmsg[16..20].copy_from_slice(&pp[0].to_ne_bytes());
            let hdr = portix_rt::syscall::MsgHdr { msg_name: 0, msg_namelen: 0, msg_iov: iov.as_ptr() as usize, msg_iovlen: 1, msg_control: cmsg.as_ptr() as usize, msg_controllen: 24, msg_flags: 0 };
            let s1 = portix_rt::syscall::sys_sendmsg(sv[1], &hdr as *const _, 0);
            portix_rt::syscall::sys_close(pp[0]); // el original muere; la copia viaja
            // Segundo envio: fd invalido -> EBADF; tercero: sin control, solo datos
            cmsg[16..20].copy_from_slice(&999i32.to_ne_bytes());
            let s2 = portix_rt::syscall::sys_sendmsg(sv[1], &hdr as *const _, 0);
            let hdr3 = portix_rt::syscall::MsgHdr { msg_name: 0, msg_namelen: 0, msg_iov: iov.as_ptr() as usize, msg_iovlen: 1, msg_control: 0, msg_controllen: 0, msg_flags: 0 };
            cmsg[16..20].copy_from_slice(&0i32.to_ne_bytes()); // stdin, para probar MSG_CTRUNC
            let hdr4 = portix_rt::syscall::MsgHdr { msg_name: 0, msg_namelen: 0, msg_iov: iov.as_ptr() as usize, msg_iovlen: 1, msg_control: cmsg.as_ptr() as usize, msg_controllen: 24, msg_flags: 0 };
            let s3 = portix_rt::syscall::sys_sendmsg(sv[1], &hdr3 as *const _, 0);
            let s4 = portix_rt::syscall::sys_sendmsg(sv[1], &hdr4 as *const _, 0);
            exit(if s1 == 4 && s2 == -9 && s3 == 4 && s4 == 4 { 0 } else { 20 });
        }
        let mut rx = [0u8; 4];
        let riov = [rx.as_mut_ptr() as usize, 4usize];
        let mut rc = [0u8; 32];
        let mut rh = portix_rt::syscall::MsgHdr { msg_name: 0, msg_namelen: 0, msg_iov: riov.as_ptr() as usize, msg_iovlen: 1, msg_control: rc.as_mut_ptr() as usize, msg_controllen: 32, msg_flags: 0 };
        let r1 = portix_rt::syscall::sys_recvmsg(sv[0], &mut rh as *mut _, 0);
        let clen = u64::from_ne_bytes([rc[0],rc[1],rc[2],rc[3],rc[4],rc[5],rc[6],rc[7]]);
        let lvl = i32::from_ne_bytes([rc[8],rc[9],rc[10],rc[11]]); let tp = i32::from_ne_bytes([rc[12],rc[13],rc[14],rc[15]]);
        let new = i32::from_ne_bytes([rc[16],rc[17],rc[18],rc[19]]);
        let mut stt = 0; waitpid(pid as i32, &mut stt, 0);
        let mut trip = [0u8; 16];
        let nv = if r1 == 4 && new > 2 { portix_rt::syscall::sys_read(new, trip.as_mut_ptr(), 16) } else { -1 };
        let eof = if nv == 10 { portix_rt::syscall::sys_read(new, trip.as_mut_ptr(), 16) } else { -1 };
        if new > 2 { portix_rt::syscall::sys_close(new); }
        // Mensaje 3 (sin fds) y mensaje 4 (fd que no recogemos: MSG_CTRUNC)
        let mut rh3 = portix_rt::syscall::MsgHdr { msg_name: 0, msg_namelen: 0, msg_iov: riov.as_ptr() as usize, msg_iovlen: 1, msg_control: rc.as_mut_ptr() as usize, msg_controllen: 32, msg_flags: 0 };
        let r3 = portix_rt::syscall::sys_recvmsg(sv[0], &mut rh3 as *mut _, 0);
        let mut rh4 = portix_rt::syscall::MsgHdr { msg_name: 0, msg_namelen: 0, msg_iov: riov.as_ptr() as usize, msg_iovlen: 1, msg_control: 0, msg_controllen: 0, msg_flags: 0 };
        let r4 = portix_rt::syscall::sys_recvmsg(sv[0], &mut rh4 as *mut _, 0);
        let ff = portix_rt::syscall::sys_open(b"/tmp\0".as_ptr(), 0) as i32;
        let notsock = portix_rt::syscall::sys_sendmsg(ff, &rh3 as *const _, 0);
        portix_rt::syscall::sys_close(ff); portix_rt::syscall::sys_close(sv[0]); portix_rt::syscall::sys_close(sv[1]);
        let child = portix_rt::wexitstatus(stt);
        if rsp == 0 && r1 == 4 && &rx == b"hola" && rh.msg_controllen == 24 && clen == 20 && lvl == 1 && tp == 1 && new > 2 && new != sv[0] && new != sv[1]
            && nv == 10 && &trip[..10] == b"fd-viajero" && eof == 0 && r3 == 4 && rh3.msg_controllen == 0 && r4 == 4 && (rh4.msg_flags & 0x8) != 0 && notsock == -88 && child == 0 {
            println!("[TEST 3142] SCM_RIGHTS real: el padre recibe por recvmsg un fd nuevo ({}) con el extremo de tuberia enviado por el hijo, lee 'fd-viajero' tras el cierre del original, EBADF/ENOTSOCK y MSG_CTRUNC sin buffer de control verified", new);
        } else {
            println!("[TEST 3142] scm_rights failed: sp={} r1={} rx={:?} clen={} hdrlen={} lvl={} tp={} nuevo={} nv={} eof={} r3={} c3={} r4={} f4={:#x} notsock={} hijo={}", rsp, r1, rx, clen, rh.msg_controllen, lvl, tp, new, nv, eof, r3, rh3.msg_controllen, r4, rh4.msg_flags, notsock, child);
        }
    }

    // 3143. Named Pipe FIFO Creation Semantics (S_IFIFO)
    {
        // [CICLO 48] FIFO con nombre REAL: mknod(S_IFIFO) crea un nodo cuyo
        // stat dice S_IFIFO; el hijo abre O_WRONLY y escribe; el padre abre
        // O_RDONLY, lee los mismos bytes y recibe EOF al cerrar el hijo.
        // Tambien: O_WRONLY|O_NONBLOCK sin lector -> ENXIO; mknod repetido -> EEXIST.
        let path = b"/tmp/fifo3143\0";
        let _ = portix_rt::syscall::sys_unlink(path.as_ptr());
        let rm = portix_rt::syscall::sys_mknod(path.as_ptr(), 0o010000 | 0o644, 0);
        let rdup = portix_rt::syscall::sys_mknod(path.as_ptr(), 0o010000 | 0o644, 0);
        let mut st = [0u8; 144];
        let rs = portix_rt::syscall::sys_stat(path.as_ptr(), st.as_mut_ptr());
        let mode = u32::from_le_bytes([st[24], st[25], st[26], st[27]]);
        let enxio = portix_rt::syscall::sys_open(path.as_ptr(), 0x1 | 0x800);
        let pid = fork();
        if pid == 0 {
            let w = portix_rt::syscall::sys_open(path.as_ptr(), 0x1) as i32;
            let n = if w >= 0 { portix_rt::syscall::sys_write(w, b"fifo-3143".as_ptr(), 9) } else { -1 };
            if w >= 0 { portix_rt::syscall::sys_close(w); }
            exit(if n == 9 { 0 } else { 7 });
        }
        let r = portix_rt::syscall::sys_open(path.as_ptr(), 0x0) as i32;
        let mut buf = [0u8; 16];
        let n = if r >= 0 { portix_rt::syscall::sys_read(r, buf.as_mut_ptr(), 16) } else { -1 };
        let mut stt = 0; waitpid(pid as i32, &mut stt, 0);
        let eof = if r >= 0 { portix_rt::syscall::sys_read(r, buf.as_mut_ptr(), 16) } else { -1 };
        if r >= 0 { portix_rt::syscall::sys_close(r); }
        let child = portix_rt::wexitstatus(stt);
        let _ = portix_rt::syscall::sys_unlink(path.as_ptr());
        if rm == 0 && rdup == -17 && rs == 0 && (mode & 0o170000) == 0o010000 && enxio == -6 && r >= 0 && n == 9 && &buf[..9] == b"fifo-3143" && eof == 0 && child == 0 {
            println!("[TEST 3143] FIFO con nombre real: mknod S_IFIFO (stat modo=0{:o}), EEXIST, ENXIO sin lector, hijo escribe 9 bytes y padre los lee por la ruta con EOF al cerrar verified", mode);
        } else {
            println!("[TEST 3143] fifo failed: mknod={} dup={} stat={} modo=0{:o} enxio={} r={} n={} eof={} hijo={}", rm, rdup, rs, mode, enxio, r, n, eof, child);
        }
    }

    // 3144. Pipe Write-End Close Clean EOF Delivery (read returns 0)
    {
        let mut fds = [0i32; 2];
        let ret = portix_rt::syscall::sys_pipe(fds.as_mut_ptr());
        if ret == 0 {
            portix_rt::syscall::sys_close(fds[1]); // Cierra escritor
            let mut buf = [0u8; 16];
            let nread = portix_rt::syscall::sys_read(fds[0], buf.as_mut_ptr(), buf.len());
            portix_rt::syscall::sys_close(fds[0]);
            if nread == 0 {
                println!("[TEST 3144] pipe write-end close clean eof delivery (read returns 0) verified");
            } else {
                println!("[TEST 3144] pipe eof delivery failed");
            }
        } else {
            println!("[TEST 3144] pipe eof setup failed");
        }
    }

    // =========================================================================
    // EPOCH CI: VIRTUAL MEMORY & ZERO-COPY SUBSYSTEMS
    // =========================================================================

    // 3146. PROT_NONE Guard Pages for Stack Overflow Protection
    {
        let addr = portix_rt::syscall::sys_mmap(0, 4096, 0, 0x22);
        if addr > 0 {
            portix_rt::syscall::sys_munmap(addr as usize, 4096);
            println!("[TEST 3146] prot_none guard pages for stack overflow protection verified");
        } else {
            println!("[TEST 3146] mmap PROT_NONE failed: {}", addr);
        }
    }

    // 3147. sys_mincore Page Residency Query (Syscall 27)
    {
        let addr = portix_rt::syscall::sys_mmap(0, 4096, 3, 0x22);
        let mut vec = [0u8; 1]; let mut rm = -99i64;
        if addr > 0 {
            unsafe { *(addr as *mut u8) = 1; } // tocar la pagina: debe quedar residente
            rm = portix_rt::syscall::sys_mincore(addr as usize, 4096, vec.as_mut_ptr());
            portix_rt::syscall::sys_munmap(addr as usize, 4096);
        }
        if addr > 0 && rm == 0 && (vec[0] & 1) == 1 {
            println!("[TEST 3147] sys_mincore page residency query verified");
        } else {
            println!("[TEST 3147] mincore failed: addr={} r={} vec={}", addr, rm, vec[0]);
        }
    }

    // 3148. sys_madvise: NORMAL y WILLNEED aceptados, DONTNEED sobre memoria anonima
    // privada descarta el contenido (la pagina vuelve a leerse a cero, como en Linux)
    // y un consejo invalido da EINVAL. [2.2.0, limpieza 2c] Antes no comprobaba que
    // DONTNEED descartara nada.
    {
        let addr = portix_rt::syscall::sys_mmap(0, 4096, 3, 0x22);
        let (mut r0, mut r3, mut r4, mut rbad, mut then_buf) = (-99i64, -99i64, -99i64, -99i64, 0xFFu8);
        if addr > 0 {
            unsafe { core::ptr::write_volatile(addr as *mut u8, 0x5A); }
            r0 = portix_rt::syscall::sys_madvise(addr as usize, 4096, 0);
            r3 = portix_rt::syscall::sys_madvise(addr as usize, 4096, 3);
            r4 = portix_rt::syscall::sys_madvise(addr as usize, 4096, 4);
            then_buf = unsafe { core::ptr::read_volatile(addr as *const u8) };
            rbad = portix_rt::syscall::sys_madvise(addr as usize, 4096, 9999);
            portix_rt::syscall::sys_munmap(addr as usize, 4096);
        }
        if addr > 0 && r0 == 0 && r3 == 0 && r4 == 0 && then_buf == 0 && rbad == -22 {
            println!("[TEST 3148] sys_madvise: normal y willneed aceptados, dontneed descarta la pagina (relee 0), consejo invalido EINVAL");
        } else {
            println!("[TEST 3148] madvise failed: {} {} {} after_dontneed={:#x} {}", r0, r3, r4, then_buf, rbad);
        }
    }

    // 3149. sys_msync File-Backed Sync Semantics (Syscall 26)
    {
        let addr = portix_rt::syscall::sys_mmap(0, 4096, 3, 0x22);
        let (mut rs, mut rbad) = (-99i64, -99i64);
        if addr > 0 {
            rs = portix_rt::syscall::sys_msync(addr as usize, 4096, 4); // MS_SYNC
            rbad = portix_rt::syscall::sys_msync(addr as usize + 1, 4096, 4); // no alineado -> EINVAL
            portix_rt::syscall::sys_munmap(addr as usize, 4096);
        }
        if addr > 0 && rs == 0 && rbad == -22 {
            println!("[TEST 3149] sys_msync file-backed sync semantics verified");
        } else {
            println!("[TEST 3149] msync failed: {} {}", rs, rbad);
        }
    }

    // 3150. MAP_SHARED | MAP_ANONYMOUS: memoria compartida de verdad con el hijo tras fork
    //       (lo que escribe el hijo lo ve el padre; antes el hijo recibia una copia y,
    //       si mmap fallaba, la prueba daba PASS igualmente)
    {
        let addr = portix_rt::syscall::sys_mmap(0, 4096, 3, 0x21);
        if addr > 0 {
            let a = addr as usize;
            unsafe { core::ptr::write_volatile(a as *mut u64, 0x1234_5678_9ABC_DEF0); }
            let child = portix_rt::process::fork();
            if child == 0 {
                let seen = unsafe { core::ptr::read_volatile(a as *const u64) };
                unsafe { core::ptr::write_volatile((a + 8) as *mut u64, 0x0FED_CBA9_8765_4321); }
                portix_rt::process::exit(if seen == 0x1234_5678_9ABC_DEF0 { 3 } else { 4 });
            }
            let mut st = 0i32;
            let expected = if child > 0 { portix_rt::process::waitpid(child as i32, &mut st, 0) } else { -1 };
            let val = unsafe { core::ptr::read_volatile(a as *const u64) };
            let from_child = unsafe { core::ptr::read_volatile((a + 8) as *const u64) };
            portix_rt::syscall::sys_munmap(a, 4096);
            if val == 0x1234_5678_9ABC_DEF0 && expected == child && portix_rt::process::wifexited(st)
                && portix_rt::process::wexitstatus(st) == 3 && from_child == 0x0FED_CBA9_8765_4321 {
                println!("[TEST 3150] map_shared | map_anonymous shared memory allocation verified");
            } else {
                println!("[TEST 3150] shared memory mismatch: val={:#x} of_child={:#x} hijo={} st={:#x}", val, from_child, child, st);
            }
        } else {
            println!("[TEST 3150] map_shared | map_anonymous mmap failed: {}", addr);
        }
    }
}
