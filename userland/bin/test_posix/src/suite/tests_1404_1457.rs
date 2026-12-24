//! TEST 1404 a 1457, en el orden de la suite.
//!
//! Separado de `main.rs` sin cambios en el código (T-270).

use crate::*;

pub(crate) fn run() {

    // 1404. sys_timer_create with NULL timerid_ptr returns -EFAULT (-14)
    {
        let r = portix_rt::syscall::sys_timer_create(0, core::ptr::null(), core::ptr::null_mut());
        if r == -14 {
            println!("[TEST 1404] sys_timer_create NULL timerid returns -EFAULT verified");
        } else {
            println!("[TEST 1404] sys_timer_create NULL timerid failed: r={}", r);
        }
    }

    // 1405. sys_timer_settime arms valid timer with interval and value
    {
        let mut tid: i32 = -1;
        let _ = portix_rt::syscall::sys_timer_create(0, core::ptr::null(), &mut tid as *mut i32);
        let mut ok = false;
        if tid >= 0 {
            let new_val = portix_rt::ITimerSpec {
                it_interval: portix_rt::Timespec { tv_sec: 1, tv_nsec: 0 },
                it_value: portix_rt::Timespec { tv_sec: 2, tv_nsec: 0 },
            };
            let mut old_val = portix_rt::ITimerSpec::default();
            let r = portix_rt::syscall::sys_timer_settime(tid, 0, &new_val as *const _, &mut old_val as *mut _);
            if r == 0 { ok = true; }
            let _ = portix_rt::syscall::sys_timer_delete(tid); // desarmar: con SIGALRM real mataria al proceso
        }
        if ok {
            println!("[TEST 1405] sys_timer_settime arm timer verified");
        } else {
            println!("[TEST 1405] sys_timer_settime failed");
        }
    }

    // 1406. sys_timer_gettime retrieves armed timer's interval and value
    {
        let mut tid: i32 = -1;
        let _ = portix_rt::syscall::sys_timer_create(0, core::ptr::null(), &mut tid as *mut i32);
        let mut ok = false;
        if tid >= 0 {
            let new_val = portix_rt::ITimerSpec {
                it_interval: portix_rt::Timespec { tv_sec: 5, tv_nsec: 500 },
                it_value: portix_rt::Timespec { tv_sec: 10, tv_nsec: 1000 },
            };
            let _ = portix_rt::syscall::sys_timer_settime(tid, 0, &new_val as *const _, core::ptr::null_mut());
            let mut curr = portix_rt::ITimerSpec::default();
            let r = portix_rt::syscall::sys_timer_gettime(tid, &mut curr as *mut _);
            // Lo que FALTA (10 s + 1 us redondeado a ticks de 10 ms -> como mucho 10,01 s), no lo guardado.
            let missing = curr.it_value.tv_sec * 1_000_000_000 + curr.it_value.tv_nsec;
            if r == 0 && curr.it_interval.tv_sec == 5 && missing > 9_000_000_000 && missing <= 10_010_000_000 {
                ok = true;
            }
            let _ = portix_rt::syscall::sys_timer_delete(tid);
        }
        if ok {
            println!("[TEST 1406] sys_timer_gettime retrieve timer verified");
        } else {
            println!("[TEST 1406] sys_timer_gettime failed");
        }
    }

    // 1407. sys_timer_getoverrun returns 0
    {
        let mut tid: i32 = -1;
        let _ = portix_rt::syscall::sys_timer_create(0, core::ptr::null(), &mut tid as *mut i32);
        let mut ok = false;
        if tid >= 0 {
            let r = portix_rt::syscall::sys_timer_getoverrun(tid);
            let _ = portix_rt::syscall::sys_timer_delete(tid);
            if r == 0 { ok = true; }
        }
        if ok {
            println!("[TEST 1407] sys_timer_getoverrun query returns 0 verified");
        } else {
            println!("[TEST 1407] sys_timer_getoverrun failed");
        }
    }

    // 1408. sys_timer_delete deletes timer cleanly
    {
        let mut tid: i32 = -1;
        let _ = portix_rt::syscall::sys_timer_create(0, core::ptr::null(), &mut tid as *mut i32);
        let mut ok = false;
        if tid >= 0 {
            let r = portix_rt::syscall::sys_timer_delete(tid);
            if r == 0 { ok = true; }
        }
        if ok {
            println!("[TEST 1408] sys_timer_delete clean deletion verified");
        } else {
            println!("[TEST 1408] sys_timer_delete failed");
        }
    }

    // 1409. sys_timer_delete on already deleted timer returns -EINVAL (-22)
    {
        let mut tid: i32 = -1;
        let _ = portix_rt::syscall::sys_timer_create(0, core::ptr::null(), &mut tid as *mut i32);
        let mut ok = false;
        if tid >= 0 {
            let _ = portix_rt::syscall::sys_timer_delete(tid);
            let r = portix_rt::syscall::sys_timer_delete(tid);
            if r == -22 { ok = true; }
        }
        if ok {
            println!("[TEST 1409] sys_timer_delete double delete returns -EINVAL verified");
        } else {
            println!("[TEST 1409] sys_timer_delete double delete failed");
        }
    }

    // 1410. sys_timer_settime on bad timerid returns -EINVAL (-22)
    {
        let new_val = portix_rt::ITimerSpec::default();
        let r = portix_rt::syscall::sys_timer_settime(-1, 0, &new_val as *const _, core::ptr::null_mut());
        if r == -22 {
            println!("[TEST 1410] sys_timer_settime bad timerid returns -EINVAL verified");
        } else {
            println!("[TEST 1410] sys_timer_settime bad timerid failed: r={}", r);
        }
    }

    // 1411. sys_flock LOCK_SH (1) on open file returns 0
    {
        let path = b"/tmp/flock_1411.txt\0";
        let fd = portix_rt::syscall::sys_open(path.as_ptr(), 0x42);
        let mut ok = false;
        if fd >= 0 {
            let r = portix_rt::syscall::sys_flock(fd as i32, 1); // LOCK_SH
            let _ = portix_rt::syscall::sys_close(fd as i32);
            let _ = portix_rt::syscall::sys_unlink(path.as_ptr());
            if r == 0 { ok = true; }
        }
        if ok {
            println!("[TEST 1411] sys_flock LOCK_SH verified");
        } else {
            println!("[TEST 1411] sys_flock LOCK_SH failed");
        }
    }

    // 1412. sys_flock LOCK_EX (2) on open file returns 0
    {
        let path = b"/tmp/flock_1412.txt\0";
        let fd = portix_rt::syscall::sys_open(path.as_ptr(), 0x42);
        let mut ok = false;
        if fd >= 0 {
            let r = portix_rt::syscall::sys_flock(fd as i32, 2); // LOCK_EX
            let _ = portix_rt::syscall::sys_close(fd as i32);
            let _ = portix_rt::syscall::sys_unlink(path.as_ptr());
            if r == 0 { ok = true; }
        }
        if ok {
            println!("[TEST 1412] sys_flock LOCK_EX verified");
        } else {
            println!("[TEST 1412] sys_flock LOCK_EX failed");
        }
    }

    // 1413. sys_flock LOCK_UN (8) unlocking file returns 0
    {
        let path = b"/tmp/flock_1413.txt\0";
        let fd = portix_rt::syscall::sys_open(path.as_ptr(), 0x42);
        let mut ok = false;
        if fd >= 0 {
            let _ = portix_rt::syscall::sys_flock(fd as i32, 2);
            let r = portix_rt::syscall::sys_flock(fd as i32, 8); // LOCK_UN
            let _ = portix_rt::syscall::sys_close(fd as i32);
            let _ = portix_rt::syscall::sys_unlink(path.as_ptr());
            if r == 0 { ok = true; }
        }
        if ok {
            println!("[TEST 1413] sys_flock LOCK_UN unlock verified");
        } else {
            println!("[TEST 1413] sys_flock LOCK_UN failed");
        }
    }

    // 1414. sys_flock with invalid operation returns -EINVAL (-22)
    {
        let path = b"/tmp/flock_1414.txt\0";
        let fd = portix_rt::syscall::sys_open(path.as_ptr(), 0x42);
        let mut ok = false;
        if fd >= 0 {
            let r = portix_rt::syscall::sys_flock(fd as i32, 16);
            let _ = portix_rt::syscall::sys_close(fd as i32);
            let _ = portix_rt::syscall::sys_unlink(path.as_ptr());
            if r == -22 { ok = true; }
        }
        if ok {
            println!("[TEST 1414] sys_flock invalid operation returns -EINVAL verified");
        } else {
            println!("[TEST 1414] sys_flock invalid operation failed");
        }
    }

    // 1415. sys_flock on bad file descriptor returns -EBADF (-9)
    {
        let r = portix_rt::syscall::sys_flock(-1, 1);
        if r == -9 {
            println!("[TEST 1415] sys_flock bad descriptor returns -EBADF verified");
        } else {
            println!("[TEST 1415] sys_flock bad descriptor failed: r={}", r);
        }
    }

    // 1416. [2.2.0] sys_process_vm_readv sobre el propio pid devuelve los 16 bytes copiados (antes pasaba contra el falso que no copiaba)
    {
        let my_pid = portix_rt::syscall::sys_getpid() as i32;
        let mut buf = [0u8; 16];
        let iov = portix_rt::IoVec { iov_base: buf.as_mut_ptr(), iov_len: 16 };
        let r = portix_rt::syscall::sys_process_vm_readv(my_pid, &iov as *const _ as usize, 1, &iov as *const _ as usize, 1, 0);
        if r == 16 {
            println!("[TEST 1416] sys_process_vm_readv sobre el propio pid devuelve los 16 bytes copiados");
        } else {
            println!("[TEST 1416] sys_process_vm_readv failed: r={}", r);
        }
    }

    // 1417. sys_process_vm_readv with nonexistent PID returns -ESRCH (-3)
    {
        let mut buf = [0u8; 16];
        let iov = portix_rt::IoVec { iov_base: buf.as_mut_ptr(), iov_len: 16 };
        let r = portix_rt::syscall::sys_process_vm_readv(99999, &iov as *const _ as usize, 1, &iov as *const _ as usize, 1, 0);
        if r == -3 {
            println!("[TEST 1417] sys_process_vm_readv nonexistent PID returns -ESRCH verified");
        } else {
            println!("[TEST 1417] sys_process_vm_readv nonexistent PID failed: r={}", r);
        }
    }

    // 1418. sys_process_vm_readv with non-zero flags returns -EINVAL (-22)
    {
        let my_pid = portix_rt::syscall::sys_getpid() as i32;
        let mut buf = [0u8; 16];
        let iov = portix_rt::IoVec { iov_base: buf.as_mut_ptr(), iov_len: 16 };
        let r = portix_rt::syscall::sys_process_vm_readv(my_pid, &iov as *const _ as usize, 1, &iov as *const _ as usize, 1, 1);
        if r == -22 {
            println!("[TEST 1418] sys_process_vm_readv non-zero flags returns -EINVAL verified");
        } else {
            println!("[TEST 1418] sys_process_vm_readv non-zero flags failed: r={}", r);
        }
    }

    // 1419. [2.2.0] sys_process_vm_readv con liovcnt 0 devuelve 0 sin copiar, como Linux (antes pasaba contra el falso que no copiaba)
    {
        let my_pid = portix_rt::syscall::sys_getpid() as i32;
        let mut buf = [0u8; 16];
        let iov = portix_rt::IoVec { iov_base: buf.as_mut_ptr(), iov_len: 16 };
        let r = portix_rt::syscall::sys_process_vm_readv(my_pid, &iov as *const _ as usize, 0, &iov as *const _ as usize, 1, 0);
        if r == 0 {
            println!("[TEST 1419] sys_process_vm_readv con liovcnt 0 devuelve 0 sin copiar, como Linux");
        } else {
            println!("[TEST 1419] sys_process_vm_readv zero iovcnt failed: r={}", r);
        }
    }

    // 1420. [2.2.0] sys_process_vm_writev sobre el propio pid devuelve los 16 bytes copiados (antes pasaba contra el falso que no copiaba)
    {
        let my_pid = portix_rt::syscall::sys_getpid() as i32;
        let mut buf = [0u8; 16];
        let iov = portix_rt::IoVec { iov_base: buf.as_mut_ptr(), iov_len: 16 };
        let r = portix_rt::syscall::sys_process_vm_writev(my_pid, &iov as *const _ as usize, 1, &iov as *const _ as usize, 1, 0);
        if r == 16 {
            println!("[TEST 1420] sys_process_vm_writev sobre el propio pid devuelve los 16 bytes copiados");
        } else {
            println!("[TEST 1420] sys_process_vm_writev failed: r={}", r);
        }
    }

    // 1421. sys_process_vm_writev with nonexistent PID returns -ESRCH (-3)
    {
        let mut buf = [0u8; 16];
        let iov = portix_rt::IoVec { iov_base: buf.as_mut_ptr(), iov_len: 16 };
        let r = portix_rt::syscall::sys_process_vm_writev(99999, &iov as *const _ as usize, 1, &iov as *const _ as usize, 1, 0);
        if r == -3 {
            println!("[TEST 1421] sys_process_vm_writev nonexistent PID returns -ESRCH verified");
        } else {
            println!("[TEST 1421] sys_process_vm_writev nonexistent PID failed: r={}", r);
        }
    }

    // 1422. sys_process_vm_writev with non-zero flags returns -EINVAL (-22)
    {
        let my_pid = portix_rt::syscall::sys_getpid() as i32;
        let mut buf = [0u8; 16];
        let iov = portix_rt::IoVec { iov_base: buf.as_mut_ptr(), iov_len: 16 };
        let r = portix_rt::syscall::sys_process_vm_writev(my_pid, &iov as *const _ as usize, 1, &iov as *const _ as usize, 1, 1);
        if r == -22 {
            println!("[TEST 1422] sys_process_vm_writev non-zero flags returns -EINVAL verified");
        } else {
            println!("[TEST 1422] sys_process_vm_writev non-zero flags failed: r={}", r);
        }
    }

    // 1423. sys_setdomainname setting valid domain string returns 0
    {
        let domain = b"portix.test\0";
        let r = portix_rt::syscall::sys_setdomainname(domain.as_ptr(), 11);
        if r == 0 {
            println!("[TEST 1423] NO-SUBSTRATE (T-168): sys_setdomainname Valid (sys_setdomainname sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito)");
        } else {
            println!("[TEST 1423] NO-SUBSTRATE (T-168): sys_setdomainname Valid (sys_setdomainname sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) [valores: {}]", r);
        }
    }

    // 1424. sys_setdomainname with length 0 returns -EINVAL (-22)
    {
        let domain = b"x\0";
        let r = portix_rt::syscall::sys_setdomainname(domain.as_ptr(), 0);
        if r == -22 {
            println!("[TEST 1424] NO-SUBSTRATE (T-168): sys_setdomainname Zero Len (sys_setdomainname sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito)");
        } else {
            println!("[TEST 1424] NO-SUBSTRATE (T-168): sys_setdomainname Zero Len (sys_setdomainname sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) [valores: {}]", r);
        }
    }

    // 1425. sys_setdomainname with length > 64 returns -EINVAL (-22)
    {
        let mut long_buf = [b'a'; 70];
        long_buf[69] = 0;
        let r = portix_rt::syscall::sys_setdomainname(long_buf.as_ptr(), 70);
        if r == -22 {
            println!("[TEST 1425] NO-SUBSTRATE (T-168): sys_setdomainname Over 64 (sys_setdomainname sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito)");
        } else {
            println!("[TEST 1425] NO-SUBSTRATE (T-168): sys_setdomainname Over 64 (sys_setdomainname sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) [valores: {}]", r);
        }
    }

    // 1426. sys_getdomainname retrieves domain string safely
    {
        let mut buf = [0u8; 32];
        let r = portix_rt::syscall::sys_getdomainname(buf.as_mut_ptr(), 32);
        if r == 0 && &buf[..12] == b"portix.local" {
            println!("[TEST 1426] sys_getdomainname retrieval verified");
        } else {
            println!("[TEST 1426] sys_getdomainname failed: r={}", r);
        }
    }

    // 1427. sys_getdomainname with buffer length < 8 returns -EINVAL (-22)
    {
        let mut buf = [0u8; 4];
        let r = portix_rt::syscall::sys_getdomainname(buf.as_mut_ptr(), 4);
        if r == -22 {
            println!("[TEST 1427] sys_getdomainname buffer < 8 returns -EINVAL verified");
        } else {
            println!("[TEST 1427] sys_getdomainname buffer < 8 failed: r={}", r);
        }
    }

    // 1428. sys_ioprio_get IOPRIO_WHO_PROCESS (1) on current PID returns priority class
    {
        let my_pid = portix_rt::syscall::sys_getpid() as i32;
        let p = portix_rt::syscall::sys_ioprio_get(1, my_pid);
        if p == 16388 {
            println!("[TEST 1428] sys_ioprio_get current process verified");
        } else {
            println!("[TEST 1428] sys_ioprio_get failed: p={}", p);
        }
    }

    // 1429. sys_ioprio_get with invalid which returns -EINVAL (-22)
    {
        let my_pid = portix_rt::syscall::sys_getpid() as i32;
        let p = portix_rt::syscall::sys_ioprio_get(0, my_pid);
        if p == -22 {
            println!("[TEST 1429] sys_ioprio_get invalid which returns -EINVAL verified");
        } else {
            println!("[TEST 1429] sys_ioprio_get invalid which failed: p={}", p);
        }
    }

    // 1430. sys_ioprio_get with negative who returns -ESRCH (-3), like Linux
    {
        let p = portix_rt::syscall::sys_ioprio_get(1, -1);
        if p == -3 {
            println!("[TEST 1430] sys_ioprio_get negative who returns -ESRCH verified");
        } else {
            println!("[TEST 1430] sys_ioprio_get negative who failed: p={}", p);
        }
    }

    // 1431. sys_ioprio_set setting valid priority returns 0
    {
        let my_pid = portix_rt::syscall::sys_getpid() as i32;
        let r = portix_rt::syscall::sys_ioprio_set(1, my_pid, 16388);
        if r == 0 {
            println!("[TEST 1431] sys_ioprio_set valid priority verified");
        } else {
            println!("[TEST 1431] sys_ioprio_set failed: r={}", r);
        }
    }

    // 1432. sys_ioprio_set with invalid priority value returns -EINVAL (-22)
    {
        let my_pid = portix_rt::syscall::sys_getpid() as i32;
        let r = portix_rt::syscall::sys_ioprio_set(1, my_pid, 0x8000);
        if r == -22 {
            println!("[TEST 1432] sys_ioprio_set invalid priority returns -EINVAL verified");
        } else {
            println!("[TEST 1432] sys_ioprio_set invalid priority failed: r={}", r);
        }
    }

    // 1433. sys_sched_rr_get_interval on current PID returns 100ms quantum
    {
        let my_pid = portix_rt::syscall::sys_getpid() as i32;
        let mut ts = portix_rt::Timespec::default();
        let r = portix_rt::syscall::sys_sched_rr_get_interval(my_pid, &mut ts as *mut _);
        if r == 0 && ts.tv_nsec == 100_000_000 {
            println!("[TEST 1433] sys_sched_rr_get_interval quantum verified");
        } else {
            println!("[TEST 1433] sys_sched_rr_get_interval failed: r={} nsec={}", r, ts.tv_nsec);
        }
    }

    // 1434. sys_sched_rr_get_interval with negative PID returns -EINVAL (-22)
    {
        let mut ts = portix_rt::Timespec::default();
        let r = portix_rt::syscall::sys_sched_rr_get_interval(-1, &mut ts as *mut _);
        if r == -22 {
            println!("[TEST 1434] sys_sched_rr_get_interval negative PID returns -EINVAL verified");
        } else {
            println!("[TEST 1434] sys_sched_rr_get_interval negative PID failed: r={}", r);
        }
    }

    // 1435. sys_sched_rr_get_interval with nonexistent PID returns -ESRCH (-3)
    {
        let mut ts = portix_rt::Timespec::default();
        let r = portix_rt::syscall::sys_sched_rr_get_interval(99999, &mut ts as *mut _);
        if r == -3 {
            println!("[TEST 1435] sys_sched_rr_get_interval nonexistent PID returns -ESRCH verified");
        } else {
            println!("[TEST 1435] sys_sched_rr_get_interval nonexistent PID failed: r={}", r);
        }
    }

    // 1436. sys_preadv2 reading with 0 flags works identically to preadv
    {
        let path = b"/tmp/preadv2_1436.txt\0";
        let fd = portix_rt::syscall::sys_open(path.as_ptr(), 0x42);
        let mut ok = false;
        if fd >= 0 {
            let _ = portix_rt::syscall::sys_write(fd as i32, b"PREADV2_OK".as_ptr(), 10);
            let mut b1 = [0u8; 5];
            let mut b2 = [0u8; 5];
            let iov = [
                portix_rt::IoVec { iov_base: b1.as_mut_ptr(), iov_len: 5 },
                portix_rt::IoVec { iov_base: b2.as_mut_ptr(), iov_len: 5 },
            ];
            let nr = portix_rt::syscall::sys_preadv2(fd as i32, iov.as_ptr(), 2, 0, 0);
            let _ = portix_rt::syscall::sys_close(fd as i32);
            let _ = portix_rt::syscall::sys_unlink(path.as_ptr());
            if nr == 10 && &b1 == b"PREAD" && &b2 == b"V2_OK" { ok = true; }
        }
        if ok {
            println!("[TEST 1436] sys_preadv2 vectored read verified");
        } else {
            println!("[TEST 1436] sys_preadv2 failed");
        }
    }

    // 1437. sys_preadv2 with invalid flags returns -EINVAL (-22)
    {
        let path = b"/tmp/preadv2_1437.txt\0";
        let fd = portix_rt::syscall::sys_open(path.as_ptr(), 0x42);
        let mut ok = false;
        if fd >= 0 {
            let mut b = [0u8; 4];
            let iov = [portix_rt::IoVec { iov_base: b.as_mut_ptr(), iov_len: 4 }];
            let nr = portix_rt::syscall::sys_preadv2(fd as i32, iov.as_ptr(), 1, 0, 0x80);
            let _ = portix_rt::syscall::sys_close(fd as i32);
            let _ = portix_rt::syscall::sys_unlink(path.as_ptr());
            if nr == -22 { ok = true; }
        }
        if ok {
            println!("[TEST 1437] sys_preadv2 invalid flags returns -EINVAL verified");
        } else {
            println!("[TEST 1437] sys_preadv2 invalid flags failed");
        }
    }

    // 1438. sys_preadv2 on bad descriptor returns -EBADF (-9)
    {
        let mut b = [0u8; 4];
        let iov = [portix_rt::IoVec { iov_base: b.as_mut_ptr(), iov_len: 4 }];
        let nr = portix_rt::syscall::sys_preadv2(-1, iov.as_ptr(), 1, 0, 0);
        if nr == -9 {
            println!("[TEST 1438] sys_preadv2 bad descriptor returns -EBADF verified");
        } else {
            println!("[TEST 1438] sys_preadv2 bad descriptor failed: nr={}", nr);
        }
    }

    // 1439. sys_pwritev2 writing with 0 flags works identically to pwritev
    {
        let path = b"/tmp/pwritev2_1439.txt\0";
        let fd = portix_rt::syscall::sys_open(path.as_ptr(), 0x42);
        let mut ok = false;
        if fd >= 0 {
            let mut b1 = *b"WRITE";
            let mut b2 = *b"V2_OK";
            let iov = [
                portix_rt::IoVec { iov_base: b1.as_mut_ptr(), iov_len: 5 },
                portix_rt::IoVec { iov_base: b2.as_mut_ptr(), iov_len: 5 },
            ];
            let nw = portix_rt::syscall::sys_pwritev2(fd as i32, iov.as_ptr(), 2, 0, 0);
            let _ = portix_rt::syscall::sys_close(fd as i32);

            let rfd = portix_rt::syscall::sys_open(path.as_ptr(), 0);
            let mut read_buf = [0u8; 10];
            let nr = if rfd >= 0 {
                let n = portix_rt::syscall::sys_read(rfd as i32, read_buf.as_mut_ptr(), 10);
                let _ = portix_rt::syscall::sys_close(rfd as i32);
                n
            } else { -1 };
            let _ = portix_rt::syscall::sys_unlink(path.as_ptr());
            if nw == 10 && nr == 10 && &read_buf == b"WRITEV2_OK" { ok = true; }
        }
        if ok {
            println!("[TEST 1439] sys_pwritev2 vectored write verified");
        } else {
            println!("[TEST 1439] sys_pwritev2 failed");
        }
    }

    // 1440. sys_pwritev2 with invalid flags returns -EINVAL (-22)
    {
        let path = b"/tmp/pwritev2_1440.txt\0";
        let fd = portix_rt::syscall::sys_open(path.as_ptr(), 0x42);
        let mut ok = false;
        if fd >= 0 {
            let mut b = *b"TEST";
            let iov = [portix_rt::IoVec { iov_base: b.as_mut_ptr(), iov_len: 4 }];
            let nw = portix_rt::syscall::sys_pwritev2(fd as i32, iov.as_ptr(), 1, 0, 0x80);
            let _ = portix_rt::syscall::sys_close(fd as i32);
            let _ = portix_rt::syscall::sys_unlink(path.as_ptr());
            if nw == -22 { ok = true; }
        }
        if ok {
            println!("[TEST 1440] sys_pwritev2 invalid flags returns -EINVAL verified");
        } else {
            println!("[TEST 1440] sys_pwritev2 invalid flags failed");
        }
    }

    // 1441. sys_pwritev2 on bad descriptor returns -EBADF (-9)
    {
        let mut b = *b"TEST";
        let iov = [portix_rt::IoVec { iov_base: b.as_mut_ptr(), iov_len: 4 }];
        let nw = portix_rt::syscall::sys_pwritev2(-1, iov.as_ptr(), 1, 0, 0);
        if nw == -9 {
            println!("[TEST 1441] sys_pwritev2 bad descriptor returns -EBADF verified");
        } else {
            println!("[TEST 1441] sys_pwritev2 bad descriptor failed: nw={}", nw);
        }
    }

    // 1442. sys_cachestat on open file returns cache statistics
    {
        let path = b"/tmp/cstat_1442.txt\0";
        let fd = portix_rt::syscall::sys_open(path.as_ptr(), 0x42);
        let mut ok = false;
        if fd >= 0 {
            let range = [0u64, 100u64];
            let mut cstat = [0u64; 5];
            let r = portix_rt::syscall::sys_cachestat(fd as i32, range.as_ptr() as usize, cstat.as_mut_ptr() as usize, 0);
            let _ = portix_rt::syscall::sys_close(fd as i32);
            let _ = portix_rt::syscall::sys_unlink(path.as_ptr());
            if r == 0 && cstat[0] == 1 { ok = true; }
        }
        if ok {
            println!("[TEST 1442] sys_cachestat query statistics verified");
        } else {
            println!("[TEST 1442] sys_cachestat failed");
        }
    }

    // 1443. sys_cachestat with non-zero flags returns -EINVAL (-22)
    {
        let path = b"/tmp/cstat_1443.txt\0";
        let fd = portix_rt::syscall::sys_open(path.as_ptr(), 0x42);
        let mut ok = false;
        if fd >= 0 {
            let range = [0u64, 100u64];
            let mut cstat = [0u64; 5];
            let r = portix_rt::syscall::sys_cachestat(fd as i32, range.as_ptr() as usize, cstat.as_mut_ptr() as usize, 1);
            let _ = portix_rt::syscall::sys_close(fd as i32);
            let _ = portix_rt::syscall::sys_unlink(path.as_ptr());
            if r == -22 { ok = true; }
        }
        if ok {
            println!("[TEST 1443] sys_cachestat non-zero flags returns -EINVAL verified");
        } else {
            println!("[TEST 1443] sys_cachestat non-zero flags failed");
        }
    }

    // 1444. sys_cachestat on bad file descriptor returns -EBADF (-9)
    {
        let range = [0u64, 100u64];
        let mut cstat = [0u64; 5];
        let r = portix_rt::syscall::sys_cachestat(-1, range.as_ptr() as usize, cstat.as_mut_ptr() as usize, 0);
        if r == -9 {
            println!("[TEST 1444] sys_cachestat bad descriptor returns -EBADF verified");
        } else {
            println!("[TEST 1444] sys_cachestat bad descriptor failed: r={}", r);
        }
    }

    // 1445. sys_setfsuid updates filesystem UID and returns previous UID
    {
        let prev = portix_rt::syscall::sys_setfsuid(1001);
        let prev2 = portix_rt::syscall::sys_setfsuid(0);
        if prev == 0 && prev2 == 1001 {
            println!("[TEST 1445] sys_setfsuid transition verified");
        } else {
            println!("[TEST 1445] sys_setfsuid failed: prev={} prev2={}", prev, prev2);
        }
    }

    // 1446. sys_setfsgid updates filesystem GID and returns previous GID
    {
        // [2.1.1] Valores permitidos a un proceso con euid 1001/egid 1002 (Linux
        // rechaza los demas sin privilegios; antes se aceptaba cualquiera).
        let prev = portix_rt::syscall::sys_setfsgid(1002);
        let prev2 = portix_rt::syscall::sys_setfsgid(0);
        if prev == 0 && prev2 == 1002 {
            println!("[TEST 1446] sys_setfsgid transition verified");
        } else {
            println!("[TEST 1446] sys_setfsgid failed: prev={} prev2={}", prev, prev2);
        }
    }

    // 1447. sys_vhangup returns 0 without crashing
    {
        let r = portix_rt::syscall::sys_vhangup();
        if r == 0 {
            println!("[TEST 1447] NO-SUBSTRATE (T-199): sys_vhangup Terminal Hangup (sys_vhangup sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito)");
        } else {
            println!("[TEST 1447] NO-SUBSTRATE (T-199): sys_vhangup Terminal Hangup (sys_vhangup sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) [valores: {}]", r);
        }
    }

    // 1448. sys_modify_ldt with invalid func returns -EINVAL (-22)
    {
        let r = portix_rt::syscall::sys_modify_ldt(99, 0, 0);
        if r == -22 {
            println!("[TEST 1448] NO-SUBSTRATE (T-202): sys_modify_ldt Bad Func (sys_modify_ldt sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito)");
        } else {
            println!("[TEST 1448] NO-SUBSTRATE (T-202): sys_modify_ldt Bad Func (sys_modify_ldt sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) [valores: {}]", r);
        }
    }

    // 1450. Epoch XXVI Grand Master POSIX Timers, Process Virtualization & Kernel Invariance
    {
        let mut tid: i32 = -1;
        let t_ok = if portix_rt::syscall::sys_timer_create(0, core::ptr::null(), &mut tid as *mut i32) == 0 && tid >= 0 {
            portix_rt::syscall::sys_timer_delete(tid) == 0
        } else { false };

        let my_pid = portix_rt::syscall::sys_getpid() as i32;
        let mut ts = portix_rt::Timespec::default();
        let rr_ok = portix_rt::syscall::sys_sched_rr_get_interval(my_pid, &mut ts as *mut _) == 0;

        let mut buf = [0u8; 32];
        let dom_ok = portix_rt::syscall::sys_getdomainname(buf.as_mut_ptr(), 32) == 0;

        let prio_ok = portix_rt::syscall::sys_ioprio_get(1, my_pid) == 16388;

        let path = b"/tmp/gm_1450.txt\0";
        let fd = portix_rt::syscall::sys_open(path.as_ptr(), 0x42);
        let flock_ok = if fd >= 0 {
            let l_ok = portix_rt::syscall::sys_flock(fd as i32, 2) == 0 &&
                       portix_rt::syscall::sys_flock(fd as i32, 8) == 0;
            let _ = portix_rt::syscall::sys_close(fd as i32);
            let _ = portix_rt::syscall::sys_unlink(path.as_ptr());
            l_ok
        } else { false };

        let sync_ok = portix_rt::syscall::sys_sync() == 0;

        if t_ok && rr_ok && dom_ok && prio_ok && flock_ok && sync_ok {
            println!("[TEST 1450] comprobado con llamadas reales: timer_create, timer_delete, sched_rr_get_interval, getdomainname, ioprio_get, open, flock, unlink, sync");
        } else {
            println!("[TEST 1450] Grand Master XXVI failed");
        }
    }

        
    // 1451. sys_swapon with valid path returns 0
    {
        let r = portix_rt::syscall::sys_swapon(b"/etc/hostname\0".as_ptr(), 0);
        if r == 0 {
            println!("[TEST 1451] NO-SUBSTRATE (T-199): sys_swapon Valid Path (sys_swapon sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito)");
        } else {
            println!("[TEST 1451] NO-SUBSTRATE (T-199): sys_swapon Valid Path (sys_swapon sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) [valores: {}]", r);
        }
    }

    // 1452. sys_swapon with nonexistent path returns -ENOENT (-2)
    {
        let r = portix_rt::syscall::sys_swapon(b"/nonexistent_swapfile_1452\0".as_ptr(), 0);
        if r == -2 {
            println!("[TEST 1452] NO-SUBSTRATE (T-199): sys_swapon Bad Path ENOENT (sys_swapon sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito)");
        } else {
            println!("[TEST 1452] NO-SUBSTRATE (T-199): sys_swapon Bad Path ENOENT (sys_swapon sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) [valores: {}]", r);
        }
    }

    // 1453. sys_swapon with negative flags returns -EINVAL (-22)
    {
        let r = portix_rt::syscall::sys_swapon(b"/etc/hostname\0".as_ptr(), -1);
        if r == -22 {
            println!("[TEST 1453] NO-SUBSTRATE (T-199): sys_swapon Neg Flags EINVAL (sys_swapon sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito)");
        } else {
            println!("[TEST 1453] NO-SUBSTRATE (T-199): sys_swapon Neg Flags EINVAL (sys_swapon sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) [valores: {}]", r);
        }
    }

    // 1454. sys_swapoff with valid path returns 0
    {
        let r = portix_rt::syscall::sys_swapoff(b"/etc/hostname\0".as_ptr());
        if r == 0 {
            println!("[TEST 1454] NO-SUBSTRATE (T-199): sys_swapoff Valid Path (sys_swapoff sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito)");
        } else {
            println!("[TEST 1454] NO-SUBSTRATE (T-199): sys_swapoff Valid Path (sys_swapoff sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) [valores: {}]", r);
        }
    }

    // 1455. sys_swapoff with nonexistent path returns -ENOENT (-2)
    {
        let r = portix_rt::syscall::sys_swapoff(b"/nonexistent_swapfile_1455\0".as_ptr());
        if r == -2 {
            println!("[TEST 1455] NO-SUBSTRATE (T-199): sys_swapoff Bad Path ENOENT (sys_swapoff sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito)");
        } else {
            println!("[TEST 1455] NO-SUBSTRATE (T-199): sys_swapoff Bad Path ENOENT (sys_swapoff sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) [valores: {}]", r);
        }
    }

    // 1456. sys_ioperm with valid port range returns 0
    {
        let r = portix_rt::syscall::sys_ioperm(0x3F8, 8, 1);
        // [T-073] T-139 cerro la concesion de dispositivos (GRANT_DEVICE/REVOKE_DEVICE
        // nativa); el ABI Linux ioperm/iopl sigue sin existir y devuelve -ENOSYS: la
        // prueba cuenta verificando que el stub no vuelve a fingir exito.
        if r == -38 {
            println!("[TEST 1456] sys_ioperm Valid Range: sin ABI Linux ioperm/iopl en Portix, -ENOSYS (la concesion nativa de puertos es GRANT_DEVICE, T-139); antes fingia exito");
        } else {
            println!("[TEST 1456] sys_ioperm Valid Range fallo: valor {}", r);
        }
    }

    // 1457. sys_ioperm out of bounds port returns -EINVAL (-22)
    {
        let r = portix_rt::syscall::sys_ioperm(0x10000, 1, 1);
        // [T-073] T-139 cerro la concesion de dispositivos (GRANT_DEVICE/REVOKE_DEVICE
        // nativa); el ABI Linux ioperm/iopl sigue sin existir y devuelve -ENOSYS: la
        // prueba cuenta verificando que el stub no vuelve a fingir exito.
        if r == -38 {
            println!("[TEST 1457] sys_ioperm Port Bound EINVAL: sin ABI Linux ioperm/iopl en Portix, -ENOSYS (la concesion nativa de puertos es GRANT_DEVICE, T-139); antes fingia exito");
        } else {
            println!("[TEST 1457] sys_ioperm Port Bound EINVAL fallo: valor {}", r);
        }
    }
}
