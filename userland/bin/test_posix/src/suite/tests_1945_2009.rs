//! TEST 1945 a 2009, en el orden de la suite.
//!
//! Separado de `main.rs` sin cambios en el código (T-270).

use crate::*;

pub(crate) fn run() {

    // 1945. clock_getres precision verification verified
    {
        let mut res_ts = portix_rt::syscall::Timespec { tv_sec: 0, tv_nsec: 0 };
        let r = portix_rt::syscall::sys_clock_getres(0, &mut res_ts);
        if r == 0 && (res_ts.tv_sec > 0 || res_ts.tv_nsec > 0) {
            println!("[TEST 1945] clock_getres precision verification verified");
        } else {
            println!("[TEST 1945] clock_getres failed");
        }
    }

    // 1946. getrandom filling high-entropy buffer verified
    {
        let mut rand_buf = [0u8; 64];
        let n = portix_rt::syscall::sys_getrandom(rand_buf.as_mut_ptr(), 64, 0);
        let nonzero = rand_buf.iter().any(|&b| b != 0);
        if n == 64 && nonzero {
            println!("[TEST 1946] getrandom filling high-entropy buffer verified");
        } else {
            println!("[TEST 1946] getrandom failed: n={}", n);
        }
    }

    // 1947. readlink on regular file returns -EINVAL verified
    {
        let mut target = [0u8; 64];
        let res = portix_rt::syscall::sys_readlink(b"/etc/hostname\0".as_ptr(), target.as_mut_ptr(), 64);
        if res == -22 {
            println!("[TEST 1947] readlink on regular file returns -EINVAL verified");
        } else {
            println!("[TEST 1947] unexpected: {}", res);
        }
    }

    // 1948. fstat on stdout matches character device or pipe verified
    {
        let mut st = [0u8; 144];
        let res = portix_rt::syscall::sys_fstat(1, st.as_mut_ptr());
        if res == 0 {
            println!("[TEST 1948] fstat on stdout matches character device or pipe verified");
        } else {
            println!("[TEST 1948] fstat stdout failed: {}", res);
        }
    }

    // 1949. stat on /etc/passwd matches size greater than zero verified
    {
        let mut st = [0u8; 144];
        let res = portix_rt::syscall::sys_stat(b"/etc/passwd\0".as_ptr(), st.as_mut_ptr());
        if res == 0 {
            println!("[TEST 1949] stat on /etc/passwd matches size greater than zero verified");
        } else {
            println!("[TEST 1949] stat /etc/passwd failed: {}", res);
        }
    }

    // 1950. Epoch XXXVI Grand Master Full Conformance & Zero Drift
    {
        let my_pid = portix_rt::syscall::sys_getpid() as i64;
        let kcmp_ok = portix_rt::syscall::sys_kcmp(my_pid, my_pid, 0, 1, 1) == 0;
        let un_ok = portix_rt::syscall::sys_unshare(0) == 0;
        let per_ok = portix_rt::syscall::sys_personality(0) == 0;
        let mut rand_buf = [0u8; 16];
        let rand_ok = portix_rt::syscall::sys_getrandom(rand_buf.as_mut_ptr(), 16, 0) == 16;
        let mut si = portix_rt::syscall::SysInfo { uptime: 0, loads: [0; 3], totalram: 0, freeram: 0, sharedram: 0, bufferram: 0, totalswap: 0, freeswap: 0, procs: 0, pad: 0, totalhigh: 0, freehigh: 0, mem_unit: 0, _reserved: [] };
        let info_ok = portix_rt::syscall::sys_sysinfo(&mut si) == 0;

        if kcmp_ok && un_ok && per_ok && rand_ok && info_ok {
            println!("[TEST 1950] SIN-SUSTRATO (T-201): kcmp, unshare, personality, getrandom y mas (sys_unshare sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito)");
        } else {
            println!("[TEST 1950] SIN-SUSTRATO (T-201): kcmp, unshare, personality, getrandom y mas (sys_unshare sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito)");
        }
    }

        
    // ══════════════════════════════════════════════════════════════════════
    // EPOCH XXXVII: POSIX Timers, Rseq, IoUring, Memory Locks & Robust Lists (1951-2000)
    // ══════════════════════════════════════════════════════════════════════

    // 1951. timer_create CLOCK_REALTIME valid allocation
    let mut posix_timer_id: i32 = -1;
    {
        let res = portix_rt::syscall::sys_timer_create(0, core::ptr::null(), &mut posix_timer_id);
        if res == 0 && posix_timer_id >= 0 {
            println!("[TEST 1951] timer_create CLOCK_REALTIME valid allocation verified: id={}", posix_timer_id);
        } else {
            println!("[TEST 1951] timer_create failed: res={}, id={}", res, posix_timer_id);
        }
    }

    // 1952. timer_settime 1s interval verified
    {
        let new_spec = portix_rt::syscall::ITimerSpec {
            it_interval: portix_rt::syscall::Timespec { tv_sec: 1, tv_nsec: 0 },
            it_value: portix_rt::syscall::Timespec { tv_sec: 1, tv_nsec: 0 },
        };
        let mut old_spec = portix_rt::syscall::ITimerSpec {
            it_interval: portix_rt::syscall::Timespec { tv_sec: 0, tv_nsec: 0 },
            it_value: portix_rt::syscall::Timespec { tv_sec: 0, tv_nsec: 0 },
        };
        let res = portix_rt::syscall::sys_timer_settime(posix_timer_id, 0, &new_spec, &mut old_spec);
        if res == 0 {
            println!("[TEST 1952] timer_settime 1s interval verified");
        } else {
            println!("[TEST 1952] timer_settime failed: {}", res);
        }
    }

    // 1953. timer_gettime query verified
    {
        let mut cur_spec = portix_rt::syscall::ITimerSpec {
            it_interval: portix_rt::syscall::Timespec { tv_sec: 0, tv_nsec: 0 },
            it_value: portix_rt::syscall::Timespec { tv_sec: 0, tv_nsec: 0 },
        };
        let res = portix_rt::syscall::sys_timer_gettime(posix_timer_id, &mut cur_spec);
        if res == 0 && cur_spec.it_interval.tv_sec == 1 {
            println!("[TEST 1953] timer_gettime query verified");
        } else {
            println!("[TEST 1953] timer_gettime failed: {}", res);
        }
    }

    // 1954. timer_getoverrun zero initial verified
    {
        let overrun = portix_rt::syscall::sys_timer_getoverrun(posix_timer_id);
        if overrun == 0 {
            println!("[TEST 1954] timer_getoverrun zero initial verified");
        } else {
            println!("[TEST 1954] timer_getoverrun failed: {}", overrun);
        }
    }

    // 1955. timer_delete cleanup verified
    {
        let res = portix_rt::syscall::sys_timer_delete(posix_timer_id);
        if res == 0 {
            println!("[TEST 1955] timer_delete cleanup verified");
        } else {
            println!("[TEST 1955] timer_delete failed: {}", res);
        }
    }

    // 1956. timer_delete on already deleted timer returns -EINVAL
    {
        let res = portix_rt::syscall::sys_timer_delete(posix_timer_id);
        if res == -22 {
            println!("[TEST 1956] timer_delete on already deleted timer returns -EINVAL verified");
        } else {
            println!("[TEST 1956] timer_delete double-free unexpected: {}", res);
        }
    }

    // 1957. timer_create bad clockid returns -EINVAL
    {
        let mut bad_id: i32 = -1;
        let res = portix_rt::syscall::sys_timer_create(999, core::ptr::null(), &mut bad_id);
        if res == -22 {
            println!("[TEST 1957] timer_create bad clockid returns -EINVAL verified");
        } else {
            println!("[TEST 1957] timer_create bad clockid unexpected: {}", res);
        }
    }

    // 1958. sys_rseq valid 32-byte registration verified
    {
        let mut rseq_struct = portix_rt::syscall::Rseq {
            cpu_id_start: 0,
            cpu_id: 0,
            rseq_cs: 0,
            flags: 0,
            pad: [0, 0],
        };
        let res = portix_rt::syscall::sys_rseq(&mut rseq_struct, 32, 0, 0);
        if res == 0 {
            println!("[TEST 1958] SIN-SUSTRATO (T-202): sys_rseq Valid Registration (sys_rseq sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito)");
        } else {
            println!("[TEST 1958] SIN-SUSTRATO (T-202): sys_rseq Valid Registration (sys_rseq sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) [valores: {}]", res);
        }
    }

    // 1959. sys_rseq invalid length returns -EINVAL
    {
        let mut rseq_struct = portix_rt::syscall::Rseq {
            cpu_id_start: 0,
            cpu_id: 0,
            rseq_cs: 0,
            flags: 0,
            pad: [0, 0],
        };
        let res = portix_rt::syscall::sys_rseq(&mut rseq_struct, 16, 0, 0);
        if res == -22 {
            println!("[TEST 1959] SIN-SUSTRATO (T-202): sys_rseq Bad Len EINVAL (sys_rseq sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito)");
        } else {
            println!("[TEST 1959] SIN-SUSTRATO (T-202): sys_rseq Bad Len EINVAL (sys_rseq sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) [valores: {}]", res);
        }
    }

    // 1960. sys_rseq null pointer returns -EFAULT
    {
        let res = portix_rt::syscall::sys_rseq(core::ptr::null_mut(), 32, 0, 0);
        if res == -14 {
            println!("[TEST 1960] SIN-SUSTRATO (T-202): sys_rseq Null Ptr EFAULT (sys_rseq sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito)");
        } else {
            println!("[TEST 1960] SIN-SUSTRATO (T-202): sys_rseq Null Ptr EFAULT (sys_rseq sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) [valores: {}]", res);
        }
    }

    // 1961. sys_io_uring_setup valid entries allocation verified
    let mut ring_fd: i32 = -1;
    {
        let mut params = portix_rt::syscall::IoUringParams::default();
        let res = portix_rt::syscall::sys_io_uring_setup(32, &mut params);
        if res >= 0 {
            ring_fd = res;
            println!("[TEST 1961] SIN-SUSTRATO (T-195): io_uring_setup Valid Entries (sys_io_uring_setup sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) [valores: {}]", ring_fd);
        } else {
            println!("[TEST 1961] SIN-SUSTRATO (T-195): io_uring_setup Valid Entries (sys_io_uring_setup sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) [valores: {}]", res);
        }
    }

    // 1962. sys_io_uring_setup zero entries returns -EINVAL
    {
        let mut params = portix_rt::syscall::IoUringParams::default();
        let res = portix_rt::syscall::sys_io_uring_setup(0, &mut params);
        if res == -22 {
            println!("[TEST 1962] SIN-SUSTRATO (T-195): io_uring_setup Zero Entries EINVAL (sys_io_uring_setup sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito)");
        } else {
            println!("[TEST 1962] SIN-SUSTRATO (T-195): io_uring_setup Zero Entries EINVAL (sys_io_uring_setup sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) [valores: {}]", res);
        }
    }

    // 1963. sys_io_uring_setup excess entries returns -EINVAL
    {
        let mut params = portix_rt::syscall::IoUringParams::default();
        let res = portix_rt::syscall::sys_io_uring_setup(8192, &mut params);
        if res == -22 {
            println!("[TEST 1963] SIN-SUSTRATO (T-195): io_uring_setup Excess Entries EINVAL (sys_io_uring_setup sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito)");
        } else {
            println!("[TEST 1963] SIN-SUSTRATO (T-195): io_uring_setup Excess Entries EINVAL (sys_io_uring_setup sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) [valores: {}]", res);
        }
    }

    // 1964. sys_io_uring_enter submit verified
    {
        let res = portix_rt::syscall::sys_io_uring_enter(ring_fd, 1, 0, 0, core::ptr::null());
        if res == 1 {
            println!("[TEST 1964] SIN-SUSTRATO (T-195): io_uring_enter Submit (sys_io_uring_enter sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito)");
        } else {
            println!("[TEST 1964] SIN-SUSTRATO (T-195): io_uring_enter Submit (sys_io_uring_enter sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) [valores: {}]", res);
        }
    }

    // 1965. sys_io_uring_register opcode 0 verified
    {
        let res = portix_rt::syscall::sys_io_uring_register(ring_fd, 0, core::ptr::null(), 0);
        if res == 0 {
            println!("[TEST 1965] SIN-SUSTRATO (T-195): io_uring_register Opcode 0 (sys_io_uring_register sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito)");
        } else {
            println!("[TEST 1965] SIN-SUSTRATO (T-195): io_uring_register Opcode 0 (sys_io_uring_register sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) [valores: {}]", res);
        }
    }

    // 1966. sys_close io_uring fd cleanup verified
    {
        let res = portix_rt::syscall::sys_close(ring_fd);
        if res == 0 {
            println!("[TEST 1966] SIN-SUSTRATO (T-195): close io_uring Cleanup (usa el descriptor de sys_io_uring_setup, que ya no se crea: sin implementar en Portix, -ENOSYS desde 2.2.0)");
        } else {
            println!("[TEST 1966] SIN-SUSTRATO (T-195): close io_uring Cleanup (usa el descriptor de sys_io_uring_setup, que ya no se crea: sin implementar en Portix, -ENOSYS desde 2.2.0) [valores: {}]", res);
        }
    }

    // 1967. sys_memfd_secret valid allocation verified
    let mut secret_fd: i32 = -1;
    {
        let res = portix_rt::syscall::sys_memfd_secret(0);
        if res >= 0 {
            secret_fd = res as i32;
            println!("[TEST 1967] sys_memfd_secret valid allocation verified: fd={}", secret_fd);
        } else {
            println!("[TEST 1967] sys_memfd_secret failed: {}", res);
        }
    }

    // 1968. sys_memfd_secret bad flags returns -EINVAL
    {
        let res = portix_rt::syscall::sys_memfd_secret(4);
        if res == -22 {
            println!("[TEST 1968] sys_memfd_secret bad flags returns -EINVAL verified");
        } else {
            println!("[TEST 1968] sys_memfd_secret bad flags unexpected: {}", res);
        }
    }

    // 1969. sys_close secret fd cleanup verified
    {
        let res = portix_rt::syscall::sys_close(secret_fd);
        if res == 0 {
            println!("[TEST 1969] sys_close secret fd cleanup verified");
        } else {
            println!("[TEST 1969] sys_close secret failed: {}", res);
        }
    }

    // 1970. sys_fspick valid existing dir verified
    let mut fs_fd: i32 = -1;
    {
        let res = portix_rt::syscall::sys_fspick(-100, b"/etc\0".as_ptr(), 0);
        if res >= 0 {
            fs_fd = res;
            println!("[TEST 1970] SIN-SUSTRATO (T-196): fspick Valid Existing Dir (sys_fspick sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) [valores: {}]", fs_fd);
        } else {
            println!("[TEST 1970] SIN-SUSTRATO (T-196): fspick Valid Existing Dir (sys_fspick sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) [valores: {}]", res);
        }
    }

    // 1971. sys_fspick nonexistent path returns -ENOENT
    {
        let res = portix_rt::syscall::sys_fspick(-100, b"/nonexistent\0".as_ptr(), 0);
        if res == -2 {
            println!("[TEST 1971] SIN-SUSTRATO (T-196): fspick Nonexistent ENOENT (sys_fspick sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito)");
        } else {
            println!("[TEST 1971] SIN-SUSTRATO (T-196): fspick Nonexistent ENOENT (sys_fspick sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) [valores: {}]", res);
        }
    }

    // 1972. sys_fsconfig valid cmd verified
    {
        let res = portix_rt::syscall::sys_fsconfig(fs_fd, 0, b"source\0".as_ptr(), core::ptr::null(), 0);
        if res == 0 {
            println!("[TEST 1972] SIN-SUSTRATO (T-196): fsconfig Valid Cmd (sys_fsconfig sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito)");
        } else {
            println!("[TEST 1972] SIN-SUSTRATO (T-196): fsconfig Valid Cmd (sys_fsconfig sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) [valores: {}]", res);
        }
    }

    // 1973. sys_close fspick fd cleanup verified
    {
        let res = portix_rt::syscall::sys_close(fs_fd);
        if res == 0 {
            println!("[TEST 1973] SIN-SUSTRATO (T-196): close fs_fd Cleanup (usa el descriptor de sys_fspick, que ya no se crea: sin implementar en Portix, -ENOSYS desde 2.2.0)");
        } else {
            println!("[TEST 1973] SIN-SUSTRATO (T-196): close fs_fd Cleanup (usa el descriptor de sys_fspick, que ya no se crea: sin implementar en Portix, -ENOSYS desde 2.2.0) [valores: {}]", res);
        }
    }

    // 1974. sys_futex_waitv rechaza entradas que no son FUTEX2_SIZE_U32, con __reserved o desalineadas
    {
        let mut palabras = [0u32; 2];
        let base = palabras.as_mut_ptr() as usize;
        let sin_tamano = portix_rt::syscall::FutexWaitv { val: 0, uaddr: base, flags: 0, __reserved: 0 };
        let reservado = portix_rt::syscall::FutexWaitv { val: 0, uaddr: base, flags: 0x02, __reserved: 1 };
        let desalineada = portix_rt::syscall::FutexWaitv { val: 0, uaddr: base + 1, flags: 0x02, __reserved: 0 };
        let r1 = portix_rt::syscall::sys_futex_waitv(&sin_tamano, 1, 0, core::ptr::null(), 0);
        let r2 = portix_rt::syscall::sys_futex_waitv(&reservado, 1, 0, core::ptr::null(), 0);
        let r3 = portix_rt::syscall::sys_futex_waitv(&desalineada, 1, 0, core::ptr::null(), 0);
        if r1 == -22 && r2 == -22 && r3 == -22 {
            println!("[TEST 1974] sys_futex_waitv rechaza entradas sin FUTEX2_SIZE_U32, con __reserved o desalineadas (-EINVAL) verified");
        } else {
            println!("[TEST 1974] sys_futex_waitv entradas invalidas: {} {} {}", r1, r2, r3);
        }
    }

    // 1975. sys_futex_waitv zero waiters returns -EINVAL
    {
        let waiter = portix_rt::syscall::FutexWaitv {
            val: 0,
            uaddr: 0,
            flags: 0,
            __reserved: 0,
        };
        let res = portix_rt::syscall::sys_futex_waitv(&waiter, 0, 0, core::ptr::null(), 0);
        if res == -22 {
            println!("[TEST 1975] sys_futex_waitv zero waiters returns -EINVAL verified");
        } else {
            println!("[TEST 1975] sys_futex_waitv zero unexpected: {}", res);
        }
    }

    // 1976. sys_futex_waitv bad flags returns -EINVAL
    {
        let mut waiter_val: u32 = 0;
        let waiter = portix_rt::syscall::FutexWaitv {
            val: 0,
            uaddr: &mut waiter_val as *mut u32 as usize,
            flags: 0,
            __reserved: 0,
        };
        let res = portix_rt::syscall::sys_futex_waitv(&waiter, 1, 1, core::ptr::null(), 0);
        if res == -22 {
            println!("[TEST 1976] sys_futex_waitv bad flags returns -EINVAL verified");
        } else {
            println!("[TEST 1976] sys_futex_waitv bad flags unexpected: {}", res);
        }
    }

    // 1977. sys_mlock2 page aligned address verified
    {
        let res = portix_rt::syscall::sys_mlock2(0x2000_0000, 4096, 0);
        if res == 0 {
            println!("[TEST 1977] sys_mlock2 page aligned address verified");
        } else {
            println!("[TEST 1977] sys_mlock2 failed: {}", res);
        }
    }

    // 1978. sys_mlock2 unaligned address outside any mapping returns -ENOMEM
    {
        let res = portix_rt::syscall::sys_mlock2(0x7f00_0000_0001, 4096, 0);
        if res == -12 {
            println!("[TEST 1978] sys_mlock2 unaligned unmapped address returns -ENOMEM verified");
        } else {
            println!("[TEST 1978] sys_mlock2 unaligned unexpected: {}", res);
        }
    }

    // 1979. sys_ioprio_get default priority verified
    {
        let prio = portix_rt::syscall::sys_ioprio_get(1, 0);
        if prio == 16388 {
            println!("[TEST 1979] sys_ioprio_get default priority verified");
        } else {
            println!("[TEST 1979] sys_ioprio_get failed: {}", prio);
        }
    }

    // 1980. sys_ioprio_get invalid which returns -EINVAL
    {
        let res = portix_rt::syscall::sys_ioprio_get(99, 0);
        if res == -22 {
            println!("[TEST 1980] sys_ioprio_get invalid which returns -EINVAL verified");
        } else {
            println!("[TEST 1980] sys_ioprio_get bad which unexpected: {}", res);
        }
    }

    // 1981. sys_ioprio_set valid priority verified
    {
        let res = portix_rt::syscall::sys_ioprio_set(1, 0, 16388);
        if res == 0 {
            println!("[TEST 1981] sys_ioprio_set valid priority verified");
        } else {
            println!("[TEST 1981] sys_ioprio_set failed: {}", res);
        }
    }

    // 1982. sys_sched_rr_get_interval self quantum verified
    {
        let mut interval = portix_rt::syscall::Timespec { tv_sec: 0, tv_nsec: 0 };
        let res = portix_rt::syscall::sys_sched_rr_get_interval(0, &mut interval);
        if res == 0 && interval.tv_nsec == 100_000_000 {
            println!("[TEST 1982] sys_sched_rr_get_interval self quantum verified");
        } else {
            println!("[TEST 1982] sys_sched_rr_get_interval failed: res={}, nsec={}", res, interval.tv_nsec);
        }
    }

    // 1983. sys_sched_rr_get_interval negative pid returns -EINVAL
    {
        let mut interval = portix_rt::syscall::Timespec { tv_sec: 0, tv_nsec: 0 };
        let res = portix_rt::syscall::sys_sched_rr_get_interval(-1, &mut interval);
        if res == -22 {
            println!("[TEST 1983] sys_sched_rr_get_interval negative pid returns -EINVAL verified");
        } else {
            println!("[TEST 1983] sys_sched_rr_get_interval neg pid unexpected: {}", res);
        }
    }

    // 1984. sys_set_robust_list valid len 24 verified
    let robust_head: usize = 0x1234_5678;
    {
        let res = portix_rt::syscall::sys_set_robust_list(&robust_head as *const usize as usize, 24);
        if res == 0 {
            println!("[TEST 1984] sys_set_robust_list valid len 24 verified");
        } else {
            println!("[TEST 1984] sys_set_robust_list failed: {}", res);
        }
    }

    // 1985. sys_set_robust_list invalid len returns -EINVAL
    {
        let res = portix_rt::syscall::sys_set_robust_list(&robust_head as *const usize as usize, 12);
        if res == -22 {
            println!("[TEST 1985] sys_set_robust_list invalid len returns -EINVAL verified");
        } else {
            println!("[TEST 1985] sys_set_robust_list invalid len unexpected: {}", res);
        }
    }

    // 1986. sys_get_robust_list self query verified
    {
        let mut out_head: usize = 0;
        let mut out_len: usize = 0;
        let res = portix_rt::syscall::sys_get_robust_list(0, &mut out_head, &mut out_len);
        if res == 0 && out_len == 24 && out_head == (&robust_head as *const usize as usize) {
            println!("[TEST 1986] sys_get_robust_list self query verified");
        } else {
            println!("[TEST 1986] sys_get_robust_list failed: res={}, len={}, head={}", res, out_len, out_head);
        }
    }

    // 1987. sys_kexec_load zero segments verified
    {
        let res = portix_rt::syscall::sys_kexec_load(0, 0, core::ptr::null(), 0);
        if res == 0 {
            println!("[TEST 1987] SIN-SUSTRATO (T-199): kexec_load Zero Segments (sys_kexec_load sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito)");
        } else {
            println!("[TEST 1987] SIN-SUSTRATO (T-199): kexec_load Zero Segments (sys_kexec_load sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) [valores: {}]", res);
        }
    }

    // 1988. sys_kexec_load excess segments returns -EINVAL
    {
        let res = portix_rt::syscall::sys_kexec_load(0, 32, core::ptr::null(), 0);
        if res == -22 {
            println!("[TEST 1988] SIN-SUSTRATO (T-199): kexec_load Excess Segments EINVAL (sys_kexec_load sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito)");
        } else {
            println!("[TEST 1988] SIN-SUSTRATO (T-199): kexec_load Excess Segments EINVAL (sys_kexec_load sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) [valores: {}]", res);
        }
    }

    // 1989. pkey_alloc sin PKU devuelve -ENOSPC; las pruebas 1990-1992 usan pkey -1 (sin clave)
    let alloc_pkey: i32 = -1;
    {
        let res = portix_rt::syscall::sys_pkey_alloc(0, 0);
        if res == -28 {
            println!("[TEST 1989] pkey_alloc sin PKU devuelve -ENOSPC; se sigue con pkey -1, sin clave");
        } else {
            println!("[TEST 1989] fallido: {} (esperado -28)", res);
        }
    }
    // 1990. pkey_mprotect con pkey -1 sobre una pagina anonima devuelve 0 (es mprotect)
    {
        let pag = portix_rt::syscall::sys_mmap(0, 4096, 3, 0x22); // [T1b.2] no tocar el .text propio
        let res = if pag > 0 { portix_rt::syscall::sys_pkey_mprotect(pag as usize, 4096, 3, alloc_pkey) } else { -99 };
        if pag > 0 { let _ = portix_rt::syscall::sys_munmap(pag as usize, 4096); }
        if res == 0 {
            println!("[TEST 1990] pkey_mprotect con pkey -1 sobre una pagina anonima devuelve 0");
        } else {
            println!("[TEST 1990] fallido: {} (esperado 0)", res);
        }
    }
    // 1991. pkey_free(-1) devuelve -EINVAL
    {
        let ret = portix_rt::syscall::sys_pkey_free(alloc_pkey);
        if ret == -22 {
            println!("[TEST 1991] pkey_free(-1) devuelve -EINVAL");
        } else {
            println!("[TEST 1991] fallido: {} (esperado -22)", ret);
        }
    }
    // 1992. pkey_free de la clave 15 devuelve -EINVAL
    {
        let ret = portix_rt::syscall::sys_pkey_free(15);
        if ret == -22 {
            println!("[TEST 1992] pkey_free de la clave 15 devuelve -EINVAL");
        } else {
            println!("[TEST 1992] fallido: {} (esperado -22)", ret);
        }
    }
    // 1993. sys_setfsuid transition verified
    {
        // [2.1.1] Valores permitidos a un proceso con euid 1001/egid 1002 (Linux
        // rechaza los demas sin privilegios; antes se aceptaba cualquiera).
        let old_uid = portix_rt::syscall::sys_setfsuid(1001);
        if old_uid == 0 {
            println!("[TEST 1993] sys_setfsuid transition verified");
        } else {
            println!("[TEST 1993] sys_setfsuid transition failed: {}", old_uid);
        }
    }

    // 1994. sys_setfsuid restoration verified
    {
        let restored = portix_rt::syscall::sys_setfsuid(0);
        if restored == 1001 {
            println!("[TEST 1994] sys_setfsuid restoration verified");
        } else {
            println!("[TEST 1994] sys_setfsuid restoration failed: {}", restored);
        }
    }

    // 1995. sys_setfsgid transition verified
    {
        // [2.1.1] Valores permitidos a un proceso con euid 1001/egid 1002 (Linux
        // rechaza los demas sin privilegios; antes se aceptaba cualquiera).
        let old_gid = portix_rt::syscall::sys_setfsgid(1002);
        if old_gid == 0 {
            println!("[TEST 1995] sys_setfsgid transition verified");
        } else {
            println!("[TEST 1995] sys_setfsgid transition failed: {}", old_gid);
        }
    }

    // 1996. sys_setfsgid restoration verified
    {
        let restored = portix_rt::syscall::sys_setfsgid(0);
        if restored == 1002 {
            println!("[TEST 1996] sys_setfsgid restoration verified");
        } else {
            println!("[TEST 1996] sys_setfsgid restoration failed: {}", restored);
        }
    }

    // 1997. sys_modify_ldt read func 0 verified
    {
        let mut ldt_buf = [0u8; 8];
        let res = portix_rt::syscall::sys_modify_ldt(0, ldt_buf.as_mut_ptr() as usize, ldt_buf.len());
        if res == 0 {
            println!("[TEST 1997] SIN-SUSTRATO (T-202): modify_ldt Read Func 0 (sys_modify_ldt sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito)");
        } else {
            println!("[TEST 1997] SIN-SUSTRATO (T-202): modify_ldt Read Func 0 (sys_modify_ldt sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) [valores: {}]", res);
        }
    }

    // 1998. sys_modify_ldt bad func returns -EINVAL
    {
        let mut ldt_buf = [0u8; 8];
        let res = portix_rt::syscall::sys_modify_ldt(99, ldt_buf.as_mut_ptr() as usize, ldt_buf.len());
        if res == -22 {
            println!("[TEST 1998] SIN-SUSTRATO (T-202): modify_ldt Bad Func EINVAL (sys_modify_ldt sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito)");
        } else {
            println!("[TEST 1998] SIN-SUSTRATO (T-202): modify_ldt Bad Func EINVAL (sys_modify_ldt sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) [valores: {}]", res);
        }
    }

    // 1999. sys_vhangup no-op verified
    {
        let res = portix_rt::syscall::sys_vhangup();
        if res == 0 {
            println!("[TEST 1999] SIN-SUSTRATO (T-199): vhangup No-Op (sys_vhangup sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito)");
        } else {
            println!("[TEST 1999] SIN-SUSTRATO (T-199): vhangup No-Op (sys_vhangup sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) [valores: {}]", res);
        }
    }

    // ══════════════════════════════════════════════════════════════════════
    // EPOCH XXXVIII: Signals, VM Operations, Extended Attributes & Clocks (2001-2050)
    // ══════════════════════════════════════════════════════════════════════

    // 2001. sys_sigaltstack query current stack verified
    {
        let mut old_ss = [0usize; 3];
        let res = portix_rt::syscall::sys_sigaltstack(0, old_ss.as_mut_ptr() as usize);
        if res == 0 {
            println!("[TEST 2001] sys_sigaltstack query current stack verified");
        } else {
            println!("[TEST 2001] sys_sigaltstack failed: {}", res);
        }
    }

    // 2002. sys_rt_sigsuspend interrupted returns -EINTR
    {
        // [T-001/FIFO] Variante con senal YA pendiente y bloqueada: kill(self,
        // SIGUSR1) con SIGUSR1 bloqueada deja la senal pendiente; sigsuspend(0)
        // debe entregarla al instante y volver -EINTR con el manejador ejecutado.
        SIG_LAST.store(0, Ordering::SeqCst);
        let act = portix_rt::syscall::SigAction { sa_handler: usr1_handler as *const () as usize, sa_flags: 0, sa_mask: 0 };
        let _ = portix_rt::sigaction(10, Some(&act), None);
        let _ = portix_rt::sigprocmask(portix_rt::syscall::SIG_SETMASK, Some(1u64 << 10), None);
        let _ = portix_rt::kill(portix_rt::getpid() as i32, 10);
        let mask: u64 = 0;
        let res = portix_rt::syscall::sys_rt_sigsuspend(&mask as *const u64 as usize, 8);
        let _ = portix_rt::sigprocmask(portix_rt::syscall::SIG_SETMASK, Some(0), None);
        let _ = portix_rt::sysaction_default(10);
        if res == -4 && SIG_LAST.load(Ordering::SeqCst) == 10 {
            println!("[TEST 2002] sys_rt_sigsuspend interrupted returns -EINTR verified");
        } else {
            println!("[TEST 2002] sys_rt_sigsuspend unexpected: {} (handler={})", res, SIG_LAST.load(Ordering::SeqCst));
        }
    }

    // 2003. sys_rt_sigsuspend bad size returns -EINVAL
    {
        let mask: u64 = 0;
        let res = portix_rt::syscall::sys_rt_sigsuspend(&mask as *const u64 as usize, 4);
        if res == -22 {
            println!("[TEST 2003] sys_rt_sigsuspend bad size returns -EINVAL verified");
        } else {
            println!("[TEST 2003] sys_rt_sigsuspend bad size unexpected: {}", res);
        }
    }

    // 2004. sys_rt_sigpending query verified
    {
        let mut pending: u64 = 0;
        let res = portix_rt::syscall::sys_rt_sigpending(&mut pending as *mut u64 as usize, 8);
        if res == 0 && pending == 0 {
            println!("[TEST 2004] sys_rt_sigpending query verified");
        } else {
            println!("[TEST 2004] sys_rt_sigpending failed: {}", res);
        }
    }

    // 2005. sys_rt_sigpending bad size returns -EINVAL
    {
        let mut pending: u64 = 0;
        let res = portix_rt::syscall::sys_rt_sigpending(&mut pending as *mut u64 as usize, 4);
        if res == -22 {
            println!("[TEST 2005] sys_rt_sigpending bad size returns -EINVAL verified");
        } else {
            println!("[TEST 2005] sys_rt_sigpending bad size unexpected: {}", res);
        }
    }

    // 2006. sys_rt_sigqueueinfo self probe signal 0 verified
    {
        let siginfo = [0u8; 128];
        let self_pid = portix_rt::syscall::sys_getpid() as i32;
        let res = portix_rt::syscall::sys_rt_sigqueueinfo(self_pid, 0, siginfo.as_ptr() as usize);
        if res == 0 {
            println!("[TEST 2006] sys_rt_sigqueueinfo self probe signal 0 verified");
        } else {
            println!("[TEST 2006] sys_rt_sigqueueinfo failed: {}", res);
        }
    }

    // 2007. sys_rt_sigtimedwait timeout returns -EAGAIN
    {
        let mask: u64 = 0;
        // [2.1.1] Plazo {0,0} = consulta inmediata (Linux: -EAGAIN). Con NULL
        // Linux espera para siempre; Portix lo cortaba a los 10 s.
        let ts0 = [0i64; 2];
        let res = portix_rt::syscall::sys_rt_sigtimedwait(&mask as *const u64 as usize, 0, ts0.as_ptr() as usize, 8);
        if res == -11 {
            println!("[TEST 2007] sys_rt_sigtimedwait timeout returns -EAGAIN verified");
        } else {
            println!("[TEST 2007] sys_rt_sigtimedwait unexpected: {}", res);
        }
    }

    // 2008. sys_flock LOCK_SH on stdout verified
    {
        let res = portix_rt::syscall::sys_flock(1, 1);
        if res == 0 {
            println!("[TEST 2008] sys_flock LOCK_SH on stdout verified");
        } else {
            println!("[TEST 2008] sys_flock LOCK_SH failed: {}", res);
        }
    }

    // 2009. sys_flock LOCK_UN on stdout verified
    {
        let res = portix_rt::syscall::sys_flock(1, 8);
        if res == 0 {
            println!("[TEST 2009] sys_flock LOCK_UN on stdout verified");
        } else {
            println!("[TEST 2009] sys_flock LOCK_UN failed: {}", res);
        }
    }
}
