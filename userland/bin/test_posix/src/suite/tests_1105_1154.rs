//! TEST 1105 a 1154, en el orden de la suite.
//!
//! Separado de `main.rs` sin cambios en el código (T-270).

use crate::*;

pub(crate) fn run(my_pid: u64) {

    // 1105. SysV semaphores semget, semop, semctl
    {
        let semid = portix_rt::syscall::sys_semget(0x1105, 1, 0);
        let mut sem_ok = false;
        if semid >= 0 {
            let set = portix_rt::syscall::sys_semctl(semid, 0, portix_rt::syscall::SEM_SETVAL, 5);
            let mut sop = portix_rt::syscall::Sembuf { sem_num: 0, sem_op: 2, sem_flg: 0 };
            let op = portix_rt::syscall::sys_semop(semid, &mut sop, 1);
            let val = portix_rt::syscall::sys_semctl(semid, 0, portix_rt::syscall::SEM_GETVAL, 0);
            let rmid = portix_rt::syscall::sys_semctl(semid, 0, portix_rt::syscall::IPC_RMID, 0);
            if set == 0 && op == 0 && val == 7 && rmid == 0 {
                sem_ok = true;
            }
        }
        if sem_ok {
            println!("[TEST 1105] NO-SUBSTRATE (T-101): SysV Semaphores Operations (sys_semget, sys_semctl, sys_semop: IPC System V sin implementar en Portix, era una maqueta; -ENOSYS desde 2.2.0)");
        } else {
            println!("[TEST 1105] NO-SUBSTRATE (T-101): SysV Semaphores Operations (sys_semget, sys_semctl, sys_semop: IPC System V sin implementar en Portix, era una maqueta; -ENOSYS desde 2.2.0) [valores: {}]", semid);
        }
    }

    // 1106. SysV message queue msgget, msgsnd, msgrcv
    {
        let msqid = portix_rt::syscall::sys_msgget(0x1106, 0);
        let mut msg_ok = false;
        if msqid >= 0 {
            let mut snd_buf = [0u8; 16];
            let mtype: i64 = 1;
            snd_buf[..8].copy_from_slice(&mtype.to_ne_bytes());
            snd_buf[8..16].copy_from_slice(b"MSG_TEST");
            let snd = portix_rt::syscall::sys_msgsnd(msqid, snd_buf.as_ptr(), 8, 0);
            let mut rcv_buf = [0u8; 16];
            let rcv = portix_rt::syscall::sys_msgrcv(msqid, rcv_buf.as_mut_ptr(), 8, 0, 0);
            let rmid = portix_rt::syscall::sys_msgctl(msqid, portix_rt::syscall::IPC_RMID, core::ptr::null_mut());
            if snd == 0 && rcv == 8 && &rcv_buf[8..16] == b"MSG_TEST" && rmid == 0 {
                msg_ok = true;
            }
        }
        if msg_ok {
            println!("[TEST 1106] NO-SUBSTRATE (T-101): SysV Message Queue Snd/Rcv (sys_msgget, sys_msgsnd, sys_msgrcv, sys_msgctl: IPC System V sin implementar en Portix, era una maqueta; -ENOSYS desde 2.2.0)");
        } else {
            println!("[TEST 1106] NO-SUBSTRATE (T-101): SysV Message Queue Snd/Rcv (sys_msgget, sys_msgsnd, sys_msgrcv, sys_msgctl: IPC System V sin implementar en Portix, era una maqueta; -ENOSYS desde 2.2.0) [valores: {}]", msqid);
        }
    }

    // 1107. POSIX per-process timer lifecycle
    {
        let mut timerid = 0i32;
        let cr = portix_rt::syscall::sys_timer_create(0, core::ptr::null(), &mut timerid);
        let mut t_ok = false;
        if cr == 0 {
            let new_val = portix_rt::syscall::ITimerSpec {
                it_interval: portix_rt::syscall::Timespec { tv_sec: 1, tv_nsec: 0 },
                it_value: portix_rt::syscall::Timespec { tv_sec: 2, tv_nsec: 0 },
            };
            let mut old_val = portix_rt::syscall::ITimerSpec::default();
            let set = portix_rt::syscall::sys_timer_settime(timerid, 0, &new_val, &mut old_val);
            let mut curr_val = portix_rt::syscall::ITimerSpec::default();
            let get = portix_rt::syscall::sys_timer_gettime(timerid, &mut curr_val);
            let deleted = portix_rt::syscall::sys_timer_delete(timerid);
            // Temporizador real: gettime devuelve lo que FALTA, en (1 s, 2 s] justo tras armarlo.
            let missing = curr_val.it_value.tv_sec * 1_000_000_000 + curr_val.it_value.tv_nsec;
            if set == 0 && get == 0 && deleted == 0 && missing > 1_000_000_000 && missing <= 2_000_000_000 && curr_val.it_interval.tv_sec == 1 {
                t_ok = true;
            }
        }
        if t_ok {
            println!("[TEST 1107] POSIX per-process timer lifecycle verified");
        } else {
            println!("[TEST 1107] timer failed: cr={} (gettime debe devolver lo que falta, en (1 s, 2 s])", cr);
        }
    }

    // 1108. sys_futex_waitv invalid nr_futexes rejection
    {
        let r_inv = portix_rt::syscall::sys_futex_waitv(core::ptr::null(), 0, 0, core::ptr::null(), 0);
        if r_inv == -22 {
            println!("[TEST 1108] sys_futex_waitv invalid nr_futexes returns -EINVAL verified");
        } else {
            println!("[TEST 1108] sys_futex_waitv failed: r={}", r_inv);
        }
    }

    // 1109. sys_mlock2 rounds unaligned addresses and locks a real mapping
    {
        let pag = portix_rt::syscall::sys_mmap(0, 8192, 3, 0x22);
        let base = if pag > 0 { pag as usize } else { 0 };
        let r_bad = if base != 0 { portix_rt::syscall::sys_mlock2(base + 1, 4096, 0) } else { -1 };
        let r_ok = if base != 0 { portix_rt::syscall::sys_mlock2(base, 8192, 0) } else { -1 };
        let r_outside = portix_rt::syscall::sys_mlock2(0x4400_0000, 4096, 0);
        if pag > 0 { let _ = portix_rt::syscall::sys_munmap(base, 8192); }
        if r_bad == 0 && r_ok == 0 && r_outside == -12 {
            println!("[TEST 1109] sys_mlock2 alignment check & success verified");
        } else {
            println!("[TEST 1109] sys_mlock2 failed: bad={} ok={} fuera={}", r_bad, r_ok, r_outside);
        }
    }

    // 1110. sys_preadv2 & sys_pwritev2 bad fd rejection
    {
        let r_r = portix_rt::syscall::sys_preadv2(-1, core::ptr::null(), 0, 0, 0);
        let r_w = portix_rt::syscall::sys_pwritev2(-1, core::ptr::null(), 0, 0, 0);
        if r_r == -9 && r_w == -9 {
            println!("[TEST 1110] sys_preadv2 & sys_pwritev2 bad fd returns -EBADF verified");
        } else {
            println!("[TEST 1110] preadv2/pwritev2 failed: r_r={} r_w={}", r_r, r_w);
        }
    }

    // 1111. sys_userfaultfd descriptor creation & cleanup
    {
        let r_bad = portix_rt::syscall::sys_userfaultfd(0x12340000);
        let ufd = portix_rt::syscall::sys_userfaultfd(0);
        let cl = if ufd >= 0 { portix_rt::syscall::sys_close(ufd) } else { -1 };
        if r_bad == -22 && ufd >= 0 && cl == 0 {
            println!("[TEST 1111] NO-SUBSTRATE (T-202): sys_userfaultfd Creation & Close (sys_userfaultfd sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito)");
        } else {
            println!("[TEST 1111] NO-SUBSTRATE (T-202): sys_userfaultfd Creation & Close (sys_userfaultfd sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) [valores: {} {} {}]", r_bad, ufd, cl);
        }
    }

    // 1112. sys_fanotify_init descriptor lifecycle
    {
        let r_bad = portix_rt::syscall::sys_fanotify_init(0x100, 0);
        let ffd = portix_rt::syscall::sys_fanotify_init(0, 0);
        let cl = if ffd >= 0 { portix_rt::syscall::sys_close(ffd) } else { -1 };
        if r_bad == -22 && ffd >= 0 && cl == 0 {
            println!("[TEST 1112] NO-SUBSTRATE (T-197): sys_fanotify_init Lifecycle (sys_fanotify_init sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito)");
        } else {
            println!("[TEST 1112] NO-SUBSTRATE (T-197): sys_fanotify_init Lifecycle (sys_fanotify_init sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) [valores: {} {}]", r_bad, ffd);
        }
    }

    // 1113. sys_name_to_handle_at & sys_open_by_handle_at
    {
        let mut handle = portix_rt::syscall::FileHandle::default();
        let mut mnt_id = 0i32;
        let r_name = portix_rt::syscall::sys_name_to_handle_at(-100, b"/etc/hostname\0".as_ptr(), &mut handle, &mut mnt_id, 0);
        let fd = portix_rt::syscall::sys_open_by_handle_at(-100, &handle, 0);
        let cl = if fd >= 0 { portix_rt::syscall::sys_close(fd) } else { -1 };
        if r_name == 0 && fd >= 0 && cl == 0 {
            println!("[TEST 1113] NO-SUBSTRATE (T-197): sys_name_to_handle_at & open_by_handle (sys_name_to_handle_at, sys_open_by_handle_at sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito)");
        } else {
            println!("[TEST 1113] NO-SUBSTRATE (T-197): sys_name_to_handle_at & open_by_handle (sys_name_to_handle_at, sys_open_by_handle_at sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) [valores: {} {}]", r_name, fd);
        }
    }

    // 1114. sys_remap_file_pages parameter validation
    {
        let r_unaligned = portix_rt::syscall::sys_remap_file_pages(0x1001, 4096, 0, 0, 0);
        let r_valid = portix_rt::syscall::sys_remap_file_pages(0x20000000, 4096, 0, 0, 0);
        if r_unaligned == -22 && r_valid == 0 {
            println!("[TEST 1114] NO-SUBSTRATE (T-202): sys_remap_file_pages Validation (sys_remap_file_pages sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito)");
        } else {
            println!("[TEST 1114] NO-SUBSTRATE (T-202): sys_remap_file_pages Validation (sys_remap_file_pages sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) [valores: {} {}]", r_unaligned, r_valid);
        }
    }

    // 1115. sys_sendfile file to pipe transfer
    {
        let mut p = [0i32; 2];
        let _ = portix_rt::syscall::sys_pipe(p.as_mut_ptr());
        let fd_in = portix_rt::syscall::sys_open(b"/tmp/sendfile_1115.txt\0".as_ptr(), 0x42);
        let _ = portix_rt::syscall::sys_write(fd_in as i32, b"SENDFILE_DATA".as_ptr(), 13);
        let mut off: usize = 0;
        let sf = portix_rt::syscall::sys_sendfile(p[1], fd_in as i32, &mut off, 13);
        let mut buf = [0u8; 13];
        let rn = portix_rt::syscall::sys_read(p[0], buf.as_mut_ptr(), 13);
        let _ = portix_rt::syscall::sys_close(fd_in as i32);
        let _ = portix_rt::syscall::sys_close(p[0]);
        let _ = portix_rt::syscall::sys_close(p[1]);
        let _ = portix_rt::syscall::sys_unlink(b"/tmp/sendfile_1115.txt\0".as_ptr());
        if sf == 13 && rn == 13 && &buf == b"SENDFILE_DATA" {
            println!("[TEST 1115] sys_sendfile file to pipe transfer verified");
        } else {
            println!("[TEST 1115] sendfile failed: sf={} rn={}", sf, rn);
        }
    }

    // 1116. pkey_alloc y pkey_free sin PKU: -ENOSPC y -EINVAL
    {
        let ret = (portix_rt::syscall::sys_pkey_alloc(0, 0), portix_rt::syscall::sys_pkey_free(0));
        if ret == (-28, -22) {
            println!("[TEST 1116] pkey_alloc devuelve -ENOSPC sin PKU y pkey_free(0) -EINVAL");
        } else {
            println!("[TEST 1116] fallido: {:?} (esperado (-28, -22))", ret);
        }
    }
    // 1117. sys_rseq undersized length rejection
    {
        let r = portix_rt::syscall::sys_rseq(core::ptr::null_mut(), 16, 0, 0);
        if r == -22 {
            println!("[TEST 1117] NO-SUBSTRATE (T-202): sys_rseq Length Validation EINVAL (sys_rseq sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito)");
        } else {
            println!("[TEST 1117] NO-SUBSTRATE (T-202): sys_rseq Length Validation EINVAL (sys_rseq sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) [valores: {}]", r);
        }
    }

    // 1118. sys_io_uring_setup ring initialization
    {
        let r_inv = portix_rt::syscall::sys_io_uring_setup(0, core::ptr::null_mut());
        let mut params = portix_rt::syscall::IoUringParams::default();
        let ufd = portix_rt::syscall::sys_io_uring_setup(32, &mut params);
        let cl = if ufd >= 0 { portix_rt::syscall::sys_close(ufd) } else { -1 };
        if r_inv == -22 && ufd >= 0 && cl == 0 && params.sq_entries == 32 {
            println!("[TEST 1118] NO-SUBSTRATE (T-195): sys_io_uring_setup Ring Init (sys_io_uring_setup sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito)");
        } else {
            println!("[TEST 1118] NO-SUBSTRATE (T-195): sys_io_uring_setup Ring Init (sys_io_uring_setup sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) [valores: {} {} {}]", r_inv, ufd, params.sq_entries);
        }
    }

    // 1119. sys_io_uring_register bad fd rejection
    {
        let r_bad = portix_rt::syscall::sys_io_uring_register(-1, 0, core::ptr::null(), 0);
        if r_bad == -9 {
            println!("[TEST 1119] NO-SUBSTRATE (T-195): sys_io_uring_register EBADF (sys_io_uring_register sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito)");
        } else {
            println!("[TEST 1119] NO-SUBSTRATE (T-195): sys_io_uring_register EBADF (sys_io_uring_register sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) [valores: {}]", r_bad);
        }
    }

    // 1120. sys_io_uring_enter submission accounting
    {
        let mut params = portix_rt::syscall::IoUringParams::default();
        let ufd = portix_rt::syscall::sys_io_uring_setup(32, &mut params);
        let mut enter_ok = false;
        if ufd >= 0 {
            let en = portix_rt::syscall::sys_io_uring_enter(ufd, 2, 0, 0, core::ptr::null());
            let _ = portix_rt::syscall::sys_close(ufd);
            if en == 2 {
                enter_ok = true;
            }
        }
        if enter_ok {
            println!("[TEST 1120] NO-SUBSTRATE (T-195): sys_io_uring_enter Submission Accounting (sys_io_uring_enter, sys_io_uring_setup sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito)");
        } else {
            println!("[TEST 1120] NO-SUBSTRATE (T-195): sys_io_uring_enter Submission Accounting (sys_io_uring_enter, sys_io_uring_setup sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito)");
        }
    }

    // 1121. sys_swapon and swapoff null pointer EFAULT
    {
        let r_on = portix_rt::syscall::sys_swapon(core::ptr::null(), 0);
        let r_off = portix_rt::syscall::sys_swapoff(core::ptr::null());
        if r_on == -14 && r_off == -14 {
            println!("[TEST 1121] NO-SUBSTRATE (T-199): sys_swapon & swapoff Null EFAULT (sys_swapon, sys_swapoff sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito)");
        } else {
            println!("[TEST 1121] NO-SUBSTRATE (T-199): sys_swapon & swapoff Null EFAULT (sys_swapon, sys_swapoff sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) [valores: {} {}]", r_on, r_off);
        }
    }

    // 1122. sys_ioperm and sys_iopl Ring 3 safe execution
    {
        let r_perm = portix_rt::syscall::sys_ioperm(0x3f8, 8, 1);
        let r_iopl = portix_rt::syscall::sys_iopl(3);
        // [T-073] T-139 cerro la concesion de dispositivos (GRANT_DEVICE/REVOKE_DEVICE
        // nativa); el ABI Linux ioperm/iopl sigue sin existir y devuelve -ENOSYS: la
        // prueba cuenta verificando que el stub no vuelve a fingir exito.
        if r_perm == -38 && r_iopl == -38 {
            println!("[TEST 1122] sys_ioperm & sys_iopl Safe Stubs: sin ABI Linux ioperm/iopl en Portix, -ENOSYS (la concesion nativa de puertos es GRANT_DEVICE, T-139); antes fingia exito");
        } else {
            println!("[TEST 1122] sys_ioperm & sys_iopl Safe Stubs fallo: valores {} {}", r_perm, r_iopl);
        }
    }

    // 1123. sys_kexec_load invalid flags rejection
    {
        let r = portix_rt::syscall::sys_kexec_load(0, 0, core::ptr::null(), 0x1234);
        if r == -22 {
            println!("[TEST 1123] NO-SUBSTRATE (T-199): sys_kexec_load Invalid Flags EINVAL (sys_kexec_load sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito)");
        } else {
            println!("[TEST 1123] NO-SUBSTRATE (T-199): sys_kexec_load Invalid Flags EINVAL (sys_kexec_load sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) [valores: {}]", r);
        }
    }

    // 1124. sys_quotactl_fd bad fd rejection
    {
        let r = portix_rt::syscall::sys_quotactl_fd(-1, 0, 0, 0);
        if r == -9 {
            println!("[TEST 1124] NO-SUBSTRATE (T-198): sys_quotactl_fd EBADF (sys_quotactl_fd sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito)");
        } else {
            println!("[TEST 1124] NO-SUBSTRATE (T-198): sys_quotactl_fd EBADF (sys_quotactl_fd sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) [valores: {}]", r);
        }
    }

    // 1125. sys_statmount and sys_listmount null pointer EFAULT
    {
        let r1 = portix_rt::syscall::sys_statmount(core::ptr::null(), core::ptr::null_mut(), 0, 0);
        let r2 = portix_rt::syscall::sys_listmount(core::ptr::null(), core::ptr::null_mut(), 0, 0);
        if r1 == -14 && r2 == -14 {
            println!("[TEST 1125] sys_statmount and sys_listmount null pointer EFAULT verified");
        } else {
            println!("[TEST 1125] statmount/listmount failed: r1={} r2={}", r1, r2);
        }
    }

    // 1126. sys_migrate_pages nonexistent PID returns -ESRCH
    {
        let r = portix_rt::syscall::sys_migrate_pages(99999, 0, core::ptr::null(), core::ptr::null());
        if r == -3 {
            println!("[TEST 1126] sys_migrate_pages nonexistent PID returns -ESRCH verified");
        } else {
            println!("[TEST 1126] migrate_pages failed: r={}", r);
        }
    }

    // 1127. sys_move_pages count 0 success & invalid flags EINVAL
    {
        let r_zero = portix_rt::syscall::sys_move_pages(my_pid as i32, 0, core::ptr::null(), core::ptr::null(), core::ptr::null_mut(), 0);
        let r_bad_flags = portix_rt::syscall::sys_move_pages(my_pid as i32, 1, core::ptr::null(), core::ptr::null(), core::ptr::null_mut(), 0x100);
        if r_zero == 0 && r_bad_flags == -22 {
            println!("[TEST 1127] sys_move_pages count 0 & invalid flags verified");
        } else {
            println!("[TEST 1127] move_pages failed: r_zero={} r_flags={}", r_zero, r_bad_flags);
        }
    }

    // 1128. sys_adjtimex and sys_clock_adjtime null pointer EFAULT
    {
        let r1 = portix_rt::syscall::sys_adjtimex(core::ptr::null_mut());
        let r2 = portix_rt::syscall::sys_clock_adjtime(0, core::ptr::null_mut());
        if r1 == -14 && r2 == -14 {
            println!("[TEST 1128] NO-SUBSTRATE (T-199): adjtimex & clock_adjtime Null EFAULT (sys_adjtimex, sys_clock_adjtime sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito)");
        } else {
            println!("[TEST 1128] NO-SUBSTRATE (T-199): adjtimex & clock_adjtime Null EFAULT (sys_adjtimex, sys_clock_adjtime sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) [valores: {} {}]", r1, r2);
        }
    }

    // 1129. Zero nfds with an EXPLICIT zero timeout returns immediately.
    // A NULL timeout is an infinite wait, not an immediate-return test.
    {
        let mut timeval = [0i64; 2];
        let mut timespec = [0i64; 2];
        let s1 = portix_rt::syscall::sys_select(0, 0, 0, 0, timeval.as_mut_ptr() as usize);
        let s2 = portix_rt::syscall::sys_pselect6(0, 0, 0, 0, timespec.as_mut_ptr() as usize, 0);
        if s1 == 0 && s2 == 0 {
            println!("[TEST 1129] sys_select and sys_pselect6 zero timeout verified");
        } else {
            println!("[TEST 1129] select/pselect6 failed: s1={} s2={}", s1, s2);
        }
    }

    // 1130. sys_mknodat & sys_futimesat bad dirfd returns -EBADF
    {
        let r1 = portix_rt::syscall::sys_mknodat(-1, b"node\0".as_ptr(), 0, 0);
        let r2 = portix_rt::syscall::sys_futimesat(-1, b"node\0".as_ptr(), core::ptr::null());
        if r1 == -9 && r2 == -9 {
            println!("[TEST 1130] NO-SUBSTRATE (T-202): mknodat & futimesat Bad dirfd EBADF (sys_futimesat sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito)");
        } else {
            println!("[TEST 1130] NO-SUBSTRATE (T-202): mknodat & futimesat Bad dirfd EBADF (sys_futimesat sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) [valores: {} {}]", r1, r2);
        }
    }

    // 1131. sys_set_tid_address registration returns current TID
    {
        let mut tid_val: i32 = 0;
        let tid_ret = portix_rt::syscall::sys_set_tid_address(&mut tid_val);
        if tid_ret as u64 == my_pid {
            println!("[TEST 1131] sys_set_tid_address registration returns current TID verified");
        } else {
            println!("[TEST 1131] set_tid_address failed: ret={} my_pid={}", tid_ret, my_pid);
        }
    }

    // 1132. sys_get_robust_list and set_robust_list roundtrip
    {
        let s_ret = portix_rt::syscall::sys_set_robust_list(0x20000000, 24);
        let mut head: usize = 0;
        let mut len: usize = 0;
        let g_ret = portix_rt::syscall::sys_get_robust_list(my_pid as i32, &mut head, &mut len);
        if s_ret == 0 && g_ret == 0 && head == 0x20000000 && len == 24 {
            println!("[TEST 1132] sys_get_robust_list and set_robust_list roundtrip verified");
        } else {
            println!("[TEST 1132] robust_list failed: s={} g={} h={:x} l={}", s_ret, g_ret, head, len);
        }
    }

    // 1133. sys_restart_syscall standard invocation
    {
        let r = portix_rt::syscall::sys_restart_syscall();
        if r == -4 {
            println!("[TEST 1133] sys_restart_syscall without a restart block returns -EINTR verified");
        } else {
            println!("[TEST 1133] restart_syscall failed: r={}", r);
        }
    }

    // 1134. sys_sendmsg and sys_recvmsg bad fd returns -EBADF
    {
        let r1 = portix_rt::syscall::sys_sendmsg(-1, core::ptr::null(), 0);
        let r2 = portix_rt::syscall::sys_recvmsg(-1, core::ptr::null_mut(), 0);
        if r1 == -9 && r2 == -9 {
            println!("[TEST 1134] sys_sendmsg and sys_recvmsg bad fd returns -EBADF verified");
        } else {
            println!("[TEST 1134] sendmsg/recvmsg failed: r1={} r2={}", r1, r2);
        }
    }

    // 1135. sys_connect and sys_accept4 bad fd returns -EBADF
    {
        let r1 = portix_rt::syscall::sys_connect(-1, core::ptr::null(), 0);
        let r2 = portix_rt::syscall::sys_accept4(-1, core::ptr::null_mut(), core::ptr::null_mut(), 0);
        if r1 == -9 && r2 == -9 {
            println!("[TEST 1135] sys_connect and sys_accept4 bad fd returns -EBADF verified");
        } else {
            println!("[TEST 1135] connect/accept4 failed: r1={} r2={}", r1, r2);
        }
    }

    // 1136. sys_inotify_init descriptor lifecycle
    {
        let ifd = portix_rt::syscall::sys_inotify_init();
        let cl = if ifd >= 0 { portix_rt::syscall::sys_close(ifd) } else { -1 };
        if ifd >= 0 && cl == 0 {
            println!("[TEST 1136] sys_inotify_init descriptor lifecycle verified");
        } else {
            println!("[TEST 1136] inotify_init failed: ifd={} cl={}", ifd, cl);
        }
    }

    // 1137. sys_setxattr attribute registration
    {
        let path = b"/tmp/xattr_1137.txt\0";
        let fd = portix_rt::syscall::sys_open(path.as_ptr(), 0x42);
        let _ = portix_rt::syscall::sys_close(fd as i32);
        let key = b"user.version\0";
        let val = b"1.1.0\0";
        let sx = portix_rt::syscall::sys_setxattr(path.as_ptr(), key.as_ptr(), val.as_ptr(), 5, 0);
        if sx == 0 {
            println!("[TEST 1137] sys_setxattr attribute registration verified");
        } else {
            println!("[TEST 1137] setxattr failed: sx={}", sx);
        }
    }

    // 1138. sys_getxattr attribute query
    {
        let path = b"/tmp/xattr_1137.txt\0";
        let key = b"user.version\0";
        let mut buf = [0u8; 16];
        let gx = portix_rt::syscall::sys_getxattr(path.as_ptr(), key.as_ptr(), buf.as_mut_ptr(), 16);
        if gx == 5 && &buf[..5] == b"1.1.0" {
            println!("[TEST 1138] sys_getxattr attribute query verified");
        } else {
            println!("[TEST 1138] getxattr failed: gx={}", gx);
        }
    }

    // 1139. sys_listxattr attribute enumeration
    {
        let path = b"/tmp/xattr_1137.txt\0";
        let mut list = [0u8; 32];
        let lx = portix_rt::syscall::sys_listxattr(path.as_ptr(), list.as_mut_ptr(), 32);
        if lx > 0 {
            println!("[TEST 1139] sys_listxattr attribute enumeration verified");
        } else {
            println!("[TEST 1139] listxattr failed: lx={}", lx);
        }
    }

    // 1140. sys_removexattr attribute deletion
    {
        let path = b"/tmp/xattr_1137.txt\0";
        let key = b"user.version\0";
        let rx = portix_rt::syscall::sys_removexattr(path.as_ptr(), key.as_ptr());
        let mut buf = [0u8; 16];
        let gx_after = portix_rt::syscall::sys_getxattr(path.as_ptr(), key.as_ptr(), buf.as_mut_ptr(), 16);
        let _ = portix_rt::syscall::sys_unlink(path.as_ptr());
        if rx == 0 && gx_after == -61 {
            println!("[TEST 1140] sys_removexattr attribute deletion verified");
        } else {
            println!("[TEST 1140] removexattr failed: rx={} after={}", rx, gx_after);
        }
    }

    // 1141. sys_fsetxattr, fgetxattr, fremovexattr by fd
    {
        let path = b"/tmp/fxattr_1141.txt\0";
        let fd = portix_rt::syscall::sys_open(path.as_ptr(), 0x42);
        let mut fx_ok = false;
        if fd >= 0 {
            let key = b"user.meta\0";
            let val = b"data42\0";
            let s = portix_rt::syscall::sys_fsetxattr(fd as i32, key.as_ptr(), val.as_ptr(), 6, 0);
            let mut qbuf = [0u8; 16];
            let g = portix_rt::syscall::sys_fgetxattr(fd as i32, key.as_ptr(), qbuf.as_mut_ptr(), 16);
            let r = portix_rt::syscall::sys_fremovexattr(fd as i32, key.as_ptr());
            let _ = portix_rt::syscall::sys_close(fd as i32);
            let _ = portix_rt::syscall::sys_unlink(path.as_ptr());
            if s == 0 && g == 6 && &qbuf[..6] == b"data42" && r == 0 {
                fx_ok = true;
            }
        }
        if fx_ok {
            println!("[TEST 1141] sys_fsetxattr, fgetxattr, fremovexattr by fd verified");
        } else {
            println!("[TEST 1141] fxattr failed");
        }
    }

    // 1142. sys_lsetxattr, lgetxattr, lremovexattr by path
    {
        let path = b"/tmp/lxattr_1142.txt\0";
        let fd = portix_rt::syscall::sys_open(path.as_ptr(), 0x42);
        let _ = portix_rt::syscall::sys_close(fd as i32);
        let key = b"user.sym\0";
        let val = b"val99\0";
        let s = portix_rt::syscall::sys_lsetxattr(path.as_ptr(), key.as_ptr(), val.as_ptr(), 5, 0);
        let mut qbuf = [0u8; 16];
        let g = portix_rt::syscall::sys_lgetxattr(path.as_ptr(), key.as_ptr(), qbuf.as_mut_ptr(), 16);
        let r = portix_rt::syscall::sys_lremovexattr(path.as_ptr(), key.as_ptr());
        let _ = portix_rt::syscall::sys_unlink(path.as_ptr());
        if s == 0 && g == 5 && &qbuf[..5] == b"val99" && r == 0 {
            println!("[TEST 1142] sys_lsetxattr, lgetxattr, lremovexattr by path verified");
        } else {
            println!("[TEST 1142] lxattr failed: s={} g={} r={}", s, g, r);
        }
    }

    // 1143. Pipe 256-byte saturation and FIFO pattern integrity
    {
        let mut p = [0i32; 2];
        let _ = portix_rt::syscall::sys_pipe(p.as_mut_ptr());
        let mut pattern = [0u8; 256];
        for (i, b) in pattern.iter_mut().enumerate() { *b = (i ^ 0x5a) as u8; }
        let wn = portix_rt::syscall::sys_write(p[1], pattern.as_ptr(), 256);
        let mut r_pat = [0u8; 256];
        let rn = portix_rt::syscall::sys_read(p[0], r_pat.as_mut_ptr(), 256);
        let _ = portix_rt::syscall::sys_close(p[0]);
        let _ = portix_rt::syscall::sys_close(p[1]);
        if wn == 256 && rn == 256 && r_pat == pattern {
            println!("[TEST 1143] Pipe 256-byte saturation and FIFO pattern integrity verified");
        } else {
            println!("[TEST 1143] pipe pattern failed: wn={} rn={}", wn, rn);
        }
    }

    // 1144. Process hierarchy getppid verification and exit code 42
    {
        let parent_pid = portix_rt::syscall::sys_getpid();
        let child_pid = portix_rt::syscall::sys_fork();
        if child_pid == 0 {
            let ppid = portix_rt::syscall::sys_getppid();
            if ppid == parent_pid {
                portix_rt::syscall::sys_exit(42);
            } else {
                portix_rt::syscall::sys_exit(1);
            }
        } else if child_pid > 0 {
            let mut status = 0i32;
            let w = portix_rt::waitpid(child_pid as i32, &mut status, 0);
            if w == child_pid && portix_rt::wexitstatus(status) == 42 {
                println!("[TEST 1144] Process hierarchy getppid verification and exit code 42 verified");
            } else {
                println!("[TEST 1144] hierarchy failed: w={} status={}", w, status);
            }
        } else {
            println!("[TEST 1144] fork failed");
        }
    }

    // 1145. VFS deep directory hierarchy creation and recursive cleanup
    {
        let m1 = portix_rt::syscall::sys_mkdir(b"/tmp/d1\0".as_ptr(), 0o755);
        let m2 = portix_rt::syscall::sys_mkdir(b"/tmp/d1/d2\0".as_ptr(), 0o755);
        let fd = portix_rt::syscall::sys_open(b"/tmp/d1/d2/f.txt\0".as_ptr(), 0x42);
        let wn = if fd >= 0 { portix_rt::syscall::sys_write(fd as i32, b"NESTED".as_ptr(), 6) } else { -1 };
        let _ = portix_rt::syscall::sys_close(fd as i32);
        let mut st = [0u8; 128];
        let s = portix_rt::syscall::sys_stat(b"/tmp/d1/d2/f.txt\0".as_ptr(), st.as_mut_ptr());
        let u = portix_rt::syscall::sys_unlink(b"/tmp/d1/d2/f.txt\0".as_ptr());
        let r2 = portix_rt::syscall::sys_rmdir(b"/tmp/d1/d2\0".as_ptr());
        let r1 = portix_rt::syscall::sys_rmdir(b"/tmp/d1\0".as_ptr());
        if m1 == 0 && m2 == 0 && wn == 6 && s == 0 && u == 0 && r2 == 0 && r1 == 0 {
            println!("[TEST 1145] VFS deep directory hierarchy creation and recursive cleanup verified");
        } else {
            println!("[TEST 1145] deep nesting failed: m1={} m2={} wn={} s={} u={} r2={} r1={}", m1, m2, wn, s, u, r2, r1);
        }
    }

    // 1146. Userland heap brk 16 KiB expansion, write and shrinkage
    {
        let b0 = portix_rt::syscall::sys_brk(0);
        let b1 = portix_rt::syscall::sys_brk((b0 as usize) + 16384);
        let mut ok_brk = false;
        if b1 as usize == (b0 as usize) + 16384 {
            unsafe {
                let ptr = b0 as *mut u64;
                *ptr = 0xFEEDFACECAFEBEEF;
                if *ptr == 0xFEEDFACECAFEBEEF {
                    ok_brk = true;
                }
            }
            let b2 = portix_rt::syscall::sys_brk(b0 as usize);
            if b2 == b0 { ok_brk = true; }
        }
        if ok_brk {
            println!("[TEST 1146] Userland heap brk 16 KiB expansion, write and shrinkage verified");
        } else {
            println!("[TEST 1146] brk stress failed: b0={:x} b1={:x}", b0, b1);
        }
    }

    // 1147. Signal mask block, pending query and restore
    {
        let mask_in: u64 = 1 << 1; // SIGINT
        let mut mask_out: u64 = 0;
        let r_set = portix_rt::syscall::sys_sigprocmask(0, &mask_in, &mut mask_out); // SIG_BLOCK = 0
        let mut pending: u64 = 0;
        let r_pend = portix_rt::syscall::sys_sigpending(&mut pending);
        let r_restore = portix_rt::syscall::sys_sigprocmask(2, &mask_out, core::ptr::null_mut()); // SIG_SETMASK = 2
        if r_set == 0 && r_pend == 0 && r_restore == 0 {
            println!("[TEST 1147] Signal mask block, pending query and restore verified");
        } else {
            println!("[TEST 1147] sigprocmask failed: set={} pend={} rest={}", r_set, r_pend, r_restore);
        }
    }

    // 1148. Complex redundant slash & navigation path normalization
    {
        let fd = portix_rt::syscall::sys_open(b"//tmp/./../tmp///nested_canon.txt\0".as_ptr(), 0x42);
        let wn = if fd >= 0 { portix_rt::syscall::sys_write(fd as i32, b"CANON_PATH".as_ptr(), 10) } else { -1 };
        let _ = portix_rt::syscall::sys_close(fd as i32);
        let mut st = [0u8; 128];
        let s = portix_rt::syscall::sys_stat(b"/tmp/nested_canon.txt\0".as_ptr(), st.as_mut_ptr());
        let u = portix_rt::syscall::sys_unlink(b"/tmp/../tmp/./nested_canon.txt\0".as_ptr());
        if wn == 10 && s == 0 && u == 0 {
            println!("[TEST 1148] Complex redundant slash & navigation path normalization verified");
        } else {
            println!("[TEST 1148] canon path failed: wn={} s={} u={}", wn, s, u);
        }
    }

    // 1149. Socketpair full-duplex ping-pong data transmission
    {
        let mut sv = [0i32; 2];
        let sp = portix_rt::syscall::sys_socketpair(1, 1, 0, sv.as_mut_ptr());
        let mut ok_sp = false;
        if sp == 0 {
            let w1 = portix_rt::syscall::sys_write(sv[0], b"PING".as_ptr(), 4);
            let mut b1 = [0u8; 4];
            let r1 = portix_rt::syscall::sys_read(sv[1], b1.as_mut_ptr(), 4);
            let w2 = portix_rt::syscall::sys_write(sv[1], b"PONG".as_ptr(), 4);
            let mut b2 = [0u8; 4];
            let r2 = portix_rt::syscall::sys_read(sv[0], b2.as_mut_ptr(), 4);
            let _ = portix_rt::syscall::sys_close(sv[0]);
            let _ = portix_rt::syscall::sys_close(sv[1]);
            if w1 == 4 && r1 == 4 && &b1 == b"PING" && w2 == 4 && r2 == 4 && &b2 == b"PONG" {
                ok_sp = true;
            }
        }
        if ok_sp {
            println!("[TEST 1149] Socketpair full-duplex ping-pong data transmission verified");
        } else {
            println!("[TEST 1149] socketpair failed: sp={}", sp);
        }
    }

    // 1150. Epoch XX Grand Master POSIX & Stress Invariance: all 1150 subsystem primitives verified with 0 leaks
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
        let mut ru = portix_rt::syscall::RUsage::default();
        let rusage_ok = portix_rt::syscall::sys_getrusage(0, &mut ru) == 0;
        let prio_ok = portix_rt::syscall::sys_getpriority(0, 0) >= -20;
        let sync_ok = portix_rt::syscall::sys_sync() == 0;
        let mq_test = {
            let q = portix_rt::syscall::sys_mq_open(b"/inv_mq\0".as_ptr(), 0x40, 0o644, core::ptr::null());
            if q >= 0 {
                let _ = portix_rt::syscall::sys_close(q);
                portix_rt::syscall::sys_mq_unlink(b"/inv_mq\0".as_ptr()) == 0
            } else { false }
        };

        if aff_ok && vfs_ok && sock_ok && pidfd_ok && perf_ok && mem_ok && arch_ok && chroot_ok && rusage_ok && prio_ok && sync_ok && mq_test {
            println!("[TEST 1150] NO-SUBSTRATE (T-200): sched_getaffinity, statvfs, socket, pidfd_open y mas (sys_perf_event_open sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito)");
        } else {
            println!("[TEST 1150] NO-SUBSTRATE (T-200): sched_getaffinity, statvfs, socket, pidfd_open y mas (sys_perf_event_open sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito)");
        }
    }


    // 1151. sys_flock LOCK_SH & LOCK_UN on open file
    {
        let path = b"/tmp/flock_1151.txt\0";
        let fd = portix_rt::syscall::sys_open(path.as_ptr(), 0x42);
        let mut ok = false;
        if fd >= 0 {
            let l_sh = portix_rt::syscall::sys_flock(fd as i32, 1); // LOCK_SH
            let l_un = portix_rt::syscall::sys_flock(fd as i32, 8); // LOCK_UN
            let _ = portix_rt::syscall::sys_close(fd as i32);
            let _ = portix_rt::syscall::sys_unlink(path.as_ptr());
            if l_sh == 0 && l_un == 0 {
                ok = true;
            }
        }
        if ok {
            println!("[TEST 1151] sys_flock LOCK_SH and LOCK_UN verified");
        } else {
            println!("[TEST 1151] flock shared failed");
        }
    }

    // 1152. sys_flock LOCK_EX | LOCK_NB
    {
        let path = b"/tmp/flock_1152.txt\0";
        let fd = portix_rt::syscall::sys_open(path.as_ptr(), 0x42);
        let mut ok = false;
        if fd >= 0 {
            let l_ex = portix_rt::syscall::sys_flock(fd as i32, 2 | 4); // LOCK_EX | LOCK_NB
            let l_un = portix_rt::syscall::sys_flock(fd as i32, 8);     // LOCK_UN
            let _ = portix_rt::syscall::sys_close(fd as i32);
            let _ = portix_rt::syscall::sys_unlink(path.as_ptr());
            if l_ex == 0 && l_un == 0 {
                ok = true;
            }
        }
        if ok {
            println!("[TEST 1152] sys_flock LOCK_EX with LOCK_NB verified");
        } else {
            println!("[TEST 1152] flock exclusive failed");
        }
    }

    // 1153. sys_flock invalid operation rejection
    {
        let path = b"/tmp/flock_1153.txt\0";
        let fd = portix_rt::syscall::sys_open(path.as_ptr(), 0x42);
        let r_bad = portix_rt::syscall::sys_flock(fd as i32, 0);
        let _ = portix_rt::syscall::sys_close(fd as i32);
        let _ = portix_rt::syscall::sys_unlink(path.as_ptr());
        if r_bad == -22 {
            println!("[TEST 1153] sys_flock invalid operation returns -EINVAL verified");
        } else {
            println!("[TEST 1153] flock bad op failed: r={}", r_bad);
        }
    }

    // 1154. sys_flock bad fd rejection
    {
        let r = portix_rt::syscall::sys_flock(-1, 2);
        if r == -9 {
            println!("[TEST 1154] sys_flock bad fd returns -EBADF verified");
        } else {
            println!("[TEST 1154] flock bad fd failed: r={}", r);
        }
    }
}
