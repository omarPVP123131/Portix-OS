//! [2.2.0, limpieza 2c] Temporizadores POSIX reales (`timer_create` y familia).
//!
//! Antes eran una maqueta: una tabla GLOBAL de 16 entradas compartida por todos
//! los procesos, `timer_settime` guardaba el valor sin armar nada (nunca llegaba
//! una señal), `timer_gettime` devolvía lo guardado en vez de lo que falta y
//! `timer_getoverrun` siempre 0.
//!
//! Ahora cada proceso tiene sus temporizadores (`Process::temporizadores`; la
//! memoria a cero = todos libres). El barrido del planificador (`vencer`, una
//! vez por tick del PIT, 100 Hz) dispara los vencidos:
//! - SIGEV_SIGNAL / SIGEV_THREAD_ID: se emite la señal con `si_code = SI_TIMER`
//!   y el `sigev_value` del temporizador. Si la señal anterior de ese mismo
//!   temporizador aún no se ha entregado, no se encola otra: se cuenta un
//!   rebase (overrun), como Linux.
//! - SIGEV_NONE: no hay señal; `timer_gettime` refleja el estado.
//! - Con intervalo, se rearma al siguiente múltiplo futuro y los periodos
//!   perdidos también cuentan como rebase.
//! Al entregarse la señal (`on_consume`), el rebase acumulado pasa a ser el que
//! devuelve `timer_getoverrun`. `fork` no hereda temporizadores y `execve` los
//! borra (POSIX).

// Sin deuda de `// SAFETY:` (RFC-0024, regla 7; T-214): clippy vigila que siga así.
#![deny(clippy::undocumented_unsafe_blocks)]
use super::types::{Process, ProcessState, SigSource, PosixTimer, SIG_RT_QUEUE_MAX};

pub const SIGEV_SIGNAL: u8 = 0;
pub const SIGEV_NONE: u8 = 1;
pub const SIGEV_THREAD_ID: u8 = 4;
/// `si_code` de una señal emitida por un temporizador POSIX.
pub const SI_TIMER: i32 = -2;
/// Ticks del PIT por segundo.
pub const HZ: u64 = 100;
/// Entregas que un barrido puede dejar para la segunda pasada (otro destino).
pub const MAX_DELIVERIES: usize = 16;

/// Convierte segundos + nanosegundos a ticks, redondeando hacia arriba.
pub fn a_ticks(sec: i64, nsec: i64) -> u64 {
    (sec.max(0) as u64) * HZ + ((nsec.max(0) as u64) + (1_000_000_000 / HZ) - 1) / (1_000_000_000 / HZ)
}

/// Vacía todos los temporizadores (fork, execve, salida).
pub fn clear_all(p: &mut Process) {
    p.timers = [PosixTimer::default(); super::types::MAX_TIMERS];
}

/// Barrido de un proceso: dispara sus temporizadores vencidos. Las señales
/// dirigidas a él mismo se aplican aquí; las de otro destino (SIGEV_THREAD_ID
/// a otro hilo) se dejan en `fuera` para la segunda pasada del planificador.
///
/// # Safety
/// Se llama con la tabla de procesos bloqueada y `p` válido.
pub unsafe fn expire(p: *mut Process, now: u64, outside: &mut [(u64, u8, SigSource); MAX_DELIVERIES], n_outside: &mut usize) {
    let pid = (*p).pid;
    for idx in 0..super::types::MAX_TIMERS {
        let t = &mut (*p).timers[idx];
        if !t.in_use || t.expires == 0 || (now.wrapping_sub(t.expires) as i64) < 0 {
            continue;
        }
        let mut missed: u64 = 0;
        if t.interval > 0 {
            missed = (now - t.expires) / t.interval;
            t.expires += (missed + 1) * t.interval;
        } else {
            t.expires = 0;
        }
        if t.notify == SIGEV_NONE {
            continue;
        }
        if t.pending {
            t.overrun = t.overrun.saturating_add(1 + missed.min(u32::MAX as u64) as u32);
            continue;
        }
        t.overrun = t.overrun.saturating_add(missed.min(u32::MAX as u64) as u32);
        t.pending = true;
        let source = SigSource { pid: idx as u32, uid: 0, code: SI_TIMER, value: t.value };
        let (target, sig) = (t.target, t.signal);
        if target == pid || target == 0 {
            deliver(p, sig as u32, source);
        } else if *n_outside < MAX_DELIVERIES {
            outside[*n_outside] = (target, sig, source);
            *n_outside += 1;
        } else {
            (*p).timers[idx].pending = false; // no cabe: se reintenta en el próximo tick
            (*p).timers[idx].expires = now + 1;
        }
    }
}

/// Marca `sig` pendiente en `p` con su origen (y su instancia en la cola de
/// tiempo real si es >= 32) y despierta al proceso si la señal no está
/// bloqueada, como hace la alarma.
///
/// # Safety
/// Se llama con la tabla de procesos bloqueada y `p` válido.
pub unsafe fn deliver(p: *mut Process, sig: u32, source: SigSource) {
    if sig == 0 || sig > 63 {
        return;
    }
    if sig >= 32 {
        let n = (*p).sig_rt_n as usize;
        if n >= SIG_RT_QUEUE_MAX {
            return;
        }
        (*p).sig_rt_queue[n] = (sig as u8, source);
        (*p).sig_rt_n = (n + 1) as u8;
    }
    (*p).sig_pending |= 1u64 << sig;
    (*p).sig_src[sig as usize] = source;
    if (*p).state == ProcessState::Blocked && (*p).sig_blocked & (1u64 << sig) == 0 {
        (*p).state = ProcessState::Ready;
    }
}

/// Se ha entregado (o tomado con sigwaitinfo) la señal `sig` de `p`: el primer
/// temporizador con esa señal pendiente fija su rebase y queda libre para
/// emitir otra.
pub fn on_consume(p: &mut Process, sig: u32) {
    for t in p.timers.iter_mut() {
        if t.in_use && t.pending && t.signal as u32 == sig {
            t.pending = false;
            t.overrun_ult = t.overrun.min(i32::MAX as u32);
            t.overrun = 0;
            return;
        }
    }
}
