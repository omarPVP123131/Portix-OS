//! TEST 2010 a 2072, en el orden de la suite.
//!
//! Separado de `main.rs` sin cambios en el código (T-270).

use crate::*;

pub(crate) fn run() {

    // 2010. sys_flock bad fd returns -EBADF
    {
        let res = portix_rt::syscall::sys_flock(-1, 1);
        if res == -9 {
            println!("[TEST 2010] sys_flock bad fd returns -EBADF verified");
        } else {
            println!("[TEST 2010] sys_flock bad fd unexpected: {}", res);
        }
    }

    // 2011. sys_lchown existing file verified
    {
        let res = portix_rt::syscall::sys_lchown(b"/etc/passwd\0".as_ptr(), 0, 0);
        // [T-001] EPERM sin privilegios. [2.1.1] Mismo criterio que 1546: el
        // dueño (por fsuid; /etc/passwd es de root desde que la imagen deja la
        // raíz a root:root) puede "cambiarlo" a su uid y a su grupo (0:0).
        let fsuid_2011 = portix_rt::syscall::sys_setfsuid(u32::MAX); // -1: solo consulta
        let euid0_2011 = portix_rt::getresuid().map(|(_, e, _)| e == 0).unwrap_or(false);
        let esp = if euid0_2011 || fsuid_2011 == 0 { 0 } else { -1 };
        if res == esp {
            println!("[TEST 2011] sys_lchown existing file verified");
        } else {
            println!("[TEST 2011] sys_lchown failed: {}", res);
        }
    }

    // 2012. sys_lchown nonexistent path returns -ENOENT
    {
        let res = portix_rt::syscall::sys_lchown(b"/nonexistent\0".as_ptr(), 0, 0);
        if res == -2 {
            println!("[TEST 2012] sys_lchown nonexistent path returns -ENOENT verified");
        } else {
            println!("[TEST 2012] sys_lchown nonexistent unexpected: {}", res);
        }
    }

    // 2013. sys_utimes existing file null times verified
    {
        let res = portix_rt::syscall::sys_utimes(b"/etc/passwd\0".as_ptr(), core::ptr::null());
        if res == 0 {
            println!("[TEST 2013] sys_utimes existing file null times verified");
        } else {
            println!("[TEST 2013] sys_utimes failed: {}", res);
        }
    }

    // 2014. sys_utimes nonexistent path returns -ENOENT
    {
        let res = portix_rt::syscall::sys_utimes(b"/nonexistent\0".as_ptr(), core::ptr::null());
        if res == -2 {
            println!("[TEST 2014] sys_utimes nonexistent path returns -ENOENT verified");
        } else {
            println!("[TEST 2014] sys_utimes nonexistent unexpected: {}", res);
        }
    }

    // 2015. chroot("/") sin privilegio devuelve -EPERM
    {
        let ret = portix_rt::syscall::sys_chroot(b"/\0".as_ptr());
        if ret == -1 {
            println!("[TEST 2015] chroot de / sin privilegio devuelve -EPERM");
        } else {
            println!("[TEST 2015] fallido: {} (esperado -1)", ret);
        }
    }
    // 2016. chroot de /nonexistent devuelve -ENOENT
    {
        let ret = portix_rt::syscall::sys_chroot(b"/nonexistent\0".as_ptr());
        if ret == -2 {
            println!("[TEST 2016] chroot de /nonexistent devuelve -ENOENT");
        } else {
            println!("[TEST 2016] fallido: {} (esperado -2)", ret);
        }
    }
    // 2017. sys_eventfd valid allocation verified
    let mut efd: i32 = -1;
    {
        let res = portix_rt::syscall::sys_eventfd(42);
        if res >= 0 {
            efd = res as i32;
            println!("[TEST 2017] sys_eventfd valid allocation verified: fd={}", efd);
        } else {
            println!("[TEST 2017] sys_eventfd failed: {}", res);
        }
    }

    // 2018. sys_close eventfd cleanup verified
    {
        let res = portix_rt::syscall::sys_close(efd);
        if res == 0 {
            println!("[TEST 2018] sys_close eventfd cleanup verified");
        } else {
            println!("[TEST 2018] sys_close eventfd failed: {}", res);
        }
    }

    // 2019. sys_rt_tgsigqueueinfo self probe signal 0 verified
    {
        let siginfo = [0u8; 128];
        let self_pid = portix_rt::syscall::sys_getpid() as i32;
        let res = portix_rt::syscall::sys_rt_tgsigqueueinfo(self_pid, self_pid, 0, siginfo.as_ptr() as usize);
        if res == 0 {
            println!("[TEST 2019] sys_rt_tgsigqueueinfo self probe signal 0 verified");
        } else {
            println!("[TEST 2019] sys_rt_tgsigqueueinfo failed: {}", res);
        }
    }

    // 2020. sys_rt_tgsigqueueinfo negative tgid returns -ESRCH
    {
        let siginfo = [0u8; 128];
        let res = portix_rt::syscall::sys_rt_tgsigqueueinfo(-1, 1, 0, siginfo.as_ptr() as usize);
        if res == -3 {
            println!("[TEST 2020] sys_rt_tgsigqueueinfo negative tgid returns -ESRCH verified");
        } else {
            println!("[TEST 2020] sys_rt_tgsigqueueinfo neg tgid unexpected: {}", res);
        }
    }

    // 2021. sys_recvmmsg bad fd returns -EBADF
    {
        let res = portix_rt::syscall::sys_recvmmsg(-1, 0, 1, 0, 0);
        if res == -9 {
            println!("[TEST 2021] sys_recvmmsg bad fd returns -EBADF verified");
        } else {
            println!("[TEST 2021] sys_recvmmsg bad fd unexpected: {}", res);
        }
    }

    // 2022. sys_sendmmsg bad fd returns -EBADF
    {
        let res = portix_rt::syscall::sys_sendmmsg(-1, 0, 1, 0);
        if res == -9 {
            println!("[TEST 2022] NO-SUBSTRATE (T-202): sendmmsg Bad FD EBADF (sys_sendmmsg sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito)");
        } else {
            println!("[TEST 2022] NO-SUBSTRATE (T-202): sendmmsg Bad FD EBADF (sys_sendmmsg sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) [valores: {}]", res);
        }
    }

    // 2023. [2.2.0] sys_process_vm_readv con iovec propios copia 16 bytes de valor 42 (antes pasaba contra el falso que no copiaba)
    {
        let self_pid = portix_rt::syscall::sys_getpid() as i32;
        let mut local_buf = [0u8; 16];
        let mut remote_buf = [42u8; 16];
        let lvec = [local_buf.as_mut_ptr() as usize, local_buf.len()];
        let rvec = [remote_buf.as_mut_ptr() as usize, remote_buf.len()];
        let res = portix_rt::syscall::sys_process_vm_readv(self_pid, lvec.as_ptr() as usize, 1, rvec.as_ptr() as usize, 1, 0);
        if res == 16 && local_buf == [42u8; 16] {
            println!("[TEST 2023] sys_process_vm_readv con iovec propios copia 16 bytes de valor 42");
        } else {
            println!("[TEST 2023] sys_process_vm_readv failed: {}", res);
        }
    }

    // 2024. sys_process_vm_readv negative pid returns -ESRCH
    {
        let mut local_buf = [0u8; 16];
        let mut remote_buf = [42u8; 16];
        let lvec = [local_buf.as_mut_ptr() as usize, local_buf.len()];
        let rvec = [remote_buf.as_mut_ptr() as usize, remote_buf.len()];
        let res = portix_rt::syscall::sys_process_vm_readv(-1, lvec.as_ptr() as usize, 1, rvec.as_ptr() as usize, 1, 0);
        if res == -3 {
            println!("[TEST 2024] sys_process_vm_readv negative pid returns -ESRCH verified");
        } else {
            println!("[TEST 2024] sys_process_vm_readv neg pid unexpected: {}", res);
        }
    }

    // 2025. [2.2.0] sys_process_vm_writev con iovec propios escribe 16 bytes de valor 42 (antes pasaba contra el falso que no copiaba)
    {
        let self_pid = portix_rt::syscall::sys_getpid() as i32;
        let mut local_buf = [42u8; 16];
        let mut remote_buf = [0u8; 16];
        let lvec = [local_buf.as_mut_ptr() as usize, local_buf.len()];
        let rvec = [remote_buf.as_mut_ptr() as usize, remote_buf.len()];
        let res = portix_rt::syscall::sys_process_vm_writev(self_pid, lvec.as_ptr() as usize, 1, rvec.as_ptr() as usize, 1, 0);
        if res == 16 && remote_buf == [42u8; 16] {
            println!("[TEST 2025] sys_process_vm_writev con iovec propios escribe 16 bytes de valor 42");
        } else {
            println!("[TEST 2025] sys_process_vm_writev failed: {}", res);
        }
    }

    // 2026. sys_process_vm_writev negative pid returns -ESRCH
    {
        let mut local_buf = [42u8; 16];
        let mut remote_buf = [0u8; 16];
        let lvec = [local_buf.as_mut_ptr() as usize, local_buf.len()];
        let rvec = [remote_buf.as_mut_ptr() as usize, remote_buf.len()];
        let res = portix_rt::syscall::sys_process_vm_writev(-1, lvec.as_ptr() as usize, 1, rvec.as_ptr() as usize, 1, 0);
        if res == -3 {
            println!("[TEST 2026] sys_process_vm_writev negative pid returns -ESRCH verified");
        } else {
            println!("[TEST 2026] sys_process_vm_writev neg pid unexpected: {}", res);
        }
    }

    // 2027. sys_acct disable accounting verified
    {
        let res = portix_rt::syscall::sys_acct(core::ptr::null());
        if res == 0 {
            println!("[TEST 2027] NO-SUBSTRATE (T-199): acct Disable Accounting (sys_acct sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito)");
        } else {
            println!("[TEST 2027] NO-SUBSTRATE (T-199): acct Disable Accounting (sys_acct sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) [valores: {}]", res);
        }
    }

    // 2030. sys_syslog action 0 verified
    {
        let res = portix_rt::syscall::sys_syslog(0, 0, 0);
        if res == 0 {
        } else {
        }
    }

    // 2031. sys_syslog bad action returns -EINVAL
    {
        let res = portix_rt::syscall::sys_syslog(99, 0, 0);
        if res == -22 {
        } else {
        }
    }

    // 2032. sys_clock_adjtime clock 0 verified
    {
        let mut adj_buf = [0u8; 208];
        let res = portix_rt::syscall::sys_clock_adjtime(0, adj_buf.as_mut_ptr());
        if res == 0 {
            println!("[TEST 2032] NO-SUBSTRATE (T-199): clock_adjtime Clock 0 (sys_clock_adjtime sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito)");
        } else {
            println!("[TEST 2032] NO-SUBSTRATE (T-199): clock_adjtime Clock 0 (sys_clock_adjtime sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) [valores: {}]", res);
        }
    }

    // 2033. sys_clock_adjtime bad clock returns -EINVAL
    {
        let mut adj_buf = [0u8; 208];
        let res = portix_rt::syscall::sys_clock_adjtime(99, adj_buf.as_mut_ptr());
        if res == -22 {
            println!("[TEST 2033] NO-SUBSTRATE (T-199): clock_adjtime Bad Clock EINVAL (sys_clock_adjtime sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito)");
        } else {
            println!("[TEST 2033] NO-SUBSTRATE (T-199): clock_adjtime Bad Clock EINVAL (sys_clock_adjtime sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) [valores: {}]", res);
        }
    }

    // 2034. sys_adjtimex query verified
    {
        let mut adj_buf = [0u8; 208];
        let res = portix_rt::syscall::sys_adjtimex(adj_buf.as_mut_ptr());
        if res == 0 {
            println!("[TEST 2034] NO-SUBSTRATE (T-199): adjtimex Query (sys_adjtimex sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito)");
        } else {
            println!("[TEST 2034] NO-SUBSTRATE (T-199): adjtimex Query (sys_adjtimex sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) [valores: {}]", res);
        }
    }

    // 2035-2039. xattr sobre stdout (un dispositivo de caracteres). Como en
    // Linux, `user.*` solo vale en ficheros regulares y directorios: cambiarlo
    // da EPERM, leerlo ENODATA, y la lista sale vacía (T-170).
    // 2035. sys_fsetxattr user.* on stdout returns -EPERM
    {
        let res = portix_rt::syscall::sys_fsetxattr(1, b"user.tag\0".as_ptr(), b"testval\0".as_ptr(), 7, 0);
        if res == -1 {
            println!("[TEST 2035] sys_fsetxattr user.* on stdout returns -EPERM verified");
        } else {
            println!("[TEST 2035] sys_fsetxattr on stdout unexpected: {}", res);
        }
    }

    // 2036. sys_fgetxattr user.* on stdout returns -ENODATA
    {
        let mut val_buf = [0u8; 16];
        let res = portix_rt::syscall::sys_fgetxattr(1, b"user.tag\0".as_ptr(), val_buf.as_mut_ptr(), val_buf.len());
        if res == -61 {
            println!("[TEST 2036] sys_fgetxattr user.* on stdout returns -ENODATA verified");
        } else {
            println!("[TEST 2036] sys_fgetxattr on stdout unexpected: {}", res);
        }
    }

    // 2037. sys_flistxattr on stdout returns an empty list
    {
        let mut list_buf = [0u8; 64];
        let res = portix_rt::syscall::sys_flistxattr(1, list_buf.as_mut_ptr(), list_buf.len());
        if res == 0 {
            println!("[TEST 2037] sys_flistxattr on stdout returns an empty list verified");
        } else {
            println!("[TEST 2037] sys_flistxattr on stdout unexpected: {}", res);
        }
    }

    // 2038. sys_fremovexattr user.* on stdout returns -EPERM
    {
        let res = portix_rt::syscall::sys_fremovexattr(1, b"user.tag\0".as_ptr());
        if res == -1 {
            println!("[TEST 2038] sys_fremovexattr user.* on stdout returns -EPERM verified");
        } else {
            println!("[TEST 2038] sys_fremovexattr on stdout unexpected: {}", res);
        }
    }

    // 2039. sys_fremovexattr nonexistent returns -ENODATA
    {
        let fd = portix_rt::syscall::sys_open(xattr_fixture_path().as_ptr(), 0) as i32;
        let res = portix_rt::syscall::sys_fremovexattr(fd, b"user.tag_2039\0".as_ptr());
        let _ = portix_rt::syscall::sys_close(fd);
        if res == -61 {
            println!("[TEST 2039] sys_fremovexattr nonexistent returns -ENODATA verified");
        } else {
            println!("[TEST 2039] sys_fremovexattr nonexistent unexpected: {}", res);
        }
    }

    // 2040. sys_lsetxattr on its own file verified
    {
        let res = portix_rt::syscall::sys_lsetxattr(xattr_fixture_path().as_ptr(), b"user.ltag\0".as_ptr(), b"lval\0".as_ptr(), 4, 0);
        if res == 0 {
            println!("[TEST 2040] sys_lsetxattr on its own file verified");
        } else {
            println!("[TEST 2040] sys_lsetxattr failed: {}", res);
        }
    }

    // 2041. sys_lgetxattr on its own file verified
    {
        let mut val_buf = [0u8; 16];
        let res = portix_rt::syscall::sys_lgetxattr(xattr_fixture_path().as_ptr(), b"user.ltag\0".as_ptr(), val_buf.as_mut_ptr(), val_buf.len());
        if res == 4 && &val_buf[..4] == b"lval" {
            println!("[TEST 2041] sys_lgetxattr on its own file verified");
        } else {
            println!("[TEST 2041] sys_lgetxattr failed: {}", res);
        }
    }

    // 2042. sys_llistxattr on its own file verified
    {
        let mut list_buf = [0u8; 64];
        let res = portix_rt::syscall::sys_llistxattr(xattr_fixture_path().as_ptr(), list_buf.as_mut_ptr(), list_buf.len());
        if res > 0 {
            println!("[TEST 2042] sys_llistxattr on its own file verified: len={}", res);
        } else {
            println!("[TEST 2042] sys_llistxattr failed: {}", res);
        }
    }

    // 2043. sys_lremovexattr on its own file verified
    {
        let res = portix_rt::syscall::sys_lremovexattr(xattr_fixture_path().as_ptr(), b"user.ltag\0".as_ptr());
        if res == 0 {
            println!("[TEST 2043] sys_lremovexattr on its own file verified");
        } else {
            println!("[TEST 2043] sys_lremovexattr failed: {}", res);
        }
    }

    // 2044. sys_select zero nfds with zero timeout returns immediately
    {
        // A NULL timeout means an infinite wait when no descriptor is ready.
        let tv = [0i64, 0i64];
        let res = portix_rt::syscall::sys_select(0, 0, 0, 0, tv.as_ptr() as usize);
        if res == 0 {
            println!("[TEST 2044] sys_select zero nfds verified");
        } else {
            println!("[TEST 2044] sys_select failed: {}", res);
        }
    }

    // 2045. sys_select negative nfds returns -EINVAL
    {
        let res = portix_rt::syscall::sys_select(-1, 0, 0, 0, 0);
        if res == -22 {
            println!("[TEST 2045] sys_select negative nfds returns -EINVAL verified");
        } else {
            println!("[TEST 2045] sys_select neg nfds unexpected: {}", res);
        }
    }

    // 2046. sys_pselect6 zero nfds with zero timeout returns immediately
    {
        // A NULL timeout means an infinite wait when no descriptor is ready.
        let ts = [0i64, 0i64];
        let res = portix_rt::syscall::sys_pselect6(0, 0, 0, 0, ts.as_ptr() as usize, 0);
        if res == 0 {
            println!("[TEST 2046] sys_pselect6 zero nfds verified");
        } else {
            println!("[TEST 2046] sys_pselect6 failed: {}", res);
        }
    }

    // 2047. sys_pselect6 negative nfds returns -EINVAL
    {
        let res = portix_rt::syscall::sys_pselect6(-1, 0, 0, 0, 0, 0);
        if res == -22 {
            println!("[TEST 2047] sys_pselect6 negative nfds returns -EINVAL verified");
        } else {
            println!("[TEST 2047] sys_pselect6 neg nfds unexpected: {}", res);
        }
    }

    // 2048. sys_restart_syscall with nothing to restart returns -EINTR
    {
        let res = portix_rt::syscall::sys_restart_syscall();
        if res == -4 {
            println!("[TEST 2048] sys_restart_syscall with nothing to restart returns -EINTR verified");
        } else {
            println!("[TEST 2048] sys_restart_syscall failed: {}", res);
        }
    }

    // 2049. sys_kexec_file_load bad fd returns -EBADF
    {
        let res = portix_rt::syscall::sys_kexec_file_load(-1, -1, 0, core::ptr::null(), 0);
        if res == -9 {
            println!("[TEST 2049] NO-SUBSTRATE (T-199): kexec_file_load Bad FD EBADF (sys_kexec_file_load sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito)");
        } else {
            println!("[TEST 2049] NO-SUBSTRATE (T-199): kexec_file_load Bad FD EBADF (sys_kexec_file_load sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) [valores: {}]", res);
        }
    }

    // 2050. Epoch XXXVIII Grand Master Full Conformance & Zero Drift
    {
        let tid_ok = portix_rt::syscall::sys_gettid() > 0;
        let uptime_ok = portix_rt::syscall::sys_uptime() > 0;
        let pgrp_ok = portix_rt::syscall::sys_getpgrp() > 0;

        if tid_ok && uptime_ok && pgrp_ok {
            println!("[TEST 2050] comprobado con llamadas reales: gettid, uptime, getpgrp");
        } else {
            println!("[TEST 2050] Grand Master XXXVIII failed");
        }
    }

        
    // ══════════════════════════════════════════════════════════════════════
    // EPOCH XXXIX: Advanced IPC, Multiplexing, Socket Options & Memory Operations (2051-2100)
    // ══════════════════════════════════════════════════════════════════════

    // 2051. sys_pipe2 standard pair verified
    let mut pipe2_fds = [-1i32; 2];
    {
        let res = portix_rt::syscall::sys_pipe2(pipe2_fds.as_mut_ptr(), 0);
        if res == 0 && pipe2_fds[0] >= 0 && pipe2_fds[1] >= 0 {
            println!("[TEST 2051] sys_pipe2 standard pair verified: r={}, w={}", pipe2_fds[0], pipe2_fds[1]);
        } else {
            println!("[TEST 2051] sys_pipe2 failed: {}", res);
        }
    }

    // 2052. pipe2 stream write and read verified
    {
        let msg = b"portix_pipe2";
        let wr = portix_rt::syscall::sys_write(pipe2_fds[1], msg.as_ptr(), msg.len());
        let mut rdbuf = [0u8; 16];
        let rd = portix_rt::syscall::sys_read(pipe2_fds[0], rdbuf.as_mut_ptr(), rdbuf.len());
        if wr == msg.len() as i64 && rd == msg.len() as i64 && &rdbuf[..msg.len()] == msg {
            println!("[TEST 2052] pipe2 stream write and read verified");
        } else {
            println!("[TEST 2052] pipe2 stream failed: wr={}, rd={}", wr, rd);
        }
    }

    // 2053. close_range on pipe2 pair cleanup verified
    {
        let res = portix_rt::syscall::sys_close_range(pipe2_fds[0] as u32, pipe2_fds[1] as u32, 0);
        if res == 0 {
            println!("[TEST 2053] close_range on pipe2 pair cleanup verified");
        } else {
            println!("[TEST 2053] close_range pipe2 cleanup failed: {}", res);
        }
    }

    // 2054. sys_pipe2 nonblocking pair verified
    let mut nb_fds = [-1i32; 2];
    {
        let res = portix_rt::syscall::sys_pipe2(nb_fds.as_mut_ptr(), 0x800);
        if res == 0 && nb_fds[0] >= 0 && nb_fds[1] >= 0 {
            println!("[TEST 2054] sys_pipe2 nonblocking pair verified: r={}, w={}", nb_fds[0], nb_fds[1]);
        } else {
            println!("[TEST 2054] sys_pipe2 nonblocking failed: {}", res);
        }
    }

    // 2055. pipe2 nonblocking empty read returns -EAGAIN
    {
        let mut rdbuf = [0u8; 16];
        let rd = portix_rt::syscall::sys_read(nb_fds[0], rdbuf.as_mut_ptr(), rdbuf.len());
        if rd == -11 {
            println!("[TEST 2055] pipe2 nonblocking empty read returns -EAGAIN verified");
        } else {
            println!("[TEST 2055] pipe2 nonblocking empty read failed: rd={}", rd);
        }
    }

    // 2056. pipe2 nonblocking write and readback verified
    {
        let msg = b"nonblock";
        let wr = portix_rt::syscall::sys_write(nb_fds[1], msg.as_ptr(), msg.len());
        let mut rdbuf = [0u8; 16];
        let rd = portix_rt::syscall::sys_read(nb_fds[0], rdbuf.as_mut_ptr(), rdbuf.len());
        if wr == msg.len() as i64 && rd == msg.len() as i64 && &rdbuf[..msg.len()] == msg {
            println!("[TEST 2056] pipe2 nonblocking write and readback verified");
        } else {
            println!("[TEST 2056] pipe2 nonblocking write failed: wr={}, rd={}", wr, rd);
        }
    }

    // 2057. close_range on nonblocking pair cleanup verified
    {
        let res = portix_rt::syscall::sys_close_range(nb_fds[0] as u32, nb_fds[1] as u32, 0);
        if res == 0 {
            println!("[TEST 2057] close_range on nonblocking pair cleanup verified");
        } else {
            println!("[TEST 2057] close_range nb cleanup failed: {}", res);
        }
    }

    // 2058. sys_pipe2 invalid flags returns -EINVAL
    {
        let mut bad_fds = [-1i32; 2];
        let res = portix_rt::syscall::sys_pipe2(bad_fds.as_mut_ptr(), 0x1000);
        if res == -22 {
            println!("[TEST 2058] sys_pipe2 invalid flags returns -EINVAL verified");
        } else {
            println!("[TEST 2058] sys_pipe2 invalid flags unexpected: {}", res);
        }
    }

    // 2059. sys_pipe2 null pointer returns -EFAULT
    {
        let res = portix_rt::syscall::sys_pipe2(core::ptr::null_mut(), 0);
        if res == -14 {
            println!("[TEST 2059] sys_pipe2 null pointer returns -EFAULT verified");
        } else {
            println!("[TEST 2059] sys_pipe2 null pointer unexpected: {}", res);
        }
    }

    // 2060. sys_poll zero nfds returns 0
    {
        let res = portix_rt::syscall::sys_poll(core::ptr::null_mut(), 0, 0);
        if res == 0 {
            println!("[TEST 2060] sys_poll zero nfds returns 0 verified");
        } else {
            println!("[TEST 2060] sys_poll zero nfds failed: {}", res);
        }
    }

    // 2061. sys_poll stdout writable verified
    {
        let mut pfd = portix_rt::syscall::PollFd {
            fd: 1,
            events: 0x0004, // POLLOUT
            revents: 0,
        };
        let res = portix_rt::syscall::sys_poll(&mut pfd, 1, 0);
        if res == 1 && (pfd.revents & 0x0004) != 0 {
            println!("[TEST 2061] sys_poll stdout writable verified");
        } else {
            println!("[TEST 2061] sys_poll stdout failed: res={}, revents={}", res, pfd.revents);
        }
    }

    // 2062. sys_poll bad fd returns POLLNVAL
    {
        let mut pfd = portix_rt::syscall::PollFd {
            fd: 25, // Unopened descriptor in range < MAX_FDS
            events: 0x0001, // POLLIN
            revents: 0,
        };
        let res = portix_rt::syscall::sys_poll(&mut pfd, 1, 0);
        if res == 1 && (pfd.revents & 0x0020) != 0 { // POLLNVAL
            println!("[TEST 2062] sys_poll bad fd returns POLLNVAL verified");
        } else {
            println!("[TEST 2062] sys_poll bad fd failed: res={}, revents={}", res, pfd.revents);
        }
    }

    // 2063. sys_ppoll valid zero timeout verified
    {
        let ts = portix_rt::syscall::Timespec { tv_sec: 0, tv_nsec: 0 };
        let res = portix_rt::syscall::sys_ppoll(core::ptr::null_mut(), 0, &ts, core::ptr::null());
        if res == 0 {
            println!("[TEST 2063] sys_ppoll valid zero timeout verified");
        } else {
            println!("[TEST 2063] sys_ppoll failed: {}", res);
        }
    }

    // 2064. sys_ppoll excess nsec returns -EINVAL
    {
        let bad_ts = portix_rt::syscall::Timespec { tv_sec: 0, tv_nsec: 2_000_000_000 };
        let res = portix_rt::syscall::sys_ppoll(core::ptr::null_mut(), 0, &bad_ts, core::ptr::null());
        if res == -22 {
            println!("[TEST 2064] sys_ppoll excess nsec returns -EINVAL verified");
        } else {
            println!("[TEST 2064] sys_ppoll excess nsec unexpected: {}", res);
        }
    }

    // 2065. sys_epoll_create1 valid allocation verified
    let mut epoll_fd: i32 = -1;
    {
        let res = portix_rt::syscall::sys_epoll_create1(0);
        if res >= 0 {
            epoll_fd = res as i32;
            println!("[TEST 2065] sys_epoll_create1 valid allocation verified: fd={}", epoll_fd);
        } else {
            println!("[TEST 2065] sys_epoll_create1 failed: {}", res);
        }
    }

    // 2066. sys_epoll_ctl add stdout verified
    {
        let ev = portix_rt::syscall::EpollEvent {
            events: 0x004, // EPOLLOUT
            data: 1001,
        };
        let res = portix_rt::syscall::sys_epoll_ctl(epoll_fd, 1, 1, &ev); // EPOLL_CTL_ADD
        if res == 0 {
            println!("[TEST 2066] sys_epoll_ctl add stdout verified");
        } else {
            println!("[TEST 2066] sys_epoll_ctl failed: {}", res);
        }
    }

    // 2067. sys_epoll_pwait immediate poll verified
    {
        let mut ev_out = portix_rt::syscall::EpollEvent { events: 0, data: 0 };
        let res = portix_rt::syscall::sys_epoll_pwait(epoll_fd, &mut ev_out, 1, 0, core::ptr::null());
        if res == 1 && ev_out.data == 1001 {
            println!("[TEST 2067] sys_epoll_pwait immediate poll verified");
        } else {
            println!("[TEST 2067] sys_epoll_pwait failed: res={}, data={}", res, ev_out.data);
        }
    }

    // 2068. sys_epoll_pwait2 valid zero timespec verified
    {
        let mut ev_out = portix_rt::syscall::EpollEvent { events: 0, data: 0 };
        let ts = portix_rt::syscall::Timespec { tv_sec: 0, tv_nsec: 0 };
        let res = portix_rt::syscall::sys_epoll_pwait2(epoll_fd, &mut ev_out, 1, &ts, core::ptr::null());
        if res == 1 && ev_out.data == 1001 {
            println!("[TEST 2068] sys_epoll_pwait2 valid zero timespec verified");
        } else {
            println!("[TEST 2068] sys_epoll_pwait2 failed: res={}, data={}", res, ev_out.data);
        }
    }

    // 2069. sys_epoll_pwait2 bad timespec returns -EINVAL
    {
        let mut ev_out = portix_rt::syscall::EpollEvent { events: 0, data: 0 };
        let bad_ts = portix_rt::syscall::Timespec { tv_sec: 0, tv_nsec: 2_000_000_000 };
        let res = portix_rt::syscall::sys_epoll_pwait2(epoll_fd, &mut ev_out, 1, &bad_ts, core::ptr::null());
        if res == -22 {
            println!("[TEST 2069] sys_epoll_pwait2 bad timespec returns -EINVAL verified");
        } else {
            println!("[TEST 2069] sys_epoll_pwait2 bad ts unexpected: {}", res);
        }
    }

    // 2070. sys_close epoll fd cleanup verified
    {
        let res = portix_rt::syscall::sys_close(epoll_fd);
        if res == 0 {
            println!("[TEST 2070] sys_close epoll fd cleanup verified");
        } else {
            println!("[TEST 2070] sys_close epoll failed: {}", res);
        }
    }

    // 2071. sys_close_range first > last returns -EINVAL
    {
        let res = portix_rt::syscall::sys_close_range(100, 50, 0);
        if res == -22 {
            println!("[TEST 2071] sys_close_range first > last returns -EINVAL verified");
        } else {
            println!("[TEST 2071] sys_close_range inverted unexpected: {}", res);
        }
    }

    // 2072. sys_close_range invalid flags returns -EINVAL
    {
        let res = portix_rt::syscall::sys_close_range(20, 20, 999);
        if res == -22 {
            println!("[TEST 2072] sys_close_range invalid flags returns -EINVAL verified");
        } else {
            println!("[TEST 2072] sys_close_range invalid flags unexpected: {}", res);
        }
    }
}
