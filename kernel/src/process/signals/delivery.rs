//! Entrega de señales pendientes y envío a un proceso.
//!
//! Separado de `process/signals.rs` en T-261, sin cambiar lo que hace.

use super::*;

/// Despacha todas las señales pendientes no bloqueadas del proceso en curso
/// escribiendo directamente sobre el frame guardado en el stack de kernel.
///
/// `frame_rsp` es el valor de RSP en el instante de PUSH_REGS (tal como lo
/// reciben `schedule_tick` y los despachadores de syscalls).
///
/// Devuelve `true` si se aplicó alguna acción sobre el proceso en curso.
/// Si la acción por defecto es terminar, esta función no retorna: el proceso
/// sale por el trampolín del planificador.
pub fn deliver_pending(frame_rsp: u64, saved_rax: Option<u64>) -> bool {
    if frame_rsp < 0x1000 {
        return false;
    }

    // Sólo se procesa contexto de Ring 3: en Ring 0 la señal permanece
    // pendiente y se reintenta al volver a usuario (evita reentradas).
    let saved_cs = unsafe { core::ptr::read_unaligned((frame_rsp as *const u64).add(FRAME_CS / 8)) };
    if (saved_cs & 3) != 3 {
        return false;
    }

    // Cooperative exec retirement is not a signal and must not consume or
    // overwrite a user signal. BKL serializes acknowledgement with cancellation.
    {
        // SAFETY: `current_raw` solo lee el puntero de la ranura del proceso en curso de esta CPU;
        // se comprueba que no sea null antes de usarlo.
        let cur = unsafe { super::super::current_raw() };
        // [2.2.0] La bandera se lee sin el cerrojo de la tabla (se vuelve a
        // mirar bajo el BKL): misma ranura que buscaba `with_process` por pid.
        // SAFETY: igual que `current_raw`: solo lee el puntero de esta CPU, que se comprueba
        // antes de desreferenciarlo en la línea siguiente.
        let strict = unsafe { super::super::scheduler::current_strict() };
        let requested = !cur.is_null() && !strict.is_null() && unsafe { (*strict).exec_retiring };
        if requested {
            let _retire = crate::arch::bkl::Guard::acquire();
            if unsafe { (*cur).exec_retiring } && super::super::exec_retire_allowed() {
                super::super::scheduler::process_exit_trampoline();
            }
        }
    }

    // [2.2.0] Sin el cerrojo de la tabla: quien marca una señal la escribe
    // bajo el cerrojo, y leerla un instante antes es lo mismo que haber
    // tomado el cerrojo antes que él (se entrega en la siguiente vuelta a
    // usuario). Lectura volátil de dos u64 alineados, sin desgarro en x86-64.
    // SAFETY: `current_raw` da null (comprobado) o la ranura del proceso en curso de esta CPU, que
    // nadie más mueve ni libera mientras corre; solo se leen dos campos alineados.
    let (pending, blocked) = unsafe {
        let p = super::super::current_raw();
        if p.is_null() { return false; }
        (core::ptr::read_volatile(core::ptr::addr_of!((*p).sig_pending)),
         core::ptr::read_volatile(core::ptr::addr_of!((*p).sig_blocked)))
    };
    // [2.2.0] Lo normal: nada que entregar (el bucle de abajo no haría nada).
    if pending & !blocked & !1u64 == 0 {
        return false;
    }

    let mut action_taken = false;

    // [CICLO 47] Recorre tambien las senales de tiempo real 32..=63 (antes
    // SIGRTMAX=63 en Portix: la mascara usa el bit `sig` y el bit 64 no existe;
    // quedaban pendientes para siempre porque el bucle paraba en 32).
    for sig in 1u32..=63u32 {
        let bit = 1u64 << sig;
        if (pending & bit) == 0 || (blocked & bit) != 0 {
            continue;
        }

        if sig == SIGKILL {
            // SIGKILL nunca puede ser capturado, ignorado ni bloqueado.
            kill_by_sigkill();
            return true;
        }

        // [CICLO 48] Antes se pasaba `sig_flags` como mascara (SA_RESTART
        // bloqueaba SIGWINCH y SA_SIGINFO bloqueaba SIGINT dentro del manejador).
        let (handler, sa_mask, sa_flags, restorer) = {
            let guard = PROCESS_TABLE.lock();
            match guard.current_process_ref() {
                Some(p) => (p.sig_actions[sig as usize], p.sig_masks[sig as usize],
                            p.sig_flags[sig as usize] as u64, p.sig_restorers[sig as usize]),
                None => return action_taken,
            }
        };

        if handler == SIG_IGN {
            consume_signal(sig);
            stat_bump(1);
            action_taken = true;
            continue;
        }

        if handler == SIG_DFL {
            match default_action(sig) {
                DefaultAction::Stop => {
                    restore_suspended_mask();
                    // [CONTROL DE TRABAJOS] Parada real (POSIX): el proceso queda
                    // `Stopped` con la señal registrada; su padre la recoge con
                    // `waitpid(WUNTRACED)` como (señal << 8) | 0x7f y sólo
                    // SIGCONT (o SIGKILL) lo saca de ahí. El llamador debe ceder
                    // la CPU al ver el estado `Stopped`.
                    let pid = current_process_pid();
                    consume_signal(sig);
                    stat_bump(2);
                    if pid != 0 {
                        crate::process::stop_for_tracer(pid, sig as u8, 0);
                        { let _line = crate::drivers::serial::block(); // [2.2.0] una sola linea en la serie
                            crate::drivers::serial::write_str("[JOB] ");
                            crate::drivers::serial::write_str(signal_name(sig));
                            crate::drivers::serial::write_str(" -> PID ");
                            crate::drivers::serial::write_usize(pid as usize);
                            crate::drivers::serial::write_str(" detenido (esperando SIGCONT)\n");
                        }
                    }
                    return true;
                }
                DefaultAction::Ignore | DefaultAction::Continue => {
                    consume_signal(sig);
                    stat_bump(2);
                    action_taken = true;
                    continue;
                }
                DefaultAction::Terminate | DefaultAction::CoreDump => {
                    restore_suspended_mask();
                    let pid = current_process_pid();
                    consume_signal(sig);
                    stat_bump(2);
                    { let _line = crate::drivers::serial::block(); // [2.2.0] una sola linea en la serie
                        crate::drivers::serial::write_str("[SIG] Accion por defecto ");
                        crate::drivers::serial::write_str(signal_name(sig));
                        crate::drivers::serial::write_str(" -> terminacion PID ");
                        crate::drivers::serial::write_usize(pid as usize);
                        crate::drivers::serial::write_str("\n");
                    }
                    if pid != 0 {
                        terminate_current(sig, pid);
                    }
                    return true;
                }
            }
        }

        // Manejador de usuario registrado
        let (old_blocked, active_blocked) = {
            let guard = PROCESS_TABLE.lock();
            match guard.current_process_ref() {
                // Dentro de `rt_sigsuspend`/pselect la máscara vigente es la
                // temporal; sigreturn tiene que restaurar la PREVIA.
                Some(p) if p.sig_suspend_active => {
                    p.sig_suspend_active = false; (p.sig_suspend_prev, p.sig_blocked)
                }
                Some(p) => (p.sig_blocked, p.sig_blocked),
                None => (0, 0),
            }
        };
        let saved_rax = cancel_rewound_wait(frame_rsp).or(saved_rax);
        match setup_user_handler(frame_rsp, sig, handler as u64, sa_mask, old_blocked, active_blocked, saved_rax, sa_flags, restorer, None) {
            Ok(true) => {
                consume_signal(sig);
                stat_bump(0);
                return true;
            }
            // Contexto de kernel: la señal queda pendiente y se reintenta al
            // volver a Ring 3.
            Ok(false) => return action_taken,
            Err(e) => {
                // Stack de usuario inutilizable -> terminación controlada
                let pid = current_process_pid();
                consume_signal(sig);
                stat_bump(2);
                let _ = e; // el error ya no se registra: no cabe en la ranura
                if pid != 0 {
                    terminate_current(sig, pid);
                }
                return true;
            }
        }
    }

    action_taken
}

/// [T-254] Si el marco es el de un `rt_sigsuspend`/`pause` rebobinado que aún no
/// se ha repetido (`eintr_restart_rip`), el manejador no puede volver a la
/// instrucción de syscall: la llamada se repetiría sin la señal que la
/// terminaba. Se avanza el RIP tras la syscall y RAX pasa a -EINTR, lo que
/// habría dado la llamada al ver la señal. Devuelve el RAX nuevo, o `None` si
/// el marco no es ése.
fn cancel_rewound_wait(frame_rsp: u64) -> Option<u64> {
    const EINTR: u64 = (-4i64) as u64;
    if frame_rsp < 0x1000 { return None; }
    // SAFETY: `current_raw` da null (comprobado) o la ranura del proceso en curso de esta CPU,
    // que nadie más mueve ni libera mientras corre; `frame_rsp` es su marco de Ring 3 en la pila
    // del núcleo (lo pasa quien entrega la señal), con `FRAME_RIP` y `FRAME_RAX` dentro.
    unsafe {
        let cur = super::super::current_raw();
        if cur.is_null() { return None; }
        let rewound = (*cur).eintr_restart_rip;
        if rewound == 0 { return None; }
        let f = frame_rsp as *mut u64;
        if core::ptr::read_unaligned(f.add(FRAME_RIP / 8)) != rewound { return None; }
        (*cur).eintr_restart_rip = 0;
        core::ptr::write_unaligned(f.add(FRAME_RIP / 8), rewound + 2);
        core::ptr::write_unaligned(f.add(FRAME_RAX / 8), EINTR);
        REWOUND_WAITS_CANCELLED.fetch_add(1, core::sync::atomic::Ordering::Relaxed);
    }
    Some(EINTR)
}

/// [T-254] Esperas rebobinadas que un manejador dio por terminadas (diagnóstico).
pub static REWOUND_WAITS_CANCELLED: core::sync::atomic::AtomicU64 = core::sync::atomic::AtomicU64::new(0);

/// SIGKILL: termina el proceso en curso (no vuelve si tiene pid).
fn kill_by_sigkill() {
    restore_suspended_mask();
    let pid = current_process_pid();
    consume_signal(SIGKILL);
    stat_bump(2);
    { let _line = crate::drivers::serial::block(); // [2.2.0] una sola linea en la serie
        crate::drivers::serial::write_str("[SIG] SIGKILL -> terminacion PID ");
        crate::drivers::serial::write_usize(pid as usize);
        crate::drivers::serial::write_str("\n");
    }
    if pid != 0 {
        terminate_current(SIGKILL, pid);
    }
}

/// [T-211] Sólo SIGKILL, para un marco de Ring 3 cuya syscall se va a repetir
/// (las demás señales las decide la propia syscall al reejecutarse).
pub fn deliver_sigkill(frame_rsp: u64) -> bool {
    if frame_rsp < 0x1000 { return false; }
    let saved_cs = unsafe { core::ptr::read_unaligned((frame_rsp as *const u64).add(FRAME_CS / 8)) };
    if (saved_cs & 3) != 3 { return false; }
    // SAFETY: `current_raw` da null (comprobado) o la ranura del proceso en curso de esta CPU, que
    // nadie más mueve ni libera mientras corre; solo se lee un campo alineado.
    let pending = unsafe {
        let p = super::super::current_raw();
        if p.is_null() { return false; }
        core::ptr::read_volatile(core::ptr::addr_of!((*p).sig_pending))
    };
    if pending & (1u64 << SIGKILL) == 0 { return false; }
    kill_by_sigkill();
    true
}

/// Lee el RAX guardado del frame (necesario tras `rt_sigreturn`, porque el
/// stub de ensamblador reescribe RAX con el valor devuelto por el despachador).
pub fn frame_rax(frame_rsp: u64) -> u64 {
    if frame_rsp < 0x1000 {
        return 0;
    }
    unsafe { core::ptr::read_unaligned((frame_rsp as *const u64).add(FRAME_RAX / 8)) }
}

fn current_process_pid() -> u64 {
    let guard = PROCESS_TABLE.lock();
    guard.current_process_ref().map(|p| p.pid).unwrap_or(0)
}

pub(super) fn consume_signal(sig: u32) {
    let guard = PROCESS_TABLE.lock();
    if let Some(p) = guard.current_process_ref() {
        super::super::timers::on_consume(p, sig); // [2.2.0] fija el rebase de timer_getoverrun
        // [CICLO 48] Senal de tiempo real: se retira la instancia mas antigua
        // de la cola FIFO; si quedan mas instancias el bit sigue pendiente.
        if sig >= 32 {
            let n = p.sig_rt_n as usize;
            if let Some(pos) = p.sig_rt_queue[..n].iter().position(|e| e.0 as u32 == sig) {
                for i in pos..n.saturating_sub(1) { p.sig_rt_queue[i] = p.sig_rt_queue[i + 1]; }
                p.sig_rt_n = (n - 1) as u8;
                if p.sig_rt_queue[..n - 1].iter().any(|e| e.0 as u32 == sig) {
                    return;
                }
            }
        }
        p.sig_pending &= !(1u64 << sig);
    }
}

/// [CICLO 48] sigwaitinfo/sigtimedwait: toma la senal pendiente de menor
/// numero dentro de `set` (la consume, con su instancia RT) y devuelve su origen.
pub fn take_pending(set: u64) -> Option<(u32, super::super::types::SigSource)> {
    let chosen = {
        let guard = PROCESS_TABLE.lock();
        let p = guard.current_process_ref()?;
        let cand = p.sig_pending & set & !(1u64 << SIGKILL) & !(1u64 << SIGSTOP);
        if cand == 0 { return None; }
        let sig = cand.trailing_zeros();
        (sig, source_for(p, sig))
    };
    consume_signal(chosen.0);
    Some(chosen)
}

pub fn pending_and_blocked() -> (u64, u64) {
    let guard = PROCESS_TABLE.lock();
    match guard.current_process_ref() { Some(p) => (p.sig_pending, p.sig_blocked), None => (0, 0) }
}

/// [CICLO 48] Origen que vera el manejador: para senales RT, la instancia mas
/// antigua de la cola; para el resto, el ultimo emisor registrado.
pub(super) fn source_for(p: &Process, sig: u32) -> super::super::types::SigSource {
    if sig >= 32 {
        let n = p.sig_rt_n as usize;
        if let Some(e) = p.sig_rt_queue[..n].iter().find(|e| e.0 as u32 == sig) { return e.1; }
    }
    p.sig_src[sig as usize]
}

/// Inyecta una señal en la cola de pendientes de un proceso concreto.
pub fn raise_for_pid(pid: u64, sig: u32) -> bool {
    raise_for_pid_info(pid, sig, SI_USER, 0)
}

/// [CICLO 48] Emite `sig` a `pid` registrando el origen (`si_code`, `si_value`,
/// PID emisor) que recibira un manejador SA_SIGINFO.
pub fn raise_for_pid_info(pid: u64, sig: u32, code: i32, value: u64) -> bool {
    raise_for_pid_res(pid, sig, code, value) == 0
}

/// Variante con codigo de error: 0, -ESRCH (no existe) o -EAGAIN (cola de
/// senales de tiempo real llena, como exige POSIX para `sigqueue`).
pub fn raise_for_pid_res(pid: u64, sig: u32, code: i32, value: u64) -> i32 {
    if sig == 0 || sig > 63 {
        return -22;
    }
    let sender = crate::arch::percpu::pid_actual() as u32;
    let mut nudge_cpu: Option<usize> = None;
    let mut handled = false;
    let guard = PROCESS_TABLE.lock();
    for p in &guard.processes {
        // SAFETY: `p` es una ranura de la tabla estática de procesos, que vive siempre; el cerrojo
        // de la tabla (`guard`) está tomado durante todo el bucle, así que nadie más la modifica.
        unsafe {
            let proc = p.as_ptr() as *mut Process;
            if (*proc).pid == pid && (*proc).state != ProcessState::Dead {
                // [CONTROL DE TRABAJOS] SIGCONT reanuda un proceso detenido por
                // señal (no por el trazador) y anula las paradas pendientes;
                // las señales de parada anulan un SIGCONT pendiente (POSIX 2.4.3).
                let stop_mask = (1u64 << SIGSTOP) | (1u64 << SIGTSTP) | (1u64 << SIGTTIN) | (1u64 << SIGTTOU);
                if sig == SIGCONT {
                    (*proc).sig_pending &= !stop_mask;
                    let signal_stop = matches!((*proc).stop_signal as u32, SIGSTOP | SIGTSTP | SIGTTIN | SIGTTOU);
                    if (*proc).state == ProcessState::Stopped && signal_stop {
                        (*proc).state = ProcessState::Ready;
                        (*proc).stop_signal = 0;
                        (*proc).stop_reported = true;
                        { let _line = crate::drivers::serial::block(); // [2.2.0] una sola linea en la serie
                            crate::drivers::serial::write_str("[JOB] SIGCONT -> PID ");
                            crate::drivers::serial::write_usize(pid as usize);
                            crate::drivers::serial::write_str(" reanudado\n");
                        }
                    }
                } else if (stop_mask >> sig) & 1 == 1 {
                    (*proc).sig_pending &= !(1u64 << SIGCONT);
                } else if sig == SIGKILL && (*proc).state == ProcessState::Stopped {
                    (*proc).state = ProcessState::Ready; // un detenido también debe poder morir
                }
                let immutable = sig == SIGKILL || sig == SIGSTOP;
                let unblocked = immutable || (*proc).sig_blocked & (1u64 << sig) == 0;
                let interrupts = disposition_interrupts(sig, (*proc).sig_actions[sig as usize]);
                // [T-006] Durante sigsuspend o la espera poll/ppoll, una señal
                // ignorada y desbloqueada no debe llenar la FIFO RT mientras se
                // espera otro evento. SIGCONT ya aplicó su acción arriba. Si
                // está bloqueada se conserva para sigtimedwait; no cambiar aquí
                // la política general de señales fuera de estas esperas.
                if (*proc).sig_suspend_active && unblocked && !interrupts {
                    return 0;
                }
                let source = super::super::types::SigSource { pid: sender, uid: 0, code, value };
                if sig >= 32 {
                    let n = (*proc).sig_rt_n as usize;
                    if n >= super::super::types::SIG_RT_QUEUE_MAX { return -11; } // -EAGAIN
                    (*proc).sig_rt_queue[n] = (sig as u8, source);
                    (*proc).sig_rt_n = (n + 1) as u8;
                }
                (*proc).sig_pending |= 1u64 << sig;
                (*proc).sig_src[sig as usize] = source;
                // `sigsuspend` (y la espera poll/ppoll) puede ceder la CPU con
                // sleep_until=0. Una señal entregable lo despierta; las señales
                // bloqueadas/ignoradas no interrumpen.
                // La tabla está bloqueada y el planificador respeta en_cpu.
                if (*proc).sig_suspend_active && (*proc).state == ProcessState::Blocked &&
                    unblocked && interrupts &&
                    (*proc).pid != crate::arch::percpu::pid_actual() {
                    (*proc).state = ProcessState::Ready;
                }
                // Un SIGKILL externo dirigido al líder que ya hizo exit(2)
                // debe despertar su espera en Ring 0 y conservar la semántica
                // fatal de la señal; no es el SIGKILL interno de cierre.
                if sig == SIGKILL && !(*proc).is_thread && (*proc).leader_exited {
                    (*proc).exit_alone = false;
                    if (*proc).state == ProcessState::Blocked {
                        (*proc).state = ProcessState::Ready;
                        (*proc).sleep_until = 0;
                    }
                }
                // [T-190, RFC-0025] Espera interrumpible sin plazo (`SYS_RECV`,
                // `waitpid`, lectura de la consola, futex): una señal entregable
                // la despierta al momento; SIGKILL siempre. Antes ninguna señal
                // lo hacía (`sleep_until` 0) y `kill -9` dejaba al proceso
                // `Blocked` para siempre. Las de parada con la acción por defecto
                // no despiertan (el proceso se detiene al despertar por otra
                // causa, como hasta ahora). Las esperas internas no llevan la
                // marca y ninguna señal las toca.
                let default_stop = (stop_mask >> sig) & 1 == 1
                    && (sig == SIGSTOP || (*proc).sig_actions[sig as usize] == SIG_DFL);
                let awake = match (*proc).interruptible_wait {
                    WAIT_SIGNAL => unblocked && interrupts && !default_stop,
                    WAIT_KILLABLE => sig == SIGKILL,
                    _ => false,
                };
                if awake && (*proc).state == ProcessState::Blocked
                    && (*proc).pid != crate::arch::percpu::pid_actual() {
                    crate::syscall::futex::clear_if_free(pid);
                    (*proc).interruptible_wait = crate::process::WAIT_NONE;
                    (*proc).sleep_until = 0;
                    (*proc).state = ProcessState::Ready;
                }
                // [CONTROL DE TRABAJOS] Un proceso dormido en `sleep` debe
                // reaccionar al instante a las señales de parada/terminación:
                // se interrumpe el sueño y la señal se entrega al volver del syscall.
                if sig != SIGCONT && sig != SIGCHLD && sig != SIGURG && sig != SIGWINCH
                    && (*proc).state == ProcessState::Blocked && (*proc).sleep_until > 0
                    && (*proc).pid != crate::arch::percpu::pid_actual() {
                    (*proc).sleep_until = 0;
                    (*proc).state = ProcessState::Ready;
                }
                // [T-008] SIGKILL a un proceso que NO es el current, con el
                // mismo reclamo que `terminate_group_thread`: si corre en
                // otra CPU no se puede desmontar desde aquí (su pila de
                // kernel y su contexto están en uso allí), así que se le
                // deja el SIGKILL pendiente (ya encolado arriba; si estaba
                // detenido o en una espera interrumpible, el despertar de
                // arriba ya lo dejó Ready) y se avisa a su CPU con una IPI
                // para que lo termine al instante por la ruta normal
                // (trampolín con cambio de CR3 y pila diferida). Sólo si no
                // corre en ninguna CPU se reclama la retirada bajo el
                // cerrojo de la tabla (atómico frente a pick_next_ready) y
                // se publica Zombie ya segable: `process_exit` exige
                // en_cpu == NO_CPU && (retire_claiming || pila == 0).
                // Marcar Zombie sin ese reclamo (ddee46c) dejaba el proceso
                // con la en_cpu/pila de su CPU y el segador entraba en
                // pánico al desmontarlo (wedge tras TEST 4947).
                if sig == SIGKILL
                    && (*proc).pid != crate::arch::percpu::pid_actual()
                    && (*proc).state != ProcessState::Dead
                    && (*proc).state != ProcessState::Zombie
                    && !(*proc).retire_claiming
                {
                    let owner = if (*proc).en_cpu != super::super::types::NO_CPU {
                        Some((*proc).en_cpu as usize)
                    } else {
                        super::super::running_cpu((*proc).pid)
                    };
                    if owner.is_some() {
                        (*proc).alarm_ticks = 0;
                        nudge_cpu = owner;
                    } else {
                        let (a, it, le, sv, svsig) =
                            ((*proc).exit_alone, (*proc).is_thread, (*proc).leader_exited,
                             (*proc).exit_code, (*proc).term_signal);
                        let (code, term_signal) = super::super::exit_status::status_from_signal(
                            SIGKILL, a, it, le, sv, svsig);
                        (*proc).exit_code = code;
                        (*proc).term_signal = term_signal;
                        (*proc).sig_pending = 0;
                        (*proc).alarm_ticks = 0;
                        (*proc).retire_claiming = true;
                        (*proc).en_cpu = super::super::types::NO_CPU;
                        (*proc).state = ProcessState::Zombie;
                        { let _line = crate::drivers::serial::block();
                            crate::drivers::serial::write_str("[SIG] SIGKILL -> terminacion remota PID ");
                            crate::drivers::serial::write_usize((*proc).pid as usize);
                            crate::drivers::serial::write_str("\n"); }
                    }
                }
                handled = true;
            }
        if handled { break; }
        }
    }
    drop(guard);
    // La IPI va tras soltar la tabla, como en `terminate_group_thread`:
    // `send_ipi` espera a que el ICR quede libre y no debe retener el cerrojo.
    if let Some(cpu) = nudge_cpu {
        let apic = crate::arch::smp::apic_id_of(cpu);
        if apic != u32::MAX { let _ = crate::arch::smp::send_ipi(apic as u8, crate::arch::smp::IPI_VECTOR_RESCHEDULE); }
    }
    if handled { 0 } else { -3 }
}

/// [CONTROL DE TRABAJOS] Acceso a la terminal desde un grupo que no es el de
/// primer plano (POSIX 11.1.4): devuelve `None` si el acceso está permitido;
/// si no, envía `sig` (SIGTTIN/SIGTTOU) a todo el grupo del proceso en curso y
/// devuelve `Some(-EINTR)`; si la señal está ignorada o bloqueada, `Some(-EIO)`.
pub fn tty_access_check(sig: u32) -> Option<i64> {
    let fg = crate::process::fg_pgid();
    if fg == 0 { return None; }
    let (pid, pgid, ignored) = {
        let guard = PROCESS_TABLE.lock();
        match guard.current_process_ref() {
            Some(p) => (p.pid, p.pgid, p.sig_actions[sig as usize] == SIG_IGN || (p.sig_blocked >> sig) & 1 == 1),
            None => return None,
        }
    };
    if pgid == fg || pgid == 0 { return None; }
    // Si el grupo de primer plano ya no tiene procesos vivos (p. ej. el hijo
    // terminó y el shell recupera la terminal), el acceso se permite.
    let fg_alive = {
        let guard = PROCESS_TABLE.lock();
        guard.processes.iter().filter(|p| unsafe {
            let q = p.as_ptr() as *const Process;
            (*q).pgid == fg && (*q).pid != 0 && (*q).state != ProcessState::Dead && (*q).state != ProcessState::Zombie
        }).count()
    };
    if fg_alive == 0 { return None; }
    // Señal ignorada/bloqueada: tcsetpgrp se permite (POSIX); la lectura falla con EIO.
    if ignored { return if sig == SIGTTOU { None } else { Some(-5) }; }
    let n = kill_matching(-(pgid as i64), sig as i32, pgid).unwrap_or(0);
    crate::drivers::serial::write_str(if sig == SIGTTIN { "[TTY] lectura desde segundo plano -> SIGTTIN al grupo " } else { "[TTY] tcsetpgrp desde segundo plano -> SIGTTOU al grupo " });
    crate::drivers::serial::write_usize(pgid as usize);
    crate::drivers::serial::write_str(" (PID ");
    crate::drivers::serial::write_usize(pid as usize);
    crate::drivers::serial::write_str(", ");
    crate::drivers::serial::write_usize(n);
    crate::drivers::serial::write_str(" procesos)\n");
    Some(-4)
}

/// Emite una señal al proceso en curso (usado por SIGPIPE / SIGALRM / SIGSEGV).
pub fn raise_current(sig: u32) {
    if sig == 0 || sig > 63 {
        return;
    }
    let guard = PROCESS_TABLE.lock();
    if let Some(p) = guard.current_process_ref() {
        p.sig_pending |= 1u64 << sig;
        p.sig_src[sig as usize] = super::super::types::SigSource { pid: 0, uid: 0, code: SI_KERNEL, value: 0 };
    }
}

/// Emite `SIGCHLD` al progenitor de un hijo recién terminado.
pub fn raise_sigchld_to_parent(parent_pid: u64) {
    if parent_pid == 0 {
        return;
    }
    if raise_for_pid(parent_pid, SIGCHLD) {
        stat_bump(7);
    }
}

/// Disposición actual de una señal para el proceso en curso.
pub fn current_disposition(sig: u32) -> usize {
    if sig == 0 || sig as usize >= NSIG {
        return SIG_DFL;
    }
    let guard = PROCESS_TABLE.lock();
    guard.current_process_ref().map(|p| p.sig_actions[sig as usize]).unwrap_or(SIG_DFL)
}
