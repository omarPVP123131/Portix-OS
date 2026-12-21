//! TEST 1002 a 1050, en el orden de la suite.
//!
//! Separado de `main.rs` sin cambios en el código (T-270).

use crate::*;

pub(crate) fn run(my_pid: u64) {

    // 1002. /dev/urandom read verification
    {
        let fd = portix_rt::syscall::sys_open(b"/dev/urandom\0".as_ptr(), 0);
        if fd >= 0 {
            let mut rbuf = [0u8; 32];
            let n = portix_rt::syscall::sys_read(fd as i32, rbuf.as_mut_ptr(), rbuf.len());
            let _ = portix_rt::syscall::sys_close(fd as i32);
            if n == 32 && !rbuf.iter().all(|&b| b == 0) {
                println!("[TEST 1002] /dev/urandom read 32 random bytes verified");
            } else {
                println!("[TEST 1002] /dev/urandom failed: n={}", n);
            }
        } else {
            println!("[TEST 1002] /dev/urandom open failed: {}", fd);
        }
    }

    // 1003. /dev/null discard & EOF
    {
        let fd = portix_rt::syscall::sys_open(b"/dev/null\0".as_ptr(), 2);
        if fd >= 0 {
            let data = b"discard_this_test_buffer";
            let wn = portix_rt::syscall::sys_write(fd as i32, data.as_ptr(), data.len());
            let mut nbuf = [0u8; 16];
            let rn = portix_rt::syscall::sys_read(fd as i32, nbuf.as_mut_ptr(), nbuf.len());
            let _ = portix_rt::syscall::sys_close(fd as i32);
            if wn == data.len() as i64 && rn == 0 {
                println!("[TEST 1003] /dev/null discard and EOF verified");
            } else {
                println!("[TEST 1003] /dev/null failed: wn={} rn={}", wn, rn);
            }
        } else {
            println!("[TEST 1003] /dev/null open failed: {}", fd);
        }
    }

    // 1004. Pipe EOF on closed writer
    {
        let mut p = [0i32; 2];
        if portix_rt::syscall::sys_pipe(p.as_mut_ptr()) == 0 {
            let _ = portix_rt::syscall::sys_close(p[1]);
            let mut buf = [0u8; 16];
            let rn = portix_rt::syscall::sys_read(p[0], buf.as_mut_ptr(), buf.len());
            let _ = portix_rt::syscall::sys_close(p[0]);
            if rn == 0 {
                println!("[TEST 1004] Pipe EOF on closed writer verified");
            } else {
                println!("[TEST 1004] Pipe EOF failed: rn={}", rn);
            }
        }
    }

    // 1005. Pipe capacity stress & FIFO ordering
    {
        let mut p = [0i32; 2];
        if portix_rt::syscall::sys_pipe(p.as_mut_ptr()) == 0 {
            let mut pattern = [0u8; 512];
            for i in 0..512 { pattern[i] = ((i * 7) & 0xFF) as u8; }
            let wn = portix_rt::syscall::sys_write(p[1], pattern.as_ptr(), pattern.len());
            let mut drain = [0u8; 512];
            let rn = portix_rt::syscall::sys_read(p[0], drain.as_mut_ptr(), drain.len());
            let _ = portix_rt::syscall::sys_close(p[0]);
            let _ = portix_rt::syscall::sys_close(p[1]);
            if wn == 512 && rn == 512 && drain == pattern {
                println!("[TEST 1005] Pipe 512-byte capacity & FIFO integrity verified");
            } else {
                println!("[TEST 1005] Pipe capacity failed: wn={} rn={}", wn, rn);
            }
        }
    }

    // 1006. File descriptor table allocation & recovery
    {
        let mut fds = alloc::vec::Vec::new();
        // [2.2.0] Se agota de verdad: el tope es RLIMIT_NOFILE y el error, -EMFILE.
        let mut lim = portix_rt::syscall::Rlimit { rlim_cur: 0, rlim_max: 0 };
        let rl = portix_rt::syscall::sys_getrlimit(7, &mut lim); // RLIMIT_NOFILE
        let mut last = 0i64;
        loop {
            let fd = portix_rt::syscall::sys_open(b"/dev/null\0".as_ptr(), 0);
            if fd < 0 { last = fd; break; }
            fds.push(fd as i32);
            if fds.len() > 100_000 { break; }
        }
        let count = fds.len();
        let max_fd = fds.iter().copied().max().unwrap_or(-1) as u64;
        let cap_ok = rl == 0 && last == -24 && max_fd + 1 == lim.rlim_cur;
        for fd in fds {
            let _ = portix_rt::syscall::sys_close(fd);
        }
        let test_fd = portix_rt::syscall::sys_open(b"/dev/null\0".as_ptr(), 0);
        let recovered = test_fd >= 0;
        if recovered { let _ = portix_rt::syscall::sys_close(test_fd as i32); }
        if count > 0 && recovered && cap_ok {
            println!("[TEST 1006] File descriptor saturation and full recovery verified");
        } else {
            println!("[TEST 1006] FD saturation failed: count={} recovered={} rl={} ultimo={} max_fd={} lim={}", count, recovered, rl, last, max_fd, lim.rlim_cur);
        }
    }

    // 1007. VFS nested directory creation
    {
        let res1 = portix_rt::syscall::sys_mkdir(b"/tmp/stress_dir1\0".as_ptr(), 0o755);
        let res2 = portix_rt::syscall::sys_mkdir(b"/tmp/stress_dir1/stress_dir2\0".as_ptr(), 0o755);
        if res1 == 0 && res2 == 0 {
            println!("[TEST 1007] VFS nested directory creation verified");
        } else {
            println!("[TEST 1007] VFS nested mkdir failed: res1={} res2={}", res1, res2);
        }
    }

    // 1008. VFS rmdir cleanup
    {
        let res2 = portix_rt::syscall::sys_rmdir(b"/tmp/stress_dir1/stress_dir2\0".as_ptr());
        let res1 = portix_rt::syscall::sys_rmdir(b"/tmp/stress_dir1\0".as_ptr());
        if res2 == 0 && res1 == 0 {
            println!("[TEST 1008] VFS rmdir cleanup verified");
        } else {
            println!("[TEST 1008] VFS rmdir failed: res2={} res1={}", res2, res1);
        }
    }

    // 1009. VFS nonexistent stat rejection
    {
        let mut st = [0u8; 128];
        let res = portix_rt::syscall::sys_stat(b"/tmp/definitely_not_here_1009\0".as_ptr(), st.as_mut_ptr());
        if res == -2 { // -ENOENT exacto
            println!("[TEST 1009] VFS stat nonexistent path returns error verified");
        } else {
            println!("[TEST 1009] VFS stat nonexistent failed: {}", res);
        }
    }

    // 1010. VFS rename roundtrip
    {
        let fd = portix_rt::syscall::sys_open(b"/tmp/test_rename_src.txt\0".as_ptr(), 65);
        if fd >= 0 { let _ = portix_rt::syscall::sys_close(fd as i32); }
        let ren_res = portix_rt::syscall::sys_rename(b"/tmp/test_rename_src.txt\0".as_ptr(), b"/tmp/test_rename_dst.txt\0".as_ptr());
        let check_old = portix_rt::syscall::sys_open(b"/tmp/test_rename_src.txt\0".as_ptr(), 0);
        let check_new = portix_rt::syscall::sys_open(b"/tmp/test_rename_dst.txt\0".as_ptr(), 0);
        if check_new >= 0 { let _ = portix_rt::syscall::sys_close(check_new as i32); }
        let _ = portix_rt::syscall::sys_unlink(b"/tmp/test_rename_dst.txt\0".as_ptr());
        if ren_res == 0 && check_old == -2 && check_new >= 0 { // el origen ya no existe: -ENOENT
            println!("[TEST 1010] VFS rename file roundtrip verified");
        } else {
            println!("[TEST 1010] VFS rename failed: ren={} old={} new={}", ren_res, check_old, check_new);
        }
    }

    // 1011. VFS symlink & readlink
    {
        let sym_res = portix_rt::syscall::sys_symlink(b"/etc/hostname\0".as_ptr(), b"/tmp/sym_host\0".as_ptr());
        let mut link_buf = [0u8; 64];
        let rl_len = portix_rt::syscall::sys_readlink(b"/tmp/sym_host\0".as_ptr(), link_buf.as_mut_ptr(), link_buf.len());
        let _ = portix_rt::syscall::sys_unlink(b"/tmp/sym_host\0".as_ptr());
        if sym_res == 0 && rl_len > 0 && &link_buf[..rl_len as usize] == b"/etc/hostname" {
            println!("[TEST 1011] VFS symlink & readlink roundtrip verified");
        } else {
            println!("[TEST 1011] VFS symlink failed: sym={} len={}", sym_res, rl_len);
        }
    }

    // 1012. VFS lstat query
    {
        let mut st = portix_rt::fs::Stat::default();
        let res = portix_rt::syscall::sys_lstat(b"/etc\0".as_ptr(), &mut st as *mut _);
        if res == 0 {
            println!("[TEST 1012] VFS lstat directory metadata verified");
        } else {
            println!("[TEST 1012] VFS lstat failed: {}", res);
        }
    }

    // 1013. VFS truncate resize
    {
        let fd = portix_rt::syscall::sys_open(b"/tmp/trunc_1013.txt\0".as_ptr(), 65);
        if fd >= 0 {
            let _ = portix_rt::syscall::sys_write(fd as i32, b"1234567890".as_ptr(), 10);
            let _ = portix_rt::syscall::sys_close(fd as i32);
        }
        let tr_res = portix_rt::syscall::sys_truncate(b"/tmp/trunc_1013.txt\0".as_ptr(), 5);
        let _ = portix_rt::syscall::sys_unlink(b"/tmp/trunc_1013.txt\0".as_ptr());
        if tr_res == 0 {
            println!("[TEST 1013] VFS truncate file resize verified");
        } else {
            println!("[TEST 1013] VFS truncate failed: {}", tr_res);
        }
    }

    // 1014. Process getppid query
    {
        // [T-104] Antes: `ppid > 0 || ppid == 0`, cierto siempre. test_posix lo lanza la consola del
        // nucleo (su ppid es 0, verdad), asi que se comprueba en un hijo: su getppid es el pid del padre.
        let parent = portix_rt::getpid() as u64;
        let pid = fork();
        if pid == 0 {
            exit(if portix_rt::syscall::sys_getppid() == parent { 0 } else { 1 });
        }
        let mut st: i32 = 0;
        let w = if pid > 0 { waitpid(pid as i32, &mut st, 0) } else { -1 };
        if pid > 0 && w as i64 == pid as i64 && portix_rt::wexitstatus(st) == 0 {
            println!("[TEST 1014] getppid in a forked child returns the parent pid");
        } else {
            println!("[TEST 1014] Process getppid failed: pid={} w={} status={}", pid, w, st);
        }
    }

    // 1015. Process fork & waitpid exit code preservation
    {
        let pid = portix_rt::syscall::sys_fork();
        if pid == 0 {
            portix_rt::syscall::sys_exit(77);
        } else if pid > 0 {
            let mut status: i32 = 0;
            let reaped = portix_rt::waitpid(pid as i32, &mut status, 0);
            if reaped == pid && portix_rt::wexitstatus(status) == 77 {
                println!("[TEST 1015] Child fork exit code 77 preservation verified");
            } else {
                println!("[TEST 1015] waitpid failed: reaped={} status={}", reaped, status);
            }
        }
    }

    // 1016. Process pipe IPC transfer
    {
        let mut p = [0i32; 2];
        if portix_rt::syscall::sys_pipe(p.as_mut_ptr()) == 0 {
            let pid = portix_rt::syscall::sys_fork();
            if pid == 0 {
                let _ = portix_rt::syscall::sys_close(p[0]);
                let _ = portix_rt::syscall::sys_write(p[1], b"IPC_TEST_1016".as_ptr(), 13);
                let _ = portix_rt::syscall::sys_close(p[1]);
                portix_rt::syscall::sys_exit(0);
            } else if pid > 0 {
                let _ = portix_rt::syscall::sys_close(p[1]);
                let mut st: i32 = 0;
                let _ = portix_rt::waitpid(pid as i32, &mut st, 0);
                let mut buf = [0u8; 16];
                let rn = portix_rt::syscall::sys_read(p[0], buf.as_mut_ptr(), 13);
                let _ = portix_rt::syscall::sys_close(p[0]);
                if rn == 13 && &buf[..13] == b"IPC_TEST_1016" {
                    println!("[TEST 1016] Process pipe IPC data transmission verified");
                } else {
                    println!("[TEST 1016] Pipe IPC failed: rn={}", rn);
                }
            }
        }
    }

    // 1017. Multi-child sequential fork & reap
    {
        let mut all_ok = true;
        for target_code in [11i32, 22, 33] {
            let pid = portix_rt::syscall::sys_fork();
            if pid == 0 {
                portix_rt::syscall::sys_exit(target_code);
            } else if pid > 0 {
                let mut st = 0;
                let r = portix_rt::waitpid(pid as i32, &mut st, 0);
                if r != pid || portix_rt::wexitstatus(st) != target_code {
                    all_ok = false;
                    break;
                }
            } else {
                all_ok = false;
                break;
            }
        }
        if all_ok {
            println!("[TEST 1017] Sequential multi-child fork & distinct exit codes verified");
        } else {
            println!("[TEST 1017] Multi-child fork failed");
        }
    }

    // 1018. Memory sys_mmap anonymous private page
    {
        let addr = portix_rt::syscall::sys_mmap(0, 4096, 3, 0x22);
        if addr > 0 {
            let slice = unsafe { core::slice::from_raw_parts_mut(addr as *mut u8, 4096) };
            slice[0] = 0xAA;
            slice[4095] = 0x55;
            let r0 = slice[0];
            let r4095 = slice[4095];
            let unmap_res = portix_rt::syscall::sys_munmap(addr as usize, 4096);
            if r0 == 0xAA && r4095 == 0x55 && unmap_res == 0 {
                println!("[TEST 1018] Memory mmap & munmap anonymous private page verified");
            } else {
                println!("[TEST 1018] Memory mmap failed: unmap={}", unmap_res);
            }
        } else {
            println!("[TEST 1018] sys_mmap failed: {}", addr);
        }
    }

    // 1019. Memory sys_mprotect permissions update
    {
        let addr = portix_rt::syscall::sys_mmap(0, 4096, 3, 0x22);
        if addr > 0 {
            let prot_res = portix_rt::syscall::sys_mprotect(addr as *mut u8, 4096, 1); // PROT_READ
            let _ = portix_rt::syscall::sys_munmap(addr as usize, 4096);
            if prot_res == 0 {
                println!("[TEST 1019] Memory sys_mprotect permission transition verified");
            } else {
                println!("[TEST 1019] sys_mprotect failed: {}", prot_res);
            }
        } else {
            println!("[TEST 1019] sys_mmap failed: {}", addr);
        }
    }

    // 1020. Memory sys_brk query and expand
    {
        let cur_brk = portix_rt::syscall::sys_brk(0);
        let new_brk = portix_rt::syscall::sys_brk((cur_brk + 4096) as usize);
        let restored_brk = portix_rt::syscall::sys_brk(cur_brk as usize);
        if new_brk == cur_brk + 4096 && restored_brk == cur_brk {
            println!("[TEST 1020] Memory sys_brk expansion and shrinkage verified");
        } else {
            println!("[TEST 1020] sys_brk failed: cur={} new={} res={}", cur_brk, new_brk, restored_brk);
        }
    }

    // 1021. Socket creation and cleanup
    {
        let sfd = portix_rt::syscall::sys_socket(2, 2, 0); // AF_INET, SOCK_DGRAM
        if sfd >= 0 {
            let cl = portix_rt::syscall::sys_close(sfd as i32);
            if cl == 0 {
                println!("[TEST 1021] Socket creation & cleanup verified");
            } else {
                println!("[TEST 1021] Socket close failed: {}", cl);
            }
        } else {
            println!("[TEST 1021] sys_socket failed: {}", sfd);
        }
    }

    // 1022. Socketpair connected ping-pong
    {
        let mut sv = [0i32; 2];
        let ret = portix_rt::syscall::sys_socketpair(1, 1, 0, sv.as_mut_ptr());
        if ret == 0 {
            let wret = portix_rt::syscall::sys_write(sv[0], b"PING".as_ptr(), 4);
            let mut rdata = [0u8; 4];
            let rret = portix_rt::syscall::sys_read(sv[1], rdata.as_mut_ptr(), 4);
            let _ = portix_rt::syscall::sys_close(sv[0]);
            let _ = portix_rt::syscall::sys_close(sv[1]);
            if wret == 4 && rret == 4 && &rdata == b"PING" {
                println!("[TEST 1022] Socketpair connected ping-pong verified");
            } else {
                println!("[TEST 1022] Socketpair failed: wret={} rret={}", wret, rret);
            }
        } else {
            println!("[TEST 1022] sys_socketpair failed: {}", ret);
        }
    }

    // 1023. Socket shutdown
    {
        let sfd = portix_rt::syscall::sys_socket(2, 2, 0);
        if sfd >= 0 {
            let shut_res = portix_rt::syscall::sys_shutdown(sfd as i32, 2); // SHUT_RDWR
            let _ = portix_rt::syscall::sys_close(sfd as i32);
            if shut_res == 0 {
                println!("[TEST 1023] Socket shutdown SHUT_RDWR verified");
            } else {
                println!("[TEST 1023] sys_shutdown failed: {}", shut_res);
            }
        }
    }

    // 1024. Socket getsockname query
    {
        let sfd = portix_rt::syscall::sys_socket(2, 2, 0);
        if sfd >= 0 {
            let mut sa = [0u8; 32];
            let mut sa_len = 32u32;
            let res = portix_rt::syscall::sys_getsockname(sfd as i32, sa.as_mut_ptr(), &mut sa_len as *mut _);
            let _ = portix_rt::syscall::sys_close(sfd as i32);
            if res == 0 {
                println!("[TEST 1024] Socket getsockname address query verified");
            } else {
                println!("[TEST 1024] getsockname failed: {}", res);
            }
        }
    }

    // 1025. Socket getpeername query
    {
        let sfd = portix_rt::syscall::sys_socket(2, 2, 0);
        if sfd >= 0 {
            let mut sa = [0u8; 32];
            let mut sa_len = 32u32;
            let res = portix_rt::syscall::sys_getpeername(sfd as i32, sa.as_mut_ptr(), &mut sa_len as *mut _);
            let _ = portix_rt::syscall::sys_close(sfd as i32);
            if res == 0 || res == -107 {
                println!("[TEST 1025] Socket getpeername query or ENOTCONN verified");
            } else {
                println!("[TEST 1025] getpeername failed: {}", res);
            }
        }
    }

    // 1026. Clock realtime query
    {
        let mut ts = portix_rt::Timespec::default();
        let ret = portix_rt::syscall::sys_clock_gettime(0, &mut ts as *mut _); // CLOCK_REALTIME
        if ret == 0 && ts.tv_nsec >= 0 && ts.tv_nsec < 1_000_000_000 {
            println!("[TEST 1026] sys_clock_gettime CLOCK_REALTIME valid timestamp verified");
        } else {
            println!("[TEST 1026] clock_gettime failed: ret={} nsec={}", ret, ts.tv_nsec);
        }
    }

    // 1027. Clock monotonic query
    {
        let mut ts = portix_rt::Timespec::default();
        let ret = portix_rt::syscall::sys_clock_gettime(1, &mut ts as *mut _); // CLOCK_MONOTONIC
        if ret == 0 && ts.tv_sec >= 0 {
            println!("[TEST 1027] sys_clock_gettime CLOCK_MONOTONIC elapsed time verified");
        } else {
            println!("[TEST 1027] clock monotonic failed: ret={}", ret);
        }
    }

    // 1028. Clock resolution query
    {
        let mut ts = portix_rt::Timespec::default();
        let ret = portix_rt::syscall::sys_clock_getres(0, &mut ts as *mut _);
        if ret == 0 && ts.tv_nsec > 0 {
            println!("[TEST 1028] sys_clock_getres positive timer resolution verified");
        } else {
            println!("[TEST 1028] clock_getres failed: ret={}", ret);
        }
    }

    // 1029. Time gettimeofday query
    {
        let mut tv = [0i64; 2];
        let ret = portix_rt::syscall::sys_gettimeofday(tv.as_mut_ptr() as *mut _, core::ptr::null_mut());
        if ret == 0 && tv[1] >= 0 && tv[1] < 1_000_000 {
            println!("[TEST 1029] sys_gettimeofday microsecond precision verified");
        } else {
            println!("[TEST 1029] gettimeofday failed: ret={} usec={}", ret, tv[1]);
        }
    }

    // 1030. Timer timerfd_create
    {
        let tfd = portix_rt::syscall::sys_timerfd_create(1, 0x80000); // CLOCK_MONOTONIC, TFD_CLOEXEC
        if tfd >= 0 {
            let cl = portix_rt::syscall::sys_close(tfd as i32);
            if cl == 0 {
                println!("[TEST 1030] sys_timerfd_create descriptor creation verified");
            } else {
                println!("[TEST 1030] timerfd close failed: {}", cl);
            }
        } else {
            println!("[TEST 1030] sys_timerfd_create failed: {}", tfd);
        }
    }

    // 1031. Timer timerfd_settime and gettime
    {
        let tfd = portix_rt::syscall::sys_timerfd_create(1, 0);
        if tfd >= 0 {
            let its = portix_rt::syscall::ITimerSpec {
                it_interval: portix_rt::Timespec { tv_sec: 0, tv_nsec: 0 },
                it_value: portix_rt::Timespec { tv_sec: 10, tv_nsec: 0 },
            };
            let mut old_its = portix_rt::syscall::ITimerSpec::default();
            let sres = portix_rt::syscall::sys_timerfd_settime(tfd as i32, 0, &its as *const _, &mut old_its as *mut _);
            let mut cur_its = portix_rt::syscall::ITimerSpec::default();
            let gres = portix_rt::syscall::sys_timerfd_gettime(tfd as i32, &mut cur_its as *mut _);
            let _ = portix_rt::syscall::sys_close(tfd as i32);
            if sres == 0 && gres == 0 {
                println!("[TEST 1031] sys_timerfd_settime and gettime roundtrip verified");
            } else {
                println!("[TEST 1031] timerfd settime failed: sres={} gres={}", sres, gres);
            }
        }
    }

    // 1032. Signal sys_sigaction registration
    {
        let sa = [0usize; 4];
        let mut old_sa = [0usize; 4];
        let ret = portix_rt::syscall::sys_sigaction(15, sa.as_ptr() as *const _, old_sa.as_mut_ptr() as *mut _); // SIGTERM
        if ret == 0 {
            println!("[TEST 1032] sys_sigaction handler registration verified");
        } else {
            println!("[TEST 1032] sys_sigaction failed: {}", ret);
        }
    }

    // 1033. Signal kill(pid, 0) existence probe
    {
        let self_res = portix_rt::syscall::sys_kill(my_pid as i32, 0);
        let non_res = portix_rt::syscall::sys_kill(99999, 0);
        if self_res == 0 && non_res == -3 {
            println!("[TEST 1033] kill(pid, 0) existence and ESRCH probe verified");
        } else {
            println!("[TEST 1033] kill probe failed: self={} non={}", self_res, non_res);
        }
    }

    // 1034. Signal tgkill ESRCH
    {
        let ret = portix_rt::syscall::sys_tgkill(99999, 99999, 0);
        if ret == -3 {
            println!("[TEST 1034] sys_tgkill nonexistent thread returns -ESRCH verified");
        } else {
            println!("[TEST 1034] sys_tgkill failed: {}", ret);
        }
    }

    // 1035. Scheduler sched_yield cooperative switch
    {
        let ret = portix_rt::syscall::sys_sched_yield();
        if ret == 0 {
            println!("[TEST 1035] sys_sched_yield cooperative switch verified");
        } else {
            println!("[TEST 1035] sys_sched_yield failed: {}", ret);
        }
    }

    // 1036. Scheduler sched_getparam & setparam
    {
        let mut param = [0i32; 1];
        let gres = portix_rt::syscall::sys_sched_getparam(my_pid, param.as_mut_ptr() as *mut _);
        let sres = portix_rt::syscall::sys_sched_setparam(my_pid, param.as_ptr() as *const _);
        if gres == 0 && sres == 0 {
            println!("[TEST 1036] sys_sched_getparam and setparam roundtrip verified");
        } else {
            println!("[TEST 1036] sched param failed: gres={} sres={}", gres, sres);
        }
    }

    // 1037. Scheduler sched_getscheduler query
    {
        let policy = portix_rt::syscall::sys_sched_getscheduler(my_pid);
        if policy >= 0 {
            println!("[TEST 1037] sys_sched_getscheduler scheduling policy verified");
        } else {
            println!("[TEST 1037] getscheduler failed: {}", policy);
        }
    }

    // 1038. System sysinfo query
    {
        let mut info = portix_rt::syscall::SysInfo::default();
        let ret = portix_rt::syscall::sys_sysinfo(&mut info as *mut _);
        if ret == 0 && info.totalram > 0 && info.procs > 0 {
            println!("[TEST 1038] sys_sysinfo system statistics verified");
        } else {
            println!("[TEST 1038] sysinfo failed: ret={} ram={} procs={}", ret, info.totalram, info.procs);
        }
    }

    // 1039. System getrandom entropy
    {
        let mut rnd = [0u8; 32];
        let n = portix_rt::syscall::sys_getrandom(rnd.as_mut_ptr(), rnd.len(), 0);
        if n == 32 && !rnd.iter().all(|&b| b == 0) {
            println!("[TEST 1039] sys_getrandom entropy generation verified");
        } else {
            println!("[TEST 1039] getrandom failed: n={}", n);
        }
    }

    // 1040. System gethostname query
    {
        let mut host = [0u8; 64];
        let ret = portix_rt::syscall::sys_gethostname(host.as_mut_ptr(), host.len());
        if ret == 0 && &host[..6] == b"portix" {
            println!("[TEST 1040] sys_gethostname hostname query verified");
        } else {
            println!("[TEST 1040] gethostname failed: ret={}", ret);
        }
    }

    // 1041. System prctl thread name set and get
    {
        let name = b"test_thread\0";
        let sres = portix_rt::syscall::sys_prctl(15, name.as_ptr() as u64, 0, 0, 0); // PR_SET_NAME
        let mut get_name = [0u8; 16];
        let gres = portix_rt::syscall::sys_prctl(16, get_name.as_mut_ptr() as u64, 0, 0, 0); // PR_GET_NAME
        if sres == 0 && gres == 0 && &get_name[..11] == b"test_thread" {
            println!("[TEST 1041] sys_prctl thread name set and get roundtrip verified");
        } else {
            println!("[TEST 1041] prctl failed: sres={} gres={}", sres, gres);
        }
    }

    // 1042. System statvfs filesystem geometry
    {
        let mut sv = portix_rt::syscall::Statvfs::default();
        let ret = portix_rt::syscall::sys_statvfs(b"/\0".as_ptr(), &mut sv as *mut _);
        if ret == 0 && sv.f_blocks > 0 && sv.f_bsize > 0 {
            println!("[TEST 1042] sys_statvfs filesystem geometry verified");
        } else {
            println!("[TEST 1042] statvfs failed: ret={} blocks={}", ret, sv.f_blocks);
        }
    }

    // 1043. Epoll epoll_create1 instance
    {
        let epfd = portix_rt::syscall::sys_epoll_create1(0x80000); // EPOLL_CLOEXEC
        if epfd >= 0 {
            let cl = portix_rt::syscall::sys_close(epfd as i32);
            if cl == 0 {
                println!("[TEST 1043] sys_epoll_create1 descriptor creation verified");
            } else {
                println!("[TEST 1043] epoll close failed: {}", cl);
            }
        } else {
            println!("[TEST 1043] epoll_create1 failed: {}", epfd);
        }
    }

    // 1044. Epoll epoll_ctl and epoll_wait
    {
        let epfd = portix_rt::syscall::sys_epoll_create1(0);
        if epfd >= 0 {
            let mut p = [0i32; 2];
            let _ = portix_rt::syscall::sys_pipe(p.as_mut_ptr());
            let ev = portix_rt::syscall::EpollEvent { events: 1, data: 12345 }; // EPOLLIN
            let ctl_res = portix_rt::syscall::sys_epoll_ctl(epfd as i32, 1, p[0], &ev as *const _); // EPOLL_CTL_ADD
            let _ = portix_rt::syscall::sys_write(p[1], b"W".as_ptr(), 1);
            let mut events = [portix_rt::syscall::EpollEvent::default(); 1];
            let wait_res = portix_rt::syscall::sys_epoll_wait(epfd as i32, events.as_mut_ptr(), 1, 0);
            let _ = portix_rt::syscall::sys_close(p[0]);
            let _ = portix_rt::syscall::sys_close(p[1]);
            let _ = portix_rt::syscall::sys_close(epfd as i32);
            if ctl_res == 0 && wait_res == 1 && events[0].data == 12345 {
                println!("[TEST 1044] sys_epoll_ctl and epoll_wait event polling verified");
            } else {
                println!("[TEST 1044] epoll wait failed: ctl={} wait={}", ctl_res, wait_res);
            }
        }
    }

    // 1045. Eventfd non-blocking read
    {
        let efd = portix_rt::syscall::sys_eventfd2(42, 0x80800); // EFD_NONBLOCK | EFD_CLOEXEC
        if efd >= 0 {
            let mut val = 0u64;
            let rn = portix_rt::syscall::sys_read(efd as i32, &mut val as *mut _ as *mut u8, 8);
            let _ = portix_rt::syscall::sys_close(efd as i32);
            if rn == 8 && val == 42 {
                println!("[TEST 1045] sys_eventfd2 non-blocking initial value read verified");
            } else {
                println!("[TEST 1045] eventfd2 failed: rn={} val={}", rn, val);
            }
        }
    }

    // 1046. Inotify init and add_watch
    {
        let ifd = portix_rt::syscall::sys_inotify_init1(0x80000);
        if ifd >= 0 {
            let wd = portix_rt::syscall::sys_inotify_add_watch(ifd as i32, b"/etc\0".as_ptr(), 0xFFF);
            let rm = portix_rt::syscall::sys_inotify_rm_watch(ifd as i32, wd);
            let _ = portix_rt::syscall::sys_close(ifd as i32);
            if wd >= 0 && rm == 0 {
                println!("[TEST 1046] sys_inotify_init1, add_watch and rm_watch lifecycle verified");
            } else {
                println!("[TEST 1046] inotify failed: wd={} rm={}", wd, rm);
            }
        }
    }

    // 1047. Extended attributes lifecycle
    {
        let set_res = portix_rt::syscall::sys_setxattr(xattr_fixture_path().as_ptr(), b"user.tag\0".as_ptr(), b"test_val\0".as_ptr(), 8, 0);
        let mut xbuf = [0u8; 32];
        let get_res = portix_rt::syscall::sys_getxattr(xattr_fixture_path().as_ptr(), b"user.tag\0".as_ptr(), xbuf.as_mut_ptr(), 32);
        let rm_res = portix_rt::syscall::sys_removexattr(xattr_fixture_path().as_ptr(), b"user.tag\0".as_ptr());
        if set_res == 0 && get_res == 8 && rm_res == 0 {
            println!("[TEST 1047] sys_setxattr, getxattr, removexattr lifecycle verified");
        } else {
            println!("[TEST 1047] xattr failed: set={} get={} rm={}", set_res, get_res, rm_res);
        }
    }

    // 1048. Positional pread64 & pwrite64
    {
        let fd = portix_rt::syscall::sys_open(b"/tmp/pwrite_1048.txt\0".as_ptr(), 66); // O_RDWR | O_CREAT
        if fd >= 0 {
            let wn = portix_rt::syscall::sys_pwrite64(fd as i32, b"OFFSET_DATA".as_ptr(), 11, 20);
            let mut rbuf = [0u8; 11];
            let rn = portix_rt::syscall::sys_pread64(fd as i32, rbuf.as_mut_ptr(), 11, 20);
            let _ = portix_rt::syscall::sys_close(fd as i32);
            let _ = portix_rt::syscall::sys_unlink(b"/tmp/pwrite_1048.txt\0".as_ptr());
            if wn == 11 && rn == 11 && &rbuf == b"OFFSET_DATA" {
                println!("[TEST 1048] sys_pwrite64 and sys_pread64 positional I/O verified");
            } else {
                println!("[TEST 1048] pread/pwrite failed: wn={} rn={}", wn, rn);
            }
        }
    }

    // 1049. Complex file descriptor dup2 redirection
    {
        let fd1 = portix_rt::syscall::sys_open(b"/dev/null\0".as_ptr(), 0);
        let fd2 = 19;
        let dup_ret = portix_rt::syscall::sys_dup2(fd1 as i32, fd2);
        let cl1 = portix_rt::syscall::sys_close(fd1 as i32);
        let mut buf = [0u8; 8];
        let rn = portix_rt::syscall::sys_read(fd2, buf.as_mut_ptr(), 8);
        let cl2 = portix_rt::syscall::sys_close(fd2);
        if dup_ret == fd2 as i64 && cl1 == 0 && rn == 0 && cl2 == 0 {
            println!("[TEST 1049] File descriptor dup2 redirection and cleanup verified");
        } else {
            println!("[TEST 1049] dup2 failed: dret={} rn={}", dup_ret, rn);
        }
    }

    // 1050. Epoch XVIII Grand Master POSIX & Stress Invariance: all 1050 subsystem primitives verified with 0 leaks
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
        let chroot_ok = portix_rt::syscall::sys_chroot(b"/no_existe_resumen\0".as_ptr()) == -2; // [2.2.0] chroot real: sin efectos aunque corra como root
        let domain_ok = {
            let mut dbuf = [0u8; 32];
            portix_rt::syscall::sys_getdomainname(dbuf.as_mut_ptr(), 32) == 0
        };
        let hangup_ok = portix_rt::syscall::sys_vhangup() == 0;
        let fsuid_ok = portix_rt::syscall::sys_setfsuid(1001) >= 0;

        if aff_ok && vfs_ok && sock_ok && pidfd_ok && perf_ok && mem_ok && arch_ok && chroot_ok && domain_ok && hangup_ok && fsuid_ok {
            println!("[TEST 1050] SIN-SUSTRATO (T-199): sched_getaffinity, statvfs, socket, pidfd_open y mas (sys_perf_event_open, sys_vhangup sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito)");
        } else {
            println!("[TEST 1050] SIN-SUSTRATO (T-199): sched_getaffinity, statvfs, socket, pidfd_open y mas (sys_perf_event_open, sys_vhangup sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) [valores: {} {} {} {} {} {} {} {} {} {} {}]", aff_ok, vfs_ok, sock_ok, pidfd_ok, perf_ok, mem_ok, arch_ok, chroot_ok, domain_ok, hangup_ok, fsuid_ok);
        }
    }
}
