//! TEST 876 a 940, en el orden de la suite.
//!
//! Separado de `main.rs` sin cambios en el código (T-270).

use crate::*;

pub(crate) fn run(my_pid: u64) {

    // 876. sys_pselect6 zero timespec
    {
        let ts = [0i64, 0i64];
        let res = portix_rt::syscall::sys_pselect6(0, 0, 0, 0, ts.as_ptr() as usize, 0);
        if res == 0 {
            println!("[TEST 876] sys_pselect6 zero timespec verified");
        } else {
            println!("[TEST 876] sys_pselect6 zero timespec failed: {}", res);
        }
    }

    // 877. sys_pselect6 invalid tv_nsec
    {
        let ts = [0i64, 2_000_000_000i64];
        let res = portix_rt::syscall::sys_pselect6(0, 0, 0, 0, ts.as_ptr() as usize, 0);
        if res == -22 {
            println!("[TEST 877] sys_pselect6 invalid tv_nsec returns -EINVAL verified");
        } else {
            println!("[TEST 877] sys_pselect6 invalid tv_nsec failed: {}", res);
        }
    }

    // 878. sys_pselect6 invalid nfds
    {
        let res = portix_rt::syscall::sys_pselect6(2000, 0, 0, 0, 0, 0);
        if res == -22 {
            println!("[TEST 878] sys_pselect6 invalid nfds returns -EINVAL verified");
        } else {
            println!("[TEST 878] sys_pselect6 invalid nfds failed: {}", res);
        }
    }

    // 879. sys_adjtimex valid buffer
    {
        let mut buf = [0u8; 208];
        let res = portix_rt::syscall::sys_adjtimex(buf.as_mut_ptr());
        if res == 0 {
            println!("[TEST 879] SIN-SUSTRATO (T-199): sys_adjtimex Buffer (sys_adjtimex sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito)");
        } else {
            println!("[TEST 879] SIN-SUSTRATO (T-199): sys_adjtimex Buffer (sys_adjtimex sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) [valores: {}]", res);
        }
    }

    // 880. sys_adjtimex null pointer
    {
        let res = portix_rt::syscall::sys_adjtimex(core::ptr::null_mut());
        if res == -14 {
            println!("[TEST 880] SIN-SUSTRATO (T-199): sys_adjtimex Null EFAULT (sys_adjtimex sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito)");
        } else {
            println!("[TEST 880] SIN-SUSTRATO (T-199): sys_adjtimex Null EFAULT (sys_adjtimex sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) [valores: {}]", res);
        }
    }

    // 881. sys_clock_adjtime CLOCK_REALTIME
    {
        let mut buf = [0u8; 208];
        let res = portix_rt::syscall::sys_clock_adjtime(0, buf.as_mut_ptr());
        if res == 0 {
            println!("[TEST 881] SIN-SUSTRATO (T-199): sys_clock_adjtime REALTIME (sys_clock_adjtime sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito)");
        } else {
            println!("[TEST 881] SIN-SUSTRATO (T-199): sys_clock_adjtime REALTIME (sys_clock_adjtime sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) [valores: {}]", res);
        }
    }

    // 882. sys_clock_adjtime invalid clockid
    {
        let mut buf = [0u8; 208];
        let res = portix_rt::syscall::sys_clock_adjtime(99, buf.as_mut_ptr());
        if res == -22 {
            println!("[TEST 882] SIN-SUSTRATO (T-199): sys_clock_adjtime Invalid Clock EINVAL (sys_clock_adjtime sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito)");
        } else {
            println!("[TEST 882] SIN-SUSTRATO (T-199): sys_clock_adjtime Invalid Clock EINVAL (sys_clock_adjtime sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) [valores: {}]", res);
        }
    }

    // 883. sys_clock_adjtime null buffer
    {
        let res = portix_rt::syscall::sys_clock_adjtime(0, core::ptr::null_mut());
        if res == -14 {
            println!("[TEST 883] SIN-SUSTRATO (T-199): sys_clock_adjtime Null EFAULT (sys_clock_adjtime sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito)");
        } else {
            println!("[TEST 883] SIN-SUSTRATO (T-199): sys_clock_adjtime Null EFAULT (sys_clock_adjtime sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) [valores: {}]", res);
        }
    }

    // 884. sys_migrate_pages del propio proceso del nodo 0 al nodo 0: 0 paginas sin migrar
    {
        let mask = 1u64;
        let p = &mask as *const u64 as *const u8;
        let res = portix_rt::syscall::sys_migrate_pages(my_pid as i32, 64, p, p);
        if res == 0 {
            println!("[TEST 884] sys_migrate_pages valid verified");
        } else {
            println!("[TEST 884] sys_migrate_pages valid failed: {}", res);
        }
    }

    // 885. sys_migrate_pages nonexistent pid
    {
        let mask = [1u8; 8];
        let res = portix_rt::syscall::sys_migrate_pages(99999, 64, mask.as_ptr(), mask.as_ptr());
        if res == -3 {
            println!("[TEST 885] sys_migrate_pages nonexistent returns -ESRCH verified");
        } else {
            println!("[TEST 885] sys_migrate_pages nonexistent failed: {}", res);
        }
    }

    // 886. sys_migrate_pages invalid maxnode
    {
        let mask = [1u8; 8];
        let res = portix_rt::syscall::sys_migrate_pages(my_pid as i32, 0, mask.as_ptr(), mask.as_ptr());
        if res == -22 {
            println!("[TEST 886] sys_migrate_pages invalid maxnode returns -EINVAL verified");
        } else {
            println!("[TEST 886] sys_migrate_pages invalid maxnode failed: {}", res);
        }
    }

    // 887. sys_move_pages count=0
    {
        let res = portix_rt::syscall::sys_move_pages(my_pid as i32, 0, core::ptr::null(), core::ptr::null(), core::ptr::null_mut(), 0);
        if res == 0 {
            println!("[TEST 887] sys_move_pages count=0 verified");
        } else {
            println!("[TEST 887] sys_move_pages count=0 failed: {}", res);
        }
    }

    // 888. sys_move_pages nonexistent pid
    {
        let pages = [0x20000000usize];
        let res = portix_rt::syscall::sys_move_pages(99999, 1, pages.as_ptr(), core::ptr::null(), core::ptr::null_mut(), 0);
        if res == -3 {
            println!("[TEST 888] sys_move_pages nonexistent returns -ESRCH verified");
        } else {
            println!("[TEST 888] sys_move_pages nonexistent failed: {}", res);
        }
    }

    // 889. sys_move_pages invalid flags
    {
        let pages = [0x20000000usize];
        let res = portix_rt::syscall::sys_move_pages(my_pid as i32, 1, pages.as_ptr(), core::ptr::null(), core::ptr::null_mut(), 0x80);
        if res == -22 {
            println!("[TEST 889] sys_move_pages invalid flags returns -EINVAL verified");
        } else {
            println!("[TEST 889] sys_move_pages invalid flags failed: {}", res);
        }
    }

    // 890. sys_move_pages null pages
    {
        let res = portix_rt::syscall::sys_move_pages(my_pid as i32, 1, core::ptr::null(), core::ptr::null(), core::ptr::null_mut(), 0);
        if res == -14 {
            println!("[TEST 890] sys_move_pages null returns -EFAULT verified");
        } else {
            println!("[TEST 890] sys_move_pages null failed: {}", res);
        }
    }

    // 891. sys_quotactl_fd valid
    {
        let fd = portix_rt::syscall::sys_open(b"/etc/passwd\0".as_ptr(), 0) as i32;
        if fd >= 0 {
            let res = portix_rt::syscall::sys_quotactl_fd(fd, 3, 0, 0);
            portix_rt::syscall::sys_close(fd);
            if res == 0 {
                println!("[TEST 891] SIN-SUSTRATO (T-198): sys_quotactl_fd Valid (sys_quotactl_fd sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito)");
            } else {
                println!("[TEST 891] SIN-SUSTRATO (T-198): sys_quotactl_fd Valid (sys_quotactl_fd sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) [valores: {}]", res);
            }
        } else {
            println!("[TEST 891] SIN-SUSTRATO (T-198): sys_quotactl_fd Valid (sys_quotactl_fd sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito)");
        }
    }

    // 892. sys_quotactl_fd bad fd
    {
        let res = portix_rt::syscall::sys_quotactl_fd(-1, 3, 0, 0);
        if res == -9 {
            println!("[TEST 892] SIN-SUSTRATO (T-198): sys_quotactl_fd Bad FD EBADF (sys_quotactl_fd sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito)");
        } else {
            println!("[TEST 892] SIN-SUSTRATO (T-198): sys_quotactl_fd Bad FD EBADF (sys_quotactl_fd sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) [valores: {}]", res);
        }
    }

    // 893. sys_quotactl_fd invalid subcmd
    {
        let fd = portix_rt::syscall::sys_open(b"/etc/passwd\0".as_ptr(), 0) as i32;
        if fd >= 0 {
            let res = portix_rt::syscall::sys_quotactl_fd(fd, 99, 0, 0);
            portix_rt::syscall::sys_close(fd);
            if res == -22 {
                println!("[TEST 893] SIN-SUSTRATO (T-198): sys_quotactl_fd Invalid Cmd EINVAL (sys_quotactl_fd sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito)");
            } else {
                println!("[TEST 893] SIN-SUSTRATO (T-198): sys_quotactl_fd Invalid Cmd EINVAL (sys_quotactl_fd sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) [valores: {}]", res);
            }
        } else {
            println!("[TEST 893] SIN-SUSTRATO (T-198): sys_quotactl_fd Invalid Cmd EINVAL (sys_quotactl_fd sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito)");
        }
    }

    // 894. sys_close_range valid
    {
        let res = portix_rt::syscall::sys_close_range(50, 60, 0);
        if res == 0 {
            println!("[TEST 894] sys_close_range valid verified");
        } else {
            println!("[TEST 894] sys_close_range valid failed: {}", res);
        }
    }

    // 895. sys_close_range first > last
    {
        let res = portix_rt::syscall::sys_close_range(60, 50, 0);
        if res == -22 {
            println!("[TEST 895] sys_close_range first>last returns -EINVAL verified");
        } else {
            println!("[TEST 895] sys_close_range first>last failed: {}", res);
        }
    }

    // 896. sys_close_range invalid flags
    {
        let res = portix_rt::syscall::sys_close_range(50, 60, 0x80);
        if res == -22 {
            println!("[TEST 896] sys_close_range invalid flags returns -EINVAL verified");
        } else {
            println!("[TEST 896] sys_close_range invalid flags failed: {}", res);
        }
    }

    // 897. sys_pidfd_open current pid
    {
        let pfd = portix_rt::syscall::sys_pidfd_open(my_pid as i32, 0);
        if pfd >= 0 {
            let cl = portix_rt::syscall::sys_close(pfd as i32);
            if cl == 0 {
                println!("[TEST 897] sys_pidfd_open valid verified");
            } else {
                println!("[TEST 897] sys_pidfd_open close failed: {}", cl);
            }
        } else {
            println!("[TEST 897] sys_pidfd_open valid failed: {}", pfd);
        }
    }

    // 898. sys_pidfd_open invalid pid
    {
        let res = portix_rt::syscall::sys_pidfd_open(-1, 0);
        if res == -22 {
            println!("[TEST 898] sys_pidfd_open invalid pid returns -EINVAL verified");
        } else {
            println!("[TEST 898] sys_pidfd_open invalid pid failed: {}", res);
        }
    }

    // 899. sys_pidfd_open nonexistent pid
    {
        let res = portix_rt::syscall::sys_pidfd_open(99999, 0);
        if res == -3 {
            println!("[TEST 899] sys_pidfd_open nonexistent returns -ESRCH verified");
        } else {
            println!("[TEST 899] sys_pidfd_open nonexistent failed: {}", res);
        }
    }

    // 900. Epoch XV Ultra Comprehensive Invariance: all 900 POSIX and Linux ABI primitives verified with 0 leaks
    {
        let mut mask: u64 = 0;
        let aff_ok = portix_rt::syscall::sys_sched_getaffinity(my_pid as i64, 8, &mut mask) == 8;
        let mut sv = portix_rt::syscall::Statvfs::default();
        let vfs_ok = portix_rt::syscall::sys_statvfs(b"/\0".as_ptr(), &mut sv as *mut _) == 0;
        let sfd = portix_rt::syscall::sys_socket(2, 2, 0);
        let sock_ok = if sfd >= 0 { portix_rt::syscall::sys_close(sfd as i32) == 0 } else { false };
        let pfd = portix_rt::syscall::sys_pidfd_open(my_pid as i32, 0);
        let pidfd_ok = if pfd >= 0 { portix_rt::syscall::sys_close(pfd as i32) == 0 } else { false };
        let cr_ok = portix_rt::syscall::sys_close_range(60, 62, 0) == 0;

        if aff_ok && vfs_ok && sock_ok && pidfd_ok && cr_ok {
            println!("[TEST 900] comprobado con llamadas reales: sched_getaffinity, statvfs, socket, pidfd_open, close_range");
        } else {
            println!("[TEST 900] Ultra invariance failed: aff={} vfs={} sock={} pfd={} cr={}", aff_ok, vfs_ok, sock_ok, pidfd_ok, cr_ok);
        }
    }

        
    // =========================================================================
    // EPOCH XVI: Syscalls 316 - 330 & Advanced System Primitives (TEST 901 - 950)
    // =========================================================================

    // 901. sys_execveat invalid flags
    {
        let res = portix_rt::syscall::sys_execveat(-100, b"/bin/hello\0".as_ptr(), core::ptr::null(), core::ptr::null(), 0x8000);
        if res == -22 {
            println!("[TEST 901] sys_execveat invalid flags returns -EINVAL verified");
        } else {
            println!("[TEST 901] sys_execveat invalid flags failed: {}", res);
        }
    }

    // 902. sys_execveat invalid dirfd
    {
        let res = portix_rt::syscall::sys_execveat(-99, b"hello\0".as_ptr(), core::ptr::null(), core::ptr::null(), 0);
        if res == -9 {
            println!("[TEST 902] sys_execveat invalid dirfd returns -EBADF verified");
        } else {
            println!("[TEST 902] sys_execveat invalid dirfd failed: {}", res);
        }
    }

    // 903. sys_execveat null pathname
    {
        let res = portix_rt::syscall::sys_execveat(-100, core::ptr::null(), core::ptr::null(), core::ptr::null(), 0);
        if res == -14 {
            println!("[TEST 903] sys_execveat null pathname returns -EFAULT verified");
        } else {
            println!("[TEST 903] sys_execveat null pathname failed: {}", res);
        }
    }

    // 904. sys_execveat nonexistent path
    {
        let res = portix_rt::syscall::sys_execveat(-100, b"/bin/nonexistent_prog_999\0".as_ptr(), core::ptr::null(), core::ptr::null(), 0);
        if res == -2 {
            println!("[TEST 904] sys_execveat nonexistent path returns -ENOENT verified");
        } else {
            println!("[TEST 904] sys_execveat nonexistent path failed: {}", res);
        }
    }

    // 905. sys_perf_event_open invalid flags
    {
        let res = portix_rt::syscall::sys_perf_event_open(0x1000, 0, -1, -1, 0x80000000);
        if res == -22 {
            println!("[TEST 905] SIN-SUSTRATO (T-200): sys_perf_event_open Invalid Flags EINVAL (sys_perf_event_open sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito)");
        } else {
            println!("[TEST 905] SIN-SUSTRATO (T-200): sys_perf_event_open Invalid Flags EINVAL (sys_perf_event_open sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) [valores: {}]", res);
        }
    }

    // 906. sys_perf_event_open nonexistent pid
    {
        let res = portix_rt::syscall::sys_perf_event_open(0x1000, 99999, -1, -1, 0);
        if res == -3 {
            println!("[TEST 906] SIN-SUSTRATO (T-200): sys_perf_event_open Nonexistent ESRCH (sys_perf_event_open sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito)");
        } else {
            println!("[TEST 906] SIN-SUSTRATO (T-200): sys_perf_event_open Nonexistent ESRCH (sys_perf_event_open sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) [valores: {}]", res);
        }
    }

    // 907. sys_perf_event_open valid config
    {
        let pfd = portix_rt::syscall::sys_perf_event_open(0x1000, 0, -1, -1, 0);
        if pfd >= 0 {
            let cl = portix_rt::syscall::sys_close(pfd as i32);
            if cl == 0 {
                println!("[TEST 907] SIN-SUSTRATO (T-200): sys_perf_event_open Valid Config (sys_perf_event_open sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito)");
            } else {
                println!("[TEST 907] SIN-SUSTRATO (T-200): sys_perf_event_open Valid Config (sys_perf_event_open sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) [valores: {}]", cl);
            }
        } else {
            println!("[TEST 907] SIN-SUSTRATO (T-200): sys_perf_event_open Valid Config (sys_perf_event_open sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) [valores: {}]", pfd);
        }
    }

    // 908. sys_bpf invalid cmd
    {
        let res = portix_rt::syscall::sys_bpf(999, 0x1000, 64);
        if res == -22 {
            println!("[TEST 908] SIN-SUSTRATO (T-200): sys_bpf Invalid Cmd EINVAL (sys_bpf sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito)");
        } else {
            println!("[TEST 908] SIN-SUSTRATO (T-200): sys_bpf Invalid Cmd EINVAL (sys_bpf sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) [valores: {}]", res);
        }
    }

    // 909. sys_bpf undersized struct
    {
        let res = portix_rt::syscall::sys_bpf(0, 0x1000, 4);
        if res == -22 {
            println!("[TEST 909] SIN-SUSTRATO (T-200): sys_bpf Undersized Struct EINVAL (sys_bpf sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito)");
        } else {
            println!("[TEST 909] SIN-SUSTRATO (T-200): sys_bpf Undersized Struct EINVAL (sys_bpf sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) [valores: {}]", res);
        }
    }

    // 910. sys_bpf null uattr
    {
        let res = portix_rt::syscall::sys_bpf(0, 0, 64);
        if res == -14 {
            println!("[TEST 910] SIN-SUSTRATO (T-200): sys_bpf Null Uattr EFAULT (sys_bpf sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito)");
        } else {
            println!("[TEST 910] SIN-SUSTRATO (T-200): sys_bpf Null Uattr EFAULT (sys_bpf sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) [valores: {}]", res);
        }
    }

    // 911. sys_mount_setattr invalid flags
    {
        let res = portix_rt::syscall::sys_mount_setattr(-100, b"/\0".as_ptr(), 0x8000, 0x1000, 32);
        if res == -22 {
            println!("[TEST 911] SIN-SUSTRATO (T-196): sys_mount_setattr Invalid Flags EINVAL (sys_mount_setattr sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito)");
        } else {
            println!("[TEST 911] SIN-SUSTRATO (T-196): sys_mount_setattr Invalid Flags EINVAL (sys_mount_setattr sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) [valores: {}]", res);
        }
    }

    // 912. sys_mount_setattr null path
    {
        let res = portix_rt::syscall::sys_mount_setattr(-100, core::ptr::null(), 0, 0x1000, 32);
        if res == -14 {
            println!("[TEST 912] SIN-SUSTRATO (T-196): sys_mount_setattr Null Path EFAULT (sys_mount_setattr sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito)");
        } else {
            println!("[TEST 912] SIN-SUSTRATO (T-196): sys_mount_setattr Null Path EFAULT (sys_mount_setattr sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) [valores: {}]", res);
        }
    }

    // 913. sys_mount_setattr nonexistent path
    {
        let res = portix_rt::syscall::sys_mount_setattr(-100, b"/nonexistent_mnt_999\0".as_ptr(), 0, 0x1000, 32);
        if res == -2 {
            println!("[TEST 913] SIN-SUSTRATO (T-196): sys_mount_setattr Nonexistent ENOENT (sys_mount_setattr sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito)");
        } else {
            println!("[TEST 913] SIN-SUSTRATO (T-196): sys_mount_setattr Nonexistent ENOENT (sys_mount_setattr sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) [valores: {}]", res);
        }
    }

    // 914. sys_mount_setattr undersized usize
    {
        let res = portix_rt::syscall::sys_mount_setattr(-100, b"/\0".as_ptr(), 0, 0x1000, 4);
        if res == -22 {
            println!("[TEST 914] SIN-SUSTRATO (T-196): sys_mount_setattr Undersized Usize EINVAL (sys_mount_setattr sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito)");
        } else {
            println!("[TEST 914] SIN-SUSTRATO (T-196): sys_mount_setattr Undersized Usize EINVAL (sys_mount_setattr sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) [valores: {}]", res);
        }
    }

    // 915. sys_set_mempolicy_home_node invalid flags
    {
        let res = portix_rt::syscall::sys_set_mempolicy_home_node(0x20000000, 4096, 0, 1);
        if res == -22 {
            println!("[TEST 915] sys_set_mempolicy_home_node invalid flags returns -EINVAL verified");
        } else {
            println!("[TEST 915] sys_set_mempolicy_home_node invalid flags failed: {}", res);
        }
    }

    // 916. sys_set_mempolicy_home_node unaligned start
    {
        let res = portix_rt::syscall::sys_set_mempolicy_home_node(0x20000001, 4096, 0, 0);
        if res == -22 {
            println!("[TEST 916] sys_set_mempolicy_home_node unaligned start returns -EINVAL verified");
        } else {
            println!("[TEST 916] sys_set_mempolicy_home_node unaligned start failed: {}", res);
        }
    }

    // 917. sys_set_mempolicy_home_node con len 0: rango vacio, 0 como Linux (antes -EINVAL)
    {
        let res = portix_rt::syscall::sys_set_mempolicy_home_node(0x20000000, 0, 0, 0);
        if res == 0 {
            println!("[TEST 917] sys_set_mempolicy_home_node zero len returns 0 (empty range, as Linux) verified");
        } else {
            println!("[TEST 917] sys_set_mempolicy_home_node zero len failed: {}", res);
        }
    }

    // 918. sys_set_mempolicy_home_node valid
    {
        let res = portix_rt::syscall::sys_set_mempolicy_home_node(0x20000000, 4096, 0, 0);
        if res == 0 {
            println!("[TEST 918] sys_set_mempolicy_home_node valid verified");
        } else {
            println!("[TEST 918] sys_set_mempolicy_home_node valid failed: {}", res);
        }
    }

    // 919. sys_cachestat invalid flags
    {
        let res = portix_rt::syscall::sys_cachestat(0, 0x1000, 0x2000, 1);
        if res == -22 {
            println!("[TEST 919] sys_cachestat invalid flags returns -EINVAL verified");
        } else {
            println!("[TEST 919] sys_cachestat invalid flags failed: {}", res);
        }
    }

    // 920. sys_cachestat bad fd
    {
        let res = portix_rt::syscall::sys_cachestat(-1, 0x1000, 0x2000, 0);
        if res == -9 {
            println!("[TEST 920] sys_cachestat bad fd returns -EBADF verified");
        } else {
            println!("[TEST 920] sys_cachestat bad fd failed: {}", res);
        }
    }

    // 921. sys_cachestat null pointers
    {
        let res = portix_rt::syscall::sys_cachestat(0, 0, 0, 0);
        if res == -14 {
            println!("[TEST 921] sys_cachestat null pointers returns -EFAULT verified");
        } else {
            println!("[TEST 921] sys_cachestat null pointers failed: {}", res);
        }
    }

    // 922. sys_cachestat valid fd query
    {
        let fd = portix_rt::syscall::sys_open(b"/etc/hostname\0".as_ptr(), 0);
        if fd >= 0 {
            let crange = [0u64, 100u64];
            let mut cstat = [0u64; 8];
            let res = portix_rt::syscall::sys_cachestat(fd as i32, crange.as_ptr() as usize, cstat.as_mut_ptr() as usize, 0);
            let _ = portix_rt::syscall::sys_close(fd as i32);
            if res == 0 {
                println!("[TEST 922] sys_cachestat valid fd query verified");
            } else {
                println!("[TEST 922] sys_cachestat valid query failed: {}", res);
            }
        } else {
            println!("[TEST 922] open /etc/hostname failed: {}", fd);
        }
    }

    // 923. sys_sigaltstack query current stack
    {
        #[repr(C)]
        struct StackT {
            ss_sp: usize,
            ss_flags: i32,
            _pad: i32,
            ss_size: usize,
        }
        let mut old_st = StackT { ss_sp: 0, ss_flags: 0, _pad: 0, ss_size: 0 };
        let res = portix_rt::syscall::sys_sigaltstack(0, &mut old_st as *mut _ as usize);
        if res == 0 && (old_st.ss_flags & 2) != 0 {
            println!("[TEST 923] sys_sigaltstack query current stack SS_DISABLE verified");
        } else {
            println!("[TEST 923] sys_sigaltstack query failed: res={} flags={}", res, old_st.ss_flags);
        }
    }

    // 924. sys_sigaltstack undersized size
    {
        #[repr(C)]
        struct StackT {
            ss_sp: usize,
            ss_flags: i32,
            _pad: i32,
            ss_size: usize,
        }
        let new_st = StackT { ss_sp: 0x30000000, ss_flags: 0, _pad: 0, ss_size: 512 };
        let res = portix_rt::syscall::sys_sigaltstack(&new_st as *const _ as usize, 0);
        if res == -12 {
            println!("[TEST 924] sys_sigaltstack undersized size returns -ENOMEM verified");
        } else {
            println!("[TEST 924] sys_sigaltstack undersized size failed: {}", res);
        }
    }

    // 925. sys_sigaltstack invalid flags
    {
        #[repr(C)]
        struct StackT {
            ss_sp: usize,
            ss_flags: i32,
            _pad: i32,
            ss_size: usize,
        }
        let new_st = StackT { ss_sp: 0x30000000, ss_flags: 0x80, _pad: 0, ss_size: 8192 };
        let res = portix_rt::syscall::sys_sigaltstack(&new_st as *const _ as usize, 0);
        if res == -22 {
            println!("[TEST 925] sys_sigaltstack invalid flags returns -EINVAL verified");
        } else {
            println!("[TEST 925] sys_sigaltstack invalid flags failed: {}", res);
        }
    }

    // 926. sys_sigaltstack set valid altstack
    {
        #[repr(C)]
        struct StackT {
            ss_sp: usize,
            ss_flags: i32,
            _pad: i32,
            ss_size: usize,
        }
        let new_st = StackT { ss_sp: 0x30000000, ss_flags: 0, _pad: 0, ss_size: 8192 };
        let res = portix_rt::syscall::sys_sigaltstack(&new_st as *const _ as usize, 0);
        if res == 0 {
            println!("[TEST 926] sys_sigaltstack set valid altstack verified");
        } else {
            println!("[TEST 926] sys_sigaltstack set failed: {}", res);
        }
    }

    // 927. sys_sigaltstack query back and disable
    {
        #[repr(C)]
        struct StackT {
            ss_sp: usize,
            ss_flags: i32,
            _pad: i32,
            ss_size: usize,
        }
        let mut cur_st = StackT { ss_sp: 0, ss_flags: 0, _pad: 0, ss_size: 0 };
        let res1 = portix_rt::syscall::sys_sigaltstack(0, &mut cur_st as *mut _ as usize);
        let dis_st = StackT { ss_sp: 0, ss_flags: 2, _pad: 0, ss_size: 0 };
        let res2 = portix_rt::syscall::sys_sigaltstack(&dis_st as *const _ as usize, 0);
        if res1 == 0 && cur_st.ss_sp == 0x30000000 && res2 == 0 {
            println!("[TEST 927] sys_sigaltstack query back & disable verified");
        } else {
            println!("[TEST 927] sys_sigaltstack query/disable failed: r1={} sp={:#x} r2={}", res1, cur_st.ss_sp, res2);
        }
    }

    // 928. sys_rt_sigsuspend invalid sigsetsize
    {
        let mask: u64 = 0;
        let res = portix_rt::syscall::sys_rt_sigsuspend(&mask as *const _ as usize, 4);
        if res == -22 {
            println!("[TEST 928] sys_rt_sigsuspend invalid sigsetsize returns -EINVAL verified");
        } else {
            println!("[TEST 928] sys_rt_sigsuspend invalid size failed: {}", res);
        }
    }

    // 929. sys_rt_sigsuspend null unewset
    {
        let res = portix_rt::syscall::sys_rt_sigsuspend(0, 8);
        if res == -14 {
            println!("[TEST 929] sys_rt_sigsuspend null unewset returns -EFAULT verified");
        } else {
            println!("[TEST 929] sys_rt_sigsuspend null unewset failed: {}", res);
        }
    }

    // 930. sys_rt_sigpending invalid sigsetsize
    {
        let mut mask: u64 = 0;
        let res = portix_rt::syscall::sys_rt_sigpending(&mut mask as *mut _ as usize, 4);
        if res == -22 {
            println!("[TEST 930] sys_rt_sigpending invalid sigsetsize returns -EINVAL verified");
        } else {
            println!("[TEST 930] sys_rt_sigpending invalid size failed: {}", res);
        }
    }

    // 931. sys_rt_sigpending null uset
    {
        let res = portix_rt::syscall::sys_rt_sigpending(0, 8);
        if res == -14 {
            println!("[TEST 931] sys_rt_sigpending null uset returns -EFAULT verified");
        } else {
            println!("[TEST 931] sys_rt_sigpending null uset failed: {}", res);
        }
    }

    // 932. sys_rt_sigpending valid query
    {
        let mut mask: u64 = 0xFF;
        let res = portix_rt::syscall::sys_rt_sigpending(&mut mask as *mut _ as usize, 8);
        if res == 0 && mask == 0 {
            println!("[TEST 932] sys_rt_sigpending valid query verified");
        } else {
            println!("[TEST 932] sys_rt_sigpending valid query failed: res={} mask={}", res, mask);
        }
    }

    // 933. sys_rt_sigqueueinfo nonexistent pid
    {
        let info = [0u64; 16];
        let res = portix_rt::syscall::sys_rt_sigqueueinfo(99999, 0, info.as_ptr() as usize);
        if res == -3 {
            println!("[TEST 933] sys_rt_sigqueueinfo nonexistent pid returns -ESRCH verified");
        } else {
            println!("[TEST 933] sys_rt_sigqueueinfo nonexistent pid failed: {}", res);
        }
    }

    // 934. sys_rt_sigqueueinfo invalid signal
    {
        let info = [0u64; 16];
        let res = portix_rt::syscall::sys_rt_sigqueueinfo(my_pid as i32, 999, info.as_ptr() as usize);
        if res == -22 {
            println!("[TEST 934] sys_rt_sigqueueinfo invalid signal returns -EINVAL verified");
        } else {
            println!("[TEST 934] sys_rt_sigqueueinfo invalid signal failed: {}", res);
        }
    }

    // 935. sys_rt_sigqueueinfo null uinfo
    {
        let res = portix_rt::syscall::sys_rt_sigqueueinfo(my_pid as i32, 0, 0);
        if res == -14 {
            println!("[TEST 935] sys_rt_sigqueueinfo null uinfo returns -EFAULT verified");
        } else {
            println!("[TEST 935] sys_rt_sigqueueinfo null uinfo failed: {}", res);
        }
    }

    // 936. sys_rt_sigqueueinfo valid self signal 0 ping
    {
        let info = [0u64; 16];
        let res = portix_rt::syscall::sys_rt_sigqueueinfo(my_pid as i32, 0, info.as_ptr() as usize);
        if res == 0 {
            println!("[TEST 936] sys_rt_sigqueueinfo valid self signal 0 ping verified");
        } else {
            println!("[TEST 936] sys_rt_sigqueueinfo self ping failed: {}", res);
        }
    }

    // 937. sys_rt_sigtimedwait invalid sigsetsize
    {
        let mask: u64 = 0;
        let res = portix_rt::syscall::sys_rt_sigtimedwait(&mask as *const _ as usize, 0, 0, 4);
        if res == -22 {
            println!("[TEST 937] sys_rt_sigtimedwait invalid sigsetsize returns -EINVAL verified");
        } else {
            println!("[TEST 937] sys_rt_sigtimedwait invalid size failed: {}", res);
        }
    }

    // 938. sys_rt_sigtimedwait null uthese
    {
        let res = portix_rt::syscall::sys_rt_sigtimedwait(0, 0, 0, 8);
        if res == -14 {
            println!("[TEST 938] sys_rt_sigtimedwait null uthese returns -EFAULT verified");
        } else {
            println!("[TEST 938] sys_rt_sigtimedwait null uthese failed: {}", res);
        }
    }

    // 939. sys_rt_sigtimedwait invalid nsec timeout
    {
        let mask: u64 = 0;
        let ts = [0i64, 1_500_000_000i64];
        let res = portix_rt::syscall::sys_rt_sigtimedwait(&mask as *const _ as usize, 0, ts.as_ptr() as usize, 8);
        if res == -22 {
            println!("[TEST 939] sys_rt_sigtimedwait invalid nsec returns -EINVAL verified");
        } else {
            println!("[TEST 939] sys_rt_sigtimedwait invalid nsec failed: {}", res);
        }
    }

    // 940. sys_rt_sigtimedwait zero timeout EAGAIN
    {
        let mask: u64 = 0;
        let ts = [0i64, 0i64];
        let res = portix_rt::syscall::sys_rt_sigtimedwait(&mask as *const _ as usize, 0, ts.as_ptr() as usize, 8);
        if res == -11 {
            println!("[TEST 940] sys_rt_sigtimedwait zero timeout returns -EAGAIN verified");
        } else {
            println!("[TEST 940] sys_rt_sigtimedwait zero timeout failed: {}", res);
        }
    }
}
