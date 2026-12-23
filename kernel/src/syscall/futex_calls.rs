//! Llamadas futex: `futex`, `futex_waitv` y la lista robusta.
//!
//! Separado de `syscall/mod.rs` sin cambios en el código (T-076).

use super::*;

/// [T-005] `futex(2)` real. Devuelve `(valor | SYSCALL_RESTART, rsp_siguiente)`.
pub(super) fn sys_futex(uaddr: usize, op: i32, val: u32, timeout_ptr: usize, uaddr2: usize, val3: u32, current_rsp: u64) -> (i64, u64) {
    if uaddr == 0 || (uaddr % 4) != 0 {
        return (-22, 0); // -EINVAL
    }
    if !verify_user_buffer(uaddr, 4) {
        return (-14, 0); // -EFAULT
    }
    let opu = op as u32;
    let cmd = opu & !(FUTEX_PRIVATE_FLAG | FUTEX_CLOCK_REALTIME);
    // SAFETY: `current_raw` solo busca, sin cerrojo, la ranura del pid de esta CPU (ver su
    // comentario); el puntero se comprueba contra null antes de usarlo.
    let cur = unsafe { process::current_raw() };
    if cur.is_null() { return (-3, 0); }
    // SAFETY: `cur` no es null (comprobado arriba) y es la ranura del proceso en curso de esta
    // CPU, que nadie más mueve ni libera mientras corre (ver `current_raw`); solo se tocan sus
    // campos.
    let (pid, cr3) = unsafe { ((*cur).pid, (*cur).cr3) };
    let now = crate::time::pit::ticks();
    // [2.2.0] Clave como Linux: física en páginas compartidas sin FUTEX_PRIVATE_FLAG.
    let private = opu & FUTEX_PRIVATE_FLAG != 0;
    let (kc, ku) = futex::key(cr3, uaddr, private);
    match cmd {
        FUTEX_WAIT | FUTEX_WAIT_BITSET => {
            let bitset = if cmd == FUTEX_WAIT_BITSET { val3 } else { !0u32 };
            if bitset == 0 { return (-22, 0); }
            // Plazo en ticks absolutos del PIT (100 Hz). FUTEX_WAIT: relativo.
            // FUTEX_WAIT_BITSET: absoluto (CLOCK_MONOTONIC = ticks; CLOCK_REALTIME = epoch).
            let mut deadline = 0u64;
            if timeout_ptr != 0 {
                if !verify_user_buffer(timeout_ptr, 16) { return (-14, 0); }
                let mut ts = [0u8; 16];
                if paging::copy_from_user(&mut ts, timeout_ptr, 16).is_err() { return (-14, 0); }
                let sec = i64::from_ne_bytes(ts[0..8].try_into().unwrap_or([0; 8]));
                let nsec = i64::from_ne_bytes(ts[8..16].try_into().unwrap_or([0; 8]));
                if nsec < 0 || nsec >= 1_000_000_000 || sec < 0 { return (-22, 0); }
                let ticks_ts = (sec as u64) * 100 + (nsec as u64 + 9_999_999) / 10_000_000;
                deadline = if cmd == FUTEX_WAIT {
                    // [2.2.0] Relativo: desde ahora, no desde el último tick.
                    crate::time::pit::target_tick((sec as u64).saturating_mul(1_000_000_000).saturating_add(nsec as u64)).max(now + 1)
                } else if opu & FUTEX_CLOCK_REALTIME != 0 {
                    let epoch_now = crate::time::rtc::now_epoch() as u64;
                    let remaining = (sec as u64).saturating_sub(epoch_now) * 100;
                    now + remaining.max(1)
                } else {
                    ticks_ts.max(1)
                };
            }
            let mut v = [0u8; 4];
            if paging::copy_from_user(&mut v, uaddr, 4).is_err() { return (-14, 0); }
            let actual = u32::from_ne_bytes(v);
            // [T-190] Las señales que de verdad interrumpen (desbloqueadas y no
            // ignoradas; SIGKILL/SIGSTOP siempre), como en `waitpid`.
            let has_signal = process::signals::signal_interrupts();
            match futex::prepare_wait(pid, cr3, uaddr, (kc, ku), val, actual, bitset, deadline, has_signal, now) {
                futex::Wait::Immediate(r) => (r, 0),
                futex::Wait::Block { deadline } => {
                    // SAFETY: `cur` no es null (comprobado arriba) y es la ranura del proceso en curso de esta
                    // CPU, que nadie más mueve ni libera mientras corre (ver `current_raw`); solo se tocan sus
                    // campos.
                    unsafe {
                        (*cur).state = process::ProcessState::Blocked;
                        // `wake_blocked` despierta por tiempo sólo con sleep_until > 0 y
                        // trata distancias > 1000 ticks como vencidas: se acota.
                        (*cur).sleep_until = if deadline != 0 { deadline.min(now + 900) } else { 0 };
                        // [T-190, RFC-0025] Una señal entregable lo despierta al
                        // momento y vacía su entrada de la tabla (antes, sin plazo,
                        // sólo el vigilante de 4 s lo sacaba).
                        (*cur).interruptible_wait = crate::process::WAIT_SIGNAL;
                    }
                    // [MILESTONE2] Ventana de despertar perdido (segunda mitad): entre
                    // inscribirse en la tabla y quedar `Blocked` cabe un
                    // `FUTEX_WAKE` de otra CPU. Ese WAKE marca la entrada
                    // `woken`, pero `set_ready` sólo cambia
                    // `Blocked -> Ready`: si el proceso todavía estaba
                    // `Running`, el aviso se quedaba dentro de la tabla y, sin
                    // plazo, no había nada que lo sacara nunca (dos hilos de
                    // CMake durmiendo para siempre, uno esperando al otro). Se
                    // consulta el aviso DESPUÉS de fijar `Blocked` y, si llegó,
                    // se consume aquí mismo.
                    if futex::was_woken(pid) {
                        futex::withdraw(pid);
                        resume_current_running();
                        return (0, 0);
                    }
                    let cs = saved_cs_from_rsp(current_rsp);
                    let owner_cr3 = paging::read_cr3();
                    // [T-287] Park con conmutacion: cuenta esperas de futex que
                    // dejan la CPU por `schedule_from_syscall`.
                    crate::syscall::futex::FUTEX_PARKS.fetch_add(1, core::sync::atomic::Ordering::Relaxed);
                    let new_rsp = process::schedule_from_syscall(current_rsp, cs);
                    if new_rsp != 0 {
                        // Sólo se rebobina si de verdad se conmuta: si se devuelve
                        // un valor directo (abajo) con RIP rebobinado, el proceso
                        // volvería a ejecutar `syscall` con RAX = ese valor (ENOSYS).
                        let restart = rewind_syscall_entry(current_rsp, owner_cr3);
                        return (if restart { SYSCALL_RESTART } else { 0 }, new_rsp);
                    }
                    // Nadie más listo: esperar en el núcleo con `hlt` expropiable
                    // hasta que un WAKE (desde otro hilo que corra por IRQ0),
                    // una señal o el plazo nos saquen.
                    // [T-287] Contador: este camino sólo se revisa en cada IRQ0 o
                    // IPI, así que un WAKE sin IPI cuesta hasta un tick completo.
                    crate::syscall::futex::KERNEL_LOOP_WAITS.fetch_add(1, core::sync::atomic::Ordering::Relaxed);
                    resume_current_running();
                    loop {
                        if futex::was_woken(pid) { futex::withdraw(pid); return (0, 0); }
                        // SAFETY: `cur` no es null (comprobado arriba) y es la ranura del proceso en curso de esta
                        // CPU, que nadie más mueve ni libera mientras corre (ver `current_raw`); solo se tocan sus
                        // campos.
                        // Otra CPU puede marcar `sig_pending` o despertarlo a la vez (por eso se relee en cada
                        // vuelta); es el mismo trato que da `set_ready`.
                        unsafe {
                            if (*cur).sig_pending & !(*cur).sig_blocked != 0 { futex::withdraw(pid); return (-4, 0); }
                        }
                        if deadline != 0 && crate::time::pit::ticks() >= deadline { futex::withdraw(pid); return (-110, 0); }
                        process::wait_hlt_preemptible();
                        crate::net::poll();
                        wake_sleepers();
                        // SAFETY: `cur` no es null (comprobado arriba) y es la ranura del proceso en curso de esta
                        // CPU, que nadie más mueve ni libera mientras corre (ver `current_raw`); solo se tocan sus
                        // campos.
                        // Otra CPU puede marcar `sig_pending` o despertarlo a la vez (por eso se relee en cada
                        // vuelta); es el mismo trato que da `set_ready`.
                        unsafe {
                            if (*cur).state != process::ProcessState::Running { (*cur).state = process::ProcessState::Running; }
                        }
                    }
                }
            }
        }
        FUTEX_WAKE | FUTEX_WAKE_BITSET => {
            let mascara = if cmd == FUTEX_WAKE_BITSET { val3 } else { !0u32 };
            if mascara == 0 { return (-22, 0); }
            (futex::wake(kc, ku, val, mascara), 0)
        }
        FUTEX_REQUEUE | FUTEX_CMP_REQUEUE => {
            if uaddr2 == 0 || (uaddr2 % 4) != 0 { return (-22, 0); }
            if !verify_user_buffer(uaddr2, 4) { return (-14, 0); }
            if cmd == FUTEX_CMP_REQUEUE {
                let mut v = [0u8; 4];
                if paging::copy_from_user(&mut v, uaddr, 4).is_err() { return (-14, 0); }
                if u32::from_ne_bytes(v) != val3 { return (-11, 0); }
            }
            // timeout_ptr se reinterpreta como `val2` (número a reencolar) en REQUEUE.
            let (kc2, ku2) = futex::key(cr3, uaddr2, private);
            (futex::reencolar(kc, ku, val, kc2, ku2, timeout_ptr as u32), 0)
        }
        FUTEX_WAKE_OP => {
            // [T-018] wake_op: *uaddr2 = op(*uaddr2, oparg) atómico; despierta `val`
            // de uaddr y, si cmp(valor_anterior, cmparg), `val2` (timeout_ptr) de uaddr2.
            // glibc lo usa en pthread_cond_broadcast (<2.25) y en barreras/semaforos.
            if uaddr2 == 0 || (uaddr2 % 4) != 0 { return (-22, 0); }
            if !paging::is_user_range_writable(uaddr2, 4) { return (-14, 0); }
            let op = (val3 >> 28) & 0xF;
            let cmp = (val3 >> 24) & 0xF;
            let mut oparg = ((val3 >> 12) & 0xFFF) as u32;
            let cmparg = (val3 & 0xFFF) as u32;
            if op & 8 != 0 { if oparg > 31 { return (-22, 0); } oparg = 1u32 << oparg; } // FUTEX_OP_OPARG_SHIFT
            // SAFETY: `uaddr2` está alineada a 4 y `is_user_range_writable` acaba de dejarla presente y
            // escribible en el CR3 cargado; nadie la desmapea mientras se tiene el cerrojo grande.
            // AtomicU32 tiene la disposición de u32 y la comparte con el programa, que la usa con
            // atómicas igual. La referencia no pasa de este brazo, que
            // no suelta el cerrojo.
            let a = unsafe { &*(uaddr2 as *const core::sync::atomic::AtomicU32) };
            use core::sync::atomic::Ordering::SeqCst;
            let previous = match op & 7 {
                0 => a.swap(oparg, SeqCst),
                1 => a.fetch_add(oparg, SeqCst),
                2 => a.fetch_or(oparg, SeqCst),
                3 => a.fetch_and(!oparg, SeqCst),
                4 => a.fetch_xor(oparg, SeqCst),
                _ => return (-38, 0), // -ENOSYS, como Linux con un op desconocido
            };
            let matches = match cmp {
                0 => previous == cmparg,
                1 => previous != cmparg,
                2 => (previous as i32) < (cmparg as i32),
                3 => (previous as i32) <= (cmparg as i32),
                4 => (previous as i32) > (cmparg as i32),
                5 => (previous as i32) >= (cmparg as i32),
                _ => return (-38, 0),
            };
            let mut n = futex::wake(kc, ku, val, !0);
            if matches {
                let (kc2, ku2) = futex::key(cr3, uaddr2, private);
                n += futex::wake(kc2, ku2, timeout_ptr as u32, !0);
            }
            { let _line = crate::drivers::serial::block(); // [2.2.0] una sola linea en la serie
                serial::write_str("[FUTEX] WAKE_OP op="); serial::write_usize((op & 7) as usize);
                serial::write_str(" cmp="); serial::write_usize(cmp as usize);
                serial::write_str(" anterior="); serial::write_usize(previous as usize);
                serial::write_str(if matches { " cumple despertados=" } else { " no cumple despertados=" });
                serial::write_usize(n as usize); serial::write_str("\n");
            }
            (n, 0)
        }
        FUTEX_LOCK_PI | FUTEX_LOCK_PI2 | FUTEX_TRYLOCK_PI => {
            // [T-018] Mutex con herencia de prioridad (PTHREAD_PRIO_INHERIT). La
            // palabra guarda el tid del dueño; FUTEX_WAITERS (bit 31) avisa de que
            // hay esperadores y el núcleo TRASPASA la propiedad al desbloquear
            // (escribe el tid del elegido). Sin herencia de prioridad efectiva (el
            // planificador no tiene prioridades que heredar): la semántica de
            // propiedad y traspaso es la de Linux, y es la que glibc necesita.
            const FUTEX_WAITERS: u32 = 0x8000_0000;
            const FUTEX_TID_MASK: u32 = 0x3FFF_FFFF;
            if !paging::is_user_range_writable(uaddr, 4) { return (-14, 0); }
            let tid = pid as u32;
            // SAFETY: `uaddr` está alineada a 4 y `is_user_range_writable` acaba de dejarla presente y
            // escribible en el CR3 cargado; nadie la desmapea mientras se tiene el cerrojo grande.
            // AtomicU32 tiene la disposición de u32 y la comparte con el programa, que la usa con
            // atómicas igual. La espera de abajo suelta el cerrojo: tras
            // ella se vuelve a validar la palabra antes de tocarla por `a`.
            let a = unsafe { &*(uaddr as *const core::sync::atomic::AtomicU32) };
            use core::sync::atomic::Ordering::SeqCst;
            // Plazo: LOCK_PI = absoluto CLOCK_REALTIME; LOCK_PI2 = absoluto CLOCK_MONOTONIC
            // salvo FUTEX_CLOCK_REALTIME. (Sólo se lee al inscribirse; en las
            // reentradas por reinicio de syscall manda el plazo de la inscripción.)
            let mut deadline = 0u64;
            if cmd != FUTEX_TRYLOCK_PI && timeout_ptr != 0 {
                if !verify_user_buffer(timeout_ptr, 16) { return (-14, 0); }
                let mut ts = [0u8; 16];
                if paging::copy_from_user(&mut ts, timeout_ptr, 16).is_err() { return (-14, 0); }
                let sec = i64::from_ne_bytes(ts[0..8].try_into().unwrap_or([0; 8]));
                let nsec = i64::from_ne_bytes(ts[8..16].try_into().unwrap_or([0; 8]));
                if nsec < 0 || nsec >= 1_000_000_000 || sec < 0 { return (-22, 0); }
                let ticks_ts = (sec as u64) * 100 + (nsec as u64 + 9_999_999) / 10_000_000;
                deadline = if cmd == FUTEX_LOCK_PI || opu & FUTEX_CLOCK_REALTIME != 0 {
                    let epoch_now = crate::time::rtc::now_epoch() as u64;
                    now + (sec as u64).saturating_sub(epoch_now) * 100
                } else { ticks_ts }.max(1);
            }
            // Reentrada tras dormir (reinicio transparente de la syscall).
            if futex::is_enrolled(pid) {
                // Había inscripción: si nos traspasaron el mutex (la palabra lleva
                // nuestro tid) hemos terminado; si no, `prepare_wait` decide
                // abajo entre plazo, señal o volver a dormir.
                if a.load(SeqCst) & FUTEX_TID_MASK == tid { futex::withdraw(pid); return (0, 0); }
            }
            let mut attempts = 0;
            loop {
                let v = a.load(SeqCst);
                if v & FUTEX_TID_MASK == 0 {
                    // [2.2.0] Conserva FUTEX_OWNER_DIED (dueño muerto con la lista
                    // robusta) para que la libc devuelva EOWNERDEAD, como Linux.
                    if a.compare_exchange(v, tid | (v & (FUTEX_WAITERS | robust_list::FUTEX_OWNER_DIED)), SeqCst, SeqCst).is_ok() {
                        futex::withdraw(pid);
                        return (0, 0);
                    }
                    attempts += 1; if attempts > 64 { return (-11, 0); }
                    continue;
                }
                if v & FUTEX_TID_MASK == tid { return (-35, 0); } // -EDEADLK
                if cmd == FUTEX_TRYLOCK_PI { return (-11, 0); }   // -EAGAIN (EBUSY para glibc)
                if v & FUTEX_WAITERS == 0 {
                    if a.compare_exchange(v, v | FUTEX_WAITERS, SeqCst, SeqCst).is_err() { continue; }
                }
                let expected = v | FUTEX_WAITERS;
                let actual = a.load(SeqCst);
                // SAFETY: `cur` no es null (comprobado arriba) y es la ranura del proceso en curso de esta
                // CPU, que nadie más mueve ni libera mientras corre (ver `current_raw`); solo se tocan sus
                // campos.
                // Otra CPU puede marcar `sig_pending` o despertarlo a la vez (por eso se relee en cada
                // vuelta); es el mismo trato que da `set_ready`.
                let sigkill = unsafe { (*cur).sig_pending & (1u64 << process::signals::SIGKILL as u64) != 0 };
                match futex::prepare_wait(pid, cr3, uaddr, (kc, ku), expected, actual, !0, deadline, sigkill, now) {
                    futex::Wait::Immediate(0) => {
                        // Despertado por UNLOCK_PI: la palabra ya lleva nuestro tid.
                        if a.load(SeqCst) & FUTEX_TID_MASK == tid { return (0, 0); }
                        continue;
                    }
                    futex::Wait::Immediate(-11) => { attempts += 1; if attempts > 64 { return (-11, 0); } continue; }
                    futex::Wait::Immediate(r) => return (r, 0),
                    futex::Wait::Block { deadline } => {
                        // SAFETY: `cur` no es null (comprobado arriba) y es la ranura del proceso en curso de esta
                        // CPU, que nadie más mueve ni libera mientras corre (ver `current_raw`); solo se tocan sus
                        // campos.
                        unsafe {
                            (*cur).state = process::ProcessState::Blocked;
                            (*cur).sleep_until = if deadline != 0 { deadline.min(now + 900) } else { 0 };
                            // [T-190] Sólo SIGKILL lo despierta: con otras señales un
                            // mutex PI no se interrumpe (vuelve a esperar), como en Linux.
                            (*cur).interruptible_wait = crate::process::WAIT_KILLABLE;
                        }
                        let cs = saved_cs_from_rsp(current_rsp);
                        let owner_cr3 = paging::read_cr3();
                        let new_rsp = process::schedule_from_syscall(current_rsp, cs);
                        if new_rsp != 0 {
                            let restart = rewind_syscall_entry(current_rsp, owner_cr3);
                            return (if restart { SYSCALL_RESTART } else { 0 }, new_rsp);
                        }
                        resume_current_running();
                        loop {
                            if futex::was_woken(pid) { futex::withdraw(pid); break; }
                            // SAFETY: `cur` no es null (comprobado arriba) y es la ranura del proceso en curso de esta
                            // CPU, que nadie más mueve ni libera mientras corre (ver `current_raw`); solo se tocan sus
                            // campos.
                            // Otra CPU puede marcar `sig_pending` o despertarlo a la vez (por eso se relee en cada
                            // vuelta); es el mismo trato que da `set_ready`.
                            if unsafe { (*cur).sig_pending & (1u64 << process::signals::SIGKILL as u64) != 0 } { futex::withdraw(pid); return (-4, 0); }
                            if deadline != 0 && crate::time::pit::ticks() >= deadline { futex::withdraw(pid); return (-110, 0); }
                            process::wait_hlt_preemptible();
                            crate::net::poll();
                            wake_sleepers();
                            // SAFETY: `cur` no es null (comprobado arriba) y es la ranura del proceso en curso de esta
                            // CPU, que nadie más mueve ni libera mientras corre (ver `current_raw`); solo se tocan sus
                            // campos.
                            // Otra CPU puede marcar `sig_pending` o despertarlo a la vez (por eso se relee en cada
                            // vuelta); es el mismo trato que da `set_ready`.
                            unsafe { if (*cur).state != process::ProcessState::Running { (*cur).state = process::ProcessState::Running; } }
                        }
                        // [T-224] La espera soltó el cerrojo grande: otro hilo pudo
                        // desmapear o proteger la palabra. Se valida otra vez antes de
                        // volver a tocarla por `a`.
                        if !paging::is_user_range_writable(uaddr, 4) { return (-14, 0); }
                        if a.load(SeqCst) & FUTEX_TID_MASK == tid { return (0, 0); }
                        continue;
                    }
                }
            }
        }
        FUTEX_UNLOCK_PI => {
            const FUTEX_WAITERS: u32 = 0x8000_0000;
            const FUTEX_TID_MASK: u32 = 0x3FFF_FFFF;
            if !paging::is_user_range_writable(uaddr, 4) { return (-14, 0); }
            let tid = pid as u32;
            // SAFETY: `uaddr` está alineada a 4 y `is_user_range_writable` acaba de dejarla presente y
            // escribible en el CR3 cargado; nadie la desmapea mientras se tiene el cerrojo grande.
            // AtomicU32 tiene la disposición de u32 y la comparte con el programa, que la usa con
            // atómicas igual. La referencia no pasa de este brazo, que
            // no suelta el cerrojo.
            let a = unsafe { &*(uaddr as *const core::sync::atomic::AtomicU32) };
            use core::sync::atomic::Ordering::SeqCst;
            let v = a.load(SeqCst);
            if v & FUTEX_TID_MASK != tid { return (-1, 0); } // -EPERM: no es el dueño
            match futex::pick_pi(kc, ku) {
                Some((w, remaining_count)) => {
                    // Traspaso: la palabra pasa a llevar el tid del elegido ANTES de
                    // que pueda correr (ver `pick_pi`).
                    let new_value = (w as u32 & FUTEX_TID_MASK) | if remaining_count { FUTEX_WAITERS } else { 0 };
                    let mut cur_v = v;
                    while let Err(obs) = a.compare_exchange(cur_v, new_value, SeqCst, SeqCst) {
                        if obs & FUTEX_TID_MASK != tid { futex::pi_ready(w); return (-1, 0); }
                        cur_v = obs;
                    }
                    futex::pi_ready(w);
                    // Traza acotada: las 8 primeras por arranque (la sonda T-018 genera
                    // ~25 000 traspasos; el total sale en `/proc/smp` como despertares).
                    static TRACED_HANDOFFS: core::sync::atomic::AtomicUsize = core::sync::atomic::AtomicUsize::new(0);
                    if TRACED_HANDOFFS.fetch_add(1, SeqCst) < 8 {
                        { let _line = crate::drivers::serial::block(); // [2.2.0] una sola linea en la serie
                            serial::write_str("[FUTEX] UNLOCK_PI traspaso tid=");
                            serial::write_usize(tid as usize);
                            serial::write_str(" -> tid=");
                            serial::write_usize(w as usize);
                            serial::write_str(if remaining_count { " (quedan esperadores)\n" } else { "\n" });
                        }
                    }
                    (0, 0)
                }
                None => {
                    let mut cur_v = v;
                    while let Err(obs) = a.compare_exchange(cur_v, 0, SeqCst, SeqCst) {
                        if obs & FUTEX_TID_MASK != tid { return (-1, 0); }
                        cur_v = obs;
                    }
                    (0, 0)
                }
            }
        }
        _ => (-22, 0), // -EINVAL
    }
}

/// [2.2.0, limpieza 2c] `futex_waitv(2)` real, con la semántica de Linux 5.16+.
/// Antes validaba los argumentos y devolvía 0 sin mirar los valores ni dormir
/// (y suponía entradas de 32 bytes: `struct futex_waitv` ocupa 24).
/// - cada entrada exige `FUTEX2_SIZE_U32`, `__reserved == 0`, `val` de 32 bits
///   y `uaddr` alineada; `flags` del llamador debe ser 0; 1..=128 entradas;
/// - plazo ABSOLUTO en `clockid` (CLOCK_REALTIME o CLOCK_MONOTONIC);
/// - si alguna palabra ya no vale `val`: -EAGAIN sin dormir; si no, duerme
///   hasta que un FUTEX_WAKE sobre cualquiera de ellas lo despierte y devuelve
///   el índice de esa entrada (-ETIMEDOUT al vencer, -EINTR con una señal).
pub(super) fn sys_futex_waitv(waiters_ptr: usize, nr_futexes: u32, flags: u32, timeout_ptr: usize,
                   clockid: i32, current_rsp: u64) -> (i64, u64) {
    const FUTEX2_SIZE_U32: u32 = 0x02;
    const FUTEX2_SIZE_MASK: u32 = 0x03;
    const FUTEX2_VALID_MASK: u32 = FUTEX2_SIZE_MASK | 0x04 | 0x80; // SIZE | NUMA | PRIVATE
    const FUTEX_WAITV_MAX: u32 = 128;
    if flags != 0 { return (-22, 0); }
    if waiters_ptr == 0 || nr_futexes == 0 || nr_futexes > FUTEX_WAITV_MAX { return (-22, 0); }
    let now = crate::time::pit::ticks();
    let mut deadline = 0u64;
    if timeout_ptr != 0 {
        if clockid != 0 && clockid != 1 { return (-22, 0); }
        if !verify_user_buffer(timeout_ptr, 16) { return (-14, 0); }
        let mut ts = [0u8; 16];
        if paging::copy_from_user(&mut ts, timeout_ptr, 16).is_err() { return (-14, 0); }
        let sec = i64::from_ne_bytes(ts[0..8].try_into().unwrap_or([0; 8]));
        let nsec = i64::from_ne_bytes(ts[8..16].try_into().unwrap_or([0; 8]));
        if sec < 0 || nsec < 0 || nsec >= 1_000_000_000 { return (-22, 0); }
        // Mismas bases que FUTEX_WAIT_BITSET: CLOCK_MONOTONIC = ticks del PIT
        // (100 Hz), CLOCK_REALTIME = segundos de la época.
        deadline = if clockid == 1 {
            ((sec as u64) * 100 + (nsec as u64 + 9_999_999) / 10_000_000).max(1)
        } else {
            let epoch_now = crate::time::rtc::now_epoch() as u64;
            if (sec as u64) <= epoch_now { 1 } else { now + (sec as u64 - epoch_now) * 100 }
        };
    }
    let n = nr_futexes as usize;
    if !verify_user_buffer(waiters_ptr, n * 24) { return (-14, 0); }
    let mut watched = [(0usize, 0u32, (0u64, 0usize)); FUTEX_WAITV_MAX as usize];
    let mut private_ones = [false; FUTEX_WAITV_MAX as usize];
    for k in 0..n {
        let mut e = [0u8; 24];
        if paging::copy_from_user(&mut e, waiters_ptr + k * 24, 24).is_err() { return (-14, 0); }
        let val = u64::from_ne_bytes(e[0..8].try_into().unwrap_or([0; 8]));
        let uaddr = u64::from_ne_bytes(e[8..16].try_into().unwrap_or([0; 8])) as usize;
        let fl = u32::from_ne_bytes(e[16..20].try_into().unwrap_or([0; 4]));
        let reserved = u32::from_ne_bytes(e[20..24].try_into().unwrap_or([0; 4]));
        if fl & !FUTEX2_VALID_MASK != 0 || reserved != 0 { return (-22, 0); }
        if fl & FUTEX2_SIZE_MASK != FUTEX2_SIZE_U32 { return (-22, 0); } // sólo 32 bits, como Linux
        if val > u32::MAX as u64 { return (-22, 0); }
        if uaddr == 0 || uaddr % 4 != 0 { return (-22, 0); }
        if !verify_user_buffer(uaddr, 4) { return (-14, 0); }
        watched[k] = (uaddr, val as u32, (0, 0));
        private_ones[k] = fl & 0x80 != 0; // FUTEX2_PRIVATE
    }
    // SAFETY: `current_raw` solo busca, sin cerrojo, la ranura del pid de esta CPU (ver su
    // comentario); el puntero se comprueba contra null antes de usarlo.
    let cur = unsafe { process::current_raw() };
    if cur.is_null() { return (-3, 0); }
    // SAFETY: `cur` no es null (comprobado arriba) y es la ranura del proceso en curso de esta
    // CPU, que nadie más mueve ni libera mientras corre (ver `current_raw`); solo se tocan sus
    // campos.
    let (pid, cr3) = unsafe { ((*cur).pid, (*cur).cr3) };
    // [2.2.0] Sin FUTEX2_PRIVATE y en memoria compartida, clave física (como Linux).
    for k in 0..n { watched[k].2 = futex::key(cr3, watched[k].0, private_ones[k]); }
    // Primera lectura fuera del cerrojo (copy_from_user puede fallar por página
    // ausente); `prepare_wait_v` vuelve a leer con la tabla bloqueada.
    for &(uaddr, val, _) in &watched[..n] {
        let mut v = [0u8; 4];
        if paging::copy_from_user(&mut v, uaddr, 4).is_err() { futex::withdraw(pid); return (-14, 0); }
        if u32::from_ne_bytes(v) != val && !futex::is_enrolled(pid) { return (-11, 0); }
    }
    let has_signal = process::signals::signal_interrupts(); // [T-190]
    match futex::prepare_wait_v(pid, cr3, &watched[..n], deadline, has_signal, now) {
        futex::Wait::Immediate(r) => (r, 0),
        futex::Wait::Block { deadline } => {
            // SAFETY: `cur` no es null (comprobado arriba) y es la ranura del proceso en curso de esta
            // CPU, que nadie más mueve ni libera mientras corre (ver `current_raw`); solo se tocan sus
            // campos.
            unsafe {
                (*cur).state = process::ProcessState::Blocked;
                (*cur).sleep_until = if deadline != 0 { deadline.min(now + 900) } else { 0 };
                (*cur).interruptible_wait = crate::process::WAIT_SIGNAL; // [T-190]
            }
            // Misma ventana de despertar perdido que en FUTEX_WAIT.
            if let Some(i) = futex::woken_v(pid) {
                futex::withdraw(pid);
                resume_current_running();
                return (i, 0);
            }
            let cs = saved_cs_from_rsp(current_rsp);
            let owner_cr3 = paging::read_cr3();
            let new_rsp = process::schedule_from_syscall(current_rsp, cs);
            if new_rsp != 0 {
                let restart = rewind_syscall_entry(current_rsp, owner_cr3);
                return (if restart { SYSCALL_RESTART } else { 0 }, new_rsp);
            }
            resume_current_running();
            loop {
                if let Some(i) = futex::woken_v(pid) { futex::withdraw(pid); return (i, 0); }
                // SAFETY: `cur` no es null (comprobado arriba) y es la ranura del proceso en curso de esta
                // CPU, que nadie más mueve ni libera mientras corre (ver `current_raw`); solo se tocan sus
                // campos.
                // Otra CPU puede marcar `sig_pending` o despertarlo a la vez (por eso se relee en cada
                // vuelta); es el mismo trato que da `set_ready`.
                unsafe {
                    if (*cur).sig_pending & !(*cur).sig_blocked != 0 { futex::withdraw(pid); return (-4, 0); }
                }
                if deadline != 0 && crate::time::pit::ticks() >= deadline { futex::withdraw(pid); return (-110, 0); }
                process::wait_hlt_preemptible();
                crate::net::poll();
                wake_sleepers();
                // SAFETY: `cur` no es null (comprobado arriba) y es la ranura del proceso en curso de esta
                // CPU, que nadie más mueve ni libera mientras corre (ver `current_raw`); solo se tocan sus
                // campos.
                // Otra CPU puede marcar `sig_pending` o despertarlo a la vez (por eso se relee en cada
                // vuelta); es el mismo trato que da `set_ready`.
                unsafe {
                    if (*cur).state != process::ProcessState::Running { (*cur).state = process::ProcessState::Running; }
                }
            }
        }
    }
}

/// [2.2.0] Como Linux: pid 0 es el propio hilo; un pid que no existe (también
/// uno negativo) es -ESRCH; otro usuario sin ser root, -EPERM (ptrace_may_access);
/// `len` es siempre sizeof(struct robust_list_head) y se escribe antes que la cabeza.
pub(super) fn sys_get_robust_list(pid: i32, head_ptr_ptr: usize, len_ptr: usize) -> i32 {
    let (uid, euid, own) = match process::current_process() {
        Some(p) => (p.uid, p.euid, p.robust_list_head),
        None => return -3,
    };
    let head = if pid == 0 {
        own
    } else {
        if pid < 0 { return -3; } // -ESRCH
        match process::process_by_pid(pid as u64) {
            Some(p) if p.state != process::ProcessState::Dead && p.state != process::ProcessState::Zombie => {
                if euid != 0 && p.uid != uid { return -1; } // -EPERM
                p.robust_list_head
            }
            _ => return -3, // -ESRCH
        }
    };
    if paging::copy_to_user(len_ptr, &robust_list::HEAD_SIZE.to_ne_bytes()).is_err() { return -14; }
    if paging::copy_to_user(head_ptr_ptr, &head.to_ne_bytes()).is_err() { return -14; }
    0
}

/// [2.2.0] Como Linux: sólo se valida `len`; la cabeza no se lee hasta que el
/// hilo muere (una que apunte a basura no hace nada).
pub(super) fn sys_set_robust_list(head_ptr: usize, len: usize) -> i32 {
    if len != robust_list::HEAD_SIZE {
        return -22; // -EINVAL
    }
    let proc = match process::current_process() {
        Some(p) => p,
        None => return -9,
    };
    proc.robust_list_head = head_ptr;
    proc.robust_list_len = len;
    0
}
