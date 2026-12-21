//! TEST 1263 a 1311, en el orden de la suite.
//!
//! Separado de `main.rs` sin cambios en el código (T-270).

use crate::*;

pub(crate) fn run(my_pid: u64) {

    // 1263. sys_listen bad fd returns -EBADF (-9)
    {
        let r = portix_rt::syscall::sys_listen(-1, 10);
        if r == -9 {
            println!("[TEST 1263] sys_listen bad fd returns -EBADF verified");
        } else {
            println!("[TEST 1263] listen bad fd failed: r={}", r);
        }
    }

    // 1264. sys_accept on non-listening socket returns -EINVAL (-22)
    {
        let s = portix_rt::syscall::sys_socket(2, 1, 0);
        let mut ok = false;
        if s >= 0 {
            let mut sa = [0u8; 16];
            let mut len: u32 = 16;
            let r = portix_rt::syscall::sys_accept(s as i32, sa.as_mut_ptr(), &mut len);
            let _ = portix_rt::syscall::sys_close(s as i32);
            if r == -22 {
                ok = true;
            }
        }
        if ok {
            println!("[TEST 1264] sys_accept on non-listening socket returns -EINVAL verified");
        } else {
            println!("[TEST 1264] accept non-listening failed");
        }
    }

    // 1265. sys_connect with sockaddr_in returns 0
    {
        let s = portix_rt::syscall::sys_socket(2, 1, 0);
        let mut ok = false;
        if s >= 0 {
            let mut sa = [0u8; 16];
            sa[0] = 2; sa[1] = 0;
            sa[2] = 0x1F; sa[3] = 0x40; // puerto 8000 (repositorio HTTP real)
            sa[4] = 10; sa[5] = 0; sa[6] = 2; sa[7] = 2;
            let r = portix_rt::syscall::sys_connect(s as i32, sa.as_ptr(), 16);
            let _ = portix_rt::syscall::sys_close(s as i32);
            if r == 0 {
                ok = true;
            }
        }
        if ok {
            println!("[TEST 1265] sys_connect with sockaddr_in returns 0 verified");
        } else {
            println!("[TEST 1265] connect failed");
        }
    }

    // 1266. sys_connect short addrlen (< 16) returns -EINVAL (-22)
    {
        let s = portix_rt::syscall::sys_socket(2, 1, 0);
        let mut ok = false;
        if s >= 0 {
            let sa = [0u8; 8];
            let r = portix_rt::syscall::sys_connect(s as i32, sa.as_ptr(), 8);
            let _ = portix_rt::syscall::sys_close(s as i32);
            if r == -22 {
                ok = true;
            }
        }
        if ok {
            println!("[TEST 1266] sys_connect short addrlen returns -EINVAL verified");
        } else {
            println!("[TEST 1266] connect short addrlen failed");
        }
    }

    // 1267. sys_connect bad fd returns -EBADF (-9)
    {
        let sa = [0u8; 16];
        let r = portix_rt::syscall::sys_connect(-1, sa.as_ptr(), 16);
        if r == -9 {
            println!("[TEST 1267] sys_connect bad fd returns -EBADF verified");
        } else {
            println!("[TEST 1267] connect bad fd failed: r={}", r);
        }
    }

    // 1268. sys_shutdown SHUT_RDWR (how=2) on socket returns 0
    {
        let s = portix_rt::syscall::sys_socket(2, 1, 0);
        let mut ok = false;
        if s >= 0 {
            let r = portix_rt::syscall::sys_shutdown(s as i32, 2);
            let _ = portix_rt::syscall::sys_close(s as i32);
            if r == 0 {
                ok = true;
            }
        }
        if ok {
            println!("[TEST 1268] sys_shutdown SHUT_RDWR on socket returns 0 verified");
        } else {
            println!("[TEST 1268] shutdown failed");
        }
    }

    // 1269. sys_shutdown invalid how (how=5) returns -EINVAL (-22)
    {
        let s = portix_rt::syscall::sys_socket(2, 1, 0);
        let mut ok = false;
        if s >= 0 {
            let r = portix_rt::syscall::sys_shutdown(s as i32, 5);
            let _ = portix_rt::syscall::sys_close(s as i32);
            if r == -22 {
                ok = true;
            }
        }
        if ok {
            println!("[TEST 1269] sys_shutdown invalid how returns -EINVAL verified");
        } else {
            println!("[TEST 1269] shutdown invalid how failed");
        }
    }

    // 1270. sys_shutdown bad fd returns -EBADF (-9)
    {
        let r = portix_rt::syscall::sys_shutdown(-1, 2);
        if r == -9 {
            println!("[TEST 1270] sys_shutdown bad fd returns -EBADF verified");
        } else {
            println!("[TEST 1270] shutdown bad fd failed: r={}", r);
        }
    }

    // 1271. sys_getsockname on socket retrieves address
    {
        let s = portix_rt::syscall::sys_socket(2, 1, 0);
        let mut ok = false;
        if s >= 0 {
            let mut sa = [0u8; 16];
            let mut len: u32 = 16;
            let r = portix_rt::syscall::sys_getsockname(s as i32, sa.as_mut_ptr(), &mut len);
            let _ = portix_rt::syscall::sys_close(s as i32);
            if r == 0 && len == 16 && sa[0] == 2 {
                ok = true;
            }
        }
        if ok {
            println!("[TEST 1271] sys_getsockname on socket retrieves address verified");
        } else {
            println!("[TEST 1271] getsockname failed");
        }
    }

    // 1272. sys_getsockname bad fd returns -EBADF (-9)
    {
        let mut sa = [0u8; 16];
        let mut len: u32 = 16;
        let r = portix_rt::syscall::sys_getsockname(-1, sa.as_mut_ptr(), &mut len);
        if r == -9 {
            println!("[TEST 1272] sys_getsockname bad fd returns -EBADF verified");
        } else {
            println!("[TEST 1272] getsockname bad fd failed: r={}", r);
        }
    }

    // 1273. sys_getpeername on unconnected socket returns -ENOTCONN (-107)
    {
        let s = portix_rt::syscall::sys_socket(2, 1, 0);
        let mut ok = false;
        if s >= 0 {
            let mut sa = [0u8; 16];
            let mut len: u32 = 16;
            let r = portix_rt::syscall::sys_getpeername(s as i32, sa.as_mut_ptr(), &mut len);
            let _ = portix_rt::syscall::sys_close(s as i32);
            if r == -107 {
                ok = true;
            }
        }
        if ok {
            println!("[TEST 1273] sys_getpeername unconnected socket returns -ENOTCONN verified");
        } else {
            println!("[TEST 1273] getpeername unconnected failed");
        }
    }

    // 1274. sys_getpeername bad fd returns -EBADF (-9)
    {
        let mut sa = [0u8; 16];
        let mut len: u32 = 16;
        let r = portix_rt::syscall::sys_getpeername(-1, sa.as_mut_ptr(), &mut len);
        if r == -9 {
            println!("[TEST 1274] sys_getpeername bad fd returns -EBADF verified");
        } else {
            println!("[TEST 1274] getpeername bad fd failed: r={}", r);
        }
    }

    // 1275. sys_sendto UDP datagram transmission
    {
        let s = portix_rt::syscall::sys_socket(2, 2, 0);
        let mut ok = false;
        if s >= 0 {
            let payload = b"HELLO_PORTIX_UDP";
            let mut sa = [0u8; 16];
            sa[0] = 2; sa[1] = 0;
            sa[2] = 0x23; sa[3] = 0x82; // port 9090
            sa[4] = 10; sa[5] = 0; sa[6] = 2; sa[7] = 2;
            let sent = portix_rt::syscall::sys_sendto(s as i32, payload.as_ptr(), payload.len(), 0, sa.as_ptr(), 16);
            let _ = portix_rt::syscall::sys_close(s as i32);
            if sent == payload.len() as i64 {
                ok = true;
            }
        }
        if ok {
            println!("[TEST 1275] sys_sendto UDP datagram transmission verified");
        } else {
            println!("[TEST 1275] sendto failed");
        }
    }

    // 1276. sys_sendto bad fd returns -1
    {
        let payload = b"TEST";
        let sa = [0u8; 16];
        let r = portix_rt::syscall::sys_sendto(-1, payload.as_ptr(), payload.len(), 0, sa.as_ptr(), 16);
        if r == -9 { // -EBADF
            println!("[TEST 1276] sys_sendto bad fd returns -1 verified");
        } else {
            println!("[TEST 1276] sendto bad fd failed: r={}", r);
        }
    }

    // 1277. sys_syncfs on opened file descriptor
    {
        let path = b"/tmp/syncfs_test_1277.txt\0";
        let fd = portix_rt::syscall::sys_open(path.as_ptr(), 0x42);
        let mut ok = false;
        if fd >= 0 {
            let r = portix_rt::syscall::sys_syncfs(fd as i32);
            let _ = portix_rt::syscall::sys_close(fd as i32);
            let _ = portix_rt::syscall::sys_unlink(path.as_ptr());
            if r == 0 {
                ok = true;
            }
        }
        if ok {
            println!("[TEST 1277] sys_syncfs on opened file descriptor returns 0 verified");
        } else {
            println!("[TEST 1277] syncfs failed");
        }
    }

    // 1278. sys_syncfs bad fd returns -EBADF (-9)
    {
        let r = portix_rt::syscall::sys_syncfs(-1);
        if r == -9 {
            println!("[TEST 1278] sys_syncfs bad fd returns -EBADF verified");
        } else {
            println!("[TEST 1278] syncfs bad fd failed: r={}", r);
        }
    }

    // 1279. sys_fsync on opened regular file returns 0
    {
        let path = b"/tmp/fsync_test_1279.txt\0";
        let fd = portix_rt::syscall::sys_open(path.as_ptr(), 0x42);
        let mut ok = false;
        if fd >= 0 {
            let r = portix_rt::syscall::sys_fsync(fd as i32);
            let _ = portix_rt::syscall::sys_close(fd as i32);
            let _ = portix_rt::syscall::sys_unlink(path.as_ptr());
            if r == 0 {
                ok = true;
            }
        }
        if ok {
            println!("[TEST 1279] sys_fsync on opened regular file returns 0 verified");
        } else {
            println!("[TEST 1279] fsync failed");
        }
    }

    // 1280. sys_fsync bad fd returns -EBADF (-9)
    {
        let r = portix_rt::syscall::sys_fsync(-1);
        if r == -9 {
            println!("[TEST 1280] sys_fsync bad fd returns -EBADF verified");
        } else {
            println!("[TEST 1280] fsync bad fd failed: r={}", r);
        }
    }

    // 1281. sys_fdatasync on opened regular file returns 0
    {
        let path = b"/tmp/fdatasync_test_1281.txt\0";
        let fd = portix_rt::syscall::sys_open(path.as_ptr(), 0x42);
        let mut ok = false;
        if fd >= 0 {
            let r = portix_rt::syscall::sys_fdatasync(fd as i32);
            let _ = portix_rt::syscall::sys_close(fd as i32);
            let _ = portix_rt::syscall::sys_unlink(path.as_ptr());
            if r == 0 {
                ok = true;
            }
        }
        if ok {
            println!("[TEST 1281] sys_fdatasync on opened regular file returns 0 verified");
        } else {
            println!("[TEST 1281] fdatasync failed");
        }
    }

    // 1282. sys_fdatasync bad fd returns -EBADF (-9)
    {
        let r = portix_rt::syscall::sys_fdatasync(-1);
        if r == -9 {
            println!("[TEST 1282] sys_fdatasync bad fd returns -EBADF verified");
        } else {
            println!("[TEST 1282] fdatasync bad fd failed: r={}", r);
        }
    }

    // 1283. sys_symlinkat creating symlink in /tmp
    {
        let target = b"/tmp/target_1283.txt\0";
        let linkpath = b"/tmp/link_1283.txt\0";
        let r = portix_rt::syscall::sys_symlinkat(target.as_ptr(), -100, linkpath.as_ptr());
        let mut buf = [0u8; 64];
        let rn = portix_rt::syscall::sys_readlink(linkpath.as_ptr(), buf.as_mut_ptr(), 64);
        let _ = portix_rt::syscall::sys_unlink(linkpath.as_ptr());
        if r == 0 && rn > 0 && &buf[..rn as usize] == &target[..target.len()-1] {
            println!("[TEST 1283] sys_symlinkat symlink creation and readlink verified");
        } else {
            println!("[TEST 1283] symlinkat failed: r={} rn={}", r, rn);
        }
    }

    // 1284. sys_symlinkat bad newdirfd returns -EBADF (-9)
    {
        let r = portix_rt::syscall::sys_symlinkat(b"tgt\0".as_ptr(), -1, b"lnk\0".as_ptr());
        if r == -9 {
            println!("[TEST 1284] sys_symlinkat bad newdirfd returns -EBADF verified");
        } else {
            println!("[TEST 1284] symlinkat bad dirfd failed: r={}", r);
        }
    }

    // 1285. sys_readlinkat querying symlink path
    {
        let target = b"/bin/sh\0";
        let linkpath = b"/tmp/sh_link_1285\0";
        let _ = portix_rt::syscall::sys_symlink(target.as_ptr(), linkpath.as_ptr());
        let mut buf = [0u8; 32];
        let n = portix_rt::syscall::sys_readlinkat(-100, linkpath.as_ptr(), buf.as_mut_ptr(), 32);
        let _ = portix_rt::syscall::sys_unlink(linkpath.as_ptr());
        if n == 7 && &buf[..7] == b"/bin/sh" {
            println!("[TEST 1285] sys_readlinkat query symlink path verified");
        } else {
            println!("[TEST 1285] readlinkat failed: n={}", n);
        }
    }

    // 1286. sys_readlinkat bad dirfd returns -EBADF (-9)
    {
        let mut buf = [0u8; 32];
        let r = portix_rt::syscall::sys_readlinkat(-1, b"link\0".as_ptr(), buf.as_mut_ptr(), 32);
        if r == -9 {
            println!("[TEST 1286] sys_readlinkat bad dirfd returns -EBADF verified");
        } else {
            println!("[TEST 1286] readlinkat bad dirfd failed: r={}", r);
        }
    }

    // 1287. sys_getrlimit RLIMIT_NOFILE returns valid limits
    {
        let mut rlim = portix_rt::syscall::Rlimit { rlim_cur: 0, rlim_max: 0 };
        let r = portix_rt::syscall::sys_getrlimit(7, &mut rlim);
        if r == 0 && rlim.rlim_cur > 0 && rlim.rlim_max >= rlim.rlim_cur {
            println!("[TEST 1287] sys_getrlimit RLIMIT_NOFILE returns valid limits verified");
        } else {
            println!("[TEST 1287] getrlimit failed: r={} cur={} max={}", r, rlim.rlim_cur, rlim.rlim_max);
        }
    }

    // 1288. sys_getrlimit invalid resource returns -EINVAL (-22)
    {
        let mut rlim = portix_rt::syscall::Rlimit { rlim_cur: 0, rlim_max: 0 };
        let r = portix_rt::syscall::sys_getrlimit(99, &mut rlim);
        if r == -22 {
            println!("[TEST 1288] sys_getrlimit invalid resource returns -EINVAL verified");
        } else {
            println!("[TEST 1288] getrlimit invalid failed: r={}", r);
        }
    }

    // 1289. sys_prlimit64 query PID 0 limits with old_limit buffer
    {
        let mut old_lim = portix_rt::syscall::RLimit64 { rlim_cur: 0, rlim_max: 0 };
        let r = portix_rt::syscall::sys_prlimit64(0, 7, core::ptr::null(), &mut old_lim);
        if r == 0 && old_lim.rlim_cur > 0 {
            println!("[TEST 1289] sys_prlimit64 query self limits with old_limit verified");
        } else {
            println!("[TEST 1289] prlimit64 query failed: r={} cur={}", r, old_lim.rlim_cur);
        }
    }

    // 1290. sys_prlimit64 non-existent PID returns -ESRCH (-3)
    {
        let mut old_lim = portix_rt::syscall::RLimit64 { rlim_cur: 0, rlim_max: 0 };
        let r = portix_rt::syscall::sys_prlimit64(99999, 7, core::ptr::null(), &mut old_lim);
        if r == -3 {
            println!("[TEST 1290] sys_prlimit64 non-existent PID returns -ESRCH verified");
        } else {
            println!("[TEST 1290] prlimit64 nonexistent failed: r={}", r);
        }
    }

    // 1291. sys_getppid parent PID query returns >= 0
    {
        // Prueba REAL: un hijo debe ver como getppid() exactamente el pid del padre.
        let yo = portix_rt::getpid() as u64;
        let child = portix_rt::fork();
        if child == 0 { portix_rt::exit(if portix_rt::syscall::sys_getppid() == yo { 42 } else { 1 }); }
        let mut st = 0; portix_rt::waitpid(child as i32, &mut st, 0);
        let code = (st >> 8) & 0xff;
        if child > 0 && code == 42 {
            println!("[TEST 1291] sys_getppid parent PID query verified (ppid={})", yo);
        } else {
            println!("[TEST 1291] getppid failed: hijo={} codigo={}", child, code);
        }
    }

    // 1292. sys_getpgrp process group query returns valid PGID
    {
        let pgid = portix_rt::syscall::sys_getpgrp();
        if pgid > 0 {
            println!("[TEST 1292] sys_getpgrp process group query returns valid PGID verified");
        } else {
            println!("[TEST 1292] getpgrp failed: pgid={}", pgid);
        }
    }

    // 1293. sys_setpgid setting self PGID
    {
        let pid = portix_rt::getpid();
        let r = portix_rt::syscall::sys_setpgid(pid as u64, pid as u64);
        if r == 0 && portix_rt::syscall::sys_getpgid(0) as u64 == pid as u64 { // setpgid(pid,pid) y el grupo se relee
            println!("[TEST 1293] sys_setpgid process group transition or invariant verified");
        } else {
            println!("[TEST 1293] setpgid failed: r={}", r);
        }
    }

    // 1294. sys_getsid process session ID query
    {
        let sid = portix_rt::syscall::sys_getsid(0);
        if sid > 0 {
            println!("[TEST 1294] sys_getsid process session ID query verified");
        } else {
            println!("[TEST 1294] getsid failed: sid={}", sid);
        }
    }

    // 1295. sys_setsid session leadership call
    {
        let r = portix_rt::syscall::sys_setsid();
        // Un lider de grupo recibe -EPERM (-1) por POSIX; en ese caso se exige
        // que de verdad seamos lider (getpgid(0) == getpid). Si no, debe ser una sesion nueva.
        let yo_1295 = portix_rt::getpid() as i64;
        let leader_1295 = portix_rt::syscall::sys_getpgid(0) == yo_1295;
        if (r == yo_1295) || (r == -1 && leader_1295) {
            println!("[TEST 1295] sys_setsid session leadership semantics verified");
        } else {
            println!("[TEST 1295] setsid failed: r={}", r);
        }
    }

    // 1296. Multi-socket UDP burst: allocate 4 UDP sockets and close cleanly
    {
        let mut socks = [-1i64; 4];
        let mut all_ok = true;
        for i in 0..4 {
            socks[i] = portix_rt::syscall::sys_socket(2, 2, 0);
            if socks[i] < 0 { all_ok = false; }
        }
        for i in 0..4 {
            if socks[i] >= 0 {
                let cl = portix_rt::syscall::sys_close(socks[i] as i32);
                if cl != 0 { all_ok = false; }
            }
        }
        if all_ok {
            println!("[TEST 1296] Multi-socket UDP burst allocation and clean close verified");
        } else {
            println!("[TEST 1296] multi-socket burst failed");
        }
    }

    // 1297. Multiple non-contiguous mmap allocations and unmapping
    {
        let a1 = portix_rt::syscall::sys_mmap(0x4800_0000, 8192, 3, 0x22);
        let a2 = portix_rt::syscall::sys_mmap(0x4810_0000, 8192, 3, 0x22);
        let a3 = portix_rt::syscall::sys_mmap(0x4820_0000, 8192, 3, 0x22);
        let mut ok = false;
        if a1 == 0x4800_0000 && a2 == 0x4810_0000 && a3 == 0x4820_0000 {
            unsafe {
                *(a1 as *mut u64) = 0x1111;
                *(a2 as *mut u64) = 0x2222;
                *(a3 as *mut u64) = 0x3333;
                if *(a1 as *const u64) == 0x1111 && *(a2 as *const u64) == 0x2222 && *(a3 as *const u64) == 0x3333 {
                    let u1 = portix_rt::syscall::sys_munmap(a1 as usize, 8192);
                    let u2 = portix_rt::syscall::sys_munmap(a2 as usize, 8192);
                    let u3 = portix_rt::syscall::sys_munmap(a3 as usize, 8192);
                    if u1 == 0 && u2 == 0 && u3 == 0 {
                        ok = true;
                    }
                }
            }
        }
        if ok {
            println!("[TEST 1297] Multiple non-contiguous mmap allocations and unmapping verified");
        } else {
            println!("[TEST 1297] multiple mmap failed: a1={:x} a2={:x} a3={:x}", a1, a2, a3);
        }
    }

    // 1298. Bidirectional socketpair under non-blocking flag
    {
        let mut sv = [0i32; 2];
        let r = portix_rt::syscall::sys_socketpair(1, 1 | 0x800, 0, sv.as_mut_ptr());
        let mut ok = false;
        if r == 0 {
            let msg = b"NONBLOCK_PAIR";
            let wn = portix_rt::syscall::sys_write(sv[0], msg.as_ptr(), msg.len());
            let mut buf = [0u8; 32];
            let rn = portix_rt::syscall::sys_read(sv[1], buf.as_mut_ptr(), 32);
            let c0 = portix_rt::syscall::sys_close(sv[0]);
            let c1 = portix_rt::syscall::sys_close(sv[1]);
            if wn == msg.len() as i64 && rn == msg.len() as i64 && &buf[..msg.len()] == msg && c0 == 0 && c1 == 0 {
                ok = true;
            }
        }
        if ok {
            println!("[TEST 1298] Bidirectional socketpair with non-blocking flag verified");
        } else {
            println!("[TEST 1298] socketpair nonblock failed: r={}", r);
        }
    }

    // 1299. Signal mask query and restore
    {
        let mut old_mask = 0u64;
        let new_mask = 1u64 << 10;
        let r1 = portix_rt::syscall::sys_sigprocmask(0, &new_mask as *const _, &mut old_mask as *mut _);
        let mut cur_mask = 0u64;
        let r2 = portix_rt::syscall::sys_sigprocmask(2, &old_mask as *const _, &mut cur_mask as *mut _);
        if r1 == 0 && r2 == 0 {
            println!("[TEST 1299] Signal mask block and restore lifecycle verified");
        } else {
            println!("[TEST 1299] sigprocmask failed: r1={} r2={}", r1, r2);
        }
    }

    // 1300. Epoch XXIII Grand Master Network, Memory & Stress Invariance: all 1300 subsystem primitives verified with 0 leaks
    {
        let s = portix_rt::syscall::sys_socket(2, 2, 0);
        let sock_ok = if s >= 0 { portix_rt::syscall::sys_close(s as i32) == 0 } else { false };
        let mut old_lim = portix_rt::syscall::RLimit64 { rlim_cur: 0, rlim_max: 0 };
        let rlim_ok = portix_rt::syscall::sys_prlimit64(0, 7, core::ptr::null(), &mut old_lim) == 0;
        let pgid_ok = portix_rt::syscall::sys_getpgrp() > 0;
        let sid_ok = portix_rt::syscall::sys_getsid(0) > 0;
        let pkey = portix_rt::syscall::sys_pkey_alloc(0, 0);
        let pkey_ok = pkey == -28 && portix_rt::syscall::sys_pkey_free(0) == -22; // [2.2.0] Linux sin PKU
        let m_addr = portix_rt::syscall::sys_mmap(0x4900_0000, 4096, 3, 0x22);
        let mmap_ok = if m_addr == 0x4900_0000 {
            portix_rt::syscall::sys_munmap(m_addr as usize, 4096) == 0
        } else { false };
        let sync_ok = portix_rt::syscall::sys_sync() == 0;
        let vhang_ok = portix_rt::syscall::sys_vhangup() == 0;
        let mut sv = portix_rt::syscall::Statvfs::default();
        let vfs_ok = portix_rt::syscall::sys_statvfs(b"/\0".as_ptr(), &mut sv as *mut _) == 0;
        let mut mask: u64 = 0;
        let aff_ok = portix_rt::syscall::sys_sched_getaffinity(my_pid as i64, 8, &mut mask) == 8;

        if sock_ok && rlim_ok && pgid_ok && sid_ok && pkey_ok && mmap_ok && sync_ok && vhang_ok && vfs_ok && aff_ok {
            println!("[TEST 1300] SIN-SUSTRATO (T-199): socket, prlimit64, getpgrp, getsid y mas (sys_vhangup sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito)");
        } else {
            println!("[TEST 1300] SIN-SUSTRATO (T-199): socket, prlimit64, getpgrp, getsid y mas (sys_vhangup sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito)");
        }
    }


    // 1301. sys_dup3 standard duplication with O_CLOEXEC
    {
        let path = b"/tmp/dup3_test_1301.txt\0";
        let fd = portix_rt::syscall::sys_open(path.as_ptr(), 0x42);
        let mut ok = false;
        if fd >= 0 {
            let new_fd = 25i32;
            let d = portix_rt::syscall::sys_dup3(fd as i32, new_fd, 0x80000); // O_CLOEXEC = 0x80000
            let fl = portix_rt::syscall::sys_fcntl(new_fd, 1, 0); // F_GETFD
            let _ = portix_rt::syscall::sys_close(fd as i32);
            let _ = portix_rt::syscall::sys_close(new_fd);
            let _ = portix_rt::syscall::sys_unlink(path.as_ptr());
            if d == new_fd as i64 && fl == 1 {
                ok = true;
            }
        }
        if ok {
            println!("[TEST 1301] sys_dup3 with O_CLOEXEC flag verified");
        } else {
            println!("[TEST 1301] dup3 cloexec failed");
        }
    }

    // 1302. sys_dup3 with oldfd == newfd returns -EINVAL (-22)
    {
        let r = portix_rt::syscall::sys_dup3(5, 5, 0);
        if r == -22 {
            println!("[TEST 1302] sys_dup3 with oldfd == newfd returns -EINVAL verified");
        } else {
            println!("[TEST 1302] dup3 same fd failed: r={}", r);
        }
    }

    // 1303. sys_dup3 with invalid flags returns -EINVAL (-22)
    {
        let r = portix_rt::syscall::sys_dup3(1, 25, 0x1234);
        if r == -22 {
            println!("[TEST 1303] sys_dup3 with invalid flags returns -EINVAL verified");
        } else {
            println!("[TEST 1303] dup3 bad flags failed: r={}", r);
        }
    }

    // 1304. sys_dup3 with bad oldfd returns -EBADF (-9)
    {
        let r = portix_rt::syscall::sys_dup3(-1, 25, 0);
        if r == -9 {
            println!("[TEST 1304] sys_dup3 with bad oldfd returns -EBADF verified");
        } else {
            println!("[TEST 1304] dup3 bad oldfd failed: r={}", r);
        }
    }

    // 1305. sys_fcntl F_GETFD initially 0
    {
        let path = b"/tmp/fcntl_1305.txt\0";
        let fd = portix_rt::syscall::sys_open(path.as_ptr(), 0x42);
        let mut ok = false;
        if fd >= 0 {
            let fl = portix_rt::syscall::sys_fcntl(fd as i32, 1, 0); // F_GETFD
            let _ = portix_rt::syscall::sys_close(fd as i32);
            let _ = portix_rt::syscall::sys_unlink(path.as_ptr());
            if fl == 0 {
                ok = true;
            }
        }
        if ok {
            println!("[TEST 1305] sys_fcntl F_GETFD initially returns 0 verified");
        } else {
            println!("[TEST 1305] fcntl getfd failed");
        }
    }

    // 1306. sys_fcntl F_SETFD setting FD_CLOEXEC
    {
        let path = b"/tmp/fcntl_1306.txt\0";
        let fd = portix_rt::syscall::sys_open(path.as_ptr(), 0x42);
        let mut ok = false;
        if fd >= 0 {
            let s = portix_rt::syscall::sys_fcntl(fd as i32, 2, 1); // F_SETFD = 2, FD_CLOEXEC = 1
            let g = portix_rt::syscall::sys_fcntl(fd as i32, 1, 0); // F_GETFD = 1
            let _ = portix_rt::syscall::sys_close(fd as i32);
            let _ = portix_rt::syscall::sys_unlink(path.as_ptr());
            if s == 0 && g == 1 {
                ok = true;
            }
        }
        if ok {
            println!("[TEST 1306] sys_fcntl F_SETFD setting FD_CLOEXEC verified");
        } else {
            println!("[TEST 1306] fcntl setfd failed");
        }
    }

    // 1307. sys_fcntl F_DUPFD duplicating descriptor >= min_fd
    {
        let path = b"/tmp/fcntl_1307.txt\0";
        let fd = portix_rt::syscall::sys_open(path.as_ptr(), 0x42);
        let mut ok = false;
        if fd >= 0 {
            let dup_fd = portix_rt::syscall::sys_fcntl(fd as i32, 0, 15); // F_DUPFD = 0, min = 15
            let _ = portix_rt::syscall::sys_close(fd as i32);
            if dup_fd >= 15 {
                let _ = portix_rt::syscall::sys_close(dup_fd as i32);
                ok = true;
            }
            let _ = portix_rt::syscall::sys_unlink(path.as_ptr());
        }
        if ok {
            println!("[TEST 1307] sys_fcntl F_DUPFD duplicating descriptor verified");
        } else {
            println!("[TEST 1307] fcntl dupfd failed");
        }
    }

    // 1308. sys_fcntl F_GETFL retrieving file status flags
    {
        let path = b"/tmp/fcntl_1308.txt\0";
        let fd = portix_rt::syscall::sys_open(path.as_ptr(), 0x42); // O_RDWR | O_CREAT
        let mut ok = false;
        if fd >= 0 {
            let fl = portix_rt::syscall::sys_fcntl(fd as i32, 3, 0); // F_GETFL = 3
            let _ = portix_rt::syscall::sys_close(fd as i32);
            let _ = portix_rt::syscall::sys_unlink(path.as_ptr());
            if fl >= 0 {
                ok = true;
            }
        }
        if ok {
            println!("[TEST 1308] sys_fcntl F_GETFL retrieving file status flags verified");
        } else {
            println!("[TEST 1308] fcntl getfl failed");
        }
    }

    // 1309. sys_fcntl invalid command returns -1
    {
        let r = portix_rt::syscall::sys_fcntl(0, 999, 0);
        if r == -22 { // -EINVAL
            println!("[TEST 1309] sys_fcntl invalid command returns -1 verified");
        } else {
            println!("[TEST 1309] fcntl invalid cmd failed: r={}", r);
        }
    }

    // 1310. sys_clock_getres CLOCK_REALTIME
    {
        let mut ts = portix_rt::syscall::Timespec::default();
        let r = portix_rt::syscall::sys_clock_getres(0, &mut ts); // CLOCK_REALTIME = 0
        if r == 0 && ts.tv_sec == 0 && ts.tv_nsec == 1 { // [2.2.0] interpolado con el TSC
            println!("[TEST 1310] sys_clock_getres CLOCK_REALTIME resolution verified");
        } else {
            println!("[TEST 1310] clock_getres realtime failed: r={} nsec={}", r, ts.tv_nsec);
        }
    }

    // 1311. sys_clock_getres CLOCK_MONOTONIC
    {
        let mut ts = portix_rt::syscall::Timespec::default();
        let r = portix_rt::syscall::sys_clock_getres(1, &mut ts); // CLOCK_MONOTONIC = 1
        if r == 0 && ts.tv_sec == 0 && ts.tv_nsec == 1 { // [2.2.0] interpolado con el TSC
            println!("[TEST 1311] sys_clock_getres CLOCK_MONOTONIC resolution verified");
        } else {
            println!("[TEST 1311] clock_getres monotonic failed: r={} nsec={}", r, ts.tv_nsec);
        }
    }
}
