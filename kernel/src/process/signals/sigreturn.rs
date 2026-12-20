//! Señales desde excepciones de la CPU y vuelta del manejador (sigreturn).
//!
//! Separado de `process/signals.rs` en T-261, sin cambiar lo que hace.

use super::*;

// ─────────────────────────────────────────────────────────────────────────────
//  SIGSEGV / SIGFPE desde excepciones de CPU
// ─────────────────────────────────────────────────────────────────────────────
/// Intenta entregar `sig` al proceso en curso desde un manejador de excepción.
///
/// `sig_rip` / `sig_rsp` / `sig_rflags` corresponden al contexto capturado por
/// la excepción y los registros generales provienen del `crash_frame` (que se
/// captura antes de que el stub de ensamblador altere cualquier registro).
/// Devuelve `true` si el proceso dispone de un manejador de usuario y el
/// contexto fue reencauzado hacia él.
#[allow(clippy::too_many_arguments)]
/// [T-020] ¿El proceso actual tiene un manejador de usuario (ni SIG_DFL ni SIG_IGN) para `sig`?
pub fn tiene_manejador(sig: u32) -> bool {
    if sig as usize >= 64 { return false; }
    let guard = PROCESS_TABLE.lock();
    match guard.current_process_ref() {
        Some(p) => p.sig_actions[sig as usize] > SIG_IGN,
        None => false,
    }
}

pub fn deliver_from_exception(
    sig: u32,
    sig_rip: u64,
    sig_rsp: u64,
    sig_rflags: u64,
    rax: u64, rbx: u64, rcx: u64, rdx: u64, rsi: u64, rdi: u64,
    r8: u64, r9: u64, r10: u64, r11: u64, r12: u64, r13: u64, r14: u64,
    r15: u64, rbp: u64,
    fallo: InfoFallo,
) -> bool {
    let frame_rsp = match current_saved_frame() {
        Some(v) => v,
        None => return false,
    };
    let f = frame_rsp as *mut u64;

    // Sólo contexto de Ring 3 puede reencauzarse a un manejador de usuario.
    let saved_cs = unsafe { core::ptr::read_unaligned(f.add(FRAME_CS / 8)) };
    if (saved_cs & 3) != 3 || sig_rsp < 0x1000 {
        return false;
    }

    // Relleno del frame con el contexto exacto de la excepción.
    unsafe {
        core::ptr::write_unaligned(f.add(FRAME_RIP / 8), sig_rip);
        core::ptr::write_unaligned(f.add(FRAME_RSP / 8), sig_rsp);
        core::ptr::write_unaligned(f.add(FRAME_RFLAGS / 8), sig_rflags);
        core::ptr::write_unaligned(f.add(FRAME_RAX / 8), rax);
        core::ptr::write_unaligned(f.add(FRAME_RCX / 8), rcx);
        core::ptr::write_unaligned(f.add(FRAME_RDX / 8), rdx);
        core::ptr::write_unaligned(f.add(FRAME_RSI / 8), rsi);
        core::ptr::write_unaligned(f.add(FRAME_RDI / 8), rdi);
        core::ptr::write_unaligned(f.add(FRAME_R8 / 8), r8);
        core::ptr::write_unaligned(f.add(FRAME_R9 / 8), r9);
        core::ptr::write_unaligned(f.add(FRAME_R10 / 8), r10);
        core::ptr::write_unaligned(f.add(FRAME_R11 / 8), r11);
        core::ptr::write_unaligned(f.add(FRAME_RBX / 8), rbx);
        core::ptr::write_unaligned(f.add(FRAME_RBP / 8), rbp);
        core::ptr::write_unaligned(f.add(FRAME_R12 / 8), r12);
        core::ptr::write_unaligned(f.add(FRAME_R13 / 8), r13);
        core::ptr::write_unaligned(f.add(FRAME_R14 / 8), r14);
        core::ptr::write_unaligned(f.add(FRAME_R15 / 8), r15);
    }

    let (handler, sa_mask, old_blocked, sa_flags, restorer) = {
        let guard = PROCESS_TABLE.lock();
        match guard.current_process_ref() {
            Some(p) => (p.sig_actions[sig as usize], p.sig_masks[sig as usize], p.sig_blocked,
                        p.sig_flags[sig as usize] as u64, p.sig_restorers[sig as usize]),
            None => return false,
        }
    };

    if handler == SIG_IGN {
        consume_signal(sig);
        stat_bump(1);
        return true;
    }
    if handler <= SIG_IGN {
        return false; // SIG_DFL -> el llamador aplica la acción por defecto
    }

    match setup_user_handler(frame_rsp, sig, handler as u64, sa_mask, old_blocked, old_blocked, Some(rax), sa_flags, restorer, Some(fallo)) {
        Ok(true) => {
            consume_signal(sig);
            stat_bump(0);
            stat_bump(5);
            true
        }
        _ => false,
    }
}

// ─────────────────────────────────────────────────────────────────────────────
//  rt_sigreturn — restauración del contexto tras el manejador
// ─────────────────────────────────────────────────────────────────────────────
/// Restaura el contexto de usuario desde el `SigFrame` apuntado por `user_rsp`.
///
/// Se emplea tanto desde el trampolín de #PF como desde la llamada al sistema
/// `rt_sigreturn` explícita. Escribe los registros salvados de vuelta en el
/// frame de kernel del proceso en curso.
pub fn sigreturn_restore(user_rsp: u64) -> Result<(), i32> {
    if user_rsp < 0x1000 || user_rsp >= USER_STACK_TOP as u64 || (user_rsp & 7) != 0 {
        return Err(-14); // -EFAULT
    }
    // El manejador puede haber ajustado RSP en su prólogo antes de invocar
    // rt_sigreturn de forma explícita; se tolera una ventana de hasta 64 bytes
    // por encima del puntero indicado buscando la marca del SigFrame.
    let mut frame_ptr = 0u64;
    for off in 0..=8u64 {
        let cand = user_rsp + off * 8;
        if let Some(v) = uread_u64(cand) {
            if v == SIGFRAME_MAGIC {
                frame_ptr = cand;
                break;
            }
        }
    }
    if frame_ptr == 0 {
        return Err(-22); // -EINVAL: no hay frame de señales válido
    }

    let frame_rsp = match current_saved_frame() {
        Some(v) => v,
        None => return Err(-14), // -EFAULT: sin marco de usuario guardado
    };

    // Lectura del frame de señales del usuario
    if !crate::mem::paging::is_user_range_safe(frame_ptr as usize, SIGFRAME_SIZE) {
        return Err(-14);
    }
    let mut sf = unsafe { core::ptr::read_unaligned(frame_ptr as *const SigFrame) };

    // [b191] El contexto autoritativo es el `ucontext_t` (el manejador puede haber cambiado
    // RIP —continuaciones del JVM—, RSP o cualquier registro); los XMM vuelven al frame.
    let uc_ptr = sf.reserved;
    if uc_ptr != 0 && uc_ptr < USER_STACK_TOP as u64
        && crate::mem::paging::is_user_range_safe(uc_ptr as usize, UCONTEXT_SIZE)
    {
        let r = |i: usize| -> u64 {
            let mut b = [0u8; 8];
            unsafe { core::ptr::copy_nonoverlapping((uc_ptr as usize + UC_GREGS + i * 8) as *const u8, b.as_mut_ptr(), 8); }
            u64::from_ne_bytes(b)
        };
        sf.r8 = r(REG_R8); sf.r9 = r(REG_R8 + 1); sf.r10 = r(REG_R8 + 2); sf.r11 = r(REG_R8 + 3);
        sf.r12 = r(REG_R8 + 4); sf.r13 = r(REG_R8 + 5); sf.r14 = r(REG_R8 + 6); sf.r15 = r(REG_R8 + 7);
        sf.rdi = r(REG_RDI); sf.rsi = r(REG_RSI); sf.rbp = r(REG_RBP); sf.rbx = r(REG_RBX);
        sf.rdx = r(REG_RDX); sf.rax = r(REG_RAX); sf.rcx = r(REG_RCX); sf.rsp = r(REG_RSP);
        sf.rip = r(REG_RIP);
        // RFLAGS: sólo bits modificables por el usuario (CF PF AF ZF SF TF DF OF) + IF forzado
        sf.rflags = (r(REG_EFL) & 0x0000_0CD5) | 0x202;
        let mut m = [0u8; 8];
        unsafe { core::ptr::copy_nonoverlapping((uc_ptr as usize + UC_SIGMASK) as *const u8, m.as_mut_ptr(), 8); }
        sf.old_blocked = u64::from_ne_bytes(m);
        let fp = r((UC_FPSTATE_PTR - UC_GREGS) / 8);
        if fp != 0 && crate::mem::paging::is_user_range_safe(fp as usize, 512) {
            // [2.1.1] x87/MXCSR/YMM saneados con XRSTOR; los XMM bajos, al marco.
            let mut n = crate::arch::fpu::tam_senal();
            if !crate::mem::paging::is_user_range_safe(fp as usize, n) { n = 512; }
            // [2.2.0] En el montículo: con AVX-512 el área ocupa 3 KiB y
            // `restaurar_de_senal` usa otro tanto de la pila del núcleo.
            let mut buf = alloc::vec![0u8; crate::arch::fpu::TAM_AREA + 4];
            let n = n.min(buf.len());
            unsafe {
                core::ptr::copy_nonoverlapping(fp as *const u8, buf.as_mut_ptr(), n);
                crate::arch::fpu::restaurar_de_senal(&buf[..n]);
                core::ptr::copy_nonoverlapping((fp as usize + FX_XMM) as *const u8, frame_rsp as *mut u8, 256);
            }
        }
    }

    let f = frame_rsp as *mut u64;
    unsafe {
        core::ptr::write_unaligned(f.add(FRAME_RIP / 8), sf.rip);
        core::ptr::write_unaligned(f.add(FRAME_RSP / 8), sf.rsp);
        core::ptr::write_unaligned(f.add(FRAME_RFLAGS / 8), sf.rflags);
        core::ptr::write_unaligned(f.add(FRAME_RAX / 8), sf.rax);
        core::ptr::write_unaligned(f.add(FRAME_RCX / 8), sf.rcx);
        core::ptr::write_unaligned(f.add(FRAME_RDX / 8), sf.rdx);
        core::ptr::write_unaligned(f.add(FRAME_RSI / 8), sf.rsi);
        core::ptr::write_unaligned(f.add(FRAME_RDI / 8), sf.rdi);
        core::ptr::write_unaligned(f.add(FRAME_R8 / 8), sf.r8);
        core::ptr::write_unaligned(f.add(FRAME_R9 / 8), sf.r9);
        core::ptr::write_unaligned(f.add(FRAME_R10 / 8), sf.r10);
        core::ptr::write_unaligned(f.add(FRAME_R11 / 8), sf.r11);
        core::ptr::write_unaligned(f.add(FRAME_RBX / 8), sf.rbx);
        core::ptr::write_unaligned(f.add(FRAME_RBP / 8), sf.rbp);
        core::ptr::write_unaligned(f.add(FRAME_R12 / 8), sf.r12);
        core::ptr::write_unaligned(f.add(FRAME_R13 / 8), sf.r13);
        core::ptr::write_unaligned(f.add(FRAME_R14 / 8), sf.r14);
        core::ptr::write_unaligned(f.add(FRAME_R15 / 8), sf.r15);
    }

    // Restauración de la máscara de bloqueo previa a la entrega
    {
        let guard = PROCESS_TABLE.lock();
        if let Some(p) = guard.current_process_ref() {
            p.sig_blocked = sf.old_blocked & !((1u64 << SIGKILL) | (1u64 << SIGSTOP));
        }
    }

    // Invalidación del frame para impedir dobles restauraciones
    let _ = uwrite_u64(frame_ptr, 0);

    Ok(())
}
