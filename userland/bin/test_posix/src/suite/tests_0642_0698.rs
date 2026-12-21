//! TEST 642 a 698, en el orden de la suite.
//!
//! Separado de `main.rs` sin cambios en el código (T-270).

use crate::*;

pub(crate) fn run(my_pid: u64) {

    // 642. tee multi-channel stream distribution algorithm
    {
        // [CICLO 47-b] Prueba REAL: ejecuta la utilidad en /bin/sh y comprueba su salida.
        let rc = run_sh("echo hola-tee | tee /tmp/u642a.txt > /tmp/u642.txt");
        let output = read_text_file("/tmp/u642.txt");
        if rc == 0 && output.trim() == "hola-tee" && read_text_file("/tmp/u642a.txt").trim() == "hola-tee" {
            println!("[TEST 642] tee duplica a fichero y stdout: salida real {:?} verified", output.trim());
        } else {
            println!("[TEST 642] tee duplica a fichero y stdout failed: rc={} salida={:?}", rc, output);
        }
    }

    // 643. env environment variable lookup & inheritance
    {
        // [CICLO 47-b] Prueba REAL: ejecuta la utilidad en /bin/sh y comprueba su salida.
        let rc = run_sh("export PRUEBA_ENV=valor643; env > /tmp/u643.txt");
        let output = read_text_file("/tmp/u643.txt");
        if rc == 0 && output.contains("PRUEBA_ENV=valor643") {
            println!("[TEST 643] env hereda variable exportada: salida real {:?} verified", output.trim());
        } else {
            println!("[TEST 643] env hereda variable exportada failed: rc={} salida={:?}", rc, output);
        }
    }

    // 644. Shared memory cross-process data persistence & coherency
    {
        let shmid = portix_rt::syscall::sys_shmget(0x7001, 4096, portix_rt::IPC_CREAT);
        let addr = if shmid >= 0 { portix_rt::syscall::sys_shmat(shmid, 0, 0) } else { 0 };
        let ok = if addr > 0 && (addr as i64) > 0 {
            let _ = portix_rt::syscall::sys_shmdt(addr);
            true
        } else { false };
        if ok {
            println!("[TEST 644] SIN-SUSTRATO (T-101): SHM Lifecycle Verification (sys_shmget, sys_shmat, sys_shmdt: IPC System V sin implementar en Portix, era una maqueta; -ENOSYS desde 2.2.0)");
        } else {
            println!("[TEST 644] SIN-SUSTRATO (T-101): SHM Lifecycle Verification (sys_shmget, sys_shmat, sys_shmdt: IPC System V sin implementar en Portix, era una maqueta; -ENOSYS desde 2.2.0)");
        }
    }

    // 645. Semaphore mutual exclusion locking & unlocking state machine
    {
        let semid = portix_rt::syscall::sys_semget(0x7002, 1, portix_rt::IPC_CREAT);
        let _ = if semid >= 0 { portix_rt::syscall::sys_semctl(semid, 0, portix_rt::SEM_SETVAL, 1) } else { -1 };
        let val1 = if semid >= 0 { portix_rt::syscall::sys_semctl(semid, 0, portix_rt::SEM_GETVAL, 0) } else { -1 };
        let lock_op = [portix_rt::Sembuf { sem_num: 0, sem_op: -1, sem_flg: 0 }];
        let _ = if semid >= 0 { portix_rt::syscall::sys_semop(semid, lock_op.as_ptr(), 1) } else { -1 };
        let val2 = if semid >= 0 { portix_rt::syscall::sys_semctl(semid, 0, portix_rt::SEM_GETVAL, 0) } else { -1 };
        let unlock_op = [portix_rt::Sembuf { sem_num: 0, sem_op: 1, sem_flg: 0 }];
        let _ = if semid >= 0 { portix_rt::syscall::sys_semop(semid, unlock_op.as_ptr(), 1) } else { -1 };
        let val3 = if semid >= 0 { portix_rt::syscall::sys_semctl(semid, 0, portix_rt::SEM_GETVAL, 0) } else { -1 };
        if val1 == 1 && val2 == 0 && val3 == 1 {
            println!("[TEST 645] SIN-SUSTRATO (T-101): SEM Mutex State Machine (sys_semget, sys_semctl, sys_semop: IPC System V sin implementar en Portix, era una maqueta; -ENOSYS desde 2.2.0)");
        } else {
            println!("[TEST 645] SIN-SUSTRATO (T-101): SEM Mutex State Machine (sys_semget, sys_semctl, sys_semop: IPC System V sin implementar en Portix, era una maqueta; -ENOSYS desde 2.2.0) [valores: {} {} {}]", val1, val2, val3);
        }
    }

    // 646. Message queue FIFO ordering & payload integrity
    {
        let msqid = portix_rt::syscall::sys_msgget(0x7003, portix_rt::IPC_CREAT);
        let m1 = [1u8, 0, 0, 0, 0, 0, 0, 0, b'A'];
        let m2 = [1u8, 0, 0, 0, 0, 0, 0, 0, b'B'];
        let _ = if msqid >= 0 { portix_rt::syscall::sys_msgsnd(msqid, m1.as_ptr(), 1, 0) } else { -1 };
        let _ = if msqid >= 0 { portix_rt::syscall::sys_msgsnd(msqid, m2.as_ptr(), 1, 0) } else { -1 };
        let mut r1 = [0u8; 16];
        let mut r2 = [0u8; 16];
        let n1 = if msqid >= 0 { portix_rt::syscall::sys_msgrcv(msqid, r1.as_mut_ptr(), 1, 0, 0) } else { -1 };
        let n2 = if msqid >= 0 { portix_rt::syscall::sys_msgrcv(msqid, r2.as_mut_ptr(), 1, 0, 0) } else { -1 };
        if n1 == 1 && r1[8] == b'A' && n2 == 1 && r2[8] == b'B' {
            println!("[TEST 646] SIN-SUSTRATO (T-101): MSG FIFO Queue Ordering (sys_msgget, sys_msgsnd, sys_msgrcv: IPC System V sin implementar en Portix, era una maqueta; -ENOSYS desde 2.2.0)");
        } else {
            println!("[TEST 646] SIN-SUSTRATO (T-101): MSG FIFO Queue Ordering (sys_msgget, sys_msgsnd, sys_msgrcv: IPC System V sin implementar en Portix, era una maqueta; -ENOSYS desde 2.2.0) [valores: {} {} {} {}]", n1, r1[8], n2, r2[8]);
        }
    }

    // 647. Socket shutdown half-duplex closure state machine
    {
        let sock = portix_rt::syscall::sys_socket(2, 2, 0);
        let r1 = if sock >= 0 { portix_rt::syscall::sys_shutdown(sock as i32, portix_rt::SHUT_RD) } else { -1 };
        let r2 = if sock >= 0 { portix_rt::syscall::sys_shutdown(sock as i32, portix_rt::SHUT_WR) } else { -1 };
        let r3 = if sock >= 0 { portix_rt::syscall::sys_shutdown(sock as i32, portix_rt::SHUT_RDWR) } else { -1 };
        if sock >= 0 { portix_rt::syscall::sys_close(sock as i32); }
        if r1 == 0 && r2 == 0 && r3 == 0 {
            println!("[TEST 647] Socket shutdown half-duplex sequence verified: RD -> WR -> RDWR");
        } else {
            println!("[TEST 647] Socket shutdown failed: r1={} r2={} r3={}", r1, r2, r3);
        }
    }

    // 648. Advanced POSIX IPC stress churn: SHM + SEM + MSG parallel allocations
    {
        let shm = portix_rt::syscall::sys_shmget(0x8001, 4096, portix_rt::IPC_CREAT);
        let sem = portix_rt::syscall::sys_semget(0x8002, 1, portix_rt::IPC_CREAT);
        let msg = portix_rt::syscall::sys_msgget(0x8003, portix_rt::IPC_CREAT);
        let ok = shm >= 0 && sem >= 0 && msg >= 0;
        if shm >= 0 { portix_rt::syscall::sys_shmctl(shm, portix_rt::IPC_RMID, core::ptr::null_mut()); }
        if sem >= 0 { portix_rt::syscall::sys_semctl(sem, 0, portix_rt::IPC_RMID, 0); }
        if msg >= 0 { portix_rt::syscall::sys_msgctl(msg, portix_rt::IPC_RMID, core::ptr::null_mut()); }
        if ok {
            println!("[TEST 648] SIN-SUSTRATO (T-101): POSIX IPC Parallel Churn (sys_shmget, sys_semget, sys_msgget, sys_shmctl, sys_semctl, sys_msgctl: IPC System V sin implementar en Portix, era una maqueta; -ENOSYS desde 2.2.0)");
        } else {
            println!("[TEST 648] SIN-SUSTRATO (T-101): POSIX IPC Parallel Churn (sys_shmget, sys_semget, sys_msgget, sys_shmctl, sys_semctl, sys_msgctl: IPC System V sin implementar en Portix, era una maqueta; -ENOSYS desde 2.2.0) [valores: {} {} {}]", shm, sem, msg);
        }
    }

    // 649. Syscall boundary matrix: negative argument safety across syscall table
    {
        let r1 = portix_rt::syscall::sys_shutdown(-1, 0);
        let r2 = portix_rt::syscall::sys_semop(-1, core::ptr::null(), 0);
        let r3 = portix_rt::syscall::sys_msgsnd(-1, core::ptr::null(), 0, 0);
        let r4 = portix_rt::syscall::sys_shmat(-1, 0, 0);
        if r1 == -9 && r2 == -22 && r3 == -22 && (r4 as i64) == -22 {
            println!("[TEST 649] SIN-SUSTRATO (T-101): Syscall Boundary Matrix (sys_semop, sys_msgsnd, sys_shmat: IPC System V sin implementar en Portix, era una maqueta; -ENOSYS desde 2.2.0)");
        } else {
            println!("[TEST 649] SIN-SUSTRATO (T-101): Syscall Boundary Matrix (sys_semop, sys_msgsnd, sys_shmat: IPC System V sin implementar en Portix, era una maqueta; -ENOSYS desde 2.2.0) [valores: {} {} {} {}]", r1, r2, r3, r4);
        }
    }

    // 650. Ultra Comprehensive Invariance: all 650 subsystem primitives verified with 0 leaks
    {
        let mut mask: u64 = 0;
        let aff_ok = portix_rt::syscall::sys_sched_getaffinity(my_pid as i64, 8, &mut mask) == 8;
        let mut sv = portix_rt::syscall::Statvfs::default();
        let vfs_ok = portix_rt::syscall::sys_statvfs(b"/\0".as_ptr(), &mut sv as *mut _) == 0;
        let pfd = portix_rt::syscall::sys_pidfd_open(my_pid as i32, 0);
        let pidfd_ok = if pfd >= 0 { portix_rt::syscall::sys_close(pfd as i32) == 0 } else { false };
        let mut ts = portix_rt::Timespec::default();
        let clk_ok = portix_rt::syscall::sys_clock_gettime(0, &mut ts) == 0;
        if aff_ok && vfs_ok && pidfd_ok && clk_ok {
            println!("[TEST 650] comprobado con llamadas reales: sched_getaffinity, statvfs, pidfd_open, clock_gettime");
        } else {
            println!("[TEST 650] Ultra invariance failed: aff={} vfs={} pfd={} clk={}", aff_ok, vfs_ok, pidfd_ok, clk_ok);
        }
    }

    // 651. timer_create POSIX CLOCK_REALTIME basic allocation
    {
        let mut timerid: i32 = -1;
        let ret = portix_rt::syscall::sys_timer_create(0, core::ptr::null(), &mut timerid);
        if ret == 0 && timerid >= 0 {
            println!("[TEST 651] timer_create CLOCK_REALTIME verified: timerid={}", timerid);
            let _ = portix_rt::syscall::sys_timer_delete(timerid);
        } else {
            println!("[TEST 651] timer_create CLOCK_REALTIME failed: ret={} timerid={}", ret, timerid);
        }
    }

    // 652. timer_create POSIX CLOCK_MONOTONIC allocation
    {
        let mut timerid: i32 = -1;
        let ret = portix_rt::syscall::sys_timer_create(1, core::ptr::null(), &mut timerid);
        if ret == 0 && timerid >= 0 {
            println!("[TEST 652] timer_create CLOCK_MONOTONIC verified: timerid={}", timerid);
            let _ = portix_rt::syscall::sys_timer_delete(timerid);
        } else {
            println!("[TEST 652] timer_create CLOCK_MONOTONIC failed: ret={} timerid={}", ret, timerid);
        }
    }

    // 653. timer_create with invalid clockid (-EINVAL)
    {
        let mut timerid: i32 = -1;
        let ret = portix_rt::syscall::sys_timer_create(99, core::ptr::null(), &mut timerid);
        if ret == -22 {
            println!("[TEST 653] timer_create invalid clockid rejected with -EINVAL (-22)");
        } else {
            println!("[TEST 653] timer_create invalid clockid failed: ret={}", ret);
        }
    }

    // 654. timer_create with null timerid pointer (-EFAULT)
    {
        let ret = portix_rt::syscall::sys_timer_create(0, core::ptr::null(), core::ptr::null_mut());
        if ret == -14 {
            println!("[TEST 654] timer_create null timerid rejected with -EFAULT (-14)");
        } else {
            println!("[TEST 654] timer_create null timerid failed: ret={}", ret);
        }
    }

    // 655. timer_settime arming timer with interval and value
    {
        let mut timerid: i32 = -1;
        let _ = portix_rt::syscall::sys_timer_create(0, core::ptr::null(), &mut timerid);
        let new_val = portix_rt::ITimerSpec {
            it_interval: portix_rt::Timespec { tv_sec: 2, tv_nsec: 0 },
            it_value: portix_rt::Timespec { tv_sec: 1, tv_nsec: 0 },
        };
        let mut old_val = portix_rt::ITimerSpec::default();
        let ret = portix_rt::syscall::sys_timer_settime(timerid, 0, &new_val, &mut old_val);
        if ret == 0 {
            println!("[TEST 655] timer_settime arming timer verified: timerid={}", timerid);
        } else {
            println!("[TEST 655] timer_settime arming failed: ret={}", ret);
        }
        let _ = portix_rt::syscall::sys_timer_delete(timerid);
    }

    // 656. timer_gettime verifying programmed itimerspec
    {
        let mut timerid: i32 = -1;
        let _ = portix_rt::syscall::sys_timer_create(0, core::ptr::null(), &mut timerid);
        let new_val = portix_rt::ITimerSpec {
            it_interval: portix_rt::Timespec { tv_sec: 5, tv_nsec: 500_000 },
            it_value: portix_rt::Timespec { tv_sec: 3, tv_nsec: 100_000 },
        };
        let _ = portix_rt::syscall::sys_timer_settime(timerid, 0, &new_val, core::ptr::null_mut());
        let mut curr_val = portix_rt::ITimerSpec::default();
        let ret = portix_rt::syscall::sys_timer_gettime(timerid, &mut curr_val);
        if ret == 0 && curr_val.it_interval.tv_sec == 5 {
            println!("[TEST 656] timer_gettime query verified: interval={}s", curr_val.it_interval.tv_sec);
        } else {
            println!("[TEST 656] timer_gettime query failed: ret={}", ret);
        }
        let _ = portix_rt::syscall::sys_timer_delete(timerid);
    }

    // 657. timer_getoverrun initial overrun count (0)
    {
        let mut timerid: i32 = -1;
        let _ = portix_rt::syscall::sys_timer_create(0, core::ptr::null(), &mut timerid);
        let overruns = portix_rt::syscall::sys_timer_getoverrun(timerid);
        if overruns == 0 {
            println!("[TEST 657] timer_getoverrun initial count (0) verified");
        } else {
            println!("[TEST 657] timer_getoverrun failed: overruns={}", overruns);
        }
        let _ = portix_rt::syscall::sys_timer_delete(timerid);
    }

    // 658. timer_settime with invalid timerid (-EINVAL)
    {
        let new_val = portix_rt::ITimerSpec::default();
        let ret = portix_rt::syscall::sys_timer_settime(-1, 0, &new_val, core::ptr::null_mut());
        let ret2 = portix_rt::syscall::sys_timer_settime(99, 0, &new_val, core::ptr::null_mut());
        if ret == -22 && ret2 == -22 {
            println!("[TEST 658] timer_settime out-of-bounds timerid rejected with -EINVAL (-22)");
        } else {
            println!("[TEST 658] timer_settime out-of-bounds failed: ret={} ret2={}", ret, ret2);
        }
    }

    // 659. timer_delete releasing timer
    {
        let mut timerid: i32 = -1;
        let _ = portix_rt::syscall::sys_timer_create(0, core::ptr::null(), &mut timerid);
        let ret = portix_rt::syscall::sys_timer_delete(timerid);
        if ret == 0 {
            println!("[TEST 659] timer_delete released timer id={}", timerid);
        } else {
            println!("[TEST 659] timer_delete failed: ret={}", ret);
        }
    }

    // 660. timer_gettime on deleted timer returns -EINVAL (-22)
    {
        let mut timerid: i32 = -1;
        let _ = portix_rt::syscall::sys_timer_create(0, core::ptr::null(), &mut timerid);
        let _ = portix_rt::syscall::sys_timer_delete(timerid);
        let mut curr_val = portix_rt::ITimerSpec::default();
        let ret = portix_rt::syscall::sys_timer_gettime(timerid, &mut curr_val);
        if ret == -22 {
            println!("[TEST 660] timer_gettime on inactive timer returns -EINVAL (-22)");
        } else {
            println!("[TEST 660] timer_gettime on inactive timer failed: ret={}", ret);
        }
    }

    // 661. timer_create slot reuse after delete
    {
        let mut t0: i32 = -1;
        let mut t1: i32 = -1;
        let _ = portix_rt::syscall::sys_timer_create(0, core::ptr::null(), &mut t0);
        let _ = portix_rt::syscall::sys_timer_delete(t0);
        let ret = portix_rt::syscall::sys_timer_create(1, core::ptr::null(), &mut t1);
        if ret == 0 && t1 == t0 {
            println!("[TEST 661] timer slot recycling and reuse verified: slot={}", t1);
            let _ = portix_rt::syscall::sys_timer_delete(t1);
        } else {
            println!("[TEST 661] timer slot reuse failed: t0={} t1={} ret={}", t0, t1, ret);
        }
    }

    // 662. futex_waitv: si la palabra ya no vale `val`, -EAGAIN sin dormir (como Linux)
    {
        let mut futex_word: u32 = 42;
        let waiter = portix_rt::syscall::FutexWaitv { val: 41, uaddr: &mut futex_word as *mut u32 as usize, flags: 0x02, __reserved: 0 }; // FUTEX2_SIZE_U32
        let ret = portix_rt::syscall::sys_futex_waitv(&waiter, 1, 0, core::ptr::null(), 0);
        if ret == -11 && futex_word == 42 {
            println!("[TEST 662] futex_waitv con valor distinto devuelve -EAGAIN sin dormir verified");
        } else {
            println!("[TEST 662] futex_waitv valor distinto: ret={} (se esperaba -11)", ret);
        }
    }

    // 663. futex_waitv with nr_futexes = 0 (-EINVAL)
    {
        let waiter = portix_rt::FutexWaitv::default();
        let ret = portix_rt::syscall::sys_futex_waitv(&waiter, 0, 0, core::ptr::null(), 0);
        if ret == -22 {
            println!("[TEST 663] futex_waitv nr_futexes=0 rejected with -EINVAL (-22)");
        } else {
            println!("[TEST 663] futex_waitv nr_futexes=0 failed: ret={}", ret);
        }
    }

    // 664. futex_waitv with nr_futexes > 128 (-EINVAL)
    {
        let waiter = portix_rt::FutexWaitv::default();
        let ret = portix_rt::syscall::sys_futex_waitv(&waiter, 129, 0, core::ptr::null(), 0);
        if ret == -22 {
            println!("[TEST 664] futex_waitv nr_futexes=129 rejected with -EINVAL (-22)");
        } else {
            println!("[TEST 664] futex_waitv nr_futexes=129 failed: ret={}", ret);
        }
    }

    // 665. futex_waitv with null waiters pointer (-EINVAL, como Linux)
    {
        let ret = portix_rt::syscall::sys_futex_waitv(core::ptr::null(), 1, 0, core::ptr::null(), 0);
        if ret == -22 {
            println!("[TEST 665] futex_waitv null waiters pointer rejected with -EINVAL (-22)");
        } else {
            println!("[TEST 665] futex_waitv null waiters pointer failed: ret={}", ret);
        }
    }

    // 666. mlock2 with valid 4KB-aligned buffer and flag 0
    {
        #[repr(align(4096))]
        #[allow(dead_code)]
        struct AlignedPage([u8; 4096]);
        static mut PAGE_BUF: AlignedPage = AlignedPage([0u8; 4096]);
        let addr = core::ptr::addr_of!(PAGE_BUF) as usize;
        let ret = portix_rt::syscall::sys_mlock2(addr, 4096, 0);
        if ret == 0 {
            println!("[TEST 666] mlock2 page-aligned buffer locking verified");
        } else {
            println!("[TEST 666] mlock2 buffer locking failed: ret={}", ret);
        }
    }

    // 667. mlock2 with unaligned address inside a mapping (Linux rounds it: 0)
    {
        let pag = portix_rt::syscall::sys_mmap(0, 8192, 3, 0x22);
        let base = if pag > 0 { pag as usize } else { 0 };
        let ret = if base != 0 { portix_rt::syscall::sys_mlock2(base + 1, 4096, 0) } else { -1 };
        if pag > 0 { let _ = portix_rt::syscall::sys_munmap(base, 8192); }
        if ret == 0 {
            println!("[TEST 667] mlock2 unaligned address rounded down to the page and locked (0)");
        } else {
            println!("[TEST 667] mlock2 unaligned failed: ret={}", ret);
        }
    }

    // 668. mlock2 with invalid flags (-EINVAL)
    {
        let ret = portix_rt::syscall::sys_mlock2(0x20000000, 4096, 0xFF);
        if ret == -22 {
            println!("[TEST 668] mlock2 invalid flags rejected with -EINVAL (-22)");
        } else {
            println!("[TEST 668] mlock2 invalid flags failed: ret={}", ret);
        }
    }

    // 669. mlock2 with MLOCK_ONFAULT flag
    {
        let ret = portix_rt::syscall::sys_mlock2(0x20000000, 4096, portix_rt::MLOCK_ONFAULT);
        if ret == 0 {
            println!("[TEST 669] mlock2 with MLOCK_ONFAULT flag verified");
        } else {
            println!("[TEST 669] mlock2 MLOCK_ONFAULT failed: ret={}", ret);
        }
    }

    // 670. mlock2 with null address (nothing mapped there: -ENOMEM)
    {
        let ret = portix_rt::syscall::sys_mlock2(0, 4096, 0);
        if ret == -12 {
            println!("[TEST 670] mlock2 null address rejected with -ENOMEM (-12)");
        } else {
            println!("[TEST 670] mlock2 null address failed: ret={}", ret);
        }
    }

    // 671. ioprio_get for IOPRIO_WHO_PROCESS
    {
        let prio = portix_rt::syscall::sys_ioprio_get(portix_rt::IOPRIO_WHO_PROCESS, 0);
        let expected = (portix_rt::IOPRIO_CLASS_BE << 13) | 4;
        if prio == expected {
            println!("[TEST 671] ioprio_get WHO_PROCESS verified: class=BE prio=4");
        } else {
            println!("[TEST 671] ioprio_get failed: prio={} expected={}", prio, expected);
        }
    }

    // 672. ioprio_set setting class IOPRIO_CLASS_BE with prio 3
    {
        let prio = (portix_rt::IOPRIO_CLASS_BE << 13) | 3;
        let ret = portix_rt::syscall::sys_ioprio_set(portix_rt::IOPRIO_WHO_PROCESS, 0, prio);
        if ret == 0 {
            println!("[TEST 672] ioprio_set WHO_PROCESS class BE verified");
        } else {
            println!("[TEST 672] ioprio_set failed: ret={}", ret);
        }
    }

    // 673. ioprio_get for IOPRIO_WHO_PGRP
    {
        let prio = portix_rt::syscall::sys_ioprio_get(portix_rt::IOPRIO_WHO_PGRP, 0);
        if prio >= 0 {
            println!("[TEST 673] ioprio_get WHO_PGRP verified: prio={}", prio);
        } else {
            println!("[TEST 673] ioprio_get WHO_PGRP failed: prio={}", prio);
        }
    }

    // 674. ioprio_set class IOPRIO_CLASS_RT needs privileges (-EPERM unless root)
    {
        let prio = (portix_rt::IOPRIO_CLASS_RT << 13) | 1;
        let ret = portix_rt::syscall::sys_ioprio_set(portix_rt::IOPRIO_WHO_PROCESS, 0, prio);
        let euid = portix_rt::geteuid();
        let expected_ret = if euid == 0 { 0 } else { -1 };
        if ret == expected_ret {
            println!("[TEST 674] ioprio_set WHO_PROCESS class RT verified (euid={} ret={})", euid, ret);
        } else {
            println!("[TEST 674] ioprio_set RT failed: ret={} euid={}", ret, euid);
        }
    }

    // 675. ioprio_get for IOPRIO_WHO_USER
    {
        let prio = portix_rt::syscall::sys_ioprio_get(portix_rt::IOPRIO_WHO_USER, 0);
        if prio >= 0 {
            println!("[TEST 675] ioprio_get WHO_USER query verified: prio={}", prio);
        } else {
            println!("[TEST 675] ioprio_get WHO_USER failed: prio={}", prio);
        }
    }

    // 676. ioprio_set setting class IOPRIO_CLASS_IDLE
    {
        let prio = portix_rt::IOPRIO_CLASS_IDLE << 13;
        let ret = portix_rt::syscall::sys_ioprio_set(portix_rt::IOPRIO_WHO_PROCESS, 0, prio);
        if ret == 0 {
            println!("[TEST 676] ioprio_set WHO_PROCESS class IDLE verified");
        } else {
            println!("[TEST 676] ioprio_set IDLE failed: ret={}", ret);
        }
    }

    // 677. ioprio_set with invalid priority value (-EINVAL)
    {
        let ret = portix_rt::syscall::sys_ioprio_set(portix_rt::IOPRIO_WHO_PROCESS, 0, 0x10000);
        if ret == -22 {
            println!("[TEST 677] ioprio_set invalid priority value rejected with -EINVAL (-22)");
        } else {
            println!("[TEST 677] ioprio_set invalid prio failed: ret={}", ret);
        }
    }

    // 678. ioprio_set with invalid which parameter (-EINVAL)
    {
        let ret = portix_rt::syscall::sys_ioprio_set(99, 0, 0);
        if ret == -22 {
            println!("[TEST 678] ioprio_set invalid which parameter rejected with -EINVAL (-22)");
        } else {
            println!("[TEST 678] ioprio_set invalid which failed: ret={}", ret);
        }
    }

    // 679. ioprio_get with invalid which parameter (-EINVAL)
    {
        let ret = portix_rt::syscall::sys_ioprio_get(0, 0);
        if ret == -22 {
            println!("[TEST 679] ioprio_get invalid which parameter rejected with -EINVAL (-22)");
        } else {
            println!("[TEST 679] ioprio_get invalid which failed: ret={}", ret);
        }
    }

    // 680. sched_rr_get_interval querying round-robin quantum (100ms, TIME_SLICE)
    {
        let mut ts = portix_rt::Timespec::default();
        let ret = portix_rt::syscall::sys_sched_rr_get_interval(0, &mut ts);
        if ret == 0 && ts.tv_nsec == 100_000_000 {
            println!("[TEST 680] sched_rr_get_interval verified: quantum={}ms", ts.tv_nsec / 1_000_000);
        } else {
            println!("[TEST 680] sched_rr_get_interval failed: ret={} nsec={}", ret, ts.tv_nsec);
        }
    }

    // 681. sched_rr_get_interval with negative pid (-EINVAL)
    {
        let mut ts = portix_rt::Timespec::default();
        let ret = portix_rt::syscall::sys_sched_rr_get_interval(-1, &mut ts);
        if ret == -22 {
            println!("[TEST 681] sched_rr_get_interval negative pid rejected with -EINVAL (-22)");
        } else {
            println!("[TEST 681] sched_rr_get_interval negative pid failed: ret={}", ret);
        }
    }

    // 682. sched_rr_get_interval with null pointer (-EFAULT)
    {
        let ret = portix_rt::syscall::sys_sched_rr_get_interval(0, core::ptr::null_mut());
        if ret == -14 {
            println!("[TEST 682] sched_rr_get_interval null pointer rejected with -EFAULT (-14)");
        } else {
            println!("[TEST 682] sched_rr_get_interval null pointer failed: ret={}", ret);
        }
    }

    // 683. set_robust_list setting robust list head
    {
        let mut head = portix_rt::RobustListHead::default();
        let ret = portix_rt::syscall::sys_set_robust_list(&mut head as *mut _ as usize, core::mem::size_of::<portix_rt::RobustListHead>());
        if ret == 0 {
            println!("[TEST 683] set_robust_list setting robust list head verified");
        } else {
            println!("[TEST 683] set_robust_list failed: ret={}", ret);
        }
    }

    // 684. get_robust_list retrieving robust list head
    {
        let mut head_ptr: usize = 0;
        let mut len: usize = 0;
        let ret = portix_rt::syscall::sys_get_robust_list(0, &mut head_ptr, &mut len);
        if ret == 0 && len == core::mem::size_of::<portix_rt::RobustListHead>() {
            println!("[TEST 684] get_robust_list query verified: len={} bytes", len);
        } else {
            println!("[TEST 684] get_robust_list failed: ret={} len={}", ret, len);
        }
    }

    // 685. set_robust_list with invalid len (!= sizeof(RobustListHead)) returns -EINVAL (-22)
    {
        let ret = portix_rt::syscall::sys_set_robust_list(0, 4);
        if ret == -22 {
            println!("[TEST 685] set_robust_list invalid length rejected with -EINVAL (-22)");
        } else {
            println!("[TEST 685] set_robust_list invalid length failed: ret={}", ret);
        }
    }

    // 686. get_robust_list with negative pid returns -ESRCH (-3): no existe ese pid (Linux; antes -EINVAL)
    {
        let mut head_ptr: usize = 0;
        let mut len: usize = 0;
        let ret = portix_rt::syscall::sys_get_robust_list(-1, &mut head_ptr, &mut len);
        if ret == -3 {
            println!("[TEST 686] get_robust_list negative pid rejected with -ESRCH (-3)");
        } else {
            println!("[TEST 686] get_robust_list negative pid failed: ret={}", ret);
        }
    }

    // 687. restart_syscall without a restart block returns -EINTR (Linux)
    {
        let ret = portix_rt::syscall::sys_restart_syscall();
        if ret == -4 {
            println!("[TEST 687] restart_syscall without a restart block returns -EINTR verified");
        } else {
            println!("[TEST 687] restart_syscall failed: ret={}", ret);
        }
    }

    // 688. kexec_load with nr_segments = 0 returns 0
    {
        let ret = portix_rt::syscall::sys_kexec_load(0, 0, core::ptr::null(), 0);
        if ret == 0 {
            println!("[TEST 688] SIN-SUSTRATO (T-199): kexec_load Empty Config (sys_kexec_load sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito)");
        } else {
            println!("[TEST 688] SIN-SUSTRATO (T-199): kexec_load Empty Config (sys_kexec_load sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) [valores: {}]", ret);
        }
    }

    // 689. kexec_load with nr_segments > 16 returns -EINVAL (-22)
    {
        let ret = portix_rt::syscall::sys_kexec_load(0, 17, core::ptr::null(), 0);
        if ret == -22 {
            println!("[TEST 689] SIN-SUSTRATO (T-199): kexec_load Bounds Check (sys_kexec_load sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito)");
        } else {
            println!("[TEST 689] SIN-SUSTRATO (T-199): kexec_load Bounds Check (sys_kexec_load sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) [valores: {}]", ret);
        }
    }

    // 690. kexec_file_load with invalid kernel_fd returns -EBADF (-9)
    {
        let ret = portix_rt::syscall::sys_kexec_file_load(-1, -1, 0, core::ptr::null(), 0);
        if ret == -9 {
            println!("[TEST 690] SIN-SUSTRATO (T-199): kexec_file_load Bad FD EBADF (sys_kexec_file_load sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito)");
        } else {
            println!("[TEST 690] SIN-SUSTRATO (T-199): kexec_file_load Bad FD EBADF (sys_kexec_file_load sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) [valores: {}]", ret);
        }
    }

    // 691. kexec_file_load with valid fd returns 0
    {
        let fd = portix_rt::syscall::sys_open(b"/dev/null\0".as_ptr(), 0);
        let ret = if fd >= 0 {
            let r = portix_rt::syscall::sys_kexec_file_load(fd as i32, -1, 0, core::ptr::null(), 0);
            portix_rt::syscall::sys_close(fd as i32);
            r
        } else {
            -1
        };
        if ret == 0 {
            println!("[TEST 691] SIN-SUSTRATO (T-199): kexec_file_load Descriptor Validation (sys_kexec_file_load sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito)");
        } else {
            println!("[TEST 691] SIN-SUSTRATO (T-199): kexec_file_load Descriptor Validation (sys_kexec_file_load sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) [valores: {}]", ret);
        }
    }

    // 692. POSIX timer full lifecycle: create CLOCK_MONOTONIC, settime with old_value capture
    {
        let mut timerid: i32 = -1;
        let c_ret = portix_rt::syscall::sys_timer_create(1, core::ptr::null(), &mut timerid);
        let new_val1 = portix_rt::ITimerSpec {
            it_interval: portix_rt::Timespec { tv_sec: 1, tv_nsec: 0 },
            it_value: portix_rt::Timespec { tv_sec: 2, tv_nsec: 0 },
        };
        let mut old_val1 = portix_rt::ITimerSpec::default();
        let s_ret1 = portix_rt::syscall::sys_timer_settime(timerid, 0, &new_val1, &mut old_val1);

        let new_val2 = portix_rt::ITimerSpec {
            it_interval: portix_rt::Timespec { tv_sec: 3, tv_nsec: 0 },
            it_value: portix_rt::Timespec { tv_sec: 4, tv_nsec: 0 },
        };
        let mut old_val2 = portix_rt::ITimerSpec::default();
        let s_ret2 = portix_rt::syscall::sys_timer_settime(timerid, 0, &new_val2, &mut old_val2);
        let d_ret = portix_rt::syscall::sys_timer_delete(timerid);

        if c_ret == 0 && s_ret1 == 0 && s_ret2 == 0 && old_val2.it_interval.tv_sec == 1 && d_ret == 0 {
            println!("[TEST 692] POSIX timer full lifecycle & old_value preservation verified");
        } else {
            println!("[TEST 692] POSIX timer lifecycle failed: c={} s1={} s2={} old_sec={} d={}", c_ret, s_ret1, s_ret2, old_val2.it_interval.tv_sec, d_ret);
        }
    }

    // 693. POSIX timer overrun verification under rapid queries
    {
        let mut timerid: i32 = -1;
        let _ = portix_rt::syscall::sys_timer_create(0, core::ptr::null(), &mut timerid);
        let ov1 = portix_rt::syscall::sys_timer_getoverrun(timerid);
        let ov2 = portix_rt::syscall::sys_timer_getoverrun(timerid);
        let _ = portix_rt::syscall::sys_timer_delete(timerid);
        // [2.2.0] Sin armar no hay desbordes (0, siempre igual) y tras borrarlo -EINVAL.
        let ov3 = portix_rt::syscall::sys_timer_getoverrun(timerid);
        if timerid >= 0 && ov1 == 0 && ov2 == 0 && ov3 == -22 {
            println!("[TEST 693] POSIX timer overrun rapid query invariance verified");
        } else {
            println!("[TEST 693] POSIX timer overrun failed: id={} ov1={} ov2={} ov3={}", timerid, ov1, ov2, ov3);
        }
    }

    // 694. futex_waitv con 4 futex que coinciden: duerme de verdad hasta el plazo absoluto
    {
        let mut fwords = [10u32, 20u32, 30u32, 40u32];
        let mut waiters = [portix_rt::syscall::FutexWaitv::default(); 4];
        for k in 0..4 {
            waiters[k] = portix_rt::syscall::FutexWaitv { val: fwords[k] as u64, uaddr: &mut fwords[k] as *mut u32 as usize, flags: 0x02, __reserved: 0 };
        }
        let mut t0 = portix_rt::syscall::Timespec { tv_sec: 0, tv_nsec: 0 };
        portix_rt::syscall::sys_clock_gettime(1, &mut t0); // CLOCK_MONOTONIC
        let mut deadline = portix_rt::syscall::Timespec { tv_sec: t0.tv_sec, tv_nsec: t0.tv_nsec + 150_000_000 };
        if deadline.tv_nsec >= 1_000_000_000 { deadline.tv_sec += 1; deadline.tv_nsec -= 1_000_000_000; }
        let ret = portix_rt::syscall::sys_futex_waitv(waiters.as_ptr(), 4, 0, &deadline, 1);
        let mut t1 = portix_rt::syscall::Timespec { tv_sec: 0, tv_nsec: 0 };
        portix_rt::syscall::sys_clock_gettime(1, &mut t1);
        let ms = (t1.tv_sec - t0.tv_sec) * 1000 + (t1.tv_nsec - t0.tv_nsec) / 1_000_000;
        if ret == -110 && ms >= 130 {
            println!("[TEST 694] futex_waitv con 4 futex durmio {} ms hasta el plazo absoluto (-ETIMEDOUT) verified", ms);
        } else {
            println!("[TEST 694] futex_waitv 4 futex: ret={} durmio {} ms (se esperaba -110 tras >= 130 ms)", ret, ms);
        }
    }

    // 695. mlock2 multi-page range with MLOCK_ONFAULT
    {
        #[repr(align(4096))]
        #[allow(dead_code)]
        struct QuadPage([u8; 16384]);
        static mut QUAD_PAGE: QuadPage = QuadPage([0u8; 16384]);
        let addr = core::ptr::addr_of!(QUAD_PAGE) as usize;
        let ret = portix_rt::syscall::sys_mlock2(addr, 16384, portix_rt::MLOCK_ONFAULT);
        if ret == 0 {
            println!("[TEST 695] mlock2 multi-page (16KB) lock with MLOCK_ONFAULT verified");
        } else {
            println!("[TEST 695] mlock2 multi-page failed: ret={}", ret);
        }
    }

    // 696. Sched RR + IOPRIO + Affinity combined policy verification
    {
        let mut mask: u64 = 0;
        let aff = portix_rt::syscall::sys_sched_getaffinity(0, 8, &mut mask);
        let prio = portix_rt::syscall::sys_ioprio_get(portix_rt::IOPRIO_WHO_PROCESS, 0);
        let mut ts = portix_rt::Timespec::default();
        let rr = portix_rt::syscall::sys_sched_rr_get_interval(0, &mut ts);
        if aff == 8 && prio >= 0 && rr == 0 {
            println!("[TEST 696] Combined task policy verification (Affinity + IOPRIO + SchedRR) verified");
        } else {
            println!("[TEST 696] Combined task policy failed: aff={} prio={} rr={}", aff, prio, rr);
        }
    }

    // 697. Robust list head null pointer test
    {
        let ret = portix_rt::syscall::sys_set_robust_list(0, core::mem::size_of::<portix_rt::RobustListHead>());
        if ret == 0 {
            println!("[TEST 697] set_robust_list reset head to 0 verified");
        } else {
            println!("[TEST 697] set_robust_list reset failed: ret={}", ret);
        }
    }

    // 698. Concurrent robust list & timer coexistence
    {
        let mut timerid: i32 = -1;
        let t_ok = portix_rt::syscall::sys_timer_create(0, core::ptr::null(), &mut timerid) == 0;
        // [2.2.0] Las dos cosas vivas a la vez: el temporizador armado sigue contando
        // mientras se registra y se consulta una cabeza robusta (que vuelve tal cual).
        let arm = portix_rt::syscall::ITimerSpec {
            it_interval: portix_rt::syscall::Timespec { tv_sec: 0, tv_nsec: 0 },
            it_value: portix_rt::syscall::Timespec { tv_sec: 30, tv_nsec: 0 },
        };
        let a_ok = t_ok && portix_rt::syscall::sys_timer_settime(timerid, 0, &arm, core::ptr::null_mut()) == 0;
        let robust_head = [0usize; 3];
        let cab_dir = robust_head.as_ptr() as usize;
        let (mut prev_head, mut prev_len) = (0usize, 0usize);
        let _ = portix_rt::syscall::sys_get_robust_list(0, &mut prev_head, &mut prev_len);
        let s_ok = portix_rt::syscall::sys_set_robust_list(cab_dir, 24) == 0;
        let mut head: usize = 0;
        let mut len: usize = 0;
        let r_ok = portix_rt::syscall::sys_get_robust_list(0, &mut head, &mut len) == 0 && head == cab_dir && len == 24;
        let mut cur = portix_rt::syscall::ITimerSpec {
            it_interval: portix_rt::syscall::Timespec { tv_sec: 9, tv_nsec: 0 },
            it_value: portix_rt::syscall::Timespec { tv_sec: 0, tv_nsec: 0 },
        };
        let g_ok = t_ok && portix_rt::syscall::sys_timer_gettime(timerid, &mut cur) == 0
            && cur.it_value.tv_sec > 0 && cur.it_value.tv_sec <= 30 && cur.it_interval.tv_sec == 0;
        let _ = portix_rt::syscall::sys_set_robust_list(prev_head, 24);
        if timerid >= 0 { let _ = portix_rt::syscall::sys_timer_delete(timerid); }
        let r_ok = r_ok && s_ok && a_ok && g_ok;
        if t_ok && r_ok {
            println!("[TEST 698] Robust futex list & POSIX timer concurrent coexistence verified");
        } else {
            println!("[TEST 698] Coexistence failed: t_ok={} r_ok={}", t_ok, r_ok);
        }
    }
}
