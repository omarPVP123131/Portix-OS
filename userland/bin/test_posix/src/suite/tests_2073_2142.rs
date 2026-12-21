//! TEST 2073 a 2142, en el orden de la suite.
//!
//! Separado de `main.rs` sin cambios en el código (T-270).

use crate::*;

pub(crate) fn run() {

    // 2073. sys_socket AF_INET allocation verified
    let mut sock_fd: i32 = -1;
    {
        let res = portix_rt::syscall::sys_socket(2, 1, 0);
        if res >= 0 {
            sock_fd = res as i32;
            println!("[TEST 2073] sys_socket AF_INET allocation verified: fd={}", sock_fd);
        } else {
            println!("[TEST 2073] sys_socket failed: {}", res);
        }
    }

    // 2074. sys_getsockopt SO_TYPE query verified
    {
        let mut val = 0i32;
        let mut len = 4u32;
        let res = portix_rt::syscall::sys_getsockopt(sock_fd, 1, 3, &mut val as *mut i32 as *mut u8, &mut len);
        if res == 0 && val == 1 && len == 4 {
            println!("[TEST 2074] sys_getsockopt SO_TYPE query verified: type={}", val);
        } else {
            println!("[TEST 2074] sys_getsockopt SO_TYPE failed: res={}, val={}", res, val);
        }
    }

    // 2075. sys_getsockopt SO_ERROR query verified
    {
        let mut val = 0i32;
        let mut len = 4u32;
        let res = portix_rt::syscall::sys_getsockopt(sock_fd, 1, 4, &mut val as *mut i32 as *mut u8, &mut len);
        if res == 0 && val == 0 {
            println!("[TEST 2075] sys_getsockopt SO_ERROR query verified: err={}", val);
        } else {
            println!("[TEST 2075] sys_getsockopt SO_ERROR failed: res={}, val={}", res, val);
        }
    }

    // 2076. sys_getsockopt SO_REUSEADDR tras setsockopt 1 da 1. [T-188] Antes
    // lo leía sin ponerlo, porque Portix daba 1 siempre (Linux da 0).
    {
        let mut val = 0i32;
        let mut len = 4u32;
        let one = 1i32.to_ne_bytes();
        let w = portix_rt::syscall::sys_setsockopt(sock_fd, 1, 2, one.as_ptr(), 4);
        let res = portix_rt::syscall::sys_getsockopt(sock_fd, 1, 2, &mut val as *mut i32 as *mut u8, &mut len);
        if w == 0 && res == 0 && val == 1 {
            println!("[TEST 2076] sys_getsockopt SO_REUSEADDR query verified: val={}", val);
        } else {
            println!("[TEST 2076] sys_getsockopt SO_REUSEADDR failed: res={}, val={}", res, val);
        }
    }

    // 2077. sys_getsockopt SO_SNDBUF query verified
    {
        let mut val = 0i32;
        let mut len = 4u32;
        let res = portix_rt::syscall::sys_getsockopt(sock_fd, 1, 7, &mut val as *mut i32 as *mut u8, &mut len);
        if res == 0 && val == 65536 {
            println!("[TEST 2077] sys_getsockopt SO_SNDBUF query verified: sndbuf={}", val);
        } else {
            println!("[TEST 2077] sys_getsockopt SO_SNDBUF failed: res={}, val={}", res, val);
        }
    }

    // 2078. sys_getsockopt SO_RCVBUF query verified
    {
        let mut val = 0i32;
        let mut len = 4u32;
        let res = portix_rt::syscall::sys_getsockopt(sock_fd, 1, 8, &mut val as *mut i32 as *mut u8, &mut len);
        if res == 0 && val == 65536 {
            println!("[TEST 2078] sys_getsockopt SO_RCVBUF query verified: rcvbuf={}", val);
        } else {
            println!("[TEST 2078] sys_getsockopt SO_RCVBUF failed: res={}, val={}", res, val);
        }
    }

    // 2079. sys_setsockopt SO_REUSEADDR verified
    {
        let val = 1i32;
        let res = portix_rt::syscall::sys_setsockopt(sock_fd, 1, 2, &val as *const i32 as *const u8, 4);
        if res == 0 {
            println!("[TEST 2079] sys_setsockopt SO_REUSEADDR verified");
        } else {
            println!("[TEST 2079] sys_setsockopt SO_REUSEADDR failed: {}", res);
        }
    }

    // 2080. sys_setsockopt SO_KEEPALIVE verified
    {
        let val = 1i32;
        let res = portix_rt::syscall::sys_setsockopt(sock_fd, 1, 9, &val as *const i32 as *const u8, 4);
        if res == 0 {
            println!("[TEST 2080] sys_setsockopt SO_KEEPALIVE verified");
        } else {
            println!("[TEST 2080] sys_setsockopt SO_KEEPALIVE failed: {}", res);
        }
    }

    // 2081. sys_setsockopt SO_BROADCAST verified
    {
        let val = 1i32;
        let res = portix_rt::syscall::sys_setsockopt(sock_fd, 1, 6, &val as *const i32 as *const u8, 4);
        if res == 0 {
            println!("[TEST 2081] sys_setsockopt SO_BROADCAST verified");
        } else {
            println!("[TEST 2081] sys_setsockopt SO_BROADCAST failed: {}", res);
        }
    }

    // 2082. sys_setsockopt invalid optname returns -EINVAL
    {
        let val = 1i32;
        let res = portix_rt::syscall::sys_setsockopt(sock_fd, 1, 999, &val as *const i32 as *const u8, 4);
        if res == -22 {
            println!("[TEST 2082] sys_setsockopt invalid optname returns -EINVAL verified");
        } else {
            println!("[TEST 2082] sys_setsockopt invalid optname unexpected: {}", res);
        }
    }

    // 2083. sys_getsockopt non-socket fd returns -ENOTSOCK
    {
        let mut val = 0i32;
        let mut len = 4u32;
        let res = portix_rt::syscall::sys_getsockopt(1, 1, 3, &mut val as *mut i32 as *mut u8, &mut len);
        if res == -88 {
            println!("[TEST 2083] sys_getsockopt non-socket fd returns -ENOTSOCK verified");
        } else {
            println!("[TEST 2083] sys_getsockopt non-socket unexpected: {}", res);
        }
    }

    // 2084. sys_close socket cleanup verified
    {
        let res = portix_rt::syscall::sys_close(sock_fd);
        if res == 0 {
            println!("[TEST 2084] sys_close socket cleanup verified");
        } else {
            println!("[TEST 2084] sys_close socket failed: {}", res);
        }
    }

    // 2085. sys_membarrier query command verified
    {
        let res = portix_rt::syscall::sys_membarrier(0, 0, 0);
        if res > 0 {
            println!("[TEST 2085] sys_membarrier query command verified: mask={}", res);
        } else {
            println!("[TEST 2085] sys_membarrier query failed: {}", res);
        }
    }

    // 2086. sys_membarrier global fence verified
    {
        let res = portix_rt::syscall::sys_membarrier(1, 0, 0);
        if res == 0 {
            println!("[TEST 2086] sys_membarrier global fence verified");
        } else {
            println!("[TEST 2086] sys_membarrier fence failed: {}", res);
        }
    }

    // 2087. sys_membarrier bad command returns -EINVAL
    {
        let res = portix_rt::syscall::sys_membarrier(999, 0, 0);
        if res == -22 {
            println!("[TEST 2087] sys_membarrier bad command returns -EINVAL verified");
        } else {
            println!("[TEST 2087] sys_membarrier bad cmd unexpected: {}", res);
        }
    }

    // 2088. sys_mincore page resident verified
    {
        let mut vec = [0u8; 1];
        let res = portix_rt::syscall::sys_mincore(0x2000_0000, 4096, vec.as_mut_ptr());
        if res == 0 && vec[0] == 1 {
            println!("[TEST 2088] sys_mincore page resident verified: vec[0]={}", vec[0]);
        } else {
            println!("[TEST 2088] sys_mincore failed: res={}, vec[0]={}", res, vec[0]);
        }
    }

    // 2089. sys_mincore unaligned addr returns -EINVAL
    {
        let mut vec = [0u8; 1];
        let res = portix_rt::syscall::sys_mincore(0x2000_0001, 4096, vec.as_mut_ptr());
        if res == -22 {
            println!("[TEST 2089] sys_mincore unaligned addr returns -EINVAL verified");
        } else {
            println!("[TEST 2089] sys_mincore unaligned unexpected: {}", res);
        }
    }

    // 2090. sys_mincore zero length returns 0
    {
        let mut vec = [0u8; 1];
        let res = portix_rt::syscall::sys_mincore(0x2000_0000, 0, vec.as_mut_ptr());
        if res == 0 {
            println!("[TEST 2090] sys_mincore zero length returns 0 verified");
        } else {
            println!("[TEST 2090] sys_mincore zero len failed: {}", res);
        }
    }

    // 2091. sys_madvise MADV_NORMAL verified
    {
        let res = portix_rt::syscall::sys_madvise(0x2000_0000, 4096, 0);
        if res == 0 {
            println!("[TEST 2091] sys_madvise MADV_NORMAL verified");
        } else {
            println!("[TEST 2091] sys_madvise MADV_NORMAL failed: {}", res);
        }
    }

    // 2092. sys_madvise MADV_RANDOM verified
    {
        let res = portix_rt::syscall::sys_madvise(0x2000_0000, 4096, 1);
        if res == 0 {
            println!("[TEST 2092] sys_madvise MADV_RANDOM verified");
        } else {
            println!("[TEST 2092] sys_madvise MADV_RANDOM failed: {}", res);
        }
    }

    // 2093. sys_madvise MADV_SEQUENTIAL verified
    {
        let res = portix_rt::syscall::sys_madvise(0x2000_0000, 4096, 2);
        if res == 0 {
            println!("[TEST 2093] sys_madvise MADV_SEQUENTIAL verified");
        } else {
            println!("[TEST 2093] sys_madvise MADV_SEQUENTIAL failed: {}", res);
        }
    }

    // 2094. sys_madvise MADV_WILLNEED verified
    {
        let res = portix_rt::syscall::sys_madvise(0x2000_0000, 4096, 3);
        if res == 0 {
            println!("[TEST 2094] sys_madvise MADV_WILLNEED verified");
        } else {
            println!("[TEST 2094] sys_madvise MADV_WILLNEED failed: {}", res);
        }
    }

    // 2095. sys_madvise unaligned address returns -EINVAL
    {
        let res = portix_rt::syscall::sys_madvise(0x2000_0001, 4096, 0);
        if res == -22 {
            println!("[TEST 2095] sys_madvise unaligned address returns -EINVAL verified");
        } else {
            println!("[TEST 2095] sys_madvise unaligned unexpected: {}", res);
        }
    }

    // 2096. sys_madvise bad advice returns -EINVAL
    {
        let res = portix_rt::syscall::sys_madvise(0x2000_0000, 4096, 99);
        if res == -22 {
            println!("[TEST 2096] sys_madvise bad advice returns -EINVAL verified");
        } else {
            println!("[TEST 2096] sys_madvise bad advice unexpected: {}", res);
        }
    }

    // 2097. sys_mprotect PROT_READ|PROT_WRITE verified
    {
        let pag = portix_rt::syscall::sys_mmap(0, 4096, 1, 0x22); // [T1b.2] RO -> RW sobre pagina propia
        let res = if pag > 0 { portix_rt::syscall::sys_mprotect(pag as *mut u8, 4096, 3) } else { -1 };
        if pag > 0 { let _ = portix_rt::syscall::sys_munmap(pag as usize, 4096); }
        if res == 0 {
            println!("[TEST 2097] sys_mprotect PROT_READ|PROT_WRITE verified");
        } else {
            println!("[TEST 2097] sys_mprotect failed: {}", res);
        }
    }

    // 2098. sys_mprotect unaligned address returns -EINVAL
    {
        let res = portix_rt::syscall::sys_mprotect(0x2000_0001 as *mut u8, 4096, 3);
        if res == -22 {
            println!("[TEST 2098] sys_mprotect unaligned address returns -EINVAL verified");
        } else {
            println!("[TEST 2098] sys_mprotect unaligned unexpected: {}", res);
        }
    }

    // 2099. sys_mprotect bad protection returns -EINVAL
    {
        let res = portix_rt::syscall::sys_mprotect(0x2000_0000 as *mut u8, 4096, 99);
        if res == -22 {
            println!("[TEST 2099] sys_mprotect bad protection returns -EINVAL verified");
        } else {
            println!("[TEST 2099] sys_mprotect bad prot unexpected: {}", res);
        }
    }

    // ══════════════════════════════════════════════════════════════════════
    // EPOCH XL: VFS Extensions, Extended Stats, Links, Scheduler & Process Controls (2101-2150)
    // ══════════════════════════════════════════════════════════════════════

    // 2101. sys_copy_file_range zero length verified
    {
        let res = portix_rt::syscall::sys_copy_file_range(1, core::ptr::null_mut(), 1, core::ptr::null_mut(), 0);
        if res == 0 {
            println!("[TEST 2101] sys_copy_file_range zero length verified");
        } else {
            println!("[TEST 2101] sys_copy_file_range zero len failed: {}", res);
        }
    }

    // 2102. sys_copy_file_range bad fd returns -EBADF
    {
        let res = portix_rt::syscall::sys_copy_file_range(-1, core::ptr::null_mut(), 1, core::ptr::null_mut(), 0);
        if res == -9 {
            println!("[TEST 2102] sys_copy_file_range bad fd returns -EBADF verified");
        } else {
            println!("[TEST 2102] sys_copy_file_range bad fd unexpected: {}", res);
        }
    }

    // 2103. sys_readahead stdout verified
    {
        // [2.2.0] Como Linux: sin modo de lectura -EBADF; con el, -EINVAL (no es regular).
        let mode = portix_rt::syscall::sys_fcntl(1, 3, 0);
        let expected = if mode >= 0 && mode & 3 == 1 { -9 } else { -22 };
        let res = portix_rt::syscall::sys_readahead(1, 0, 4096);
        if mode >= 0 && res == expected {
            println!("[TEST 2103] sys_readahead sobre stdout devuelve -EBADF o -EINVAL segun su modo");
        } else {
            println!("[TEST 2103] sys_readahead failed: {}", res);
        }
    }

    // 2104. sys_readahead bad fd returns -EBADF
    {
        let res = portix_rt::syscall::sys_readahead(-1, 0, 4096);
        if res == -9 {
            println!("[TEST 2104] sys_readahead bad fd returns -EBADF verified");
        } else {
            println!("[TEST 2104] sys_readahead bad fd unexpected: {}", res);
        }
    }

    // 2105. sys_fadvise64 stdout verified
    {
        let res = portix_rt::syscall::sys_fadvise64(1, 0, 4096, 0);
        if res == 0 {
            println!("[TEST 2105] sys_fadvise64 stdout verified");
        } else {
            println!("[TEST 2105] sys_fadvise64 failed: {}", res);
        }
    }

    // 2106. sys_fadvise64 bad fd returns -EBADF
    {
        let res = portix_rt::syscall::sys_fadvise64(-1, 0, 4096, 0);
        if res == -9 {
            println!("[TEST 2106] sys_fadvise64 bad fd returns -EBADF verified");
        } else {
            println!("[TEST 2106] sys_fadvise64 bad fd unexpected: {}", res);
        }
    }

    // 2107. sys_syncfs stdout verified
    {
        let res = portix_rt::syscall::sys_syncfs(1);
        if res == 0 {
            println!("[TEST 2107] sys_syncfs stdout verified");
        } else {
            println!("[TEST 2107] sys_syncfs failed: {}", res);
        }
    }

    // 2108. sys_syncfs bad fd returns -EBADF
    {
        let res = portix_rt::syscall::sys_syncfs(-1);
        if res == -9 {
            println!("[TEST 2108] sys_syncfs bad fd returns -EBADF verified");
        } else {
            println!("[TEST 2108] sys_syncfs bad fd unexpected: {}", res);
        }
    }

    // 2109. sys_fstatfs stdout verified
    {
        let mut stfs = portix_rt::syscall::Statvfs::default();
        let res = portix_rt::syscall::sys_fstatfs(1, &mut stfs);
        if res == 0 && stfs.f_bsize == 4096 {
            println!("[TEST 2109] sys_fstatfs stdout verified");
        } else {
            println!("[TEST 2109] sys_fstatfs failed: res={}, bsize={}", res, stfs.f_bsize);
        }
    }

    // 2110. sys_fstatfs bad fd returns -EBADF
    {
        let mut stfs = portix_rt::syscall::Statvfs::default();
        let res = portix_rt::syscall::sys_fstatfs(-1, &mut stfs);
        if res == -9 {
            println!("[TEST 2110] sys_fstatfs bad fd returns -EBADF verified");
        } else {
            println!("[TEST 2110] sys_fstatfs bad fd unexpected: {}", res);
        }
    }

    // 2111. sys_statvfs /etc verified
    {
        let mut stfs = portix_rt::syscall::Statvfs::default();
        let res = portix_rt::syscall::sys_statvfs(b"/etc\0".as_ptr(), &mut stfs);
        if res == 0 && stfs.f_namemax == 255 {
            println!("[TEST 2111] sys_statvfs /etc verified: namemax={}", stfs.f_namemax);
        } else {
            println!("[TEST 2111] sys_statvfs /etc failed: res={}, namemax={}", res, stfs.f_namemax);
        }
    }

    // 2112. sys_statvfs nonexistent path returns -ENOENT
    {
        let mut stfs = portix_rt::syscall::Statvfs::default();
        let res = portix_rt::syscall::sys_statvfs(b"/nonexistent\0".as_ptr(), &mut stfs);
        if res == -2 {
            println!("[TEST 2112] sys_statvfs nonexistent path returns -ENOENT verified");
        } else {
            println!("[TEST 2112] sys_statvfs nonexistent unexpected: {}", res);
        }
    }

    // 2113. sys_fstatvfs stdout verified
    {
        let mut stfs = portix_rt::syscall::Statvfs::default();
        let res = portix_rt::syscall::sys_fstatvfs(1, &mut stfs);
        if res == 0 && stfs.f_bsize == 4096 {
            println!("[TEST 2113] sys_fstatvfs stdout verified");
        } else {
            println!("[TEST 2113] sys_fstatvfs failed: {}", res);
        }
    }

    // 2114. sys_fstatvfs bad fd returns -EBADF
    {
        let mut stfs = portix_rt::syscall::Statvfs::default();
        let res = portix_rt::syscall::sys_fstatvfs(-1, &mut stfs);
        if res == -9 {
            println!("[TEST 2114] sys_fstatvfs bad fd returns -EBADF verified");
        } else {
            println!("[TEST 2114] sys_fstatvfs bad fd unexpected: {}", res);
        }
    }

    // 2115. sys_rename nonexistent path returns -ENOENT
    {
        let res = portix_rt::syscall::sys_rename(b"/tmp/nonexistent_src\0".as_ptr(), b"/tmp/nonexistent_dst\0".as_ptr());
        if res == -2 {
            println!("[TEST 2115] sys_rename nonexistent path returns -ENOENT verified");
        } else {
            println!("[TEST 2115] sys_rename nonexistent unexpected: {}", res);
        }
    }

    // 2116. sys_renameat nonexistent path returns -ENOENT
    {
        let res = portix_rt::syscall::sys_renameat(-100, b"/tmp/nonexistent_src\0".as_ptr(), -100, b"/tmp/nonexistent_dst\0".as_ptr());
        if res == -2 {
            println!("[TEST 2116] sys_renameat nonexistent path returns -ENOENT verified");
        } else {
            println!("[TEST 2116] sys_renameat nonexistent unexpected: {}", res);
        }
    }

    // 2117. sys_renameat2 flags 0 nonexistent returns -ENOENT
    {
        let res = portix_rt::syscall::sys_renameat2(-100, b"/tmp/nonexistent_src\0".as_ptr(), -100, b"/tmp/nonexistent_dst\0".as_ptr(), 0);
        if res == -2 {
            println!("[TEST 2117] sys_renameat2 flags 0 nonexistent returns -ENOENT verified");
        } else {
            println!("[TEST 2117] sys_renameat2 nonexistent unexpected: {}", res);
        }
    }

    // 2118. sys_renameat2 invalid flags returns -EINVAL
    {
        let res = portix_rt::syscall::sys_renameat2(-100, b"/tmp/src\0".as_ptr(), -100, b"/tmp/dst\0".as_ptr(), 999);
        if res == -22 {
            println!("[TEST 2118] sys_renameat2 invalid flags returns -EINVAL verified");
        } else {
            println!("[TEST 2118] sys_renameat2 invalid flags unexpected: {}", res);
        }
    }

    // 2119. sys_link nonexistent path returns -ENOENT
    {
        let res = portix_rt::syscall::sys_link(b"/tmp/nonexistent_orig\0".as_ptr(), b"/tmp/nonexistent_link\0".as_ptr());
        if res == -2 {
            println!("[TEST 2119] sys_link nonexistent path returns -ENOENT verified");
        } else {
            println!("[TEST 2119] sys_link nonexistent unexpected: {}", res);
        }
    }

    // 2120. sys_symlink and sys_readlink in RamFS lifecycle verified
    {
        let target = b"/etc/passwd\0";
        let linkpath = b"/tmp/test_pw_sym\0";
        let sres = portix_rt::syscall::sys_symlink(target.as_ptr(), linkpath.as_ptr());
        let mut rdbuf = [0u8; 32];
        let rres = portix_rt::syscall::sys_readlink(linkpath.as_ptr(), rdbuf.as_mut_ptr(), rdbuf.len());
        let unlink_res = portix_rt::syscall::sys_unlink(linkpath.as_ptr());

        if sres == 0 && rres == 11 && &rdbuf[..11] == b"/etc/passwd" && unlink_res == 0 {
            println!("[TEST 2120] sys_symlink and sys_readlink in RamFS lifecycle verified");
        } else {
            println!("[TEST 2120] sys_symlink lifecycle failed: sres={}, rres={}, ures={}", sres, rres, unlink_res);
        }
    }

    // 2121. sys_readlink nonexistent path returns -ENOENT
    {
        let mut rdbuf = [0u8; 32];
        let res = portix_rt::syscall::sys_readlink(b"/tmp/nonexistent_sym\0".as_ptr(), rdbuf.as_mut_ptr(), rdbuf.len());
        if res == -2 {
            println!("[TEST 2121] sys_readlink nonexistent path returns -ENOENT verified");
        } else {
            println!("[TEST 2121] sys_readlink nonexistent unexpected: {}", res);
        }
    }

    // 2122. sys_readlink zero bufsiz returns -EINVAL
    {
        let mut rdbuf = [0u8; 32];
        let res = portix_rt::syscall::sys_readlink(b"/tmp/test\0".as_ptr(), rdbuf.as_mut_ptr(), 0);
        if res == -22 {
            println!("[TEST 2122] sys_readlink zero bufsiz returns -EINVAL verified");
        } else {
            println!("[TEST 2122] sys_readlink zero bufsiz unexpected: {}", res);
        }
    }

    // 2123. sys_link empty paths return -ENOENT
    {
        let res = portix_rt::syscall::sys_link(b"\0".as_ptr(), b"\0".as_ptr());
        if res == -2 {
            println!("[TEST 2123] sys_link empty paths return -ENOENT verified");
        } else {
            println!("[TEST 2123] sys_link empty paths unexpected: {}", res);
        }
    }

    // 2124. sys_statx /etc/passwd verified
    {
        let mut stx = portix_rt::syscall::Statx::default();
        let res = portix_rt::syscall::sys_statx(-100, b"/etc/passwd\0".as_ptr(), 0, 0x07ff, &mut stx);
        if res == 0 && stx.stx_size > 0 && stx.stx_nlink >= 1 {
            println!("[TEST 2124] sys_statx /etc/passwd verified: size={}, nlink={}", stx.stx_size, stx.stx_nlink);
        } else {
            println!("[TEST 2124] sys_statx /etc/passwd failed: res={}, size={}", res, stx.stx_size);
        }
    }

    // 2125. sys_statx nonexistent path returns -ENOENT
    {
        let mut stx = portix_rt::syscall::Statx::default();
        let res = portix_rt::syscall::sys_statx(-100, b"/nonexistent\0".as_ptr(), 0, 0x07ff, &mut stx);
        if res == -2 {
            println!("[TEST 2125] sys_statx nonexistent path returns -ENOENT verified");
        } else {
            println!("[TEST 2125] sys_statx nonexistent unexpected: {}", res);
        }
    }

    // 2126. sys_statx bad dirfd returns -EBADF
    {
        let mut stx = portix_rt::syscall::Statx::default();
        let res = portix_rt::syscall::sys_statx(-1, b"/etc/passwd\0".as_ptr(), 0, 0x07ff, &mut stx);
        if res == -9 {
            println!("[TEST 2126] sys_statx bad dirfd returns -EBADF verified");
        } else {
            println!("[TEST 2126] sys_statx bad dirfd unexpected: {}", res);
        }
    }

    // 2127. sys_getcpu current CPU 0 verified
    {
        let mut cpu = 99u32;
        let mut node = 99u32;
        let res = portix_rt::syscall::sys_getcpu(&mut cpu, &mut node, core::ptr::null_mut());
        if res == 0 && cpu == 0 && node == 0 {
            println!("[TEST 2127] sys_getcpu current CPU 0 verified: cpu={}, node={}", cpu, node);
        } else {
            println!("[TEST 2127] sys_getcpu failed: res={}, cpu={}", res, cpu);
        }
    }

    // 2128. sys_sched_getaffinity self CPU 0 mask verified
    {
        let mut mask = 0u64;
        let res = portix_rt::syscall::sys_sched_getaffinity(0, 8, &mut mask);
        if res == 8 && mask == 1 {
            println!("[TEST 2128] sys_sched_getaffinity self CPU 0 mask verified: mask={}", mask);
        } else {
            println!("[TEST 2128] sys_sched_getaffinity failed: res={}, mask={}", res, mask);
        }
    }

    // 2129. sys_sched_setaffinity self valid mask verified
    {
        let mask = 1u64;
        let res = portix_rt::syscall::sys_sched_setaffinity(0, 8, &mask);
        if res == 0 {
            println!("[TEST 2129] sys_sched_setaffinity self valid mask verified");
        } else {
            println!("[TEST 2129] sys_sched_setaffinity failed: {}", res);
        }
    }

    // 2130. sys_sched_setaffinity short size returns -EINVAL
    {
        let mask = 1u64;
        let res = portix_rt::syscall::sys_sched_setaffinity(0, 4, &mask);
        if res == -22 {
            println!("[TEST 2130] sys_sched_setaffinity short size returns -EINVAL verified");
        } else {
            println!("[TEST 2130] sys_sched_setaffinity short size unexpected: {}", res);
        }
    }

    // 2131. sys_sched_getscheduler SCHED_OTHER verified
    {
        let res = portix_rt::syscall::sys_sched_getscheduler(0);
        if res == 0 {
            println!("[TEST 2131] sys_sched_getscheduler SCHED_OTHER verified: policy={}", res);
        } else {
            println!("[TEST 2131] sys_sched_getscheduler failed: {}", res);
        }
    }

    // 2132. sys_sched_setscheduler SCHED_OTHER verified
    {
        let param = portix_rt::syscall::SchedParam { sched_priority: 0 };
        let res = portix_rt::syscall::sys_sched_setscheduler(0, 0, &param);
        if res == 0 {
            println!("[TEST 2132] sys_sched_setscheduler SCHED_OTHER verified");
        } else {
            println!("[TEST 2132] sys_sched_setscheduler failed: {}", res);
        }
    }

    // 2133. sys_sched_setscheduler invalid policy returns -EINVAL
    {
        let param = portix_rt::syscall::SchedParam { sched_priority: 0 };
        let res = portix_rt::syscall::sys_sched_setscheduler(0, 99, &param);
        if res == -22 {
            println!("[TEST 2133] sys_sched_setscheduler invalid policy returns -EINVAL verified");
        } else {
            println!("[TEST 2133] sys_sched_setscheduler invalid policy unexpected: {}", res);
        }
    }

    // 2134. sys_sched_getparam priority 0 verified
    {
        let mut param = portix_rt::syscall::SchedParam { sched_priority: 99 };
        let res = portix_rt::syscall::sys_sched_getparam(0, &mut param);
        if res == 0 && param.sched_priority == 0 {
            println!("[TEST 2134] sys_sched_getparam priority 0 verified");
        } else {
            println!("[TEST 2134] sys_sched_getparam failed: res={}, prio={}", res, param.sched_priority);
        }
    }

    // 2135. sys_sched_setparam priority 0 verified
    {
        let param = portix_rt::syscall::SchedParam { sched_priority: 0 };
        let res = portix_rt::syscall::sys_sched_setparam(0, &param);
        if res == 0 {
            println!("[TEST 2135] sys_sched_setparam priority 0 verified");
        } else {
            println!("[TEST 2135] sys_sched_setparam failed: {}", res);
        }
    }

    // 2136. sys_sched_get_priority_max SCHED_OTHER verified
    {
        let res = portix_rt::syscall::sys_sched_get_priority_max(0);
        if res == 0 {
            println!("[TEST 2136] sys_sched_get_priority_max SCHED_OTHER verified");
        } else {
            println!("[TEST 2136] sys_sched_get_priority_max failed: {}", res);
        }
    }

    // 2137. sys_sched_get_priority_min SCHED_OTHER verified
    {
        let res = portix_rt::syscall::sys_sched_get_priority_min(0);
        if res == 0 {
            println!("[TEST 2137] sys_sched_get_priority_min SCHED_OTHER verified");
        } else {
            println!("[TEST 2137] sys_sched_get_priority_min failed: {}", res);
        }
    }

    // 2138. sys_sched_yield_posix execution verified
    {
        let res = portix_rt::syscall::sys_sched_yield_posix();
        if res == 0 {
            println!("[TEST 2138] sys_sched_yield_posix execution verified");
        } else {
            println!("[TEST 2138] sys_sched_yield_posix failed: {}", res);
        }
    }

    // 2139. sys_prctl PR_SET_NAME and PR_GET_NAME round-trip verified
    {
        let new_name = b"portix_tst\0";
        let sres = portix_rt::syscall::sys_prctl(15, new_name.as_ptr() as u64, 0, 0, 0);
        let mut get_name = [0u8; 16];
        let gres = portix_rt::syscall::sys_prctl(16, get_name.as_mut_ptr() as u64, 0, 0, 0);
        if sres == 0 && gres == 0 && &get_name[..10] == b"portix_tst" {
            println!("[TEST 2139] sys_prctl PR_SET_NAME and PR_GET_NAME round-trip verified");
        } else {
            println!("[TEST 2139] sys_prctl name failed: sres={}, gres={}", sres, gres);
        }
    }

    // 2140. sys_prctl PR_GET_DUMPABLE default 1 verified
    {
        let res = portix_rt::syscall::sys_prctl(3, 0, 0, 0, 0);
        if res == 1 {
            println!("[TEST 2140] sys_prctl PR_GET_DUMPABLE default 1 verified");
        } else {
            println!("[TEST 2140] sys_prctl dumpable failed: {}", res);
        }
    }

    // 2141. sys_prctl invalid option returns -EINVAL
    {
        let res = portix_rt::syscall::sys_prctl(999, 0, 0, 0, 0);
        if res == -22 {
            println!("[TEST 2141] sys_prctl invalid option returns -EINVAL verified");
        } else {
            println!("[TEST 2141] sys_prctl invalid opt unexpected: {}", res);
        }
    }

    // 2142. sys_arch_prctl ARCH_GET_FS query verified
    {
        let mut fs_base = 0u64;
        let res = portix_rt::syscall::sys_arch_prctl(0x1003, &mut fs_base as *mut u64 as usize);
        if res == 0 {
            println!("[TEST 2142] sys_arch_prctl ARCH_GET_FS query verified: fs={:#x}", fs_base);
        } else {
            println!("[TEST 2142] sys_arch_prctl ARCH_GET_FS failed: {}", res);
        }
    }
}
