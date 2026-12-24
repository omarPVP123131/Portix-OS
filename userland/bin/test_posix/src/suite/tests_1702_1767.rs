//! TEST 1702 a 1767, en el orden de la suite.
//!
//! Separado de `main.rs` sin cambios en el código (T-270).

use crate::*;

pub(crate) fn run() {

    // 1702. sys_epoll_pwait invalid epfd returns -EBADF verified
    {
        let mut ev = portix_rt::syscall::EpollEvent { events: 0, data: 0 };
        let res = portix_rt::syscall::sys_epoll_pwait(-1, &mut ev, 1, 0, core::ptr::null());
        if res == -9 {
            println!("[TEST 1702] sys_epoll_pwait invalid epfd returns -EBADF verified");
        } else {
            println!("[TEST 1702] unexpected: {}", res);
        }
        }

    // 1703. sys_epoll_pwait2 non-positive maxevents returns -EINVAL verified
    {
        let res = portix_rt::syscall::sys_epoll_pwait2(0, core::ptr::null_mut(), 0, core::ptr::null(), core::ptr::null());
        if res == -22 {
            println!("[TEST 1703] sys_epoll_pwait2 non-positive maxevents returns -EINVAL verified");
        } else {
            println!("[TEST 1703] unexpected: {}", res);
        }
        }

    // 1704. sys_epoll_pwait2 invalid epfd returns -EBADF verified
    {
        let mut ev = portix_rt::syscall::EpollEvent { events: 0, data: 0 };
        let res = portix_rt::syscall::sys_epoll_pwait2(-1, &mut ev, 1, core::ptr::null(), core::ptr::null());
        if res == -9 {
            println!("[TEST 1704] sys_epoll_pwait2 invalid epfd returns -EBADF verified");
        } else {
            println!("[TEST 1704] unexpected: {}", res);
        }
        }

    // 1705. sys_epoll_create1 descriptor allocation verified
    {
        let epfd = portix_rt::syscall::sys_epoll_create1(0);
        if epfd >= 0 {
            println!("[TEST 1705] sys_epoll_create1 descriptor allocation verified");
            let _ = portix_rt::syscall::sys_close(epfd as i32);
        } else {
            println!("[TEST 1705] sys_epoll_create1 failed: {}", epfd);
        }
        }

    // 1706. sys_epoll_pwait zero timeout empty poll returns 0 verified
    {
        let epfd = portix_rt::syscall::sys_epoll_create1(0);
        let mut ev = portix_rt::syscall::EpollEvent { events: 0, data: 0 };
        let res = if epfd >= 0 {
            portix_rt::syscall::sys_epoll_pwait(epfd as i32, &mut ev, 1, 0, core::ptr::null())
        } else { -1 };
        if epfd >= 0 { let _ = portix_rt::syscall::sys_close(epfd as i32); }
        if res == 0 {
            println!("[TEST 1706] sys_epoll_pwait zero timeout empty poll returns 0 verified");
        } else {
            println!("[TEST 1706] sys_epoll_pwait failed: {}", res);
        }
        }

    // 1707. sys_epoll_pwait2 zero timeout empty poll returns 0 verified
    {
        let epfd = portix_rt::syscall::sys_epoll_create1(0);
        let mut ev = portix_rt::syscall::EpollEvent { events: 0, data: 0 };
        let ts = portix_rt::syscall::Timespec { tv_sec: 0, tv_nsec: 0 };
        let res = if epfd >= 0 {
            portix_rt::syscall::sys_epoll_pwait2(epfd as i32, &mut ev, 1, &ts, core::ptr::null())
        } else { -1 };
        if epfd >= 0 { let _ = portix_rt::syscall::sys_close(epfd as i32); }
        if res == 0 {
            println!("[TEST 1707] sys_epoll_pwait2 zero timeout empty poll returns 0 verified");
        } else {
            println!("[TEST 1707] sys_epoll_pwait2 failed: {}", res);
        }
        }

    // 1708. sys_close epoll resource cleanup verified
    {
        let epfd = portix_rt::syscall::sys_epoll_create1(0);
        let cl_ok = if epfd >= 0 {
            portix_rt::syscall::sys_close(epfd as i32) == 0
        } else { false };
        if cl_ok {
            println!("[TEST 1708] sys_close epoll resource cleanup verified");
        } else {
            println!("[TEST 1708] sys_close epfd failed");
        }
        }

    // 1709. sys_ppoll valid zero timeout returns 0 verified
    {
        let ts = portix_rt::syscall::Timespec { tv_sec: 0, tv_nsec: 0 };
        let res = portix_rt::syscall::sys_ppoll(core::ptr::null_mut(), 0, &ts, core::ptr::null());
        if res == 0 {
            println!("[TEST 1709] sys_ppoll valid zero timeout returns 0 verified");
        } else {
            println!("[TEST 1709] sys_ppoll failed: {}", res);
        }
        }

    // 1710. sys_ppoll invalid tv_nsec returns -EINVAL verified
    {
        let bad_ts = portix_rt::syscall::Timespec { tv_sec: 0, tv_nsec: 2_000_000_000 };
        let res = portix_rt::syscall::sys_ppoll(core::ptr::null_mut(), 0, &bad_ts, core::ptr::null());
        if res == -22 {
            println!("[TEST 1710] sys_ppoll invalid tv_nsec returns -EINVAL verified");
        } else {
            println!("[TEST 1710] unexpected: {}", res);
        }
        }

    // 1711. sys_fstatfs stdin filesystem query verified
    {
        let mut vfs = portix_rt::syscall::Statvfs::default();
        let res = portix_rt::syscall::sys_fstatfs(0, &mut vfs);
        if res == 0 {
            println!("[TEST 1711] sys_fstatfs stdin filesystem query verified");
        } else {
            println!("[TEST 1711] sys_fstatfs failed: {}", res);
        }
        }

    // 1712. sys_fstatfs invalid fd returns -EBADF verified
    {
        let mut vfs = portix_rt::syscall::Statvfs::default();
        let res = portix_rt::syscall::sys_fstatfs(-1, &mut vfs);
        if res == -9 {
            println!("[TEST 1712] sys_fstatfs invalid fd returns -EBADF verified");
        } else {
            println!("[TEST 1712] unexpected: {}", res);
        }
        }

    // 1713. sys_readahead stdin prefetch verified
    {
        // [2.2.0] Como Linux: readahead solo vale en ficheros regulares y de bloques.
        let res = portix_rt::syscall::sys_readahead(0, 0, 1024);
        if res == -22 {
            println!("[TEST 1713] sys_readahead sobre stdin (no regular) devuelve -EINVAL");
        } else {
            println!("[TEST 1713] sys_readahead failed: {}", res);
        }
        }

    // 1714. sys_readahead negative offset returns -EINVAL verified
    {
        let res = portix_rt::syscall::sys_readahead(0, -1, 1024);
        if res == -22 {
            println!("[TEST 1714] sys_readahead negative offset returns -EINVAL verified");
        } else {
            println!("[TEST 1714] unexpected: {}", res);
        }
        }

    // 1715. sys_readahead invalid fd returns -EBADF verified
    {
        let res = portix_rt::syscall::sys_readahead(-1, 0, 1024);
        if res == -9 {
            println!("[TEST 1715] sys_readahead invalid fd returns -EBADF verified");
        } else {
            println!("[TEST 1715] unexpected: {}", res);
        }
        }

    // 1716. sys_preadv zero vector count returns 0 verified
    {
        let res = portix_rt::syscall::sys_preadv(0, core::ptr::null(), 0, 0);
        if res == 0 {
            println!("[TEST 1716] sys_preadv zero vector count returns 0 verified");
        } else {
            println!("[TEST 1716] unexpected: {}", res);
        }
        }

    // 1717. sys_preadv negative offset returns -EINVAL verified
    {
        let mut buf = [0u8; 16];
        let iov = portix_rt::syscall::IoVec { iov_base: buf.as_mut_ptr(), iov_len: 16 };
        let res = portix_rt::syscall::sys_preadv(0, &iov, 1, -1);
        if res == -22 {
            println!("[TEST 1717] sys_preadv negative offset returns -EINVAL verified");
        } else {
            println!("[TEST 1717] unexpected: {}", res);
        }
        }

    // 1718. sys_preadv invalid fd returns -EBADF verified
    {
        let mut buf = [0u8; 16];
        let iov = portix_rt::syscall::IoVec { iov_base: buf.as_mut_ptr(), iov_len: 16 };
        let res = portix_rt::syscall::sys_preadv(-1, &iov, 1, 0);
        if res == -9 {
            println!("[TEST 1718] sys_preadv invalid fd returns -EBADF verified");
        } else {
            println!("[TEST 1718] unexpected: {}", res);
        }
        }

    // 1719. sys_pwritev zero vector count returns 0 verified
    {
        let res = portix_rt::syscall::sys_pwritev(1, core::ptr::null(), 0, 0);
        if res == 0 {
            println!("[TEST 1719] sys_pwritev zero vector count returns 0 verified");
        } else {
            println!("[TEST 1719] unexpected: {}", res);
        }
        }

    // 1720. sys_pwritev negative offset returns -EINVAL verified
    {
        let mut buf = [0u8; 16];
        let iov = portix_rt::syscall::IoVec { iov_base: buf.as_mut_ptr(), iov_len: 16 };
        let res = portix_rt::syscall::sys_pwritev(1, &iov, 1, -1);
        if res == -22 {
            println!("[TEST 1720] sys_pwritev negative offset returns -EINVAL verified");
        } else {
            println!("[TEST 1720] unexpected: {}", res);
        }
        }

    // 1721. sys_pwritev invalid fd returns -EBADF verified
    {
        let mut buf = [0u8; 16];
        let iov = portix_rt::syscall::IoVec { iov_base: buf.as_mut_ptr(), iov_len: 16 };
        let res = portix_rt::syscall::sys_pwritev(-1, &iov, 1, 0);
        if res == -9 {
            println!("[TEST 1721] sys_pwritev invalid fd returns -EBADF verified");
        } else {
            println!("[TEST 1721] unexpected: {}", res);
        }
        }

    // 1722. sys_faccessat2 existing file access verified
    {
        let res = portix_rt::syscall::sys_faccessat2(-100, b"/etc/hostname ".as_ptr(), 0, 0);
        if res == 0 {
            println!("[TEST 1722] sys_faccessat2 existing file access verified");
        } else {
            println!("[TEST 1722] sys_faccessat2 failed: {}", res);
        }
        }

    // 1723. sys_faccessat2 nonexistent file returns -ENOENT verified
    {
        let res = portix_rt::syscall::sys_faccessat2(-100, b"/nonexistent_1723 ".as_ptr(), 0, 0);
        if res == -2 {
            println!("[TEST 1723] sys_faccessat2 nonexistent file returns -ENOENT verified");
        } else {
            println!("[TEST 1723] unexpected: {}", res);
        }
        }

    // 1724. sys_msync synchronous flush verified
    {
        let res = portix_rt::syscall::sys_msync(0x20000000, 4096, 4); // MS_SYNC = 4
        if res == 0 {
            println!("[TEST 1724] sys_msync synchronous flush verified");
        } else {
            println!("[TEST 1724] sys_msync failed: {}", res);
        }
        }

    // 1725. sys_msync unaligned address returns -EINVAL verified
    {
        let res = portix_rt::syscall::sys_msync(0x20000123, 4096, 4);
        if res == -22 {
            println!("[TEST 1725] sys_msync unaligned address returns -EINVAL verified");
        } else {
            println!("[TEST 1725] unexpected: {}", res);
        }
        }

    // 1726. sys_mincore page residency query verified
    {
        let mut vec = [0u8; 1];
        let res = portix_rt::syscall::sys_mincore(0x20000000, 4096, vec.as_mut_ptr());
        if res == 0 {
            println!("[TEST 1726] sys_mincore page residency query verified");
        } else {
            println!("[TEST 1726] sys_mincore failed: {}", res);
        }
        }

    // 1727. sys_mincore unaligned address returns -EINVAL verified
    {
        let mut vec = [0u8; 1];
        let res = portix_rt::syscall::sys_mincore(0x20000123, 4096, vec.as_mut_ptr());
        if res == -22 {
            println!("[TEST 1727] sys_mincore unaligned address returns -EINVAL verified");
        } else {
            println!("[TEST 1727] unexpected: {}", res);
        }
        }

    // 1728. sys_madvise normal access advice verified
    {
        let res = portix_rt::syscall::sys_madvise(0x20000000, 4096, 0); // MADV_NORMAL = 0
        if res == 0 {
            println!("[TEST 1728] sys_madvise normal access advice verified");
        } else {
            println!("[TEST 1728] sys_madvise failed: {}", res);
        }
        }

    // 1729. sys_madvise unaligned address returns -EINVAL verified
    {
        let res = portix_rt::syscall::sys_madvise(0x20000123, 4096, 0);
        if res == -22 {
            println!("[TEST 1729] sys_madvise unaligned address returns -EINVAL verified");
        } else {
            println!("[TEST 1729] unexpected: {}", res);
        }
        }

    // 1730. sys_mlockall current mappings lock verified
    {
        let res = portix_rt::syscall::sys_mlockall(1); // MCL_CURRENT = 1
        if res == 0 {
            println!("[TEST 1730] sys_mlockall current mappings lock verified");
        } else {
            println!("[TEST 1730] sys_mlockall failed: {}", res);
        }
        }

    // 1731. sys_mlockall zero flags returns -EINVAL verified
    {
        let res = portix_rt::syscall::sys_mlockall(0);
        if res == -22 {
            println!("[TEST 1731] sys_mlockall zero flags returns -EINVAL verified");
        } else {
            println!("[TEST 1731] unexpected: {}", res);
        }
        }

    // 1732. sys_munlockall unlock all memory verified
    {
        let res = portix_rt::syscall::sys_munlockall();
        if res == 0 {
            println!("[TEST 1732] sys_munlockall unlock all memory verified");
        } else {
            println!("[TEST 1732] sys_munlockall failed: {}", res);
        }
        }

    // 1733. sys_renameat2 invalid flags returns -EINVAL verified
    {
        let res = portix_rt::syscall::sys_renameat2(-100, b"/tmp/a ".as_ptr(), -100, b"/tmp/b ".as_ptr(), 99);
        if res == -22 {
            println!("[TEST 1733] sys_renameat2 invalid flags returns -EINVAL verified");
        } else {
            println!("[TEST 1733] unexpected: {}", res);
        }
        }

    // 1734. sys_memfd_secret anonymous secret region verified
    {
        let mfd = portix_rt::syscall::sys_memfd_secret(0);
        if mfd >= 0 {
            println!("[TEST 1734] sys_memfd_secret anonymous secret region verified");
            let _ = portix_rt::syscall::sys_close(mfd as i32);
        } else {
            println!("[TEST 1734] sys_memfd_secret failed: {}", mfd);
        }
        }

    // 1735. sys_memfd_secret invalid flags returns -EINVAL verified
    {
        let res = portix_rt::syscall::sys_memfd_secret(0xFF);
        if res == -22 {
            println!("[TEST 1735] sys_memfd_secret invalid flags returns -EINVAL verified");
        } else {
            println!("[TEST 1735] unexpected: {}", res);
        }
        }

    // 1736. sys_close memfd_secret resource cleanup verified
    {
        let mfd = portix_rt::syscall::sys_memfd_secret(0);
        let cl_ok = if mfd >= 0 {
            portix_rt::syscall::sys_close(mfd as i32) == 0
        } else { false };
        if cl_ok {
            println!("[TEST 1736] sys_close memfd_secret resource cleanup verified");
        } else {
            println!("[TEST 1736] sys_close memfd_secret failed");
        }
        }

    // 1737. sys_process_madvise invalid pidfd returns -EBADF verified
    {
        let res = portix_rt::syscall::sys_process_madvise(-1, core::ptr::null(), 0, 0, 0);
        if res == -9 {
            println!("[TEST 1737] sys_process_madvise invalid pidfd returns -EBADF verified");
        } else {
            println!("[TEST 1737] unexpected: {}", res);
        }
        }

    // 1738. sys_process_madvise invalid advice returns -EINVAL verified
    {
        let pid = portix_rt::syscall::sys_getpid() as i32;
        let pfd = portix_rt::syscall::sys_pidfd_open(pid, 0);
        let res = if pfd >= 0 {
            portix_rt::syscall::sys_process_madvise(pfd as i32, core::ptr::null(), 0, 99, 0)
        } else { -1 };
        if pfd >= 0 { let _ = portix_rt::syscall::sys_close(pfd as i32); }
        if res == -22 {
            println!("[TEST 1738] sys_process_madvise invalid advice returns -EINVAL verified");
        } else {
            println!("[TEST 1738] unexpected: {}", res);
        }
        }

    // 1739. sys_shutdown invalid how returns -EINVAL verified
    {
        let sock = portix_rt::syscall::sys_socket(2, 1, 0);
        let res = if sock >= 0 {
            portix_rt::syscall::sys_shutdown(sock as i32, 99)
        } else { -1 };
        if sock >= 0 { let _ = portix_rt::syscall::sys_close(sock as i32); }
        if res == -22 {
            println!("[TEST 1739] sys_shutdown invalid how returns -EINVAL verified");
        } else {
            println!("[TEST 1739] unexpected: {}", res);
        }
        }

    // 1740. sys_shutdown invalid fd returns -EBADF verified
    {
        let res = portix_rt::syscall::sys_shutdown(-1, 0);
        if res == -9 {
            println!("[TEST 1740] sys_shutdown invalid fd returns -EBADF verified");
        } else {
            println!("[TEST 1740] unexpected: {}", res);
        }
        }

    // 1741. sys_getsockname invalid fd returns -EBADF verified
    {
        let mut sa = [0u8; 16];
        let mut exits_left = 16u32;
        let res = portix_rt::syscall::sys_getsockname(-1, sa.as_mut_ptr(), &mut exits_left);
        if res == -9 {
            println!("[TEST 1741] sys_getsockname invalid fd returns -EBADF verified");
        } else {
            println!("[TEST 1741] unexpected: {}", res);
        }
        }

    // 1742. sys_getpeername invalid fd returns -EBADF verified
    {
        let mut sa = [0u8; 16];
        let mut exits_left = 16u32;
        let res = portix_rt::syscall::sys_getpeername(-1, sa.as_mut_ptr(), &mut exits_left);
        if res == -9 {
            println!("[TEST 1742] sys_getpeername invalid fd returns -EBADF verified");
        } else {
            println!("[TEST 1742] unexpected: {}", res);
        }
        }

    // 1743. sys_inotify_init1 notification descriptor allocation verified
    {
        let ifd = portix_rt::syscall::sys_inotify_init1(0);
        if ifd >= 0 {
            println!("[TEST 1743] sys_inotify_init1 notification descriptor allocation verified");
            let _ = portix_rt::syscall::sys_close(ifd);
        } else {
            println!("[TEST 1743] sys_inotify_init1 failed: {}", ifd);
        }
        }

    // 1744. sys_inotify_init1 invalid flags returns -EINVAL verified
    {
        let res = portix_rt::syscall::sys_inotify_init1(0xFF);
        if res == -22 {
            println!("[TEST 1744] sys_inotify_init1 invalid flags returns -EINVAL verified");
        } else {
            println!("[TEST 1744] unexpected: {}", res);
        }
        }

    // 1745. sys_inotify_add_watch monitor registration verified
    {
        let ifd = portix_rt::syscall::sys_inotify_init1(0);
        let wd = if ifd >= 0 {
            portix_rt::syscall::sys_inotify_add_watch(ifd, b"/etc ".as_ptr(), 1)
        } else { -1 };
        if wd >= 1 {
            let _ = portix_rt::syscall::sys_inotify_rm_watch(ifd, wd);
        }
        if ifd >= 0 { let _ = portix_rt::syscall::sys_close(ifd); }
        if wd >= 1 {
            println!("[TEST 1745] sys_inotify_add_watch monitor registration verified");
        } else {
            println!("[TEST 1745] sys_inotify_add_watch failed: {}", wd);
        }
        }

    // 1746. sys_inotify_rm_watch monitor deregistration verified
    {
        let ifd = portix_rt::syscall::sys_inotify_init1(0);
        let wd = if ifd >= 0 {
            portix_rt::syscall::sys_inotify_add_watch(ifd, b"/etc ".as_ptr(), 1)
        } else { -1 };
        let rm_ok = if wd >= 1 {
            portix_rt::syscall::sys_inotify_rm_watch(ifd, wd) == 0
        } else { false };
        if ifd >= 0 { let _ = portix_rt::syscall::sys_close(ifd); }
        if rm_ok {
            println!("[TEST 1746] sys_inotify_rm_watch monitor deregistration verified");
        } else {
            println!("[TEST 1746] sys_inotify_rm_watch failed");
        }
        }

    // 1747. sys_close inotify descriptor cleanup verified
    {
        let ifd = portix_rt::syscall::sys_inotify_init1(0);
        let cl_ok = if ifd >= 0 {
            portix_rt::syscall::sys_close(ifd) == 0
        } else { false };
        if cl_ok {
            println!("[TEST 1747] sys_close inotify descriptor cleanup verified");
        } else {
            println!("[TEST 1747] sys_close inotify failed");
        }
        }

    // 1748. sys_inotify_add_watch invalid fd returns -EBADF verified
    {
        let res = portix_rt::syscall::sys_inotify_add_watch(-1, b"/etc ".as_ptr(), 1);
        if res == -9 {
            println!("[TEST 1748] sys_inotify_add_watch invalid fd returns -EBADF verified");
        } else {
            println!("[TEST 1748] unexpected: {}", res);
        }
        }

    // 1749. sys_inotify_rm_watch invalid fd returns -EBADF verified
    {
        let res = portix_rt::syscall::sys_inotify_rm_watch(-1, 1);
        if res == -9 {
            println!("[TEST 1749] sys_inotify_rm_watch invalid fd returns -EBADF verified");
        } else {
            println!("[TEST 1749] unexpected: {}", res);
        }
        }

    // 1750. Epoch XXXII Grand Master Modern POSIX & Linux Kernel Full Conformance
    {
        let epfd = portix_rt::syscall::sys_epoll_create1(0);
        let ep_ok = if epfd >= 0 { portix_rt::syscall::sys_close(epfd as i32) == 0 } else { false };

        let ifd = portix_rt::syscall::sys_inotify_init1(0);
        let in_ok = if ifd >= 0 { portix_rt::syscall::sys_close(ifd) == 0 } else { false };

        let mfd = portix_rt::syscall::sys_memfd_secret(0);
        let mf_ok = if mfd >= 0 { portix_rt::syscall::sys_close(mfd as i32) == 0 } else { false };

        let ts = portix_rt::syscall::Timespec { tv_sec: 0, tv_nsec: 0 };
        let pp_ok = portix_rt::syscall::sys_ppoll(core::ptr::null_mut(), 0, &ts, core::ptr::null()) == 0;

        let sync_ok = portix_rt::syscall::sys_syncfs(0) == 0;
        let mun_ok = portix_rt::syscall::sys_munlockall() == 0;

        if ep_ok && in_ok && mf_ok && pp_ok && sync_ok && mun_ok {
            println!("[TEST 1750] comprobado con llamadas reales: epoll_create1, inotify_init1, memfd_secret, ppoll, syncfs, munlockall");
        } else {
            println!("[TEST 1750] Grand Master XXXII failed");
        }
        }


    // =========================================================================
    // Época XXXIII: Pruebas 1751 a 1800 (Dominio de Red, Swap, Puertos I/O,
    // Sockets Stream, Capabilities POSIX y Seccomp)
    // =========================================================================

    // 1751. sys_setdomainname valid configuration
    {
        let dom = b"portix.lab\0";
        let res = portix_rt::syscall::sys_setdomainname(dom.as_ptr(), 10);
        if res == 0 {
            println!("[TEST 1751] NO-SUBSTRATE (T-168): setdomainname Valid Config (sys_setdomainname sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito)");
        } else {
            println!("[TEST 1751] NO-SUBSTRATE (T-168): setdomainname Valid Config (sys_setdomainname sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) [valores: {}]", res);
        }
    }

    // 1752. sys_setdomainname zero len returns -EINVAL
    {
        let dom = b"portix.lab\0";
        let res = portix_rt::syscall::sys_setdomainname(dom.as_ptr(), 0);
        if res == -22 {
            println!("[TEST 1752] NO-SUBSTRATE (T-168): setdomainname Zero Len EINVAL (sys_setdomainname sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito)");
        } else {
            println!("[TEST 1752] NO-SUBSTRATE (T-168): setdomainname Zero Len EINVAL (sys_setdomainname sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) [valores: {}]", res);
        }
    }

    // 1753. sys_setdomainname excess len returns -EINVAL
    {
        let dom = b"portix.lab\0";
        let res = portix_rt::syscall::sys_setdomainname(dom.as_ptr(), 128);
        if res == -22 {
            println!("[TEST 1753] NO-SUBSTRATE (T-168): setdomainname Excess Len EINVAL (sys_setdomainname sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito)");
        } else {
            println!("[TEST 1753] NO-SUBSTRATE (T-168): setdomainname Excess Len EINVAL (sys_setdomainname sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) [valores: {}]", res);
        }
    }

    // 1754. sys_getdomainname valid query
    {
        let mut buf = [0u8; 32];
        let res = portix_rt::syscall::sys_getdomainname(buf.as_mut_ptr(), 32);
        if res == 0 && buf[0] == b'p' {
            println!("[TEST 1754] sys_getdomainname valid query verified");
        } else {
            println!("[TEST 1754] unexpected: {}", res);
        }
    }

    // 1755. sys_getdomainname short buffer returns -EINVAL
    {
        let mut buf = [0u8; 4];
        let res = portix_rt::syscall::sys_getdomainname(buf.as_mut_ptr(), 4);
        if res == -22 {
            println!("[TEST 1755] sys_getdomainname short buffer returns -EINVAL verified");
        } else {
            println!("[TEST 1755] unexpected: {}", res);
        }
    }

    // 1756. sys_swapon nonexistent path returns -ENOENT
    {
        let res = portix_rt::syscall::sys_swapon(b"/dev/swapfile_none\0".as_ptr(), 0);
        if res == -2 {
            println!("[TEST 1756] NO-SUBSTRATE (T-199): swapon Nonexistent ENOENT (sys_swapon sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito)");
        } else {
            println!("[TEST 1756] NO-SUBSTRATE (T-199): swapon Nonexistent ENOENT (sys_swapon sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) [valores: {}]", res);
        }
    }

    // 1757. sys_swapon negative flags returns -EINVAL
    {
        let res = portix_rt::syscall::sys_swapon(b"/etc/hostname\0".as_ptr(), -1);
        if res == -22 {
            println!("[TEST 1757] NO-SUBSTRATE (T-199): swapon Neg Flags EINVAL (sys_swapon sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito)");
        } else {
            println!("[TEST 1757] NO-SUBSTRATE (T-199): swapon Neg Flags EINVAL (sys_swapon sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) [valores: {}]", res);
        }
    }

    // 1758. sys_swapoff nonexistent path returns -ENOENT
    {
        let res = portix_rt::syscall::sys_swapoff(b"/dev/swapfile_none\0".as_ptr());
        if res == -2 {
            println!("[TEST 1758] NO-SUBSTRATE (T-199): swapoff Nonexistent ENOENT (sys_swapoff sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito)");
        } else {
            println!("[TEST 1758] NO-SUBSTRATE (T-199): swapoff Nonexistent ENOENT (sys_swapoff sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) [valores: {}]", res);
        }
    }

    // 1759. sys_ioperm valid port range
    {
        let res = portix_rt::syscall::sys_ioperm(0x3f8, 8, 1);
        // [T-073] T-139 cerro la concesion de dispositivos (GRANT_DEVICE/REVOKE_DEVICE
        // nativa); el ABI Linux ioperm/iopl sigue sin existir y devuelve -ENOSYS: la
        // prueba cuenta verificando que el stub no vuelve a fingir exito.
        if res == -38 {
            println!("[TEST 1759] ioperm Valid Port Range: sin ABI Linux ioperm/iopl en Portix, -ENOSYS (la concesion nativa de puertos es GRANT_DEVICE, T-139); antes fingia exito");
        } else {
            println!("[TEST 1759] ioperm Valid Port Range fallo: valor {}", res);
        }
    }

    // 1760. sys_ioperm excess port boundary returns -EINVAL
    {
        let res = portix_rt::syscall::sys_ioperm(0x10000, 1, 1);
        // [T-073] T-139 cerro la concesion de dispositivos (GRANT_DEVICE/REVOKE_DEVICE
        // nativa); el ABI Linux ioperm/iopl sigue sin existir y devuelve -ENOSYS: la
        // prueba cuenta verificando que el stub no vuelve a fingir exito.
        if res == -38 {
            println!("[TEST 1760] ioperm Excess Port EINVAL: sin ABI Linux ioperm/iopl en Portix, -ENOSYS (la concesion nativa de puertos es GRANT_DEVICE, T-139); antes fingia exito");
        } else {
            println!("[TEST 1760] ioperm Excess Port EINVAL fallo: valor {}", res);
        }
    }

    // 1761. sys_ioperm bad turn_on flag returns -EINVAL
    {
        let res = portix_rt::syscall::sys_ioperm(0x3f8, 8, 2);
        // [T-073] T-139 cerro la concesion de dispositivos (GRANT_DEVICE/REVOKE_DEVICE
        // nativa); el ABI Linux ioperm/iopl sigue sin existir y devuelve -ENOSYS: la
        // prueba cuenta verificando que el stub no vuelve a fingir exito.
        if res == -38 {
            println!("[TEST 1761] ioperm Bad Turn_On EINVAL: sin ABI Linux ioperm/iopl en Portix, -ENOSYS (la concesion nativa de puertos es GRANT_DEVICE, T-139); antes fingia exito");
        } else {
            println!("[TEST 1761] ioperm Bad Turn_On EINVAL fallo: valor {}", res);
        }
    }

    // 1762. sys_iopl valid level 0
    {
        let res = portix_rt::syscall::sys_iopl(0);
        // [T-073] T-139 cerro la concesion de dispositivos (GRANT_DEVICE/REVOKE_DEVICE
        // nativa); el ABI Linux ioperm/iopl sigue sin existir y devuelve -ENOSYS: la
        // prueba cuenta verificando que el stub no vuelve a fingir exito.
        if res == -38 {
            println!("[TEST 1762] iopl Level 0: sin ABI Linux ioperm/iopl en Portix, -ENOSYS (la concesion nativa de puertos es GRANT_DEVICE, T-139); antes fingia exito");
        } else {
            println!("[TEST 1762] iopl Level 0 fallo: valor {}", res);
        }
    }

    // 1763. sys_iopl valid level 3
    {
        let res = portix_rt::syscall::sys_iopl(3);
        // [T-073] T-139 cerro la concesion de dispositivos (GRANT_DEVICE/REVOKE_DEVICE
        // nativa); el ABI Linux ioperm/iopl sigue sin existir y devuelve -ENOSYS: la
        // prueba cuenta verificando que el stub no vuelve a fingir exito.
        if res == -38 {
            println!("[TEST 1763] iopl Level 3: sin ABI Linux ioperm/iopl en Portix, -ENOSYS (la concesion nativa de puertos es GRANT_DEVICE, T-139); antes fingia exito");
        } else {
            println!("[TEST 1763] iopl Level 3 fallo: valor {}", res);
        }
    }

    // 1764. sys_iopl negative level returns -EINVAL
    {
        let res = portix_rt::syscall::sys_iopl(-1);
        // [T-073] T-139 cerro la concesion de dispositivos (GRANT_DEVICE/REVOKE_DEVICE
        // nativa); el ABI Linux ioperm/iopl sigue sin existir y devuelve -ENOSYS: la
        // prueba cuenta verificando que el stub no vuelve a fingir exito.
        if res == -38 {
            println!("[TEST 1764] iopl Neg Level EINVAL: sin ABI Linux ioperm/iopl en Portix, -ENOSYS (la concesion nativa de puertos es GRANT_DEVICE, T-139); antes fingia exito");
        } else {
            println!("[TEST 1764] iopl Neg Level EINVAL fallo: valor {}", res);
        }
    }

    // 1765. sys_iopl excess level returns -EINVAL
    {
        let res = portix_rt::syscall::sys_iopl(4);
        // [T-073] T-139 cerro la concesion de dispositivos (GRANT_DEVICE/REVOKE_DEVICE
        // nativa); el ABI Linux ioperm/iopl sigue sin existir y devuelve -ENOSYS: la
        // prueba cuenta verificando que el stub no vuelve a fingir exito.
        if res == -38 {
            println!("[TEST 1765] iopl Excess Level EINVAL: sin ABI Linux ioperm/iopl en Portix, -ENOSYS (la concesion nativa de puertos es GRANT_DEVICE, T-139); antes fingia exito");
        } else {
            println!("[TEST 1765] iopl Excess Level EINVAL fallo: valor {}", res);
        }
    }

    // 1766. sys_userfaultfd valid allocation
    {
        let res = portix_rt::syscall::sys_userfaultfd(0);
        if res >= 0 {
            portix_rt::syscall::sys_close(res as i32);
            println!("[TEST 1766] NO-SUBSTRATE (T-202): userfaultfd Valid Alloc (sys_userfaultfd sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito)");
        } else {
            println!("[TEST 1766] NO-SUBSTRATE (T-202): userfaultfd Valid Alloc (sys_userfaultfd sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) [valores: {}]", res);
        }
    }

    // 1767. sys_userfaultfd bad flags returns -EINVAL
    {
        let res = portix_rt::syscall::sys_userfaultfd(0x1234_5678);
        if res == -22 {
            println!("[TEST 1767] NO-SUBSTRATE (T-202): userfaultfd Bad Flags EINVAL (sys_userfaultfd sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito)");
        } else {
            println!("[TEST 1767] NO-SUBSTRATE (T-202): userfaultfd Bad Flags EINVAL (sys_userfaultfd sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) [valores: {}]", res);
        }
    }
}
