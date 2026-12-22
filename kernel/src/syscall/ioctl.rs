//! `ioctl` general y pseudoterminales (`posix_openpt`, `ptsname_r`).
//!
//! Separado de `syscall/mod.rs` sin cambios en el código (T-076).

use super::*;

/// Estado termios real de la consola (tty de control de los procesos `run`).
/// Valores iniciales = los que TCGETS ha reportado siempre (TEST 315/2862
/// dependen de B38400, VMIN=1 y VEOF=4). TCSETS lo actualiza y TCGETS lo
/// devuelve: `stty` puede leer y fijar banderas con persistencia real.
pub(super) static CONSOLE_TERMIOS: Spinlock<[u8; 36]> = Spinlock::new([
    0x00, 0x45, 0x00, 0x00, // c_iflag  = ICRNL|IXON|IUTF8 (0x4500)
    0x05, 0x00, 0x00, 0x00, // c_oflag  = OPOST|ONLCR (0x5)
    0xbf, 0x04, 0x00, 0x00, // c_cflag  = B38400|CS8|CREAD|HUPCL (0x4bf)
    0x3b, 0x8a, 0x00, 0x00, // c_lflag  = ISIG|ICANON|ECHO|ECHOE|ECHOK|ECHOCTL|ECHOKE|IEXTEN
    0x00,                   // c_line
    3, 28, 127, 21, 4, 0, 1, 0, 17, 19, 26, 0, 18, 15, 23, 22, 0, 0, 0, // c_cc[19]
]);

pub(super) fn sys_ioctl(fd: i32, request: u64, arg: usize) -> i64 {
    if fd < 0 || fd as usize >= process::MAX_FDS {
        return -9; // -EBADF
    }
    let proc = match process::current_process() {
        Some(p) => p,
        None => return -9,
    };
    let entry = match process::fd_get(proc, fd as usize) {
        Some(e) => e,
        None => return -9,
    };
    // [MILESTONE2-DIAG] TODO ioctl sobre Null (/dev/udmabuf comparte tipo con
    // /dev/null): el guard solo capturaba UDMABUF_CREATE (0x7542) y en
    // v46+ hubo 0 llamadas — ver qué cmd real hace Mesa tras el open.
    if let process::FdType::Device(info) = &entry.fd_type {
        if info.dev_type == process::DeviceType::Null {
            serial::write_str("[NULL-IOCTL] fd=");
            serial::write_usize(fd as usize);
            serial::write_str(" req=");
            serial::write_hex(request as usize);
            serial::write_str("\n");
        }
    }
    if es_ioctl_drm(request) {
        match &entry.fd_type {
            process::FdType::Device(info) if info.dev_type == process::DeviceType::Drm => {
                return sys_drm_ioctl(info.pos, request, arg);
            }
            _ => return -25,
        }
    }

    // [MILESTONE2] /dev/udmabuf: UDMABUF_CREATE devuelve el NUEVO fd como valor
    // del ioctl (asi lo hace el driver real de Linux). El stub anterior caia
    // en el default del match (-EINVAL) y Mesa (libgallium), que sondea
    // /dev/udmabuf al iniciar junto a /proc/stat, desreferenciaba el
    // resultado NULL (#PF CR2=0x1B, RIP en libgallium) y mataba a SDL2 con
    // SIGSEGV en la fase 6 de la sonda. Devolvemos un clon del memfd
    // origen: sus paginas son comunes y el mmap del cliente las resuelve
    // eager (fix de memfd_compartido en sys_mmap).
    const UDMABUF_CREATE: u64 = 0x4018_7542; // _IOW('u', 0x42, 24 B: memfd, flags, offset, size)
    if request == UDMABUF_CREATE || (request & 0xffff) == 0x7542 {
        serial::write_str("[UDMABUF] CREATE pid=");
        serial::write_usize(proc.pid as usize);
        serial::write_str(" req=");
        serial::write_hex(request as usize);
        serial::write_str("\n");
        if arg == 0 || !verify_user_buffer(arg, 24) { return -14; }
        let mut raw = [0u8; 24];
        if paging::copy_from_user(&mut raw, arg, 24).is_err() { return -14; }
        let memfd = i32::from_ne_bytes(raw[0..4].try_into().unwrap());
        let offset = u64::from_ne_bytes(raw[8..16].try_into().unwrap());
        let size = u64::from_ne_bytes(raw[16..24].try_into().unwrap());
        if memfd < 0 || size == 0 { return -22; }
        let e = match process::fd_get(proc, memfd as usize) { Some(e) => *e, None => return -9 };
        let tam = match &e.fd_type {
            process::FdType::FsFile(info) => {
                if !crate::mem::shared_pages::es_memfd(&info.path[..info.path_len]) { return -22; }
                info.size
            }
            _ => return -22,
        };
        if offset > tam || size > tam - offset { return -22; }
        let clone_copy = process::fd_clone_entry(&e);
        let p2 = match process::current_process() { Some(p) => p, None => return -9 };
        return match process::fd_alloc(p2, clone_copy) {
            Some(n) => n as i64,
            None => -24, // -EMFILE
        };
    }

    match request {
        // [b190] FIOCLEX / FIONCLEX: poner o quitar FD_CLOEXEC por ioctl. CPython los usa
        // como via rapida de set_inheritable() al abrir cada modulo (open_code): sin ellos
        // devolvia EINVAL y el interprete moria con "Failed to import encodings module".
        0x5451 | 0x5450 => {
            let p2 = match process::current_process() { Some(p) => p, None => return -9 };
            match process::fd_get_mut(p2, fd as usize) {
                Some(e) => { e.flags = if request == 0x5451 { e.flags | 1 } else { e.flags & !1 }; 0 }
                None => -9,
            }
        }
        0x540E => { // [T-006] TIOCSCTTY: login_tty tras setsid/forkpty
            match entry.fd_type {
                process::FdType::PtySlave(id) => process::tiocsctty(id),
                _ => -25, // ENOTTY
            }
        }
        // [CONTROL DE TRABAJOS] grupo en primer plano de consola o del PTY correspondiente.
        0x540F => { // TIOCGPGRP
            if !verify_user_buffer(arg, 4) { return -14; }
            let pg = match entry.fd_type {
                process::FdType::PtyMaster(id) | process::FdType::PtySlave(id) => {
                    process::pty_fg_pgid(id).unwrap_or(0)
                }
                _ => crate::process::fg_pgid(),
            } as u32;
            if paging::copy_to_user(arg, &pg.to_le_bytes()).is_err() { return -14; }
            0
        }
        0x5410 => { // TIOCSPGRP
            if !verify_user_buffer(arg, 4) { return -14; }
            let mut b = [0u8; 4];
            if paging::copy_from_user(&mut b, arg, 4).is_err() { return -14; }
            let pg = u32::from_le_bytes(b) as u64;
            if pg == 0 { return -22; }
            match entry.fd_type {
                process::FdType::PtyMaster(id) | process::FdType::PtySlave(id) => {
                    process::pty_set_fg_pgid(id, pg)
                }
                _ => {
                    // Sólo el grupo de primer plano (o quien ignora SIGTTOU) puede ceder la consola.
                    if let Some(err) = crate::process::signals::tty_access_check(crate::process::signals::SIGTTOU) {
                        return err;
                    }
                    crate::process::set_fg_pgid(pg);
                    0
                }
            }
        }
        TIOCGWINSZ => {
            match &entry.fd_type {
                process::FdType::Stdin | process::FdType::Stdout | process::FdType::Stderr | process::FdType::Device(_) | process::FdType::PtyMaster(_) | process::FdType::PtySlave(_) => {
                    if !verify_user_buffer(arg, core::mem::size_of::<WinSize>()) {
                        return -14; // -EFAULT
                    }
                    // [TERM-R3] Con una sesión del terminal del escritorio, el tamaño
                    // real de la rejilla (readline y ncurses ajustan a él).
                    // [T-111] Un pty da el tamaño que le puso su emulador (TIOCSWINSZ).
                    let ws = match &entry.fd_type {
                        process::FdType::PtyMaster(id) | process::FdType::PtySlave(id) => {
                            let [ws_row, ws_col, ws_xpixel, ws_ypixel] = process::pty_winsize(*id);
                            WinSize { ws_row, ws_col, ws_xpixel, ws_ypixel }
                        }
                        _ => {
                            let (rows, cols) = crate::ui::terminal_r3::size().unwrap_or((25, 80));
                            WinSize { ws_row: rows, ws_col: cols, ws_xpixel: cols.saturating_mul(8), ws_ypixel: rows.saturating_mul(16) }
                        }
                    };
                    let ws_bytes = crate::mem::plain::as_bytes(&ws);
                    if paging::copy_to_user(arg, ws_bytes).is_err() {
                        return -14;
                    }
                    0
                }
                _ => -25, // -ENOTTY
            }
        }
        TIOCSWINSZ => {
            match &entry.fd_type {
                process::FdType::Stdin | process::FdType::Stdout | process::FdType::Stderr | process::FdType::Device(_) | process::FdType::PtyMaster(_) | process::FdType::PtySlave(_) => {
                    if !verify_user_buffer(arg, core::mem::size_of::<WinSize>()) {
                        return -14; // -EFAULT
                    }
                    // [T-111] En un pty se guarda (por pty) y avisa con SIGWINCH; en la consola
                    // el tamaño lo fija la pantalla y se acepta sin efecto, como antes.
                    if let process::FdType::PtyMaster(id) | process::FdType::PtySlave(id) = &entry.fd_type {
                        let mut b = [0u8; 8];
                        if paging::copy_from_user(&mut b, arg, 8).is_err() { return -14; }
                        let v = |i: usize| u16::from_le_bytes([b[2 * i], b[2 * i + 1]]);
                        process::pty_set_winsize(*id, [v(0), v(1), v(2), v(3)]);
                    }
                    0
                }
                _ => -25, // -ENOTTY
            }
        }
        TCGETS => {
            const KERNEL_TERMIOS: usize = 36;
            match &entry.fd_type {
                process::FdType::Stdin | process::FdType::Stdout | process::FdType::Stderr | process::FdType::Device(_) | process::FdType::PtyMaster(_) | process::FdType::PtySlave(_) => {
                    if !verify_user_buffer(arg, KERNEL_TERMIOS) {
                        return -14; // -EFAULT
                    }
                    // [T-004] struct termios del NUCLEO Linux: 4 banderas de 32 bits
                    // + c_line + c_cc[19] = 36 bytes, SIN velocidades (la velocidad va
                    // en CBAUD de c_cflag: 0x0F = B38400). El estado es REAL: lo
                    // actualiza TCSETS y lo respeta la disciplina del PTY.
                    let raw = match &entry.fd_type {
                        process::FdType::PtyMaster(id) | process::FdType::PtySlave(id) => process::pty_termios(*id),
                        _ => *CONSOLE_TERMIOS.lock(),
                    };
                    if paging::copy_to_user(arg, &raw).is_err() {
                        return -14;
                    }
                    0
                }
                _ => -25, // -ENOTTY
            }
        }
        TCSETS | TCSETSW | TCSETSF => {
            match &entry.fd_type {
                process::FdType::Stdin | process::FdType::Stdout | process::FdType::Stderr | process::FdType::Device(_) | process::FdType::PtyMaster(_) | process::FdType::PtySlave(_) => {
                    if !verify_user_buffer(arg, 36) { // [T-004] termios del nucleo Linux: 36 bytes
                        return -14;
                    }
                    let mut raw = [0u8; 36];
                    if paging::copy_from_user(&mut raw, arg, 36).is_err() {
                        return -14;
                    }
                    match &entry.fd_type {
                        process::FdType::PtyMaster(id) | process::FdType::PtySlave(id) => process::pty_set_termios(*id, &raw),
                        _ => { *CONSOLE_TERMIOS.lock() = raw; }
                    }
                    0
                }
                _ => -25,
            }
        }
        0x80045430 => { // TIOCGPTN (get pty number)
            match &entry.fd_type {
                process::FdType::PtyMaster(id) => {
                    if !verify_user_buffer(arg, 4) { return -14; }
                    let id_val = *id as i32;
                    if paging::copy_to_user(arg, &id_val.to_ne_bytes()).is_err() {
                        return -14;
                    }
                    0
                }
                _ => -25, // -ENOTTY
            }
        }
        0x40045431 => { // TIOCSPTLCK (lock/unlock pty)
            match &entry.fd_type {
                process::FdType::PtyMaster(id) => {
                    if !verify_user_buffer(arg, 4) { return -14; }
                    let mut lock_val = [0u8; 4];
                    if paging::copy_from_user(&mut lock_val, arg, 4).is_err() {
                        return -14;
                    }
                    let lock = i32::from_ne_bytes(lock_val);
                    let mut ptab = process::PTY_TABLE.lock();
                    if let Some(pty) = ptab.ptys.get_mut(*id as usize) {
                        pty.locked = lock != 0;
                        0
                    } else {
                        -9
                    }
                }
                _ => -25, // -ENOTTY
            }
        }
        FIONREAD => {
            if !verify_user_buffer(arg, 4) {
                return -14; // -EFAULT
            }
            let bytes_avail: i32 = match &entry.fd_type {
                process::FdType::PipeRead(pipe_id) => {
                    let ptab = process::PIPE_TABLE.lock();
                    ptab.pipes.get(*pipe_id as usize).map(|p| p.count as i32).unwrap_or(0)
                }
                process::FdType::SocketPairEnd { read_pipe, .. } => {
                    let ptab = process::PIPE_TABLE.lock();
                    ptab.pipes.get(*read_pipe as usize).map(|p| p.count as i32).unwrap_or(0)
                }
                process::FdType::EventFd(id) => {
                    let table = process::EVENTFD_TABLE.lock();
                    if table.fds.get(*id as usize).map(|ef| ef.val > 0).unwrap_or(false) {
                        8
                    } else {
                        0
                    }
                }
                process::FdType::PtyMaster(id) => {
                    let ptab = process::PTY_TABLE.lock();
                    if let Some(pty) = ptab.ptys.get(*id as usize) {
                        let pipes = process::PIPE_TABLE.lock();
                        pipes.pipes.get(pty.master_pipe as usize).map(|p| p.count as i32).unwrap_or(0)
                    } else { 0 }
                }
                process::FdType::PtySlave(id) => {
                    let ptab = process::PTY_TABLE.lock();
                    if let Some(pty) = ptab.ptys.get(*id as usize) {
                        let pipes = process::PIPE_TABLE.lock();
                        pipes.pipes.get(pty.slave_pipe as usize).map(|p| p.count as i32).unwrap_or(0)
                    } else { 0 }
                }
                process::FdType::FsFile(info) => {
                    let path_str = core::str::from_utf8(&info.path[..info.path_len]).unwrap_or("");
                    vfs::meta_fs(path_str).map(|m| (m.3.saturating_sub(info.pos as usize)) as i32).unwrap_or(0)
                }
                _ => 0,
            };
            if paging::copy_to_user(arg, &bytes_avail.to_ne_bytes()).is_err() {
                return -14;
            }
            0
        }
        FIONBIO => {
            if !verify_user_buffer(arg, 4) { return -14; }
            let mut raw = [0u8; 4];
            if paging::copy_from_user(&mut raw, arg, 4).is_err() { return -14; }
            let active = i32::from_ne_bytes(raw) != 0;
            let proc = match process::current_process() { Some(p) => p, None => return -9 };
            match process::fd_get_mut(proc, fd as usize) {
                Some(e) => { process::fd_set_nonblocking(e, active); 0 }
                None => -9,
            }
        }
        // [T-098] Portix no tiene dispositivos loop (retirados el 2026-12-07; si vuelven,
        // será con RFC propia). Antes estas peticiones devolvían 0 sin hacer nada y
        // LOOP_GET_STATUS64 rellenaba ceros: un programa creía haber asociado un fichero.
        // Las del tipo 'L' (LOOP_SET_FD 0x4C00 … LOOP_CTL_GET_FREE 0x4C82) dan ENOTTY,
        // lo mismo que Linux sobre un descriptor que no es un dispositivo loop.
        0x4C00..=0x4CFF => -25, // -ENOTTY
        _ => -22, // -EINVAL
    }
}

pub(super) fn sys_posix_openpt(flags: i32) -> i64 {
    let id = match process::pty_alloc() {
        Some(i) => i,
        None => return -24, // -EMFILE
    };
    let proc = match process::current_process() {
        Some(p) => p,
        None => {
            process::pty_close(id);
            return -24;
        }
    };
    let cloexec = (flags & 0x80000) != 0;
    let mut entry = process::FdEntry::new(process::FdType::PtyMaster(id));
    entry.flags = if cloexec { 1 } else { 0 };
    if (flags & 0x800) != 0 {
        entry.flags |= 0x800;
    }
    match process::fd_alloc(proc, entry) {
        Some(f) => f as i64,
        None => {
            process::pty_close(id);
            -24 // -EMFILE
        }
    }
}

pub(super) fn sys_ptsname_r(fd: i32, buf_ptr: usize, buflen: usize) -> i64 {
    if fd < 0 || fd as usize >= process::MAX_FDS {
        return -9; // -EBADF
    }
    if buflen < 12 {
        return -34; // -ERANGE
    }
    if !verify_user_buffer(buf_ptr, buflen) {
        return -14; // -EFAULT
    }
    let proc = match process::current_process() {
        Some(p) => p,
        None => return -9,
    };
    let fde = match process::fd_get(proc, fd as usize) {
        Some(e) => e,
        None => return -9,
    };
    let pty_id = match fde.fd_type {
        process::FdType::PtyMaster(id) => id,
        _ => return -25, // -ENOTTY
    };

    let mut name_buf = [0u8; 32];
    let prefix = b"/dev/pts/";
    name_buf[..9].copy_from_slice(prefix);
    let mut num_str = [0u8; 10];
    let mut temp = pty_id;
    let idx = if temp == 0 {
        num_str[0] = b'0';
        1
    } else {
        let mut digits = [0u8; 10];
        let mut d_idx = 0;
        while temp > 0 {
            digits[d_idx] = b'0' + (temp % 10) as u8;
            temp /= 10;
            d_idx += 1;
        }
        for i in 0..d_idx {
            num_str[i] = digits[d_idx - 1 - i];
        }
        d_idx
    };
    name_buf[9..9 + idx].copy_from_slice(&num_str[..idx]);
    let total_len = 9 + idx;
    name_buf[total_len] = 0;

    if total_len + 1 > buflen {
        return -34; // -ERANGE
    }

    if paging::copy_to_user(buf_ptr, &name_buf[..total_len + 1]).is_err() {
        return -14;
    }
    0
}
