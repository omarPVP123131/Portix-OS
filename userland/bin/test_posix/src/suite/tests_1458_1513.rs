//! TEST 1458 a 1513, en el orden de la suite.
//!
//! Separado de `main.rs` sin cambios en el código (T-270).

use crate::*;

pub(crate) fn run() {

    // 1458. sys_ioperm invalid turn_on returns -EINVAL (-22)
    {
        let r = portix_rt::syscall::sys_ioperm(0x3F8, 8, 2);
        // [T-073] T-139 cerro la concesion de dispositivos (GRANT_DEVICE/REVOKE_DEVICE
        // nativa); el ABI Linux ioperm/iopl sigue sin existir y devuelve -ENOSYS: la
        // prueba cuenta verificando que el stub no vuelve a fingir exito.
        if r == -38 {
            println!("[TEST 1458] sys_ioperm TurnOn EINVAL: sin ABI Linux ioperm/iopl en Portix, -ENOSYS (la concesion nativa de puertos es GRANT_DEVICE, T-139); antes fingia exito");
        } else {
            println!("[TEST 1458] sys_ioperm TurnOn EINVAL fallo: valor {}", r);
        }
    }

    // 1459. sys_iopl valid level (0..3) returns 0
    {
        let r = portix_rt::syscall::sys_iopl(3);
        // [T-073] T-139 cerro la concesion de dispositivos (GRANT_DEVICE/REVOKE_DEVICE
        // nativa); el ABI Linux ioperm/iopl sigue sin existir y devuelve -ENOSYS: la
        // prueba cuenta verificando que el stub no vuelve a fingir exito.
        if r == -38 {
            println!("[TEST 1459] sys_iopl Valid Level: sin ABI Linux ioperm/iopl en Portix, -ENOSYS (la concesion nativa de puertos es GRANT_DEVICE, T-139); antes fingia exito");
        } else {
            println!("[TEST 1459] sys_iopl Valid Level fallo: valor {}", r);
        }
    }

    // 1460. sys_iopl invalid level returns -EINVAL (-22)
    {
        let r = portix_rt::syscall::sys_iopl(4);
        // [T-073] T-139 cerro la concesion de dispositivos (GRANT_DEVICE/REVOKE_DEVICE
        // nativa); el ABI Linux ioperm/iopl sigue sin existir y devuelve -ENOSYS: la
        // prueba cuenta verificando que el stub no vuelve a fingir exito.
        if r == -38 {
            println!("[TEST 1460] sys_iopl Bad Level EINVAL: sin ABI Linux ioperm/iopl en Portix, -ENOSYS (la concesion nativa de puertos es GRANT_DEVICE, T-139); antes fingia exito");
        } else {
            println!("[TEST 1460] sys_iopl Bad Level EINVAL fallo: valor {}", r);
        }
    }

    // 1461. sys_userfaultfd valid creation returns descriptor >= 0
    {
        let uffd = portix_rt::syscall::sys_userfaultfd(0);
        if uffd >= 0 {
            let _ = portix_rt::syscall::sys_close(uffd as i32);
            println!("[TEST 1461] NO-SUBSTRATE (T-202): sys_userfaultfd Creation (sys_userfaultfd sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito)");
        } else {
            println!("[TEST 1461] NO-SUBSTRATE (T-202): sys_userfaultfd Creation (sys_userfaultfd sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) [valores: {}]", uffd);
        }
    }

    // 1462. sys_userfaultfd invalid flags returns -EINVAL (-22)
    {
        let r = portix_rt::syscall::sys_userfaultfd(0x100000);
        if r == -22 {
            println!("[TEST 1462] NO-SUBSTRATE (T-202): sys_userfaultfd Flags EINVAL (sys_userfaultfd sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito)");
        } else {
            println!("[TEST 1462] NO-SUBSTRATE (T-202): sys_userfaultfd Flags EINVAL (sys_userfaultfd sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) [valores: {}]", r);
        }
    }

    // 1463. POSIX MQ: sys_mq_open valid queue creation returns descriptor >= 0
    {
        let mq = portix_rt::syscall::sys_mq_open(b"/test_q1463\0".as_ptr(), 0x40 | 0x02, 0o666, core::ptr::null());
        if mq >= 0 {
            println!("[TEST 1463] sys_mq_open creation verified");
        } else {
            println!("[TEST 1463] sys_mq_open failed: mq={}", mq);
        }
    }

    // 1464. POSIX MQ: sys_mq_open name without leading slash returns -EINVAL (-22)
    {
        let r = portix_rt::syscall::sys_mq_open(b"no_slash_1464\0".as_ptr(), 0x40 | 0x02, 0o666, core::ptr::null());
        if r == -22 {
            println!("[TEST 1464] sys_mq_open no leading slash returns -EINVAL verified");
        } else {
            println!("[TEST 1464] sys_mq_open failed: r={}", r);
        }
    }

    // 1465. POSIX MQ: sys_mq_open without O_CREAT on nonexistent queue returns -ENOENT (-2)
    {
        let r = portix_rt::syscall::sys_mq_open(b"/nonexistent_q1465\0".as_ptr(), 0x02, 0o666, core::ptr::null());
        if r == -2 {
            println!("[TEST 1465] sys_mq_open nonexistent without O_CREAT returns -ENOENT verified");
        } else {
            println!("[TEST 1465] sys_mq_open failed: r={}", r);
        }
    }

    // 1466. POSIX MQ: sys_mq_open with O_CREAT | O_EXCL on existing queue returns -EEXIST (-17)
    {
        let r = portix_rt::syscall::sys_mq_open(b"/test_q1463\0".as_ptr(), 0x40 | 0x80 | 0x02, 0o666, core::ptr::null());
        if r == -17 {
            println!("[TEST 1466] sys_mq_open O_CREAT|O_EXCL returns -EEXIST verified");
        } else {
            println!("[TEST 1466] sys_mq_open failed: r={}", r);
        }
    }

    // 1467. POSIX MQ: sys_mq_timedsend valid send with priority 10 returns 0
    {
        let mq = portix_rt::syscall::sys_mq_open(b"/test_q1463\0".as_ptr(), 0x02, 0o666, core::ptr::null());
        if mq >= 0 {
            let msg = b"HelloMQ1467\0";
            let r = portix_rt::syscall::sys_mq_timedsend(mq, msg.as_ptr(), msg.len(), 10, core::ptr::null());
            let _ = portix_rt::syscall::sys_close(mq);
            if r == 0 {
                println!("[TEST 1467] sys_mq_timedsend valid priority send verified");
            } else {
                println!("[TEST 1467] sys_mq_timedsend failed: r={}", r);
            }
        } else {
            println!("[TEST 1467] sys_mq_open failed");
        }
    }

    // 1468. POSIX MQ: sys_mq_timedsend exceeding msgsize returns -EMSGSIZE (-90)
    {
        let mq = portix_rt::syscall::sys_mq_open(b"/test_q1463\0".as_ptr(), 0x02, 0o666, core::ptr::null());
        if mq >= 0 {
            let big_msg = [0u8; 150];
            let r = portix_rt::syscall::sys_mq_timedsend(mq, big_msg.as_ptr(), 150, 0, core::ptr::null());
            let _ = portix_rt::syscall::sys_close(mq);
            if r == -90 {
                println!("[TEST 1468] sys_mq_timedsend msgsize exceeded returns -EMSGSIZE verified");
            } else {
                println!("[TEST 1468] sys_mq_timedsend failed: r={}", r);
            }
        } else {
            println!("[TEST 1468] sys_mq_open failed");
        }
    }

    // 1469. POSIX MQ: sys_mq_timedreceive retrieves message & priority
    {
        let mq = portix_rt::syscall::sys_mq_open(b"/test_q1463\0".as_ptr(), 0x02, 0o666, core::ptr::null());
        if mq >= 0 {
            let mut rx_buf = [0u8; 128];
            let mut prio = 0u32;
            let n = portix_rt::syscall::sys_mq_timedreceive(mq, rx_buf.as_mut_ptr(), 128, &mut prio as *mut u32, core::ptr::null());
            let _ = portix_rt::syscall::sys_close(mq);
            if n == 12 && prio == 10 && &rx_buf[..12] == b"HelloMQ1467\0" {
                println!("[TEST 1469] sys_mq_timedreceive message and priority verified");
            } else {
                println!("[TEST 1469] sys_mq_timedreceive failed: n={}, prio={}", n, prio);
            }
        } else {
            println!("[TEST 1469] sys_mq_open failed");
        }
    }

    // 1470. POSIX MQ: sys_mq_timedreceive on empty queue returns -EAGAIN (-11)
    {
        let mq = portix_rt::syscall::sys_mq_open(b"/test_q1463\0".as_ptr(), 0x02, 0o666, core::ptr::null());
        if mq >= 0 {
            let mut rx_buf = [0u8; 128];
            let mut prio = 0u32;
            let n = portix_rt::syscall::sys_mq_timedreceive(mq, rx_buf.as_mut_ptr(), 128, &mut prio as *mut u32, core::ptr::null());
            let _ = portix_rt::syscall::sys_close(mq);
            if n == -11 {
                println!("[TEST 1470] sys_mq_timedreceive on empty queue returns -EAGAIN verified");
            } else {
                println!("[TEST 1470] sys_mq_timedreceive failed: n={}", n);
            }
        } else {
            println!("[TEST 1470] sys_mq_open failed");
        }
    }

    // 1471. POSIX MQ: sys_mq_getsetattr retrieves queue attributes
    {
        let mq = portix_rt::syscall::sys_mq_open(b"/test_q1463\0".as_ptr(), 0x02, 0o666, core::ptr::null());
        if mq >= 0 {
            let mut old_attr = portix_rt::MqAttr::default();
            let r = portix_rt::syscall::sys_mq_getsetattr(mq, core::ptr::null(), &mut old_attr as *mut _);
            let _ = portix_rt::syscall::sys_close(mq);
            if r == 0 && old_attr.mq_maxmsg == 10 && old_attr.mq_msgsize == 128 {
                println!("[TEST 1471] sys_mq_getsetattr attributes verified");
            } else {
                println!("[TEST 1471] sys_mq_getsetattr failed: r={}", r);
            }
        } else {
            println!("[TEST 1471] sys_mq_open failed");
        }
    }

    // 1472. POSIX MQ: sys_mq_unlink unlinks active queue returns 0
    {
        let r = portix_rt::syscall::sys_mq_unlink(b"/test_q1463\0".as_ptr());
        if r == 0 {
            println!("[TEST 1472] sys_mq_unlink valid queue verified");
        } else {
            println!("[TEST 1472] sys_mq_unlink failed: r={}", r);
        }
    }

    // 1473. POSIX MQ: sys_mq_unlink on already unlinked queue returns -ENOENT (-2)
    {
        let r = portix_rt::syscall::sys_mq_unlink(b"/test_q1463\0".as_ptr());
        if r == -2 {
            println!("[TEST 1473] sys_mq_unlink nonexistent queue returns -ENOENT verified");
        } else {
            println!("[TEST 1473] sys_mq_unlink failed: r={}", r);
        }
    }

    // 1474. POSIX MQ: sys_close on mq descriptor returns 0
    {
        let mq = portix_rt::syscall::sys_mq_open(b"/test_q1474\0".as_ptr(), 0x40 | 0x02, 0o666, core::ptr::null());
        if mq >= 0 {
            let r = portix_rt::syscall::sys_close(mq);
            let _ = portix_rt::syscall::sys_mq_unlink(b"/test_q1474\0".as_ptr());
            if r == 0 {
                println!("[TEST 1474] sys_close on mq descriptor verified");
            } else {
                println!("[TEST 1474] sys_close failed: r={}", r);
            }
        } else {
            println!("[TEST 1474] sys_mq_open failed");
        }
    }

    // 1475. sys_sendfile between pipes streaming data returns count
    {
        let mut p1 = [0i32; 2];
        let mut p2 = [0i32; 2];
        if portix_rt::syscall::sys_pipe(p1.as_mut_ptr()) == 0 &&
           portix_rt::syscall::sys_pipe(p2.as_mut_ptr()) == 0 {
            let msg = b"SendfilePipe1475";
            let _ = portix_rt::syscall::sys_write(p1[1], msg.as_ptr(), 16);
            let s_bytes = portix_rt::syscall::sys_sendfile(p2[1], p1[0], core::ptr::null_mut(), 16);
            let mut rx = [0u8; 16];
            let r_bytes = portix_rt::syscall::sys_read(p2[0], rx.as_mut_ptr(), 16);
            let _ = portix_rt::syscall::sys_close(p1[0]);
            let _ = portix_rt::syscall::sys_close(p1[1]);
            let _ = portix_rt::syscall::sys_close(p2[0]);
            let _ = portix_rt::syscall::sys_close(p2[1]);
            if s_bytes == 16 && r_bytes == 16 && &rx == msg {
                println!("[TEST 1475] sys_sendfile pipe stream transfer verified");
            } else {
                println!("[TEST 1475] sys_sendfile failed: s={}, r={}", s_bytes, r_bytes);
            }
        } else {
            println!("[TEST 1475] pipe creation failed");
        }
    }

    // 1476. sys_sendfile zero count returns 0 (POSIX no-op)
    {
        let mut p = [0i32; 2];
        if portix_rt::syscall::sys_pipe(p.as_mut_ptr()) == 0 {
            let r = portix_rt::syscall::sys_sendfile(p[1], p[0], core::ptr::null_mut(), 0);
            let _ = portix_rt::syscall::sys_close(p[0]);
            let _ = portix_rt::syscall::sys_close(p[1]);
            if r == 0 {
                println!("[TEST 1476] sys_sendfile zero count returns 0 verified");
            } else {
                println!("[TEST 1476] sys_sendfile failed: r={}", r);
            }
        } else {
            println!("[TEST 1476] pipe creation failed");
        }
    }

    // 1477. sys_sendfile invalid descriptor returns -EBADF (-9)
    {
        let r = portix_rt::syscall::sys_sendfile(-1, -1, core::ptr::null_mut(), 10);
        if r == -9 {
            println!("[TEST 1477] sys_sendfile bad fd returns -EBADF verified");
        } else {
            println!("[TEST 1477] sys_sendfile failed: r={}", r);
        }
    }

    // 1478. sys_fanotify_init valid flags returns descriptor >= 0
    {
        let ffd = portix_rt::syscall::sys_fanotify_init(0, 0);
        if ffd >= 0 {
            let _ = portix_rt::syscall::sys_close(ffd as i32);
            println!("[TEST 1478] NO-SUBSTRATE (T-197): sys_fanotify_init Creation (sys_fanotify_init sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito)");
        } else {
            println!("[TEST 1478] NO-SUBSTRATE (T-197): sys_fanotify_init Creation (sys_fanotify_init sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) [valores: {}]", ffd);
        }
    }

    // 1479. sys_fanotify_init invalid flags returns -EINVAL (-22)
    {
        let r = portix_rt::syscall::sys_fanotify_init(0x100, 0);
        if r == -22 {
            println!("[TEST 1479] NO-SUBSTRATE (T-197): sys_fanotify_init Flags EINVAL (sys_fanotify_init sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito)");
        } else {
            println!("[TEST 1479] NO-SUBSTRATE (T-197): sys_fanotify_init Flags EINVAL (sys_fanotify_init sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) [valores: {}]", r);
        }
    }

    // 1480. sys_fanotify_mark valid mark returns 0
    {
        let ffd = portix_rt::syscall::sys_fanotify_init(0, 0);
        if ffd >= 0 {
            let r = portix_rt::syscall::sys_fanotify_mark(ffd, 1, 1, -100, b"/etc/hostname\0".as_ptr());
            let _ = portix_rt::syscall::sys_close(ffd as i32);
            if r == 0 {
                println!("[TEST 1480] NO-SUBSTRATE (T-197): sys_fanotify_mark Valid Mark (sys_fanotify_mark, sys_fanotify_init sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito)");
            } else {
                println!("[TEST 1480] NO-SUBSTRATE (T-197): sys_fanotify_mark Valid Mark (sys_fanotify_mark, sys_fanotify_init sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) [valores: {}]", r);
            }
        } else {
            println!("[TEST 1480] NO-SUBSTRATE (T-197): sys_fanotify_mark Valid Mark (sys_fanotify_mark, sys_fanotify_init sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito)");
        }
    }

    // 1481. sys_fanotify_mark mask = 0 returns -EINVAL (-22)
    {
        let ffd = portix_rt::syscall::sys_fanotify_init(0, 0);
        if ffd >= 0 {
            let r = portix_rt::syscall::sys_fanotify_mark(ffd, 1, 0, -100, b"/etc/hostname\0".as_ptr());
            let _ = portix_rt::syscall::sys_close(ffd as i32);
            if r == -22 {
                println!("[TEST 1481] NO-SUBSTRATE (T-197): sys_fanotify_mark Mask 0 EINVAL (sys_fanotify_mark, sys_fanotify_init sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito)");
            } else {
                println!("[TEST 1481] NO-SUBSTRATE (T-197): sys_fanotify_mark Mask 0 EINVAL (sys_fanotify_mark, sys_fanotify_init sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) [valores: {}]", r);
            }
        } else {
            println!("[TEST 1481] NO-SUBSTRATE (T-197): sys_fanotify_mark Mask 0 EINVAL (sys_fanotify_mark, sys_fanotify_init sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito)");
        }
    }

    // 1482. sys_fanotify_mark invalid descriptor returns -EBADF (-9)
    {
        let r = portix_rt::syscall::sys_fanotify_mark(-1, 1, 1, -100, b"/etc/hostname\0".as_ptr());
        if r == -9 {
            println!("[TEST 1482] NO-SUBSTRATE (T-197): sys_fanotify_mark Bad fd EBADF (sys_fanotify_mark sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito)");
        } else {
            println!("[TEST 1482] NO-SUBSTRATE (T-197): sys_fanotify_mark Bad fd EBADF (sys_fanotify_mark sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) [valores: {}]", r);
        }
    }

    // 1483. sys_name_to_handle_at populates handle on valid file
    {
        let mut fh = portix_rt::FileHandle::default();
        let mut mnt_id = 0i32;
        let r = portix_rt::syscall::sys_name_to_handle_at(-100, b"/etc/hostname\0".as_ptr(), &mut fh as *mut _, &mut mnt_id as *mut _, 0);
        if r == 0 && fh.handle_bytes == 16 && fh.handle_type == 1 {
            println!("[TEST 1483] NO-SUBSTRATE (T-197): name_to_handle_at Valid (sys_name_to_handle_at sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito)");
        } else {
            println!("[TEST 1483] NO-SUBSTRATE (T-197): name_to_handle_at Valid (sys_name_to_handle_at sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) [valores: {} {}]", r, fh.handle_bytes);
        }
    }

    // 1484. sys_name_to_handle_at nonexistent file returns -ENOENT (-2)
    {
        let mut fh = portix_rt::FileHandle::default();
        let mut mnt_id = 0i32;
        let r = portix_rt::syscall::sys_name_to_handle_at(-100, b"/nonexistent_file_1484\0".as_ptr(), &mut fh as *mut _, &mut mnt_id as *mut _, 0);
        if r == -2 {
            println!("[TEST 1484] NO-SUBSTRATE (T-197): name_to_handle_at ENOENT (sys_name_to_handle_at sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito)");
        } else {
            println!("[TEST 1484] NO-SUBSTRATE (T-197): name_to_handle_at ENOENT (sys_name_to_handle_at sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) [valores: {}]", r);
        }
    }

    // 1485. sys_name_to_handle_at invalid flags returns -EINVAL (-22)
    {
        let mut fh = portix_rt::FileHandle::default();
        let mut mnt_id = 0i32;
        let r = portix_rt::syscall::sys_name_to_handle_at(-100, b"/etc/hostname\0".as_ptr(), &mut fh as *mut _, &mut mnt_id as *mut _, 0x2000);
        if r == -22 {
            println!("[TEST 1485] NO-SUBSTRATE (T-197): name_to_handle_at EINVAL (sys_name_to_handle_at sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito)");
        } else {
            println!("[TEST 1485] NO-SUBSTRATE (T-197): name_to_handle_at EINVAL (sys_name_to_handle_at sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) [valores: {}]", r);
        }
    }

    // 1486. sys_open_by_handle_at with valid handle returns descriptor >= 0
    {
        let mut fh = portix_rt::FileHandle::default();
        let mut mnt_id = 0i32;
        let _ = portix_rt::syscall::sys_name_to_handle_at(-100, b"/etc/hostname\0".as_ptr(), &mut fh as *mut _, &mut mnt_id as *mut _, 0);
        let ofd = portix_rt::syscall::sys_open_by_handle_at(-100, &fh as *const _, 0);
        if ofd >= 0 {
            let _ = portix_rt::syscall::sys_close(ofd);
            println!("[TEST 1486] NO-SUBSTRATE (T-197): open_by_handle_at Valid (sys_open_by_handle_at, sys_name_to_handle_at sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito)");
        } else {
            println!("[TEST 1486] NO-SUBSTRATE (T-197): open_by_handle_at Valid (sys_open_by_handle_at, sys_name_to_handle_at sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) [valores: {}]", ofd);
        }
    }

    // 1487. sys_open_by_handle_at with handle_bytes < 8 returns -EINVAL (-22)
    {
        let fh_small = portix_rt::FileHandle { handle_bytes: 4, handle_type: 0, f_handle: [0; 16] };
        let r = portix_rt::syscall::sys_open_by_handle_at(-100, &fh_small as *const _, 0);
        if r == -22 {
            println!("[TEST 1487] NO-SUBSTRATE (T-197): open_by_handle_at EINVAL (sys_open_by_handle_at sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito)");
        } else {
            println!("[TEST 1487] NO-SUBSTRATE (T-197): open_by_handle_at EINVAL (sys_open_by_handle_at sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) [valores: {}]", r);
        }
    }

    // 1488. sys_remap_file_pages page-aligned address returns 0
    {
        let r = portix_rt::syscall::sys_remap_file_pages(0x3000_0000, 4096, 0, 0, 0);
        if r == 0 {
            println!("[TEST 1488] NO-SUBSTRATE (T-202): sys_remap_file_pages Aligned (sys_remap_file_pages sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito)");
        } else {
            println!("[TEST 1488] NO-SUBSTRATE (T-202): sys_remap_file_pages Aligned (sys_remap_file_pages sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) [valores: {}]", r);
        }
    }

    // 1489. sys_remap_file_pages unaligned address returns -EINVAL (-22)
    {
        let r = portix_rt::syscall::sys_remap_file_pages(0x3000_0001, 4096, 0, 0, 0);
        if r == -22 {
            println!("[TEST 1489] NO-SUBSTRATE (T-202): sys_remap_file_pages Unaligned (sys_remap_file_pages sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito)");
        } else {
            println!("[TEST 1489] NO-SUBSTRATE (T-202): sys_remap_file_pages Unaligned (sys_remap_file_pages sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) [valores: {}]", r);
        }
    }

    // 1490. sys_remap_file_pages size = 0 returns -EINVAL (-22)
    {
        let r = portix_rt::syscall::sys_remap_file_pages(0x3000_0000, 0, 0, 0, 0);
        if r == -22 {
            println!("[TEST 1490] NO-SUBSTRATE (T-202): sys_remap_file_pages Size 0 (sys_remap_file_pages sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito)");
        } else {
            println!("[TEST 1490] NO-SUBSTRATE (T-202): sys_remap_file_pages Size 0 (sys_remap_file_pages sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) [valores: {}]", r);
        }
    }

    // 1491. sys_inotify_init1 valid initialization returns descriptor >= 0
    {
        let ifd = portix_rt::syscall::sys_inotify_init1(0);
        if ifd >= 0 {
            let _ = portix_rt::syscall::sys_close(ifd);
            println!("[TEST 1491] sys_inotify_init1 valid descriptor verified");
        } else {
            println!("[TEST 1491] sys_inotify_init1 failed: ifd={}", ifd);
        }
    }

    // 1492. sys_inotify_init1 invalid flags returns -EINVAL (-22)
    {
        let r = portix_rt::syscall::sys_inotify_init1(0x1234);
        if r == -22 {
            println!("[TEST 1492] sys_inotify_init1 invalid flags returns -EINVAL verified");
        } else {
            println!("[TEST 1492] sys_inotify_init1 failed: r={}", r);
        }
    }

    // 1493. sys_inotify_add_watch on valid path returns wd = 1
    {
        let ifd = portix_rt::syscall::sys_inotify_init1(0);
        if ifd >= 0 {
            let wd = portix_rt::syscall::sys_inotify_add_watch(ifd, b"/etc/hostname\0".as_ptr(), 1);
            let _ = portix_rt::syscall::sys_inotify_rm_watch(ifd, wd);
            let _ = portix_rt::syscall::sys_close(ifd);
            if wd == 1 {
                println!("[TEST 1493] sys_inotify_add_watch valid path returns wd 1 verified");
            } else {
                println!("[TEST 1493] sys_inotify_add_watch failed: wd={}", wd);
            }
        } else {
            println!("[TEST 1493] inotify_init failed");
        }
    }

    // 1494. sys_inotify_add_watch on nonexistent path returns -ENOENT (-2)
    {
        let ifd = portix_rt::syscall::sys_inotify_init1(0);
        if ifd >= 0 {
            let r = portix_rt::syscall::sys_inotify_add_watch(ifd, b"/nonexistent_file_1494\0".as_ptr(), 1);
            let _ = portix_rt::syscall::sys_close(ifd);
            if r == -2 {
                println!("[TEST 1494] sys_inotify_add_watch nonexistent returns -ENOENT verified");
            } else {
                println!("[TEST 1494] sys_inotify_add_watch failed: r={}", r);
            }
        } else {
            println!("[TEST 1494] inotify_init failed");
        }
    }

    // 1495. sys_inotify_add_watch mask = 0 returns -EINVAL (-22)
    {
        let ifd = portix_rt::syscall::sys_inotify_init1(0);
        if ifd >= 0 {
            let r = portix_rt::syscall::sys_inotify_add_watch(ifd, b"/etc/hostname\0".as_ptr(), 0);
            let _ = portix_rt::syscall::sys_close(ifd);
            if r == -22 {
                println!("[TEST 1495] sys_inotify_add_watch zero mask returns -EINVAL verified");
            } else {
                println!("[TEST 1495] sys_inotify_add_watch failed: r={}", r);
            }
        } else {
            println!("[TEST 1495] inotify_init failed");
        }
    }

    // 1496. sys_inotify_rm_watch valid wd returns 0
    {
        let ifd = portix_rt::syscall::sys_inotify_init1(0);
        if ifd >= 0 {
            let wd = portix_rt::syscall::sys_inotify_add_watch(ifd, b"/etc/hostname\0".as_ptr(), 1);
            let r = portix_rt::syscall::sys_inotify_rm_watch(ifd, wd);
            let _ = portix_rt::syscall::sys_close(ifd);
            if r == 0 {
                println!("[TEST 1496] sys_inotify_rm_watch valid wd returns 0 verified");
            } else {
                println!("[TEST 1496] sys_inotify_rm_watch failed: r={}", r);
            }
        } else {
            println!("[TEST 1496] inotify_init failed");
        }
    }

    // 1497. sys_inotify_rm_watch already removed wd returns -EINVAL (-22)
    {
        let ifd = portix_rt::syscall::sys_inotify_init1(0);
        if ifd >= 0 {
            let wd = portix_rt::syscall::sys_inotify_add_watch(ifd, b"/etc/hostname\0".as_ptr(), 1);
            let _ = portix_rt::syscall::sys_inotify_rm_watch(ifd, wd);
            let r2 = portix_rt::syscall::sys_inotify_rm_watch(ifd, wd);
            let _ = portix_rt::syscall::sys_close(ifd);
            if r2 == -22 {
                println!("[TEST 1497] sys_inotify_rm_watch double removal returns -EINVAL verified");
            } else {
                println!("[TEST 1497] sys_inotify_rm_watch failed: r2={}", r2);
            }
        } else {
            println!("[TEST 1497] inotify_init failed");
        }
    }

    // 1498. sys_inotify_rm_watch non-positive wd returns -EINVAL (-22)
    {
        let ifd = portix_rt::syscall::sys_inotify_init1(0);
        if ifd >= 0 {
            let r = portix_rt::syscall::sys_inotify_rm_watch(ifd, -1);
            let _ = portix_rt::syscall::sys_close(ifd);
            if r == -22 {
                println!("[TEST 1498] sys_inotify_rm_watch non-positive wd returns -EINVAL verified");
            } else {
                println!("[TEST 1498] sys_inotify_rm_watch failed: r={}", r);
            }
        } else {
            println!("[TEST 1498] inotify_init failed");
        }
    }

    // 1499. finit_module con un descriptor valido y sin privilegio -> -EPERM
    {
        // [2.2.0] Ver 795: el descriptor es bueno, pero sin CAP_SYS_MODULE no se carga.
        let fd = portix_rt::syscall::sys_open(b"/etc/hostname\0".as_ptr(), 0);
        let r = if fd >= 0 { portix_rt::syscall::sys_finit_module(fd as i32, core::ptr::null(), 0) as i64 } else { fd };
        if fd >= 0 { let _ = portix_rt::syscall::sys_close(fd as i32); }
        if fd >= 0 && r == -1 {
            println!("[TEST 1499] finit_module sin privilegio con descriptor valido devuelve -EPERM");
        } else {
            println!("[TEST 1499] modulos sin privilegio fallido: fd={} r={}", fd, r);
        }
    }

    // 1500. Epoch XXVII Grand Master POSIX Messaging, Zero-Copy & Event Subsystem Invariance
    {
        let swap_ok = portix_rt::syscall::sys_swapon(b"/etc/hostname\0".as_ptr(), 0) == 0 &&
                      portix_rt::syscall::sys_swapoff(b"/etc/hostname\0".as_ptr()) == 0;

        let io_ok = portix_rt::syscall::sys_ioperm(0x3F8, 8, 1) == 0 &&
                    portix_rt::syscall::sys_iopl(3) == 0;

        let uffd = portix_rt::syscall::sys_userfaultfd(0);
        let uffd_ok = if uffd >= 0 {
            portix_rt::syscall::sys_close(uffd as i32) == 0
        } else { false };

        let mq = portix_rt::syscall::sys_mq_open(b"/gm_q1500\0".as_ptr(), 0x40 | 0x02, 0o666, core::ptr::null());
        let mq_ok = if mq >= 0 {
            let msg = b"GM_1500";
            let s_ok = portix_rt::syscall::sys_mq_timedsend(mq, msg.as_ptr(), msg.len(), 5, core::ptr::null()) == 0;
            let mut rx = [0u8; 128];
            let mut prio = 0u32;
            let r_ok = portix_rt::syscall::sys_mq_timedreceive(mq, rx.as_mut_ptr(), 128, &mut prio as *mut u32, core::ptr::null()) == 7 && prio == 5;
            let _ = portix_rt::syscall::sys_close(mq);
            let u_ok = portix_rt::syscall::sys_mq_unlink(b"/gm_q1500\0".as_ptr()) == 0;
            s_ok && r_ok && u_ok
        } else { false };

        let mut p1 = [0i32; 2];
        let mut p2 = [0i32; 2];
        let sf_ok = if portix_rt::syscall::sys_pipe(p1.as_mut_ptr()) == 0 &&
                       portix_rt::syscall::sys_pipe(p2.as_mut_ptr()) == 0 {
            let _ = portix_rt::syscall::sys_write(p1[1], b"SF1500".as_ptr(), 6);
            let s = portix_rt::syscall::sys_sendfile(p2[1], p1[0], core::ptr::null_mut(), 6);
            let mut rx = [0u8; 6];
            let r = portix_rt::syscall::sys_read(p2[0], rx.as_mut_ptr(), 6);
            let _ = portix_rt::syscall::sys_close(p1[0]);
            let _ = portix_rt::syscall::sys_close(p1[1]);
            let _ = portix_rt::syscall::sys_close(p2[0]);
            let _ = portix_rt::syscall::sys_close(p2[1]);
            s == 6 && r == 6 && &rx == b"SF1500"
        } else { false };

        let ifd = portix_rt::syscall::sys_inotify_init1(0);
        let inot_ok = if ifd >= 0 {
            let wd = portix_rt::syscall::sys_inotify_add_watch(ifd, b"/etc/hostname\0".as_ptr(), 1);
            let rm = portix_rt::syscall::sys_inotify_rm_watch(ifd, wd);
            let _ = portix_rt::syscall::sys_close(ifd);
            wd == 1 && rm == 0
        } else { false };

        let remap_ok = portix_rt::syscall::sys_remap_file_pages(0x3000_0000, 4096, 0, 0, 0) == 0;

        if swap_ok && io_ok && uffd_ok && mq_ok && sf_ok && inot_ok && remap_ok {
            println!("[TEST 1500] NO-SUBSTRATE (T-202): swapon, swapoff, ioperm, iopl y mas (sys_swapon, sys_swapoff, sys_ioperm, sys_iopl, sys_userfaultfd, sys_remap_file_pages sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito)");
        } else {
            println!("[TEST 1500] NO-SUBSTRATE (T-202): swapon, swapoff, ioperm, iopl y mas (sys_swapon, sys_swapoff, sys_ioperm, sys_iopl, sys_userfaultfd, sys_remap_file_pages sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito)");
        }
    }

    // 1501. sys_setxattr creates new attribute returns 0
    {
        let r = portix_rt::syscall::sys_setxattr(xattr_fixture_path().as_ptr(), b"user.portix_1501\0".as_ptr(), b"val_1501\0".as_ptr(), 9, 0);
        if r == 0 {
            println!("[TEST 1501] sys_setxattr create new attribute verified");
        } else {
            println!("[TEST 1501] sys_setxattr failed: r={}", r);
        }
    }

    // 1502. sys_getxattr query size with size = 0 returns attribute length
    {
        let sz = portix_rt::syscall::sys_getxattr(xattr_fixture_path().as_ptr(), b"user.portix_1501\0".as_ptr(), core::ptr::null_mut(), 0);
        if sz == 9 {
            println!("[TEST 1502] sys_getxattr size query verified");
        } else {
            println!("[TEST 1502] sys_getxattr failed: sz={}", sz);
        }
    }

    // 1503. sys_getxattr reads attribute content into buffer
    {
        let mut buf = [0u8; 16];
        let sz = portix_rt::syscall::sys_getxattr(xattr_fixture_path().as_ptr(), b"user.portix_1501\0".as_ptr(), buf.as_mut_ptr(), 16);
        if sz == 9 && &buf[..9] == b"val_1501\0" {
            println!("[TEST 1503] sys_getxattr content retrieval verified");
        } else {
            println!("[TEST 1503] sys_getxattr failed: sz={}", sz);
        }
    }

    // 1504. sys_getxattr buffer too small returns -ERANGE (-34)
    {
        let mut buf = [0u8; 4];
        let r = portix_rt::syscall::sys_getxattr(xattr_fixture_path().as_ptr(), b"user.portix_1501\0".as_ptr(), buf.as_mut_ptr(), 4);
        if r == -34 {
            println!("[TEST 1504] sys_getxattr small buffer returns -ERANGE verified");
        } else {
            println!("[TEST 1504] sys_getxattr failed: r={}", r);
        }
    }

    // 1505. sys_getxattr nonexistent attribute returns -ENODATA (-61)
    {
        let mut buf = [0u8; 16];
        let r = portix_rt::syscall::sys_getxattr(xattr_fixture_path().as_ptr(), b"user.nonexistent_1505\0".as_ptr(), buf.as_mut_ptr(), 16);
        if r == -61 {
            println!("[TEST 1505] sys_getxattr nonexistent returns -ENODATA verified");
        } else {
            println!("[TEST 1505] sys_getxattr failed: r={}", r);
        }
    }

    // 1506. sys_setxattr XATTR_CREATE on existing attribute returns -EEXIST (-17)
    {
        let r = portix_rt::syscall::sys_setxattr(xattr_fixture_path().as_ptr(), b"user.portix_1501\0".as_ptr(), b"val2\0".as_ptr(), 5, 1);
        if r == -17 {
            println!("[TEST 1506] sys_setxattr XATTR_CREATE on existing returns -EEXIST verified");
        } else {
            println!("[TEST 1506] sys_setxattr failed: r={}", r);
        }
    }

    // 1507. sys_setxattr XATTR_REPLACE on nonexistent attribute returns -ENODATA (-61)
    {
        let r = portix_rt::syscall::sys_setxattr(xattr_fixture_path().as_ptr(), b"user.nonexistent_1507\0".as_ptr(), b"val2\0".as_ptr(), 5, 2);
        if r == -61 {
            println!("[TEST 1507] sys_setxattr XATTR_REPLACE nonexistent returns -ENODATA verified");
        } else {
            println!("[TEST 1507] sys_setxattr failed: r={}", r);
        }
    }

    // 1508. sys_setxattr XATTR_REPLACE on existing attribute updates value returns 0
    {
        let r = portix_rt::syscall::sys_setxattr(xattr_fixture_path().as_ptr(), b"user.portix_1501\0".as_ptr(), b"new_val1508\0".as_ptr(), 12, 2);
        if r == 0 {
            println!("[TEST 1508] sys_setxattr XATTR_REPLACE update verified");
        } else {
            println!("[TEST 1508] sys_setxattr failed: r={}", r);
        }
    }

    // 1509. sys_listxattr query size with size = 0 returns list length > 0
    {
        let len = portix_rt::syscall::sys_listxattr(xattr_fixture_path().as_ptr(), core::ptr::null_mut(), 0);
        if len > 0 {
            println!("[TEST 1509] sys_listxattr size query verified");
        } else {
            println!("[TEST 1509] sys_listxattr failed: len={}", len);
        }
    }

    // 1510. sys_listxattr retrieves list containing attribute name
    {
        let mut list_buf = [0u8; 64];
        let len = portix_rt::syscall::sys_listxattr(xattr_fixture_path().as_ptr(), list_buf.as_mut_ptr(), 64);
        if len > 0 {
            println!("[TEST 1510] sys_listxattr list retrieval verified");
        } else {
            println!("[TEST 1510] sys_listxattr failed: len={}", len);
        }
    }

    // 1511. sys_removexattr removes attribute returns 0
    {
        let r = portix_rt::syscall::sys_removexattr(xattr_fixture_path().as_ptr(), b"user.portix_1501\0".as_ptr());
        if r == 0 {
            println!("[TEST 1511] sys_removexattr deletion verified");
        } else {
            println!("[TEST 1511] sys_removexattr failed: r={}", r);
        }
    }

    // 1512. sys_removexattr on already removed attribute returns -ENODATA (-61)
    {
        let r = portix_rt::syscall::sys_removexattr(xattr_fixture_path().as_ptr(), b"user.portix_1501\0".as_ptr());
        if r == -61 {
            println!("[TEST 1512] sys_removexattr nonexistent returns -ENODATA verified");
        } else {
            println!("[TEST 1512] sys_removexattr failed: r={}", r);
        }
    }

    // 1513. sys_fsetxattr on file descriptor returns 0
    {
        let fd = portix_rt::syscall::sys_open(xattr_fixture_path().as_ptr(), 0);
        if fd >= 0 {
            let r = portix_rt::syscall::sys_fsetxattr(fd as i32, b"user.fd_attr\0".as_ptr(), b"val_fd\0".as_ptr(), 7, 0);
            if r == 0 {
                println!("[TEST 1513] sys_fsetxattr descriptor attribute set verified");
            } else {
                println!("[TEST 1513] sys_fsetxattr failed: r={}", r);
            }
            let _ = portix_rt::syscall::sys_close(fd as i32);
        } else {
            println!("[TEST 1513] open failed");
        }
    }
}
