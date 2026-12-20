//! Salida de procesos e hilos: `exit`, `exit_group` y el aviso del `clear_child_tid`.
//!
//! Separado de `syscall/mod.rs` sin cambios en el código (T-076).

use super::*;

// ── SYS_EXIT ─────────────────────────────────────────────────────────────

pub(super) fn sys_exit(status: usize) -> ! {
    { let _linea = serial::process_line_block(); serial::write_str("[R3] SYS_EXIT called\n"); }
    if let Some(proc) = process::current_process() {
        proc.exit_code = status as i32;
        // [H2-DIAG] Miga de pan: en qué fd del bucle de cierre se atasca el
        // exit-deadlock (ninja tras el link de Qt6). Rare-path: sólo al morir.
        let pid_dbg = proc.pid;
        for i in 0..process::MAX_FDS {
            let hay = process::fd_table(proc)[i].is_some();
            // [2.1.1] Miga de diagnóstico sólo con trazas activas (T-023): son
            // ~35 KB por pasada de test_posix y, con KVM, una salida por byte.
            if hay && serial::trace_enabled() {
                serial::write_str("[EXIT-FD] pid=");
                serial::write_usize(pid_dbg as usize);
                serial::write_str(" fd=");
                serial::write_usize(i);
                serial::write_str(" tipo=");
                match process::fd_table(proc)[i].as_ref().map(|e| &e.fd_type) {
                    Some(process::FdType::PipeRead(_)) => serial::write_str("pipeR"),
                    Some(process::FdType::PipeWrite(_)) => serial::write_str("pipeW"),
                    Some(process::FdType::Socket(_)) => serial::write_str("sock"),
                    Some(process::FdType::SocketPairEnd { .. }) => serial::write_str("sockpair"),
                    Some(process::FdType::Device(_)) => serial::write_str("dev"),
                    Some(process::FdType::EventFd(_)) => serial::write_str("eventfd"),
                    Some(process::FdType::Epoll(_)) => serial::write_str("epoll"),
                    Some(process::FdType::TimerFd(_)) => serial::write_str("timerfd"),
                    Some(process::FdType::SignalFd(_)) => serial::write_str("signalfd"),
                    Some(process::FdType::PtyMaster(_)) => serial::write_str("ptyM"),
                    Some(process::FdType::PtySlave(_)) => serial::write_str("ptyS"),
                    Some(process::FdType::Mq(_)) => serial::write_str("mq"),
                    Some(process::FdType::Fanotify(_)) => serial::write_str("fanotify"),
                    Some(process::FdType::Inotify(_)) => serial::write_str("inotify"),
                    Some(_) => serial::write_str("otro"),
                    None => {}
                }
                serial::write_str("\n");
            }
            process::fd_close(proc, i);
        }
        cerrojos::soltar_dueno(if proc.is_thread { proc.tgid } else { proc.pid });
        if serial::trace_enabled() {
            serial::write_str("[EXIT-FD] bucle de cierre completado pid=");
            serial::write_usize(pid_dbg as usize);
            serial::write_str("\n");
        }
    }
    exit_via_trampoline()
}

/// [T-005] `CLONE_CHILD_CLEARTID`/`set_tid_address`: al morir un hilo el núcleo
/// escribe 0 en `clear_child_tid` y despierta un esperador de ese futex. Es
/// exactamente lo que espera `pthread_join` (musl: `__wait(&t->tid)`;
/// glibc: `futex(&pd->tid)`). Se hace con el espacio de direcciones aún vivo.
fn limpiar_tid_y_despertar(proc: &mut process::Process) {
    // [2.2.0] Como `mm_release` de Linux: primero la lista robusta, después el tid.
    robusta::al_morir(proc);
    let dir = proc.clear_child_tid as usize;
    proc.clear_child_tid = 0;
    if dir != 0 && (dir % 4) == 0 && verify_user_buffer(dir, 4) {
        let _ = paging::copy_to_user(dir, &0u32.to_le_bytes());
        // Como `mm_release`: despertar compartido (vale también si el tid vive
        // en memoria compartida con otro proceso).
        let (kc, ku) = futex::clave(proc.cr3, dir, false);
        let n = futex::despertar(kc, ku, 1, !0);
        { let _linea = crate::drivers::serial::process_line_block(); // [2.2.0] una sola linea; process_traces
            serial::write_str("[T-005] hilo tid=");
            serial::write_usize(proc.pid as usize);
            serial::write_str(" termina: *tid=0 y futex despertado (");
            serial::write_usize(n as usize);
            serial::write_str(")\n");
        }
    }
    futex::retirar(proc.pid);
}

/// [T-005] `exit(2)`: termina sólo el hilo llamador. En un proceso sin hilos
/// equivale a `exit_group`. Si lo llama el líder con hilos vivos, el líder
/// queda dormido (`leader_exited`) y el proceso acaba con el último hilo.
pub(super) fn sys_exit_hilo(status: usize, _current_rsp: u64) -> SyscallResult {
    // SAFETY: `current_raw` solo busca, sin cerrojo, la ranura del pid de esta CPU (ver su
    // comentario); el puntero se comprueba contra null antes de usarlo.
    let cur = unsafe { process::current_raw() };
    if cur.is_null() { sys_exit(status); }
    // SAFETY: `cur` no es null (si lo fuera, `sys_exit` de arriba no vuelve) y es la ranura
    // del proceso en curso de esta CPU (ver `current_raw`).
    let (es_hilo, pid, tgid) = unsafe { ((*cur).is_thread, (*cur).pid, (*cur).tgid) };
    if !es_hilo {
        let vivos = process::has_live_threads(pid);
        { let _linea = crate::drivers::serial::bloque(); // [2.2.0] una sola linea en la serie
            serial::write_str("[T-005] exit(2) del lider pid=");
            serial::write_usize(pid as usize);
            serial::write_str(if vivos { " con hilos vivos\n" } else { " sin hilos vivos\n" });
        }
        if !vivos { sys_exit(status); }
        // Líder con hilos vivos: se duerme para siempre; el último hilo lo cierra.
        // SAFETY: `cur` no es null (comprobado arriba) y es la ranura del proceso en curso de esta
        // CPU, que nadie más mueve ni libera mientras corre (ver `current_raw`); solo se tocan sus
        // campos.
        // `&mut *cur` es exclusivo: ningún otro camino guarda referencias a la ranura en curso.
        unsafe {
            limpiar_tid_y_despertar(&mut *cur);
            (*cur).exit_code = status as i32;
            (*cur).leader_exited = true;
            (*cur).interruptible_wait = crate::process::WAIT_NONE; // [T-190] espera interna: ninguna señal la toca
            (*cur).state = process::ProcessState::Blocked;
            (*cur).sleep_until = 0;
        }
        { let _linea = crate::drivers::serial::bloque(); // [2.2.0] una sola linea en la serie
            serial::write_str("[T-005] lider pid=");
            serial::write_usize(pid as usize);
            serial::write_str(" salio con hilos vivos: espera al ultimo\n");
        }
        // No guardar el frame de la syscall para reanudarlo directamente en
        // Ring 3: el líder YA salió y jamás debe ejecutar la instrucción que
        // sigue a exit(2). La espera es expropiable en Ring 0; si otro proceso
        // se ejecuta, el líder reanuda aquí y termina desde su propio contexto.
        loop {
            process::wait_hlt_preemptible();
            crate::net::poll();
            wake_sleepers();
            // SAFETY: `cur` no es null (comprobado arriba) y es la ranura del proceso en curso de esta
            // CPU, que nadie más mueve ni libera mientras corre (ver `current_raw`); solo se tocan sus
            // campos.
            // Otra CPU puede marcar `sig_pending` o despertarlo a la vez (por eso se relee en cada
            // vuelta); es el mismo trato que da `poner_listo`.
            let (sigkill, code) = unsafe { ((*cur).sig_pending & (1u64 << process::signals::SIGKILL as u64) != 0, (*cur).exit_code) };
            if sigkill {
                // La misma resolución que en la entrega normal distingue el
                // cierre interno del SIGKILL externo y mata el grupo si toca.
                let code = process::signals::prepare_signal_termination(process::signals::SIGKILL, pid);
                sys_exit(code as usize);
            }
            if !process::has_live_threads(pid) {
                // El último hilo salió: terminar en el núcleo, no en Ring 3.
                sys_exit(code as usize);
            }
        }
    }
    // Hilo secundario.
    let ultimo = process::group_threads(tgid, pid) == 0;
    // SAFETY: `cur` no es null (`sys_exit` arriba no vuelve) y es la ranura del hilo en curso
    // de esta CPU (ver `current_raw`); `&mut *cur` es exclusivo mientras corre.
    unsafe { limpiar_tid_y_despertar(&mut *cur); }
    { let _linea = crate::drivers::serial::process_line_block(); // [2.2.0] una sola linea; process_traces
        serial::write_str("[T-005] exit del hilo tid=");
        serial::write_usize(pid as usize);
        serial::write_str(" (tgid ");
        serial::write_usize(tgid as usize);
        serial::write_str(")\n");
    }
    if ultimo {
        let code = process::with_process(tgid, |l| if l.leader_exited { Some(l.exit_code) } else { None }).flatten();
        if let Some(code) = code { process::request_leader_close(tgid, code, 0); }
    }
    exit_via_trampoline()
}

/// [T-005] `exit_group(2)`: mata a todos los demás hilos del grupo y termina.
pub(super) fn sys_exit_group(status: usize) -> ! {
    // SAFETY: `current_raw` solo busca, sin cerrojo, la ranura del pid de esta CPU (ver su
    // comentario); el puntero se comprueba contra null antes de usarlo.
    let cur = unsafe { process::current_raw() };
    if !cur.is_null() {
        // SAFETY: `cur` no es null (comprobado arriba) y es la ranura del proceso en curso de esta
        // CPU, que nadie más mueve ni libera mientras corre (ver `current_raw`); solo se tocan sus
        // campos.
        let (pid, tgid, es_hilo) = unsafe { ((*cur).pid, (*cur).tgid, (*cur).is_thread) };
        let grupo = if es_hilo { tgid } else { pid };
        let mut tids = [0u64; 64];
        let n = process::group_tids(grupo, pid, &mut tids);
        for &t in tids.iter().take(n) {
            // [2.2.0] Un hilo que no está en CPU muere sin volver a ejecutarse:
            // su lista robusta se recorre aquí (mismo espacio de direcciones).
            robusta::al_morir_hilo(t);
            process::terminate_group_thread(t, status as i32); // [E3d]
        }
        if n > 0 {
            { let _linea = crate::drivers::serial::bloque(); // [2.2.0] una sola linea en la serie
                serial::write_str("[T-005] exit_group: ");
                serial::write_usize(n);
                serial::write_str(" hilos terminados junto al llamador\n");
            }
        }
        if es_hilo {
            // El llamador es un hilo secundario: el proceso termina con su código.
            // SAFETY: `cur` no es null (dentro del `if`) y es la ranura del hilo en curso de esta
            // CPU (ver `current_raw`); `&mut *cur` es exclusivo mientras corre.
            unsafe { limpiar_tid_y_despertar(&mut *cur); }
            // Preserve normal exit status; leader performs its own handoff.
            process::request_leader_close(tgid, status as i32, 0);
            exit_via_trampoline()
        }
    }
    sys_exit(status)
}
