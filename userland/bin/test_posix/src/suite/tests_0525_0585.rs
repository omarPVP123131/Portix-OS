//! TEST 525 a 585, en el orden de la suite.
//!
//! Separado de `main.rs` sin cambios en el código (T-270).

use crate::*;

pub(crate) fn run(my_pid: u64) {

    // 525. sys_sched_setaffinity applied CPU mask successfully
    {
        let mask: u64 = 1;
        let ret = portix_rt::syscall::sys_sched_setaffinity(my_pid as i64, 8, &mask);
        if ret == 0 {
            println!("[TEST 525] sys_sched_setaffinity set process CPU affinity mask successfully");
        } else {
            println!("[TEST 525] sys_sched_setaffinity failed: ret={}", ret);
        }
    }

    // 526. sys_sched_setaffinity with buffer too small rejected with -EINVAL (-22)
    {
        let mask: u64 = 1;
        let ret = portix_rt::syscall::sys_sched_setaffinity(my_pid as i64, 4, &mask);
        if ret == -22 {
            println!("[TEST 526] sys_sched_setaffinity with small buffer rejected with -EINVAL (-22)");
        } else {
            println!("[TEST 526] sys_sched_setaffinity small buffer failed: ret={}", ret);
        }
    }

    // 527. sys_sched_setaffinity with invalid buffer pointer rejected with -EFAULT (-14)
    {
        let ret = portix_rt::syscall::sys_sched_setaffinity(my_pid as i64, 8, 0x1 as *const u64);
        if ret == -14 {
            println!("[TEST 527] sys_sched_setaffinity with invalid pointer rejected with -EFAULT (-14)");
        } else {
            println!("[TEST 527] sys_sched_setaffinity invalid pointer failed: ret={}", ret);
        }
    }

    // 528. sys_clock_settime on monotonic clock rejected with -EINVAL (-22)
    {
        let ts = portix_rt::Timespec { tv_sec: 1000, tv_nsec: 0 };
        let ret = portix_rt::syscall::sys_clock_settime(1, &ts); // 1 = CLOCK_MONOTONIC
        if ret == -22 {
            println!("[TEST 528] sys_clock_settime on monotonic clock rejected with -EINVAL (-22)");
        } else {
            println!("[TEST 528] sys_clock_settime monotonic failed: ret={}", ret);
        }
    }

    // 529. sys_clock_settime with invalid nanoseconds rejected with -EINVAL (-22)
    {
        let ts = portix_rt::Timespec { tv_sec: 1000, tv_nsec: 2_000_000_000 };
        let ret = portix_rt::syscall::sys_clock_settime(0, &ts);
        if ret == -22 {
            println!("[TEST 529] sys_clock_settime with invalid tv_nsec rejected with -EINVAL (-22)");
        } else {
            println!("[TEST 529] sys_clock_settime invalid nsec failed: ret={}", ret);
        }
    }

    // 530. sys_clock_settime with null pointer rejected with -EFAULT (-14)
    {
        let ret = portix_rt::syscall::sys_clock_settime(0, core::ptr::null());
        if ret == -14 {
            println!("[TEST 530] sys_clock_settime with null pointer rejected with -EFAULT (-14)");
        } else {
            println!("[TEST 530] sys_clock_settime null failed: ret={}", ret);
        }
    }

    // 531. [T-103] sys_clock_settime mueve CLOCK_REALTIME de verdad (root):
    // 531. [T-103] sys_clock_settime sin root (esta parte de la suite corre con uid 1001):
    // -EPERM y CLOCK_REALTIME no se mueve. Antes devolvia 0 sin cambiar nada. El
    // camino de root lo comprueban la TEST 4944 y `vdso-check ajuste`.
    {
        use portix_rt::syscall as sc;
        let mut a = sc::Timespec::default();
        let mut b = sc::Timespec::default();
        let euid = portix_rt::geteuid();
        let _ = sc::sys_clock_gettime(0, &mut a);
        let res = { let ts = sc::Timespec { tv_sec: a.tv_sec + 3600, tv_nsec: 250_000_000 }; sc::sys_clock_settime(0, &ts) };
        let _ = sc::sys_clock_gettime(0, &mut b);
        if euid != 0 && res == -1 && b.tv_sec - a.tv_sec <= 2 {
            println!("[TEST 531] sys_clock_settime sin root: -EPERM y la hora no se mueve verified (T-103)");
        } else {
            println!("[TEST 531] sys_clock_settime sin root: euid={} res={} salto={} s", euid, res, b.tv_sec - a.tv_sec);
        }
    }

    // 532. sys_getdents64 on directory descriptor collected 64-bit dirents
    {
        // [CICLO 49] Prueba real de readdir(): bucle hasta 0 con un búfer
        // pequeño (obliga a varias llamadas), d_reclen coherente, sin nombres
        // repetidos, y una llamada más tras agotar devuelve 0. Con el antiguo
        // getdents64 sin cursor (siempre el listado completo) esto no termina.
        let fd = portix_rt::syscall::sys_open(b"/etc\0".as_ptr(), 0);
        let mut d_buf = [0u8; 96];
        let mut llamadas = 0usize; let mut entradas = 0usize; let mut repetido = false; let mut mal_formado = false;
        let mut vistos: [u64; 64] = [0; 64];
        let mut n;
        if fd >= 0 {
            loop {
                n = portix_rt::syscall::sys_getdents64(fd as i32, d_buf.as_mut_ptr(), d_buf.len());
                llamadas += 1;
                if n <= 0 || llamadas > 64 { break; }
                let mut off = 0usize;
                while off + 19 < n as usize {
                    let reclen = u16::from_le_bytes([d_buf[off + 16], d_buf[off + 17]]) as usize;
                    if reclen < 20 || off + reclen > n as usize { mal_formado = true; break; }
                    let ino = u64::from_le_bytes([d_buf[off], d_buf[off+1], d_buf[off+2], d_buf[off+3], d_buf[off+4], d_buf[off+5], d_buf[off+6], d_buf[off+7]]);
                    if ino == 0 { mal_formado = true; }
                    if entradas < 64 { if vistos[..entradas].contains(&ino) { repetido = true; } vistos[entradas] = ino; }
                    entradas += 1;
                    off += reclen;
                }
            }
            let otra = portix_rt::syscall::sys_getdents64(fd as i32, d_buf.as_mut_ptr(), d_buf.len());
            portix_rt::syscall::sys_close(fd as i32);
            if n == 0 && otra == 0 && llamadas >= 2 && entradas >= 3 && !repetido && !mal_formado {
                println!("[TEST 532] sys_getdents64 populated 64-bit directory entries successfully ({} entradas en {} llamadas, fin=0)", entradas, llamadas);
            } else {
                println!("[TEST 532] sys_getdents64 failed: n={} otra={} llamadas={} entradas={} repetido={} mal_formado={}", n, otra, llamadas, entradas, repetido, mal_formado);
            }
        } else {
            println!("[TEST 532] sys_getdents64 failed: fd={}", fd);
        }
    }

    // 533. sys_getdents64 with invalid fd rejected with -EBADF (-9)
    {
        let mut d_buf = [0u8; 64];
        let ret = portix_rt::syscall::sys_getdents64(999, d_buf.as_mut_ptr(), d_buf.len());
        if ret == -9 {
            println!("[TEST 533] sys_getdents64 with invalid fd rejected with -EBADF (-9)");
        } else {
            println!("[TEST 533] sys_getdents64 invalid fd failed: ret={}", ret);
        }
    }

    // 534. sys_getdents64 on non-directory fd rejected with -ENOTDIR (-20)
    {
        let fd = portix_rt::syscall::sys_open(b"/proc/version\0".as_ptr(), 0);
        let mut d_buf = [0u8; 64];
        let ret = if fd >= 0 { portix_rt::syscall::sys_getdents64(fd as i32, d_buf.as_mut_ptr(), d_buf.len()) } else { -1 };
        if fd >= 0 { portix_rt::syscall::sys_close(fd as i32); }
        if ret == -20 {
            println!("[TEST 534] sys_getdents64 on non-directory file rejected with -ENOTDIR (-20)");
        } else {
            println!("[TEST 534] sys_getdents64 non-dir failed: ret={}", ret);
        }
    }

    // 535. sys_getdents64 with null buffer pointer rejected with -EFAULT (-14)
    {
        let fd = portix_rt::syscall::sys_open(b"/proc\0".as_ptr(), 0);
        let ret = if fd >= 0 { portix_rt::syscall::sys_getdents64(fd as i32, core::ptr::null_mut(), 128) } else { -1 };
        if fd >= 0 { portix_rt::syscall::sys_close(fd as i32); }
        if ret == -14 {
            println!("[TEST 535] sys_getdents64 with null buffer rejected with -EFAULT (-14)");
        } else {
            println!("[TEST 535] sys_getdents64 null buffer failed: ret={}", ret);
        }
    }

    // 536. sys_pidfd_getfd duplicated target process file descriptor via pidfd
    {
        let pidfd = portix_rt::syscall::sys_pidfd_open(my_pid as i32, 0);
        let cloned_fd = if pidfd >= 0 {
            portix_rt::syscall::sys_pidfd_getfd(pidfd as i32, 1, 0) // clone stdout (fd 1)
        } else { -1 };
        let ok = cloned_fd >= 0 && cloned_fd != 1;
        if cloned_fd >= 0 { portix_rt::syscall::sys_close(cloned_fd); }
        if pidfd >= 0 { portix_rt::syscall::sys_close(pidfd as i32); }
        if ok {
            println!("[TEST 536] sys_pidfd_getfd duplicated target process descriptor across address space");
        } else {
            println!("[TEST 536] sys_pidfd_getfd failed: pidfd={} cloned={}", pidfd, cloned_fd);
        }
    }

    // 537. sys_pidfd_getfd with invalid pidfd rejected with -EBADF (-9)
    {
        let ret = portix_rt::syscall::sys_pidfd_getfd(999, 1, 0);
        if ret == -9 {
            println!("[TEST 537] sys_pidfd_getfd with invalid pidfd rejected with -EBADF (-9)");
        } else {
            println!("[TEST 537] sys_pidfd_getfd invalid pidfd failed: ret={}", ret);
        }
    }

    // 538. sys_pidfd_getfd with out-of-range target fd rejected with -EBADF (-9)
    {
        let pidfd = portix_rt::syscall::sys_pidfd_open(my_pid as i32, 0);
        let ret = if pidfd >= 0 {
            portix_rt::syscall::sys_pidfd_getfd(pidfd as i32, 999, 0)
        } else { -1 };
        if pidfd >= 0 { portix_rt::syscall::sys_close(pidfd as i32); }
        if ret == -9 {
            println!("[TEST 538] sys_pidfd_getfd with non-existent target fd rejected with -EBADF (-9)");
        } else {
            println!("[TEST 538] sys_pidfd_getfd bad target failed: ret={}", ret);
        }
    }

    // 539. sys_pidfd_getfd with invalid flags rejected with -EINVAL (-22)
    {
        let pidfd = portix_rt::syscall::sys_pidfd_open(my_pid as i32, 0);
        let ret = if pidfd >= 0 {
            portix_rt::syscall::sys_pidfd_getfd(pidfd as i32, 1, 0xFF)
        } else { -1 };
        if pidfd >= 0 { portix_rt::syscall::sys_close(pidfd as i32); }
        if ret == -22 {
            println!("[TEST 539] sys_pidfd_getfd with invalid flags rejected with -EINVAL (-22)");
        } else {
            println!("[TEST 539] sys_pidfd_getfd invalid flags failed: ret={}", ret);
        }
    }

    // 540. sys_openat2 opened file with valid OpenHow struct
    {
        let how = portix_rt::OpenHow {
            flags: 0, // O_RDONLY
            mode: 0,
            resolve: 0,
        };
        let fd = portix_rt::syscall::sys_openat2(-100, b"/proc/version\0".as_ptr(), &how, core::mem::size_of::<portix_rt::OpenHow>());
        if fd >= 0 {
            portix_rt::syscall::sys_close(fd as i32);
            println!("[TEST 540] sys_openat2 opened file with structured open_how specifications");
        } else {
            println!("[TEST 540] sys_openat2 failed: fd={}", fd);
        }
    }

    // 541. sys_openat2 with invalid struct size rejected with -EINVAL (-22)
    {
        let how = portix_rt::OpenHow::default();
        let ret = portix_rt::syscall::sys_openat2(-100, b"/proc/version\0".as_ptr(), &how, 4);
        if ret == -22 {
            println!("[TEST 541] sys_openat2 with invalid struct size rejected with -EINVAL (-22)");
        } else {
            println!("[TEST 541] sys_openat2 bad size failed: ret={}", ret);
        }
    }

    // 542. sys_openat2 with invalid resolve flags rejected with -EINVAL (-22)
    {
        let how = portix_rt::OpenHow {
            flags: 0,
            mode: 0,
            resolve: 0xFF00,
        };
        let ret = portix_rt::syscall::sys_openat2(-100, b"/proc/version\0".as_ptr(), &how, core::mem::size_of::<portix_rt::OpenHow>());
        if ret == -22 {
            println!("[TEST 542] sys_openat2 with unsupported resolve flags rejected with -EINVAL (-22)");
        } else {
            println!("[TEST 542] sys_openat2 bad resolve failed: ret={}", ret);
        }
    }

    // 543. sys_openat2 with null how pointer rejected with -EFAULT (-14)
    {
        let ret = portix_rt::syscall::sys_openat2(-100, b"/proc/version\0".as_ptr(), core::ptr::null(), core::mem::size_of::<portix_rt::OpenHow>());
        if ret == -14 {
            println!("[TEST 543] sys_openat2 with null how pointer rejected with -EFAULT (-14)");
        } else {
            println!("[TEST 543] sys_openat2 null how failed: ret={}", ret);
        }
    }

    // 544. sys_process_mrelease on active process rejected with -EBUSY (-16)
    {
        let pidfd = portix_rt::syscall::sys_pidfd_open(my_pid as i32, 0);
        let ret = if pidfd >= 0 {
            portix_rt::syscall::sys_process_mrelease(pidfd as i32, 0)
        } else { -1 };
        if pidfd >= 0 { portix_rt::syscall::sys_close(pidfd as i32); }
        if ret == -16 {
            println!("[TEST 544] sys_process_mrelease on active process rejected with -EBUSY (-16)");
        } else {
            println!("[TEST 544] sys_process_mrelease active failed: ret={}", ret);
        }
    }

    // 545. sys_process_mrelease with invalid pidfd rejected with -EBADF (-9)
    {
        let ret = portix_rt::syscall::sys_process_mrelease(999, 0);
        if ret == -9 {
            println!("[TEST 545] sys_process_mrelease with invalid pidfd rejected with -EBADF (-9)");
        } else {
            println!("[TEST 545] sys_process_mrelease invalid pidfd failed: ret={}", ret);
        }
    }

    // 546. sys_set_mempolicy set memory policy (MPOL_DEFAULT)
    {
        let ret = portix_rt::syscall::sys_set_mempolicy(portix_rt::MPOL_DEFAULT, core::ptr::null(), 0);
        if ret == 0 {
            println!("[TEST 546] sys_set_mempolicy configured MPOL_DEFAULT NUMA policy successfully");
        } else {
            println!("[TEST 546] sys_set_mempolicy failed: ret={}", ret);
        }
    }

    // 547. sys_set_mempolicy with invalid mode rejected with -EINVAL (-22)
    {
        let ret = portix_rt::syscall::sys_set_mempolicy(99, core::ptr::null(), 0);
        if ret == -22 {
            println!("[TEST 547] sys_set_mempolicy with out-of-range mode rejected with -EINVAL (-22)");
        } else {
            println!("[TEST 547] sys_set_mempolicy invalid mode failed: ret={}", ret);
        }
    }

    // 548. sys_get_mempolicy: la politica por defecto es MPOL_DEFAULT con la mascara vacia (Linux)
    {
        let mut mode: i32 = -1;
        let mut nmask: u64 = 0xff;
        let ret = portix_rt::syscall::sys_get_mempolicy(&mut mode, &mut nmask, 8, 0, 0);
        if ret == 0 && mode == 0 && nmask == 0 {
            println!("[TEST 548] sys_get_mempolicy queried default memory policy and node mask");
        } else {
            println!("[TEST 548] sys_get_mempolicy failed: ret={} mode={} nmask={}", ret, mode, nmask);
        }
    }

    // 549. sys_io_pgetevents with invalid event bounds rejected with -EINVAL (-22)
    {
        let ret = portix_rt::syscall::sys_io_pgetevents(0, 10, 5, 0, 0); // min_nr > nr
        if ret == -22 {
            println!("[TEST 549] SIN-SUSTRATO (T-195): io_pgetevents Inverted Bounds EINVAL (sys_io_pgetevents sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito)");
        } else {
            println!("[TEST 549] SIN-SUSTRATO (T-195): io_pgetevents Inverted Bounds EINVAL (sys_io_pgetevents sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) [valores: {}]", ret);
        }
    }

    // 550. sys_capget queried capability sets of current process
    {
        let mut hdr = portix_rt::CapUserHeader { version: portix_rt::LINUX_CAPABILITY_VERSION_3, pid: my_pid as i32 };
        let mut data = portix_rt::CapUserData::default();
        let ret = portix_rt::syscall::sys_capget(&mut hdr, &mut data);
        if ret == 0 {
            println!("[TEST 550] sys_capget queried capability sets of current process");
        } else {
            println!("[TEST 550] sys_capget failed: ret={}", ret);
        }
    }

    // 551. sys_capget with null header rejected with -EFAULT (-14)
    {
        let ret = portix_rt::syscall::sys_capget(core::ptr::null_mut(), core::ptr::null_mut());
        if ret == -14 {
            println!("[TEST 551] sys_capget with null header rejected with -EFAULT (-14)");
        } else {
            println!("[TEST 551] sys_capget null failed: ret={}", ret);
        }
    }

    // 552. sys_capget with negative pid rejected with -EINVAL (-22)
    {
        let mut hdr = portix_rt::CapUserHeader { version: portix_rt::LINUX_CAPABILITY_VERSION_3, pid: -5 };
        let ret = portix_rt::syscall::sys_capget(&mut hdr, core::ptr::null_mut());
        if ret == -22 {
            println!("[TEST 552] sys_capget with negative pid rejected with -EINVAL (-22)");
        } else {
            println!("[TEST 552] sys_capget negative pid failed: ret={}", ret);
        }
    }

    // 553. sys_capget with unsupported version returns -EINVAL (-22) and updates version
    {
        let mut hdr = portix_rt::CapUserHeader { version: 0x12345678, pid: my_pid as i32 };
        let ret = portix_rt::syscall::sys_capget(&mut hdr, core::ptr::null_mut());
        if ret == -22 && hdr.version == portix_rt::LINUX_CAPABILITY_VERSION_3 {
            println!("[TEST 553] sys_capget updated unsupported version to V3 with -EINVAL (-22)");
        } else {
            println!("[TEST 553] sys_capget unsupported version failed: ret={} v=0x{:x}", ret, hdr.version);
        }
    }

    // 554. [T-103] capset retirada: -ENOSYS (las concesiones llegan con la API propia; antes 0 sin efecto)
    {
        let res = { let hdr = portix_rt::CapUserHeader { version: portix_rt::LINUX_CAPABILITY_VERSION_3, pid: 0 }; let data = portix_rt::CapUserData { effective: 0, permitted: 0, inheritable: 0 }; portix_rt::syscall::sys_capset(&hdr, &data) };
        if res == -38 {
            println!("[TEST 554] capset retirada: -ENOSYS verified (T-103)");
        } else {
            println!("[TEST 554] capset retirada: esperaba -38, dio {}", res);
        }
    }

    // 556. sys_sched_getattr queries process scheduling attributes
    {
        let mut attr = portix_rt::SchedAttr::default();
        let ret = portix_rt::syscall::sys_sched_getattr(my_pid as i32, &mut attr, core::mem::size_of::<portix_rt::SchedAttr>() as u32, 0);
        if ret == 0 && attr.sched_policy == 0 {
            println!("[TEST 556] sys_sched_getattr queried process scheduling attributes");
        } else {
            println!("[TEST 556] sys_sched_getattr failed: ret={} policy={}", ret, attr.sched_policy);
        }
    }

    // 557. sys_sched_getattr with small buffer rejected with -EINVAL (-22)
    {
        let mut attr = portix_rt::SchedAttr::default();
        let ret = portix_rt::syscall::sys_sched_getattr(my_pid as i32, &mut attr, 4, 0);
        if ret == -22 {
            println!("[TEST 557] sys_sched_getattr with small buffer rejected with -EINVAL (-22)");
        } else {
            println!("[TEST 557] sys_sched_getattr small buffer failed: ret={}", ret);
        }
    }

    // 558. sys_sched_getattr with non-zero flags rejected with -EINVAL (-22)
    {
        let mut attr = portix_rt::SchedAttr::default();
        let ret = portix_rt::syscall::sys_sched_getattr(my_pid as i32, &mut attr, core::mem::size_of::<portix_rt::SchedAttr>() as u32, 1);
        if ret == -22 {
            println!("[TEST 558] sys_sched_getattr with non-zero flags rejected with -EINVAL (-22)");
        } else {
            println!("[TEST 558] sys_sched_getattr flags failed: ret={}", ret);
        }
    }

    // 559. sys_sched_getattr with null pointer rejected with -EINVAL (-22) como Linux
    {
        let ret = portix_rt::syscall::sys_sched_getattr(my_pid as i32, core::ptr::null_mut(), core::mem::size_of::<portix_rt::SchedAttr>() as u32, 0);
        if ret == -22 {
            println!("[TEST 559] sys_sched_getattr with null pointer rejected with -EINVAL (-22) como Linux");
        } else {
            println!("[TEST 559] sys_sched_getattr null failed: ret={}", ret);
        }
    }

    // 560. sys_sched_setattr configured scheduling attributes
    {
        // [T-103] sched_setattr aplica el nice de verdad y sin root no se puede
        // bajar (como Linux): se pide el nice actual del proceso.
        let nice_actual = portix_rt::syscall::sys_getpriority(0, 0) as i32;
        let attr = portix_rt::SchedAttr {
            size: core::mem::size_of::<portix_rt::SchedAttr>() as u32,
            sched_policy: 0,
            sched_flags: 0,
            sched_nice: nice_actual,
            sched_priority: 0,
            sched_runtime: 0,
            sched_deadline: 0,
            sched_period: 0,
        };
        let ret = portix_rt::syscall::sys_sched_setattr(my_pid as i32, &attr, 0);
        if ret == 0 {
            println!("[TEST 560] sys_sched_setattr configured scheduling attributes successfully");
        } else {
            println!("[TEST 560] sys_sched_setattr failed: ret={}", ret);
        }
    }

    // 561. sys_sched_setattr with invalid policy rejected with -EINVAL (-22)
    {
        let attr = portix_rt::SchedAttr {
            size: core::mem::size_of::<portix_rt::SchedAttr>() as u32,
            sched_policy: 99,
            sched_flags: 0,
            sched_nice: 0,
            sched_priority: 0,
            sched_runtime: 0,
            sched_deadline: 0,
            sched_period: 0,
        };
        let ret = portix_rt::syscall::sys_sched_setattr(my_pid as i32, &attr, 0);
        if ret == -22 {
            println!("[TEST 561] sys_sched_setattr with invalid policy rejected with -EINVAL (-22)");
        } else {
            println!("[TEST 561] sys_sched_setattr invalid policy failed: ret={}", ret);
        }
    }

    // 562. sys_sched_setattr with out-of-range nice value rejected with -EINVAL (-22)
    {
        let attr = portix_rt::SchedAttr {
            size: core::mem::size_of::<portix_rt::SchedAttr>() as u32,
            sched_policy: 0,
            sched_flags: 0,
            sched_nice: 50,
            sched_priority: 0,
            sched_runtime: 0,
            sched_deadline: 0,
            sched_period: 0,
        };
        let ret = portix_rt::syscall::sys_sched_setattr(my_pid as i32, &attr, 0);
        if ret == -22 {
            println!("[TEST 562] sys_sched_setattr with out-of-range nice value rejected with -EINVAL (-22)");
        } else {
            println!("[TEST 562] sys_sched_setattr nice failed: ret={}", ret);
        }
    }

    // 563. sys_sched_setattr with null pointer rejected with -EINVAL (-22) como Linux
    {
        let ret = portix_rt::syscall::sys_sched_setattr(my_pid as i32, core::ptr::null(), 0);
        if ret == -22 {
            println!("[TEST 563] sys_sched_setattr with null pointer rejected with -EINVAL (-22) como Linux");
        } else {
            println!("[TEST 563] sys_sched_setattr null failed: ret={}", ret);
        }
    }

    // 564. sys_fsopen created filesystem context descriptor
    {
        let fd = portix_rt::syscall::sys_fsopen(b"fat32\0".as_ptr(), 0);
        if fd >= 0 {
            let _ = portix_rt::syscall::sys_close(fd as i32);
            println!("[TEST 564] SIN-SUSTRATO (T-196): fsopen Context Allocation (sys_fsopen sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito)");
        } else {
            println!("[TEST 564] SIN-SUSTRATO (T-196): fsopen Context Allocation (sys_fsopen sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) [valores: {}]", fd);
        }
    }

    // 565. sys_fsopen with unsupported filesystem rejected with -ENODEV (-19)
    {
        let fd = portix_rt::syscall::sys_fsopen(b"btrfs\0".as_ptr(), 0);
        if fd == -19 {
            println!("[TEST 565] SIN-SUSTRATO (T-196): fsopen Unsupported ENODEV (sys_fsopen sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito)");
        } else {
            println!("[TEST 565] SIN-SUSTRATO (T-196): fsopen Unsupported ENODEV (sys_fsopen sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) [valores: {}]", fd);
        }
    }

    // 566. sys_fsopen with invalid flags rejected with -EINVAL (-22)
    {
        let fd = portix_rt::syscall::sys_fsopen(b"fat32\0".as_ptr(), 0xff);
        if fd == -22 {
            println!("[TEST 566] SIN-SUSTRATO (T-196): fsopen Invalid Flags EINVAL (sys_fsopen sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito)");
        } else {
            println!("[TEST 566] SIN-SUSTRATO (T-196): fsopen Invalid Flags EINVAL (sys_fsopen sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) [valores: {}]", fd);
        }
    }

    // 567. sys_fsopen with null pointer rejected with -EFAULT (-14)
    {
        let fd = portix_rt::syscall::sys_fsopen(core::ptr::null(), 0);
        if fd == -14 {
            println!("[TEST 567] SIN-SUSTRATO (T-196): fsopen Null Pointer EFAULT (sys_fsopen sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito)");
        } else {
            println!("[TEST 567] SIN-SUSTRATO (T-196): fsopen Null Pointer EFAULT (sys_fsopen sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) [valores: {}]", fd);
        }
    }

    // 568. sys_fspick picked existing directory mount context
    {
        let fd = portix_rt::syscall::sys_fspick(-100, b"/proc\0".as_ptr(), 0);
        if fd >= 0 {
            let _ = portix_rt::syscall::sys_close(fd as i32);
            println!("[TEST 568] SIN-SUSTRATO (T-196): fspick Mount Context Pick (sys_fspick sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito)");
        } else {
            println!("[TEST 568] SIN-SUSTRATO (T-196): fspick Mount Context Pick (sys_fspick sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) [valores: {}]", fd);
        }
    }

    // 569. sys_fspick with non-existent path rejected with -ENOENT (-2)
    {
        let fd = portix_rt::syscall::sys_fspick(-100, b"/nonexistent_mount\0".as_ptr(), 0);
        if fd == -2 {
            println!("[TEST 569] SIN-SUSTRATO (T-196): fspick Non-Existent ENOENT (sys_fspick sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito)");
        } else {
            println!("[TEST 569] SIN-SUSTRATO (T-196): fspick Non-Existent ENOENT (sys_fspick sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) [valores: {}]", fd);
        }
    }

    // 570. sys_fspick with invalid flags rejected with -EINVAL (-22)
    {
        let fd = portix_rt::syscall::sys_fspick(-100, b"/proc\0".as_ptr(), 0xffff);
        if fd == -22 {
            println!("[TEST 570] SIN-SUSTRATO (T-196): fspick Invalid Flags EINVAL (sys_fspick sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito)");
        } else {
            println!("[TEST 570] SIN-SUSTRATO (T-196): fspick Invalid Flags EINVAL (sys_fspick sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) [valores: {}]", fd);
        }
    }

    // 571. sys_fsconfig configured parameter on fs context
    {
        let fd = portix_rt::syscall::sys_fsopen(b"ramfs\0".as_ptr(), 0);
        let ret = if fd >= 0 {
            portix_rt::syscall::sys_fsconfig(fd as i32, portix_rt::FSCONFIG_SET_STRING, b"source\0".as_ptr(), b"none\0".as_ptr(), 0)
        } else { -1 };
        if fd >= 0 { portix_rt::syscall::sys_close(fd as i32); }
        if ret == 0 {
            println!("[TEST 571] SIN-SUSTRATO (T-196): fsconfig Context Configuration (sys_fsconfig, sys_fsopen sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito)");
        } else {
            println!("[TEST 571] SIN-SUSTRATO (T-196): fsconfig Context Configuration (sys_fsconfig, sys_fsopen sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) [valores: {}]", ret);
        }
    }

    // 572. sys_fsconfig with invalid descriptor rejected with -EBADF (-9)
    {
        let ret = portix_rt::syscall::sys_fsconfig(999, portix_rt::FSCONFIG_SET_STRING, b"source\0".as_ptr(), b"none\0".as_ptr(), 0);
        if ret == -9 {
            println!("[TEST 572] SIN-SUSTRATO (T-196): fsconfig Invalid Descriptor EBADF (sys_fsconfig sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito)");
        } else {
            println!("[TEST 572] SIN-SUSTRATO (T-196): fsconfig Invalid Descriptor EBADF (sys_fsconfig sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) [valores: {}]", ret);
        }
    }

    // 573. sys_fsconfig with invalid command rejected with -EINVAL (-22)
    {
        let fd = portix_rt::syscall::sys_fsopen(b"ramfs\0".as_ptr(), 0);
        let ret = if fd >= 0 {
            portix_rt::syscall::sys_fsconfig(fd as i32, 99, b"source\0".as_ptr(), b"none\0".as_ptr(), 0)
        } else { -1 };
        if fd >= 0 { portix_rt::syscall::sys_close(fd as i32); }
        if ret == -22 {
            println!("[TEST 573] SIN-SUSTRATO (T-196): fsconfig Invalid Command EINVAL (sys_fsconfig, sys_fsopen sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito)");
        } else {
            println!("[TEST 573] SIN-SUSTRATO (T-196): fsconfig Invalid Command EINVAL (sys_fsconfig, sys_fsopen sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) [valores: {}]", ret);
        }
    }

    // 574. sys_quotactl on root filesystem queried quota metrics
    {
        let ret = portix_rt::syscall::sys_quotactl(0, b"/\0".as_ptr(), 0, core::ptr::null_mut());
        if ret == 0 {
            println!("[TEST 574] SIN-SUSTRATO (T-198): quotactl Root Filesystem Quota (sys_quotactl sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito)");
        } else {
            println!("[TEST 574] SIN-SUSTRATO (T-198): quotactl Root Filesystem Quota (sys_quotactl sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) [valores: {}]", ret);
        }
    }

    // 575. sys_quotactl with negative id rejected with -EINVAL (-22)
    {
        let ret = portix_rt::syscall::sys_quotactl(0, b"/\0".as_ptr(), -1, core::ptr::null_mut());
        if ret == -22 {
            println!("[TEST 575] SIN-SUSTRATO (T-198): quotactl Negative ID EINVAL (sys_quotactl sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito)");
        } else {
            println!("[TEST 575] SIN-SUSTRATO (T-198): quotactl Negative ID EINVAL (sys_quotactl sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) [valores: {}]", ret);
        }
    }

    // 576. sys_quotactl with null pointer rejected with -EFAULT (-14)
    {
        let ret = portix_rt::syscall::sys_quotactl(0, core::ptr::null(), 0, core::ptr::null_mut());
        if ret == -14 {
            println!("[TEST 576] SIN-SUSTRATO (T-198): quotactl Null Pointer EFAULT (sys_quotactl sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito)");
        } else {
            println!("[TEST 576] SIN-SUSTRATO (T-198): quotactl Null Pointer EFAULT (sys_quotactl sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) [valores: {}]", ret);
        }
    }

    // 577. sys_landlock_create_ruleset allocated sandboxing ruleset descriptor
    {
        let attr = portix_rt::LandlockRulesetAttr { handled_access_fs: 0x7fff, handled_access_net: 0x3 };
        let fd = portix_rt::syscall::sys_landlock_create_ruleset(&attr, core::mem::size_of::<portix_rt::LandlockRulesetAttr>(), 0);
        if fd >= 0 {
            let _ = portix_rt::syscall::sys_close(fd as i32);
            println!("[TEST 577] SIN-SUSTRATO (T-079): landlock_create_ruleset Allocation (sys_landlock_create_ruleset sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito)");
        } else {
            println!("[TEST 577] SIN-SUSTRATO (T-079): landlock_create_ruleset Allocation (sys_landlock_create_ruleset sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) [valores: {}]", fd);
        }
    }

    // 578. sys_landlock_create_ruleset with small size rejected with -EINVAL (-22)
    {
        let attr = portix_rt::LandlockRulesetAttr { handled_access_fs: 0x7fff, handled_access_net: 0x3 };
        let fd = portix_rt::syscall::sys_landlock_create_ruleset(&attr, 4, 0);
        if fd == -22 {
            println!("[TEST 578] SIN-SUSTRATO (T-079): landlock_create_ruleset Small Size EINVAL (sys_landlock_create_ruleset sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito)");
        } else {
            println!("[TEST 578] SIN-SUSTRATO (T-079): landlock_create_ruleset Small Size EINVAL (sys_landlock_create_ruleset sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) [valores: {}]", fd);
        }
    }

    // 579. sys_landlock_create_ruleset with non-zero flags rejected with -EINVAL (-22)
    {
        let attr = portix_rt::LandlockRulesetAttr { handled_access_fs: 0x7fff, handled_access_net: 0x3 };
        let fd = portix_rt::syscall::sys_landlock_create_ruleset(&attr, core::mem::size_of::<portix_rt::LandlockRulesetAttr>(), 1);
        if fd == -22 {
            println!("[TEST 579] SIN-SUSTRATO (T-079): landlock_create_ruleset Flags EINVAL (sys_landlock_create_ruleset sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito)");
        } else {
            println!("[TEST 579] SIN-SUSTRATO (T-079): landlock_create_ruleset Flags EINVAL (sys_landlock_create_ruleset sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) [valores: {}]", fd);
        }
    }

    // 580. sys_landlock_add_rule added path beneath rule
    {
        let attr = portix_rt::LandlockRulesetAttr { handled_access_fs: 0x7fff, handled_access_net: 0x3 };
        let fd = portix_rt::syscall::sys_landlock_create_ruleset(&attr, core::mem::size_of::<portix_rt::LandlockRulesetAttr>(), 0);
        let path_beneath = [1u64, 0x1f]; // parent_fd = 1, allowed_access = 0x1f
        let ret = if fd >= 0 {
            portix_rt::syscall::sys_landlock_add_rule(fd as i32, portix_rt::LANDLOCK_RULE_PATH_BENEATH, path_beneath.as_ptr() as *const u8, 0)
        } else { -1 };
        if fd >= 0 { portix_rt::syscall::sys_close(fd as i32); }
        if ret == 0 {
            println!("[TEST 580] SIN-SUSTRATO (T-079): landlock_add_rule Path Rule Addition (sys_landlock_add_rule, sys_landlock_create_ruleset sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito)");
        } else {
            println!("[TEST 580] SIN-SUSTRATO (T-079): landlock_add_rule Path Rule Addition (sys_landlock_add_rule, sys_landlock_create_ruleset sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) [valores: {}]", ret);
        }
    }

    // 581. sys_landlock_add_rule with invalid descriptor rejected with -EBADF (-9)
    {
        let path_beneath = [1u64, 0x1f];
        let ret = portix_rt::syscall::sys_landlock_add_rule(999, portix_rt::LANDLOCK_RULE_PATH_BENEATH, path_beneath.as_ptr() as *const u8, 0);
        if ret == -9 {
            println!("[TEST 581] SIN-SUSTRATO (T-079): landlock_add_rule Invalid FD EBADF (sys_landlock_add_rule sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito)");
        } else {
            println!("[TEST 581] SIN-SUSTRATO (T-079): landlock_add_rule Invalid FD EBADF (sys_landlock_add_rule sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) [valores: {}]", ret);
        }
    }

    // 582. sys_landlock_add_rule with invalid rule type rejected with -EINVAL (-22)
    {
        let attr = portix_rt::LandlockRulesetAttr { handled_access_fs: 0x7fff, handled_access_net: 0x3 };
        let fd = portix_rt::syscall::sys_landlock_create_ruleset(&attr, core::mem::size_of::<portix_rt::LandlockRulesetAttr>(), 0);
        let path_beneath = [1u64, 0x1f];
        let ret = if fd >= 0 {
            portix_rt::syscall::sys_landlock_add_rule(fd as i32, 99, path_beneath.as_ptr() as *const u8, 0)
        } else { -1 };
        if fd >= 0 { portix_rt::syscall::sys_close(fd as i32); }
        if ret == -22 {
            println!("[TEST 582] SIN-SUSTRATO (T-079): landlock_add_rule Invalid Type EINVAL (sys_landlock_add_rule, sys_landlock_create_ruleset sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito)");
        } else {
            println!("[TEST 582] SIN-SUSTRATO (T-079): landlock_add_rule Invalid Type EINVAL (sys_landlock_add_rule, sys_landlock_create_ruleset sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) [valores: {}]", ret);
        }
    }

    // 583. sys_landlock_restrict_self enforced sandboxing ruleset
    {
        let attr = portix_rt::LandlockRulesetAttr { handled_access_fs: 0x7fff, handled_access_net: 0x3 };
        let fd = portix_rt::syscall::sys_landlock_create_ruleset(&attr, core::mem::size_of::<portix_rt::LandlockRulesetAttr>(), 0);
        let ret = if fd >= 0 {
            portix_rt::syscall::sys_landlock_restrict_self(fd as i32, 0)
        } else { -1 };
        if fd >= 0 { portix_rt::syscall::sys_close(fd as i32); }
        if ret == 0 {
            println!("[TEST 583] SIN-SUSTRATO (T-079): landlock_restrict_self Sandbox Enforcement (sys_landlock_restrict_self, sys_landlock_create_ruleset sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito)");
        } else {
            println!("[TEST 583] SIN-SUSTRATO (T-079): landlock_restrict_self Sandbox Enforcement (sys_landlock_restrict_self, sys_landlock_create_ruleset sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) [valores: {}]", ret);
        }
    }

    // 584. sys_landlock_restrict_self with invalid descriptor rejected with -EBADF (-9)
    {
        let ret = portix_rt::syscall::sys_landlock_restrict_self(999, 0);
        if ret == -9 {
            println!("[TEST 584] SIN-SUSTRATO (T-079): landlock_restrict_self Invalid FD EBADF (sys_landlock_restrict_self sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito)");
        } else {
            println!("[TEST 584] SIN-SUSTRATO (T-079): landlock_restrict_self Invalid FD EBADF (sys_landlock_restrict_self sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) [valores: {}]", ret);
        }
    }

    // 585. sys_seccomp probed SECCOMP_SET_MODE_STRICT
    {
        let ret = portix_rt::syscall::sys_seccomp(portix_rt::SECCOMP_SET_MODE_STRICT, 0, core::ptr::null());
        if ret == 0 {
            println!("[TEST 585] SIN-SUSTRATO (T-079): seccomp Strict Mode Probe (sys_seccomp sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito)");
        } else {
            println!("[TEST 585] SIN-SUSTRATO (T-079): seccomp Strict Mode Probe (sys_seccomp sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) [valores: {}]", ret);
        }
    }
}
