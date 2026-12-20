//! Espera sobre descriptores: `poll`, `ppoll`, `select` y `pselect6`.
//!
//! Separado de `syscall/mod.rs` sin cambios en el código (T-076).

use super::*;

pub(super) fn check_fd_poll(proc: &process::Process, fd: i32, events: i16) -> i16 {
    if fd < 0 {
        return 0; // POSIX ignores negative fd
    }
    let ufd = fd as usize;
    if ufd >= process::MAX_FDS {
        return POLLNVAL;
    }
    let entry = match &process::fd_table(proc)[ufd] {
        Some(e) => e,
        None => return POLLNVAL,
    };

    let mut revents = 0i16;

    match entry.fd_type {
        process::FdType::Stdin => {
            if events & POLLIN != 0 && stdin_tiene_datos() { revents |= POLLIN; }
        }
        process::FdType::Stdout | process::FdType::Stderr => {
            revents |= POLLOUT;
        }
        process::FdType::FsFile(_) | process::FdType::ProcFile(_) => {
            revents |= POLLIN | POLLOUT;
        }
        process::FdType::Device(info) => {
            match info.dev_type {
                process::DeviceType::Kbd => {
                    if crate::drivers::serial::rx_ready() {
                        revents |= POLLIN;
                    }
                }
                process::DeviceType::Drm => {
                    if crate::drivers::gpu::drm_device::tiene_eventos(info.pos) { revents |= POLLIN; }
                }
                process::DeviceType::Null | process::DeviceType::Block(_) | process::DeviceType::Zero | process::DeviceType::Urandom | process::DeviceType::Dsp | process::DeviceType::Tty
                | process::DeviceType::Recovery => {
                    revents |= POLLIN | POLLOUT;
                }
            }
        }
        process::FdType::PipeRead(pipe_id) => {
            let ptab = process::PIPE_TABLE.lock();
            if let Some(p) = ptab.pipes.get(pipe_id as usize) {
                if !p.in_use {
                    revents |= POLLHUP;
                } else {
                    if p.count > 0 {
                        revents |= POLLIN;
                    }
                    if p.writers == 0 {
                        revents |= POLLHUP;
                    }
                }
            } else {
                revents |= POLLNVAL;
            }
        }
        process::FdType::PipeWrite(pipe_id) => {
            let ptab = process::PIPE_TABLE.lock();
            if let Some(p) = ptab.pipes.get(pipe_id as usize) {
                if !p.in_use || p.readers == 0 {
                    revents |= POLLERR;
                } else if p.count < process::PIPE_BUF_SIZE {
                    revents |= POLLOUT;
                }
            } else {
                revents |= POLLNVAL;
            }
        }
        process::FdType::Socket(sock_id) => {
            let (can_read, can_write) = crate::net::socket::socket_poll_status(sock_id);
            if can_read {
                revents |= POLLIN;
            }
            if can_write {
                revents |= POLLOUT;
            }
        }
        process::FdType::SocketPairEnd { read_pipe, write_pipe } => {
            let ptab = process::PIPE_TABLE.lock();
            if let Some(p) = ptab.pipes.get(read_pipe as usize) {
                if p.count > 0 {
                    revents |= POLLIN;
                }
                if p.writers == 0 {
                    revents |= POLLHUP;
                }
            }
            if let Some(p) = ptab.pipes.get(write_pipe as usize) {
                if p.count < process::PIPE_BUF_SIZE {
                    revents |= POLLOUT;
                }
                if p.readers == 0 {
                    revents |= POLLERR;
                }
            }
        }
        process::FdType::EventFd(id) => {
            let table = process::EVENTFD_TABLE.lock();
            if let Some(ef) = table.fds.get(id as usize) {
                if ef.val > 0 {
                    revents |= POLLIN;
                }
                if ef.val < u64::MAX - 1 {
                    revents |= POLLOUT;
                }
            }
        }
        process::FdType::Epoll(_) => {}
        process::FdType::TimerFd(id) => {
            let table = process::TIMERFD_TABLE.lock();
            if let Some(tf) = table.fds.get(id as usize) {
                let cur = crate::time::pit::ticks();
                if tf.expirations > 0 || (tf.expire_ticks > 0 && cur >= tf.expire_ticks) {
                    revents |= POLLIN;
                }
            }
        }
        process::FdType::SignalFd(id) => {
            let table = process::SIGNALFD_TABLE.lock();
            if let Some(sf) = table.fds.get(id as usize) {
                if (process::current_sig_pending() & sf.mask) != 0 {
                    revents |= POLLIN;
                }
            }
        }
        process::FdType::PtyMaster(id) => {
            let ptab = process::PTY_TABLE.lock();
            if let Some(pty) = ptab.ptys.get(id as usize) {
                let pipes = process::PIPE_TABLE.lock();
                if let Some(p) = pipes.pipes.get(pty.master_pipe as usize) {
                    if p.count > 0 { revents |= POLLIN; }
                }
                if let Some(p) = pipes.pipes.get(pty.slave_pipe as usize) {
                    if p.count < process::PIPE_BUF_SIZE { revents |= POLLOUT; }
                }
            }
        }
        process::FdType::PtySlave(id) => {
            let ptab = process::PTY_TABLE.lock();
            if let Some(pty) = ptab.ptys.get(id as usize) {
                let pipes = process::PIPE_TABLE.lock();
                if let Some(p) = pipes.pipes.get(pty.slave_pipe as usize) {
                    if p.count > 0 { revents |= POLLIN; }
                }
                if let Some(p) = pipes.pipes.get(pty.master_pipe as usize) {
                    if p.count < process::PIPE_BUF_SIZE { revents |= POLLOUT; }
                }
            }
        }
        process::FdType::PidFd(target_pid) => {
            if let Some(target) = process::process_by_pid(target_pid as u64) {
                if target.state == process::ProcessState::Dead || target.state == process::ProcessState::Zombie {
                    revents |= POLLIN;
                }
            } else {
                revents |= POLLIN | POLLHUP;
            }
        }
        process::FdType::Inotify(id) => {
            if process::inotify_has_events(id) { revents |= POLLIN; }
        }
        process::FdType::IoUring(_) | process::FdType::Mq(_) | process::FdType::Fanotify(_) => {
            revents |= POLLIN | POLLOUT;
        }
    }

    (revents & events) | (revents & (POLLERR | POLLHUP | POLLNVAL))
}

// Retirar TODAS las instancias RT ignoradas desbloqueadas antes de dormir.
// Las bloqueadas se preservan para sigtimedwait; las llegadas posteriores se
// descartan en signals.rs mientras sig_suspend_activo permanece marcado.
fn poll_descartar_ignoradas() {
    loop {
        let (pendientes, bloqueadas) = process::signals::pending_and_blocked();
        let mut entregables = pendientes & !bloqueadas & !1u64;
        let mut retirada = false;
        while entregables != 0 {
            let sig = entregables.trailing_zeros();
            entregables &= !(1u64 << sig);
            let disp = process::signals::current_disposition(sig);
            if disp == process::signals::SIG_IGN || (disp == process::signals::SIG_DFL &&
                matches!(process::signals::default_action(sig), process::signals::DefaultAction::Ignore | process::signals::DefaultAction::Continue)) {
                let _ = process::signals::take_pending(1u64 << sig);
                retirada = true;
                break;
            }
        }
        if !retirada { break; }
    }
}

fn poll_restaurar_temporal() {
    if let Some(p) = process::current_process() {
        if p.sig_suspend_active {
            p.sig_blocked = p.sig_suspend_prev;
            p.sig_suspend_active = false;
        }
    }
}

// Núcleo compartido por poll/ppoll. None significa espera infinita; incluso con
// nfds=0 debe poder interrumpirse por una señal entregable. El reloj PIT tiene
// resolución de 10 ms y los plazos positivos se redondean hacia arriba.
// mascara_previa conserva la máscara anterior a ppoll; None indica que no hubo
// reemplazo y se debe mantener la actual.
fn poll_comun(fds_ptr: usize, nfds: usize, wait_ticks: Option<u64>, mascara_previa: Option<u64>) -> i32 {
    if nfds > 256 { return -22; } // límite actual de Portix
    let bytes_len = nfds * core::mem::size_of::<PollFd>();
    let mut kfds = alloc::vec![PollFd::default(); nfds];
    if bytes_len != 0 {
        if fds_ptr == 0 || !verify_user_buffer(fds_ptr, bytes_len) { return -14; }
        let bytes = crate::mem::plain::slice_as_bytes_mut(&mut kfds);
        if paging::copy_from_user(bytes, fds_ptr, bytes_len).is_err() { return -14; }
    }
    {
        let proc = match process::current_process() { Some(p) => p, None => return -3 };
        proc.sig_suspend_prev = mascara_previa.unwrap_or(proc.sig_blocked);
        proc.sig_suspend_active = true;
    }
    let start = crate::time::pit::ticks();
    let rc = loop {
        let mut ready = 0;
        if nfds != 0 {
            let proc = match process::current_process() { Some(p) => p, None => break -3 };
            for pfd in &mut kfds {
                pfd.revents = check_fd_poll(proc, pfd.fd, pfd.events);
                if pfd.revents != 0 { ready += 1; }
            }
        }
        let elapsed = crate::time::pit::ticks().wrapping_sub(start);
        // Al igual que poll Linux, descriptores listos o plazo cero preceden a
        // la comprobación de señales; no escribir revents en la ruta EINTR.
        if ready != 0 || wait_ticks.map(|t| elapsed >= t).unwrap_or(false) {
            if bytes_len != 0 {
                let bytes = crate::mem::plain::slice_as_bytes(&kfds);
                if paging::copy_to_user(fds_ptr, bytes).is_err() { break -14; }
            }
            break ready;
        }
        if process::signals::signal_interrupts() { break -4; }
        poll_descartar_ignoradas();
        crate::process::scheduler::wait_hlt_preemptible();
    };
    // En EINTR la máscara anterior se restaura al despachar la señal, no aquí.
    if rc != -4 { poll_restaurar_temporal(); }
    rc
}

pub(super) fn sys_poll(fds_ptr: usize, nfds: usize, timeout_ms: i32) -> i32 {
    let ticks = if timeout_ms < 0 { None } else { Some(crate::time::pit::ticks_relativos((timeout_ms as u64) * 1_000_000)) };
    poll_comun(fds_ptr, nfds, ticks, None)
}

// ── Syscalls 170-176: Advanced High-Performance Multiplexing & Vectored I/O ─

pub(super) fn sys_linux_ppoll(fds_ptr: usize, nfds: usize, tmo_ptr: usize,
                   sigmask_ptr: usize, sigsetsize: usize) -> i64 {
    sys_ppoll_con_mascara(fds_ptr, nfds, tmo_ptr, sigmask_ptr, true, sigsetsize)
}

// La ABI Linux usa señal N en bit N-1 y exige sigsetsize=8 si hay máscara;
// la nativa recibe directamente la representación interna (señal N en bit N)
// y no tiene argumento de tamaño. Ambas comparten instalación y restitución.
pub(super) fn sys_ppoll_con_mascara(fds_ptr: usize, nfds: usize, tmo_ptr: usize,
                         sigmask_ptr: usize, linux: bool, sigsetsize: usize) -> i64 {
    if sigmask_ptr == 0 {
        return sys_ppoll(fds_ptr, nfds, tmo_ptr, linux, None);
    }
    // La syscall Linux, a diferencia del wrapper de glibc, exige el tamaño
    // de la máscara del núcleo (8 bytes en x86-64), no sizeof(sigset_t)=128.
    if linux && sigsetsize != core::mem::size_of::<u64>() { return -22; }
    if !verify_user_buffer(sigmask_ptr, core::mem::size_of::<u64>()) { return -14; }
    let mut mask = 0u64;
    let bytes = crate::mem::plain::as_bytes_mut(&mut mask);
    if paging::copy_from_user(bytes, sigmask_ptr, 8).is_err() { return -14; }
    let mask = if linux { linux_sigset_interna(mask) } else { mask };
    let old = match process::sigprocmask(2, Some(mask)) {
        Ok((old, _)) => old,
        Err(e) => return e as i64,
    };
    let rc = sys_ppoll(fds_ptr, nfds, tmo_ptr, linux, Some(old));
    if rc == -4 {
        // poll_comun dejó la máscara temporal activa para construir el frame;
        // el handler la observa y sigreturn restaura la anterior.
        rc
    } else {
        // También cubre errores anteriores a la entrada en poll_comun.
        match process::sigprocmask(2, Some(old)) {
            Ok(_) => rc,
            Err(e) => e as i64,
        }
    }
}

fn sys_ppoll(fds_ptr: usize, nfds: usize, tmo_ptr: usize,
             actualizar_linux: bool, mascara_previa: Option<u64>) -> i64 {
    let duration_ns = if tmo_ptr != 0 {
        if !verify_user_buffer(tmo_ptr, core::mem::size_of::<Timespec>()) { return -14; }
        let mut ts = Timespec { tv_sec: 0, tv_nsec: 0 };
        let bytes = crate::mem::plain::as_bytes_mut(&mut ts);
        if paging::copy_from_user(bytes, tmo_ptr, bytes.len()).is_err() { return -14; }
        if ts.tv_nsec < 0 || ts.tv_nsec >= 1_000_000_000 || ts.tv_sec < 0 { return -22; }
        // u128 evita que un plazo Linux válido se convierta en negativo al
        // reducirlo a milisegundos i32. La espera se satura sólo en ticks.
        Some((ts.tv_sec as u128) * 1_000_000_000 + (ts.tv_nsec as u128))
    } else { None };
    let ticks = duration_ns.map(|ns| crate::time::pit::ticks_relativos(ns.min(u64::MAX as u128) as u64));
    let start = crate::time::pit::ticks();
    let rc = poll_comun(fds_ptr, nfds, ticks, mascara_previa);
    if actualizar_linux {
        if let Some(ns) = duration_ns {
            // La syscall raw Linux actualiza el tiempo restante; glibc usa
            // una copia local y no modifica el timespec de su llamador.
            let elapsed = crate::time::pit::ticks().wrapping_sub(start) as u128 * (SELECT_TICK_NS as u128);
            let remain = ns.saturating_sub(elapsed);
            let ts = Timespec { tv_sec: (remain / 1_000_000_000) as i64,
                                tv_nsec: (remain % 1_000_000_000) as i64 };
            let bytes = crate::mem::plain::as_bytes(&ts);
            // Linux conserva el resultado de poll si el timespec se pudo leer
            // pero no escribir (sticky timeout), incluso si era EINTR. No
            // cancelar la máscara temporal ni impedir el despacho del handler.
            let _ = paging::copy_to_user(tmo_ptr, bytes);
        }
    }
    rc as i64
}

// Select de propósito general sobre el mismo estado de readiness que poll.
// Límite ABI de fd_set: 1024; Portix puede mantener MAX_FDS abiertos.
const SELECT_MAX: usize = 1024;
const SELECT_WORDS: usize = SELECT_MAX / 64;
const SELECT_TICK_NS: u64 = 10_000_000; // PIT a 100 Hz

fn select_leer_set(ptr: usize, nbytes: usize) -> Result<[u64; SELECT_WORDS], i32> {
    let mut set = [0u64; SELECT_WORDS];
    if ptr != 0 && nbytes != 0 {
        if !verify_user_buffer(ptr, nbytes) { return Err(-14); }
        let bytes = &mut crate::mem::plain::slice_as_bytes_mut(&mut set)[..nbytes];
        if paging::copy_from_user(bytes, ptr, nbytes).is_err() { return Err(-14); }
    }
    Ok(set)
}

fn select_escribir_set(ptr: usize, nbytes: usize, set: &[u64; SELECT_WORDS]) -> Result<(), i32> {
    if ptr != 0 && nbytes != 0 {
        let bytes = &crate::mem::plain::slice_as_bytes(set)[..nbytes];
        if paging::copy_to_user(ptr, bytes).is_err() { return Err(-14); }
    }
    Ok(())
}

fn select_timeout(ptr: usize, nanosegundos: bool) -> Result<Option<u64>, i32> {
    if ptr == 0 { return Ok(None); }
    let mut b = [0u8; 16];
    if !verify_user_buffer(ptr, b.len()) || paging::copy_from_user(&mut b, ptr, 16).is_err() {
        return Err(-14);
    }
    let secs = i64::from_ne_bytes(b[..8].try_into().unwrap_or_default());
    let frac = i64::from_ne_bytes(b[8..].try_into().unwrap_or_default());
    let base = if nanosegundos { 1_000_000_000 } else { 1_000_000 };
    if secs < 0 || frac < 0 || frac >= base { return Err(-22); }
    let ns = (secs as u64).saturating_mul(1_000_000_000)
        .saturating_add(if nanosegundos { frac as u64 } else { (frac as u64) * 1000 });
    Ok(Some(ns))
}

fn select_actualizar_timeout(ptr: usize, ns: u64, nanosegundos: bool) -> Result<(), i32> {
    if ptr == 0 { return Ok(()); }
    let secs = (ns / 1_000_000_000) as i64;
    let frac = if nanosegundos { ns % 1_000_000_000 } else { (ns % 1_000_000_000) / 1000 } as i64;
    let mut b = [0u8; 16];
    b[..8].copy_from_slice(&secs.to_ne_bytes());
    b[8..].copy_from_slice(&frac.to_ne_bytes());
    if paging::copy_to_user(ptr, &b).is_err() { Err(-14) } else { Ok(()) }
}

fn select_comun(nfds: i32, rd: usize, wr: usize, ex: usize, timeout: usize, nano: bool) -> i32 {
    if nfds < 0 || nfds as usize > SELECT_MAX { return -22; }
    let n = nfds as usize;
    let nbytes = ((n + 63) / 64) * 8;
    let r = match select_leer_set(rd, nbytes) { Ok(v) => v, Err(e) => return e };
    let w = match select_leer_set(wr, nbytes) { Ok(v) => v, Err(e) => return e };
    let x = match select_leer_set(ex, nbytes) { Ok(v) => v, Err(e) => return e };
    let duration = match select_timeout(timeout, nano) { Ok(v) => v, Err(e) => return e };
    let wait = duration.map(crate::time::pit::ticks_relativos);
    let start = crate::time::pit::ticks();
    loop {
        let proc = match process::current_process() { Some(p) => p, None => return -3 };
        let mut rr = [0u64; SELECT_WORDS];
        let mut ww = [0u64; SELECT_WORDS];
        let mut xx = [0u64; SELECT_WORDS];
        let mut ready = 0i32;
        for fd in 0..n {
            let word = fd / 64;
            let bit = 1u64 << (fd % 64);
            let want_r = r[word] & bit != 0;
            let want_w = w[word] & bit != 0;
            let want_x = x[word] & bit != 0;
            if !(want_r || want_w || want_x) { continue; }
            let events = (if want_r { POLLIN } else { 0 })
                | (if want_w { POLLOUT } else { 0 })
                | (if want_x { POLLPRI } else { 0 });
            let got = check_fd_poll(proc, fd as i32, events);
            if got & POLLNVAL != 0 { return -9; }
            if want_r && got & (POLLIN | POLLHUP | POLLERR) != 0 { rr[word] |= bit; ready += 1; }
            if want_w && got & (POLLOUT | POLLERR) != 0 { ww[word] |= bit; ready += 1; }
            if want_x && got & POLLPRI != 0 { xx[word] |= bit; ready += 1; }
        }
        let elapsed = crate::time::pit::ticks().wrapping_sub(start);
        if ready != 0 || wait.map(|t| elapsed >= t).unwrap_or(false) {
            if let Err(e) = select_escribir_set(rd, nbytes, &rr) { return e; }
            if let Err(e) = select_escribir_set(wr, nbytes, &ww) { return e; }
            if let Err(e) = select_escribir_set(ex, nbytes, &xx) { return e; }
            if let Some(ns) = duration {
                let remain = ns.saturating_sub(elapsed.saturating_mul(SELECT_TICK_NS));
                if let Err(e) = select_actualizar_timeout(timeout, remain, nano) { return e; }
            }
            return ready;
        }
        if process::signals::signal_interrupts() {
            if let Some(ns) = duration {
                let remain = ns.saturating_sub(elapsed.saturating_mul(SELECT_TICK_NS));
                if let Err(e) = select_actualizar_timeout(timeout, remain, nano) { return e; }
            }
            return -4; // EINTR; no destruir los conjuntos de entrada
        }
        crate::process::scheduler::wait_hlt_preemptible();
    }
}

pub(super) fn sys_select(nfds: i32, rd: usize, wr: usize, ex: usize, timeout: usize) -> i32 {
    select_comun(nfds, rd, wr, ex, timeout, false)
}

// Linux pselect6 pasa {puntero a sigset, tamaño} como sexto argumento, no el
// sigset directamente. La conversión Linux conserva también el bit de máscara
// de la señal 64, pero esa señal aún no puede enviarse ni entregarse.
pub(super) fn sys_pselect6(nfds: i32, rd: usize, wr: usize, ex: usize, timeout: usize,
                sigarg: usize, linux: bool) -> i32 {
    let mut oldmask = None;
    if sigarg != 0 {
        let mut b = [0u8; 16];
        if !verify_user_buffer(sigarg, 16) || paging::copy_from_user(&mut b, sigarg, 16).is_err() { return -14; }
        let ptr = u64::from_ne_bytes(b[..8].try_into().unwrap_or_default()) as usize;
        let size = u64::from_ne_bytes(b[8..].try_into().unwrap_or_default()) as usize;
        if ptr != 0 {
            if size != 8 { return -22; }
            let mut m = [0u8; 8];
            if !verify_user_buffer(ptr, 8) || paging::copy_from_user(&mut m, ptr, 8).is_err() { return -14; }
            let mut mask = u64::from_ne_bytes(m);
            if linux { mask = linux_sigset_interna(mask); }
            oldmask = match process::sigprocmask(2, Some(mask)) {
                Ok((old, _)) => Some(old), Err(e) => return e,
            };
        }
    }
    let result = select_comun(nfds, rd, wr, ex, timeout, true);
    if let Some(old) = oldmask {
        if result == -4 {
            // Igual que sigsuspend: entregar bajo la máscara temporal, restaurar
            // la anterior después del manejador, no antes de entregarlo.
            if let Some(p) = process::current_process() {
                p.sig_suspend_prev = old;
                p.sig_suspend_active = true;
            } else { return -3; }
        } else if let Err(e) = process::sigprocmask(2, Some(old)) { return e; }
    }
    result
}
