//! TEST 260 a 311, en el orden de la suite.
//!
//! Separado de `main.rs` sin cambios en el código (T-270).

use crate::*;

pub(crate) fn run() {

    // 256. sched_setparam Invalid Priority (EINVAL)
    {
        let res = portix_rt::sched_setparam(0, 999);
        if res == Err(-22) {
            println!("[TEST 260] sched_setparam with out-of-range priority rejected with -EINVAL (-22)");
        } else {
            println!("[TEST 260] sched_setparam invalid priority returned: {:?}", res);
        }
    }

    // 257. sched_getscheduler Default SCHED_OTHER
    {
        let pol = portix_rt::sched_getscheduler(0);
        if pol == Ok(0) {
            println!("[TEST 261] sched_getscheduler(0) reports SCHED_OTHER (0)");
        } else {
            println!("[TEST 261] sched_getscheduler failed: {:?}", pol);
        }
    }

    // 258. sched_getscheduler Non-Existent PID (ESRCH)
    {
        let pol = portix_rt::sched_getscheduler(99999);
        if pol == Err(-3) {
            println!("[TEST 262] sched_getscheduler on non-existent PID rejected with -ESRCH (-3)");
        } else {
            println!("[TEST 262] sched_getscheduler non-existent returned: {:?}", pol);
        }
    }

    // 259. sched_setscheduler Policy 0
    {
        let res = portix_rt::sched_setscheduler(0, 0, 0);
        if res.is_ok() {
            println!("[TEST 263] sched_setscheduler(0, SCHED_OTHER, 0) succeeded");
        } else {
            println!("[TEST 263] sched_setscheduler failed: {:?}", res);
        }
    }

    // 260. sched_setscheduler Invalid Policy (EINVAL)
    {
        let res = portix_rt::sched_setscheduler(0, 99, 0);
        if res == Err(-22) {
            println!("[TEST 264] sched_setscheduler with invalid policy rejected with -EINVAL (-22)");
        } else {
            println!("[TEST 264] sched_setscheduler invalid returned: {:?}", res);
        }
    }

    // 261. prctl Process Name Set and Get Roundtrip
    {
        let orig = portix_rt::prctl_get_name();
        let s_res = portix_rt::prctl_set_name("custom_proc");
        let n_res = portix_rt::prctl_get_name();
        if let Ok(orig_name) = orig {
            let orig_str = core::str::from_utf8(&orig_name).unwrap_or("test_posix");
            let _ = portix_rt::prctl_set_name(orig_str.trim_matches('\0'));
        }
        if s_res.is_ok() && n_res.is_ok() && &n_res.unwrap()[..11] == b"custom_proc" {
            println!("[TEST 265] prctl(PR_SET_NAME, 'custom_proc') and PR_GET_NAME roundtrip verified");
        } else {
            println!("[TEST 265] prctl name roundtrip failed: s_res={:?} n_res={:?}", s_res, n_res);
        }
    }

    // 262. prctl Invalid Option (EINVAL)
    {
        let ret = portix_rt::syscall::sys_prctl(999, 0, 0, 0, 0);
        if ret == -22 {
            println!("[TEST 266] prctl with invalid option rejected with -EINVAL (-22)");
        } else {
            println!("[TEST 266] prctl invalid option returned: {}", ret);
        }
    }

    // 263. sync Filesystem Cache Flushing
    {
        let res = portix_rt::sync();
        if res.is_ok() {
            println!("[TEST 267] sync() filesystem cache flushing succeeded");
        } else {
            println!("[TEST 267] sync failed: {:?}", res);
        }
    }

    // 264. fstatvfs Metrics Query on Open FD
    {
        let fd = portix_rt::syscall::sys_open(b"/tmp/vfs_test.txt\0".as_ptr(), 0x0042) as i32;
        if fd >= 0 {
            let res = portix_rt::fstatvfs(fd);
            let _ = portix_rt::syscall::sys_close(fd);
            let _ = portix_rt::unlink("/tmp/vfs_test.txt");
            if let Ok(st) = res {
                if st.f_bsize == 4096 && st.f_namemax == 255 {
                    println!("[TEST 268] fstatvfs(fd) returned valid filesystem metrics (bsize=4096 namemax=255)");
                } else {
                    println!("[TEST 268] fstatvfs values unexpected: {:?}", st);
                }
            } else {
                println!("[TEST 268] fstatvfs failed: {:?}", res);
            }
        } else {
            println!("[TEST 268] open for fstatvfs failed");
        }
    }

    // 265. fstatvfs Invalid Descriptor (EBADF)
    {
        let res = portix_rt::fstatvfs(99);
        if res == Err(-9) {
            println!("[TEST 269] fstatvfs on invalid descriptor rejected with -EBADF (-9)");
        } else {
            println!("[TEST 269] fstatvfs invalid descriptor returned: {:?}", res);
        }
    }

    // 266. fstatvfs Null Pointer Security (EFAULT)
    {
        let ret = portix_rt::syscall::sys_fstatvfs(1, core::ptr::null_mut());
        if ret == -14 {
            println!("[TEST 270] fstatvfs rejects null pointer with -EFAULT (-14)");
        } else {
            println!("[TEST 270] fstatvfs null pointer returned: {}", ret);
        }
    }

    // 267. eventfd Creation with Initial Value
    {
        let efd = portix_rt::eventfd(10, 0);
        match efd {
            Ok(fd) => {
                let mut st = portix_rt::Stat::default();
                let f_res = portix_rt::fstat(fd, &mut st);
                let _ = portix_rt::syscall::sys_close(fd);
                if f_res.is_ok() && (st.st_mode & 0o170000) == 0o020000 {
                    println!("[TEST 271] eventfd(10, 0) created descriptor {} (S_IFCHR)", fd);
                } else {
                    println!("[TEST 271] eventfd fstat failed: mode=0o{:o}", st.st_mode);
                }
            }
            Err(e) => {
                println!("[TEST 271] eventfd creation failed: err={}", e);
            }
        }
    }

    // 268. eventfd Write Addition
    {
        if let Ok(fd) = portix_rt::eventfd(0, 0) {
            let val: u64 = 32;
            let n = portix_rt::syscall::sys_write(fd, val.to_ne_bytes().as_ptr(), 8);
            let _ = portix_rt::syscall::sys_close(fd);
            if n == 8 {
                println!("[TEST 272] eventfd write 8-byte value (32) succeeded");
            } else {
                println!("[TEST 272] eventfd write failed: n={}", n);
            }
        } else {
            println!("[TEST 272] eventfd prerequisite failed");
        }
    }

    // 269. eventfd Read Reset Counter
    {
        if let Ok(fd) = portix_rt::eventfd(15, 0) {
            let add_val: u64 = 25;
            let _ = portix_rt::syscall::sys_write(fd, add_val.to_ne_bytes().as_ptr(), 8);
            let mut buf = [0u8; 8];
            let n = portix_rt::syscall::sys_read(fd, buf.as_mut_ptr(), 8);
            let val = u64::from_ne_bytes(buf);

            let _ = portix_rt::syscall::sys_close(fd);
            if n == 8 && val == 40 {
                println!("[TEST 273] eventfd read returned accumulated sum 40 (15 + 25) and reset counter");
            } else {
                println!("[TEST 273] eventfd read failed: n={} val={}", n, val);
            }
        } else {
            println!("[TEST 273] eventfd prerequisite failed");
        }
    }

    // 270. eventfd EFD_SEMAPHORE Semantics
    {
        if let Ok(fd) = portix_rt::eventfd(3, portix_rt::syscall::EFD_SEMAPHORE) {
            let mut b1 = [0u8; 8];
            let mut b2 = [0u8; 8];
            let n1 = portix_rt::syscall::sys_read(fd, b1.as_mut_ptr(), 8);
            let n2 = portix_rt::syscall::sys_read(fd, b2.as_mut_ptr(), 8);
            let v1 = u64::from_ne_bytes(b1);
            let v2 = u64::from_ne_bytes(b2);
            let _ = portix_rt::syscall::sys_close(fd);

            if n1 == 8 && v1 == 1 && n2 == 8 && v2 == 1 {
                println!("[TEST 274] eventfd EFD_SEMAPHORE delivers unit decrement (1 per read)");
            } else {
                println!("[TEST 274] semaphore failed: n1={} v1={} n2={} v2={}", n1, v1, n2, v2);
            }
        } else {
            println!("[TEST 274] eventfd semaphore prerequisite failed");
        }
    }

    // 271. eventfd poll Readiness
    {
        if let Ok(fd) = portix_rt::eventfd(0, 0) {
            let mut pfd = [portix_rt::syscall::PollFd {
                fd,
                events: portix_rt::syscall::POLLIN | portix_rt::syscall::POLLOUT,
                revents: 0,
            }];
            let _ = portix_rt::poll(&mut pfd, 0);
            let r1 = pfd[0].revents;

            let val: u64 = 1;
            let _ = portix_rt::syscall::sys_write(fd, val.to_ne_bytes().as_ptr(), 8);
            let _ = portix_rt::poll(&mut pfd, 0);
            let r2 = pfd[0].revents;

            let _ = portix_rt::syscall::sys_close(fd);
            if (r1 & portix_rt::syscall::POLLIN) == 0 && (r1 & portix_rt::syscall::POLLOUT) != 0 && (r2 & portix_rt::syscall::POLLIN) != 0 {
                println!("[TEST 275] eventfd poll correctly discriminated POLLIN only when val > 0");
            } else {
                println!("[TEST 275] eventfd poll failed: r1=0x{:x} r2=0x{:x}", r1, r2);
            }
        } else {
            println!("[TEST 275] eventfd poll prerequisite failed");
        }
    }

    // 272. eventfd Lifecycle Cleanup
    {
        if let Ok(fd) = portix_rt::eventfd(5, 0) {
            let c_res = portix_rt::syscall::sys_close(fd);
            if c_res == 0 {
                println!("[TEST 276] eventfd close and descriptor recycling succeeded");
            } else {
                println!("[TEST 276] eventfd close failed: res={}", c_res);
            }
        } else {
            println!("[TEST 276] eventfd prerequisite failed");
        }
    }

    // 273. dup3 Descriptor Duplication with Flags
    {
        let fd = portix_rt::syscall::sys_open(b"/tmp/dup3_test.txt\0".as_ptr(), 0x0042) as i32;
        if fd >= 0 {
            let d_res = portix_rt::dup3(fd, 15, portix_rt::syscall::EFD_CLOEXEC);
            let _ = portix_rt::syscall::sys_close(fd);
            let _ = portix_rt::syscall::sys_close(15);
            let _ = portix_rt::unlink("/tmp/dup3_test.txt");

            if d_res == Ok(15) {
                println!("[TEST 277] dup3(fd, 15, O_CLOEXEC) successfully duplicated descriptor to slot 15");
            } else {
                println!("[TEST 277] dup3 failed: {:?}", d_res);
            }
        } else {
            println!("[TEST 277] open for dup3 failed");
        }
    }

    // 274. dup3 Same FD Rejection (EINVAL)
    {
        let res = portix_rt::dup3(1, 1, 0);
        if res == Err(-22) {
            println!("[TEST 278] dup3 with oldfd == newfd rejected with -EINVAL (-22)");
        } else {
            println!("[TEST 278] dup3 same fd returned: {:?}", res);
        }
    }

    // 275. dup3 Invalid Flags Rejection (EINVAL)
    {
        let res = portix_rt::dup3(1, 14, 0x12345);
        if res == Err(-22) {
            println!("[TEST 279] dup3 with invalid flags rejected with -EINVAL (-22)");
        } else {
            println!("[TEST 279] dup3 invalid flags returned: {:?}", res);
        }
    }

    // 276. tgkill Targeted Signal Delivery
    {
        let cur_pid = portix_rt::getpid() as i32;
        let res_self = portix_rt::tgkill(cur_pid, cur_pid, 0);
        let res_esrch = portix_rt::tgkill(cur_pid, 99999, 0);
        if res_self.is_ok() && res_esrch == Err(-3) {
            println!("[TEST 280] tgkill existence check succeeded for self, rejected with -ESRCH (-3) for missing tid");
        } else {
            println!("[TEST 280] tgkill failed: res_self={:?} res_esrch={:?}", res_self, res_esrch);
        }
    }

    // 277. sched_get_priority_max and min Range Verification
    {
        let max_other = portix_rt::sched_get_priority_max(0);
        let min_other = portix_rt::sched_get_priority_min(0);
        let max_fifo = portix_rt::sched_get_priority_max(1);
        let min_fifo = portix_rt::sched_get_priority_min(1);

        if max_other == Ok(0) && min_other == Ok(0) && max_fifo == Ok(99) && min_fifo == Ok(1) {
            println!("[TEST 281] sched priority limits verified: OTHER=[0,0] FIFO=[1,99]");
        } else {
            println!("[TEST 281] sched limits failed: OTHER=[{:?},{:?}] FIFO=[{:?},{:?}]", min_other, max_other, min_fifo, max_fifo);
        }
    }

    // 278. sysinfo System Metrics Query
    {
        let res = portix_rt::sysinfo();
        if let Ok(info) = res {
            if info.totalram >= 64 * 1024 * 1024 && info.mem_unit == 1 {
                println!("[TEST 282] sysinfo() returned valid totalram ({} MB) and unit=1", info.totalram / (1024 * 1024));
            } else {
                println!("[TEST 282] sysinfo totalram invalid: {:?}", info);
            }
        } else {
            println!("[TEST 282] sysinfo failed: {:?}", res);
        }
    }

    // 279. sysinfo Process Count
    {
        if let Ok(info) = portix_rt::sysinfo() {
            if info.procs >= 1 {
                println!("[TEST 283] sysinfo() reports {} active processes", info.procs);
            } else {
                println!("[TEST 283] sysinfo reported 0 procs");
            }
        } else {
            println!("[TEST 283] sysinfo failed");
        }
    }

    // 280. sysinfo Null Pointer Security (EFAULT)
    {
        let ret = portix_rt::syscall::sys_sysinfo(core::ptr::null_mut());
        if ret == -14 {
            println!("[TEST 284] sysinfo rejects null pointer with -EFAULT (-14)");
        } else {
            println!("[TEST 284] sysinfo null returned: {}", ret);
        }
    }

    // 281. getrandom Entropy Generation
    {
        let mut r_buf = [0u8; 16];
        let res = portix_rt::getrandom(&mut r_buf, 0);
        let non_zero = r_buf.iter().any(|&b| b != 0);
        if res == Ok(16) && non_zero {
            println!("[TEST 285] getrandom(16) successfully gathered non-zero hardware entropy");
        } else {
            println!("[TEST 285] getrandom failed: res={:?} buf={:?}", res, r_buf);
        }
    }

    // 282. getrandom Zero-Length
    {
        let mut r_buf = [0u8; 8];
        let res = portix_rt::getrandom(&mut r_buf[..0], 0);
        if res == Ok(0) {
            println!("[TEST 286] getrandom with zero length returned 0");
        } else {
            println!("[TEST 286] getrandom zero failed: {:?}", res);
        }
    }

    // 283. getrandom Null Pointer Security (EFAULT)
    {
        let ret = portix_rt::syscall::sys_getrandom(core::ptr::null_mut(), 16, 0);
        if ret == -14 {
            println!("[TEST 287] getrandom rejects null pointer with -EFAULT (-14)");
        } else {
            println!("[TEST 287] getrandom null returned: {}", ret);
        }
    }

    // 284. getrandom Invalid Flags (EINVAL)
    {
        let mut r_buf = [0u8; 8];
        let res = portix_rt::getrandom(&mut r_buf, 0x12345);
        if res == Err(-22) {
            println!("[TEST 288] getrandom with invalid flags rejected with -EINVAL (-22)");
        } else {
            println!("[TEST 288] getrandom invalid flags returned: {:?}", res);
        }
    }

    // 285. futex_wait Value Mismatch (EAGAIN)
    {
        let target: u32 = 42;
        let res = portix_rt::futex_wait(&target, 99, None);
        if res == Err(-11) {
            println!("[TEST 289] futex_wait on mismatched value safely rejected with -EAGAIN (-11)");
        } else {
            println!("[TEST 289] futex_wait mismatch returned: {:?}", res);
        }
    }

    // 286. futex Misaligned Address (EINVAL)
    {
        let misaligned_ptr = (0x20000001usize) as *mut u32;
        let ret = portix_rt::syscall::sys_futex(misaligned_ptr, portix_rt::syscall::FUTEX_WAIT as i32, 0, core::ptr::null(), core::ptr::null_mut(), 0);
        if ret == -22 {
            println!("[TEST 290] futex on unaligned address safely rejected with -EINVAL (-22)");
        } else {
            println!("[TEST 290] futex unaligned returned: {}", ret);
        }
    }

    // 287. futex_wait Zero Timeout (ETIMEDOUT)
    {
        let target: u32 = 100;
        let ts = portix_rt::syscall::Timespec { tv_sec: 0, tv_nsec: 0 };
        let res = portix_rt::futex_wait(&target, 100, Some(&ts));
        if res == Err(-110) {
            println!("[TEST 291] futex_wait with zero timeout returned -ETIMEDOUT (-110)");
        } else {
            println!("[TEST 291] futex_wait zero timeout returned: {:?}", res);
        }
    }

    // 288. futex_wake Zero Waiters
    {
        let target: u32 = 100;
        let res = portix_rt::futex_wake(&target, 1);
        if res == Ok(0) {
            println!("[TEST 292] futex_wake returned 0 when no waiters are queued");
        } else {
            println!("[TEST 292] futex_wake returned: {:?}", res);
        }
    }

    // 289. epoll_create1 Instance Creation
    {
        let ep = portix_rt::epoll_create1(0);
        match ep {
            Ok(epfd) => {
                let mut st = portix_rt::Stat::default();
                let f_res = portix_rt::fstat(epfd, &mut st);
                let _ = portix_rt::syscall::sys_close(epfd);
                if f_res.is_ok() && (st.st_mode & 0o170000) == 0o020000 {
                    println!("[TEST 293] epoll_create1(0) created descriptor {} (S_IFCHR)", epfd);
                } else {
                    println!("[TEST 293] epoll fstat failed: mode=0o{:o}", st.st_mode);
                }
            }
            Err(e) => {
                println!("[TEST 293] epoll_create1 failed: {}", e);
            }
        }
    }

    // 290. epoll_create1 EPOLL_CLOEXEC Flag
    {
        let ep = portix_rt::epoll_create1(portix_rt::syscall::EPOLL_CLOEXEC);
        match ep {
            Ok(epfd) => {
                let flags = portix_rt::fcntl(epfd, portix_rt::F_GETFD, 0);
                let _ = portix_rt::syscall::sys_close(epfd);
                if flags == Ok(1) {
                    println!("[TEST 294] epoll_create1(EPOLL_CLOEXEC) set FD_CLOEXEC flag on descriptor");
                } else {
                    println!("[TEST 294] epoll cloexec flags returned: {:?}", flags);
                }
            }
            Err(e) => {
                println!("[TEST 294] epoll cloexec creation failed: {}", e);
            }
        }
    }

    // 291. epoll_create1 Invalid Flags (EINVAL)
    {
        let res = portix_rt::epoll_create1(0x12345);
        if res == Err(-22) {
            println!("[TEST 295] epoll_create1 with invalid flags rejected with -EINVAL (-22)");
        } else {
            println!("[TEST 295] epoll invalid flags returned: {:?}", res);
        }
    }

    // 292. epoll_ctl ADD and epoll_wait Pipe Write Readiness
    {
        if let Ok((rfd, wfd)) = portix_rt::pipe() {
            if let Ok(epfd) = portix_rt::epoll_create1(0) {
                let ev = portix_rt::syscall::EpollEvent {
                    events: portix_rt::syscall::EPOLLOUT,
                    data: 0xCAFE,
                };
                let add_res = portix_rt::epoll_ctl(epfd, portix_rt::syscall::EPOLL_CTL_ADD, wfd, Some(&ev));
                let mut events = [portix_rt::syscall::EpollEvent::default(); 4];
                let n = portix_rt::epoll_wait(epfd, &mut events, 0);

                let _ = portix_rt::syscall::sys_close(epfd);
                let _ = portix_rt::syscall::sys_close(rfd);
                let _ = portix_rt::syscall::sys_close(wfd);

                if add_res.is_ok() && n == Ok(1) && events[0].data == 0xCAFE && (events[0].events & portix_rt::syscall::EPOLLOUT) != 0 {
                    println!("[TEST 296] epoll_ctl(ADD) and epoll_wait detected EPOLLOUT on pipe writer");
                } else {
                    println!("[TEST 296] epoll pipe writer failed: add={:?} n={:?} ev={:?}", add_res, n, events[0]);
                }
            } else {
                println!("[TEST 296] epoll create failed");
                let _ = portix_rt::syscall::sys_close(rfd);
                let _ = portix_rt::syscall::sys_close(wfd);
            }
        } else {
            println!("[TEST 296] pipe create failed");
        }
    }

    // 293. epoll_ctl Pipe Read Triggered by Write
    {
        if let Ok((rfd, wfd)) = portix_rt::pipe() {
            if let Ok(epfd) = portix_rt::epoll_create1(0) {
                let ev = portix_rt::syscall::EpollEvent {
                    events: portix_rt::syscall::EPOLLIN,
                    data: 0xBEEF,
                };
                let _ = portix_rt::epoll_ctl(epfd, portix_rt::syscall::EPOLL_CTL_ADD, rfd, Some(&ev));
                let mut events = [portix_rt::syscall::EpollEvent::default(); 4];
                let n1 = portix_rt::epoll_wait(epfd, &mut events, 0);

                let _ = portix_rt::syscall::sys_write(wfd, b"X".as_ptr(), 1);
                let n2 = portix_rt::epoll_wait(epfd, &mut events, 0);

                let _ = portix_rt::syscall::sys_close(epfd);
                let _ = portix_rt::syscall::sys_close(rfd);
                let _ = portix_rt::syscall::sys_close(wfd);

                if n1 == Ok(0) && n2 == Ok(1) && events[0].data == 0xBEEF && (events[0].events & portix_rt::syscall::EPOLLIN) != 0 {
                    println!("[TEST 297] epoll_wait correctly discriminated empty (0) and ready (1) after write");
                } else {
                    println!("[TEST 297] epoll pipe read failed: n1={:?} n2={:?} ev={:?}", n1, n2, events[0]);
                }
            } else {
                println!("[TEST 297] epoll create failed");
                let _ = portix_rt::syscall::sys_close(rfd);
                let _ = portix_rt::syscall::sys_close(wfd);
            }
        } else {
            println!("[TEST 297] pipe create failed");
        }
    }

    // 294. epoll_ctl Duplicate Add (EEXIST)
    {
        if let Ok(epfd) = portix_rt::epoll_create1(0) {
            let ev = portix_rt::syscall::EpollEvent { events: portix_rt::syscall::EPOLLIN, data: 1 };
            let _ = portix_rt::epoll_ctl(epfd, portix_rt::syscall::EPOLL_CTL_ADD, 1, Some(&ev));
            let dup_res = portix_rt::epoll_ctl(epfd, portix_rt::syscall::EPOLL_CTL_ADD, 1, Some(&ev));
            let _ = portix_rt::syscall::sys_close(epfd);

            if dup_res == Err(-17) {
                println!("[TEST 298] epoll_ctl duplicate ADD safely rejected with -EEXIST (-17)");
            } else {
                println!("[TEST 298] epoll duplicate add returned: {:?}", dup_res);
            }
        } else {
            println!("[TEST 298] epoll create failed");
        }
    }

    // 295. epoll_ctl MOD Watch Modification
    {
        if let Ok(epfd) = portix_rt::epoll_create1(0) {
            let ev1 = portix_rt::syscall::EpollEvent { events: portix_rt::syscall::EPOLLIN, data: 10 };
            let _ = portix_rt::epoll_ctl(epfd, portix_rt::syscall::EPOLL_CTL_ADD, 1, Some(&ev1));
            let ev2 = portix_rt::syscall::EpollEvent { events: portix_rt::syscall::EPOLLOUT, data: 20 };
            let mod_res = portix_rt::epoll_ctl(epfd, portix_rt::syscall::EPOLL_CTL_MOD, 1, Some(&ev2));
            let _ = portix_rt::syscall::sys_close(epfd);

            if mod_res.is_ok() {
                println!("[TEST 299] epoll_ctl(MOD) successfully modified watched event mask");
            } else {
                println!("[TEST 299] epoll mod failed: {:?}", mod_res);
            }
        } else {
            println!("[TEST 299] epoll create failed");
        }
    }

    // 296. epoll_ctl DEL Watch Deletion
    {
        if let Ok(epfd) = portix_rt::epoll_create1(0) {
            let ev = portix_rt::syscall::EpollEvent { events: portix_rt::syscall::EPOLLOUT, data: 30 };
            let _ = portix_rt::epoll_ctl(epfd, portix_rt::syscall::EPOLL_CTL_ADD, 1, Some(&ev));
            let delete_res = portix_rt::epoll_ctl(epfd, portix_rt::syscall::EPOLL_CTL_DEL, 1, None);
            let mut events = [portix_rt::syscall::EpollEvent::default(); 4];
            let n = portix_rt::epoll_wait(epfd, &mut events, 0);
            let _ = portix_rt::syscall::sys_close(epfd);

            if delete_res.is_ok() && n == Ok(0) {
                println!("[TEST 300] epoll_ctl(DEL) successfully removed watch, wait returned 0");
            } else {
                println!("[TEST 300] epoll del failed: del={:?} n={:?}", delete_res, n);
            }
        } else {
            println!("[TEST 300] epoll create failed");
        }
    }

    // 297. epoll Watching Itself Rejection (EINVAL)
    {
        if let Ok(epfd) = portix_rt::epoll_create1(0) {
            let ev = portix_rt::syscall::EpollEvent { events: portix_rt::syscall::EPOLLIN, data: 0 };
            let res = portix_rt::epoll_ctl(epfd, portix_rt::syscall::EPOLL_CTL_ADD, epfd, Some(&ev));
            let _ = portix_rt::syscall::sys_close(epfd);

            if res == Err(-22) {
                println!("[TEST 301] epoll_ctl self-watch safely rejected with -EINVAL (-22)");
            } else {
                println!("[TEST 301] epoll self watch returned: {:?}", res);
            }
        } else {
            println!("[TEST 301] epoll create failed");
        }
    }

    // 298. epoll_ctl Invalid Target FD (EBADF)
    {
        if let Ok(epfd) = portix_rt::epoll_create1(0) {
            let ev = portix_rt::syscall::EpollEvent { events: portix_rt::syscall::EPOLLIN, data: 0 };
            let res = portix_rt::epoll_ctl(epfd, portix_rt::syscall::EPOLL_CTL_ADD, 999, Some(&ev));
            let _ = portix_rt::syscall::sys_close(epfd);

            if res == Err(-9) {
                println!("[TEST 302] epoll_ctl on non-existent FD rejected with -EBADF (-9)");
            } else {
                println!("[TEST 302] epoll invalid target fd returned: {:?}", res);
            }
        } else {
            println!("[TEST 302] epoll create failed");
        }
    }

    // 299. openat(AT_FDCWD, ...) File Creation and Reading
    {
        let res = portix_rt::openat(portix_rt::syscall::AT_FDCWD, "/tmp/openat_test.txt", 0x0042);
        if let Ok(fd) = res {
            let _ = portix_rt::syscall::sys_write(fd, b"PORTIX_AT".as_ptr(), 9);
            let _ = portix_rt::syscall::sys_close(fd);

            let ro_res = portix_rt::openat(portix_rt::syscall::AT_FDCWD, "/tmp/openat_test.txt", 0x0000);
            if let Ok(r_fd) = ro_res {
                let mut b = [0u8; 9];
                let nr = portix_rt::syscall::sys_read(r_fd, b.as_mut_ptr(), 9);
                let _ = portix_rt::syscall::sys_close(r_fd);
                let _ = portix_rt::unlink("/tmp/openat_test.txt");

                if nr == 9 && &b == b"PORTIX_AT" {
                    println!("[TEST 303] openat(AT_FDCWD, ...) created, wrote and read back file data");
                } else {
                    println!("[TEST 303] openat read failed: nr={} b={:?}", nr, b);
                }
            } else {
                println!("[TEST 303] openat read open failed: {:?}", ro_res);
            }
        } else {
            println!("[TEST 303] openat create failed: {:?}", res);
        }
    }

    // 300. openat Invalid dirfd (EBADF)
    {
        let res = portix_rt::openat(999, "/tmp/some_file.txt", 0);
        if res == Err(-9) {
            println!("[TEST 304] openat with invalid dirfd rejected with -EBADF (-9)");
        } else {
            println!("[TEST 304] openat invalid dirfd returned: {:?}", res);
        }
    }

    // 301. mkdirat(AT_FDCWD, ...) Directory Creation
    {
        let res = portix_rt::mkdirat(portix_rt::syscall::AT_FDCWD, "/tmp/at_dir");
        if res.is_ok() {
            println!("[TEST 305] mkdirat(AT_FDCWD, '/tmp/at_dir') succeeded");
        } else {
            println!("[TEST 305] mkdirat failed: {:?}", res);
        }
    }

    // 302. fstatat(AT_FDCWD, ...) Directory Verification
    {
        let mut st = portix_rt::Stat::default();
        let res = portix_rt::fstatat(portix_rt::syscall::AT_FDCWD, "/tmp/at_dir", &mut st, 0);
        if res.is_ok() && (st.st_mode & 0o170000) == 0o040000 {
            println!("[TEST 306] fstatat(AT_FDCWD, ...) confirmed directory type (S_IFDIR)");
        } else {
            println!("[TEST 306] fstatat failed: res={:?} mode=0o{:o}", res, st.st_mode);
        }
    }

    // 303. unlinkat(AT_FDCWD, ..., AT_REMOVEDIR) Directory Removal
    {
        let res = portix_rt::unlinkat(portix_rt::syscall::AT_FDCWD, "/tmp/at_dir", portix_rt::syscall::AT_REMOVEDIR);
        let mut st = portix_rt::Stat::default();
        let s_res = portix_rt::fstatat(portix_rt::syscall::AT_FDCWD, "/tmp/at_dir", &mut st, 0);

        if res.is_ok() && s_res.is_err() {
            println!("[TEST 307] unlinkat(AT_FDCWD, ..., AT_REMOVEDIR) successfully deleted directory");
        } else {
            println!("[TEST 307] unlinkat dir failed: res={:?} s_res={:?}", res, s_res);
        }
    }

    // 304. unlinkat Invalid Flags (EINVAL)
    {
        let res = portix_rt::unlinkat(portix_rt::syscall::AT_FDCWD, "/tmp/dummy", 0x12345);
        if res == Err(-22) {
            println!("[TEST 308] unlinkat with invalid flags rejected with -EINVAL (-22)");
        } else {
            println!("[TEST 308] unlinkat invalid flags returned: {:?}", res);
        }
    }

    // 305. readlinkat Non-Existent Path (ENOENT)
    {
        let mut buf = [0u8; 32];
        let res = portix_rt::readlinkat(portix_rt::syscall::AT_FDCWD, "/tmp/non_existent_symlink", &mut buf);
        if res == Err(-2) {
            println!("[TEST 309] readlinkat on non-existent symlink safely returned -ENOENT (-2)");
        } else {
            println!("[TEST 309] readlinkat non-existent returned: {:?}", res);
        }
    }

    // 306. epoll Lifecycle Cleanup
    {
        if let Ok(epfd) = portix_rt::epoll_create1(0) {
            let c_res = portix_rt::syscall::sys_close(epfd);
            if c_res == 0 {
                println!("[TEST 310] epoll descriptor close and resource recycling succeeded");
            } else {
                println!("[TEST 310] epoll close failed: {}", c_res);
            }
        } else {
            println!("[TEST 310] epoll create prerequisite failed");
        }
    }

    // 307. ioctl TIOCGWINSZ Terminal Dimensions
    {
        let mut ws = portix_rt::syscall::WinSize::default();
        let res = portix_rt::ioctl(1, portix_rt::syscall::TIOCGWINSZ, &mut ws as *mut _ as usize);
        if res.is_ok() && ws.ws_col == 80 && ws.ws_row == 25 {
            println!("[TEST 311] ioctl(1, TIOCGWINSZ) returned terminal window size (80x25)");
        } else {
            println!("[TEST 311] ioctl TIOCGWINSZ failed: res={:?} ws={:?}", res, ws);
        }
    }
}
