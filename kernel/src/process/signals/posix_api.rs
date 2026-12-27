//! API POSIX de señales: permisos de envío, kill, sigprocmask, sigaction y alarm.
//!
//! Separado de `process/signals.rs` en T-261, sin cambiar lo que hace.

use super::*;

// ─────────────────────────────────────────────────────────────────────────────
//  API POSIX (sigprocmask / sigpending / sigaction / alarm)
// ─────────────────────────────────────────────────────────────────────────────
pub fn current_sig_pending() -> u64 {
    let guard = PROCESS_TABLE.lock();
    guard.current_process_ref().map(|p| p.sig_pending).unwrap_or(0)
}

/// [T-005b, defecto 29] ¿Hay una señal pendiente que de verdad interrumpa una
/// syscall bloqueante? Cuenta sólo las no bloqueadas y cuya disposición NO es
/// ignorarla (SIG_IGN, o SIG_DFL en SIGCHLD/SIGURG/SIGWINCH/SIGCONT). Antes un
/// `read` bloqueado en una tubería salía del bucle con cualquier `sig_pending`
/// (p. ej. el SIGCHLD que recibe rustc cuando termina el enlazador) y devolvía
/// 0 bytes: EOF falso con escritores vivos; el hilo ctrl-c de rustc moría con
/// "Critical system error while waiting for Ctrl-C". SIGKILL/SIGSTOP siempre cuentan.
pub fn signal_interrupts() -> bool { signal_interrupts_outside(0) }

/// Como `signal_interrupts`, salvo las señales que una espera consume por sí
/// misma. SIGKILL/SIGSTOP se consideran siempre, incluso si aparecen en ese
/// conjunto: nunca se bloquean ni pueden consumirse mediante sigtimedwait.
pub fn signal_interrupts_outside(exclude: u64) -> bool {
    let guard = PROCESS_TABLE.lock();
    signal_interrupts_saved(&guard, exclude)
}

/// [FIX EXIT-DEADLOCK-2] Variante para contextos que YA tienen la tabla
/// tomada (el re-escaneo atómico de `sys_waitpid`). Misma lógica, sin tocar
/// el cerrojo.
pub fn signal_interrupts_saved(
    guard: &crate::process::ProcessTable, exclude: u64,
) -> bool {
    let p = match guard.current_process_ref() { Some(p) => p, None => return false };
    let mut set = p.sig_pending & !p.sig_blocked & !exclude;
    set |= p.sig_pending & ((1u64 << SIGKILL) | (1u64 << SIGSTOP));
    while set != 0 {
        let sig = set.trailing_zeros();
        set &= !(1u64 << sig);
        if sig as usize >= NSIG { continue; }
        let disp = p.sig_actions[sig as usize];
        if disposition_interrupts(sig, disp) { return true; }
    }
    false
}

pub fn current_sig_consume(mask: u64) -> Option<u32> {
    let guard = PROCESS_TABLE.lock();
    if let Some(proc) = guard.current_process_ref() {
        for sig in 1..=63u64 {
            if (mask & (1u64 << sig)) != 0 && (proc.sig_pending & (1u64 << sig)) != 0 {
                proc.sig_pending &= !(1 << sig);
                super::super::timers::on_consume(proc, sig as u32);
                return Some(sig as u32);
            }
        }
    }
    None
}

pub fn kill_matching(target_pid: i64, sig: i32, cur_pgid: u64) -> Result<usize, i32> {
    if sig < 0 || sig > 63 { return Err(-22); } // -EINVAL
    let mut matched_pids = alloc::vec::Vec::new();
    {
        let guard = PROCESS_TABLE.lock();
        for p in &guard.processes {
            unsafe {
                let proc = p.as_ptr();
                if (*proc).state != ProcessState::Dead && (*proc).pid != 0 {
                    let matches = if target_pid > 0 {
                        (*proc).pid == target_pid as u64
                    } else if target_pid == 0 {
                        (*proc).pgid == cur_pgid
                    } else if target_pid == -1 {
                        (*proc).pid > 1
                    } else {
                        (*proc).pgid == (-target_pid) as u64
                    };

                    if matches {
                        matched_pids.push((*proc).pid);
                    }
                }
            }
        }
    }

    if matched_pids.is_empty() {
        return Err(-3); // -ESRCH
    }

    if sig == 0 {
        return Ok(matched_pids.len()); // comprobación de existencia
    }

    // Toda señal (no sólo SIGKILL/SIGTERM) queda pendiente para su entrega.
    let mut delivered = 0usize;
    for pid in matched_pids.iter() {
        if raise_for_pid(*pid, sig as u32) {
            delivered += 1;
        }
    }
    if delivered == 0 {
        return Err(-3);
    }
    Ok(delivered)
}

// ─────────────────────────────────────────────────────────────────────────────
//  [T-162, RFC-0025] Señales enviadas desde Ring 3: permiso y pid 1
// ─────────────────────────────────────────────────────────────────────────────
// Antes `kill` y las demás vías de envío no miraban credenciales: cualquier
// usuario detenía o mataba procesos de root, y `kill(-1, 9)` desde un uid sin
// privilegios alcanzaba a todo el sistema salvo al pid 1. Ahora, como
// `check_kill_permission` de Linux:
//
// * se puede señalar al propio grupo de hilos; root (euid 0) a cualquiera; y si
//   no, el uid real o efectivo del emisor debe coincidir con el uid real o
//   guardado del objetivo. Si no, `EPERM`, también con la señal 0.
// * `SIGCONT` vale dentro de la misma sesión aunque los uid no coincidan.
// * El pid 1 descarta las señales para las que no instaló manejador
//   (`SIGNAL_UNKILLABLE`), también las de root y también SIGKILL y SIGSTOP:
//   la llamada da 0 y la señal ni se encola.
//
// `kill_matching` sigue sin comprobar nada: la usan el núcleo (la terminal con
// ISIG, el control de trabajos) y `PTRACE_KILL`, que ya pasó la regla de ptrace.

/// Credenciales del emisor que mira la regla.
#[derive(Clone, Copy)]
struct SignalSender {
    pid: u64,
    tgid: u64,
    uid: u32,
    euid: u32,
    sid: u64,
    pgid: u64,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum SignalVerdict {
    Deliver,
    Discard,
    Deny,
}

fn signal_sender(guard: &super::super::ProcessTable) -> Option<SignalSender> {
    guard.current_process_ref().map(|p| SignalSender {
        pid: p.pid, tgid: p.tgid, uid: p.uid, euid: p.euid, sid: p.sid, pgid: p.pgid,
    })
}

/// El propio grupo de hilos (por pid si algún `tgid` no está puesto).
fn same_group(e: &SignalSender, t: &Process) -> bool {
    t.pid == e.pid || (e.tgid != 0 && t.tgid == e.tgid)
}

fn signal_verdict(e: &SignalSender, t: &Process, sig: u32) -> SignalVerdict {
    let allowed = same_group(e, t)
        || e.euid == 0
        || e.euid == t.suid || e.euid == t.uid
        || e.uid == t.suid || e.uid == t.uid
        || (sig == SIGCONT && t.sid == e.sid);
    if !allowed {
        return SignalVerdict::Deny;
    }
    // Pid 1 sin manejador: se descarta, salvo si la tiene bloqueada (Linux
    // tampoco ignora una señal bloqueada: el manejador puede cambiar antes de
    // desbloquearla). SIGKILL y SIGSTOP no se pueden bloquear y son inmutables:
    // tampoco se entregan (decisión de T-162, TEST 4955).
    // [T-008 cierre] Se revierte la excepción que ddee46c introdujo aquí
    // («terminar al driver de red»): el driver de Ring 3 NO es el pid 1
    // (lo es /bin/init) y no la necesita — su kill llega por el veredicto
    // normal. La excepción rompía TEST 4955 y dejaba a init matable por
    // cualquier kill -9, contra la promesa de T-162.
    if sig != 0 && t.pid == 1 && (sig as usize) < NSIG && t.sig_actions[sig as usize] <= SIG_IGN {
        let bloqueable = sig != SIGKILL && sig != SIGSTOP;
        if !(bloqueable && (t.sig_blocked >> sig) & 1 == 1) {
            return SignalVerdict::Discard;
        }
    }
    SignalVerdict::Deliver
}

/// Una señal de usuario a un pid concreto: `Ok(true)` hay que entregarla,
/// `Ok(false)` se descarta (pid 1 sin manejador), `Err(-EPERM)` o `Err(-ESRCH)`.
/// Sin proceso en curso (contexto del núcleo) no hay restricción.
pub fn check_user_signal(pid: u64, sig: u32) -> Result<bool, i32> {
    let guard = PROCESS_TABLE.lock();
    let e = match signal_sender(&guard) {
        Some(e) => e,
        None => return Ok(true),
    };
    for p in &guard.processes {
        let t = unsafe { &*p.as_ptr() };
        if t.pid == pid && t.state != ProcessState::Dead {
            return match signal_verdict(&e, t, sig) {
                SignalVerdict::Deliver => Ok(true),
                SignalVerdict::Discard => Ok(false),
                SignalVerdict::Deny => Err(-1), // -EPERM
            };
        }
    }
    Err(-3) // -ESRCH
}

/// [T-173, RFC-0025] `SYS_SEND` (IPC nativa) con la regla de credenciales de
/// `kill`, sin las excepciones propias de las señales (SIGCONT dentro de la
/// sesión, el pid 1): el propio grupo de hilos, root, o el uid real o efectivo
/// del emisor igual al real o al guardado del destino. Si no, `EPERM`. Un
/// destino que no existe sigue su camino de siempre (`ipc::send` da `ESRCH`).
/// Sin proceso actual, falla cerrado.
pub fn check_ipc_send(dst_pid: u64) -> Result<(), i64> {
    let guard = PROCESS_TABLE.lock();
    let e = match signal_sender(&guard) {
        Some(e) => e,
        None => return Err(-1), // -EPERM
    };
    for p in &guard.processes {
        let t = unsafe { &*p.as_ptr() };
        if t.pid == dst_pid && t.state != ProcessState::Dead {
            let allowed = same_group(&e, t)
                || e.euid == 0
                || e.euid == t.suid || e.euid == t.uid
                || e.uid == t.suid || e.uid == t.uid;
            return if allowed { Ok(()) } else { Err(-1) }; // -EPERM
        }
    }
    Ok(())
}

/// `kill(2)` desde Ring 3. Un pid o un grupo: basta con un destinatario
/// alcanzado; si ninguno lo es, el último error (`EPERM` si faltó permiso).
/// `-1`: todos salvo el pid 1 y el propio grupo de hilos; los que no se
/// pueden señalar se saltan sin error, como `kill_something_info` de Linux.
pub fn kill_from_user(target_pid: i64, sig: i32) -> Result<usize, i32> {
    if sig < 0 || sig > 63 { return Err(-22); } // -EINVAL
    let sigu = sig as u32;
    let mut candidates: alloc::vec::Vec<(u64, SignalVerdict)> = alloc::vec::Vec::new();
    {
        let guard = PROCESS_TABLE.lock();
        let e = signal_sender(&guard);
        let cur_pgid = e.map(|e| e.pgid).unwrap_or(0);
        for p in &guard.processes {
            let t = unsafe { &*p.as_ptr() };
            if t.state == ProcessState::Dead || t.pid == 0 { continue; }
            let coincide = if target_pid > 0 {
                t.pid == target_pid as u64
            } else if target_pid == 0 {
                t.pgid == cur_pgid
            } else if target_pid == -1 {
                t.pid > 1 && e.map_or(true, |e| !same_group(&e, t))
            } else {
                t.pgid == (-target_pid) as u64
            };
            if coincide {
                let v = match e { Some(e) => signal_verdict(&e, t, sigu), None => SignalVerdict::Deliver };
                candidates.push((t.pid, v));
            }
        }
    }
    if candidates.is_empty() { return Err(-3); } // -ESRCH
    let deliver = |pid: u64| sig == 0 || raise_for_pid(pid, sigu);
    if target_pid == -1 {
        let mut reached = 0usize;
        let mut error = 0i32;
        for &(pid, v) in candidates.iter() {
            match v {
                SignalVerdict::Deny => {}
                SignalVerdict::Discard => reached += 1,
                SignalVerdict::Deliver => if deliver(pid) { reached += 1 } else { error = -3 },
            }
        }
        return if error == 0 { Ok(reached) } else { Err(error) };
    }
    let mut reached = 0usize;
    let mut last = -3i32;
    for &(pid, v) in candidates.iter() {
        match v {
            SignalVerdict::Deny => last = -1, // -EPERM
            SignalVerdict::Discard => reached += 1,
            SignalVerdict::Deliver => if deliver(pid) { reached += 1 } else { last = -3 },
        }
    }
    if reached > 0 { Ok(reached) } else { Err(last) }
}

pub fn sigprocmask(how: i32, set: Option<u64>) -> Result<(u64, u64), i32> {
    let guard = PROCESS_TABLE.lock();
    let cur = guard.current_process_ref().ok_or(-3)?;
    let old = cur.sig_blocked;
    if let Some(mut new_set) = set {
        new_set &= !((1u64 << SIGKILL) | (1u64 << SIGSTOP)); // inmutables
        match how {
            0 => cur.sig_blocked |= new_set,  // SIG_BLOCK
            1 => cur.sig_blocked &= !new_set, // SIG_UNBLOCK
            2 => cur.sig_blocked = new_set,   // SIG_SETMASK
            _ => return Err(-22),             // -EINVAL
        }
    }
    Ok((old, cur.sig_blocked))
}

pub fn sigpending() -> Result<u64, i32> {
    let guard = PROCESS_TABLE.lock();
    let cur = guard.current_process_ref().ok_or(-3)?;
    Ok(cur.sig_pending & cur.sig_blocked)
}

/// Registra/consulta la disposición de una señal por la ABI nativa.
/// Una acción nativa no suministra restorer, por lo que usa el trampolín Portix.
pub fn sigaction(signum: i32, act: Option<(usize, u32, u64)>) -> Result<(usize, u32, u64), i32> {
    let act = act.map(|(handler, flags, mask)| (handler, flags, mask, 0));
    sigaction_with_restorer(signum, act).map(|(handler, flags, mask, _)| (handler, flags, mask))
}

/// Disposición compartida con el adaptador Linux. La máscara ya está en la
/// representación interna; el restorer se conserva también para consulta y fork.
pub fn sigaction_with_restorer(signum: i32, act: Option<(usize, u32, u64, usize)>)
    -> Result<(usize, u32, u64, usize), i32>
{
    if signum <= 0 || signum > 63 {
        return Err(-22); // -EINVAL; entrega de señal 64 aún no implementada
    }
    if act.is_some() && (signum == SIGKILL as i32 || signum == SIGSTOP as i32) {
        return Err(-22); // se permite consultar, pero no cambiar su disposición
    }
    let guard = PROCESS_TABLE.lock();
    let cur = guard.current_process_ref().ok_or(-3)?;
    let i = signum as usize;
    let old = (cur.sig_actions[i], cur.sig_flags[i], cur.sig_masks[i], cur.sig_restorers[i]);
    if let Some((handler, flags, mask, restorer)) = act {
        cur.sig_actions[i] = handler;
        cur.sig_flags[i] = flags;
        cur.sig_masks[i] = mask & !((1u64 << SIGKILL) | (1u64 << SIGSTOP));
        cur.sig_restorers[i] = restorer;
    }
    Ok(old)
}

pub fn alarm(seconds: u32) -> u32 {
    let now = crate::time::pit::ticks();
    let guard = PROCESS_TABLE.lock();
    if let Some(proc) = guard.current_process_ref() {
        let prev_rem = if proc.alarm_ticks > 0 && proc.alarm_ticks > now {
            ((proc.alarm_ticks - now + 99) / 100) as u32
        } else {
            0
        };
        proc.itimer_real_interval = 0; // alarm = ITIMER_REAL sin intervalo
        if seconds == 0 {
            proc.alarm_ticks = 0;
        } else {
            proc.alarm_ticks = now.wrapping_add((seconds as u64) * 100);
        }
        prev_rem
    } else {
        0
    }
}
