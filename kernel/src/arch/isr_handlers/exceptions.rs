//! Excepciones desde ring 3: señales, trampas de depuración y recuperación.
//!
//! Separado de `arch/isr_handlers.rs` sin cambios en el código (T-262).

use super::*;

/// Check if the most recent exception came from ring 3.
/// The value is set by the ISR macros in isr.asm before calling the Rust handler.
pub(super) fn is_from_ring3() -> bool {
    let user_cs = (crate::arch::idt::USER_CS as u64) | 3;
    crate::arch::percpu::exception_cs_actual() == user_cs
}

// ─────────────────────────────────────────────────────────────────────────────
//  [Señales] Entrega de SIGSEGV / SIGFPE desde excepciones de CPU
// ─────────────────────────────────────────────────────────────────────────────
/// Reencauza el contexto de Ring 3 hacia el manejador de señales registrado
/// (si existe). Devuelve `true` si el proceso dispone de manejador de usuario
/// y el frame fue modificado: en ese caso el stub de excepción debe reanudar
/// con `iretq` (retorno 0) y el flujo del proceso continuará en el manejador.
pub(super) fn deliver_signal_from_exception(sig: u32, reason: &str, fallo: crate::process::signals::FaultInfo) -> bool {
    if !is_from_ring3() {
        return false;
    }
    let f = frame();
    if f.valid == 0 {
        return false;
    }
    let handled = crate::process::signals::deliver_from_exception(
        sig,
        f.rip,       // RIP de la instrucción que provocó el fallo
        f.rsp,       // RSP de usuario en el momento del fallo
        f.rflags,
        f.rax, f.rbx, f.rcx, f.rdx, f.rsi, f.rdi,
        f.r8, f.r9, f.r10, f.r11, f.r12, f.r13, f.r14, f.r15, f.rbp,
        fallo,
    );
    if handled {
        // [T-020] Contador por proceso; a partir de la 4ª entrega se calla.
        let (pid, n) = match crate::process::current_process() {
            Some(p) => { p.exception_signals = p.exception_signals.saturating_add(1); (p.pid, p.exception_signals) }
            None => (0, 1),
        };
        // [T-027] Antes se callaba a partir de la 4ª entrega. Con la JVM, el
        // ruido de NPE de la sonda gasta ese presupuesto y el fallo FATAL
        // (el que mata el proceso) llegaba sin EC/CR2/PTE: no se podía
        // atribuir. Ahora se emite SIEMPRE que el fallo no sea el chequeo
        // implícito de nulo de la JVM (CR2=0, miles por sonda); de ese sólo
        // las primeras entregas y una de cada 512. Así el fallo que importa
        // queda en el registro con su EC/CR2/PTE exactos.
        let ruido_nulo = fallo.addr == 0 && fallo.trapno == 14;
        if ruido_nulo && n > 4 && (n % 512) != 0 { return handled; }
        crate::drivers::serial::write_str("[SIG#");
        crate::drivers::serial::write_usize(n as usize);
        crate::drivers::serial::write_str("] ");
        crate::drivers::serial::write_str(crate::process::signals::signal_name(sig));
        crate::drivers::serial::write_str(" entregado a manejador de usuario PID=");
        crate::drivers::serial::write_usize(pid as usize);
        crate::drivers::serial::write_str(" (");
        crate::drivers::serial::write_str(reason);
        crate::drivers::serial::write_str(") RIP=");
        crate::drivers::serial::write_hex(f.rip as usize);
        // [T-020] Con la línea `[EXCEPTION]` silenciada, la dirección del fallo
        // y el código de error viajan aquí (diagnóstico de los hs_err de la JVM).
        crate::drivers::serial::write_str(" CR2=");
        crate::drivers::serial::write_hex(fallo.addr as usize);
        crate::drivers::serial::write_str(" EC=");
        crate::drivers::serial::write_hex(fallo.err as usize);
        if fallo.trapno == 14 {
            // Estado de la PTE de la dirección fallida (0 = sin tabla hoja / página grande).
            crate::drivers::serial::write_str(" PTE=");
            crate::drivers::serial::write_hex(crate::mem::paging::pte_cruda(crate::mem::paging::read_cr3(), fallo.addr as usize).unwrap_or(0) as usize);
        }
        crate::drivers::serial::write_str("\n");
    }
    handled
}

/// Atiende el trampolín de retorno de manejador de señales: cuando el
/// manejador de usuario ejecuta `ret`, el programa salta a
/// `SIGRETURN_TRAMPOLINE`, dirección deliberadamente no mapeada. El #PF
/// resultante se traduce aquí en `rt_sigreturn`.
pub(super) fn try_sigreturn_trampoline(cr2: u64) -> bool {
    if cr2 != crate::process::signals::SIGRETURN_TRAMPOLINE || !is_from_ring3() {
        return false;
    }
    let f = frame();
    // Tras `ret` el puntero de pila apunta al inicio del SigFrame.
    match crate::process::signals::sigreturn_restore(f.rsp) {
        Ok(()) => {
            crate::process::signals::note_trap_sigreturn();
            { let _linea = crate::drivers::serial::bloque(); // [2.2.0] una sola linea en la serie
                crate::drivers::serial::write_str("[SIG] rt_sigreturn via trampolin: contexto de usuario restaurado (RIP=");
                crate::drivers::serial::write_hex(f.rip as usize);
                crate::drivers::serial::write_str(")\n");
            }
            true
        }
        Err(_) => false,
    }
}

// ─────────────────────────────────────────────────────────────────────────────
//  [CICLO v6.x] #DB (registros de depuración) y #BP (INT3 del depurador)
// ─────────────────────────────────────────────────────────────────────────────
/// Trampa de depuración. `ajustar_rip` se usa para el `INT3`, cuya semántica
/// exige que el proceso reanude *después* del byte 0xCC (el depurador de Ring 3
/// no dispone de `ucontext` para corregir el RIP por sí mismo).
///
/// Devuelve 0 si el proceso reanuda con el frame modificado, o el nuevo RSP del
/// siguiente proceso si la señal no tenía manejador (acción por defecto).
fn handle_debug_trap(reason: &str, ajustar_rip: bool) -> u64 {
    // Lectura y limpieza del estado del #DB: obligatorio antes de reanudar.
    let dr6 = crate::arch::debug_regs::clear_dr6();

    if !is_from_ring3() {
        // #DB en Ring 0 (p. ej. el kernel toca una dirección vigilada de otro
        // proceso): se ignora y se reanuda la instrucción siguiente del kernel.
        crate::drivers::serial::write_str("[DBG] #DB en Ring 0 ignorado (DR6=");
        crate::drivers::serial::write_hex(dr6 as usize);
        crate::drivers::serial::write_str(")\n");
        return 0;
    }

    let f = frame();
    if f.valid == 0 { return 0; }

    // Si el origen es un trap de paso a paso (TF) se limpia la bandera en el
    // contexto que va a reanudarse, o el proceso volvería a trap infinitamente.
    if f.rflags & 0x100 != 0 {
        if let Some(base) = crate::process::signals::current_saved_frame() {
            unsafe {
                let slot = (base + crate::process::signals::FRAME_RFLAGS as u64) as *mut u64;
                let rf = core::ptr::read_unaligned(slot) & !0x100u64;
                core::ptr::write_unaligned(slot, rf);
            }
        }
    }

    // [CICLO v6.x] Auto-continúo de un punto de parada condicional: durante la
    // instrucción "pisada" la ranura del hardware estuvo desactivada; este trap
    // es el paso de ESA instrucción, así que primero se vuelve a armar el punto
    // de parada y después se consume el evento en silencio (el trazador sigue
    // bloqueado en `waitpid`, exactamente como si el punto no hubiera existido).
    let pid_rearm = crate::process::current_pid();
    if let Some(slot) = crate::process::take_rearmed(pid_rearm) {
        crate::drivers::serial::write_str("[BPCOND] PID=");
        crate::drivers::serial::write_usize(pid_rearm as usize);
        crate::drivers::serial::write_str(" ranura ");
        crate::drivers::serial::write_usize(slot);
        crate::drivers::serial::write_str(" re-armada tras el auto-contin\u{f3}o (RIP=");
        crate::drivers::serial::write_hex(f.rip as usize);
        crate::drivers::serial::write_str(")\n");
        return 0;
    }

    let pid = crate::process::current_pid();
    // [FIX] Tras un #BP el propio procesador deja en el frame la dirección
    // SIGUIENTE al byte 0xCC, así que el RIP del frame ya es el de reanudación.
    // Sumar 1 saltaba un byte de código y desalineaba la ejecución (visible en
    // la sesión de depuración: el paso a paso avanzaba el doble de lo debido).
    let rip = f.rip;
    let _ = ajustar_rip;
    let (kind, extra) = if ajustar_rip {
        // #BP: la parada se produce justo después del byte 0xCC
        ("BREAKPOINT", crate::process::signals::SIGTRAP)
    } else if crate::arch::debug_regs::dr6_is_data_breakpoint(dr6) {
        if crate::process::bp_trap_is_execution(pid, dr6) {
            ("BREAKPOINT-HW", crate::process::signals::SIGTRAP)
        } else {
            ("WATCHPOINT", crate::process::signals::SIGTRAP)
        }
    } else {
        ("SINGLE-STEP", crate::process::signals::SIGTRAP)
    };
    crate::drivers::serial::write_str("[");
    crate::drivers::serial::write_str(kind);
    crate::drivers::serial::write_str("] PID=");
    crate::drivers::serial::write_usize(pid as usize);
    crate::drivers::serial::write_str(" RIP=");
    crate::drivers::serial::write_hex(f.rip as usize);
    if let Some(sym) = crate::system::symbols::resolve_text(pid, f.rip) {
        crate::drivers::serial::write_str(" (");
        crate::drivers::serial::write_str(&sym);
        crate::drivers::serial::write_str(")");
    }
    crate::drivers::serial::write_str(" DR6=");
    crate::drivers::serial::write_hex(dr6 as usize);
    // [FRENTE C] Atribución de la ranura: con un búfer repartido entre DR0-DR3,
    // el bit Bn de DR6 dice qué trozo del búfer fue tocado.
    if crate::arch::debug_regs::dr6_is_data_breakpoint(dr6) {
        if let Some(slot) = crate::arch::debug_regs::fired_slot(dr6) {
            crate::drivers::serial::write_str(" ranura=DR");
            crate::drivers::serial::write_usize(slot);
            let vig = crate::process::bp_trap_addr(pid, f.rip, false, dr6);
            crate::drivers::serial::write_str(" vigilada=");
            crate::drivers::serial::write_hex(vig as usize);
        }
    }
    crate::drivers::serial::write_str("\n");
    crate::process::record_dr6(pid, dr6);

    // [CICLO v6.x] Depuración interactiva: si el proceso está bajo la
    // supervisión de un trazador, el evento de depuración NO se entrega al
    // propio proceso. El objetivo queda DETENIDO conservando su contexto y el
    // trazador lo recibe con `waitpid` (WIFSTOPPED). El RIP ya corregido se
    // graba en el frame de retorno, de modo que al reanudar (`PTRACE_CONT`)
    // la ejecución continúe en la instrucción correcta.
    if crate::process::is_process_actively_traced(pid) {
        // [CICLO v6.x] Breakpoints condicionales: la condición se evalúa en el
        // KERNEL, con los registros reales del frame, y decide si el trazador
        // llega a enterarse. Si no se cumple, el objetivo continúa solo: ésa es
        // la semántica de `break ... if` de un depurador real.
        let dir_bp = crate::process::bp_trap_addr(pid, f.rip, ajustar_rip, dr6);
        if let crate::process::CondEval::False = crate::process::eval_bp_cond(pid, dir_bp, f) {
            // El objetivo debe ejecutar la instrucción que quedó detenida sin que
            // el hardware vuelva a disparar en el mismo punto: se pisa el punto
            // de parada de ejecución durante UNA instrucción (Trap Flag) y se
            // re-arma en el trap siguiente. Con puntos de parada por SOFTWARE el
            // frame ya apunta a la instrucción siguiente y basta con reanudar.
            if crate::process::bp_trap_is_execution(pid, dr6) {
                if let Some(slot) = crate::arch::debug_regs::fired_slot(dr6) {
                    crate::arch::debug_regs::disable_slot(slot);
                    crate::process::mark_rearmed(pid, slot);
                    if let Some(base) = crate::process::signals::current_saved_frame() {
                        unsafe {
                            let slot_rf = (base + crate::process::signals::FRAME_RFLAGS as u64) as *mut u64;
                            let rf = core::ptr::read_unaligned(slot_rf) | 0x100;
                            core::ptr::write_unaligned(slot_rf, rf);
                        }
                    }
                }
            }
            return 0;
        }
        if let Some(base) = crate::process::signals::current_saved_frame() {
            unsafe {
                let slot = (base + crate::process::signals::FRAME_RIP as u64) as *mut u64;
                core::ptr::write_unaligned(slot, rip);
            }
        }
        crate::process::stop_for_tracer(pid, crate::process::signals::SIGTRAP as u8, f.rip);
        crate::drivers::serial::write_str("[TRAP-STOP] PID=");
        crate::drivers::serial::write_usize(pid as usize);
        crate::drivers::serial::write_str(" motivo=");
        crate::drivers::serial::write_str(kind);
        crate::drivers::serial::write_str(" RIP=");
        crate::drivers::serial::write_hex(f.rip as usize);
        crate::drivers::serial::write_str(" -> detenido, trazador notificado\n");
        // [85ª, defecto 22] Si no hay nadie listo (el trazador corre en la otra
        // CPU) se espera a que lo reanude; antes este AP moría en `halt_loop`.
        return crate::process::wait_while_stopped();
    }

    // [CICLO v6.x] Auto-observación: el proceso pidió un paso a paso sobre sí
    // mismo. El evento ya se cumplió, así que se consume (no se entrega SIGTRAP
    // a quien no lo espera) y la ejecución continúa con normalidad.
    if !ajustar_rip && !crate::arch::debug_regs::dr6_is_data_breakpoint(dr6)
        && crate::process::consume_self_singlestep(pid)
    {
        crate::drivers::serial::write_str("[SINGLE-STEP] PID=");
        crate::drivers::serial::write_usize(pid as usize);
        crate::drivers::serial::write_str(" RIP=");
        crate::drivers::serial::write_hex(f.rip as usize);
        crate::drivers::serial::write_str(" -> paso consumido (auto-observaci\u{f3}n)\n");
        return 0;
    }

    // [CICLO v6.x] Auto-observación: el proceso pidió un paso a paso sobre sí
    // mismo. El evento ya se cumplió, así que se consume (no se entrega SIGTRAP
    // a quien no lo espera) y la ejecución continúa con normalidad.
    if !ajustar_rip && !crate::arch::debug_regs::dr6_is_data_breakpoint(dr6)
        && crate::process::consume_self_singlestep(pid)
    {
        crate::drivers::serial::write_str("[SINGLE-STEP] PID=");
        crate::drivers::serial::write_usize(pid as usize);
        crate::drivers::serial::write_str(" RIP=");
        crate::drivers::serial::write_hex(f.rip as usize);
        crate::drivers::serial::write_str(" -> paso consumido (auto-observaci\u{f3}n)\n");
        return 0;
    }

    let handled = crate::process::signals::deliver_from_exception(
        extra,
        rip, f.rsp, f.rflags,
        f.rax, f.rbx, f.rcx, f.rdx, f.rsi, f.rdi,
        f.r8, f.r9, f.r10, f.r11, f.r12, f.r13, f.r14, f.r15, f.rbp,
        // SIGTRAP: si_code TRAP_BRKPT (1) / TRAP_TRACE (2), si_addr = RIP; trapno 3 / 1
        crate::process::signals::FaultInfo { code: if ajustar_rip { 1 } else { 2 }, addr: rip, err: 0, trapno: if ajustar_rip { 3 } else { 1 } },
    );
    if handled {
        { let _linea = crate::drivers::serial::bloque(); // [2.2.0] una sola linea en la serie
            crate::drivers::serial::write_str("[SIG] SIGTRAP entregado a manejador de usuario PID=");
            crate::drivers::serial::write_usize(pid as usize);
            crate::drivers::serial::write_str(" (");
            crate::drivers::serial::write_str(reason);
            crate::drivers::serial::write_str(")\n");
        }
        return 0;
    }
    // Sin manejador: acción por defecto (terminar el proceso) y cambio de contexto.
    crate::process::clear_watchpoints_from_trap(pid);
    try_recover_ring3(reason, dr6, crate::process::signals::SIGTRAP)
}

#[no_mangle]
extern "C" fn isr_dbg_handler() -> u64 {
    handle_debug_trap("debug_exception", false)
}

#[no_mangle]
extern "C" fn isr_bp_handler() -> u64 {
    handle_debug_trap("breakpoint_int3", true)
}

/// Fatal user exception fallback: terminate through the common trampoline.
/// Returns 0 only for kernel exceptions, preserving their diagnostic/halt path.
pub(super) fn try_recover_ring3(reason: &str, ec: u64, sig: u32) -> u64 {
    if !is_from_ring3() {
        // [E3d] Excepción en modo núcleo: antes se dibujaba la pantalla de
        // pánico y se detenía la CPU sin escribir NADA en el serie (en un AP
        // era invisible: sólo se notaba porque "desaparecían" procesos).
        let f = frame();
        crate::drivers::serial::write_str("[EXCEPTION-K] ");
        crate::drivers::serial::write_str(reason);
        crate::drivers::serial::write_str(" cpu=");
        crate::drivers::serial::write_usize(crate::arch::percpu::indice_actual());
        crate::drivers::serial::write_str(" pid=");
        crate::drivers::serial::write_usize(crate::arch::percpu::pid_actual() as usize);
        crate::drivers::serial::write_str(" RIP=");
        crate::drivers::serial::write_hex(f.rip as usize);
        crate::drivers::serial::write_str(" RSP=");
        crate::drivers::serial::write_hex(f.rsp as usize);
        crate::drivers::serial::write_str(" EC=");
        crate::drivers::serial::write_hex(ec as usize);
        crate::drivers::serial::write_str(" CR3=");
        crate::drivers::serial::write_hex(crate::mem::paging::read_cr3() as usize);
        crate::drivers::serial::write_str("\n");
        return 0;
    }
    // Fatal user exceptions share the signal/group exit protocol. No direct
    // process_exit on this active stack, and no partial scheduler duplicate.
    crate::arch::bkl::tomar(); // trampoline releases all levels, including #PF's
    let f = frame();
    let pid = crate::arch::percpu::pid_actual();
    if pid == 0 { halt_loop(); }
    let _linea = crate::drivers::serial::bloque(); // [2.2.0] una sola linea en la serie
    crate::drivers::serial::write_str("[R3-EXC] ");
    crate::drivers::serial::write_str(reason);
    crate::drivers::serial::write_str(" PID=");
    crate::drivers::serial::write_usize(pid as usize);
    crate::drivers::serial::write_str(" RIP=");
    crate::drivers::serial::write_hex(f.rip as usize);
    // [T-027] Contexto exacto del fallo FATAL (el que mata al proceso): la
    // entrega al manejador se limita para no inundar la serie con el ruido de
    // NPE de la JVM, así que sin esto el fallo que importa se perdía.
    crate::drivers::serial::write_str(" RSP=");
    crate::drivers::serial::write_hex(f.rsp as usize);
    crate::drivers::serial::write_str(" EC=");
    crate::drivers::serial::write_hex(ec as usize);
    {
        let cr2: u64;
        unsafe { core::arch::asm!("mov {}, cr2", out(reg) cr2, options(nostack, preserves_flags)); }
        crate::drivers::serial::write_str(" CR2=");
        crate::drivers::serial::write_hex(cr2 as usize);
    }
    crate::drivers::serial::write_str(" signal=");
    crate::drivers::serial::write_usize(sig as usize);
    crate::drivers::serial::write_str("\n");
    drop(_linea);
    crate::process::signals::prepare_signal_termination(sig, pid);
    crate::process::process_exit_trampoline()

}

// ═══════════════════════════════════════════════════════════════════════════════
//  PAGE FAULT  #PF
// ═══════════════════════════════════════════════════════════════════════════════
