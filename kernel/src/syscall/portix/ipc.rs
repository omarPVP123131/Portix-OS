//! Mensajes entre procesos de Portix: `send` y `recv`.
//!
//! Separado de `syscall/mod.rs` sin cambios en el código (T-076).

use super::*;

// ── SYS_SEND ───────────────────────────────────────────────────────────────

pub(in crate::syscall) fn sys_send(dst_pid: u64, msg_type: u64, data_ptr: u64, data_len: u64) -> i64 {
    let src_pid = match process::current_process() {
        Some(p) => p.pid,
        None => return -3,
    };
    // [T-173, RFC-0025] La regla de kill: sin root, solo a procesos propios
    // (EPERM y no se encola nada). Antes cualquiera encolaba a cualquiera.
    if let Err(e) = crate::process::signals::check_ipc_send(dst_pid) {
        return e;
    }

    let len = (data_len as usize).min(crate::ipc::IPC_DATA_SIZE);
    let mut kbuf = [0u8; crate::ipc::IPC_DATA_SIZE];
    if len > 0 {
        if paging::copy_from_user(&mut kbuf[..len], data_ptr as usize, len).is_err() {
            return -14;
        }
    }

    crate::ipc::send(src_pid, dst_pid, msg_type, &kbuf[..len])
}

// ── SYS_RECV ───────────────────────────────────────────────────────────────

pub(in crate::syscall) fn sys_recv(buf: usize, len: usize, options: u32, current_rsp: u64) -> (i64, u64) {
    if !verify_user_buffer(buf, len) {
        serial::write_str("[SYSCALL] sys_recv: invalid user buffer\n");
        return (-14, 0);
    }
    let pid = match process::current_process() {
        Some(p) => p.pid,
        None => {
            serial::write_str("[SYSCALL] sys_recv: no current process\n");
            return (-3, 0);
        }
    };

    let mut kbuf = [0u8; 64];
    let res = crate::ipc::recv(pid, &mut kbuf);
    match res {
        0 => {
            let copy_len = len.min(64);
            if paging::copy_to_user(buf, &kbuf[..copy_len]).is_err() {
                return (-14, 0);
            }
            (copy_len as i64, 0)
        }
        1 => {
            // IPC_NOWAIT (bit 0 = 1): return 0 immediately without blocking
            if (options & 1) != 0 {
                return (0, 0);
            }
            // [T-190, RFC-0025] Con una señal entregable pendiente no se duerme:
            // vuelve sin mensaje (0) y la señal se entrega al salir (SIGKILL lo
            // termina; un manejador corre). Es lo que ve un receptor al que una
            // señal despertó y que vuelve a llamar antes del siguiente tick.
            if process::signals::signal_interrupts() {
                return (0, 0);
            }
            if let Some(proc) = process::current_process() {
                proc.state = process::ProcessState::Blocked;
                // [T-008] Red de seguridad como en las tuberías: wakeup a un
                // tick vista. Si el flip a Ready de `ipc::send` se perdiera
                // (carrera con este bloqueo en SMP), el barrido de vencidos
                // despierta al receptor solo y reintenta el recv, en vez de
                // dormirlo para siempre con sleep_until=0 (el netdrv dejaba
                // de atender doorbells y la red moría en silencio).
                proc.sleep_until = crate::time::pit::ticks() + 1;
                proc.interruptible_wait = crate::process::WAIT_SIGNAL; // [T-190] una señal lo despierta
            }
            // [T-008] Carrera: entre el `signal_interrupts()` de arriba y el
            // `Blocked` puede llegar una señal (SIGKILL): el wakeup en
            // `raise_for_pid_res` ve `state==Running` y no despierta, dejando
            // al proceso Blocked con la señal pendiente hasta el siguiente tick
            // del scheduler (>60s). Re-chequeo: si ya hay una señal entregable,
            // no bloqueo y la entrego al salir (como el re-chequeo de IPC).
            if process::signals::signal_interrupts() {
                if let Some(proc) = process::current_process() {
                    proc.state = process::ProcessState::Running;
                    proc.interruptible_wait = crate::process::WAIT_NONE;
                }
                return (0, 0);
            }
            // [T-186] El tick de otra CPU puede haber entregado un aviso de
            // IRQ entre el `recv` de arriba y el `Blocked` (sin despertar a
            // nadie, porque aún no estaba bloqueado): se mira otra vez.
            if crate::ipc::recv(pid, &mut kbuf) == 0 {
                if let Some(proc) = process::current_process() {
                    proc.state = process::ProcessState::Running;
                    proc.interruptible_wait = crate::process::WAIT_NONE;
                }
                let copy_len = len.min(64);
                if paging::copy_to_user(buf, &kbuf[..copy_len]).is_err() {
                    return (-14, 0);
                }
                return (copy_len as i64, 0);
            }
            let cs = saved_cs_from_rsp(current_rsp);
            let owner_cr3 = paging::read_cr3();
            let new_rsp = process::schedule_from_syscall(current_rsp, cs);
            if new_rsp != 0 {
                // [T-190] Al despertar se REPITE la llamada (como `waitpid`): con
                // el mensaje ya en el buzón lo devuelve; con una señal, la
                // comprobación de arriba vuelve sin mensaje y la señal se entrega
                // antes de que el programa vea el retorno. Antes volvía 0 al
                // despertar y la señal esperaba al siguiente tick.
                let restart = rewind_syscall_entry(current_rsp, owner_cr3);
                return (if restart { SYSCALL_RESTART } else { 0 }, new_rsp);
            }
            resume_current_running();
            (0, 0)
        }
        _ => (-22, 0),
    }
}
