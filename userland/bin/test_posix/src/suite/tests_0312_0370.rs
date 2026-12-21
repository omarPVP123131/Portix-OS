//! TEST 312 a 370, en el orden de la suite.
//!
//! Separado de `main.rs` sin cambios en el código (T-270).

use crate::*;

pub(crate) fn run() {

    // 308. ioctl TIOCGWINSZ Non-TTY Rejection (ENOTTY)
    {
        if let Ok((rfd, wfd)) = portix_rt::pipe() {
            let mut ws = portix_rt::syscall::WinSize::default();
            let res = portix_rt::ioctl(rfd, portix_rt::syscall::TIOCGWINSZ, &mut ws as *mut _ as usize);
            let _ = portix_rt::syscall::sys_close(rfd);
            let _ = portix_rt::syscall::sys_close(wfd);

            if res == Err(-25) {
                println!("[TEST 312] ioctl(pipe_fd, TIOCGWINSZ) safely rejected with -ENOTTY (-25)");
            } else {
                println!("[TEST 312] ioctl pipe TIOCGWINSZ returned: {:?}", res);
            }
        } else {
            println!("[TEST 312] pipe prerequisite failed");
        }
    }

    // 309. ioctl TIOCGWINSZ Null Pointer Security (EFAULT)
    {
        let res = portix_rt::ioctl(1, portix_rt::syscall::TIOCGWINSZ, 0);
        if res == Err(-14) {
            println!("[TEST 313] ioctl rejects null pointer with -EFAULT (-14)");
        } else {
            println!("[TEST 313] ioctl null returned: {:?}", res);
        }
    }

    // 310. ioctl Invalid Descriptor (EBADF)
    {
        let mut ws = portix_rt::syscall::WinSize::default();
        let res = portix_rt::ioctl(999, portix_rt::syscall::TIOCGWINSZ, &mut ws as *mut _ as usize);
        if res == Err(-9) {
            println!("[TEST 314] ioctl on invalid descriptor rejected with -EBADF (-9)");
        } else {
            println!("[TEST 314] ioctl invalid descriptor returned: {:?}", res);
        }
    }

    // 311. ioctl TCGETS Termios Attributes
    {
        let mut term = portix_rt::syscall::Termios::default();
        let res = portix_rt::ioctl(1, portix_rt::syscall::TCGETS, &mut term as *mut _ as usize);
        // [T-004] Semantica Linux: TCGETS escribe 36 bytes (sin c_ispeed/c_ospeed);
        // la velocidad se codifica en CBAUD (0x100F) de c_cflag: 0x0F = B38400.
        // Ademas c_cc[VMIN]=1 y c_cc[VEOF]=^D, como un tty Linux recien abierto.
        if res.is_ok() && (term.c_cflag & 0x100F) == 0x0F && term.c_cc[6] == 1 && term.c_cc[4] == 4 && term.c_ispeed == 0 {
            println!("[TEST 315] ioctl(1, TCGETS) returned valid termios structure (speed=38400)");
        } else {
            println!("[TEST 315] ioctl TCGETS failed: res={:?} term={:?}", res, term);
        }
    }

    // 312. ioctl FIONREAD Pipe Readable Bytes Query
    {
        if let Ok((rfd, wfd)) = portix_rt::pipe() {
            let mut avail: i32 = 0;
            let _ = portix_rt::ioctl(rfd, portix_rt::syscall::FIONREAD, &mut avail as *mut _ as usize);
            let n0 = avail;

            let _ = portix_rt::syscall::sys_write(wfd, b"HELLO_FIONREAD".as_ptr(), 14);
            let _ = portix_rt::ioctl(rfd, portix_rt::syscall::FIONREAD, &mut avail as *mut _ as usize);
            let n1 = avail;

            let _ = portix_rt::syscall::sys_close(rfd);
            let _ = portix_rt::syscall::sys_close(wfd);

            if n0 == 0 && n1 == 14 {
                println!("[TEST 316] ioctl(FIONREAD) accurately measured bytes available (0 -> 14)");
            } else {
                println!("[TEST 316] ioctl FIONREAD failed: n0={} n1={}", n0, n1);
            }
        } else {
            println!("[TEST 316] pipe prerequisite failed");
        }
    }

    // 313. memfd_create Creation
    {
        let res = portix_rt::memfd_create("test_memfd", 0);
        match res {
            Ok(fd) => {
                let mut st = portix_rt::Stat::default();
                let f_res = portix_rt::fstat(fd, &mut st);
                let _ = portix_rt::syscall::sys_close(fd);
                if f_res.is_ok() && (st.st_mode & 0o170000) == 0o100000 {
                    println!("[TEST 317] memfd_create('test_memfd', 0) created anonymous file descriptor {} (S_IFREG)", fd);
                } else {
                    println!("[TEST 317] memfd fstat failed: mode=0o{:o}", st.st_mode);
                }
            }
            Err(e) => {
                println!("[TEST 317] memfd_create failed: {}", e);
            }
        }
    }

    // 314. memfd_create Read/Write/Seek Lifecycle
    {
        if let Ok(fd) = portix_rt::memfd_create("rw_memfd", 0) {
            let nw = portix_rt::syscall::sys_write(fd, b"MEMFD_PERSIST_DATA".as_ptr(), 18);
            let pos = portix_rt::syscall::sys_lseek(fd, 0, 0); // SEEK_SET
            let mut buf = [0u8; 18];
            let nr = portix_rt::syscall::sys_read(fd, buf.as_mut_ptr(), 18);
            let _ = portix_rt::syscall::sys_close(fd);

            if nw == 18 && pos == 0 && nr == 18 && &buf == b"MEMFD_PERSIST_DATA" {
                println!("[TEST 318] memfd_create read/write/seek cycle verified with data integrity");
            } else {
                println!("[TEST 318] memfd rw failed: nw={} pos={} nr={} buf={:?}", nw, pos, nr, buf);
            }
        } else {
            println!("[TEST 318] memfd prerequisite failed");
        }
    }

    // 315. memfd_create Truncation
    {
        if let Ok(fd) = portix_rt::memfd_create("trunc_memfd", 0) {
            let _ = portix_rt::syscall::sys_write(fd, b"0123456789".as_ptr(), 10);
            let tr_res = portix_rt::ftruncate(fd, 5);
            let mut st = portix_rt::Stat::default();
            let _ = portix_rt::fstat(fd, &mut st);
            let _ = portix_rt::syscall::sys_close(fd);

            if tr_res.is_ok() && st.st_size == 5 {
                println!("[TEST 319] memfd ftruncate(5) resized anonymous memory file to 5 bytes");
            } else {
                println!("[TEST 319] memfd ftruncate failed: tr={:?} sz={}", tr_res, st.st_size);
            }
        } else {
            println!("[TEST 319] memfd prerequisite failed");
        }
    }

    // 316. memfd_create MFD_CLOEXEC
    {
        if let Ok(fd) = portix_rt::memfd_create("cloexec_memfd", portix_rt::syscall::MFD_CLOEXEC) {
            let flags = portix_rt::fcntl(fd, portix_rt::F_GETFD, 0);
            let _ = portix_rt::syscall::sys_close(fd);

            if flags == Ok(1) {
                println!("[TEST 320] memfd_create(MFD_CLOEXEC) set FD_CLOEXEC flag on descriptor");
            } else {
                println!("[TEST 320] memfd cloexec failed: {:?}", flags);
            }
        } else {
            println!("[TEST 320] memfd prerequisite failed");
        }
    }

    // 317. memfd_create Invalid Flags (EINVAL)
    {
        let res = portix_rt::memfd_create("invalid_flags_memfd", 0x12345);
        if res == Err(-22) {
            println!("[TEST 321] memfd_create with invalid flags rejected with -EINVAL (-22)");
        } else {
            println!("[TEST 321] memfd invalid flags returned: {:?}", res);
        }
    }

    // 318. memfd_create Null Name (EFAULT)
    {
        let ret = portix_rt::syscall::sys_memfd_create(core::ptr::null(), 0);
        if ret == -14 {
            println!("[TEST 322] memfd_create with null name pointer rejected with -EFAULT (-14)");
        } else {
            println!("[TEST 322] memfd null name returned: {}", ret);
        }
    }

    // 319. memfd_create Close Cleanup
    {
        if let Ok(fd) = portix_rt::memfd_create("cleanup_memfd", 0) {
            let c_res = portix_rt::syscall::sys_close(fd);
            if c_res == 0 {
                println!("[TEST 323] memfd descriptor close and recycling succeeded");
            } else {
                println!("[TEST 323] memfd close failed: {}", c_res);
            }
        } else {
            println!("[TEST 323] memfd prerequisite failed");
        }
    }

    // 320. setsockopt SO_REUSEADDR
    {
        if let Ok((s0, s1)) = portix_rt::socketpair(1, 1, 0) {
            let opt: i32 = 1;
            let res = portix_rt::setsockopt(s0, portix_rt::syscall::SOL_SOCKET, portix_rt::syscall::SO_REUSEADDR, &opt.to_ne_bytes());
            let _ = portix_rt::syscall::sys_close(s0);
            let _ = portix_rt::syscall::sys_close(s1);

            if res.is_ok() {
                println!("[TEST 324] setsockopt(SOL_SOCKET, SO_REUSEADDR) succeeded on socket");
            } else {
                println!("[TEST 324] setsockopt failed: {:?}", res);
            }
        } else {
            println!("[TEST 324] socketpair prerequisite failed");
        }
    }

    // 321. getsockopt SO_TYPE
    {
        if let Ok((s0, s1)) = portix_rt::socketpair(1, 1, 0) {
            let res = portix_rt::getsockopt_i32(s0, portix_rt::syscall::SOL_SOCKET, portix_rt::syscall::SO_TYPE);
            let _ = portix_rt::syscall::sys_close(s0);
            let _ = portix_rt::syscall::sys_close(s1);

            if res == Ok(1) {
                println!("[TEST 325] getsockopt(SOL_SOCKET, SO_TYPE) returned SOCK_STREAM (1)");
            } else {
                println!("[TEST 325] getsockopt failed: {:?}", res);
            }
        } else {
            println!("[TEST 325] socketpair prerequisite failed");
        }
    }

    // 322. setsockopt Non-Socket Rejection (ENOTSOCK)
    {
        let opt: i32 = 1;
        let res = portix_rt::setsockopt(1, portix_rt::syscall::SOL_SOCKET, portix_rt::syscall::SO_REUSEADDR, &opt.to_ne_bytes());
        if res == Err(-88) {
            println!("[TEST 326] setsockopt on non-socket descriptor safely rejected with -ENOTSOCK (-88)");
        } else {
            println!("[TEST 326] setsockopt non-socket returned: {:?}", res);
        }
    }

    // 323. setsockopt Invalid Level (ENOPROTOOPT)
    {
        if let Ok((s0, s1)) = portix_rt::socketpair(1, 1, 0) {
            let opt: i32 = 1;
            let res = portix_rt::setsockopt(s0, 999, portix_rt::syscall::SO_REUSEADDR, &opt.to_ne_bytes());
            let _ = portix_rt::syscall::sys_close(s0);
            let _ = portix_rt::syscall::sys_close(s1);

            if res == Err(-92) {
                println!("[TEST 327] setsockopt with invalid level rejected with -ENOPROTOOPT (-92)");
            } else {
                println!("[TEST 327] setsockopt invalid level returned: {:?}", res);
            }
        } else {
            println!("[TEST 327] socketpair prerequisite failed");
        }
    }

    // 324. gethostname System Identity
    {
        let h_res = portix_rt::gethostname();
        if let Ok(h) = h_res {
            let h_str = core::str::from_utf8(&h).unwrap_or("").trim_matches('\0');
            if h_str == "portix-box" {
                println!("[TEST 328] gethostname() returned default system hostname 'portix-box'");
            } else {
                println!("[TEST 328] gethostname returned: {}", h_str);
            }
        } else {
            println!("[TEST 328] gethostname failed: {:?}", h_res);
        }
    }

    // 328. gettimeofday High-Resolution Query
    {
        let res = portix_rt::gettimeofday();
        if let Ok(tv) = res {
            if tv.tv_sec > 1726000000 && tv.tv_usec >= 0 && tv.tv_usec < 1_000_000 {
                println!("[TEST 332] gettimeofday() returned valid timeval (sec={} usec={})", tv.tv_sec, tv.tv_usec);
            } else {
                println!("[TEST 332] gettimeofday values unexpected: {:?}", tv);
            }
        } else {
            println!("[TEST 332] gettimeofday failed: {:?}", res);
        }
    }

    // 329. getitimer ITIMER_REAL Query
    {
        let res = portix_rt::getitimer(portix_rt::syscall::ITIMER_REAL);
        if let Ok(it) = res {
            println!("[TEST 333] getitimer(ITIMER_REAL) query succeeded: sec={} usec={}", it.it_value.tv_sec, it.it_value.tv_usec);
        } else {
            println!("[TEST 333] getitimer failed: {:?}", res);
        }
    }

    // 330. setitimer ITIMER_REAL Arming
    {
        let new_it = portix_rt::syscall::ITimerVal {
            it_interval: portix_rt::syscall::TimeVal { tv_sec: 0, tv_usec: 0 },
            it_value: portix_rt::syscall::TimeVal { tv_sec: 10, tv_usec: 0 },
        };
        let res = portix_rt::setitimer(portix_rt::syscall::ITIMER_REAL, &new_it);
        let _ = portix_rt::alarm(0); // cancel alarm

        if res.is_ok() {
            println!("[TEST 334] setitimer(ITIMER_REAL, 10s) successfully armed interval timer");
        } else {
            println!("[TEST 334] setitimer failed: {:?}", res);
        }
    }

    // 331. mknod Special Node Creation
    {
        let res = portix_rt::mknod("/tmp/test_node", 0o100644, 0); // S_IFREG
        let s_res = portix_rt::stat("/tmp/test_node");
        let _ = portix_rt::unlink("/tmp/test_node");

        if res.is_ok() && s_res.is_ok() && (s_res.unwrap().st_mode & 0o170000) == 0o100000 {
            println!("[TEST 335] mknod('/tmp/test_node', S_IFREG, 0) created special filesystem node");
        } else {
            println!("[TEST 335] mknod failed: res={:?} s_res={:?}", res, s_res);
        }
    }

    // 332. fchdir Directory Descriptor Traversal
    {
        let dfd = portix_rt::File::open("/tmp", 0);
        let mut ok = false;
        if let Ok(ref file) = dfd {
            let ch_res = portix_rt::fchdir(file.fd);
            let mut buf = [0u8; 64];
            let cwd_res = portix_rt::getcwd(&mut buf);
            let _ = portix_rt::chdir("/");
            if ch_res.is_ok() && cwd_res.is_ok() {
                let clen = cwd_res.unwrap();
                if &buf[..clen] == b"/tmp" {
                    ok = true;
                }
            }
        }
        if ok {
            println!("[TEST 336] fchdir(dirfd) changed working directory to '/tmp'");
        } else {
            println!("[TEST 336] fchdir failed: dfd={:?}", dfd.is_ok());
        }
    }

    // 333. fchdir Non-Directory Descriptor Rejection (ENOTDIR)
    {
        let fd_res = portix_rt::File::open("/tmp/fch_file.txt", portix_rt::O_CREAT | portix_rt::O_WRONLY);
        let mut ok = false;
        if let Ok(file) = fd_res {
            let res = portix_rt::fchdir(file.fd);
            drop(file);
            let _ = portix_rt::unlink("/tmp/fch_file.txt");
            if res == Err(-20) { // -ENOTDIR
                ok = true;
            }
        }
        if ok {
            println!("[TEST 337] fchdir on regular file safely rejected with -ENOTDIR (-20)");
        } else {
            println!("[TEST 337] fchdir ENOTDIR failed");
        }
    }

    // 334. fchdir Invalid Descriptor Rejection (EBADF)
    {
        let res = portix_rt::fchdir(999);
        if res == Err(-9) {
            println!("[TEST 338] fchdir on invalid descriptor safely rejected with -EBADF (-9)");
        } else {
            println!("[TEST 338] fchdir invalid descriptor returned: {:?}", res);
        }
    }

    // 335. symlinkat Symlink Creation & Target Read
    {
        let sym_res = portix_rt::symlinkat("/etc/passwd", portix_rt::syscall::AT_FDCWD, "/tmp/pwd_symlink");
        let mut buf = [0u8; 64];
        let rl_res = portix_rt::readlink("/tmp/pwd_symlink", &mut buf);
        let _ = portix_rt::unlink("/tmp/pwd_symlink");

        if sym_res.is_ok() && rl_res.is_ok() {
            let rlen = rl_res.unwrap();
            if &buf[..rlen] == b"/etc/passwd" {
                println!("[TEST 339] symlinkat created symlink and readlink returned target");
            } else {
                println!("[TEST 339] symlinkat data mismatch");
            }
        } else {
            println!("[TEST 339] symlinkat failed: sym={:?} rl={:?}", sym_res, rl_res);
        }
    }

    // 336. symlinkat Invalid Dirfd Rejection (EBADF)
    {
        let res = portix_rt::symlinkat("/etc", 888, "/tmp/bad_symlink");
        if res == Err(-9) {
            println!("[TEST 340] symlinkat with invalid dirfd rejected with -EBADF (-9)");
        } else {
            println!("[TEST 340] symlinkat invalid dirfd returned: {:?}", res);
        }
    }

    // 337. symlinkat Null Pointer Security (EFAULT)
    {
        let res = portix_rt::syscall::sys_symlinkat(core::ptr::null(), portix_rt::syscall::AT_FDCWD, b"/tmp/null_link\0".as_ptr());
        if res == -14 {
            println!("[TEST 341] symlinkat with null pointer rejected with -EFAULT (-14)");
        } else {
            println!("[TEST 341] symlinkat null pointer returned: {}", res);
        }
    }

    // 338. linkat Hard Link Creation
    {
        let _ = portix_rt::unlink("/tmp/link_orig.txt");
        let _ = portix_rt::unlink("/tmp/link_hard.txt");
        if let Ok(f) = portix_rt::File::open("/tmp/link_orig.txt", portix_rt::O_CREAT | portix_rt::O_WRONLY) {
            let _ = f.write(b"linkat_test_payload");
        }
        let l_res = portix_rt::linkat(portix_rt::syscall::AT_FDCWD, "/tmp/link_orig.txt", portix_rt::syscall::AT_FDCWD, "/tmp/link_hard.txt", 0);
        let mut r_buf = [0u8; 32];
        let mut r_len = 0;
        if let Ok(f) = portix_rt::File::open("/tmp/link_hard.txt", 0) {
            if let Ok(n) = f.read(&mut r_buf) {
                r_len = n;
            }
        }
        let _ = portix_rt::unlink("/tmp/link_orig.txt");
        let _ = portix_rt::unlink("/tmp/link_hard.txt");

        if l_res.is_ok() && &r_buf[..r_len] == b"linkat_test_payload" {
            println!("[TEST 342] linkat(AT_FDCWD, ...) created hard link with data integrity");
        } else {
            println!("[TEST 342] linkat failed: l_res={:?} r_len={}", l_res, r_len);
        }
    }

    // 339. linkat Invalid Dirfd Rejection (EBADF)
    {
        let res = portix_rt::linkat(777, "/tmp/a", portix_rt::syscall::AT_FDCWD, "/tmp/b", 0);
        if res == Err(-9) {
            println!("[TEST 343] linkat with invalid dirfd rejected with -EBADF (-9)");
        } else {
            println!("[TEST 343] linkat invalid dirfd returned: {:?}", res);
        }
    }

    // 340. linkat Invalid Flags Rejection (EINVAL)
    {
        let res = portix_rt::linkat(portix_rt::syscall::AT_FDCWD, "/tmp/a", portix_rt::syscall::AT_FDCWD, "/tmp/b", 0x9999);
        if res == Err(-22) {
            println!("[TEST 344] linkat with invalid flags rejected with -EINVAL (-22)");
        } else {
            println!("[TEST 344] linkat invalid flags returned: {:?}", res);
        }
    }

    // 341. renameat Atomic Renaming
    {
        if let Ok(f) = portix_rt::File::open("/tmp/ren_orig.txt", portix_rt::O_CREAT | portix_rt::O_WRONLY) {
            let _ = f.write(b"rename_content");
        }
        let ren_res = portix_rt::renameat(portix_rt::syscall::AT_FDCWD, "/tmp/ren_orig.txt", portix_rt::syscall::AT_FDCWD, "/tmp/ren_target.txt");
        let st_old = portix_rt::stat("/tmp/ren_orig.txt");
        let st_new = portix_rt::stat("/tmp/ren_target.txt");
        let _ = portix_rt::unlink("/tmp/ren_target.txt");

        if ren_res.is_ok() && st_old.is_err() && st_new.is_ok() {
            println!("[TEST 345] renameat(AT_FDCWD, ...) atomically relocated file");
        } else {
            println!("[TEST 345] renameat failed: ren={:?} old={:?} new={:?}", ren_res, st_old, st_new);
        }
    }

    // 342. renameat Invalid Dirfd Rejection (EBADF)
    {
        let res = portix_rt::renameat(666, "/tmp/old", portix_rt::syscall::AT_FDCWD, "/tmp/new");
        if res == Err(-9) {
            println!("[TEST 346] renameat with invalid dirfd rejected with -EBADF (-9)");
        } else {
            println!("[TEST 346] renameat invalid dirfd returned: {:?}", res);
        }
    }

    // 343. fchmodat Permission Modification
    {
        if let Ok(f) = portix_rt::File::open("/tmp/chmod_at.txt", portix_rt::O_CREAT | portix_rt::O_WRONLY) {
            let _ = f.write(b"data");
        }
        let c_res = portix_rt::fchmodat(portix_rt::syscall::AT_FDCWD, "/tmp/chmod_at.txt", 0o600, 0);
        let s_res = portix_rt::stat("/tmp/chmod_at.txt");
        let _ = portix_rt::unlink("/tmp/chmod_at.txt");

        if c_res.is_ok() && s_res.is_ok() && (s_res.unwrap().st_mode & 0o777) == 0o600 {
            println!("[TEST 347] fchmodat(AT_FDCWD, ..., 0o600, 0) modified file mode bits");
        } else {
            println!("[TEST 347] fchmodat failed: c_res={:?} s_res={:?}", c_res, s_res);
        }
    }

    // 344. fchmodat Invalid Dirfd Rejection (EBADF)
    {
        let res = portix_rt::fchmodat(555, "/tmp/file", 0o600, 0);
        if res == Err(-9) {
            println!("[TEST 348] fchmodat with invalid dirfd rejected with -EBADF (-9)");
        } else {
            println!("[TEST 348] fchmodat invalid dirfd returned: {:?}", res);
        }
    }

    // 345. fchownat Unprivileged Security Check (EPERM)
    {
        // [T-001] el fichero debe existir (si no, ENOENT, como en Linux): lo crea el propio
        // proceso y luego intenta regalarselo a root -> EPERM sin privilegios.
        if let Ok(f) = portix_rt::File::open("/tmp/chown_at_349.txt", portix_rt::O_CREAT | portix_rt::O_WRONLY) { let _ = f.write(b"x"); }
        let res = portix_rt::fchownat(portix_rt::syscall::AT_FDCWD, "/tmp/chown_at_349.txt", 0, 0, 0);
        let _ = portix_rt::unlink("/tmp/chown_at_349.txt");
        if res == Err(-1) { // -EPERM
            println!("[TEST 349] fchownat by unprivileged user rejected with -EPERM (-1)");
        } else {
            println!("[TEST 349] fchownat returned: {:?}", res);
        }
    }

    // 346. fchownat Invalid Dirfd Rejection (EBADF)
    {
        let res = portix_rt::fchownat(444, "/tmp/file", 0, 0, 0);
        if res == Err(-9) {
            println!("[TEST 350] fchownat with invalid dirfd rejected with -EBADF (-9)");
        } else {
            println!("[TEST 350] fchownat invalid dirfd returned: {:?}", res);
        }
    }

    // 347. faccessat Accessibility Verification
    {
        if let Ok(f) = portix_rt::File::open("/tmp/acc_at.txt", portix_rt::O_CREAT | portix_rt::O_WRONLY) {
            let _ = f.write(b"test");
        }
        let a_res = portix_rt::faccessat(portix_rt::syscall::AT_FDCWD, "/tmp/acc_at.txt", 6, 0); // R_OK | W_OK
        let _ = portix_rt::unlink("/tmp/acc_at.txt");

        if a_res.is_ok() {
            println!("[TEST 351] faccessat(AT_FDCWD, ..., R_OK | W_OK) confirmed file access");
        } else {
            println!("[TEST 351] faccessat failed: {:?}", a_res);
        }
    }

    // 348. faccessat Non-Existent Path (ENOENT)
    {
        let res = portix_rt::faccessat(portix_rt::syscall::AT_FDCWD, "/tmp/non_existent_acc_xyz", 0, 0);
        if res == Err(-2) {
            println!("[TEST 352] faccessat on non-existent path safely returned -ENOENT (-2)");
        } else {
            println!("[TEST 352] faccessat unexpected result: {:?}", res);
        }
    }

    // 349. faccessat Invalid Dirfd Rejection (EBADF)
    {
        let res = portix_rt::faccessat(333, "/tmp/test", 0, 0);
        if res == Err(-9) {
            println!("[TEST 353] faccessat with invalid dirfd rejected with -EBADF (-9)");
        } else {
            println!("[TEST 353] faccessat invalid dirfd returned: {:?}", res);
        }
    }

    // 350. utimensat Timestamp Modification
    {
        if let Ok(f) = portix_rt::File::open("/tmp/utime_at.txt", portix_rt::O_CREAT | portix_rt::O_WRONLY) {
            let _ = f.write(b"timestamp");
        }
        let u_res = portix_rt::utimensat(portix_rt::syscall::AT_FDCWD, "/tmp/utime_at.txt", None, 0);
        let _ = portix_rt::unlink("/tmp/utime_at.txt");

        if u_res.is_ok() {
            println!("[TEST 354] utimensat(AT_FDCWD, ..., NULL, 0) updated timestamps");
        } else {
            println!("[TEST 354] utimensat failed: {:?}", u_res);
        }
    }

    // 351. utimensat Non-Existent Path (ENOENT)
    {
        let res = portix_rt::utimensat(portix_rt::syscall::AT_FDCWD, "/tmp/non_existent_utimens", None, 0);
        if res == Err(-2) {
            println!("[TEST 355] utimensat on non-existent path safely returned -ENOENT (-2)");
        } else {
            println!("[TEST 355] utimensat unexpected result: {:?}", res);
        }
    }

    // 352. utimensat Invalid Dirfd Rejection (EBADF)
    {
        let res = portix_rt::utimensat(222, "/tmp/test", None, 0);
        if res == Err(-9) {
            println!("[TEST 356] utimensat with invalid dirfd rejected with -EBADF (-9)");
        } else {
            println!("[TEST 356] utimensat invalid dirfd returned: {:?}", res);
        }
    }

    // 353. getrusage Process Resource Accounting (RUSAGE_SELF)
    {
        let res = portix_rt::getrusage(portix_rt::RUSAGE_SELF);
        if let Ok(usage) = res {
            if usage.ru_maxrss > 0 {
                println!("[TEST 357] getrusage(RUSAGE_SELF) returned CPU and memory metrics: maxrss={}KB", usage.ru_maxrss);
            } else {
                println!("[TEST 357] getrusage maxrss invalid: {}", usage.ru_maxrss);
            }
        } else {
            println!("[TEST 357] getrusage failed: {:?}", res.is_ok());
        }
    }

    // 354. getrusage Children Accounting (RUSAGE_CHILDREN)
    {
        let res = portix_rt::getrusage(portix_rt::RUSAGE_CHILDREN);
        if res.is_ok() {
            println!("[TEST 358] getrusage(RUSAGE_CHILDREN) query succeeded");
        } else {
            println!("[TEST 358] getrusage RUSAGE_CHILDREN failed: {:?}", res.is_ok());
        }
    }

    // 355. getrusage Invalid Who Flag Rejection (EINVAL)
    {
        let res = portix_rt::getrusage(99);
        match res {
            Err(-22) => println!("[TEST 359] getrusage with invalid who flag rejected with -EINVAL (-22)"),
            _ => println!("[TEST 359] getrusage invalid who returned unexpected"),
        }
    }

    // 356. getrusage Null Pointer Security (EFAULT)
    {
        let res = portix_rt::syscall::sys_getrusage(0, core::ptr::null_mut());
        if res == -14 {
            println!("[TEST 360] getrusage with null pointer rejected with -EFAULT (-14)");
        } else {
            println!("[TEST 360] getrusage null pointer returned: {}", res);
        }
    }

    // 357. prlimit64 Query Resource Limits
    {
        let res = portix_rt::prlimit64(0, 7, None); // RLIMIT_NOFILE
        if let Ok(lim) = res {
            if lim.rlim_cur == 32 {
                println!("[TEST 361] prlimit64(0, RLIMIT_NOFILE) confirmed descriptor limit: 32");
            } else {
                println!("[TEST 361] prlimit64 unexpected limit: {}", lim.rlim_cur);
            }
        } else {
            println!("[TEST 361] prlimit64 failed: {:?}", res.is_ok());
        }
    }

    // 358. prlimit64 Invalid Resource Rejection (EINVAL)
    {
        let res = portix_rt::prlimit64(0, 99, None);
        match res {
            Err(-22) => println!("[TEST 362] prlimit64 with invalid resource rejected with -EINVAL (-22)"),
            _ => println!("[TEST 362] prlimit64 invalid resource returned unexpected"),
        }
    }

    // 359. prlimit64 Non-Existent PID Rejection (ESRCH)
    {
        let res = portix_rt::prlimit64(99999, 7, None);
        match res {
            Err(-3) => println!("[TEST 363] prlimit64 with non-existent PID rejected with -ESRCH (-3)"),
            _ => println!("[TEST 363] prlimit64 invalid PID returned unexpected"),
        }
    }

    // 360. prlimit64 Null Pointers Security (EFAULT)
    {
        let res = portix_rt::syscall::sys_prlimit64(0, 7, core::ptr::null(), core::ptr::null_mut());
        if res == -14 {
            println!("[TEST 364] prlimit64 with null pointers rejected with -EFAULT (-14)");
        } else {
            println!("[TEST 364] prlimit64 null pointers returned: {}", res);
        }
    }

    // 366. clock_nanosleep Relative Sleep (CLOCK_MONOTONIC)
    {
        let req = portix_rt::Timespec { tv_sec: 0, tv_nsec: 10_000_000 }; // 10ms (1 tick)
        let mut rem = portix_rt::Timespec::default();
        // [2.2.0] Que duerma de verdad: al menos los 10 ms pedidos (CLOCK_MONOTONIC).
        let mut t0 = portix_rt::Timespec::default();
        let mut t1 = portix_rt::Timespec::default();
        portix_rt::syscall::sys_clock_gettime(1, &mut t0);
        let res = portix_rt::syscall::sys_clock_nanosleep(1, 0, &req, &mut rem);
        portix_rt::syscall::sys_clock_gettime(1, &mut t1);
        let ns = (t1.tv_sec - t0.tv_sec) * 1_000_000_000 + (t1.tv_nsec - t0.tv_nsec);
        if res == 0 && ns >= 10_000_000 {
            println!("[TEST 366] clock_nanosleep(CLOCK_MONOTONIC, 10ms) completed successfully");
        } else {
            println!("[TEST 366] clock_nanosleep failed: {} ns={}", res, ns);
        }
    }

    // 367. clock_nanosleep Relative Sleep (CLOCK_REALTIME)
    {
        let req = portix_rt::Timespec { tv_sec: 0, tv_nsec: 10_000_000 };
        let mut rem = portix_rt::Timespec::default();
        // [2.2.0] Que duerma de verdad: al menos los 10 ms pedidos (CLOCK_MONOTONIC).
        let mut t0 = portix_rt::Timespec::default();
        let mut t1 = portix_rt::Timespec::default();
        portix_rt::syscall::sys_clock_gettime(1, &mut t0);
        let res = portix_rt::syscall::sys_clock_nanosleep(0, 0, &req, &mut rem);
        portix_rt::syscall::sys_clock_gettime(1, &mut t1);
        let ns = (t1.tv_sec - t0.tv_sec) * 1_000_000_000 + (t1.tv_nsec - t0.tv_nsec);
        if res == 0 && ns >= 10_000_000 {
            println!("[TEST 367] clock_nanosleep(CLOCK_REALTIME, 10ms) completed successfully");
        } else {
            println!("[TEST 367] clock_nanosleep realtime failed: {} ns={}", res, ns);
        }
    }

    // 368. clock_nanosleep Invalid Clock ID Rejection (EINVAL)
    {
        let req = portix_rt::Timespec { tv_sec: 0, tv_nsec: 10_000_000 };
        let res = portix_rt::syscall::sys_clock_nanosleep(99, 0, &req, core::ptr::null_mut());
        if res == -22 {
            println!("[TEST 368] clock_nanosleep with invalid clock_id rejected with -EINVAL (-22)");
        } else {
            println!("[TEST 368] clock_nanosleep invalid clock_id returned: {}", res);
        }
    }

    // 369. clock_nanosleep Invalid tv_nsec Rejection (EINVAL)
    {
        let req = portix_rt::Timespec { tv_sec: 0, tv_nsec: 1_500_000_000 }; // >= 1s nsec
        let res = portix_rt::syscall::sys_clock_nanosleep(1, 0, &req, core::ptr::null_mut());
        if res == -22 {
            println!("[TEST 369] clock_nanosleep with invalid tv_nsec rejected with -EINVAL (-22)");
        } else {
            println!("[TEST 369] clock_nanosleep invalid tv_nsec returned: {}", res);
        }
    }

    // 370. clock_nanosleep Null Pointer Security (EFAULT)
    {
        let res = portix_rt::syscall::sys_clock_nanosleep(1, 0, core::ptr::null(), core::ptr::null_mut());
        if res == -14 {
            println!("[TEST 370] clock_nanosleep with null pointer rejected with -EFAULT (-14)");
        } else {
            println!("[TEST 370] clock_nanosleep null pointer returned: {}", res);
        }
    }
}
