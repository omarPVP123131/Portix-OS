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
//! Al entregarse la señal (`al_consumir`), el rebase acumulado pasa a ser el que
//! devuelve `timer_getoverrun`. `fork` no hereda temporizadores y `execve` los
//! borra (POSIX).

// Sin deuda de `// SAFETY:` (RFC-0024, regla 7; T-214): clippy vigila que siga así.
#![deny(clippy::undocumented_unsafe_blocks)]
use super::types::{Process, ProcessState, SigOrigen, TemporizadorPosix, SIG_RT_COLA_MAX};

pub const SIGEV_SIGNAL: u8 = 0;
pub const SIGEV_NONE: u8 = 1;
pub const SIGEV_THREAD_ID: u8 = 4;
/// `si_code` de una señal emitida por un temporizador POSIX.
pub const SI_TIMER: i32 = -2;
/// Ticks del PIT por segundo.
pub const HZ: u64 = 100;
/// Entregas que un barrido puede dejar para la segunda pasada (otro destino).
pub const MAX_ENTREGAS: usize = 16;

/// Convierte segundos + nanosegundos a ticks, redondeando hacia arriba.
pub fn a_ticks(sec: i64, nsec: i64) -> u64 {
    (sec.max(0) as u64) * HZ + ((nsec.max(0) as u64) + (1_000_000_000 / HZ) - 1) / (1_000_000_000 / HZ)
}

/// Vacía todos los temporizadores (fork, execve, salida).
pub fn borrar_todos(p: &mut Process) {
    p.temporizadores = [TemporizadorPosix::default(); super::types::MAX_TEMPORIZADORES];
}

/// Barrido de un proceso: dispara sus temporizadores vencidos. Las señales
/// dirigidas a él mismo se aplican aquí; las de otro destino (SIGEV_THREAD_ID
/// a otro hilo) se dejan en `fuera` para la segunda pasada del planificador.
///
/// # Safety
/// Se llama con la tabla de procesos bloqueada y `p` válido.
pub unsafe fn vencer(p: *mut Process, now: u64, fuera: &mut [(u64, u8, SigOrigen); MAX_ENTREGAS], n_fuera: &mut usize) {
    let pid = (*p).pid;
    for idx in 0..super::types::MAX_TEMPORIZADORES {
        let t = &mut (*p).temporizadores[idx];
        if !t.en_uso || t.vence == 0 || (now.wrapping_sub(t.vence) as i64) < 0 {
            continue;
        }
        let mut perdidos: u64 = 0;
        if t.intervalo > 0 {
            perdidos = (now - t.vence) / t.intervalo;
            t.vence += (perdidos + 1) * t.intervalo;
        } else {
            t.vence = 0;
        }
        if t.notify == SIGEV_NONE {
            continue;
        }
        if t.pendiente {
            t.overrun = t.overrun.saturating_add(1 + perdidos.min(u32::MAX as u64) as u32);
            continue;
        }
        t.overrun = t.overrun.saturating_add(perdidos.min(u32::MAX as u64) as u32);
        t.pendiente = true;
        let origen = SigOrigen { pid: idx as u32, uid: 0, code: SI_TIMER, value: t.valor };
        let (destino, sig) = (t.destino, t.senal);
        if destino == pid || destino == 0 {
            entregar(p, sig as u32, origen);
        } else if *n_fuera < MAX_ENTREGAS {
            fuera[*n_fuera] = (destino, sig, origen);
            *n_fuera += 1;
        } else {
            (*p).temporizadores[idx].pendiente = false; // no cabe: se reintenta en el próximo tick
            (*p).temporizadores[idx].vence = now + 1;
        }
    }
}

/// Marca `sig` pendiente en `p` con su origen (y su instancia en la cola de
/// tiempo real si es >= 32) y despierta al proceso si la señal no está
/// bloqueada, como hace la alarma.
///
/// # Safety
/// Se llama con la tabla de procesos bloqueada y `p` válido.
pub unsafe fn entregar(p: *mut Process, sig: u32, origen: SigOrigen) {
    if sig == 0 || sig > 63 {
        return;
    }
    if sig >= 32 {
        let n = (*p).sig_rt_n as usize;
        if n >= SIG_RT_COLA_MAX {
            return;
        }
        (*p).sig_rt_cola[n] = (sig as u8, origen);
        (*p).sig_rt_n = (n + 1) as u8;
    }
    (*p).sig_pending |= 1u64 << sig;
    (*p).sig_src[sig as usize] = origen;
    if (*p).state == ProcessState::Blocked && (*p).sig_blocked & (1u64 << sig) == 0 {
        (*p).state = ProcessState::Ready;
    }
}

/// Se ha entregado (o tomado con sigwaitinfo) la señal `sig` de `p`: el primer
/// temporizador con esa señal pendiente fija su rebase y queda libre para
/// emitir otra.
pub fn al_consumir(p: &mut Process, sig: u32) {
    for t in p.temporizadores.iter_mut() {
        if t.en_uso && t.pendiente && t.senal as u32 == sig {
            t.pendiente = false;
            t.overrun_ult = t.overrun.min(i32::MAX as u32);
            t.overrun = 0;
            return;
        }
    }
}
