//! Procesos: `fork` y `clone`, espera de hijos, `kill`, rebobinado de llamadas, `prctl`, pidfd y `arch_prctl`.
//!
//! Separado de `syscall/mod.rs` sin cambios en el código (T-076).

use super::*;

pub(super) fn sys_fork(current_rsp: u64) -> i64 {
    process::retry_pending_mms(); // [T-207] espacios de Zombie pendientes
    match process::process_fork(current_rsp) {
        Some(child_pid) => child_pid as i64,
        None => -11,
    }
}

pub const CLONE_VM: u64 = 0x00000100;
pub const CLONE_FS: u64 = 0x00000200;
pub const CLONE_FILES: u64 = 0x00000400;
pub const CLONE_SIGHAND: u64 = 0x00000800;
pub const CLONE_THREAD: u64 = 0x00010000;
pub const CLONE_SETTLS: u64 = 0x00080000;
pub const CLONE_PARENT_SETTID: u64 = 0x00100000;
pub const CLONE_CHILD_CLEARTID: u64 = 0x00200000;
pub const CLONE_CHILD_SETTID: u64 = 0x01000000;

crate::mem::plain::plain_struct! {
    #[repr(C)]
    #[derive(Clone, Copy, Default)]
    pub struct LinuxCloneArgs {
        pub flags: u64,
        pub pidfd: u64,
        pub child_tid: u64,
        pub parent_tid: u64,
        pub exit_signal: u64,
        pub stack: u64,
        pub stack_size: u64,
        pub tls: u64,
        pub set_tid: u64,
        pub set_tid_size: u64,
        pub cgroup: u64,
    }
}

pub(super) fn sys_clone(flags: u64, child_stack: usize, ptid_ptr: usize, ctid_ptr: usize, new_tls: usize, current_rsp: u64) -> i64 {
    // [T-005] Hilo real: CLONE_VM|CLONE_THREAD (lo que emiten pthread_create de
    // musl y glibc, y std::thread de Rust). CLONE_THREAD exige CLONE_SIGHAND, y
    // CLONE_SIGHAND exige CLONE_VM (EINVAL en Linux).
    if flags & CLONE_THREAD != 0 && flags & CLONE_SIGHAND == 0 { return -22; }
    if flags & CLONE_SIGHAND != 0 && flags & CLONE_VM == 0 { return -22; }
    let is_thread = flags & CLONE_VM != 0 && flags & CLONE_THREAD != 0;
    if is_thread && child_stack == 0 { return -22; }
    let set_child_tid = if flags & CLONE_CHILD_SETTID != 0 { ctid_ptr } else { 0 };
    let clear_child_tid = if flags & CLONE_CHILD_CLEARTID != 0 { ctid_ptr } else { 0 };
    let child_pid = if is_thread {
        let tls = if flags & CLONE_SETTLS != 0 { new_tls as u64 } else {
            process::current_process().map(|p| p.fs_base).unwrap_or(0)
        };
        match process::process_clone_thread(current_rsp, child_stack, tls, set_child_tid, clear_child_tid) {
            Some(tid) => tid as i64,
            None => return -11,
        }
    } else {
        let tls = if flags & CLONE_SETTLS != 0 { Some(new_tls as u64) } else { None };
        match process::process_fork_with_stack(current_rsp, child_stack, set_child_tid, clear_child_tid, tls) {
            Some(pid) => pid as i64,
            None => return -11, // -EAGAIN
        }
    };
    // PARENT_SETTID es la única escritura que pertenece al padre. Tras fork,
    // el destino puede ser COW y hay que resolverlo antes de escribir.
    if (flags & CLONE_PARENT_SETTID) != 0 && ptid_ptr != 0 {
        let _ = paging::write_remote_user(paging::read_cr3(), ptid_ptr, &(child_pid as i32).to_le_bytes());
    }
    child_pid
}

pub(super) fn sys_clone3(uargs: usize, size: usize, current_rsp: u64) -> i64 {
    if size < core::mem::size_of::<LinuxCloneArgs>() {
        return -22; // -EINVAL
    }
    if uargs == 0 || !verify_user_buffer(uargs, size) {
        return -14; // -EFAULT
    }

    let mut args = LinuxCloneArgs::default();
    let bytes = crate::mem::plain::as_bytes_mut(&mut args);
    if paging::copy_from_user(bytes, uargs, core::mem::size_of::<LinuxCloneArgs>()).is_err() {
        return -14;
    }

    // clone3: `stack` es la dirección MÁS BAJA de la pila y `stack_size` su
    // tamaño; el RSP inicial del hijo es la suma (en clone(2) clásico el
    // argumento ya es el tope). Sin esto, el primer `push` del hilo caía
    // justo debajo de la región (#PF en CR2 = stack - 8).
    let cap = if args.stack != 0 && args.stack_size != 0 { args.stack + args.stack_size } else { args.stack };
    sys_clone(
        args.flags,
        cap as usize,
        args.parent_tid as usize,
        args.child_tid as usize,
        args.tls as usize,
        current_rsp,
    )
}

/// [FRENTE C-4] Valor centinela: el syscall debe REINICIARSE cuando el proceso
/// vuelva a ejecutarse (el despachador vuelve a poner el numero de syscall en
/// RAX y `rewind_syscall_entry` ya dejo RIP sobre la instruccion de entrada).
pub const SYSCALL_RESTART: i64 = i64::MIN + 7;

/// [FRENTE C-4] Rebobina RIP del frame de Ring 3 a la instruccion que entro
/// al nucleo (`int 0x80` = CD 80 o `syscall` = 0F 05, ambas de 2 bytes) para
/// que, al reanudarse el proceso, la llamada se ejecute de nuevo completa.
/// Antes, un `waitpid` bloqueante devolvia 0 al despertar (el valor que el
/// despachador escribio en el frame antes de conmutar) y el zombi nunca se
/// recogia: tras ~14 hijos se agotaba la tabla de procesos (fork -> -1).
///
/// [T-166] Casi siempre se llama DESPUÉS de `schedule_from_syscall`, que ya
/// cargó el CR3 del proceso entrante. Antes la instrucción se leía con
/// `copy_from_user`, es decir, en el espacio del OTRO proceso: si allí no había
/// nada en esa dirección no se rebobinaba y la llamada volvía con 0 (un futex
/// con plazo daba 0 en vez de `ETIMEDOUT`; `rt_sigsuspend`, `-EINTR` sin
/// señal). Entre procesos de un mismo `fork` no se notaba (mismo código en las
/// mismas direcciones); con `/bin/init` corriendo en la misma CPU, sí (TEST
/// 4924). Ahora se lee en las tablas de `owner_cr3`, el espacio dueño del marco,
/// que el llamador toma antes de ceder la CPU.
pub(super) fn rewind_syscall_entry(current_rsp: u64, owner_cr3: u64) -> bool {
    use crate::process::signals::FRAME_RIP;
    if current_rsp == 0 { return false; }
    let rip_ptr = (current_rsp as usize + FRAME_RIP) as *mut u64;
    // SAFETY: `current_rsp` es el marco guardado del proceso en curso en su pila del núcleo (lo pasa el
    // despachador de syscalls): KERNEL_FRAME_SIZE bytes vivos mientras dura la llamada, y
    // `FRAME_RIP` cae dentro. `read/write_unaligned`: el stub no promete alineamiento.
    // `current_rsp != 0` se comprueba arriba.
    let rip = unsafe { core::ptr::read_unaligned(rip_ptr) } as usize;
    if rip < 2 { return false; }
    let opcode = [user_byte_in(owner_cr3, rip - 2), user_byte_in(owner_cr3, rip - 1)];
    if opcode == [Some(0xCD), Some(0x80)] || opcode == [Some(0x0F), Some(0x05)] {
        // SAFETY: el mismo marco que arriba; `rip >= 2` se comprueba arriba.
        unsafe { core::ptr::write_unaligned(rip_ptr, (rip - 2) as u64); }
        true
    } else {
        false
    }
}

/// [T-166] Byte de usuario en `vaddr` del espacio `cr3`, cargado o no: se
/// traduce con sus tablas y se lee por el alias del núcleo de la página física.
/// `None` si la página no está presente o no es de usuario.
fn user_byte_in(cr3: u64, vaddr: usize) -> Option<u8> {
    let (phys, flags) = paging::translate(cr3, vaddr)?;
    if flags & paging::USER == 0 { return None; }
    // SAFETY: `translate` acaba de dar una página presente y de usuario del espacio `cr3`, que
    // sigue vivo (su dueño está bloqueado en esta syscall y no puede desmapearla); el alias de
    // `phys_to_virt` cubre la RAM física y se lee un solo byte, sin alineamiento que respetar.
    Some(unsafe { core::ptr::read_volatile(paging::phys_to_virt(phys) as *const u8) })
}

pub(super) fn sys_waitpid(target_pid: i64, status_ptr: usize, options: u32, current_rsp: u64) -> (i64, u64) {
    sys_wait4(target_pid, status_ptr, options, 0, current_rsp)
}

/// [2.2.0] wait4 con `struct rusage` del hijo recogido (antes se ignoraba el
/// cuarto argumento y el buffer del llamador quedaba sin escribir).
pub(super) fn sys_wait4(target_pid: i64, status_ptr: usize, options: u32, rusage_ptr: usize, current_rsp: u64) -> (i64, u64) {
    process::retry_pending_mms(); // [T-207] espacios de Zombie pendientes
    let write_rusage = |wpid: u64| {
        if rusage_ptr != 0 && verify_user_buffer(rusage_ptr, core::mem::size_of::<RUsage>()) {
            let ru = child_rusage(wpid);
            let b = crate::mem::plain::as_bytes(&ru);
            let _ = paging::copy_to_user(rusage_ptr, b);
        }
    };
    let (cur_pid, cur_pgid) = match process::current_process() {
        Some(p) => (p.pid, p.pgid),
        None => return (-3, 0),
    };

    // [CICLO v6.x] `waitpid` de job control completo: además de hijos
    // terminados (zombies) se reportan las PARADAS de los procesos que este
    // proceso está trazando — con o sin `WUNTRACED`, como hace un depurador
    // real — escritas en el formato POSIX `(señal << 8) | 0x7f`.
    let want_stops = (options & 2) != 0 || (options & 4) != 0;
    let (found_child, waitable) = process::find_waitable(cur_pid, target_pid, cur_pgid, want_stops);

    if let Some((wpid, status, is_stop)) = waitable {
        if status_ptr != 0 && verify_user_buffer(status_ptr, core::mem::size_of::<i32>()) {
            let code_bytes = status.to_le_bytes();
            let _ = paging::copy_to_user(status_ptr, &code_bytes);
        }
        write_rusage(wpid);
        if !is_stop {
            exec_profile::bucket(Some((&exec_profile::ZOMBIE_MARK, 2)), wpid, None);
            process::process_exit(wpid, status);
        }
        return (wpid as i64, 0);
    }

    if !found_child {
        return (-10, 0); // -ECHILD: no hay hijos que esperar
    }

    // POSIX WNOHANG = 1: if child is running and caller requested non-blocking, return 0 immediately
    if (options & 1) != 0 {
        return (0, 0);
    }

    // [MILESTONE2] Una senal entregable con manejador instalado (SIGCHLD de libuv, o
    // cualquiera que la aplicacion haya puesto) rompe la espera con EINTR, como
    // en Linux: el proceso vuelve a Ring 3, corre su manejador, recolecta al
    // hijo y llama otra vez. Antes se dormia aqui y el SIGCHLD no lo sacaba
    // (solo despertaba a quien estaba en `sig_suspend`), de modo que
    // `cmake -E cmake_autogen` se quedaba esperando a un hijo ya muerto.
    if process::signals::signal_interrupts() { return (-4, 0); }
    // [FIX EXIT-DEADLOCK-2] Re-escaneo + dormir ATÓMICOS bajo la tabla. Sin
    // esto, un hijo que publica su Zombie entre el `find_waitable` inicial y el
    // `Blocked` ve al padre Running, no lo despierta, y el padre duerme para
    // siempre (lost wakeup; firma v11: el exit de ninja completa todo su camino
    // pero nunca llega `PROC: exit` del reap). La publicación de Zombie y los
    // kills ocurren bajo la tabla: o los vemos aquí (re-escaneo/señal) o nos
    // verán `Blocked` y nos despertarán. `lock_irqsave` porque el tick puede
    // tomar la tabla (`consume_pending_wake`).
    {
        let guard = process::PROCESS_TABLE.lock_irqsave();
        let (_found, waitable) = process::find_waitable_saved(
            &guard, cur_pid, target_pid, cur_pgid, want_stops,
        );
        if let Some((wpid, status, is_stop)) = waitable {
            drop(guard);
            if status_ptr != 0 && verify_user_buffer(status_ptr, core::mem::size_of::<i32>()) {
                let code_bytes = status.to_le_bytes();
                let _ = paging::copy_to_user(status_ptr, &code_bytes);
            }
            write_rusage(wpid);
            if !is_stop {
                exec_profile::bucket(Some((&exec_profile::ZOMBIE_MARK, 2)), wpid, None);
                process::process_exit(wpid, status);
            }
            return (wpid as i64, 0);
        }
        if process::signals::signal_interrupts_saved(&guard, 0) {
            drop(guard);
            return (-4, 0);
        }
        if let Some(cur) = guard.current_process_ref() {
            cur.state = process::ProcessState::Blocked;
            // [T-190, RFC-0025] Una señal entregable lo despierta: al repetir
            // `waitpid` (rebobinado) la comprobación de arriba devuelve EINTR y la
            // señal se entrega (SIGKILL lo termina). Antes sólo lo sacaba la
            // muerte de un hijo: `kill -9` a un padre esperando no hacía nada.
            cur.interruptible_wait = crate::process::WAIT_SIGNAL;
        }
    }
    // [FRENTE C-4] Al despertar, el proceso repetira `waitpid` desde el
    // principio y recogera al zombi por la via rapida de arriba.
    let restart = rewind_syscall_entry(current_rsp, paging::read_cr3());
    let cs = saved_cs_from_rsp(current_rsp);
    let new_rsp = process::schedule_from_syscall(current_rsp, cs);
    if new_rsp == 0 {
        resume_current_running();
    }
    (if restart { SYSCALL_RESTART } else { 0 }, new_rsp)
}

/// `kill(2)`; también `tkill`/`tgkill` de la ABI Linux y `pidfd_send_signal`.
/// [T-162, RFC-0025] Con la regla de permisos de Linux y el pid 1 protegido
/// (`signals::kill_from_user`).
pub(super) fn sys_kill(target_pid_raw: u64, sig: i32) -> i32 {
    match process::signals::kill_from_user(target_pid_raw as i64, sig) {
        Ok(_) => 0,
        Err(e) => e, // -EINVAL, -ESRCH o -EPERM
    }
}

pub(super) fn sys_prctl(option: i32, arg2: u64, _arg3: u64, _arg4: u64, _arg5: u64) -> i64 {
    match option {
        15 => { // PR_SET_NAME
            let name_ptr = arg2 as usize;
            if !verify_user_string(name_ptr, 16) {
                return -14; // -EFAULT
            }
            let mut buf = [0u8; 16];
            let len = match paging::copy_from_user(&mut buf, name_ptr, 16) {
                Ok(n) => n,
                Err(()) => return -14,
            };
            let actual_len = buf.iter().position(|&b| b == 0).unwrap_or(len);
            if let Some(proc) = process::current_process() {
                proc.name = [0u8; 32];
                proc.name[..actual_len].copy_from_slice(&buf[..actual_len]);
                proc.name_len = actual_len;
                0
            } else {
                -1
            }
        }
        16 => { // PR_GET_NAME
            let name_ptr = arg2 as usize;
            if !verify_user_buffer(name_ptr, 16) {
                return -14; // -EFAULT
            }
            if let Some(proc) = process::current_process() {
                let mut buf = [0u8; 16];
                let len = proc.name_len.min(15);
                buf[..len].copy_from_slice(&proc.name[..len]);
                if paging::copy_to_user(name_ptr, &buf).is_ok() {
                    0
                } else {
                    -14
                }
            } else {
                -1
            }
        }
        3 => 1, // PR_GET_DUMPABLE
        4 => {  // PR_SET_DUMPABLE
            if arg2 > 1 { -22 } else { 0 }
        }
        1 => {  // PR_SET_PDEATHSIG
            if arg2 > 63 { -22 } else { 0 }
        }
        // [T-159, RFC-0025] PR_SET_PTRACER (Yama): 0 retira la autorización,
        // PR_SET_PTRACER_ANY (-1) deja trazar a cualquiera con las mismas
        // credenciales y un pid, a ese proceso y a sus descendientes. Un pid que
        // no existe da EINVAL. Se guarda en el líder del grupo.
        0x5961_6d61 => {
            let arg_value = if arg2 == 0 || arg2 == u64::MAX {
                arg2
            } else {
                match process::process_by_pid(arg2) {
                    Some(t) if t.state != process::ProcessState::Dead && t.state != process::ProcessState::Zombie => t.tgid,
                    _ => return -22,
                }
            };
            let Some(p) = process::current_process() else { return -1 };
            let tgid = p.tgid;
            match process::process_by_pid(tgid) {
                Some(l) if l.state != process::ProcessState::Dead => l.ptracer_authorized = arg_value,
                _ => p.ptracer_authorized = arg_value,
            }
            0
        }
        // [T-208] PR_SET_CHILD_SUBREAPER: los descendientes huérfanos pasan a
        // este proceso en vez de al pid 1 (ver `process::reap_orphans`).
        36 => if process::set_child_subreaper(arg2 != 0) { 0 } else { -3 },
        // [T-208] PR_GET_CHILD_SUBREAPER: escribe 0 o 1 en el `int *` de arg2.
        37 => {
            let value = process::is_child_subreaper() as i32;
            if !verify_user_buffer(arg2 as usize, 4)
                || paging::copy_to_user(arg2 as usize, &value.to_ne_bytes()).is_err()
            {
                return -14; // -EFAULT
            }
            0
        }
        _ => -22, // -EINVAL
    }
}

pub(super) fn sys_tgkill(tgid: i32, tid: i32, sig: i32) -> i64 {
    if sig < 0 || sig > 63 || tid <= 0 {
        return -22; // -EINVAL
    }
    let cur_pid = process::current_process().map(|p| p.pid).unwrap_or(0) as i32;
    if tgid != -1 && tgid != cur_pid && tgid != tid {
        // Target thread group check
    }
    let target_proc = match process::process_by_pid(tid as u64) {
        Some(p) => p,
        None => return -3, // -ESRCH
    };
    let _ = target_proc;
    // [T-162, RFC-0025] La misma regla que kill (también con la señal 0).
    match crate::process::signals::check_user_signal(tid as u64, sig as u32) {
        Err(e) => return e as i64,
        Ok(false) => return 0, // pid 1 sin manejador: se descarta
        Ok(true) => {}
    }
    if sig == 0 {
        return 0;
    }
    if crate::process::signals::raise_for_pid(tid as u64, sig as u32) { 0 } else { -3 }
}

pub(super) fn sys_pidfd_open(pid: i32, flags: u32) -> i64 {
    if pid <= 0 {
        return -22; // -EINVAL
    }
    if (flags & !PIDFD_NONBLOCK) != 0 {
        return -22; // -EINVAL
    }
    if process::process_by_pid(pid as u64).is_none() {
        return -3; // -ESRCH
    }
    let proc = match process::current_process() {
        Some(p) => p,
        None => return -9,
    };
    let mut entry = process::FdEntry::new(process::FdType::PidFd(pid as u32));
    if (flags & PIDFD_NONBLOCK) != 0 {
        entry.flags |= 0x800;
    }
    match process::fd_alloc(proc, entry) {
        Some(fd) => fd as i64,
        None => -24, // -EMFILE
    }
}

pub(super) fn sys_pidfd_send_signal(pidfd: i32, sig: i32, info_ptr: usize, flags: u32) -> i64 {
    let _ = info_ptr;
    if flags != 0 {
        return -22; // -EINVAL
    }
    if sig < 0 || sig > 64 {
        return -22; // -EINVAL
    }
    if pidfd < 0 || pidfd as usize >= process::MAX_FDS {
        return -9; // -EBADF
    }
    let proc = match process::current_process() {
        Some(p) => p,
        None => return -9,
    };
    let fde = match process::fd_get(proc, pidfd as usize) {
        Some(e) => e,
        None => return -9,
    };
    let target_pid = match fde.fd_type {
        process::FdType::PidFd(p) => p,
        _ => return -9, // -EBADF
    };

    if sig == 0 {
        // [T-162, RFC-0025] La señal 0 también pide permiso (EPERM).
        match crate::process::signals::check_user_signal(target_pid as u64, 0) {
            Ok(_) => 0,
            Err(e) => e as i64, // -ESRCH o -EPERM
        }
    } else {
        sys_kill(target_pid as u64, sig) as i64
    }
}

pub(super) fn sys_kcmp(pid1: i64, pid2: i64, ktype: i32, idx1: u64, idx2: u64) -> i32 {
    if pid1 < 0 || pid2 < 0 || ktype < 0 || ktype > 4 {
        return -22; // -EINVAL
    }
    if process::get_process_snapshot(pid1 as u64).is_none() || process::get_process_snapshot(pid2 as u64).is_none() {
        return -3; // -ESRCH
    }
    // [T-159, RFC-0025] La regla de lectura sobre los dos (Linux exige
    // PTRACE_MODE_READ_REALCREDS): antes se comparaban procesos de cualquiera.
    for p in [pid1, pid2] {
        if let Err(e) = process_access::check(p as u64, process_access::Mode::Read) {
            return e as i32;
        }
    }
    if pid1 == pid2 {
        if ktype == KCMP_FILE {
            if idx1 == idx2 { 0 } else { 1 }
        } else {
            0 // Same process shares same VM, FILES, FS, SIGHAND
        }
    } else {
        1 // Different processes
    }
}

pub(super) fn sys_personality(new_personality: u64) -> i32 {
    // [2.2.0] Guardada por proceso: 0xffffffff consulta, cualquier otro valor la
    // fija; siempre devuelve la anterior (antes, 0 sin guardar nada).
    let p = match process::current_process() { Some(p) => p, None => return -3 };
    let previous = p.personality;
    if new_personality as u32 != 0xFFFF_FFFF {
        p.personality = new_personality as u32;
    }
    previous as i32
}

pub(super) fn sys_pidfd_getfd(pidfd: i32, target_fd: i32, flags: u32) -> i32 {
    if flags != 0 { return -22; } // -EINVAL
    if target_fd < 0 || target_fd as usize >= process::MAX_FDS { return -9; } // -EBADF
    if pidfd < 0 || pidfd as usize >= process::MAX_FDS { return -9; }
    let cur_proc = match process::current_process() {
        Some(p) => p,
        None => return -9,
    };
    let fde = match process::fd_get(cur_proc, pidfd as usize) {
        Some(e) => e,
        None => return -9,
    };
    let target_pid = match fde.fd_type {
        process::FdType::PidFd(p) => p as u64,
        _ => return -9,
    };
    // [T-159, RFC-0025] La regla de ptrace (PTRACE_MODE_ATTACH_REALCREDS), antes
    // de mirar el descriptor: antes se copiaba cualquier fd de cualquier proceso.
    if let Err(e) = process_access::check(target_pid, process_access::Mode::Trace) {
        return e as i32;
    }
    let mut cloned_entry = match process::clone_fd_from_pid(target_pid, target_fd as usize) {
        Some(e) => e,
        None => return -9,
    };
    // [2.2.0] Como Linux: el fd nuevo nace con FD_CLOEXEC (y comparte la
    // descripción, posición incluida, con el del otro proceso).
    cloned_entry.flags |= 1;
    match process::fd_alloc(cur_proc, cloned_entry) {
        Some(new_fd) => new_fd as i32,
        None => -24, // -EMFILE
    }
}

/// [2.2.0] `restart_syscall`: reanuda la espera que dejó un bloque de reinicio
/// (`syscall/sleep.rs`: un sueño parado por SIGSTOP o despertado en falso) hasta
/// su plazo original. Sin bloque, -EINTR como Linux (antes devolvía 0 siempre).
pub(super) fn sys_restart_syscall(current_rsp: u64) -> (i64, u64) {
    let block = process::current_process()
        .and_then(|p| if p.sleep_restart && p.sleep_end != 0 { Some((p.sleep_end, p.sleep_req, p.sleep_rem)) } else { None });
    match block {
        Some((end, req, rem)) => sleep::sleep_until(end, req, rem, current_rsp),
        None => (-4, 0), // -EINTR
    }
}

pub(super) fn sys_set_tid_address(tidptr: usize) -> i32 {
    if tidptr != 0 && !verify_user_buffer(tidptr, 4) {
        return -14; // -EFAULT
    }
    let proc = match process::current_process() {
        Some(p) => p,
        None => return 1,
    };
    proc.clear_child_tid = tidptr as u64; // [T-005] se limpia y despierta al morir el hilo
    proc.pid as i32
}

pub(super) fn sys_arch_prctl(code: i32, addr: usize) -> i32 {
    match code {
        0x1001 => { // ARCH_SET_GS
            if addr >= 0x0000_8000_0000_0000 {
                return -14; // -EFAULT
            }
            // SAFETY: escribe la base de GS de usuario (KERNEL_GS_BASE: `swapgs` la intercambia al volver) en ring 0; `addr` es canónica (< 0x8000_0000_0000,
            // comprobado arriba), así que `wrmsr` no da #GP. No toca memoria de Rust.
            unsafe {
                let low = addr as u32;
                let high = (addr >> 32) as u32;
                core::arch::asm!("wrmsr", in("ecx") 0xC0000102u32, in("eax") low, in("edx") high, options(nostack, preserves_flags));
            }
            0
        }
        0x1002 => { // ARCH_SET_FS
            if addr >= 0x0000_8000_0000_0000 {
                return -14; // -EFAULT
            }
            if let Some(proc) = process::current_process() {
                proc.fs_base = addr as u64;
            }
            // SAFETY: escribe la base de FS en ring 0; `addr` es canónica (< 0x8000_0000_0000,
            // comprobado arriba), así que `wrmsr` no da #GP. No toca memoria de Rust.
            unsafe {
                let low = addr as u32;
                let high = (addr >> 32) as u32;
                core::arch::asm!("wrmsr", in("ecx") 0xC0000100u32, in("eax") low, in("edx") high, options(nostack, preserves_flags));
            }
            0
        }
        0x1003 => { // ARCH_GET_FS
            if addr == 0 || !verify_user_buffer(addr, 8) {
                return -14; // -EFAULT
            }
            // SAFETY: `rdmsr` de un MSR de arquitectura (siempre presente en x86-64) en ring 0; sin memoria.
            let val: u64 = unsafe {
                let low: u32;
                let high: u32;
                core::arch::asm!("rdmsr", in("ecx") 0xC0000100u32, out("eax") low, out("edx") high, options(nostack, preserves_flags));
                ((high as u64) << 32) | (low as u64)
            };
            if paging::copy_to_user(addr, &val.to_ne_bytes()).is_err() {
                return -14;
            }
            0
        }
        0x1004 => { // ARCH_GET_GS
            if addr == 0 || !verify_user_buffer(addr, 8) {
                return -14; // -EFAULT
            }
            // SAFETY: `rdmsr` de un MSR de arquitectura (siempre presente en x86-64) en ring 0; sin memoria.
            let val: u64 = unsafe {
                let low: u32;
                let high: u32;
                core::arch::asm!("rdmsr", in("ecx") 0xC0000102u32, out("eax") low, out("edx") high, options(nostack, preserves_flags));
                ((high as u64) << 32) | (low as u64)
            };
            if paging::copy_to_user(addr, &val.to_ne_bytes()).is_err() {
                return -14;
            }
            0
        }
        _ => -22, // -EINVAL
    }
}
