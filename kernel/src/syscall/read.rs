//! Lectura: `read` de tuberías, ficheros y dispositivos, y escritura en ramfs.
//!
//! Separado de `syscall/mod.rs` sin cambios en el código (T-076).

use super::*;

// ── SYS_READ ─────────────────────────────────────────────────────────────

pub(super) fn sys_read(fd: i32, buf: usize, count: usize, current_rsp: u64) -> (i64, u64) {
    sys_read_impl(fd, buf, count, current_rsp, false, false)
}

/// [2.2.0] `read` llamado directamente por el proceso (no desde `readv` ni
/// `recvmsg`): puede bloquearse cediendo la CPU y reiniciarse al despertar.
pub(super) fn sys_read_reiniciable(fd: i32, buf: usize, count: usize, current_rsp: u64) -> (i64, u64) {
    sys_read_impl(fd, buf, count, current_rsp, false, true)
}

enum PipeWait { Follow, Intr, Switch(u64) }

/// ¿Puede rebobinarse el `syscall`/`int 0x80` de este marco? Sólo comprueba,
/// no toca nada: hay que saberlo ANTES de ceder la CPU, porque después ya no
/// cabe devolver un valor (un 0 sería un EOF falso).
pub(super) fn syscall_rebobinable(current_rsp: u64) -> bool {
    use crate::process::signals::FRAME_RIP;
    if current_rsp == 0 { return false; }
    // SAFETY: `current_rsp` es el marco guardado del proceso en curso en su pila del núcleo (lo pasa el
    // despachador de syscalls): KERNEL_FRAME_SIZE bytes vivos mientras dura la llamada, y
    // `FRAME_RIP` cae dentro. `read/write_unaligned`: el stub no promete alineamiento.
    // `current_rsp != 0` se comprueba arriba.
    let rip = unsafe { core::ptr::read_unaligned((current_rsp as usize + FRAME_RIP) as *const u64) } as usize;
    if rip < 2 || !verify_user_buffer(rip - 2, 2) { return false; }
    let mut op = [0u8; 2];
    if paging::copy_from_user(&mut op, rip - 2, 2).is_err() { return false; }
    op == [0xCD, 0x80] || op == [0x0F, 0x05]
}

/// [2.2.0] Espera de un `read` sobre una tubería vacía con escritores vivos.
/// Antes el lector daba vueltas con `wait_hlt_preemptible` y sólo volvía a
/// mirar en el siguiente tick: cada ida y vuelta entre dos procesos costaba
/// 10 ms (la línea base lo midió igual con TCG y con KVM). Ahora:
/// 1. si puede reiniciarse, se inscribe en la tubería, queda `Blocked` y
///    cede la CPU; el `write` del otro extremo lo pone `Ready` y la llamada se
///    repite entera al volver (`SYSCALL_RESTART`);
/// 2. si no hay a quién ceder la CPU (o no puede reiniciarse), espera en
///    `hlt` inscrito por CPU y el escritor le manda una IPI.
/// `sleep_until` = siguiente tick es la red: un escritor que no despierte
/// (splice, tee…) deja la misma espera de antes, nunca una más larga. Sólo
/// interrumpe una señal entregable no ignorada (T-005b).
fn wait_for_pipe_data(pipe: u32, current_rsp: u64, reiniciable: bool) -> PipeWait {
    let idle = || !process::pipe_has_data(pipe) && process::pipe_has_writers(pipe);
    if !idle() { return PipeWait::Follow; }
    if crate::process::signals::signal_interrupts() { return PipeWait::Intr; }
    // SAFETY: `current_raw` solo busca, sin cerrojo, la ranura del pid de esta CPU (ver su
    // comentario); el puntero se comprueba contra null antes de usarlo.
    let cur = unsafe { process::current_raw() };
    let yo = process::current_pid();
    if reiniciable && !cur.is_null() && syscall_rebobinable(current_rsp)
        && process::pipe_register_reader(pipe, yo, None)
    {
        // SAFETY: `cur` no es null (lo comprueba el `if`) y es la ranura del proceso en curso de esta
        // CPU, que nadie más mueve ni libera mientras corre (ver `current_raw`); solo se tocan sus
        // campos.
        unsafe {
            (*cur).state = process::ProcessState::Blocked;
            (*cur).sleep_until = crate::time::pit::ticks() + 1;
        }
        // Despertar perdido: el `write` pudo llegar entre la inscripción y el
        // `Blocked` (cuando `set_ready` aún nos veía `Running`). Se mira de
        // nuevo ya bloqueados; los datos se escriben antes de despertar.
        if idle() && !crate::process::signals::signal_interrupts() {
            let cs = saved_cs_from_rsp(current_rsp);
            let new_rsp = process::schedule_from_syscall(current_rsp, cs);
            if new_rsp != 0 {
                use crate::process::signals::FRAME_RIP;
                let rip_ptr = (current_rsp as usize + FRAME_RIP) as *mut u64;
                // SAFETY: `current_rsp` es el marco guardado del proceso en curso en su pila del núcleo (lo pasa el
                // despachador de syscalls): KERNEL_FRAME_SIZE bytes vivos mientras dura la llamada, y
                // `FRAME_RIP` cae dentro. `read/write_unaligned`: el stub no promete alineamiento.
                // `syscall_rebobinable` vio un RIP >= 2 detrás de una syscall, así que `- 2` no desborda.
                unsafe { core::ptr::write_unaligned(rip_ptr, core::ptr::read_unaligned(rip_ptr) - 2); }
                return PipeWait::Switch(new_rsp);
            }
        }
        // SAFETY: `cur` no es null (lo comprueba el `if`) y es la ranura del proceso en curso de esta
        // CPU, que nadie más mueve ni libera mientras corre (ver `current_raw`); solo se tocan sus
        // campos.
        unsafe {
            (*cur).state = process::ProcessState::Running;
            (*cur).sleep_until = 0;
        }
        process::pipe_remove_reader(pipe, yo, None);
    }
    // [2.2.0] Antes de dormir se sondea un rato (una vez por espera): con el
    // otro extremo en otra CPU, el dato suele llegar en unos µs y se ahorran
    // el `hlt` y la IPI (ver `pipe_poll_before_sleep`).
    let mut polled = false;
    loop {
        if !idle() { return PipeWait::Follow; }
        if crate::process::signals::signal_interrupts() { return PipeWait::Intr; }
        if !polled {
            polled = true;
            if process::pipe_poll_before_sleep(&idle) { continue; }
        }
        let cpu = crate::arch::percpu::current_index();
        if !process::pipe_register_reader(pipe, yo, Some(cpu)) { continue; }
        crate::process::scheduler::wait_hlt_preemptible();
        process::pipe_remove_reader(pipe, yo, Some(cpu));
    }
}

// `force_nonblock` es el MSG_DONTWAIT de recvmsg: pertenece a una operación,
// no al estado O_NONBLOCK compartido del descriptor.
pub(super) fn sys_read_impl(fd: i32, buf: usize, count: usize, current_rsp: u64, force_nonblock: bool, reiniciable: bool) -> (i64, u64) {
    if fd < 0 || fd as usize >= process::MAX_FDS { return (-9, 0); }
    if !verify_user_buffer(buf, count) {
        serial::write_str("[SYSCALL] sys_read: invalid user buffer buf=");
        serial::write_hex(buf);
        serial::write_str(" count=");
        serial::write_usize(count);
        serial::write_str("\n");
        return (-14, 0);
    }
    let proc = match process::current_process() {
        Some(p) => p,
        None => return (-3, 0),
    };
    let entry = match process::fd_get(&proc, fd as usize) {
        Some(e) => e.clone(),
        None => return (-9, 0),
    };
    // [2.2.0] Sin el cerrojo grande sólo ficheros del VFS (`es_intento`).
    if crate::arch::bkl::attempt_active() && !matches!(entry.fd_type, FdType::FsFile(_)) {
        crate::arch::bkl::abort_attempt();
        return (-11, 0);
    }
    // read de 0 bytes sobre un fd válido: 0 sin tocar nada (semántica Linux).
    if count == 0 { return (0, 0); }
    // [MILESTONE2-DIAG] /dev/udmabuf comparte DeviceType::Null con /dev/null
    // (leer null no es rutina): registrar para ver si Mesa sondea el fd
    // tras el open — escenario de la fase6.
    if let FdType::Device(info) = &entry.fd_type {
        if info.dev_type == process::DeviceType::Null {
            serial::write_str("[NULL-READ] fd=");
            serial::write_usize(fd as usize);
            serial::write_str(" count=");
            serial::write_usize(count);
            serial::write_str("\n");
        }
    }
    match &entry.fd_type {
        // [D-BUS] extremo aceptado de AF_UNIX: se comporta como la tuberia de
        // lectura del par, que es lo que era antes de tener tipo propio.
        FdType::Stdin              => sys_read_stdin(buf, count, current_rsp, reiniciable),
        FdType::Stdout | FdType::Stderr => {
            if serial::trace_enabled() {
                serial::write_str("[SYS] READ: fd not readable\n");
            }
            (-9, 0)
        }
        FdType::FsFile(ref info) => {
            sys_read_ramfile(fd, buf, count, info)
        }
        FdType::Device(ref info) if info.dev_type == process::DeviceType::Drm => {
            loop {
                match crate::drivers::gpu::drm_device::read_events(info.pos, buf, count) {
                    Ok(n) => return (n as i64, 0),
                    Err(-11) => {
                        match crate::drivers::gpu::drm_device::file_flags(info.pos) {
                            Ok(flags) if force_nonblock || flags & 0x800 != 0 => return (-11, 0),
                            Ok(_) => {},
                            Err(e) => return (e, 0),
                        }
                        if crate::process::signals::signal_interrupts() { return (-4, 0); }
                        crate::process::scheduler::wait_hlt_preemptible();
                    }
                    Err(e) => return (e, 0),
                }
            }
        }
        FdType::Device(ref info) if info.dev_type == process::DeviceType::Tty => {
            // /dev/tty: terminal de control — misma cola que stdin (bloqueante).
            sys_read_stdin(buf, count, current_rsp, reiniciable)
        }
        FdType::Device(ref info) => {
            sys_read_device(fd, buf, count, info)
        }
        FdType::PipeRead(pipe_id) => {
            let pid = *pipe_id;
            // [CICLO 47] Semantica POSIX: read() sobre una tuberia vacia con
            // escritores vivos BLOQUEA hasta que llegue un byte, se cierre el
            // ultimo escritor o una senal lo interrumpa. No hay tope de tiempo.
            // [T-005b, defecto 29] Si sale por señal sin datos: -EINTR, nunca 0
            // (EOF falso). [2.2.0] La espera la despierta el escritor.
            let no_bloqueante = process::fd_no_bloqueante(&entry);
            if !no_bloqueante {
                match wait_for_pipe_data(pid, current_rsp, reiniciable) {
                    PipeWait::Follow => {}
                    PipeWait::Intr => return (-4, 0), // -EINTR
                    PipeWait::Switch(rsp) => return (SYSCALL_RESTART, rsp),
                }
            }
            let mut total_read = 0usize;
            let mut kbuf = [0u8; 512];
            while total_read < count {
                let to_read = (count - total_read).min(kbuf.len());
                let n = process::pipe_read_bytes(pid, &mut kbuf[..to_read]);
                if n == 0 {
                    break;
                }
                if paging::copy_to_user(buf + total_read, &kbuf[..n]).is_err() {
                    return if total_read == 0 { (-14, 0) } else { (total_read as i64, 0) };
                }
                total_read += n;
                if n < to_read {
                    break;
                }
            }
            if total_read == 0 && no_bloqueante && process::pipe_has_writers(pid) {
                // [MILESTONE2-DEFECT8] Traza temporal: quién y cuándo recibe EAGAIN.
                serial::write_str("[PIPE-EAGAIN] read no bloqueante, sin datos\n");
                return (-11, 0); // -EAGAIN on non-blocking pipe with active writers
            }
            (total_read as i64, 0)
        }
        FdType::PipeWrite(_) => {
            if serial::trace_enabled() {
                serial::write_str("[SYS] READ: write end of pipe not readable\n");
            }
            (-9, 0)
        }
        FdType::Socket(_) => {
            let msg_flags = if force_nonblock { 0x40 } else { 0 }; // MSG_DONTWAIT
            let n = sys_recvfrom(fd, buf, count, msg_flags, 0, 0);
            (n, 0)
        }
        FdType::SocketPairEnd { read_pipe, .. } => {
            let pid = *read_pipe;
            // Como PipeRead: un socket vacío con el par vivo espera sin plazo
            // artificial. Sólo una señal entregable y no ignorada interrumpe;
            // SIGCHLD o una señal bloqueada nunca producen EOF falso.
            if !force_nonblock && !process::fd_no_bloqueante(&entry) {
                while !process::pipe_has_data(pid)
                    && process::pipe_has_writers(pid)
                    && !crate::process::signals::signal_interrupts()
                {
                    crate::process::scheduler::wait_hlt_preemptible();
                }
                if !process::pipe_has_data(pid) && process::pipe_has_writers(pid) {
                    return (-4, 0); // -EINTR; un escritor vivo no es EOF
                }
            } else if !process::pipe_has_data(pid) && process::pipe_has_writers(pid) {
                return (-11, 0); // -EAGAIN (O_NONBLOCK o MSG_DONTWAIT)
            }
            // [DBUS-TRACE] que bytes llegan en sentido servidor->cliente con trace_enabled().
            if serial::trace_enabled() {
                let mut m = [0u8; 24];
                let mut n = 0usize;
                {
                    let ptab = process::PIPE_TABLE.lock();
                    if let Some(pp) = ptab.pipes.get(pid as usize) {
                        let ini = pp.tail;
                        let cnt = pp.count.min(24);
                        for k in 0..cnt {
                            m[n] = pp.buf[(ini + k) % process::PIPE_BUF_SIZE];
                            n += 1;
                        }
                    }
                }
                if n > 0 {
                    let mut t = alloc::string::String::from("[DBUS-RX] '");
                    for b in m[..n].iter() {
                        if *b >= 0x20 && *b < 0x7f { t.push(*b as char); } else { t.push('.'); }
                    }
                    t.push_str("'\n");
                    crate::drivers::serial::write_str(&t);
                }
            }
            // [T-178] Todo lo que haya en cola hasta `count`, como `PipeRead`.
            // Antes, 128 bytes como mucho por llamada: libuv toma una lectura
            // corta con POLLHUP por fin de datos y perdía el resto de la salida
            // de sus hijos (CMake/AutoMoc, `moc_predefs.h` cortado).
            let mut read_bytes = 0usize;
            let mut kbuf = [0u8; 512];
            while read_bytes < count {
                let to_read = (count - read_bytes).min(kbuf.len());
                let n = process::pipe_read_bytes(pid, &mut kbuf[..to_read]);
                if n == 0 {
                    break;
                }
                if paging::copy_to_user(buf + read_bytes, &kbuf[..n]).is_err() {
                    return if read_bytes == 0 { (-14, 0) } else { (read_bytes as i64, 0) };
                }
                read_bytes += n;
                if n < to_read {
                    break;
                }
            }
            (read_bytes as i64, 0)
        }
        FdType::EventFd(id) => {
            if count < 8 { return (-22, 0); }
            // [CICLO 48] Contador a cero: con EFD_NONBLOCK -EAGAIN; si no,
            // BLOQUEA cediendo la CPU hasta que alguien escriba (tope 10 s o
            // senal). Antes devolvia 0 bytes, imposible para un eventfd.
            let cap = crate::time::pit::ticks().wrapping_add(BLOCKING_CAP_TICKS);
            loop {
                let (empty_value, nonblock) = {
                    let table = process::EVENTFD_TABLE.lock();
                    match table.fds.get(*id as usize) {
                        Some(e) if e.in_use => (e.val == 0, (e.flags & 0x0800) != 0),
                        _ => return (-9, 0),
                    }
                };
                if !empty_value { break; }
                if nonblock || crate::time::pit::ticks() >= cap { return (-11, 0); }
                if crate::process::signals::signal_interrupts() { return (-4, 0); }
                crate::process::scheduler::wait_hlt_preemptible();
            }
            let mut table = process::EVENTFD_TABLE.lock();
            let ef = match table.fds.get_mut(*id as usize) {
                Some(e) if e.in_use => e,
                _ => return (-9, 0),
            };
            if ef.val == 0 {
                return (-11, 0);
            }
            let ret_val = if (ef.flags & 1) != 0 {
                ef.val -= 1;
                1u64
            } else {
                let v = ef.val;
                ef.val = 0;
                v
            };
            drop(table);
            if paging::copy_to_user(buf, &ret_val.to_ne_bytes()).is_err() {
                return (-14, 0);
            }
            (8, 0)
        }
        FdType::Epoll(_) => {
            (-22, 0)
        }
        FdType::TimerFd(id) => {
            if count < 8 {
                return (-22, 0); // -EINVAL
            }
            let mut table = process::TIMERFD_TABLE.lock();
            let tf = match table.fds.get_mut(*id as usize) {
                Some(t) if t.in_use => t,
                _ => return (-9, 0),
            };
            let cur_ticks = crate::time::pit::ticks();
            let mut expirations = tf.expirations;
            if tf.expire_ticks > 0 && cur_ticks >= tf.expire_ticks {
                expirations += 1;
                if tf.interval_ticks > 0 {
                    let elapsed = cur_ticks - tf.expire_ticks;
                    let extra = elapsed / tf.interval_ticks;
                    expirations += extra;
                    tf.expire_ticks += (extra + 1) * tf.interval_ticks;
                } else {
                    tf.expire_ticks = 0;
                }
            }
            tf.expirations = 0;
            drop(table);

            if expirations == 0 {
                if (entry.flags & 0x800) != 0 {
                    (-11, 0) // -EAGAIN
                } else {
                    (0, 0)
                }
            } else {
                if paging::copy_to_user(buf, &expirations.to_ne_bytes()).is_ok() {
                    (8, 0)
                } else {
                    (-14, 0)
                }
            }
        }
        FdType::SignalFd(id) => {
            if count < core::mem::size_of::<SignalFdSigInfo>() {
                return (-22, 0); // -EINVAL
            }
            let table = process::SIGNALFD_TABLE.lock();
            let mask = match table.fds.get(*id as usize) {
                Some(s) if s.in_use => s.mask,
                _ => return (-9, 0),
            };
            drop(table);

            let pending_signal = process::current_sig_consume(mask);

            match pending_signal {
                Some(signum) => {
                    let mut info = SignalFdSigInfo::default();
                    info.ssi_signo = signum;
                    let info_bytes = crate::mem::plain::as_bytes(&info);
                    if paging::copy_to_user(buf, info_bytes).is_ok() {
                        (core::mem::size_of::<SignalFdSigInfo>() as i64, 0)
                    } else {
                        (-14, 0)
                    }
                }
                None => {
                    if (entry.flags & 0x800) != 0 {
                        (-11, 0) // -EAGAIN
                    } else {
                        (0, 0)
                    }
                }
            }
        }
        FdType::PtyMaster(id) => {
            let ptab = process::PTY_TABLE.lock();
            let master_pipe = ptab.ptys.get(*id as usize).map(|p| p.master_pipe);
            drop(ptab);
            match master_pipe {
                Some(pipe_id) => {
                    let mut kbuf = [0u8; 128];
                    let to_read = count.min(128);
                    let mut read_bytes = 0;
                    while read_bytes < to_read {
                        match process::pipe_read_byte(pipe_id) {
                            Some(b) => {
                                kbuf[read_bytes] = b;
                                read_bytes += 1;
                            }
                            None => break,
                        }
                    }
                    if read_bytes == 0 {
                        (0, 0)
                    } else if paging::copy_to_user(buf, &kbuf[..read_bytes]).is_ok() {
                        (read_bytes as i64, 0)
                    } else {
                        (-14, 0)
                    }
                }
                None => (-9, 0),
            }
        }
        FdType::PtySlave(id) => {
            let ptab = process::PTY_TABLE.lock();
            let slave_pipe = ptab.ptys.get(*id as usize).map(|p| p.slave_pipe);
            let (icanon, vmin, eof_pend) = match ptab.ptys.get(*id as usize) {
                Some(p) => {
                    let lflag = u32::from_le_bytes([p.termios[12], p.termios[13], p.termios[14], p.termios[15]]);
                    (lflag & process::TTY_ICANON != 0, p.termios[23], p.eof_pend) // cc[6]=VMIN
                }
                None => (false, 0u8, false),
            };
            drop(ptab);
            match slave_pipe {
                Some(pipe_id) => {
                    // VEOF: sin datos pendientes, una lectura devuelve EOF (0).
                    if eof_pend && !process::pipe_has_data(pipe_id) {
                        let mut ptab2 = process::PTY_TABLE.lock();
                        if let Some(p) = ptab2.ptys.get_mut(*id as usize) { p.eof_pend = false; }
                        return (0, 0);
                    }
                    // Bloqueo sólo cuando la disciplina lo pide (ICANON o VMIN>=1)
                    // y el fd no es no-bloqueante; por defecto (VMIN=0) se
                    // conserva el comportamiento histórico no bloqueante.
                    let no_bloqueante = process::fd_no_bloqueante(&entry) || force_nonblock;
                    if !no_bloqueante && (icanon || vmin >= 1) {
                        while !process::pipe_has_data(pipe_id)
                            && process::pipe_has_writers(pipe_id)
                            && !crate::process::signals::signal_interrupts()
                        {
                            crate::process::scheduler::wait_hlt_preemptible();
                        }
                        if !process::pipe_has_data(pipe_id) {
                            return (-4, 0); // -EINTR (o EOF del escritor)
                        }
                    }
                    let mut kbuf = [0u8; 128];
                    let to_read = count.min(128);
                    let mut read_bytes = 0;
                    while read_bytes < to_read {
                        match process::pipe_read_byte(pipe_id) {
                            Some(b) => {
                                kbuf[read_bytes] = b;
                                read_bytes += 1;
                            }
                            None => break,
                        }
                    }
                    if read_bytes == 0 {
                        (0, 0)
                    } else if paging::copy_to_user(buf, &kbuf[..read_bytes]).is_ok() {
                        (read_bytes as i64, 0)
                    } else {
                        (-14, 0)
                    }
                }
                None => (-9, 0),
            }
        }
        FdType::Inotify(id) => {
            // [CICLO 48] Lectura de eventos reales; bloquea (tope 10 s, EINTR)
            // salvo IN_NONBLOCK/O_NONBLOCK (-EAGAIN).
            let id = *id;
            let nonblock = (entry.flags & 0x800) != 0 || (process::inotify_flags(id) & 0x800) != 0;
            let cap = crate::time::pit::ticks().wrapping_add(BLOCKING_CAP_TICKS);
            while !process::inotify_has_events(id) {
                if nonblock || crate::time::pit::ticks() >= cap { return (-11, 0); }
                if crate::process::signals::signal_interrupts() { return (-4, 0); }
                crate::process::scheduler::wait_hlt_preemptible();
            }
            let mut kbuf = [0u8; 1024];
            let n = count.min(1024);
            let r = process::inotify_read(id, &mut kbuf[..n]);
            if r < 0 { return (r, 0); }
            if paging::copy_to_user(buf, &kbuf[..r as usize]).is_err() { return (-14, 0); }
            (r, 0)
        }
        FdType::PidFd(_) | FdType::IoUring(_) | FdType::Mq(_) | FdType::Fanotify(_) => (-9, 0),
        FdType::ProcFile(info) => {
            let content = crate::drivers::storage::procfs::generate_content(info.file_type);
            if (info.pos as usize) >= content.len() {
                return (0, 0); // EOF
            }
            let remaining = &content[info.pos as usize..];
            let to_copy = remaining.len().min(count);
            if paging::copy_to_user(buf, &remaining[..to_copy]).is_err() {
                return (-14, 0);
            }
            if let Some(proc) = process::current_process() {
                if let Some(Some(ref mut fde)) = process::fd_table(proc).get_mut(fd as usize) {
                    if let process::FdType::ProcFile(ref mut pi) = fde.fd_type {
                        pi.pos += to_copy as u32;
                    }
                }
            }
            (to_copy as i64, 0)
        }
    }
}



pub(super) fn sys_write_ramfs(fd: i32, buf: usize, count: usize, mut info: process::FsFileInfo) -> Result<i64, i32> {
    if fd < 0 || fd as usize >= process::MAX_FDS { return Err(0); }
    if count == 0 { return Ok(0); }
    // [T-002] NUNCA `vec![0; count]` con el tamaño que pida el usuario: un
    // `write(fd, buf, 9 MiB)` (APKINDEX de community) agotaba el heap del
    // núcleo y lo tiraba con "memory allocation of 9095663 bytes failed".
    // Se copia y escribe por trozos acotados; si un trozo falla tras haber
    // escrito algo, se devuelve la escritura corta (POSIX).
    const CHUNK: usize = 256 * 1024;
    let path = core::str::from_utf8(&info.path[..info.path_len]).map_err(|_| 0)?;
    // [CICLO 51] escritura por el contrato `FileSystem`
    let tam = |p: &str| crate::drivers::storage::vfs::with_fs(p, |fs| fs.metadata(p).map(|m| m.size).unwrap_or(0)).unwrap_or(0);
    // [T-073] Con identidad guardada al abrir, la talla y la escritura van POR
    // INODO (sin resolver la ruta); sin ella, por ruta como siempre.
    let ident = crate::fs::open_file::identity(info.ofd);
    let tam_ident = |ident: Option<(u64, u64)>| -> u64 {
        match ident {
            // [T-073] Sin talla por inodo (FAT32 y demás sin `metadata_by_ino`)
            // el camino por ruta mide, como siempre; `Some(Err)` da 0, igual que
            // el `tam(path)` de antes cuando los metadatos fallan.
            Some((mid, ino)) => match crate::drivers::storage::vfs::metadata_by_mount_id(mid, ino) {
                Some(Ok(m)) => m.size,
                Some(Err(_)) => 0,
                None => tam(path),
            },
            None => tam(path),
        }
    };
    // [T-073] O_APPEND es un flag de ESTADO de la descripción: lo comparten
    // dup y fork (POSIX). Sin identidad vale el del descriptor (como siempre).
    let appenda = crate::fs::open_file::status_flags(info.ofd)
        .map_or((info.flags & 0x0400) != 0, |f| f & 0x0400 != 0);
    if appenda {
        // POSIX O_APPEND: Seek to end of file before writing
        info.pos = tam_ident(ident);
    }
    // [2.2.0] Directo desde el búfer del usuario, como en `sys_read_ramfile`:
    // antes cada trozo se copiaba a un búfer del núcleo reservado y puesto a
    // cero. `is_user_range_safe` deja las páginas presentes (materializa las
    // perezosas) y la syscall corre bajo el cerrojo grande, que la escritura
    // no suelta (el IDE va por sondeo): nadie puede desmapearlas entretanto.
    let mut n = 0usize;
    while n < count {
        let k = (count - n).min(CHUNK);
        if !paging::is_user_range_safe(buf + n, k) {
            if n > 0 { break; }
            return Err(0);
        }
        // SAFETY: `is_user_range_safe` acaba de dejar `[buf + n, buf + n + k)` presente y de
        // usuario en el CR3 cargado. Nadie la desmapea antes de que acabe `escribir`: se tiene el
        // cerrojo grande (`write` nunca va por los intentos sin él), que la escritura no suelta.
        // El VFS solo lee de `origen`.
        let origin = unsafe { core::slice::from_raw_parts((buf + n) as *const u8, k) };
        let pos = info.pos + n as u64;
        let written = match ident {
            // [T-073] Si el montaje no escribe por inodo (FAT32 de /boot, que es
            // de solo lectura, y cualquier fs sin `write_by_ino`), se cae al
            // camino por ruta: conserva el errno exacto del fs (EROFS), no un
            // EIO «sin errno».
            Some((mid, ino)) => match crate::drivers::storage::vfs::write_by_mount_id(mid, ino, pos, origin) {
                Some(r) => Some(r),
                None => crate::drivers::storage::vfs::with_fs(path, |fs| fs.write(path, pos, origin)),
            },
            None => crate::drivers::storage::vfs::with_fs(path, |fs| fs.write(path, pos, origin)),
        };
        match written {
            Some(Ok(w)) => { n += w; if w < k { break; } }
            Some(Err(e)) => { if n > 0 { break; } return Err(e); }
            None => { if n > 0 { break; } return Err(0); }
        }
    }

    info.pos += n as u64;
    info.size = tam_ident(ident);

    if let Some(proc) = process::current_process() {
        if let Some(fd_entry) = process::fd_get_mut(proc, fd as usize) {
            if let FdType::FsFile(ref mut fi) = fd_entry.fd_type {
                fi.pos = info.pos;
                fi.size = info.size;
                crate::syscall::file_locks::save_position(fi.ofd, fi.pos);
            }
        }
    }

    Ok(n as i64)
}
