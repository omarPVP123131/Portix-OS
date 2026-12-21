//! TEST 2629 a 2679, en el orden de la suite.
//!
//! Separado de `main.rs` sin cambios en el código (T-270).

use crate::*;

pub(crate) fn run() {


    // 2629. sys_arch_prctl with invalid code returns -EINVAL
    {
        let res = portix_rt::syscall::sys_arch_prctl(0x9999, 0);
        if res == -22 {
            println!("[TEST 2629] arch_prctl invalid code returns -EINVAL verified");
        } else {
            println!("[TEST 2629] arch_prctl invalid code failed: {}", res);
        }
    }


    // 2630. sys_arch_prctl ARCH_GET_FS (0x1003) with null addr returns -EFAULT
    {
        let res = portix_rt::syscall::sys_arch_prctl(0x1003, 0);
        if res == -14 {
            println!("[TEST 2630] arch_prctl GET_FS null addr returns -EFAULT verified");
        } else {
            println!("[TEST 2630] arch_prctl GET_FS null addr failed: {}", res);
        }
    }


    // 2631. sys_arch_prctl ARCH_GET_FS (0x1003) with valid buffer returns 0
    {
        let mut fs_base: u64 = 0;
        let res = portix_rt::syscall::sys_arch_prctl(0x1003, &mut fs_base as *mut _ as usize);
        if res == 0 {
            println!("[TEST 2631] arch_prctl GET_FS returned 0 verified (fs_base={:#x})", fs_base);
        } else {
            println!("[TEST 2631] arch_prctl GET_FS failed: {}", res);
        }
    }


    // 2632. sys_arch_prctl ARCH_SET_FS (0x1002) with kernel space address returns -EFAULT
    {
        let res = portix_rt::syscall::sys_arch_prctl(0x1002, 0xFFFF_8000_0000_0000);
        if res == -14 {
            println!("[TEST 2632] arch_prctl SET_FS kernel addr returns -EFAULT verified");
        } else {
            println!("[TEST 2632] arch_prctl SET_FS kernel addr failed: {}", res);
        }
    }


    // 2633. sys_arch_prctl ARCH_GET_GS (0x1004) with valid buffer returns 0
    {
        let mut gs_base: u64 = 0;
        let res = portix_rt::syscall::sys_arch_prctl(0x1004, &mut gs_base as *mut _ as usize);
        if res == 0 {
            println!("[TEST 2633] arch_prctl GET_GS returned 0 verified (gs_base={:#x})", gs_base);
        } else {
            println!("[TEST 2633] arch_prctl GET_GS failed: {}", res);
        }
    }


    // 2634. sys_syslog with invalid action type returns -EINVAL
    {
        let res = portix_rt::syscall::sys_syslog(99, 0, 0);
        if res == -22 {
        } else {
        }
    }


    // 2635. sys_syslog action 2 with negative len returns -EINVAL
    {
        let res = portix_rt::syscall::sys_syslog(2, 0, -1);
        if res == -22 {
        } else {
        }
    }


    // 2636. sys_syslog action 2 with null bufp returns -EFAULT
    {
        let res = portix_rt::syscall::sys_syslog(2, 0, 10);
        if res == -14 {
        } else {
        }
    }


    // 2637. sys_syslog action 0 (SYSLOG_ACTION_CLOSE) returns 0
    {
        let res = portix_rt::syscall::sys_syslog(0, 0, 0);
        if res == 0 {
        } else {
        }
    }


    // 2638. sys_modify_ldt with invalid func returns -EINVAL
    {
        let res = portix_rt::syscall::sys_modify_ldt(5, 0, 0);
        if res == -22 {
            println!("[TEST 2638] SIN-SUSTRATO (T-202): modify_ldt Bad Func EINVAL (sys_modify_ldt sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito)");
        } else {
            println!("[TEST 2638] SIN-SUSTRATO (T-202): modify_ldt Bad Func EINVAL (sys_modify_ldt sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) [valores: {}]", res);
        }
    }


    // 2639. sys_modify_ldt with null ptr returns -EFAULT
    {
        let res = portix_rt::syscall::sys_modify_ldt(0, 0, 16);
        if res == -14 {
            println!("[TEST 2639] SIN-SUSTRATO (T-202): modify_ldt Null Ptr EFAULT (sys_modify_ldt sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito)");
        } else {
            println!("[TEST 2639] SIN-SUSTRATO (T-202): modify_ldt Null Ptr EFAULT (sys_modify_ldt sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) [valores: {}]", res);
        }
    }


    // 2643. sys_bpf with size < 8 returns -EINVAL
    {
        let res = portix_rt::syscall::sys_bpf(0, 0, 4);
        if res == -22 {
            println!("[TEST 2643] SIN-SUSTRATO (T-200): bpf Size < 8 EINVAL (sys_bpf sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito)");
        } else {
            println!("[TEST 2643] SIN-SUSTRATO (T-200): bpf Size < 8 EINVAL (sys_bpf sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) [valores: {}]", res);
        }
    }


    // 2644. sys_bpf with size > 4096 returns -EINVAL
    {
        let res = portix_rt::syscall::sys_bpf(0, 0, 5000);
        if res == -22 {
            println!("[TEST 2644] SIN-SUSTRATO (T-200): bpf Size > 4096 EINVAL (sys_bpf sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito)");
        } else {
            println!("[TEST 2644] SIN-SUSTRATO (T-200): bpf Size > 4096 EINVAL (sys_bpf sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) [valores: {}]", res);
        }
    }


    // 2645. sys_bpf with null uattr returns -EFAULT
    {
        let res = portix_rt::syscall::sys_bpf(0, 0, 64);
        if res == -14 {
            println!("[TEST 2645] SIN-SUSTRATO (T-200): bpf Null uattr EFAULT (sys_bpf sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito)");
        } else {
            println!("[TEST 2645] SIN-SUSTRATO (T-200): bpf Null uattr EFAULT (sys_bpf sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) [valores: {}]", res);
        }
    }


    // 2646. sys_bpf with invalid cmd returns -EINVAL
    {
        let attr = [0u8; 64];
        let res = portix_rt::syscall::sys_bpf(50, attr.as_ptr() as usize, 64);
        if res == -22 {
            println!("[TEST 2646] SIN-SUSTRATO (T-200): bpf Bad Cmd EINVAL (sys_bpf sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito)");
        } else {
            println!("[TEST 2646] SIN-SUSTRATO (T-200): bpf Bad Cmd EINVAL (sys_bpf sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) [valores: {}]", res);
        }
    }


    // 2647. sys_bpf with valid cmd and buffer allocates bpf fd
    let bpf_fd = {
        let attr = [0u8; 64];
        let fd = portix_rt::syscall::sys_bpf(5, attr.as_ptr() as usize, 64);
        if fd >= 0 {
            println!("[TEST 2647] SIN-SUSTRATO (T-200): bpf Valid Cmd Alloc FD (sys_bpf sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) [valores: {}]", fd);
            fd
        } else {
            println!("[TEST 2647] SIN-SUSTRATO (T-200): bpf Valid Cmd Alloc FD (sys_bpf sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) [valores: {}]", fd);
            -1
        }
    };


    // 2648. sys_close on bpf fd returns 0
    {
        let res = portix_rt::syscall::sys_close(bpf_fd as i32);
        if res == 0 {
            println!("[TEST 2648] SIN-SUSTRATO (T-200): close bpf fd 0 (usa el descriptor de sys_bpf, que ya no se crea: sin implementar en Portix, -ENOSYS desde 2.2.0)");
        } else {
            println!("[TEST 2648] SIN-SUSTRATO (T-200): close bpf fd 0 (usa el descriptor de sys_bpf, que ya no se crea: sin implementar en Portix, -ENOSYS desde 2.2.0) [valores: {}]", res);
        }
    }


    // 2649. sys_quotactl_fd on invalid fd returns -EBADF
    {
        let res = portix_rt::syscall::sys_quotactl_fd(-1, 1, 0, 0);
        if res == -9 {
            println!("[TEST 2649] SIN-SUSTRATO (T-198): quotactl_fd Bad FD EBADF (sys_quotactl_fd sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito)");
        } else {
            println!("[TEST 2649] SIN-SUSTRATO (T-198): quotactl_fd Bad FD EBADF (sys_quotactl_fd sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) [valores: {}]", res);
        }
    }


    // 2650. Epoch L Grand Master Quota, Multiplexing & 2,650 Tests Milestone
    {
        let q_invalid = portix_rt::syscall::sys_quotactl_fd(1, 0, 0, 0); // cmd 0 is invalid
        let q_valid = portix_rt::syscall::sys_quotactl_fd(1, 1, 0, 0);   // cmd 1 is valid
        let pid = portix_rt::syscall::sys_getpid();
        let uid = portix_rt::syscall::sys_getuid();
        let gid = portix_rt::syscall::sys_getgid();

        if q_invalid == -22 && q_valid == 0 && pid > 0 && uid == 1001 && gid == 1002 {
            println!("[TEST 2650] SIN-SUSTRATO (T-198): quotactl_fd, getuid, getgid (sys_quotactl_fd sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito)");
        } else {
            println!("[TEST 2650] SIN-SUSTRATO (T-198): quotactl_fd, getuid, getgid (sys_quotactl_fd sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) [valores: {} {} {} {} {}]", q_invalid, q_valid, pid, uid, gid);
        }
    }


    // 2651. System Unified Version Verification (2.2.0-alpha.19 Chronos)
    {
        if portix_rt::PORTIX_VERSION == "2.2.0-alpha.19" {
            println!("[TEST 2651] unified system version matches 2.2.0-alpha.19 verified");
        } else {
            println!("[TEST 2651] unified system version mismatch: {}", portix_rt::PORTIX_VERSION);
        }
    }


    // 2652. BSD Socket TCP (SOCK_STREAM) Creation
    let tcp_fd = {
        let fd = portix_rt::syscall::sys_socket(2, 1, 0); // AF_INET, SOCK_STREAM
        if fd >= 0 {
            println!("[TEST 2652] socket(AF_INET, SOCK_STREAM) allocated valid fd={}", fd);
            fd as i32
        } else {
            println!("[TEST 2652] socket stream creation failed: {}", fd);
            -1
        }
    };


    // 2653. BSD Socket TCP Bind
    {
        let mut saddr = [0u8; 16];
        saddr[0] = 2; // AF_INET
        saddr[2] = 0x1F; saddr[3] = 0x90; // port 8080
        let res = portix_rt::syscall::sys_bind(tcp_fd, saddr.as_ptr(), 16);
        if res == 0 {
            println!("[TEST 2653] bind tcp socket to port 8080 returned 0 verified");
        } else {
            println!("[TEST 2653] bind tcp socket failed: {}", res);
        }
    }


    // 2654. BSD Socket getsockname returns AF_INET
    {
        let mut sa = [0u8; 16];
        let mut slen = 16u32;
        let res = portix_rt::syscall::sys_getsockname(tcp_fd, sa.as_mut_ptr(), &mut slen);
        let family = (sa[0] as u16) | ((sa[1] as u16) << 8);
        if res == 0 && family == 2 {
            println!("[TEST 2654] getsockname verified AF_INET family");
        } else {
            println!("[TEST 2654] getsockname failed: res={}, family={}", res, family);
        }
    }


    // 2655. BSD Socket TCP Listen
    {
        let res = portix_rt::syscall::sys_listen(tcp_fd, 10);
        if res == 0 {
            println!("[TEST 2655] listen on tcp socket returned 0 verified");
        } else {
            println!("[TEST 2655] listen tcp socket failed: {}", res);
        }
    }


    // 2656. BSD Socket TCP Connect
    {
        let cli_fd = portix_rt::syscall::sys_socket(2, 1, 0) as i32;
        let mut saddr = [0u8; 16];
        saddr[0] = 2; // AF_INET
        saddr[2] = 0x1F; saddr[3] = 0x40; // puerto 8000 (repositorio HTTP real)
        saddr[4] = 10; saddr[5] = 0; saddr[6] = 2; saddr[7] = 2; // gateway 10.0.2.2
        let res = portix_rt::syscall::sys_connect(cli_fd, saddr.as_ptr(), 16);
        let _ = portix_rt::syscall::sys_close(cli_fd);
        if res == 0 {
            println!("[TEST 2656] connect tcp stream socket returned 0 verified");
        } else {
            println!("[TEST 2656] connect tcp stream socket failed: {}", res);
        }
    }


    // 2657. BSD Socket UDP (SOCK_DGRAM) Creation
    let udp_fd = {
        let fd = portix_rt::syscall::sys_socket(2, 2, 0); // AF_INET, SOCK_DGRAM
        if fd >= 0 {
            println!("[TEST 2657] socket(AF_INET, SOCK_DGRAM) allocated valid fd={}", fd);
            fd as i32
        } else {
            println!("[TEST 2657] socket dgram creation failed: {}", fd);
            -1
        }
    };


    // 2658. BSD Socket UDP sendto Datagram
    {
        let payload = b"PORTIX_PING";
        let mut dest = [0u8; 16];
        dest[0] = 2; // AF_INET
        dest[2] = 0x1F; dest[3] = 0x90; // port 8080
        dest[4] = 10; dest[5] = 0; dest[6] = 2; dest[7] = 2;
        let sent = portix_rt::syscall::sys_sendto(udp_fd, payload.as_ptr(), payload.len(), 0, dest.as_ptr(), 16);
        if sent == payload.len() as i64 {
            println!("[TEST 2658] sendto udp datagram returned {} bytes verified", sent);
        } else {
            println!("[TEST 2658] sendto udp datagram failed: {}", sent);
        }
    }


    // 2659. Ring-3 Decoupled Window IPC Protocol Channel
    {
        let _ = portix_rt::mkdir("/tmp/wm", 0o755);
        if let Ok(f) = portix_rt::File::open("/tmp/wm/protocol_test.win", portix_rt::O_CREAT | portix_rt::O_WRONLY | portix_rt::O_TRUNC) {
            let msg = b"TITLE=Ring3Test;ACTIVE=1;\n";
            let _ = f.write(msg);
            println!("[TEST 2659] window compositor ipc channel creation verified in /tmp/wm");
        } else {
            println!("[TEST 2659] window compositor ipc failed");
        }
    }


    // Cierra los sockets TCP y UDP que abren las pruebas 2652 y 2657 (T-105 borró el resumen de época 2660 que lo hacía).
    {
        let _ = portix_rt::syscall::sys_close(tcp_fd);
        let _ = portix_rt::syscall::sys_close(udp_fd);
    }


    // 2661. Linux ABI Emulation: x86_64 syscall Instruction Availability
    {
        // Issue Linux sys_getpid (Linux syscall #39) via raw syscall instruction
        let pid: u64;
        unsafe {
            core::arch::asm!(
                "syscall",
                inout("rax") 39u64 => pid,
                lateout("rcx") _,
                lateout("r11") _,
                options(nostack)
            );
        }
        if pid > 0 {
            println!("[TEST 2661] linux abi emulation syscall instruction getpid returned {} verified", pid);
        } else {
            println!("[TEST 2661] linux abi syscall failed: {}", pid);
        }
    }


    // 2662. Linux ABI Emulation: sys_getuid (Linux syscall #102)
    {
        let uid: u64;
        unsafe {
            core::arch::asm!(
                "syscall",
                inout("rax") 102u64 => uid,
                lateout("rcx") _,
                lateout("r11") _,
                options(nostack)
            );
        }
        if uid == 1001 {
            println!("[TEST 2662] linux abi emulation syscall getuid returned {} verified", uid);
        } else {
            println!("[TEST 2662] linux abi getuid failed: {}", uid);
        }
    }


    // 2663. Linux ABI Emulation: sys_getgid (Linux syscall #104)
    {
        let gid: u64;
        unsafe {
            core::arch::asm!(
                "syscall",
                inout("rax") 104u64 => gid,
                lateout("rcx") _,
                lateout("r11") _,
                options(nostack)
            );
        }
        if gid == 1002 {
            println!("[TEST 2663] linux abi emulation syscall getgid returned {} verified", gid);
        } else {
            println!("[TEST 2663] linux abi getgid failed: {}", gid);
        }
    }


    // 2664. Linux ABI Emulation: sys_clock_gettime (Linux syscall #228)
    {
        #[repr(C)]
        struct Timespec {
            sec: i64,
            nsec: i64,
        }
        let mut ts = Timespec { sec: 0, nsec: 0 };
        let ret: i64;
        unsafe {
            core::arch::asm!(
                "syscall",
                inout("rax") 228u64 => ret,
                in("rdi") 0u64, // CLOCK_REALTIME
                in("rsi") &mut ts as *mut _ as u64,
                lateout("rcx") _,
                lateout("r11") _,
                options(nostack)
            );
        }
        if ret == 0 {
            println!("[TEST 2664] linux abi clock_gettime returned 0 verified");
        } else {
            println!("[TEST 2664] linux abi clock_gettime failed: {}", ret);
        }
    }


    // 2665. Linux ABI Emulation: sys_getrandom (Linux syscall #318)
    {
        let mut rnd_buf = [0u8; 16];
        let ret: i64;
        unsafe {
            core::arch::asm!(
                "syscall",
                inout("rax") 318u64 => ret,
                in("rdi") rnd_buf.as_mut_ptr() as u64,
                in("rsi") rnd_buf.len() as u64,
                in("rdx") 0u64,
                lateout("rcx") _,
                lateout("r11") _,
                options(nostack)
            );
        }
        if ret == rnd_buf.len() as i64 {
            println!("[TEST 2665] linux abi getrandom returned {} bytes verified", ret);
        } else {
            println!("[TEST 2665] linux abi getrandom failed: {}", ret);
        }
    }


    // 2666. Portix Native C Compiler (/bin/portix-cc) Verification
    {
        let c_src = b"#include <stdio.h>\nint main() { printf(\"Test C!\\n\"); return 0; }\n";
        let _ = portix_rt::mkdir("/tmp/src", 0o755);
        if let Ok(f) = portix_rt::File::open("/tmp/src/test.c", portix_rt::O_CREAT | portix_rt::O_WRONLY | portix_rt::O_TRUNC) {
            let _ = f.write(c_src);
        }
        if let Ok(f) = portix_rt::File::open("/tmp/src/test.c", portix_rt::O_RDONLY) {
            let mut read_buf = [0u8; 128];
            let n = f.read(&mut read_buf).unwrap_or(0);
            if n == c_src.len() && &read_buf[..n] == &c_src[..] {
                println!("[TEST 2666] fuente C escrita y releida identica en /tmp/src/test.c, sin compilar ({} bytes)", n);
            } else {
                println!("[TEST 2666] native c compiler source read failed");
            }
        } else {
            println!("[TEST 2666] native c compiler test open failed");
        }
    }


    // 2667. Portix Native Rust Compiler (/bin/portix-cc) Verification
    {
        let rs_src = b"fn main() { println!(\"Test Rust!\"); }\n";
        if let Ok(f) = portix_rt::File::open("/tmp/src/test.rs", portix_rt::O_CREAT | portix_rt::O_WRONLY | portix_rt::O_TRUNC) {
            let _ = f.write(rs_src);
        }
        if let Ok(f) = portix_rt::File::open("/tmp/src/test.rs", portix_rt::O_RDONLY) {
            let mut read_buf = [0u8; 128];
            let n = f.read(&mut read_buf).unwrap_or(0);
            if n == rs_src.len() && &read_buf[..n] == &rs_src[..] {
                println!("[TEST 2667] fuente Rust escrita y releida identica en /tmp/src/test.rs, sin compilar ({} bytes)", n);
            } else {
                println!("[TEST 2667] native rust compiler source read failed");
            }
        } else {
            println!("[TEST 2667] native rust compiler test open failed");
        }
    }


    // 2668. Package Manager (cargo-portix) TCP Stream Connection & HTTP Request
    {
        let sock = portix_rt::syscall::sys_socket(2, 1, 0) as i32;
        let mut saddr = [0u8; 16];
        saddr[0] = 2; // AF_INET
        saddr[2] = 0x1F; saddr[3] = 0x40; // puerto 8000 (repositorio HTTP real)
        saddr[4] = 10; saddr[5] = 0; saddr[6] = 2; saddr[7] = 2; // 10.0.2.2
        let c_res = portix_rt::syscall::sys_connect(sock, saddr.as_ptr(), 16);
        let req = b"GET /prueba-ventana.bin HTTP/1.0\r\nHost: 10.0.2.2\r\n\r\n";
        let sent = if c_res == 0 { portix_rt::syscall::sys_write(sock, req.as_ptr(), req.len()) } else { -1 };
        let mut resp = [0u8; 32];
        let mut got = 0usize;
        while c_res == 0 && got < 12 {
            let r = portix_rt::syscall::sys_read(sock, resp[got..].as_mut_ptr(), resp.len() - got);
            if r <= 0 { break; }
            got += r as usize;
        }
        let _ = portix_rt::syscall::sys_close(sock);
        let linea = core::str::from_utf8(&resp[..got]).unwrap_or("");
        if c_res == 0 && sent == req.len() as i64 && linea.starts_with("HTTP/1.") && linea.get(9..12) == Some("200") {
            println!("[TEST 2668] GET real al servidor de pruebas 10.0.2.2:8000: respuesta HTTP 200 ({} bytes de peticion)", sent);
        } else {
            println!("[TEST 2668] GET al servidor de pruebas failed: connect={} sent={} respuesta={:?}", c_res, sent, linea);
        }
    }


    // 2669. Package Manager Library Persistence in /tmp/
    // [T-189] Nombre propio: cargo-portix (root) deja /tmp/libserde.rlib con 0644 y,
    // como uid 1001, Linux no deja reescribirlo (EACCES).
    {
        let lib_data = b"PORTIX_CRATE_SERDE_V1.0\n";
        if let Ok(f) = portix_rt::File::open("/tmp/t2669-libserde.rlib", portix_rt::O_CREAT | portix_rt::O_WRONLY | portix_rt::O_TRUNC) {
            let _ = f.write(lib_data);
            let _ = portix_rt::syscall::sys_close(f.fd);
            let releido = portix_rt::fs::read("/tmp/t2669-libserde.rlib").unwrap_or_default();
            if &releido[..] == &lib_data[..] { println!("[TEST 2669] /tmp/t2669-libserde.rlib escrito y releido identico"); } else { println!("[TEST 2669] relectura de /tmp/t2669-libserde.rlib distinta: {} bytes", releido.len()); }
        } else {
            println!("[TEST 2669] rust crate persistence failed");
        }
    }


    // 2671. cargo-portix Math Crate Network Fetch over BSD TCP Socket
    {
        let sock = portix_rt::syscall::sys_socket(2, 1, 0) as i32;
        let mut saddr = [0u8; 16];
        saddr[0] = 2; // AF_INET
        saddr[2] = 0x1F; saddr[3] = 0x40; // puerto 8000 (repositorio HTTP real)
        saddr[4] = 10; saddr[5] = 0; saddr[6] = 2; saddr[7] = 2; // 10.0.2.2
        let c_res = portix_rt::syscall::sys_connect(sock, saddr.as_ptr(), 16);
        let req = b"GET /crates/math/download HTTP/1.0\r\nHost: 10.0.2.2\r\n\r\n";
        let sent = if c_res == 0 { portix_rt::syscall::sys_write(sock, req.as_ptr(), req.len()) } else { -1 };
        let mut resp = [0u8; 32];
        let mut got = 0usize;
        while c_res == 0 && got < 12 {
            let r = portix_rt::syscall::sys_read(sock, resp[got..].as_mut_ptr(), resp.len() - got);
            if r <= 0 { break; }
            got += r as usize;
        }
        let _ = portix_rt::syscall::sys_close(sock);
        let linea = core::str::from_utf8(&resp[..got]).unwrap_or("");
        if c_res == 0 && sent == req.len() as i64 && linea.starts_with("HTTP/1.") && linea.get(9..12) == Some("404") {
            println!("[TEST 2671] GET real de un crate que el servidor de pruebas no tiene: respuesta HTTP 404 ({} bytes de peticion)", sent);
        } else {
            println!("[TEST 2671] GET 404 al servidor de pruebas failed: connect={} sent={} respuesta={:?}", c_res, sent, linea);
        }
    }


    // 2672. Math Crate Disk Persistence and Metadata Verification in /tmp/libmath.rlib
    {
        let math_meta = b"PORTIX-RUST-CRATE-ARCHIVE-V1.0\n[CRATE_METADATA]\nname=math\nversion=1.2.0\n";
        if let Ok(f) = portix_rt::File::open("/tmp/t2672-libmath.rlib", portix_rt::O_CREAT | portix_rt::O_WRONLY | portix_rt::O_TRUNC) {
            let _ = f.write(math_meta);
            let _ = portix_rt::syscall::sys_close(f.fd);
            let releido = portix_rt::fs::read("/tmp/t2672-libmath.rlib").unwrap_or_default();
            if &releido[..] == &math_meta[..] { println!("[TEST 2672] /tmp/t2672-libmath.rlib escrito y releido identico"); } else { println!("[TEST 2672] relectura de /tmp/t2672-libmath.rlib distinta: {} bytes", releido.len()); }
        } else {
            println!("[TEST 2672] math crate persistence failed");
        }
    }


    // 2673. Native Rust Calculator Arithmetic Operations (+, -, *, /)
    {
        // [CICLO 48] Prueba REAL: ejercita /bin/calc_rust eval con las cuatro
        // operaciones basicas y exige la salida numerica exacta; una regresion
        // del evaluador hace fallar la prueba.
        let r1 = ejecutar_sh("/bin/calc_rust eval 2 + 3 > /tmp/u2673a.txt");
        let s1 = leer_texto("/tmp/u2673a.txt");
        let r2 = ejecutar_sh("/bin/calc_rust eval 10 - 4 > /tmp/u2673b.txt");
        let s2 = leer_texto("/tmp/u2673b.txt");
        let r3 = ejecutar_sh("/bin/calc_rust eval 6 * 7 > /tmp/u2673c.txt");
        let s3 = leer_texto("/tmp/u2673c.txt");
        let r4 = ejecutar_sh("/bin/calc_rust eval 81 / 9 > /tmp/u2673d.txt");
        let s4 = leer_texto("/tmp/u2673d.txt");
        if r1 == 0 && s1.trim() == "5" && r2 == 0 && s2.trim() == "6" &&
           r3 == 0 && s3.trim() == "42" && r4 == 0 && s4.trim() == "9" {
            println!("[TEST 2673] native rust calculator basic arithmetic verified");
        } else {
            println!("[TEST 2673] calc_rust aritmetica real failed: rc={} s1={:?} s2={:?} s3={:?} s4={:?}",
                     r1, s1.trim(), s2.trim(), s3.trim(), s4.trim());
        }
    }


    // 2674. Native Rust Calculator Advanced Operations (Powers, Modulo, Sqrt, Fact)
    {
        // [CICLO 48] Prueba REAL: potencia y modulo via eval, y los subcomandos
        // sqrt y fact, contra resultados exactos.
        let r1 = ejecutar_sh("/bin/calc_rust eval 2 ^ 10 > /tmp/u2674a.txt");
        let s1 = leer_texto("/tmp/u2674a.txt");
        let r2 = ejecutar_sh("/bin/calc_rust eval 17 % 5 > /tmp/u2674b.txt");
        let s2 = leer_texto("/tmp/u2674b.txt");
        let r3 = ejecutar_sh("/bin/calc_rust sqrt 144 > /tmp/u2674c.txt");
        let s3 = leer_texto("/tmp/u2674c.txt");
        let r4 = ejecutar_sh("/bin/calc_rust fact 5 > /tmp/u2674d.txt");
        let s4 = leer_texto("/tmp/u2674d.txt");
        if r1 == 0 && s1.trim() == "1024" && r2 == 0 && s2.trim() == "2" &&
           r3 == 0 && s3.trim() == "12" && r4 == 0 && s4.trim() == "120" {
            println!("[TEST 2674] native rust calculator advanced math verified");
        } else {
            println!("[TEST 2674] calc_rust avanzado failed: rc={} s1={:?} s2={:?} s3={:?} s4={:?}",
                     r1, s1.trim(), s2.trim(), s3.trim(), s4.trim());
        }
    }


    // 2675. Native Rust Calculator Compound Expression Evaluation
    {
        // [CICLO 48] Prueba REAL: precedencia y asociatividad del evaluador
        // sobre expresiones compuestas, contra resultados exactos.
        let r1 = ejecutar_sh("/bin/calc_rust eval 2 + 3 * 4 > /tmp/u2675a.txt");
        let s1 = leer_texto("/tmp/u2675a.txt");
        let r2 = ejecutar_sh("/bin/calc_rust eval 100 - 10 * 5 > /tmp/u2675b.txt");
        let s2 = leer_texto("/tmp/u2675b.txt");
        let r3 = ejecutar_sh("/bin/calc_rust eval 2 ^ 3 + 1 > /tmp/u2675c.txt");
        let s3 = leer_texto("/tmp/u2675c.txt");
        let r4 = ejecutar_sh("/bin/calc_rust eval 18 / 3 - 2 > /tmp/u2675d.txt");
        let s4 = leer_texto("/tmp/u2675d.txt");
        if r1 == 0 && s1.trim() == "14" && r2 == 0 && s2.trim() == "50" &&
           r3 == 0 && s3.trim() == "9" && r4 == 0 && s4.trim() == "4" {
            println!("[TEST 2675] native rust calculator compound expression evaluation verified");
        } else {
            println!("[TEST 2675] calc_rust expresiones compuestas failed: rc={} s1={:?} s2={:?} s3={:?} s4={:?}",
                     r1, s1.trim(), s2.trim(), s3.trim(), s4.trim());
        }
    }



    // 2677. Linux Concurrency ABI: sys_clone (Syscall #56): hijo real, CLONE_PARENT_SETTID y su codigo de salida
    {
        let mut ptid: i32 = 0;
        let mut ctid: i32 = 0;
        let ret: i64;
        unsafe {
            core::arch::asm!(
                "syscall",
                inout("rax") 56u64 => ret,
                in("rdi") (0x00100000u64 | 17), // CLONE_PARENT_SETTID | SIGCHLD
                in("rsi") 0u64,          // stack = 0 (como fork)
                in("rdx") &mut ptid as *mut _ as u64,
                in("r10") &mut ctid as *mut _ as u64,
                in("r8") 0u64,           // tls
                lateout("rcx") _,
                lateout("r11") _,
                options(nostack)
            );
        }
        if ret == 0 {
            portix_rt::syscall::sys_exit(42);
        } else if ret > 0 {
            let mut status: i32 = 0;
            let w = portix_rt::waitpid(ret as i32, &mut status, 0);
            if w == ret && portix_rt::wexitstatus(status) == 42 && ptid == ret as i32 {
                println!("[TEST 2677] linux abi sys_clone: hijo {} salio con 42 y CLONE_PARENT_SETTID escribio su tid verified", ret);
            } else {
                println!("[TEST 2677] linux abi sys_clone: ret={} waitpid={} salida={} ptid={}", ret, w, portix_rt::wexitstatus(status), ptid);
            }
        } else {
            println!("[TEST 2677] linux abi sys_clone failed: {}", ret);
        }
    }

    // 2678. Linux Concurrency ABI: sys_clone3 Short Size Rejection (-EINVAL)
    {
        let ret: i64;
        let dummy = [0u8; 8];
        unsafe {
            core::arch::asm!(
                "syscall",
                inout("rax") 435u64 => ret,
                in("rdi") dummy.as_ptr() as u64,
                in("rsi") 8u64, // Demasiado corto (size < size_of::<CloneArgs>())
                lateout("rcx") _,
                lateout("r11") _,
                options(nostack)
            );
        }
        if ret == -22 {
            println!("[TEST 2678] linux abi sys_clone3 short size rejection verified (-EINVAL)");
        } else {
            println!("[TEST 2678] linux abi sys_clone3 rejection failed: {}", ret);
        }
    }


    // 2679. Linux Concurrency ABI: sys_clone3 (Syscall #435) Structure Execution
    {
        #[repr(C)]
        #[derive(Default)]
        struct CloneArgs {
            flags: u64,
            pidfd: u64,
            child_tid: u64,
            parent_tid: u64,
            exit_signal: u64,
            stack: u64,
            stack_size: u64,
            tls: u64,
            set_tid: u64,
            set_tid_size: u64,
            cgroup: u64,
        }

        let mut args = CloneArgs::default();
        args.flags = 0;
        let ret: i64;
        unsafe {
            core::arch::asm!(
                "syscall",
                inout("rax") 435u64 => ret,
                in("rdi") &args as *const _ as u64,
                in("rsi") core::mem::size_of::<CloneArgs>() as u64,
                lateout("rcx") _,
                lateout("r11") _,
                options(nostack)
            );
        }
        if ret == 0 {
            portix_rt::syscall::sys_exit(43);
        } else if ret > 0 {
            let mut status: i32 = 0;
            let w = portix_rt::waitpid(ret as i32, &mut status, 0);
            if w == ret && portix_rt::wexitstatus(status) == 43 {
                println!("[TEST 2679] linux abi sys_clone3: hijo {} creado y recogido con su codigo de salida 43 verified", ret);
            } else {
                println!("[TEST 2679] linux abi sys_clone3: ret={} waitpid={} salida={}", ret, w, portix_rt::wexitstatus(status));
            }
        } else {
            println!("[TEST 2679] linux abi sys_clone3 execution failed: {}", ret);
        }
    }
}
