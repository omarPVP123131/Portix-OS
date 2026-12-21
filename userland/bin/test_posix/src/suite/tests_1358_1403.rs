//! TEST 1358 a 1403, en el orden de la suite.
//!
//! Separado de `main.rs` sin cambios en el código (T-270).

use crate::*;

pub(crate) fn run() {

    // 1358. sys_pidfd_send_signal with sig 0 returns 0
    {
        let my_pid = portix_rt::syscall::sys_getpid() as i32;
        let pfd = portix_rt::syscall::sys_pidfd_open(my_pid, 0);
        let mut ok = false;
        if pfd >= 0 {
            let r = portix_rt::syscall::sys_pidfd_send_signal(pfd as i32, 0, core::ptr::null(), 0);
            let _ = portix_rt::syscall::sys_close(pfd as i32);
            if r == 0 { ok = true; }
        }
        if ok {
            println!("[TEST 1358] sys_pidfd_send_signal signal 0 verified");
        } else {
            println!("[TEST 1358] sys_pidfd_send_signal signal 0 failed");
        }
    }

    // 1359. sys_pidfd_send_signal with invalid flags returns -EINVAL (-22)
    {
        let my_pid = portix_rt::syscall::sys_getpid() as i32;
        let pfd = portix_rt::syscall::sys_pidfd_open(my_pid, 0);
        let mut ok = false;
        if pfd >= 0 {
            let r = portix_rt::syscall::sys_pidfd_send_signal(pfd as i32, 0, core::ptr::null(), 1);
            let _ = portix_rt::syscall::sys_close(pfd as i32);
            if r == -22 { ok = true; }
        }
        if ok {
            println!("[TEST 1359] sys_pidfd_send_signal invalid flags returns -EINVAL verified");
        } else {
            println!("[TEST 1359] sys_pidfd_send_signal invalid flags failed");
        }
    }

    // 1360. sys_pidfd_send_signal on bad descriptor returns -EBADF (-9)
    {
        let r = portix_rt::syscall::sys_pidfd_send_signal(-1, 0, core::ptr::null(), 0);
        if r == -9 {
            println!("[TEST 1360] sys_pidfd_send_signal bad descriptor returns -EBADF verified");
        } else {
            println!("[TEST 1360] sys_pidfd_send_signal bad descriptor failed: r={}", r);
        }
    }

    // 1361. sys_getcpu query CPU 0 and node 0 returns 0
    {
        let mut cpu: u32 = 99;
        let mut node: u32 = 99;
        let r = portix_rt::syscall::sys_getcpu(&mut cpu as *mut u32, &mut node as *mut u32, core::ptr::null_mut());
        if r == 0 && cpu == 0 && node == 0 {
            println!("[TEST 1361] sys_getcpu query CPU and node 0 verified");
        } else {
            println!("[TEST 1361] sys_getcpu failed: r={} cpu={} node={}", r, cpu, node);
        }
    }

    // 1362. sys_getcpu with NULL pointers returns 0 safely
    {
        let r = portix_rt::syscall::sys_getcpu(core::ptr::null_mut(), core::ptr::null_mut(), core::ptr::null_mut());
        if r == 0 {
            println!("[TEST 1362] sys_getcpu with NULL pointers returns 0 verified");
        } else {
            println!("[TEST 1362] sys_getcpu with NULL failed: r={}", r);
        }
    }

    // 1363. sys_mremap with unaligned old_address returns -EINVAL (-22)
    {
        let r = portix_rt::syscall::sys_mremap(0x123, 4096, 8192, 0, 0);
        if r == -22 {
            println!("[TEST 1363] sys_mremap unaligned old_address returns -EINVAL verified");
        } else {
            println!("[TEST 1363] sys_mremap unaligned failed: r={}", r);
        }
    }

    // 1364. sys_mremap with zero old_size returns -EINVAL (-22)
    {
        let r = portix_rt::syscall::sys_mremap(0x4000_0000, 0, 8192, 0, 0);
        if r == -22 {
            println!("[TEST 1364] sys_mremap zero old_size returns -EINVAL verified");
        } else {
            println!("[TEST 1364] sys_mremap zero old_size failed: r={}", r);
        }
    }

    // 1365. sys_mremap shrinking an existing allocation from 8192 to 4096 bytes
    {
        let addr = portix_rt::syscall::sys_mmap(0x4E00_0000, 8192, 3, 0x22);
        let mut ok = false;
        if addr == 0x4E00_0000 {
            let r = portix_rt::syscall::sys_mremap(addr as usize, 8192, 4096, 0, 0);
            let u = portix_rt::syscall::sys_munmap(addr as usize, 4096);
            if r == addr && u == 0 { ok = true; }
        }
        if ok {
            println!("[TEST 1365] sys_mremap shrink allocation verified");
        } else {
            println!("[TEST 1365] sys_mremap shrink failed: addr={}", addr);
        }
    }

    // 1366. sys_ppoll with 0 fds and zero Timespec timeout returns 0
    {
        let ts = portix_rt::Timespec { tv_sec: 0, tv_nsec: 0 };
        let r = portix_rt::syscall::sys_ppoll(core::ptr::null_mut(), 0, &ts as *const _, core::ptr::null());
        if r == 0 {
            println!("[TEST 1366] sys_ppoll zero timeout returns 0 verified");
        } else {
            println!("[TEST 1366] sys_ppoll zero timeout failed: r={}", r);
        }
    }

    // 1367. sys_ppoll with invalid tv_nsec returns -EINVAL (-22)
    {
        let ts = portix_rt::Timespec { tv_sec: 0, tv_nsec: 1_500_000_000 };
        let r = portix_rt::syscall::sys_ppoll(core::ptr::null_mut(), 0, &ts as *const _, core::ptr::null());
        if r == -22 {
            println!("[TEST 1367] sys_ppoll invalid tv_nsec returns -EINVAL verified");
        } else {
            println!("[TEST 1367] sys_ppoll invalid tv_nsec failed: r={}", r);
        }
    }

    // 1368. sys_ppoll on pipe with ready data sets POLLIN
    {
        let mut p = [0i32; 2];
        let _ = portix_rt::syscall::sys_pipe(p.as_mut_ptr());
        let _ = portix_rt::syscall::sys_write(p[1], b"X".as_ptr(), 1);
        let mut pfd = portix_rt::PollFd { fd: p[0], events: portix_rt::POLLIN, revents: 0 };
        let ts = portix_rt::Timespec { tv_sec: 0, tv_nsec: 0 };
        let r = portix_rt::syscall::sys_ppoll(&mut pfd as *mut _, 1, &ts as *const _, core::ptr::null());
        let _ = portix_rt::syscall::sys_close(p[0]);
        let _ = portix_rt::syscall::sys_close(p[1]);
        if r == 1 && (pfd.revents & portix_rt::POLLIN) != 0 {
            println!("[TEST 1368] sys_ppoll ready pipe POLLIN verified");
        } else {
            println!("[TEST 1368] sys_ppoll ready pipe failed: r={} revents={}", r, pfd.revents);
        }
    }

    // 1369. sys_fstatfs on valid open RamFS file descriptor returns 0
    {
        let path = b"/tmp/statfs_1369.txt\0";
        let fd = portix_rt::syscall::sys_open(path.as_ptr(), 0x42);
        let mut ok = false;
        if fd >= 0 {
            let mut sv = portix_rt::Statvfs::default();
            let r = portix_rt::syscall::sys_fstatfs(fd as i32, &mut sv as *mut _);
            let _ = portix_rt::syscall::sys_close(fd as i32);
            let _ = portix_rt::syscall::sys_unlink(path.as_ptr());
            if r == 0 && sv.f_bsize > 0 { ok = true; }
        }
        if ok {
            println!("[TEST 1369] sys_fstatfs valid descriptor query verified");
        } else {
            println!("[TEST 1369] sys_fstatfs valid descriptor failed");
        }
    }

    // 1370. sys_fstatfs on bad file descriptor returns -EBADF (-9)
    {
        let mut sv = portix_rt::Statvfs::default();
        let r = portix_rt::syscall::sys_fstatfs(-1, &mut sv as *mut _);
        if r == -9 {
            println!("[TEST 1370] sys_fstatfs bad descriptor returns -EBADF verified");
        } else {
            println!("[TEST 1370] sys_fstatfs bad descriptor failed: r={}", r);
        }
    }

    // 1371. sys_readahead on valid open file returns 0
    {
        let path = b"/tmp/readahead_1371.txt\0";
        let fd = portix_rt::syscall::sys_open(path.as_ptr(), 0x42);
        let mut ok = false;
        if fd >= 0 {
            let _ = portix_rt::syscall::sys_write(fd as i32, b"ABCDEFGHIJKLMN".as_ptr(), 14);
            let r = portix_rt::syscall::sys_readahead(fd as i32, 0, 14);
            let _ = portix_rt::syscall::sys_close(fd as i32);
            let _ = portix_rt::syscall::sys_unlink(path.as_ptr());
            if r == 0 { ok = true; }
        }
        if ok {
            println!("[TEST 1371] sys_readahead valid descriptor returns 0 verified");
        } else {
            println!("[TEST 1371] sys_readahead valid descriptor failed");
        }
    }

    // 1372. sys_readahead with negative offset returns -EINVAL (-22)
    {
        let path = b"/tmp/readahead_1372.txt\0";
        let fd = portix_rt::syscall::sys_open(path.as_ptr(), 0x42);
        let mut ok = false;
        if fd >= 0 {
            let r = portix_rt::syscall::sys_readahead(fd as i32, -5, 10);
            let _ = portix_rt::syscall::sys_close(fd as i32);
            let _ = portix_rt::syscall::sys_unlink(path.as_ptr());
            if r == -22 { ok = true; }
        }
        if ok {
            println!("[TEST 1372] sys_readahead negative offset returns -EINVAL verified");
        } else {
            println!("[TEST 1372] sys_readahead negative offset failed");
        }
    }

    // 1373. sys_readahead on bad descriptor returns -EBADF (-9)
    {
        let r = portix_rt::syscall::sys_readahead(-1, 0, 10);
        if r == -9 {
            println!("[TEST 1373] sys_readahead bad descriptor returns -EBADF verified");
        } else {
            println!("[TEST 1373] sys_readahead bad descriptor failed: r={}", r);
        }
    }

    // 1374. sys_preadv reading into multiple IoVec buffers with file offset
    {
        let path = b"/tmp/preadv_1374.txt\0";
        let fd = portix_rt::syscall::sys_open(path.as_ptr(), 0x42);
        let mut ok = false;
        if fd >= 0 {
            let _ = portix_rt::syscall::sys_write(fd as i32, b"ABCDEFGHIJ".as_ptr(), 10);
            let mut b1 = [0u8; 5];
            let mut b2 = [0u8; 5];
            let iov = [
                portix_rt::IoVec { iov_base: b1.as_mut_ptr(), iov_len: 5 },
                portix_rt::IoVec { iov_base: b2.as_mut_ptr(), iov_len: 5 },
            ];
            let nr = portix_rt::syscall::sys_preadv(fd as i32, iov.as_ptr(), 2, 0);
            let _ = portix_rt::syscall::sys_close(fd as i32);
            let _ = portix_rt::syscall::sys_unlink(path.as_ptr());
            if nr == 10 && &b1 == b"ABCDE" && &b2 == b"FGHIJ" { ok = true; }
        }
        if ok {
            println!("[TEST 1374] sys_preadv multi-buffer vectored read verified");
        } else {
            println!("[TEST 1374] sys_preadv failed");
        }
    }

    // 1375. sys_preadv with negative offset returns -EINVAL (-22)
    {
        let path = b"/tmp/preadv_1375.txt\0";
        let fd = portix_rt::syscall::sys_open(path.as_ptr(), 0x42);
        let mut ok = false;
        if fd >= 0 {
            let mut b = [0u8; 4];
            let iov = [portix_rt::IoVec { iov_base: b.as_mut_ptr(), iov_len: 4 }];
            let nr = portix_rt::syscall::sys_preadv(fd as i32, iov.as_ptr(), 1, -1);
            let _ = portix_rt::syscall::sys_close(fd as i32);
            let _ = portix_rt::syscall::sys_unlink(path.as_ptr());
            if nr == -22 { ok = true; }
        }
        if ok {
            println!("[TEST 1375] sys_preadv negative offset returns -EINVAL verified");
        } else {
            println!("[TEST 1375] sys_preadv negative offset failed");
        }
    }

    // 1376. sys_preadv on bad file descriptor returns -EBADF (-9)
    {
        let mut b = [0u8; 4];
        let iov = [portix_rt::IoVec { iov_base: b.as_mut_ptr(), iov_len: 4 }];
        let nr = portix_rt::syscall::sys_preadv(-1, iov.as_ptr(), 1, 0);
        if nr == -9 {
            println!("[TEST 1376] sys_preadv bad descriptor returns -EBADF verified");
        } else {
            println!("[TEST 1376] sys_preadv bad descriptor failed: nr={}", nr);
        }
    }

    // 1377. sys_pwritev writing from multiple IoVec buffers with file offset
    {
        let path = b"/tmp/pwritev_1377.txt\0";
        let fd = portix_rt::syscall::sys_open(path.as_ptr(), 0x42);
        let mut ok = false;
        if fd >= 0 {
            let mut b1 = *b"HELLO";
            let mut b2 = *b"WORLD";
            let iov = [
                portix_rt::IoVec { iov_base: b1.as_mut_ptr(), iov_len: 5 },
                portix_rt::IoVec { iov_base: b2.as_mut_ptr(), iov_len: 5 },
            ];
            let nw = portix_rt::syscall::sys_pwritev(fd as i32, iov.as_ptr(), 2, 0);
            let _ = portix_rt::syscall::sys_close(fd as i32);
            let rfd = portix_rt::syscall::sys_open(path.as_ptr(), 0);
            let mut read_buf = [0u8; 10];
            let nr = if rfd >= 0 {
                let n = portix_rt::syscall::sys_read(rfd as i32, read_buf.as_mut_ptr(), 10);
                let _ = portix_rt::syscall::sys_close(rfd as i32);
                n
            } else { -1 };
            let _ = portix_rt::syscall::sys_unlink(path.as_ptr());
            if nw == 10 && nr == 10 && &read_buf == b"HELLOWORLD" { ok = true; }
        }
        if ok {
            println!("[TEST 1377] sys_pwritev multi-buffer vectored write verified");
        } else {
            println!("[TEST 1377] sys_pwritev failed");
        }
    }

    // 1378. sys_pwritev with negative offset returns -EINVAL (-22)
    {
        let path = b"/tmp/pwritev_1378.txt\0";
        let fd = portix_rt::syscall::sys_open(path.as_ptr(), 0x42);
        let mut ok = false;
        if fd >= 0 {
            let mut b = *b"TEST";
            let iov = [portix_rt::IoVec { iov_base: b.as_mut_ptr(), iov_len: 4 }];
            let nw = portix_rt::syscall::sys_pwritev(fd as i32, iov.as_ptr(), 1, -1);
            let _ = portix_rt::syscall::sys_close(fd as i32);
            let _ = portix_rt::syscall::sys_unlink(path.as_ptr());
            if nw == -22 { ok = true; }
        }
        if ok {
            println!("[TEST 1378] sys_pwritev negative offset returns -EINVAL verified");
        } else {
            println!("[TEST 1378] sys_pwritev negative offset failed");
        }
    }

    // 1379. sys_pwritev on bad file descriptor returns -EBADF (-9)
    {
        let mut b = *b"TEST";
        let iov = [portix_rt::IoVec { iov_base: b.as_mut_ptr(), iov_len: 4 }];
        let nw = portix_rt::syscall::sys_pwritev(-1, iov.as_ptr(), 1, 0);
        if nw == -9 {
            println!("[TEST 1379] sys_pwritev bad descriptor returns -EBADF verified");
        } else {
            println!("[TEST 1379] sys_pwritev bad descriptor failed: nw={}", nw);
        }
    }

    // 1380. sys_msync with page-aligned address and MS_SYNC returns 0
    {
        let addr = portix_rt::syscall::sys_mmap(0x4F00_0000, 4096, 3, 0x22);
        let mut ok = false;
        if addr == 0x4F00_0000 {
            let r = portix_rt::syscall::sys_msync(addr as usize, 4096, portix_rt::MS_SYNC);
            let u = portix_rt::syscall::sys_munmap(addr as usize, 4096);
            if r == 0 && u == 0 { ok = true; }
        }
        if ok {
            println!("[TEST 1380] sys_msync page-aligned MS_SYNC returns 0 verified");
        } else {
            println!("[TEST 1380] sys_msync failed: addr={}", addr);
        }
    }

    // 1381. sys_msync with unaligned address returns -EINVAL (-22)
    {
        let r = portix_rt::syscall::sys_msync(0x4F00_0001, 4096, portix_rt::MS_SYNC);
        if r == -22 {
            println!("[TEST 1381] sys_msync unaligned address returns -EINVAL verified");
        } else {
            println!("[TEST 1381] sys_msync unaligned failed: r={}", r);
        }
    }

    // 1382. sys_statx on existing RamFS file returns 0 and populates size and mode
    {
        let path = b"/tmp/statx_1382.txt\0";
        let fd = portix_rt::syscall::sys_open(path.as_ptr(), 0x42);
        let mut ok = false;
        if fd >= 0 {
            let _ = portix_rt::syscall::sys_write(fd as i32, b"STATX_DATA".as_ptr(), 10);
            let _ = portix_rt::syscall::sys_close(fd as i32);
            let mut sx = portix_rt::Statx::default();
            let r = portix_rt::syscall::sys_statx(-100, path.as_ptr(), 0, portix_rt::STATX_BASIC_STATS, &mut sx as *mut _);
            let _ = portix_rt::syscall::sys_unlink(path.as_ptr());
            if r == 0 && sx.stx_size == 10 { ok = true; }
        }
        if ok {
            println!("[TEST 1382] sys_statx query size and attributes verified");
        } else {
            println!("[TEST 1382] sys_statx query failed");
        }
    }

    // 1383. sys_statx with bad dirfd and relative path returns -EBADF (-9)
    {
        let mut sx = portix_rt::Statx::default();
        let r = portix_rt::syscall::sys_statx(-1, b"rel_path\0".as_ptr(), 0, portix_rt::STATX_BASIC_STATS, &mut sx as *mut _);
        if r == -9 {
            println!("[TEST 1383] sys_statx bad dirfd returns -EBADF verified");
        } else {
            println!("[TEST 1383] sys_statx bad dirfd failed: r={}", r);
        }
    }

    // 1384. sys_copy_file_range copies data between two RamFS files
    {
        let src = b"/tmp/cfr_src_1384.txt\0";
        let dst = b"/tmp/cfr_dst_1384.txt\0";
        let f_src = portix_rt::syscall::sys_open(src.as_ptr(), 0x42);
        let f_dst = portix_rt::syscall::sys_open(dst.as_ptr(), 0x42);
        let mut ok = false;
        if f_src >= 0 && f_dst >= 0 {
            let _ = portix_rt::syscall::sys_write(f_src as i32, b"COPY_RANGE_PAYLOAD".as_ptr(), 18);
            let _ = portix_rt::syscall::sys_lseek(f_src as i32, 0, 0);
            let nr = portix_rt::syscall::sys_copy_file_range(f_src as i32, core::ptr::null_mut(), f_dst as i32, core::ptr::null_mut(), 18);
            let _ = portix_rt::syscall::sys_close(f_src as i32);
            let _ = portix_rt::syscall::sys_close(f_dst as i32);

            let r_dst = portix_rt::syscall::sys_open(dst.as_ptr(), 0);
            let mut read_buf = [0u8; 18];
            let n_read = if r_dst >= 0 {
                let n = portix_rt::syscall::sys_read(r_dst as i32, read_buf.as_mut_ptr(), 18);
                let _ = portix_rt::syscall::sys_close(r_dst as i32);
                n
            } else { -1 };

            let _ = portix_rt::syscall::sys_unlink(src.as_ptr());
            let _ = portix_rt::syscall::sys_unlink(dst.as_ptr());
            if nr == 18 && n_read == 18 && &read_buf == b"COPY_RANGE_PAYLOAD" { ok = true; }
        }
        if ok {
            println!("[TEST 1384] sys_copy_file_range file data transfer verified");
        } else {
            println!("[TEST 1384] sys_copy_file_range failed");
        }
    }

    // 1385. sys_copy_file_range with length 0 returns 0
    {
        let src = b"/tmp/cfr_zero_1385.txt\0";
        let fd = portix_rt::syscall::sys_open(src.as_ptr(), 0x42);
        let mut ok = false;
        if fd >= 0 {
            let r = portix_rt::syscall::sys_copy_file_range(fd as i32, core::ptr::null_mut(), fd as i32, core::ptr::null_mut(), 0);
            let _ = portix_rt::syscall::sys_close(fd as i32);
            let _ = portix_rt::syscall::sys_unlink(src.as_ptr());
            if r == 0 { ok = true; }
        }
        if ok {
            println!("[TEST 1385] sys_copy_file_range zero length returns 0 verified");
        } else {
            println!("[TEST 1385] sys_copy_file_range zero length failed");
        }
    }

    // 1386. sys_copy_file_range on bad descriptor returns -EBADF (-9)
    {
        let r = portix_rt::syscall::sys_copy_file_range(-1, core::ptr::null_mut(), -2, core::ptr::null_mut(), 10);
        if r == -9 {
            println!("[TEST 1386] sys_copy_file_range bad descriptor returns -EBADF verified");
        } else {
            println!("[TEST 1386] sys_copy_file_range bad descriptor failed: r={}", r);
        }
    }

    // 1387. sys_splice zero-copy stream transfer from one pipe to another
    {
        let mut p1 = [0i32; 2];
        let mut p2 = [0i32; 2];
        let _ = portix_rt::syscall::sys_pipe(p1.as_mut_ptr());
        let _ = portix_rt::syscall::sys_pipe(p2.as_mut_ptr());
        let _ = portix_rt::syscall::sys_write(p1[1], b"SPLICE_DATA".as_ptr(), 11);
        let ns = portix_rt::syscall::sys_splice(p1[0], core::ptr::null_mut(), p2[1], core::ptr::null_mut(), 11);
        let mut buf = [0u8; 11];
        let nr = portix_rt::syscall::sys_read(p2[0], buf.as_mut_ptr(), 11);
        let _ = portix_rt::syscall::sys_close(p1[0]);
        let _ = portix_rt::syscall::sys_close(p1[1]);
        let _ = portix_rt::syscall::sys_close(p2[0]);
        let _ = portix_rt::syscall::sys_close(p2[1]);
        if ns == 11 && nr == 11 && &buf == b"SPLICE_DATA" {
            println!("[TEST 1387] sys_splice stream transfer between pipes verified");
        } else {
            println!("[TEST 1387] sys_splice failed: ns={} nr={}", ns, nr);
        }
    }

    // 1388. sys_splice where neither descriptor is a pipe returns -EINVAL (-22)
    {
        let p1 = b"/tmp/splice_f1_1388.txt\0";
        let p2 = b"/tmp/splice_f2_1388.txt\0";
        let fd1 = portix_rt::syscall::sys_open(p1.as_ptr(), 0x42);
        let fd2 = portix_rt::syscall::sys_open(p2.as_ptr(), 0x42);
        let mut ok = false;
        if fd1 >= 0 && fd2 >= 0 {
            let r = portix_rt::syscall::sys_splice(fd1 as i32, core::ptr::null_mut(), fd2 as i32, core::ptr::null_mut(), 5);
            let _ = portix_rt::syscall::sys_close(fd1 as i32);
            let _ = portix_rt::syscall::sys_close(fd2 as i32);
            let _ = portix_rt::syscall::sys_unlink(p1.as_ptr());
            let _ = portix_rt::syscall::sys_unlink(p2.as_ptr());
            if r == -22 { ok = true; }
        }
        if ok {
            println!("[TEST 1388] sys_splice non-pipe descriptors returns -EINVAL verified");
        } else {
            println!("[TEST 1388] sys_splice non-pipe descriptors failed");
        }
    }

    // 1389. sys_splice on bad descriptor returns -EBADF (-9)
    {
        let r = portix_rt::syscall::sys_splice(-1, core::ptr::null_mut(), -2, core::ptr::null_mut(), 10);
        if r == -9 {
            println!("[TEST 1389] sys_splice bad descriptor returns -EBADF verified");
        } else {
            println!("[TEST 1389] sys_splice bad descriptor failed: r={}", r);
        }
    }

    // 1390. sys_tee duplicates stream from one pipe to another without consuming
    {
        let mut p1 = [0i32; 2];
        let mut p2 = [0i32; 2];
        let _ = portix_rt::syscall::sys_pipe(p1.as_mut_ptr());
        let _ = portix_rt::syscall::sys_pipe(p2.as_mut_ptr());
        let _ = portix_rt::syscall::sys_write(p1[1], b"TEE_PAYLOAD".as_ptr(), 11);
        let nt = portix_rt::syscall::sys_tee(p1[0], p2[1], 11, 0);

        let mut b2 = [0u8; 11];
        let nr2 = portix_rt::syscall::sys_read(p2[0], b2.as_mut_ptr(), 11);

        let mut b1 = [0u8; 11];
        let nr1 = portix_rt::syscall::sys_read(p1[0], b1.as_mut_ptr(), 11);

        let _ = portix_rt::syscall::sys_close(p1[0]);
        let _ = portix_rt::syscall::sys_close(p1[1]);
        let _ = portix_rt::syscall::sys_close(p2[0]);
        let _ = portix_rt::syscall::sys_close(p2[1]);

        if nt == 11 && nr2 == 11 && nr1 == 11 && &b2 == b"TEE_PAYLOAD" && &b1 == b"TEE_PAYLOAD" {
            println!("[TEST 1390] sys_tee pipe stream duplication without consumption verified");
        } else {
            println!("[TEST 1390] sys_tee failed: nt={} nr2={} nr1={}", nt, nr2, nr1);
        }
    }

    // 1391. sys_tee with fd_in == fd_out returns -EINVAL (-22)
    {
        let mut p = [0i32; 2];
        let _ = portix_rt::syscall::sys_pipe(p.as_mut_ptr());
        let r = portix_rt::syscall::sys_tee(p[0], p[0], 5, 0);
        let _ = portix_rt::syscall::sys_close(p[0]);
        let _ = portix_rt::syscall::sys_close(p[1]);
        if r == -22 {
            println!("[TEST 1391] sys_tee fd_in == fd_out returns -EINVAL verified");
        } else {
            println!("[TEST 1391] sys_tee fd_in == fd_out failed: r={}", r);
        }
    }

    // 1392. sys_fallocate extends RamFS file size
    {
        let path = b"/tmp/falloc_1392.txt\0";
        let fd = portix_rt::syscall::sys_open(path.as_ptr(), 0x42);
        let mut ok = false;
        if fd >= 0 {
            let r = portix_rt::syscall::sys_fallocate(fd as i32, 0, 0, 512);
            let mut st = [0u8; 128];
            let sr = portix_rt::syscall::sys_stat(path.as_ptr(), st.as_mut_ptr());
            let size = i64::from_ne_bytes(st[48..56].try_into().unwrap_or([0; 8]));
            let _ = portix_rt::syscall::sys_close(fd as i32);
            let _ = portix_rt::syscall::sys_unlink(path.as_ptr());
            if r == 0 && sr == 0 && size == 512 { ok = true; }
        }
        if ok {
            println!("[TEST 1392] sys_fallocate file allocation size extension verified");
        } else {
            println!("[TEST 1392] sys_fallocate failed");
        }
    }

    // 1393. sys_fallocate with negative offset or len <= 0 returns -EINVAL (-22)
    {
        let path = b"/tmp/falloc_1393.txt\0";
        let fd = portix_rt::syscall::sys_open(path.as_ptr(), 0x42);
        let mut ok = false;
        if fd >= 0 {
            let r1 = portix_rt::syscall::sys_fallocate(fd as i32, 0, -1, 100);
            let r2 = portix_rt::syscall::sys_fallocate(fd as i32, 0, 0, 0);
            let _ = portix_rt::syscall::sys_close(fd as i32);
            let _ = portix_rt::syscall::sys_unlink(path.as_ptr());
            if r1 == -22 && r2 == -22 { ok = true; }
        }
        if ok {
            println!("[TEST 1393] sys_fallocate invalid offset or len returns -EINVAL verified");
        } else {
            println!("[TEST 1393] sys_fallocate invalid offset or len failed");
        }
    }

    // 1394. sys_fallocate on bad descriptor returns -EBADF (-9)
    {
        let r = portix_rt::syscall::sys_fallocate(-1, 0, 0, 100);
        if r == -9 {
            println!("[TEST 1394] sys_fallocate bad descriptor returns -EBADF verified");
        } else {
            println!("[TEST 1394] sys_fallocate bad descriptor failed: r={}", r);
        }
    }

    // 1395. sys_fadvise64 POSIX_FADV_NORMAL returns 0 on open file
    {
        let path = b"/tmp/fadv_1395.txt\0";
        let fd = portix_rt::syscall::sys_open(path.as_ptr(), 0x42);
        let mut ok = false;
        if fd >= 0 {
            let r = portix_rt::syscall::sys_fadvise64(fd as i32, 0, 100, portix_rt::POSIX_FADV_NORMAL);
            let _ = portix_rt::syscall::sys_close(fd as i32);
            let _ = portix_rt::syscall::sys_unlink(path.as_ptr());
            if r == 0 { ok = true; }
        }
        if ok {
            println!("[TEST 1395] sys_fadvise64 POSIX_FADV_NORMAL returns 0 verified");
        } else {
            println!("[TEST 1395] sys_fadvise64 failed");
        }
    }

    // 1396. sys_fadvise64 with invalid advice returns -EINVAL (-22)
    {
        let path = b"/tmp/fadv_1396.txt\0";
        let fd = portix_rt::syscall::sys_open(path.as_ptr(), 0x42);
        let mut ok = false;
        if fd >= 0 {
            let r = portix_rt::syscall::sys_fadvise64(fd as i32, 0, 100, 99);
            let _ = portix_rt::syscall::sys_close(fd as i32);
            let _ = portix_rt::syscall::sys_unlink(path.as_ptr());
            if r == -22 { ok = true; }
        }
        if ok {
            println!("[TEST 1396] sys_fadvise64 invalid advice returns -EINVAL verified");
        } else {
            println!("[TEST 1396] sys_fadvise64 invalid advice failed");
        }
    }

    // 1397. sys_ptsname_r on non-pty descriptor returns -ENOTTY (-25)
    {
        let path = b"/tmp/pts_1397.txt\0";
        let fd = portix_rt::syscall::sys_open(path.as_ptr(), 0x42);
        let mut ok = false;
        if fd >= 0 {
            let mut buf = [0u8; 32];
            let r = portix_rt::syscall::sys_ptsname_r(fd as i32, buf.as_mut_ptr(), 32);
            let _ = portix_rt::syscall::sys_close(fd as i32);
            let _ = portix_rt::syscall::sys_unlink(path.as_ptr());
            if r == -25 { ok = true; }
        }
        if ok {
            println!("[TEST 1397] sys_ptsname_r non-pty descriptor returns -ENOTTY verified");
        } else {
            println!("[TEST 1397] sys_ptsname_r non-pty failed");
        }
    }

    // 1398. sys_ptsname_r on bad descriptor returns -EBADF (-9)
    {
        let mut buf = [0u8; 32];
        let r = portix_rt::syscall::sys_ptsname_r(-1, buf.as_mut_ptr(), 32);
        if r == -9 {
            println!("[TEST 1398] sys_ptsname_r bad descriptor returns -EBADF verified");
        } else {
            println!("[TEST 1398] sys_ptsname_r bad descriptor failed: r={}", r);
        }
    }

    // 1399. sys_membarrier query command returns supported commands
    {
        let q = portix_rt::syscall::sys_membarrier(portix_rt::MEMBARRIER_CMD_QUERY, 0, 0);
        if q > 0 && (q & 1) != 0 {
            println!("[TEST 1399] sys_membarrier query returns supported commands verified");
        } else {
            println!("[TEST 1399] sys_membarrier query failed: q={}", q);
        }
    }

    // 1400. Epoch XXV Grand Master Invariance
    {
        let my_pid = portix_rt::syscall::sys_getpid();
        let pfd = portix_rt::syscall::sys_pidfd_open(my_pid as i32, 0);
        let pfd_ok = if pfd >= 0 { portix_rt::syscall::sys_close(pfd as i32) == 0 } else { false };

        let mut cpu: u32 = 99;
        let mut node: u32 = 99;
        let getcpu_ok = portix_rt::syscall::sys_getcpu(&mut cpu, &mut node, core::ptr::null_mut()) == 0 && cpu == 0 && node == 0;

        let mb_ok = portix_rt::syscall::sys_membarrier(portix_rt::MEMBARRIER_CMD_GLOBAL, 0, 0) == 0;

        let mut p = [0i32; 2];
        let _ = portix_rt::syscall::sys_pipe(p.as_mut_ptr());
        let _ = portix_rt::syscall::sys_write(p[1], b"M".as_ptr(), 1);
        let mut pfd_poll = portix_rt::PollFd { fd: p[0], events: portix_rt::POLLIN, revents: 0 };
        let ts = portix_rt::Timespec { tv_sec: 0, tv_nsec: 0 };
        let poll_ok = portix_rt::syscall::sys_ppoll(&mut pfd_poll as *mut _, 1, &ts as *const _, core::ptr::null()) == 1;
        let _ = portix_rt::syscall::sys_close(p[0]);
        let _ = portix_rt::syscall::sys_close(p[1]);

        let m_addr = portix_rt::syscall::sys_mmap(0x4A00_0000, 4096, 3, 0x22);
        let mmap_ok = if m_addr == 0x4A00_0000 {
            portix_rt::syscall::sys_msync(m_addr as usize, 4096, portix_rt::MS_SYNC) == 0 &&
            portix_rt::syscall::sys_munmap(m_addr as usize, 4096) == 0
        } else { false };

        let sync_ok = portix_rt::syscall::sys_sync() == 0;

        if pfd_ok && getcpu_ok && mb_ok && poll_ok && mmap_ok && sync_ok {
            println!("[TEST 1400] comprobado con llamadas reales: pidfd_open, getcpu, membarrier, pipe, write, ppoll, mmap, msync, munmap, sync");
        } else {
            println!("[TEST 1400] Grand Master XXV failed");
        }
    }


    // 1401. sys_timer_create with CLOCK_REALTIME (0) returns 0 and assigns valid timerid
    {
        let mut tid: i32 = -1;
        let r = portix_rt::syscall::sys_timer_create(0, core::ptr::null(), &mut tid as *mut i32);
        let mut ok = false;
        if r == 0 && tid >= 0 {
            ok = true;
            let _ = portix_rt::syscall::sys_timer_delete(tid);
        }
        if ok {
            println!("[TEST 1401] sys_timer_create CLOCK_REALTIME verified");
        } else {
            println!("[TEST 1401] sys_timer_create REALTIME failed: r={} tid={}", r, tid);
        }
    }

    // 1402. sys_timer_create with CLOCK_MONOTONIC (1) returns 0
    {
        let mut tid: i32 = -1;
        let r = portix_rt::syscall::sys_timer_create(1, core::ptr::null(), &mut tid as *mut i32);
        let mut ok = false;
        if r == 0 && tid >= 0 {
            ok = true;
            let _ = portix_rt::syscall::sys_timer_delete(tid);
        }
        if ok {
            println!("[TEST 1402] sys_timer_create CLOCK_MONOTONIC verified");
        } else {
            println!("[TEST 1402] sys_timer_create MONOTONIC failed: r={} tid={}", r, tid);
        }
    }

    // 1403. sys_timer_create with invalid clockid returns -EINVAL (-22)
    {
        let mut tid: i32 = -1;
        let r = portix_rt::syscall::sys_timer_create(99, core::ptr::null(), &mut tid as *mut i32);
        if r == -22 {
            println!("[TEST 1403] sys_timer_create invalid clock returns -EINVAL verified");
        } else {
            println!("[TEST 1403] sys_timer_create invalid clock failed: r={}", r);
        }
    }
}
