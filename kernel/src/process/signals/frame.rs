//! Marco de señal en la pila de usuario y terminación por señal.
//!
//! Separado de `process/signals.rs` en T-261, sin cambiar lo que hace.

use super::*;

// ─────────────────────────────────────────────────────────────────────────────
//  Entrega de señales sobre un frame de kernel conocido
// ─────────────────────────────────────────────────────────────────────────────

/// Dirección del frame de registro guardado del proceso actual.
///
/// El stub de excepción/IRQ construye siempre un frame de tamaño
/// `KERNEL_FRAME_SIZE` inmediatamente por debajo de `kernel_stack_top`.
pub fn current_saved_frame() -> Option<u64> {
    let guard = PROCESS_TABLE.lock();
    let p = guard.current_process_ref()?;
    let top = p.kernel_stack_top as u64;
    if top < KERNEL_FRAME_SIZE as u64 {
        return None;
    }
    Some(top - KERNEL_FRAME_SIZE as u64)
}

/// Máscara de señales activa mientras se ejecuta un manejador.
/// La señal despachada y `sa_mask` se añaden; SIGKILL/SIGSTOP nunca se bloquean.
fn handler_mask(sig: u32, sa_mask: u64, old_blocked: u64, nodefer: bool) -> u64 {
    let mut m = old_blocked;
    if sig <= 63 && !nodefer {
        m |= 1u64 << sig;
    }
    m |= sa_mask;
    m &= !((1u64 << SIGKILL) | (1u64 << SIGSTOP));
    m
}

/// Construye el frame de señales sobre el stack de usuario y redirige el
/// contexto de ejecución hacia el manejador registrado.
///
/// `saved_rax`: valor que debe restaurar el sigreturn en RAX. Para el retorno
/// de una llamada al sistema es el resultado del syscall (que el stub de
/// ensamblador todavía no ha escrito en el frame); `None` conserva el valor
/// presente en el frame (interrupción asíncrona).
pub(super) fn setup_user_handler(
    frame_rsp: u64,
    sig: u32,
    handler: u64,
    sa_mask: u64,
    old_blocked: u64,
    active_blocked: u64,
    saved_rax: Option<u64>,
    sa_flags: u64,
    restorer: usize,
    fallo: Option<InfoFallo>,
) -> Result<bool, i32> {
    let f = frame_rsp as *mut u64;
    let con_siginfo = (sa_flags & SA_SIGINFO) != 0;

    let saved_rip = unsafe { core::ptr::read_unaligned(f.add(FRAME_RIP / 8)) };
    let saved_cs = unsafe { core::ptr::read_unaligned(f.add(FRAME_CS / 8)) };
    let saved_rflags = unsafe { core::ptr::read_unaligned(f.add(FRAME_RFLAGS / 8)) };
    let saved_rsp = unsafe { core::ptr::read_unaligned(f.add(FRAME_RSP / 8)) };

    // Sólo se puede redirigir a un manejador si la interrupción provino de Ring 3.
    if (saved_cs & 3) != 3 {
        return Ok(false);
    }
    // [HITO2] Fuera del rango de pila el código no puede redirigir la señal:
    // con la pila del núcleo (CS de Ring 0) eso lo decide la comprobación de
    // abajo, y la pila de usuario todavía no se ha tocado, así que no hay nada
    // que reparar. Aquí SÍ hay que hacerlo: si la interrupción llegó justo
    // cuando la aplicación escribía bajo el puntero de pila (un `push`, el
    // marco de `pthread_join`, el `alloca` de `glibc`), el valor guardado apunta
    // unas decenas de bytes por debajo de la última página mapeada. Linux mapea
    // esa página y entrega la señal; rechazarla con EFAULT mata al proceso con
    // la señal por defecto — que es justo lo que le pasaba a CMake: `sigaction`
    // devolvía EFAULT=14 y después moría con SIGCHLD (código 145 = 128 + 17).
    if saved_rsp < 0x1000 || saved_rsp >= USER_STACK_TOP as u64 {
        crate::drivers::serial::write_str("[SIGX-A]\n");
        return Err(-14); // -EFAULT
    }
    if !crate::mem::paging::is_user_range_writable(saved_rsp as usize, ZONA_ROJA as usize) {
        // Una página por debajo del puntero: se materializa si de verdad es
        // zona de pila (el asignador perezoso ya se niega fuera de ella).
        let pagina = (saved_rsp as usize & !0xFFF).saturating_sub(0x1000);
        if !crate::mem::paging::is_user_range_writable(pagina, 8) {
            crate::drivers::serial::write_str("[SIGX-B]\n");
            return Err(-14);
        }

    }

    // Distribución del bloque en el stack de usuario:
    //
    //   slot      -> dirección de retorno (restorer Linux o trampolín Portix)
    //   frame_ptr -> inicio del SigFrame (slot + 8), alineado a 16 bytes
    //
    // El manejador arranca con RSP = slot, de modo que un `ret` salta al
    // retorno y deja RSP = frame_ptr, justo donde espera `rt_sigreturn`.
    // Además slot ≡ 8 (mod 16) satisface la convención de alineación de la ABI.
    // [CICLO 48] Con SA_SIGINFO se reserva ademas un `siginfo_t` (128 bytes,
    // alineado a 16) por ENCIMA del SigFrame, de modo que el `ret` del
    // manejador siga dejando RSP = frame_ptr para `rt_sigreturn`.
    // [b191] Se respeta la zona roja y SIEMPRE se construye un `ucontext_t` (Linux lo pasa
    // aunque no haya SA_SIGINFO); el siginfo sólo se rellena con SA_SIGINFO.
    if saved_rsp < ZONA_ROJA + UCONTEXT_SIZE as u64 + SIGINFO_SIZE as u64 + SIGFRAME_SIZE as u64 + 0x1000 {
        crate::drivers::serial::write_str("[SIGX-C]\n");
        return Err(-14);
    }
    let uc_ptr = (saved_rsp - ZONA_ROJA - UCONTEXT_SIZE as u64) & !0xF_u64;
    let info_ptr = if con_siginfo { (uc_ptr - SIGINFO_SIZE as u64 - 16) & !0xF_u64 } else { uc_ptr };
    if info_ptr < 0x1000 + SIGFRAME_SIZE as u64 {
        return Err(-14);
    }
    let frame_ptr = (info_ptr - SIGFRAME_SIZE as u64 - 16) & !0xF_u64;
    if frame_ptr < 0x1000 {
        return Err(-14); // desbordamiento del stack de usuario
    }
    let slot = frame_ptr - 8;

    // [HITO2] El marco (y el slot del retorno) caen por debajo de la pila ya
    // tocada por el usuario: se materializan esas páginas en vez de rechazar la
    // señal. Es lo que Linux hace y lo que faltaba tras arreglar la página de
    // RSP: con `alloca(8192)` en el manejador, `frame_ptr` quedaba sin mapear y
    // la rama D terminaba el proceso (code=145).
    if !crate::mem::paging::preparar_rango_de_pila(frame_ptr as usize, SIGFRAME_SIZE + 16) {
        crate::drivers::serial::write_str("[SIGX-F] fp=");
        crate::drivers::serial::write_hex(frame_ptr as usize);
        crate::drivers::serial::write_str(" rsp=");
        crate::drivers::serial::write_hex(saved_rsp as usize);
        crate::drivers::serial::write_str("\n");
        return Err(-14);
    }
    if !crate::mem::paging::preparar_rango_de_pila(slot as usize, 8) {
        crate::drivers::serial::write_str("[SIGX-E]\n");
        return Err(-14);
    }

    let mut sf = SigFrame::empty();
    sf.magic = SIGFRAME_MAGIC;
    sf.rip = saved_rip;
    sf.rsp = saved_rsp;
    sf.rflags = saved_rflags;
    sf.rax = match saved_rax {
        Some(v) => v,
        None => unsafe { core::ptr::read_unaligned(f.add(FRAME_RAX / 8)) },
    };
    sf.rcx = unsafe { core::ptr::read_unaligned(f.add(FRAME_RCX / 8)) };
    sf.rdx = unsafe { core::ptr::read_unaligned(f.add(FRAME_RDX / 8)) };
    sf.rsi = unsafe { core::ptr::read_unaligned(f.add(FRAME_RSI / 8)) };
    sf.rdi = unsafe { core::ptr::read_unaligned(f.add(FRAME_RDI / 8)) };
    sf.r8 = unsafe { core::ptr::read_unaligned(f.add(FRAME_R8 / 8)) };
    sf.r9 = unsafe { core::ptr::read_unaligned(f.add(FRAME_R9 / 8)) };
    sf.r10 = unsafe { core::ptr::read_unaligned(f.add(FRAME_R10 / 8)) };
    sf.r11 = unsafe { core::ptr::read_unaligned(f.add(FRAME_R11 / 8)) };
    sf.rbx = unsafe { core::ptr::read_unaligned(f.add(FRAME_RBX / 8)) };
    sf.rbp = unsafe { core::ptr::read_unaligned(f.add(FRAME_RBP / 8)) };
    sf.r12 = unsafe { core::ptr::read_unaligned(f.add(FRAME_R12 / 8)) };
    sf.r13 = unsafe { core::ptr::read_unaligned(f.add(FRAME_R13 / 8)) };
    sf.r14 = unsafe { core::ptr::read_unaligned(f.add(FRAME_R14 / 8)) };
    sf.r15 = unsafe { core::ptr::read_unaligned(f.add(FRAME_R15 / 8)) };
    sf.signum = sig as u64;
    sf.old_blocked = old_blocked;
    sf.handler = handler;
    sf.reserved = uc_ptr; // [b191] rt_sigreturn restaura desde el ucontext (el manejador puede modificarlo)

    // Copia del frame de señales al espacio del usuario
    let src = unsafe {
        core::slice::from_raw_parts(&sf as *const SigFrame as *const u8, SIGFRAME_SIZE)
    };
    unsafe {
        core::ptr::copy_nonoverlapping(src.as_ptr(), frame_ptr as *mut u8, SIGFRAME_SIZE);
    }
    // Linux puede proporcionar su propio restorer; la ABI nativa y las
    // acciones sin restorer usan el trampolín Portix resuelto por #PF.
    let retorno = if (sa_flags & SA_RESTORER) != 0 && restorer != 0 {
        restorer as u64
    } else {
        SIGRETURN_TRAMPOLINE
    };
    if !uwrite_u64(slot, retorno) {
        return Err(-14);
    }
    // [b191] ucontext_t con gregs, cs/ss, err/trapno/cr2, máscara previa y bloque FXSAVE
    // con los XMM del contexto interrumpido (isr.asm los guarda en frame+0..256).
    {
        if !crate::mem::paging::is_user_range_writable(uc_ptr as usize, UCONTEXT_SIZE) {
            return Err(-14);
        }
        let mut uc = alloc::vec![0u8; UCONTEXT_SIZE];
        let w = |uc: &mut [u8], off: usize, v: u64| uc[off..off + 8].copy_from_slice(&v.to_ne_bytes());
        w(&mut uc, 24, 2); // ss_flags = SS_DISABLE (sin pila alternativa)
        let g = |i: usize| UC_GREGS + i * 8;
        w(&mut uc, g(REG_R8), sf.r8);     w(&mut uc, g(REG_R8 + 1), sf.r9);
        w(&mut uc, g(REG_R8 + 2), sf.r10); w(&mut uc, g(REG_R8 + 3), sf.r11);
        w(&mut uc, g(REG_R8 + 4), sf.r12); w(&mut uc, g(REG_R8 + 5), sf.r13);
        w(&mut uc, g(REG_R8 + 6), sf.r14); w(&mut uc, g(REG_R8 + 7), sf.r15);
        w(&mut uc, g(REG_RDI), sf.rdi); w(&mut uc, g(REG_RSI), sf.rsi);
        w(&mut uc, g(REG_RBP), sf.rbp); w(&mut uc, g(REG_RBX), sf.rbx);
        w(&mut uc, g(REG_RDX), sf.rdx); w(&mut uc, g(REG_RAX), sf.rax);
        w(&mut uc, g(REG_RCX), sf.rcx); w(&mut uc, g(REG_RSP), sf.rsp);
        w(&mut uc, g(REG_RIP), sf.rip); w(&mut uc, g(REG_EFL), sf.rflags);
        let saved_ss = unsafe { core::ptr::read_unaligned(f.add(FRAME_SS / 8)) };
        w(&mut uc, g(REG_CSGSFS), (saved_cs & 0xFFFF) | ((saved_ss & 0xFFFF) << 48));
        if let Some(fi) = fallo {
            w(&mut uc, g(REG_ERR), fi.err);
            w(&mut uc, g(REG_TRAPNO), fi.trapno);
            w(&mut uc, g(REG_CR2), fi.addr);
        }
        w(&mut uc, g(REG_OLDMASK), old_blocked);
        w(&mut uc, UC_SIGMASK, old_blocked);
        w(&mut uc, UC_FPSTATE_PTR, uc_ptr + UC_FXSAVE as u64);
        // [2.1.1] Estado real x87/MXCSR/YMM del contexto interrumpido (formato de
        // Linux); el manejador arranca con el inicial. Antes: FCW y MXCSR fijos y
        // sin YMM, y un manejador con AVX (vzeroupper) borraba las mitades altas
        // del código interrumpido (el JIT del JVM).
        if unsafe { crate::arch::fpu::volcar_para_senal(&mut uc[UC_FXSAVE..]) } {
            w(&mut uc, 0, 1); // uc_flags = UC_FP_XSTATE
        }
        let xmm = unsafe { core::slice::from_raw_parts(frame_rsp as *const u8, 256) };
        uc[UC_FXSAVE + FX_XMM..UC_FXSAVE + FX_XMM + 256].copy_from_slice(xmm);
        unsafe { core::ptr::copy_nonoverlapping(uc.as_ptr(), uc_ptr as *mut u8, UCONTEXT_SIZE); }
    }
    // [CICLO 48] siginfo_t real: si_signo, si_errno, si_code, si_pid, si_uid, si_value.
    // [b191] En fallos síncronos: si_code SEGV_MAPERR/ACCERR/FPE_INTDIV y si_addr (+16).
    if con_siginfo {
        if !crate::mem::paging::is_user_range_writable(info_ptr as usize, SIGINFO_SIZE) {
            return Err(-14);
        }
        let mut info = [0u8; SIGINFO_SIZE];
        info[0..4].copy_from_slice(&(sig as i32).to_ne_bytes());
        if let Some(fi) = fallo {
            info[8..12].copy_from_slice(&fi.code.to_ne_bytes());
            info[16..24].copy_from_slice(&fi.addr.to_ne_bytes());
        } else {
            let origen = {
                let guard = PROCESS_TABLE.lock();
                guard.current_process_ref().map(|p| origen_para(p, sig)).unwrap_or_default()
            };
            info[8..12].copy_from_slice(&origen.code.to_ne_bytes());
            info[16..20].copy_from_slice(&origen.pid.to_ne_bytes());
            info[20..24].copy_from_slice(&origen.uid.to_ne_bytes());
            info[24..32].copy_from_slice(&origen.value.to_ne_bytes());
        }
        unsafe { core::ptr::copy_nonoverlapping(info.as_ptr(), info_ptr as *mut u8, SIGINFO_SIZE); }
    }

    // Redirección del contexto: el manejador recibe (signum, 0) y arranca con
    // RSP apuntando a la dirección de retorno del trampolín.
    unsafe {
        core::ptr::write_unaligned(f.add(FRAME_RIP / 8), handler);
        core::ptr::write_unaligned(f.add(FRAME_RSP / 8), slot);
        core::ptr::write_unaligned(f.add(FRAME_RDI / 8), sig as u64);
        // RSI = siginfo_t (solo con SA_SIGINFO); RDX = ucontext_t [b191].
        core::ptr::write_unaligned(f.add(FRAME_RSI / 8), if con_siginfo { info_ptr } else { 0u64 });
        core::ptr::write_unaligned(f.add(FRAME_RDX / 8), uc_ptr);
        core::ptr::write_unaligned(f.add(FRAME_RAX / 8), 0u64);
        // El manejador arranca con un estado saneado (sin TF/DF/AC heredados)
        core::ptr::write_unaligned(
            f.add(FRAME_RFLAGS / 8),
            saved_rflags & !((1u64 << 8) | (1u64 << 10) | (1u64 << 18)),
        );
    }

    // Bloqueo temporal y disposición de una sola entrega: ambos se fijan
    // ANTES de entrar en Ring 3, tanto desde syscalls como desde excepciones.
    {
        let guard = PROCESS_TABLE.lock();
        if let Some(p) = guard.current_process_ref() {
            // Con pselect/sigsuspend la máscara durante el manejador parte de
            // la temporal; el frame conserva la anterior para sigreturn.
            p.sig_blocked = handler_mask(sig, sa_mask, active_blocked, (sa_flags & SA_NODEFER) != 0);
            // Linux sólo reemplaza el handler por SIG_DFL: flags, máscara y
            // restorer permanecen consultables. No borrar un registro distinto
            // que haya sustituido la acción mientras se preparaba el frame.
            let i = sig as usize;
            if sa_flags & SA_RESETHAND != 0 && p.sig_actions[i] == handler as usize
                && p.sig_flags[i] as u64 == sa_flags && p.sig_masks[i] == sa_mask
                && p.sig_restorers[i] == restorer
            {
                p.sig_actions[i] = SIG_DFL;
            }
        }
    }

    // [Auditoria 12-11-2026] Solo se cuenta cuando el frame ya está construido
    // en el stack de usuario: eso es una entrega, no un intento.
    SENALES_ENTREGADAS.fetch_add(1, core::sync::atomic::Ordering::Relaxed);
    Ok(true)
}

/// Decide y registra el estado de una señal fatal, cerrando los demás hilos
/// salvo cuando se trate de un cierre interno ya decidido. El llamador debe
/// terminar inmediatamente el proceso sin volver a Ring 3.
pub(crate) fn preparar_terminacion_por_senal(sig: u32, pid: u64) -> i32 {
    // Un líder puede recibir SIGKILL INTERNO para que termine en su propia
    // CPU tras exit_group de otro hilo. En ese caso el código/señal del grupo
    // ya están decididos y no son necesariamente 137/SIGKILL.
    let (solo, es_hilo, lider_salio, guardado, senal_guardada) = super::super::process_by_pid(pid)
        .map(|p| (p.salir_solo, p.es_hilo, p.lider_salio, p.exit_code, p.term_signal))
        .unwrap_or((false, false, false, 0, 0));
    let (code, term_signal) = super::super::exit_status::estado_por_senal(
        sig, solo, es_hilo, lider_salio, guardado, senal_guardada);
    // [T-017] Un hilo marcado `salir_solo` muere sin arrastrar al grupo.
    if !solo { super::super::matar_grupo_por_senal(pid, code, term_signal); } // [T-005]
    {
        let guard = PROCESS_TABLE.lock();
        for p in &guard.processes {
            unsafe {
                let proc = p.as_ptr() as *mut Process;
                if (*proc).pid == pid && (*proc).state != ProcessState::Dead {
                    (*proc).exit_code = code;
                    (*proc).term_signal = term_signal;
                    (*proc).sig_pending = 0;
                    (*proc).alarm_ticks = 0;
                    break;
                }
            }
        }
    }
    code
}

pub(super) fn terminate_current(sig: u32, pid: u64) -> ! {
    preparar_terminacion_por_senal(sig, pid);
    super::super::scheduler::process_exit_trampoline()
}

pub(super) fn restaurar_mascara_suspendida() {
    let guard = PROCESS_TABLE.lock();
    if let Some(p) = guard.current_process_ref() {
        if p.sig_suspend_activo {
            p.sig_blocked = p.sig_suspend_prev;
            p.sig_suspend_activo = false;
        }
    }
}
