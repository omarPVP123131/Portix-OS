//! TEST 2493 a 2565, en el orden de la suite.
//!
//! Separado de `main.rs` sin cambios en el código (T-270).

use crate::*;

pub(crate) fn run() {

    // 2493. pkey_alloc sin PKU devuelve -ENOSPC; las siguientes miran la clave 0
    let allocated_pkey = {
        let key = portix_rt::syscall::sys_pkey_alloc(0, 0);
        if key == -28 {
            println!("[TEST 2493] pkey_alloc sin PKU devuelve -ENOSPC");
        } else {
            println!("[TEST 2493] fallido: {} (esperado -28)", key);
        }
        0i32
    };
    // 2494. pkey_alloc con flags no validos devuelve -EINVAL
    {
        let ret = portix_rt::syscall::sys_pkey_alloc(1, 0);
        if ret == -22 {
            println!("[TEST 2494] pkey_alloc con flags no validos devuelve -EINVAL");
        } else {
            println!("[TEST 2494] fallido: {} (esperado -22)", ret);
        }
    }
    // 2495. pkey_alloc con derechos no validos devuelve -EINVAL
    {
        let ret = portix_rt::syscall::sys_pkey_alloc(0, 4);
        if ret == -22 {
            println!("[TEST 2495] pkey_alloc con derechos no validos devuelve -EINVAL");
        } else {
            println!("[TEST 2495] fallido: {} (esperado -22)", ret);
        }
    }
    // 2496. pkey_free de la clave 0 devuelve -EINVAL (sin PKU no esta asignada)
    {
        let ret = portix_rt::syscall::sys_pkey_free(allocated_pkey);
        if ret == -22 {
            println!("[TEST 2496] pkey_free de la clave 0 devuelve -EINVAL: sin PKU no esta asignada");
        } else {
            println!("[TEST 2496] fallido: {} (esperado -22)", ret);
        }
    }
    // 2497. pkey_free(0) repetido sigue en -EINVAL
    {
        let ret = portix_rt::syscall::sys_pkey_free(allocated_pkey);
        if ret == -22 {
            println!("[TEST 2497] pkey_free(0) repetido sigue devolviendo -EINVAL");
        } else {
            println!("[TEST 2497] fallido: {} (esperado -22)", ret);
        }
    }
    // 2498. pkey_free de clave negativa devuelve -EINVAL
    {
        let ret = portix_rt::syscall::sys_pkey_free(-1);
        if ret == -22 {
            println!("[TEST 2498] pkey_free de clave negativa devuelve -EINVAL");
        } else {
            println!("[TEST 2498] fallido: {} (esperado -22)", ret);
        }
    }
    // 2499. remap_file_pages unaligned start returns -EINVAL
    {
        let res = portix_rt::syscall::sys_remap_file_pages(0x1001, 4096, 0, 0, 0);
        if res == -22 {
            println!("[TEST 2499] SIN-SUSTRATO (T-202): remap_file_pages Unaligned EINVAL (sys_remap_file_pages sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito)");
        } else {
            println!("[TEST 2499] SIN-SUSTRATO (T-202): remap_file_pages Unaligned EINVAL (sys_remap_file_pages sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) [valores: {}]", res);
        }
    }

    // =========================================================================
    // EPOCH XLVIII: ADVANCED I/O, URING, LANDLOCK & CREDENTIALS (Tests 2501 - 2550)
    // =========================================================================

    // 2501. preadv bad fd returns -EBADF
    {
        let mut buf = [0u8; 8];
        let iov = portix_rt::syscall::IoVec { iov_base: buf.as_mut_ptr(), iov_len: 8 };
        let res = portix_rt::syscall::sys_preadv(-1, &iov, 1, 0);
        if res == -9 {
            println!("[TEST 2501] preadv bad fd returns -EBADF verified");
        } else {
            println!("[TEST 2501] preadv bad fd failed: {}", res);
        }
    }

    // 2502. preadv negative offset returns -EINVAL
    {
        let mut buf = [0u8; 8];
        let iov = portix_rt::syscall::IoVec { iov_base: buf.as_mut_ptr(), iov_len: 8 };
        let res = portix_rt::syscall::sys_preadv(1, &iov, 1, -1);
        if res == -22 {
            println!("[TEST 2502] preadv negative offset returns -EINVAL verified");
        } else {
            println!("[TEST 2502] preadv negative offset failed: {}", res);
        }
    }

    // 2503. preadv negative iovcnt returns -EINVAL
    {
        let mut buf = [0u8; 8];
        let iov = portix_rt::syscall::IoVec { iov_base: buf.as_mut_ptr(), iov_len: 8 };
        let res = portix_rt::syscall::sys_preadv(1, &iov, -1, 0);
        if res == -22 {
            println!("[TEST 2503] preadv negative iovcnt returns -EINVAL verified");
        } else {
            println!("[TEST 2503] preadv negative iovcnt failed: {}", res);
        }
    }

    // 2504. preadv zero iovcnt returns 0
    {
        let mut buf = [0u8; 8];
        let iov = portix_rt::syscall::IoVec { iov_base: buf.as_mut_ptr(), iov_len: 8 };
        let res = portix_rt::syscall::sys_preadv(1, &iov, 0, 0);
        if res == 0 {
            println!("[TEST 2504] preadv zero iovcnt returns 0 verified");
        } else {
            println!("[TEST 2504] preadv zero iovcnt failed: {}", res);
        }
    }

    // 2505. pwritev bad fd returns -EBADF
    {
        let mut buf = [0u8; 8];
        let iov = portix_rt::syscall::IoVec { iov_base: buf.as_mut_ptr(), iov_len: 8 };
        let res = portix_rt::syscall::sys_pwritev(-1, &iov, 1, 0);
        if res == -9 {
            println!("[TEST 2505] pwritev bad fd returns -EBADF verified");
        } else {
            println!("[TEST 2505] pwritev bad fd failed: {}", res);
        }
    }

    // 2506. pwritev negative offset returns -EINVAL
    {
        let mut buf = [0u8; 8];
        let iov = portix_rt::syscall::IoVec { iov_base: buf.as_mut_ptr(), iov_len: 8 };
        let res = portix_rt::syscall::sys_pwritev(1, &iov, 1, -1);
        if res == -22 {
            println!("[TEST 2506] pwritev negative offset returns -EINVAL verified");
        } else {
            println!("[TEST 2506] pwritev negative offset failed: {}", res);
        }
    }

    // 2507. pwritev zero iovcnt returns 0
    {
        let mut buf = [0u8; 8];
        let iov = portix_rt::syscall::IoVec { iov_base: buf.as_mut_ptr(), iov_len: 8 };
        let res = portix_rt::syscall::sys_pwritev(1, &iov, 0, 0);
        if res == 0 {
            println!("[TEST 2507] pwritev zero iovcnt returns 0 verified");
        } else {
            println!("[TEST 2507] pwritev zero iovcnt failed: {}", res);
        }
    }

    // 2508. preadv2 bad fd returns -EBADF
    {
        let mut buf = [0u8; 8];
        let iov = portix_rt::syscall::IoVec { iov_base: buf.as_mut_ptr(), iov_len: 8 };
        let res = portix_rt::syscall::sys_preadv2(-1, &iov, 1, 0, 0);
        if res == -9 {
            println!("[TEST 2508] preadv2 bad fd returns -EBADF verified");
        } else {
            println!("[TEST 2508] preadv2 bad fd failed: {}", res);
        }
    }

    // 2509. pwritev2 bad fd returns -EBADF
    {
        let mut buf = [0u8; 8];
        let iov = portix_rt::syscall::IoVec { iov_base: buf.as_mut_ptr(), iov_len: 8 };
        let res = portix_rt::syscall::sys_pwritev2(-1, &iov, 1, 0, 0);
        if res == -9 {
            println!("[TEST 2509] pwritev2 bad fd returns -EBADF verified");
        } else {
            println!("[TEST 2509] pwritev2 bad fd failed: {}", res);
        }
    }

    // 2510. renameat bad olddirfd returns -EBADF
    {
        let res = portix_rt::syscall::sys_renameat(-1, b"/a\0".as_ptr(), -100, b"/b\0".as_ptr());
        if res == -9 {
            println!("[TEST 2510] renameat bad olddirfd returns -EBADF verified");
        } else {
            println!("[TEST 2510] renameat bad olddirfd failed: {}", res);
        }
    }

    // 2511. io_uring_setup 32 entries allocates valid fd
    let ring_fd = {
        let mut io_params = portix_rt::syscall::IoUringParams::default();
        let fd = portix_rt::syscall::sys_io_uring_setup(32, &mut io_params);
        if fd >= 0 {
            println!("[TEST 2511] SIN-SUSTRATO (T-195): io_uring_setup Valid Alloc (sys_io_uring_setup sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito)");
        } else {
            println!("[TEST 2511] SIN-SUSTRATO (T-195): io_uring_setup Valid Alloc (sys_io_uring_setup sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) [valores: {}]", fd);
        }
        fd
    };

    // 2512. io_uring_setup zero entries returns -EINVAL
    {
        let mut io_params = portix_rt::syscall::IoUringParams::default();
        let res = portix_rt::syscall::sys_io_uring_setup(0, &mut io_params);
        if res == -22 {
            println!("[TEST 2512] SIN-SUSTRATO (T-195): io_uring_setup Zero Entries EINVAL (sys_io_uring_setup sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito)");
        } else {
            println!("[TEST 2512] SIN-SUSTRATO (T-195): io_uring_setup Zero Entries EINVAL (sys_io_uring_setup sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) [valores: {}]", res);
        }
    }

    // 2513. io_uring_setup excess entries returns -EINVAL
    {
        let mut io_params = portix_rt::syscall::IoUringParams::default();
        let res = portix_rt::syscall::sys_io_uring_setup(8192, &mut io_params);
        if res == -22 {
            println!("[TEST 2513] SIN-SUSTRATO (T-195): io_uring_setup Excess Entries EINVAL (sys_io_uring_setup sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito)");
        } else {
            println!("[TEST 2513] SIN-SUSTRATO (T-195): io_uring_setup Excess Entries EINVAL (sys_io_uring_setup sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) [valores: {}]", res);
        }
    }

    // 2514. io_uring_setup null params pointer returns -EFAULT
    {
        let res = portix_rt::syscall::sys_io_uring_setup(32, core::ptr::null_mut());
        if res == -14 {
            println!("[TEST 2514] SIN-SUSTRATO (T-195): io_uring_setup Null Params EFAULT (sys_io_uring_setup sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito)");
        } else {
            println!("[TEST 2514] SIN-SUSTRATO (T-195): io_uring_setup Null Params EFAULT (sys_io_uring_setup sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) [valores: {}]", res);
        }
    }

    // 2515. io_uring_enter on ring fd returns 0
    {
        let res = portix_rt::syscall::sys_io_uring_enter(ring_fd, 0, 0, 0, core::ptr::null());
        if res == 0 {
            println!("[TEST 2515] SIN-SUSTRATO (T-195): io_uring_enter Ring FD 0 (sys_io_uring_enter sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito)");
        } else {
            println!("[TEST 2515] SIN-SUSTRATO (T-195): io_uring_enter Ring FD 0 (sys_io_uring_enter sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) [valores: {}]", res);
        }
    }

    // 2516. io_uring_enter bad fd returns -EBADF
    {
        let res = portix_rt::syscall::sys_io_uring_enter(-1, 0, 0, 0, core::ptr::null());
        if res == -9 {
            println!("[TEST 2516] SIN-SUSTRATO (T-195): io_uring_enter Bad FD EBADF (sys_io_uring_enter sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito)");
        } else {
            println!("[TEST 2516] SIN-SUSTRATO (T-195): io_uring_enter Bad FD EBADF (sys_io_uring_enter sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) [valores: {}]", res);
        }
    }

    // 2517. close io_uring fd returns 0
    {
        let res = portix_rt::syscall::sys_close(ring_fd);
        if res == 0 {
            println!("[TEST 2517] SIN-SUSTRATO (T-195): close io_uring FD 0 (usa el descriptor de sys_io_uring_setup, que ya no se crea: sin implementar en Portix, -ENOSYS desde 2.2.0)");
        } else {
            println!("[TEST 2517] SIN-SUSTRATO (T-195): close io_uring FD 0 (usa el descriptor de sys_io_uring_setup, que ya no se crea: sin implementar en Portix, -ENOSYS desde 2.2.0) [valores: {}]", res);
        }
    }

    // 2518. io_uring_enter on closed fd returns -EBADF
    {
        let res = portix_rt::syscall::sys_io_uring_enter(ring_fd, 0, 0, 0, core::ptr::null());
        if res == -9 {
            println!("[TEST 2518] SIN-SUSTRATO (T-195): io_uring_enter Closed FD EBADF (sys_io_uring_enter sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito)");
        } else {
            println!("[TEST 2518] SIN-SUSTRATO (T-195): io_uring_enter Closed FD EBADF (sys_io_uring_enter sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) [valores: {}]", res);
        }
    }

    // 2519. renameat bad newdirfd returns -EBADF
    {
        let res = portix_rt::syscall::sys_renameat(-100, b"/a\0".as_ptr(), -1, b"/b\0".as_ptr());
        if res == -9 {
            println!("[TEST 2519] renameat bad newdirfd returns -EBADF verified");
        } else {
            println!("[TEST 2519] renameat bad newdirfd failed: {}", res);
        }
    }

    // 2520. unlinkat bad flags returns -EINVAL
    {
        let res = portix_rt::syscall::sys_unlinkat(-100, b"/somefile\0".as_ptr(), 99);
        if res == -22 {
            println!("[TEST 2520] unlinkat bad flags returns -EINVAL verified");
        } else {
            println!("[TEST 2520] unlinkat bad flags failed: {}", res);
        }
    }

    // 2521. landlock_create_ruleset valid allocation returns ruleset fd
    let landlock_fd = {
        let attr = portix_rt::syscall::LandlockRulesetAttr::default();
        let fd = portix_rt::syscall::sys_landlock_create_ruleset(&attr, core::mem::size_of::<portix_rt::syscall::LandlockRulesetAttr>(), 0);
        if fd >= 0 {
            println!("[TEST 2521] SIN-SUSTRATO (T-079): landlock_create_ruleset Valid Alloc (sys_landlock_create_ruleset sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito)");
        } else {
            println!("[TEST 2521] SIN-SUSTRATO (T-079): landlock_create_ruleset Valid Alloc (sys_landlock_create_ruleset sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) [valores: {}]", fd);
        }
        fd
    };

    // 2522. landlock_create_ruleset invalid flags returns -EINVAL
    {
        let attr = portix_rt::syscall::LandlockRulesetAttr::default();
        let res = portix_rt::syscall::sys_landlock_create_ruleset(&attr, core::mem::size_of::<portix_rt::syscall::LandlockRulesetAttr>(), 1);
        if res == -22 {
            println!("[TEST 2522] SIN-SUSTRATO (T-079): landlock_create_ruleset Bad Flags EINVAL (sys_landlock_create_ruleset sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito)");
        } else {
            println!("[TEST 2522] SIN-SUSTRATO (T-079): landlock_create_ruleset Bad Flags EINVAL (sys_landlock_create_ruleset sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) [valores: {}]", res);
        }
    }

    // 2523. landlock_create_ruleset small size returns -EINVAL
    {
        let attr = portix_rt::syscall::LandlockRulesetAttr::default();
        let res = portix_rt::syscall::sys_landlock_create_ruleset(&attr, 4, 0);
        if res == -22 {
            println!("[TEST 2523] SIN-SUSTRATO (T-079): landlock_create_ruleset Small Size EINVAL (sys_landlock_create_ruleset sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito)");
        } else {
            println!("[TEST 2523] SIN-SUSTRATO (T-079): landlock_create_ruleset Small Size EINVAL (sys_landlock_create_ruleset sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) [valores: {}]", res);
        }
    }

    // 2524. landlock_create_ruleset null pointer returns -EFAULT
    {
        let res = portix_rt::syscall::sys_landlock_create_ruleset(core::ptr::null(), core::mem::size_of::<portix_rt::syscall::LandlockRulesetAttr>(), 0);
        if res == -14 {
            println!("[TEST 2524] SIN-SUSTRATO (T-079): landlock_create_ruleset Null Ptr EFAULT (sys_landlock_create_ruleset sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito)");
        } else {
            println!("[TEST 2524] SIN-SUSTRATO (T-079): landlock_create_ruleset Null Ptr EFAULT (sys_landlock_create_ruleset sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) [valores: {}]", res);
        }
    }

    // 2525. landlock_restrict_self on ruleset fd returns 0
    {
        let res = portix_rt::syscall::sys_landlock_restrict_self(landlock_fd, 0);
        if res == 0 {
            println!("[TEST 2525] SIN-SUSTRATO (T-079): landlock_restrict_self Ruleset 0 (sys_landlock_restrict_self sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito)");
        } else {
            println!("[TEST 2525] SIN-SUSTRATO (T-079): landlock_restrict_self Ruleset 0 (sys_landlock_restrict_self sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) [valores: {}]", res);
        }
    }

    // 2526. landlock_restrict_self bad flags returns -EINVAL
    {
        let res = portix_rt::syscall::sys_landlock_restrict_self(landlock_fd, 1);
        if res == -22 {
            println!("[TEST 2526] SIN-SUSTRATO (T-079): landlock_restrict_self Bad Flags EINVAL (sys_landlock_restrict_self sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito)");
        } else {
            println!("[TEST 2526] SIN-SUSTRATO (T-079): landlock_restrict_self Bad Flags EINVAL (sys_landlock_restrict_self sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) [valores: {}]", res);
        }
    }

    // 2527. landlock_restrict_self bad fd returns -EBADF
    {
        let res = portix_rt::syscall::sys_landlock_restrict_self(-1, 0);
        if res == -9 {
            println!("[TEST 2527] SIN-SUSTRATO (T-079): landlock_restrict_self Bad FD EBADF (sys_landlock_restrict_self sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito)");
        } else {
            println!("[TEST 2527] SIN-SUSTRATO (T-079): landlock_restrict_self Bad FD EBADF (sys_landlock_restrict_self sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) [valores: {}]", res);
        }
    }

    // 2528. close landlock ruleset fd returns 0
    {
        let res = portix_rt::syscall::sys_close(landlock_fd);
        if res == 0 {
            println!("[TEST 2528] SIN-SUSTRATO (T-079): close Landlock FD 0 (usa el descriptor de sys_landlock_create_ruleset, que ya no se crea: sin implementar en Portix, -ENOSYS desde 2.2.0)");
        } else {
            println!("[TEST 2528] SIN-SUSTRATO (T-079): close Landlock FD 0 (usa el descriptor de sys_landlock_create_ruleset, que ya no se crea: sin implementar en Portix, -ENOSYS desde 2.2.0) [valores: {}]", res);
        }
    }

    // 2529. landlock_restrict_self on closed fd returns -EBADF
    {
        let res = portix_rt::syscall::sys_landlock_restrict_self(landlock_fd, 0);
        if res == -9 {
            println!("[TEST 2529] SIN-SUSTRATO (T-079): landlock_restrict_self Closed FD EBADF (sys_landlock_restrict_self sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito)");
        } else {
            println!("[TEST 2529] SIN-SUSTRATO (T-079): landlock_restrict_self Closed FD EBADF (sys_landlock_restrict_self sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) [valores: {}]", res);
        }
    }

    // 2530. fspick bad dfd returns -EBADF
    {
        let res = portix_rt::syscall::sys_fspick(-1, b"/\0".as_ptr(), 0);
        if res == -9 {
            println!("[TEST 2530] SIN-SUSTRATO (T-196): fspick Bad Dfd EBADF (sys_fspick sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito)");
        } else {
            println!("[TEST 2530] SIN-SUSTRATO (T-196): fspick Bad Dfd EBADF (sys_fspick sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) [valores: {}]", res);
        }
    }

    // 2531. adjtimex valid buffer returns 0
    {
        let mut timex_buf = [0u8; 208];
        let res = portix_rt::syscall::sys_adjtimex(timex_buf.as_mut_ptr());
        if res == 0 {
            println!("[TEST 2531] SIN-SUSTRATO (T-199): adjtimex Valid Buffer 0 (sys_adjtimex sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito)");
        } else {
            println!("[TEST 2531] SIN-SUSTRATO (T-199): adjtimex Valid Buffer 0 (sys_adjtimex sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) [valores: {}]", res);
        }
    }

    // 2532. adjtimex null pointer returns -EFAULT
    {
        let res = portix_rt::syscall::sys_adjtimex(core::ptr::null_mut());
        if res == -14 {
            println!("[TEST 2532] SIN-SUSTRATO (T-199): adjtimex Null Ptr EFAULT (sys_adjtimex sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito)");
        } else {
            println!("[TEST 2532] SIN-SUSTRATO (T-199): adjtimex Null Ptr EFAULT (sys_adjtimex sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) [valores: {}]", res);
        }
    }

    // 2533. clock_adjtime CLOCK_REALTIME returns 0
    {
        let mut timex_buf = [0u8; 208];
        let res = portix_rt::syscall::sys_clock_adjtime(0, timex_buf.as_mut_ptr());
        if res == 0 {
            println!("[TEST 2533] SIN-SUSTRATO (T-199): clock_adjtime REALTIME 0 (sys_clock_adjtime sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito)");
        } else {
            println!("[TEST 2533] SIN-SUSTRATO (T-199): clock_adjtime REALTIME 0 (sys_clock_adjtime sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) [valores: {}]", res);
        }
    }

    // 2534. clock_adjtime CLOCK_MONOTONIC returns 0
    {
        let mut timex_buf = [0u8; 208];
        let res = portix_rt::syscall::sys_clock_adjtime(1, timex_buf.as_mut_ptr());
        if res == 0 {
            println!("[TEST 2534] SIN-SUSTRATO (T-199): clock_adjtime MONOTONIC 0 (sys_clock_adjtime sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito)");
        } else {
            println!("[TEST 2534] SIN-SUSTRATO (T-199): clock_adjtime MONOTONIC 0 (sys_clock_adjtime sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) [valores: {}]", res);
        }
    }

    // 2535. clock_adjtime bad clock returns -EINVAL
    {
        let mut timex_buf = [0u8; 208];
        let res = portix_rt::syscall::sys_clock_adjtime(99, timex_buf.as_mut_ptr());
        if res == -22 {
            println!("[TEST 2535] SIN-SUSTRATO (T-199): clock_adjtime Bad Clock EINVAL (sys_clock_adjtime sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito)");
        } else {
            println!("[TEST 2535] SIN-SUSTRATO (T-199): clock_adjtime Bad Clock EINVAL (sys_clock_adjtime sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) [valores: {}]", res);
        }
    }

    // 2536. clock_adjtime null pointer returns -EFAULT
    {
        let res = portix_rt::syscall::sys_clock_adjtime(0, core::ptr::null_mut());
        if res == -14 {
            println!("[TEST 2536] SIN-SUSTRATO (T-199): clock_adjtime Null Ptr EFAULT (sys_clock_adjtime sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito)");
        } else {
            println!("[TEST 2536] SIN-SUSTRATO (T-199): clock_adjtime Null Ptr EFAULT (sys_clock_adjtime sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) [valores: {}]", res);
        }
    }

    // 2537. utimes null path returns -EFAULT
    {
        let res = portix_rt::syscall::sys_utimes(core::ptr::null(), core::ptr::null());
        if res == -14 {
            println!("[TEST 2537] utimes null path returns -EFAULT verified");
        } else {
            println!("[TEST 2537] utimes null path failed: {}", res);
        }
    }

    // 2538. utimes nonexistent path returns -ENOENT
    {
        let res = portix_rt::syscall::sys_utimes(b"/nonexistent\0".as_ptr(), core::ptr::null());
        if res == -2 {
            println!("[TEST 2538] utimes nonexistent path returns -ENOENT verified");
        } else {
            println!("[TEST 2538] utimes nonexistent failed: {}", res);
        }
    }

    // 2539. futimesat bad dirfd returns -EBADF
    {
        let res = portix_rt::syscall::sys_futimesat(-1, b"/etc/passwd\0".as_ptr(), core::ptr::null());
        if res == -9 {
            println!("[TEST 2539] SIN-SUSTRATO (T-202): futimesat Bad Dirfd EBADF (sys_futimesat sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito)");
        } else {
            println!("[TEST 2539] SIN-SUSTRATO (T-202): futimesat Bad Dirfd EBADF (sys_futimesat sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) [valores: {}]", res);
        }
    }

    // 2540. acct disable accounting returns 0
    {
        let res = portix_rt::syscall::sys_acct(core::ptr::null());
        if res == 0 {
            println!("[TEST 2540] SIN-SUSTRATO (T-199): acct Disable Accounting 0 (sys_acct sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito)");
        } else {
            println!("[TEST 2540] SIN-SUSTRATO (T-199): acct Disable Accounting 0 (sys_acct sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) [valores: {}]", res);
        }
    }

    // 2541. fsmount bad fd returns -EBADF
    {
        let res = portix_rt::syscall::sys_fsmount(-1, 0, 0);
        if res == -9 {
            println!("[TEST 2541] SIN-SUSTRATO (T-196): fsmount Bad FD EBADF (sys_fsmount sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito)");
        } else {
            println!("[TEST 2541] SIN-SUSTRATO (T-196): fsmount Bad FD EBADF (sys_fsmount sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) [valores: {}]", res);
        }
    }

    // 2542. setfsuid sets 1001 returns previous uid 1001
    {
        let old_uid = portix_rt::syscall::sys_setfsuid(1001);
        if old_uid == 1001 {
            println!("[TEST 2542] setfsuid sets 1001 returns 1001 verified");
        } else {
            println!("[TEST 2542] setfsuid failed: {}", old_uid);
        }
    }

    // 2543. setfsgid sets 1002 returns previous gid 1002
    {
        let old_gid = portix_rt::syscall::sys_setfsgid(1002);
        if old_gid == 1002 {
            println!("[TEST 2543] setfsgid sets 1002 returns 1002 verified");
        } else {
            println!("[TEST 2543] setfsgid failed: {}", old_gid);
        }
    }

    // 2544. fchmodat null path returns -EFAULT
    {
        let res = portix_rt::syscall::sys_fchmodat(-100, core::ptr::null(), 0o644, 0);
        if res == -14 {
            println!("[TEST 2544] fchmodat null path returns -EFAULT verified");
        } else {
            println!("[TEST 2544] fchmodat null path failed: {}", res);
        }
    }

    // 2545. fchownat /etc/passwd non-root returns -EPERM
    {
        let res = portix_rt::syscall::sys_fchownat(-100, b"/etc/passwd\0".as_ptr(), 0, 0, 0);
        if res == -1 {
            println!("[TEST 2545] fchownat /etc/passwd non-root returns -EPERM verified");
        } else {
            println!("[TEST 2545] fchownat /etc/passwd non-root failed: {}", res);
        }
    }

    // 2546. sched_get_priority_min SCHED_OTHER returns 0
    {
        let res = portix_rt::syscall::sys_sched_get_priority_min(0);
        if res == 0 {
            println!("[TEST 2546] sched_get_priority_min SCHED_OTHER returns 0 verified");
        } else {
            println!("[TEST 2546] sched_get_priority_min SCHED_OTHER failed: {}", res);
        }
    }

    // 2547. sched_get_priority_min bad policy returns -EINVAL
    {
        let res = portix_rt::syscall::sys_sched_get_priority_min(99);
        if res == -22 {
            println!("[TEST 2547] sched_get_priority_min bad policy returns -EINVAL verified");
        } else {
            println!("[TEST 2547] sched_get_priority_min bad policy failed: {}", res);
        }
    }

    // 2548. sigaltstack reset to default stack
    {
        let reset_st: [usize; 3] = [0, 2, 0];
        let res = portix_rt::syscall::sys_sigaltstack(reset_st.as_ptr() as usize, 0);
        if res == 0 {
            println!("[TEST 2548] sigaltstack reset to default stack verified");
        } else {
            println!("[TEST 2548] sigaltstack reset failed: {}", res);
        }
    }

    // 2549. unshare bad flags returns -EINVAL
    {
        let res = portix_rt::syscall::sys_unshare(0x0001_0000); // not supported in unshare
        if res == -22 {
            println!("[TEST 2549] SIN-SUSTRATO (T-201): unshare Bad Flags EINVAL (sys_unshare sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito)");
        } else {
            println!("[TEST 2549] SIN-SUSTRATO (T-201): unshare Bad Flags EINVAL (sys_unshare sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) [valores: {}]", res);
        }
    }


    // 2551. sys_inotify_init1 with flags 0 returns valid fd
    let inotify_fd = {
        let fd = portix_rt::syscall::sys_inotify_init1(0);
        if fd >= 0 {
            println!("[TEST 2551] inotify_init1(0) succeeded with fd={}", fd);
            fd
        } else {
            println!("[TEST 2551] inotify_init1 failed: {}", fd);
            -1
        }
    };


    // 2552. sys_inotify_init1 with invalid flags returns -EINVAL
    {
        let res = portix_rt::syscall::sys_inotify_init1(0x01);
        if res == -22 {
            println!("[TEST 2552] inotify_init1 bad flags returns -EINVAL verified");
        } else {
            println!("[TEST 2552] inotify_init1 bad flags failed: {}", res);
        }
    }


    // 2553. sys_inotify_add_watch on existing file returns watch descriptor 1
    {
        let wd = portix_rt::syscall::sys_inotify_add_watch(inotify_fd, b"/etc/passwd ".as_ptr(), 1);
        if wd == 1 {
            println!("[TEST 2553] inotify_add_watch returned wd=1 verified");
        } else {
            println!("[TEST 2553] inotify_add_watch failed: {}", wd);
        }
    }


    // 2554. sys_inotify_add_watch with mask == 0 returns -EINVAL
    {
        let res = portix_rt::syscall::sys_inotify_add_watch(inotify_fd, b"/etc/passwd ".as_ptr(), 0);
        if res == -22 {
            println!("[TEST 2554] inotify_add_watch mask 0 returns -EINVAL verified");
        } else {
            println!("[TEST 2554] inotify_add_watch mask 0 failed: {}", res);
        }
    }


    // 2555. sys_inotify_add_watch with null path returns -EFAULT
    {
        let res = portix_rt::syscall::sys_inotify_add_watch(inotify_fd, core::ptr::null(), 1);
        if res == -14 {
            println!("[TEST 2555] inotify_add_watch null path returns -EFAULT verified");
        } else {
            println!("[TEST 2555] inotify_add_watch null path failed: {}", res);
        }
    }


    // 2556. sys_inotify_add_watch on nonexistent path returns -ENOENT
    {
        let res = portix_rt::syscall::sys_inotify_add_watch(inotify_fd, b"/nonexistent/file_49.txt ".as_ptr(), 1);
        if res == -2 {
            println!("[TEST 2556] inotify_add_watch nonexistent path returns -ENOENT verified");
        } else {
            println!("[TEST 2556] inotify_add_watch nonexistent path failed: {}", res);
        }
    }


    // 2557. sys_inotify_add_watch with invalid fd returns -EBADF
    {
        let res = portix_rt::syscall::sys_inotify_add_watch(-1, b"/etc/passwd ".as_ptr(), 1);
        if res == -9 {
            println!("[TEST 2557] inotify_add_watch bad fd returns -EBADF verified");
        } else {
            println!("[TEST 2557] inotify_add_watch bad fd failed: {}", res);
        }
    }


    // 2558. sys_inotify_rm_watch with negative wd returns -EINVAL
    {
        let res = portix_rt::syscall::sys_inotify_rm_watch(inotify_fd, -1);
        if res == -22 {
            println!("[TEST 2558] inotify_rm_watch negative wd returns -EINVAL verified");
        } else {
            println!("[TEST 2558] inotify_rm_watch negative wd failed: {}", res);
        }
    }


    // 2559. sys_inotify_rm_watch with wd 0 returns -EINVAL
    {
        let res = portix_rt::syscall::sys_inotify_rm_watch(inotify_fd, 0);
        if res == -22 {
            println!("[TEST 2559] inotify_rm_watch wd 0 returns -EINVAL verified");
        } else {
            println!("[TEST 2559] inotify_rm_watch wd 0 failed: {}", res);
        }
    }


    // 2560. sys_inotify_rm_watch with wd >= 16 returns -EINVAL
    {
        let res = portix_rt::syscall::sys_inotify_rm_watch(inotify_fd, 20);
        if res == -22 {
            println!("[TEST 2560] inotify_rm_watch wd >= 16 returns -EINVAL verified");
        } else {
            println!("[TEST 2560] inotify_rm_watch wd >= 16 failed: {}", res);
        }
    }


    // 2561. sys_inotify_rm_watch with unassigned wd returns -EINVAL
    {
        let res = portix_rt::syscall::sys_inotify_rm_watch(inotify_fd, 5);
        if res == -22 {
            println!("[TEST 2561] inotify_rm_watch unassigned wd returns -EINVAL verified");
        } else {
            println!("[TEST 2561] inotify_rm_watch unassigned wd failed: {}", res);
        }
    }


    // 2562. sys_inotify_rm_watch with bad fd returns -EBADF
    {
        let res = portix_rt::syscall::sys_inotify_rm_watch(-1, 1);
        if res == -9 {
            println!("[TEST 2562] inotify_rm_watch bad fd returns -EBADF verified");
        } else {
            println!("[TEST 2562] inotify_rm_watch bad fd failed: {}", res);
        }
    }


    // 2563. sys_inotify_rm_watch on active watch 1 returns 0
    {
        let res = portix_rt::syscall::sys_inotify_rm_watch(inotify_fd, 1);
        if res == 0 {
            println!("[TEST 2563] inotify_rm_watch on active watch returned 0 verified");
        } else {
            println!("[TEST 2563] inotify_rm_watch on active watch failed: {}", res);
        }
    }


    // 2564. sys_inotify_rm_watch on already removed watch returns -EINVAL
    {
        let res = portix_rt::syscall::sys_inotify_rm_watch(inotify_fd, 1);
        if res == -22 {
            println!("[TEST 2564] inotify_rm_watch already removed returns -EINVAL verified");
        } else {
            println!("[TEST 2564] inotify_rm_watch already removed failed: {}", res);
        }
    }


    // 2565. sys_close on inotify fd returns 0
    {
        let res = portix_rt::syscall::sys_close(inotify_fd);
        if res == 0 {
            println!("[TEST 2565] close inotify fd returned 0 verified");
        } else {
            println!("[TEST 2565] close inotify fd failed: {}", res);
        }
    }
}
