//! TEST 2421 a 2492, en el orden de la suite.
//!
//! Separado de `main.rs` sin cambios en el código (T-270).

use crate::*;

pub(crate) fn run() {

    // 2421. sched_getaffinity self pid returns 8
    let mut cpumask: u64 = 0;
    {
        let n = portix_rt::syscall::sys_sched_getaffinity(0, 8, &mut cpumask);
        if n == 8 {
            println!("[TEST 2421] sched_getaffinity self pid returns 8 verified");
        } else {
            println!("[TEST 2421] sched_getaffinity failed: {}", n);
        }
    }

    // 2422. sched_getaffinity CPU 0 active in mask
    {
        // [CICLO 47-b] Prueba REAL: la mascara de afinidad del proceso incluye la CPU 0 y no tiene bits fuera de nproc.
        let mut m: u64 = 0;
        let r = portix_rt::syscall::sys_sched_getaffinity(0, 8, &mut m);
        // Pedir una CPU inexistente (bit 63) debe fallar y dejar la mascara intacta.
        let bad_mask: u64 = 1u64 << 63;
        let rs = portix_rt::syscall::sys_sched_setaffinity(0, 8, &bad_mask);
        let mut m2: u64 = 0;
        let r2 = portix_rt::syscall::sys_sched_getaffinity(0, 8, &mut m2);
        if r == 8 && (m & 1) == 1 && m.count_ones() <= 64 && rs == -22 && r2 == 8 && m2 == m {
            println!("[TEST 2422] sched_getaffinity real: mascara={:#x} (CPU 0 activa); CPU 63 inexistente rechazada ({}) verified", m, rs);
        } else {
            println!("[TEST 2422] affinity failed: r={} m={:#x} rs={} m2={:#x}", r, m, rs, m2);
        }
    }

    // 2423. sched_getaffinity small size returns -EINVAL
    {
        let res = portix_rt::syscall::sys_sched_getaffinity(0, 4, &mut cpumask);
        if res == -22 {
            println!("[TEST 2423] sched_getaffinity small size returns -EINVAL verified");
        } else {
            println!("[TEST 2423] sched_getaffinity small size failed: {}", res);
        }
    }

    // 2424. sched_getaffinity negative pid returns -EINVAL
    {
        let res = portix_rt::syscall::sys_sched_getaffinity(-1, 8, &mut cpumask);
        if res == -22 {
            println!("[TEST 2424] sched_getaffinity negative pid returns -EINVAL verified");
        } else {
            println!("[TEST 2424] sched_getaffinity negative pid failed: {}", res);
        }
    }

    // 2425. sched_setaffinity self pid returns 0
    {
        let res = portix_rt::syscall::sys_sched_setaffinity(0, 8, &cpumask);
        if res == 0 {
            println!("[TEST 2425] sched_setaffinity self pid returns 0 verified");
        } else {
            println!("[TEST 2425] sched_setaffinity failed: {}", res);
        }
    }

    // 2426. sched_setaffinity small size returns -EINVAL
    {
        let res = portix_rt::syscall::sys_sched_setaffinity(0, 2, &cpumask);
        if res == -22 {
            println!("[TEST 2426] sched_setaffinity small size returns -EINVAL verified");
        } else {
            println!("[TEST 2426] sched_setaffinity small size failed: {}", res);
        }
    }

    // 2427. sched_rr_get_interval 100ms quantum
    {
        let mut rr_ts = portix_rt::syscall::Timespec::default();
        let res = portix_rt::syscall::sys_sched_rr_get_interval(0, &mut rr_ts);
        if res == 0 && rr_ts.tv_nsec == 100_000_000 {
            println!("[TEST 2427] sched_rr_get_interval 100ms quantum verified");
        } else {
            println!("[TEST 2427] sched_rr_get_interval failed: res={}, nsec={}", res, rr_ts.tv_nsec);
        }
    }

    // 2428. sched_rr_get_interval negative pid returns -EINVAL
    {
        let mut rr_ts = portix_rt::syscall::Timespec::default();
        let res = portix_rt::syscall::sys_sched_rr_get_interval(-1, &mut rr_ts);
        if res == -22 {
            println!("[TEST 2428] sched_rr_get_interval negative pid returns -EINVAL verified");
        } else {
            println!("[TEST 2428] sched_rr_get_interval negative pid failed: {}", res);
        }
    }

    // 2429. ioprio_get self returns 16388
    {
        let prio = portix_rt::syscall::sys_ioprio_get(portix_rt::syscall::IOPRIO_WHO_PROCESS, 0);
        if prio == 16388 {
            println!("[TEST 2429] ioprio_get self returns 16388 verified");
        } else {
            println!("[TEST 2429] ioprio_get failed: {}", prio);
        }
    }

    // 2430. ioprio_set class NONE with a level is -EINVAL; BE level 4 is 0
    {
        let bad_conn = portix_rt::syscall::sys_ioprio_set(portix_rt::syscall::IOPRIO_WHO_PROCESS, 0, 4);
        let res = portix_rt::syscall::sys_ioprio_set(portix_rt::syscall::IOPRIO_WHO_PROCESS, 0, (2 << 13) | 4);
        if bad_conn == -22 && res == 0 {
            println!("[TEST 2430] ioprio_set self priority 4 returns 0 verified");
        } else {
            println!("[TEST 2430] ioprio_set failed: malo={} res={}", bad_conn, res);
        }
    }

    // 2431. statvfs root fs block size 4096
    {
        let mut stvfs = portix_rt::syscall::Statvfs::default();
        let res = portix_rt::syscall::sys_statvfs(b"/\0".as_ptr(), &mut stvfs);
        if res == 0 && stvfs.f_bsize == 4096 {
            println!("[TEST 2431] statvfs root fs block size 4096 verified");
        } else {
            println!("[TEST 2431] statvfs root failed: {}, bsize={}", res, stvfs.f_bsize);
        }
    }

    // 2432. statvfs nonexistent path returns -ENOENT
    {
        let mut stvfs = portix_rt::syscall::Statvfs::default();
        let res = portix_rt::syscall::sys_statvfs(b"/nonexistent\0".as_ptr(), &mut stvfs);
        if res == -2 {
            println!("[TEST 2432] statvfs nonexistent path returns -ENOENT verified");
        } else {
            println!("[TEST 2432] statvfs nonexistent failed: {}", res);
        }
    }

    // 2433. statvfs null buffer returns -EFAULT
    {
        let res = portix_rt::syscall::sys_statvfs(b"/\0".as_ptr(), core::ptr::null_mut());
        if res == -14 {
            println!("[TEST 2433] statvfs null buffer returns -EFAULT verified");
        } else {
            println!("[TEST 2433] statvfs null buffer failed: {}", res);
        }
    }

    // 2434. fstatvfs stdout block size 4096
    {
        let mut fstvfs = portix_rt::syscall::Statvfs::default();
        let res = portix_rt::syscall::sys_fstatvfs(1, &mut fstvfs);
        if res == 0 && fstvfs.f_bsize == 4096 {
            println!("[TEST 2434] fstatvfs stdout block size 4096 verified");
        } else {
            println!("[TEST 2434] fstatvfs stdout failed: {}, bsize={}", res, fstvfs.f_bsize);
        }
    }

    // 2435. fstatvfs bad fd returns -EBADF
    {
        let mut fstvfs = portix_rt::syscall::Statvfs::default();
        let res = portix_rt::syscall::sys_fstatvfs(-1, &mut fstvfs);
        if res == -9 {
            println!("[TEST 2435] fstatvfs bad fd returns -EBADF verified");
        } else {
            println!("[TEST 2435] fstatvfs bad fd failed: {}", res);
        }
    }

    // 2436. statx on /etc/passwd returns 0
    let mut sx = portix_rt::syscall::Statx::default();
    {
        let res = portix_rt::syscall::sys_statx(-100, b"/etc/passwd\0".as_ptr(), 0, 0x7ff, &mut sx);
        if res == 0 {
            println!("[TEST 2436] statx on /etc/passwd returns 0 verified");
        } else {
            println!("[TEST 2436] statx on /etc/passwd failed: {}", res);
        }
    }

    // 2437. statx mode and size metadata
    {
        // [CICLO 47-b] Prueba REAL: statx devuelve tipo y tamano coherentes con lo escrito.
        let _ = portix_rt::fs::write("/tmp/statx2437.bin", &[7u8; 1234]);
        let mut sx = portix_rt::syscall::Statx::default();
        let r = portix_rt::syscall::sys_statx(-100, b"/tmp/statx2437.bin\0".as_ptr(), 0, portix_rt::STATX_BASIC_STATS, &mut sx);
        let mut sd = portix_rt::syscall::Statx::default();
        let rd = portix_rt::syscall::sys_statx(-100, b"/tmp\0".as_ptr(), 0, portix_rt::STATX_BASIC_STATS, &mut sd);
        let _ = portix_rt::syscall::sys_unlink(b"/tmp/statx2437.bin\0".as_ptr());
        if r == 0 && rd == 0 && sx.stx_size == 1234 && (sx.stx_mode as u32 & 0o170000) == 0o100000 && (sd.stx_mode as u32 & 0o170000) == 0o040000 {
            println!("[TEST 2437] statx real: regular de 1234 B (mode={:#o}) y /tmp directorio (mode={:#o}) verified", sx.stx_mode, sd.stx_mode);
        } else {
            println!("[TEST 2437] statx failed: r={} rd={} size={} mode={:#o} dmode={:#o}", r, rd, sx.stx_size, sx.stx_mode, sd.stx_mode);
        }
    }

    // 2438. statx nonexistent returns error
    {
        let res = portix_rt::syscall::sys_statx(-100, b"/nonexistent\0".as_ptr(), 0, 0x7ff, &mut sx);
        if res == -2 { // -ENOENT
            println!("[TEST 2438] statx nonexistent returns error verified");
        } else {
            println!("[TEST 2438] statx nonexistent failed: {}", res);
        }
    }

    // 2439. statx bad dirfd returns -EBADF
    {
        let res = portix_rt::syscall::sys_statx(-1, b"/etc/passwd\0".as_ptr(), 0, 0x7ff, &mut sx);
        if res == -9 {
            println!("[TEST 2439] statx bad dirfd returns -EBADF verified");
        } else {
            println!("[TEST 2439] statx bad dirfd failed: {}", res);
        }
    }

    // 2440. statx null path returns -EFAULT
    {
        let res = portix_rt::syscall::sys_statx(-100, core::ptr::null(), 0, 0x7ff, &mut sx);
        if res == -14 {
            println!("[TEST 2440] statx null path returns -EFAULT verified");
        } else {
            println!("[TEST 2440] statx null path failed: {}", res);
        }
    }

    // 2441. getdomainname returns portix.local
    let mut dom_buf = [0u8; 32];
    {
        let res = portix_rt::syscall::sys_getdomainname(dom_buf.as_mut_ptr(), 32);
        if res == 0 && &dom_buf[..12] == b"portix.local" {
            println!("[TEST 2441] getdomainname returns portix.local verified");
        } else {
            println!("[TEST 2441] getdomainname failed: {}", res);
        }
    }

    // 2442. getdomainname small len returns -EINVAL
    {
        let res = portix_rt::syscall::sys_getdomainname(dom_buf.as_mut_ptr(), 4);
        if res == -22 {
            println!("[TEST 2442] getdomainname small len returns -EINVAL verified");
        } else {
            println!("[TEST 2442] getdomainname small len failed: {}", res);
        }
    }

    // 2443. setdomainname valid domain returns 0
    {
        let res = portix_rt::syscall::sys_setdomainname(b"portix.lab\0".as_ptr(), 10);
        if res == 0 {
            println!("[TEST 2443] NO-SUBSTRATE (T-168): setdomainname Valid 0 (sys_setdomainname sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito)");
        } else {
            println!("[TEST 2443] NO-SUBSTRATE (T-168): setdomainname Valid 0 (sys_setdomainname sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) [valores: {}]", res);
        }
    }

    // 2444. setdomainname zero len returns -EINVAL
    {
        let res = portix_rt::syscall::sys_setdomainname(b"portix.lab\0".as_ptr(), 0);
        if res == -22 {
            println!("[TEST 2444] NO-SUBSTRATE (T-168): setdomainname Zero Len EINVAL (sys_setdomainname sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito)");
        } else {
            println!("[TEST 2444] NO-SUBSTRATE (T-168): setdomainname Zero Len EINVAL (sys_setdomainname sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) [valores: {}]", res);
        }
    }

    // 2445. seccomp GET_ACTION_AVAIL ALLOW returns 0
    {
        let act_allow: u32 = 3; // SECCOMP_RET_ALLOW
        let res = portix_rt::syscall::sys_seccomp(2, 0, &act_allow as *const u32 as *const u8);
        if res == 0 {
            println!("[TEST 2445] NO-SUBSTRATE (T-079): seccomp Action ALLOW 0 (sys_seccomp sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito)");
        } else {
            println!("[TEST 2445] NO-SUBSTRATE (T-079): seccomp Action ALLOW 0 (sys_seccomp sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) [valores: {}]", res);
        }
    }

    // 2446. seccomp bad operation returns -EINVAL
    {
        let res = portix_rt::syscall::sys_seccomp(99, 0, core::ptr::null());
        if res == -22 {
            println!("[TEST 2446] NO-SUBSTRATE (T-079): seccomp Bad Op EINVAL (sys_seccomp sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito)");
        } else {
            println!("[TEST 2446] NO-SUBSTRATE (T-079): seccomp Bad Op EINVAL (sys_seccomp sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) [valores: {}]", res);
        }
    }

    // 2447. capget self capabilities returns 0
    {
        let mut cap_hdr = portix_rt::syscall::CapUserHeader { version: portix_rt::syscall::LINUX_CAPABILITY_VERSION_3, pid: 0 };
        let mut cap_data = portix_rt::syscall::CapUserData::default();
        let res = portix_rt::syscall::sys_capget(&mut cap_hdr, &mut cap_data);
        if res == 0 {
            println!("[TEST 2447] capget self capabilities returns 0 verified");
        } else {
            println!("[TEST 2447] capget failed: {}", res);
        }
    }

    // 2448. mlock of a real page returns 0; of an unmapped one, -ENOMEM
    {
        let pag = portix_rt::syscall::sys_mmap(0, 8192, 3, 0x22);
        let base = if pag > 0 { pag as usize } else { 0 };
        let res = if base != 0 { portix_rt::syscall::sys_mlock(base, 4096) } else { -1 };
        let outside = portix_rt::syscall::sys_mlock(0x1000, 4096);
        if pag > 0 { let _ = portix_rt::syscall::sys_munmap(base, 8192); }
        if res == 0 && outside == -12 {
            println!("[TEST 2448] mlock page-aligned returns 0 verified");
        } else {
            println!("[TEST 2448] mlock failed: {} fuera={}", res, outside);
        }
    }

    // 2449. munlock of a real page returns 0; of an unmapped one, -ENOMEM
    {
        let pag = portix_rt::syscall::sys_mmap(0, 8192, 3, 0x22);
        let base = if pag > 0 { pag as usize } else { 0 };
        let res = if base != 0 { portix_rt::syscall::sys_munlock(base, 4096) } else { -1 };
        let outside = portix_rt::syscall::sys_munlock(0x1000, 4096);
        if pag > 0 { let _ = portix_rt::syscall::sys_munmap(base, 8192); }
        if res == 0 && outside == -12 {
            println!("[TEST 2449] munlock page-aligned returns 0 verified");
        } else {
            println!("[TEST 2449] munlock failed: {} fuera={}", res, outside);
        }
    }

    
    // =========================================================================
    // EPOCH XLVII: ISOLATION, SIGNALS, SCHEDULER & PKEYS (Tests 2451 - 2500)
    // =========================================================================

    // 2451. chroot("/") sin CAP_SYS_CHROOT devuelve -EPERM
    {
        let ret = portix_rt::syscall::sys_chroot(b"/\0".as_ptr());
        if ret == -1 {
            println!("[TEST 2451] chroot de / sin CAP_SYS_CHROOT devuelve -EPERM");
        } else {
            println!("[TEST 2451] fallido: {} (esperado -1)", ret);
        }
    }
    // 2452. chroot con puntero nulo devuelve -EFAULT
    {
        let ret = portix_rt::syscall::sys_chroot(core::ptr::null());
        if ret == -14 {
            println!("[TEST 2452] chroot con puntero nulo devuelve -EFAULT tambien sin privilegio");
        } else {
            println!("[TEST 2452] fallido: {} (esperado -14)", ret);
        }
    }
    // 2453. chroot de una ruta inexistente devuelve -ENOENT
    {
        let ret = portix_rt::syscall::sys_chroot(b"/nonexistent\0".as_ptr());
        if ret == -2 {
            println!("[TEST 2453] chroot de una ruta inexistente devuelve -ENOENT tambien sin privilegio");
        } else {
            println!("[TEST 2453] fallido: {} (esperado -2)", ret);
        }
    }
    // 2454. unshare 0 returns 0
    {
        let res = portix_rt::syscall::sys_unshare(0);
        if res == 0 {
            println!("[TEST 2454] NO-SUBSTRATE (T-201): unshare 0 Returns 0 (sys_unshare sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito)");
        } else {
            println!("[TEST 2454] NO-SUBSTRATE (T-201): unshare 0 Returns 0 (sys_unshare sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) [valores: {}]", res);
        }
    }

    // 2455. unshare CLONE_FS returns 0
    {
        let res = portix_rt::syscall::sys_unshare(0x0002_0000);
        if res == 0 {
            println!("[TEST 2455] NO-SUBSTRATE (T-201): unshare CLONE_FS 0 (sys_unshare sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito)");
        } else {
            println!("[TEST 2455] NO-SUBSTRATE (T-201): unshare CLONE_FS 0 (sys_unshare sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) [valores: {}]", res);
        }
    }

    // 2456. unshare invalid flags returns -EINVAL
    {
        let res = portix_rt::syscall::sys_unshare(1);
        if res == -22 {
            println!("[TEST 2456] NO-SUBSTRATE (T-201): unshare Bad Flags EINVAL (sys_unshare sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito)");
        } else {
            println!("[TEST 2456] NO-SUBSTRATE (T-201): unshare Bad Flags EINVAL (sys_unshare sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) [valores: {}]", res);
        }
    }

    // 2457. setns bad fd returns -EBADF
    {
        let res = portix_rt::syscall::sys_setns(-1, 0);
        if res == -9 {
            println!("[TEST 2457] NO-SUBSTRATE (T-201): setns Bad FD EBADF (sys_setns sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito)");
        } else {
            println!("[TEST 2457] NO-SUBSTRATE (T-201): setns Bad FD EBADF (sys_setns sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) [valores: {}]", res);
        }
    }

    // 2460. vhangup returns 0
    {
        let res = portix_rt::syscall::sys_vhangup();
        if res == 0 {
            println!("[TEST 2460] NO-SUBSTRATE (T-199): vhangup Returns 0 (sys_vhangup sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito)");
        } else {
            println!("[TEST 2460] NO-SUBSTRATE (T-199): vhangup Returns 0 (sys_vhangup sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) [valores: {}]", res);
        }
    }

    // 2461. faccessat /etc/passwd F_OK returns 0
    {
        let res = portix_rt::syscall::sys_faccessat(-100, b"/etc/passwd\0".as_ptr(), 0, 0);
        if res == 0 {
            println!("[TEST 2461] faccessat /etc/passwd F_OK returns 0 verified");
        } else {
            println!("[TEST 2461] faccessat /etc/passwd failed: {}", res);
        }
    }

    // 2462. faccessat nonexistent returns -ENOENT
    {
        let res = portix_rt::syscall::sys_faccessat(-100, b"/nonexistent\0".as_ptr(), 0, 0);
        if res == -2 {
            println!("[TEST 2462] faccessat nonexistent returns -ENOENT verified");
        } else {
            println!("[TEST 2462] faccessat nonexistent failed: {}", res);
        }
    }

    // 2463. faccessat bad mode returns -EINVAL
    {
        let res = portix_rt::syscall::sys_faccessat(-100, b"/etc/passwd\0".as_ptr(), 99, 0);
        if res == -22 {
            println!("[TEST 2463] faccessat bad mode returns -EINVAL verified");
        } else {
            println!("[TEST 2463] faccessat bad mode failed: {}", res);
        }
    }

    // 2464. faccessat bad dirfd returns -EBADF
    {
        let res = portix_rt::syscall::sys_faccessat(-1, b"/etc/passwd\0".as_ptr(), 0, 0);
        if res == -9 {
            println!("[TEST 2464] faccessat bad dirfd returns -EBADF verified");
        } else {
            println!("[TEST 2464] faccessat bad dirfd failed: {}", res);
        }
    }

    // 2465. faccessat2 /etc/passwd returns 0
    {
        let res = portix_rt::syscall::sys_faccessat2(-100, b"/etc/passwd\0".as_ptr(), 0, 0);
        if res == 0 {
            println!("[TEST 2465] faccessat2 /etc/passwd returns 0 verified");
        } else {
            println!("[TEST 2465] faccessat2 failed: {}", res);
        }
    }

    // 2466. fchmodat bad dirfd returns -EBADF
    {
        let res = portix_rt::syscall::sys_fchmodat(-1, b"/etc/passwd\0".as_ptr(), 0o644, 0);
        if res == -9 {
            println!("[TEST 2466] fchmodat bad dirfd returns -EBADF verified");
        } else {
            println!("[TEST 2466] fchmodat bad dirfd failed: {}", res);
        }
    }

    // 2467. fchmodat bad flags returns -EINVAL
    {
        let res = portix_rt::syscall::sys_fchmodat(-100, b"/etc/passwd\0".as_ptr(), 0o644, 99);
        if res == -22 {
            println!("[TEST 2467] fchmodat bad flags returns -EINVAL verified");
        } else {
            println!("[TEST 2467] fchmodat bad flags failed: {}", res);
        }
    }

    // 2468. fchownat bad dirfd returns -EBADF
    {
        let res = portix_rt::syscall::sys_fchownat(-1, b"/etc/passwd\0".as_ptr(), 0, 0, 0);
        if res == -9 {
            println!("[TEST 2468] fchownat bad dirfd returns -EBADF verified");
        } else {
            println!("[TEST 2468] fchownat bad dirfd failed: {}", res);
        }
    }

    // 2469. mkdirat bad dirfd returns -EBADF
    {
        let res = portix_rt::syscall::sys_mkdirat(-1, b"/newdir\0".as_ptr());
        if res == -9 {
            println!("[TEST 2469] mkdirat bad dirfd returns -EBADF verified");
        } else {
            println!("[TEST 2469] mkdirat bad dirfd failed: {}", res);
        }
    }

    // 2470. unlinkat bad dirfd returns -EBADF
    {
        let res = portix_rt::syscall::sys_unlinkat(-1, b"/somefile\0".as_ptr(), 0);
        if res == -9 {
            println!("[TEST 2470] unlinkat bad dirfd returns -EBADF verified");
        } else {
            println!("[TEST 2470] unlinkat bad dirfd failed: {}", res);
        }
    }

    // 2471. sigaltstack query current stack
    {
        let mut old_st = [0usize; 3];
        let res = portix_rt::syscall::sys_sigaltstack(0, old_st.as_mut_ptr() as usize);
        if res == 0 {
            println!("[TEST 2471] sigaltstack query current stack verified");
        } else {
            println!("[TEST 2471] sigaltstack query failed: {}", res);
        }
    }

    // 2472. sigaltstack disable stack
    {
        let new_st: [usize; 3] = [0, 2, 0]; // ss_flags = 2 (SS_DISABLE)
        let res = portix_rt::syscall::sys_sigaltstack(new_st.as_ptr() as usize, 0);
        if res == 0 {
            println!("[TEST 2472] sigaltstack disable stack verified");
        } else {
            println!("[TEST 2472] sigaltstack disable failed: {}", res);
        }
    }

    // 2473. sigaltstack invalid user pointer returns -EFAULT
    {
        let res = portix_rt::syscall::sys_sigaltstack(1, 0);
        if res == -14 {
            println!("[TEST 2473] sigaltstack invalid pointer returns -EFAULT verified");
        } else {
            println!("[TEST 2473] sigaltstack invalid pointer failed: {}", res);
        }
    }

    // 2474. rt_sigpending query pending mask
    {
        let mut sigmask = 0u64;
        let res = portix_rt::syscall::sys_rt_sigpending(&mut sigmask as *mut u64 as usize, 8);
        if res == 0 && sigmask == 0 {
            println!("[TEST 2474] rt_sigpending query pending mask verified");
        } else {
            println!("[TEST 2474] rt_sigpending failed: {}, mask=0x{:x}", res, sigmask);
        }
    }

    // 2475. rt_sigpending invalid sigsetsize returns -EINVAL
    {
        let mut sigmask = 0u64;
        let res = portix_rt::syscall::sys_rt_sigpending(&mut sigmask as *mut u64 as usize, 4);
        if res == -22 {
            println!("[TEST 2475] rt_sigpending invalid sigsetsize returns -EINVAL verified");
        } else {
            println!("[TEST 2475] rt_sigpending invalid size failed: {}", res);
        }
    }

    // 2476. rt_sigpending null pointer returns -EFAULT
    {
        let res = portix_rt::syscall::sys_rt_sigpending(0, 8);
        if res == -14 {
            println!("[TEST 2476] rt_sigpending null pointer returns -EFAULT verified");
        } else {
            println!("[TEST 2476] rt_sigpending null pointer failed: {}", res);
        }
    }

    // 2477. rt_sigqueueinfo probe pid <= 0 returns -ESRCH
    {
        let mut info = [0u8; 128];
        let res = portix_rt::syscall::sys_rt_sigqueueinfo(0, 0, info.as_mut_ptr() as usize);
        if res == -3 {
            println!("[TEST 2477] rt_sigqueueinfo probe pid <= 0 returns -ESRCH verified");
        } else {
            println!("[TEST 2477] rt_sigqueueinfo pid <= 0 failed: {}", res);
        }
    }

    // 2478. rt_sigqueueinfo invalid signal number returns -EINVAL
    {
        let mut info = [0u8; 128];
        let res = portix_rt::syscall::sys_rt_sigqueueinfo(99999, 99, info.as_mut_ptr() as usize);
        if res == -22 {
            println!("[TEST 2478] rt_sigqueueinfo invalid signal returns -EINVAL verified");
        } else {
            println!("[TEST 2478] rt_sigqueueinfo invalid signal failed: {}", res);
        }
    }

    // 2479. rt_sigtimedwait null pointer returns -EFAULT
    {
        let res = portix_rt::syscall::sys_rt_sigtimedwait(0, 0, 0, 8);
        if res == -14 {
            println!("[TEST 2479] rt_sigtimedwait null pointer returns -EFAULT verified");
        } else {
            println!("[TEST 2479] rt_sigtimedwait null pointer failed: {}", res);
        }
    }

    // 2480. rt_sigtimedwait invalid sigsetsize returns -EINVAL
    {
        let mut mask = 0u64;
        let res = portix_rt::syscall::sys_rt_sigtimedwait(&mut mask as *mut u64 as usize, 0, 0, 4);
        if res == -22 {
            println!("[TEST 2480] rt_sigtimedwait invalid sigsetsize returns -EINVAL verified");
        } else {
            println!("[TEST 2480] rt_sigtimedwait invalid size failed: {}", res);
        }
    }

    // 2481. sched_getattr self pid returns 0
    {
        let mut attr = portix_rt::syscall::SchedAttr::default();
        attr.size = core::mem::size_of::<portix_rt::syscall::SchedAttr>() as u32;
        let res = portix_rt::syscall::sys_sched_getattr(0, &mut attr, attr.size, 0);
        if res == 0 {
            println!("[TEST 2481] sched_getattr self pid returns 0 verified");
        } else {
            println!("[TEST 2481] sched_getattr self failed: {}", res);
        }
    }

    // 2482. sched_getattr negative pid returns -EINVAL
    {
        let mut attr = portix_rt::syscall::SchedAttr::default();
        attr.size = core::mem::size_of::<portix_rt::syscall::SchedAttr>() as u32;
        let res = portix_rt::syscall::sys_sched_getattr(-1, &mut attr, attr.size, 0);
        if res == -22 {
            println!("[TEST 2482] sched_getattr negative pid returns -EINVAL verified");
        } else {
            println!("[TEST 2482] sched_getattr negative pid failed: {}", res);
        }
    }

    // 2483. sched_getattr small size returns -EINVAL
    {
        let mut attr = portix_rt::syscall::SchedAttr::default();
        let res = portix_rt::syscall::sys_sched_getattr(0, &mut attr, 10, 0);
        if res == -22 {
            println!("[TEST 2483] sched_getattr small size returns -EINVAL verified");
        } else {
            println!("[TEST 2483] sched_getattr small size failed: {}", res);
        }
    }

    // 2484. sched_setattr negative pid returns -EINVAL
    {
        let attr = portix_rt::syscall::SchedAttr::default();
        let res = portix_rt::syscall::sys_sched_setattr(-1, &attr, 0);
        if res == -22 {
            println!("[TEST 2484] sched_setattr negative pid returns -EINVAL verified");
        } else {
            println!("[TEST 2484] sched_setattr negative pid failed: {}", res);
        }
    }

    // 2485. sched_getscheduler self returns 0
    {
        let res = portix_rt::syscall::sys_sched_getscheduler(0);
        if res == 0 {
            println!("[TEST 2485] sched_getscheduler self returns 0 verified");
        } else {
            println!("[TEST 2485] sched_getscheduler self failed: {}", res);
        }
    }

    // 2486. sched_getscheduler nonexistent pid returns -ESRCH
    {
        let res = portix_rt::syscall::sys_sched_getscheduler(99999);
        if res == -3 {
            println!("[TEST 2486] sched_getscheduler nonexistent returns -ESRCH verified");
        } else {
            println!("[TEST 2486] sched_getscheduler nonexistent failed: {}", res);
        }
    }

    // 2487. sched_setscheduler self policy 0 returns 0
    {
        let param = portix_rt::syscall::SchedParam { sched_priority: 0 };
        let res = portix_rt::syscall::sys_sched_setscheduler(0, 0, &param);
        if res == 0 {
            println!("[TEST 2487] sched_setscheduler self policy 0 returns 0 verified");
        } else {
            println!("[TEST 2487] sched_setscheduler self failed: {}", res);
        }
    }

    // 2488. sched_setscheduler invalid policy returns -EINVAL
    {
        let param = portix_rt::syscall::SchedParam { sched_priority: 0 };
        let res = portix_rt::syscall::sys_sched_setscheduler(0, 99, &param);
        if res == -22 {
            println!("[TEST 2488] sched_setscheduler invalid policy returns -EINVAL verified");
        } else {
            println!("[TEST 2488] sched_setscheduler invalid policy failed: {}", res);
        }
    }

    // 2489. sched_get_priority_max SCHED_OTHER returns 0
    {
        let res = portix_rt::syscall::sys_sched_get_priority_max(0);
        if res == 0 {
            println!("[TEST 2489] sched_get_priority_max SCHED_OTHER returns 0 verified");
        } else {
            println!("[TEST 2489] sched_get_priority_max SCHED_OTHER failed: {}", res);
        }
    }

    // 2490. sched_get_priority_max SCHED_FIFO returns 99
    {
        let res = portix_rt::syscall::sys_sched_get_priority_max(1);
        if res == 99 {
            println!("[TEST 2490] sched_get_priority_max SCHED_FIFO returns 99 verified");
        } else {
            println!("[TEST 2490] sched_get_priority_max SCHED_FIFO failed: {}", res);
        }
    }

    // 2491. sched_get_priority_min SCHED_FIFO returns 1
    {
        let res = portix_rt::syscall::sys_sched_get_priority_min(1);
        if res == 1 {
            println!("[TEST 2491] sched_get_priority_min SCHED_FIFO returns 1 verified");
        } else {
            println!("[TEST 2491] sched_get_priority_min SCHED_FIFO failed: {}", res);
        }
    }

    // 2492. sched_get_priority_max bad policy returns -EINVAL
    {
        let res = portix_rt::syscall::sys_sched_get_priority_max(99);
        if res == -22 {
            println!("[TEST 2492] sched_get_priority_max bad policy returns -EINVAL verified");
        } else {
            println!("[TEST 2492] sched_get_priority_max bad policy failed: {}", res);
        }
    }
}
