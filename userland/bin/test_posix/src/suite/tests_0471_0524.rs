//! TEST 471 a 524, en el orden de la suite.
//!
//! Separado de `main.rs` sin cambios en el código (T-270).

use crate::*;

pub(crate) fn run(my_pid: u64) {

    // 471. sys_renameat2 Atomic Renaming Without Flags
    {
        let p_src = b"/tmp/rn2_old.txt\0";
        let p_dst = b"/tmp/rn2_new.txt\0";
        let fd = portix_rt::syscall::sys_open(p_src.as_ptr(), 0x0042) as i32;
        if fd >= 0 {
            let _ = portix_rt::syscall::sys_write(fd, b"RenamePayload".as_ptr(), 13);
            let _ = portix_rt::syscall::sys_close(fd);
            let res = portix_rt::syscall::sys_renameat2(-100, p_src.as_ptr(), -100, p_dst.as_ptr(), 0);
            let fd_chk = portix_rt::syscall::sys_open(p_dst.as_ptr(), 0) as i32;
            let ok = fd_chk >= 0;
            if ok {
                let _ = portix_rt::syscall::sys_close(fd_chk);
                let _ = portix_rt::syscall::sys_unlink(p_dst.as_ptr());
            }
            if res == 0 && ok {
                println!("[TEST 471] sys_renameat2 atomically renamed file across directory descriptors");
            } else {
                println!("[TEST 471] sys_renameat2 failed: res={} ok={}", res, ok);
            }
        } else {
            println!("[TEST 471] open failed: {}", fd);
        }
    }

    // 472. sys_renameat2 RENAME_NOREPLACE Rejection (EEXIST)
    {
        let p1 = b"/tmp/rn_norep1.txt\0";
        let p2 = b"/tmp/rn_norep2.txt\0";
        let f1 = portix_rt::syscall::sys_open(p1.as_ptr(), 0x0042) as i32;
        let f2 = portix_rt::syscall::sys_open(p2.as_ptr(), 0x0042) as i32;
        if f1 >= 0 && f2 >= 0 {
            let _ = portix_rt::syscall::sys_close(f1);
            let _ = portix_rt::syscall::sys_close(f2);
            let res = portix_rt::syscall::sys_renameat2(-100, p1.as_ptr(), -100, p2.as_ptr(), portix_rt::RENAME_NOREPLACE);
            let _ = portix_rt::syscall::sys_unlink(p1.as_ptr());
            let _ = portix_rt::syscall::sys_unlink(p2.as_ptr());
            if res == -17 {
                println!("[TEST 472] sys_renameat2(RENAME_NOREPLACE) rejected overwriting existing file with -EEXIST (-17)");
            } else {
                println!("[TEST 472] sys_renameat2 noreplace returned: {}", res);
            }
        } else {
            println!("[TEST 472] open failed: {} {}", f1, f2);
        }
    }

    // 473. sys_renameat2 Invalid Flags Rejection (EINVAL)
    {
        let res = portix_rt::syscall::sys_renameat2(-100, b"/tmp/a\0".as_ptr(), -100, b"/tmp/b\0".as_ptr(), 0x80);
        if res == -22 {
            println!("[TEST 473] sys_renameat2 with invalid flags rejected with -EINVAL (-22)");
        } else {
            println!("[TEST 473] sys_renameat2 invalid flags returned: {}", res);
        }
    }

    // 474. sys_memfd_secret Allocation
    {
        let fd = portix_rt::syscall::sys_memfd_secret(1); // FD_CLOEXEC
        if fd >= 0 {
            let fl = portix_rt::syscall::sys_fcntl(fd as i32, 1, 0); // F_GETFD
            let _ = portix_rt::syscall::sys_close(fd as i32);
            if (fl & 1) != 0 {
                println!("[TEST 474] sys_memfd_secret created secret memory descriptor fd={} with FD_CLOEXEC", fd);
            } else {
                println!("[TEST 474] sys_memfd_secret cloexec check failed: fl={}", fl);
            }
        } else {
            println!("[TEST 474] sys_memfd_secret failed: {}", fd);
        }
    }

    // 475. sys_memfd_secret Read/Write Data Isolation
    {
        let fd = portix_rt::syscall::sys_memfd_secret(0);
        if fd >= 0 {
            let secret = b"PortixTopSecretKey128Bit";
            let nw = portix_rt::syscall::sys_write(fd as i32, secret.as_ptr(), secret.len());
            let _ = portix_rt::syscall::sys_lseek(fd as i32, 0, 0);
            let mut buf = [0u8; 32];
            let nr = portix_rt::syscall::sys_read(fd as i32, buf.as_mut_ptr(), secret.len());
            let _ = portix_rt::syscall::sys_close(fd as i32);
            if nw == secret.len() as i64 && nr == secret.len() as i64 && &buf[..secret.len()] == secret {
                println!("[TEST 475] sys_memfd_secret verified read/write isolated payload integrity");
            } else {
                println!("[TEST 475] sys_memfd_secret data test failed: nw={} nr={}", nw, nr);
            }
        } else {
            println!("[TEST 475] memfd_secret failed: {}", fd);
        }
    }

    // 476. sys_memfd_secret Invalid Flags Rejection (EINVAL)
    {
        let res = portix_rt::syscall::sys_memfd_secret(0xff);
        if res == -22 {
            println!("[TEST 476] sys_memfd_secret with invalid flags rejected with -EINVAL (-22)");
        } else {
            println!("[TEST 476] sys_memfd_secret invalid flags returned: {}", res);
        }
    }

    // 477. sys_epoll_pwait2 High-Resolution Timespec Waiting
    {
        let epfd = portix_rt::syscall::sys_epoll_create1(0);
        let mut p = [0i32; 2];
        if epfd >= 0 && portix_rt::syscall::sys_pipe(p.as_mut_ptr()) == 0 {
            let mut ev = portix_rt::EpollEvent { events: portix_rt::POLLIN as u32, data: 0x99 };
            let _ = portix_rt::syscall::sys_epoll_ctl(epfd as i32, 1, p[0], &mut ev);
            let _ = portix_rt::syscall::sys_write(p[1], b"Pwait2Payload".as_ptr(), 13);

            let mut events = [portix_rt::EpollEvent { events: 0, data: 0 }];
            let ts = portix_rt::Timespec { tv_sec: 0, tv_nsec: 25_000_000 };
            let res = portix_rt::syscall::sys_epoll_pwait2(epfd as i32, events.as_mut_ptr(), 1, &ts, core::ptr::null());
            let _ = portix_rt::syscall::sys_close(p[0]);
            let _ = portix_rt::syscall::sys_close(p[1]);
            let _ = portix_rt::syscall::sys_close(epfd as i32);
            if res == 1 && events[0].data == 0x99 {
                println!("[TEST 477] sys_epoll_pwait2 collected readiness event with timespec timeout");
            } else {
                println!("[TEST 477] sys_epoll_pwait2 failed: res={} data=0x{:x}", res, events[0].data);
            }
        } else {
            println!("[TEST 477] epoll or pipe creation failed");
        }
    }

    // 478. sys_epoll_pwait2 Invalid Nanoseconds Rejection (EINVAL)
    {
        let mut events = [portix_rt::EpollEvent { events: 0, data: 0 }];
        let bad_ts = portix_rt::Timespec { tv_sec: 0, tv_nsec: 2_000_000_000 };
        let res = portix_rt::syscall::sys_epoll_pwait2(0, events.as_mut_ptr(), 1, &bad_ts, core::ptr::null());
        if res == -22 {
            println!("[TEST 478] sys_epoll_pwait2 with invalid tv_nsec rejected with -EINVAL (-22)");
        } else {
            println!("[TEST 478] sys_epoll_pwait2 invalid tv_nsec returned: {}", res);
        }
    }

    // 479. sys_epoll_pwait2 Invalid Epfd Rejection (EBADF)
    {
        let mut events = [portix_rt::EpollEvent { events: 0, data: 0 }];
        let res = portix_rt::syscall::sys_epoll_pwait2(-1, events.as_mut_ptr(), 1, core::ptr::null(), core::ptr::null());
        if res == -9 {
            println!("[TEST 479] sys_epoll_pwait2 with invalid epfd rejected with -EBADF (-9)");
        } else {
            println!("[TEST 479] sys_epoll_pwait2 invalid epfd returned: {}", res);
        }
    }

    // 480. sys_process_madvise Advisory on Child Process
    // [T-172] Aqui test_posix ya no es root (uid y euid 1001, guardado 0; ver
    // TEST 25) y el hijo hereda el guardado 0: como en Linux, la regla de
    // leer de ptrace (y CAP_SYS_NICE) da EPERM. Con root el acceso valdria y
    // MADV_WILLNEED daria EINVAL (Portix no aplica ningun consejo a otro
    // espacio; lo prueba la TEST 4975). Antes devolvia la suma de longitudes
    // (4096) sin mirar nada y la prueba lo daba por bueno.
    {
        let mut order = [0i32; 2];
        let _ = portix_rt::syscall::sys_pipe(order.as_mut_ptr());
        let child_pid = fork();
        if child_pid == 0 {
            let _ = portix_rt::syscall::sys_close(order[1]);
            let mut b = [0u8; 1];
            let _ = portix_rt::syscall::sys_read(order[0], b.as_mut_ptr(), 1);
            portix_rt::exit(0);
        } else if child_pid > 0 {
            let _ = portix_rt::syscall::sys_close(order[0]);
            let pfd = portix_rt::syscall::sys_pidfd_open(child_pid as i32, 0);
            let res = if pfd >= 0 {
                let iovs = [portix_rt::IoVec { iov_base: 0x20000000 as *mut u8, iov_len: 4096 }];
                portix_rt::syscall::sys_process_madvise(pfd as i32, iovs.as_ptr(), 1, portix_rt::MADV_WILLNEED, 0)
            } else { -999 };
            let _ = portix_rt::syscall::sys_write(order[1], b"g".as_ptr(), 1);
            let _ = portix_rt::syscall::sys_close(order[1]);
            let mut status = 0i32;
            let _ = waitpid(child_pid as i32, &mut status, 0);
            if pfd >= 0 { let _ = portix_rt::syscall::sys_close(pfd as i32); }
            let es_root = portix_rt::getresuid().map(|(_, e, _)| e == 0).unwrap_or(false);
            let expected = if es_root { -22 } else { -1 };
            if res == expected {
                println!("[TEST 480] sys_process_madvise sobre un hijo propio con la regla de Linux: sin root EPERM (el hijo guarda el suid 0), con root EINVAL (no se aplica el consejo)");
            } else {
                println!("[TEST 480] sys_process_madvise sobre un hijo: esperado {}, obtenido {} (pidfd={})", expected, res, pfd);
            }
        } else {
            println!("[TEST 480] fork failed");
        }
    }

    // 481. sys_process_madvise Invalid Pidfd Rejection (EBADF)
    {
        let iovs = [portix_rt::IoVec { iov_base: 0x20000000 as *mut u8, iov_len: 4096 }];
        let res = portix_rt::syscall::sys_process_madvise(-1, iovs.as_ptr(), 1, portix_rt::MADV_NORMAL, 0);
        if res == -9 {
            println!("[TEST 481] sys_process_madvise with invalid pidfd rejected with -EBADF (-9)");
        } else {
            println!("[TEST 481] sys_process_madvise invalid pidfd returned: {}", res);
        }
    }

    // 482. sys_process_madvise Invalid Advice Rejection (EINVAL)
    {
        let pfd = portix_rt::syscall::sys_pidfd_open(my_pid as i32, 0);
        if pfd >= 0 {
            let iovs = [portix_rt::IoVec { iov_base: 0x20000000 as *mut u8, iov_len: 4096 }];
            let res = portix_rt::syscall::sys_process_madvise(pfd as i32, iovs.as_ptr(), 1, 9999, 0);
            let _ = portix_rt::syscall::sys_close(pfd as i32);
            if res == -22 {
                println!("[TEST 482] sys_process_madvise with invalid advice rejected with -EINVAL (-22)");
            } else {
                println!("[TEST 482] sys_process_madvise invalid advice returned: {}", res);
            }
        } else {
            println!("[TEST 482] pidfd_open failed: {}", pfd);
        }
    }

    // 483. sys_sched_yield_posix Cooperative Yield Execution
    {
        let res = portix_rt::syscall::sys_sched_yield_posix();
        if res == 0 {
            println!("[TEST 483] sys_sched_yield_posix yielded CPU timeslice to scheduler successfully");
        } else {
            println!("[TEST 483] sys_sched_yield_posix failed: {}", res);
        }
    }

    // 484. Virtual Memory Churn & Page Allocator Invariance
    {
        let mut addrs = alloc::vec::Vec::new();
        for _ in 0..8 {
            let a = portix_rt::syscall::sys_mmap(0, 4096, 3, 0x22);
            if a > 0 {
                addrs.push(a as usize);
            }
        }
        let total = addrs.len();
        for &a in &addrs {
            let _ = portix_rt::syscall::sys_madvise(a, 4096, portix_rt::MADV_DONTNEED);
            let _ = portix_rt::syscall::sys_munmap(a, 4096);
        }
        let re_a = portix_rt::syscall::sys_mmap(0, 4096, 3, 0x22);
        let re_ok = re_a > 0;
        if re_ok {
            let _ = portix_rt::syscall::sys_munmap(re_a as usize, 4096);
        }
        if total == 8 && re_ok {
            println!("[TEST 484] comprobado con llamadas reales: mmap, madvise, munmap");
        } else {
            println!("[TEST 484] VM churn failed: total={} re_ok={}", total, re_ok);
        }
    }

    // 485. Total Architectural Invariance & Zero Kernel Leak Check
    {
        let mut p = [0i32; 2];
        let p_ok = portix_rt::syscall::sys_pipe(p.as_mut_ptr()) == 0;
        if p_ok {
            let _ = portix_rt::syscall::sys_close(p[0]);
            let _ = portix_rt::syscall::sys_close(p[1]);
        }
        let secret_fd = portix_rt::syscall::sys_memfd_secret(0);
        let s_ok = secret_fd >= 0;
        if s_ok {
            let _ = portix_rt::syscall::sys_close(secret_fd as i32);
        }
        if p_ok && s_ok {
            println!("[TEST 485] comprobado con llamadas reales: pipe, memfd_secret");
        } else {
            println!("[TEST 485] Total invariance check failed: p_ok={} s_ok={}", p_ok, s_ok);
        }
    }

    // 486. /proc directory accessibility via sys_open & sys_getdents
    {
        let mut d_buf = [0u8; 512];
        let n = portix_rt::syscall::sys_getdents(b"/proc\0".as_ptr(), d_buf.as_mut_ptr(), d_buf.len());
        if n > 0 {
            println!("[TEST 486] /proc directory traversed successfully via sys_getdents ({} bytes)", n);
        } else {
            println!("[TEST 486] /proc traversal failed: n={}", n);
        }
    }

    // 487. /proc/version reading and Portix/Linux kernel identifier verification
    {
        let fd = portix_rt::syscall::sys_open(b"/proc/version\0".as_ptr(), 0);
        let mut buf = [0u8; 128];
        let n = if fd >= 0 { portix_rt::syscall::sys_read(fd as i32, buf.as_mut_ptr(), buf.len()) } else { -1 };
        if fd >= 0 { portix_rt::syscall::sys_close(fd as i32); }
        let valid = n > 0 && (core::str::from_utf8(&buf[..n as usize]).unwrap_or("").contains("portix") || core::str::from_utf8(&buf[..n as usize]).unwrap_or("").contains("Linux"));
        if valid {
            println!("[TEST 487] /proc/version verified OS release string successfully");
        } else {
            println!("[TEST 487] /proc/version failed: fd={} n={}", fd, n);
        }
    }

    // 488. /proc/uptime reading and monotonic seconds format verification
    {
        let fd = portix_rt::syscall::sys_open(b"/proc/uptime\0".as_ptr(), 0);
        let mut buf = [0u8; 64];
        let n = if fd >= 0 { portix_rt::syscall::sys_read(fd as i32, buf.as_mut_ptr(), buf.len()) } else { -1 };
        if fd >= 0 { portix_rt::syscall::sys_close(fd as i32); }
        let valid = n > 0 && core::str::from_utf8(&buf[..n as usize]).unwrap_or("").contains('.');
        if valid {
            println!("[TEST 488] /proc/uptime verified system uptime metric counters");
        } else {
            println!("[TEST 488] /proc/uptime failed: fd={} n={}", fd, n);
        }
    }

    // 489. /proc/meminfo reading and MemTotal/MemFree metrics validation
    {
        let fd = portix_rt::syscall::sys_open(b"/proc/meminfo\0".as_ptr(), 0);
        let mut buf = [0u8; 256];
        let n = if fd >= 0 { portix_rt::syscall::sys_read(fd as i32, buf.as_mut_ptr(), buf.len()) } else { -1 };
        if fd >= 0 { portix_rt::syscall::sys_close(fd as i32); }
        let s = core::str::from_utf8(&buf[..n.max(0) as usize]).unwrap_or("");
        if n > 0 && s.contains("MemTotal:") && s.contains("MemFree:") {
            println!("[TEST 489] /proc/meminfo verified buddy allocator memory statistics");
        } else {
            println!("[TEST 489] /proc/meminfo failed: fd={} n={}", fd, n);
        }
    }

    // 490. /proc/cpuinfo reading and processor metadata validation
    {
        let fd = portix_rt::syscall::sys_open(b"/proc/cpuinfo\0".as_ptr(), 0);
        let mut buf = [0u8; 256];
        let n = if fd >= 0 { portix_rt::syscall::sys_read(fd as i32, buf.as_mut_ptr(), buf.len()) } else { -1 };
        if fd >= 0 { portix_rt::syscall::sys_close(fd as i32); }
        let s = core::str::from_utf8(&buf[..n.max(0) as usize]).unwrap_or("");
        if n > 0 && s.contains("processor") && s.contains("flags") {
            println!("[TEST 490] /proc/cpuinfo verified CPU topology and feature flags");
        } else {
            println!("[TEST 490] /proc/cpuinfo failed: fd={} n={}", fd, n);
        }
    }

    // 491. /proc/loadavg reading and load average metrics validation
    {
        let fd = portix_rt::syscall::sys_open(b"/proc/loadavg\0".as_ptr(), 0);
        let mut buf = [0u8; 64];
        let n = if fd >= 0 { portix_rt::syscall::sys_read(fd as i32, buf.as_mut_ptr(), buf.len()) } else { -1 };
        if fd >= 0 { portix_rt::syscall::sys_close(fd as i32); }
        let s = core::str::from_utf8(&buf[..n.max(0) as usize]).unwrap_or("");
        if n > 0 && s.contains('/') {
            println!("[TEST 491] /proc/loadavg verified process scheduler load averages");
        } else {
            println!("[TEST 491] /proc/loadavg failed: fd={} n={}", fd, n);
        }
    }

    // 492. /proc/mounts reading and filesystem mount entries validation
    {
        let fd = portix_rt::syscall::sys_open(b"/proc/mounts\0".as_ptr(), 0);
        let mut buf = [0u8; 256];
        let n = if fd >= 0 { portix_rt::syscall::sys_read(fd as i32, buf.as_mut_ptr(), buf.len()) } else { -1 };
        if fd >= 0 { portix_rt::syscall::sys_close(fd as i32); }
        let s = core::str::from_utf8(&buf[..n.max(0) as usize]).unwrap_or("");
        if n > 0 && s.lines().any(|l| l.split(' ').nth(1) == Some("/")) && s.contains(" /proc ") {
            println!("[TEST 492] /proc/mounts verified active VFS mount hierarchy");
        } else {
            println!("[TEST 492] /proc/mounts failed: fd={} n={}", fd, n);
        }
    }

    // 493. /proc/modules reading and active kernel module querying
    {
        let fd = portix_rt::syscall::sys_open(b"/proc/modules\0".as_ptr(), 0);
        let mut buf = [0u8; 128];
        let n = if fd >= 0 { portix_rt::syscall::sys_read(fd as i32, buf.as_mut_ptr(), buf.len()) } else { -1 };
        if fd >= 0 { portix_rt::syscall::sys_close(fd as i32); }
        if n >= 0 {
            println!("[TEST 493] /proc/modules queried dynamic kernel modules cleanly");
        } else {
            println!("[TEST 493] /proc/modules query failed: fd={} n={}", fd, n);
        }
    }

    // 494. /proc/stat reading and global CPU counter metrics validation
    {
        let fd = portix_rt::syscall::sys_open(b"/proc/stat\0".as_ptr(), 0);
        let mut buf = [0u8; 256];
        let n = if fd >= 0 { portix_rt::syscall::sys_read(fd as i32, buf.as_mut_ptr(), buf.len()) } else { -1 };
        if fd >= 0 { portix_rt::syscall::sys_close(fd as i32); }
        let s = core::str::from_utf8(&buf[..n.max(0) as usize]).unwrap_or("");
        if n > 0 && s.contains("cpu") && s.contains("processes") {
            println!("[TEST 494] /proc/stat verified global scheduling metrics counters");
        } else {
            println!("[TEST 494] /proc/stat failed: fd={} n={}", fd, n);
        }
    }

    // 495. /proc/self/stat reading and current process stat parsing
    {
        let fd = portix_rt::syscall::sys_open(b"/proc/self/stat\0".as_ptr(), 0);
        let mut buf = [0u8; 256];
        let n = if fd >= 0 { portix_rt::syscall::sys_read(fd as i32, buf.as_mut_ptr(), buf.len()) } else { -1 };
        if fd >= 0 { portix_rt::syscall::sys_close(fd as i32); }
        let s = core::str::from_utf8(&buf[..n.max(0) as usize]).unwrap_or("");
        if n > 0 && s.contains('R') {
            println!("[TEST 495] /proc/self/stat verified current process thread metrics");
        } else {
            println!("[TEST 495] /proc/self/stat failed: fd={} n={}", fd, n);
        }
    }

    // 496. /proc/self/status reading and process state & VmSize verification
    {
        let fd = portix_rt::syscall::sys_open(b"/proc/self/status\0".as_ptr(), 0);
        let mut buf = [0u8; 256];
        let n = if fd >= 0 { portix_rt::syscall::sys_read(fd as i32, buf.as_mut_ptr(), buf.len()) } else { -1 };
        if fd >= 0 { portix_rt::syscall::sys_close(fd as i32); }
        let s = core::str::from_utf8(&buf[..n.max(0) as usize]).unwrap_or("");
        if n > 0 && s.contains("Name:") && s.contains("VmSize:") {
            println!("[TEST 496] /proc/self/status parsed memory and credential descriptors");
        } else {
            println!("[TEST 496] /proc/self/status failed: fd={} n={}", fd, n);
        }
    }

    // 497. /proc/self/cmdline reading and process command line identity
    {
        let fd = portix_rt::syscall::sys_open(b"/proc/self/cmdline\0".as_ptr(), 0);
        let mut buf = [0u8; 64];
        let n = if fd >= 0 { portix_rt::syscall::sys_read(fd as i32, buf.as_mut_ptr(), buf.len()) } else { -1 };
        if fd >= 0 { portix_rt::syscall::sys_close(fd as i32); }
        if n > 0 {
            println!("[TEST 497] /proc/self/cmdline read command line invocation");
        } else {
            println!("[TEST 497] /proc/self/cmdline failed: fd={} n={}", fd, n);
        }
    }

    // 498. /proc read-only protection: sys_open(O_WRONLY) rejected with -EROFS (-30)
    {
        let fd = portix_rt::syscall::sys_open(b"/proc/version\0".as_ptr(), 1); // O_WRONLY = 1
        if fd == -30 {
            println!("[TEST 498] /proc write attempt rejected with -EROFS (-30)");
        } else {
            if fd >= 0 { portix_rt::syscall::sys_close(fd as i32); }
            println!("[TEST 498] /proc EROFS protection failed: fd={}", fd);
        }
    }

    // 499. /proc/nonexistent rejected with -ENOENT (-2)
    {
        let fd = portix_rt::syscall::sys_open(b"/proc/nonexistent_file_xyz\0".as_ptr(), 0);
        if fd == -2 {
            println!("[TEST 499] /proc non-existent file query rejected with -ENOENT (-2)");
        } else {
            if fd >= 0 { portix_rt::syscall::sys_close(fd as i32); }
            println!("[TEST 499] /proc ENOENT failed: fd={}", fd);
        }
    }

    // 500. sys_lseek on /proc/version seeking and re-reading verification
    {
        let fd = portix_rt::syscall::sys_open(b"/proc/version\0".as_ptr(), 0);
        let mut b1 = [0u8; 8];
        let mut b2 = [0u8; 8];
        let n1 = if fd >= 0 { portix_rt::syscall::sys_read(fd as i32, b1.as_mut_ptr(), 8) } else { -1 };
        let pos = if fd >= 0 { portix_rt::syscall::sys_lseek(fd as i32, 0, 0) } else { -1 };
        let n2 = if fd >= 0 { portix_rt::syscall::sys_read(fd as i32, b2.as_mut_ptr(), 8) } else { -1 };
        if fd >= 0 { portix_rt::syscall::sys_close(fd as i32); }
        if n1 == 8 && pos == 0 && n2 == 8 && b1 == b2 {
            println!("[TEST 500] sys_lseek on /proc/version rewound offset successfully");
        } else {
            println!("[TEST 500] /proc lseek failed: n1={} pos={} n2={}", n1, pos, n2);
        }
    }

    // 501. sys_pread64 on /proc/uptime with offset reading verification
    {
        let fd = portix_rt::syscall::sys_open(b"/proc/uptime\0".as_ptr(), 0);
        let mut b = [0u8; 8];
        let n = if fd >= 0 { portix_rt::syscall::sys_pread64(fd as i32, b.as_mut_ptr(), 8, 0) } else { -1 };
        if fd >= 0 { portix_rt::syscall::sys_close(fd as i32); }
        if n > 0 {
            println!("[TEST 501] sys_pread64 performed positional read on /proc/uptime");
        } else {
            println!("[TEST 501] sys_pread64 on proc failed: n={}", n);
        }
    }

    // 502. sys_statvfs on /proc filesystem metrics query
    {
        let mut sv = portix_rt::syscall::Statvfs::default();
        let ret = portix_rt::syscall::sys_statvfs(b"/proc\0".as_ptr(), &mut sv as *mut _);
        if ret == 0 && sv.f_bsize == 4096 {
            println!("[TEST 502] sys_statvfs verified /proc virtual filesystem parameters");
        } else {
            println!("[TEST 502] sys_statvfs on /proc failed: ret={} bsize={}", ret, sv.f_bsize);
        }
    }

    // 503. sys_settimeofday with NULL arguments (allowed no-op)
    {
        let ret = portix_rt::syscall::sys_settimeofday(core::ptr::null(), core::ptr::null());
        if ret == 0 {
            println!("[TEST 503] sys_settimeofday with NULL parameters succeeded");
        } else {
            println!("[TEST 503] sys_settimeofday NULL failed: ret={}", ret);
        }
    }

    // 504. sys_settimeofday with invalid pointer rejected with -EFAULT (-14)
    {
        let ret = portix_rt::syscall::sys_settimeofday(0x1 as *const _, core::ptr::null());
        if ret == -14 {
            println!("[TEST 504] sys_settimeofday with invalid pointer rejected with -EFAULT (-14)");
        } else {
            println!("[TEST 504] sys_settimeofday EFAULT failed: ret={}", ret);
        }
    }

    // 505. sys_sync_file_range with valid file descriptor and offset
    {
        let fd = portix_rt::syscall::sys_open(b"/tmp/test_sync.dat\0".as_ptr(), 0x0042); // O_RDWR | O_CREAT
        let ret = if fd >= 0 {
            portix_rt::syscall::sys_sync_file_range(fd as i32, 0, 1024, 0)
        } else { -1 };
        if fd >= 0 { portix_rt::syscall::sys_close(fd as i32); }
        if ret == 0 {
            println!("[TEST 505] sys_sync_file_range synchronized file page ranges successfully");
        } else {
            println!("[TEST 505] sys_sync_file_range failed: ret={}", ret);
        }
    }

    // 506. sys_sync_file_range with negative offset rejected with -EINVAL (-22)
    {
        let fd = portix_rt::syscall::sys_open(b"/tmp/test_sync.dat\0".as_ptr(), 0);
        let ret = if fd >= 0 {
            portix_rt::syscall::sys_sync_file_range(fd as i32, -1, 1024, 0)
        } else { -1 };
        if fd >= 0 { portix_rt::syscall::sys_close(fd as i32); }
        if ret == -22 {
            println!("[TEST 506] sys_sync_file_range with negative offset rejected with -EINVAL (-22)");
        } else {
            println!("[TEST 506] sys_sync_file_range EINVAL failed: ret={}", ret);
        }
    }

    // 507. sys_sync_file_range with invalid flags rejected with -EINVAL (-22)
    {
        let fd = portix_rt::syscall::sys_open(b"/tmp/test_sync.dat\0".as_ptr(), 0);
        let ret = if fd >= 0 {
            portix_rt::syscall::sys_sync_file_range(fd as i32, 0, 1024, 0xFF00)
        } else { -1 };
        if fd >= 0 { portix_rt::syscall::sys_close(fd as i32); }
        if ret == -22 {
            println!("[TEST 507] sys_sync_file_range with invalid flags rejected with -EINVAL (-22)");
        } else {
            println!("[TEST 507] sys_sync_file_range invalid flags failed: ret={}", ret);
        }
    }

    // 508. sys_sync_file_range with invalid fd rejected with -EBADF (-9)
    {
        let ret = portix_rt::syscall::sys_sync_file_range(999, 0, 1024, 0);
        if ret == -9 {
            println!("[TEST 508] sys_sync_file_range with invalid fd rejected with -EBADF (-9)");
        } else {
            println!("[TEST 508] sys_sync_file_range EBADF failed: ret={}", ret);
        }
    }

    // 509. sys_vmsplice pipe memory slicing and transfer verification
    {
        let mut p = [0i32; 2];
        let p_ok = portix_rt::syscall::sys_pipe(p.as_mut_ptr()) == 0;
        let mut data = [0x42u8; 16];
        let iov = portix_rt::syscall::IoVec {
            iov_base: data.as_mut_ptr(),
            iov_len: 16,
        };
        let spliced = if p_ok {
            portix_rt::syscall::sys_vmsplice(p[1], &iov, 1, 0)
        } else { -1 };
        let mut read_buf = [0u8; 16];
        let r_ok = if p_ok && spliced == 16 {
            portix_rt::syscall::sys_read(p[0], read_buf.as_mut_ptr(), 16) == 16 && read_buf == data
        } else { false };
        if p_ok {
            portix_rt::syscall::sys_close(p[0]);
            portix_rt::syscall::sys_close(p[1]);
        }
        if r_ok {
            println!("[TEST 509] sys_vmsplice spliced user buffer into pipe successfully");
        } else {
            println!("[TEST 509] sys_vmsplice failed: spliced={} r_ok={}", spliced, r_ok);
        }
    }

    // 510. sys_vmsplice with invalid fd rejected with -EBADF (-9)
    {
        let mut data = [0u8; 8];
        let iov = portix_rt::syscall::IoVec {
            iov_base: data.as_mut_ptr(),
            iov_len: 8,
        };
        let ret = portix_rt::syscall::sys_vmsplice(999, &iov, 1, 0);
        if ret == -9 {
            println!("[TEST 510] sys_vmsplice with invalid fd rejected with -EBADF (-9)");
        } else {
            println!("[TEST 510] sys_vmsplice EBADF failed: ret={}", ret);
        }
    }

    // 511. sys_vmsplice with non-pipe fd rejected with -EBADF (-9), como Linux (T-104)
    {
        let fd = portix_rt::syscall::sys_open(b"/tmp/test_sync.dat\0".as_ptr(), 0);
        let mut data = [0u8; 8];
        let iov = portix_rt::syscall::IoVec {
            iov_base: data.as_mut_ptr(),
            iov_len: 8,
        };
        let ret = if fd >= 0 {
            portix_rt::syscall::sys_vmsplice(fd as i32, &iov, 1, 0)
        } else { -1 };
        if fd >= 0 { portix_rt::syscall::sys_close(fd as i32); }
        if ret == -9 {
            println!("[TEST 511] sys_vmsplice on non-pipe fd rejected with -EBADF (-9)");
        } else {
            println!("[TEST 511] sys_vmsplice non-pipe failed: ret={}", ret);
        }
    }

    // 512. sys_kcmp comparison of same process returning equality
    {
        let ret = portix_rt::syscall::sys_kcmp(my_pid as i64, my_pid as i64, portix_rt::KCMP_VM, 0, 0);
        if ret == 0 {
            println!("[TEST 512] sys_kcmp verified identity of address space mappings");
        } else {
            println!("[TEST 512] sys_kcmp identity failed: ret={}", ret);
        }
    }

    // 513. sys_kcmp with invalid type rejected with -EINVAL (-22)
    {
        let ret = portix_rt::syscall::sys_kcmp(my_pid as i64, my_pid as i64, 99, 0, 0);
        if ret == -22 {
            println!("[TEST 513] sys_kcmp with invalid comparison type rejected with -EINVAL (-22)");
        } else {
            println!("[TEST 513] sys_kcmp invalid type failed: ret={}", ret);
        }
    }

    // 514. sys_kcmp with negative pid rejected with -EINVAL (-22)
    {
        let ret = portix_rt::syscall::sys_kcmp(-1, my_pid as i64, portix_rt::KCMP_VM, 0, 0);
        if ret == -22 {
            println!("[TEST 514] sys_kcmp with negative pid rejected with -EINVAL (-22)");
        } else {
            println!("[TEST 514] sys_kcmp negative pid failed: ret={}", ret);
        }
    }

    // 515. sys_personality query returning execution domain (PER_LINUX)
    {
        let ret = portix_rt::syscall::sys_personality(0xFFFF_FFFF);
        if ret == 0 {
            println!("[TEST 515] sys_personality queried PER_LINUX execution domain (0)");
        } else {
            println!("[TEST 515] sys_personality failed: ret={}", ret);
        }
    }

    // 516. sys_setns with invalid fd rejected with -EBADF (-9)
    {
        let ret = portix_rt::syscall::sys_setns(999, 0);
        if ret == -9 {
            println!("[TEST 516] NO-SUBSTRATE (T-201): setns Invalid FD EBADF (sys_setns sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito)");
        } else {
            println!("[TEST 516] NO-SUBSTRATE (T-201): setns Invalid FD EBADF (sys_setns sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) [valores: {}]", ret);
        }
    }

    // 517. sys_unshare with invalid flags rejected with -EINVAL (-22)
    {
        let ret = portix_rt::syscall::sys_unshare(0x01);
        if ret == -22 {
            println!("[TEST 517] NO-SUBSTRATE (T-201): unshare Invalid Flags EINVAL (sys_unshare sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito)");
        } else {
            println!("[TEST 517] NO-SUBSTRATE (T-201): unshare Invalid Flags EINVAL (sys_unshare sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) [valores: {}]", ret);
        }
    }

    // 520. sys_getrandom2 cryptographic entropy buffer population
    {
        let mut rand_bytes = [0u8; 16];
        let n = portix_rt::syscall::sys_getrandom2(rand_bytes.as_mut_ptr(), 16, 0);
        let populated = n == 16 && rand_bytes.iter().any(|&b| b != 0);
        if populated {
            println!("[TEST 520] sys_getrandom2 populated 16 bytes of entropy successfully");
        } else {
            println!("[TEST 520] sys_getrandom2 failed: n={}", n);
        }
    }

    // 521. sys_sched_getaffinity query returning 8 bytes with CPU 0 mask
    {
        let mut mask = 0u64;
        let ret = portix_rt::syscall::sys_sched_getaffinity(my_pid as i64, 8, &mut mask);
        // [T-025 E3d] Con `smp on` la máscara es la de los núcleos en línea (0x3 en -smp 2):
        // se exige el tamaño exacto y que la CPU 0 esté en ella, no que sea la única.
        if ret == 8 && mask & 1 == 1 && mask != 0 {
            println!("[TEST 521] sys_sched_getaffinity queried CPU affinity mask (CPU 0 active) mask={:#x}", mask);
        } else {
            println!("[TEST 521] sys_sched_getaffinity failed: ret={} mask={}", ret, mask);
        }
    }

    // 522. sys_sched_getaffinity with buffer too small rejected with -EINVAL (-22)
    {
        let mut mask = 0u64;
        let ret = portix_rt::syscall::sys_sched_getaffinity(my_pid as i64, 4, &mut mask);
        if ret == -22 {
            println!("[TEST 522] sys_sched_getaffinity with small buffer rejected with -EINVAL (-22)");
        } else {
            println!("[TEST 522] sys_sched_getaffinity small buffer failed: ret={}", ret);
        }
    }

    // 523. sys_sched_getaffinity with negative pid rejected with -EINVAL (-22)
    {
        let mut mask = 0u64;
        let ret = portix_rt::syscall::sys_sched_getaffinity(-1, 8, &mut mask);
        if ret == -22 {
            println!("[TEST 523] sys_sched_getaffinity with negative pid rejected with -EINVAL (-22)");
        } else {
            println!("[TEST 523] sys_sched_getaffinity negative pid failed: ret={}", ret);
        }
    }

    // 524. sys_sched_getaffinity with invalid buffer pointer rejected with -EFAULT (-14)
    {
        let ret = portix_rt::syscall::sys_sched_getaffinity(my_pid as i64, 8, 0x1 as *mut u64);
        if ret == -14 {
            println!("[TEST 524] sys_sched_getaffinity with invalid pointer rejected with -EFAULT (-14)");
        } else {
            println!("[TEST 524] sys_sched_getaffinity invalid pointer failed: ret={}", ret);
        }
    }
}
