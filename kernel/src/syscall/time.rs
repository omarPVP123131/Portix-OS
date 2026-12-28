//! Tiempo: relojes, `nanosleep`, `gettimeofday`, temporizadores de intervalo, timerfd y temporizadores POSIX.
//!
//! Separado de `syscall/mod.rs` sin cambios en el código (T-076).

use super::*;

pub(super) fn sys_nanosleep(req_ptr: usize, rem_ptr: usize, current_rsp: u64) -> (i64, u64) {
    if !verify_user_buffer(req_ptr, core::mem::size_of::<Timespec>()) {
        return (-14, 0); // -EFAULT
    }
    let mut req = Timespec::default();
    let req_bytes = crate::mem::plain::as_bytes_mut(&mut req);
    if paging::copy_from_user(req_bytes, req_ptr, core::mem::size_of::<Timespec>()).is_err() {
        return (-14, 0);
    }

    if req.tv_sec < 0 || req.tv_nsec < 0 || req.tv_nsec >= 1_000_000_000 {
        return (-22, 0); // -EINVAL
    }

    // [2.2.0] Con el reloj en nanosegundos se nota el trozo de tick ya
    // transcurrido: el plazo se cuenta desde AHORA, no desde el último tick
    // (antes `nanosleep(15 ms)` podía durar 11 ms medidos con clock_gettime).
    let req_ns = (req.tv_sec as u64).saturating_mul(1_000_000_000).saturating_add(req.tv_nsec as u64);
    let total_ticks = crate::time::pit::relative_ticks(req_ns);

    if total_ticks == 0 {
        return (0, 0);
    }

    // [2.2.0] Como Linux: `rem` sólo se escribe si una señal interrumpe el
    // sueño (-EINTR); antes se ponía a cero siempre y el corte devolvía 0.
    let rem = if rem_ptr != 0 && verify_user_buffer(rem_ptr, core::mem::size_of::<Timespec>()) { rem_ptr } else { 0 };
    let end = crate::time::pit::ticks().wrapping_add(total_ticks);
    sleep::sleep_until(end, req_ptr, rem, current_rsp)
}

pub(super) fn sys_time(tloc_ptr: usize) -> i64 {
    // Tiempo de pared real (RTC CMOS + PIT), no el uptime.
    let sec = crate::time::rtc::now_epoch();
    if tloc_ptr != 0 && verify_user_buffer(tloc_ptr, core::mem::size_of::<i64>()) {
        let sec_bytes = sec.to_le_bytes();
        let _ = paging::copy_to_user(tloc_ptr, &sec_bytes);
    }
    sec
}

pub(super) fn sys_clock_gettime(clk_id: i32, tp_ptr: usize) -> i32 {
    if tp_ptr == 0 || !verify_user_buffer(tp_ptr, core::mem::size_of::<Timespec>()) {
        return -14; // -EFAULT
    }

    let ticks = crate::time::pit::ticks();
    let ts = match clk_id {
        // [2.2.0] Resolución de nanosegundos: tick del PIT + TSC dentro del
        // tick (`pit::monotonic_ns`). Antes el reloj avanzaba a saltos de 10 ms.
        CLOCK_REALTIME => {
            let (sec, nsec) = crate::time::rtc::realtime();
            Timespec { tv_sec: sec, tv_nsec: nsec }
        }
        CLOCK_MONOTONIC | CLOCK_MONOTONIC_RAW | CLOCK_BOOTTIME => {
            let ns = crate::time::pit::monotonic_ns();
            Timespec { tv_sec: (ns / 1_000_000_000) as i64, tv_nsec: (ns % 1_000_000_000) as i64 }
        }
        // Los «gruesos» de Linux: el último tick, sin interpolar (más baratos).
        CLOCK_REALTIME_COARSE => {
            Timespec { tv_sec: crate::time::rtc::now_epoch(), tv_nsec: ((ticks % 100) * 10_000_000) as i64 }
        }
        CLOCK_MONOTONIC_COARSE => {
            Timespec { tv_sec: (ticks / 100) as i64, tv_nsec: ((ticks % 100) * 10_000_000) as i64 }
        }
        CLOCK_PROCESS_CPUTIME_ID | CLOCK_THREAD_CPUTIME_ID => {
            // [2.2.0] CPU consumida de verdad (utime+stime): la del proceso
            // entero o la del hilo. Antes devolvía `ticks_used`, la rodaja del
            // planificador, que vuelve a 0 cada 100 ms: el reloj iba hacia atrás.
            let used = if clk_id == CLOCK_THREAD_CPUTIME_ID {
                process::current_process().map(|p| p.utime + p.stime).unwrap_or(0)
            } else {
                process::group_usage(process::tgid_actual()).map(|u| u.utime + u.stime).unwrap_or(0)
            };
            Timespec {
                tv_sec: (used / 100) as i64,
                tv_nsec: ((used % 100) * 10_000_000) as i64,
            }
        }
        _ => return -22, // -EINVAL
    };

    let ts_bytes = crate::mem::plain::as_bytes(&ts);
    if paging::copy_to_user(tp_ptr, ts_bytes).is_err() {
        return -14;
    }
    0
}

/// [2.2.0] Resolución de verdad de cada reloj, la misma por la ABI nativa y
/// por la de Linux (antes la nativa decía 10 ms para todos y la de Linux 1 ns
/// para cualquier id, también los que no existen). Los relojes interpolados con
/// el TSC dan 1 ns como Linux con hrtimers; los gruesos y los de CPU (que se
/// cuentan en ticks) dan 10 ms. Sin TSC calibrado, todo va a 10 ms.
fn clock_resolution_ns(clk_id: i32) -> Option<i64> {
    let interpolado = if crate::time::pit::tsc_hz_cacheado() != 0 { 1 } else { 10_000_000 };
    match clk_id {
        CLOCK_REALTIME | CLOCK_MONOTONIC | CLOCK_MONOTONIC_RAW | CLOCK_BOOTTIME => Some(interpolado),
        CLOCK_PROCESS_CPUTIME_ID | CLOCK_THREAD_CPUTIME_ID
        | CLOCK_REALTIME_COARSE | CLOCK_MONOTONIC_COARSE => Some(10_000_000),
        _ => None,
    }
}

pub(super) fn sys_clock_getres(clk_id: i32, res_ptr: usize) -> i32 {
    let Some(res_ns) = clock_resolution_ns(clk_id) else {
        return -22; // -EINVAL
    };
    if res_ptr != 0 {
        if !verify_user_buffer(res_ptr, core::mem::size_of::<Timespec>()) {
            return -14; // -EFAULT
        }
        let res = Timespec {
            tv_sec: 0,
            tv_nsec: res_ns,
        };
        let res_bytes = crate::mem::plain::as_bytes(&res);
        if paging::copy_to_user(res_ptr, res_bytes).is_err() {
            return -14;
        }
    }
    0
}

pub(super) fn sys_gettimeofday(tv_ptr: usize, tz_ptr: usize) -> i64 {
    if tv_ptr != 0 {
        if !verify_user_buffer(tv_ptr, core::mem::size_of::<TimeVal>()) {
            return -14; // -EFAULT
        }
        // [2.2.0] Microsegundos de verdad (antes, múltiplos de 10 ms).
        let (sec, nsec) = crate::time::rtc::realtime();
        let tv = TimeVal { tv_sec: sec, tv_usec: nsec / 1000 };
        let tv_bytes = crate::mem::plain::as_bytes(&tv);
        if paging::copy_to_user(tv_ptr, tv_bytes).is_err() {
            return -14;
        }
    }
    if tz_ptr != 0 {
        if !verify_user_buffer(tz_ptr, core::mem::size_of::<TimeZone>()) {
            return -14;
        }
        let tz = TimeZone { tz_minuteswest: 0, tz_dsttime: 0 };
        let tz_bytes = crate::mem::plain::as_bytes(&tz);
        if paging::copy_to_user(tz_ptr, tz_bytes).is_err() {
            return -14;
        }
    }
    0
}

/// [2.2.0] TimeVal -> ticks del PIT, redondeando hacia arriba (un valor no
/// nulo nunca se queda en 0 ticks).
fn timeval_a_ticks(t: &TimeVal) -> u64 {
    (t.tv_sec as u64).saturating_mul(100).saturating_add(((t.tv_usec as u64) + 9_999) / 10_000)
}

pub(super) fn ticks_a_timeval(t: u64) -> TimeVal {
    TimeVal { tv_sec: (t / 100) as i64, tv_usec: ((t % 100) * 10_000) as i64 }
}

/// Estado (restante, intervalo) en ticks de un temporizador de intervalo.
fn itimer_state(p: &process::Process, which: i32) -> (u64, u64) {
    match which {
        ITIMER_REAL => {
            let cur = crate::time::pit::ticks();
            // Vencido pero aún sin barrer: queda «casi nada», no 0 (0 = desarmado).
            let rest = if p.alarm_ticks == 0 { 0 } else if p.alarm_ticks > cur { p.alarm_ticks - cur } else { 1 };
            (rest, if rest > 0 { p.itimer_real_interval } else { 0 })
        }
        ITIMER_VIRTUAL => (p.itimer_virt[0], p.itimer_virt[1]),
        _ => (p.itimer_prof[0], p.itimer_prof[1]),
    }
}

pub(super) fn sys_getitimer(which: i32, curr_value_ptr: usize) -> i64 {
    if which != ITIMER_REAL && which != ITIMER_VIRTUAL && which != ITIMER_PROF {
        return -22; // -EINVAL
    }
    if !verify_user_buffer(curr_value_ptr, core::mem::size_of::<ITimerVal>()) {
        return -14; // -EFAULT
    }
    // [2.2.0] Devuelve también el intervalo y los temporizadores de CPU (antes,
    // intervalo siempre 0 y VIRTUAL/PROF leían la alarma real).
    let (rest, iv) = process::current_process().map(|p| itimer_state(p, which)).unwrap_or((0, 0));
    let mut it = ITimerVal { it_interval: ticks_a_timeval(iv), it_value: ticks_a_timeval(rest) };
    // [2.2.0] ITIMER_REAL va por el reloj de pared: lo que falta en microsegundos
    // (redondeado hacia arriba, como Linux) y nunca más de lo pedido.
    if which == ITIMER_REAL && rest > 0 {
        let expires = process::current_process().map(|p| p.alarm_ticks).unwrap_or(0);
        let us = ((crate::time::pit::ns_remaining(expires) + 999) / 1000).max(1);
        it.it_value = TimeVal { tv_sec: (us / 1_000_000) as i64, tv_usec: (us % 1_000_000) as i64 };
    }
    let it_bytes = crate::mem::plain::as_bytes(&it);
    if paging::copy_to_user(curr_value_ptr, it_bytes).is_err() {
        return -14;
    }
    0
}

pub(super) fn sys_setitimer(which: i32, new_value_ptr: usize, old_value_ptr: usize) -> i64 {
    if which != ITIMER_REAL && which != ITIMER_VIRTUAL && which != ITIMER_PROF {
        return -22; // -EINVAL
    }
    // Linux acepta `new_value` NULL como «todo a cero» (desarmar).
    let mut new_it = ITimerVal::default();
    if new_value_ptr != 0 {
        if !verify_user_buffer(new_value_ptr, core::mem::size_of::<ITimerVal>()) {
            return -14; // -EFAULT
        }
        let new_bytes = crate::mem::plain::as_bytes_mut(&mut new_it);
        if paging::copy_from_user(new_bytes, new_value_ptr, new_bytes.len()).is_err() {
            return -14;
        }
    }
    let valid = |t: &TimeVal| t.tv_sec >= 0 && t.tv_usec >= 0 && t.tv_usec < 1_000_000;
    if !valid(&new_it.it_value) || !valid(&new_it.it_interval) {
        return -22; // -EINVAL
    }
    if old_value_ptr != 0 {
        let r = sys_getitimer(which, old_value_ptr);
        if r < 0 { return r; }
    }
    // [2.2.0] Intervalo y tipo reales (antes sólo ITIMER_REAL de un disparo, y
    // VIRTUAL/PROF armaban también la alarma real).
    let v = timeval_a_ticks(&new_it.it_value);
    let iv = if v > 0 { timeval_a_ticks(&new_it.it_interval) } else { 0 };
    if let Some(p) = process::current_process() {
        match which {
            ITIMER_REAL => {
                // [2.2.0] El primer vencimiento se cuenta desde ahora (ns), no desde el último tick.
                let ns = (new_it.it_value.tv_sec as u64).saturating_mul(1_000_000_000)
                    .saturating_add((new_it.it_value.tv_usec as u64) * 1000);
                p.alarm_ticks = if v > 0 { crate::time::pit::target_tick(ns) } else { 0 };
                p.itimer_real_interval = iv;
            }
            ITIMER_VIRTUAL => p.itimer_virt = [v, iv],
            _ => p.itimer_prof = [v, iv],
        }
    }
    0
}

// ── Syscalls 150-159: Advanced POSIX & Linux Extensions ───────────────────

pub(super) fn sys_clock_nanosleep(clock_id: i32, flags: i32, req_ptr: usize, rem_ptr: usize, current_rsp: u64) -> (i64, u64) {
    if clock_id != 0 && clock_id != 1 { // 0=CLOCK_REALTIME, 1=CLOCK_MONOTONIC
        return (-22, 0); // -EINVAL
    }
    if (flags & !TFD_TIMER_ABSTIME) != 0 {
        return (-22, 0); // -EINVAL
    }
    if !verify_user_buffer(req_ptr, core::mem::size_of::<Timespec>()) {
        return (-14, 0); // -EFAULT
    }
    let mut req = Timespec::default();
    let req_bytes = crate::mem::plain::as_bytes_mut(&mut req);
    if paging::copy_from_user(req_bytes, req_ptr, core::mem::size_of::<Timespec>()).is_err() {
        return (-14, 0);
    }
    if req.tv_sec < 0 || req.tv_nsec < 0 || req.tv_nsec >= 1_000_000_000 {
        return (-22, 0); // -EINVAL
    }
    if (flags & TFD_TIMER_ABSTIME) != 0 {
        // Absolute sleep
        let cur_sec = crate::time::pit::uptime_secs() as i64;
        let cur_nsec = ((crate::time::pit::ticks() % 100) * 10_000_000) as i64;
        let delta_sec = req.tv_sec - cur_sec;
        let delta_nsec = req.tv_nsec - cur_nsec;
        if delta_sec < 0 || (delta_sec == 0 && delta_nsec <= 0) {
            return (0, 0);
        }
        let (adj_sec, adj_nsec) = if delta_nsec < 0 {
            (delta_sec - 1, delta_nsec + 1_000_000_000)
        } else {
            (delta_sec, delta_nsec)
        };
        let rel_req = Timespec { tv_sec: adj_sec, tv_nsec: adj_nsec };
        let ticks = (rel_req.tv_sec as u64 * 100) + ((rel_req.tv_nsec as u64 + 9_999_999) / 10_000_000);
        if ticks == 0 {
            return (0, 0);
        }
        // [T-005] TIMER_ABSTIME: se duerme el intervalo RELATIVO calculado
        // (antes se pasaba el puntero al absoluto y se dormía ese valor).
        // CLOCK_REALTIME absoluto: el reloj de pared difiere del uptime; se
        // convierte restando el epoch actual.
        let ticks = if clock_id == 0 {
            let epoch = crate::time::rtc::now_epoch();
            let d = req.tv_sec - epoch;
            if d < 0 { return (0, 0); }
            (d as u64 * 100).saturating_add(((req.tv_nsec as u64) + 9_999_999) / 10_000_000).max(1)
        } else { ticks };
        // Absoluto: `rem` no se usa (Linux), pero sí el -EINTR y el reinicio.
        let _ = rem_ptr;
        let end = crate::time::pit::ticks().wrapping_add(ticks);
        // [T-156] Con CLOCK_REALTIME el plazo es una hora de pared: el barrido
        // del planificador lo desplaza a cada salto de la hora.
        let wall = if clock_id == 0 { crate::time::rtc::epoch_base_ns() } else { 0 };
        sleep::sleep_until_wall(end, req_ptr, 0, current_rsp, wall)
    } else {
        sys_nanosleep(req_ptr, rem_ptr, current_rsp)
    }
}

pub(super) fn sys_timerfd_create(clockid: i32, flags: i32) -> i64 {
    if clockid != 0 && clockid != 1 { // 0=CLOCK_REALTIME, 1=CLOCK_MONOTONIC
        return -22; // -EINVAL
    }
    if (flags & !(TFD_CLOEXEC | TFD_NONBLOCK)) != 0 {
        return -22; // -EINVAL
    }
    let id = match process::timerfd_alloc(clockid, flags) {
        Some(i) => i,
        None => return -24, // -EMFILE
    };
    let proc = match process::current_process() {
        Some(p) => p,
        None => {
            process::timerfd_close(id);
            return -24;
        }
    };
    let cloexec = (flags & TFD_CLOEXEC) != 0;
    let mut entry = process::FdEntry::new(process::FdType::TimerFd(id));
    entry.flags = if cloexec { 1 } else { 0 };
    if (flags & TFD_NONBLOCK) != 0 {
        entry.flags |= 0x800;
    }
    match process::fd_alloc(proc, entry) {
        Some(fd) => fd as i64,
        None => {
            process::timerfd_close(id);
            -24 // -EMFILE
        }
    }
}

pub(super) fn sys_timerfd_settime(fd: i32, flags: i32, new_value_ptr: usize, old_value_ptr: usize) -> i64 {
    if fd < 0 || fd as usize >= process::MAX_FDS {
        return -9; // -EBADF
    }
    if (flags & !TFD_TIMER_ABSTIME) != 0 {
        return -22; // -EINVAL
    }
    if !verify_user_buffer(new_value_ptr, core::mem::size_of::<ITimerSpec>()) {
        return -14; // -EFAULT
    }
    let mut new_val = ITimerSpec::default();
    let new_bytes = crate::mem::plain::as_bytes_mut(&mut new_val);
    if paging::copy_from_user(new_bytes, new_value_ptr, core::mem::size_of::<ITimerSpec>()).is_err() {
        return -14;
    }
    if new_val.it_interval.tv_sec < 0 || new_val.it_interval.tv_nsec < 0 || new_val.it_interval.tv_nsec >= 1_000_000_000 ||
       new_val.it_value.tv_sec < 0 || new_val.it_value.tv_nsec < 0 || new_val.it_value.tv_nsec >= 1_000_000_000 {
        return -22; // -EINVAL
    }

    let proc = match process::current_process() {
        Some(p) => p,
        None => return -9,
    };
    let fde = match process::fd_get(proc, fd as usize) {
        Some(e) => e,
        None => return -9,
    };
    let timer_id = match fde.fd_type {
        process::FdType::TimerFd(id) => id,
        _ => return -22, // -EINVAL
    };

    let mut table = process::TIMERFD_TABLE.lock();
    let tf = match table.fds.get_mut(timer_id as usize) {
        Some(t) if t.in_use => t,
        _ => return -9,
    };

    let cur_ticks = crate::time::pit::ticks();

    if old_value_ptr != 0 {
        if !verify_user_buffer(old_value_ptr, core::mem::size_of::<ITimerSpec>()) {
            return -14;
        }
        let rem_ns = if tf.expire_ticks > cur_ticks { crate::time::pit::ns_remaining(tf.expire_ticks).max(1) } else { 0 };
        let old_val = ITimerSpec {
            it_interval: Timespec {
                tv_sec: (tf.interval_ticks / 100) as i64,
                tv_nsec: ((tf.interval_ticks % 100) * 10_000_000) as i64,
            },
            it_value: Timespec { // [2.2.0] en ns, nunca más de lo pedido
                tv_sec: (rem_ns / 1_000_000_000) as i64,
                tv_nsec: (rem_ns % 1_000_000_000) as i64,
            },
        };
        let old_bytes = crate::mem::plain::as_bytes(&old_val);
        if paging::copy_to_user(old_value_ptr, old_bytes).is_err() {
            return -14;
        }
    }

    let interval_ticks = (new_val.it_interval.tv_sec as u64 * 100) + ((new_val.it_interval.tv_nsec as u64 + 9_999_999) / 10_000_000);
    tf.interval_ticks = interval_ticks;

    tf.abstime_realtime = false; // [T-156] se reafina abajo según el armado
    tf.abstime_epoch = crate::time::rtc::epoch_base_ns();
    if new_val.it_value.tv_sec == 0 && new_val.it_value.tv_nsec == 0 {
        tf.expire_ticks = 0;
    } else if (flags & TFD_TIMER_ABSTIME) != 0 {
        // [T-156] Antes se guardaba `tv_sec*100` SIN restar la época: en
        // CLOCK_REALTIME el plazo quedaba a años vista. Ahora: MONOTONIC
        // absoluto en ticks; REALTIME, remaining contra la época actual
        // (misma conversión que timer_settime).
        if tf.clock_id == 0 {
            let epoch = crate::time::rtc::now_epoch().max(0) as u64;
            let s = new_val.it_value.tv_sec as u64;
            let nsec_ticks = ((new_val.it_value.tv_nsec as u64) + 9_999_999) / 10_000_000;
            // s == epoch con nsec > 0 es «más tarde en este mismo segundo»:
            // lo cubre la suma de abajo (0 s + nsec), no el atajo a ya.
            tf.expire_ticks = if s < epoch {
                cur_ticks + 1
            } else {
                // `ns_remaining` cuenta con precisión ns: el redondeo de
                // segundos de timer_settime se evita aquí sumando el nsec.
                cur_ticks + (s - epoch) * 100 + nsec_ticks
            };
            tf.abstime_realtime = true; // [T-156] sigue los saltos de la hora
        } else {
            let val_ticks = (new_val.it_value.tv_sec as u64 * 100) + ((new_val.it_value.tv_nsec as u64 + 9_999_999) / 10_000_000);
            tf.expire_ticks = val_ticks.max(cur_ticks + 1);
        }
    } else {
        // [2.2.0] Relativo: desde ahora (ns), no desde el último tick.
        tf.expire_ticks = crate::time::pit::target_tick((new_val.it_value.tv_sec as u64).saturating_mul(1_000_000_000)
            .saturating_add(new_val.it_value.tv_nsec as u64));
    }
    tf.expirations = 0;

    0
}

pub(super) fn sys_timerfd_gettime(fd: i32, curr_value_ptr: usize) -> i64 {
    if fd < 0 || fd as usize >= process::MAX_FDS {
        return -9; // -EBADF
    }
    if !verify_user_buffer(curr_value_ptr, core::mem::size_of::<ITimerSpec>()) {
        return -14; // -EFAULT
    }
    let proc = match process::current_process() {
        Some(p) => p,
        None => return -9,
    };
    let fde = match process::fd_get(proc, fd as usize) {
        Some(e) => e,
        None => return -9,
    };
    let timer_id = match fde.fd_type {
        process::FdType::TimerFd(id) => id,
        _ => return -22, // -EINVAL
    };

    let table = process::TIMERFD_TABLE.lock();
    let tf = match table.fds.get(timer_id as usize) {
        Some(t) if t.in_use => t,
        _ => return -9,
    };

    let cur_ticks = crate::time::pit::ticks();
    let rem_ns = if tf.expire_ticks > cur_ticks { crate::time::pit::ns_remaining(tf.expire_ticks).max(1) } else { 0 };

    let cur_val = ITimerSpec {
        it_interval: Timespec {
            tv_sec: (tf.interval_ticks / 100) as i64,
            tv_nsec: ((tf.interval_ticks % 100) * 10_000_000) as i64,
        },
        it_value: Timespec { // [2.2.0] en ns, nunca más de lo pedido
            tv_sec: (rem_ns / 1_000_000_000) as i64,
            tv_nsec: (rem_ns % 1_000_000_000) as i64,
        },
    };

    let cur_bytes = crate::mem::plain::as_bytes(&cur_val);
    if paging::copy_to_user(curr_value_ptr, cur_bytes).is_err() {
        return -14;
    }
    0
}

/// [T-103] Solo root cambia la hora (RFC-0004: «solo root» hasta las
/// concesiones). Comprobación cerrada: sin proceso actual, no.
fn can_set_time() -> bool {
    process::current_process().map(|p| p.euid == 0).unwrap_or(false)
}

/// [T-103] settimeofday real (nativa 189 y Linux 164). Orden de Linux: -EFAULT
/// al copiar, -EINVAL al validar, -EPERM al final. Portix no guarda zona
/// horaria en el núcleo (la hora local es cosa del userland y gettimeofday
/// siempre informa 0): una zona distinta de 0 da -EINVAL en vez de fingir.
pub(super) fn sys_settimeofday(tv_ptr: usize, tz_ptr: usize) -> i32 {
    let mut tv = [0u8; 16];
    if tv_ptr != 0 && (!verify_user_buffer(tv_ptr, 16) || paging::copy_from_user(&mut tv, tv_ptr, 16).is_err()) {
        return -14; // -EFAULT
    }
    let mut tz = [0u8; 8];
    if tz_ptr != 0 && (!verify_user_buffer(tz_ptr, 8) || paging::copy_from_user(&mut tz, tz_ptr, 8).is_err()) {
        return -14; // -EFAULT
    }
    if tv_ptr == 0 && tz_ptr == 0 {
        return 0;
    }
    let seg = i64::from_ne_bytes(tv[0..8].try_into().unwrap_or_default());
    let useg = i64::from_ne_bytes(tv[8..16].try_into().unwrap_or_default());
    if tv_ptr != 0 && (seg < 0 || !(0..1_000_000).contains(&useg)) {
        return -22; // -EINVAL
    }
    if tz_ptr != 0 && tz != [0u8; 8] {
        return -22; // -EINVAL: sin zona horaria del núcleo
    }
    if !can_set_time() {
        return -1; // -EPERM
    }
    if tv_ptr != 0 {
        if let Err(e) = crate::time::rtc::adjust(seg, useg * 1000) {
            return e;
        }
    }
    0
}

/// [T-103] clock_settime real (nativa 201 y Linux 227): solo CLOCK_REALTIME se
/// puede fijar (los demás relojes, -EINVAL como en Linux); antes devolvía 0 a
/// cualquier usuario sin cambiar nada.
pub(super) fn sys_clock_settime(clock_id: i32, tp_ptr: usize) -> i32 {
    if clock_id != 0 {
        return -22; // -EINVAL (solo CLOCK_REALTIME)
    }
    if tp_ptr == 0 || !verify_user_buffer(tp_ptr, core::mem::size_of::<Timespec>()) {
        return -14; // -EFAULT
    }
    let mut ts_bytes = [0u8; core::mem::size_of::<Timespec>()];
    let ts_len = ts_bytes.len();
    if paging::copy_from_user(&mut ts_bytes, tp_ptr, ts_len).is_err() {
        return -14;
    }
    let seg = i64::from_ne_bytes(ts_bytes[0..8].try_into().unwrap_or_default());
    let nseg = i64::from_ne_bytes(ts_bytes[8..16].try_into().unwrap_or_default());
    if seg < 0 || !(0..1_000_000_000).contains(&nseg) {
        return -22; // -EINVAL
    }
    if !can_set_time() {
        return -1; // -EPERM
    }
    match crate::time::rtc::adjust(seg, nseg) {
        Ok(()) => 0,
        Err(e) => e,
    }
}

// ── Temporizadores POSIX (syscalls 241-245) ─────────────────────────────────
// [2.2.0, limpieza 2c] Reales y por proceso: ver `process::temporizadores`.
// Antes una tabla global de 16 compartida por todos, sin disparar nunca.

/// Temporizador `id` del proceso actual, si existe y está en uso.
fn current_timer(id: i32) -> Option<&'static mut process::types::PosixTimer> {
    if id < 0 || id as usize >= process::types::MAX_TIMERS { return None; }
    // Por proceso (POSIX): todos los hilos del grupo ven los del líder.
    let p = process::process_memory()?;
    let t = &mut p.timers[id as usize];
    if t.in_use { Some(t) } else { None }
}

/// Valor actual (lo que falta y el periodo) en formato `itimerspec`.
fn itimerspec_of(t: &process::types::PosixTimer) -> ITimerSpec {
    // [2.2.0] Lo que falta, en nanosegundos y nunca más de lo pedido.
    let missing = if t.expires == 0 { 0 } else { crate::time::pit::ns_remaining(t.expires).max(1) };
    let ts = |k: u64| Timespec { tv_sec: (k / 100) as i64, tv_nsec: ((k % 100) * 10_000_000) as i64 };
    let tsn = |n: u64| Timespec { tv_sec: (n / 1_000_000_000) as i64, tv_nsec: (n % 1_000_000_000) as i64 };
    ITimerSpec { it_interval: ts(t.interval), it_value: tsn(missing) }
}

pub(super) fn sys_timer_create(clockid: i32, sevp_ptr: usize, timerid_ptr: usize) -> i32 {
    use process::timers::{SIGEV_NONE, SIGEV_SIGNAL, SIGEV_THREAD_ID};
    // CLOCK_REALTIME, CLOCK_MONOTONIC y CLOCK_BOOTTIME (aquí, igual que MONOTONIC).
    if clockid != 0 && clockid != 1 && clockid != 7 {
        return -22; // -EINVAL
    }
    if timerid_ptr == 0 || !verify_user_buffer(timerid_ptr, 4) {
        return -14; // -EFAULT
    }
    // Se guardan en el líder del grupo de hilos: son por proceso, no por hilo,
    // y la señal por defecto va al proceso (tgid).
    let p = match process::process_memory() { Some(p) => p, None => return -3 };
    let pid = p.pid;
    // struct sigevent: sigev_value (+0), sigev_signo (+8), sigev_notify (+12), _tid (+16).
    let (mut signal_number, mut notify, mut sigval, mut notify_target) = (14u8, SIGEV_SIGNAL, 0u64, pid);
    let mut value_is_id = true;
    if sevp_ptr != 0 {
        if !verify_user_buffer(sevp_ptr, 20) { return -14; }
        let mut ev = [0u8; 20];
        if paging::copy_from_user(&mut ev, sevp_ptr, 20).is_err() { return -14; }
        sigval = u64::from_ne_bytes(ev[0..8].try_into().unwrap_or([0; 8]));
        value_is_id = false;
        let signum = i32::from_ne_bytes(ev[8..12].try_into().unwrap_or([0; 4]));
        let mode = i32::from_ne_bytes(ev[12..16].try_into().unwrap_or([0; 4]));
        let tid = i32::from_ne_bytes(ev[16..20].try_into().unwrap_or([0; 4]));
        match mode {
            0 => notify = SIGEV_SIGNAL,
            1 => notify = SIGEV_NONE,
            4 => {
                notify = SIGEV_THREAD_ID;
                if tid <= 0 || process::process_by_pid(tid as u64).is_none() { return -22; }
                notify_target = tid as u64;
            }
            _ => return -22, // SIGEV_THREAD lo resuelve la libc con SIGEV_THREAD_ID
        }
        if notify != SIGEV_NONE {
            if signum <= 0 || signum > 63 { return -22; }
            signal_number = signum as u8;
        }
    }
    let idx = match p.timers.iter().position(|t| !t.in_use) {
        Some(i) => i,
        None => return -11, // -EAGAIN
    };
    p.timers[idx] = process::types::PosixTimer {
        in_use: true, pending: false, signal: signal_number, notify, clock: clockid, target: notify_target,
        value: if value_is_id { idx as u64 } else { sigval }, // sin sigevent: si_value = id
        expires: 0, interval: 0, overrun: 0, overrun_ult: 0, abstime_realtime: false, abstime_epoch: 0,
    };
    let id = idx as i32;
    if paging::copy_to_user(timerid_ptr, &id.to_ne_bytes()).is_err() {
        p.timers[idx].in_use = false;
        return -14;
    }
    0
}

pub(super) fn sys_timer_settime(timerid: i32, flags: i32, new_val_ptr: usize, old_val_ptr: usize) -> i32 {
    const TIMER_ABSTIME: i32 = 1;
    let spec_size = core::mem::size_of::<ITimerSpec>();
    if new_val_ptr == 0 || !verify_user_buffer(new_val_ptr, spec_size) {
        return -14;
    }
    let mut spec_bytes = [0u8; core::mem::size_of::<ITimerSpec>()];
    let len = spec_bytes.len();
    if paging::copy_from_user(&mut spec_bytes, new_val_ptr, len).is_err() {
        return -14;
    }
    let Some(new_value) = crate::mem::plain::read_from::<ITimerSpec>(&spec_bytes) else { return -14 };
    let t = match current_timer(timerid) { Some(t) => t, None => return -22 };
    for ts in [&new_value.it_value, &new_value.it_interval] {
        if ts.tv_sec < 0 || ts.tv_nsec < 0 || ts.tv_nsec >= 1_000_000_000 { return -22; }
    }
    if old_val_ptr != 0 {
        if !verify_user_buffer(old_val_ptr, spec_size) { return -14; }
        let old = itimerspec_of(t);
        let _ = paging::copy_to_user(old_val_ptr, crate::mem::plain::as_bytes(&old));
    }
    let now = crate::time::pit::ticks();
    t.overrun = 0;
    t.overrun_ult = 0;
    t.pending = false;
    if new_value.it_value.tv_sec == 0 && new_value.it_value.tv_nsec == 0 {
        t.expires = 0; // desarmar
        t.interval = 0;
        t.abstime_realtime = false; // [T-156]
        t.abstime_epoch = 0;
        return 0;
    }
    let pi = process::timers::a_ticks(new_value.it_interval.tv_sec, new_value.it_interval.tv_nsec);
    t.interval = if new_value.it_interval.tv_sec == 0 && new_value.it_interval.tv_nsec == 0 { 0 } else { pi.max(1) };
    t.expires = if flags & TIMER_ABSTIME != 0 {
        if t.clock == 0 {
            // CLOCK_REALTIME absoluto: segundos de la época (RTC).
            let epoch = crate::time::rtc::now_epoch().max(0) as u64;
            let s = new_value.it_value.tv_sec as u64;
            if s <= epoch { now + 1 } else { now + (s - epoch) * 100 }
        } else {
            // CLOCK_MONOTONIC/BOOTTIME absoluto: misma base que clock_gettime (ticks).
            process::timers::a_ticks(new_value.it_value.tv_sec, new_value.it_value.tv_nsec).max(now + 1)
        }
    } else {
        // [2.2.0] Relativo: desde ahora (ns), no desde el último tick.
        crate::time::pit::target_tick((new_value.it_value.tv_sec.max(0) as u64).saturating_mul(1_000_000_000)
            .saturating_add(new_value.it_value.tv_nsec.max(0) as u64)).max(now + 1)
    };
    // [T-156] El plazo absoluto en CLOCK_REALTIME sigue los saltos de la hora.
    t.abstime_realtime = flags & TIMER_ABSTIME != 0 && t.clock == 0 && t.expires > 0;
    t.abstime_epoch = crate::time::rtc::epoch_base_ns();
    0
}

pub(super) fn sys_timer_gettime(timerid: i32, curr_val_ptr: usize) -> i32 {
    let spec_size = core::mem::size_of::<ITimerSpec>();
    if curr_val_ptr == 0 || !verify_user_buffer(curr_val_ptr, spec_size) {
        return -14;
    }
    let t = match current_timer(timerid) { Some(t) => t, None => return -22 };
    let v = itimerspec_of(t);
    if paging::copy_to_user(curr_val_ptr, crate::mem::plain::as_bytes(&v)).is_err() {
        return -14;
    }
    0
}

/// Rebase (vencimientos perdidos) de la última señal entregada del temporizador.
pub(super) fn sys_timer_getoverrun(timerid: i32) -> i32 {
    match current_timer(timerid) {
        Some(t) => t.overrun_ult as i32,
        None => -22,
    }
}

pub(super) fn sys_timer_delete(timerid: i32) -> i32 {
    match current_timer(timerid) {
        Some(t) => { *t = process::types::PosixTimer::default(); 0 }
        None => -22,
    }
}
