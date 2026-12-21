//! TEST 104 a 153, en el orden de la suite.
//!
//! Separado de `main.rs` sin cambios en el código (T-270).

use crate::*;

pub(crate) fn run() {

    // 100. sys_access Null Pointer Security (EFAULT)
    {
        let ret = portix_rt::syscall::sys_access(core::ptr::null(), portix_rt::F_OK);
        if ret == -14 {
            println!("[TEST 104] sys_access null pointer safely rejected with EFAULT");
        } else {
            println!("[TEST 104] sys_access null pointer returned: {}", ret);
        }
    }

    // 101. sys_rename File Lifecycle
    {
        let src_path = "/tmp/rename_src.txt";
        let dst_path = "/tmp/rename_dst.txt";
        let fd = portix_rt::syscall::sys_open(b"/tmp/rename_src.txt\0".as_ptr(), 0x0042) as i32;
        if fd >= 0 {
            let _ = portix_rt::syscall::sys_write(fd, b"HELLO_RENAME_POSIX".as_ptr(), 18);
            let _ = portix_rt::syscall::sys_close(fd);
        }
        let ren_res = portix_rt::rename(src_path, dst_path);
        let src_access = portix_rt::access(src_path, portix_rt::F_OK);
        let dst_access = portix_rt::access(dst_path, portix_rt::F_OK);
        
        let mut read_buf = [0u8; 32];
        let mut read_bytes = 0;
        let rfd = portix_rt::syscall::sys_open(b"/tmp/rename_dst.txt\0".as_ptr(), 0) as i32;
        if rfd >= 0 {
            read_bytes = portix_rt::syscall::sys_read(rfd, read_buf.as_mut_ptr(), 32);
            let _ = portix_rt::syscall::sys_close(rfd);
        }
        let _ = portix_rt::unlink(dst_path);

        let matches = read_bytes == 18 && &read_buf[..18] == b"HELLO_RENAME_POSIX";
        if ren_res.is_ok() && src_access.is_err() && dst_access.is_ok() && matches {
            println!("[TEST 105] sys_rename file lifecycle verified: src moved to dst with data intact");
        } else {
            println!("[TEST 105] sys_rename failed: ren={:?} src_acc={:?} dst_acc={:?} match={}", ren_res, src_access, dst_access, matches);
        }
    }

    // 102. sys_rename Overwrite Existing Destination
    {
        let src = "/tmp/ren_a.txt";
        let dst = "/tmp/ren_b.txt";
        let fda = portix_rt::syscall::sys_open(b"/tmp/ren_a.txt\0".as_ptr(), 0x0042) as i32;
        if fda >= 0 {
            let _ = portix_rt::syscall::sys_write(fda, b"NEW_DATA".as_ptr(), 8);
            let _ = portix_rt::syscall::sys_close(fda);
        }
        let fdb = portix_rt::syscall::sys_open(b"/tmp/ren_b.txt\0".as_ptr(), 0x0042) as i32;
        if fdb >= 0 {
            let _ = portix_rt::syscall::sys_write(fdb, b"OLD_DATA".as_ptr(), 8);
            let _ = portix_rt::syscall::sys_close(fdb);
        }
        let ren_res = portix_rt::rename(src, dst);
        let mut buf = [0u8; 16];
        let rfd = portix_rt::syscall::sys_open(b"/tmp/ren_b.txt\0".as_ptr(), 0) as i32;
        let mut n = 0;
        if rfd >= 0 {
            n = portix_rt::syscall::sys_read(rfd, buf.as_mut_ptr(), 16);
            let _ = portix_rt::syscall::sys_close(rfd);
        }
        let _ = portix_rt::unlink(dst);
        if ren_res.is_ok() && n == 8 && &buf[..8] == b"NEW_DATA" {
            println!("[TEST 106] sys_rename overwriting existing destination verified");
        } else {
            println!("[TEST 106] sys_rename overwrite failed: res={:?} n={} data={:?}", ren_res, n, &buf[..n.max(0) as usize]);
        }
    }

    // 103. sys_rename Non-Existent Source (ENOENT)
    {
        let ret = portix_rt::rename("/tmp/ghost_source_99.bin", "/tmp/ghost_dest_99.bin");
        if ret.is_err() {
            println!("[TEST 107] sys_rename non-existent source safely rejected (ENOENT)");
        } else {
            println!("[TEST 107] sys_rename non-existent source unexpectedly succeeded: {:?}", ret);
        }
    }

    // 104. sys_rename Null Pointer Security (EFAULT)
    {
        let ret = portix_rt::syscall::sys_rename(core::ptr::null(), core::ptr::null());
        if ret == -14 {
            println!("[TEST 108] sys_rename null pointers safely rejected with EFAULT");
        } else {
            println!("[TEST 108] sys_rename null pointers returned: {}", ret);
        }
    }

    // 105. sys_seteuid Effective Identity Transition & Security Check
    {
        let bad_euid = portix_rt::seteuid(2001);
        let ok_euid = portix_rt::seteuid(1001);
        let cur_euid = portix_rt::geteuid();
        let cur_uid = portix_rt::getuid();
        if bad_euid.is_err() && ok_euid.is_ok() && cur_euid == 1001 && cur_uid == 1001 {
            println!("[TEST 109] sys_seteuid unprivileged privilege escalation rejected and identity reasserted");
        } else {
            println!("[TEST 109] sys_seteuid failed: bad={:?} ok={:?} euid={} uid={}", bad_euid, ok_euid, cur_euid, cur_uid);
        }
    }

    // 106. sys_setegid Effective Identity Transition & Security Check
    {
        let bad_egid = portix_rt::setegid(2002);
        let ok_egid = portix_rt::setegid(1002);
        let cur_egid = portix_rt::getegid();
        let cur_gid = portix_rt::getgid();
        if bad_egid.is_err() && ok_egid.is_ok() && cur_egid == 1002 && cur_gid == 1002 {
            println!("[TEST 110] sys_setegid unprivileged privilege escalation rejected and identity reasserted");
        } else {
            println!("[TEST 110] sys_setegid failed: bad={:?} ok={:?} egid={} gid={}", bad_egid, ok_egid, cur_egid, cur_gid);
        }
    }

    // 107. sys_pipe2 Flag 0 Creation & Communication
    {
        let pipe_res = portix_rt::pipe2(0);
        if let Ok((rfd, wfd)) = pipe_res {
            let msg = b"PIPE2_TEST_DATA!";
            let nw = portix_rt::syscall::sys_write(wfd, msg.as_ptr(), 16);
            let mut buf = [0u8; 16];
            let nr = portix_rt::syscall::sys_read(rfd, buf.as_mut_ptr(), 16);
            let _ = portix_rt::syscall::sys_close(rfd);
            let _ = portix_rt::syscall::sys_close(wfd);
            if nw == 16 && nr == 16 && &buf == msg {
                println!("[TEST 111] sys_pipe2 flags=0 pipeline creation and data stream verified");
            } else {
                println!("[TEST 111] sys_pipe2 data mismatch: nw={} nr={}", nw, nr);
            }
        } else {
            println!("[TEST 111] sys_pipe2 creation failed: {:?}", pipe_res);
        }
    }

    // 108. sys_pipe2 O_CLOEXEC Descriptor Flag Setting
    {
        let pipe_res = portix_rt::pipe2(portix_rt::O_CLOEXEC);
        if let Ok((rfd, wfd)) = pipe_res {
            let fl_r = portix_rt::syscall::sys_fcntl(rfd, 1, 0); // F_GETFD
            let fl_w = portix_rt::syscall::sys_fcntl(wfd, 1, 0); // F_GETFD
            let _ = portix_rt::syscall::sys_close(rfd);
            let _ = portix_rt::syscall::sys_close(wfd);
            if fl_r == 1 && fl_w == 1 {
                println!("[TEST 112] sys_pipe2 O_CLOEXEC descriptor flag propagation verified: rfd=1 wfd=1");
            } else {
                println!("[TEST 112] sys_pipe2 O_CLOEXEC flags failed: fl_r={} fl_w={}", fl_r, fl_w);
            }
        } else {
            println!("[TEST 112] sys_pipe2 O_CLOEXEC creation failed: {:?}", pipe_res);
        }
    }

    // 109. sys_pipe2 Invalid Flags Rejection (EINVAL)
    {
        let mut fds = [0i32; 2];
        let ret = portix_rt::syscall::sys_pipe2(fds.as_mut_ptr(), 0x12345678);
        if ret == -22 {
            println!("[TEST 113] sys_pipe2 invalid flags safely rejected (EINVAL)");
        } else {
            println!("[TEST 113] sys_pipe2 invalid flags returned: {}", ret);
        }
    }

    // 110. sys_pipe2 Null Pointer Security (EFAULT)
    {
        let ret = portix_rt::syscall::sys_pipe2(core::ptr::null_mut(), 0);
        if ret == -14 {
            println!("[TEST 114] sys_pipe2 null pointer safely rejected with EFAULT");
        } else {
            println!("[TEST 114] sys_pipe2 null pointer returned: {}", ret);
        }
    }

    // 111. sys_nanosleep Monotonic Progression
    {
        let t1 = portix_rt::syscall::sys_uptime();
        let req = portix_rt::syscall::Timespec {
            tv_sec: 0,
            tv_nsec: 30_000_000, // 30 ms = 3 ticks
        };
        let mut rem = portix_rt::syscall::Timespec::default();
        let sleep_res = portix_rt::nanosleep(&req, Some(&mut rem));
        let t2 = portix_rt::syscall::sys_uptime();
        if sleep_res.is_ok() && t2 >= t1 + 2 {
            println!("[TEST 115] sys_nanosleep elapsed monotonic duration verified: t1={} t2={} delta={}", t1, t2, t2 - t1);
        } else {
            println!("[TEST 115] sys_nanosleep failed: res={:?} t1={} t2={}", sleep_res, t1, t2);
        }
    }

    // 112. sys_nanosleep Parameter Bounds Validation (EINVAL)
    {
        let bad_req1 = portix_rt::syscall::Timespec { tv_sec: 0, tv_nsec: 1_500_000_000 };
        let bad_req2 = portix_rt::syscall::Timespec { tv_sec: 0, tv_nsec: -1 };
        let r1 = portix_rt::nanosleep(&bad_req1, None);
        let r2 = portix_rt::nanosleep(&bad_req2, None);
        if r1.is_err() && r2.is_err() {
            println!("[TEST 116] sys_nanosleep invalid nanosecond bounds safely rejected (EINVAL)");
        } else {
            println!("[TEST 116] sys_nanosleep invalid bounds failed: r1={:?} r2={:?}", r1, r2);
        }
    }

    // 113. sys_nanosleep Null Pointer Security (EFAULT)
    {
        let ret = portix_rt::syscall::sys_nanosleep(core::ptr::null(), core::ptr::null_mut());
        if ret == -14 {
            println!("[TEST 117] sys_nanosleep null pointer safely rejected with EFAULT");
        } else {
            println!("[TEST 117] sys_nanosleep null pointer returned: {}", ret);
        }
    }

    // 114. Kernel Mailbox IPC Point-to-Point Typed Messaging
    {
        let parent_pid = portix_rt::syscall::sys_getpid();
        let cpid = portix_rt::fork();
        if cpid == 0 {
            let msg_res = portix_rt::recv_message();
            let mut ok = false;
            if let Ok(msg) = msg_res {
                if msg.src_pid == parent_pid && msg.msg_type == 0x42 && &msg.data[..8] == &[0x11, 0x22, 0x33, 0x44, 0x55, 0x66, 0x77, 0x88] {
                    ok = true;
                }
            }
            portix_rt::exit(if ok { 0 } else { 1 });
        } else if cpid > 0 {
            let payload: [u8; 8] = [0x11, 0x22, 0x33, 0x44, 0x55, 0x66, 0x77, 0x88];
            let send_res = portix_rt::send_message(cpid as u64, 0x42, &payload);
            let mut status = -1;
            let reaped = portix_rt::waitpid(cpid as i32, &mut status, 0);
            if send_res.is_ok() && reaped == cpid && status == 0 {
                println!("[TEST 118] Kernel Mailbox IPC typed point-to-point transfer verified");
            } else {
                println!("[TEST 118] Kernel Mailbox IPC failed: send={:?} reaped={} status={}", send_res, reaped, status);
            }
        } else {
            println!("[TEST 118] fork failed");
        }
    }

    // 115. Kernel Mailbox IPC Non-Blocking (IPC_NOWAIT)
    {
        let non_block_res = portix_rt::try_recv_message();
        if non_block_res == Ok(None) {
            println!("[TEST 119] Kernel Mailbox IPC non-blocking receive on empty queue returned Ok(None)");
        } else {
            println!("[TEST 119] Kernel Mailbox IPC non-blocking unexpected result: {:?}", non_block_res);
        }
    }

    // 116. Kernel Mailbox IPC Non-Existent Destination Rejection
    {
        let bad_send = portix_rt::send_message(99999, 1, &[1, 2, 3]);
        if bad_send.is_err() {
            println!("[TEST 120] Kernel Mailbox IPC non-existent destination safely rejected (-1)");
        } else {
            println!("[TEST 120] Kernel Mailbox IPC non-existent destination unexpectedly succeeded");
        }
    }

    // 117. File Lseek Past EOF and Sparse Zero Gap Writing
    {
        let path = b"/tmp/sparse_test.bin\0";
        let fd = portix_rt::syscall::sys_open(path.as_ptr(), 0x0042) as i32; // O_RDWR | O_CREAT
        if fd >= 0 {
            let h1 = [0xAAu8, 0xBBu8, 0xCCu8, 0xDDu8];
            let _ = portix_rt::syscall::sys_write(fd, h1.as_ptr(), 4);
            let _ = portix_rt::syscall::sys_lseek(fd, 16, 0);
            let h2 = [0x11u8, 0x22u8, 0x33u8, 0x44u8];
            let _ = portix_rt::syscall::sys_write(fd, h2.as_ptr(), 4);
            let _ = portix_rt::syscall::sys_lseek(fd, 0, 0);
            let mut full_buf = [0xFFu8; 20];
            let nr = portix_rt::syscall::sys_read(fd, full_buf.as_mut_ptr(), 20);
            let _ = portix_rt::syscall::sys_close(fd);
            let _ = portix_rt::unlink("/tmp/sparse_test.bin");

            let head_ok = &full_buf[..4] == &h1;
            let gap_ok = full_buf[4..16].iter().all(|&b| b == 0);
            let tail_ok = &full_buf[16..20] == &h2;

            if nr == 20 && head_ok && gap_ok && tail_ok {
                println!("[TEST 121] File lseek past EOF and zero-filled sparse gap verified (20 bytes)");
            } else {
                println!("[TEST 121] Sparse gap failed: nr={} head={} gap={} tail={}", nr, head_ok, gap_ok, tail_ok);
            }
        } else {
            println!("[TEST 121] open failed: fd={}", fd);
        }
    }

    // 118. Descriptor Table Exhaustion & Clean Recovery
    {
        let mut opened_fds = [0i32; 64];
        let mut count = 0;
        for _ in 0..64 {
            let fd = portix_rt::syscall::sys_open(b"/dev/null\0".as_ptr(), 0) as i32;
            if fd >= 0 {
                opened_fds[count] = fd;
                count += 1;
            } else {
                break;
            }
        }
        let over_fd = portix_rt::syscall::sys_open(b"/dev/null\0".as_ptr(), 0) as i32;
        for i in 0..count {
            let _ = portix_rt::syscall::sys_close(opened_fds[i]);
        }
        let recovery_fd = portix_rt::syscall::sys_open(b"/dev/null\0".as_ptr(), 0) as i32;
        if recovery_fd >= 0 {
            let _ = portix_rt::syscall::sys_close(recovery_fd);
        }
        if over_fd == -24 && recovery_fd >= 0 { // -EMFILE al agotar la tabla
            println!("[TEST 122] Descriptor table capacity bounds and post-exhaustion recovery verified (opened={})", count);
        } else {
            println!("[TEST 122] Descriptor table exhaustion failed: over={} recovery={}", over_fd, recovery_fd);
        }
    }

    // 119. sys_getpgrp() and sys_getpgid(0) Consistency
    {
        let pg1 = portix_rt::getpgrp();
        let pg2 = portix_rt::getpgid(0);
        if pg1 > 0 && pg2 == Ok(pg1) {
            println!("[TEST 123] sys_getpgrp() and sys_getpgid(0) consistency verified: pgid={}", pg1);
        } else {
            println!("[TEST 123] getpgrp failed: pg1={} pg2={:?}", pg1, pg2);
        }
    }

    // 120. Child setpgid(0, 0) Process Group Leader Transition
    {
        let pid = portix_rt::fork();
        if pid == 0 {
            let my_pid = portix_rt::getpid();
            let orig_pg = portix_rt::getpgrp();
            let set_res = portix_rt::setpgid(0, 0);
            let new_pg = portix_rt::getpgrp();
            if set_res.is_ok() && new_pg == my_pid && new_pg != orig_pg {
                portix_rt::exit(42);
            } else {
                portix_rt::exit(1);
            }
        } else if pid > 0 {
            let mut status = 0;
            let reaped = portix_rt::waitpid(pid as i32, &mut status, 0);
            if reaped == pid as i64 && portix_rt::wexitstatus(status) == 42 {
                println!("[TEST 124] Child setpgid(0, 0) group leader transition verified");
            } else {
                println!("[TEST 124] setpgid failed: reaped={} status={}", reaped, status);
            }
        } else {
            println!("[TEST 124] fork failed");
        }
    }

    // 121. sys_getpgid Non-Existent Process Rejection (ESRCH)
    {
        let res = portix_rt::getpgid(99999);
        if res == Err(-3) {
            println!("[TEST 125] sys_getpgid on non-existent PID safely returns -ESRCH");
        } else {
            println!("[TEST 125] getpgid non-existent returned: {:?}", res);
        }
    }

    // 122. sys_getsid(0) Session ID Query
    {
        let sid = portix_rt::getsid(0);
        if let Ok(s) = sid {
            if s > 0 {
                println!("[TEST 126] sys_getsid(0) caller session query verified: sid={}", s);
            } else {
                println!("[TEST 126] getsid invalid sid={}", s);
            }
        } else {
            println!("[TEST 126] getsid failed: {:?}", sid);
        }
    }

    // 123. sys_getsid Non-Existent Process Rejection (ESRCH)
    {
        let res = portix_rt::getsid(99999);
        if res == Err(-3) {
            println!("[TEST 127] sys_getsid on non-existent PID safely returns -ESRCH");
        } else {
            println!("[TEST 127] getsid non-existent returned: {:?}", res);
        }
    }

    // 124. sys_setsid Group Leader Security Rejection (EPERM)
    {
        let my_pid = portix_rt::getpid();
        let my_pg = portix_rt::getpgrp();
        if my_pid == my_pg {
            let res = portix_rt::setsid();
            if res == Err(-1) {
                println!("[TEST 128] sys_setsid() group leader rejection verified (EPERM)");
            } else {
                println!("[TEST 128] setsid on group leader returned: {:?}", res);
            }
        } else {
            println!("[TEST 128] skipped group leader check: pid={} pg={}", my_pid, my_pg);
        }
    }

    // 125. sys_umask Mode Masking Lifecycle
    {
        let old1 = portix_rt::umask(0o077);
        let old2 = portix_rt::umask(0o022);
        if old1 == 0o022 && old2 == 0o077 {
            println!("[TEST 129] sys_umask lifecycle verified: old1=0o{:o} old2=0o{:o}", old1, old2);
        } else {
            println!("[TEST 129] umask failed: old1=0o{:o} old2=0o{:o}", old1, old2);
        }
    }

    // 126. sys_kill(0, 0) Process Group Null Signal Check
    {
        let res = portix_rt::syscall::sys_kill(0, 0);
        if res == 0 {
            println!("[TEST 130] sys_kill(0, 0) process group existence check verified");
        } else {
            println!("[TEST 130] sys_kill(0, 0) failed: {}", res);
        }
    }

    // 127. sys_kill(-pgid, 0) Targeted Process Group Null Signal Check
    {
        let my_pg = portix_rt::getpgrp() as i32;
        let res = portix_rt::syscall::sys_kill(-my_pg, 0);
        if res == 0 {
            println!("[TEST 131] sys_kill(-pgid, 0) targeted group check verified: pgid={}", my_pg);
        } else {
            println!("[TEST 131] sys_kill(-pgid, 0) failed: res={}", res);
        }
    }

    // 128. sys_kill(-99999, 0) Non-Existent Process Group Rejection (ESRCH)
    {
        let res = portix_rt::syscall::sys_kill(-99999, 0);
        if res < 0 {
            println!("[TEST 132] sys_kill on non-existent negative PGID safely rejected (ESRCH)");
        } else {
            println!("[TEST 132] sys_kill negative PGID failed: res={}", res);
        }
    }

    // 129. sys_poll Negative File Descriptor Ignored
    {
        let mut pfd = [portix_rt::syscall::PollFd {
            fd: -1,
            events: portix_rt::syscall::POLLIN | portix_rt::syscall::POLLOUT,
            revents: 0x55,
        }];
        let res = portix_rt::poll(&mut pfd, 0);
        if res == Ok(0) && pfd[0].revents == 0 {
            println!("[TEST 133] sys_poll with negative fd correctly ignored and revents zeroed");
        } else {
            println!("[TEST 133] sys_poll negative fd failed: res={:?} revents=0x{:x}", res, pfd[0].revents);
        }
    }

    // 130. sys_poll Invalid/Closed File Descriptor Returns POLLNVAL
    {
        let mut pfd = [portix_rt::syscall::PollFd {
            fd: 31,
            events: portix_rt::syscall::POLLIN,
            revents: 0,
        }];
        let res = portix_rt::poll(&mut pfd, 0);
        if res == Ok(1) && (pfd[0].revents & portix_rt::syscall::POLLNVAL != 0) {
            println!("[TEST 134] sys_poll invalid/closed fd returns POLLNVAL");
        } else {
            println!("[TEST 134] sys_poll invalid fd failed: res={:?} revents=0x{:x}", res, pfd[0].revents);
        }
    }

    // 131. sys_poll STDOUT Immediate POLLOUT Readiness
    {
        let mut pfd = [portix_rt::syscall::PollFd {
            fd: 1,
            events: portix_rt::syscall::POLLOUT,
            revents: 0,
        }];
        let res = portix_rt::poll(&mut pfd, 0);
        if res == Ok(1) && (pfd[0].revents & portix_rt::syscall::POLLOUT != 0) {
            println!("[TEST 135] sys_poll STDOUT immediately ready for POLLOUT");
        } else {
            println!("[TEST 135] sys_poll STDOUT failed: res={:?} revents=0x{:x}", res, pfd[0].revents);
        }
    }

    // 132. sys_poll Pipe Empty vs Writer Readiness
    {
        if let Ok((r_fd, w_fd)) = portix_rt::pipe() {
            let mut pfds = [
                portix_rt::syscall::PollFd { fd: r_fd, events: portix_rt::syscall::POLLIN, revents: 0 },
                portix_rt::syscall::PollFd { fd: w_fd, events: portix_rt::syscall::POLLOUT, revents: 0 },
            ];
            let res = portix_rt::poll(&mut pfds, 0);
            let r_ok = pfds[0].revents == 0;
            let w_ok = (pfds[1].revents & portix_rt::syscall::POLLOUT) != 0;
            let _ = portix_rt::syscall::sys_close(r_fd);
            let _ = portix_rt::syscall::sys_close(w_fd);

            if res == Ok(1) && r_ok && w_ok {
                println!("[TEST 136] sys_poll pipe empty reader has no POLLIN, writer has POLLOUT");
            } else {
                println!("[TEST 136] poll pipe failed: res={:?} r_ok={} w_ok={}", res, r_ok, w_ok);
            }
        } else {
            println!("[TEST 136] pipe failed");
        }
    }

    // 133. sys_poll Pipe Data Available Triggers POLLIN
    {
        if let Ok((r_fd, w_fd)) = portix_rt::pipe() {
            let data = [42u8];
            let _ = portix_rt::syscall::sys_write(w_fd, data.as_ptr(), 1);
            let mut pfd = [portix_rt::syscall::PollFd {
                fd: r_fd,
                events: portix_rt::syscall::POLLIN,
                revents: 0,
            }];
            let res = portix_rt::poll(&mut pfd, 0);
            let in_ok = (pfd[0].revents & portix_rt::syscall::POLLIN) != 0;
            let _ = portix_rt::syscall::sys_close(r_fd);
            let _ = portix_rt::syscall::sys_close(w_fd);

            if res == Ok(1) && in_ok {
                println!("[TEST 137] sys_poll pipe with data triggers POLLIN");
            } else {
                println!("[TEST 137] poll pipe data failed: res={:?} in_ok={}", res, in_ok);
            }
        } else {
            println!("[TEST 137] pipe failed");
        }
    }

    // 134. sys_poll Closed Writer Triggers POLLHUP on Reader
    {
        if let Ok((r_fd, w_fd)) = portix_rt::pipe() {
            let _ = portix_rt::syscall::sys_close(w_fd);
            let mut pfd = [portix_rt::syscall::PollFd {
                fd: r_fd,
                events: portix_rt::syscall::POLLIN,
                revents: 0,
            }];
            let res = portix_rt::poll(&mut pfd, 0);
            let hup_ok = (pfd[0].revents & portix_rt::syscall::POLLHUP) != 0;
            let _ = portix_rt::syscall::sys_close(r_fd);

            if res == Ok(1) && hup_ok {
                println!("[TEST 138] sys_poll closed writer triggers POLLHUP on reader");
            } else {
                println!("[TEST 138] poll closed writer failed: res={:?} hup_ok={}", res, hup_ok);
            }
        } else {
            println!("[TEST 138] pipe failed");
        }
    }

    // 135. sys_poll Zero Timeout Immediate Non-Blocking Return
    {
        let mut pfds = [
            portix_rt::syscall::PollFd { fd: 1, events: portix_rt::syscall::POLLOUT, revents: 0 },
            portix_rt::syscall::PollFd { fd: 2, events: portix_rt::syscall::POLLOUT, revents: 0 },
        ];
        let res = portix_rt::poll(&mut pfds, 0);
        if res == Ok(2) {
            println!("[TEST 139] sys_poll zero timeout immediate return with count=2");
        } else {
            println!("[TEST 139] poll timeout 0 failed: res={:?}", res);
        }
    }

    // 136. sys_poll Timeout Duration Expiration
    {
        let t1 = portix_rt::uptime();
        let mut pfds = [
            portix_rt::syscall::PollFd { fd: -1, events: 0, revents: 0 },
        ];
        let res = portix_rt::poll(&mut pfds, 20);
        let t2 = portix_rt::uptime();
        if res == Ok(0) && t2 >= t1 {
            println!("[TEST 140] sys_poll timeout duration elapsed returning count=0");
        } else {
            println!("[TEST 140] poll timeout elapsed failed: res={:?} t1={} t2={}", res, t1, t2);
        }
    }

    // 137. sys_poll Null Pointer Security (EFAULT)
    {
        let res = portix_rt::syscall::sys_poll(core::ptr::null_mut(), 1, 0);
        if res == -14 {
            println!("[TEST 141] sys_poll null pointer safely returns -EFAULT (-14)");
        } else {
            println!("[TEST 141] poll null failed: res={}", res);
        }
    }

    // 138. sys_clock_gettime(CLOCK_REALTIME) Epoch Timestamp
    {
        let mut ts = portix_rt::syscall::Timespec::default();
        let res = portix_rt::clock_gettime(portix_rt::syscall::CLOCK_REALTIME, &mut ts);
        if res.is_ok() && ts.tv_sec > 1700000000 && ts.tv_nsec < 1_000_000_000 {
            println!("[TEST 142] sys_clock_gettime(CLOCK_REALTIME) verified: sec={} nsec={}", ts.tv_sec, ts.tv_nsec);
        } else {
            println!("[TEST 142] clock_gettime realtime failed: res={:?} ts={:?}", res, ts);
        }
    }

    // 139. sys_clock_gettime(CLOCK_MONOTONIC) Monotonic Progression
    {
        let mut ts1 = portix_rt::syscall::Timespec::default();
        let mut ts2 = portix_rt::syscall::Timespec::default();
        let r1 = portix_rt::clock_gettime(portix_rt::syscall::CLOCK_MONOTONIC, &mut ts1);
        let _ = portix_rt::sleep(1);
        let r2 = portix_rt::clock_gettime(portix_rt::syscall::CLOCK_MONOTONIC, &mut ts2);
        let mono_ok = ts2.tv_sec > ts1.tv_sec || (ts2.tv_sec == ts1.tv_sec && ts2.tv_nsec >= ts1.tv_nsec);
        if r1.is_ok() && r2.is_ok() && mono_ok {
            println!("[TEST 143] sys_clock_gettime(CLOCK_MONOTONIC) monotonic advancement verified");
        } else {
            println!("[TEST 143] clock monotonic failed: r1={:?} r2={:?} ts1={:?} ts2={:?}", r1, r2, ts1, ts2);
        }
    }

    // 140. sys_clock_gettime(CLOCK_PROCESS_CPUTIME_ID) CPU Time Measurement
    {
        let mut ts = portix_rt::syscall::Timespec::default();
        let res = portix_rt::clock_gettime(portix_rt::syscall::CLOCK_PROCESS_CPUTIME_ID, &mut ts);
        if res.is_ok() && ts.tv_sec >= 0 && ts.tv_nsec >= 0 {
            println!("[TEST 144] sys_clock_gettime(CLOCK_PROCESS_CPUTIME_ID) verified: sec={} nsec={}", ts.tv_sec, ts.tv_nsec);
        } else {
            println!("[TEST 144] clock cputime failed: res={:?} ts={:?}", res, ts);
        }
    }

    // 141. sys_clock_gettime Invalid Clock ID Rejection (EINVAL)
    {
        let mut ts = portix_rt::syscall::Timespec::default();
        let res = portix_rt::clock_gettime(999, &mut ts);
        if res == Err(-22) {
            println!("[TEST 145] sys_clock_gettime invalid clock ID safely rejected (-EINVAL)");
        } else {
            println!("[TEST 145] clock invalid ID failed: res={:?}", res);
        }
    }

    // 142. sys_clock_gettime Null Pointer Security (EFAULT)
    {
        let res = portix_rt::syscall::sys_clock_gettime(portix_rt::syscall::CLOCK_REALTIME, core::ptr::null_mut());
        if res == -14 {
            println!("[TEST 146] sys_clock_gettime null pointer safely returns -EFAULT (-14)");
        } else {
            println!("[TEST 146] clock null pointer failed: res={}", res);
        }
    }

    // 143. sys_clock_getres de CLOCK_MONOTONIC. [2.2.0] El reloj se interpola con el TSC dentro
    // de cada tick del PIT: la resolucion es 1 ns, como Linux con hrtimers (antes, 10 ms).
    {
        let mut res_ts = portix_rt::syscall::Timespec::default();
        let res = portix_rt::clock_getres(portix_rt::syscall::CLOCK_MONOTONIC, &mut res_ts);
        if res.is_ok() && res_ts.tv_sec == 0 && res_ts.tv_nsec == 1 {
            println!("[TEST 147] sys_clock_getres de CLOCK_MONOTONIC da 1 ns (reloj interpolado con el TSC)");
        } else {
            println!("[TEST 147] clock_getres failed: res={:?} res_ts={:?}", res, res_ts);
        }
    }

    // 144. sys_clock_getres Invalid Clock ID Rejection (EINVAL)
    {
        let mut res_ts = portix_rt::syscall::Timespec::default();
        let res = portix_rt::clock_getres(999, &mut res_ts);
        if res == Err(-22) {
            println!("[TEST 148] sys_clock_getres invalid clock ID safely rejected (-EINVAL)");
        } else {
            println!("[TEST 148] clock_getres invalid ID failed: res={:?}", res);
        }
    }

    // 145. sys_statvfs Filesystem Metrics Query
    {
        let mut st = portix_rt::syscall::Statvfs::default();
        let res = portix_rt::statvfs("/", &mut st);
        if res.is_ok() && st.f_bsize == 4096 && st.f_blocks > 0 && st.f_bfree > 0 {
            println!("[TEST 149] sys_statvfs('/') metrics verified: bsize={} blocks={} free={}", st.f_bsize, st.f_blocks, st.f_bfree);
        } else {
            println!("[TEST 149] statvfs failed: res={:?} st={:?}", res, st);
        }
    }

    // 146. sys_statvfs Non-Existent Path Rejection (ENOENT)
    {
        let mut st = portix_rt::syscall::Statvfs::default();
        let res = portix_rt::statvfs("/path/does/not/exist_12345", &mut st);
        if res == Err(-2) {
            println!("[TEST 150] sys_statvfs non-existent path safely returns -ENOENT (-2)");
        } else {
            println!("[TEST 150] statvfs non-existent failed: res={:?}", res);
        }
    }

    // 147. sys_statvfs Null Pointer Security (EFAULT)
    {
        let res = portix_rt::syscall::sys_statvfs(b"/\0".as_ptr(), core::ptr::null_mut());
        if res == -14 {
            println!("[TEST 151] sys_statvfs null pointer safely returns -EFAULT (-14)");
        } else {
            println!("[TEST 151] statvfs null pointer failed: res={}", res);
        }
    }

    // 148. POSIX waitpid(0, ...) Reaps Child in Same Process Group
    {
        let pid = portix_rt::fork();
        if pid == 0 {
            portix_rt::exit(77);
        } else if pid > 0 {
            let mut status = 0;
            let reaped = portix_rt::waitpid(0, &mut status, 0);
            if reaped == pid as i64 && portix_rt::wexitstatus(status) == 77 {
                println!("[TEST 152] POSIX waitpid(0) reaps child in caller process group verified");
            } else {
                println!("[TEST 152] waitpid(0) failed: reaped={} status={}", reaped, status);
            }
        } else {
            println!("[TEST 152] fork failed");
        }
    }

    // 149. POSIX waitpid(-pgid, ...) Reaps Child in Specified Process Group
    {
        let my_pg = portix_rt::getpgrp() as i32;
        let pid = portix_rt::fork();
        if pid == 0 {
            portix_rt::exit(88);
        } else if pid > 0 {
            let mut status = 0;
            let reaped = portix_rt::waitpid(-my_pg, &mut status, 0);
            if reaped == pid as i64 && portix_rt::wexitstatus(status) == 88 {
                println!("[TEST 153] POSIX waitpid(-pgid) reaps child in specific group verified");
            } else {
                println!("[TEST 153] waitpid(-pgid) failed: reaped={} status={}", reaped, status);
            }
        } else {
            println!("[TEST 153] fork failed");
        }
    }
}
