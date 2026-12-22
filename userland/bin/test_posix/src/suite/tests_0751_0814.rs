//! TEST 751 a 814, en el orden de la suite.
//!
//! Separado de `main.rs` sin cambios en el código (T-270).

use crate::*;

pub(crate) fn run(my_pid: u64) {

    // 751. sys_mq_open: create POSIX message queue
    let mq_fd: i32;
    {
        let q_name = b"/test_queue\0";
        let attr = portix_rt::MqAttr {
            mq_flags: 0,
            mq_maxmsg: 10,
            mq_msgsize: 128,
            mq_curmsgs: 0,
            __pad: [0; 4],
        };
        mq_fd = portix_rt::syscall::sys_mq_open(q_name.as_ptr(), 0x40, 0o666, &attr);
        if mq_fd >= 0 {
            println!("[TEST 751] sys_mq_open created POSIX message queue: fd={}", mq_fd);
        } else {
            println!("[TEST 751] sys_mq_open failed: ret={}", mq_fd);
        }
    }

    // 752. sys_mq_open without leading '/' rejected with -EINVAL
    {
        let bad_name = b"no_slash\0";
        let ret = portix_rt::syscall::sys_mq_open(bad_name.as_ptr(), 0x40, 0o666, core::ptr::null());
        if ret == -22 {
            println!("[TEST 752] sys_mq_open without leading slash rejected with -EINVAL");
        } else {
            println!("[TEST 752] sys_mq_open without slash failed: ret={}", ret);
        }
    }

    // 753. sys_mq_open with empty name rejected with -EINVAL
    {
        let empty_name = b"/\0";
        let ret = portix_rt::syscall::sys_mq_open(empty_name.as_ptr(), 0x40, 0o666, core::ptr::null());
        if ret == -22 {
            println!("[TEST 753] sys_mq_open with empty name rejected with -EINVAL");
        } else {
            println!("[TEST 753] sys_mq_open empty name failed: ret={}", ret);
        }
    }

    // 754. sys_mq_open with O_CREAT | O_EXCL on existing queue rejected with -EEXIST
    {
        let q_name = b"/test_queue\0";
        let ret = portix_rt::syscall::sys_mq_open(q_name.as_ptr(), 0x40 | 0x80, 0o666, core::ptr::null());
        if ret == -17 {
            println!("[TEST 754] sys_mq_open O_CREAT|O_EXCL on existing queue rejected with -EEXIST");
        } else {
            println!("[TEST 754] sys_mq_open O_EXCL failed: ret={}", ret);
        }
    }

    // 755. sys_mq_open without O_CREAT on nonexistent queue rejected with -ENOENT
    {
        let no_exist = b"/nonexistent_q\0";
        let ret = portix_rt::syscall::sys_mq_open(no_exist.as_ptr(), 0, 0, core::ptr::null());
        if ret == -2 {
            println!("[TEST 755] sys_mq_open without O_CREAT on nonexistent queue rejected with -ENOENT");
        } else {
            println!("[TEST 755] sys_mq_open ENOENT failed: ret={}", ret);
        }
    }

    // 756. sys_mq_getsetattr reading initial attributes
    {
        let mut cur = portix_rt::MqAttr::default();
        let ret = portix_rt::syscall::sys_mq_getsetattr(mq_fd, core::ptr::null(), &mut cur);
        if ret == 0 && cur.mq_curmsgs == 0 && cur.mq_msgsize == 128 {
            println!("[TEST 756] sys_mq_getsetattr verified initial attributes: maxmsg={} msgsize={}", cur.mq_maxmsg, cur.mq_msgsize);
        } else {
            println!("[TEST 756] sys_mq_getsetattr failed: ret={} curmsgs={} msgsize={}", ret, cur.mq_curmsgs, cur.mq_msgsize);
        }
    }

    // 757. sys_mq_timedsend enqueuing message with prio 10
    {
        let msg1 = b"low priority msg";
        let ret = portix_rt::syscall::sys_mq_timedsend(mq_fd, msg1.as_ptr(), msg1.len(), 10, core::ptr::null());
        if ret == 0 {
            println!("[TEST 757] sys_mq_timedsend enqueued message with prio 10");
        } else {
            println!("[TEST 757] sys_mq_timedsend failed: ret={}", ret);
        }
    }

    // 758. sys_mq_timedsend enqueuing higher priority message with prio 20
    {
        let msg2 = b"high priority msg";
        let ret = portix_rt::syscall::sys_mq_timedsend(mq_fd, msg2.as_ptr(), msg2.len(), 20, core::ptr::null());
        if ret == 0 {
            println!("[TEST 758] sys_mq_timedsend enqueued higher priority message with prio 20");
        } else {
            println!("[TEST 758] sys_mq_timedsend prio 20 failed: ret={}", ret);
        }
    }

    // 759. sys_mq_getsetattr verifying curmsgs == 2
    {
        let mut cur = portix_rt::MqAttr::default();
        let ret = portix_rt::syscall::sys_mq_getsetattr(mq_fd, core::ptr::null(), &mut cur);
        if ret == 0 && cur.mq_curmsgs == 2 {
            println!("[TEST 759] sys_mq_getsetattr verified curmsgs count == 2");
        } else {
            println!("[TEST 759] sys_mq_getsetattr curmsgs failed: ret={} cur={}", ret, cur.mq_curmsgs);
        }
    }

    // 760. sys_mq_timedreceive retrieving highest priority message first
    {
        let mut rx_buf = [0u8; 128];
        let mut prio: u32 = 0;
        let n = portix_rt::syscall::sys_mq_timedreceive(mq_fd, rx_buf.as_mut_ptr(), rx_buf.len(), &mut prio, core::ptr::null());
        let expected = b"high priority msg";
        if n == expected.len() as i32 && prio == 20 && &rx_buf[..n as usize] == expected {
            println!("[TEST 760] sys_mq_timedreceive retrieved priority 20 message first: len={}", n);
        } else {
            println!("[TEST 760] sys_mq_timedreceive prio 20 failed: n={} prio={}", n, prio);
        }
    }

    // 761. sys_mq_timedreceive retrieving second message with prio 10
    {
        let mut rx_buf = [0u8; 128];
        let mut prio: u32 = 0;
        let n = portix_rt::syscall::sys_mq_timedreceive(mq_fd, rx_buf.as_mut_ptr(), rx_buf.len(), &mut prio, core::ptr::null());
        let expected = b"low priority msg";
        if n == expected.len() as i32 && prio == 10 && &rx_buf[..n as usize] == expected {
            println!("[TEST 761] sys_mq_timedreceive retrieved priority 10 message second: len={}", n);
        } else {
            println!("[TEST 761] sys_mq_timedreceive prio 10 failed: n={} prio={}", n, prio);
        }
    }

    // 762. sys_mq_timedreceive on empty queue returns -EAGAIN
    {
        let mut rx_buf = [0u8; 128];
        let mut prio: u32 = 0;
        let ret = portix_rt::syscall::sys_mq_timedreceive(mq_fd, rx_buf.as_mut_ptr(), rx_buf.len(), &mut prio, core::ptr::null());
        if ret == -11 {
            println!("[TEST 762] sys_mq_timedreceive on empty queue returned -EAGAIN");
        } else {
            println!("[TEST 762] sys_mq_timedreceive empty queue failed: ret={}", ret);
        }
    }

    // 763. sys_mq_timedsend exceeding mq_msgsize rejected with -EMSGSIZE
    {
        let big_msg = [0x55u8; 200];
        let ret = portix_rt::syscall::sys_mq_timedsend(mq_fd, big_msg.as_ptr(), big_msg.len(), 0, core::ptr::null());
        if ret == -90 {
            println!("[TEST 763] sys_mq_timedsend exceeding msgsize rejected with -EMSGSIZE");
        } else {
            println!("[TEST 763] sys_mq_timedsend big msg failed: ret={}", ret);
        }
    }

    // 764. sys_mq_timedreceive with undersized buffer rejected with -EMSGSIZE
    {
        let msg = b"test size";
        let _ = portix_rt::syscall::sys_mq_timedsend(mq_fd, msg.as_ptr(), msg.len(), 1, core::ptr::null());
        let mut small_buf = [0u8; 3];
        let ret = portix_rt::syscall::sys_mq_timedreceive(mq_fd, small_buf.as_mut_ptr(), small_buf.len(), core::ptr::null_mut(), core::ptr::null());
        if ret == -90 {
            println!("[TEST 764] sys_mq_timedreceive with undersized buffer rejected with -EMSGSIZE");
        } else {
            println!("[TEST 764] sys_mq_timedreceive small buf failed: ret={}", ret);
        }
        let mut drain = [0u8; 128];
        let _ = portix_rt::syscall::sys_mq_timedreceive(mq_fd, drain.as_mut_ptr(), drain.len(), core::ptr::null_mut(), core::ptr::null());
    }

    // 765. sys_mq_notify registering notification successfully
    {
        let ret = portix_rt::syscall::sys_mq_notify(mq_fd, core::ptr::null());
        if ret == 0 {
            println!("[TEST 765] sys_mq_notify registered notification successfully");
        } else {
            println!("[TEST 765] sys_mq_notify failed: ret={}", ret);
        }
    }

    // 766. sys_mq_getsetattr updating O_NONBLOCK flag
    {
        let mut new_attr = portix_rt::MqAttr::default();
        new_attr.mq_flags = 0x800;
        let ret = portix_rt::syscall::sys_mq_getsetattr(mq_fd, &new_attr, core::ptr::null_mut());
        if ret == 0 {
            println!("[TEST 766] sys_mq_getsetattr updated O_NONBLOCK flag successfully");
        } else {
            println!("[TEST 766] sys_mq_getsetattr update failed: ret={}", ret);
        }
    }

    // 767. sys_mq_unlink unlinking named message queue
    {
        let q_name = b"/test_queue\0";
        let ret = portix_rt::syscall::sys_mq_unlink(q_name.as_ptr());
        if ret == 0 {
            println!("[TEST 767] sys_mq_unlink unlinked message queue successfully");
        } else {
            println!("[TEST 767] sys_mq_unlink failed: ret={}", ret);
        }
    }

    // 768. sys_mq_unlink on unlinked queue rejected with -ENOENT
    {
        let q_name = b"/test_queue\0";
        let ret = portix_rt::syscall::sys_mq_unlink(q_name.as_ptr());
        if ret == -2 {
            println!("[TEST 768] sys_mq_unlink on unlinked queue rejected with -ENOENT");
        } else {
            println!("[TEST 768] sys_mq_unlink ENOENT failed: ret={}", ret);
        }
    }

    // 769. sys_mq_timedsend on closed/invalid descriptor rejected with -EBADF
    {
        let msg = b"data";
        let ret = portix_rt::syscall::sys_mq_timedsend(-1, msg.as_ptr(), msg.len(), 0, core::ptr::null());
        if ret == -9 {
            println!("[TEST 769] sys_mq_timedsend on invalid descriptor rejected with -EBADF");
        } else {
            println!("[TEST 769] sys_mq_timedsend EBADF failed: ret={}", ret);
        }
    }

    // 770. sys_mq_timedreceive on closed/invalid descriptor rejected with -EBADF
    {
        let mut buf = [0u8; 32];
        let ret = portix_rt::syscall::sys_mq_timedreceive(-1, buf.as_mut_ptr(), buf.len(), core::ptr::null_mut(), core::ptr::null());
        if ret == -9 {
            println!("[TEST 770] sys_mq_timedreceive on invalid descriptor rejected with -EBADF");
        } else {
            println!("[TEST 770] sys_mq_timedreceive EBADF failed: ret={}", ret);
        }
        let _ = portix_rt::syscall::sys_close(mq_fd);
    }

    // 771. [T-103] set_thread_area retirada: -ENOSYS (sin modo de 32 bits; antes un descriptor global compartido por todos los procesos)
    {
        let res = { let mut desc = portix_rt::UserDesc { entry_number: 0xFFFFFFFF, ..portix_rt::UserDesc::default() }; portix_rt::syscall::sys_set_thread_area(&mut desc) };
        if res == -38 {
            println!("[TEST 771] set_thread_area retirada: -ENOSYS verified (T-103)");
        } else {
            println!("[TEST 771] set_thread_area retirada: esperaba -38, dio {}", res);
        }
    }

    // 773. [T-103] get_thread_area retirada: -ENOSYS (sin modo de 32 bits)
    {
        let res = { let mut desc = portix_rt::UserDesc { entry_number: 12, ..portix_rt::UserDesc::default() }; portix_rt::syscall::sys_get_thread_area(&mut desc) };
        if res == -38 {
            println!("[TEST 773] get_thread_area retirada: -ENOSYS verified (T-103)");
        } else {
            println!("[TEST 773] get_thread_area retirada: esperaba -38, dio {}", res);
        }
    }

    // 776. sys_set_tid_address registers TID pointer and returns PID
    {
        let mut tid_val: i32 = 0;
        let ret = portix_rt::syscall::sys_set_tid_address(&mut tid_val);
        if ret == my_pid as i32 {
            println!("[TEST 776] sys_set_tid_address registered TID and returned PID: {}", ret);
        } else {
            println!("[TEST 776] sys_set_tid_address failed: ret={} my_pid={}", ret, my_pid);
        }
    }

    // 777. sys_set_tid_address with null pointer returns PID without fault
    {
        let ret = portix_rt::syscall::sys_set_tid_address(core::ptr::null_mut());
        if ret == my_pid as i32 {
            println!("[TEST 777] sys_set_tid_address null pointer safely returned PID: {}", ret);
        } else {
            println!("[TEST 777] sys_set_tid_address null failed: ret={}", ret);
        }
    }

    // 778. sys_set_tid_address with invalid user pointer rejected with -EFAULT
    {
        let ret = portix_rt::syscall::sys_set_tid_address(1 as *mut i32);
        if ret == -14 {
            println!("[TEST 778] sys_set_tid_address invalid pointer rejected with -EFAULT");
        } else {
            println!("[TEST 778] sys_set_tid_address invalid failed: ret={}", ret);
        }
    }

    // 779. sys_fanotify_init creates fanotify instance descriptor
    let fan_fd: i32;
    {
        fan_fd = portix_rt::syscall::sys_fanotify_init(portix_rt::FAN_CLOEXEC, 0);
        if fan_fd >= 0 {
            println!("[TEST 779] NO-SUBSTRATE (T-197): sys_fanotify_init Instance Creation (sys_fanotify_init sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) [valores: {}]", fan_fd);
        } else {
            println!("[TEST 779] NO-SUBSTRATE (T-197): sys_fanotify_init Instance Creation (sys_fanotify_init sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) [valores: {}]", fan_fd);
        }
    }

    // 780. sys_fanotify_init with invalid flags rejected with -EINVAL
    {
        let ret = portix_rt::syscall::sys_fanotify_init(0x80000000, 0);
        if ret == -22 {
            println!("[TEST 780] NO-SUBSTRATE (T-197): sys_fanotify_init Invalid Flags EINVAL (sys_fanotify_init sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito)");
        } else {
            println!("[TEST 780] NO-SUBSTRATE (T-197): sys_fanotify_init Invalid Flags EINVAL (sys_fanotify_init sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) [valores: {}]", ret);
        }
    }

    // 781. sys_fanotify_mark marks directory for filesystem access notifications
    {
        let p = b"/etc\0";
        let ret = portix_rt::syscall::sys_fanotify_mark(fan_fd, portix_rt::FAN_MARK_ADD, portix_rt::FAN_ACCESS, -100, p.as_ptr());
        if ret == 0 {
            println!("[TEST 781] NO-SUBSTRATE (T-197): sys_fanotify_mark Directory Access (sys_fanotify_mark sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito)");
        } else {
            println!("[TEST 781] NO-SUBSTRATE (T-197): sys_fanotify_mark Directory Access (sys_fanotify_mark sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) [valores: {}]", ret);
        }
    }

    // 782. sys_fanotify_mark with invalid flags rejected with -EINVAL
    {
        let p = b"/etc\0";
        let ret = portix_rt::syscall::sys_fanotify_mark(fan_fd, 0x800, portix_rt::FAN_ACCESS, -100, p.as_ptr());
        if ret == -22 {
            println!("[TEST 782] NO-SUBSTRATE (T-197): sys_fanotify_mark Invalid Flags EINVAL (sys_fanotify_mark sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito)");
        } else {
            println!("[TEST 782] NO-SUBSTRATE (T-197): sys_fanotify_mark Invalid Flags EINVAL (sys_fanotify_mark sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) [valores: {}]", ret);
        }
    }

    // 783. sys_fanotify_mark with zero mask rejected with -EINVAL
    {
        let p = b"/etc\0";
        let ret = portix_rt::syscall::sys_fanotify_mark(fan_fd, portix_rt::FAN_MARK_ADD, 0, -100, p.as_ptr());
        if ret == -22 {
            println!("[TEST 783] NO-SUBSTRATE (T-197): sys_fanotify_mark Zero Mask EINVAL (sys_fanotify_mark sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito)");
        } else {
            println!("[TEST 783] NO-SUBSTRATE (T-197): sys_fanotify_mark Zero Mask EINVAL (sys_fanotify_mark sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) [valores: {}]", ret);
        }
    }

    // 784. sys_fanotify_mark on invalid descriptor rejected with -EBADF
    {
        let p = b"/etc\0";
        let ret = portix_rt::syscall::sys_fanotify_mark(-1, portix_rt::FAN_MARK_ADD, portix_rt::FAN_ACCESS, -100, p.as_ptr());
        if ret == -9 {
            println!("[TEST 784] NO-SUBSTRATE (T-197): sys_fanotify_mark Invalid FD EBADF (sys_fanotify_mark sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito)");
        } else {
            println!("[TEST 784] NO-SUBSTRATE (T-197): sys_fanotify_mark Invalid FD EBADF (sys_fanotify_mark sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) [valores: {}]", ret);
        }
    }

    // 785. sys_fanotify_mark with nonexistent path rejected with -ENOENT
    {
        let p = b"/nonexistent_dir_path\0";
        let ret = portix_rt::syscall::sys_fanotify_mark(fan_fd, portix_rt::FAN_MARK_ADD, portix_rt::FAN_ACCESS, -100, p.as_ptr());
        if ret == -2 {
            println!("[TEST 785] NO-SUBSTRATE (T-197): sys_fanotify_mark Nonexistent ENOENT (sys_fanotify_mark sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito)");
        } else {
            println!("[TEST 785] NO-SUBSTRATE (T-197): sys_fanotify_mark Nonexistent ENOENT (sys_fanotify_mark sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) [valores: {}]", ret);
        }
        let _ = portix_rt::syscall::sys_close(fan_fd);
    }

    // 786. sys_name_to_handle_at generates file handle for /etc/hostname
    let mut f_handle = portix_rt::FileHandle::default();
    let mut mount_id: i32 = 0;
    {
        let p = b"/etc/hostname\0";
        let ret = portix_rt::syscall::sys_name_to_handle_at(-100, p.as_ptr(), &mut f_handle, &mut mount_id, 0);
        if ret == 0 && f_handle.handle_bytes == 16 && f_handle.handle_type == 1 {
            println!("[TEST 786] NO-SUBSTRATE (T-197): sys_name_to_handle_at Handle Generation (sys_name_to_handle_at sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) [valores: {} {}]", f_handle.handle_bytes, f_handle.handle_type);
        } else {
            println!("[TEST 786] NO-SUBSTRATE (T-197): sys_name_to_handle_at Handle Generation (sys_name_to_handle_at sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) [valores: {} {}]", ret, f_handle.handle_bytes);
        }
    }

    // 787. sys_name_to_handle_at with nonexistent path rejected with -ENOENT
    {
        let p = b"/nonexistent_file_handle\0";
        let mut h = portix_rt::FileHandle::default();
        let ret = portix_rt::syscall::sys_name_to_handle_at(-100, p.as_ptr(), &mut h, core::ptr::null_mut(), 0);
        if ret == -2 {
            println!("[TEST 787] NO-SUBSTRATE (T-197): sys_name_to_handle_at Nonexistent ENOENT (sys_name_to_handle_at sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito)");
        } else {
            println!("[TEST 787] NO-SUBSTRATE (T-197): sys_name_to_handle_at Nonexistent ENOENT (sys_name_to_handle_at sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) [valores: {}]", ret);
        }
    }

    // 788. sys_name_to_handle_at with null pointer rejected with -EFAULT
    {
        let ret = portix_rt::syscall::sys_name_to_handle_at(-100, core::ptr::null(), &mut f_handle, core::ptr::null_mut(), 0);
        if ret == -14 {
            println!("[TEST 788] NO-SUBSTRATE (T-197): sys_name_to_handle_at Null EFAULT (sys_name_to_handle_at sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito)");
        } else {
            println!("[TEST 788] NO-SUBSTRATE (T-197): sys_name_to_handle_at Null EFAULT (sys_name_to_handle_at sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) [valores: {}]", ret);
        }
    }

    // 789. sys_name_to_handle_at with invalid flags rejected with -EINVAL
    {
        let p = b"/etc/hostname\0";
        let mut h = portix_rt::FileHandle::default();
        let ret = portix_rt::syscall::sys_name_to_handle_at(-100, p.as_ptr(), &mut h, core::ptr::null_mut(), 999);
        if ret == -22 {
            println!("[TEST 789] NO-SUBSTRATE (T-197): sys_name_to_handle_at Invalid Flags EINVAL (sys_name_to_handle_at sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito)");
        } else {
            println!("[TEST 789] NO-SUBSTRATE (T-197): sys_name_to_handle_at Invalid Flags EINVAL (sys_name_to_handle_at sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) [valores: {}]", ret);
        }
    }

    // 790. sys_open_by_handle_at opens file by handle obtained from name_to_handle_at
    {
        let h_fd = portix_rt::syscall::sys_open_by_handle_at(-100, &f_handle, 0);
        if h_fd >= 0 {
            let mut read_buf = [0u8; 32];
            let n = portix_rt::syscall::sys_read(h_fd, read_buf.as_mut_ptr(), read_buf.len());
            let _ = portix_rt::syscall::sys_close(h_fd);
            if n > 0 {
                println!("[TEST 790] NO-SUBSTRATE (T-197): sys_open_by_handle_at Handle Open & Read (sys_open_by_handle_at sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) [valores: {}]", n);
            } else {
                println!("[TEST 790] NO-SUBSTRATE (T-197): sys_open_by_handle_at Handle Open & Read (sys_open_by_handle_at sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) [valores: {}]", n);
            }
        } else {
            println!("[TEST 790] NO-SUBSTRATE (T-197): sys_open_by_handle_at Handle Open & Read (sys_open_by_handle_at sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) [valores: {}]", h_fd);
        }
    }

    // 791. sys_open_by_handle_at with invalid handle bytes rejected with -EINVAL
    {
        let mut bad_h = portix_rt::FileHandle::default();
        bad_h.handle_bytes = 2;
        let ret = portix_rt::syscall::sys_open_by_handle_at(-100, &bad_h, 0);
        if ret == -22 {
            println!("[TEST 791] NO-SUBSTRATE (T-197): sys_open_by_handle_at Invalid Bytes EINVAL (sys_open_by_handle_at sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito)");
        } else {
            println!("[TEST 791] NO-SUBSTRATE (T-197): sys_open_by_handle_at Invalid Bytes EINVAL (sys_open_by_handle_at sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) [valores: {}]", ret);
        }
    }

    // 792. sys_open_by_handle_at with null pointer rejected with -EFAULT
    {
        let ret = portix_rt::syscall::sys_open_by_handle_at(-100, core::ptr::null(), 0);
        if ret == -14 {
            println!("[TEST 792] NO-SUBSTRATE (T-197): sys_open_by_handle_at Null EFAULT (sys_open_by_handle_at sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito)");
        } else {
            println!("[TEST 792] NO-SUBSTRATE (T-197): sys_open_by_handle_at Null EFAULT (sys_open_by_handle_at sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) [valores: {}]", ret);
        }
    }

    // 793. finit_module con fd invalido y sin privilegio -> -EPERM
    {
        // [2.2.0] Como Linux: sin CAP_SYS_MODULE el permiso se comprueba antes que
        // los argumentos. test_posix ya no es root aqui (antes cualquier proceso
        // podia cargar codigo en el Ring 0). La carga real la prueba TEST 4928.
        let r = portix_rt::syscall::sys_finit_module(-1, core::ptr::null(), 0) as i64;
        if r == -1 {
            println!("[TEST 793] finit_module sin privilegio devuelve -EPERM antes de mirar el descriptor (-1)");
        } else {
            println!("[TEST 793] modulos sin privilegio fallido: {}", r);
        }
    }

    // 794. finit_module con flags invalidos y sin privilegio -> -EPERM
    {
        // [2.2.0] Como Linux: sin CAP_SYS_MODULE el permiso se comprueba antes que
        // los argumentos. test_posix ya no es root aqui (antes cualquier proceso
        // podia cargar codigo en el Ring 0). La carga real la prueba TEST 4928.
        let r = portix_rt::syscall::sys_finit_module(0, core::ptr::null(), 0xFF) as i64;
        if r == -1 {
            println!("[TEST 794] finit_module sin privilegio devuelve -EPERM antes de mirar los flags (0xFF)");
        } else {
            println!("[TEST 794] modulos sin privilegio fallido: {}", r);
        }
    }

    // 795. finit_module sobre un fichero no ELF y sin privilegio -> -EPERM
    {
        // [2.2.0] Como Linux: sin CAP_SYS_MODULE el permiso va antes que leer el
        // fichero. La carga real (y el -ENOEXEC como root) la prueba TEST 4928.
        let fd = portix_rt::syscall::sys_open(b"/etc/hostname\0".as_ptr(), 0);
        let r = if fd >= 0 { portix_rt::syscall::sys_finit_module(fd as i32, b"\0".as_ptr(), 0) as i64 } else { fd };
        if fd >= 0 { let _ = portix_rt::syscall::sys_close(fd as i32); }
        if fd >= 0 && r == -1 {
            println!("[TEST 795] finit_module sin privilegio sobre un fichero abierto devuelve -EPERM antes de leerlo");
        } else {
            println!("[TEST 795] modulos sin privilegio fallido: fd={} r={}", fd, r);
        }
    }

    // 796. sys_remap_file_pages remaps aligned user memory range successfully
    {
        let page_addr = 0x21000000usize;
        let ret = portix_rt::syscall::sys_remap_file_pages(page_addr, 4096, 3, 0, 0);
        if ret == 0 {
            println!("[TEST 796] NO-SUBSTRATE (T-202): sys_remap_file_pages Memory Remapping (sys_remap_file_pages sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito)");
        } else {
            println!("[TEST 796] NO-SUBSTRATE (T-202): sys_remap_file_pages Memory Remapping (sys_remap_file_pages sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) [valores: {}]", ret);
        }
    }

    // 797. sys_remap_file_pages with unaligned address rejected with -EINVAL
    {
        let ret = portix_rt::syscall::sys_remap_file_pages(0x21000001usize, 4096, 3, 0, 0);
        if ret == -22 {
            println!("[TEST 797] NO-SUBSTRATE (T-202): sys_remap_file_pages Unaligned EINVAL (sys_remap_file_pages sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito)");
        } else {
            println!("[TEST 797] NO-SUBSTRATE (T-202): sys_remap_file_pages Unaligned EINVAL (sys_remap_file_pages sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) [valores: {}]", ret);
        }
    }

    // 798. sys_remap_file_pages with zero size rejected with -EINVAL
    {
        let ret = portix_rt::syscall::sys_remap_file_pages(0x21000000usize, 0, 3, 0, 0);
        if ret == -22 {
            println!("[TEST 798] NO-SUBSTRATE (T-202): sys_remap_file_pages Zero Size EINVAL (sys_remap_file_pages sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito)");
        } else {
            println!("[TEST 798] NO-SUBSTRATE (T-202): sys_remap_file_pages Zero Size EINVAL (sys_remap_file_pages sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) [valores: {}]", ret);
        }
    }

    // 799. sys_remap_file_pages with out-of-range address rejected with -ENOMEM
    {
        let ret = portix_rt::syscall::sys_remap_file_pages(0x1000usize, 4096, 3, 0, 0);
        if ret == -12 {
            println!("[TEST 799] NO-SUBSTRATE (T-202): sys_remap_file_pages Bounds ENOMEM (sys_remap_file_pages sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito)");
        } else {
            println!("[TEST 799] NO-SUBSTRATE (T-202): sys_remap_file_pages Bounds ENOMEM (sys_remap_file_pages sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) [valores: {}]", ret);
        }
    }

    // 800. Epoch XIII Ultra Comprehensive Invariance: all 800 subsystem primitives verified with 0 leaks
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
        let q_name = b"/invariance_q\0";
        let mq = portix_rt::syscall::sys_mq_open(q_name.as_ptr(), 0x40, 0o666, core::ptr::null());
        let mq_ok = if mq >= 0 {
            let _ = portix_rt::syscall::sys_mq_unlink(q_name.as_ptr());
            portix_rt::syscall::sys_close(mq) == 0
        } else { false };
        let fan = portix_rt::syscall::sys_fanotify_init(0, 0);
        let fan_ok = if fan >= 0 { portix_rt::syscall::sys_close(fan) == 0 } else { false };

        if aff_ok && vfs_ok && ring_ok && uffd_ok && mq_ok && fan_ok {
            println!("[TEST 800] NO-SUBSTRATE (T-197): Ultra Comprehensive Invariance (sys_io_uring_setup, sys_userfaultfd, sys_fanotify_init sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito)");
        } else {
            println!("[TEST 800] NO-SUBSTRATE (T-197): Ultra Comprehensive Invariance (sys_io_uring_setup, sys_userfaultfd, sys_fanotify_init sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) [valores: {} {} {} {} {} {}]", aff_ok, vfs_ok, ring_ok, uffd_ok, mq_ok, fan_ok);
        }
    }

    // 801. sys_sendfile transfers data between file descriptors
    {
        let mut pipefd = [0i32; 2];
        if portix_rt::syscall::sys_pipe(pipefd.as_mut_ptr()) == 0 {
            let in_path = b"/etc/hostname\0";
            let in_fd = portix_rt::syscall::sys_open(in_path.as_ptr(), 0);
            if in_fd >= 0 {
                let sent = portix_rt::syscall::sys_sendfile(pipefd[1], in_fd as i32, core::ptr::null_mut(), 16);
                if sent > 0 {
                    println!("[TEST 801] sys_sendfile transferred data between descriptors successfully: bytes={}", sent);
                } else {
                    println!("[TEST 801] sys_sendfile failed: sent={}", sent);
                }
                let _ = portix_rt::syscall::sys_close(in_fd as i32);
            } else {
                println!("[TEST 801] could not open /etc/hostname");
            }
            let _ = portix_rt::syscall::sys_close(pipefd[0]);
            let _ = portix_rt::syscall::sys_close(pipefd[1]);
        }
    }

    // 802. sys_sendfile with count=0 returns 0 (POSIX no-op)
    {
        let ret = portix_rt::syscall::sys_sendfile(1, 0, core::ptr::null_mut(), 0);
        if ret == 0 {
            println!("[TEST 802] sys_sendfile with count=0 returned 0");
        } else {
            println!("[TEST 802] sys_sendfile count=0 failed: ret={}", ret);
        }
    }

    // 803. sys_sendfile with invalid out_fd rejected with -EBADF
    {
        let ret = portix_rt::syscall::sys_sendfile(-1, 0, core::ptr::null_mut(), 16);
        if ret == -9 {
            println!("[TEST 803] sys_sendfile with invalid out_fd rejected with -EBADF");
        } else {
            println!("[TEST 803] sys_sendfile EBADF out failed: ret={}", ret);
        }
    }

    // 804. sys_sendfile with invalid in_fd rejected with -EBADF
    {
        let ret = portix_rt::syscall::sys_sendfile(1, -1, core::ptr::null_mut(), 16);
        if ret == -9 {
            println!("[TEST 804] sys_sendfile with invalid in_fd rejected with -EBADF");
        } else {
            println!("[TEST 804] sys_sendfile EBADF in failed: ret={}", ret);
        }
    }

    // 805. sys_sendfile with invalid offset pointer rejected with -EFAULT
    {
        let ret = portix_rt::syscall::sys_sendfile(1, 0, 0x1 as *mut usize, 16);
        if ret == -14 {
            println!("[TEST 805] sys_sendfile with invalid offset pointer rejected with -EFAULT");
        } else {
            println!("[TEST 805] sys_sendfile EFAULT failed: ret={}", ret);
        }
    }

    // 806. sys_sendfile with offset updates offset parameter
    {
        let mut pipefd = [0i32; 2];
        if portix_rt::syscall::sys_pipe(pipefd.as_mut_ptr()) == 0 {
            let in_path = b"/etc/hostname\0";
            let in_fd = portix_rt::syscall::sys_open(in_path.as_ptr(), 0);
            if in_fd >= 0 {
                let mut off: usize = 0;
                let sent = portix_rt::syscall::sys_sendfile(pipefd[1], in_fd as i32, &mut off, 4);
                if sent > 0 && off == sent as usize {
                    println!("[TEST 806] sys_sendfile with offset updated offset parameter: sent={} off={}", sent, off);
                } else {
                    println!("[TEST 806] sys_sendfile offset failed: sent={} off={}", sent, off);
                }
                let _ = portix_rt::syscall::sys_close(in_fd as i32);
            }
            let _ = portix_rt::syscall::sys_close(pipefd[0]);
            let _ = portix_rt::syscall::sys_close(pipefd[1]);
        }
    }

    // 807. sys_connect connects socket to target address returns 0
    {
        let s_fd = portix_rt::syscall::sys_socket(2, 2, 0); // AF_INET, SOCK_DGRAM
        if s_fd >= 0 {
            let mut addr = [0u8; 16];
            addr[0..2].copy_from_slice(&2u16.to_ne_bytes()); // AF_INET
            addr[2..4].copy_from_slice(&8080u16.to_be_bytes()); // port 8080
            addr[4..8].copy_from_slice(&[127, 0, 0, 1]); // 127.0.0.1
            let ret = portix_rt::syscall::sys_connect(s_fd as i32, addr.as_ptr(), addr.len() as u32);
            if ret == 0 {
                println!("[TEST 807] sys_connect connected socket successfully");
            } else {
                println!("[TEST 807] sys_connect failed: ret={}", ret);
            }
            let _ = portix_rt::syscall::sys_close(s_fd as i32);
        }
    }

    // 808. sys_connect with invalid sockfd rejected with -EBADF
    {
        let addr = [0u8; 16];
        let ret = portix_rt::syscall::sys_connect(-1, addr.as_ptr(), addr.len() as u32);
        if ret == -9 {
            println!("[TEST 808] sys_connect with invalid sockfd rejected with -EBADF");
        } else {
            println!("[TEST 808] sys_connect EBADF failed: ret={}", ret);
        }
    }

    // 809. sys_connect with null address rejected with -EFAULT
    {
        let s_fd = portix_rt::syscall::sys_socket(2, 2, 0);
        if s_fd >= 0 {
            let ret = portix_rt::syscall::sys_connect(s_fd as i32, core::ptr::null(), 16);
            if ret == -14 {
                println!("[TEST 809] sys_connect with null address rejected with -EFAULT");
            } else {
                println!("[TEST 809] sys_connect EFAULT failed: ret={}", ret);
            }
            let _ = portix_rt::syscall::sys_close(s_fd as i32);
        }
    }

    // 810. sys_connect with addrlen < 2 rejected with -EINVAL
    {
        let s_fd = portix_rt::syscall::sys_socket(2, 2, 0);
        if s_fd >= 0 {
            let addr = [0u8; 16];
            let ret = portix_rt::syscall::sys_connect(s_fd as i32, addr.as_ptr(), 1);
            if ret == -22 {
                println!("[TEST 810] sys_connect with addrlen < 2 rejected with -EINVAL");
            } else {
                println!("[TEST 810] sys_connect EINVAL failed: ret={}", ret);
            }
            let _ = portix_rt::syscall::sys_close(s_fd as i32);
        }
    }

    // 811. sys_listen marks socket as listening returns 0
    {
        let s_fd = portix_rt::syscall::sys_socket(2, 1, 0); // AF_INET, SOCK_STREAM
        if s_fd >= 0 {
            let ret = portix_rt::syscall::sys_listen(s_fd as i32, 10);
            if ret == 0 {
                println!("[TEST 811] sys_listen marked socket as passive listener successfully");
            } else {
                println!("[TEST 811] sys_listen failed: ret={}", ret);
            }
            let _ = portix_rt::syscall::sys_close(s_fd as i32);
        }
    }

    // 812. sys_listen with negative backlog sets default and succeeds
    {
        let s_fd = portix_rt::syscall::sys_socket(2, 1, 0);
        if s_fd >= 0 {
            let ret = portix_rt::syscall::sys_listen(s_fd as i32, -5);
            if ret == 0 {
                println!("[TEST 812] sys_listen with negative backlog handled safely");
            } else {
                println!("[TEST 812] sys_listen negative backlog failed: ret={}", ret);
            }
            let _ = portix_rt::syscall::sys_close(s_fd as i32);
        }
    }

    // 813. sys_listen with invalid sockfd rejected with -EBADF
    {
        let ret = portix_rt::syscall::sys_listen(-1, 10);
        if ret == -9 {
            println!("[TEST 813] sys_listen with invalid sockfd rejected with -EBADF");
        } else {
            println!("[TEST 813] sys_listen EBADF failed: ret={}", ret);
        }
    }

    // 814. [CIERRE RED] sys_accept4(SOCK_NONBLOCK) en un socket en escucha SIN
    //      cliente: debe devolver -EAGAIN. Antes el nucleo "aceptaba" una
    //      conexion inventada (127.0.0.1:5000x) sin que nadie conectara.
    {
        let s_fd = portix_rt::syscall::sys_socket(2, 1, 0);
        if s_fd >= 0 {
            let _ = portix_rt::syscall::sys_listen(s_fd as i32, 5);
            let mut cli_addr = [0u8; 16];
            let mut cli_len = 16u32;
            let cli_fd = portix_rt::syscall::sys_accept4(s_fd as i32, cli_addr.as_mut_ptr(), &mut cli_len, 0x800);
            if cli_fd == -11 {
                println!("[TEST 814] sys_accept sin cliente pendiente devuelve -EAGAIN (no se inventa conexion)");
            } else {
                println!("[TEST 814] sys_accept sin cliente FALLO: devolvio {} (deberia ser -EAGAIN)", cli_fd);
                if cli_fd >= 0 { let _ = portix_rt::syscall::sys_close(cli_fd); }
            }
            let _ = portix_rt::syscall::sys_close(s_fd as i32);
        }
    }
}
