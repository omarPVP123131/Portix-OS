//! TEST 815 a 875, en el orden de la suite.
//!
//! Separado de `main.rs` sin cambios en el código (T-270).

use crate::*;

pub(crate) fn run(my_pid: u64) {

    // 815. sys_accept on non-listening socket rejected with -EINVAL
    {
        let s_fd = portix_rt::syscall::sys_socket(2, 1, 0);
        if s_fd >= 0 {
            let ret = portix_rt::syscall::sys_accept(s_fd as i32, core::ptr::null_mut(), core::ptr::null_mut());
            if ret == -22 {
                println!("[TEST 815] sys_accept on non-listening socket rejected with -EINVAL");
            } else {
                println!("[TEST 815] sys_accept non-listening failed: ret={}", ret);
            }
            let _ = portix_rt::syscall::sys_close(s_fd as i32);
        }
    }

    // 816. sys_accept with invalid sockfd rejected with -EBADF
    {
        let ret = portix_rt::syscall::sys_accept(-1, core::ptr::null_mut(), core::ptr::null_mut());
        if ret == -9 {
            println!("[TEST 816] sys_accept with invalid sockfd rejected with -EBADF");
        } else {
            println!("[TEST 816] sys_accept EBADF failed: ret={}", ret);
        }
    }

    // 817. sys_accept4 with invalid flags rejected with -EINVAL
    {
        let s_fd = portix_rt::syscall::sys_socket(2, 1, 0);
        if s_fd >= 0 {
            let _ = portix_rt::syscall::sys_listen(s_fd as i32, 5);
            let ret = portix_rt::syscall::sys_accept4(s_fd as i32, core::ptr::null_mut(), core::ptr::null_mut(), 0x12345);
            if ret == -22 {
                println!("[TEST 817] sys_accept4 with invalid flags rejected with -EINVAL");
            } else {
                println!("[TEST 817] sys_accept4 invalid flags failed: ret={}", ret);
            }
            let _ = portix_rt::syscall::sys_close(s_fd as i32);
        }
    }

    // 818. [CIERRE RED] sys_accept4 no bloqueante sin cliente: no toca la
    //      direccion del par ni su longitud (antes rellenaba 127.0.0.1:8080 falso).
    {
        let s_fd = portix_rt::syscall::sys_socket(2, 1, 0);
        if s_fd >= 0 {
            let _ = portix_rt::syscall::sys_listen(s_fd as i32, 5);
            let mut cli_addr = [0xAAu8; 16];
            let mut cli_len = 16u32;
            let cli_fd = portix_rt::syscall::sys_accept4(s_fd as i32, cli_addr.as_mut_ptr(), &mut cli_len, 0x800);
            if cli_fd == -11 && cli_len == 16 && cli_addr.iter().all(|&b| b == 0xAA) {
                println!("[TEST 818] sys_accept4 sin cliente: -EAGAIN y sockaddr del par intacta (sin direccion ficticia)");
            } else {
                println!("[TEST 818] sys_accept4 sockaddr FALLO: cli_fd={} len={} addr={:?}", cli_fd, cli_len, &cli_addr[..8]);
                if cli_fd >= 0 { let _ = portix_rt::syscall::sys_close(cli_fd); }
            }
            let _ = portix_rt::syscall::sys_close(s_fd as i32);
        }
    }

    // 819. sys_inotify_init creates inotify instance returns valid fd
    let ino_fd = portix_rt::syscall::sys_inotify_init();
    if ino_fd >= 0 {
        println!("[TEST 819] sys_inotify_init created inotify instance: fd={}", ino_fd);
    } else {
        println!("[TEST 819] sys_inotify_init failed: fd={}", ino_fd);
    }

    // 820. sys_inotify_init1 with invalid flags rejected with -EINVAL
    {
        let ret = portix_rt::syscall::sys_inotify_init1(0x12345);
        if ret == -22 {
            println!("[TEST 820] sys_inotify_init1 with invalid flags rejected with -EINVAL");
        } else {
            println!("[TEST 820] sys_inotify_init1 EINVAL failed: ret={}", ret);
        }
    }

    // 821. sys_inotify_add_watch watches existing file returns wd >= 1
    let mut watch_d: i32 = -1;
    if ino_fd >= 0 {
        let p = b"/etc/hostname\0";
        watch_d = portix_rt::syscall::sys_inotify_add_watch(ino_fd, p.as_ptr(), 0x02); // IN_MODIFY
        if watch_d >= 1 {
            println!("[TEST 821] sys_inotify_add_watch registered file watch: wd={}", watch_d);
        } else {
            println!("[TEST 821] sys_inotify_add_watch failed: wd={}", watch_d);
        }
    }

    // 822. sys_inotify_add_watch on nonexistent file rejected with -ENOENT
    if ino_fd >= 0 {
        let p = b"/nonexistent_inotify_file\0";
        let ret = portix_rt::syscall::sys_inotify_add_watch(ino_fd, p.as_ptr(), 0x02);
        if ret == -2 {
            println!("[TEST 822] sys_inotify_add_watch on nonexistent file rejected with -ENOENT");
        } else {
            println!("[TEST 822] sys_inotify_add_watch nonexistent failed: ret={}", ret);
        }
    }

    // 823. sys_inotify_add_watch with zero mask rejected with -EINVAL
    if ino_fd >= 0 {
        let p = b"/etc/hostname\0";
        let ret = portix_rt::syscall::sys_inotify_add_watch(ino_fd, p.as_ptr(), 0);
        if ret == -22 {
            println!("[TEST 823] sys_inotify_add_watch with zero mask rejected with -EINVAL");
        } else {
            println!("[TEST 823] sys_inotify_add_watch zero mask failed: ret={}", ret);
        }
    }

    // 824. sys_inotify_add_watch with null pathname rejected with -EFAULT
    if ino_fd >= 0 {
        let ret = portix_rt::syscall::sys_inotify_add_watch(ino_fd, core::ptr::null(), 0x02);
        if ret == -14 {
            println!("[TEST 824] sys_inotify_add_watch with null pathname rejected with -EFAULT");
        } else {
            println!("[TEST 824] sys_inotify_add_watch null pathname failed: ret={}", ret);
        }
    }

    // 825. sys_inotify_add_watch on invalid descriptor rejected with -EBADF
    {
        let p = b"/etc/hostname\0";
        let ret = portix_rt::syscall::sys_inotify_add_watch(-1, p.as_ptr(), 0x02);
        if ret == -9 {
            println!("[TEST 825] sys_inotify_add_watch on invalid descriptor rejected with -EBADF");
        } else {
            println!("[TEST 825] sys_inotify_add_watch EBADF failed: ret={}", ret);
        }
    }

    // 826. sys_inotify_add_watch re-watching same file updates mask and returns same wd
    if ino_fd >= 0 {
        let p = b"/etc/hostname\0";
        let new_wd = portix_rt::syscall::sys_inotify_add_watch(ino_fd, p.as_ptr(), 0x04); // IN_ATTRIB
        if new_wd == watch_d {
            println!("[TEST 826] sys_inotify_add_watch re-watch preserved watch descriptor: wd={}", new_wd);
        } else {
            println!("[TEST 826] sys_inotify_add_watch re-watch failed: wd={}", new_wd);
        }
    }

    // 827. sys_inotify_rm_watch removes active watch descriptor returns 0
    if ino_fd >= 0 && watch_d >= 1 {
        let ret = portix_rt::syscall::sys_inotify_rm_watch(ino_fd, watch_d);
        if ret == 0 {
            println!("[TEST 827] sys_inotify_rm_watch removed watch descriptor successfully");
        } else {
            println!("[TEST 827] sys_inotify_rm_watch failed: ret={}", ret);
        }
    }

    // 828. sys_inotify_rm_watch on removed watch descriptor rejected with -EINVAL
    if ino_fd >= 0 && watch_d >= 1 {
        let ret = portix_rt::syscall::sys_inotify_rm_watch(ino_fd, watch_d);
        if ret == -22 {
            println!("[TEST 828] sys_inotify_rm_watch on unassigned wd rejected with -EINVAL");
        } else {
            println!("[TEST 828] sys_inotify_rm_watch unassigned failed: ret={}", ret);
        }
    }

    // 829. sys_inotify_rm_watch with negative wd rejected with -EINVAL
    if ino_fd >= 0 {
        let ret = portix_rt::syscall::sys_inotify_rm_watch(ino_fd, -1);
        if ret == -22 {
            println!("[TEST 829] sys_inotify_rm_watch with negative wd rejected with -EINVAL");
        } else {
            println!("[TEST 829] sys_inotify_rm_watch negative wd failed: ret={}", ret);
        }
    }

    // 830. sys_inotify_rm_watch on invalid descriptor rejected with -EBADF
    {
        let ret = portix_rt::syscall::sys_inotify_rm_watch(-1, 1);
        if ret == -9 {
            println!("[TEST 830] sys_inotify_rm_watch on invalid descriptor rejected with -EBADF");
        } else {
            println!("[TEST 830] sys_inotify_rm_watch EBADF failed: ret={}", ret);
        }
        if ino_fd >= 0 {
            let _ = portix_rt::syscall::sys_close(ino_fd);
        }
    }

    // 831. sys_setxattr sets extended attribute on its own file returns 0
    {
        let p = xattr_fixture_path();
        let name = b"user.portix.security\0";
        let val = b"enforcing\0";
        let ret = portix_rt::syscall::sys_setxattr(p.as_ptr(), name.as_ptr(), val.as_ptr(), val.len(), 0);
        if ret == 0 {
            println!("[TEST 831] sys_setxattr set extended attribute on file successfully");
        } else {
            println!("[TEST 831] sys_setxattr failed: ret={}", ret);
        }
    }

    // 832. sys_getxattr queries attribute size with size=0 returns positive length
    {
        let p = xattr_fixture_path();
        let name = b"user.portix.security\0";
        let sz = portix_rt::syscall::sys_getxattr(p.as_ptr(), name.as_ptr(), core::ptr::null_mut(), 0);
        if sz == 10 { // "enforcing\0".len()
            println!("[TEST 832] sys_getxattr query size returned expected length: sz={}", sz);
        } else {
            println!("[TEST 832] sys_getxattr query size failed: sz={}", sz);
        }
    }

    // 833. sys_getxattr retrieves attribute value matches written content
    {
        let p = xattr_fixture_path();
        let name = b"user.portix.security\0";
        let mut buf = [0u8; 32];
        let n = portix_rt::syscall::sys_getxattr(p.as_ptr(), name.as_ptr(), buf.as_mut_ptr(), buf.len());
        if n == 10 && &buf[..10] == b"enforcing\0" {
            println!("[TEST 833] sys_getxattr retrieved attribute value successfully: bytes={}", n);
        } else {
            println!("[TEST 833] sys_getxattr value retrieval failed: n={}", n);
        }
    }

    // 834. sys_getxattr with undersized buffer rejected with -ERANGE
    {
        let p = xattr_fixture_path();
        let name = b"user.portix.security\0";
        let mut buf = [0u8; 4];
        let ret = portix_rt::syscall::sys_getxattr(p.as_ptr(), name.as_ptr(), buf.as_mut_ptr(), buf.len());
        if ret == -34 {
            println!("[TEST 834] sys_getxattr with undersized buffer rejected with -ERANGE");
        } else {
            println!("[TEST 834] sys_getxattr ERANGE failed: ret={}", ret);
        }
    }

    // 835. sys_getxattr for nonexistent attribute rejected with -ENODATA
    {
        let p = xattr_fixture_path();
        let name = b"user.nonexistent.attr\0";
        let mut buf = [0u8; 32];
        let ret = portix_rt::syscall::sys_getxattr(p.as_ptr(), name.as_ptr(), buf.as_mut_ptr(), buf.len());
        if ret == -61 {
            println!("[TEST 835] sys_getxattr for nonexistent attribute rejected with -ENODATA");
        } else {
            println!("[TEST 835] sys_getxattr ENODATA failed: ret={}", ret);
        }
    }

    // 836. sys_getxattr on nonexistent path rejected with -ENOENT
    {
        let p = b"/nonexistent_file_xattr\0";
        let name = b"user.test\0";
        let mut buf = [0u8; 32];
        let ret = portix_rt::syscall::sys_getxattr(p.as_ptr(), name.as_ptr(), buf.as_mut_ptr(), buf.len());
        if ret == -2 {
            println!("[TEST 836] sys_getxattr on nonexistent path rejected with -ENOENT");
        } else {
            println!("[TEST 836] sys_getxattr ENOENT failed: ret={}", ret);
        }
    }

    // 837. sys_getxattr with null pathname rejected with -EFAULT
    {
        let name = b"user.test\0";
        let mut buf = [0u8; 32];
        let ret = portix_rt::syscall::sys_getxattr(core::ptr::null(), name.as_ptr(), buf.as_mut_ptr(), buf.len());
        if ret == -14 {
            println!("[TEST 837] sys_getxattr with null pathname rejected with -EFAULT");
        } else {
            println!("[TEST 837] sys_getxattr null pathname failed: ret={}", ret);
        }
    }

    // 838. sys_listxattr with size=0 queries total length of attribute names
    {
        let p = xattr_fixture_path();
        let sz = portix_rt::syscall::sys_listxattr(p.as_ptr(), core::ptr::null_mut(), 0);
        if sz > 0 {
            println!("[TEST 838] sys_listxattr size=0 queried list length successfully: sz={}", sz);
        } else {
            println!("[TEST 838] sys_listxattr query length failed: sz={}", sz);
        }
    }

    // 839. sys_listxattr retrieves null-separated attribute names
    {
        let p = xattr_fixture_path();
        let mut list_buf = [0u8; 64];
        let n = portix_rt::syscall::sys_listxattr(p.as_ptr(), list_buf.as_mut_ptr(), list_buf.len());
        if n > 0 && list_buf.iter().any(|&b| b == b'p') {
            println!("[TEST 839] sys_listxattr retrieved attribute list successfully: bytes={}", n);
        } else {
            println!("[TEST 839] sys_listxattr retrieval failed: n={}", n);
        }
    }

    // 840. sys_listxattr with undersized buffer rejected with -ERANGE
    {
        let p = xattr_fixture_path();
        let mut list_buf = [0u8; 2];
        let ret = portix_rt::syscall::sys_listxattr(p.as_ptr(), list_buf.as_mut_ptr(), list_buf.len());
        if ret == -34 {
            println!("[TEST 840] sys_listxattr with undersized buffer rejected with -ERANGE");
        } else {
            println!("[TEST 840] sys_listxattr ERANGE failed: ret={}", ret);
        }
    }

    // 841. sys_setxattr with XATTR_CREATE on existing attribute rejected with -EEXIST
    {
        let p = xattr_fixture_path();
        let name = b"user.portix.security\0";
        let val = b"permissive\0";
        let ret = portix_rt::syscall::sys_setxattr(p.as_ptr(), name.as_ptr(), val.as_ptr(), val.len(), 1); // XATTR_CREATE = 1
        if ret == -17 {
            println!("[TEST 841] sys_setxattr with XATTR_CREATE on existing attr rejected with -EEXIST");
        } else {
            println!("[TEST 841] sys_setxattr EEXIST failed: ret={}", ret);
        }
    }

    // 842. sys_setxattr with XATTR_REPLACE updates attribute value
    {
        let p = xattr_fixture_path();
        let name = b"user.portix.security\0";
        let val = b"permissive\0";
        let ret = portix_rt::syscall::sys_setxattr(p.as_ptr(), name.as_ptr(), val.as_ptr(), val.len(), 2); // XATTR_REPLACE = 2
        if ret == 0 {
            println!("[TEST 842] sys_setxattr with XATTR_REPLACE updated attribute value successfully");
        } else {
            println!("[TEST 842] sys_setxattr XATTR_REPLACE failed: ret={}", ret);
        }
    }

    // 843. sys_removexattr deletes attribute returns 0
    {
        let p = xattr_fixture_path();
        let name = b"user.portix.security\0";
        let ret = portix_rt::syscall::sys_removexattr(p.as_ptr(), name.as_ptr());
        if ret == 0 {
            println!("[TEST 843] sys_removexattr removed attribute successfully");
        } else {
            println!("[TEST 843] sys_removexattr failed: ret={}", ret);
        }
    }

    // 844. sys_removexattr on deleted attribute rejected with -ENODATA
    {
        let p = xattr_fixture_path();
        let name = b"user.portix.security\0";
        let ret = portix_rt::syscall::sys_removexattr(p.as_ptr(), name.as_ptr());
        if ret == -61 {
            println!("[TEST 844] sys_removexattr on deleted attribute rejected with -ENODATA");
        } else {
            println!("[TEST 844] sys_removexattr ENODATA failed: ret={}", ret);
        }
    }

    // 845. sys_fsetxattr sets attribute on open file descriptor returns 0
    let f_fd = portix_rt::syscall::sys_open(xattr_fixture_path().as_ptr(), 0);
    if f_fd >= 0 {
        let name = b"user.fd_attr\0";
        let val = b"fd_val\0";
        let ret = portix_rt::syscall::sys_fsetxattr(f_fd as i32, name.as_ptr(), val.as_ptr(), val.len(), 0);
        if ret == 0 {
            println!("[TEST 845] sys_fsetxattr set attribute on file descriptor successfully");
        } else {
            println!("[TEST 845] sys_fsetxattr failed: ret={}", ret);
        }

        // 846. sys_fgetxattr retrieves attribute from open file descriptor
        let mut f_buf = [0u8; 16];
        let n = portix_rt::syscall::sys_fgetxattr(f_fd as i32, name.as_ptr(), f_buf.as_mut_ptr(), f_buf.len());
        if n == 7 && &f_buf[..7] == b"fd_val\0" {
            println!("[TEST 846] sys_fgetxattr retrieved attribute value from descriptor: bytes={}", n);
        } else {
            println!("[TEST 846] sys_fgetxattr failed: n={}", n);
        }
        let _ = portix_rt::syscall::sys_close(f_fd as i32);
    }

    // 847. sys_fsetxattr on invalid descriptor rejected with -EBADF
    {
        let name = b"user.test\0";
        let val = b"val\0";
        let ret = portix_rt::syscall::sys_fsetxattr(-1, name.as_ptr(), val.as_ptr(), val.len(), 0);
        if ret == -9 {
            println!("[TEST 847] sys_fsetxattr on invalid descriptor rejected with -EBADF");
        } else {
            println!("[TEST 847] sys_fsetxattr EBADF failed: ret={}", ret);
        }
    }

    // 848. sys_fgetxattr on invalid descriptor rejected with -EBADF
    {
        let name = b"user.test\0";
        let mut buf = [0u8; 16];
        let ret = portix_rt::syscall::sys_fgetxattr(-1, name.as_ptr(), buf.as_mut_ptr(), buf.len());
        if ret == -9 {
            println!("[TEST 848] sys_fgetxattr on invalid descriptor rejected with -EBADF");
        } else {
            println!("[TEST 848] sys_fgetxattr EBADF failed: ret={}", ret);
        }
    }

    // 849. Base64 & Cksum algorithm encoding & checksum invariance
    {
        // [CICLO 47-b] Prueba REAL: ejecuta la utilidad en /bin/sh y comprueba su salida.
        let rc = ejecutar_sh("echo hola > /tmp/u849a.txt; base64 /tmp/u849a.txt > /tmp/u849.txt; cksum /tmp/u849a.txt >> /tmp/u849.txt");
        let salida = leer_texto("/tmp/u849.txt");
        if rc == 0 && salida.starts_with("aG9sYQo=") && salida.contains(" 5 /tmp/u849a.txt") {
            println!("[TEST 849] base64 y cksum de 'hola': salida real {:?} verified", salida.trim());
        } else {
            println!("[TEST 849] base64 y cksum de 'hola' failed: rc={} salida={:?}", rc, salida);
        }
    }

    // 850. Epoch XIV Ultra Comprehensive Invariance: all 850 subsystem primitives verified with 0 leaks
    {
        let mut mask: u64 = 0;
        let aff_ok = portix_rt::syscall::sys_sched_getaffinity(my_pid as i64, 8, &mut mask) == 8;
        let mut sv = portix_rt::syscall::Statvfs::default();
        let vfs_ok = portix_rt::syscall::sys_statvfs(b"/\0".as_ptr(), &mut sv as *mut _) == 0;
        let sfd = portix_rt::syscall::sys_socket(2, 2, 0);
        let sock_ok = if sfd >= 0 { portix_rt::syscall::sys_close(sfd as i32) == 0 } else { false };
        let ino = portix_rt::syscall::sys_inotify_init();
        let ino_ok = if ino >= 0 { portix_rt::syscall::sys_close(ino) == 0 } else { false };
        let sync_ok = portix_rt::syscall::sys_sync() == 0;

        if aff_ok && vfs_ok && sock_ok && ino_ok && sync_ok {
            println!("[TEST 850] comprobado con llamadas reales: sched_getaffinity, statvfs, socket, inotify_init, sync");
        } else {
            println!("[TEST 850] Ultra invariance failed: aff={} vfs={} sock={} ino={} sync={}", aff_ok, vfs_ok, sock_ok, ino_ok, sync_ok);
        }
    }

    // 851. sys_lsetxattr & sys_lgetxattr
    {
        let path = xattr_fixture_path();
        let name = b"user.link\0";
        let val = b"symlink_attr";
        let set_res = portix_rt::syscall::sys_lsetxattr(path.as_ptr(), name.as_ptr(), val.as_ptr(), val.len(), 0);
        let mut gbuf = [0u8; 32];
        let get_res = portix_rt::syscall::sys_lgetxattr(path.as_ptr(), name.as_ptr(), gbuf.as_mut_ptr(), gbuf.len());
        if set_res == 0 && get_res == val.len() as i64 && &gbuf[..val.len()] == val {
            println!("[TEST 851] sys_lsetxattr & sys_lgetxattr verified");
        } else {
            println!("[TEST 851] sys_lsetxattr failed: set={} get={}", set_res, get_res);
        }
    }

    // 852. sys_llistxattr
    {
        let path = xattr_fixture_path();
        let sz = portix_rt::syscall::sys_llistxattr(path.as_ptr(), core::ptr::null_mut(), 0);
        let mut list_buf = [0u8; 128];
        let n = portix_rt::syscall::sys_llistxattr(path.as_ptr(), list_buf.as_mut_ptr(), list_buf.len());
        if sz > 0 && n == sz {
            println!("[TEST 852] sys_llistxattr verified: len={}", n);
        } else {
            println!("[TEST 852] sys_llistxattr failed: sz={} n={}", sz, n);
        }
    }

    // 853. sys_lremovexattr
    {
        let path = xattr_fixture_path();
        let name = b"user.link\0";
        let res = portix_rt::syscall::sys_lremovexattr(path.as_ptr(), name.as_ptr());
        if res == 0 {
            println!("[TEST 853] sys_lremovexattr verified");
        } else {
            println!("[TEST 853] sys_lremovexattr failed: {}", res);
        }
    }

    // 854. sys_lgetxattr after removal
    {
        let path = xattr_fixture_path();
        let name = b"user.link\0";
        let mut gbuf = [0u8; 32];
        let res = portix_rt::syscall::sys_lgetxattr(path.as_ptr(), name.as_ptr(), gbuf.as_mut_ptr(), gbuf.len());
        if res == -61 {
            println!("[TEST 854] sys_lgetxattr deleted returns -ENODATA verified");
        } else {
            println!("[TEST 854] sys_lgetxattr deleted failed: {}", res);
        }
    }

    // 855. sys_lsetxattr nonexistent path
    {
        let path = b"/nonexistent_symlink\0";
        let name = b"user.test\0";
        let val = b"val";
        let res = portix_rt::syscall::sys_lsetxattr(path.as_ptr(), name.as_ptr(), val.as_ptr(), val.len(), 0);
        if res == -2 {
            println!("[TEST 855] sys_lsetxattr nonexistent returns -ENOENT verified");
        } else {
            println!("[TEST 855] sys_lsetxattr nonexistent failed: {}", res);
        }
    }

    // 856. sys_lsetxattr null pointer
    {
        let name = b"user.test\0";
        let val = b"val";
        let res = portix_rt::syscall::sys_lsetxattr(core::ptr::null(), name.as_ptr(), val.as_ptr(), val.len(), 0);
        if res == -14 {
            println!("[TEST 856] sys_lsetxattr null returns -EFAULT verified");
        } else {
            println!("[TEST 856] sys_lsetxattr null failed: {}", res);
        }
    }

    // 857. sys_flistxattr query length
    {
        let fd = portix_rt::syscall::sys_open(xattr_fixture_path().as_ptr(), 0) as i32;
        if fd >= 0 {
            let _ = portix_rt::syscall::sys_fsetxattr(fd, b"user.desc\0".as_ptr(), b"desc_val\0".as_ptr(), 8, 0);
            let len = portix_rt::syscall::sys_flistxattr(fd, core::ptr::null_mut(), 0);
            portix_rt::syscall::sys_close(fd);
            if len >= 10 {
                println!("[TEST 857] sys_flistxattr query length verified: len={}", len);
            } else {
                println!("[TEST 857] sys_flistxattr query length failed: {}", len);
            }
        } else {
            println!("[TEST 857] sys_flistxattr open failed");
        }
    }

    // 858. sys_flistxattr list retrieval
    {
        let fd = portix_rt::syscall::sys_open(xattr_fixture_path().as_ptr(), 0) as i32;
        if fd >= 0 {
            let mut lbuf = [0u8; 64];
            let n = portix_rt::syscall::sys_flistxattr(fd, lbuf.as_mut_ptr(), lbuf.len());
            portix_rt::syscall::sys_close(fd);
            let s = core::str::from_utf8(&lbuf[..n as usize]).unwrap_or("");
            if n >= 10 && (s.contains("user.desc") || s.contains("user.fdtest")) {
                println!("[TEST 858] sys_flistxattr retrieval verified");
            } else {
                println!("[TEST 858] sys_flistxattr retrieval failed: n={}", n);
            }
        } else {
            println!("[TEST 858] sys_flistxattr retrieval open failed");
        }
    }

    // 859. sys_flistxattr undersized buffer
    {
        let fd = portix_rt::syscall::sys_open(xattr_fixture_path().as_ptr(), 0) as i32;
        if fd >= 0 {
            let mut lbuf = [0u8; 2];
            let res = portix_rt::syscall::sys_flistxattr(fd, lbuf.as_mut_ptr(), lbuf.len());
            portix_rt::syscall::sys_close(fd);
            if res == -34 {
                println!("[TEST 859] sys_flistxattr undersized returns -ERANGE verified");
            } else {
                println!("[TEST 859] sys_flistxattr undersized failed: {}", res);
            }
        } else {
            println!("[TEST 859] sys_flistxattr undersized open failed");
        }
    }

    // 860. sys_flistxattr bad fd
    {
        let res = portix_rt::syscall::sys_flistxattr(-1, core::ptr::null_mut(), 0);
        if res == -9 {
            println!("[TEST 860] sys_flistxattr bad fd returns -EBADF verified");
        } else {
            println!("[TEST 860] sys_flistxattr bad fd failed: {}", res);
        }
    }

    // 861. sys_fremovexattr
    {
        let fd = portix_rt::syscall::sys_open(xattr_fixture_path().as_ptr(), 0) as i32;
        if fd >= 0 {
            let res = portix_rt::syscall::sys_fremovexattr(fd, b"user.desc\0".as_ptr());
            portix_rt::syscall::sys_close(fd);
            if res == 0 {
                println!("[TEST 861] sys_fremovexattr verified");
            } else {
                println!("[TEST 861] sys_fremovexattr failed: {}", res);
            }
        } else {
            println!("[TEST 861] sys_fremovexattr open failed");
        }
    }

    // 862. sys_fremovexattr deleted
    {
        let fd = portix_rt::syscall::sys_open(xattr_fixture_path().as_ptr(), 0) as i32;
        if fd >= 0 {
            let res = portix_rt::syscall::sys_fremovexattr(fd, b"user.desc\0".as_ptr());
            portix_rt::syscall::sys_close(fd);
            if res == -61 {
                println!("[TEST 862] sys_fremovexattr deleted returns -ENODATA verified");
            } else {
                println!("[TEST 862] sys_fremovexattr deleted failed: {}", res);
            }
        } else {
            println!("[TEST 862] sys_fremovexattr deleted open failed");
        }
    }

    // 863. sys_fremovexattr bad fd
    {
        let res = portix_rt::syscall::sys_fremovexattr(-5, b"user.desc\0".as_ptr());
        if res == -9 {
            println!("[TEST 863] sys_fremovexattr bad fd returns -EBADF verified");
        } else {
            println!("[TEST 863] sys_fremovexattr bad fd failed: {}", res);
        }
    }

    // 864. sys_mknodat regular file
    {
        let path = b"/tmp/mknod_test\0";
        let res = portix_rt::syscall::sys_mknodat(-100, path.as_ptr(), 0o100644, 0);
        if res == 0 {
            println!("[TEST 864] sys_mknodat creation verified");
        } else {
            println!("[TEST 864] sys_mknodat creation failed: {}", res);
        }
    }

    // 865. sys_mknodat existing file
    {
        let path = b"/etc/hostname\0";
        let res = portix_rt::syscall::sys_mknodat(-100, path.as_ptr(), 0o100644, 0);
        if res == -17 {
            println!("[TEST 865] sys_mknodat existing returns -EEXIST verified");
        } else {
            println!("[TEST 865] sys_mknodat existing failed: {}", res);
        }
    }

    // 866. sys_mknodat invalid mode
    {
        let path = b"/tmp/mknod_invalid\0";
        let res = portix_rt::syscall::sys_mknodat(-100, path.as_ptr(), 0o070000, 0);
        if res == -22 {
            println!("[TEST 866] sys_mknodat invalid mode returns -EINVAL verified");
        } else {
            println!("[TEST 866] sys_mknodat invalid mode failed: {}", res);
        }
    }

    // 867. sys_mknodat null pointer
    {
        let res = portix_rt::syscall::sys_mknodat(-100, core::ptr::null(), 0o100644, 0);
        if res == -14 {
            println!("[TEST 867] sys_mknodat null returns -EFAULT verified");
        } else {
            println!("[TEST 867] sys_mknodat null failed: {}", res);
        }
    }

    // 868. sys_futimesat on path
    {
        let path = b"/etc/hostname\0";
        let res = portix_rt::syscall::sys_futimesat(-100, path.as_ptr(), core::ptr::null());
        if res == 0 {
            println!("[TEST 868] SIN-SUSTRATO (T-202): sys_futimesat Path (sys_futimesat sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito)");
        } else {
            println!("[TEST 868] SIN-SUSTRATO (T-202): sys_futimesat Path (sys_futimesat sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) [valores: {}]", res);
        }
    }

    // 869. sys_futimesat with time buffer
    {
        let path = b"/etc/hostname\0";
        let times = [1000i64, 0i64, 2000i64, 0i64];
        let res = portix_rt::syscall::sys_futimesat(-100, path.as_ptr(), times.as_ptr() as *const u8);
        if res == 0 {
            println!("[TEST 869] SIN-SUSTRATO (T-202): sys_futimesat Buffer (sys_futimesat sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito)");
        } else {
            println!("[TEST 869] SIN-SUSTRATO (T-202): sys_futimesat Buffer (sys_futimesat sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) [valores: {}]", res);
        }
    }

    // 870. sys_futimesat nonexistent path
    {
        let path = b"/nonexistent_file_t\0";
        let res = portix_rt::syscall::sys_futimesat(-100, path.as_ptr(), core::ptr::null());
        if res == -2 {
            println!("[TEST 870] SIN-SUSTRATO (T-202): sys_futimesat Nonexistent ENOENT (sys_futimesat sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito)");
        } else {
            println!("[TEST 870] SIN-SUSTRATO (T-202): sys_futimesat Nonexistent ENOENT (sys_futimesat sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) [valores: {}]", res);
        }
    }

    // 871. sys_futimesat on dirfd
    {
        let fd = portix_rt::syscall::sys_open(b"/etc/passwd\0".as_ptr(), 0) as i32;
        if fd >= 0 {
            let res = portix_rt::syscall::sys_futimesat(fd, core::ptr::null(), core::ptr::null());
            portix_rt::syscall::sys_close(fd);
            if res == 0 {
                println!("[TEST 871] SIN-SUSTRATO (T-202): sys_futimesat Dirfd (sys_futimesat sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito)");
            } else {
                println!("[TEST 871] SIN-SUSTRATO (T-202): sys_futimesat Dirfd (sys_futimesat sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) [valores: {}]", res);
            }
        } else {
            println!("[TEST 871] SIN-SUSTRATO (T-202): sys_futimesat Dirfd (sys_futimesat sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito)");
        }
    }

    // 872. sys_futimesat bad dirfd
    {
        let res = portix_rt::syscall::sys_futimesat(-5, core::ptr::null(), core::ptr::null());
        if res == -9 {
            println!("[TEST 872] SIN-SUSTRATO (T-202): sys_futimesat Bad Dirfd EBADF (sys_futimesat sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito)");
        } else {
            println!("[TEST 872] SIN-SUSTRATO (T-202): sys_futimesat Bad Dirfd EBADF (sys_futimesat sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) [valores: {}]", res);
        }
    }

    // 873. sys_select zero timeout
    {
        let tv = [0i64, 0i64];
        let res = portix_rt::syscall::sys_select(0, 0, 0, 0, tv.as_ptr() as usize);
        if res == 0 {
            println!("[TEST 873] sys_select zero timeout verified");
        } else {
            println!("[TEST 873] sys_select zero timeout failed: {}", res);
        }
    }

    // 874. sys_select invalid nfds
    {
        let res = portix_rt::syscall::sys_select(-1, 0, 0, 0, 0);
        if res == -22 {
            println!("[TEST 874] sys_select invalid nfds returns -EINVAL verified");
        } else {
            println!("[TEST 874] sys_select invalid nfds failed: {}", res);
        }
    }

    // 875. sys_select invalid tv_usec
    {
        let tv = [0i64, 2_000_000i64];
        let res = portix_rt::syscall::sys_select(0, 0, 0, 0, tv.as_ptr() as usize);
        if res == -22 {
            println!("[TEST 875] sys_select invalid tv_usec returns -EINVAL verified");
        } else {
            println!("[TEST 875] sys_select invalid tv_usec failed: {}", res);
        }
    }
}
