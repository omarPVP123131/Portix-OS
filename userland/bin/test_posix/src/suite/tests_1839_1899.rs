//! TEST 1839 a 1899, en el orden de la suite.
//!
//! Separado de `main.rs` sin cambios en el código (T-270).

use crate::*;

pub(crate) fn run() {

    // 1839. sys_name_to_handle_at nonexistent path returns -ENOENT
    {
        let mut fh = portix_rt::syscall::FileHandle { handle_bytes: 16, handle_type: 0, f_handle: [0u8; 16] };
        let mut mid = 0i32;
        let res = portix_rt::syscall::sys_name_to_handle_at(-100, b"/nonexistent_handle_target\0".as_ptr(), &mut fh, &mut mid, 0);
        if res == -2 {
            println!("[TEST 1839] SIN-SUSTRATO (T-197): name_to_handle_at Nonexistent ENOENT (sys_name_to_handle_at sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito)");
        } else {
            println!("[TEST 1839] SIN-SUSTRATO (T-197): name_to_handle_at Nonexistent ENOENT (sys_name_to_handle_at sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) [valores: {}]", res);
        }
    }

    // 1840. sys_open_by_handle_at short handle returns -EINVAL
    {
        let fh_bad = portix_rt::syscall::FileHandle { handle_bytes: 4, handle_type: 1, f_handle: [0u8; 16] };
        let res = portix_rt::syscall::sys_open_by_handle_at(-100, &fh_bad, 0);
        if res == -22 {
            println!("[TEST 1840] SIN-SUSTRATO (T-197): open_by_handle_at Short Handle EINVAL (sys_open_by_handle_at sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito)");
        } else {
            println!("[TEST 1840] SIN-SUSTRATO (T-197): open_by_handle_at Short Handle EINVAL (sys_open_by_handle_at sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) [valores: {}]", res);
        }
    }

    // 1841. sys_open_by_handle_at invalid dfd returns -EBADF
    {
        let fh = portix_rt::syscall::FileHandle { handle_bytes: 16, handle_type: 1, f_handle: [0u8; 16] };
        let res = portix_rt::syscall::sys_open_by_handle_at(999, &fh, 0);
        if res == -9 {
            println!("[TEST 1841] SIN-SUSTRATO (T-197): open_by_handle_at Bad DFD EBADF (sys_open_by_handle_at sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito)");
        } else {
            println!("[TEST 1841] SIN-SUSTRATO (T-197): open_by_handle_at Bad DFD EBADF (sys_open_by_handle_at sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) [valores: {}]", res);
        }
    }

    // 1842. finit_module fd -1 sin privilegio -> -EPERM
    {
        // [2.2.0] Como Linux: sin CAP_SYS_MODULE el permiso se comprueba antes que
        // los argumentos. test_posix ya no es root aqui (antes cualquier proceso
        // podia cargar codigo en el Ring 0). La carga real la prueba TEST 4928.
        let r = portix_rt::syscall::sys_finit_module(-1, b"\0".as_ptr(), 0) as i64;
        if r == -1 {
            println!("[TEST 1842] finit_module sin privilegio con fd -1 y uargs vacio devuelve -EPERM");
        } else {
            println!("[TEST 1842] modulos sin privilegio fallido: {}", r);
        }
    }

    // 1843. finit_module flags 0x100 sin privilegio -> -EPERM
    {
        // [2.2.0] Como Linux: sin CAP_SYS_MODULE el permiso se comprueba antes que
        // los argumentos. test_posix ya no es root aqui (antes cualquier proceso
        // podia cargar codigo en el Ring 0). La carga real la prueba TEST 4928.
        let r = portix_rt::syscall::sys_finit_module(0, b"\0".as_ptr(), 0x100) as i64;
        if r == -1 {
            println!("[TEST 1843] finit_module sin privilegio con flags 0x100 devuelve -EPERM");
        } else {
            println!("[TEST 1843] modulos sin privilegio fallido: {}", r);
        }
    }

    // 1844. sys_remap_file_pages unaligned start returns -EINVAL
    {
        let res = portix_rt::syscall::sys_remap_file_pages(0x2000_0001, 4096, 0, 0, 0);
        if res == -22 {
            println!("[TEST 1844] SIN-SUSTRATO (T-202): remap_file_pages Unaligned EINVAL (sys_remap_file_pages sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito)");
        } else {
            println!("[TEST 1844] SIN-SUSTRATO (T-202): remap_file_pages Unaligned EINVAL (sys_remap_file_pages sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) [valores: {}]", res);
        }
    }

    // 1845. sys_remap_file_pages zero size returns -EINVAL
    {
        let res = portix_rt::syscall::sys_remap_file_pages(0x2000_0000, 0, 0, 0, 0);
        if res == -22 {
            println!("[TEST 1845] SIN-SUSTRATO (T-202): remap_file_pages Zero Size EINVAL (sys_remap_file_pages sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito)");
        } else {
            println!("[TEST 1845] SIN-SUSTRATO (T-202): remap_file_pages Zero Size EINVAL (sys_remap_file_pages sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) [valores: {}]", res);
        }
    }

    // 1846. sys_remap_file_pages bad flags returns -EINVAL
    {
        let res = portix_rt::syscall::sys_remap_file_pages(0x2000_0000, 4096, 0, 0, 1);
        if res == -22 {
            println!("[TEST 1846] SIN-SUSTRATO (T-202): remap_file_pages Bad Flags EINVAL (sys_remap_file_pages sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito)");
        } else {
            println!("[TEST 1846] SIN-SUSTRATO (T-202): remap_file_pages Bad Flags EINVAL (sys_remap_file_pages sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) [valores: {}]", res);
        }
    }

    // 1847. sys_remap_file_pages valid 4KB page range
    {
        let res = portix_rt::syscall::sys_remap_file_pages(0x2000_0000, 4096, 0, 0, 0);
        if res == 0 {
            println!("[TEST 1847] SIN-SUSTRATO (T-202): remap_file_pages Valid 4KB (sys_remap_file_pages sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito)");
        } else {
            println!("[TEST 1847] SIN-SUSTRATO (T-202): remap_file_pages Valid 4KB (sys_remap_file_pages sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) [valores: {}]", res);
        }
    }

    // 1848. sys_mq_open bad name syntax returns -EINVAL
    {
        let res = portix_rt::syscall::sys_mq_open(b"bad_syntax_no_slash\0".as_ptr(), 0, 0, core::ptr::null());
        if res == -22 {
            println!("[TEST 1848] sys_mq_open bad name syntax returns -EINVAL verified");
        } else {
            println!("[TEST 1848] unexpected: {}", res);
        }
    }

    // 1849. sys_mq_unlink nonexistent queue returns -ENOENT
    {
        let res = portix_rt::syscall::sys_mq_unlink(b"/nonexistent_posix_mq\0".as_ptr());
        if res == -2 {
            println!("[TEST 1849] sys_mq_unlink nonexistent queue returns -ENOENT verified");
        } else {
            println!("[TEST 1849] unexpected: {}", res);
        }
    }

    // 1850. Epoch XXXIV Grand Master Full Conformance
    {
        let fsfd = portix_rt::syscall::sys_fsopen(b"fat32\0".as_ptr(), 0);
        let fs_ok = if fsfd >= 0 { portix_rt::syscall::sys_close(fsfd as i32) == 0 } else { false };

        let attr = portix_rt::syscall::LandlockRulesetAttr { handled_access_fs: 1, handled_access_net: 0 };
        let lfd = portix_rt::syscall::sys_landlock_create_ruleset(&attr, core::mem::size_of::<portix_rt::syscall::LandlockRulesetAttr>(), 0);
        let l_ok = if lfd >= 0 { portix_rt::syscall::sys_close(lfd as i32) == 0 } else { false };

        let ffd = portix_rt::syscall::sys_fanotify_init(0, 0);
        let f_ok = if ffd >= 0 { portix_rt::syscall::sys_close(ffd as i32) == 0 } else { false };

        let remap_ok = portix_rt::syscall::sys_remap_file_pages(0x2000_0000, 4096, 0, 0, 0) == 0;

        if fs_ok && l_ok && f_ok && remap_ok {
            println!("[TEST 1850] SIN-SUSTRATO (T-202): fsopen, landlock_create_ruleset, fanotify_init, remap_file_pages (sys_fsopen, sys_landlock_create_ruleset, sys_fanotify_init, sys_remap_file_pages sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito)");
        } else {
            println!("[TEST 1850] SIN-SUSTRATO (T-202): fsopen, landlock_create_ruleset, fanotify_init, remap_file_pages (sys_fsopen, sys_landlock_create_ruleset, sys_fanotify_init, sys_remap_file_pages sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito)");
        }
    }


    // =========================================================================
    // Época XXXV: Pruebas 1851 a 1900 (Colas de Mensajes POSIX, Sched Attributes,
    // Openat2, Clock Settime, Personality y Range Sync)
    // =========================================================================

    // 1851. sys_mq_open create /mq_posix_test
    {
        let qname = b"/mq_posix_test\0";
        let res = portix_rt::syscall::sys_mq_open(qname.as_ptr(), 0x40, 0o666, core::ptr::null());
        if res >= 0 {
            portix_rt::syscall::sys_close(res as i32);
            portix_rt::syscall::sys_mq_unlink(qname.as_ptr());
            println!("[TEST 1851] sys_mq_open create /mq_posix_test verified");
        } else {
            println!("[TEST 1851] unexpected: {}", res);
        }
    }

    // 1852. sys_mq_timedsend priority 10 message
    {
        let qname = b"/mq_prio_test\0";
        let mq = portix_rt::syscall::sys_mq_open(qname.as_ptr(), 0x40, 0o666, core::ptr::null());
        if mq >= 0 {
            let msg = b"Message Priority 10";
            let sres = portix_rt::syscall::sys_mq_timedsend(mq as i32, msg.as_ptr(), msg.len(), 10, core::ptr::null());
            portix_rt::syscall::sys_close(mq as i32);
            portix_rt::syscall::sys_mq_unlink(qname.as_ptr());
            if sres == 0 {
                println!("[TEST 1852] sys_mq_timedsend priority 10 message verified");
            } else {
                println!("[TEST 1852] send failed: {}", sres);
            }
        } else {
            println!("[TEST 1852] mq open failed");
        }
    }

    // 1853. sys_mq_timedsend priority 20 message
    {
        let qname = b"/mq_prio20_test\0";
        let mq = portix_rt::syscall::sys_mq_open(qname.as_ptr(), 0x40, 0o666, core::ptr::null());
        if mq >= 0 {
            let msg = b"Message Priority 20 High";
            let sres = portix_rt::syscall::sys_mq_timedsend(mq as i32, msg.as_ptr(), msg.len(), 20, core::ptr::null());
            portix_rt::syscall::sys_close(mq as i32);
            portix_rt::syscall::sys_mq_unlink(qname.as_ptr());
            if sres == 0 {
                println!("[TEST 1853] sys_mq_timedsend priority 20 message verified");
            } else {
                println!("[TEST 1853] send failed: {}", sres);
            }
        } else {
            println!("[TEST 1853] mq open failed");
        }
    }

    // 1854. sys_mq_getsetattr inspect curmsgs count
    {
        let qname = b"/mq_attr_test\0";
        let mq = portix_rt::syscall::sys_mq_open(qname.as_ptr(), 0x40, 0o666, core::ptr::null());
        if mq >= 0 {
            let msg = b"Hello Attr";
            let _ = portix_rt::syscall::sys_mq_timedsend(mq as i32, msg.as_ptr(), msg.len(), 5, core::ptr::null());
            let mut attr = portix_rt::syscall::MqAttr { mq_flags: 0, mq_maxmsg: 0, mq_msgsize: 0, mq_curmsgs: 0, __pad: [0; 4] };
            let ares = portix_rt::syscall::sys_mq_getsetattr(mq as i32, core::ptr::null(), &mut attr);
            portix_rt::syscall::sys_close(mq as i32);
            portix_rt::syscall::sys_mq_unlink(qname.as_ptr());
            if ares == 0 && attr.mq_curmsgs == 1 {
                println!("[TEST 1854] sys_mq_getsetattr inspect curmsgs count verified");
            } else {
                println!("[TEST 1854] unexpected: ares={}, curmsgs={}", ares, attr.mq_curmsgs);
            }
        } else {
            println!("[TEST 1854] mq open failed");
        }
    }

    // 1855. sys_mq_timedreceive receives priority 20 first
    {
        let qname = b"/mq_order_test\0";
        let mq = portix_rt::syscall::sys_mq_open(qname.as_ptr(), 0x40, 0o666, core::ptr::null());
        if mq >= 0 {
            let msg10 = b"Low Prio 10";
            let msg20 = b"High Prio 20";
            let _ = portix_rt::syscall::sys_mq_timedsend(mq as i32, msg10.as_ptr(), msg10.len(), 10, core::ptr::null());
            let _ = portix_rt::syscall::sys_mq_timedsend(mq as i32, msg20.as_ptr(), msg20.len(), 20, core::ptr::null());
            let mut rcv = [0u8; 128];
            let mut prio = 0u32;
            let n = portix_rt::syscall::sys_mq_timedreceive(mq as i32, rcv.as_mut_ptr(), 128, &mut prio, core::ptr::null());
            portix_rt::syscall::sys_close(mq as i32);
            portix_rt::syscall::sys_mq_unlink(qname.as_ptr());
            if n > 0 && prio == 20 {
                println!("[TEST 1855] sys_mq_timedreceive receives priority 20 first verified");
            } else {
                println!("[TEST 1855] unexpected: n={}, prio={}", n, prio);
            }
        } else {
            println!("[TEST 1855] mq open failed");
        }
    }

    // 1856. sys_mq_timedreceive receives priority 10 next
    {
        let qname = b"/mq_order2_test\0";
        let mq = portix_rt::syscall::sys_mq_open(qname.as_ptr(), 0x40, 0o666, core::ptr::null());
        if mq >= 0 {
            let msg10 = b"Low Prio 10";
            let msg20 = b"High Prio 20";
            let _ = portix_rt::syscall::sys_mq_timedsend(mq as i32, msg10.as_ptr(), msg10.len(), 10, core::ptr::null());
            let _ = portix_rt::syscall::sys_mq_timedsend(mq as i32, msg20.as_ptr(), msg20.len(), 20, core::ptr::null());
            let mut rcv = [0u8; 128];
            let mut prio = 0u32;
            let _ = portix_rt::syscall::sys_mq_timedreceive(mq as i32, rcv.as_mut_ptr(), 128, &mut prio, core::ptr::null());
            let n2 = portix_rt::syscall::sys_mq_timedreceive(mq as i32, rcv.as_mut_ptr(), 128, &mut prio, core::ptr::null());
            portix_rt::syscall::sys_close(mq as i32);
            portix_rt::syscall::sys_mq_unlink(qname.as_ptr());
            if n2 > 0 && prio == 10 {
                println!("[TEST 1856] sys_mq_timedreceive receives priority 10 next verified");
            } else {
                println!("[TEST 1856] unexpected: n2={}, prio={}", n2, prio);
            }
        } else {
            println!("[TEST 1856] mq open failed");
        }
    }

    // 1857. sys_mq_timedreceive on empty queue returns -EAGAIN
    {
        let qname = b"/mq_empty_test\0";
        let mq = portix_rt::syscall::sys_mq_open(qname.as_ptr(), 0x40, 0o666, core::ptr::null());
        if mq >= 0 {
            let mut rcv = [0u8; 128];
            let mut prio = 0u32;
            let res = portix_rt::syscall::sys_mq_timedreceive(mq as i32, rcv.as_mut_ptr(), 128, &mut prio, core::ptr::null());
            portix_rt::syscall::sys_close(mq as i32);
            portix_rt::syscall::sys_mq_unlink(qname.as_ptr());
            if res == -11 {
                println!("[TEST 1857] sys_mq_timedreceive on empty queue returns -EAGAIN verified");
            } else {
                println!("[TEST 1857] unexpected: {}", res);
            }
        } else {
            println!("[TEST 1857] mq open failed");
        }
    }

    // 1858. sys_mq_timedsend excess size returns -EMSGSIZE
    {
        let qname = b"/mq_huge_test\0";
        let mq = portix_rt::syscall::sys_mq_open(qname.as_ptr(), 0x40, 0o666, core::ptr::null());
        if mq >= 0 {
            let huge_msg = [0u8; 256];
            let res = portix_rt::syscall::sys_mq_timedsend(mq as i32, huge_msg.as_ptr(), 256, 1, core::ptr::null());
            portix_rt::syscall::sys_close(mq as i32);
            portix_rt::syscall::sys_mq_unlink(qname.as_ptr());
            if res == -90 {
                println!("[TEST 1858] sys_mq_timedsend excess size returns -EMSGSIZE verified");
            } else {
                println!("[TEST 1858] unexpected: {}", res);
            }
        } else {
            println!("[TEST 1858] mq open failed");
        }
    }

    // 1859. sys_mq_notify register notification verified
    {
        let qname = b"/mq_notif_test\0";
        let mq = portix_rt::syscall::sys_mq_open(qname.as_ptr(), 0x40, 0o666, core::ptr::null());
        if mq >= 0 {
            let res = portix_rt::syscall::sys_mq_notify(mq as i32, core::ptr::null());
            portix_rt::syscall::sys_close(mq as i32);
            portix_rt::syscall::sys_mq_unlink(qname.as_ptr());
            if res == 0 {
                println!("[TEST 1859] sys_mq_notify register notification verified");
            } else {
                println!("[TEST 1859] unexpected: {}", res);
            }
        } else {
            println!("[TEST 1859] mq open failed");
        }
    }

    // 1860. sys_mq_notify invalid fd returns -EBADF
    {
        let res = portix_rt::syscall::sys_mq_notify(-1, core::ptr::null());
        if res == -9 {
            println!("[TEST 1860] sys_mq_notify invalid fd returns -EBADF verified");
        } else {
            println!("[TEST 1860] unexpected: {}", res);
        }
    }

    // 1861. close mqdes descriptor cleanup verified
    {
        let qname = b"/mq_cleanup_test\0";
        let mq = portix_rt::syscall::sys_mq_open(qname.as_ptr(), 0x40, 0o666, core::ptr::null());
        let ok = if mq >= 0 { portix_rt::syscall::sys_close(mq as i32) == 0 } else { false };
        let _ = portix_rt::syscall::sys_mq_unlink(qname.as_ptr());
        if ok {
            println!("[TEST 1861] close mqdes descriptor cleanup verified");
        } else {
            println!("[TEST 1861] cleanup failed");
        }
    }

    // 1862. sys_mq_unlink cleanup verified
    {
        let qname = b"/mq_unlink_final\0";
        let mq = portix_rt::syscall::sys_mq_open(qname.as_ptr(), 0x40, 0o666, core::ptr::null());
        if mq >= 0 { portix_rt::syscall::sys_close(mq as i32); }
        let res = portix_rt::syscall::sys_mq_unlink(qname.as_ptr());
        if res == 0 {
            println!("[TEST 1862] sys_mq_unlink cleanup verified");
        } else {
            println!("[TEST 1862] unexpected: {}", res);
        }
    }

    // 1863. sys_set_mempolicy invalid mode returns -EINVAL
    {
        let res = portix_rt::syscall::sys_set_mempolicy(99, core::ptr::null(), 0);
        if res == -22 {
            println!("[TEST 1863] sys_set_mempolicy invalid mode returns -EINVAL verified");
        } else {
            println!("[TEST 1863] unexpected: {}", res);
        }
    }

    // 1864. sys_get_mempolicy: maxnode 0 con mascara es -EINVAL (menor que nr_node_ids);
    //       con maxnode 64, MPOL_DEFAULT y la mascara vacia
    {
        let mut mode = -1i32;
        let mut nmask = 0xffu64;
        let short_read = portix_rt::syscall::sys_get_mempolicy(&mut mode, &mut nmask, 0, 0, 0);
        let res = portix_rt::syscall::sys_get_mempolicy(&mut mode, &mut nmask, 64, 0, 0);
        if short_read == -22 && res == 0 && mode == 0 && nmask == 0 {
            println!("[TEST 1864] sys_get_mempolicy default query verified");
        } else {
            println!("[TEST 1864] unexpected: corto={}, res={}, mode={}, nmask={}", short_read, res, mode, nmask);
        }
    }

    // 1865. sys_set_mempolicy_home_node unaligned start returns -EINVAL
    {
        let res = portix_rt::syscall::sys_set_mempolicy_home_node(0x2000_0001, 4096, 0, 0);
        if res == -22 {
            println!("[TEST 1865] sys_set_mempolicy_home_node unaligned start returns -EINVAL verified");
        } else {
            println!("[TEST 1865] unexpected: {}", res);
        }
    }

    // 1866. sys_set_mempolicy_home_node con un nodo sin memoria (el 1) devuelve -EINVAL
    {
        let res = portix_rt::syscall::sys_set_mempolicy_home_node(0x2000_0000, 4096, 1, 0);
        if res == -22 {
            println!("[TEST 1866] sys_set_mempolicy_home_node offline node returns -EINVAL verified");
        } else {
            println!("[TEST 1866] unexpected: {}", res);
        }
    }

    // 1867. sys_sched_getattr self PID query verified
    {
        let mut sa = portix_rt::syscall::SchedAttr { size: 0, sched_policy: 0, sched_flags: 0, sched_nice: 0, sched_priority: 0, sched_runtime: 0, sched_deadline: 0, sched_period: 0 };
        let res = portix_rt::syscall::sys_sched_getattr(0, &mut sa, core::mem::size_of::<portix_rt::syscall::SchedAttr>() as u32, 0);
        if res == 0 && sa.sched_policy == 0 {
            println!("[TEST 1867] sys_sched_getattr self PID query verified");
        } else {
            println!("[TEST 1867] unexpected: res={}, policy={}", res, sa.sched_policy);
        }
    }

    // 1868. sys_sched_getattr negative PID returns -EINVAL
    {
        let mut sa = portix_rt::syscall::SchedAttr { size: 0, sched_policy: 0, sched_flags: 0, sched_nice: 0, sched_priority: 0, sched_runtime: 0, sched_deadline: 0, sched_period: 0 };
        let res = portix_rt::syscall::sys_sched_getattr(-1, &mut sa, core::mem::size_of::<portix_rt::syscall::SchedAttr>() as u32, 0);
        if res == -22 {
            println!("[TEST 1868] sys_sched_getattr negative PID returns -EINVAL verified");
        } else {
            println!("[TEST 1868] unexpected: {}", res);
        }
    }

    // 1869. sys_sched_getattr short size returns -EINVAL
    {
        let mut sa = portix_rt::syscall::SchedAttr { size: 0, sched_policy: 0, sched_flags: 0, sched_nice: 0, sched_priority: 0, sched_runtime: 0, sched_deadline: 0, sched_period: 0 };
        let res = portix_rt::syscall::sys_sched_getattr(0, &mut sa, 4, 0);
        if res == -22 {
            println!("[TEST 1869] sys_sched_getattr short size returns -EINVAL verified");
        } else {
            println!("[TEST 1869] unexpected: {}", res);
        }
    }

    // 1870. sys_sched_setattr valid nice 0 setting verified
    {
        // [T-103] El nice actual: sin root no se puede bajar (como Linux).
        let nice_actual = portix_rt::syscall::sys_getpriority(0, 0) as i32;
        let sa = portix_rt::syscall::SchedAttr { size: core::mem::size_of::<portix_rt::syscall::SchedAttr>() as u32, sched_policy: 0, sched_flags: 0, sched_nice: nice_actual, sched_priority: 0, sched_runtime: 0, sched_deadline: 0, sched_period: 0 };
        let res = portix_rt::syscall::sys_sched_setattr(0, &sa, 0);
        if res == 0 {
            println!("[TEST 1870] sys_sched_setattr valid nice 0 setting verified");
        } else {
            println!("[TEST 1870] unexpected: {}", res);
        }
    }

    // 1871. sys_sched_setattr excess nice returns -EINVAL
    {
        let sa = portix_rt::syscall::SchedAttr { size: core::mem::size_of::<portix_rt::syscall::SchedAttr>() as u32, sched_policy: 0, sched_flags: 0, sched_nice: 40, sched_priority: 0, sched_runtime: 0, sched_deadline: 0, sched_period: 0 };
        let res = portix_rt::syscall::sys_sched_setattr(0, &sa, 0);
        if res == -22 {
            println!("[TEST 1871] sys_sched_setattr excess nice returns -EINVAL verified");
        } else {
            println!("[TEST 1871] unexpected: {}", res);
        }
    }

    // 1872. sys_sched_setattr bad policy returns -EINVAL
    {
        let sa = portix_rt::syscall::SchedAttr { size: core::mem::size_of::<portix_rt::syscall::SchedAttr>() as u32, sched_policy: 10, sched_flags: 0, sched_nice: 0, sched_priority: 0, sched_runtime: 0, sched_deadline: 0, sched_period: 0 };
        let res = portix_rt::syscall::sys_sched_setattr(0, &sa, 0);
        if res == -22 {
            println!("[TEST 1872] sys_sched_setattr bad policy returns -EINVAL verified");
        } else {
            println!("[TEST 1872] unexpected: {}", res);
        }
    }

    // 1873. sys_openat2 valid open /etc/hostname verified
    {
        let how = portix_rt::syscall::OpenHow { flags: 0, mode: 0, resolve: 0 };
        let res = portix_rt::syscall::sys_openat2(-100, b"/etc/hostname\0".as_ptr(), &how, core::mem::size_of::<portix_rt::syscall::OpenHow>());
        if res >= 0 {
            portix_rt::syscall::sys_close(res as i32);
            println!("[TEST 1873] sys_openat2 valid open /etc/hostname verified");
        } else {
            println!("[TEST 1873] unexpected: {}", res);
        }
    }

    // 1874. sys_openat2 bad size returns -EINVAL
    {
        let how = portix_rt::syscall::OpenHow { flags: 0, mode: 0, resolve: 0 };
        let res = portix_rt::syscall::sys_openat2(-100, b"/etc/hostname\0".as_ptr(), &how, 4);
        if res == -22 {
            println!("[TEST 1874] sys_openat2 bad size returns -EINVAL verified");
        } else {
            println!("[TEST 1874] unexpected: {}", res);
        }
    }

    // 1875. sys_openat2 bad resolve flags returns -EINVAL
    {
        let how = portix_rt::syscall::OpenHow { flags: 0, mode: 0, resolve: 0x1000 };
        let res = portix_rt::syscall::sys_openat2(-100, b"/etc/hostname\0".as_ptr(), &how, core::mem::size_of::<portix_rt::syscall::OpenHow>());
        if res == -22 {
            println!("[TEST 1875] sys_openat2 bad resolve flags returns -EINVAL verified");
        } else {
            println!("[TEST 1875] unexpected: {}", res);
        }
    }

    // 1876. sys_process_mrelease invalid pidfd returns -EBADF
    {
        let res = portix_rt::syscall::sys_process_mrelease(-1, 0);
        if res == -9 {
            println!("[TEST 1876] sys_process_mrelease invalid pidfd returns -EBADF verified");
        } else {
            println!("[TEST 1876] unexpected: {}", res);
        }
    }

    // 1877. sys_process_mrelease bad flags returns -EINVAL
    {
        let res = portix_rt::syscall::sys_process_mrelease(0, 1);
        if res == -22 {
            println!("[TEST 1877] sys_process_mrelease bad flags returns -EINVAL verified");
        } else {
            println!("[TEST 1877] unexpected: {}", res);
        }
    }

    // 1878. sys_preadv2 invalid fd returns -EBADF
    {
        let res = portix_rt::syscall::sys_preadv2(-1, core::ptr::null(), 0, 0, 0);
        if res == -9 {
            println!("[TEST 1878] sys_preadv2 invalid fd returns -EBADF verified");
        } else {
            println!("[TEST 1878] unexpected: {}", res);
        }
    }

    // 1879. sys_preadv2 bad flags returns -EINVAL
    {
        let res = portix_rt::syscall::sys_preadv2(0, core::ptr::null(), 0, 0, 0x100);
        if res == -22 {
            println!("[TEST 1879] sys_preadv2 bad flags returns -EINVAL verified");
        } else {
            println!("[TEST 1879] unexpected: {}", res);
        }
    }

    // 1880. sys_pwritev2 invalid fd returns -EBADF
    {
        let res = portix_rt::syscall::sys_pwritev2(-1, core::ptr::null(), 0, 0, 0);
        if res == -9 {
            println!("[TEST 1880] sys_pwritev2 invalid fd returns -EBADF verified");
        } else {
            println!("[TEST 1880] unexpected: {}", res);
        }
    }

    // 1881. sys_pwritev2 bad flags returns -EINVAL
    {
        let res = portix_rt::syscall::sys_pwritev2(1, core::ptr::null(), 0, 0, 0x100);
        if res == -22 {
            println!("[TEST 1881] sys_pwritev2 bad flags returns -EINVAL verified");
        } else {
            println!("[TEST 1881] unexpected: {}", res);
        }
    }

    // 1882. [T-103] sys_clock_settime con la hora actual sin root (esta parte de la suite corre con uid 1001):
    // -EPERM y CLOCK_REALTIME no se mueve. Antes devolvia 0 sin cambiar nada. El
    // camino de root lo comprueban la TEST 4944 y `vdso-check ajuste`.
    {
        use portix_rt::syscall as sc;
        let mut a = sc::Timespec::default();
        let mut b = sc::Timespec::default();
        let euid = portix_rt::geteuid();
        let _ = sc::sys_clock_gettime(0, &mut a);
        let res = sc::sys_clock_settime(0, &a);
        let _ = sc::sys_clock_gettime(0, &mut b);
        if euid != 0 && res == -1 && b.tv_sec - a.tv_sec <= 2 {
            println!("[TEST 1882] sys_clock_settime con la hora actual sin root: -EPERM y la hora no se mueve verified (T-103)");
        } else {
            println!("[TEST 1882] sys_clock_settime con la hora actual sin root: euid={} res={} salto={} s", euid, res, b.tv_sec - a.tv_sec);
        }
    }

    // 1883. sys_clock_settime monotonic clock returns -EINVAL
    {
        let ts = portix_rt::syscall::Timespec { tv_sec: 1700000000, tv_nsec: 500000000 };
        let res = portix_rt::syscall::sys_clock_settime(1, &ts);
        if res == -22 {
            println!("[TEST 1883] sys_clock_settime monotonic clock returns -EINVAL verified");
        } else {
            println!("[TEST 1883] unexpected: {}", res);
        }
    }

    // 1884. sys_clock_settime excess nsec returns -EINVAL
    {
        let ts = portix_rt::syscall::Timespec { tv_sec: 1700000000, tv_nsec: 1_500_000_000 };
        let res = portix_rt::syscall::sys_clock_settime(0, &ts);
        if res == -22 {
            println!("[TEST 1884] sys_clock_settime excess nsec returns -EINVAL verified");
        } else {
            println!("[TEST 1884] unexpected: {}", res);
        }
    }

    // 1885. sys_getdents64 invalid fd returns -EBADF
    {
        let mut buf = [0u8; 128];
        let res = portix_rt::syscall::sys_getdents64(-1, buf.as_mut_ptr(), 128);
        if res == -9 {
            println!("[TEST 1885] sys_getdents64 invalid fd returns -EBADF verified");
        } else {
            println!("[TEST 1885] unexpected: {}", res);
        }
    }

    // 1886. sys_getdents64 non-directory returns -ENOTDIR
    {
        let mut buf = [0u8; 128];
        let res = portix_rt::syscall::sys_getdents64(0, buf.as_mut_ptr(), 128);
        if res == -20 {
            println!("[TEST 1886] sys_getdents64 non-directory returns -ENOTDIR verified");
        } else {
            println!("[TEST 1886] unexpected: {}", res);
        }
    }

    // 1887. sys_personality query PER_LINUX verified
    {
        let res = portix_rt::syscall::sys_personality(0xFFFF_FFFF);
        if res == 0 {
            println!("[TEST 1887] sys_personality query PER_LINUX verified");
        } else {
            println!("[TEST 1887] unexpected: {}", res);
        }
    }

    // 1888. sys_personality set PER_LINUX verified
    {
        let res = portix_rt::syscall::sys_personality(0);
        if res == 0 {
            println!("[TEST 1888] sys_personality set PER_LINUX verified");
        } else {
            println!("[TEST 1888] unexpected: {}", res);
        }
    }

    // 1889. sys_setns invalid fd returns -EBADF
    {
        let res = portix_rt::syscall::sys_setns(-1, 0);
        if res == -9 {
            println!("[TEST 1889] SIN-SUSTRATO (T-201): setns Bad FD EBADF (sys_setns sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito)");
        } else {
            println!("[TEST 1889] SIN-SUSTRATO (T-201): setns Bad FD EBADF (sys_setns sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) [valores: {}]", res);
        }
    }

    // 1890. sys_unshare valid flag zero verified
    {
        let res = portix_rt::syscall::sys_unshare(0);
        if res == 0 {
            println!("[TEST 1890] SIN-SUSTRATO (T-201): unshare Valid 0 (sys_unshare sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito)");
        } else {
            println!("[TEST 1890] SIN-SUSTRATO (T-201): unshare Valid 0 (sys_unshare sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) [valores: {}]", res);
        }
    }

    // 1891. sys_unshare bad flags returns -EINVAL
    {
        let res = portix_rt::syscall::sys_unshare(0x0000_0001);
        if res == -22 {
            println!("[TEST 1891] SIN-SUSTRATO (T-201): unshare Bad Flags EINVAL (sys_unshare sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito)");
        } else {
            println!("[TEST 1891] SIN-SUSTRATO (T-201): unshare Bad Flags EINVAL (sys_unshare sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) [valores: {}]", res);
        }
    }

    // 1892. [T-103] pivot_root retirada: -ENOSYS (sin espacios de nombres de montaje; antes 0 sin efecto)
    {
        let res = portix_rt::syscall::sys_pivot_root(b"/etc\0".as_ptr(), b"/tmp\0".as_ptr());
        if res == -38 {
            println!("[TEST 1892] pivot_root retirada: -ENOSYS verified (T-103)");
        } else {
            println!("[TEST 1892] pivot_root retirada: esperaba -38, dio {}", res);
        }
    }

    // 1894. [T-103] lookup_dcookie retirada: -ENOSYS (obsoleta, Linux 6.8 tambien la retiro)
    {
        let res = { let mut buf = [0u8; 32]; portix_rt::syscall::sys_lookup_dcookie(1, buf.as_mut_ptr(), 32) };
        if res == -38 {
            println!("[TEST 1894] lookup_dcookie retirada: -ENOSYS verified (T-103)");
        } else {
            println!("[TEST 1894] lookup_dcookie retirada: esperaba -38, dio {}", res);
        }
    }

    // 1895. sys_sync_file_range invalid fd returns -EBADF
    {
        let res = portix_rt::syscall::sys_sync_file_range(-1, 0, 0, 0);
        if res == -9 {
            println!("[TEST 1895] sys_sync_file_range invalid fd returns -EBADF verified");
        } else {
            println!("[TEST 1895] unexpected: {}", res);
        }
    }

    // 1896. sys_sync_file_range negative offset returns -EINVAL
    {
        let res = portix_rt::syscall::sys_sync_file_range(1, -1, 0, 0);
        if res == -22 {
            println!("[TEST 1896] sys_sync_file_range negative offset returns -EINVAL verified");
        } else {
            println!("[TEST 1896] unexpected: {}", res);
        }
    }

    // 1897. sys_sync_file_range negative nbytes returns -EINVAL
    {
        let res = portix_rt::syscall::sys_sync_file_range(1, 0, -1, 0);
        if res == -22 {
            println!("[TEST 1897] sys_sync_file_range negative nbytes returns -EINVAL verified");
        } else {
            println!("[TEST 1897] unexpected: {}", res);
        }
    }

    // 1898. sys_sync_file_range bad flags returns -EINVAL
    {
        let res = portix_rt::syscall::sys_sync_file_range(1, 0, 0, 0x10);
        if res == -22 {
            println!("[TEST 1898] sys_sync_file_range bad flags returns -EINVAL verified");
        } else {
            println!("[TEST 1898] unexpected: {}", res);
        }
    }

    // 1899. sys_sync_file_range on stdout (not a file) returns -ESPIPE
    {
        let res = portix_rt::syscall::sys_sync_file_range(1, 0, 0, 0);
        if res == -29 {
            println!("[TEST 1899] sys_sync_file_range stdout rejected with -ESPIPE verified");
        } else {
            println!("[TEST 1899] unexpected: {}", res);
        }
    }
}
