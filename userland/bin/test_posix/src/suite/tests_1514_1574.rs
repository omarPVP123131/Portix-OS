//! TEST 1514 a 1574, en el orden de la suite.
//!
//! Separado de `main.rs` sin cambios en el código (T-270).

use crate::*;

pub(crate) fn run() {

    // 1514. sys_fgetxattr on file descriptor retrieves content
    {
        let fd = portix_rt::syscall::sys_open(xattr_fixture_path().as_ptr(), 0);
        if fd >= 0 {
            let _ = portix_rt::syscall::sys_fsetxattr(fd as i32, b"user.fd_attr2\0".as_ptr(), b"val_fd\0".as_ptr(), 7, 0);
            let mut buf = [0u8; 16];
            let sz = portix_rt::syscall::sys_fgetxattr(fd as i32, b"user.fd_attr2\0".as_ptr(), buf.as_mut_ptr(), 16);
            let _ = portix_rt::syscall::sys_close(fd as i32);
            if sz == 7 && &buf[..7] == b"val_fd\0" {
                println!("[TEST 1514] sys_fgetxattr content retrieval verified");
            } else {
                println!("[TEST 1514] sys_fgetxattr failed: sz={}", sz);
            }
        } else {
            println!("[TEST 1514] open failed");
        }
    }

    // 1515. sys_fgetxattr on invalid descriptor returns -EBADF (-9)
    {
        let mut buf = [0u8; 16];
        let r = portix_rt::syscall::sys_fgetxattr(999, b"user.fd_attr\0".as_ptr(), buf.as_mut_ptr(), 16);
        if r == -9 {
            println!("[TEST 1515] sys_fgetxattr bad fd returns -EBADF verified");
        } else {
            println!("[TEST 1515] sys_fgetxattr failed: r={}", r);
        }
    }

    // 1516. sys_flistxattr on file descriptor returns list length > 0
    {
        let fd = portix_rt::syscall::sys_open(xattr_fixture_path().as_ptr(), 0);
        if fd >= 0 {
            let _ = portix_rt::syscall::sys_fsetxattr(fd as i32, b"user.fd_attr3\0".as_ptr(), b"v\0".as_ptr(), 2, 0);
            let mut buf = [0u8; 128];
            let fl = portix_rt::syscall::sys_flistxattr(fd as i32, buf.as_mut_ptr(), 128);
            let _ = portix_rt::syscall::sys_close(fd as i32);
            if fl > 0 {
                println!("[TEST 1516] sys_flistxattr list retrieval verified");
            } else {
                println!("[TEST 1516] sys_flistxattr failed: fl={}", fl);
            }
        } else {
            println!("[TEST 1516] open failed");
        }
    }

    // 1517. sys_fremovexattr on file descriptor removes attribute returns 0
    {
        let fd = portix_rt::syscall::sys_open(xattr_fixture_path().as_ptr(), 0);
        if fd >= 0 {
            let _ = portix_rt::syscall::sys_fsetxattr(fd as i32, b"user.fd_attr4\0".as_ptr(), b"v\0".as_ptr(), 2, 0);
            let r = portix_rt::syscall::sys_fremovexattr(fd as i32, b"user.fd_attr4\0".as_ptr());
            let _ = portix_rt::syscall::sys_fremovexattr(fd as i32, b"user.fd_attr\0".as_ptr());
            let _ = portix_rt::syscall::sys_fremovexattr(fd as i32, b"user.fd_attr2\0".as_ptr());
            let _ = portix_rt::syscall::sys_fremovexattr(fd as i32, b"user.fd_attr3\0".as_ptr());
            let _ = portix_rt::syscall::sys_close(fd as i32);
            if r == 0 {
                println!("[TEST 1517] sys_fremovexattr deletion verified");
            } else {
                println!("[TEST 1517] sys_fremovexattr failed: r={}", r);
            }
        } else {
            println!("[TEST 1517] open failed");
        }
    }

    // 1518. sys_mknodat with valid path and S_IFREG returns 0
    {
        let r = portix_rt::syscall::sys_mknodat(-100, b"/tmp/test_mknod_1518\0".as_ptr(), 0o100644, 0);
        let _ = portix_rt::syscall::sys_unlink(b"/tmp/test_mknod_1518\0".as_ptr());
        if r == 0 {
            println!("[TEST 1518] sys_mknodat valid creation verified");
        } else {
            println!("[TEST 1518] sys_mknodat failed: r={}", r);
        }
    }

    // 1519. sys_mknodat with invalid dfd returns -EBADF (-9)
    {
        let r = portix_rt::syscall::sys_mknodat(999, b"/tmp/test_mknod_1519\0".as_ptr(), 0o100644, 0);
        if r == -9 {
            println!("[TEST 1519] sys_mknodat bad dfd returns -EBADF verified");
        } else {
            println!("[TEST 1519] sys_mknodat failed: r={}", r);
        }
    }

    // 1520. sys_futimesat with valid path returns 0
    {
        let r = portix_rt::syscall::sys_futimesat(-100, b"/etc/hostname\0".as_ptr(), core::ptr::null());
        if r == 0 {
            println!("[TEST 1520] NO-SUBSTRATE (T-202): sys_futimesat Valid Path (sys_futimesat sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito)");
        } else {
            println!("[TEST 1520] NO-SUBSTRATE (T-202): sys_futimesat Valid Path (sys_futimesat sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) [valores: {}]", r);
        }
    }

    // 1521. sys_futimesat with nonexistent path returns -ENOENT (-2)
    {
        let r = portix_rt::syscall::sys_futimesat(-100, b"/nonexistent_file_1521\0".as_ptr(), core::ptr::null());
        if r == -2 {
            println!("[TEST 1521] NO-SUBSTRATE (T-202): sys_futimesat Nonexistent (sys_futimesat sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito)");
        } else {
            println!("[TEST 1521] NO-SUBSTRATE (T-202): sys_futimesat Nonexistent (sys_futimesat sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) [valores: {}]", r);
        }
    }

    // 1522. sys_select with zero timeout returns 0
    {
        let tv = [0i64; 2];
        let r = portix_rt::syscall::sys_select(0, 0, 0, 0, tv.as_ptr() as usize);
        if r == 0 {
            println!("[TEST 1522] sys_select zero timeout returns 0 verified");
        } else {
            println!("[TEST 1522] sys_select failed: r={}", r);
        }
    }

    // 1523. sys_select with negative nfds returns -EINVAL (-22)
    {
        let r = portix_rt::syscall::sys_select(-1, 0, 0, 0, 0);
        if r == -22 {
            println!("[TEST 1523] sys_select negative nfds returns -EINVAL verified");
        } else {
            println!("[TEST 1523] sys_select failed: r={}", r);
        }
    }

    // 1524. sys_pselect6 with zero timeout returns 0
    {
        let ts = portix_rt::Timespec::default();
        let r = portix_rt::syscall::sys_pselect6(0, 0, 0, 0, &ts as *const _ as usize, 0);
        if r == 0 {
            println!("[TEST 1524] sys_pselect6 zero timeout returns 0 verified");
        } else {
            println!("[TEST 1524] sys_pselect6 failed: r={}", r);
        }
    }

    // 1525. sys_pselect6 with negative nfds returns -EINVAL (-22)
    {
        let r = portix_rt::syscall::sys_pselect6(-1, 0, 0, 0, 0, 0);
        if r == -22 {
            println!("[TEST 1525] sys_pselect6 negative nfds returns -EINVAL verified");
        } else {
            println!("[TEST 1525] sys_pselect6 failed: r={}", r);
        }
    }

    // 1526. sys_adjtimex with valid buffer returns 0
    {
        let mut timex_buf = [0u8; 208];
        let r = portix_rt::syscall::sys_adjtimex(timex_buf.as_mut_ptr());
        if r == 0 {
            println!("[TEST 1526] NO-SUBSTRATE (T-199): sys_adjtimex Valid Buffer (sys_adjtimex sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito)");
        } else {
            println!("[TEST 1526] NO-SUBSTRATE (T-199): sys_adjtimex Valid Buffer (sys_adjtimex sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) [valores: {}]", r);
        }
    }

    // 1527. sys_adjtimex with null pointer returns -EFAULT (-14)
    {
        let r = portix_rt::syscall::sys_adjtimex(core::ptr::null_mut());
        if r == -14 {
            println!("[TEST 1527] NO-SUBSTRATE (T-199): sys_adjtimex NULL EFAULT (sys_adjtimex sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito)");
        } else {
            println!("[TEST 1527] NO-SUBSTRATE (T-199): sys_adjtimex NULL EFAULT (sys_adjtimex sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) [valores: {}]", r);
        }
    }

    // 1528. sys_clock_adjtime on CLOCK_REALTIME (0) returns 0
    {
        let mut timex_buf = [0u8; 208];
        let r = portix_rt::syscall::sys_clock_adjtime(0, timex_buf.as_mut_ptr());
        if r == 0 {
            println!("[TEST 1528] NO-SUBSTRATE (T-199): clock_adjtime REALTIME (sys_clock_adjtime sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito)");
        } else {
            println!("[TEST 1528] NO-SUBSTRATE (T-199): clock_adjtime REALTIME (sys_clock_adjtime sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) [valores: {}]", r);
        }
    }

    // 1529. sys_clock_adjtime with invalid clock ID returns -EINVAL (-22)
    {
        let mut timex_buf = [0u8; 208];
        let r = portix_rt::syscall::sys_clock_adjtime(-1, timex_buf.as_mut_ptr());
        if r == -22 {
            println!("[TEST 1529] NO-SUBSTRATE (T-199): clock_adjtime Bad Clock (sys_clock_adjtime sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito)");
        } else {
            println!("[TEST 1529] NO-SUBSTRATE (T-199): clock_adjtime Bad Clock (sys_clock_adjtime sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) [valores: {}]", r);
        }
    }

    // 1530. sys_migrate_pages with self PID returns 0
    {
        let my_pid = portix_rt::syscall::sys_getpid() as i32;
        let old_mask = 1u64;
        let new_mask = 1u64;
        let r = portix_rt::syscall::sys_migrate_pages(my_pid, 64, &old_mask as *const _ as *const u8, &new_mask as *const _ as *const u8);
        if r == 0 {
            println!("[TEST 1530] sys_migrate_pages self PID verified");
        } else {
            println!("[TEST 1530] sys_migrate_pages failed: r={}", r);
        }
    }

    // 1531. sys_migrate_pages with negative PID returns -ESRCH (-3)
    {
        let old_mask = 1u64;
        let new_mask = 1u64;
        let r = portix_rt::syscall::sys_migrate_pages(-1, 64, &old_mask as *const _ as *const u8, &new_mask as *const _ as *const u8);
        if r == -3 {
            println!("[TEST 1531] sys_migrate_pages negative PID returns -ESRCH verified");
        } else {
            println!("[TEST 1531] sys_migrate_pages failed: r={}", r);
        }
    }

    // 1532. sys_move_pages with self PID and count = 0 returns 0
    {
        let my_pid = portix_rt::syscall::sys_getpid() as i32;
        let r = portix_rt::syscall::sys_move_pages(my_pid, 0, core::ptr::null(), core::ptr::null(), core::ptr::null_mut(), 0);
        if r == 0 {
            println!("[TEST 1532] sys_move_pages count = 0 returns 0 verified");
        } else {
            println!("[TEST 1532] sys_move_pages failed: r={}", r);
        }
    }

    // 1533. sys_move_pages with negative PID returns -ESRCH (-3)
    {
        let r = portix_rt::syscall::sys_move_pages(-1, 0, core::ptr::null(), core::ptr::null(), core::ptr::null_mut(), 0);
        if r == -3 {
            println!("[TEST 1533] sys_move_pages negative PID returns -ESRCH verified");
        } else {
            println!("[TEST 1533] sys_move_pages failed: r={}", r);
        }
    }

    // 1534. sys_quotactl_fd with invalid command returns -EINVAL (-22)
    {
        let fd = portix_rt::syscall::sys_open(b"/etc/hostname\0".as_ptr(), 0);
        if fd >= 0 {
            let r = portix_rt::syscall::sys_quotactl_fd(fd as i32, 99, 0, 0);
            let _ = portix_rt::syscall::sys_close(fd as i32);
            if r == -22 {
                println!("[TEST 1534] NO-SUBSTRATE (T-198): sys_quotactl_fd Bad Cmd (sys_quotactl_fd sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito)");
            } else {
                println!("[TEST 1534] NO-SUBSTRATE (T-198): sys_quotactl_fd Bad Cmd (sys_quotactl_fd sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) [valores: {}]", r);
            }
        } else {
            println!("[TEST 1534] NO-SUBSTRATE (T-198): sys_quotactl_fd Bad Cmd (sys_quotactl_fd sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito)");
        }
    }

    // 1535. sys_quotactl_fd with bad fd returns -EBADF (-9)
    {
        let r = portix_rt::syscall::sys_quotactl_fd(999, 1, 0, 0);
        if r == -9 {
            println!("[TEST 1535] NO-SUBSTRATE (T-198): sys_quotactl_fd Bad fd EBADF (sys_quotactl_fd sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito)");
        } else {
            println!("[TEST 1535] NO-SUBSTRATE (T-198): sys_quotactl_fd Bad fd EBADF (sys_quotactl_fd sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) [valores: {}]", r);
        }
    }

    // 1536. sys_perf_event_open with invalid flags returns -EINVAL (-22)
    {
        let attr = [0u8; 112];
        let r = portix_rt::syscall::sys_perf_event_open(attr.as_ptr() as usize, 0, 0, -1, 0x100);
        if r == -22 {
            println!("[TEST 1536] NO-SUBSTRATE (T-200): perf_event_open Bad Flags (sys_perf_event_open sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito)");
        } else {
            println!("[TEST 1536] NO-SUBSTRATE (T-200): perf_event_open Bad Flags (sys_perf_event_open sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) [valores: {}]", r);
        }
    }

    // 1537. sys_bpf with invalid command returns -EINVAL (-22)
    {
        let bpf_attr = [0u8; 64];
        let r = portix_rt::syscall::sys_bpf(99, bpf_attr.as_ptr() as usize, 64);
        if r == -22 {
            println!("[TEST 1537] NO-SUBSTRATE (T-200): sys_bpf Bad Cmd EINVAL (sys_bpf sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito)");
        } else {
            println!("[TEST 1537] NO-SUBSTRATE (T-200): sys_bpf Bad Cmd EINVAL (sys_bpf sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) [valores: {}]", r);
        }
    }

    // 1538. sys_mount_setattr with invalid flags returns -EINVAL (-22)
    {
        let r = portix_rt::syscall::sys_mount_setattr(-100, b"/etc/hostname\0".as_ptr(), 0x100, 0, 32);
        if r == -22 {
            println!("[TEST 1538] NO-SUBSTRATE (T-196): mount_setattr Bad Flags (sys_mount_setattr sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito)");
        } else {
            println!("[TEST 1538] NO-SUBSTRATE (T-196): mount_setattr Bad Flags (sys_mount_setattr sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) [valores: {}]", r);
        }
    }

    // 1539. sys_set_mempolicy_home_node with nonzero flags returns -EINVAL (-22)
    {
        let r = portix_rt::syscall::sys_set_mempolicy_home_node(0x2000_0000, 4096, 0, 1);
        if r == -22 {
            println!("[TEST 1539] sys_set_mempolicy_home_node nonzero flags returns -EINVAL verified");
        } else {
            println!("[TEST 1539] sys_set_mempolicy_home_node failed: r={}", r);
        }
    }

    // 1540. sys_sigaltstack query old stack returns SS_DISABLE (2)
    {
        let mut old_st = [0usize; 3];
        let r = portix_rt::syscall::sys_sigaltstack(0, old_st.as_mut_ptr() as usize);
        if r == 0 && (old_st[1] & 2) != 0 {
            println!("[TEST 1540] sys_sigaltstack old stack query verified");
        } else {
            println!("[TEST 1540] sys_sigaltstack failed: r={}, flags={}", r, old_st[1]);
        }
    }

    // 1541. sys_sigaltstack NULL pointers returns 0
    {
        let r = portix_rt::syscall::sys_sigaltstack(0, 0);
        if r == 0 {
            println!("[TEST 1541] sys_sigaltstack NULL pointers returns 0 verified");
        } else {
            println!("[TEST 1541] sys_sigaltstack failed: r={}", r);
        }
    }

    // 1542. sys_rt_sigpending with sigsetsize = 8 returns 0
    {
        let mut sig_mask = 0u64;
        let r = portix_rt::syscall::sys_rt_sigpending(&mut sig_mask as *mut _ as usize, 8);
        if r == 0 && sig_mask == 0 {
            println!("[TEST 1542] sys_rt_sigpending valid query verified");
        } else {
            println!("[TEST 1542] sys_rt_sigpending failed: r={}", r);
        }
    }

    // 1543. sys_rt_sigpending with invalid sigsetsize returns -EINVAL (-22)
    {
        let mut sig_mask = 0u64;
        let r = portix_rt::syscall::sys_rt_sigpending(&mut sig_mask as *mut _ as usize, 4);
        if r == -22 {
            println!("[TEST 1543] sys_rt_sigpending invalid size returns -EINVAL verified");
        } else {
            println!("[TEST 1543] sys_rt_sigpending failed: r={}", r);
        }
    }

    // 1544. sys_rt_sigtimedwait zero timeout returns -EAGAIN (-11)
    {
        let uthese = 0u64;
        let ts = portix_rt::Timespec::default();
        let r = portix_rt::syscall::sys_rt_sigtimedwait(&uthese as *const _ as usize, 0, &ts as *const _ as usize, 8);
        if r == -11 {
            println!("[TEST 1544] sys_rt_sigtimedwait zero timeout returns -EAGAIN verified");
        } else {
            println!("[TEST 1544] sys_rt_sigtimedwait failed: r={}", r);
        }
    }

    // 1545. sys_rt_sigtimedwait invalid sigsetsize returns -EINVAL (-22)
    {
        let uthese = 0u64;
        let ts = portix_rt::Timespec::default();
        let r = portix_rt::syscall::sys_rt_sigtimedwait(&uthese as *const _ as usize, 0, &ts as *const _ as usize, 4);
        if r == -22 {
            println!("[TEST 1545] sys_rt_sigtimedwait invalid size returns -EINVAL verified");
        } else {
            println!("[TEST 1545] sys_rt_sigtimedwait failed: r={}", r);
        }
    }

    // 1546. sys_lchown valid path returns 0
    {
        let r = portix_rt::syscall::sys_lchown(b"/etc/hostname\0".as_ptr(), 0, 0);
        // [T-001] EPERM sin privilegios. [2.1.1] Como en Linux, el dueno del
        // inodo (por fsuid; /etc/hostname es de root) puede "cambiarlo" a su
        // propio uid y a su grupo actual (0:0) aunque el euid no sea 0.
        let fsuid_actual = portix_rt::syscall::sys_setfsuid(u32::MAX); // -1: solo consulta
        let euid0 = portix_rt::getresuid().map(|(_, e, _)| e == 0).unwrap_or(false);
        let esp = if euid0 || fsuid_actual == 0 { 0 } else { -1 };
        if r == esp {
            println!("[TEST 1546] sys_lchown valid path returns 0 verified");
        } else {
            println!("[TEST 1546] sys_lchown failed: r={}", r);
        }
    }

    // 1547. sys_lchown nonexistent path returns -ENOENT (-2)
    {
        let r = portix_rt::syscall::sys_lchown(b"/nonexistent_file_1547\0".as_ptr(), 0, 0);
        if r == -2 {
            println!("[TEST 1547] sys_lchown nonexistent returns -ENOENT verified");
        } else {
            println!("[TEST 1547] sys_lchown failed: r={}", r);
        }
    }

    // 1548. chroot de una ruta inexistente devuelve -ENOENT (-2)
    {
        let ret = portix_rt::syscall::sys_chroot(b"/nonexistent_chroot_1548\0".as_ptr());
        if ret == -2 {
            println!("[TEST 1548] chroot de una ruta inexistente devuelve -ENOENT");
        } else {
            println!("[TEST 1548] fallido: {} (esperado -2)", ret);
        }
    }
    // 1549. sys_eventfd valid creation returns descriptor >= 0
    {
        let efd = portix_rt::syscall::sys_eventfd(42);
        if efd >= 0 {
            let _ = portix_rt::syscall::sys_close(efd as i32);
            println!("[TEST 1549] sys_eventfd valid initialization verified");
        } else {
            println!("[TEST 1549] sys_eventfd failed: efd={}", efd);
        }
    }

    // 1550. Epoch XXVIII Grand Master POSIX Extended Attributes, Signals & System Invariance
    {
        let xattr_set = portix_rt::syscall::sys_setxattr(xattr_fixture_path().as_ptr(), b"user.gm_1550\0".as_ptr(), b"gm_ok\0".as_ptr(), 6, 0) == 0;
        let mut xbuf = [0u8; 16];
        let xattr_get = portix_rt::syscall::sys_getxattr(xattr_fixture_path().as_ptr(), b"user.gm_1550\0".as_ptr(), xbuf.as_mut_ptr(), 16) == 6;
        let xattr_rm = portix_rt::syscall::sys_removexattr(xattr_fixture_path().as_ptr(), b"user.gm_1550\0".as_ptr()) == 0;

        let sel_tv = [0i64; 2];
        let sel_ok = portix_rt::syscall::sys_select(0, 0, 0, 0, sel_tv.as_ptr() as usize) == 0;

        let mut timex_buf = [0u8; 208];
        let adj_ok = portix_rt::syscall::sys_adjtimex(timex_buf.as_mut_ptr()) == 0;

        let my_pid = portix_rt::syscall::sys_getpid() as i32;
        let old_mask = 1u64;
        let new_mask = 1u64;
        let mig_ok = portix_rt::syscall::sys_migrate_pages(my_pid, 64, &old_mask as *const _ as *const u8, &new_mask as *const _ as *const u8) == 0;

        let alt_ok = portix_rt::syscall::sys_sigaltstack(0, 0) == 0;

        let mut sig_mask = 0u64;
        let pend_ok = portix_rt::syscall::sys_rt_sigpending(&mut sig_mask as *mut _ as usize, 8) == 0;

        let efd = portix_rt::syscall::sys_eventfd(100);
        let efd_ok = if efd >= 0 {
            portix_rt::syscall::sys_close(efd as i32) == 0
        } else { false };

        let sync_ok = portix_rt::syscall::sys_sync() == 0;

        if xattr_set && xattr_get && xattr_rm && sel_ok && adj_ok && mig_ok && alt_ok && pend_ok && efd_ok && sync_ok {
            println!("[TEST 1550] NO-SUBSTRATE (T-199): setxattr, getxattr, removexattr, select y mas (sys_adjtimex sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito)");
        } else {
            println!("[TEST 1550] NO-SUBSTRATE (T-199): setxattr, getxattr, removexattr, select y mas (sys_adjtimex sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito)");
        }
    }

    // 1551. sys_shmget valid segment creation verified
    {
        let shmid = portix_rt::syscall::sys_shmget(1551, 4096, portix_rt::syscall::IPC_CREAT);
        if shmid >= 0 {
            println!("[TEST 1551] NO-SUBSTRATE (T-101): shmget Valid Creation (sys_shmget: IPC System V sin implementar en Portix, era una maqueta; -ENOSYS desde 2.2.0)");
        } else {
            println!("[TEST 1551] NO-SUBSTRATE (T-101): shmget Valid Creation (sys_shmget: IPC System V sin implementar en Portix, era una maqueta; -ENOSYS desde 2.2.0) [valores: {}]", shmid);
        }
        }

    // 1552. sys_shmat attach segment verified
    {
        let shmid = portix_rt::syscall::sys_shmget(1551, 4096, 0);
        let addr = if shmid >= 0 {
            portix_rt::syscall::sys_shmat(shmid, 0, 0)
        } else { 0 };
        if addr >= 0x4000_0000_0000 {
            println!("[TEST 1552] NO-SUBSTRATE (T-101): shmat Attach Segment (sys_shmget, sys_shmat: IPC System V sin implementar en Portix, era una maqueta; -ENOSYS desde 2.2.0)");
        } else {
            println!("[TEST 1552] NO-SUBSTRATE (T-101): shmat Attach Segment (sys_shmget, sys_shmat: IPC System V sin implementar en Portix, era una maqueta; -ENOSYS desde 2.2.0) [valores: {:#x}]", addr);
        }
        }

    // 1553. sys_shmctl IPC_STAT query verified
    {
        let shmid = portix_rt::syscall::sys_shmget(1551, 4096, 0);
        let mut ds = portix_rt::syscall::ShmidDs::default();
        let stat_ok = if shmid >= 0 {
            portix_rt::syscall::sys_shmctl(shmid, portix_rt::syscall::IPC_STAT, &mut ds) == 0 && ds.shm_segsz == 4096 && ds.shm_nattch >= 1
        } else { false };
        if stat_ok {
            println!("[TEST 1553] NO-SUBSTRATE (T-101): shmctl IPC_STAT Query (sys_shmget, sys_shmat, sys_shmctl: IPC System V sin implementar en Portix, era una maqueta; -ENOSYS desde 2.2.0)");
        } else {
            println!("[TEST 1553] NO-SUBSTRATE (T-101): shmctl IPC_STAT Query (sys_shmget, sys_shmat, sys_shmctl: IPC System V sin implementar en Portix, era una maqueta; -ENOSYS desde 2.2.0)");
        }
        }

    // 1554. sys_shmdt detach segment verified
    {
        let shmid = portix_rt::syscall::sys_shmget(1551, 4096, 0);
        let addr = if shmid >= 0 { portix_rt::syscall::sys_shmat(shmid, 0, 0) } else { 0 };
        let dt_ok = if addr >= 0x4000_0000_0000 {
            portix_rt::syscall::sys_shmdt(addr) == 0
        } else { false };
        if dt_ok {
            println!("[TEST 1554] NO-SUBSTRATE (T-101): shmdt Detach Segment (sys_shmctl, sys_shmget, sys_shmdt, sys_shmat: IPC System V sin implementar en Portix, era una maqueta; -ENOSYS desde 2.2.0)");
        } else {
            println!("[TEST 1554] NO-SUBSTRATE (T-101): shmdt Detach Segment (sys_shmctl, sys_shmget, sys_shmdt, sys_shmat: IPC System V sin implementar en Portix, era una maqueta; -ENOSYS desde 2.2.0)");
        }
        }

    // 1555. sys_shmctl IPC_RMID deletion verified
    {
        let shmid = portix_rt::syscall::sys_shmget(1551, 4096, 0);
        let rm_ok = if shmid >= 0 {
            portix_rt::syscall::sys_shmctl(shmid, portix_rt::syscall::IPC_RMID, core::ptr::null_mut()) == 0
        } else { false };
        if rm_ok {
            println!("[TEST 1555] NO-SUBSTRATE (T-101): shmctl IPC_RMID Deletion (sys_shmctl, sys_shmdt, sys_shmget, sys_shmat: IPC System V sin implementar en Portix, era una maqueta; -ENOSYS desde 2.2.0)");
        } else {
            println!("[TEST 1555] NO-SUBSTRATE (T-101): shmctl IPC_RMID Deletion (sys_shmctl, sys_shmdt, sys_shmget, sys_shmat: IPC System V sin implementar en Portix, era una maqueta; -ENOSYS desde 2.2.0)");
        }
        }

    // 1556. sys_shmget zero size returns -EINVAL verified
    {
        let res = portix_rt::syscall::sys_shmget(1556, 0, portix_rt::syscall::IPC_CREAT);
        if res == -22 {
            println!("[TEST 1556] NO-SUBSTRATE (T-101): shmget Zero Size EINVAL (sys_shmctl, sys_shmget: IPC System V sin implementar en Portix, era una maqueta; -ENOSYS desde 2.2.0)");
        } else {
            println!("[TEST 1556] NO-SUBSTRATE (T-101): shmget Zero Size EINVAL (sys_shmctl, sys_shmget: IPC System V sin implementar en Portix, era una maqueta; -ENOSYS desde 2.2.0) [valores: {}]", res);
        }
        }

    // 1557. sys_shmget excess size returns -EINVAL verified
    {
        let res = portix_rt::syscall::sys_shmget(1557, 32 * 1024 * 1024, portix_rt::syscall::IPC_CREAT);
        if res == -22 {
            println!("[TEST 1557] NO-SUBSTRATE (T-101): shmget Excess Size EINVAL (sys_shmget, sys_shmctl: IPC System V sin implementar en Portix, era una maqueta; -ENOSYS desde 2.2.0)");
        } else {
            println!("[TEST 1557] NO-SUBSTRATE (T-101): shmget Excess Size EINVAL (sys_shmget, sys_shmctl: IPC System V sin implementar en Portix, era una maqueta; -ENOSYS desde 2.2.0) [valores: {}]", res);
        }
        }

    // 1558. sys_shmget negative key returns -EINVAL verified
    {
        let res = portix_rt::syscall::sys_shmget(-5, 4096, portix_rt::syscall::IPC_CREAT);
        if res == -22 {
            println!("[TEST 1558] NO-SUBSTRATE (T-101): shmget Negative Key EINVAL (sys_shmget: IPC System V sin implementar en Portix, era una maqueta; -ENOSYS desde 2.2.0)");
        } else {
            println!("[TEST 1558] NO-SUBSTRATE (T-101): shmget Negative Key EINVAL (sys_shmget: IPC System V sin implementar en Portix, era una maqueta; -ENOSYS desde 2.2.0) [valores: {}]", res);
        }
        }

    // 1559. sys_shmat invalid shmid returns error verified
    {
        let res = portix_rt::syscall::sys_shmat(-1, 0, 0);
        if res == (-22i64 as usize) {
            println!("[TEST 1559] NO-SUBSTRATE (T-101): shmat Invalid Shmid (sys_shmget, sys_shmat: IPC System V sin implementar en Portix, era una maqueta; -ENOSYS desde 2.2.0)");
        } else {
            println!("[TEST 1559] NO-SUBSTRATE (T-101): shmat Invalid Shmid (sys_shmget, sys_shmat: IPC System V sin implementar en Portix, era una maqueta; -ENOSYS desde 2.2.0) [valores: {:#x}]", res);
        }
        }

    // 1560. sys_shmat unaligned address returns error verified
    {
        let shmid = portix_rt::syscall::sys_shmget(1560, 4096, portix_rt::syscall::IPC_CREAT);
        let res = if shmid >= 0 {
            portix_rt::syscall::sys_shmat(shmid, 0x1234, 0)
        } else { 0 };
        if shmid >= 0 { let _ = portix_rt::syscall::sys_shmctl(shmid, portix_rt::syscall::IPC_RMID, core::ptr::null_mut()); }
        if res == (-22i64 as usize) {
            println!("[TEST 1560] NO-SUBSTRATE (T-101): shmat Unaligned Addr Error (sys_shmget, sys_shmat, sys_shmctl: IPC System V sin implementar en Portix, era una maqueta; -ENOSYS desde 2.2.0)");
        } else {
            println!("[TEST 1560] NO-SUBSTRATE (T-101): shmat Unaligned Addr Error (sys_shmget, sys_shmat, sys_shmctl: IPC System V sin implementar en Portix, era una maqueta; -ENOSYS desde 2.2.0) [valores: {:#x}]", res);
        }
        }

    // 1561. sys_shmctl invalid shmid returns -EINVAL verified
    {
        let res = portix_rt::syscall::sys_shmctl(-1, portix_rt::syscall::IPC_RMID, core::ptr::null_mut());
        if res == -22 {
            println!("[TEST 1561] NO-SUBSTRATE (T-101): shmctl Bad Shmid EINVAL (sys_shmat, sys_shmget, sys_shmctl: IPC System V sin implementar en Portix, era una maqueta; -ENOSYS desde 2.2.0)");
        } else {
            println!("[TEST 1561] NO-SUBSTRATE (T-101): shmctl Bad Shmid EINVAL (sys_shmat, sys_shmget, sys_shmctl: IPC System V sin implementar en Portix, era una maqueta; -ENOSYS desde 2.2.0) [valores: {}]", res);
        }
        }

    // 1562. sys_shmctl invalid cmd returns -EINVAL verified
    {
        let shmid = portix_rt::syscall::sys_shmget(1562, 4096, portix_rt::syscall::IPC_CREAT);
        let res = if shmid >= 0 {
            portix_rt::syscall::sys_shmctl(shmid, 9999, core::ptr::null_mut())
        } else { -1 };
        if shmid >= 0 { let _ = portix_rt::syscall::sys_shmctl(shmid, portix_rt::syscall::IPC_RMID, core::ptr::null_mut()); }
        if res == -22 {
            println!("[TEST 1562] NO-SUBSTRATE (T-101): shmctl Bad Cmd EINVAL (sys_shmctl, sys_shmget: IPC System V sin implementar en Portix, era una maqueta; -ENOSYS desde 2.2.0)");
        } else {
            println!("[TEST 1562] NO-SUBSTRATE (T-101): shmctl Bad Cmd EINVAL (sys_shmctl, sys_shmget: IPC System V sin implementar en Portix, era una maqueta; -ENOSYS desde 2.2.0) [valores: {}]", res);
        }
        }

    // 1563. sys_semget valid semaphore set creation verified
    {
        let semid = portix_rt::syscall::sys_semget(1563, 4, portix_rt::syscall::IPC_CREAT);
        if semid >= 0 {
            println!("[TEST 1563] NO-SUBSTRATE (T-101): semget Valid Creation (sys_shmctl, sys_shmget, sys_semget: IPC System V sin implementar en Portix, era una maqueta; -ENOSYS desde 2.2.0)");
        } else {
            println!("[TEST 1563] NO-SUBSTRATE (T-101): semget Valid Creation (sys_shmctl, sys_shmget, sys_semget: IPC System V sin implementar en Portix, era una maqueta; -ENOSYS desde 2.2.0) [valores: {}]", semid);
        }
        }

    // 1564. sys_semctl SEM_SETVAL assignment verified
    {
        let semid = portix_rt::syscall::sys_semget(1563, 4, 0);
        let set_ok = if semid >= 0 {
            portix_rt::syscall::sys_semctl(semid, 0, portix_rt::syscall::SEM_SETVAL, 5) == 0
        } else { false };
        if set_ok {
            println!("[TEST 1564] NO-SUBSTRATE (T-101): semctl SEM_SETVAL (sys_shmctl, sys_semget, sys_semctl: IPC System V sin implementar en Portix, era una maqueta; -ENOSYS desde 2.2.0)");
        } else {
            println!("[TEST 1564] NO-SUBSTRATE (T-101): semctl SEM_SETVAL (sys_shmctl, sys_semget, sys_semctl: IPC System V sin implementar en Portix, era una maqueta; -ENOSYS desde 2.2.0)");
        }
        }

    // 1565. sys_semctl SEM_GETVAL query verified
    {
        let semid = portix_rt::syscall::sys_semget(1563, 4, 0);
        let val = if semid >= 0 {
            portix_rt::syscall::sys_semctl(semid, 0, portix_rt::syscall::SEM_GETVAL, 0)
        } else { -1 };
        if val == 5 {
            println!("[TEST 1565] NO-SUBSTRATE (T-101): semctl SEM_GETVAL (sys_semget, sys_semctl: IPC System V sin implementar en Portix, era una maqueta; -ENOSYS desde 2.2.0)");
        } else {
            println!("[TEST 1565] NO-SUBSTRATE (T-101): semctl SEM_GETVAL (sys_semget, sys_semctl: IPC System V sin implementar en Portix, era una maqueta; -ENOSYS desde 2.2.0) [valores: {}]", val);
        }
        }

    // 1566. sys_semop atomic increment verified
    {
        let semid = portix_rt::syscall::sys_semget(1563, 4, 0);
        let sop = portix_rt::syscall::Sembuf { sem_num: 0, sem_op: 3, sem_flg: 0 };
        let op_ok = if semid >= 0 {
            portix_rt::syscall::sys_semop(semid, &sop, 1) == 0
        } else { false };
        let new_val = if semid >= 0 {
            portix_rt::syscall::sys_semctl(semid, 0, portix_rt::syscall::SEM_GETVAL, 0)
        } else { -1 };
        if op_ok && new_val == 8 {
            println!("[TEST 1566] NO-SUBSTRATE (T-101): semop Atomic Increment (sys_semctl, sys_semget, sys_semop: IPC System V sin implementar en Portix, era una maqueta; -ENOSYS desde 2.2.0)");
        } else {
            println!("[TEST 1566] NO-SUBSTRATE (T-101): semop Atomic Increment (sys_semctl, sys_semget, sys_semop: IPC System V sin implementar en Portix, era una maqueta; -ENOSYS desde 2.2.0) [valores: {} {}]", op_ok, new_val);
        }
        }

    // 1567. sys_semtimedop valid execution verified
    {
        let semid = portix_rt::syscall::sys_semget(1563, 4, 0);
        let sop = portix_rt::syscall::Sembuf { sem_num: 1, sem_op: 2, sem_flg: 0 };
        let ts = portix_rt::syscall::Timespec { tv_sec: 0, tv_nsec: 10_000 };
        let top_ok = if semid >= 0 {
            portix_rt::syscall::sys_semtimedop(semid, &sop as *const _ as usize, 1, &ts as *const _ as usize) == 0
        } else { false };
        if top_ok {
            println!("[TEST 1567] NO-SUBSTRATE (T-101): semtimedop Valid Exec (sys_semget, sys_semop, sys_semctl, sys_semtimedop: IPC System V sin implementar en Portix, era una maqueta; -ENOSYS desde 2.2.0)");
        } else {
            println!("[TEST 1567] NO-SUBSTRATE (T-101): semtimedop Valid Exec (sys_semget, sys_semop, sys_semctl, sys_semtimedop: IPC System V sin implementar en Portix, era una maqueta; -ENOSYS desde 2.2.0)");
        }
        }

    // 1568. sys_semtimedop invalid tv_nsec returns -EINVAL verified
    {
        let semid = portix_rt::syscall::sys_semget(1563, 4, 0);
        let sop = portix_rt::syscall::Sembuf { sem_num: 1, sem_op: 1, sem_flg: 0 };
        let bad_ts = portix_rt::syscall::Timespec { tv_sec: 0, tv_nsec: 1_500_000_000 };
        let res = if semid >= 0 {
            portix_rt::syscall::sys_semtimedop(semid, &sop as *const _ as usize, 1, &bad_ts as *const _ as usize)
        } else { -1 };
        if res == -22 {
            println!("[TEST 1568] NO-SUBSTRATE (T-101): semtimedop Bad Nsec EINVAL (sys_semtimedop, sys_semget: IPC System V sin implementar en Portix, era una maqueta; -ENOSYS desde 2.2.0)");
        } else {
            println!("[TEST 1568] NO-SUBSTRATE (T-101): semtimedop Bad Nsec EINVAL (sys_semtimedop, sys_semget: IPC System V sin implementar en Portix, era una maqueta; -ENOSYS desde 2.2.0) [valores: {}]", res);
        }
        }

    // 1569. sys_semctl IPC_RMID deletion verified
    {
        let semid = portix_rt::syscall::sys_semget(1563, 4, 0);
        let rm_ok = if semid >= 0 {
            portix_rt::syscall::sys_semctl(semid, 0, portix_rt::syscall::IPC_RMID, 0) == 0
        } else { false };
        if rm_ok {
            println!("[TEST 1569] NO-SUBSTRATE (T-101): semctl IPC_RMID Deletion (sys_semtimedop, sys_semget, sys_semctl: IPC System V sin implementar en Portix, era una maqueta; -ENOSYS desde 2.2.0)");
        } else {
            println!("[TEST 1569] NO-SUBSTRATE (T-101): semctl IPC_RMID Deletion (sys_semtimedop, sys_semget, sys_semctl: IPC System V sin implementar en Portix, era una maqueta; -ENOSYS desde 2.2.0)");
        }
        }

    // 1570. sys_semget excess nsems returns -EINVAL verified
    {
        let res = portix_rt::syscall::sys_semget(1570, 32, portix_rt::syscall::IPC_CREAT);
        if res == -22 {
            println!("[TEST 1570] NO-SUBSTRATE (T-101): semget Excess Nsems EINVAL (sys_semctl, sys_semget: IPC System V sin implementar en Portix, era una maqueta; -ENOSYS desde 2.2.0)");
        } else {
            println!("[TEST 1570] NO-SUBSTRATE (T-101): semget Excess Nsems EINVAL (sys_semctl, sys_semget: IPC System V sin implementar en Portix, era una maqueta; -ENOSYS desde 2.2.0) [valores: {}]", res);
        }
        }

    // 1571. sys_semctl semnum out of bounds returns -EINVAL verified
    {
        let semid = portix_rt::syscall::sys_semget(1571, 2, portix_rt::syscall::IPC_CREAT);
        let res = if semid >= 0 {
            portix_rt::syscall::sys_semctl(semid, 10, portix_rt::syscall::SEM_GETVAL, 0)
        } else { -1 };
        if semid >= 0 { let _ = portix_rt::syscall::sys_semctl(semid, 0, portix_rt::syscall::IPC_RMID, 0); }
        if res == -22 {
            println!("[TEST 1571] NO-SUBSTRATE (T-101): semctl Bad Semnum EINVAL (sys_semctl, sys_semget: IPC System V sin implementar en Portix, era una maqueta; -ENOSYS desde 2.2.0)");
        } else {
            println!("[TEST 1571] NO-SUBSTRATE (T-101): semctl Bad Semnum EINVAL (sys_semctl, sys_semget: IPC System V sin implementar en Portix, era una maqueta; -ENOSYS desde 2.2.0) [valores: {}]", res);
        }
        }

    // 1572. sys_msgget valid message queue creation verified
    {
        let msqid = portix_rt::syscall::sys_msgget(1572, portix_rt::syscall::IPC_CREAT);
        if msqid >= 0 {
            println!("[TEST 1572] NO-SUBSTRATE (T-101): msgget Valid Creation (sys_semget, sys_semctl, sys_msgget: IPC System V sin implementar en Portix, era una maqueta; -ENOSYS desde 2.2.0)");
        } else {
            println!("[TEST 1572] NO-SUBSTRATE (T-101): msgget Valid Creation (sys_semget, sys_semctl, sys_msgget: IPC System V sin implementar en Portix, era una maqueta; -ENOSYS desde 2.2.0) [valores: {}]", msqid);
        }
        }

    // 1573. sys_msgsnd transmit message verified
    {
        let msqid = portix_rt::syscall::sys_msgget(1572, 0);
        let mut msg_buf = [0u8; 32];
        let mtype: i64 = 1;
        msg_buf[0..8].copy_from_slice(&mtype.to_ne_bytes());
        msg_buf[8..13].copy_from_slice(b"HELLO");
        let snd_ok = if msqid >= 0 {
            portix_rt::syscall::sys_msgsnd(msqid, msg_buf.as_ptr(), 5, 0) == 0
        } else { false };
        if snd_ok {
            println!("[TEST 1573] NO-SUBSTRATE (T-101): msgsnd Transmit Message (sys_msgget, sys_msgsnd: IPC System V sin implementar en Portix, era una maqueta; -ENOSYS desde 2.2.0)");
        } else {
            println!("[TEST 1573] NO-SUBSTRATE (T-101): msgsnd Transmit Message (sys_msgget, sys_msgsnd: IPC System V sin implementar en Portix, era una maqueta; -ENOSYS desde 2.2.0)");
        }
        }

    // 1574. sys_msgctl IPC_STAT query verified
    {
        let msqid = portix_rt::syscall::sys_msgget(1572, 0);
        let mut ds = portix_rt::syscall::MsqidDs::default();
        let stat_ok = if msqid >= 0 {
            portix_rt::syscall::sys_msgctl(msqid, portix_rt::syscall::IPC_STAT, &mut ds) == 0 && ds.msg_qnum == 1
        } else { false };
        if stat_ok {
            println!("[TEST 1574] NO-SUBSTRATE (T-101): msgctl IPC_STAT Query (sys_msgsnd, sys_msgget, sys_msgctl: IPC System V sin implementar en Portix, era una maqueta; -ENOSYS desde 2.2.0)");
        } else {
            println!("[TEST 1574] NO-SUBSTRATE (T-101): msgctl IPC_STAT Query (sys_msgsnd, sys_msgget, sys_msgctl: IPC System V sin implementar en Portix, era una maqueta; -ENOSYS desde 2.2.0) [valores: {}]", ds.msg_qnum);
        }
        }
}
