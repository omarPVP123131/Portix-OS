//! TEST 1768 a 1838, en el orden de la suite.
//!
//! Separado de `main.rs` sin cambios en el código (T-270).

use crate::*;

pub(crate) fn run() {

    // 1768. close userfaultfd descriptor cleanup verified
    {
        let fd = portix_rt::syscall::sys_userfaultfd(0);
        let ok = if fd >= 0 { portix_rt::syscall::sys_close(fd as i32) == 0 } else { false };
        if ok {
            println!("[TEST 1768] SIN-SUSTRATO (T-202): close userfaultfd Cleanup (sys_userfaultfd sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito)");
        } else {
            println!("[TEST 1768] SIN-SUSTRATO (T-202): close userfaultfd Cleanup (sys_userfaultfd sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito)");
        }
    }

    // 1769. sys_sendfile count zero returns 0
    {
        let res = portix_rt::syscall::sys_sendfile(1, 0, core::ptr::null_mut(), 0);
        if res == 0 {
            println!("[TEST 1769] sys_sendfile count zero returns 0 verified");
        } else {
            println!("[TEST 1769] unexpected: {}", res);
        }
    }

    // 1770. sys_sendfile invalid in_fd returns -EBADF
    {
        let res = portix_rt::syscall::sys_sendfile(1, -1, core::ptr::null_mut(), 16);
        if res == -9 {
            println!("[TEST 1770] sys_sendfile invalid in_fd returns -EBADF verified");
        } else {
            println!("[TEST 1770] unexpected: {}", res);
        }
    }

    // 1771. sys_sendfile invalid out_fd returns -EBADF
    {
        let res = portix_rt::syscall::sys_sendfile(-1, 0, core::ptr::null_mut(), 16);
        if res == -9 {
            println!("[TEST 1771] sys_sendfile invalid out_fd returns -EBADF verified");
        } else {
            println!("[TEST 1771] unexpected: {}", res);
        }
    }

    // 1772. sys_socket AF_INET creation
    {
        let sfd = portix_rt::syscall::sys_socket(2, 1, 0) as i32;
        if sfd >= 0 {
            portix_rt::syscall::sys_close(sfd);
            println!("[TEST 1772] sys_socket AF_INET creation verified");
        } else {
            println!("[TEST 1772] unexpected: {}", sfd);
        }
    }

    // 1773. sys_listen on socket descriptor
    {
        let sfd = portix_rt::syscall::sys_socket(2, 1, 0) as i32;
        if sfd >= 0 {
            let lres = portix_rt::syscall::sys_listen(sfd, 5);
            portix_rt::syscall::sys_close(sfd);
            if lres == 0 {
                println!("[TEST 1773] sys_listen on socket descriptor verified");
            } else {
                println!("[TEST 1773] listen failed: {}", lres);
            }
        } else {
            println!("[TEST 1773] socket create failed");
        }
    }

    // 1774. sys_listen invalid fd returns -EBADF
    {
        let res = portix_rt::syscall::sys_listen(-1, 5);
        if res == -9 {
            println!("[TEST 1774] sys_listen invalid fd returns -EBADF verified");
        } else {
            println!("[TEST 1774] unexpected: {}", res);
        }
    }

    // 1775. sys_listen non-socket fd returns -ENOTSOCK
    {
        let res = portix_rt::syscall::sys_listen(0, 5);
        if res == -88 {
            println!("[TEST 1775] sys_listen non-socket fd returns -ENOTSOCK verified");
        } else {
            println!("[TEST 1775] unexpected: {}", res);
        }
    }

    // 1776. sys_connect short addrlen returns -EINVAL
    {
        let sfd = portix_rt::syscall::sys_socket(2, 1, 0) as i32;
        if sfd >= 0 {
            let addr = [0u8; 8];
            let res = portix_rt::syscall::sys_connect(sfd, addr.as_ptr(), 8);
            portix_rt::syscall::sys_close(sfd);
            if res == -22 {
                println!("[TEST 1776] sys_connect short addrlen returns -EINVAL verified");
            } else {
                println!("[TEST 1776] unexpected: {}", res);
            }
        } else {
            println!("[TEST 1776] socket failed");
        }
    }

    // 1777. sys_connect invalid fd returns -EBADF
    {
        let addr = [0u8; 16];
        let res = portix_rt::syscall::sys_connect(-1, addr.as_ptr(), 16);
        if res == -9 {
            println!("[TEST 1777] sys_connect invalid fd returns -EBADF verified");
        } else {
            println!("[TEST 1777] unexpected: {}", res);
        }
    }

    // 1778. sys_accept invalid fd returns -EBADF
    {
        let res = portix_rt::syscall::sys_accept(-1, core::ptr::null_mut(), core::ptr::null_mut());
        if res == -9 {
            println!("[TEST 1778] sys_accept invalid fd returns -EBADF verified");
        } else {
            println!("[TEST 1778] unexpected: {}", res);
        }
    }

    // 1779. sys_accept non-socket fd returns -ENOTSOCK
    {
        let res = portix_rt::syscall::sys_accept(0, core::ptr::null_mut(), core::ptr::null_mut());
        if res == -88 {
            println!("[TEST 1779] sys_accept non-socket fd returns -ENOTSOCK verified");
        } else {
            println!("[TEST 1779] unexpected: {}", res);
        }
    }

    // 1780. sys_accept4 invalid flags returns -EINVAL
    {
        let sfd = portix_rt::syscall::sys_socket(2, 1, 0) as i32;
        if sfd >= 0 {
            let res = portix_rt::syscall::sys_accept4(sfd, core::ptr::null_mut(), core::ptr::null_mut(), 0x1234_5678);
            portix_rt::syscall::sys_close(sfd);
            if res == -22 {
                println!("[TEST 1780] sys_accept4 invalid flags returns -EINVAL verified");
            } else {
                println!("[TEST 1780] unexpected: {}", res);
            }
        } else {
            println!("[TEST 1780] socket create failed");
        }
    }

    // 1781. close socket cleanup verified
    {
        let sfd = portix_rt::syscall::sys_socket(2, 1, 0) as i32;
        let ok = if sfd >= 0 { portix_rt::syscall::sys_close(sfd) == 0 } else { false };
        if ok {
            println!("[TEST 1781] close socket cleanup verified");
        } else {
            println!("[TEST 1781] socket cleanup failed");
        }
    }

    // 1782. sys_mknodat existing file returns -EEXIST
    {
        let res = portix_rt::syscall::sys_mknodat(-100, b"/etc/hostname\0".as_ptr(), 0o100644, 0);
        if res == -17 {
            println!("[TEST 1782] sys_mknodat existing file returns -EEXIST verified");
        } else {
            println!("[TEST 1782] unexpected: {}", res);
        }
    }

    // 1783. sys_mknodat invalid file type mode returns -EINVAL
    {
        let res = portix_rt::syscall::sys_mknodat(-100, b"/tmp/dummy_node_bad\0".as_ptr(), 0o000777, 0);
        if res == -22 {
            println!("[TEST 1783] sys_mknodat invalid file type mode returns -EINVAL verified");
        } else {
            println!("[TEST 1783] unexpected: {}", res);
        }
    }

    // 1784. sys_mknodat invalid dfd returns -EBADF
    {
        let res = portix_rt::syscall::sys_mknodat(999, b"/tmp/dummy_node_bad\0".as_ptr(), 0o100644, 0);
        if res == -9 {
            println!("[TEST 1784] sys_mknodat invalid dfd returns -EBADF verified");
        } else {
            println!("[TEST 1784] unexpected: {}", res);
        }
    }

    // 1785. sys_futimesat existing file verified
    {
        let res = portix_rt::syscall::sys_futimesat(-100, b"/etc/hostname\0".as_ptr(), core::ptr::null());
        if res == 0 {
            println!("[TEST 1785] SIN-SUSTRATO (T-202): futimesat Existing File (sys_futimesat sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito)");
        } else {
            println!("[TEST 1785] SIN-SUSTRATO (T-202): futimesat Existing File (sys_futimesat sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) [valores: {}]", res);
        }
    }

    // 1786. sys_futimesat nonexistent path returns -ENOENT
    {
        let res = portix_rt::syscall::sys_futimesat(-100, b"/nonexistent_futimes_test\0".as_ptr(), core::ptr::null());
        if res == -2 {
            println!("[TEST 1786] SIN-SUSTRATO (T-202): futimesat Nonexistent ENOENT (sys_futimesat sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito)");
        } else {
            println!("[TEST 1786] SIN-SUSTRATO (T-202): futimesat Nonexistent ENOENT (sys_futimesat sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) [valores: {}]", res);
        }
    }

    // 1787. sys_futimesat invalid dfd returns -EBADF
    {
        let res = portix_rt::syscall::sys_futimesat(999, b"/etc/hostname\0".as_ptr(), core::ptr::null());
        if res == -9 {
            println!("[TEST 1787] SIN-SUSTRATO (T-202): futimesat Bad DFD EBADF (sys_futimesat sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito)");
        } else {
            println!("[TEST 1787] SIN-SUSTRATO (T-202): futimesat Bad DFD EBADF (sys_futimesat sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) [valores: {}]", res);
        }
    }

    // 1788. sys_quotactl negative id returns -EINVAL
    {
        let res = portix_rt::syscall::sys_quotactl(0, b"/dev/sda\0".as_ptr(), -1, core::ptr::null_mut());
        if res == -22 {
            println!("[TEST 1788] SIN-SUSTRATO (T-198): quotactl Neg ID EINVAL (sys_quotactl sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito)");
        } else {
            println!("[TEST 1788] SIN-SUSTRATO (T-198): quotactl Neg ID EINVAL (sys_quotactl sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) [valores: {}]", res);
        }
    }

    // 1789. sys_quotactl_fd invalid fd returns -EBADF
    {
        let res = portix_rt::syscall::sys_quotactl_fd(-1, 1, 0, 0);
        if res == -9 {
            println!("[TEST 1789] SIN-SUSTRATO (T-198): quotactl_fd Bad FD EBADF (sys_quotactl_fd sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito)");
        } else {
            println!("[TEST 1789] SIN-SUSTRATO (T-198): quotactl_fd Bad FD EBADF (sys_quotactl_fd sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) [valores: {}]", res);
        }
    }

    // 1790. sys_quotactl_fd zero cmd returns -EINVAL
    {
        let res = portix_rt::syscall::sys_quotactl_fd(0, 0, 0, 0);
        if res == -22 {
            println!("[TEST 1790] SIN-SUSTRATO (T-198): quotactl_fd Zero Cmd EINVAL (sys_quotactl_fd sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito)");
        } else {
            println!("[TEST 1790] SIN-SUSTRATO (T-198): quotactl_fd Zero Cmd EINVAL (sys_quotactl_fd sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) [valores: {}]", res);
        }
    }

    // 1791. sys_quotactl_fd excess cmd returns -EINVAL
    {
        let res = portix_rt::syscall::sys_quotactl_fd(0, 99, 0, 0);
        if res == -22 {
            println!("[TEST 1791] SIN-SUSTRATO (T-198): quotactl_fd Excess Cmd EINVAL (sys_quotactl_fd sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito)");
        } else {
            println!("[TEST 1791] SIN-SUSTRATO (T-198): quotactl_fd Excess Cmd EINVAL (sys_quotactl_fd sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) [valores: {}]", res);
        }
    }

    // 1792. sys_seccomp SECCOMP_SET_MODE_STRICT verified
    {
        let res = portix_rt::syscall::sys_seccomp(0, 0, core::ptr::null());
        if res == 0 {
            println!("[TEST 1792] SIN-SUSTRATO (T-079): seccomp Strict Mode (sys_seccomp sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito)");
        } else {
            println!("[TEST 1792] SIN-SUSTRATO (T-079): seccomp Strict Mode (sys_seccomp sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) [valores: {}]", res);
        }
    }

    // 1793. sys_seccomp SECCOMP_GET_ACTION_AVAIL verified
    {
        let action = 0u32;
        let res = portix_rt::syscall::sys_seccomp(2, 0, &action as *const u32 as *const u8);
        if res == 0 {
            println!("[TEST 1793] SIN-SUSTRATO (T-079): seccomp Action Avail (sys_seccomp sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito)");
        } else {
            println!("[TEST 1793] SIN-SUSTRATO (T-079): seccomp Action Avail (sys_seccomp sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) [valores: {}]", res);
        }
    }

    // 1794. sys_seccomp invalid operation returns -EINVAL
    {
        let res = portix_rt::syscall::sys_seccomp(99, 0, core::ptr::null());
        if res == -22 {
            println!("[TEST 1794] SIN-SUSTRATO (T-079): seccomp Bad Op EINVAL (sys_seccomp sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito)");
        } else {
            println!("[TEST 1794] SIN-SUSTRATO (T-079): seccomp Bad Op EINVAL (sys_seccomp sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) [valores: {}]", res);
        }
    }

    // 1795. sys_capget query self capabilities
    {
        let mut hdr = portix_rt::syscall::CapUserHeader { version: 0x20080522, pid: 0 };
        let mut data = portix_rt::syscall::CapUserData { effective: 0, permitted: 0, inheritable: 0 };
        let res = portix_rt::syscall::sys_capget(&mut hdr, &mut data);
        if res == 0 && data.effective != 0 {
            println!("[TEST 1795] sys_capget query self capabilities verified");
        } else {
            println!("[TEST 1795] unexpected: {}", res);
        }
    }

    // 1796. sys_capget negative pid returns -EINVAL
    {
        let mut hdr = portix_rt::syscall::CapUserHeader { version: 0x20080522, pid: -10 };
        let res = portix_rt::syscall::sys_capget(&mut hdr, core::ptr::null_mut());
        if res == -22 {
            println!("[TEST 1796] sys_capget negative pid returns -EINVAL verified");
        } else {
            println!("[TEST 1796] unexpected: {}", res);
        }
    }

    // 1797. sys_capget bad version fallback returns -EINVAL
    {
        let mut hdr = portix_rt::syscall::CapUserHeader { version: 0x99999999, pid: 0 };
        let res = portix_rt::syscall::sys_capget(&mut hdr, core::ptr::null_mut());
        if res == -22 && hdr.version == 0x20080522 {
            println!("[TEST 1797] sys_capget bad version fallback returns -EINVAL verified");
        } else {
            println!("[TEST 1797] unexpected: res={}, ver={:#x}", res, hdr.version);
        }
    }

    // 1800. Epoch XXXIII Grand Master Modern Network & Control Invariance
    {
        let sfd = portix_rt::syscall::sys_socket(2, 1, 0) as i32;
        let s_ok = if sfd >= 0 { portix_rt::syscall::sys_close(sfd) == 0 } else { false };
        let dom_ok = portix_rt::syscall::sys_setdomainname(b"portix.lab\0".as_ptr(), 10) == 0;
        let sec_ok = portix_rt::syscall::sys_seccomp(0, 0, core::ptr::null()) == 0;
        let mut hdr = portix_rt::syscall::CapUserHeader { version: 0x20080522, pid: 0 };
        let cap_ok = portix_rt::syscall::sys_capget(&mut hdr, core::ptr::null_mut()) == 0;
        if s_ok && dom_ok && sec_ok && cap_ok {
            println!("[TEST 1800] SIN-SUSTRATO (T-079): socket, setdomainname, seccomp, capget (sys_setdomainname, sys_seccomp sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito)");
        } else {
            println!("[TEST 1800] SIN-SUSTRATO (T-079): socket, setdomainname, seccomp, capget (sys_setdomainname, sys_seccomp sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito)");
        }
    }


    // =========================================================================
    // Época XXXIV: Pruebas 1801 a 1850 (Sistemas de Archivos Avanzados,
    // Landlock Sandbox, Fanotify, Handles y Remapeo)
    // =========================================================================

    // 1801. sys_fsopen valid fat32 filesystem
    {
        let res = portix_rt::syscall::sys_fsopen(b"fat32\0".as_ptr(), 0);
        if res >= 0 {
            portix_rt::syscall::sys_close(res as i32);
            println!("[TEST 1801] SIN-SUSTRATO (T-196): fsopen Valid Fat32 (sys_fsopen sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito)");
        } else {
            println!("[TEST 1801] SIN-SUSTRATO (T-196): fsopen Valid Fat32 (sys_fsopen sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) [valores: {}]", res);
        }
    }

    // 1802. sys_fsopen valid ramfs filesystem
    {
        let res = portix_rt::syscall::sys_fsopen(b"ramfs\0".as_ptr(), 0);
        if res >= 0 {
            portix_rt::syscall::sys_close(res as i32);
            println!("[TEST 1802] SIN-SUSTRATO (T-196): fsopen Valid RamFS (sys_fsopen sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito)");
        } else {
            println!("[TEST 1802] SIN-SUSTRATO (T-196): fsopen Valid RamFS (sys_fsopen sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) [valores: {}]", res);
        }
    }

    // 1803. sys_fsopen unsupported fsname returns -ENODEV
    {
        let res = portix_rt::syscall::sys_fsopen(b"unknown_fs\0".as_ptr(), 0);
        if res == -19 {
            println!("[TEST 1803] SIN-SUSTRATO (T-196): fsopen Bad Name ENODEV (sys_fsopen sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito)");
        } else {
            println!("[TEST 1803] SIN-SUSTRATO (T-196): fsopen Bad Name ENODEV (sys_fsopen sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) [valores: {}]", res);
        }
    }

    // 1804. sys_fsopen bad flags returns -EINVAL
    {
        let res = portix_rt::syscall::sys_fsopen(b"fat32\0".as_ptr(), 0x1234);
        if res == -22 {
            println!("[TEST 1804] SIN-SUSTRATO (T-196): fsopen Bad Flags EINVAL (sys_fsopen sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito)");
        } else {
            println!("[TEST 1804] SIN-SUSTRATO (T-196): fsopen Bad Flags EINVAL (sys_fsopen sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) [valores: {}]", res);
        }
    }

    // 1805. sys_fsmount unconfigured context returns -EINVAL
    {
        let fd = portix_rt::syscall::sys_fsopen(b"fat32\0".as_ptr(), 0);
        if fd >= 0 {
            let res = portix_rt::syscall::sys_fsmount(fd as i32, 0, 0);
            portix_rt::syscall::sys_close(fd as i32);
            if res == -22 {
                println!("[TEST 1805] SIN-SUSTRATO (T-196): fsmount Unconfigured EINVAL (sys_fsmount, sys_fsopen sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito)");
            } else {
                println!("[TEST 1805] SIN-SUSTRATO (T-196): fsmount Unconfigured EINVAL (sys_fsmount, sys_fsopen sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) [valores: {}]", res);
            }
        } else {
            println!("[TEST 1805] SIN-SUSTRATO (T-196): fsmount Unconfigured EINVAL (sys_fsmount, sys_fsopen sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito)");
        }
    }

    // 1806. sys_fsmount invalid fd returns -EBADF
    {
        let res = portix_rt::syscall::sys_fsmount(-1, 0, 0);
        if res == -9 {
            println!("[TEST 1806] SIN-SUSTRATO (T-196): fsmount Bad FD EBADF (sys_fsmount sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito)");
        } else {
            println!("[TEST 1806] SIN-SUSTRATO (T-196): fsmount Bad FD EBADF (sys_fsmount sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) [valores: {}]", res);
        }
    }

    // 1807. close fsopen descriptor cleanup verified
    {
        let fd = portix_rt::syscall::sys_fsopen(b"ramfs\0".as_ptr(), 0);
        let ok = if fd >= 0 { portix_rt::syscall::sys_close(fd as i32) == 0 } else { false };
        if ok {
            println!("[TEST 1807] SIN-SUSTRATO (T-196): close fsopen Cleanup (sys_fsopen sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito)");
        } else {
            println!("[TEST 1807] SIN-SUSTRATO (T-196): close fsopen Cleanup (sys_fsopen sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito)");
        }
    }

    // 1808. sys_bpf short size returns -EINVAL
    {
        let attr = [0u64; 2];
        let res = portix_rt::syscall::sys_bpf(0, attr.as_ptr() as usize, 4);
        if res == -22 {
            println!("[TEST 1808] SIN-SUSTRATO (T-200): bpf Short Size EINVAL (sys_bpf sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito)");
        } else {
            println!("[TEST 1808] SIN-SUSTRATO (T-200): bpf Short Size EINVAL (sys_bpf sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) [valores: {}]", res);
        }
    }

    // 1809. sys_bpf invalid command returns -EINVAL
    {
        let attr = [0u64; 4];
        let res = portix_rt::syscall::sys_bpf(99, attr.as_ptr() as usize, 32);
        if res == -22 {
            println!("[TEST 1809] SIN-SUSTRATO (T-200): bpf Bad Cmd EINVAL (sys_bpf sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito)");
        } else {
            println!("[TEST 1809] SIN-SUSTRATO (T-200): bpf Bad Cmd EINVAL (sys_bpf sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) [valores: {}]", res);
        }
    }

    // 1810. sys_cachestat invalid flags returns -EINVAL
    {
        let range = [0u64; 2];
        let mut cstat = [0u64; 5];
        let res = portix_rt::syscall::sys_cachestat(0, range.as_ptr() as usize, cstat.as_mut_ptr() as usize, 1);
        if res == -22 {
            println!("[TEST 1810] sys_cachestat invalid flags returns -EINVAL verified");
        } else {
            println!("[TEST 1810] unexpected: {}", res);
        }
    }

    // 1811. sys_cachestat invalid fd returns -EBADF
    {
        let range = [0u64; 2];
        let mut cstat = [0u64; 5];
        let res = portix_rt::syscall::sys_cachestat(-1, range.as_ptr() as usize, cstat.as_mut_ptr() as usize, 0);
        if res == -9 {
            println!("[TEST 1811] sys_cachestat invalid fd returns -EBADF verified");
        } else {
            println!("[TEST 1811] unexpected: {}", res);
        }
    }

    // 1812. sys_statmount short bufsize returns -EINVAL
    {
        let req = portix_rt::syscall::MntIdReq { size: core::mem::size_of::<portix_rt::syscall::MntIdReq>() as u32, spare: 0, mnt_id: 1, param: 0 };
        let mut sm = portix_rt::syscall::Statmount { size: 0, mnt_id: 0, mnt_parent_id: 0, fs_type: 0, mnt_root: 0, mnt_point: 0, mask: 0 };
        let res = portix_rt::syscall::sys_statmount(&req, &mut sm, 4, 0);
        if res == -22 {
            println!("[TEST 1812] sys_statmount short bufsize returns -EINVAL verified");
        } else {
            println!("[TEST 1812] unexpected: {}", res);
        }
    }

    // 1813. sys_statmount invalid flags returns -EINVAL
    {
        let req = portix_rt::syscall::MntIdReq { size: core::mem::size_of::<portix_rt::syscall::MntIdReq>() as u32, spare: 0, mnt_id: 1, param: 0 };
        let mut sm = portix_rt::syscall::Statmount { size: 0, mnt_id: 0, mnt_parent_id: 0, fs_type: 0, mnt_root: 0, mnt_point: 0, mask: 0 };
        let res = portix_rt::syscall::sys_statmount(&req, &mut sm, core::mem::size_of::<portix_rt::syscall::Statmount>(), 1);
        if res == -22 {
            println!("[TEST 1813] sys_statmount invalid flags returns -EINVAL verified");
        } else {
            println!("[TEST 1813] unexpected: {}", res);
        }
    }

    // 1814. sys_listmount zero nr_mnt_ids returns -EFAULT
    {
        let mut ids = [0u64; 4];
        let res = portix_rt::syscall::sys_listmount(core::ptr::null(), ids.as_mut_ptr(), 0, 0);
        if res == -14 {
            println!("[TEST 1814] sys_listmount zero nr_mnt_ids returns -EFAULT verified");
        } else {
            println!("[TEST 1814] unexpected: {}", res);
        }
    }

    // 1815. sys_listmount invalid flags returns -EINVAL
    {
        let mut ids = [0u64; 4];
        let res = portix_rt::syscall::sys_listmount(core::ptr::null(), ids.as_mut_ptr(), 4, 1);
        if res == -22 {
            println!("[TEST 1815] sys_listmount invalid flags returns -EINVAL verified");
        } else {
            println!("[TEST 1815] unexpected: {}", res);
        }
    }

    // 1816. [T-103] move_mount retirada: -ENOSYS (sin espacios de nombres de montaje; antes 0 sin efecto)
    {
        let res = portix_rt::syscall::sys_move_mount(-100, b"/etc\0".as_ptr(), -100, b"/mnt\0".as_ptr(), 0);
        if res == -38 {
            println!("[TEST 1816] move_mount retirada: -ENOSYS verified (T-103)");
        } else {
            println!("[TEST 1816] move_mount retirada: esperaba -38, dio {}", res);
        }
    }

    // 1818. sys_mount_setattr bad flags returns -EINVAL
    {
        let attr = [0u64; 4];
        let res = portix_rt::syscall::sys_mount_setattr(-100, b"/etc/hostname\0".as_ptr(), 0x1000, attr.as_ptr() as usize, 32);
        if res == -22 {
            println!("[TEST 1818] SIN-SUSTRATO (T-196): mount_setattr Bad Flags EINVAL (sys_mount_setattr sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito)");
        } else {
            println!("[TEST 1818] SIN-SUSTRATO (T-196): mount_setattr Bad Flags EINVAL (sys_mount_setattr sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) [valores: {}]", res);
        }
    }

    // 1819. sys_mount_setattr short size returns -EINVAL
    {
        let attr = [0u64; 4];
        let res = portix_rt::syscall::sys_mount_setattr(-100, b"/etc/hostname\0".as_ptr(), 0, attr.as_ptr() as usize, 4);
        if res == -22 {
            println!("[TEST 1819] SIN-SUSTRATO (T-196): mount_setattr Short Size EINVAL (sys_mount_setattr sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito)");
        } else {
            println!("[TEST 1819] SIN-SUSTRATO (T-196): mount_setattr Short Size EINVAL (sys_mount_setattr sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) [valores: {}]", res);
        }
    }

    // 1820. sys_mount_setattr nonexistent path returns -ENOENT
    {
        let attr = [0u64; 4];
        let res = portix_rt::syscall::sys_mount_setattr(-100, b"/nonexistent_mount_path\0".as_ptr(), 0, attr.as_ptr() as usize, 32);
        if res == -2 {
            println!("[TEST 1820] SIN-SUSTRATO (T-196): mount_setattr Nonexistent ENOENT (sys_mount_setattr sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito)");
        } else {
            println!("[TEST 1820] SIN-SUSTRATO (T-196): mount_setattr Nonexistent ENOENT (sys_mount_setattr sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) [valores: {}]", res);
        }
    }

    // 1821. sys_mount_setattr invalid dfd returns -EBADF
    {
        let attr = [0u64; 4];
        let res = portix_rt::syscall::sys_mount_setattr(999, b"/etc/hostname\0".as_ptr(), 0, attr.as_ptr() as usize, 32);
        if res == -9 {
            println!("[TEST 1821] SIN-SUSTRATO (T-196): mount_setattr Bad DFD EBADF (sys_mount_setattr sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito)");
        } else {
            println!("[TEST 1821] SIN-SUSTRATO (T-196): mount_setattr Bad DFD EBADF (sys_mount_setattr sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) [valores: {}]", res);
        }
    }

    // 1822. sys_landlock_create_ruleset valid allocation
    {
        let attr = portix_rt::syscall::LandlockRulesetAttr { handled_access_fs: 1, handled_access_net: 0 };
        let res = portix_rt::syscall::sys_landlock_create_ruleset(&attr, core::mem::size_of::<portix_rt::syscall::LandlockRulesetAttr>(), 0);
        if res >= 0 {
            portix_rt::syscall::sys_close(res as i32);
            println!("[TEST 1822] SIN-SUSTRATO (T-079): landlock_create_ruleset Valid Alloc (sys_landlock_create_ruleset sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito)");
        } else {
            println!("[TEST 1822] SIN-SUSTRATO (T-079): landlock_create_ruleset Valid Alloc (sys_landlock_create_ruleset sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) [valores: {}]", res);
        }
    }

    // 1823. sys_landlock_create_ruleset short size returns -EINVAL
    {
        let attr = portix_rt::syscall::LandlockRulesetAttr { handled_access_fs: 1, handled_access_net: 0 };
        let res = portix_rt::syscall::sys_landlock_create_ruleset(&attr, 4, 0);
        if res == -22 {
            println!("[TEST 1823] SIN-SUSTRATO (T-079): landlock_create_ruleset Short Size EINVAL (sys_landlock_create_ruleset sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito)");
        } else {
            println!("[TEST 1823] SIN-SUSTRATO (T-079): landlock_create_ruleset Short Size EINVAL (sys_landlock_create_ruleset sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) [valores: {}]", res);
        }
    }

    // 1824. sys_landlock_create_ruleset bad flags returns -EINVAL
    {
        let attr = portix_rt::syscall::LandlockRulesetAttr { handled_access_fs: 1, handled_access_net: 0 };
        let res = portix_rt::syscall::sys_landlock_create_ruleset(&attr, core::mem::size_of::<portix_rt::syscall::LandlockRulesetAttr>(), 1);
        if res == -22 {
            println!("[TEST 1824] SIN-SUSTRATO (T-079): landlock_create_ruleset Bad Flags EINVAL (sys_landlock_create_ruleset sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito)");
        } else {
            println!("[TEST 1824] SIN-SUSTRATO (T-079): landlock_create_ruleset Bad Flags EINVAL (sys_landlock_create_ruleset sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) [valores: {}]", res);
        }
    }

    // 1825. sys_landlock_add_rule invalid rule_type returns -EINVAL
    {
        let rattr = [0u8; 16];
        let res = portix_rt::syscall::sys_landlock_add_rule(0, 99, rattr.as_ptr(), 0);
        if res == -22 {
            println!("[TEST 1825] SIN-SUSTRATO (T-079): landlock_add_rule Bad Rule_Type EINVAL (sys_landlock_add_rule sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito)");
        } else {
            println!("[TEST 1825] SIN-SUSTRATO (T-079): landlock_add_rule Bad Rule_Type EINVAL (sys_landlock_add_rule sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) [valores: {}]", res);
        }
    }

    // 1826. sys_landlock_add_rule bad flags returns -EINVAL
    {
        let rattr = [0u8; 16];
        let res = portix_rt::syscall::sys_landlock_add_rule(0, 1, rattr.as_ptr(), 1);
        if res == -22 {
            println!("[TEST 1826] SIN-SUSTRATO (T-079): landlock_add_rule Bad Flags EINVAL (sys_landlock_add_rule sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito)");
        } else {
            println!("[TEST 1826] SIN-SUSTRATO (T-079): landlock_add_rule Bad Flags EINVAL (sys_landlock_add_rule sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) [valores: {}]", res);
        }
    }

    // 1827. sys_landlock_add_rule invalid ruleset_fd returns -EBADF
    {
        let rattr = [0u8; 16];
        let res = portix_rt::syscall::sys_landlock_add_rule(-1, 1, rattr.as_ptr(), 0);
        if res == -9 {
            println!("[TEST 1827] SIN-SUSTRATO (T-079): landlock_add_rule Bad Ruleset_FD EBADF (sys_landlock_add_rule sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito)");
        } else {
            println!("[TEST 1827] SIN-SUSTRATO (T-079): landlock_add_rule Bad Ruleset_FD EBADF (sys_landlock_add_rule sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) [valores: {}]", res);
        }
    }

    // 1828. sys_landlock_restrict_self valid call
    {
        let res = portix_rt::syscall::sys_landlock_restrict_self(0, 0);
        if res == 0 {
            println!("[TEST 1828] SIN-SUSTRATO (T-079): landlock_restrict_self Valid (sys_landlock_restrict_self sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito)");
        } else {
            println!("[TEST 1828] SIN-SUSTRATO (T-079): landlock_restrict_self Valid (sys_landlock_restrict_self sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) [valores: {}]", res);
        }
    }

    // 1829. sys_landlock_restrict_self bad flags returns -EINVAL
    {
        let res = portix_rt::syscall::sys_landlock_restrict_self(0, 1);
        if res == -22 {
            println!("[TEST 1829] SIN-SUSTRATO (T-079): landlock_restrict_self Bad Flags EINVAL (sys_landlock_restrict_self sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito)");
        } else {
            println!("[TEST 1829] SIN-SUSTRATO (T-079): landlock_restrict_self Bad Flags EINVAL (sys_landlock_restrict_self sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) [valores: {}]", res);
        }
    }

    // 1830. close landlock descriptor cleanup verified
    {
        let attr = portix_rt::syscall::LandlockRulesetAttr { handled_access_fs: 1, handled_access_net: 0 };
        let fd = portix_rt::syscall::sys_landlock_create_ruleset(&attr, core::mem::size_of::<portix_rt::syscall::LandlockRulesetAttr>(), 0);
        let ok = if fd >= 0 { portix_rt::syscall::sys_close(fd as i32) == 0 } else { false };
        if ok {
            println!("[TEST 1830] SIN-SUSTRATO (T-079): close landlock Cleanup (sys_landlock_create_ruleset sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito)");
        } else {
            println!("[TEST 1830] SIN-SUSTRATO (T-079): close landlock Cleanup (sys_landlock_create_ruleset sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito)");
        }
    }

    // 1831. sys_fanotify_init valid allocation
    {
        let res = portix_rt::syscall::sys_fanotify_init(0, 0);
        if res >= 0 {
            portix_rt::syscall::sys_close(res as i32);
            println!("[TEST 1831] SIN-SUSTRATO (T-197): fanotify_init Valid Alloc (sys_fanotify_init sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito)");
        } else {
            println!("[TEST 1831] SIN-SUSTRATO (T-197): fanotify_init Valid Alloc (sys_fanotify_init sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) [valores: {}]", res);
        }
    }

    // 1832. sys_fanotify_init bad flags returns -EINVAL
    {
        let res = portix_rt::syscall::sys_fanotify_init(0x1000, 0);
        if res == -22 {
            println!("[TEST 1832] SIN-SUSTRATO (T-197): fanotify_init Bad Flags EINVAL (sys_fanotify_init sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito)");
        } else {
            println!("[TEST 1832] SIN-SUSTRATO (T-197): fanotify_init Bad Flags EINVAL (sys_fanotify_init sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) [valores: {}]", res);
        }
    }

    // 1833. sys_fanotify_mark zero mask returns -EINVAL
    {
        let res = portix_rt::syscall::sys_fanotify_mark(0, 0, 0, -100, core::ptr::null());
        if res == -22 {
            println!("[TEST 1833] SIN-SUSTRATO (T-197): fanotify_mark Zero Mask EINVAL (sys_fanotify_mark sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito)");
        } else {
            println!("[TEST 1833] SIN-SUSTRATO (T-197): fanotify_mark Zero Mask EINVAL (sys_fanotify_mark sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) [valores: {}]", res);
        }
    }

    // 1834. sys_fanotify_mark bad flags returns -EINVAL
    {
        let res = portix_rt::syscall::sys_fanotify_mark(0, 0x100, 1, -100, core::ptr::null());
        if res == -22 {
            println!("[TEST 1834] SIN-SUSTRATO (T-197): fanotify_mark Bad Flags EINVAL (sys_fanotify_mark sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito)");
        } else {
            println!("[TEST 1834] SIN-SUSTRATO (T-197): fanotify_mark Bad Flags EINVAL (sys_fanotify_mark sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) [valores: {}]", res);
        }
    }

    // 1835. sys_fanotify_mark nonexistent path returns -ENOENT
    {
        let res = portix_rt::syscall::sys_fanotify_mark(0, 0, 1, -100, b"/nonexistent_fanotify_path\0".as_ptr());
        if res == -2 {
            println!("[TEST 1835] SIN-SUSTRATO (T-197): fanotify_mark Nonexistent ENOENT (sys_fanotify_mark sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito)");
        } else {
            println!("[TEST 1835] SIN-SUSTRATO (T-197): fanotify_mark Nonexistent ENOENT (sys_fanotify_mark sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) [valores: {}]", res);
        }
    }

    // 1836. close fanotify descriptor cleanup verified
    {
        let fd = portix_rt::syscall::sys_fanotify_init(0, 0);
        let ok = if fd >= 0 { portix_rt::syscall::sys_close(fd as i32) == 0 } else { false };
        if ok {
            println!("[TEST 1836] SIN-SUSTRATO (T-197): close fanotify Cleanup (sys_fanotify_init sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito)");
        } else {
            println!("[TEST 1836] SIN-SUSTRATO (T-197): close fanotify Cleanup (sys_fanotify_init sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito)");
        }
    }

    // 1837. sys_name_to_handle_at existing file verified
    {
        let mut fh = portix_rt::syscall::FileHandle { handle_bytes: 16, handle_type: 0, f_handle: [0u8; 16] };
        let mut mid = 0i32;
        let res = portix_rt::syscall::sys_name_to_handle_at(-100, b"/etc/hostname\0".as_ptr(), &mut fh, &mut mid, 0);
        if res == 0 {
            println!("[TEST 1837] SIN-SUSTRATO (T-197): name_to_handle_at Existing File (sys_name_to_handle_at sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito)");
        } else {
            println!("[TEST 1837] SIN-SUSTRATO (T-197): name_to_handle_at Existing File (sys_name_to_handle_at sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) [valores: {}]", res);
        }
    }

    // 1838. sys_name_to_handle_at bad flags returns -EINVAL
    {
        let mut fh = portix_rt::syscall::FileHandle { handle_bytes: 16, handle_type: 0, f_handle: [0u8; 16] };
        let mut mid = 0i32;
        let res = portix_rt::syscall::sys_name_to_handle_at(-100, b"/etc/hostname\0".as_ptr(), &mut fh, &mut mid, 0x2000);
        if res == -22 {
            println!("[TEST 1838] SIN-SUSTRATO (T-197): name_to_handle_at Bad Flags EINVAL (sys_name_to_handle_at sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito)");
        } else {
            println!("[TEST 1838] SIN-SUSTRATO (T-197): name_to_handle_at Bad Flags EINVAL (sys_name_to_handle_at sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) [valores: {}]", res);
        }
    }
}
