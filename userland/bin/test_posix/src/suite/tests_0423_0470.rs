//! TEST 423 a 470, en el orden de la suite.
//!
//! Separado de `main.rs` sin cambios en el código (T-270).

use crate::*;

pub(crate) fn run(my_pid: u64) {

    // 423. sys_pidfd_send_signal Target Process Communication
    {
        let child_pid = fork();
        if child_pid == 0 {
            // Child exits cleanly
            portix_rt::exit(42);
        } else if child_pid > 0 {
            let pfd = portix_rt::syscall::sys_pidfd_open(child_pid as i32, 0);
            if pfd >= 0 {
                let sig_res = portix_rt::syscall::sys_pidfd_send_signal(pfd as i32, 0, core::ptr::null(), 0);
                let mut status = 0i32;
                let _ = waitpid(child_pid as i32, &mut status, 0);
                let _ = portix_rt::syscall::sys_close(pfd as i32);
                if sig_res == 0 {
                    println!("[TEST 423] sys_pidfd_send_signal communicated with child process successfully");
                } else {
                    println!("[TEST 423] sys_pidfd_send_signal failed: {}", sig_res);
                }
            } else {
                println!("[TEST 423] pidfd_open for child failed: {}", pfd);
            }
        } else {
            println!("[TEST 423] fork failed");
        }
    }

    // 424. sys_pidfd_send_signal Invalid Signal Rejection (EINVAL)
    {
        let pfd = portix_rt::syscall::sys_pidfd_open(my_pid as i32, 0);
        if pfd >= 0 {
            let res = portix_rt::syscall::sys_pidfd_send_signal(pfd as i32, 999, core::ptr::null(), 0);
            let _ = portix_rt::syscall::sys_close(pfd as i32);
            if res == -22 {
                println!("[TEST 424] sys_pidfd_send_signal with invalid signal rejected with -EINVAL (-22)");
            } else {
                println!("[TEST 424] sys_pidfd_send_signal invalid signal returned: {}", res);
            }
        } else {
            println!("[TEST 424] pidfd_open failed: {}", pfd);
        }
    }

    // 425. sys_pidfd_send_signal Invalid Descriptor Rejection (EBADF)
    {
        let res = portix_rt::syscall::sys_pidfd_send_signal(-1, 0, core::ptr::null(), 0);
        if res == -9 {
            println!("[TEST 425] sys_pidfd_send_signal with invalid fd rejected with -EBADF (-9)");
        } else {
            println!("[TEST 425] sys_pidfd_send_signal invalid fd returned: {}", res);
        }
    }

    // 426. sys_pidfd Poll Event Readiness on Terminated Process
    {
        let child_pid = fork();
        if child_pid == 0 {
            portix_rt::exit(0);
        } else if child_pid > 0 {
            let pfd = portix_rt::syscall::sys_pidfd_open(child_pid as i32, 0);
            if pfd >= 0 {
                let mut status = 0i32;
                let _ = waitpid(child_pid as i32, &mut status, 0);
                let mut pfd_entry = [portix_rt::PollFd {
                    fd: pfd as i32,
                    events: portix_rt::POLLIN,
                    revents: 0,
                }];
                let poll_res = portix_rt::poll(&mut pfd_entry, 0);
                let _ = portix_rt::syscall::sys_close(pfd as i32);
                if poll_res == Ok(1) && (pfd_entry[0].revents & portix_rt::POLLIN) != 0 {
                    println!("[TEST 426] poll on pidfd signaled POLLIN on process termination");
                } else {
                    println!("[TEST 426] pidfd poll failed: res={:?} revents={}", poll_res, pfd_entry[0].revents);
                }
            } else {
                println!("[TEST 426] pidfd_open failed: {}", pfd);
            }
        } else {
            println!("[TEST 426] fork failed");
        }
    }

    // 427. sys_getcpu CPU ID & NUMA Node Topology Query
    {
        let mut cpu = 999u32;
        let mut node = 999u32;
        let res = portix_rt::syscall::sys_getcpu(&mut cpu, &mut node, core::ptr::null_mut());
        if res == 0 && cpu == 0 && node == 0 {
            println!("[TEST 427] sys_getcpu reported CPU ID={} and NUMA Node={}", cpu, node);
        } else {
            println!("[TEST 427] sys_getcpu failed: res={} cpu={} node={}", res, cpu, node);
        }
    }

    // 428. sys_getcpu Invalid User Pointer Security (EFAULT)
    {
        let res = portix_rt::syscall::sys_getcpu(0x1 as *mut u32, core::ptr::null_mut(), core::ptr::null_mut());
        if res == -14 {
            println!("[TEST 428] sys_getcpu with invalid destination pointer rejected with -EFAULT (-14)");
        } else {
            println!("[TEST 428] sys_getcpu invalid pointer returned: {}", res);
        }
    }

    // 429. sys_mremap In-Place Page Mapping Expansion
    {
        let addr = portix_rt::syscall::sys_mmap(0, 4096, 3, 0x22); // PROT_READ|PROT_WRITE, MAP_PRIVATE|MAP_ANONYMOUS
        if addr > 0 {
            let uptr = addr as *mut u8;
            unsafe {
                core::ptr::copy_nonoverlapping(b"MremapExpansionData".as_ptr(), uptr, 19);
            }
            let remap_addr = portix_rt::syscall::sys_mremap(addr as usize, 4096, 8192, 0, 0);
            let matches = unsafe {
                core::slice::from_raw_parts(remap_addr as *const u8, 19) == b"MremapExpansionData"
            };
            let _ = portix_rt::syscall::sys_munmap(remap_addr as usize, 8192);
            if remap_addr > 0 && matches {
                println!("[TEST 429] sys_mremap expanded mapping 4096->8192 bytes preserving data");
            } else {
                println!("[TEST 429] sys_mremap expand failed: remap={} matches={}", remap_addr, matches);
            }
        } else {
            println!("[TEST 429] sys_mmap failed: {}", addr);
        }
    }

    // 430. sys_mremap Downward Page Mapping Shrinkage
    {
        let addr = portix_rt::syscall::sys_mmap(0, 8192, 3, 0x22);
        if addr > 0 {
            let uptr = addr as *mut u8;
            unsafe {
                core::ptr::copy_nonoverlapping(b"MremapShrinkData".as_ptr(), uptr, 16);
            }
            let remap_addr = portix_rt::syscall::sys_mremap(addr as usize, 8192, 4096, 0, 0);
            let matches = unsafe {
                core::slice::from_raw_parts(remap_addr as *const u8, 16) == b"MremapShrinkData"
            };
            let _ = portix_rt::syscall::sys_munmap(remap_addr as usize, 4096);
            if remap_addr == addr && matches {
                println!("[TEST 430] sys_mremap shrank mapping 8192->4096 bytes cleanly");
            } else {
                println!("[TEST 430] sys_mremap shrink failed: remap={} addr={} matches={}", remap_addr, addr, matches);
            }
        } else {
            println!("[TEST 430] sys_mmap failed: {}", addr);
        }
    }

    // 431. sys_mremap Unaligned Address Rejection (EINVAL)
    {
        let res = portix_rt::syscall::sys_mremap(0x12345, 4096, 8192, 0, 0);
        if res == -22 {
            println!("[TEST 431] sys_mremap with unaligned address rejected with -EINVAL (-22)");
        } else {
            println!("[TEST 431] sys_mremap unaligned returned: {}", res);
        }
    }

    // 432. sys_mremap Zero Length Rejection (EINVAL)
    {
        let res = portix_rt::syscall::sys_mremap(0x20000000, 0, 4096, 0, 0);
        if res == -22 {
            println!("[TEST 432] sys_mremap with zero length rejected with -EINVAL (-22)");
        } else {
            println!("[TEST 432] sys_mremap zero length returned: {}", res);
        }
    }

    // 433. sys_mremap Dynamic Relocation with MREMAP_MAYMOVE
    {
        let addr = portix_rt::syscall::sys_mmap(0, 4096, 3, 0x22);
        if addr > 0 {
            let uptr = addr as *mut u8;
            unsafe {
                core::ptr::copy_nonoverlapping(b"MremapMayMovePayload".as_ptr(), uptr, 20);
            }
            let remap_addr = portix_rt::syscall::sys_mremap(addr as usize, 4096, 16384, portix_rt::MREMAP_MAYMOVE, 0);
            let matches = unsafe {
                core::slice::from_raw_parts(remap_addr as *const u8, 20) == b"MremapMayMovePayload"
            };
            let _ = portix_rt::syscall::sys_munmap(remap_addr as usize, 16384);
            if remap_addr > 0 && matches {
                println!("[TEST 433] sys_mremap(MREMAP_MAYMOVE) relocated mapping and preserved payload");
            } else {
                println!("[TEST 433] sys_mremap maymove failed: remap={} matches={}", remap_addr, matches);
            }
        } else {
            println!("[TEST 433] sys_mmap failed: {}", addr);
        }
    }

    // 434. Pipe Ring Buffer Circular Modulo Churn & Stress
    {
        let mut p = [0i32; 2];
        if portix_rt::syscall::sys_pipe(p.as_mut_ptr()) == 0 {
            let mut ok = true;
            for i in 0..64u8 {
                let chunk = [i; 32];
                let nw = portix_rt::syscall::sys_write(p[1], chunk.as_ptr(), 32);
                let mut rbuf = [0u8; 32];
                let nr = portix_rt::syscall::sys_read(p[0], rbuf.as_mut_ptr(), 32);
                if nw != 32 || nr != 32 || rbuf[0] != i {
                    ok = false;
                    break;
                }
            }
            let _ = portix_rt::syscall::sys_close(p[0]);
            let _ = portix_rt::syscall::sys_close(p[1]);
            if ok {
                println!("[TEST 434] Pipe circular ring buffer successfully handled 64 roundtrips of continuous churn");
            } else {
                println!("[TEST 434] Pipe circular churn failed");
            }
        } else {
            println!("[TEST 434] pipe failed");
        }
    }

    // 435. Ultimate Kernel Resilience & Descriptor Density Invariance
    {
        let mut fds = alloc::vec::Vec::new();
        for _ in 0..16 {
            let fd = portix_rt::syscall::sys_open(b"/dev/null\0".as_ptr(), 2) as i32;
            if fd >= 0 {
                fds.push(fd);
            }
        }
        let total_opened = fds.len();
        for fd in fds {
            let _ = portix_rt::syscall::sys_close(fd);
        }
        let re_fd = portix_rt::syscall::sys_open(b"/dev/null\0".as_ptr(), 2) as i32;
        let reusable = re_fd >= 0;
        if reusable {
            let _ = portix_rt::syscall::sys_close(re_fd);
        }
        if total_opened == 16 && reusable {
            println!("[TEST 435] comprobado con llamadas reales: open");
        } else {
            println!("[TEST 435] Ultimate resilience failed: opened={} reusable={}", total_opened, reusable);
        }
    }

    // 436. sys_ppoll with Positive Timeout and Descriptor Monitoring
    {
        let mut p = [0i32; 2];
        if portix_rt::syscall::sys_pipe(p.as_mut_ptr()) == 0 {
            let msg = b"PpollData";
            let _ = portix_rt::syscall::sys_write(p[1], msg.as_ptr(), msg.len());
            let mut fds = [portix_rt::PollFd {
                fd: p[0],
                events: portix_rt::POLLIN,
                revents: 0,
            }];
            let ts = portix_rt::Timespec { tv_sec: 0, tv_nsec: 10_000_000 };
            let res = portix_rt::syscall::sys_ppoll(fds.as_mut_ptr(), 1, &ts, core::ptr::null());
            let _ = portix_rt::syscall::sys_close(p[0]);
            let _ = portix_rt::syscall::sys_close(p[1]);
            if res == 1 && (fds[0].revents & portix_rt::POLLIN) != 0 {
                println!("[TEST 436] sys_ppoll detected POLLIN with high-precision timespec timeout");
            } else {
                println!("[TEST 436] sys_ppoll failed: res={} revents={}", res, fds[0].revents);
            }
        } else {
            println!("[TEST 436] pipe failed");
        }
    }

    // 437. sys_ppoll Immediate Return with Zero Timeout
    {
        let mut fds = [portix_rt::PollFd {
            fd: 1, // stdout
            events: portix_rt::POLLOUT,
            revents: 0,
        }];
        let ts = portix_rt::Timespec { tv_sec: 0, tv_nsec: 0 };
        let res = portix_rt::syscall::sys_ppoll(fds.as_mut_ptr(), 1, &ts, core::ptr::null());
        if res == 1 && (fds[0].revents & portix_rt::POLLOUT) != 0 {
            println!("[TEST 437] sys_ppoll zero timeout immediate return verified");
        } else {
            println!("[TEST 437] sys_ppoll zero timeout returned: res={}", res);
        }
    }

    // 438. sys_ppoll Invalid Timespec Rejection (EINVAL)
    {
        let mut fds = [portix_rt::PollFd { fd: 0, events: portix_rt::POLLIN, revents: 0 }];
        let bad_ts = portix_rt::Timespec { tv_sec: 0, tv_nsec: 1_500_000_000 };
        let res = portix_rt::syscall::sys_ppoll(fds.as_mut_ptr(), 1, &bad_ts, core::ptr::null());
        if res == -22 {
            println!("[TEST 438] sys_ppoll with invalid tv_nsec rejected with -EINVAL (-22)");
        } else {
            println!("[TEST 438] sys_ppoll invalid timespec returned: {}", res);
        }
    }

    // 439. sys_ppoll Invalid Pointer Security (EFAULT)
    {
        let res = portix_rt::syscall::sys_ppoll(0x1 as *mut portix_rt::PollFd, 1, core::ptr::null(), core::ptr::null());
        if res == -14 {
            println!("[TEST 439] sys_ppoll with invalid pointer rejected with -EFAULT (-14)");
        } else {
            println!("[TEST 439] sys_ppoll invalid pointer returned: {}", res);
        }
    }

    // 440. sys_fstatfs Open Descriptor Filesystem Metrics
    {
        let fd = portix_rt::syscall::sys_open(b"/etc/passwd\0".as_ptr(), 0) as i32;
        if fd >= 0 {
            let mut stfs = portix_rt::Statvfs::default();
            let res = portix_rt::syscall::sys_fstatfs(fd, &mut stfs);
            let _ = portix_rt::syscall::sys_close(fd);
            if res == 0 && stfs.f_bsize > 0 {
                println!("[TEST 440] sys_fstatfs queried filesystem metrics: bsize={} blocks={}", stfs.f_bsize, stfs.f_blocks);
            } else {
                println!("[TEST 440] sys_fstatfs failed: res={} bsize={}", res, stfs.f_bsize);
            }
        } else {
            println!("[TEST 440] open /etc/passwd failed: {}", fd);
        }
    }

    // 441. sys_fstatfs Invalid Descriptor Rejection (EBADF)
    {
        let mut stfs = portix_rt::Statvfs::default();
        let res = portix_rt::syscall::sys_fstatfs(-1, &mut stfs);
        if res == -9 {
            println!("[TEST 441] sys_fstatfs with invalid fd rejected with -EBADF (-9)");
        } else {
            println!("[TEST 441] sys_fstatfs invalid fd returned: {}", res);
        }
    }

    // 442. sys_readahead File Cache Preload Initiation
    {
        let fd = portix_rt::syscall::sys_open(b"/etc/passwd\0".as_ptr(), 0) as i32;
        if fd >= 0 {
            let res = portix_rt::syscall::sys_readahead(fd, 0, 512);
            let _ = portix_rt::syscall::sys_close(fd);
            if res == 0 {
                println!("[TEST 442] sys_readahead initiated page cache readahead cleanly");
            } else {
                println!("[TEST 442] sys_readahead failed: {}", res);
            }
        } else {
            println!("[TEST 442] open /etc/passwd failed: {}", fd);
        }
    }

    // 443. sys_readahead Negative Offset Rejection (EINVAL)
    {
        // [2.2.0] Sobre un fichero regular legible: en stdout manda antes el modo de acceso.
        let fd = portix_rt::syscall::sys_open(b"/etc/passwd\0".as_ptr(), 0) as i32;
        let res = if fd >= 0 { portix_rt::syscall::sys_readahead(fd, -100, 512) } else { fd as i64 };
        if fd >= 0 { portix_rt::syscall::sys_close(fd); }
        if res == -22 {
            println!("[TEST 443] sys_readahead with negative offset rejected with -EINVAL (-22)");
        } else {
            println!("[TEST 443] sys_readahead negative offset returned: {}", res);
        }
    }

    // 444. sys_readahead Invalid Descriptor Rejection (EBADF)
    {
        let res = portix_rt::syscall::sys_readahead(-1, 0, 512);
        if res == -9 {
            println!("[TEST 444] sys_readahead with invalid fd rejected with -EBADF (-9)");
        } else {
            println!("[TEST 444] sys_readahead invalid fd returned: {}", res);
        }
    }

    // 445. sys_epoll_pwait Event Waiting on Epoll Instance
    {
        let epfd = portix_rt::syscall::sys_epoll_create1(0);
        let mut p = [0i32; 2];
        if epfd >= 0 && portix_rt::syscall::sys_pipe(p.as_mut_ptr()) == 0 {
            let mut ev = portix_rt::EpollEvent { events: portix_rt::POLLIN as u32, data: 0x42 };
            let _ = portix_rt::syscall::sys_epoll_ctl(epfd as i32, 1, p[0], &mut ev);
            let _ = portix_rt::syscall::sys_write(p[1], b"EpollData".as_ptr(), 9);

            let mut out_events = [portix_rt::EpollEvent { events: 0, data: 0 }];
            let res = portix_rt::syscall::sys_epoll_pwait(epfd as i32, out_events.as_mut_ptr(), 1, 10, core::ptr::null());
            let _ = portix_rt::syscall::sys_close(p[0]);
            let _ = portix_rt::syscall::sys_close(p[1]);
            let _ = portix_rt::syscall::sys_close(epfd as i32);
            if res == 1 && out_events[0].data == 0x42 {
                println!("[TEST 445] sys_epoll_pwait collected readiness event for epfd");
            } else {
                println!("[TEST 445] sys_epoll_pwait failed: res={} data=0x{:x}", res, out_events[0].data);
            }
        } else {
            println!("[TEST 445] epoll or pipe creation failed");
        }
    }

    // 446. sys_epoll_pwait Invalid Epfd Rejection (EBADF)
    {
        let mut out_events = [portix_rt::EpollEvent { events: 0, data: 0 }];
        let res = portix_rt::syscall::sys_epoll_pwait(-1, out_events.as_mut_ptr(), 1, 0, core::ptr::null());
        if res == -9 {
            println!("[TEST 446] sys_epoll_pwait with invalid epfd rejected with -EBADF (-9)");
        } else {
            println!("[TEST 446] sys_epoll_pwait invalid epfd returned: {}", res);
        }
    }

    // 447. sys_preadv Vectored Reading at Specific Offset
    {
        let path = b"/tmp/preadv_test.txt\0";
        let fd = portix_rt::syscall::sys_open(path.as_ptr(), 0x0042) as i32;
        if fd >= 0 {
            let msg = b"AAAABBBBCCCCDDDD";
            let _ = portix_rt::syscall::sys_write(fd, msg.as_ptr(), msg.len());
            let mut b1 = [0u8; 4];
            let mut b2 = [0u8; 4];
            let iovs = [
                portix_rt::IoVec { iov_base: b1.as_mut_ptr(), iov_len: 4 },
                portix_rt::IoVec { iov_base: b2.as_mut_ptr(), iov_len: 4 },
            ];
            // Read at offset 4: should get "BBBB" into b1 and "CCCC" into b2
            let nr = portix_rt::syscall::sys_preadv(fd, iovs.as_ptr(), 2, 4);
            let _ = portix_rt::syscall::sys_close(fd);
            let _ = portix_rt::syscall::sys_unlink(path.as_ptr());
            if nr == 8 && &b1 == b"BBBB" && &b2 == b"CCCC" {
                println!("[TEST 447] sys_preadv read 8 bytes into 2 vectors at offset 4 successfully");
            } else {
                println!("[TEST 447] sys_preadv failed: nr={} b1={:?} b2={:?}", nr, b1, b2);
            }
        } else {
            println!("[TEST 447] open preadv failed: {}", fd);
        }
    }

    // 448. sys_preadv Negative Offset Rejection (EINVAL)
    {
        let iovs = [portix_rt::IoVec { iov_base: 0x1000 as *mut u8, iov_len: 10 }];
        let res = portix_rt::syscall::sys_preadv(0, iovs.as_ptr(), 1, -5);
        if res == -22 {
            println!("[TEST 448] sys_preadv with negative offset rejected with -EINVAL (-22)");
        } else {
            println!("[TEST 448] sys_preadv negative offset returned: {}", res);
        }
    }

    // 449. sys_preadv Invalid Iovcnt Rejection (EINVAL)
    {
        let iovs = [portix_rt::IoVec { iov_base: 0x1000 as *mut u8, iov_len: 10 }];
        let res = portix_rt::syscall::sys_preadv(0, iovs.as_ptr(), -1, 0);
        if res == -22 {
            println!("[TEST 449] sys_preadv with negative iovcnt rejected with -EINVAL (-22)");
        } else {
            println!("[TEST 449] sys_preadv negative iovcnt returned: {}", res);
        }
    }

    // 450. sys_preadv Invalid Buffer Pointer Security (EFAULT)
    {
        let res = portix_rt::syscall::sys_preadv(0, 0x1 as *const portix_rt::IoVec, 1, 0);
        if res == -14 {
            println!("[TEST 450] sys_preadv with invalid iovec pointer rejected with -EFAULT (-14)");
        } else {
            println!("[TEST 450] sys_preadv invalid pointer returned: {}", res);
        }
    }

    // 451. sys_pwritev Vectored Writing at Specific Offset
    {
        let path = b"/tmp/pwritev_test.txt\0";
        let fd = portix_rt::syscall::sys_open(path.as_ptr(), 0x0042) as i32;
        if fd >= 0 {
            let v1 = b"HELO";
            let v2 = b"PORT";
            let iovs = [
                portix_rt::IoVec { iov_base: v1.as_ptr() as *mut u8, iov_len: 4 },
                portix_rt::IoVec { iov_base: v2.as_ptr() as *mut u8, iov_len: 4 },
            ];
            let nw = portix_rt::syscall::sys_pwritev(fd, iovs.as_ptr(), 2, 0);
            let _ = portix_rt::syscall::sys_close(fd);

            let fd_read = portix_rt::syscall::sys_open(path.as_ptr(), 0) as i32;
            let mut read_buf = [0u8; 8];
            let nr = if fd_read >= 0 {
                let r = portix_rt::syscall::sys_read(fd_read, read_buf.as_mut_ptr(), 8);
                let _ = portix_rt::syscall::sys_close(fd_read);
                r
            } else {
                -1
            };
            let _ = portix_rt::syscall::sys_unlink(path.as_ptr());
            if nw == 8 && nr == 8 && &read_buf == b"HELOPORT" {
                println!("[TEST 451] sys_pwritev wrote 8 bytes across 2 vectors at offset 0 successfully");
            } else {
                println!("[TEST 451] sys_pwritev failed: nw={} nr={} buf={:?}", nw, nr, read_buf);
            }
        } else {
            println!("[TEST 451] open pwritev failed: {}", fd);
        }
    }

    // 452. sys_pwritev Negative Offset Rejection (EINVAL)
    {
        let iovs = [portix_rt::IoVec { iov_base: 0x1000 as *mut u8, iov_len: 10 }];
        let res = portix_rt::syscall::sys_pwritev(1, iovs.as_ptr(), 1, -1);
        if res == -22 {
            println!("[TEST 452] sys_pwritev with negative offset rejected with -EINVAL (-22)");
        } else {
            println!("[TEST 452] sys_pwritev negative offset returned: {}", res);
        }
    }

    // 453. sys_pwritev Invalid Iovcnt Rejection (EINVAL)
    {
        let iovs = [portix_rt::IoVec { iov_base: 0x1000 as *mut u8, iov_len: 10 }];
        let res = portix_rt::syscall::sys_pwritev(1, iovs.as_ptr(), 2000, 0);
        if res == -22 {
            println!("[TEST 453] sys_pwritev with excessive iovcnt rejected with -EINVAL (-22)");
        } else {
            println!("[TEST 453] sys_pwritev excessive iovcnt returned: {}", res);
        }
    }

    // 454. sys_pwritev Invalid Buffer Pointer Security (EFAULT)
    {
        let res = portix_rt::syscall::sys_pwritev(1, 0x1 as *const portix_rt::IoVec, 1, 0);
        if res == -14 {
            println!("[TEST 454] sys_pwritev with invalid iovec pointer rejected with -EFAULT (-14)");
        } else {
            println!("[TEST 454] sys_pwritev invalid pointer returned: {}", res);
        }
    }

    // 455. sys_faccessat2 Path Accessibility Verification
    {
        let res = portix_rt::syscall::sys_faccessat2(-100, b"/etc/passwd\0".as_ptr(), 4, 0); // R_OK
        if res == 0 {
            println!("[TEST 455] sys_faccessat2 verified read accessibility for /etc/passwd");
        } else {
            println!("[TEST 455] sys_faccessat2 failed: res={}", res);
        }
    }

    // 456. sys_msync Storage Synchronization on Mapped Memory
    {
        let addr = portix_rt::syscall::sys_mmap(0, 4096, 3, 0x22);
        if addr > 0 {
            let res = portix_rt::syscall::sys_msync(addr as usize, 4096, portix_rt::MS_SYNC);
            let _ = portix_rt::syscall::sys_munmap(addr as usize, 4096);
            if res == 0 {
                println!("[TEST 456] sys_msync synchronized mapped memory region with MS_SYNC");
            } else {
                println!("[TEST 456] sys_msync failed: {}", res);
            }
        } else {
            println!("[TEST 456] mmap failed: {}", addr);
        }
    }

    // 457. sys_msync Unaligned Address Rejection (EINVAL)
    {
        let res = portix_rt::syscall::sys_msync(0x1234, 4096, portix_rt::MS_SYNC);
        if res == -22 {
            println!("[TEST 457] sys_msync with unaligned address rejected with -EINVAL (-22)");
        } else {
            println!("[TEST 457] sys_msync unaligned returned: {}", res);
        }
    }

    // 458. sys_msync Invalid Flags Rejection (EINVAL)
    {
        let res = portix_rt::syscall::sys_msync(0x20000000, 4096, portix_rt::MS_ASYNC | portix_rt::MS_SYNC);
        if res == -22 {
            println!("[TEST 458] sys_msync with conflicting flags rejected with -EINVAL (-22)");
        } else {
            println!("[TEST 458] sys_msync conflicting flags returned: {}", res);
        }
    }

    // 459. sys_mincore Page Residency Query
    {
        // [b191/T-014] mmap anonimo es perezoso: la pagina NO reside hasta tocarla (0), y reside tras escribirla (1)
        let addr = portix_rt::syscall::sys_mmap(0, 4096, 3, 0x22);
        if addr > 0 {
            let mut vec = [0u8; 1];
            let r0 = portix_rt::syscall::sys_mincore(addr as usize, 4096, vec.as_mut_ptr());
            let before = vec[0];
            unsafe { core::ptr::write_volatile(addr as *mut u8, 0x5A); }
            let res = portix_rt::syscall::sys_mincore(addr as usize, 4096, vec.as_mut_ptr());
            let _ = portix_rt::syscall::sys_munmap(addr as usize, 4096);
            if r0 == 0 && before == 0 && res == 0 && vec[0] == 1 {
                println!("[TEST 459] sys_mincore verified mapped page residency in physical RAM");
            } else {
                println!("[TEST 459] sys_mincore failed: res={} vec[0]={}", res, vec[0]);
            }
        } else {
            println!("[TEST 459] mmap failed: {}", addr);
        }
    }

    // 460. sys_mincore Unaligned Address Rejection (EINVAL)
    {
        let mut vec = [0u8; 1];
        let res = portix_rt::syscall::sys_mincore(0x5678, 4096, vec.as_mut_ptr());
        if res == -22 {
            println!("[TEST 460] sys_mincore with unaligned address rejected with -EINVAL (-22)");
        } else {
            println!("[TEST 460] sys_mincore unaligned returned: {}", res);
        }
    }

    // 461. sys_mincore Invalid Destination Pointer Security (EFAULT)
    {
        let res = portix_rt::syscall::sys_mincore(0x20000000, 4096, 0x1 as *mut u8);
        if res == -14 {
            println!("[TEST 461] sys_mincore with invalid destination pointer rejected with -EFAULT (-14)");
        } else {
            println!("[TEST 461] sys_mincore invalid pointer returned: {}", res);
        }
    }

    // 462. sys_madvise Memory Access Hints
    {
        let addr = portix_rt::syscall::sys_mmap(0, 4096, 3, 0x22);
        if addr > 0 {
            let r1 = portix_rt::syscall::sys_madvise(addr as usize, 4096, portix_rt::MADV_SEQUENTIAL);
            let r2 = portix_rt::syscall::sys_madvise(addr as usize, 4096, portix_rt::MADV_WILLNEED);
            let _ = portix_rt::syscall::sys_munmap(addr as usize, 4096);
            if r1 == 0 && r2 == 0 {
                println!("[TEST 462] sys_madvise applied MADV_SEQUENTIAL and MADV_WILLNEED hints successfully");
            } else {
                println!("[TEST 462] sys_madvise failed: r1={} r2={}", r1, r2);
            }
        } else {
            println!("[TEST 462] mmap failed: {}", addr);
        }
    }

    // 463. sys_madvise MADV_DONTNEED Zeroes Anonymous Pages
    {
        let addr = portix_rt::syscall::sys_mmap(0, 4096, 3, 0x22);
        if addr > 0 {
            let uptr = addr as *mut u8;
            unsafe {
                core::ptr::write_bytes(uptr, 0xAA, 64);
            }
            let res = portix_rt::syscall::sys_madvise(addr as usize, 4096, portix_rt::MADV_DONTNEED);
            let is_zero = unsafe {
                core::slice::from_raw_parts(uptr, 64).iter().all(|&b| b == 0)
            };
            let _ = portix_rt::syscall::sys_munmap(addr as usize, 4096);
            if res == 0 && is_zero {
                println!("[TEST 463] sys_madvise(MADV_DONTNEED) zeroed anonymous memory page contents");
            } else {
                println!("[TEST 463] sys_madvise dontneed failed: res={} is_zero={}", res, is_zero);
            }
        } else {
            println!("[TEST 463] mmap failed: {}", addr);
        }
    }

    // 464. sys_madvise Invalid Advice Rejection (EINVAL)
    {
        let res = portix_rt::syscall::sys_madvise(0x20000000, 4096, 9999);
        if res == -22 {
            println!("[TEST 464] sys_madvise with invalid advice rejected with -EINVAL (-22)");
        } else {
            println!("[TEST 464] sys_madvise invalid advice returned: {}", res);
        }
    }

    // 465. sys_madvise Unaligned Address Rejection (EINVAL)
    {
        let res = portix_rt::syscall::sys_madvise(0x1111, 4096, portix_rt::MADV_NORMAL);
        if res == -22 {
            println!("[TEST 465] sys_madvise with unaligned address rejected with -EINVAL (-22)");
        } else {
            println!("[TEST 465] sys_madvise unaligned returned: {}", res);
        }
    }

    // 466. sys_mlock & sys_munlock Memory Locking Round-Trip
    {
        let addr = portix_rt::syscall::sys_mmap(0, 4096, 3, 0x22);
        if addr > 0 {
            let l_res = portix_rt::syscall::sys_mlock(addr as usize, 4096);
            let u_res = portix_rt::syscall::sys_munlock(addr as usize, 4096);
            let _ = portix_rt::syscall::sys_munmap(addr as usize, 4096);
            if l_res == 0 && u_res == 0 {
                println!("[TEST 466] sys_mlock and sys_munlock locked and unlocked physical pages cleanly");
            } else {
                println!("[TEST 466] mlock/munlock failed: l={} u={}", l_res, u_res);
            }
        } else {
            println!("[TEST 466] mmap failed: {}", addr);
        }
    }

    // 467. sys_mlock: direccion sin alinear se redondea (Linux); sin mapeo, -ENOMEM
    {
        let pag = portix_rt::syscall::sys_mmap(0, 8192, 3, 0x22);
        let base = if pag > 0 { pag as usize } else { 0 };
        let inside = if base != 0 { portix_rt::syscall::sys_mlock(base + 0x333, 4096) } else { -1 };
        let outside = portix_rt::syscall::sys_mlock(0x3333, 4096);
        if pag > 0 { let _ = portix_rt::syscall::sys_munmap(base, 8192); }
        if inside == 0 && outside == -12 {
            println!("[TEST 467] sys_mlock unaligned address rounded down (0) and unmapped range rejected with -ENOMEM (-12)");
        } else {
            println!("[TEST 467] sys_mlock unaligned failed: dentro={} fuera={}", inside, outside);
        }
    }

    // 468. sys_mlockall Flag Handling
    {
        let res = portix_rt::syscall::sys_mlockall(portix_rt::MCL_CURRENT | portix_rt::MCL_FUTURE);
        if res == 0 {
            println!("[TEST 468] sys_mlockall enabled MCL_CURRENT and MCL_FUTURE address space locking");
        } else {
            println!("[TEST 468] sys_mlockall failed: {}", res);
        }
    }

    // 469. sys_mlockall Invalid Flags Rejection (EINVAL)
    {
        let res = portix_rt::syscall::sys_mlockall(0x80);
        if res == -22 {
            println!("[TEST 469] sys_mlockall with invalid flags rejected with -EINVAL (-22)");
        } else {
            println!("[TEST 469] sys_mlockall invalid flags returned: {}", res);
        }
    }

    // 470. sys_munlockall Clean Deactivation
    {
        let res = portix_rt::syscall::sys_munlockall();
        if res == 0 {
            println!("[TEST 470] sys_munlockall successfully unlocked all process mappings");
        } else {
            println!("[TEST 470] sys_munlockall failed: {}", res);
        }
    }
}
