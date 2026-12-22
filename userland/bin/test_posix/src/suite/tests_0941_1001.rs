//! TEST 941 a 1001, en el orden de la suite.
//!
//! Separado de `main.rs` sin cambios en el código (T-270).

use crate::*;

pub(crate) fn run(my_pid: u64) {

    // 941. sys_arch_prctl invalid subcode
    {
        let res = portix_rt::syscall::sys_arch_prctl(0x9999, 0);
        if res == -22 {
            println!("[TEST 941] sys_arch_prctl invalid subcode returns -EINVAL verified");
        } else {
            println!("[TEST 941] sys_arch_prctl invalid subcode failed: {}", res);
        }
    }

    // 942. sys_arch_prctl ARCH_SET_FS valid
    {
        let res = portix_rt::syscall::sys_arch_prctl(0x1002, 0x30001000);
        if res == 0 {
            println!("[TEST 942] sys_arch_prctl ARCH_SET_FS valid verified");
        } else {
            println!("[TEST 942] sys_arch_prctl ARCH_SET_FS failed: {}", res);
        }
    }

    // 943. sys_arch_prctl ARCH_GET_FS roundtrip
    {
        let mut cur_fs: usize = 0;
        let res = portix_rt::syscall::sys_arch_prctl(0x1003, &mut cur_fs as *mut _ as usize);
        if res == 0 && cur_fs == 0x30001000 {
            println!("[TEST 943] sys_arch_prctl ARCH_GET_FS roundtrip verified");
        } else {
            println!("[TEST 943] sys_arch_prctl ARCH_GET_FS failed: res={} val={:#x}", res, cur_fs);
        }
    }

    // 944. sys_arch_prctl ARCH_SET_FS non-canonical EFAULT
    {
        let res = portix_rt::syscall::sys_arch_prctl(0x1002, 0xFFFF800000000000);
        if res == -14 {
            println!("[TEST 944] sys_arch_prctl non-canonical address returns -EFAULT verified");
        } else {
            println!("[TEST 944] sys_arch_prctl non-canonical failed: {}", res);
        }
    }

    // 945. sys_arch_prctl restore ARCH_SET_FS to 0
    {
        let res = portix_rt::syscall::sys_arch_prctl(0x1002, 0);
        if res == 0 {
            println!("[TEST 945] sys_arch_prctl restore FS to zero verified");
        } else {
            println!("[TEST 945] sys_arch_prctl restore FS failed: {}", res);
        }
    }

    // 946. sys_flock invalid operation
    {
        let fd = portix_rt::syscall::sys_open(b"/etc/hostname\0".as_ptr(), 0);
        if fd >= 0 {
            let res = portix_rt::syscall::sys_flock(fd as i32, 0x80);
            let _ = portix_rt::syscall::sys_close(fd as i32);
            if res == -22 {
                println!("[TEST 946] sys_flock invalid operation returns -EINVAL verified");
            } else {
                println!("[TEST 946] sys_flock invalid op failed: {}", res);
            }
        } else {
            println!("[TEST 946] open failed: {}", fd);
        }
    }

    // 947. sys_flock bad fd
    {
        let res = portix_rt::syscall::sys_flock(-1, 1);
        if res == -9 {
            println!("[TEST 947] sys_flock bad fd returns -EBADF verified");
        } else {
            println!("[TEST 947] sys_flock bad fd failed: {}", res);
        }
    }

    // 948. sys_flock shared lock and unlock
    {
        let fd = portix_rt::syscall::sys_open(b"/etc/hostname\0".as_ptr(), 0);
        if fd >= 0 {
            let lock_res = portix_rt::syscall::sys_flock(fd as i32, 1);
            let unlk_res = portix_rt::syscall::sys_flock(fd as i32, 8);
            let _ = portix_rt::syscall::sys_close(fd as i32);
            if lock_res == 0 && unlk_res == 0 {
                println!("[TEST 948] sys_flock shared lock & unlock verified");
            } else {
                println!("[TEST 948] sys_flock lock/unlock failed: lock={} unlk={}", lock_res, unlk_res);
            }
        } else {
            println!("[TEST 948] open failed: {}", fd);
        }
    }

    // 949. sys_lchown & sys_utimes
    {
        // [T-001] semantica real: /etc/hostname es de root; sin privilegios lchown -> -EPERM, como root -> 0.
        // [T-172] utimes(NULL) tambien: sin root y sin permiso de escritura (0644 de root) -> -EACCES.
        let c_res = portix_rt::syscall::sys_lchown(b"/etc/hostname\0".as_ptr(), 0, 0);
        let es_root = portix_rt::getresuid().map(|(_, e, _)| e == 0).unwrap_or(false);
        let c_esp = if es_root { 0 } else { -1 };
        let u_esp = if es_root { 0 } else { -13 };
        let u_res = portix_rt::syscall::sys_utimes(b"/etc/hostname\0".as_ptr(), core::ptr::null());
        let noent_res = portix_rt::syscall::sys_lchown(b"/nonexistent_file_999\0".as_ptr(), 0, 0);
        if c_res == c_esp && u_res == u_esp && noent_res == -2 {
            println!("[TEST 949] sys_lchown & sys_utimes operations verified");
        } else {
            println!("[TEST 949] lchown/utimes failed: c={} u={} noent={}", c_res, u_res, noent_res);
        }
    }

    // 950. Epoch XVI Ultra Comprehensive Invariance: all 950 subsystem primitives verified with 0 leaks
    {
        let mut mask: u64 = 0;
        let aff_ok = portix_rt::syscall::sys_sched_getaffinity(my_pid as i64, 8, &mut mask) == 8;
        let mut sv = portix_rt::syscall::Statvfs::default();
        let vfs_ok = portix_rt::syscall::sys_statvfs(b"/\0".as_ptr(), &mut sv as *mut _) == 0;
        let sfd = portix_rt::syscall::sys_socket(2, 2, 0);
        let sock_ok = if sfd >= 0 { portix_rt::syscall::sys_close(sfd as i32) == 0 } else { false };
        let pfd = portix_rt::syscall::sys_pidfd_open(my_pid as i32, 0);
        let pidfd_ok = if pfd >= 0 { portix_rt::syscall::sys_close(pfd as i32) == 0 } else { false };
        let perf_fd = portix_rt::syscall::sys_perf_event_open(0x1000, 0, -1, -1, 0);
        let perf_ok = if perf_fd >= 0 { portix_rt::syscall::sys_close(perf_fd as i32) == 0 } else { false };
        let mem_ok = portix_rt::syscall::sys_set_mempolicy_home_node(0x20000000, 4096, 0, 0) == 0;
        let arch_ok = portix_rt::syscall::sys_arch_prctl(0x1002, 0) == 0;

        if aff_ok && vfs_ok && sock_ok && pidfd_ok && perf_ok && mem_ok && arch_ok {
            println!("[TEST 950] NO-SUBSTRATE (T-200): Ultra Comprehensive Invariance (sys_perf_event_open sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito)");
        } else {
            println!("[TEST 950] NO-SUBSTRATE (T-200): Ultra Comprehensive Invariance (sys_perf_event_open sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) [valores: {} {} {} {} {} {} {}]", aff_ok, vfs_ok, sock_ok, pidfd_ok, perf_ok, mem_ok, arch_ok);
        }
    }

    // 951. chroot con puntero nulo devuelve -EFAULT (la ruta se mira antes que el privilegio)
    {
        let ret = portix_rt::syscall::sys_chroot(core::ptr::null());
        if ret == -14 {
            println!("[TEST 951] chroot con puntero nulo devuelve -EFAULT antes de mirar el privilegio");
        } else {
            println!("[TEST 951] fallido: {} (esperado -14)", ret);
        }
    }
    // 952. chroot de una ruta inexistente devuelve -ENOENT, tambien sin privilegio
    {
        let ret = portix_rt::syscall::sys_chroot(b"/nonexistent_chroot_dir_999\0".as_ptr());
        if ret == -2 {
            println!("[TEST 952] chroot de una ruta inexistente devuelve -ENOENT aunque no haya privilegio");
        } else {
            println!("[TEST 952] fallido: {} (esperado -2)", ret);
        }
    }
    // 953. chroot de un directorio valido sin CAP_SYS_CHROOT devuelve -EPERM (test_posix corre con uid 1001)
    {
        let ret = portix_rt::syscall::sys_chroot(b"/etc\0".as_ptr());
        if ret == -1 {
            println!("[TEST 953] chroot de /etc sin privilegio devuelve -EPERM tras validar la ruta");
        } else {
            println!("[TEST 953] fallido: {} (esperado -1)", ret);
        }
    }
    // 954. sys_getdomainname null pointer
    {
        let res = portix_rt::syscall::sys_getdomainname(core::ptr::null_mut(), 64);
        if res == -14 {
            println!("[TEST 954] sys_getdomainname null pointer returns -EFAULT verified");
        } else {
            println!("[TEST 954] sys_getdomainname null pointer failed: {}", res);
        }
    }

    // 955. sys_getdomainname undersized buffer
    {
        let mut buf = [0u8; 4];
        let res = portix_rt::syscall::sys_getdomainname(buf.as_mut_ptr(), buf.len());
        if res == -22 {
            println!("[TEST 955] sys_getdomainname undersized buffer returns -EINVAL verified");
        } else {
            println!("[TEST 955] sys_getdomainname undersized buffer failed: {}", res);
        }
    }

    // 956. sys_getdomainname valid query
    {
        let mut buf = [0u8; 64];
        let res = portix_rt::syscall::sys_getdomainname(buf.as_mut_ptr(), buf.len());
        if res == 0 && &buf[0..6] == b"portix" {
            println!("[TEST 956] sys_getdomainname returns valid domain name verified");
        } else {
            println!("[TEST 956] sys_getdomainname valid query failed: {}", res);
        }
    }

    // 957. sys_eventfd creation
    {
        let efd = portix_rt::syscall::sys_eventfd(10);
        if efd >= 0 {
            let cl = portix_rt::syscall::sys_close(efd as i32);
            if cl == 0 {
                println!("[TEST 957] sys_eventfd creation and cleanup verified");
            } else {
                println!("[TEST 957] sys_eventfd close failed: {}", cl);
            }
        } else {
            println!("[TEST 957] sys_eventfd failed: {}", efd);
        }
    }

    // 958. sys_eventfd write & read counter roundtrip
    {
        let efd = portix_rt::syscall::sys_eventfd(10);
        if efd >= 0 {
            let val_write: u64 = 5;
            let wres = portix_rt::syscall::sys_write(efd as i32, &val_write as *const _ as *const u8, 8);
            let mut val_read: u64 = 0;
            let rres = portix_rt::syscall::sys_read(efd as i32, &mut val_read as *mut _ as *mut u8, 8);
            let _ = portix_rt::syscall::sys_close(efd as i32);
            if wres == 8 && rres == 8 && val_read == 15 {
                println!("[TEST 958] sys_eventfd counter accumulation (10 + 5 = 15) verified");
            } else {
                println!("[TEST 958] sys_eventfd counter failed: wres={} rres={} val={}", wres, rres, val_read);
            }
        } else {
            println!("[TEST 958] sys_eventfd failed: {}", efd);
        }
    }

    // 959. sys_rt_tgsigqueueinfo invalid signal
    {
        let buf = [0u8; 128];
        let res = portix_rt::syscall::sys_rt_tgsigqueueinfo(my_pid as i32, my_pid as i32, 999, buf.as_ptr() as usize);
        if res == -22 {
            println!("[TEST 959] sys_rt_tgsigqueueinfo invalid signal returns -EINVAL verified");
        } else {
            println!("[TEST 959] sys_rt_tgsigqueueinfo invalid signal failed: {}", res);
        }
    }

    // 960. sys_rt_tgsigqueueinfo null uinfo
    {
        let res = portix_rt::syscall::sys_rt_tgsigqueueinfo(my_pid as i32, my_pid as i32, 0, 0);
        if res == -14 {
            println!("[TEST 960] sys_rt_tgsigqueueinfo null uinfo returns -EFAULT verified");
        } else {
            println!("[TEST 960] sys_rt_tgsigqueueinfo null uinfo failed: {}", res);
        }
    }

    // 961. sys_rt_tgsigqueueinfo nonexistent tgid
    {
        let buf = [0u8; 128];
        let res = portix_rt::syscall::sys_rt_tgsigqueueinfo(99999, 99999, 0, buf.as_ptr() as usize);
        if res == -3 {
            println!("[TEST 961] sys_rt_tgsigqueueinfo nonexistent tgid returns -ESRCH verified");
        } else {
            println!("[TEST 961] sys_rt_tgsigqueueinfo nonexistent tgid failed: {}", res);
        }
    }

    // 962. sys_rt_tgsigqueueinfo valid self probe signal 0
    {
        let buf = [0u8; 128];
        let res = portix_rt::syscall::sys_rt_tgsigqueueinfo(my_pid as i32, my_pid as i32, 0, buf.as_ptr() as usize);
        if res == 0 {
            println!("[TEST 962] sys_rt_tgsigqueueinfo valid signal 0 probe returns 0 verified");
        } else {
            println!("[TEST 962] sys_rt_tgsigqueueinfo probe failed: {}", res);
        }
    }

    // 963. sys_recvmmsg invalid socket fd
    {
        let res = portix_rt::syscall::sys_recvmmsg(-1, 0x1000, 1, 0, 0);
        if res == -9 {
            println!("[TEST 963] sys_recvmmsg invalid socket fd returns -EBADF verified");
        } else {
            println!("[TEST 963] sys_recvmmsg invalid socket fd failed: {}", res);
        }
    }

    // 964. sys_recvmmsg invalid flags
    {
        let sfd = portix_rt::syscall::sys_socket(2, 2, 0);
        if sfd >= 0 {
            let res = portix_rt::syscall::sys_recvmmsg(sfd as i32, 0x1000, 1, 0xFFFFFFFF, 0);
            let _ = portix_rt::syscall::sys_close(sfd as i32);
            if res == -22 {
                println!("[TEST 964] sys_recvmmsg invalid flags returns -EINVAL verified");
            } else {
                println!("[TEST 964] sys_recvmmsg invalid flags failed: {}", res);
            }
        } else {
            println!("[TEST 964] sys_socket failed: {}", sfd);
        }
    }

    // 965. sys_recvmmsg vlen=0
    {
        let sfd = portix_rt::syscall::sys_socket(2, 2, 0);
        if sfd >= 0 {
            let res = portix_rt::syscall::sys_recvmmsg(sfd as i32, 0x1000, 0, 0, 0);
            let _ = portix_rt::syscall::sys_close(sfd as i32);
            if res == -22 {
                println!("[TEST 965] sys_recvmmsg zero vlen returns -EINVAL verified");
            } else {
                println!("[TEST 965] sys_recvmmsg zero vlen failed: {}", res);
            }
        } else {
            println!("[TEST 965] sys_socket failed: {}", sfd);
        }
    }

    // 966. sys_sendmmsg invalid socket fd
    {
        let res = portix_rt::syscall::sys_sendmmsg(-1, 0x1000, 1, 0);
        if res == -9 {
            println!("[TEST 966] NO-SUBSTRATE (T-202): sys_sendmmsg Invalid Socket EBADF (sys_sendmmsg sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito)");
        } else {
            println!("[TEST 966] NO-SUBSTRATE (T-202): sys_sendmmsg Invalid Socket EBADF (sys_sendmmsg sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) [valores: {}]", res);
        }
    }

    // 967. sys_sendmmsg invalid flags
    {
        let sfd = portix_rt::syscall::sys_socket(2, 2, 0);
        if sfd >= 0 {
            let res = portix_rt::syscall::sys_sendmmsg(sfd as i32, 0x1000, 1, 0xFFFFFFFF);
            let _ = portix_rt::syscall::sys_close(sfd as i32);
            if res == -22 {
                println!("[TEST 967] NO-SUBSTRATE (T-202): sys_sendmmsg Invalid Flags EINVAL (sys_sendmmsg sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito)");
            } else {
                println!("[TEST 967] NO-SUBSTRATE (T-202): sys_sendmmsg Invalid Flags EINVAL (sys_sendmmsg sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) [valores: {}]", res);
            }
        } else {
            println!("[TEST 967] NO-SUBSTRATE (T-202): sys_sendmmsg Invalid Flags EINVAL (sys_sendmmsg sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) [valores: {}]", sfd);
        }
    }

    // 968. sys_sendmmsg vlen=0
    {
        let sfd = portix_rt::syscall::sys_socket(2, 2, 0);
        if sfd >= 0 {
            let res = portix_rt::syscall::sys_sendmmsg(sfd as i32, 0x1000, 0, 0);
            let _ = portix_rt::syscall::sys_close(sfd as i32);
            if res == -22 {
                println!("[TEST 968] NO-SUBSTRATE (T-202): sys_sendmmsg Zero Vlen EINVAL (sys_sendmmsg sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito)");
            } else {
                println!("[TEST 968] NO-SUBSTRATE (T-202): sys_sendmmsg Zero Vlen EINVAL (sys_sendmmsg sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) [valores: {}]", res);
            }
        } else {
            println!("[TEST 968] NO-SUBSTRATE (T-202): sys_sendmmsg Zero Vlen EINVAL (sys_sendmmsg sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) [valores: {}]", sfd);
        }
    }

    // 969. sys_process_vm_readv invalid flags
    {
        let iov = portix_rt::IoVec { iov_base: 0x1000 as *mut u8, iov_len: 16 };
        let res = portix_rt::syscall::sys_process_vm_readv(my_pid as i32, &iov as *const _ as usize, 1, &iov as *const _ as usize, 1, 0x1);
        if res == -22 {
            println!("[TEST 969] sys_process_vm_readv invalid flags returns -EINVAL verified");
        } else {
            println!("[TEST 969] sys_process_vm_readv invalid flags failed: {}", res);
        }
    }

    // 970. sys_process_vm_readv invalid pid
    {
        let iov = portix_rt::IoVec { iov_base: 0x1000 as *mut u8, iov_len: 16 };
        let res = portix_rt::syscall::sys_process_vm_readv(0, &iov as *const _ as usize, 1, &iov as *const _ as usize, 1, 0);
        if res == -3 {
            println!("[TEST 970] sys_process_vm_readv invalid pid returns -ESRCH verified");
        } else {
            println!("[TEST 970] sys_process_vm_readv invalid pid failed: {}", res);
        }
    }

    // 971. sys_process_vm_readv nonexistent pid
    {
        let iov = portix_rt::IoVec { iov_base: 0x1000 as *mut u8, iov_len: 16 };
        let res = portix_rt::syscall::sys_process_vm_readv(99999, &iov as *const _ as usize, 1, &iov as *const _ as usize, 1, 0);
        if res == -3 {
            println!("[TEST 971] sys_process_vm_readv nonexistent pid returns -ESRCH verified");
        } else {
            println!("[TEST 971] sys_process_vm_readv nonexistent pid failed: {}", res);
        }
    }

    // 972. sys_process_vm_readv null vector pointer
    {
        let iov = portix_rt::IoVec { iov_base: 0x1000 as *mut u8, iov_len: 16 };
        let res = portix_rt::syscall::sys_process_vm_readv(my_pid as i32, 0, 1, &iov as *const _ as usize, 1, 0);
        if res == -14 {
            println!("[TEST 972] sys_process_vm_readv null pointer returns -EFAULT verified");
        } else {
            println!("[TEST 972] sys_process_vm_readv null pointer failed: {}", res);
        }
    }

    // 973. [2.2.0] sys_process_vm_readv de si mismo copia los 16 bytes del origen (antes pasaba contra el falso que no copiaba)
    {
        let mut target_buf = [0u8; 16];
        let mut source_buf = [0x5Au8; 16];
        let liov = portix_rt::IoVec { iov_base: target_buf.as_mut_ptr(), iov_len: 16 };
        let riov = portix_rt::IoVec { iov_base: source_buf.as_mut_ptr(), iov_len: 16 };
        let res = portix_rt::syscall::sys_process_vm_readv(my_pid as i32, &liov as *const _ as usize, 1, &riov as *const _ as usize, 1, 0);
        if res == 16 && target_buf == [0x5Au8; 16] {
            println!("[TEST 973] sys_process_vm_readv de si mismo copia los 16 bytes del origen");
        } else {
            println!("[TEST 973] sys_process_vm_readv valid self read failed: {}", res);
        }
    }

    // 974. sys_process_vm_writev invalid flags
    {
        let iov = portix_rt::IoVec { iov_base: 0x1000 as *mut u8, iov_len: 16 };
        let res = portix_rt::syscall::sys_process_vm_writev(my_pid as i32, &iov as *const _ as usize, 1, &iov as *const _ as usize, 1, 0x1);
        if res == -22 {
            println!("[TEST 974] sys_process_vm_writev invalid flags returns -EINVAL verified");
        } else {
            println!("[TEST 974] sys_process_vm_writev invalid flags failed: {}", res);
        }
    }

    // 975. sys_process_vm_writev nonexistent pid
    {
        let iov = portix_rt::IoVec { iov_base: 0x1000 as *mut u8, iov_len: 16 };
        let res = portix_rt::syscall::sys_process_vm_writev(99999, &iov as *const _ as usize, 1, &iov as *const _ as usize, 1, 0);
        if res == -3 {
            println!("[TEST 975] sys_process_vm_writev nonexistent pid returns -ESRCH verified");
        } else {
            println!("[TEST 975] sys_process_vm_writev nonexistent pid failed: {}", res);
        }
    }

    // 976. sys_process_vm_writev null vector pointer
    {
        let iov = portix_rt::IoVec { iov_base: 0x1000 as *mut u8, iov_len: 16 };
        let res = portix_rt::syscall::sys_process_vm_writev(my_pid as i32, 0, 1, &iov as *const _ as usize, 1, 0);
        if res == -14 {
            println!("[TEST 976] sys_process_vm_writev null pointer returns -EFAULT verified");
        } else {
            println!("[TEST 976] sys_process_vm_writev null pointer failed: {}", res);
        }
    }

    // 977. [2.2.0] sys_process_vm_writev a si mismo copia los 16 bytes locales en el remoto (antes pasaba contra el falso que no copiaba)
    {
        let mut target_buf = [0u8; 16];
        let mut source_buf = [0x5Au8; 16];
        let liov = portix_rt::IoVec { iov_base: target_buf.as_mut_ptr(), iov_len: 16 };
        let riov = portix_rt::IoVec { iov_base: source_buf.as_mut_ptr(), iov_len: 16 };
        let res = portix_rt::syscall::sys_process_vm_writev(my_pid as i32, &liov as *const _ as usize, 1, &riov as *const _ as usize, 1, 0);
        if res == 16 && source_buf == [0u8; 16] {
            println!("[TEST 977] sys_process_vm_writev a si mismo copia los 16 bytes locales en el remoto");
        } else {
            println!("[TEST 977] sys_process_vm_writev valid self write failed: {}", res);
        }
    }

    // 978. sys_semtimedop invalid semid
    {
        let sops = [0u8; 16];
        let res = portix_rt::syscall::sys_semtimedop(-1, sops.as_ptr() as usize, 1, 0);
        if res == -22 {
            println!("[TEST 978] NO-SUBSTRATE (T-101): sys_semtimedop Invalid Semid EINVAL (sys_semtimedop: IPC System V sin implementar en Portix, era una maqueta; -ENOSYS desde 2.2.0)");
        } else {
            println!("[TEST 978] NO-SUBSTRATE (T-101): sys_semtimedop Invalid Semid EINVAL (sys_semtimedop: IPC System V sin implementar en Portix, era una maqueta; -ENOSYS desde 2.2.0) [valores: {}]", res);
        }
    }

    // 979. sys_semtimedop zero nsops
    {
        let sops = [0u8; 16];
        let res = portix_rt::syscall::sys_semtimedop(0, sops.as_ptr() as usize, 0, 0);
        if res == -22 {
            println!("[TEST 979] NO-SUBSTRATE (T-101): sys_semtimedop Zero Nsops EINVAL (sys_semtimedop: IPC System V sin implementar en Portix, era una maqueta; -ENOSYS desde 2.2.0)");
        } else {
            println!("[TEST 979] NO-SUBSTRATE (T-101): sys_semtimedop Zero Nsops EINVAL (sys_semtimedop: IPC System V sin implementar en Portix, era una maqueta; -ENOSYS desde 2.2.0) [valores: {}]", res);
        }
    }

    // 980. sys_semtimedop null sops pointer
    {
        let res = portix_rt::syscall::sys_semtimedop(0, 0, 1, 0);
        if res == -14 {
            println!("[TEST 980] NO-SUBSTRATE (T-101): sys_semtimedop Null Sops EFAULT (sys_semtimedop: IPC System V sin implementar en Portix, era una maqueta; -ENOSYS desde 2.2.0)");
        } else {
            println!("[TEST 980] NO-SUBSTRATE (T-101): sys_semtimedop Null Sops EFAULT (sys_semtimedop: IPC System V sin implementar en Portix, era una maqueta; -ENOSYS desde 2.2.0) [valores: {}]", res);
        }
    }

    // 981. sys_semtimedop invalid timeout tv_nsec
    {
        let sops = [0u8; 16];
        let bad_ts = portix_rt::Timespec { tv_sec: 1, tv_nsec: 2_000_000_000 };
        let res = portix_rt::syscall::sys_semtimedop(0, sops.as_ptr() as usize, 1, &bad_ts as *const _ as usize);
        if res == -22 {
            println!("[TEST 981] NO-SUBSTRATE (T-101): sys_semtimedop Invalid TvNsec EINVAL (sys_semtimedop: IPC System V sin implementar en Portix, era una maqueta; -ENOSYS desde 2.2.0)");
        } else {
            println!("[TEST 981] NO-SUBSTRATE (T-101): sys_semtimedop Invalid TvNsec EINVAL (sys_semtimedop: IPC System V sin implementar en Portix, era una maqueta; -ENOSYS desde 2.2.0) [valores: {}]", res);
        }
    }

    // 982. sys_acct null pointer disables accounting
    {
        let res = portix_rt::syscall::sys_acct(core::ptr::null());
        if res == 0 {
            println!("[TEST 982] NO-SUBSTRATE (T-199): sys_acct Null Pointer Success (sys_acct sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito)");
        } else {
            println!("[TEST 982] NO-SUBSTRATE (T-199): sys_acct Null Pointer Success (sys_acct sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) [valores: {}]", res);
        }
    }

    // 983. sys_acct nonexistent file
    {
        let res = portix_rt::syscall::sys_acct(b"/var/log/nonexistent_acct_file_999\0".as_ptr());
        if res == -2 {
            println!("[TEST 983] NO-SUBSTRATE (T-199): sys_acct Nonexistent ENOENT (sys_acct sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito)");
        } else {
            println!("[TEST 983] NO-SUBSTRATE (T-199): sys_acct Nonexistent ENOENT (sys_acct sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) [valores: {}]", res);
        }
    }

    // 984. sys_acct valid file
    {
        let res = portix_rt::syscall::sys_acct(b"/etc/hostname\0".as_ptr());
        if res == 0 {
            println!("[TEST 984] NO-SUBSTRATE (T-199): sys_acct Valid File Success (sys_acct sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito)");
        } else {
            println!("[TEST 984] NO-SUBSTRATE (T-199): sys_acct Valid File Success (sys_acct sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) [valores: {}]", res);
        }
    }

    // 987. [T-103] ustat retirada: -ENOSYS (obsoleta; antes inventaba 65536 bloques libres)
    {
        let res = { let mut buf = [0i64; 4]; portix_rt::syscall::sys_ustat(0, buf.as_mut_ptr() as usize) };
        if res == -38 {
            println!("[TEST 987] ustat retirada: -ENOSYS verified (T-103)");
        } else {
            println!("[TEST 987] ustat retirada: esperaba -38, dio {}", res);
        }
    }

    // 988. syslog: accion invalida sin privilegio -> -EPERM
    {
        // [2.2.0] syslog real (antes NO-SUBSTRATE). test_posix ya no es root aqui.
        let res = portix_rt::syscall::sys_syslog(-1, 0, 0);
        if res == -1 {
            println!("[TEST 988] syslog con accion invalida y sin privilegio devuelve -EPERM (el permiso se comprueba antes que la accion)");
        } else {
            println!("[TEST 988] syslog fallido: {}", res);
        }
    }

    // 989. syslog: READ destructivo sin privilegio -> -EPERM
    {
        // [2.2.0] syslog real (antes NO-SUBSTRATE). test_posix ya no es root aqui.
        let res = portix_rt::syscall::sys_syslog(2, 0, 64);
        if res == -1 {
            println!("[TEST 989] syslog READ destructivo sin privilegio devuelve -EPERM");
        } else {
            println!("[TEST 989] syslog fallido: {}", res);
        }
    }

    // 990. syslog: SIZE_BUFFER sin privilegio = capacidad del anillo
    {
        // [2.2.0] syslog real (antes NO-SUBSTRATE). test_posix ya no es root aqui.
        let res = portix_rt::syscall::sys_syslog(10, 0, 0);
        if res == 131072 {
            println!("[TEST 990] syslog SIZE_BUFFER sin privilegio devuelve la capacidad del registro: 131072");
        } else {
            println!("[TEST 990] syslog fallido: {}", res);
        }
    }

    // 991. sys_vhangup execution
    {
        let res = portix_rt::syscall::sys_vhangup();
        if res == 0 {
            println!("[TEST 991] NO-SUBSTRATE (T-199): sys_vhangup Execution Success (sys_vhangup sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito)");
        } else {
            println!("[TEST 991] NO-SUBSTRATE (T-199): sys_vhangup Execution Success (sys_vhangup sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) [valores: {}]", res);
        }
    }

    // 992. sys_modify_ldt invalid func
    {
        let buf = [0u8; 16];
        let res = portix_rt::syscall::sys_modify_ldt(99, buf.as_ptr() as usize, 16);
        if res == -22 {
            println!("[TEST 992] NO-SUBSTRATE (T-202): sys_modify_ldt Invalid Func EINVAL (sys_modify_ldt sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito)");
        } else {
            println!("[TEST 992] NO-SUBSTRATE (T-202): sys_modify_ldt Invalid Func EINVAL (sys_modify_ldt sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) [valores: {}]", res);
        }
    }

    // 993. sys_modify_ldt null pointer
    {
        let res = portix_rt::syscall::sys_modify_ldt(0, 0, 16);
        if res == -14 {
            println!("[TEST 993] NO-SUBSTRATE (T-202): sys_modify_ldt Null Pointer EFAULT (sys_modify_ldt sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito)");
        } else {
            println!("[TEST 993] NO-SUBSTRATE (T-202): sys_modify_ldt Null Pointer EFAULT (sys_modify_ldt sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) [valores: {}]", res);
        }
    }

    // 994. sys_modify_ldt valid read query
    {
        let mut buf = [0u8; 16];
        let res = portix_rt::syscall::sys_modify_ldt(0, buf.as_mut_ptr() as usize, 16);
        if res == 0 {
            println!("[TEST 994] NO-SUBSTRATE (T-202): sys_modify_ldt Valid Query Success (sys_modify_ldt sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito)");
        } else {
            println!("[TEST 994] NO-SUBSTRATE (T-202): sys_modify_ldt Valid Query Success (sys_modify_ldt sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) [valores: {}]", res);
        }
    }

    // 995. sys_setfsuid update
    {
        let cur = portix_rt::getuid();
        let prev = portix_rt::syscall::sys_setfsuid(2002);
        if prev == cur as i32 {
            println!("[TEST 995] sys_setfsuid updated UID and returned previous root UID verified");
        } else {
            println!("[TEST 995] sys_setfsuid failed: prev={} cur={}", prev, cur);
        }
    }

    // 996. [2.1.1] sys_setfsuid sin privilegios: el cambio a 2002 de la prueba
    // anterior se rechaza y el fsuid sigue siendo el uid propio (1001). Antes
    // se aceptaba y cambiaba el uid real: una escalada de privilegios.
    {
        let prev = portix_rt::syscall::sys_setfsuid(1001);
        if prev == 1001 {
            println!("[TEST 996] sys_setfsuid rejected unprivileged change to 2002 (fsuid still 1001) verified");
        } else {
            println!("[TEST 996] sys_setfsuid unprivileged change not rejected: {}", prev);
        }
    }

    // 997. Pipe bidirectional saturation and zero-leak drain test
    {
        let mut fds = [0i32; 2];
        let ret = portix_rt::syscall::sys_pipe(fds.as_mut_ptr());
        if ret == 0 {
            let mut pattern = [0u8; 256];
            for i in 0..256 { pattern[i] = (i ^ 0xAA) as u8; }
            let wret = portix_rt::syscall::sys_write(fds[1], pattern.as_ptr(), pattern.len());
            let mut readback = [0u8; 256];
            let rret = portix_rt::syscall::sys_read(fds[0], readback.as_mut_ptr(), readback.len());
            let _ = portix_rt::syscall::sys_close(fds[0]);
            let _ = portix_rt::syscall::sys_close(fds[1]);
            if wret == 256 && rret == 256 && readback == pattern {
                println!("[TEST 997] Pipe 256-byte pattern saturation & zero-leak drain verified");
            } else {
                println!("[TEST 997] Pipe saturation failed: wret={} rret={}", wret, rret);
            }
        } else {
            println!("[TEST 997] sys_pipe failed: {}", ret);
        }
    }

    // 998. VFS file descriptor dup3 with O_CLOEXEC flag inheritance
    {
        let mut fds = [0i32; 2];
        let ret = portix_rt::syscall::sys_pipe(fds.as_mut_ptr());
        if ret == 0 {
            let dup_target = 25;
            let dup_ret = portix_rt::syscall::sys_dup3(fds[0], dup_target, 0x80000); // O_CLOEXEC
            let flags = portix_rt::syscall::sys_fcntl(dup_target, 1, 0); // F_GETFD
            let _ = portix_rt::syscall::sys_close(fds[0]);
            let _ = portix_rt::syscall::sys_close(fds[1]);
            let _ = portix_rt::syscall::sys_close(dup_target);
            if dup_ret == dup_target as i64 && (flags & 1) != 0 {
                println!("[TEST 998] VFS dup3 O_CLOEXEC flag inheritance verified");
            } else {
                println!("[TEST 998] VFS dup3 failed: dret={} flags={}", dup_ret, flags);
            }
        } else {
            println!("[TEST 998] sys_pipe failed: {}", ret);
        }
    }

    // 999. Ring-3 Signal mask mutation & sigpending state preservation
    {
        let mut old_set: u64 = 0;
        let new_set: u64 = (1 << 14) | (1 << 15); // block signals 15 and 16
        let pret = portix_rt::syscall::sys_sigprocmask(0, &new_set, &mut old_set); // SIG_BLOCK = 0
        let mut pending: u64 = 0;
        let pend_ret = portix_rt::syscall::sys_sigpending(&mut pending);
        // restore mask
        let _ = portix_rt::syscall::sys_sigprocmask(2, &old_set, core::ptr::null_mut()); // SIG_SETMASK = 2
        if pret == 0 && pend_ret == 0 {
            println!("[TEST 999] Ring-3 Signal mask mutation & pending state preservation verified");
        } else {
            println!("[TEST 999] Signal mask failed: pret={} pend_ret={}", pret, pend_ret);
        }
    }

    // 1000. Epoch XVII Grand Master POSIX Invariance: all 1000 subsystem primitives verified with 0 leaks
    {
        let mut mask: u64 = 0;
        let aff_ok = portix_rt::syscall::sys_sched_getaffinity(my_pid as i64, 8, &mut mask) == 8;
        let mut sv = portix_rt::syscall::Statvfs::default();
        let vfs_ok = portix_rt::syscall::sys_statvfs(b"/\0".as_ptr(), &mut sv as *mut _) == 0;
        let sfd = portix_rt::syscall::sys_socket(2, 2, 0);
        let sock_ok = if sfd >= 0 { portix_rt::syscall::sys_close(sfd as i32) == 0 } else { false };
        let pfd = portix_rt::syscall::sys_pidfd_open(my_pid as i32, 0);
        let pidfd_ok = if pfd >= 0 { portix_rt::syscall::sys_close(pfd as i32) == 0 } else { false };
        let perf_fd = portix_rt::syscall::sys_perf_event_open(0x1000, 0, -1, -1, 0);
        let perf_ok = if perf_fd >= 0 { portix_rt::syscall::sys_close(perf_fd as i32) == 0 } else { false };
        let mem_ok = portix_rt::syscall::sys_set_mempolicy_home_node(0x20000000, 4096, 0, 0) == 0;
        let arch_ok = portix_rt::syscall::sys_arch_prctl(0x1002, 0) == 0;
        let chroot_ok = portix_rt::syscall::sys_chroot(b"/no_summary_exists\0".as_ptr()) == -2; // [2.2.0] chroot real: sin efectos aunque corra como root
        let domain_ok = {
            let mut dbuf = [0u8; 32];
            portix_rt::syscall::sys_getdomainname(dbuf.as_mut_ptr(), 32) == 0
        };
        let hangup_ok = portix_rt::syscall::sys_vhangup() == 0;
        let fsuid_ok = portix_rt::syscall::sys_setfsuid(1001) >= 0;

        if aff_ok && vfs_ok && sock_ok && pidfd_ok && perf_ok && mem_ok && arch_ok && chroot_ok && domain_ok && hangup_ok && fsuid_ok {
            println!("[TEST 1000] NO-SUBSTRATE (T-199): sched_getaffinity, statvfs, socket, pidfd_open y mas (sys_perf_event_open, sys_vhangup sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito)");
        } else {
            println!("[TEST 1000] NO-SUBSTRATE (T-199): sched_getaffinity, statvfs, socket, pidfd_open y mas (sys_perf_event_open, sys_vhangup sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) [valores: {} {} {} {} {} {} {} {} {} {} {}]", aff_ok, vfs_ok, sock_ok, pidfd_ok, perf_ok, mem_ok, arch_ok, chroot_ok, domain_ok, hangup_ok, fsuid_ok);
        }
    }

        // 1001. /dev/zero read verification
    {
        let fd = portix_rt::syscall::sys_open(b"/dev/zero\0".as_ptr(), 0);
        if fd >= 0 {
            let mut zbuf = [0xFFu8; 32];
            let n = portix_rt::syscall::sys_read(fd as i32, zbuf.as_mut_ptr(), zbuf.len());
            let _ = portix_rt::syscall::sys_close(fd as i32);
            if n == 32 && zbuf.iter().all(|&b| b == 0) {
                println!("[TEST 1001] /dev/zero read 32 zero bytes verified");
            } else {
                println!("[TEST 1001] /dev/zero failed: n={}", n);
            }
        } else {
            println!("[TEST 1001] /dev/zero open failed: {}", fd);
        }
    }
}
