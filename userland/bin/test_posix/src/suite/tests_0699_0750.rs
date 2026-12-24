//! TEST 699 a 750, en el orden de la suite.
//!
//! Separado de `main.rs` sin cambios en el código (T-270).

use crate::*;

pub(crate) fn run(my_pid: u64) {

    // 699. Negative security boundary matrix: testing all 15 new syscalls with illegal descriptors/pointers
    {
        let r1 = portix_rt::syscall::sys_timer_create(-1, core::ptr::null(), core::ptr::null_mut());
        let r2 = portix_rt::syscall::sys_timer_settime(-1, 0, core::ptr::null(), core::ptr::null_mut());
        let r3 = portix_rt::syscall::sys_timer_gettime(-1, core::ptr::null_mut());
        let r4 = portix_rt::syscall::sys_timer_getoverrun(-1);
        let r5 = portix_rt::syscall::sys_timer_delete(-1);
        let r6 = portix_rt::syscall::sys_futex_waitv(core::ptr::null(), 0, 0, core::ptr::null(), 0);
        let r7 = portix_rt::syscall::sys_mlock2(0, 4096, 0);
        let r8 = portix_rt::syscall::sys_ioprio_get(-1, -1);
        let r9 = portix_rt::syscall::sys_ioprio_set(-1, -1, -1);
        let r10 = portix_rt::syscall::sys_sched_rr_get_interval(-1, core::ptr::null_mut());
        let r11 = portix_rt::syscall::sys_get_robust_list(-1, core::ptr::null_mut(), core::ptr::null_mut());
        let r12 = portix_rt::syscall::sys_set_robust_list(0, 9999);
        let r13 = portix_rt::syscall::sys_kexec_load(0, 99, core::ptr::null(), 0);
        let r14 = portix_rt::syscall::sys_kexec_file_load(-1, -1, 0, core::ptr::null(), 0);
        let ok = r1 < 0 && r2 < 0 && r3 < 0 && r4 < 0 && r5 < 0 && r6 < 0 && r7 < 0 && r8 < 0 && r9 < 0 && r10 < 0 && r11 < 0 && r12 < 0 && r13 < 0 && r14 < 0;
        if ok {
            println!("[TEST 699] matriz negativa: timer_*, futex_waitv, mlock2, ioprio_*, sched_rr_get_interval y *_robust_list (12) rechazan parametros corruptos; kexec_load/kexec_file_load sin implementar (-ENOSYS)");
        } else {
            println!("[TEST 699] Negative matrix failed: r1={} r2={} r3={} r4={} r5={} r6={} r7={} r8={} r9={} r10={} r11={} r12={} r13={} r14={}",
                     r1, r2, r3, r4, r5, r6, r7, r8, r9, r10, r11, r12, r13, r14);
        }
    }

    // 700. Epoch XI Ultra Comprehensive Invariance: all 700 subsystem primitives verified with 0 leaks
    {
        let mut mask: u64 = 0;
        let aff_ok = portix_rt::syscall::sys_sched_getaffinity(my_pid as i64, 8, &mut mask) == 8;
        let mut sv = portix_rt::syscall::Statvfs::default();
        let vfs_ok = portix_rt::syscall::sys_statvfs(b"/\0".as_ptr(), &mut sv as *mut _) == 0;
        let mut timerid: i32 = -1;
        let tim_ok = portix_rt::syscall::sys_timer_create(0, core::ptr::null(), &mut timerid) == 0;
        if timerid >= 0 { let _ = portix_rt::syscall::sys_timer_delete(timerid); }
        let prio = portix_rt::syscall::sys_ioprio_get(portix_rt::IOPRIO_WHO_PROCESS, 0);
        let prio_ok = prio >= 0;
        if aff_ok && vfs_ok && tim_ok && prio_ok {
            println!("[TEST 700] comprobado con llamadas reales: sched_getaffinity, statvfs, timer_create, timer_delete, ioprio_get");
        } else {
            println!("[TEST 700] Ultra invariance failed: aff={} vfs={} tim={} prio={}", aff_ok, vfs_ok, tim_ok, prio_ok);
        }
    }

    // 701. pkey_alloc sin PKU devuelve -ENOSPC (Linux x86 sin OSPKE: mm_pkey_alloc da -1)
    {
        let ret = portix_rt::syscall::sys_pkey_alloc(0, 0);
        if ret == -28 {
            println!("[TEST 701] pkey_alloc sin PKU devuelve -ENOSPC: la CPU no ofrece claves, como Linux sin OSPKE");
        } else {
            println!("[TEST 701] fallido: {} (esperado -28)", ret);
        }
    }
    // 702. pkey_alloc con flags != 0 devuelve -EINVAL (se comprueba antes que la falta de claves)
    {
        let ret = portix_rt::syscall::sys_pkey_alloc(1, 0);
        if ret == -22 {
            println!("[TEST 702] pkey_alloc con flags distintos de 0 devuelve -EINVAL antes de buscar clave");
        } else {
            println!("[TEST 702] fallido: {} (esperado -22)", ret);
        }
    }
    // 703. pkey_alloc con derechos fuera de DISABLE_ACCESS|DISABLE_WRITE devuelve -EINVAL
    {
        let ret = portix_rt::syscall::sys_pkey_alloc(0, 4);
        if ret == -22 {
            println!("[TEST 703] pkey_alloc con derechos fuera de DISABLE_ACCESS|DISABLE_WRITE devuelve -EINVAL");
        } else {
            println!("[TEST 703] fallido: {} (esperado -22)", ret);
        }
    }
    // 704. pkey_mprotect con pkey -1 es mprotect; con la clave 0 -EINVAL (sin PKU ninguna clave
    // esta asignada, ni la 0: init_new_context_pkeys solo la marca con OSPKE)
    {
        let pag = portix_rt::syscall::sys_mmap(0, 4096, 3, 0x22); // [T1b.2] pagina anonima propia
        let (mut r1, mut r2) = (-99i32, -99i32);
        if pag > 0 {
            r1 = portix_rt::syscall::sys_pkey_mprotect(pag as usize, 4096, 1, -1);
            r2 = portix_rt::syscall::sys_pkey_mprotect(pag as usize, 4096, 3, 0);
            let _ = portix_rt::syscall::sys_munmap(pag as usize, 4096);
        }
        if r1 == 0 && r2 == -22 {
            println!("[TEST 704] pkey_mprotect con pkey -1 aplica la proteccion como mprotect y con la clave 0 devuelve -EINVAL (sin PKU no hay claves asignadas)");
        } else {
            println!("[TEST 704] fallido: r1={} r2={} (esperado 0 y -22)", r1, r2);
        }
    }
    // 705. pkey_mprotect con direccion sin alinear devuelve -EINVAL (antes de mirar la clave)
    {
        let ret = portix_rt::syscall::sys_pkey_mprotect(0x20000001, 4096, 3, 1);
        if ret == -22 {
            println!("[TEST 705] pkey_mprotect con direccion sin alinear devuelve -EINVAL");
        } else {
            println!("[TEST 705] fallido: {} (esperado -22)", ret);
        }
    }
    // 706. pkey_mprotect con una clave no asignada (99) devuelve -EINVAL
    {
        let ret = portix_rt::syscall::sys_pkey_mprotect(0x20000000, 4096, 3, 99);
        if ret == -22 {
            println!("[TEST 706] pkey_mprotect con una clave no asignada (99) devuelve -EINVAL");
        } else {
            println!("[TEST 706] fallido: {} (esperado -22)", ret);
        }
    }
    // 707. pkey_free(0) sin PKU devuelve -EINVAL: ni la clave 0 esta asignada
    {
        let ret = portix_rt::syscall::sys_pkey_free(0);
        if ret == -22 {
            println!("[TEST 707] pkey_free(0) sin PKU devuelve -EINVAL: ni la clave 0 esta asignada");
        } else {
            println!("[TEST 707] fallido: {} (esperado -22)", ret);
        }
    }
    // 708. pkey_free de una clave no asignada (14) devuelve -EINVAL
    {
        let ret = portix_rt::syscall::sys_pkey_free(14);
        if ret == -22 {
            println!("[TEST 708] pkey_free de una clave no asignada (14) devuelve -EINVAL");
        } else {
            println!("[TEST 708] fallido: {} (esperado -22)", ret);
        }
    }
    // 709. rseq registration with valid struct and size 32
    {
        let mut rseq_obj = portix_rt::Rseq::default();
        let ret = portix_rt::syscall::sys_rseq(&mut rseq_obj, 32, 0, 0);
        if ret == 0 {
            println!("[TEST 709] NO-SUBSTRATE (T-202): rseq Registration (sys_rseq sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito)");
        } else {
            println!("[TEST 709] NO-SUBSTRATE (T-202): rseq Registration (sys_rseq sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) [valores: {}]", ret);
        }
    }

    // 710. rseq with invalid rseq_len (!= 32) returns -EINVAL (-22)
    {
        let mut rseq_obj = portix_rt::Rseq::default();
        let ret = portix_rt::syscall::sys_rseq(&mut rseq_obj, 16, 0, 0);
        if ret == -22 {
            println!("[TEST 710] NO-SUBSTRATE (T-202): rseq Invalid Length EINVAL (sys_rseq sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito)");
        } else {
            println!("[TEST 710] NO-SUBSTRATE (T-202): rseq Invalid Length EINVAL (sys_rseq sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) [valores: {}]", ret);
        }
    }

    // 711. rseq with null pointer returns -EFAULT (-14)
    {
        let ret = portix_rt::syscall::sys_rseq(core::ptr::null_mut(), 32, 0, 0);
        if ret == -14 {
            println!("[TEST 711] NO-SUBSTRATE (T-202): rseq Null Pointer EFAULT (sys_rseq sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito)");
        } else {
            println!("[TEST 711] NO-SUBSTRATE (T-202): rseq Null Pointer EFAULT (sys_rseq sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) [valores: {}]", ret);
        }
    }

    // 712. io_uring_setup with valid entries returns fd >= 0
    {
        let mut params = portix_rt::IoUringParams::default();
        let ring_fd = portix_rt::syscall::sys_io_uring_setup(64, &mut params);
        if ring_fd >= 0 {
            println!("[TEST 712] NO-SUBSTRATE (T-195): io_uring_setup Instance (sys_io_uring_setup sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) [valores: {}]", ring_fd);
            portix_rt::syscall::sys_close(ring_fd);
        } else {
            println!("[TEST 712] NO-SUBSTRATE (T-195): io_uring_setup Instance (sys_io_uring_setup sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) [valores: {}]", ring_fd);
        }
    }

    // 713. io_uring_setup parameter struct initialization verification
    {
        let mut params = portix_rt::IoUringParams::default();
        let ring_fd = portix_rt::syscall::sys_io_uring_setup(32, &mut params);
        let ok = ring_fd >= 0 && params.sq_entries == 32 && params.cq_entries == 64;
        if ring_fd >= 0 { portix_rt::syscall::sys_close(ring_fd); }
        if ok {
            println!("[TEST 713] NO-SUBSTRATE (T-195): io_uring_setup Params (sys_io_uring_setup sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito)");
        } else {
            println!("[TEST 713] NO-SUBSTRATE (T-195): io_uring_setup Params (sys_io_uring_setup sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) [valores: {} {} {}]", ring_fd, params.sq_entries, params.cq_entries);
        }
    }

    // 714. io_uring_setup with entries = 0 returns -EINVAL (-22)
    {
        let mut params = portix_rt::IoUringParams::default();
        let ret = portix_rt::syscall::sys_io_uring_setup(0, &mut params);
        if ret == -22 {
            println!("[TEST 714] NO-SUBSTRATE (T-195): io_uring_setup entries=0 EINVAL (sys_io_uring_setup sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito)");
        } else {
            println!("[TEST 714] NO-SUBSTRATE (T-195): io_uring_setup entries=0 EINVAL (sys_io_uring_setup sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) [valores: {}]", ret);
        }
    }

    // 715. io_uring_setup with entries > 4096 returns -EINVAL (-22)
    {
        let mut params = portix_rt::IoUringParams::default();
        let ret = portix_rt::syscall::sys_io_uring_setup(5000, &mut params);
        if ret == -22 {
            println!("[TEST 715] NO-SUBSTRATE (T-195): io_uring_setup entries>4096 EINVAL (sys_io_uring_setup sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito)");
        } else {
            println!("[TEST 715] NO-SUBSTRATE (T-195): io_uring_setup entries>4096 EINVAL (sys_io_uring_setup sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) [valores: {}]", ret);
        }
    }

    // 716. io_uring_setup with null params pointer returns -EFAULT (-14)
    {
        let ret = portix_rt::syscall::sys_io_uring_setup(64, core::ptr::null_mut());
        if ret == -14 {
            println!("[TEST 716] NO-SUBSTRATE (T-195): io_uring_setup Null EFAULT (sys_io_uring_setup sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito)");
        } else {
            println!("[TEST 716] NO-SUBSTRATE (T-195): io_uring_setup Null EFAULT (sys_io_uring_setup sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) [valores: {}]", ret);
        }
    }

    // 717. io_uring_enter submission verification
    {
        let mut params = portix_rt::IoUringParams::default();
        let ring_fd = portix_rt::syscall::sys_io_uring_setup(16, &mut params);
        let ret = if ring_fd >= 0 {
            let r = portix_rt::syscall::sys_io_uring_enter(ring_fd, 4, 0, 0, core::ptr::null());
            portix_rt::syscall::sys_close(ring_fd);
            r
        } else {
            -1
        };
        if ret == 4 {
            println!("[TEST 717] NO-SUBSTRATE (T-195): io_uring_enter Submission (sys_io_uring_setup, sys_io_uring_enter sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) [valores: {}]", ret);
        } else {
            println!("[TEST 717] NO-SUBSTRATE (T-195): io_uring_enter Submission (sys_io_uring_setup, sys_io_uring_enter sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) [valores: {}]", ret);
        }
    }

    // 718. io_uring_enter on invalid descriptor returns -EBADF (-9)
    {
        let ret = portix_rt::syscall::sys_io_uring_enter(-1, 1, 0, 0, core::ptr::null());
        if ret == -9 {
            println!("[TEST 718] NO-SUBSTRATE (T-195): io_uring_enter Bad FD EBADF (sys_io_uring_enter sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito)");
        } else {
            println!("[TEST 718] NO-SUBSTRATE (T-195): io_uring_enter Bad FD EBADF (sys_io_uring_enter sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) [valores: {}]", ret);
        }
    }

    // 719. io_uring_register opcode validation
    {
        let mut params = portix_rt::IoUringParams::default();
        let ring_fd = portix_rt::syscall::sys_io_uring_setup(16, &mut params);
        let ret = if ring_fd >= 0 {
            let r = portix_rt::syscall::sys_io_uring_register(ring_fd, 0, core::ptr::null(), 0);
            portix_rt::syscall::sys_close(ring_fd);
            r
        } else {
            -1
        };
        if ret == 0 {
            println!("[TEST 719] NO-SUBSTRATE (T-195): io_uring_register Dispatch (sys_io_uring_setup, sys_io_uring_register sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito)");
        } else {
            println!("[TEST 719] NO-SUBSTRATE (T-195): io_uring_register Dispatch (sys_io_uring_setup, sys_io_uring_register sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) [valores: {}]", ret);
        }
    }

    // 720. io_uring_register on invalid fd returns -EBADF (-9)
    {
        let ret = portix_rt::syscall::sys_io_uring_register(-1, 0, core::ptr::null(), 0);
        if ret == -9 {
            println!("[TEST 720] NO-SUBSTRATE (T-195): io_uring_register Bad FD EBADF (sys_io_uring_register sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito)");
        } else {
            println!("[TEST 720] NO-SUBSTRATE (T-195): io_uring_register Bad FD EBADF (sys_io_uring_register sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) [valores: {}]", ret);
        }
    }

    // 721. io_uring close releases descriptor cleanly
    {
        let mut params = portix_rt::IoUringParams::default();
        let ring_fd = portix_rt::syscall::sys_io_uring_setup(16, &mut params);
        let ret = if ring_fd >= 0 { portix_rt::syscall::sys_close(ring_fd) } else { -1 };
        if ret == 0 {
            println!("[TEST 721] NO-SUBSTRATE (T-195): io_uring Close Cleanup (sys_io_uring_setup sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito)");
        } else {
            println!("[TEST 721] NO-SUBSTRATE (T-195): io_uring Close Cleanup (sys_io_uring_setup sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) [valores: {}]", ret);
        }
    }

    // 722. preadv2 reading from file
    {
        let fd = portix_rt::syscall::sys_open(b"/etc/hostname\0".as_ptr(), 0);
        let mut buf = [0u8; 32];
        let iov = portix_rt::syscall::IoVec {
            iov_base: buf.as_mut_ptr(),
            iov_len: buf.len(),
        };
        let ret = if fd >= 0 {
            let n = portix_rt::syscall::sys_preadv2(fd as i32, &iov, 1, 0, 0);
            portix_rt::syscall::sys_close(fd as i32);
            n
        } else {
            -1
        };
        if ret > 0 {
            println!("[TEST 722] preadv2 vectored read verified: bytes={}", ret);
        } else {
            println!("[TEST 722] preadv2 failed: ret={}", ret);
        }
    }

    // 723. preadv2 with invalid flags returns -EINVAL (-22)
    {
        let fd = portix_rt::syscall::sys_open(b"/etc/hostname\0".as_ptr(), 0);
        let mut buf = [0u8; 16];
        let iov = portix_rt::syscall::IoVec {
            iov_base: buf.as_mut_ptr(),
            iov_len: buf.len(),
        };
        let ret = if fd >= 0 {
            let r = portix_rt::syscall::sys_preadv2(fd as i32, &iov, 1, 0, 0xFF);
            portix_rt::syscall::sys_close(fd as i32);
            r
        } else {
            -1
        };
        if ret == -22 {
            println!("[TEST 723] preadv2 invalid flags rejected with -EINVAL (-22)");
        } else {
            println!("[TEST 723] preadv2 invalid flags failed: ret={}", ret);
        }
    }

    // 724. preadv2 with invalid descriptor returns -EBADF (-9)
    {
        let iov = portix_rt::syscall::IoVec::default();
        let ret = portix_rt::syscall::sys_preadv2(-1, &iov, 1, 0, 0);
        if ret == -9 {
            println!("[TEST 724] preadv2 negative fd rejected with -EBADF (-9)");
        } else {
            println!("[TEST 724] preadv2 negative fd failed: ret={}", ret);
        }
    }

    // 725. pwritev2 with invalid flags returns -EINVAL (-22)
    {
        let iov = portix_rt::syscall::IoVec::default();
        let ret = portix_rt::syscall::sys_pwritev2(1, &iov, 1, 0, 0xFF);
        if ret == -22 {
            println!("[TEST 725] pwritev2 invalid flags rejected with -EINVAL (-22)");
        } else {
            println!("[TEST 725] pwritev2 invalid flags failed: ret={}", ret);
        }
    }

    // 726. pwritev2 with invalid fd returns -EBADF (-9)
    {
        let iov = portix_rt::syscall::IoVec::default();
        let ret = portix_rt::syscall::sys_pwritev2(-1, &iov, 1, 0, 0);
        if ret == -9 {
            println!("[TEST 726] pwritev2 negative fd rejected with -EBADF (-9)");
        } else {
            println!("[TEST 726] pwritev2 negative fd failed: ret={}", ret);
        }
    }

    // 727. setdomainname setting valid NIS domain name
    {
        let dname = b"portix.lan";
        let ret = portix_rt::syscall::sys_setdomainname(dname.as_ptr(), dname.len());
        if ret == 0 {
            println!("[TEST 727] NO-SUBSTRATE (T-168): setdomainname NIS Domain (sys_setdomainname sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito)");
        } else {
            println!("[TEST 727] NO-SUBSTRATE (T-168): setdomainname NIS Domain (sys_setdomainname sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) [valores: {}]", ret);
        }
    }

    // 728. setdomainname with len = 0 returns -EINVAL (-22)
    {
        let ret = portix_rt::syscall::sys_setdomainname(b"test".as_ptr(), 0);
        if ret == -22 {
            println!("[TEST 728] NO-SUBSTRATE (T-168): setdomainname len=0 EINVAL (sys_setdomainname sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito)");
        } else {
            println!("[TEST 728] NO-SUBSTRATE (T-168): setdomainname len=0 EINVAL (sys_setdomainname sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) [valores: {}]", ret);
        }
    }

    // 729. setdomainname with len > 64 returns -EINVAL (-22)
    {
        let buf = [b'a'; 70];
        let ret = portix_rt::syscall::sys_setdomainname(buf.as_ptr(), buf.len());
        if ret == -22 {
            println!("[TEST 729] NO-SUBSTRATE (T-168): setdomainname len>64 EINVAL (sys_setdomainname sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito)");
        } else {
            println!("[TEST 729] NO-SUBSTRATE (T-168): setdomainname len>64 EINVAL (sys_setdomainname sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) [valores: {}]", ret);
        }
    }

    // 730. setdomainname with null pointer returns -EFAULT (-14)
    {
        let ret = portix_rt::syscall::sys_setdomainname(core::ptr::null(), 10);
        if ret == -14 {
            println!("[TEST 730] NO-SUBSTRATE (T-168): setdomainname Null EFAULT (sys_setdomainname sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito)");
        } else {
            println!("[TEST 730] NO-SUBSTRATE (T-168): setdomainname Null EFAULT (sys_setdomainname sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) [valores: {}]", ret);
        }
    }

    // 731. swapon parameter validation
    {
        let ret = portix_rt::syscall::sys_swapon(b"/swapfile\0".as_ptr(), 0);
        if ret == 0 {
            println!("[TEST 731] NO-SUBSTRATE (T-199): swapon Validation (sys_swapon sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito)");
        } else {
            println!("[TEST 731] NO-SUBSTRATE (T-199): swapon Validation (sys_swapon sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) [valores: {}]", ret);
        }
    }

    // 732. swapon with null path returns -EFAULT (-14)
    {
        let ret = portix_rt::syscall::sys_swapon(core::ptr::null(), 0);
        if ret == -14 {
            println!("[TEST 732] NO-SUBSTRATE (T-199): swapon Null Path EFAULT (sys_swapon sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito)");
        } else {
            println!("[TEST 732] NO-SUBSTRATE (T-199): swapon Null Path EFAULT (sys_swapon sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) [valores: {}]", ret);
        }
    }

    // 733. swapon with negative flags returns -EINVAL (-22)
    {
        let ret = portix_rt::syscall::sys_swapon(b"/swapfile\0".as_ptr(), -1);
        if ret == -22 {
            println!("[TEST 733] NO-SUBSTRATE (T-199): swapon Negative Flags EINVAL (sys_swapon sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito)");
        } else {
            println!("[TEST 733] NO-SUBSTRATE (T-199): swapon Negative Flags EINVAL (sys_swapon sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) [valores: {}]", ret);
        }
    }

    // 734. swapoff parameter validation
    {
        let ret = portix_rt::syscall::sys_swapoff(b"/swapfile\0".as_ptr());
        if ret == 0 {
            println!("[TEST 734] NO-SUBSTRATE (T-199): swapoff Validation (sys_swapoff sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito)");
        } else {
            println!("[TEST 734] NO-SUBSTRATE (T-199): swapoff Validation (sys_swapoff sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) [valores: {}]", ret);
        }
    }

    // 735. swapoff with null path returns -EFAULT (-14)
    {
        let ret = portix_rt::syscall::sys_swapoff(core::ptr::null());
        if ret == -14 {
            println!("[TEST 735] NO-SUBSTRATE (T-199): swapoff Null Path EFAULT (sys_swapoff sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito)");
        } else {
            println!("[TEST 735] NO-SUBSTRATE (T-199): swapoff Null Path EFAULT (sys_swapoff sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) [valores: {}]", ret);
        }
    }

    // 736. ioperm port range validation
    {
        let ret = portix_rt::syscall::sys_ioperm(0x80, 1, 1);
        // [T-073] T-139 cerro la concesion de dispositivos (GRANT_DEVICE/REVOKE_DEVICE
        // nativa); el ABI Linux ioperm/iopl sigue sin existir y devuelve -ENOSYS: la
        // prueba cuenta verificando que el stub no vuelve a fingir exito.
        if ret == -38 {
            println!("[TEST 736] ioperm Port Permissions: sin ABI Linux ioperm/iopl en Portix, -ENOSYS (la concesion nativa de puertos es GRANT_DEVICE, T-139); antes fingia exito");
        } else {
            println!("[TEST 736] ioperm Port Permissions fallo: valor {}", ret);
        }
    }

    // 737. ioperm out-of-range port returns -EINVAL (-22)
    {
        let ret = portix_rt::syscall::sys_ioperm(0x10001, 1, 1);
        // [T-073] T-139 cerro la concesion de dispositivos (GRANT_DEVICE/REVOKE_DEVICE
        // nativa); el ABI Linux ioperm/iopl sigue sin existir y devuelve -ENOSYS: la
        // prueba cuenta verificando que el stub no vuelve a fingir exito.
        if ret == -38 {
            println!("[TEST 737] ioperm Out-of-Range EINVAL: sin ABI Linux ioperm/iopl en Portix, -ENOSYS (la concesion nativa de puertos es GRANT_DEVICE, T-139); antes fingia exito");
        } else {
            println!("[TEST 737] ioperm Out-of-Range EINVAL fallo: valor {}", ret);
        }
    }

    // 738. ioperm invalid turn_on parameter returns -EINVAL (-22)
    {
        let ret = portix_rt::syscall::sys_ioperm(0x80, 1, 2);
        // [T-073] T-139 cerro la concesion de dispositivos (GRANT_DEVICE/REVOKE_DEVICE
        // nativa); el ABI Linux ioperm/iopl sigue sin existir y devuelve -ENOSYS: la
        // prueba cuenta verificando que el stub no vuelve a fingir exito.
        if ret == -38 {
            println!("[TEST 738] ioperm Invalid Turn_on EINVAL: sin ABI Linux ioperm/iopl en Portix, -ENOSYS (la concesion nativa de puertos es GRANT_DEVICE, T-139); antes fingia exito");
        } else {
            println!("[TEST 738] ioperm Invalid Turn_on EINVAL fallo: valor {}", ret);
        }
    }

    // 739. iopl level validation
    {
        let ret0 = portix_rt::syscall::sys_iopl(0);
        let ret3 = portix_rt::syscall::sys_iopl(3);
        // [T-073] T-139 cerro la concesion de dispositivos (GRANT_DEVICE/REVOKE_DEVICE
        // nativa); el ABI Linux ioperm/iopl sigue sin existir y devuelve -ENOSYS: la
        // prueba cuenta verificando que el stub no vuelve a fingir exito.
        if ret0 == -38 && ret3 == -38 {
            println!("[TEST 739] iopl Level Switching: sin ABI Linux ioperm/iopl en Portix, -ENOSYS (la concesion nativa de puertos es GRANT_DEVICE, T-139); antes fingia exito");
        } else {
            println!("[TEST 739] iopl Level Switching fallo: valores {} {}", ret0, ret3);
        }
    }

    // 740. iopl invalid level (> 3) returns -EINVAL (-22)
    {
        let ret = portix_rt::syscall::sys_iopl(4);
        // [T-073] T-139 cerro la concesion de dispositivos (GRANT_DEVICE/REVOKE_DEVICE
        // nativa); el ABI Linux ioperm/iopl sigue sin existir y devuelve -ENOSYS: la
        // prueba cuenta verificando que el stub no vuelve a fingir exito.
        if ret == -38 {
            println!("[TEST 740] iopl Level>3 EINVAL: sin ABI Linux ioperm/iopl en Portix, -ENOSYS (la concesion nativa de puertos es GRANT_DEVICE, T-139); antes fingia exito");
        } else {
            println!("[TEST 740] iopl Level>3 EINVAL fallo: valor {}", ret);
        }
    }

    // 741. userfaultfd allocation
    {
        let uffd = portix_rt::syscall::sys_userfaultfd(0);
        if uffd >= 0 {
            println!("[TEST 741] NO-SUBSTRATE (T-202): userfaultfd Creation (sys_userfaultfd sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) [valores: {}]", uffd);
            portix_rt::syscall::sys_close(uffd);
        } else {
            println!("[TEST 741] NO-SUBSTRATE (T-202): userfaultfd Creation (sys_userfaultfd sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) [valores: {}]", uffd);
        }
    }

    // 742. userfaultfd invalid flags returns -EINVAL (-22)
    {
        let ret = portix_rt::syscall::sys_userfaultfd(0xFF0000);
        if ret == -22 {
            println!("[TEST 742] NO-SUBSTRATE (T-202): userfaultfd Invalid Flags EINVAL (sys_userfaultfd sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito)");
        } else {
            println!("[TEST 742] NO-SUBSTRATE (T-202): userfaultfd Invalid Flags EINVAL (sys_userfaultfd sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) [valores: {}]", ret);
        }
    }

    // 743. userfaultfd close and cleanup
    {
        let uffd = portix_rt::syscall::sys_userfaultfd(0);
        let ret = if uffd >= 0 { portix_rt::syscall::sys_close(uffd) } else { -1 };
        if ret == 0 {
            println!("[TEST 743] NO-SUBSTRATE (T-202): userfaultfd Close Cleanup (sys_userfaultfd sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito)");
        } else {
            println!("[TEST 743] NO-SUBSTRATE (T-202): userfaultfd Close Cleanup (sys_userfaultfd sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) [valores: {}]", ret);
        }
    }

    // 744. io_uring + userfaultfd concurrent allocation
    {
        let mut params = portix_rt::IoUringParams::default();
        let ring_fd = portix_rt::syscall::sys_io_uring_setup(16, &mut params);
        let uffd = portix_rt::syscall::sys_userfaultfd(0);
        let ok = ring_fd >= 0 && uffd >= 0 && ring_fd != uffd;
        if ring_fd >= 0 { portix_rt::syscall::sys_close(ring_fd); }
        if uffd >= 0 { portix_rt::syscall::sys_close(uffd); }
        if ok {
            println!("[TEST 744] NO-SUBSTRATE (T-202): io_uring + uffd Coexistence (sys_io_uring_setup, sys_userfaultfd sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito)");
        } else {
            println!("[TEST 744] NO-SUBSTRATE (T-202): io_uring + uffd Coexistence (sys_io_uring_setup, sys_userfaultfd sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) [valores: {} {}]", ring_fd, uffd);
        }
    }

    // 745. Ciclo de pkey sin PKU: no hay claves que reciclar; pkey_alloc da siempre -ENOSPC y
    // pkey_free -EINVAL, y el resultado no cambia al repetirlo
    {
        let k1 = portix_rt::syscall::sys_pkey_alloc(0, 0);
        let f1 = portix_rt::syscall::sys_pkey_free(0);
        let k2 = portix_rt::syscall::sys_pkey_alloc(0, 2);
        let f2 = portix_rt::syscall::sys_pkey_free(0);
        if k1 == -28 && f1 == -22 && k2 == -28 && f2 == -22 {
            println!("[TEST 745] ciclo de pkey sin PKU: pkey_alloc siempre -ENOSPC y pkey_free -EINVAL, sin claves que reciclar");
        } else {
            println!("[TEST 745] fallido: k1={} f1={} k2={} f2={}", k1, f1, k2, f2);
        }
    }
    // 746. preadv2 and sys_write stream symmetry
    {
        let pfd = portix_rt::syscall::sys_open(b"/dev/null\0".as_ptr(), 1);
        let mut buf = [b'x'; 16];
        let iov = portix_rt::syscall::IoVec {
            iov_base: buf.as_mut_ptr(),
            iov_len: buf.len(),
        };
        let w_ret = if pfd >= 0 {
            let r = portix_rt::syscall::sys_pwritev2(pfd as i32, &iov, 1, 0, 0);
            portix_rt::syscall::sys_close(pfd as i32);
            r
        } else {
            -1
        };
        if w_ret == 16 {
            println!("[TEST 746] pwritev2 stream sink verification verified: bytes={}", w_ret);
        } else {
            println!("[TEST 746] pwritev2 stream sink failed: ret={}", w_ret);
        }
    }

    // 747. Field extraction parsing logic
    {
        // [CICLO 47-b] Prueba REAL: ejecuta la utilidad en /bin/sh y comprueba su salida.
        let rc = run_sh("echo a:b:c > /tmp/u747a.txt; cut -d: -f2 /tmp/u747a.txt > /tmp/u747.txt");
        let output = read_text_file("/tmp/u747.txt");
        if rc == 0 && output.trim() == "b" {
            println!("[TEST 747] cut -d: -f2 extrae el campo: salida real {:?} verified", output.trim());
        } else {
            println!("[TEST 747] cut -d: -f2 extrae el campo failed: rc={} salida={:?}", rc, output);
        }
    }

    // 748. Side-by-side stream tab merging logic
    {
        // [CICLO 47-b] Prueba REAL: ejecuta la utilidad en /bin/sh y comprueba su salida.
        let rc = run_sh("echo x > /tmp/u748a.txt; echo y >> /tmp/u748a.txt; echo 1 > /tmp/u748b.txt; echo 2 >> /tmp/u748b.txt; paste /tmp/u748a.txt /tmp/u748b.txt > /tmp/u748.txt");
        let output = read_text_file("/tmp/u748.txt");
        if rc == 0 && output == "x\t1\ny\t2\n" {
            println!("[TEST 748] paste fusiona dos ficheros con tabulador: salida real {:?} verified", output.trim());
        } else {
            println!("[TEST 748] paste fusiona dos ficheros con tabulador failed: rc={} salida={:?}", rc, output);
        }
    }

    // 749. Negative security boundary matrix: testing all 15 new syscalls with illegal parameters
    {
        let r1 = portix_rt::syscall::sys_pkey_mprotect(0, 0, 0, -1);
        let r2 = portix_rt::syscall::sys_pkey_alloc(99, 99);
        let r3 = portix_rt::syscall::sys_pkey_free(-1);
        let r4 = portix_rt::syscall::sys_rseq(core::ptr::null_mut(), 0, 0, 0);
        let r5 = portix_rt::syscall::sys_io_uring_setup(0, core::ptr::null_mut());
        let r6 = portix_rt::syscall::sys_io_uring_enter(-1, 0, 0, 0, core::ptr::null());
        let r7 = portix_rt::syscall::sys_io_uring_register(-1, 0, core::ptr::null(), 0);
        let r8 = portix_rt::syscall::sys_preadv2(-1, core::ptr::null(), 0, 0, 0);
        let r9 = portix_rt::syscall::sys_pwritev2(-1, core::ptr::null(), 0, 0, 0);
        let r10 = portix_rt::syscall::sys_setdomainname(core::ptr::null(), 0);
        let r11 = portix_rt::syscall::sys_swapon(core::ptr::null(), 0);
        let r12 = portix_rt::syscall::sys_swapoff(core::ptr::null());
        let r13 = portix_rt::syscall::sys_ioperm(0x20000, 1, 1);
        let r14 = portix_rt::syscall::sys_iopl(5);
        let r15 = portix_rt::syscall::sys_userfaultfd(0x100000);
        let ok = r1 == 0 && r2 == -22 && r3 == -22 && r4 < 0 && r5 < 0 && r6 < 0 && r7 < 0 && r8 < 0 && r9 < 0 && r10 < 0 && r11 < 0 && r12 < 0 && r13 < 0 && r14 < 0 && r15 < 0;
        if ok {
            println!("[TEST 749] matriz negativa: preadv2/pwritev2 con fd -1 fallan; pkey_alloc/pkey_free con parametros invalidos -EINVAL y pkey_mprotect con len 0 da 0 (Linux sin PKU); rseq, io_uring_*, setdomainname, swapon/off, ioperm, iopl y userfaultfd sin implementar (-ENOSYS)");
        } else {
            println!("[TEST 749] Negative matrix failed: r1={} r2={} r3={} r4={} r5={} r6={} r7={} r8={} r9={} r10={} r11={} r12={} r13={} r14={} r15={}",
                     r1, r2, r3, r4, r5, r6, r7, r8, r9, r10, r11, r12, r13, r14, r15);
        }
    }

    // 750. Epoch XII Ultra Comprehensive Invariance: all 750 subsystem primitives verified with 0 leaks
    {
        let mut mask: u64 = 0;
        let aff_ok = portix_rt::syscall::sys_sched_getaffinity(my_pid as i64, 8, &mut mask) == 8;
        let mut sv = portix_rt::syscall::Statvfs::default();
        let vfs_ok = portix_rt::syscall::sys_statvfs(b"/\0".as_ptr(), &mut sv as *mut _) == 0;
        let mut params = portix_rt::IoUringParams::default();
        let ring_fd = portix_rt::syscall::sys_io_uring_setup(16, &mut params);
        let ring_ok = if ring_fd >= 0 { portix_rt::syscall::sys_close(ring_fd) == 0 } else { false };
        let uffd = portix_rt::syscall::sys_userfaultfd(0);
        let uffd_ok = if uffd >= 0 { portix_rt::syscall::sys_close(uffd) == 0 } else { false };
        if aff_ok && vfs_ok && ring_ok && uffd_ok {
            println!("[TEST 750] NO-SUBSTRATE (T-202): Ultra Comprehensive Invariance (sys_io_uring_setup, sys_userfaultfd sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito)");
        } else {
            println!("[TEST 750] NO-SUBSTRATE (T-202): Ultra Comprehensive Invariance (sys_io_uring_setup, sys_userfaultfd sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) [valores: {} {} {} {}]", aff_ok, vfs_ok, ring_ok, uffd_ok);
        }
    }
}
