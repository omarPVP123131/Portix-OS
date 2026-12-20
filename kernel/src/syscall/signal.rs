//! Señales: acciones, máscaras, pendientes, espera, pila alternativa y colas de señales.
//!
//! Separado de `syscall/mod.rs` sin cambios en el código (T-076).

use super::*;

// ─────────────────────────────────────────────────────────────────────────────
//  [Señales] rt_sigreturn — restauración del contexto tras un manejador
// ─────────────────────────────────────────────────────────────────────────────
/// Retorno desde un manejador de señales. `user_frame` es la dirección del
/// `SigFrame` en el stack de usuario (0 = deducirla del RSP guardado).
///
/// El valor devuelto en RAX es el que el propio frame de señales restaura,
/// porque el stub de ensamblador reescribe el RAX del frame con el resultado
/// del despachador: hay que devolver exactamente el RAX restaurado.
pub(super) fn sys_rt_sigreturn(user_frame: usize, current_rsp: u64) -> SyscallResult {
    let mut rsp = user_frame as u64;
    if rsp == 0 && current_rsp != 0 {
        // SAFETY: `current_rsp` es el marco guardado del proceso en curso en su pila del núcleo
        // (lo pasa el despachador de syscalls): KERNEL_FRAME_SIZE bytes vivos mientras dura la
        // llamada, y `FRAME_RSP` cae dentro. `read_unaligned`: el stub no promete alineamiento.
        rsp = unsafe {
            core::ptr::read_unaligned((current_rsp as usize + crate::process::signals::FRAME_RSP) as *const u64)
        };
    }
    match crate::process::signals::sigreturn_restore(rsp) {
        Ok(()) => {
            crate::process::signals::note_syscall_sigreturn();
            serial::write_str("[SIG] rt_sigreturn (syscall) -> contexto restaurado\n");
            SyscallResult(crate::process::signals::frame_rax(current_rsp), 0)
        }
        Err(e) => {
            serial::write_str("[SIG] rt_sigreturn: frame invalido (EINVAL)\n");
            SyscallResult(e as u64, 0)
        }
    }
}

pub(super) fn sys_sigaction(signum: i32, act_ptr: usize, oldact_ptr: usize) -> i32 {
    let act = if act_ptr != 0 {
        if !verify_user_buffer(act_ptr, core::mem::size_of::<SigAction>()) {
            return -14; // -EFAULT
        }
        let mut kact = SigAction::default();
        let kbytes = crate::mem::plain::as_bytes_mut(&mut kact);
        if paging::copy_from_user(kbytes, act_ptr, core::mem::size_of::<SigAction>()).is_err() {
            return -14;
        }
        Some((kact.sa_handler, kact.sa_flags, kact.sa_mask))
    } else {
        None
    };

    match crate::process::sigaction(signum, act) {
        Ok((old_h, old_f, old_m)) => {
            if oldact_ptr != 0 {
                if !verify_user_buffer(oldact_ptr, core::mem::size_of::<SigAction>()) {
                    return -14;
                }
                let oldact = SigAction {
                    sa_handler: old_h,
                    sa_flags: old_f,
                    _pad0: 0,
                    sa_mask: old_m,
                };
                let bytes = crate::mem::plain::as_bytes(&oldact);
                if paging::copy_to_user(oldact_ptr, bytes).is_err() {
                    return -14;
                }
            }
            0
        }
        Err(e) => e,
    }
}

// x86-64 Linux: handler u64, flags u64, restorer u64, máscara u64.
// La ABI nativa SigAction es distinta (24 bytes y sin restorer).
pub(super) fn sys_linux_rt_sigaction(signum: i32, act_ptr: usize, oldact_ptr: usize, size: usize) -> i32 {
    if size != 8 { return -22; }
    let act = if act_ptr != 0 {
        if !verify_user_buffer(act_ptr, 32) { return -14; }
        let mut bytes = [0u8; 32];
        if paging::copy_from_user(&mut bytes, act_ptr, 32).is_err() { return -14; }
        let read = |offset: usize| u64::from_ne_bytes(bytes[offset..offset + 8].try_into().unwrap_or_default());
        Some((read(0) as usize, read(8) as u32, linux_sigset_interna(read(24)), read(16) as usize))
    } else {
        None
    };
    match crate::process::signals::sigaction_with_restorer(signum, act) {
        Ok((handler, flags, mask, restorer)) => {
            if oldact_ptr != 0 {
                if !verify_user_buffer(oldact_ptr, 32) { return -14; }
                let mut out = [0u8; 32];
                out[0..8].copy_from_slice(&(handler as u64).to_ne_bytes());
                out[8..16].copy_from_slice(&(flags as u64).to_ne_bytes());
                out[16..24].copy_from_slice(&(restorer as u64).to_ne_bytes());
                out[24..32].copy_from_slice(&interna_sigset_linux(mask).to_ne_bytes());
                if paging::copy_to_user(oldact_ptr, &out).is_err() { return -14; }
            }
            0
        }
        Err(e) => e,
    }
}

// Portix usa el bit N para la señal N (1..63); Linux usa N-1 (1..64).
// El bit interno 0, que no es ninguna señal nativa válida, conserva SOLO la
// máscara Linux de la 64. Así una máscara completa de glibc se puede guardar,
// heredar y restaurar sin perder bits; NO implementa la entrega de señal 64.
#[inline]
pub(super) fn linux_sigset_interna(mask: u64) -> u64 { mask.rotate_left(1) }

#[inline]
fn interna_sigset_linux(mask: u64) -> u64 { mask.rotate_right(1) }

pub(super) fn sys_linux_rt_sigprocmask(how: i32, set_ptr: usize, oldset_ptr: usize, size: usize) -> i32 {
    if size != 8 { return -22; }
    sys_sigprocmask_comun(how, set_ptr, oldset_ptr, true)
}

pub(super) fn sys_sigprocmask(how: i32, set_ptr: usize, oldset_ptr: usize) -> i32 {
    sys_sigprocmask_comun(how, set_ptr, oldset_ptr, false)
}

fn sys_sigprocmask_comun(how: i32, set_ptr: usize, oldset_ptr: usize, linux: bool) -> i32 {
    let set = if set_ptr != 0 {
        if !verify_user_buffer(set_ptr, core::mem::size_of::<u64>()) {
            return -14;
        }
        let mut kset = 0u64;
        let kbytes = crate::mem::plain::as_bytes_mut(&mut kset);
        if paging::copy_from_user(kbytes, set_ptr, 8).is_err() {
            return -14;
        }
        if linux { Some(linux_sigset_interna(kset)) } else { Some(kset) }
    } else {
        None
    };

    match crate::process::sigprocmask(how, set) {
        Ok((old, _cur)) => {
            if oldset_ptr != 0 {
                if !verify_user_buffer(oldset_ptr, core::mem::size_of::<u64>()) {
                    return -14;
                }
                let old_bytes = (if linux { interna_sigset_linux(old) } else { old }).to_ne_bytes();
                if paging::copy_to_user(oldset_ptr, &old_bytes).is_err() {
                    return -14;
                }
            }
            0
        }
        Err(e) => e,
    }
}

pub(super) fn sys_sigpending(set_ptr: usize) -> i32 {
    if set_ptr == 0 || !verify_user_buffer(set_ptr, core::mem::size_of::<u64>()) {
        return -14; // -EFAULT
    }
    match crate::process::sigpending() {
        Ok(pend) => {
            let bytes = pend.to_le_bytes();
            if paging::copy_to_user(set_ptr, &bytes).is_err() {
                return -14;
            }
            0
        }
        Err(e) => e,
    }
}

// Linux permite copiar de 0 a 8 bytes; el argumento 1 es el puntero,
// el argumento 2 es el tamaño. Un tamaño cero no toca el puntero.
pub(super) fn sys_linux_rt_sigpending(set_ptr: usize, size: usize) -> i32 {
    if size > 8 { return -22; }
    if size == 0 { return 0; }
    if !verify_user_buffer(set_ptr, size) { return -14; }
    match crate::process::sigpending() {
        Ok(pend) => {
            let bytes = interna_sigset_linux(pend).to_ne_bytes();
            if paging::copy_to_user(set_ptr, &bytes[..size]).is_err() { return -14; }
            0
        }
        Err(e) => e,
    }
}

/// [T-001/FIFO] Espera a que el proceso actual tenga una señal entregable
/// (`sig_pending & !sig_blocked`). Si hay otro proceso listo, se cede el
/// procesador con reinicio transparente de la syscall (idioma de `waitpid`);
/// si no hay nadie más, se espera en el núcleo con `hlt` preemptible (idioma
/// de `sleep`), porque un bucle de reinicio desde Ring 3 no deja correr al
/// temporizador. Devuelve `(SYSCALL_RESTART|-EINTR, rsp_siguiente)`.
fn esperar_senal(current_rsp: u64, filtrar_ignoradas: bool) -> (i64, u64) {
    // SAFETY: `current_raw` da null (comprobado) o la ranura del proceso en curso de esta CPU,
    // que nadie más mueve ni libera mientras corre (ver `current_raw`).
    // Otra CPU puede marcar `sig_pending` o despertarlo a la vez: el bucle relee los campos.
    unsafe {
        let cur = process::current_raw();
        if cur.is_null() { return (-3, 0); }
        let interrumpe = |p: *const process::Process| if filtrar_ignoradas {
            process::signals::signal_interrupts()
        } else {
            (*p).sig_pending & !(*p).sig_blocked != 0
        };
        if interrumpe(cur) { return (-4, 0); }
        let cs = saved_cs_from_rsp(current_rsp);
        // Bloquea el proceso y cede la CPU si hay otro listo; si no hay nadie,
        // lo deja otra vez en Running y devuelve None.
        let block_and_switch = move || -> Option<(i64, u64)> {
            (*cur).state = process::ProcessState::Blocked;
            let owner_cr3 = paging::read_cr3();
            let new_rsp = process::schedule_from_syscall(current_rsp, cs);
            if new_rsp != 0 {
                let restart = rewind_syscall_entry(current_rsp, owner_cr3);
                if restart { note_eintr_restart(cur, current_rsp); }
                return Some((if restart { SYSCALL_RESTART } else { -4 }, new_rsp));
            }
            (*cur).state = process::ProcessState::Running;
            None
        };
        if let Some(result) = block_and_switch() { return result; }
        loop {
            if interrumpe(cur) { break; }
            process::wait_hlt_preemptible();
            crate::net::poll();
            process::wake_blocked();
            // Si mientras dormíamos nos marcaron Ready/Blocked, volvemos a Running:
            // el proceso sigue en su propio contexto de núcleo.
            if (*cur).state != process::ProcessState::Running { (*cur).state = process::ProcessState::Running; }
            if interrumpe(cur) { break; }
            // [T-255] Si ahora hay otro proceso listo, esta espera pasa a ser un
            // bloqueo de verdad. En el bucle de `hlt` el proceso sigue Running:
            // el temporizador lo expropia y vuelve a elegirlo, y cada sched_yield
            // de otro proceso le regalaba una rodaja entera (init en
            // rt_sigsuspend: 26 M ciclos por cesión de portix-bench en lugar de
            // 15 000, y la consola lenta hasta la siguiente señal de init).
            if let Some(result) = block_and_switch() { return result; }
        }
        (-4, 0)
    }
}

/// [T-254] `rt_sigsuspend` y `pause` no se pueden repetir tras un manejador: la
/// señal que debía terminarlos ya se consumió y volverían a dormir para
/// siempre (T-015: `busybox sh` en `wait` con su hijo Zombie sin recoger).
/// Se anota el RIP rebobinado para que `deliver_pending`, si entrega un
/// manejador sobre ese marco antes de que la llamada se repita, la dé por
/// terminada con -EINTR. Se escribe antes de que el stub cambie de pila: el
/// proceso aún no puede correr en otra CPU (ver `marca_rebobinado_salida`).
fn note_eintr_restart(cur: *mut process::Process, current_rsp: u64) {
    if cur.is_null() || current_rsp < 0x1000 { return; }
    // SAFETY: `current_rsp` es el marco guardado del proceso en curso en su pila del núcleo (lo pasa
    // el despachador de syscalls): KERNEL_FRAME_SIZE bytes vivos mientras dura la llamada, y
    // `FRAME_RIP` cae dentro (`current_rsp >= 0x1000` comprobado arriba). `read_unaligned`: el stub
    // no promete alineamiento. `cur` no es null (comprobado) y es la ranura del proceso en curso de
    // esta CPU (ver `current_raw`), que nadie más toca hasta que el stub cambie de pila.
    unsafe {
        let rip = core::ptr::read_unaligned((current_rsp as usize + crate::process::signals::FRAME_RIP) as *const u64);
        (*cur).eintr_restart_rip = rip;
    }
}

/// [T-001/FIFO] `pause` real: bloquea hasta que haya una señal entregable
/// (antes cedía el procesador una vez y devolvía -EINTR sin esperar).
pub(super) fn sys_pause(current_rsp: u64) -> (i64, u64) {
    esperar_senal(current_rsp, false)
}

#[derive(Clone, Copy)]
struct KernelAltstack {
    sp: usize,
    flags: i32,
    size: usize,
}

/// [b187] Pila alternativa de señales POR PROCESO (tabla pid -> altstack).
/// Antes era un único global: `sort` de coreutils (c-stack) la fijaba y
/// `test_posix` (otro proceso) leía esa pila en vez de SS_DISABLE (TEST 923).
/// Las señales todavía no se ENTREGAN sobre esta pila (deuda anotada).
const ALTSTACK_RANURAS: usize = 32;
static CURRENT_ALTSTACK: crate::arch::Spinlock<[(u64, KernelAltstack); ALTSTACK_RANURAS]> =
    crate::arch::Spinlock::new([(0, KernelAltstack { sp: 0, flags: 2, size: 0 }); ALTSTACK_RANURAS]);

pub(super) fn sys_sigaltstack(uss_ptr: usize, uoss_ptr: usize) -> i32 {
    let pid = process::current_pid();
    let mut tabla = CURRENT_ALTSTACK.lock();
    let idx = match tabla.iter().position(|(p, _)| *p == pid) {
        Some(i) => i,
        None => {
            // ranura libre o, si no hay, la de un pid ya muerto; si tampoco, la 0
            let libre = tabla.iter().position(|(p, _)| *p == 0)
                .or_else(|| tabla.iter().position(|(p, _)| process::with_process(*p, |_| ()).is_none()))
                .unwrap_or(0);
            tabla[libre] = (pid, KernelAltstack { sp: 0, flags: 2, size: 0 });
            libre
        }
    };
    let cur = &mut tabla[idx].1;
    if uoss_ptr != 0 {
        if !verify_user_buffer(uoss_ptr, 24) {
            return -14; // -EFAULT
        }
        let old_st = [cur.sp, cur.flags as usize, cur.size];
        let bytes = crate::mem::plain::as_bytes(&old_st);
        if paging::copy_to_user(uoss_ptr, bytes).is_err() {
            return -14;
        }
    }
    if uss_ptr != 0 {
        if !verify_user_buffer(uss_ptr, 24) {
            return -14; // -EFAULT
        }
        let mut buf = [0u8; 24];
        if paging::copy_from_user(&mut buf, uss_ptr, 24).is_err() {
            return -14;
        }
        let ss_sp = usize::from_ne_bytes(buf[0..8].try_into().unwrap_or_default());
        let ss_flags = i32::from_ne_bytes(buf[8..12].try_into().unwrap_or_default());
        let ss_size = usize::from_ne_bytes(buf[16..24].try_into().unwrap_or_default());

        if (ss_flags & !2) != 0 {
            return -22; // -EINVAL
        }
        if (ss_flags & 2) == 0 {
            if ss_size < 2048 {
                return -12; // -ENOMEM: MINSIGSTKSZ
            }
            cur.sp = ss_sp;
            cur.flags = ss_flags;
            cur.size = ss_size;
        } else {
            cur.flags = 2; // SS_DISABLE
        }
    }
    0
}

/// [T-001/FIFO] `rt_sigsuspend` REAL. Antes devolvía -EINTR en el acto sin
/// esperar ni tocar la máscara: `busybox sh` (`wait`, y cualquier guion con
/// `&`) giraba para siempre porque su manejador de SIGCHLD nunca corría.
/// La máscara temporal permanece activa hasta el despacho real; el manejador
/// restaura la previa al retornar, y la acción predeterminada la restaura al
/// despacharse. El retorno observable tras un manejador es -EINTR.
pub(super) fn sys_rt_sigsuspend(unewset: usize, sigsetsize: usize, current_rsp: u64, linux: bool) -> (i64, u64) {
    if sigsetsize != 8 { return (-22, 0); }
    if unewset == 0 || !verify_user_buffer(unewset, 8) { return (-14, 0); }
    let mut b = [0u8; 8];
    if paging::copy_from_user(&mut b, unewset, 8).is_err() { return (-14, 0); }
    let recibida = u64::from_ne_bytes(b);
    // Linux representa la señal N en el bit N-1; la ABI nativa usa N. El
    // bit interno 0 conserva exclusivamente la sombra de la máscara Linux 64.
    let interna = if linux { linux_sigset_interna(recibida) } else { recibida };
    let newset = interna & !((1u64 << 9) | (1u64 << 19)); // SIGKILL/SIGSTOP inmutables
    {
        let proc = match process::current_process() { Some(p) => p, None => return (-3, 0) };
        if !proc.sig_suspend_active {
            proc.sig_suspend_prev = proc.sig_blocked;
            proc.sig_suspend_active = true;
        }
        proc.sig_blocked = newset;
    }
    loop {
        // Volver a consultar bajo el cerrojo tras cada descarte: no conservar
        // una referencia mutable al proceso a la vez que otra API lo modifica.
        let (pendientes, bloqueadas) = process::signals::pending_and_blocked();
        let entregable = pendientes & !bloqueadas;
        if entregable == 0 { break; }
        let sig = entregable.trailing_zeros();
        let disp = process::signals::current_disposition(sig);
        if disp == process::signals::SIG_IGN || (disp == process::signals::SIG_DFL &&
            matches!(process::signals::default_action(sig), process::signals::DefaultAction::Ignore | process::signals::DefaultAction::Continue)) {
            // La cola RT puede contener varias instancias del mismo signo: hay
            // que retirar cada instancia, no sólo limpiar su bit pendiente.
            let _ = process::signals::take_pending(1u64 << sig);
            continue;
        }
        // No restaurar aquí: si la señal estaba bloqueada en la máscara PREVIA,
        // volvería a bloquearse y la acción predeterminada nunca se entregaría.
        return (-4, 0);
    }
    esperar_senal(current_rsp, true)
}

pub(super) fn sys_rt_sigpending(uset_ptr: usize, sigsetsize: usize) -> i32 {
    if sigsetsize != 8 { return -22; }
    // La ABI nativa conserva su mapa de bits propio, sin la traslación Linux.
    sys_sigpending(uset_ptr)
}

pub(super) fn sys_rt_sigqueueinfo(pid: i32, sig: i32, uinfo_ptr: usize) -> i32 {
    if sig < 0 || sig > 64 {
        return -22; // -EINVAL
    }
    if uinfo_ptr == 0 || !verify_user_buffer(uinfo_ptr, 128) {
        return -14; // -EFAULT
    }
    if pid <= 0 {
        return -3; // -ESRCH
    }
    if process::process_by_pid(pid as u64).is_none() {
        return -3; // -ESRCH
    }
    // [CICLO 48] si_code (desplazamiento 8) y si_value (24) viajan hasta el
    // manejador SA_SIGINFO del destinatario. Un proceso no puede falsificar
    // codigos del nucleo (>= 0) hacia otros (EPERM), como en Linux.
    let mut raw = [0u8; 32];
    if paging::copy_from_user(&mut raw, uinfo_ptr, 32).is_err() { return -14; }
    let code = i32::from_ne_bytes([raw[8], raw[9], raw[10], raw[11]]);
    let value = u64::from_ne_bytes([raw[24], raw[25], raw[26], raw[27], raw[28], raw[29], raw[30], raw[31]]);
    let yo = process::current_process().map(|p| p.pid).unwrap_or(0);
    if code >= 0 && pid as u64 != yo { return -1; } // -EPERM
    // [T-162, RFC-0025] La regla de kill.
    match crate::process::signals::check_user_signal(pid as u64, sig as u32) {
        Err(e) => return e,
        Ok(false) => return 0, // pid 1 sin manejador: se descarta
        Ok(true) => {}
    }
    if sig == 0 { return 0; }
    crate::process::signals::raise_for_pid_res(pid as u64, sig as u32, code, value)
}

pub(super) fn sys_rt_sigtimedwait(uthese_ptr: usize, uinfo_ptr: usize, uts_ptr: usize,
                       sigsetsize: usize, linux: bool) -> i32 {
    if sigsetsize != 8 {
        return -22; // -EINVAL
    }
    if uthese_ptr == 0 || !verify_user_buffer(uthese_ptr, 8) {
        return -14; // -EFAULT
    }
    let mut espera_ticks: Option<u64> = None;
    if uts_ptr != 0 {
        if !verify_user_buffer(uts_ptr, 16) {
            return -14; // -EFAULT
        }
        let mut ts_buf = [0u8; 16];
        if paging::copy_from_user(&mut ts_buf, uts_ptr, 16).is_err() {
            return -14;
        }
        let tv_sec = i64::from_ne_bytes(ts_buf[0..8].try_into().unwrap_or_default());
        let tv_nsec = i64::from_ne_bytes(ts_buf[8..16].try_into().unwrap_or_default());
        if tv_nsec < 0 || tv_nsec >= 1_000_000_000 || tv_sec < 0 {
            return -22; // -EINVAL
        }
        espera_ticks = Some(crate::time::pit::ticks_relativos((tv_sec as u64).saturating_mul(1_000_000_000).saturating_add(tv_nsec as u64)));
    }
    let mut set_b = [0u8; 8];
    if paging::copy_from_user(&mut set_b, uthese_ptr, 8).is_err() { return -14; }
    let mut set = u64::from_ne_bytes(set_b);
    if linux {
        // La 64 tiene almacenamiento de máscara, pero todavía no se puede
        // encolar/entregar. No simular que sigtimedwait sabe consumirla.
        if set & (1u64 << 63) != 0 { return -22; }
        set = linux_sigset_interna(set);
    }
    if uinfo_ptr != 0 && !verify_user_buffer(uinfo_ptr, 128) { return -14; }
    // [CICLO 48] Espera REAL sobre las senales pendientes (bitmap + cola RT):
    // consume la de menor numero del conjunto y entrega su siginfo (origen,
    // si_code, si_value). Sin plazo: tope de seguridad de 10 s (-EAGAIN).
    let inicio = crate::time::pit::ticks();
    let tope = inicio.wrapping_add(espera_ticks.unwrap_or(1000).min(1000));
    loop {
        if let Some((sig, origen)) = crate::process::signals::take_pending(set) {
            if uinfo_ptr != 0 {
                let mut info = [0u8; 128];
                info[0..4].copy_from_slice(&(sig as i32).to_ne_bytes());
                info[8..12].copy_from_slice(&origen.code.to_ne_bytes());
                info[16..20].copy_from_slice(&origen.pid.to_ne_bytes());
                info[20..24].copy_from_slice(&origen.uid.to_ne_bytes());
                info[24..32].copy_from_slice(&origen.value.to_ne_bytes());
                if paging::copy_to_user(uinfo_ptr, &info).is_err() { return -14; }
            }
            return sig as i32;
        }
        if espera_ticks == Some(0) || crate::time::pit::ticks() >= tope { return -11; } // -EAGAIN
        // Sólo una señal entregable, no ignorada y ajena al conjunto causa
        // EINTR. La del conjunto se consume en la próxima vuelta; excluirla
        // evita una carrera si llegó justo después de tomar_pendiente().
        if crate::process::signals::signal_interrupts_outside(set) { return -4; }
        crate::process::scheduler::wait_hlt_preemptible();
    }
}

pub(super) fn sys_rt_tgsigqueueinfo(tgid: i32, tid: i32, sig: i32, uinfo_ptr: usize) -> i32 {
    if sig < 0 || sig > 64 {
        return -22; // -EINVAL
    }
    if uinfo_ptr == 0 || !verify_user_buffer(uinfo_ptr, 128) {
        return -14; // -EFAULT
    }
    if tgid <= 0 || tid <= 0 {
        return -3; // -ESRCH
    }
    if process::process_by_pid(tgid as u64).is_none() {
        return -3; // -ESRCH
    }
    // [T-162, RFC-0025] La regla de kill (antes, sin credenciales).
    match process::signals::kill_from_user(tgid as i64, sig) {
        Ok(_) => 0,
        Err(e) => e,
    }
}
