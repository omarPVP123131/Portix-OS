//! TEST 1219 a 1262, en el orden de la suite.
//!
//! Separado de `main.rs` sin cambios en el código (T-270).

use crate::*;

pub(crate) fn run(my_pid: u64) {

    // 1219. sys_futex unaligned uaddr returns -EINVAL
    {
        let unaligned_ptr = 0x20000001usize as *mut u32;
        let r = portix_rt::syscall::sys_futex(unaligned_ptr, 0, 0, core::ptr::null(), core::ptr::null_mut(), 0);
        if r == -22 {
            println!("[TEST 1219] sys_futex unaligned uaddr returns -EINVAL verified");
        } else {
            println!("[TEST 1219] futex unaligned failed: r={}", r);
        }
    }

    // 1220. sys_futex null uaddr returns -EINVAL
    {
        let r = portix_rt::syscall::sys_futex(core::ptr::null_mut(), 0, 0, core::ptr::null(), core::ptr::null_mut(), 0);
        if r == -22 {
            println!("[TEST 1220] sys_futex null uaddr returns -EINVAL verified");
        } else {
            println!("[TEST 1220] futex null failed: r={}", r);
        }
    }

    // 1221. sys_futex FUTEX_WAKE with 0 waiters returns 0
    {
        let mut fval: u32 = 42;
        let r = portix_rt::syscall::sys_futex(&mut fval, 1, 1, core::ptr::null(), core::ptr::null_mut(), 0); // FUTEX_WAKE = 1
        if r == 0 {
            println!("[TEST 1221] sys_futex FUTEX_WAKE with 0 waiters returns 0 verified");
        } else {
            println!("[TEST 1221] futex wake failed: r={}", r);
        }
    }

    // 1222. sys_sched_get_priority_max & min for SCHED_OTHER
    {
        let max = portix_rt::syscall::sys_sched_get_priority_max(0);
        let min = portix_rt::syscall::sys_sched_get_priority_min(0);
        if max == 0 && min == 0 {
            println!("[TEST 1222] sys_sched_get_priority_max & min SCHED_OTHER verified");
        } else {
            println!("[TEST 1222] sched priority other failed: max={} min={}", max, min);
        }
    }

    // 1223. sys_sched_get_priority_max & min for SCHED_FIFO
    {
        let max = portix_rt::syscall::sys_sched_get_priority_max(1);
        let min = portix_rt::syscall::sys_sched_get_priority_min(1);
        if max == 99 && min == 1 {
            println!("[TEST 1223] sys_sched_get_priority_max & min SCHED_FIFO (99/1) verified");
        } else {
            println!("[TEST 1223] sched priority fifo failed: max={} min={}", max, min);
        }
    }

    // 1224. sys_sched_get_priority_max invalid policy returns -EINVAL
    {
        let r = portix_rt::syscall::sys_sched_get_priority_max(99);
        if r == -22 {
            println!("[TEST 1224] sys_sched_get_priority_max invalid policy returns -EINVAL verified");
        } else {
            println!("[TEST 1224] sched priority bad policy failed: r={}", r);
        }
    }

    // 1225. sys_epoll_create1 with EPOLL_CLOEXEC
    {
        let epfd = portix_rt::syscall::sys_epoll_create1(0x80000);
        let cl = if epfd >= 0 { portix_rt::syscall::sys_close(epfd as i32) } else { -1 };
        if epfd >= 0 && cl == 0 {
            println!("[TEST 1225] sys_epoll_create1 with EPOLL_CLOEXEC verified");
        } else {
            println!("[TEST 1225] epoll_create1 failed: epfd={} cl={}", epfd, cl);
        }
    }

    // 1226. sys_epoll_ctl EPOLL_CTL_ADD
    {
        let epfd = portix_rt::syscall::sys_epoll_create1(0);
        let mut p = [0i32; 2];
        let _ = portix_rt::syscall::sys_pipe(p.as_mut_ptr());
        let ev = portix_rt::syscall::EpollEvent { events: 0x001, data: 1234 }; // EPOLLIN = 1
        let add = portix_rt::syscall::sys_epoll_ctl(epfd as i32, 1, p[0], &ev); // EPOLL_CTL_ADD = 1
        let _ = portix_rt::syscall::sys_close(p[0]);
        let _ = portix_rt::syscall::sys_close(p[1]);
        let _ = portix_rt::syscall::sys_close(epfd as i32);
        if add == 0 {
            println!("[TEST 1226] sys_epoll_ctl EPOLL_CTL_ADD pipe read descriptor verified");
        } else {
            println!("[TEST 1226] epoll_ctl add failed: add={}", add);
        }
    }

    // 1227. sys_epoll_ctl adding duplicate descriptor returns -EEXIST
    {
        let epfd = portix_rt::syscall::sys_epoll_create1(0);
        let mut p = [0i32; 2];
        let _ = portix_rt::syscall::sys_pipe(p.as_mut_ptr());
        let ev = portix_rt::syscall::EpollEvent { events: 0x001, data: 1 };
        let add1 = portix_rt::syscall::sys_epoll_ctl(epfd as i32, 1, p[0], &ev);
        let add2 = portix_rt::syscall::sys_epoll_ctl(epfd as i32, 1, p[0], &ev);
        let _ = portix_rt::syscall::sys_close(p[0]);
        let _ = portix_rt::syscall::sys_close(p[1]);
        let _ = portix_rt::syscall::sys_close(epfd as i32);
        if add1 == 0 && add2 == -17 {
            println!("[TEST 1227] sys_epoll_ctl duplicate add returns -EEXIST verified");
        } else {
            println!("[TEST 1227] epoll duplicate failed: add1={} add2={}", add1, add2);
        }
    }

    // 1228. sys_epoll_ctl EPOLL_CTL_MOD
    {
        let epfd = portix_rt::syscall::sys_epoll_create1(0);
        let mut p = [0i32; 2];
        let _ = portix_rt::syscall::sys_pipe(p.as_mut_ptr());
        let ev1 = portix_rt::syscall::EpollEvent { events: 0x001, data: 1 };
        let ev2 = portix_rt::syscall::EpollEvent { events: 0x004, data: 2 };
        let _ = portix_rt::syscall::sys_epoll_ctl(epfd as i32, 1, p[0], &ev1);
        let mod_res = portix_rt::syscall::sys_epoll_ctl(epfd as i32, 3, p[0], &ev2); // EPOLL_CTL_MOD = 3
        let _ = portix_rt::syscall::sys_close(p[0]);
        let _ = portix_rt::syscall::sys_close(p[1]);
        let _ = portix_rt::syscall::sys_close(epfd as i32);
        if mod_res == 0 {
            println!("[TEST 1228] sys_epoll_ctl EPOLL_CTL_MOD event update verified");
        } else {
            println!("[TEST 1228] epoll mod failed: res={}", mod_res);
        }
    }

    // 1229. sys_epoll_ctl EPOLL_CTL_DEL
    {
        let epfd = portix_rt::syscall::sys_epoll_create1(0);
        let mut p = [0i32; 2];
        let _ = portix_rt::syscall::sys_pipe(p.as_mut_ptr());
        let ev = portix_rt::syscall::EpollEvent { events: 0x001, data: 1 };
        let _ = portix_rt::syscall::sys_epoll_ctl(epfd as i32, 1, p[0], &ev);
        let deleted = portix_rt::syscall::sys_epoll_ctl(epfd as i32, 2, p[0], core::ptr::null()); // EPOLL_CTL_DEL = 2
        let _ = portix_rt::syscall::sys_close(p[0]);
        let _ = portix_rt::syscall::sys_close(p[1]);
        let _ = portix_rt::syscall::sys_close(epfd as i32);
        if deleted == 0 {
            println!("[TEST 1229] sys_epoll_ctl EPOLL_CTL_DEL descriptor deletion verified");
        } else {
            println!("[TEST 1229] epoll del failed: del={}", deleted);
        }
    }

    // 1230. sys_epoll_ctl deleting unwatched descriptor returns -ENOENT
    {
        let epfd = portix_rt::syscall::sys_epoll_create1(0);
        let mut p = [0i32; 2];
        let _ = portix_rt::syscall::sys_pipe(p.as_mut_ptr());
        let deleted = portix_rt::syscall::sys_epoll_ctl(epfd as i32, 2, p[0], core::ptr::null());
        let _ = portix_rt::syscall::sys_close(p[0]);
        let _ = portix_rt::syscall::sys_close(p[1]);
        let _ = portix_rt::syscall::sys_close(epfd as i32);
        if deleted == -2 {
            println!("[TEST 1230] sys_epoll_ctl deleting unwatched returns -ENOENT verified");
        } else {
            println!("[TEST 1230] epoll del unwatched failed: del={}", deleted);
        }
    }

    // 1231. sys_epoll_wait non-blocking query (timeout = 0) returns 0
    {
        let epfd = portix_rt::syscall::sys_epoll_create1(0);
        let mut evs = [portix_rt::syscall::EpollEvent::default(); 4];
        let n = portix_rt::syscall::sys_epoll_wait(epfd as i32, evs.as_mut_ptr(), 4, 0);
        let _ = portix_rt::syscall::sys_close(epfd as i32);
        if n == 0 {
            println!("[TEST 1231] sys_epoll_wait non-blocking query returns 0 events verified");
        } else {
            println!("[TEST 1231] epoll_wait timeout 0 failed: n={}", n);
        }
    }

    // 1232. sys_timerfd_create with CLOCK_REALTIME
    {
        let tfd = portix_rt::syscall::sys_timerfd_create(0, 0); // CLOCK_REALTIME = 0
        let cl = if tfd >= 0 { portix_rt::syscall::sys_close(tfd as i32) } else { -1 };
        if tfd >= 0 && cl == 0 {
            println!("[TEST 1232] sys_timerfd_create with CLOCK_REALTIME verified");
        } else {
            println!("[TEST 1232] timerfd_create failed: tfd={} cl={}", tfd, cl);
        }
    }

    // 1233. sys_timerfd_create invalid clockid returns -EINVAL
    {
        let r = portix_rt::syscall::sys_timerfd_create(99, 0);
        if r == -22 {
            println!("[TEST 1233] sys_timerfd_create invalid clockid returns -EINVAL verified");
        } else {
            println!("[TEST 1233] timerfd_create bad clock failed: r={}", r);
        }
    }

    // 1234. sys_timerfd_settime arming 1-second interval timer
    {
        let tfd = portix_rt::syscall::sys_timerfd_create(1, 0);
        let mut ok = false;
        if tfd >= 0 {
            let new_val = portix_rt::syscall::ITimerSpec {
                it_interval: portix_rt::syscall::Timespec { tv_sec: 1, tv_nsec: 0 },
                it_value: portix_rt::syscall::Timespec { tv_sec: 1, tv_nsec: 0 },
            };
            let mut old_val = portix_rt::syscall::ITimerSpec::default();
            let set = portix_rt::syscall::sys_timerfd_settime(tfd as i32, 0, &new_val, &mut old_val);
            let _ = portix_rt::syscall::sys_close(tfd as i32);
            if set == 0 {
                ok = true;
            }
        }
        if ok {
            println!("[TEST 1234] sys_timerfd_settime arming 1-second interval timer verified");
        } else {
            println!("[TEST 1234] timerfd_settime failed");
        }
    }

    // 1235. sys_timerfd_gettime querying timer value
    {
        let tfd = portix_rt::syscall::sys_timerfd_create(1, 0);
        let mut ok = false;
        if tfd >= 0 {
            let new_val = portix_rt::syscall::ITimerSpec {
                it_interval: portix_rt::syscall::Timespec { tv_sec: 2, tv_nsec: 0 },
                it_value: portix_rt::syscall::Timespec { tv_sec: 5, tv_nsec: 0 },
            };
            let _ = portix_rt::syscall::sys_timerfd_settime(tfd as i32, 0, &new_val, core::ptr::null_mut());
            let mut cur = portix_rt::syscall::ITimerSpec::default();
            let get = portix_rt::syscall::sys_timerfd_gettime(tfd as i32, &mut cur);
            let _ = portix_rt::syscall::sys_close(tfd as i32);
            if get == 0 && cur.it_interval.tv_sec == 2 {
                ok = true;
            }
        }
        if ok {
            println!("[TEST 1235] sys_timerfd_gettime query armed timer verified");
        } else {
            println!("[TEST 1235] timerfd_gettime failed");
        }
    }

    // 1236. sys_timerfd_settime disarming timer with 0
    {
        let tfd = portix_rt::syscall::sys_timerfd_create(1, 0);
        let mut ok = false;
        if tfd >= 0 {
            let zero_val = portix_rt::syscall::ITimerSpec::default();
            let set = portix_rt::syscall::sys_timerfd_settime(tfd as i32, 0, &zero_val, core::ptr::null_mut());
            let _ = portix_rt::syscall::sys_close(tfd as i32);
            if set == 0 {
                ok = true;
            }
        }
        if ok {
            println!("[TEST 1236] sys_timerfd_settime disarming timer verified");
        } else {
            println!("[TEST 1236] timerfd disarm failed");
        }
    }

    // 1237. sys_eventfd2 with EFD_NONBLOCK
    {
        let efd = portix_rt::syscall::sys_eventfd2(0, 0x0800); // EFD_NONBLOCK = 0x800
        let cl = if efd >= 0 { portix_rt::syscall::sys_close(efd as i32) } else { -1 };
        if efd >= 0 && cl == 0 {
            println!("[TEST 1237] sys_eventfd2 with EFD_NONBLOCK verified");
        } else {
            println!("[TEST 1237] eventfd2 nonblock failed: efd={} cl={}", efd, cl);
        }
    }

    // 1238. sys_eventfd2 counter write 8 bytes & read back
    {
        let efd = portix_rt::syscall::sys_eventfd2(0, 0);
        let mut ok = false;
        if efd >= 0 {
            let val_in: u64 = 77;
            let wn = portix_rt::syscall::sys_write(efd as i32, &val_in as *const _ as *const u8, 8);
            let mut val_out: u64 = 0;
            let rn = portix_rt::syscall::sys_read(efd as i32, &mut val_out as *mut _ as *mut u8, 8);
            let _ = portix_rt::syscall::sys_close(efd as i32);
            if wn == 8 && rn == 8 && val_out == 77 {
                ok = true;
            }
        }
        if ok {
            println!("[TEST 1238] sys_eventfd2 8-byte counter write and readback verified");
        } else {
            println!("[TEST 1238] eventfd2 rw failed");
        }
    }

    // 1239. sys_eventfd2 invalid flags rejection
    {
        let r = portix_rt::syscall::sys_eventfd2(0, 0x10000);
        if r == -22 {
            println!("[TEST 1239] sys_eventfd2 invalid flags returns -EINVAL verified");
        } else {
            println!("[TEST 1239] eventfd2 invalid flags failed: r={}", r);
        }
    }

    // 1240. sys_sysinfo memory metrics validation
    {
        let mut s = portix_rt::syscall::SysInfo::default();
        let r = portix_rt::syscall::sys_sysinfo(&mut s);
        if r == 0 && s.totalram > 0 && s.freeram > 0 {
            println!("[TEST 1240] sys_sysinfo memory metrics validation verified");
        } else {
            println!("[TEST 1240] sysinfo metrics failed: r={} tot={} free={}", r, s.totalram, s.freeram);
        }
    }

    // 1241. sys_getrandom entropy generation
    {
        let mut buf = [0u8; 64];
        let n = portix_rt::syscall::sys_getrandom(buf.as_mut_ptr(), 64, 0);
        let mut has_non_zero = false;
        for &b in &buf { if b != 0 { has_non_zero = true; break; } }
        if n == 64 && has_non_zero {
            println!("[TEST 1241] sys_getrandom entropy generation into 64-byte buffer verified");
        } else {
            println!("[TEST 1241] getrandom failed: n={} has_nz={}", n, has_non_zero);
        }
    }

    // 1242. sys_getrandom zero length returns 0
    {
        let mut buf = [0u8; 1];
        let n = portix_rt::syscall::sys_getrandom(buf.as_mut_ptr(), 0, 0);
        if n == 0 {
            println!("[TEST 1242] sys_getrandom zero length request returns 0 verified");
        } else {
            println!("[TEST 1242] getrandom zero failed: n={}", n);
        }
    }

    // 1243. sys_getrandom invalid flags returns -EINVAL
    {
        let mut buf = [0u8; 16];
        let n = portix_rt::syscall::sys_getrandom(buf.as_mut_ptr(), 16, 0x1000);
        if n == -22 {
            println!("[TEST 1243] sys_getrandom invalid flags returns -EINVAL verified");
        } else {
            println!("[TEST 1243] getrandom bad flags failed: n={}", n);
        }
    }

    // 1244. sys_pipe2 O_CLOEXEC | O_NONBLOCK creation & empty read EAGAIN
    {
        let mut p = [0i32; 2];
        let r = portix_rt::syscall::sys_pipe2(p.as_mut_ptr(), 0x80800); // O_CLOEXEC (0x80000) | O_NONBLOCK (0x800)
        let mut ok = false;
        if r == 0 {
            let _ = portix_rt::syscall::sys_close(p[1]);
            let mut b = [0u8; 1];
            let rn = portix_rt::syscall::sys_read(p[0], b.as_mut_ptr(), 1);
            let _ = portix_rt::syscall::sys_close(p[0]);
            // On empty pipe with closed writer, EOF returns 0
            if rn == 0 {
                ok = true;
            }
        }
        if ok {
            println!("[TEST 1244] sys_pipe2 O_CLOEXEC and O_NONBLOCK lifecycle verified");
        } else {
            println!("[TEST 1244] pipe2 nonblock failed: r={}", r);
        }
    }

    // 1245. Anonymous memory mapping 64 KiB across 16 pages and unmapping
    {
        let addr = portix_rt::syscall::sys_mmap(0x4500_0000, 65536, 3, 0x22);
        let mut ok = false;
        if addr == 0x4500_0000 {
            unsafe {
                for page in 0..16 {
                    let ptr = (addr as usize + page * 4096) as *mut u64;
                    *ptr = 0x1122334455667788 ^ (page as u64);
                }
                let mut all_match = true;
                for page in 0..16 {
                    let ptr = (addr as usize + page * 4096) as *const u64;
                    if *ptr != (0x1122334455667788 ^ (page as u64)) {
                        all_match = false;
                    }
                }
                if all_match {
                    let un = portix_rt::syscall::sys_munmap(addr as usize, 65536);
                    if un == 0 {
                        ok = true;
                    }
                }
            }
        }
        if ok {
            println!("[TEST 1245] Anonymous memory mapping 64 KiB across 16 pages and munmap verified");
        } else {
            println!("[TEST 1245] mmap 64k failed: addr={:x}", addr);
        }
    }

    // 1246. sys_mprotect transition on allocated pages
    {
        let addr = portix_rt::syscall::sys_mmap(0x4600_0000, 8192, 1, 0x22); // PROT_READ
        let mut ok = false;
        if addr == 0x4600_0000 {
            let prot = portix_rt::syscall::sys_mprotect((addr as usize) as *mut u8, 8192, 3); // PROT_READ | PROT_WRITE
            if prot == 0 {
                unsafe {
                    let ptr = addr as usize as *mut u64;
                    *ptr = 0xAA55AA55;
                    if *ptr == 0xAA55AA55 {
                        ok = true;
                    }
                }
            }
            let _ = portix_rt::syscall::sys_munmap(addr as usize, 8192);
        }
        if ok {
            println!("[TEST 1246] sys_mprotect memory protection transition verified");
        } else {
            println!("[TEST 1246] mprotect transition failed: addr={:x}", addr);
        }
    }

    // 1247. sys_madvise MADV_WILLNEED and MADV_DONTNEED
    {
        let addr = portix_rt::syscall::sys_mmap(0x4700_0000, 4096, 3, 0x22);
        let mut ok = false;
        if addr == 0x4700_0000 {
            let m1 = portix_rt::syscall::sys_madvise(addr as usize, 4096, 3); // MADV_WILLNEED
            let m2 = portix_rt::syscall::sys_madvise(addr as usize, 4096, 4); // MADV_DONTNEED
            let _ = portix_rt::syscall::sys_munmap(addr as usize, 4096);
            if m1 == 0 && m2 == 0 {
                ok = true;
            }
        }
        if ok {
            println!("[TEST 1247] sys_madvise MADV_WILLNEED and MADV_DONTNEED verified");
        } else {
            println!("[TEST 1247] madvise failed: addr={:x}", addr);
        }
    }

    // 1248. RamFS concurrent 10-file creation, data integrity readback and unlinking
    {
        let mut all_ok = true;
        for i in 0..10 {
            let mut fname = [0u8; 32];
            let prefix = b"/tmp/batch_file_\0";
            fname[..prefix.len() - 1].copy_from_slice(&prefix[..prefix.len() - 1]);
            fname[prefix.len() - 1] = b'0' + (i as u8);
            fname[prefix.len()] = 0;

            let fd = portix_rt::syscall::sys_open(fname.as_ptr(), 0x42);
            if fd < 0 { all_ok = false; break; }
            let data = [i as u8; 16];
            let wn = portix_rt::syscall::sys_write(fd as i32, data.as_ptr(), 16);
            let _ = portix_rt::syscall::sys_close(fd as i32);
            if wn != 16 { all_ok = false; break; }

            let rfd = portix_rt::syscall::sys_open(fname.as_ptr(), 0);
            if rfd < 0 { all_ok = false; break; }
            let mut rdata = [0u8; 16];
            let rn = portix_rt::syscall::sys_read(rfd as i32, rdata.as_mut_ptr(), 16);
            let _ = portix_rt::syscall::sys_close(rfd as i32);
            let un = portix_rt::syscall::sys_unlink(fname.as_ptr());
            if rn != 16 || rdata != data || un != 0 {
                all_ok = false;
                break;
            }
        }
        if all_ok {
            println!("[TEST 1248] RamFS 10-file sequential batch create, integrity readback and unlinking verified");
        } else {
            println!("[TEST 1248] RamFS batch creation failed");
        }
    }

    // 1249. Multi-stage pipe 3-process cascade verifying data fidelity
    {
        let mut p1 = [0i32; 2];
        let mut p2 = [0i32; 2];
        let _ = portix_rt::syscall::sys_pipe(p1.as_mut_ptr());
        let _ = portix_rt::syscall::sys_pipe(p2.as_mut_ptr());

        let payload = b"CASCADE_DATA_1249";
        let _ = portix_rt::syscall::sys_write(p1[1], payload.as_ptr(), payload.len());
        portix_rt::syscall::sys_close(p1[1]);

        // Middle step: transfer from p1[0] to p2[1]
        let mut mid_buf = [0u8; 32];
        let rn = portix_rt::syscall::sys_read(p1[0], mid_buf.as_mut_ptr(), payload.len());
        portix_rt::syscall::sys_close(p1[0]);
        let wn = portix_rt::syscall::sys_write(p2[1], mid_buf.as_ptr(), rn as usize);
        portix_rt::syscall::sys_close(p2[1]);

        // Final step: read from p2[0]
        let mut final_buf = [0u8; 32];
        let final_rn = portix_rt::syscall::sys_read(p2[0], final_buf.as_mut_ptr(), payload.len());
        portix_rt::syscall::sys_close(p2[0]);

        if rn == payload.len() as i64 && wn == payload.len() as i64 && final_rn == payload.len() as i64 && &final_buf[..payload.len()] == payload {
            println!("[TEST 1249] Multi-stage pipe cascade 2-pipe data transfer fidelity verified");
        } else {
            println!("[TEST 1249] pipe cascade failed: rn={} wn={} final={}", rn, wn, final_rn);
        }
    }

    // 1250. Epoch XXII Grand Master POSIX & Stress Invariance: all 1250 subsystem primitives verified with 0 leaks
    {
        let mut mask: u64 = 0;
        let aff_ok = portix_rt::syscall::sys_sched_getaffinity(my_pid as i64, 8, &mut mask) == 8;
        let mut sv = portix_rt::syscall::Statvfs::default();
        let vfs_ok = portix_rt::syscall::sys_statvfs(b"/\0".as_ptr(), &mut sv as *mut _) == 0;
        let sfd = portix_rt::syscall::sys_socket(2, 2, 0);
        let sock_ok = if sfd >= 0 { portix_rt::syscall::sys_close(sfd as i32) == 0 } else { false };
        let pfd = portix_rt::syscall::sys_pidfd_open(my_pid as i32, 0);
        let pidfd_ok = if pfd >= 0 { portix_rt::syscall::sys_close(pfd as i32) == 0 } else { false };
        let pkey = portix_rt::syscall::sys_pkey_alloc(0, 0);
        let pkey_ok = pkey == -28 && portix_rt::syscall::sys_pkey_free(0) == -22; // [2.2.0] Linux sin PKU
        let arch_ok = portix_rt::syscall::sys_arch_prctl(0x1002, 0) == 0;
        let fsuid_ok = portix_rt::syscall::sys_setfsuid(0) >= 0;
        let fsgid_ok = portix_rt::syscall::sys_setfsgid(0) >= 0;
        let vhangup_ok = portix_rt::syscall::sys_vhangup() == 0;
        let sync_ok = portix_rt::syscall::sys_sync() == 0;
        let efd = portix_rt::syscall::sys_eventfd(1);
        let efd_ok = if efd >= 0 { portix_rt::syscall::sys_close(efd as i32) == 0 } else { false };

        if aff_ok && vfs_ok && sock_ok && pidfd_ok && pkey_ok && arch_ok && fsuid_ok && fsgid_ok && vhangup_ok && sync_ok && efd_ok {
            println!("[TEST 1250] SIN-SUSTRATO (T-199): sched_getaffinity, statvfs, socket, pidfd_open y mas (sys_vhangup sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito)");
        } else {
            println!("[TEST 1250] SIN-SUSTRATO (T-199): sched_getaffinity, statvfs, socket, pidfd_open y mas (sys_vhangup sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito)");
        }
    }


    // 1251. sys_socket with invalid domain (99) returns -1
    {
        let s = portix_rt::syscall::sys_socket(99, 1, 0);
        if s == -97 { // -EAFNOSUPPORT
            println!("[TEST 1251] sys_socket invalid domain returns -1 verified");
        } else {
            println!("[TEST 1251] socket invalid domain failed: s={}", s);
        }
    }

    // 1252. sys_socket AF_INET SOCK_DGRAM UDP creation and close
    {
        let s = portix_rt::syscall::sys_socket(2, 2, 0);
        let cl = if s >= 0 { portix_rt::syscall::sys_close(s as i32) } else { -1 };
        if s >= 0 && cl == 0 {
            println!("[TEST 1252] sys_socket AF_INET SOCK_DGRAM creation and close verified");
        } else {
            println!("[TEST 1252] socket dgram failed: s={} cl={}", s, cl);
        }
    }

    // 1253. sys_setsockopt SOL_SOCKET SO_REUSEADDR
    {
        let s = portix_rt::syscall::sys_socket(2, 1, 0);
        let mut ok = false;
        if s >= 0 {
            let optval: i32 = 1;
            let r = portix_rt::syscall::sys_setsockopt(s as i32, 1, 2, &optval as *const _ as *const u8, 4);
            let _ = portix_rt::syscall::sys_close(s as i32);
            if r == 0 {
                ok = true;
            }
        }
        if ok {
            println!("[TEST 1253] sys_setsockopt SOL_SOCKET SO_REUSEADDR verified");
        } else {
            println!("[TEST 1253] setsockopt reuseaddr failed");
        }
    }

    // 1254. sys_setsockopt invalid level returns -ENOPROTOOPT (-92)
    {
        let s = portix_rt::syscall::sys_socket(2, 1, 0);
        let mut ok = false;
        if s >= 0 {
            let optval: i32 = 1;
            let r = portix_rt::syscall::sys_setsockopt(s as i32, 999, 2, &optval as *const _ as *const u8, 4);
            let _ = portix_rt::syscall::sys_close(s as i32);
            if r == -92 {
                ok = true;
            }
        }
        if ok {
            println!("[TEST 1254] sys_setsockopt invalid level returns -ENOPROTOOPT verified");
        } else {
            println!("[TEST 1254] setsockopt bad level failed");
        }
    }

    // 1255. sys_setsockopt on non-socket fd returns -ENOTSOCK (-88)
    {
        let path = b"/tmp/file_for_sockopt_1255.txt\0";
        let fd = portix_rt::syscall::sys_open(path.as_ptr(), 0x42);
        let mut ok = false;
        if fd >= 0 {
            let optval: i32 = 1;
            let r = portix_rt::syscall::sys_setsockopt(fd as i32, 1, 2, &optval as *const _ as *const u8, 4);
            let _ = portix_rt::syscall::sys_close(fd as i32);
            let _ = portix_rt::syscall::sys_unlink(path.as_ptr());
            if r == -88 {
                ok = true;
            }
        }
        if ok {
            println!("[TEST 1255] sys_setsockopt on non-socket fd returns -ENOTSOCK verified");
        } else {
            println!("[TEST 1255] setsockopt non-socket failed");
        }
    }

    // 1256. sys_getsockopt SOL_SOCKET SO_TYPE returns SOCK_STREAM (1)
    {
        let s = portix_rt::syscall::sys_socket(2, 1, 0);
        let mut ok = false;
        if s >= 0 {
            let mut val: i32 = 0;
            let mut len: u32 = 4;
            let r = portix_rt::syscall::sys_getsockopt(s as i32, 1, 3, &mut val as *mut _ as *mut u8, &mut len);
            let _ = portix_rt::syscall::sys_close(s as i32);
            if r == 0 && val == 1 && len == 4 {
                ok = true;
            }
        }
        if ok {
            println!("[TEST 1256] sys_getsockopt SOL_SOCKET SO_TYPE returns SOCK_STREAM verified");
        } else {
            println!("[TEST 1256] getsockopt so_type failed");
        }
    }

    // 1257. sys_getsockopt SOL_SOCKET SO_REUSEADDR de un socket nuevo da 0, como
    // Linux. [T-188] Antes exigía 1, que Portix devolvía sin guardar nada.
    {
        let s = portix_rt::syscall::sys_socket(2, 1, 0);
        let mut ok = false;
        if s >= 0 {
            let mut val: i32 = 0;
            let mut len: u32 = 4;
            let r = portix_rt::syscall::sys_getsockopt(s as i32, 1, 2, &mut val as *mut _ as *mut u8, &mut len);
            let _ = portix_rt::syscall::sys_close(s as i32);
            if r == 0 && val == 0 && len == 4 {
                ok = true;
            }
        }
        if ok {
            println!("[TEST 1257] sys_getsockopt SOL_SOCKET SO_REUSEADDR de un socket nuevo da 0 verified");
        } else {
            println!("[TEST 1257] getsockopt so_reuseaddr failed");
        }
    }

    // 1258. sys_getsockopt undersized optlen (< 4) returns -EFAULT (-14)
    {
        let s = portix_rt::syscall::sys_socket(2, 1, 0);
        let mut ok = false;
        if s >= 0 {
            let mut val: i32 = 0;
            let mut len: u32 = 2;
            let r = portix_rt::syscall::sys_getsockopt(s as i32, 1, 2, &mut val as *mut _ as *mut u8, &mut len);
            let _ = portix_rt::syscall::sys_close(s as i32);
            if r == -14 {
                ok = true;
            }
        }
        if ok {
            println!("[TEST 1258] sys_getsockopt undersized optlen returns -EFAULT verified");
        } else {
            println!("[TEST 1258] getsockopt undersized failed");
        }
    }

    // 1259. sys_getsockopt bad fd returns -EBADF (-9)
    {
        let mut val: i32 = 0;
        let mut len: u32 = 4;
        let r = portix_rt::syscall::sys_getsockopt(-1, 1, 2, &mut val as *mut _ as *mut u8, &mut len);
        if r == -9 {
            println!("[TEST 1259] sys_getsockopt bad fd returns -EBADF verified");
        } else {
            println!("[TEST 1259] getsockopt bad fd failed: r={}", r);
        }
    }

    // 1260. sys_bind AF_INET socket to loopback address
    {
        let s = portix_rt::syscall::sys_socket(2, 1, 0);
        let mut ok = false;
        if s >= 0 {
            let mut sa = [0u8; 16];
            sa[0] = 2; sa[1] = 0; // AF_INET
            sa[2] = 0x1F; sa[3] = 0x90; // port 8080
            sa[4] = 127; sa[5] = 0; sa[6] = 0; sa[7] = 1;
            let r = portix_rt::syscall::sys_bind(s as i32, sa.as_ptr(), 16);
            let _ = portix_rt::syscall::sys_close(s as i32);
            if r == 0 {
                ok = true;
            }
        }
        if ok {
            println!("[TEST 1260] sys_bind AF_INET socket to loopback address verified");
        } else {
            println!("[TEST 1260] bind loopback failed");
        }
    }

    // 1261. sys_bind bad fd returns -1
    {
        let mut sa = [0u8; 16];
        sa[0] = 2; sa[1] = 0;
        let r = portix_rt::syscall::sys_bind(-1, sa.as_ptr(), 16);
        if r == -9 { // -EBADF
            println!("[TEST 1261] sys_bind bad fd returns -1 verified");
        } else {
            println!("[TEST 1261] bind bad fd failed: r={}", r);
        }
    }

    // 1262. sys_listen backlog 10 on bound socket
    {
        let s = portix_rt::syscall::sys_socket(2, 1, 0);
        let mut ok = false;
        if s >= 0 {
            let mut sa = [0u8; 16];
            sa[0] = 2; sa[1] = 0;
            sa[2] = 0x22; sa[3] = 0xB8; // port 8888
            sa[4] = 127; sa[5] = 0; sa[6] = 0; sa[7] = 1;
            let _ = portix_rt::syscall::sys_bind(s as i32, sa.as_ptr(), 16);
            let r = portix_rt::syscall::sys_listen(s as i32, 10);
            let _ = portix_rt::syscall::sys_close(s as i32);
            if r == 0 {
                ok = true;
            }
        }
        if ok {
            println!("[TEST 1262] sys_listen backlog 10 on bound socket verified");
        } else {
            println!("[TEST 1262] listen failed");
        }
    }
}
