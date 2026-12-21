//! TEST 210 a 259, en el orden de la suite.
//!
//! Separado de `main.rs` sin cambios en el código (T-270).

use crate::*;

pub(crate) fn run() {

    // 206. sys_chown Null Pointer Security (EFAULT)
    {
        let res = portix_rt::syscall::sys_chown(core::ptr::null(), 0, 0);
        if res == -14 {
            println!("[TEST 210] sys_chown null pointer safely returns -EFAULT (-14)");
        } else {
            println!("[TEST 210] chown null failed: res={}", res);
        }
    }

    // 207. sys_fchown Unprivileged User Rejection (EPERM)
    {
        let fd = portix_rt::syscall::sys_open(b"/tmp/fchown_test.txt\0".as_ptr(), 0x0042) as i32;
        if fd >= 0 {
            let fch_res = portix_rt::fchown(fd, 0, 0);
            let _ = portix_rt::syscall::sys_close(fd);
            let _ = portix_rt::unlink("/tmp/fchown_test.txt");
            if fch_res == Err(-1) {
                println!("[TEST 211] sys_fchown unprivileged change safely rejected (-EPERM)");
            } else {
                println!("[TEST 211] fchown unprivileged failed: {:?}", fch_res);
            }
        } else {
            println!("[TEST 211] open for fchown failed: fd={}", fd);
        }
    }

    // 208. sys_fchown On Invalid File Descriptor (EBADF)
    {
        let r1 = portix_rt::fchown(-1, 0, 0);
        let r2 = portix_rt::fchown(115, 0, 0);
        if r1 == Err(-9) && r2 == Err(-9) {
            println!("[TEST 212] sys_fchown on invalid descriptors safely rejected (-EBADF)");
        } else {
            println!("[TEST 212] fchown invalid failed: r1={:?} r2={:?}", r1, r2);
        }
    }

    // 209. sys_fchown On Pipe Descriptor (EINVAL or EPERM)
    {
        if let Ok((r_fd, w_fd)) = portix_rt::pipe() {
            let r_pipe = portix_rt::fchown(r_fd, 0, 0);
            let _ = portix_rt::syscall::sys_close(r_fd);
            let _ = portix_rt::syscall::sys_close(w_fd);
            if r_pipe == Err(-1) {
                println!("[TEST 213] sys_fchown(0, 0) on own pipe without root returns -EPERM");
            } else {
                println!("[TEST 213] fchown pipe failed: {:?}", r_pipe);
            }
        }
    }

    // 210. File Permission Modification Roundtrip Lifecycle
    {
        let fd = portix_rt::syscall::sys_open(b"/tmp/perm_roundtrip.txt\0".as_ptr(), 0x0042) as i32;
        if fd >= 0 {
            let _ = portix_rt::syscall::sys_close(fd);
        }
        let ch_res = portix_rt::chmod("/tmp/perm_roundtrip.txt", 0o444);
        let st_res = portix_rt::stat("/tmp/perm_roundtrip.txt");
        let _ = portix_rt::unlink("/tmp/perm_roundtrip.txt");
        if ch_res.is_ok() && st_res.is_ok() && (st_res.unwrap().st_mode & 0o777) == 0o444 {
            println!("[TEST 214] File permission roundtrip to read-only 0o444 verified");
        } else {
            println!("[TEST 214] perm roundtrip failed: ch={:?} st={:?}", ch_res, st_res);
        }
    }

    // 211. Directory Permission Modification Roundtrip Lifecycle
    {
        let _ = portix_rt::mkdir("/tmp/dir_perm_test", 0o755);
        let ch_res = portix_rt::chmod("/tmp/dir_perm_test", 0o700);
        let st_res = portix_rt::stat("/tmp/dir_perm_test");
        let _ = portix_rt::rmdir("/tmp/dir_perm_test");
        if ch_res.is_ok() && st_res.is_ok() {
            let st = st_res.unwrap();
            let is_dir = (st.st_mode & 0o170000) == 0o040000;
            if is_dir && (st.st_mode & 0o777) == 0o700 {
                println!("[TEST 215] Directory chmod to 0o700 preserving S_IFDIR verified");
            } else {
                println!("[TEST 215] dir perm failed: mode=0o{:o}", st.st_mode);
            }
        } else {
            println!("[TEST 215] dir perm failed: ch={:?} st={:?}", ch_res, st_res);
        }
    }

    // 212. sys_times Successive Monotonic Invariance
    {
        let mut t1 = portix_rt::syscall::Tms::default();
        let mut t2 = portix_rt::syscall::Tms::default();
        let r1 = portix_rt::times(&mut t1).unwrap_or(0);
        let mut dummy = 0u64;
        for i in 0..5_000u64 { dummy = dummy.wrapping_add(i); }
        let r2 = portix_rt::times(&mut t2).unwrap_or(0);
        if r2 >= r1 {
            println!("[TEST 216] sys_times successive monotonic advancement verified: {} -> {}", r1, r2);
        } else {
            println!("[TEST 216] times monotonicity failed: r1={} r2={}", r1, r2);
        }
    }

    // 213. stat & fstat Metadata Exact Invariance
    {
        let fd = portix_rt::syscall::sys_open(b"/tmp/stat_match.txt\0".as_ptr(), 0x0042) as i32;
        if fd >= 0 {
            let _ = portix_rt::syscall::sys_write(fd, b"match_content".as_ptr(), 13);
            let st_path = portix_rt::stat("/tmp/stat_match.txt");
            let mut st_fd = portix_rt::Stat::default();
            let fst_res = portix_rt::fstat(fd, &mut st_fd);
            let _ = portix_rt::syscall::sys_close(fd);
            let _ = portix_rt::unlink("/tmp/stat_match.txt");
            if let Ok(st_p) = st_path {
                if fst_res.is_ok() && st_p.st_size == st_fd.st_size && st_p.st_mode == st_fd.st_mode && st_p.st_size == 13 {
                    println!("[TEST 217] stat and fstat report identical metadata (size=13 mode=0o{:o})", st_p.st_mode);
                } else {
                    println!("[TEST 217] stat match failed: path=(sz={} m=0o{:o}) fd=(sz={} m=0o{:o})", st_p.st_size, st_p.st_mode, st_fd.st_size, st_fd.st_mode);
                }
            } else {
                println!("[TEST 217] stat failed: {:?}", st_path);
            }
        } else {
            println!("[TEST 217] open for stat match failed: fd={}", fd);
        }
    }

    // 214. sys_pause Suspension & Interruption Semantics (EINTR)
    {
        // [T-001/FIFO] `pause` REAL: debe BLOQUEAR hasta que llegue una señal.
        // Se arma SIGALRM a 1 s con manejador (usr1_handler registra el número)
        // y se exige: retorno -EINTR, el manejador vio la señal 14, y pasó al
        // menos ~1 s (si pause volviera al instante, como antes, falla).
        SIG_LAST.store(0, Ordering::SeqCst);
        let act = portix_rt::syscall::SigAction { sa_handler: usr1_handler as *const () as usize, sa_flags: 0, sa_mask: 0 };
        let _ = portix_rt::sigaction(14, Some(&act), None);
        let t0 = portix_rt::syscall::sys_uptime();
        let _ = portix_rt::alarm(1);
        let ret = portix_rt::pause();
        let dt = portix_rt::syscall::sys_uptime().wrapping_sub(t0);
        let _ = portix_rt::sysaction_default(14);
        if ret == -4 && SIG_LAST.load(Ordering::SeqCst) == 14 && dt >= 50 {
            println!("[TEST 218] sys_pause correctly returns -EINTR (-4) on interruption");
        } else {
            println!("[TEST 218] pause returned: {} (handler={} ticks={})", ret, SIG_LAST.load(Ordering::SeqCst), dt);
        }
    }

    // 215. alarm Basic Arming & Cancellation
    {
        let prev = portix_rt::alarm(10);
        let rem = portix_rt::alarm(0);
        if prev == 0 && rem > 0 && rem <= 10 {
            println!("[TEST 219] alarm(10) returned prev=0, alarm(0) cancelled returning rem={}", rem);
        } else {
            println!("[TEST 219] alarm failed: prev={} rem={}", prev, rem);
        }
    }

    // 216. alarm Successive Re-arming
    {
        let _ = portix_rt::alarm(20);
        let rem = portix_rt::alarm(5);
        let rem2 = portix_rt::alarm(0);
        if rem >= 19 && rem <= 20 && rem2 >= 4 && rem2 <= 5 {
            println!("[TEST 220] successive alarm(20)->alarm(5) returned rem={}, cancelled with rem2={}", rem, rem2);
        } else {
            println!("[TEST 220] successive alarm failed: rem={} rem2={}", rem, rem2);
        }
    }

    // 217. sched_yield Relinquish CPU Quantum
    {
        let res = portix_rt::sched_yield();
        if res.is_ok() {
            println!("[TEST 221] sched_yield successfully relinquished CPU quantum");
        } else {
            println!("[TEST 221] sched_yield failed: {:?}", res);
        }
    }

    // 222. sched_yield: 5 cesiones seguidas devuelven 0 y el estado del proceso sigue intacto
    {
        let mut count = 0;
        let mut acc: u64 = 0x1234_5678_9ABC_DEF0;
        let mut expected: u64 = 0x1234_5678_9ABC_DEF0;
        for i in 0..5u64 {
            acc = core::hint::black_box(acc.rotate_left(7) ^ (i * 0x9E37_79B9));
            if portix_rt::sched_yield().is_ok() {
                count += 1;
            }
            acc = core::hint::black_box(acc);
            expected = expected.rotate_left(7) ^ (i * 0x9E37_79B9);
        }
        if count == 5 && acc == expected {
            println!("[TEST 222] 5 sched_yield seguidos devuelven 0 y el acumulador mantenido entre cesiones sigue intacto ({:#x})", acc);
        } else {
            println!("[TEST 222] sched_yield loop failed: count={} acc={:#x} esperado={:#x}", count, acc, expected);
        }
    }

    // 219. getresuid Query Real, Effective, Saved UIDs
    {
        match portix_rt::getresuid() {
            Ok((r, e, s)) => {
                println!("[TEST 223] getresuid succeeded: ruid={} euid={} suid={}", r, e, s);
            }
            Err(err) => {
                println!("[TEST 223] getresuid failed: err={}", err);
            }
        }
    }

    // 220. getresuid Null Pointer Safety (EFAULT)
    {
        let ret = portix_rt::syscall::sys_getresuid(core::ptr::null_mut(), core::ptr::null_mut(), core::ptr::null_mut());
        if ret == -14 {
            println!("[TEST 224] getresuid rejects null pointers with -EFAULT (-14)");
        } else {
            println!("[TEST 224] getresuid null pointer check returned: {}", ret);
        }
    }

    // 221. setresuid Valid Invariant
    {
        if let Ok((r, e, s)) = portix_rt::getresuid() {
            let res = portix_rt::setresuid(r, e, s);
            if res.is_ok() {
                println!("[TEST 225] setresuid with identical IDs succeeded");
            } else {
                println!("[TEST 225] setresuid with identical IDs failed: {:?}", res);
            }
        } else {
            println!("[TEST 225] getresuid prerequisite failed");
        }
    }

    // 222. setresuid Unprivileged Arbitrary UID Rejection (EPERM)
    {
        let res = portix_rt::setresuid(9999, 9999, 9999);
        if res == Err(-1) {
            println!("[TEST 226] unprivileged setresuid to arbitrary UID rejected with -EPERM (-1)");
        } else {
            println!("[TEST 226] setresuid unexpected result: {:?}", res);
        }
    }

    // 223. setresuid (uid_t)-1 Wildcard Unchanged
    {
        if let Ok((r1, e1, s1)) = portix_rt::getresuid() {
            let res = portix_rt::setresuid(0xFFFFFFFF, 0xFFFFFFFF, 0xFFFFFFFF);
            if res.is_ok() {
                if let Ok((r2, e2, s2)) = portix_rt::getresuid() {
                    if r1 == r2 && e1 == e2 && s1 == s2 {
                        println!("[TEST 227] setresuid(-1, -1, -1) leaves all UIDs unchanged");
                    } else {
                        println!("[TEST 227] setresuid changed IDs: ({},{},{}) -> ({},{},{})", r1,e1,s1, r2,e2,s2);
                    }
                } else {
                    println!("[TEST 227] second getresuid failed");
                }
            } else {
                println!("[TEST 227] setresuid(-1) failed: {:?}", res);
            }
        }
    }

    // 224. getresgid Query Real, Effective, Saved GIDs
    {
        match portix_rt::getresgid() {
            Ok((r, e, s)) => {
                println!("[TEST 228] getresgid succeeded: rgid={} egid={} sgid={}", r, e, s);
            }
            Err(err) => {
                println!("[TEST 228] getresgid failed: err={}", err);
            }
        }
    }

    // 225. getresgid Null Pointer Safety (EFAULT)
    {
        let ret = portix_rt::syscall::sys_getresgid(core::ptr::null_mut(), core::ptr::null_mut(), core::ptr::null_mut());
        if ret == -14 {
            println!("[TEST 229] getresgid rejects null pointers with -EFAULT (-14)");
        } else {
            println!("[TEST 229] getresgid null pointer check returned: {}", ret);
        }
    }

    // 226. setresgid Valid Invariant
    {
        if let Ok((r, e, s)) = portix_rt::getresgid() {
            let res = portix_rt::setresgid(r, e, s);
            if res.is_ok() {
                println!("[TEST 230] setresgid with identical GIDs succeeded");
            } else {
                println!("[TEST 230] setresgid with identical GIDs failed: {:?}", res);
            }
        } else {
            println!("[TEST 230] getresgid prerequisite failed");
        }
    }

    // 227. setresgid Unprivileged Arbitrary GID Rejection (EPERM)
    {
        let res = portix_rt::setresgid(9999, 9999, 9999);
        if res == Err(-1) {
            println!("[TEST 231] unprivileged setresgid to arbitrary GID rejected with -EPERM (-1)");
        } else {
            println!("[TEST 231] setresgid unexpected result: {:?}", res);
        }
    }

    // 228. sys_link Hard Link Creation
    {
        let fd = portix_rt::syscall::sys_open(b"/tmp/link_src.txt\0".as_ptr(), 0x0042) as i32;
        if fd >= 0 {
            let _ = portix_rt::syscall::sys_write(fd, b"linked_payload_data".as_ptr(), 19);
            let _ = portix_rt::syscall::sys_close(fd);

            let lres = portix_rt::link("/tmp/link_src.txt", "/tmp/link_dst.txt");
            if lres.is_ok() {
                println!("[TEST 232] link('/tmp/link_src.txt', '/tmp/link_dst.txt') succeeded");
            } else {
                println!("[TEST 232] link failed: {:?}", lres);
            }
        } else {
            println!("[TEST 232] open link source failed");
        }
    }

    // 229. link Data Identity Verification
    {
        let fd = portix_rt::syscall::sys_open(b"/tmp/link_dst.txt\0".as_ptr(), 0) as i32;
        if fd >= 0 {
            let mut buf = [0u8; 32];
            let n = portix_rt::syscall::sys_read(fd, buf.as_mut_ptr(), 32);
            let _ = portix_rt::syscall::sys_close(fd);
            if n == 19 && &buf[..19] == b"linked_payload_data" {
                println!("[TEST 233] link destination verifies exact content match (19 bytes)");
            } else {
                println!("[TEST 233] link content mismatch: n={} data={:?}", n, &buf[..n.max(0) as usize]);
            }
        } else {
            println!("[TEST 233] open link destination failed");
        }
    }

    // 230. link Non-Existent Source (ENOENT)
    {
        let res = portix_rt::link("/tmp/no_such_file_xyz.txt", "/tmp/bad_dst.txt");
        if res == Err(-2) {
            println!("[TEST 234] link with non-existent source rejected with -ENOENT (-2)");
        } else {
            println!("[TEST 234] link non-existent source returned: {:?}", res);
        }
    }

    // 231. link Existing Destination (EEXIST)
    {
        let res = portix_rt::link("/tmp/link_src.txt", "/tmp/link_dst.txt");
        if res == Err(-17) {
            println!("[TEST 235] link with existing destination rejected with -EEXIST (-17)");
        } else {
            println!("[TEST 235] link existing destination returned: {:?}", res);
        }
    }

    // 232. link Directory Rejection (EPERM)
    {
        let _ = portix_rt::mkdir("/tmp/link_dir", 0o755);
        let res = portix_rt::link("/tmp/link_dir", "/tmp/link_dir_alias");
        let _ = portix_rt::rmdir("/tmp/link_dir");
        if res == Err(-1) {
            println!("[TEST 236] link on directory rejected with -EPERM (-1)");
        } else {
            println!("[TEST 236] link directory returned: {:?}", res);
        }
    }

    // 233. link Null Pointer Safety (EFAULT)
    {
        let ret = portix_rt::syscall::sys_link(core::ptr::null(), core::ptr::null());
        if ret == -14 {
            println!("[TEST 237] link rejects null pointers with -EFAULT (-14)");
        } else {
            println!("[TEST 237] link null pointer returned: {}", ret);
        }
    }

    // 234. unlink Source Retains Link Destination Data
    {
        let _ = portix_rt::unlink("/tmp/link_src.txt");
        let fd = portix_rt::syscall::sys_open(b"/tmp/link_dst.txt\0".as_ptr(), 0) as i32;
        if fd >= 0 {
            let mut buf = [0u8; 32];
            let n = portix_rt::syscall::sys_read(fd, buf.as_mut_ptr(), 32);
            let _ = portix_rt::syscall::sys_close(fd);
            let _ = portix_rt::unlink("/tmp/link_dst.txt");
            if n == 19 && &buf[..19] == b"linked_payload_data" {
                println!("[TEST 238] unlinking source leaves destination hard link fully accessible");
            } else {
                println!("[TEST 238] unlinked link read failed: n={}", n);
            }
        } else {
            println!("[TEST 238] open remaining link destination failed");
        }
    }

    // 235. writev Scatter/Gather Writing
    {
        let fd = portix_rt::syscall::sys_open(b"/tmp/scatter.txt\0".as_ptr(), 0x0042) as i32;
        if fd >= 0 {
            let chunk1 = b"HELLO_";
            let chunk2 = b"SCATTER_";
            let chunk3 = b"WORLD";
            let iov = [
                portix_rt::syscall::IoVec { iov_base: chunk1.as_ptr() as *mut u8, iov_len: chunk1.len() },
                portix_rt::syscall::IoVec { iov_base: chunk2.as_ptr() as *mut u8, iov_len: chunk2.len() },
                portix_rt::syscall::IoVec { iov_base: chunk3.as_ptr() as *mut u8, iov_len: chunk3.len() },
            ];
            let wres = portix_rt::writev(fd, &iov);
            let _ = portix_rt::syscall::sys_close(fd);
            if wres == Ok(19) {
                println!("[TEST 239] writev successfully gathered and wrote 3 vectors (19 bytes)");
            } else {
                println!("[TEST 239] writev failed: {:?}", wres);
            }
        } else {
            println!("[TEST 239] open scatter.txt failed");
        }
    }

    // 236. readv Scatter/Gather Reading
    {
        let fd = portix_rt::syscall::sys_open(b"/tmp/scatter.txt\0".as_ptr(), 0) as i32;
        if fd >= 0 {
            let mut b1 = [0u8; 6];
            let mut b2 = [0u8; 8];
            let mut b3 = [0u8; 5];
            let mut iov = [
                portix_rt::syscall::IoVec { iov_base: b1.as_mut_ptr(), iov_len: 6 },
                portix_rt::syscall::IoVec { iov_base: b2.as_mut_ptr(), iov_len: 8 },
                portix_rt::syscall::IoVec { iov_base: b3.as_mut_ptr(), iov_len: 5 },
            ];
            let rres = portix_rt::readv(fd, &mut iov);
            let _ = portix_rt::syscall::sys_close(fd);
            let _ = portix_rt::unlink("/tmp/scatter.txt");
            if rres == Ok(19) && &b1 == b"HELLO_" && &b2 == b"SCATTER_" && &b3 == b"WORLD" {
                println!("[TEST 240] readv successfully scattered 19 bytes across 3 destination vectors");
            } else {
                println!("[TEST 240] readv failed: rres={:?} b1={:?} b2={:?} b3={:?}", rres, &b1, &b2, &b3);
            }
        } else {
            println!("[TEST 240] open scatter.txt for read failed");
        }
    }

    // 237. writev Invalid FD (EBADF)
    {
        let iov = [portix_rt::syscall::IoVec { iov_base: b"X".as_ptr() as *mut u8, iov_len: 1 }];
        let res = portix_rt::writev(99, &iov);
        if res == Err(-9) {
            println!("[TEST 241] writev on invalid FD rejected with -EBADF");
        } else {
            println!("[TEST 241] writev on invalid FD returned: {:?}", res);
        }
    }

    // 238. writev Negative iovcnt (EINVAL)
    {
        let ret = portix_rt::syscall::sys_writev(1, core::ptr::null(), -1);
        if ret == -22 {
            println!("[TEST 242] writev with negative count rejected with -EINVAL (-22)");
        } else {
            println!("[TEST 242] writev negative count returned: {}", ret);
        }
    }

    // 239. writev Null Pointer Security (EFAULT)
    {
        let ret = portix_rt::syscall::sys_writev(1, core::ptr::null(), 2);
        if ret == -14 {
            println!("[TEST 243] writev with null iov pointer rejected with -EFAULT (-14)");
        } else {
            println!("[TEST 243] writev null pointer returned: {}", ret);
        }
    }

    // 240. pread Read at Offset Without Advancing FD Position
    {
        let fd = portix_rt::syscall::sys_open(b"/tmp/pread_test.txt\0".as_ptr(), 0x0042) as i32;
        if fd >= 0 {
            let _ = portix_rt::syscall::sys_write(fd, b"0123456789ABCDEF".as_ptr(), 16);
            let _ = portix_rt::syscall::sys_lseek(fd, 4, 0); // SEEK_SET to 4
            let mut pbuf = [0u8; 4];
            let pres = portix_rt::pread(fd, &mut pbuf, 8); // Read 4 bytes at offset 8: "89AB"
            let mut norm_buf = [0u8; 4];
            let n = portix_rt::syscall::sys_read(fd, norm_buf.as_mut_ptr(), 4);
            let _ = portix_rt::syscall::sys_close(fd);
            let _ = portix_rt::unlink("/tmp/pread_test.txt");

            if pres == Ok(4) && &pbuf == b"89AB" && n == 4 && &norm_buf == b"4567" {
                println!("[TEST 244] pread read 4 bytes at offset 8 without altering FD seek position (at 4)");
            } else {
                println!("[TEST 244] pread failed: pres={:?} pbuf={:?} norm={:?}", pres, &pbuf, &norm_buf);
            }
        } else {
            println!("[TEST 244] open pread_test.txt failed");
        }
    }

    // 241. pwrite Write at Offset Without Advancing FD Position
    {
        let fd = portix_rt::syscall::sys_open(b"/tmp/pwrite_test.txt\0".as_ptr(), 0x0042) as i32;
        if fd >= 0 {
            let _ = portix_rt::syscall::sys_write(fd, b"AAAAAABBBBBB".as_ptr(), 12);
            let _ = portix_rt::syscall::sys_lseek(fd, 2, 0); // pos = 2
            let pwres = portix_rt::pwrite(fd, b"ZZ", 6); // pwrite at offset 6: overwrite first two B's
            let _ = portix_rt::syscall::sys_write(fd, b"YY".as_ptr(), 2);
            let _ = portix_rt::syscall::sys_lseek(fd, 0, 0);
            let mut all_buf = [0u8; 12];
            let _ = portix_rt::syscall::sys_read(fd, all_buf.as_mut_ptr(), 12);
            let _ = portix_rt::syscall::sys_close(fd);
            let _ = portix_rt::unlink("/tmp/pwrite_test.txt");

            if pwres == Ok(2) && &all_buf == b"AAYYAAZZBBBB" {
                println!("[TEST 245] pwrite modified offset 6 without altering pos, resulting in exact buffer 'AAYYAAZZBBBB'");
            } else {
                println!("[TEST 245] pwrite failed: pwres={:?} buf={:?}", pwres, core::str::from_utf8(&all_buf));
            }
        } else {
            println!("[TEST 245] open pwrite_test.txt failed");
        }
    }

    // 242. pread on Pipe Rejection (ESPIPE)
    {
        if let Ok((rfd, wfd)) = portix_rt::pipe() {
            let mut buf = [0u8; 4];
            let res = portix_rt::pread(rfd, &mut buf, 0);
            let _ = portix_rt::syscall::sys_close(rfd);
            let _ = portix_rt::syscall::sys_close(wfd);
            if res == Err(-29) {
                println!("[TEST 246] pread on pipe descriptor rejected with -ESPIPE (-29)");
            } else {
                println!("[TEST 246] pread on pipe returned: {:?}", res);
            }
        } else {
            println!("[TEST 246] pipe creation failed");
        }
    }

    // 243. pread Negative Offset (EINVAL)
    {
        let fd = portix_rt::syscall::sys_open(b"/tmp/neg_off.txt\0".as_ptr(), 0x0042) as i32;
        if fd >= 0 {
            let mut buf = [0u8; 4];
            let res = portix_rt::pread(fd, &mut buf, -5);
            let _ = portix_rt::syscall::sys_close(fd);
            let _ = portix_rt::unlink("/tmp/neg_off.txt");
            if res == Err(-22) {
                println!("[TEST 247] pread with negative offset rejected with -EINVAL (-22)");
            } else {
                println!("[TEST 247] pread negative offset returned: {:?}", res);
            }
        } else {
            println!("[TEST 247] open neg_off.txt failed");
        }
    }

    // 244. mprotect Page-Aligned Address
    {
        // [CICLO 50] 0x30000000 NO esta mapeado: mprotect debe devolver exactamente ENOMEM (-12),
        // y sobre una pagina realmente mapeada (mmap anonimo) debe devolver 0.
        let addr = 0x30000000 as *mut u8;
        let unmapped = portix_rt::mprotect(addr, 4096, 3); // PROT_READ | PROT_WRITE
        let pag = portix_rt::syscall::sys_mmap(0, 4096, 3, 0x22) as usize;
        let with_map = if pag != 0 && pag < 0x7FFF_FFFF_F000 {
            portix_rt::mprotect(pag as *mut u8, 4096, 1) // PROT_READ
        } else { Err(-99) };
        if unmapped == Err(-12) && with_map == Ok(()) {
            println!("[TEST 248] mprotect: unmapped 0x30000000 -> ENOMEM(-12), mapped page -> 0 (exact)");
        } else {
            println!("[TEST 248] mprotect failed: unmapped={:?} mapped={:?}", unmapped, with_map);
        }
    }

    // 245. mprotect Misaligned Address (EINVAL)
    {
        let misaligned = 0x30000042 as *mut u8;
        let res = portix_rt::mprotect(misaligned, 4096, 3);
        if res == Err(-22) {
            println!("[TEST 249] mprotect on misaligned address rejected with -EINVAL (-22)");
        } else {
            println!("[TEST 249] mprotect misaligned address returned: {:?}", res);
        }
    }

    // 246. socketpair AF_UNIX Creation
    {
        let res = portix_rt::socketpair(1, 1, 0); // AF_UNIX, SOCK_STREAM
        match res {
            Ok((s0, s1)) => {
                let mut st0 = portix_rt::Stat::default();
                let mut st1 = portix_rt::Stat::default();
                let f0 = portix_rt::fstat(s0, &mut st0);
                let f1 = portix_rt::fstat(s1, &mut st1);
                let _ = portix_rt::syscall::sys_close(s0);
                let _ = portix_rt::syscall::sys_close(s1);
                if f0.is_ok() && f1.is_ok() && (st0.st_mode & 0o170000) == 0o140000 && (st1.st_mode & 0o170000) == 0o140000 {
                    println!("[TEST 250] socketpair(AF_UNIX, SOCK_STREAM) created connected sockets [{}, {}] S_IFSOCK", s0, s1);
                } else {
                    println!("[TEST 250] socketpair fstat failed: st0=0o{:o} st1=0o{:o}", st0.st_mode, st1.st_mode);
                }
            }
            Err(e) => {
                println!("[TEST 250] socketpair creation failed: err={}", e);
            }
        }
    }

    // 247. socketpair Full-Duplex Bidirectional Ping-Pong
    {
        if let Ok((s0, s1)) = portix_rt::socketpair(1, 1, 0) {
            let _ = portix_rt::syscall::sys_write(s0, b"PING_FROM_0".as_ptr(), 11);
            let mut b1 = [0u8; 16];
            let n1 = portix_rt::syscall::sys_read(s1, b1.as_mut_ptr(), 16);

            let _ = portix_rt::syscall::sys_write(s1, b"PONG_FROM_1".as_ptr(), 11);
            let mut b0 = [0u8; 16];
            let n0 = portix_rt::syscall::sys_read(s0, b0.as_mut_ptr(), 16);

            let _ = portix_rt::syscall::sys_close(s0);
            let _ = portix_rt::syscall::sys_close(s1);

            if n1 == 11 && &b1[..11] == b"PING_FROM_0" && n0 == 11 && &b0[..11] == b"PONG_FROM_1" {
                println!("[TEST 251] socketpair bidirectional full-duplex ping-pong verified (11 bytes each direction)");
            } else {
                println!("[TEST 251] socketpair ping-pong failed: n1={} n0={}", n1, n0);
            }
        } else {
            println!("[TEST 251] socketpair prerequisite failed");
        }
    }

    // 248. socketpair poll Event Discrimination
    {
        if let Ok((s0, s1)) = portix_rt::socketpair(1, 1, 0) {
            let mut pfd = [portix_rt::syscall::PollFd {
                fd: s1,
                events: portix_rt::syscall::POLLIN | portix_rt::syscall::POLLOUT,
                revents: 0,
            }];
            let _ = portix_rt::poll(&mut pfd, 0);
            let r1 = pfd[0].revents;

            let _ = portix_rt::syscall::sys_write(s0, b"DATA".as_ptr(), 4);
            let _ = portix_rt::poll(&mut pfd, 0);
            let r2 = pfd[0].revents;

            let _ = portix_rt::syscall::sys_close(s0);
            let _ = portix_rt::syscall::sys_close(s1);

            if (r1 & portix_rt::syscall::POLLOUT) != 0 && (r1 & portix_rt::syscall::POLLIN) == 0 && (r2 & portix_rt::syscall::POLLIN) != 0 {
                println!("[TEST 252] socketpair poll correctly discriminated POLLOUT then POLLIN after write");
            } else {
                println!("[TEST 252] socketpair poll failed: r1=0x{:x} r2=0x{:x}", r1, r2);
            }
        } else {
            println!("[TEST 252] socketpair prerequisite failed");
        }
    }

    // 249. socketpair Closed Peer Returns EOF
    {
        if let Ok((s0, s1)) = portix_rt::socketpair(1, 1, 0) {
            let _ = portix_rt::syscall::sys_close(s0);
            let mut buf = [0u8; 8];
            let n = portix_rt::syscall::sys_read(s1, buf.as_mut_ptr(), 8);
            let _ = portix_rt::syscall::sys_close(s1);

            if n == 0 {
                println!("[TEST 253] socketpair read on closed peer returns 0 (EOF)");
            } else {
                println!("[TEST 253] socketpair closed peer returned: {}", n);
            }
        } else {
            println!("[TEST 253] socketpair prerequisite failed");
        }
    }

    // 250. socketpair Invalid Domain (EAFNOSUPPORT)
    {
        let res = portix_rt::socketpair(99, 1, 0);
        if res == Err(-97) {
            println!("[TEST 254] socketpair with invalid domain rejected with -EAFNOSUPPORT (-97)");
        } else {
            println!("[TEST 254] socketpair invalid domain returned: {:?}", res);
        }
    }

    // 251. sys_gettid Thread ID Query
    {
        let tid = portix_rt::gettid();
        let pid = portix_rt::getpid();
        if tid == pid && tid > 0 {
            println!("[TEST 255] gettid() matches getpid() (tid={} pid={})", tid, pid);
        } else {
            println!("[TEST 255] gettid failed: tid={} pid={}", tid, pid);
        }
    }

    // 252. sched_getparam Default Priority
    {
        let prio = portix_rt::sched_getparam(0);
        if prio == Ok(0) {
            println!("[TEST 256] sched_getparam(0) returns default priority 0");
        } else {
            println!("[TEST 256] sched_getparam failed: {:?}", prio);
        }
    }

    // 253. sched_getparam Null Pointer Security (EFAULT)
    {
        let ret = portix_rt::syscall::sys_sched_getparam(0, core::ptr::null_mut());
        if ret == -22 {
            println!("[TEST 257] sched_getparam rejects null pointer with -EINVAL (-22) como Linux");
        } else {
            println!("[TEST 257] sched_getparam null returned: {}", ret);
        }
    }

    // 254. sched_getparam Non-Existent PID (ESRCH)
    {
        let prio = portix_rt::sched_getparam(99999);
        if prio == Err(-3) {
            println!("[TEST 258] sched_getparam on non-existent PID rejected with -ESRCH (-3)");
        } else {
            println!("[TEST 258] sched_getparam non-existent returned: {:?}", prio);
        }
    }

    // 255. sched_setparam Priority 0 Valid
    {
        let res = portix_rt::sched_setparam(0, 0);
        if res.is_ok() {
            println!("[TEST 259] sched_setparam(0, 0) succeeded");
        } else {
            println!("[TEST 259] sched_setparam failed: {:?}", res);
        }
    }
}
