//! Escritura: `write` a la consola, a ficheros y a dispositivos, y el búfer del teclado.
//!
//! Separado de `syscall/mod.rs` sin cambios en el código (T-076).

use super::*;

// ── SYS_WRITE ────────────────────────────────────────────────────────────

pub(super) fn sys_write(fd: i32, buf: usize, count: usize) -> i64 {
    if count == 0 { return 0; }
    if fd < 0 || fd as usize >= process::MAX_FDS { return -9; }
    if !verify_user_buffer(buf, count) {
        serial::write_str("[SYSCALL] sys_write: invalid user buffer\n");
        return -14;
    }
    // [T-037] `verify_user_buffer` sólo comprueba el RANGO: un búfer desmapeado o
    // bajo PROT_NONE dentro del rango de usuario lo atravesaba, y la ruta de
    // tubería devolvía una cuenta corta (0 o 128) en vez de EFAULT porque copiaba
    // por trozos y cortaba al primero que fallaba. Linux publica de forma atómica
    // toda escritura <= PIPE_BUF (4096): o entra completa o el write falla con
    // EFAULT sin dejar nada en el receptor. Se valida el rango COMPLETO antes de
    // escribir sólo en ese caso; las escrituras mayores conservan la cuenta corta.
    const PIPE_BUF_LINUX: usize = 4096;
    if count <= PIPE_BUF_LINUX && !crate::mem::paging::is_user_range_safe(buf, count) {
        serial::write_str("[SYSCALL] sys_write: rango de usuario no accesible (EFAULT)\n");
        return -14;
    }
    // Check if this is a device or pipe FD first
    if let Some(proc) = process::current_process() {
        if let Some(entry) = process::fd_get(proc, fd as usize) {
            match entry.fd_type {
                process::FdType::Stdin | process::FdType::PipeRead(_) => {
                    if serial::trace_enabled() {
                        serial::write_str("[SYS] WRITE: read-only fd (EBADF)\n");
                    }
                    return -9;
                }
                process::FdType::Device(ref info) => {
                    let info_clone = *info;
                    return sys_write_device(fd, buf, count, &info_clone);
                }
                process::FdType::PipeWrite(pipe_id) => {
                    if count == 0 { return 0; }
                    // [Señales] POSIX: escritura en tubería sin lectores ->
                    // SIGPIPE al escritor y error EPIPE.
                    if !process::pipe_has_readers(pipe_id) {
                        serial::write_str("[PIPE-SIGPIPE] escritura sin lectores pid=");
                        serial::write_usize(process::current_pid() as usize);
                        serial::write_str(" flags=");
                        serial::write_hex(entry.flags as usize);
                        serial::write_str("\n");
                        crate::process::signals::raise_current(crate::process::signals::SIGPIPE);
                        crate::process::signals::note_sigpipe();
                        serial::write_str("[SIG] SIGPIPE: escritura en tuberia sin lectores (EPIPE)\n");
                        return -32; // -EPIPE
                    }
                    let mut kbuf = [0u8; 512];
                    let mut total = 0usize;
                    let no_bloqueante = process::fd_no_bloqueante(entry);
                    while total < count {
                        let to_read = (count - total).min(kbuf.len());
                        if paging::copy_from_user(&mut kbuf[..to_read], buf + total, to_read).is_err() {
                            break;
                        }
                        let mut done = 0usize;
                        while done < to_read {
                            let n = process::pipe_write_bytes(pipe_id, &kbuf[done..to_read]);
                            if n > 0 {
                                done += n;
                                total += n;
                                continue;
                            }
                            if !process::pipe_has_readers(pipe_id) {
                                crate::process::signals::raise_current(crate::process::signals::SIGPIPE);
                                crate::process::signals::note_sigpipe();
                                return if total > 0 { total as i64 } else { -32 };
                            }
                            // Llena: el lector tiene que enterarse de lo ya escrito.
                            process::pipe_wake_readers(pipe_id);
                            // [T-004] POSIX: write() sobre una tubería LLENA con lectores
                            // vivos BLOQUEA hasta que el lector consuma (antes devolvía
                            // EAGAIN/cuenta corta y `head -c 100000 /dev/zero | wc -c`
                            // daba 4096 = PIPE_BUF_SIZE). Red de seguridad: 10 min.
                            if no_bloqueante {
                                // [HITO2-DEFECTO8] Traza temporal: escritura no bloqueante sin sitio.
                                serial::write_str("[PIPE-EAGAIN] write no bloqueante pid=");
                                serial::write_usize(process::current_pid() as usize);
                                serial::write_str(" flags=");
                                serial::write_hex(entry.flags as usize);
                                serial::write_str(" lectores=");
                                serial::write_usize(if process::pipe_has_readers(pipe_id) { 1 } else { 0 });
                                serial::write_str("\n");
                                return if total == 0 { -11 } else { total as i64 };
                            }
                            let cap = crate::time::pit::ticks().wrapping_add(BLOCKING_CAP_TICKS);
                            while !process::pipe_has_space(pipe_id)
                                && process::pipe_has_readers(pipe_id)
                                && crate::time::pit::ticks() < cap
                                && !crate::process::signals::signal_interrupts()
                            {
                                crate::process::scheduler::wait_hlt_preemptible();
                            }
                            if !process::pipe_has_readers(pipe_id) {
                                crate::process::signals::raise_current(crate::process::signals::SIGPIPE);
                                crate::process::signals::note_sigpipe();
                                return if total > 0 { total as i64 } else { -32 }; // EPIPE
                            }
                            if !process::pipe_has_space(pipe_id) {
                                return if total == 0 { -4 } else { total as i64 }; // EINTR / cuenta corta
                            }
                        }
                    }
                    // [2.2.0] Datos nuevos: despertar al lector dormido ahora, no en el tick.
                    process::pipe_wake_readers(pipe_id);
                    return total as i64;
                }
                process::FdType::FsFile(info) => {
                    return match sys_write_ramfs(fd, buf, count, info) {
                        Ok(n) => n,
                        // [L3c] errno exacto del sistema de ficheros (EROFS en /boot,
                        // ENOSPC, EFBIG...); -EIO solo si no hubo errno.
                        Err(e) => if e > 0 { -(e as i64) } else { -5 },
                    };
                }
                process::FdType::Socket(sock_id) => {
                    // [T-241] Copia acotada: ver `socket_send_len`.
                    let count = match socket_send_len(sock_id, count) { Ok(n) => n, Err(e) => return e };
                    let mut kbuf = alloc::vec![0u8; count];
                    if paging::copy_from_user(&mut kbuf, buf, count).is_err() {
                        return -14;
                    }
                    return match crate::net::socket::socket_write(sock_id, &kbuf) {
                        Ok(n) => n as i64,
                        Err(e) => e as i64,
                    };
                }
                process::FdType::SocketPairEnd { write_pipe, .. } => {
                    if count == 0 { return 0; }
                    // [DBUS-TRAZA] que bytes cruzan cuando trace_enabled() está activo.
                    if count > 0 && serial::trace_enabled() {
                        let mut m = [0u8; 24];
                        let n = count.min(24);
                        if paging::copy_from_user(&mut m[..n], buf, n).is_ok() {
                            let mut t = alloc::string::String::from("[DBUS-TX] '");
                            for b in m[..n].iter() {
                                if *b >= 0x20 && *b < 0x7f { t.push(*b as char); } else { t.push('.'); }
                            }
                            t.push_str("'\n");
                            crate::drivers::serial::write_str(&t);
                        }
                    }
                    let mut kbuf = [0u8; 128];
                    let mut total = 0;
                    // [HITO2-DEFECTO8] Igual que la tubería anónima: una escritura
                    // BLOQUEANTE sobre el par lleno espera a que el lector consuma.
                    // Antes devolvía -EAGAIN sin mirar O_NONBLOCK, y ahí moría el
                    // `c++ -dM -E` de AUTOMOC: CMake conecta el stdio de sus hijos
                    // con socketpair(), no con pipe(), y el escritor recibía EAGAIN
                    // aunque nunca pidió no bloquear («Resource temporarily
                    // unavailable» al escribir su salida).
                    let no_bloqueante = process::fd_no_bloqueante(entry);
                    while total < count {
                        let to_read = (count - total).min(128);
                        if paging::copy_from_user(&mut kbuf[..to_read], buf + total, to_read).is_err() {
                            break;
                        }
                        for i in 0..to_read {
                            if !process::pipe_write_byte(write_pipe, kbuf[i]) {
                                // Una tubería sin lectores no tiene espacio escribible;
                                // comprobar EPIPE antes de EAGAIN incluso en modo no bloqueante.
                                if !process::pipe_has_readers(write_pipe) {
                                    crate::process::signals::raise_current(crate::process::signals::SIGPIPE);
                                    crate::process::signals::note_sigpipe();
                                    return if total > 0 { total as i64 } else { -32 }; // EPIPE
                                }
                                if no_bloqueante {
                                    return if total == 0 { -11 } else { total as i64 };
                                }
                                let cap = crate::time::pit::ticks().wrapping_add(BLOCKING_CAP_TICKS);
                                while !process::pipe_has_space(write_pipe)
                                    && process::pipe_has_readers(write_pipe)
                                    && crate::time::pit::ticks() < cap
                                    && !crate::process::signals::signal_interrupts()
                                {
                                    crate::process::scheduler::wait_hlt_preemptible();
                                }
                                if !process::pipe_has_readers(write_pipe) {
                                    crate::process::signals::raise_current(crate::process::signals::SIGPIPE);
                                    crate::process::signals::note_sigpipe();
                                    return if total > 0 { total as i64 } else { -32 }; // EPIPE
                                }
                                if !process::pipe_write_byte(write_pipe, kbuf[i]) {
                                    return if total == 0 { -4 } else { total as i64 }; // EINTR
                                }
                            }
                            total += 1;
                        }
                    }
                    return total as i64;
                }
                process::FdType::EventFd(id) => {
                    if count < 8 { return -22; }
                    let mut kbuf = [0u8; 8];
                    if paging::copy_from_user(&mut kbuf, buf, 8).is_err() {
                        return -14;
                    }
                    let add_val = u64::from_ne_bytes(kbuf);
                    if add_val == u64::MAX {
                        return -22;
                    }
                    let mut table = process::EVENTFD_TABLE.lock();
                    let ef = match table.fds.get_mut(id as usize) {
                        Some(e) if e.in_use => e,
                        _ => return -9,
                    };
                    if u64::MAX - 1 - ef.val < add_val {
                        if (ef.flags & 0x0800) != 0 {
                            return -11;
                        }
                        return -22;
                    }
                    ef.val += add_val;
                    return 8;
                }
                process::FdType::Epoll(_) | process::FdType::TimerFd(_) | process::FdType::SignalFd(_) => {
                    return -22;
                }
                process::FdType::PtyMaster(id) => {
                    let ptab = process::PTY_TABLE.lock();
                    let slave_pipe = ptab.ptys.get(id as usize).map(|p| p.slave_pipe);
                    drop(ptab);
                    match slave_pipe {
                        Some(_pipe_id) => {
                            let mut kbuf = [0u8; 128];
                            let mut total = 0;
                            while total < count {
                                let to_read = (count - total).min(128);
                                if paging::copy_from_user(&mut kbuf[..to_read], buf + total, to_read).is_err() {
                                    break;
                                }
                                for i in 0..to_read {
                                    // Disciplina termios del PTY (ISIG/ICANON/ECHO/ICRNL);
                                    // el estado por defecto reproduce el VINTR histórico.
                                    if !process::pty_input_discipline(id, kbuf[i]) {
                                        return if total == 0 { -11 } else { total as i64 };
                                    }
                                    total += 1;
                                }
                            }
                            return total as i64;
                        }
                        None => return -9,
                    }
                }
                process::FdType::PtySlave(id) => {
                    let ptab = process::PTY_TABLE.lock();
                    let master_pipe = ptab.ptys.get(id as usize).map(|p| p.master_pipe);
                    drop(ptab);
                    match master_pipe {
                        Some(pipe_id) => {
                            let mut kbuf = [0u8; 128];
                            let mut total = 0;
                            let onlcr = process::pty_onlcr(id); // [T-111] OPOST|ONLCR
                            while total < count {
                                let to_read = (count - total).min(128);
                                if paging::copy_from_user(&mut kbuf[..to_read], buf + total, to_read).is_err() {
                                    break;
                                }
                                for i in 0..to_read {
                                    if !process::pty_output_byte(pipe_id, kbuf[i], onlcr) {
                                        return if total == 0 { -11 } else { total as i64 };
                                    }
                                    total += 1;
                                }
                            }
                            return total as i64;
                        }
                        None => return -9,
                    }
                }
                process::FdType::ProcFile(info) => {
                    // [Trazador] Los nodos de control de la suite de desarrollo
                    // (/proc/syscalls, /proc/profiler) admiten escritura.
                    // [T-163, RFC-0025] Como Linux: sin abrirlo para escribir,
                    // EBADF (antes bkl_free se abría de solo lectura y se escribía).
                    if !info.write { return -9; } // -EBADF
                    let node = crate::drivers::storage::procfs::node_name(info.file_type);
                    let mut kbuf = [0u8; 32];
                    let to_copy = count.min(kbuf.len());
                    if paging::copy_from_user(&mut kbuf[..to_copy], buf, to_copy).is_err() {
                        return -14; // -EFAULT
                    }
                    // [T-229] La distribución del teclado no es un nodo de la suite.
                    let res = if node == "teclado" {
                        crate::drivers::input::keymap::proc_write(&kbuf[..to_copy])
                    } else if node == "abi" {
                        crate::syscall::abi_gate::proc_write(&kbuf[..to_copy]) // [T-058]
                    } else {
                        crate::system::devsuite::control_write(node, &kbuf[..to_copy])
                    };
                    let _ = info;
                    return res;
                }
                _ => {}
            }
        }
    }
    // [TERM-R3] Un duplicado de stdout/stderr (bash guarda los suyos con
    // F_DUPFD >= 10) escribe en el mismo terminal que el original.
    let is_console_output = fd == 1 || fd == 2 || process::current_process()
        .and_then(|p| process::fd_get(p, fd as usize))
        .map(|e| matches!(e.fd_type, process::FdType::Stdout | process::FdType::Stderr))
        .unwrap_or(false);
    if !is_console_output {
        return -9;
    }
    let mut total_copied: usize = 0;
    let mut kbuf = [0u8; 256];
    while total_copied < count {
        let to_copy = (count - total_copied).min(256);
        match paging::copy_from_user(&mut kbuf[..to_copy], buf + total_copied, to_copy) {
            Ok(copied) => {
                if copied == 0 { break; }
                serial::write_bytes_user(&kbuf[..copied]);
                // [TERM-R3] Terminal real del escritorio (framebuffer) si hay sesión.
                crate::ui::terminal_r3::escribir(&kbuf[..copied]);
                total_copied += copied;
            }
            Err(()) => {
                if total_copied > 0 { return total_copied as i64; }
                return -14;
            }
        }
    }
    total_copied as i64
}

// Simple ring buffer for /dev/kbd — keyboard driver writes, shell reads
const KBD_BUF_SIZE: usize = 256;

struct KbdBuffer {
    data: [u8; KBD_BUF_SIZE],
    head: usize,
    tail: usize,
}

static KBD_BUFFER: Spinlock<KbdBuffer> = Spinlock::new(KbdBuffer {
    data: [0u8; KBD_BUF_SIZE],
    head: 0,
    tail: 0,
});

fn kbd_buf_write(data: &[u8]) {
    let mut buf = KBD_BUFFER.lock();
    for &b in data {
        let next = (buf.head + 1) % KBD_BUF_SIZE;
        if next != buf.tail {
            let h = buf.head;
            buf.data[h] = b;
            buf.head = next;
        }
    }
}

pub(super) fn kbd_buf_read() -> Option<u8> {
    let mut buf = KBD_BUFFER.lock();
    if buf.tail != buf.head {
        let b = buf.data[buf.tail];
        buf.tail = (buf.tail + 1) % KBD_BUF_SIZE;
        Some(b)
    } else {
        None
    }
}

fn sys_write_device(_fd: i32, buf: usize, count: usize, info: &process::DeviceInfo) -> i64 {
    match info.dev_type {
        process::DeviceType::Recovery => {
            // [T-111 L3] Una orden por escritura; corre aquí (install suelta el cerrojo por MiB).
            let mut kbuf = [0u8; 257];
            let n = count.min(kbuf.len());
            if paging::copy_from_user(&mut kbuf[..n], buf, n).is_err() { return -14; }
            match crate::system::recuperacion::escribir(&kbuf[..n]) {
                r if r < 0 => r,
                _ => count as i64,
            }
        }
        process::DeviceType::Null | process::DeviceType::Zero | process::DeviceType::Urandom => count as i64,
        process::DeviceType::Kbd => {
            // Keyboard driver writing scancodes
            let mut kbuf = [0u8; 64];
            let to_copy = count.min(64);
            if paging::copy_from_user(&mut kbuf[..to_copy], buf, to_copy).is_err() {
                return -14;
            }
            kbd_buf_write(&kbuf[..to_copy]);
            serial::write_str("[DEV] /dev/kbd write ");
            serial::write_usize(to_copy);
            serial::write_str(" bytes\n");
            to_copy as i64
        }
        process::DeviceType::Block(_) => {
            // [T-090] Los nodos de bloque se leen; escribir en crudo bajo un
            // sistema montado lo corrompería, y aún no se distingue.
            serial::write_str("[DEV] write not supported on block nodes\n");
            -1
        }
        process::DeviceType::Dsp => {
            crate::drivers::audio::audio_write(buf, count)
        }
        process::DeviceType::Tty => {
            // /dev/tty: la salida va al mismo destino que stdout (consola/serie).
            let mut kbuf = [0u8; 256];
            let mut total = 0usize;
            while total < count {
                let to_copy = (count - total).min(256);
                match paging::copy_from_user(&mut kbuf[..to_copy], buf + total, to_copy) {
                    Ok(copied) => {
                        if copied == 0 { break; }
                        serial::write_bytes_user(&kbuf[..copied]);
                        crate::ui::terminal_r3::escribir(&kbuf[..copied]);
                        total += copied;
                    }
                    Err(()) => {
                        if total > 0 { return total as i64; }
                        return -14;
                    }
                }
            }
            total as i64
        }
        process::DeviceType::Drm => -22,
    }
}
