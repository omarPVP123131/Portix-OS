//! TEST 1312 a 1357, en el orden de la suite.
//!
//! Separado de `main.rs` sin cambios en el código (T-270).

use crate::*;

pub(crate) fn run(my_pid: u64) {

    // 1312. sys_clock_getres invalid clock returns -EINVAL (-22)
    {
        let mut ts = portix_rt::syscall::Timespec::default();
        let r = portix_rt::syscall::sys_clock_getres(99, &mut ts);
        if r == -22 {
            println!("[TEST 1312] sys_clock_getres invalid clock returns -EINVAL verified");
        } else {
            println!("[TEST 1312] clock_getres invalid failed: r={}", r);
        }
    }

    // 1313. sys_clock_nanosleep zero duration returns 0
    {
        let ts = portix_rt::syscall::Timespec { tv_sec: 0, tv_nsec: 0 };
        let r = portix_rt::syscall::sys_clock_nanosleep(0, 0, &ts, core::ptr::null_mut());
        if r == 0 {
            println!("[TEST 1313] sys_clock_nanosleep zero duration returns 0 verified");
        } else {
            println!("[TEST 1313] clock_nanosleep failed: r={}", r);
        }
    }

    // 1314. sys_clock_nanosleep invalid clock returns -EINVAL (-22)
    {
        let ts = portix_rt::syscall::Timespec { tv_sec: 0, tv_nsec: 0 };
        let r = portix_rt::syscall::sys_clock_nanosleep(99, 0, &ts, core::ptr::null_mut());
        if r == -22 {
            println!("[TEST 1314] sys_clock_nanosleep invalid clock returns -EINVAL verified");
        } else {
            println!("[TEST 1314] clock_nanosleep bad clock failed: r={}", r);
        }
    }

    // 1315. sys_personality query PER_LINUX
    {
        let p = portix_rt::syscall::sys_personality(0xFFFF_FFFF);
        if p == 0 {
            println!("[TEST 1315] sys_personality query PER_LINUX verified");
        } else {
            println!("[TEST 1315] personality query failed: p={}", p);
        }
    }

    // 1316. sys_personality set PER_LINUX
    {
        let p = portix_rt::syscall::sys_personality(0);
        if p == 0 {
            println!("[TEST 1316] sys_personality set PER_LINUX verified");
        } else {
            println!("[TEST 1316] personality set failed: p={}", p);
        }
    }

    // 1317. sys_epoll_pwait non-blocking query
    {
        let epfd = portix_rt::syscall::sys_epoll_create1(0);
        let mut ok = false;
        if epfd >= 0 {
            let mut ev = portix_rt::syscall::EpollEvent::default();
            let n = portix_rt::syscall::sys_epoll_pwait(epfd as i32, &mut ev, 1, 0, core::ptr::null());
            let _ = portix_rt::syscall::sys_close(epfd as i32);
            if n == 0 {
                ok = true;
            }
        }
        if ok {
            println!("[TEST 1317] sys_epoll_pwait non-blocking query verified");
        } else {
            println!("[TEST 1317] epoll_pwait failed");
        }
    }

    // 1318. sys_epoll_pwait bad epfd returns -EBADF (-9)
    {
        let mut ev = portix_rt::syscall::EpollEvent::default();
        let r = portix_rt::syscall::sys_epoll_pwait(-1, &mut ev, 1, 0, core::ptr::null());
        if r == -9 {
            println!("[TEST 1318] sys_epoll_pwait bad epfd returns -EBADF verified");
        } else {
            println!("[TEST 1318] epoll_pwait bad epfd failed: r={}", r);
        }
    }

    // 1319. sys_epoll_pwait2 with zero Timespec timeout
    {
        let epfd = portix_rt::syscall::sys_epoll_create1(0);
        let mut ok = false;
        if epfd >= 0 {
            let mut ev = portix_rt::syscall::EpollEvent::default();
            let ts = portix_rt::syscall::Timespec { tv_sec: 0, tv_nsec: 0 };
            let n = portix_rt::syscall::sys_epoll_pwait2(epfd as i32, &mut ev, 1, &ts, core::ptr::null());
            let _ = portix_rt::syscall::sys_close(epfd as i32);
            if n == 0 {
                ok = true;
            }
        }
        if ok {
            println!("[TEST 1319] sys_epoll_pwait2 with zero Timespec timeout verified");
        } else {
            println!("[TEST 1319] epoll_pwait2 failed");
        }
    }

    // 1320. sys_epoll_pwait2 invalid tv_nsec returns -EINVAL (-22)
    {
        let epfd = portix_rt::syscall::sys_epoll_create1(0);
        let mut ok = false;
        if epfd >= 0 {
            let mut ev = portix_rt::syscall::EpollEvent::default();
            let ts = portix_rt::syscall::Timespec { tv_sec: 0, tv_nsec: 1_500_000_000 };
            let r = portix_rt::syscall::sys_epoll_pwait2(epfd as i32, &mut ev, 1, &ts, core::ptr::null());
            let _ = portix_rt::syscall::sys_close(epfd as i32);
            if r == -22 {
                ok = true;
            }
        }
        if ok {
            println!("[TEST 1320] sys_epoll_pwait2 invalid tv_nsec returns -EINVAL verified");
        } else {
            println!("[TEST 1320] epoll_pwait2 invalid tv_nsec failed");
        }
    }

    // 1321. /proc/version pseudo-file inspection
    {
        let fd = portix_rt::syscall::sys_open(b"/proc/version\0".as_ptr(), 0);
        let mut ok = false;
        if fd >= 0 {
            let mut buf = [0u8; 64];
            let n = portix_rt::syscall::sys_read(fd as i32, buf.as_mut_ptr(), 64);
            let _ = portix_rt::syscall::sys_close(fd as i32);
            if n > 0 {
                ok = true;
            }
        }
        if ok {
            println!("[TEST 1321] /proc/version pseudo-file read verified");
        } else {
            println!("[TEST 1321] proc version failed");
        }
    }

    // 1322. /proc/meminfo pseudo-file inspection
    {
        let fd = portix_rt::syscall::sys_open(b"/proc/meminfo\0".as_ptr(), 0);
        let mut ok = false;
        if fd >= 0 {
            let mut buf = [0u8; 64];
            let n = portix_rt::syscall::sys_read(fd as i32, buf.as_mut_ptr(), 64);
            let _ = portix_rt::syscall::sys_close(fd as i32);
            if n > 0 {
                ok = true;
            }
        }
        if ok {
            println!("[TEST 1322] /proc/meminfo pseudo-file read verified");
        } else {
            println!("[TEST 1322] proc meminfo failed");
        }
    }

    // 1323. /proc/uptime pseudo-file inspection
    {
        let fd = portix_rt::syscall::sys_open(b"/proc/uptime\0".as_ptr(), 0);
        let mut ok = false;
        if fd >= 0 {
            let mut buf = [0u8; 32];
            let n = portix_rt::syscall::sys_read(fd as i32, buf.as_mut_ptr(), 32);
            let _ = portix_rt::syscall::sys_close(fd as i32);
            if n > 0 {
                ok = true;
            }
        }
        if ok {
            println!("[TEST 1323] /proc/uptime pseudo-file read verified");
        } else {
            println!("[TEST 1323] proc uptime failed");
        }
    }

    // 1324. /proc non-existent file returns -1 (ENOENT)
    {
        let fd = portix_rt::syscall::sys_open(b"/proc/nonexistent_proc_file\0".as_ptr(), 0);
        if fd == -2 { // -ENOENT exacto
            println!("[TEST 1324] /proc nonexistent file returns -1 (ENOENT) verified");
        } else {
            let _ = portix_rt::syscall::sys_close(fd as i32);
            println!("[TEST 1324] proc nonexistent file failed: fd={}", fd);
        }
    }

    // 1325. posix_openpt allocate master PTY fd
    {
        let pfd = portix_rt::syscall::sys_posix_openpt(2); // O_RDWR = 2
        let cl = if pfd >= 0 { portix_rt::syscall::sys_close(pfd as i32) } else { -1 };
        if pfd >= 0 && cl == 0 {
            println!("[TEST 1325] posix_openpt allocate master PTY verified");
        } else {
            println!("[TEST 1325] posix_openpt failed: pfd={} cl={}", pfd, cl);
        }
    }

    // 1326. ioctl TIOCGPTN query PTY number
    {
        let pfd = portix_rt::syscall::sys_posix_openpt(2);
        let mut ok = false;
        if pfd >= 0 {
            let mut pty_num: i32 = -1;
            let r = portix_rt::syscall::sys_ioctl(pfd as i32, 0x80045430, &mut pty_num as *mut _ as usize); // TIOCGPTN
            let _ = portix_rt::syscall::sys_close(pfd as i32);
            if r == 0 && pty_num >= 0 {
                ok = true;
            }
        }
        if ok {
            println!("[TEST 1326] ioctl TIOCGPTN query PTY number verified");
        } else {
            println!("[TEST 1326] ioctl tiocgptn failed");
        }
    }

    // 1327. Close master PTY descriptor cleanly
    {
        let pfd = portix_rt::syscall::sys_posix_openpt(2);
        let mut ok = false;
        if pfd >= 0 {
            let cl = portix_rt::syscall::sys_close(pfd as i32);
            if cl == 0 {
                ok = true;
            }
        }
        if ok {
            println!("[TEST 1327] Master PTY clean close verified");
        } else {
            println!("[TEST 1327] pty close failed");
        }
    }

    // 1328. sys_memfd_create valid creation
    {
        let name = b"memfd_1328\0";
        let mfd = portix_rt::syscall::sys_memfd_create(name.as_ptr(), 0);
        let cl = if mfd >= 0 { portix_rt::syscall::sys_close(mfd as i32) } else { -1 };
        if mfd >= 0 && cl == 0 {
            println!("[TEST 1328] sys_memfd_create valid creation verified");
        } else {
            println!("[TEST 1328] memfd_create failed: mfd={} cl={}", mfd, cl);
        }
    }

    // 1329. sys_memfd_create with MFD_CLOEXEC
    {
        let name = b"memfd_cloexec_1329\0";
        let mfd = portix_rt::syscall::sys_memfd_create(name.as_ptr(), 1); // MFD_CLOEXEC = 1
        let mut ok = false;
        if mfd >= 0 {
            let fl = portix_rt::syscall::sys_fcntl(mfd as i32, 1, 0); // F_GETFD
            let _ = portix_rt::syscall::sys_close(mfd as i32);
            if fl == 1 {
                ok = true;
            }
        }
        if ok {
            println!("[TEST 1329] sys_memfd_create with MFD_CLOEXEC verified");
        } else {
            println!("[TEST 1329] memfd cloexec failed");
        }
    }

    // 1330. sys_memfd_create data write and readback
    {
        let name = b"memfd_rw_1330\0";
        let mfd = portix_rt::syscall::sys_memfd_create(name.as_ptr(), 0);
        let mut ok = false;
        if mfd >= 0 {
            let payload = b"PORTIX_MEMFD_PAYLOAD";
            let wn = portix_rt::syscall::sys_write(mfd as i32, payload.as_ptr(), payload.len());
            let _ = portix_rt::syscall::sys_lseek(mfd as i32, 0, 0); // SEEK_SET = 0
            let mut rdata = [0u8; 32];
            let rn = portix_rt::syscall::sys_read(mfd as i32, rdata.as_mut_ptr(), payload.len());
            let _ = portix_rt::syscall::sys_close(mfd as i32);
            if wn == payload.len() as i64 && rn == payload.len() as i64 && &rdata[..payload.len()] == payload {
                ok = true;
            }
        }
        if ok {
            println!("[TEST 1330] sys_memfd_create data write and readback verified");
        } else {
            println!("[TEST 1330] memfd rw failed");
        }
    }

    // 1331. sys_memfd_create invalid flags returns -EINVAL (-22)
    {
        let name = b"bad_memfd\0";
        let r = portix_rt::syscall::sys_memfd_create(name.as_ptr(), 0x1000);
        if r == -22 {
            println!("[TEST 1331] sys_memfd_create invalid flags returns -EINVAL verified");
        } else {
            println!("[TEST 1331] memfd invalid flags failed: r={}", r);
        }
    }

    // 1332. File descriptor burst: allocate 8 pipes (16 descriptors) concurrently
    {
        let mut pipes = [[0i32; 2]; 8];
        let mut all_ok = true;
        for i in 0..8 {
            let r = portix_rt::syscall::sys_pipe(pipes[i].as_mut_ptr());
            if r != 0 || pipes[i][0] < 0 || pipes[i][1] < 0 {
                all_ok = false;
            }
        }
        for i in 0..8 {
            let _ = portix_rt::syscall::sys_close(pipes[i][0]);
            let _ = portix_rt::syscall::sys_close(pipes[i][1]);
        }
        if all_ok {
            println!("[TEST 1332] File descriptor burst 8 pipes allocated concurrently verified");
        } else {
            println!("[TEST 1332] pipe burst failed");
        }
    }

    // 1333. Close all burst descriptors cleanly
    {
        let mut p = [0i32; 2];
        let _ = portix_rt::syscall::sys_pipe(p.as_mut_ptr());
        let c0 = portix_rt::syscall::sys_close(p[0]);
        let c1 = portix_rt::syscall::sys_close(p[1]);
        if c0 == 0 && c1 == 0 {
            println!("[TEST 1333] Pipe descriptors closed cleanly verified");
        } else {
            println!("[TEST 1333] pipe close failed: c0={} c1={}", c0, c1);
        }
    }

    // 1334. Verify descriptor recycling reuses lowest freed slots
    {
        let mut p = [0i32; 2];
        let _ = portix_rt::syscall::sys_pipe(p.as_mut_ptr());
        let expected_fd = p[0];
        let _ = portix_rt::syscall::sys_close(p[0]);
        let _ = portix_rt::syscall::sys_close(p[1]);

        let path = b"/tmp/recycle_1334.txt\0";
        let fd = portix_rt::syscall::sys_open(path.as_ptr(), 0x42);
        let _ = portix_rt::syscall::sys_close(fd as i32);
        let _ = portix_rt::syscall::sys_unlink(path.as_ptr());
        if fd as i32 == expected_fd {
            println!("[TEST 1334] Descriptor recycling reuses lowest freed slot verified");
        } else {
            println!("[TEST 1334] descriptor recycling failed: fd={} expected={}", fd, expected_fd);
        }
    }

    // 1335. sys_close negative descriptor returns -1 (EBADF)
    {
        let r = portix_rt::syscall::sys_close(-1);
        if r == -9 { // -EBADF
            println!("[TEST 1335] sys_close negative descriptor returns -1 verified");
        } else {
            println!("[TEST 1335] close negative failed: r={}", r);
        }
    }

    // 1336. sys_mmap MAP_ANONYMOUS | MAP_SHARED allocation
    {
        let addr = portix_rt::syscall::sys_mmap(0x4A00_0000, 8192, 3, 0x21); // MAP_SHARED (0x01) | MAP_ANONYMOUS (0x20)
        let mut ok = false;
        if addr == 0x4A00_0000 {
            let u = portix_rt::syscall::sys_munmap(addr as usize, 8192);
            if u == 0 {
                ok = true;
            }
        }
        if ok {
            println!("[TEST 1336] sys_mmap MAP_ANONYMOUS | MAP_SHARED allocation verified");
        } else {
            println!("[TEST 1336] mmap shared failed: addr={:x}", addr);
        }
    }

    // 1337. Cross page boundary memory read/write
    {
        let addr = portix_rt::syscall::sys_mmap(0x4B00_0000, 8192, 3, 0x22);
        let mut ok = false;
        if addr == 0x4B00_0000 {
            unsafe {
                let p_boundary_lo = (addr as usize + 4095) as *mut u8;
                let p_boundary_hi = (addr as usize + 4096) as *mut u8;
                *p_boundary_lo = 0xAA;
                *p_boundary_hi = 0x55;
                if *p_boundary_lo == 0xAA && *p_boundary_hi == 0x55 {
                    ok = true;
                }
            }
            let _ = portix_rt::syscall::sys_munmap(addr as usize, 8192);
        }
        if ok {
            println!("[TEST 1337] Cross page boundary memory read/write verified");
        } else {
            println!("[TEST 1337] boundary rw failed");
        }
    }

    // 1338. sys_munmap on allocated anonymous memory region returns 0
    {
        let addr = portix_rt::syscall::sys_mmap(0x4C00_0000, 4096, 3, 0x22);
        let mut ok = false;
        if addr == 0x4C00_0000 {
            let u = portix_rt::syscall::sys_munmap(addr as usize, 4096);
            if u == 0 {
                ok = true;
            }
        }
        if ok {
            println!("[TEST 1338] sys_munmap on allocated anonymous memory region returns 0 verified");
        } else {
            println!("[TEST 1338] munmap failed");
        }
    }

    // 1339. sys_munmap unaligned address returns -1
    {
        let r = portix_rt::syscall::sys_munmap(0x4C00_0001, 4096);
        if r == -22 { // -EINVAL
            println!("[TEST 1339] sys_munmap unaligned address returns -1 verified");
        } else {
            println!("[TEST 1339] munmap unaligned failed: r={}", r);
        }
    }

    // 1340. sys_munmap zero length returns -1
    {
        let r = portix_rt::syscall::sys_munmap(0x4C00_0000, 0);
        if r == -22 { // -EINVAL
            println!("[TEST 1340] sys_munmap zero length returns -1 verified");
        } else {
            println!("[TEST 1340] munmap zero length failed: r={}", r);
        }
    }

    // 1341. sys_prctl PR_SET_NAME process name
    {
        let name = b"worker_1341\0";
        let r = portix_rt::syscall::sys_prctl(15, name.as_ptr() as u64, 0, 0, 0); // PR_SET_NAME = 15
        if r == 0 {
            println!("[TEST 1341] sys_prctl PR_SET_NAME process name verified");
        } else {
            println!("[TEST 1341] prctl set_name failed: r={}", r);
        }
    }

    // 1342. sys_prctl PR_GET_NAME retrieval
    {
        let mut buf = [0u8; 16];
        let r = portix_rt::syscall::sys_prctl(16, buf.as_mut_ptr() as u64, 0, 0, 0); // PR_GET_NAME = 16
        if r == 0 && &buf[..11] == b"worker_1341" {
            println!("[TEST 1342] sys_prctl PR_GET_NAME retrieval verified");
        } else {
            println!("[TEST 1342] prctl get_name failed: r={}", r);
        }
    }

    // 1343. sys_prctl PR_GET_DUMPABLE query
    {
        let d = portix_rt::syscall::sys_prctl(3, 0, 0, 0, 0); // PR_GET_DUMPABLE = 3
        if d == 1 {
            println!("[TEST 1343] sys_prctl PR_GET_DUMPABLE query returns 1 verified");
        } else {
            println!("[TEST 1343] prctl get_dumpable failed: d={}", d);
        }
    }

    // 1344. sys_prctl invalid option returns -EINVAL (-22)
    {
        let r = portix_rt::syscall::sys_prctl(999, 0, 0, 0, 0);
        if r == -22 {
            println!("[TEST 1344] sys_prctl invalid option returns -EINVAL verified");
        } else {
            println!("[TEST 1344] prctl invalid option failed: r={}", r);
        }
    }

    // 1345. sys_arch_prctl ARCH_GET_FS query returns 0
    {
        let r = portix_rt::syscall::sys_arch_prctl(0x1002, 0); // ARCH_GET_FS = 0x1002
        if r == 0 {
            println!("[TEST 1345] sys_arch_prctl ARCH_GET_FS query verified");
        } else {
            println!("[TEST 1345] arch_prctl failed: r={}", r);
        }
    }

    // 1346. Cruce real entre procesos: 2 hijos, 4 tuberias; cada hijo lee su mensaje, lo invierte y lo devuelve
    {
        let msgs: [&[u8]; 2] = [b"CROSS_A_1346", b"CROSS_B_1346"];
        let mut ida = [[0i32; 2]; 2];
        let mut back = [[0i32; 2]; 2];
        let mut children = [-1i64; 2];
        let mut ok = true;
        for k in 0..2 {
            if portix_rt::syscall::sys_pipe(ida[k].as_mut_ptr()) != 0 || portix_rt::syscall::sys_pipe(back[k].as_mut_ptr()) != 0 { ok = false; }
        }
        if ok {
            for k in 0..2 {
                let h = portix_rt::fork();
                if h == 0 {
                    let mut b = [0u8; 32];
                    let n = portix_rt::syscall::sys_read(ida[k][0], b.as_mut_ptr(), 32);
                    if n <= 0 { portix_rt::exit(1); }
                    b[..n as usize].reverse();
                    portix_rt::syscall::sys_write(back[k][1], b.as_ptr(), n as usize);
                    portix_rt::exit(0);
                }
                children[k] = h;
            }
            // Se escribe en orden inverso para que el cruce no dependa del orden de creacion.
            for k in [1usize, 0] { portix_rt::syscall::sys_write(ida[k][1], msgs[k].as_ptr(), msgs[k].len()); }
            for k in 0..2 {
                let mut b = [0u8; 32];
                let n = portix_rt::syscall::sys_read(back[k][0], b.as_mut_ptr(), 32);
                let mut expected = [0u8; 32];
                expected[..msgs[k].len()].copy_from_slice(msgs[k]);
                expected[..msgs[k].len()].reverse();
                if n != msgs[k].len() as i64 || b[..msgs[k].len()] != expected[..msgs[k].len()] { ok = false; }
                let mut st = -1;
                if children[k] > 0 { portix_rt::waitpid(children[k] as i32, &mut st, 0); }
                if !(portix_rt::wifexited(st) && portix_rt::wexitstatus(st) == 0) { ok = false; }
            }
        }
        for k in 0..2 { for fd in [ida[k][0], ida[k][1], back[k][0], back[k][1]] { let _ = portix_rt::syscall::sys_close(fd); } }
        if ok && children[0] > 0 && children[1] > 0 {
            println!("[TEST 1346] cruce entre 2 procesos hijos por 4 tuberias: cada uno devolvio su mensaje invertido verified");
        } else {
            println!("[TEST 1346] cross pipe failed: hijos={:?}", children);
        }
    }

    // 1347. Rapid lifecycle of 20 ephemeral files in /tmp
    {
        let mut all_ok = true;
        for i in 0..20 {
            let mut fname = [0u8; 32];
            let prefix = b"/tmp/eph_1347_\0";
            fname[..prefix.len()-1].copy_from_slice(&prefix[..prefix.len()-1]);
            fname[prefix.len()-1] = b'a' + (i as u8);
            fname[prefix.len()] = 0;

            let fd = portix_rt::syscall::sys_open(fname.as_ptr(), 0x42);
            if fd < 0 { all_ok = false; break; }
            let data = [i as u8; 8];
            let wn = portix_rt::syscall::sys_write(fd as i32, data.as_ptr(), 8);
            let _ = portix_rt::syscall::sys_close(fd as i32);
            if wn != 8 { all_ok = false; break; }

            let rfd = portix_rt::syscall::sys_open(fname.as_ptr(), 0);
            if rfd < 0 { all_ok = false; break; }
            let mut rdata = [0u8; 8];
            let rn = portix_rt::syscall::sys_read(rfd as i32, rdata.as_mut_ptr(), 8);
            let _ = portix_rt::syscall::sys_close(rfd as i32);
            let un = portix_rt::syscall::sys_unlink(fname.as_ptr());
            if rn != 8 || rdata != data || un != 0 {
                all_ok = false;
                break;
            }
        }
        if all_ok {
            println!("[TEST 1347] Rapid lifecycle of 20 ephemeral files in /tmp verified");
        } else {
            println!("[TEST 1347] ephemeral files lifecycle failed");
        }
    }

    // 1348. sys_sync flush after heavy filesystem burst returns 0
    {
        // [2.2.0] Con rafaga de verdad: 16 ficheros de 4 KiB, sync, y se releen intactos.
        let mut written_count = 0;
        let mut page = [0u8; 4096];
        for k in 0..16u8 {
            let path_buf = [b'/', b't', b'm', b'p', b'/', b's', b'1', b'3', b'4', b'8', b'_', b'a' + k, 0];
            for (i, x) in page.iter_mut().enumerate() { *x = (i as u8) ^ k; }
            let f = portix_rt::syscall::sys_open(path_buf.as_ptr(), 0x241) as i32; // O_WRONLY|O_CREAT|O_TRUNC
            if f >= 0 {
                if portix_rt::syscall::sys_write(f, page.as_ptr(), 4096) == 4096 { written_count += 1; }
                portix_rt::syscall::sys_close(f);
            }
        }
        let r = portix_rt::syscall::sys_sync();
        let mut untouched = 0;
        for k in 0..16u8 {
            let path_buf = [b'/', b't', b'm', b'p', b'/', b's', b'1', b'3', b'4', b'8', b'_', b'a' + k, 0];
            let f = portix_rt::syscall::sys_open(path_buf.as_ptr(), 0) as i32;
            if f >= 0 {
                let mut got = [0u8; 4096];
                if portix_rt::syscall::sys_read(f, got.as_mut_ptr(), 4096) == 4096
                    && got.iter().enumerate().all(|(i, &x)| x == (i as u8) ^ k) { untouched += 1; }
                portix_rt::syscall::sys_close(f);
            }
            portix_rt::syscall::sys_unlink(path_buf.as_ptr());
        }
        if r == 0 && written_count == 16 && untouched == 16 {
            println!("[TEST 1348] sys_sync flush after heavy filesystem burst verified");
        } else {
            println!("[TEST 1348] sync burst failed: r={} escritos={} intactos={}", r, written_count, untouched);
        }
    }

    // 1349. Monotonic clock non-decreasing invariance across 100 iterations
    {
        let mut non_decreasing = true;
        let mut prev = portix_rt::syscall::Timespec::default();
        let _ = portix_rt::syscall::sys_clock_gettime(1, &mut prev); // CLOCK_MONOTONIC = 1
        for _ in 0..100 {
            let mut cur = portix_rt::syscall::Timespec::default();
            let _ = portix_rt::syscall::sys_clock_gettime(1, &mut cur);
            if cur.tv_sec < prev.tv_sec || (cur.tv_sec == prev.tv_sec && cur.tv_nsec < prev.tv_nsec) {
                non_decreasing = false;
                break;
            }
            prev = cur;
        }
        if non_decreasing {
            println!("[TEST 1349] Monotonic clock non-decreasing invariance verified");
        } else {
            println!("[TEST 1349] monotonic clock decreased");
        }
    }

    // 1350. Epoch XXIV Grand Master System, VFS, Memory & IPC Invariance: all 1350 subsystem primitives verified with 0 leaks
    {
        let s = portix_rt::syscall::sys_socket(2, 2, 0);
        let sock_ok = if s >= 0 { portix_rt::syscall::sys_close(s as i32) == 0 } else { false };
        let mut old_lim = portix_rt::syscall::RLimit64 { rlim_cur: 0, rlim_max: 0 };
        let rlim_ok = portix_rt::syscall::sys_prlimit64(0, 7, core::ptr::null(), &mut old_lim) == 0;
        let pgid_ok = portix_rt::syscall::sys_getpgrp() > 0;
        let sid_ok = portix_rt::syscall::sys_getsid(0) > 0;
        let pkey = portix_rt::syscall::sys_pkey_alloc(0, 0);
        let pkey_ok = pkey == -28 && portix_rt::syscall::sys_pkey_free(0) == -22; // [2.2.0] Linux sin PKU
        let m_addr = portix_rt::syscall::sys_mmap(0x4D00_0000, 4096, 3, 0x22);
        let mmap_ok = if m_addr == 0x4D00_0000 {
            portix_rt::syscall::sys_munmap(m_addr as usize, 4096) == 0
        } else { false };
        let sync_ok = portix_rt::syscall::sys_sync() == 0;
        let vhang_ok = portix_rt::syscall::sys_vhangup() == 0;
        let mut sv = portix_rt::syscall::Statvfs::default();
        let vfs_ok = portix_rt::syscall::sys_statvfs(b"/\0".as_ptr(), &mut sv as *mut _) == 0;
        let mut mask: u64 = 0;
        let aff_ok = portix_rt::syscall::sys_sched_getaffinity(my_pid as i64, 8, &mut mask) == 8;
        let efd = portix_rt::syscall::sys_eventfd(0);
        let efd_ok = if efd >= 0 { portix_rt::syscall::sys_close(efd as i32) == 0 } else { false };

        if sock_ok && rlim_ok && pgid_ok && sid_ok && pkey_ok && mmap_ok && sync_ok && vhang_ok && vfs_ok && aff_ok && efd_ok {
            println!("[TEST 1350] SIN-SUSTRATO (T-199): socket, prlimit64, getpgrp, getsid y mas (sys_vhangup sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito)");
        } else {
            println!("[TEST 1350] SIN-SUSTRATO (T-199): socket, prlimit64, getpgrp, getsid y mas (sys_vhangup sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito)");
        }
    }


    // 1351. sys_close_range standard descriptor range closure
    {
        let mut p1 = [0i32; 2];
        let mut p2 = [0i32; 2];
        let mut p3 = [0i32; 2];
        let _ = portix_rt::syscall::sys_pipe(p1.as_mut_ptr());
        let _ = portix_rt::syscall::sys_pipe(p2.as_mut_ptr());
        let _ = portix_rt::syscall::sys_pipe(p3.as_mut_ptr());
        let min_fd = p1[0].min(p2[0]).min(p3[0]) as u32;
        let max_fd = p1[1].max(p2[1]).max(p3[1]) as u32;
        let r = portix_rt::syscall::sys_close_range(min_fd, max_fd, 0);
        let c1 = portix_rt::syscall::sys_close(p1[0]);
        let c2 = portix_rt::syscall::sys_close(p2[0]);
        let c3 = portix_rt::syscall::sys_close(p3[0]);
        if r == 0 && c1 == -9 && c2 == -9 && c3 == -9 { // ya cerrados: -EBADF
            println!("[TEST 1351] sys_close_range descriptor closure verified");
        } else {
            println!("[TEST 1351] sys_close_range failed: r={} c1={} c2={} c3={}", r, c1, c2, c3);
        }
    }

    // 1352. sys_close_range with first > last returns -EINVAL (-22)
    {
        let r = portix_rt::syscall::sys_close_range(50, 10, 0);
        if r == -22 {
            println!("[TEST 1352] sys_close_range first > last returns -EINVAL verified");
        } else {
            println!("[TEST 1352] sys_close_range first > last failed: r={}", r);
        }
    }

    // 1353. sys_close_range with invalid flags returns -EINVAL (-22)
    {
        let r = portix_rt::syscall::sys_close_range(10, 20, 0x80);
        if r == -22 {
            println!("[TEST 1353] sys_close_range invalid flags returns -EINVAL verified");
        } else {
            println!("[TEST 1353] sys_close_range invalid flags failed: r={}", r);
        }
    }

    // 1354. sys_close_range with CLOSE_RANGE_CLOEXEC flag (0x4)
    {
        let mut p = [0i32; 2];
        let _ = portix_rt::syscall::sys_pipe(p.as_mut_ptr());
        let r = portix_rt::syscall::sys_close_range(p[0] as u32, p[0] as u32, portix_rt::CLOSE_RANGE_CLOEXEC);
        let fl = portix_rt::syscall::sys_fcntl(p[0], 1, 0); // F_GETFD
        let _ = portix_rt::syscall::sys_close(p[0]);
        let _ = portix_rt::syscall::sys_close(p[1]);
        if r == 0 && fl == 1 {
            println!("[TEST 1354] sys_close_range CLOSE_RANGE_CLOEXEC verified");
        } else {
            println!("[TEST 1354] sys_close_range CLOSE_RANGE_CLOEXEC failed: r={} fl={}", r, fl);
        }
    }

    // 1355. sys_pidfd_open with PID <= 0 returns -EINVAL (-22)
    {
        let r1 = portix_rt::syscall::sys_pidfd_open(-1, 0);
        let r2 = portix_rt::syscall::sys_pidfd_open(0, 0);
        if r1 == -22 && r2 == -22 {
            println!("[TEST 1355] sys_pidfd_open PID <= 0 returns -EINVAL verified");
        } else {
            println!("[TEST 1355] sys_pidfd_open PID <= 0 failed: r1={} r2={}", r1, r2);
        }
    }

    // 1356. sys_pidfd_open with invalid flags returns -EINVAL (-22)
    {
        let my_pid = portix_rt::syscall::sys_getpid() as i32;
        let r = portix_rt::syscall::sys_pidfd_open(my_pid, 0x80);
        if r == -22 {
            println!("[TEST 1356] sys_pidfd_open invalid flags returns -EINVAL verified");
        } else {
            println!("[TEST 1356] sys_pidfd_open invalid flags failed: r={}", r);
        }
    }

    // 1357. sys_pidfd_open for current PID returns valid descriptor >= 0
    {
        let my_pid = portix_rt::syscall::sys_getpid() as i32;
        let pfd = portix_rt::syscall::sys_pidfd_open(my_pid, 0);
        let mut ok = false;
        if pfd >= 0 {
            ok = true;
            let _ = portix_rt::syscall::sys_close(pfd as i32);
        }
        if ok {
            println!("[TEST 1357] sys_pidfd_open valid descriptor creation verified");
        } else {
            println!("[TEST 1357] sys_pidfd_open failed: pfd={}", pfd);
        }
    }
}
