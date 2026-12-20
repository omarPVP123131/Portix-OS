//! Control de trabajos: detener, continuar, ceder la CPU y buscar hijos esperables.
//!
//! Separado de `process/mod.rs` en T-261, sin cambiar lo que hace.

use super::*;

/// [85ª, defecto 22] El proceso en curso acaba de quedar `Stopped` (parada de
/// `execve`, breakpoint, SIGTSTP) y NO puede volver a Ring 3. Cede la CPU si
/// hay alguien listo (devuelve su `kernel_rsp`); si no, espera en `hlt` con el
/// cerrojo grande suelto hasta que el trazador/SIGCONT lo saque de `Stopped`
/// y devuelve 0 (continuar con el frame actual). Mientras espera conserva
/// `en_cpu`, así que ninguna otra CPU puede reanudarlo por su cuenta.
/// Antes, en un AP sin nadie listo, `switch_away()` devolvía 0 y el hijo
/// trazado seguía ejecutando como si nada (dbg: "no se detuvo en el breakpoint");
/// y en el #BP el AP se iba a `halt_loop` (cli;hlt) para siempre.
pub fn esperar_mientras_detenido() -> u64 {
    let d_cgn = crate::arch::bkl::soltar_todo();
    loop {
        let next = switch_away();
        if next != 0 { return next; }
        if !current_is_stopped() { break; }
        unsafe { core::arch::asm!("sti; hlt; cli", options(nomem, nostack)); }
        if !current_is_stopped() { break; }
    }
    crate::arch::bkl::retomar(d_cgn);
    unsafe { let cur = current_raw(); if !cur.is_null() && (*cur).state == ProcessState::Ready { (*cur).state = ProcessState::Running; } }
    // [2.2.0] Si se reanuda aquí mismo (un AP sin nadie más listo: no hubo
    // cambio de contexto ni `preparar_cpu_para`), los watchpoints que el
    // trazador armó desde otra CPU mientras estaba detenido sólo están en el
    // `Process`: hay que cargarlos en los DR de esta CPU. Sin esto la sesión de
    // `dbg --buftest` no veía ninguna parada cuando el hijo caía en un AP.
    unsafe { let cur = current_raw(); if !cur.is_null() { crate::arch::debug_regs::apply_for(&*cur); } }
    0
}

/// ¿El proceso en curso quedó `Stopped` (señal de parada o trazador)?
pub fn current_is_stopped() -> bool {
    unsafe { let cur = current_raw(); !cur.is_null() && (*cur).state == ProcessState::Stopped }
}

/// Detiene un proceso para su trazador: estado `Stopped`, señal de la parada
/// registrada y despertar del trazador si estaba esperando en `waitpid`.
pub fn stop_for_tracer(pid: u64, signum: u8, addr: u64) -> bool {
    let mut ptab = PROCESS_TABLE.lock();
    let mut idx: Option<usize> = None;
    for (i, p) in ptab.processes.iter().enumerate() {
        unsafe {
            let proc = &*p.as_ptr();
            if proc.pid == pid && proc.state != ProcessState::Dead {
                idx = Some(i);
                break;
            }
        }
    }
    let Some(i) = idx else { return false };
    let es_actual = crate::arch::percpu::pid_actual() == pid;
    let (interesado, es_hijo) = unsafe {
        let proc = &mut *ptab.processes[i].as_mut_ptr();
        proc.state = ProcessState::Stopped;
        proc.stop_signal = signum;
        proc.stop_reported = false;
        proc.stop_addr = addr;
        proc.ptrace_singlestep = false;
        // [FIX] El evento de depuración llega mientras el proceso está EN EL
        // CPU: su frame vivo es el que yace en el tope de su kernel stack
        // (los stubs de ISR/syscall lo construyen siempre ahí). Hay que
        // registrarlo como `kernel_rsp` para que, al reanudar, el cambio de
        // contexto restaure ESTE frame y no uno antiguo (p. ej. el heredado
        // del fork). Sin esta línea el proceso reanudaba en el contexto
        // equivocado: el hijo trazado volvía al `waitpid` de su padre.
        if es_actual {
            let top = proc.kernel_stack_top as u64;
            if top >= crate::process::signals::KERNEL_FRAME_SIZE as u64 {
                proc.kernel_rsp = top - crate::process::signals::KERNEL_FRAME_SIZE as u64;
            }
        }
        // El trazador (o el padre, si no hay trazador designado) deja de estar
        // bloqueado: tiene una parada que recoger con `waitpid`.
        let interesado = if proc.ptrace_traced && proc.ptrace_tracer != 0 {
            proc.ptrace_tracer
        } else {
            proc.ppid
        };
        (interesado, proc.ppid)
    };
    let _ = es_hijo;
    for p in ptab.processes.iter_mut() {
        unsafe {
            let qq = p.as_mut_ptr();
            if (*qq).pid == interesado && (*qq).state == ProcessState::Blocked {
                (*qq).state = ProcessState::Ready;
            }
        }
    }
    true
}

/// Reanuda un proceso detenido. Con `singlestep` activa la bandera TF del
/// frame guardado, de modo que la ejecución se detenga tras UNA instrucción.
pub fn cont_process(pid: u64, singlestep: bool) -> bool {
    let mut ptab = PROCESS_TABLE.lock();
    let mut encontrado = false;
    for p in ptab.processes.iter_mut() {
        unsafe {
            let proc = &mut *p.as_mut_ptr();
            if proc.pid == pid && proc.state != ProcessState::Dead {
                if proc.state == ProcessState::Stopped {
                    proc.state = ProcessState::Ready;
                }
                proc.stop_signal = 0;
                proc.stop_reported = true;
                proc.stop_addr = 0;
                proc.ptrace_singlestep = singlestep;
                encontrado = true;
                break;
            }
        }
    }
    drop(ptab);
    if !encontrado {
        return false;
    }
    // TF se escribe en el frame que el `iretq` restaurará (bandera de paso a
    // paso del procesador), no en la copia de registros del kernel.
    if let Some(base) = saved_frame_of(pid) {
        unsafe {
            let slot = (base + crate::process::signals::FRAME_RFLAGS as u64) as *mut u64;
            let rf = core::ptr::read_unaligned(slot);
            core::ptr::write_unaligned(slot, if singlestep { rf | 0x100 } else { rf & !0x100u64 });
        }
    }
    true
}

/// Frame de excepción guardado de un proceso: los stubs de ISR construyen
/// siempre el frame inmediatamente por debajo de `kernel_stack_top`, esté el
/// proceso en el CPU o suspendido.
pub fn saved_frame_of(pid: u64) -> Option<u64> {
    let ptab = PROCESS_TABLE.lock();
    for p in &ptab.processes {
        unsafe {
            let proc = &*p.as_ptr();
            if proc.pid == pid && proc.state != ProcessState::Dead {
                let top = proc.kernel_stack_top as u64;
                if top < crate::process::signals::KERNEL_FRAME_SIZE as u64 {
                    return None;
                }
                return Some(top - crate::process::signals::KERNEL_FRAME_SIZE as u64);
            }
        }
    }
    None
}

/// Salta a otro proceso listo y devuelve su `kernel_rsp` para que el stub de
/// interrupción haga el cambio de contexto (mismo contrato que
/// `schedule_tick`: 0 = continuar el proceso actual).
pub fn switch_away() -> u64 {
    unsafe {
        // [T-015/28 huérfanos] Identidad estricta (ver `current_estricto`): el
        // fallback de `current_raw` podía des-promover y "liberar" un proceso
        // ajeno si el lookup por pid fallaba.
        let cur = crate::process::scheduler::current_estricto();
        let next = pick_next_ready();
        if next.is_null() {
            return 0;
        }
        // [FIX] El cambio de contexto debe ser COMPLETO: no basta con devolver
        // el kernel_rsp del entrante. Si no se actualiza CURRENT_PID, el kernel
        // sigue creyendo que corre el proceso recién detenido y atribuye a ése
        // los syscalls del siguiente (se veía como "caller=3" ejecutando el
        // `waitpid` del padre). También hay que conmutar TSS.RSP0, CR3 y
        // FS_BASE (TLS), igual que el planificador.
        crate::process::scheduler::avisar_si_doble((*next).pid, "switch_away");
        { let _linea = crate::drivers::serial::process_line_block(); // [2.2.0] una sola linea; process_traces
            serial::write_str("SCHED[");
            serial::write_usize(crate::arch::percpu::indice_actual());
            serial::write_str("]: switch_away -> PID ");
            serial::write_usize((*next).pid as usize);
            serial::write_str("\n");
        }
        (*next).state = ProcessState::Running;
        (*next).ticks_used = 0;
        if !cur.is_null() {
            // Park the outgoing process at its syscall entry frame, which the
            // ISR/syscall stubs always build at top - KERNEL_FRAME_SIZE (that
            // is exactly what setup_kernel_stack initializes kernel_rsp to).
            // Its kernel_rsp may still hold a deep continuation address saved
            // by a kernel-mode preemption; once that continuation finishes the
            // region is reused by later syscalls (argv staging, locals), and
            // resuming from it executes unrelated data as a register frame.
            // That was the orphan factory (T-015/28): a claimed process
            // "resumed" into garbage and left Running with en_cpu set while no
            // CPU was executing it. The entry frame holds the syscall result
            // the stub stored in its RAX slot, so a later resume returns to
            // user space (or restarts the syscall) exactly as intended.
            let top = (*cur).kernel_stack_top as u64;
            if top >= crate::process::signals::KERNEL_FRAME_SIZE as u64 {
                (*cur).kernel_rsp = top - crate::process::signals::KERNEL_FRAME_SIZE as u64;
            }
            crate::process::scheduler::diferir_liberacion(cur);
        } // [E3d]
        (*next).en_cpu = crate::arch::percpu::indice_actual() as u8;
        set_tss_rsp0((*next).kernel_stack_top as u64);
        crate::arch::percpu::fijar_pid_actual((*next).pid);
        crate::arch::debug_regs::apply_for(&*next);
        crate::arch::fpu::entrar(next);

        let current_cr3 = crate::mem::paging::read_cr3();
        if (*next).cr3 != current_cr3 {
            crate::mem::paging::write_cr3((*next).cr3);
        }

        if !cur.is_null() {
            // Guardar TLS del saliente y restaurar el del entrante.
            let low: u32;
            let high: u32;
            core::arch::asm!("rdmsr", in("ecx") 0xC0000100u32, out("eax") low, out("edx") high,
                             options(nostack, preserves_flags));
            (*cur).fs_base = ((high as u64) << 32) | (low as u64);
            if (*cur).fs_base != (*next).fs_base {
                let n_low = (*next).fs_base as u32;
                let n_high = ((*next).fs_base >> 32) as u32;
                core::arch::asm!("wrmsr", in("ecx") 0xC0000100u32, in("eax") n_low, in("edx") n_high,
                                 options(nostack, preserves_flags));
            }
        }
        (*next).kernel_rsp
    }
}

/// Parada disponible para `waitpid`. Devuelve `(pid, status, es_parada)`:
///   * un hijo zombie (salida)  -> status = código de salida,  es_parada = false
///   * un proceso detenido      -> status = (señal << 8) | 0x7f, es_parada = true
///
/// Una parada se reporta si el llamador ES el trazador designado del proceso
/// (comportamiento de `ptrace`: el trazador siempre observa las paradas) o si
/// pidió explícitamente `WUNTRACED`.
pub fn find_waitable(
    parent_pid: u64, target_pid: i64, caller_pgid: u64, want_stops: bool,
) -> (bool, Option<(u64, i32, bool)>) {
    let ptab = PROCESS_TABLE.lock();
    find_waitable_guardado(&ptab, parent_pid, target_pid, caller_pgid, want_stops)
}

/// [FIX EXIT-DEADLOCK-2] Variante con la tabla YA tomada: `sys_waitpid` la usa
/// para re-escanear y bloquearse de forma atómica (sin la ventana de lost
/// wakeup entre el escaneo y el `Blocked`).
pub fn find_waitable_guardado(
    ptab: &ProcessTable,
    parent_pid: u64, target_pid: i64, caller_pgid: u64, want_stops: bool,
) -> (bool, Option<(u64, i32, bool)>) {
    let mut has_children = false;
    for p in ptab.processes.iter() {
        unsafe {
            let proc = &mut *(p.as_ptr() as *mut Process);
            if proc.state == ProcessState::Dead { continue; }
            let es_hijo = proc.ppid == parent_pid;
            let es_trazado_por_mi = proc.ptrace_traced && proc.ptrace_tracer == parent_pid;
            if !es_hijo && !es_trazado_por_mi { continue; }
            let matches = if target_pid == -1 {
                true
            } else if target_pid == 0 {
                proc.pgid == caller_pgid
            } else if target_pid < -1 {
                proc.pgid == (-target_pid) as u64
            } else {
                target_pid as u64 == proc.pid
            };
            if !matches { continue; }
            has_children = true;
            if proc.state == ProcessState::Zombie {
                return (true, Some((proc.pid, proc.wait_status(), false)));
            }
            if proc.state == ProcessState::Stopped && !proc.stop_reported
                && (want_stops || es_trazado_por_mi)
            {
                let sig = if proc.stop_signal == 0 { 5u8 } else { proc.stop_signal };
                proc.stop_reported = true;
                let status = ((sig as i32) << 8) | 0x7f;
                return (true, Some((proc.pid, status, true)));
            }
        }
    }
    (has_children, None)
}

/// Carácter de estado de un PID (diagnóstico).
pub fn get_state_char(pid: u64) -> char {
    let ptab = PROCESS_TABLE.lock();
    for p in &ptab.processes {
        unsafe {
            let proc = &*p.as_ptr();
            if proc.pid == pid {
                return match proc.state {
                    ProcessState::Dead => 'X',
                    ProcessState::Ready => 'R',
                    ProcessState::Running => 'A',
                    ProcessState::Blocked => 'B',
                    ProcessState::Zombie => 'Z',
                    ProcessState::Stopped => 'T',
                };
            }
        }
    }
    '?'
}

/// [CICLO v6.x] El trazador ha realizado al menos una operación real de
/// depuración sobre este proceso (no basta con `PTRACE_TRACEME`).
/// [T-159, RFC-0025] ¿El proceso `pid` es del grupo `tgid` o desciende de él?
/// Sube por `ppid` hasta encontrar un proceso del grupo (verdadero) o quedarse
/// sin padre (falso). Como `task_is_descendant` de Yama: cuenta la igualdad y
/// compara grupos, no hilos. El recorrido está acotado por el tamaño de la tabla.
pub fn desciende_de(pid: u64, tgid: u64) -> bool {
    let ptab = PROCESS_TABLE.lock();
    let buscar = |pid: u64| -> Option<(u64, u64)> {
        for p in &ptab.processes {
            let proc = unsafe { &*p.as_ptr() };
            if proc.pid == pid && proc.state != ProcessState::Dead {
                return Some((proc.tgid, proc.ppid));
            }
        }
        None
    };
    let mut actual = pid;
    for _ in 0..=MAX_PROCS {
        let Some((g, padre)) = buscar(actual) else { return false };
        if g == tgid { return true; }
        if padre == 0 || padre == actual { return false; }
        actual = padre;
    }
    false
}

pub fn mark_tracer_engaged(pid: u64) {
    let ptab = PROCESS_TABLE.lock();
    for p in &ptab.processes {
        unsafe {
            let proc = &mut *(p.as_ptr() as *mut Process);
            if proc.pid == pid && proc.state != ProcessState::Dead {
                proc.ptrace_engaged = true;
                return;
            }
        }
    }
}
