//! TEST 1575 a 1637, en el orden de la suite.
//!
//! Separado de `main.rs` sin cambios en el código (T-270).

use crate::*;

pub(crate) fn run() {

    // 1575. sys_msgrcv receive payload verified
    {
        let msqid = portix_rt::syscall::sys_msgget(1572, 0);
        let mut rcv_buf = [0u8; 32];
        let nbytes = if msqid >= 0 {
            portix_rt::syscall::sys_msgrcv(msqid, rcv_buf.as_mut_ptr(), 5, 0, 0)
        } else { -1 };
        let payload_matches = nbytes == 5 && &rcv_buf[8..13] == b"HELLO";
        if payload_matches {
            println!("[TEST 1575] SIN-SUSTRATO (T-101): msgrcv Receive Payload (sys_msgctl, sys_msgget, sys_msgrcv: IPC System V sin implementar en Portix, era una maqueta; -ENOSYS desde 2.2.0)");
        } else {
            println!("[TEST 1575] SIN-SUSTRATO (T-101): msgrcv Receive Payload (sys_msgctl, sys_msgget, sys_msgrcv: IPC System V sin implementar en Portix, era una maqueta; -ENOSYS desde 2.2.0) [valores: {}]", nbytes);
        }
        }

    // 1576. sys_msgctl IPC_RMID deletion verified
    {
        let msqid = portix_rt::syscall::sys_msgget(1572, 0);
        let rm_ok = if msqid >= 0 {
            portix_rt::syscall::sys_msgctl(msqid, portix_rt::syscall::IPC_RMID, core::ptr::null_mut()) == 0
        } else { false };
        if rm_ok {
            println!("[TEST 1576] SIN-SUSTRATO (T-101): msgctl IPC_RMID Deletion (sys_msgrcv, sys_msgget, sys_msgctl: IPC System V sin implementar en Portix, era una maqueta; -ENOSYS desde 2.2.0)");
        } else {
            println!("[TEST 1576] SIN-SUSTRATO (T-101): msgctl IPC_RMID Deletion (sys_msgrcv, sys_msgget, sys_msgctl: IPC System V sin implementar en Portix, era una maqueta; -ENOSYS desde 2.2.0)");
        }
        }

    // 1577. sys_msgget negative key returns -EINVAL verified
    {
        let res = portix_rt::syscall::sys_msgget(-10, portix_rt::syscall::IPC_CREAT);
        if res == -22 {
            println!("[TEST 1577] SIN-SUSTRATO (T-101): msgget Negative Key EINVAL (sys_msgctl, sys_msgget: IPC System V sin implementar en Portix, era una maqueta; -ENOSYS desde 2.2.0)");
        } else {
            println!("[TEST 1577] SIN-SUSTRATO (T-101): msgget Negative Key EINVAL (sys_msgctl, sys_msgget: IPC System V sin implementar en Portix, era una maqueta; -ENOSYS desde 2.2.0) [valores: {}]", res);
        }
        }

    // 1578. sys_msgsnd invalid msqid returns -EINVAL verified
    {
        let msg = [0u8; 16];
        let res = portix_rt::syscall::sys_msgsnd(-1, msg.as_ptr(), 4, 0);
        if res == -22 {
            println!("[TEST 1578] SIN-SUSTRATO (T-101): msgsnd Bad Msqid EINVAL (sys_msgctl, sys_msgget, sys_msgsnd: IPC System V sin implementar en Portix, era una maqueta; -ENOSYS desde 2.2.0)");
        } else {
            println!("[TEST 1578] SIN-SUSTRATO (T-101): msgsnd Bad Msqid EINVAL (sys_msgctl, sys_msgget, sys_msgsnd: IPC System V sin implementar en Portix, era una maqueta; -ENOSYS desde 2.2.0) [valores: {}]", res);
        }
        }

    // 1579. sys_msgrcv empty queue returns -EAGAIN verified
    {
        let msqid = portix_rt::syscall::sys_msgget(1579, portix_rt::syscall::IPC_CREAT);
        let mut buf = [0u8; 32];
        let res = if msqid >= 0 {
            portix_rt::syscall::sys_msgrcv(msqid, buf.as_mut_ptr(), 5, 0, 0)
        } else { -1 };
        if msqid >= 0 { let _ = portix_rt::syscall::sys_msgctl(msqid, portix_rt::syscall::IPC_RMID, core::ptr::null_mut()); }
        if res == -11 {
            println!("[TEST 1579] SIN-SUSTRATO (T-101): msgrcv Empty EAGAIN (sys_msgsnd, sys_msgrcv, sys_msgget, sys_msgctl: IPC System V sin implementar en Portix, era una maqueta; -ENOSYS desde 2.2.0)");
        } else {
            println!("[TEST 1579] SIN-SUSTRATO (T-101): msgrcv Empty EAGAIN (sys_msgsnd, sys_msgrcv, sys_msgget, sys_msgctl: IPC System V sin implementar en Portix, era una maqueta; -ENOSYS desde 2.2.0) [valores: {}]", res);
        }
        }

    // 1580. sys_timer_create realtime timer verified
    {
        let mut timerid: i32 = -1;
        let res = portix_rt::syscall::sys_timer_create(0, core::ptr::null(), &mut timerid);
        if timerid >= 0 { let _ = portix_rt::syscall::sys_timer_delete(timerid); }
        if res == 0 && timerid >= 0 {
            println!("[TEST 1580] sys_timer_create realtime timer verified");
        } else {
            println!("[TEST 1580] sys_timer_create failed: res={}, timerid={}", res, timerid);
        }
        }

    // 1581. sys_timer_settime arm interval verified
    {
        let mut timerid: i32 = -1;
        let _ = portix_rt::syscall::sys_timer_create(0, core::ptr::null(), &mut timerid);
        let its = portix_rt::syscall::ITimerSpec {
            it_interval: portix_rt::syscall::Timespec { tv_sec: 1, tv_nsec: 0 },
            it_value: portix_rt::syscall::Timespec { tv_sec: 1, tv_nsec: 0 },
        };
        let set_ok = if timerid >= 0 {
            portix_rt::syscall::sys_timer_settime(timerid, 0, &its, core::ptr::null_mut()) == 0
        } else { false };
        if timerid >= 0 { let _ = portix_rt::syscall::sys_timer_delete(timerid); }
        if set_ok {
            println!("[TEST 1581] sys_timer_settime arm interval verified");
        } else {
            println!("[TEST 1581] sys_timer_settime failed");
        }
        }

    // 1582. sys_timer_gettime inspect timer verified
    {
        let mut timerid: i32 = -1;
        let _ = portix_rt::syscall::sys_timer_create(0, core::ptr::null(), &mut timerid);
        let its = portix_rt::syscall::ITimerSpec {
            it_interval: portix_rt::syscall::Timespec { tv_sec: 2, tv_nsec: 500 },
            it_value: portix_rt::syscall::Timespec { tv_sec: 2, tv_nsec: 500 },
        };
        let mut curr = portix_rt::syscall::ITimerSpec::default();
        let get_ok = if timerid >= 0 {
            let _ = portix_rt::syscall::sys_timer_settime(timerid, 0, &its, core::ptr::null_mut());
            let g = portix_rt::syscall::sys_timer_gettime(timerid, &mut curr) == 0;
            let _ = portix_rt::syscall::sys_timer_delete(timerid);
            let missing = curr.it_value.tv_sec * 1_000_000_000 + curr.it_value.tv_nsec;
            // Periodo redondeado a ticks de 10 ms (2 s + 500 ns -> 2,01 s); lo que falta: (0, 2,01 s].
            g && curr.it_interval.tv_sec == 2 && missing > 0 && missing <= 2_010_000_000
        } else { false };
        if get_ok {
            println!("[TEST 1582] sys_timer_gettime inspect timer verified (devuelve lo que falta, no lo guardado)");
        } else {
            println!("[TEST 1582] sys_timer_gettime failed: it_value={}s+{}ns it_interval={}s+{}ns", curr.it_value.tv_sec, curr.it_value.tv_nsec, curr.it_interval.tv_sec, curr.it_interval.tv_nsec);
        }
        }

    // 1583. sys_timer_getoverrun query returns 0 verified
    {
        let mut timerid: i32 = -1;
        let _ = portix_rt::syscall::sys_timer_create(0, core::ptr::null(), &mut timerid);
        let over = if timerid >= 0 {
            portix_rt::syscall::sys_timer_getoverrun(timerid)
        } else { -1 };
        if timerid >= 0 { let _ = portix_rt::syscall::sys_timer_delete(timerid); }
        if over == 0 {
            println!("[TEST 1583] sys_timer_getoverrun query returns 0 verified");
        } else {
            println!("[TEST 1583] sys_timer_getoverrun failed: {}", over);
        }
        }

    // 1584. sys_timer_delete destruction verified
    {
        let mut timerid: i32 = -1;
        let _ = portix_rt::syscall::sys_timer_create(0, core::ptr::null(), &mut timerid);
        let delete_ok = if timerid >= 0 {
            portix_rt::syscall::sys_timer_delete(timerid) == 0
        } else { false };
        if delete_ok {
            println!("[TEST 1584] sys_timer_delete destruction verified");
        } else {
            println!("[TEST 1584] sys_timer_delete failed");
        }
        }

    // 1585. sys_timer_create invalid clockid returns -EINVAL verified
    {
        let mut tid: i32 = 0;
        let res = portix_rt::syscall::sys_timer_create(99, core::ptr::null(), &mut tid);
        if res == -22 {
            println!("[TEST 1585] sys_timer_create invalid clockid returns -EINVAL verified");
        } else {
            println!("[TEST 1585] unexpected: {}", res);
        }
        }

    // 1586. sys_timer_delete invalid timerid returns -EINVAL verified
    {
        let res = portix_rt::syscall::sys_timer_delete(-1);
        if res == -22 {
            println!("[TEST 1586] sys_timer_delete invalid timerid returns -EINVAL verified");
        } else {
            println!("[TEST 1586] unexpected: {}", res);
        }
        }

    // 1590. sys_set_tid_address registration verified
    {
        let mut tid_val: i32 = 0;
        let pid = portix_rt::syscall::sys_getpid() as i32;
        let res = portix_rt::syscall::sys_set_tid_address(&mut tid_val);
        if res == pid {
            println!("[TEST 1590] sys_set_tid_address registration verified");
        } else {
            println!("[TEST 1590] sys_set_tid_address failed: res={}, pid={}", res, pid);
        }
        }

    // 1591. sys_rt_tgsigqueueinfo signal zero probe verified
    {
        let pid = portix_rt::syscall::sys_getpid() as i32;
        let siginfo = [0u8; 128];
        let res = portix_rt::syscall::sys_rt_tgsigqueueinfo(pid, pid, 0, siginfo.as_ptr() as usize);
        if res == 0 {
            println!("[TEST 1591] sys_rt_tgsigqueueinfo signal zero probe verified");
        } else {
            println!("[TEST 1591] sys_rt_tgsigqueueinfo failed: {}", res);
        }
        }

    // 1592. sys_rt_tgsigqueueinfo invalid signal returns -EINVAL verified
    {
        let pid = portix_rt::syscall::sys_getpid() as i32;
        let siginfo = [0u8; 128];
        let res = portix_rt::syscall::sys_rt_tgsigqueueinfo(pid, pid, 999, siginfo.as_ptr() as usize);
        if res == -22 {
            println!("[TEST 1592] sys_rt_tgsigqueueinfo invalid signal returns -EINVAL verified");
        } else {
            println!("[TEST 1592] unexpected: {}", res);
        }
        }

    // 1593. sys_rt_tgsigqueueinfo nonexistent tgid returns -ESRCH verified
    {
        let siginfo = [0u8; 128];
        let res = portix_rt::syscall::sys_rt_tgsigqueueinfo(999999, 999999, 0, siginfo.as_ptr() as usize);
        if res == -3 {
            println!("[TEST 1593] sys_rt_tgsigqueueinfo nonexistent tgid returns -ESRCH verified");
        } else {
            println!("[TEST 1593] unexpected: {}", res);
        }
        }

    // 1594. sys_rt_sigsuspend valid invocation returns -EINTR verified
    {
        // [T-001/FIFO] sigsuspend REAL (POSIX): con SIGALRM bloqueada se arma
        // alarm(1); sigsuspend(mask=0) la desbloquea de forma atomica y espera.
        // Se exige: -EINTR, manejador ejecutado (14), >= ~1 s de espera real, y
        // la mascara PREVIA (SIGALRM bloqueada) restaurada al volver.
        SIG_LAST.store(0, Ordering::SeqCst);
        let act = portix_rt::syscall::SigAction { sa_handler: usr1_handler as *const () as usize, sa_flags: 0, sa_mask: 0 };
        let _ = portix_rt::sigaction(14, Some(&act), None);
        let _ = portix_rt::sigprocmask(portix_rt::syscall::SIG_SETMASK, Some(1u64 << 14), None);
        let t0 = portix_rt::syscall::sys_uptime();
        let _ = portix_rt::alarm(1);
        let mask = 0u64;
        let res = portix_rt::syscall::sys_rt_sigsuspend(&mask as *const _ as usize, 8);
        let dt = portix_rt::syscall::sys_uptime().wrapping_sub(t0);
        let mut after = 0u64;
        let _ = portix_rt::sigprocmask(portix_rt::syscall::SIG_BLOCK, None, Some(&mut after));
        let _ = portix_rt::sigprocmask(portix_rt::syscall::SIG_SETMASK, Some(0), None);
        let _ = portix_rt::sysaction_default(14);
        if res == -4 && SIG_LAST.load(Ordering::SeqCst) == 14 && dt >= 50 && after & (1u64 << 14) != 0 {
            println!("[TEST 1594] sys_rt_sigsuspend valid invocation returns -EINTR verified");
        } else {
            println!("[TEST 1594] unexpected: {} (handler={} ticks={} mascara_despues=0x{:x})", res, SIG_LAST.load(Ordering::SeqCst), dt, after);
        }
        }

    // 1595. sys_rt_sigsuspend invalid sigsetsize returns -EINVAL verified
    {
        let mask = 0u64;
        let res = portix_rt::syscall::sys_rt_sigsuspend(&mask as *const _ as usize, 16);
        if res == -22 {
            println!("[TEST 1595] sys_rt_sigsuspend invalid sigsetsize returns -EINVAL verified");
        } else {
            println!("[TEST 1595] unexpected: {}", res);
        }
        }

    // 1596. sys_sendmsg invalid fd returns -EBADF verified
    {
        let hdr = portix_rt::syscall::MsgHdr::default();
        let res = portix_rt::syscall::sys_sendmsg(-1, &hdr, 0);
        if res == -9 {
            println!("[TEST 1596] sys_sendmsg invalid fd returns -EBADF verified");
        } else {
            println!("[TEST 1596] unexpected: {}", res);
        }
        }

    // 1597. sys_recvmsg invalid fd returns -EBADF verified
    {
        let mut hdr = portix_rt::syscall::MsgHdr::default();
        let res = portix_rt::syscall::sys_recvmsg(-1, &mut hdr, 0);
        if res == -9 {
            println!("[TEST 1597] sys_recvmsg invalid fd returns -EBADF verified");
        } else {
            println!("[TEST 1597] unexpected: {}", res);
        }
        }

    // 1598. sys_sendmmsg invalid fd returns -EBADF verified
    {
        let res = portix_rt::syscall::sys_sendmmsg(-1, 0, 1, 0);
        if res == -9 {
            println!("[TEST 1598] SIN-SUSTRATO (T-202): sendmmsg Bad FD EBADF (sys_sendmmsg sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito)");
        } else {
            println!("[TEST 1598] SIN-SUSTRATO (T-202): sendmmsg Bad FD EBADF (sys_sendmmsg sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) [valores: {}]", res);
        }
        }

    // 1599. sys_recvmmsg invalid fd returns -EBADF verified
    {
        let res = portix_rt::syscall::sys_recvmmsg(-1, 0, 1, 0, 0);
        if res == -9 {
            println!("[TEST 1599] sys_recvmmsg invalid fd returns -EBADF verified");
        } else {
            println!("[TEST 1599] unexpected: {}", res);
        }
        }

    // 1600. Epoch XXIX Grand Master System V IPC, Thread Area & Advanced Sockets/Signals
    {
        let shmid = portix_rt::syscall::sys_shmget(1600, 4096, portix_rt::syscall::IPC_CREAT);
        let shm_ok = if shmid >= 0 {
            let addr = portix_rt::syscall::sys_shmat(shmid, 0, 0);
            let dt = portix_rt::syscall::sys_shmdt(addr);
            let rm = portix_rt::syscall::sys_shmctl(shmid, portix_rt::syscall::IPC_RMID, core::ptr::null_mut());
            addr >= 0x4000_0000_0000 && dt == 0 && rm == 0
        } else { false };

        let semid = portix_rt::syscall::sys_semget(1600, 2, portix_rt::syscall::IPC_CREAT);
        let sem_ok = if semid >= 0 {
            let set = portix_rt::syscall::sys_semctl(semid, 0, portix_rt::syscall::SEM_SETVAL, 10);
            let get = portix_rt::syscall::sys_semctl(semid, 0, portix_rt::syscall::SEM_GETVAL, 0);
            let rm = portix_rt::syscall::sys_semctl(semid, 0, portix_rt::syscall::IPC_RMID, 0);
            set == 0 && get == 10 && rm == 0
        } else { false };

        let mut tid: i32 = 0;
        let tid_ok = portix_rt::syscall::sys_set_tid_address(&mut tid) == portix_rt::syscall::sys_getpid() as i32;

        if shm_ok && sem_ok && tid_ok {
            println!("[TEST 1600] SIN-SUSTRATO (T-101): shmget, shmat, shmdt, shmctl y mas (sys_shmget, sys_shmat, sys_shmdt, sys_shmctl, sys_semget, sys_semctl: IPC System V sin implementar en Portix, era una maqueta; -ENOSYS desde 2.2.0)");
        } else {
            println!("[TEST 1600] SIN-SUSTRATO (T-101): shmget, shmat, shmdt, shmctl y mas (sys_shmget, sys_shmat, sys_shmdt, sys_shmctl, sys_semget, sys_semctl: IPC System V sin implementar en Portix, era una maqueta; -ENOSYS desde 2.2.0)");
        }
        }

    // 1601. sys_io_uring_setup initialization verified
    {
        let mut params = portix_rt::syscall::IoUringParams::default();
        let ring_fd = portix_rt::syscall::sys_io_uring_setup(32, &mut params);
        if ring_fd >= 0 && params.sq_entries == 32 && params.cq_entries == 64 {
            println!("[TEST 1601] SIN-SUSTRATO (T-195): io_uring_setup Valid Setup (sys_io_uring_setup sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito)");
            let _ = portix_rt::syscall::sys_close(ring_fd);
        } else {
            println!("[TEST 1601] SIN-SUSTRATO (T-195): io_uring_setup Valid Setup (sys_io_uring_setup sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) [valores: {}]", ring_fd);
        }
        }

    // 1602. sys_io_uring_enter submission verified
    {
        let mut params = portix_rt::syscall::IoUringParams::default();
        let ring_fd = portix_rt::syscall::sys_io_uring_setup(32, &mut params);
        let res = if ring_fd >= 0 {
            portix_rt::syscall::sys_io_uring_enter(ring_fd, 2, 0, 0, core::ptr::null())
        } else { -1 };
        if ring_fd >= 0 { let _ = portix_rt::syscall::sys_close(ring_fd); }
        if res == 2 {
            println!("[TEST 1602] SIN-SUSTRATO (T-195): io_uring_enter Submission (sys_io_uring_setup, sys_io_uring_enter sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito)");
        } else {
            println!("[TEST 1602] SIN-SUSTRATO (T-195): io_uring_enter Submission (sys_io_uring_setup, sys_io_uring_enter sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) [valores: {}]", res);
        }
        }

    // 1603. sys_io_uring_register configuration verified
    {
        let mut params = portix_rt::syscall::IoUringParams::default();
        let ring_fd = portix_rt::syscall::sys_io_uring_setup(32, &mut params);
        let res = if ring_fd >= 0 {
            portix_rt::syscall::sys_io_uring_register(ring_fd, 0, core::ptr::null(), 0)
        } else { -1 };
        if ring_fd >= 0 { let _ = portix_rt::syscall::sys_close(ring_fd); }
        if res == 0 {
            println!("[TEST 1603] SIN-SUSTRATO (T-195): io_uring_register Config (sys_io_uring_enter, sys_io_uring_setup, sys_io_uring_register sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito)");
        } else {
            println!("[TEST 1603] SIN-SUSTRATO (T-195): io_uring_register Config (sys_io_uring_enter, sys_io_uring_setup, sys_io_uring_register sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) [valores: {}]", res);
        }
        }

    // 1604. sys_io_uring_setup zero entries returns -EINVAL verified
    {
        let mut params = portix_rt::syscall::IoUringParams::default();
        let res = portix_rt::syscall::sys_io_uring_setup(0, &mut params);
        if res == -22 {
            println!("[TEST 1604] SIN-SUSTRATO (T-195): io_uring_setup Zero Entries EINVAL (sys_io_uring_register, sys_io_uring_setup sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito)");
        } else {
            println!("[TEST 1604] SIN-SUSTRATO (T-195): io_uring_setup Zero Entries EINVAL (sys_io_uring_register, sys_io_uring_setup sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) [valores: {}]", res);
        }
        }

    // 1605. sys_io_uring_enter invalid fd returns -EBADF verified
    {
        let res = portix_rt::syscall::sys_io_uring_enter(-1, 1, 0, 0, core::ptr::null());
        if res == -9 {
            println!("[TEST 1605] SIN-SUSTRATO (T-195): io_uring_enter Bad FD EBADF (sys_io_uring_register, sys_io_uring_setup, sys_io_uring_enter sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito)");
        } else {
            println!("[TEST 1605] SIN-SUSTRATO (T-195): io_uring_enter Bad FD EBADF (sys_io_uring_register, sys_io_uring_setup, sys_io_uring_enter sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) [valores: {}]", res);
        }
        }

    // 1606. sys_io_uring_register invalid opcode returns -EINVAL verified
    {
        let mut params = portix_rt::syscall::IoUringParams::default();
        let ring_fd = portix_rt::syscall::sys_io_uring_setup(32, &mut params);
        let res = if ring_fd >= 0 {
            portix_rt::syscall::sys_io_uring_register(ring_fd, 99, core::ptr::null(), 0)
        } else { -1 };
        if ring_fd >= 0 { let _ = portix_rt::syscall::sys_close(ring_fd); }
        if res == -22 {
            println!("[TEST 1606] SIN-SUSTRATO (T-195): io_uring_register Bad Opcode EINVAL (sys_io_uring_setup, sys_io_uring_enter, sys_io_uring_register sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito)");
        } else {
            println!("[TEST 1606] SIN-SUSTRATO (T-195): io_uring_register Bad Opcode EINVAL (sys_io_uring_setup, sys_io_uring_enter, sys_io_uring_register sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) [valores: {}]", res);
        }
        }

    // 1607. sys_rseq valid registration verified
    {
        let mut rseq_struct = [0u8; 32];
        let res = portix_rt::syscall::sys_rseq(rseq_struct.as_mut_ptr() as *mut portix_rt::syscall::Rseq, 32, 0, 0);
        if res == 0 {
            println!("[TEST 1607] SIN-SUSTRATO (T-202): rseq Valid Registration (sys_io_uring_register, sys_io_uring_setup, sys_rseq sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito)");
        } else {
            println!("[TEST 1607] SIN-SUSTRATO (T-202): rseq Valid Registration (sys_io_uring_register, sys_io_uring_setup, sys_rseq sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) [valores: {}]", res);
        }
        }

    // 1608. sys_rseq invalid length returns -EINVAL verified
    {
        let mut rseq_struct = [0u8; 32];
        let res = portix_rt::syscall::sys_rseq(rseq_struct.as_mut_ptr() as *mut portix_rt::syscall::Rseq, 16, 0, 0);
        if res == -22 {
            println!("[TEST 1608] SIN-SUSTRATO (T-202): rseq Bad Length EINVAL (sys_rseq sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito)");
        } else {
            println!("[TEST 1608] SIN-SUSTRATO (T-202): rseq Bad Length EINVAL (sys_rseq sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) [valores: {}]", res);
        }
        }

    // 1609. pkey_alloc sin claves libres devuelve -ENOSPC
    {
        let ret = portix_rt::syscall::sys_pkey_alloc(0, 1);
        if ret == -28 {
            println!("[TEST 1609] pkey_alloc sin claves libres devuelve -ENOSPC (sin PKU)");
        } else {
            println!("[TEST 1609] fallido: {} (esperado -28)", ret);
        }
    }
    // 1610. pkey_mprotect: pkey -1 aplica la proteccion; las claves 0 y 1 (no asignadas) -EINVAL
    {
        // [T1b.2] nunca sobre el propio .text (perderia PROT_EXEC): pagina anonima propia
        let pag = portix_rt::syscall::sys_mmap(0, 4096, 3, 0x22);
        let (mut a, mut b, mut c) = (-99i32, -99i32, -99i32);
        if pag > 0 {
            a = portix_rt::syscall::sys_pkey_mprotect(pag as usize, 4096, 3, -1);
            b = portix_rt::syscall::sys_pkey_mprotect(pag as usize, 4096, 3, 0);
            c = portix_rt::syscall::sys_pkey_mprotect(pag as usize, 4096, 3, 1);
            let _ = portix_rt::syscall::sys_munmap(pag as usize, 4096);
        }
        if a == 0 && b == -22 && c == -22 {
            println!("[TEST 1610] pkey_mprotect con pkey -1 devuelve 0 y con las claves 0 y 1 (no asignadas) -EINVAL");
        } else {
            println!("[TEST 1610] fallido: a={} b={} c={}", a, b, c);
        }
    }
    // 1611. pkey_free de la clave 1 (nunca asignada) devuelve -EINVAL
    {
        let ret = portix_rt::syscall::sys_pkey_free(1);
        if ret == -22 {
            println!("[TEST 1611] pkey_free de la clave 1, nunca asignada, devuelve -EINVAL");
        } else {
            println!("[TEST 1611] fallido: {} (esperado -22)", ret);
        }
    }
    // 1612. pkey_free repetido de la clave 0 devuelve -EINVAL las dos veces (sin estado que cambie)
    {
        let ret = (portix_rt::syscall::sys_pkey_free(0), portix_rt::syscall::sys_pkey_free(0));
        if ret == (-22, -22) {
            println!("[TEST 1612] pkey_free repetido de la clave 0 devuelve -EINVAL las dos veces");
        } else {
            println!("[TEST 1612] fallido: {:?} (esperado (-22, -22))", ret);
        }
    }
    // 1613. pkey_mprotect con clave 99 devuelve -EINVAL
    {
        let ret = portix_rt::syscall::sys_pkey_mprotect(0x20000000, 4096, 3, 99);
        if ret == -22 {
            println!("[TEST 1613] pkey_mprotect con clave 99 devuelve -EINVAL");
        } else {
            println!("[TEST 1613] fallido: {} (esperado -22)", ret);
        }
    }
    // 1614. sys_futex_waitv con plazo absoluto ya vencido devuelve -ETIMEDOUT
    {
        let mut word: u32 = 7;
        let waiter = portix_rt::syscall::FutexWaitv { val: 7, uaddr: &mut word as *mut u32 as usize, flags: 0x02, __reserved: 0 };
        let ts = portix_rt::syscall::Timespec { tv_sec: 0, tv_nsec: 0 };
        let res = portix_rt::syscall::sys_futex_waitv(&waiter, 1, 0, &ts, 1);
        if res == -110 {
            println!("[TEST 1614] sys_futex_waitv plazo absoluto vencido devuelve -ETIMEDOUT verified");
        } else {
            println!("[TEST 1614] unexpected: {} (se esperaba -110)", res);
        }
    }

    // 1615. sys_futex_waitv zero count returns -EINVAL verified
    {
        let waiters = [0u64; 8];
        let res = portix_rt::syscall::sys_futex_waitv(waiters.as_ptr() as *const portix_rt::syscall::FutexWaitv, 0, 0, core::ptr::null(), 0);
        if res == -22 {
            println!("[TEST 1615] sys_futex_waitv zero count returns -EINVAL verified");
        } else {
            println!("[TEST 1615] unexpected: {}", res);
        }
        }

    // 1616. sys_futex_waitv invalid tv_nsec returns -EINVAL verified
    {
        let waiters = [0u64; 8];
        let bad_ts = portix_rt::syscall::Timespec { tv_sec: 0, tv_nsec: 2_000_000_000 };
        let res = portix_rt::syscall::sys_futex_waitv(waiters.as_ptr() as *const portix_rt::syscall::FutexWaitv, 1, 0, &bad_ts, 0);
        if res == -22 {
            println!("[TEST 1616] sys_futex_waitv invalid tv_nsec returns -EINVAL verified");
        } else {
            println!("[TEST 1616] unexpected: {}", res);
        }
        }

    // 1617. sys_mlock2 page locking verified
    {
        let res = portix_rt::syscall::sys_mlock2(0x20000000, 4096, portix_rt::syscall::MLOCK_ONFAULT);
        if res == 0 {
            println!("[TEST 1617] sys_mlock2 page locking verified");
        } else {
            println!("[TEST 1617] sys_mlock2 failed: {}", res);
        }
        }

    // 1618. sys_mlock2 unaligned address inside a mapping is rounded (0)
    {
        let pag = portix_rt::syscall::sys_mmap(0, 8192, 3, 0x22);
        let base = if pag > 0 { pag as usize } else { 0 };
        let res = if base != 0 { portix_rt::syscall::sys_mlock2(base + 0x123, 4096, 0) } else { -1 };
        let outside = portix_rt::syscall::sys_mlock2(0x123, 4096, 0);
        if pag > 0 { let _ = portix_rt::syscall::sys_munmap(base, 8192); }
        if res == 0 && outside == -12 {
            println!("[TEST 1618] sys_mlock2 unaligned address rounded and locked verified");
        } else {
            println!("[TEST 1618] unexpected: {} fuera={}", res, outside);
        }
    }

    // 1619. sys_mlock2 invalid flags returns -EINVAL verified
    {
        let res = portix_rt::syscall::sys_mlock2(0x20000000, 4096, 99);
        if res == -22 {
            println!("[TEST 1619] sys_mlock2 invalid flags returns -EINVAL verified");
        } else {
            println!("[TEST 1619] unexpected: {}", res);
        }
        }

    // 1620. sys_set_robust_list registration verified
    {
        let head = [0u8; 24];
        let res = portix_rt::syscall::sys_set_robust_list(head.as_ptr() as usize, 24);
        if res == 0 {
            println!("[TEST 1620] sys_set_robust_list registration verified");
        } else {
            println!("[TEST 1620] sys_set_robust_list failed: {}", res);
        }
        }

    // 1621. sys_get_robust_list query verified
    {
        let mut out_head: usize = 0;
        let mut out_len: usize = 0;
        let res = portix_rt::syscall::sys_get_robust_list(0, &mut out_head, &mut out_len);
        if res == 0 && out_len == 24 {
            println!("[TEST 1621] sys_get_robust_list query verified");
        } else {
            println!("[TEST 1621] sys_get_robust_list failed: res={}, len={}", res, out_len);
        }
        }

    // 1622. sys_set_robust_list invalid length returns -EINVAL verified
    {
        let head = [0u8; 24];
        let res = portix_rt::syscall::sys_set_robust_list(head.as_ptr() as usize, 12);
        if res == -22 {
            println!("[TEST 1622] sys_set_robust_list invalid length returns -EINVAL verified");
        } else {
            println!("[TEST 1622] unexpected: {}", res);
        }
        }

    // 1623. sys_get_robust_list negative pid returns -ESRCH verified (Linux; antes -EINVAL)
    {
        let mut out_head: usize = 0;
        let mut out_len: usize = 0;
        let res = portix_rt::syscall::sys_get_robust_list(-1, &mut out_head, &mut out_len);
        if res == -3 {
            println!("[TEST 1623] sys_get_robust_list negative pid returns -ESRCH verified");
        } else {
            println!("[TEST 1623] unexpected: {}", res);
        }
        }

    // 1624. sys_sched_rr_get_interval quantum query verified
    {
        let mut ts = portix_rt::syscall::Timespec::default();
        let res = portix_rt::syscall::sys_sched_rr_get_interval(0, &mut ts);
        if res == 0 && ts.tv_nsec == 100_000_000 {
            println!("[TEST 1624] sys_sched_rr_get_interval quantum query verified");
        } else {
            println!("[TEST 1624] sys_sched_rr_get_interval failed: res={}, nsec={}", res, ts.tv_nsec);
        }
        }

    // 1625. sys_sched_rr_get_interval negative pid returns -EINVAL verified
    {
        let mut ts = portix_rt::syscall::Timespec::default();
        let res = portix_rt::syscall::sys_sched_rr_get_interval(-1, &mut ts);
        if res == -22 {
            println!("[TEST 1625] sys_sched_rr_get_interval negative pid returns -EINVAL verified");
        } else {
            println!("[TEST 1625] unexpected: {}", res);
        }
        }

    // 1626. sys_ioprio_get priority query verified
    {
        let prio = portix_rt::syscall::sys_ioprio_get(portix_rt::syscall::IOPRIO_WHO_PROCESS, 0);
        if prio == 16388 {
            println!("[TEST 1626] sys_ioprio_get priority query verified");
        } else {
            println!("[TEST 1626] sys_ioprio_get failed: {}", prio);
        }
        }

    // 1627. sys_ioprio_set priority assignment verified
    {
        let res = portix_rt::syscall::sys_ioprio_set(portix_rt::syscall::IOPRIO_WHO_PROCESS, 0, 16388);
        if res == 0 {
            println!("[TEST 1627] sys_ioprio_set priority assignment verified");
        } else {
            println!("[TEST 1627] sys_ioprio_set failed: {}", res);
        }
        }

    // 1628. sys_ioprio_get invalid target returns -EINVAL verified
    {
        let res = portix_rt::syscall::sys_ioprio_get(99, 0);
        if res == -22 {
            println!("[TEST 1628] sys_ioprio_get invalid target returns -EINVAL verified");
        } else {
            println!("[TEST 1628] unexpected: {}", res);
        }
        }

    // 1629. sys_ioprio_set invalid prio returns -EINVAL verified
    {
        let res = portix_rt::syscall::sys_ioprio_set(portix_rt::syscall::IOPRIO_WHO_PROCESS, 0, -1);
        if res == -22 {
            println!("[TEST 1629] sys_ioprio_set invalid prio returns -EINVAL verified");
        } else {
            println!("[TEST 1629] unexpected: {}", res);
        }
        }

    // 1630. sys_restart_syscall invocation returns -EINTR verified
    {
        let res = portix_rt::syscall::sys_restart_syscall();
        if res == -4 {
            println!("[TEST 1630] sys_restart_syscall invocation returns -EINTR verified");
        } else {
            println!("[TEST 1630] sys_restart_syscall failed: {}", res);
        }
        }

    // 1631. sys_kexec_load zero segments verified
    {
        let res = portix_rt::syscall::sys_kexec_load(0, 0, core::ptr::null(), 0);
        if res == 0 {
            println!("[TEST 1631] SIN-SUSTRATO (T-199): kexec_load Zero Segments (sys_kexec_load sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito)");
        } else {
            println!("[TEST 1631] SIN-SUSTRATO (T-199): kexec_load Zero Segments (sys_kexec_load sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) [valores: {}]", res);
        }
        }

    // 1632. sys_kexec_load excess segments returns -EINVAL verified
    {
        let res = portix_rt::syscall::sys_kexec_load(0, 32, core::ptr::null(), 0);
        if res == -22 {
            println!("[TEST 1632] SIN-SUSTRATO (T-199): kexec_load Excess Segments EINVAL (sys_kexec_load sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito)");
        } else {
            println!("[TEST 1632] SIN-SUSTRATO (T-199): kexec_load Excess Segments EINVAL (sys_kexec_load sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) [valores: {}]", res);
        }
        }

    // 1633. sys_kexec_file_load invalid fd returns -EBADF verified
    {
        let res = portix_rt::syscall::sys_kexec_file_load(-1, -1, 0, core::ptr::null(), 0);
        if res == -9 {
            println!("[TEST 1633] SIN-SUSTRATO (T-199): kexec_file_load Bad FD EBADF (sys_kexec_load, sys_kexec_file_load sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito)");
        } else {
            println!("[TEST 1633] SIN-SUSTRATO (T-199): kexec_file_load Bad FD EBADF (sys_kexec_load, sys_kexec_file_load sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) [valores: {}]", res);
        }
        }

    // 1634. [2.2.0] sys_process_vm_readv del propio pid trae el contenido remoto (antes pasaba contra el falso que no copiaba)
    {
        let my_pid = portix_rt::syscall::sys_getpid() as i32;
        let mut lbuf = [0u8; 16];
        let mut rbuf = [0x3Cu8; 16];
        let lvec = portix_rt::syscall::IoVec { iov_base: lbuf.as_mut_ptr(), iov_len: 16 };
        let rvec = portix_rt::syscall::IoVec { iov_base: rbuf.as_mut_ptr(), iov_len: 16 };
        let res = portix_rt::syscall::sys_process_vm_readv(my_pid, &lvec as *const _ as usize, 1, &rvec as *const _ as usize, 1, 0);
        if res == 16 && lbuf == [0x3Cu8; 16] {
            println!("[TEST 1634] sys_process_vm_readv del propio pid trae el contenido remoto");
        } else {
            println!("[TEST 1634] sys_process_vm_readv failed: {}", res);
        }
        }

    // 1635. sys_process_vm_readv nonexistent pid returns -ESRCH verified
    {
        let mut lbuf = [0u8; 16];
        let mut rbuf = [0u8; 16];
        let lvec = portix_rt::syscall::IoVec { iov_base: lbuf.as_mut_ptr(), iov_len: 16 };
        let rvec = portix_rt::syscall::IoVec { iov_base: rbuf.as_mut_ptr(), iov_len: 16 };
        let res = portix_rt::syscall::sys_process_vm_readv(999999, &lvec as *const _ as usize, 1, &rvec as *const _ as usize, 1, 0);
        if res == -3 {
            println!("[TEST 1635] sys_process_vm_readv nonexistent pid returns -ESRCH verified");
        } else {
            println!("[TEST 1635] unexpected: {}", res);
        }
        }

    // 1636. [2.2.0] sys_process_vm_writev al propio pid deja el contenido local en el remoto (antes pasaba contra el falso que no copiaba)
    {
        let my_pid = portix_rt::syscall::sys_getpid() as i32;
        let mut lbuf = [0x3Cu8; 16];
        let mut rbuf = [0u8; 16];
        let lvec = portix_rt::syscall::IoVec { iov_base: lbuf.as_mut_ptr(), iov_len: 16 };
        let rvec = portix_rt::syscall::IoVec { iov_base: rbuf.as_mut_ptr(), iov_len: 16 };
        let res = portix_rt::syscall::sys_process_vm_writev(my_pid, &lvec as *const _ as usize, 1, &rvec as *const _ as usize, 1, 0);
        if res == 16 && rbuf == [0x3Cu8; 16] {
            println!("[TEST 1636] sys_process_vm_writev al propio pid deja el contenido local en el remoto");
        } else {
            println!("[TEST 1636] sys_process_vm_writev failed: {}", res);
        }
        }

    // 1637. sys_process_vm_writev nonexistent pid returns -ESRCH verified
    {
        let mut lbuf = [0u8; 16];
        let mut rbuf = [0u8; 16];
        let lvec = portix_rt::syscall::IoVec { iov_base: lbuf.as_mut_ptr(), iov_len: 16 };
        let rvec = portix_rt::syscall::IoVec { iov_base: rbuf.as_mut_ptr(), iov_len: 16 };
        let res = portix_rt::syscall::sys_process_vm_writev(999999, &lvec as *const _ as usize, 1, &rvec as *const _ as usize, 1, 0);
        if res == -3 {
            println!("[TEST 1637] sys_process_vm_writev nonexistent pid returns -ESRCH verified");
        } else {
            println!("[TEST 1637] unexpected: {}", res);
        }
        }
}
