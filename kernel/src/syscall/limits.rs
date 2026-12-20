//! Límites y consumo de recursos: `getrlimit`, `setrlimit`, `prlimit64` y `getrusage`.
//!
//! Separado de `syscall/mod.rs` sin cambios en el código (T-076).

use super::*;

pub(super) fn sys_getrlimit(resource: i32, rlim_ptr: usize) -> i32 {
    if rlim_ptr == 0 || !verify_user_buffer(rlim_ptr, core::mem::size_of::<Rlimit>()) {
        return -14;
    }
    match crate::process::getrlimit(resource) {
        Ok((soft, hard)) => {
            let rlim = Rlimit { rlim_cur: soft, rlim_max: hard };
            let bytes = crate::mem::plain::as_bytes(&rlim);
            if paging::copy_to_user(rlim_ptr, bytes).is_err() {
                return -14;
            }
            0
        }
        Err(e) => e,
    }
}

pub(super) fn sys_setrlimit(resource: i32, rlim_ptr: usize) -> i32 {
    if rlim_ptr == 0 || !verify_user_buffer(rlim_ptr, core::mem::size_of::<Rlimit>()) {
        return -14;
    }
    let mut rlim = Rlimit::default();
    let rlim_bytes = crate::mem::plain::as_bytes_mut(&mut rlim);
    if paging::copy_from_user(rlim_bytes, rlim_ptr, core::mem::size_of::<Rlimit>()).is_err() {
        return -14;
    }
    match crate::process::setrlimit(resource, rlim.rlim_cur, rlim.rlim_max) {
        Ok(()) => 0,
        Err(e) => e,
    }
}

/// [2.2.0] `struct rusage` del hijo `pid` que `wait4` recoge (RUSAGE_BOTH de
/// Linux: su grupo entero más los hijos que él recogió). Se llama ANTES del
/// reap, mientras su memoria y su contabilidad siguen ahí.
pub(super) fn child_rusage(pid: u64) -> RUsage {
    let mut r = RUsage::default();
    if let Some(u) = process::group_usage(pid) {
        let rss = process::resident_pages(u.cr3).max(u.maxrss_pag).max(u.cmaxrss_pag);
        r.ru_utime = ticks_a_timeval(u.utime + u.cutime);
        r.ru_stime = ticks_a_timeval(u.stime + u.cstime);
        r.ru_maxrss = (rss * 4) as i64;
        set_events(&mut r, &u.ev.plus(&u.cev));
    }
    r
}

/// [2.2.0] Cambios de contexto y fallos de página en la `struct rusage`.
fn set_events(r: &mut RUsage, e: &process::Events) {
    r.ru_nvcsw = e.nvcsw as i64;
    r.ru_nivcsw = e.nivcsw as i64;
    r.ru_minflt = e.minflt as i64;
    r.ru_majflt = e.majflt as i64;
}

pub(super) fn sys_getrusage(who: i32, usage_ptr: usize) -> i64 {
    if who != RUSAGE_SELF && who != RUSAGE_CHILDREN && who != RUSAGE_THREAD {
        return -22; // -EINVAL
    }
    if !verify_user_buffer(usage_ptr, core::mem::size_of::<RUsage>()) {
        return -14; // -EFAULT
    }
    // [2.2.0] Contabilidad real (antes: utime = tiempo desde el arranque,
    // stime = la mitad y maxrss = 4096 fijo, igual para SELF, THREAD y
    // CHILDREN). Ticks de 10 ms del planificador; maxrss en KiB.
    let (tid_utime, tid_stime, tid_ev) = match process::current_process() {
        Some(p) => (p.utime, p.stime, p.ev),
        None => return -3,
    };
    let tg = process::tgid_actual();
    let usage_now = match process::group_usage(tg) { Some(u) => u, None => return -3 };
    let mut usage = RUsage::default();
    let (ut, st, rss) = match who {
        RUSAGE_CHILDREN => (usage_now.cutime, usage_now.cstime, usage_now.cmaxrss_pag),
        _ => {
            let peak = process::record_rss(tg, process::resident_pages(usage_now.cr3));
            if who == RUSAGE_THREAD { (tid_utime, tid_stime, peak) } else { (usage_now.utime, usage_now.stime, peak) }
        }
    };
    usage.ru_utime = ticks_a_timeval(ut);
    usage.ru_stime = ticks_a_timeval(st);
    usage.ru_maxrss = (rss * 4) as i64;
    set_events(&mut usage, match who {
        RUSAGE_CHILDREN => &usage_now.cev,
        RUSAGE_THREAD => &tid_ev,
        _ => &usage_now.ev,
    });

    let usage_bytes = crate::mem::plain::as_bytes(&usage);
    if paging::copy_to_user(usage_ptr, usage_bytes).is_err() {
        return -14;
    }
    0
}

/// [T-172] prlimit64 con la regla de Linux. Otro proceso exige la de
/// `check_prlimit_permission` (la de leer de `process_access`: el mismo
/// proceso, root, o el uid y el gid reales del llamador coinciden con el real,
/// el efectivo y el guardado del objetivo), también para solo leer; si no,
/// EPERM. El límite nuevo se aplica con `process::set_rlimit` (blando >
/// duro, EINVAL; subir el duro sin root, EPERM) y el anterior se copia
/// después. Antes: sin root, EPERM incluso para bajar el límite propio; con
/// root, 0 sin aplicar nada; y con otro pid se leían los límites propios.
pub(super) fn sys_prlimit64(pid: i32, resource: i32, new_limit_ptr: usize, old_limit_ptr: usize) -> i64 {
    if resource < 0 || resource >= process::RLIM_NLIMITS {
        return -22; // -EINVAL
    }
    if pid < 0 {
        return -3; // -ESRCH
    }
    if old_limit_ptr == 0 && new_limit_ptr == 0 {
        return -14; // -EFAULT
    }
    let mut new_value: Option<RLimit64> = None;
    if new_limit_ptr != 0 {
        if !verify_user_buffer(new_limit_ptr, core::mem::size_of::<RLimit64>()) {
            return -14; // -EFAULT
        }
        let mut b = [0u8; 16];
        if paging::copy_from_user(&mut b, new_limit_ptr, 16).is_err() {
            return -14;
        }
        let cur = u64::from_ne_bytes(b[0..8].try_into().unwrap_or_default());
        let max = u64::from_ne_bytes(b[8..16].try_into().unwrap_or_default());
        new_value = Some(RLimit64 { rlim_cur: cur, rlim_max: max });
    }
    if old_limit_ptr != 0 && !verify_user_buffer(old_limit_ptr, core::mem::size_of::<RLimit64>()) {
        return -14; // -EFAULT
    }
    let own_value = process::current_process().map(|p| p.pid).unwrap_or(0);
    let target_value = if pid == 0 || pid as u64 == own_value { 0 } else { pid as u64 };
    if target_value != 0 {
        if let Err(e) = process_access::check(target_value, process_access::Mode::Read) {
            return e;
        }
    }
    // [b191] Misma tabla que getrlimit nativo (antes el 9 se trataba como NPROC=128 y era
    // RLIMIT_AS: el JVM leía "128 bytes de espacio de direcciones" → "Too small maximum heap").
    let old = match new_value {
        Some(n) => process::set_rlimit(target_value, resource, n.rlim_cur, n.rlim_max),
        None => process::rlimit_of_pid(target_value, resource),
    };
    let (cur_val, max_val) = match old {
        Ok(v) => v,
        Err(e) => return e as i64,
    };
    if old_limit_ptr != 0 {
        let lim = RLimit64 {
            rlim_cur: cur_val,
            rlim_max: max_val,
        };
        let lim_bytes = crate::mem::plain::as_bytes(&lim);
        if paging::copy_to_user(old_limit_ptr, lim_bytes).is_err() {
            return -14;
        }
    }
    0
}
