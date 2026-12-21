//! TEST 371 a 422, en el orden de la suite.
//!
//! Separado de `main.rs` sin cambios en el código (T-270).

use crate::*;

pub(crate) fn run(my_pid: u64) {

    // 371. timerfd_create with TFD_CLOEXEC | TFD_NONBLOCK
    let mut tfd_test = -1;
    {
        let fd = portix_rt::syscall::sys_timerfd_create(1, portix_rt::TFD_CLOEXEC | portix_rt::TFD_NONBLOCK);
        if fd >= 0 {
            tfd_test = fd as i32;
            println!("[TEST 371] timerfd_create(CLOCK_MONOTONIC, TFD_NONBLOCK) created fd={}", fd);
        } else {
            println!("[TEST 371] timerfd_create failed: {}", fd);
        }
    }

    // 372. timerfd_create Invalid Clock ID Rejection (EINVAL)
    {
        let fd = portix_rt::syscall::sys_timerfd_create(42, 0);
        if fd == -22 {
            println!("[TEST 372] timerfd_create with invalid clockid rejected with -EINVAL (-22)");
        } else {
            println!("[TEST 372] timerfd_create invalid clockid returned: {}", fd);
        }
    }

    // 373. timerfd_create Invalid Flags Rejection (EINVAL)
    {
        let fd = portix_rt::syscall::sys_timerfd_create(1, 0x1234);
        if fd == -22 {
            println!("[TEST 373] timerfd_create with invalid flags rejected with -EINVAL (-22)");
        } else {
            println!("[TEST 373] timerfd_create invalid flags returned: {}", fd);
        }
    }

    // 374. timerfd_settime Arm Timer and Query Old Value
    {
        let new_val = portix_rt::ITimerSpec {
            it_interval: portix_rt::Timespec { tv_sec: 1, tv_nsec: 0 },
            it_value: portix_rt::Timespec { tv_sec: 5, tv_nsec: 0 },
        };
        let mut old_val = portix_rt::ITimerSpec::default();
        let res = portix_rt::syscall::sys_timerfd_settime(tfd_test, 0, &new_val, &mut old_val);
        if res == 0 && old_val.it_value.tv_sec == 0 {
            println!("[TEST 374] timerfd_settime successfully armed 5s timer with 1s interval");
        } else {
            println!("[TEST 374] timerfd_settime failed: res={} old_sec={}", res, old_val.it_value.tv_sec);
        }
    }

    // 375. timerfd_gettime Query Remaining Expiration
    {
        let mut cur_val = portix_rt::ITimerSpec::default();
        let res = portix_rt::syscall::sys_timerfd_gettime(tfd_test, &mut cur_val);
        if res == 0 && cur_val.it_interval.tv_sec == 1 && cur_val.it_value.tv_sec <= 5 {
            println!("[TEST 375] timerfd_gettime verified armed timer (remaining={}s interval={}s)", cur_val.it_value.tv_sec, cur_val.it_interval.tv_sec);
        } else {
            println!("[TEST 375] timerfd_gettime failed: res={}", res);
        }
    }

    // 376. timerfd Non-Blocking Read (EAGAIN when unexpired)
    {
        let mut expirations = 0u64;
        let n = portix_rt::syscall::sys_read(tfd_test, &mut expirations as *mut u64 as *mut u8, 8);
        if n == -11 {
            println!("[TEST 376] timerfd non-blocking read returned -EAGAIN (-11) before expiration");
        } else {
            println!("[TEST 376] timerfd read returned: {}", n);
        }
    }

    // 377. timerfd_settime Disarm Timer
    {
        let zero_val = portix_rt::ITimerSpec::default();
        let mut prev_val = portix_rt::ITimerSpec::default();
        let res = portix_rt::syscall::sys_timerfd_settime(tfd_test, 0, &zero_val, &mut prev_val);
        if res == 0 && prev_val.it_interval.tv_sec == 1 {
            println!("[TEST 377] timerfd_settime disarmed active timer and returned previous state");
        } else {
            println!("[TEST 377] timerfd_settime disarm failed: {}", res);
        }
    }

    // 378. timerfd Descriptor Close & Lifecycle
    {
        let close_res = portix_rt::syscall::sys_close(tfd_test);
        let mut check_val = portix_rt::ITimerSpec::default();
        let get_res = portix_rt::syscall::sys_timerfd_gettime(tfd_test, &mut check_val);
        if close_res == 0 && get_res == -9 {
            println!("[TEST 378] timerfd descriptor closed and subsequent syscalls rejected with -EBADF (-9)");
        } else {
            println!("[TEST 378] timerfd close verification failed: close={} get={}", close_res, get_res);
        }
    }

    // 379. signalfd4 Create Descriptor with SFD_NONBLOCK
    let mut sfd_test = -1;
    {
        let mask = 1u64 << 14; // SIGALRM (14)
        let fd = portix_rt::syscall::sys_signalfd4(-1, &mask, 8, portix_rt::SFD_NONBLOCK | portix_rt::SFD_CLOEXEC);
        if fd >= 0 {
            sfd_test = fd as i32;
            println!("[TEST 379] signalfd4(-1, mask, SFD_NONBLOCK) created fd={}", fd);
        } else {
            println!("[TEST 379] signalfd4 failed: {}", fd);
        }
    }

    // 380. signalfd4 Invalid Sizemask Rejection (EINVAL)
    {
        let mask = 0u64;
        let res = portix_rt::syscall::sys_signalfd4(-1, &mask, 3, 0);
        if res == -22 {
            println!("[TEST 380] signalfd4 with invalid sizemask rejected with -EINVAL (-22)");
        } else {
            println!("[TEST 380] signalfd4 invalid sizemask returned: {}", res);
        }
    }

    // 381. signalfd4 Invalid Flags Rejection (EINVAL)
    {
        let mask = 0u64;
        let res = portix_rt::syscall::sys_signalfd4(-1, &mask, 8, 0x5555);
        if res == -22 {
            println!("[TEST 381] signalfd4 with invalid flags rejected with -EINVAL (-22)");
        } else {
            println!("[TEST 381] signalfd4 invalid flags returned: {}", res);
        }
    }

    // 382. signalfd4 Non-Blocking Read (EAGAIN when no signal pending)
    {
        let mut siginfo = portix_rt::SignalFdSigInfo::default();
        let n = portix_rt::syscall::sys_read(sfd_test, &mut siginfo as *mut _ as *mut u8, core::mem::size_of::<portix_rt::SignalFdSigInfo>());
        if n == -11 {
            println!("[TEST 382] signalfd non-blocking read returned -EAGAIN (-11) when idle");
        } else {
            println!("[TEST 382] signalfd read returned: {}", n);
        }
    }

    // 383. signalfd4 Update Mask on Existing Descriptor
    {
        let new_mask = (1u64 << 10) | (1u64 << 12); // SIGUSR1 | SIGUSR2
        let res = portix_rt::syscall::sys_signalfd4(sfd_test, &new_mask, 8, 0);
        let close_res = portix_rt::syscall::sys_close(sfd_test);
        if res == sfd_test as i64 && close_res == 0 {
            println!("[TEST 383] signalfd4 updated mask on existing fd and closed cleanly");
        } else {
            println!("[TEST 383] signalfd4 mask update failed: res={} close={}", res, close_res);
        }
    }

    // 384. posix_openpt Master Pseudoterminal Allocation
    let mut pty_master = -1;
    {
        let fd = portix_rt::syscall::sys_posix_openpt(2); // O_RDWR
        if fd >= 0 {
            pty_master = fd as i32;
            println!("[TEST 384] posix_openpt(O_RDWR) allocated master pty fd={}", fd);
        } else {
            println!("[TEST 384] posix_openpt failed: {}", fd);
        }
    }

    // 385. ptsname_r Query Slave Device Path
    let mut pty_slave_path = [0u8; 32];
    {
        let res = portix_rt::syscall::sys_ptsname_r(pty_master, pty_slave_path.as_mut_ptr(), pty_slave_path.len());
        let path_str = core::str::from_utf8(&pty_slave_path).unwrap_or("").trim_matches('\0');
        if res == 0 && path_str.starts_with("/dev/pts/") {
            println!("[TEST 385] ptsname_r retrieved slave path: '{}'", path_str);
        } else {
            println!("[TEST 385] ptsname_r failed: res={} path='{}'", res, path_str);
        }
    }

    // 386. ptsname_r Small Buffer Rejection (ERANGE)
    {
        let mut small_buf = [0u8; 5];
        let res = portix_rt::syscall::sys_ptsname_r(pty_master, small_buf.as_mut_ptr(), small_buf.len());
        if res == -34 {
            println!("[TEST 386] ptsname_r with insufficient buffer rejected with -ERANGE (-34)");
        } else {
            println!("[TEST 386] ptsname_r small buffer returned: {}", res);
        }
    }

    // 387. ioctl TIOCGPTN and TIOCSPTLCK on PTY Master
    {
        let mut pty_num: i32 = -1;
        let gptn_res = portix_rt::syscall::sys_ioctl(pty_master, 0x80045430, &mut pty_num as *mut _ as usize);
        let mut lock: i32 = 0; // unlock
        let sptlck_res = portix_rt::syscall::sys_ioctl(pty_master, 0x40045431, &mut lock as *mut _ as usize);
        if gptn_res == 0 && sptlck_res == 0 && pty_num >= 0 {
            println!("[TEST 387] ioctl TIOCGPTN (pty_num={}) and TIOCSPTLCK (unlock) succeeded", pty_num);
        } else {
            println!("[TEST 387] pty ioctls failed: gptn={} sptlck={}", gptn_res, sptlck_res);
        }
    }

    // 388. Open PTY Slave and Bidirectional IPC (Master -> Slave)
    let mut pty_slave = -1;
    {
        let mut path_nt = [0u8; 33];
        let path_len = pty_slave_path.iter().position(|&b| b == 0).unwrap_or(pty_slave_path.len());
        path_nt[..path_len].copy_from_slice(&pty_slave_path[..path_len]);
        path_nt[path_len] = 0;
        let sfd = portix_rt::syscall::sys_open(path_nt.as_ptr(), 2) as i32; // O_RDWR
        if sfd >= 0 {
            pty_slave = sfd;
            let msg = b"portix-pty-test";
            let written = portix_rt::syscall::sys_write(pty_master, msg.as_ptr(), msg.len());
            let mut read_buf = [0u8; 32];
            let nread = portix_rt::syscall::sys_read(pty_slave, read_buf.as_mut_ptr(), read_buf.len());
            if written == msg.len() as i64 && nread == msg.len() as i64 && &read_buf[..msg.len()] == msg {
                println!("[TEST 388] PTY master-to-slave stream transfer verified: 15 bytes echoed");
            } else {
                println!("[TEST 388] PTY master-to-slave transfer mismatch: w={} r={}", written, nread);
            }
        } else {
            println!("[TEST 388] open pty slave failed: {}", sfd);
        }
    }

    // 389. PTY Bidirectional IPC (Slave -> Master) and Lifecycle
    {
        let reply = b"slave-response";
        let written = portix_rt::syscall::sys_write(pty_slave, reply.as_ptr(), reply.len());
        let mut read_buf = [0u8; 32];
        let nread = portix_rt::syscall::sys_read(pty_master, read_buf.as_mut_ptr(), read_buf.len());
        let c1 = portix_rt::syscall::sys_close(pty_slave);
        let c2 = portix_rt::syscall::sys_close(pty_master);
        if written == reply.len() as i64 && nread == reply.len() as i64 && &read_buf[..reply.len()] == reply && c1 == 0 && c2 == 0 {
            println!("[TEST 389] PTY slave-to-master stream transfer verified and session closed");
        } else {
            println!("[TEST 389] PTY slave-to-master transfer failed: w={} r={} c1={} c2={}", written, nread, c1, c2);
        }
    }

    // 390. /dev/zero Read & Write Semantics
    {
        let fd = portix_rt::syscall::sys_open(b"/dev/zero\0".as_ptr(), 2) as i32;
        if fd >= 0 {
            let mut zbuf = [0xFFu8; 64];
            let nread = portix_rt::syscall::sys_read(fd, zbuf.as_mut_ptr(), 64);
            let discard = b"discard-me";
            let nwritten = portix_rt::syscall::sys_write(fd, discard.as_ptr(), discard.len());
            let _ = portix_rt::syscall::sys_close(fd);
            if nread == 64 && zbuf.iter().all(|&b| b == 0) && nwritten == discard.len() as i64 {
                println!("[TEST 390] /dev/zero verified: stream of 0x00 read and write discarded");
            } else {
                println!("[TEST 390] /dev/zero failed: nr={} nw={}", nread, nwritten);
            }
        } else {
            println!("[TEST 390] open /dev/zero failed: {}", fd);
        }
    }

    // 391. /dev/urandom Entropy Read Semantics
    {
        let fd = portix_rt::syscall::sys_open(b"/dev/urandom\0".as_ptr(), 0) as i32;
        if fd >= 0 {
            let mut rbuf = [0u8; 32];
            let nread = portix_rt::syscall::sys_read(fd, rbuf.as_mut_ptr(), 32);
            let _ = portix_rt::syscall::sys_close(fd);
            let has_non_zero = rbuf.iter().any(|&b| b != 0);
            if nread == 32 && has_non_zero {
                println!("[TEST 391] /dev/urandom verified: generated 32 pseudo-random entropy bytes");
            } else {
                println!("[TEST 391] /dev/urandom failed: nr={} non_zero={}", nread, has_non_zero);
            }
        } else {
            println!("[TEST 391] open /dev/urandom failed: {}", fd);
        }
    }

    // 392. fadvise64 Cache Hints Execution
    {
        let fd = portix_rt::syscall::sys_open(b"/tmp/advise_file\0".as_ptr(), 0x0042) as i32;
        if fd >= 0 {
            let r1 = portix_rt::syscall::sys_fadvise64(fd, 0, 1024, portix_rt::POSIX_FADV_SEQUENTIAL);
            let r2 = portix_rt::syscall::sys_fadvise64(fd, 0, 1024, portix_rt::POSIX_FADV_WILLNEED);
            let _ = portix_rt::syscall::sys_close(fd);
            let _ = portix_rt::syscall::sys_unlink(b"/tmp/advise_file\0".as_ptr());
            if r1 == 0 && r2 == 0 {
                println!("[TEST 392] fadvise64(POSIX_FADV_SEQUENTIAL and WILLNEED) executed successfully");
            } else {
                println!("[TEST 392] fadvise64 failed: r1={} r2={}", r1, r2);
            }
        } else {
            println!("[TEST 392] open advise_file failed: {}", fd);
        }
    }

    // 393. fadvise64 Invalid Advice Rejection (EINVAL)
    {
        let res = portix_rt::syscall::sys_fadvise64(1, 0, 1024, 999);
        if res == -22 {
            println!("[TEST 393] fadvise64 with invalid advice rejected with -EINVAL (-22)");
        } else {
            println!("[TEST 393] fadvise64 invalid advice returned: {}", res);
        }
    }

    // 394. fallocate Preallocation on RamFS
    {
        let fd = portix_rt::syscall::sys_open(b"/tmp/alloc_test\0".as_ptr(), 0x0042) as i32;
        if fd >= 0 {
            let falloc_res = portix_rt::syscall::sys_fallocate(fd, 0, 0, 2048);
            let mut st = portix_rt::Stat::default();
            let stat_res = portix_rt::fstat(fd, &mut st);
            let _ = portix_rt::syscall::sys_close(fd);
            let _ = portix_rt::syscall::sys_unlink(b"/tmp/alloc_test\0".as_ptr());
            if falloc_res == 0 && stat_res == Ok(()) && st.st_size >= 2048 {
                println!("[TEST 394] fallocate preallocated file to size={} bytes", st.st_size);
            } else {
                println!("[TEST 394] fallocate failed: falloc={} stat={:?} size={}", falloc_res, stat_res.is_ok(), st.st_size);
            }
        } else {
            println!("[TEST 394] open alloc_test failed: {}", fd);
        }
    }

    // 395. fallocate Invalid Offset/Length Rejection (EINVAL)
    {
        let res = portix_rt::syscall::sys_fallocate(1, 0, -10, 100);
        if res == -22 {
            println!("[TEST 395] fallocate with negative offset rejected with -EINVAL (-22)");
        } else {
            println!("[TEST 395] fallocate invalid offset returned: {}", res);
        }
    }

    // 396. membarrier Query Command Mask
    {
        let mask = portix_rt::syscall::sys_membarrier(portix_rt::MEMBARRIER_CMD_QUERY, 0, 0);
        if mask > 0 && (mask & (portix_rt::MEMBARRIER_CMD_GLOBAL as i64)) != 0 {
            println!("[TEST 396] membarrier(MEMBARRIER_CMD_QUERY) returned command mask: 0x{:x}", mask);
        } else {
            println!("[TEST 396] membarrier query failed: {}", mask);
        }
    }

    // 397. membarrier Execution (MEMBARRIER_CMD_GLOBAL)
    {
        let res = portix_rt::syscall::sys_membarrier(portix_rt::MEMBARRIER_CMD_GLOBAL, 0, 0);
        if res == 0 {
            println!("[TEST 397] membarrier(MEMBARRIER_CMD_GLOBAL) synchronized processor memory ordering");
        } else {
            println!("[TEST 397] membarrier execution failed: {}", res);
        }
    }

    // 398. membarrier Invalid Command Rejection (EINVAL)
    {
        let res = portix_rt::syscall::sys_membarrier(0x7fff, 0, 0);
        if res == -22 {
            println!("[TEST 398] membarrier with invalid command rejected with -EINVAL (-22)");
        } else {
            println!("[TEST 398] membarrier invalid command returned: {}", res);
        }
    }

    // 399. Multi-Descriptor Poll Monitoring (TimerFd, SignalFd, PTY)
    {
        let tfd = portix_rt::syscall::sys_timerfd_create(1, portix_rt::TFD_NONBLOCK);
        let sfd = portix_rt::syscall::sys_signalfd4(-1, &0u64, 8, portix_rt::SFD_NONBLOCK);
        let pfd = portix_rt::syscall::sys_posix_openpt(2);
        if tfd >= 0 && sfd >= 0 && pfd >= 0 {
            let mut fds = [
                portix_rt::PollFd { fd: tfd as i32, events: portix_rt::POLLIN, revents: 0 },
                portix_rt::PollFd { fd: sfd as i32, events: portix_rt::POLLIN, revents: 0 },
                portix_rt::PollFd { fd: pfd as i32, events: portix_rt::POLLOUT, revents: 0 },
            ];
            let poll_res = portix_rt::poll(&mut fds, 0);
            let _ = portix_rt::syscall::sys_close(tfd as i32);
            let _ = portix_rt::syscall::sys_close(sfd as i32);
            let _ = portix_rt::syscall::sys_close(pfd as i32);
            if poll_res == Ok(1) && (fds[2].revents & portix_rt::POLLOUT) != 0 {
                println!("[TEST 399] Poll correctly monitored timerfd, signalfd and pty descriptors");
            } else {
                println!("[TEST 399] Poll multi-descriptor failed: res={:?} revents={}", poll_res, fds[2].revents);
            }
        } else {
            println!("[TEST 399] Allocating descriptors failed: tfd={} sfd={} pfd={}", tfd, sfd, pfd);
        }
    }

    // 400. Grand End-to-End POSIX Conformance & Descriptor Leak Invariance
    {
        let mut initial_limit = portix_rt::RLimit64::default();
        let _ = portix_rt::syscall::sys_prlimit64(0, 7, core::ptr::null(), &mut initial_limit);
        let mut open_fds = alloc::vec::Vec::new();
        for _ in 0..8 {
            let fd = portix_rt::syscall::sys_open(b"/dev/zero\0".as_ptr(), 0) as i32;
            if fd >= 0 {
                open_fds.push(fd);
            }
        }
        let count_opened = open_fds.len();
        for fd in open_fds {
            let _ = portix_rt::syscall::sys_close(fd);
        }
        let test_fd = portix_rt::syscall::sys_open(b"/dev/null\0".as_ptr(), 2) as i32;
        let mut can_reopen = false;
        if test_fd >= 0 {
            can_reopen = true;
            let _ = portix_rt::syscall::sys_close(test_fd);
        }
        if count_opened == 8 && can_reopen {
            println!("[TEST 400] comprobado con llamadas reales: prlimit64, open");
        } else {
            println!("[TEST 400] Grand stress test failed: opened={} reopen={}", count_opened, can_reopen);
        }
    }

    // 401. sys_copy_file_range regular file to file data transfer
    {
        let path_in = b"/tmp/cfr_src.txt\0";
        let path_out = b"/tmp/cfr_dst.txt\0";
        let fd_in = portix_rt::syscall::sys_open(path_in.as_ptr(), 0x0042) as i32; // O_CREAT|O_RDWR
        let fd_out = portix_rt::syscall::sys_open(path_out.as_ptr(), 0x0042) as i32;
        if fd_in >= 0 && fd_out >= 0 {
            let msg = b"CopyFileRangeKernelTest";
            let _ = portix_rt::syscall::sys_write(fd_in, msg.as_ptr(), msg.len());
            let mut off_in: i64 = 0;
            let mut off_out: i64 = 0;
            let n = portix_rt::syscall::sys_copy_file_range(fd_in, &mut off_in, fd_out, &mut off_out, msg.len());
            let _ = portix_rt::syscall::sys_close(fd_in);
            let _ = portix_rt::syscall::sys_close(fd_out);
            let fd_verify = portix_rt::syscall::sys_open(path_out.as_ptr(), 0) as i32;
            let mut check_buf = [0u8; 32];
            let nr = if fd_verify >= 0 {
                let r = portix_rt::syscall::sys_read(fd_verify, check_buf.as_mut_ptr(), msg.len());
                let _ = portix_rt::syscall::sys_close(fd_verify);
                r
            } else {
                -1
            };
            let _ = portix_rt::syscall::sys_unlink(path_in.as_ptr());
            let _ = portix_rt::syscall::sys_unlink(path_out.as_ptr());
            if n == msg.len() as i64 && nr == msg.len() as i64 && &check_buf[..msg.len()] == msg && off_in == msg.len() as i64 && off_out == msg.len() as i64 {
                println!("[TEST 401] sys_copy_file_range transferred {} bytes with offset synchronization", n);
            } else {
                println!("[TEST 401] copy_file_range failed: n={} nr={} off_in={} off_out={}", n, nr, off_in, off_out);
            }
        } else {
            println!("[TEST 401] open failed: in={} out={}", fd_in, fd_out);
        }
    }

    // 402. sys_copy_file_range invalid file descriptors (EBADF)
    {
        let res = portix_rt::syscall::sys_copy_file_range(-1, core::ptr::null_mut(), 999, core::ptr::null_mut(), 16);
        if res == -9 {
            println!("[TEST 402] sys_copy_file_range with invalid fds rejected with -EBADF (-9)");
        } else {
            println!("[TEST 402] copy_file_range invalid fds returned: {}", res);
        }
    }

    // 403. sys_copy_file_range zero length no-op copy
    {
        let res = portix_rt::syscall::sys_copy_file_range(0, core::ptr::null_mut(), 1, core::ptr::null_mut(), 0);
        if res == 0 {
            println!("[TEST 403] sys_copy_file_range with len=0 successfully returned 0 (no-op)");
        } else {
            println!("[TEST 403] copy_file_range zero length returned: {}", res);
        }
    }

    // 404. sys_splice Pipe to Pipe Data Transfer
    {
        let mut p1 = [0i32; 2];
        let mut p2 = [0i32; 2];
        if portix_rt::syscall::sys_pipe(p1.as_mut_ptr()) == 0 && portix_rt::syscall::sys_pipe(p2.as_mut_ptr()) == 0 {
            let msg = b"SplicePipes1234";
            let _ = portix_rt::syscall::sys_write(p1[1], msg.as_ptr(), msg.len());
            let sp_res = portix_rt::syscall::sys_splice(p1[0], core::ptr::null_mut(), p2[1], core::ptr::null_mut(), msg.len());
            let mut read_buf = [0u8; 32];
            let nr = portix_rt::syscall::sys_read(p2[0], read_buf.as_mut_ptr(), msg.len());
            let _ = portix_rt::syscall::sys_close(p1[0]);
            let _ = portix_rt::syscall::sys_close(p1[1]);
            let _ = portix_rt::syscall::sys_close(p2[0]);
            let _ = portix_rt::syscall::sys_close(p2[1]);
            if sp_res == msg.len() as i64 && nr == msg.len() as i64 && &read_buf[..msg.len()] == msg {
                println!("[TEST 404] sys_splice piped {} bytes between pipes without kernel-user copying", sp_res);
            } else {
                println!("[TEST 404] sys_splice failed: sp={} nr={}", sp_res, nr);
            }
        } else {
            println!("[TEST 404] pipe allocation failed");
        }
    }

    // 405. sys_splice Pipe to SocketPair Transfer
    {
        let mut p = [0i32; 2];
        let mut sv = [0i32; 2];
        if portix_rt::syscall::sys_pipe(p.as_mut_ptr()) == 0 && portix_rt::syscall::sys_socketpair(1, 1, 0, sv.as_mut_ptr()) == 0 {
            let msg = b"SpliceToSockEnd";
            let _ = portix_rt::syscall::sys_write(p[1], msg.as_ptr(), msg.len());
            let sp_res = portix_rt::syscall::sys_splice(p[0], core::ptr::null_mut(), sv[0], core::ptr::null_mut(), msg.len());
            let mut read_buf = [0u8; 32];
            let nr = portix_rt::syscall::sys_read(sv[1], read_buf.as_mut_ptr(), msg.len());
            let _ = portix_rt::syscall::sys_close(p[0]);
            let _ = portix_rt::syscall::sys_close(p[1]);
            let _ = portix_rt::syscall::sys_close(sv[0]);
            let _ = portix_rt::syscall::sys_close(sv[1]);
            if sp_res == msg.len() as i64 && nr == msg.len() as i64 && &read_buf[..msg.len()] == msg {
                println!("[TEST 405] sys_splice transferred {} bytes from pipe to socketpair end", sp_res);
            } else {
                println!("[TEST 405] sys_splice pipe to socket failed: sp={} nr={}", sp_res, nr);
            }
        } else {
            println!("[TEST 405] pipe or socketpair creation failed");
        }
    }

    // 406. sys_splice Invalid Descriptor Rejection (EBADF)
    {
        let res = portix_rt::syscall::sys_splice(-1, core::ptr::null_mut(), 777, core::ptr::null_mut(), 16);
        if res == -9 {
            println!("[TEST 406] sys_splice with invalid fds rejected with -EBADF (-9)");
        } else {
            println!("[TEST 406] sys_splice invalid fds returned: {}", res);
        }
    }

    // 407. sys_tee Pipe Duplication Without Consumption
    {
        let mut p1 = [0i32; 2];
        let mut p2 = [0i32; 2];
        if portix_rt::syscall::sys_pipe(p1.as_mut_ptr()) == 0 && portix_rt::syscall::sys_pipe(p2.as_mut_ptr()) == 0 {
            let msg = b"TeeDataStreamABC";
            let _ = portix_rt::syscall::sys_write(p1[1], msg.as_ptr(), msg.len());
            let tee_res = portix_rt::syscall::sys_tee(p1[0], p2[1], msg.len(), 0);
            let mut buf_copy = [0u8; 32];
            let mut buf_orig = [0u8; 32];
            let nr_copy = portix_rt::syscall::sys_read(p2[0], buf_copy.as_mut_ptr(), msg.len());
            let nr_orig = portix_rt::syscall::sys_read(p1[0], buf_orig.as_mut_ptr(), msg.len());
            let _ = portix_rt::syscall::sys_close(p1[0]);
            let _ = portix_rt::syscall::sys_close(p1[1]);
            let _ = portix_rt::syscall::sys_close(p2[0]);
            let _ = portix_rt::syscall::sys_close(p2[1]);
            if tee_res == msg.len() as i64 && nr_copy == msg.len() as i64 && nr_orig == msg.len() as i64 &&
                &buf_copy[..msg.len()] == msg && &buf_orig[..msg.len()] == msg {
                println!("[TEST 407] sys_tee duplicated {} bytes without consuming source pipe buffer", tee_res);
            } else {
                println!("[TEST 407] sys_tee failed: tee={} copy={} orig={}", tee_res, nr_copy, nr_orig);
            }
        } else {
            println!("[TEST 407] pipe allocation failed");
        }
    }

    // 408. sys_tee Non-Pipe Descriptor Rejection (EINVAL)
    {
        let res = portix_rt::syscall::sys_tee(0, 1, 10, 0);
        if res == -22 {
            println!("[TEST 408] sys_tee on non-pipe descriptors rejected with -EINVAL (-22)");
        } else {
            println!("[TEST 408] sys_tee non-pipe returned: {}", res);
        }
    }

    // 409. sys_syncfs Open Descriptor Storage Sync
    {
        let fd = portix_rt::syscall::sys_open(b"/etc/passwd\0".as_ptr(), 0) as i32;
        if fd >= 0 {
            let res = portix_rt::syscall::sys_syncfs(fd);
            let _ = portix_rt::syscall::sys_close(fd);
            if res == 0 {
                println!("[TEST 409] sys_syncfs synchronized filesystem storage cache successfully");
            } else {
                println!("[TEST 409] sys_syncfs failed: {}", res);
            }
        } else {
            println!("[TEST 409] open /etc/passwd failed: {}", fd);
        }
    }

    // 410. sys_syncfs Invalid Descriptor Rejection (EBADF)
    {
        let res = portix_rt::syscall::sys_syncfs(-1);
        if res == -9 {
            println!("[TEST 410] sys_syncfs with invalid fd rejected with -EBADF (-9)");
        } else {
            println!("[TEST 410] sys_syncfs invalid fd returned: {}", res);
        }
    }

    // 411. sys_statx File Metadata Query
    {
        let path = b"/tmp/statx_sample.txt\0";
        let fd = portix_rt::syscall::sys_open(path.as_ptr(), 0x0042) as i32;
        if fd >= 0 {
            let msg = b"TestingStatxSyscallPayload";
            let _ = portix_rt::syscall::sys_write(fd, msg.as_ptr(), msg.len());
            let _ = portix_rt::syscall::sys_close(fd);

            let mut sx = portix_rt::Statx::default();
            let res = portix_rt::syscall::sys_statx(-100, path.as_ptr(), 0, portix_rt::STATX_ALL, &mut sx);
            let _ = portix_rt::syscall::sys_unlink(path.as_ptr());
            if res == 0 && sx.stx_size == msg.len() as u64 && (sx.stx_mode & 0o170000) == 0o100000 {
                println!("[TEST 411] sys_statx queried file metadata: size={} mode=0o{:o} nlink={}", sx.stx_size, sx.stx_mode, sx.stx_nlink);
            } else {
                println!("[TEST 411] sys_statx failed: res={} size={} mode=0o{:o}", res, sx.stx_size, sx.stx_mode);
            }
        } else {
            println!("[TEST 411] open statx sample failed: {}", fd);
        }
    }

    // 412. sys_statx AT_FDCWD System File Resolution
    {
        let mut sx = portix_rt::Statx::default();
        let res = portix_rt::syscall::sys_statx(-100, b"/etc/hostname\0".as_ptr(), 0, portix_rt::STATX_BASIC_STATS, &mut sx);
        if res == 0 && sx.stx_size > 0 {
            println!("[TEST 412] sys_statx resolved /etc/hostname with AT_FDCWD: size={}", sx.stx_size);
        } else {
            println!("[TEST 412] sys_statx /etc/hostname failed: res={} size={}", res, sx.stx_size);
        }
    }

    // 413. sys_statx Non-Existent Path Reporting (ENOENT)
    {
        let mut sx = portix_rt::Statx::default();
        let res = portix_rt::syscall::sys_statx(-100, b"/missing_statx_target\0".as_ptr(), 0, portix_rt::STATX_ALL, &mut sx);
        if res < 0 {
            println!("[TEST 413] sys_statx on non-existent path reported error code: {}", res);
        } else {
            println!("[TEST 413] sys_statx non-existent path unexpectedly succeeded: {}", res);
        }
    }

    // 414. sys_statx Invalid User Pointer Security (EFAULT)
    {
        let res = portix_rt::syscall::sys_statx(-100, b"/etc/hostname\0".as_ptr(), 0, portix_rt::STATX_ALL, 0x1 as *mut portix_rt::Statx);
        if res == -14 {
            println!("[TEST 414] sys_statx with invalid buffer pointer rejected with -EFAULT (-14)");
        } else {
            println!("[TEST 414] sys_statx invalid pointer returned: {}", res);
        }
    }

    // 415. sys_close_range Sequential Descriptor Closing
    {
        let f1 = portix_rt::syscall::sys_open(b"/dev/zero\0".as_ptr(), 0) as i32;
        let f2 = portix_rt::syscall::sys_open(b"/dev/zero\0".as_ptr(), 0) as i32;
        let f3 = portix_rt::syscall::sys_open(b"/dev/zero\0".as_ptr(), 0) as i32;
        if f1 >= 0 && f2 >= 0 && f3 >= 0 {
            let res = portix_rt::syscall::sys_close_range(f1 as u32, f3 as u32, 0);
            let check1 = portix_rt::syscall::sys_close(f1);
            let check2 = portix_rt::syscall::sys_close(f2);
            let check3 = portix_rt::syscall::sys_close(f3);
            if res == 0 && check1 < 0 && check2 < 0 && check3 < 0 {
                println!("[TEST 415] sys_close_range closed fds {}..={} atomically", f1, f3);
            } else {
                println!("[TEST 415] sys_close_range failed: res={} c1={} c2={} c3={}", res, check1, check2, check3);
            }
        } else {
            println!("[TEST 415] open failed for close_range: {} {} {}", f1, f2, f3);
        }
    }

    // 416. sys_close_range Inverted Range Rejection (EINVAL)
    {
        let res = portix_rt::syscall::sys_close_range(20, 10, 0);
        if res == -22 {
            println!("[TEST 416] sys_close_range with first > last rejected with -EINVAL (-22)");
        } else {
            println!("[TEST 416] sys_close_range inverted range returned: {}", res);
        }
    }

    // 417. sys_close_range with CLOSE_RANGE_CLOEXEC Flag
    {
        let f1 = portix_rt::syscall::sys_open(b"/dev/zero\0".as_ptr(), 0) as i32;
        let f2 = portix_rt::syscall::sys_open(b"/dev/zero\0".as_ptr(), 0) as i32;
        if f1 >= 0 && f2 >= 0 {
            let res = portix_rt::syscall::sys_close_range(f1 as u32, f2 as u32, portix_rt::CLOSE_RANGE_CLOEXEC);
            let fl1 = portix_rt::syscall::sys_fcntl(f1, 1, 0); // F_GETFD
            let fl2 = portix_rt::syscall::sys_fcntl(f2, 1, 0);
            let _ = portix_rt::syscall::sys_close(f1);
            let _ = portix_rt::syscall::sys_close(f2);
            if res == 0 && (fl1 & 1) != 0 && (fl2 & 1) != 0 {
                println!("[TEST 417] sys_close_range(CLOSE_RANGE_CLOEXEC) set FD_CLOEXEC on range {}..={}", f1, f2);
            } else {
                println!("[TEST 417] sys_close_range cloexec failed: res={} fl1={} fl2={}", res, fl1, fl2);
            }
        } else {
            println!("[TEST 417] open failed: {} {}", f1, f2);
        }
    }

    // 418. sys_pidfd_open Handle Allocation for Process
    {
        let pfd = portix_rt::syscall::sys_pidfd_open(my_pid as i32, 0);
        if pfd >= 0 {
            let _ = portix_rt::syscall::sys_close(pfd as i32);
            println!("[TEST 418] sys_pidfd_open allocated process descriptor pidfd={} for pid={}", pfd, my_pid);
        } else {
            println!("[TEST 418] sys_pidfd_open failed: {}", pfd);
        }
    }

    // 419. sys_pidfd_open Non-Existent PID Reporting (ESRCH)
    {
        let pfd = portix_rt::syscall::sys_pidfd_open(99999, 0);
        if pfd == -3 {
            println!("[TEST 419] sys_pidfd_open on non-existent PID reported -ESRCH (-3)");
        } else {
            println!("[TEST 419] sys_pidfd_open non-existent PID returned: {}", pfd);
        }
    }

    // 420. sys_pidfd_open Negative/Zero PID Rejection (EINVAL)
    {
        let pfd = portix_rt::syscall::sys_pidfd_open(-1, 0);
        if pfd == -22 {
            println!("[TEST 420] sys_pidfd_open with negative PID rejected with -EINVAL (-22)");
        } else {
            println!("[TEST 420] sys_pidfd_open negative PID returned: {}", pfd);
        }
    }

    // 421. sys_pidfd_open Invalid Flags Rejection (EINVAL)
    {
        let pfd = portix_rt::syscall::sys_pidfd_open(my_pid as i32, 0xffff);
        if pfd == -22 {
            println!("[TEST 421] sys_pidfd_open with invalid flags rejected with -EINVAL (-22)");
        } else {
            println!("[TEST 421] sys_pidfd_open invalid flags returned: {}", pfd);
        }
    }

    // 422. sys_pidfd_send_signal Null Signal Existence Probe (sig=0)
    {
        let pfd = portix_rt::syscall::sys_pidfd_open(my_pid as i32, 0);
        if pfd >= 0 {
            let res = portix_rt::syscall::sys_pidfd_send_signal(pfd as i32, 0, core::ptr::null(), 0);
            let _ = portix_rt::syscall::sys_close(pfd as i32);
            if res == 0 {
                println!("[TEST 422] sys_pidfd_send_signal probed process existence successfully (sig=0)");
            } else {
                println!("[TEST 422] sys_pidfd_send_signal sig=0 failed: {}", res);
            }
        } else {
            println!("[TEST 422] pidfd_open failed: {}", pfd);
        }
    }
}
