//! Copia entre descriptores sin pasar por el usuario: `copy_file_range`, `splice`, `tee`, `vmsplice` y `sendfile`.
//!
//! Separado de `syscall/mod.rs` sin cambios en el código (T-076).

use super::*;

// ── Syscalls 160-169: Advanced High-Performance I/O, IPC & Memory ─────────

pub(super) fn sys_copy_file_range(fd_in: i32, off_in_ptr: usize, fd_out: i32, off_out_ptr: usize, len: usize) -> i64 {
    if fd_in < 0 || fd_in as usize >= process::MAX_FDS || fd_out < 0 || fd_out as usize >= process::MAX_FDS {
        return -9; // -EBADF
    }
    let proc = match process::current_process() {
        Some(p) => p,
        None => return -9,
    };
    if process::fd_get(proc, fd_in as usize).is_none() || process::fd_get(proc, fd_out as usize).is_none() {
        return -9; // -EBADF
    }
    if len == 0 {
        return 0;
    }

    let mut cur_in_off: i64 = if off_in_ptr != 0 {
        if !verify_user_buffer(off_in_ptr, 8) { return -14; }
        let mut b = [0u8; 8];
        if paging::copy_from_user(&mut b, off_in_ptr, 8).is_err() { return -14; }
        let o = i64::from_ne_bytes(b);
        if o < 0 { return -22; }
        o
    } else {
        match process::fd_get(proc, fd_in as usize).map(|e| &e.fd_type) {
            Some(process::FdType::FsFile(info)) => info.pos as i64,
            _ => return -22, // -EINVAL
        }
    };

    let mut cur_out_off: i64 = if off_out_ptr != 0 {
        if !verify_user_buffer(off_out_ptr, 8) { return -14; }
        let mut b = [0u8; 8];
        if paging::copy_from_user(&mut b, off_out_ptr, 8).is_err() { return -14; }
        let o = i64::from_ne_bytes(b);
        if o < 0 { return -22; }
        o
    } else {
        match process::fd_get(proc, fd_out as usize).map(|e| &e.fd_type) {
            Some(process::FdType::FsFile(info)) => info.pos as i64,
            _ => return -22, // -EINVAL
        }
    };

    let mut total_copied = 0usize;
    let mut chunk = [0u8; 512];

    while total_copied < len {
        let to_copy = (len - total_copied).min(chunk.len());
        let read_bytes = match process::fd_get(proc, fd_in as usize).map(|e| &e.fd_type) {
            Some(process::FdType::FsFile(info)) => {
                let path_str = match core::str::from_utf8(&info.path[..info.path_len]) {
                    Ok(s) => s,
                    Err(_) => return -22,
                };
                match crate::drivers::storage::vfs::leer_fs(path_str, cur_in_off as u64, &mut chunk[..to_copy]) {
                    Ok(n) => n,
                    Err(_) => break,
                }
            }
            _ => return -22,
        };

        if read_bytes == 0 {
            break;
        }

        let written_bytes = match process::fd_get(proc, fd_out as usize).map(|e| &e.fd_type) {
            Some(process::FdType::FsFile(info)) => {
                let path_str = match core::str::from_utf8(&info.path[..info.path_len]) {
                    Ok(s) => s,
                    Err(_) => return -22,
                };
                match crate::drivers::storage::vfs::escribir_fs(path_str, cur_out_off as u64, &chunk[..read_bytes]) {
                    Ok(n) => n,
                    Err(_) => break,
                }
            }
            _ => return -22,
        };

        cur_in_off += written_bytes as i64;
        cur_out_off += written_bytes as i64;
        total_copied += written_bytes;

        if written_bytes < read_bytes {
            break;
        }
    }

    if off_in_ptr != 0 {
        let _ = paging::copy_to_user(off_in_ptr, &cur_in_off.to_ne_bytes());
    } else if let Some(fde) = process::fd_get_mut(proc, fd_in as usize) {
        match &mut fde.fd_type {
            process::FdType::FsFile(ref mut info) => { info.pos = cur_in_off as u64; crate::syscall::cerrojos::guardar_posicion(info.ofd, info.pos); }
            _ => {}
        }
    }

    if off_out_ptr != 0 {
        let _ = paging::copy_to_user(off_out_ptr, &cur_out_off.to_ne_bytes());
    }
    if let Some(fde) = process::fd_get_mut(proc, fd_out as usize) {
        match &mut fde.fd_type {
            process::FdType::FsFile(ref mut info) => {
                if off_out_ptr == 0 {
                    info.pos = cur_out_off as u64;
                    crate::syscall::cerrojos::guardar_posicion(info.ofd, info.pos);
                }
                let path_str = core::str::from_utf8(&info.path[..info.path_len]).unwrap_or("");
                let new_sz = vfs::tam_fs(path_str).unwrap_or(0) as u64;
                info.size = new_sz;
            }
            _ => {}
        }
    }

    total_copied as i64
}

pub(super) fn sys_splice(fd_in: i32, off_in_ptr: usize, fd_out: i32, off_out_ptr: usize, len: usize) -> i64 {
    let _ = (off_in_ptr, off_out_ptr);
    if fd_in < 0 || fd_in as usize >= process::MAX_FDS || fd_out < 0 || fd_out as usize >= process::MAX_FDS {
        return -9; // -EBADF
    }
    let proc = match process::current_process() {
        Some(p) => p,
        None => return -9,
    };
    let in_type = match process::fd_get(proc, fd_in as usize) {
        Some(e) => e.fd_type,
        None => return -9,
    };
    let out_type = match process::fd_get(proc, fd_out as usize) {
        Some(e) => e.fd_type,
        None => return -9,
    };

    let in_is_pipe = matches!(in_type, process::FdType::PipeRead(_) | process::FdType::SocketPairEnd { .. } | process::FdType::PtyMaster(_) | process::FdType::PtySlave(_));
    let out_is_pipe = matches!(out_type, process::FdType::PipeWrite(_) | process::FdType::SocketPairEnd { .. } | process::FdType::PtyMaster(_) | process::FdType::PtySlave(_));

    if !in_is_pipe && !out_is_pipe {
        return -22; // -EINVAL (at least one must be a pipe)
    }

    let mut total = 0usize;
    let mut chunk = [0u8; 128];
    while total < len {
        let to_read = (len - total).min(128);
        let n = match in_type {
            process::FdType::PipeRead(pipe_id) => {
                let mut read_cnt = 0;
                while read_cnt < to_read {
                    match process::pipe_read_byte(pipe_id) {
                        Some(b) => { chunk[read_cnt] = b; read_cnt += 1; }
                        None => break,
                    }
                }
                read_cnt
            }
            process::FdType::SocketPairEnd { read_pipe, .. } => {
                let mut read_cnt = 0;
                while read_cnt < to_read {
                    match process::pipe_read_byte(read_pipe) {
                        Some(b) => { chunk[read_cnt] = b; read_cnt += 1; }
                        None => break,
                    }
                }
                read_cnt
            }
            process::FdType::PtyMaster(id) => {
                let ptab = process::PTY_TABLE.lock();
                let master_pipe = ptab.ptys.get(id as usize).map(|p| p.master_pipe);
                drop(ptab);
                let mut read_cnt = 0;
                if let Some(pipe_id) = master_pipe {
                    while read_cnt < to_read {
                        match process::pipe_read_byte(pipe_id) {
                            Some(b) => { chunk[read_cnt] = b; read_cnt += 1; }
                            None => break,
                        }
                    }
                }
                read_cnt
            }
            process::FdType::PtySlave(id) => {
                let ptab = process::PTY_TABLE.lock();
                let slave_pipe = ptab.ptys.get(id as usize).map(|p| p.slave_pipe);
                drop(ptab);
                let mut read_cnt = 0;
                if let Some(pipe_id) = slave_pipe {
                    while read_cnt < to_read {
                        match process::pipe_read_byte(pipe_id) {
                            Some(b) => { chunk[read_cnt] = b; read_cnt += 1; }
                            None => break,
                        }
                    }
                }
                read_cnt
            }
            process::FdType::FsFile(info) => {
                let path_str = match core::str::from_utf8(&info.path[..info.path_len]) {
                    Ok(s) => s,
                    Err(_) => break,
                };
                match crate::drivers::storage::vfs::leer_fs(path_str, info.pos as u64, &mut chunk[..to_read]) {
                    Ok(n) => {
                        if let Some(fde) = process::fd_get_mut(proc, fd_in as usize) {
                            if let process::FdType::FsFile(ref mut i) = fde.fd_type {
                                i.pos += n as u64;
                                crate::syscall::cerrojos::guardar_posicion(i.ofd, i.pos);
                            }
                        }
                        n
                    }
                    Err(_) => break,
                }
            }
            _ => break,
        };

        if n == 0 {
            break;
        }

        let written = match out_type {
            process::FdType::PipeWrite(pipe_id) => {
                let mut wr = 0;
                for i in 0..n {
                    if process::pipe_write_byte(pipe_id, chunk[i]) { wr += 1; } else { break; }
                }
                wr
            }
            process::FdType::SocketPairEnd { write_pipe, .. } => {
                let mut wr = 0;
                for i in 0..n {
                    if process::pipe_write_byte(write_pipe, chunk[i]) { wr += 1; } else { break; }
                }
                wr
            }
            process::FdType::PtyMaster(id) => {
                let ptab = process::PTY_TABLE.lock();
                let slave_pipe = ptab.ptys.get(id as usize).map(|p| p.slave_pipe);
                drop(ptab);
                let mut wr = 0;
                if let Some(pipe_id) = slave_pipe {
                    for i in 0..n {
                        if process::pipe_write_byte(pipe_id, chunk[i]) { wr += 1; } else { break; }
                    }
                }
                wr
            }
            process::FdType::PtySlave(id) => {
                let ptab = process::PTY_TABLE.lock();
                let master_pipe = ptab.ptys.get(id as usize).map(|p| p.master_pipe);
                drop(ptab);
                let mut wr = 0;
                if let Some(pipe_id) = master_pipe {
                    let onlcr = process::pty_onlcr(id); // [T-111] OPOST|ONLCR
                    for i in 0..n {
                        if process::pty_output_byte(pipe_id, chunk[i], onlcr) { wr += 1; } else { break; }
                    }
                }
                wr
            }
            process::FdType::FsFile(info) => {
                let path_str = match core::str::from_utf8(&info.path[..info.path_len]) {
                    Ok(s) => s,
                    Err(_) => break,
                };
                match crate::drivers::storage::vfs::escribir_fs(path_str, info.pos as u64, &chunk[..n]) {
                    Ok(w) => {
                        if let Some(fde) = process::fd_get_mut(proc, fd_out as usize) {
                            if let process::FdType::FsFile(ref mut i) = fde.fd_type {
                                i.pos += w as u64;
                                crate::syscall::cerrojos::guardar_posicion(i.ofd, i.pos);
                            }
                        }
                        w
                    }
                    Err(_) => break,
                }
            }
            _ => break,
        };

        total += written;
        if written < n {
            break;
        }
    }

    total as i64
}

pub(super) fn sys_tee(fd_in: i32, fd_out: i32, len: usize, flags: u32) -> i64 {
    let _ = flags;
    if fd_in == fd_out {
        return -22; // -EINVAL
    }
    if fd_in < 0 || fd_in as usize >= process::MAX_FDS || fd_out < 0 || fd_out as usize >= process::MAX_FDS {
        return -9; // -EBADF
    }
    let proc = match process::current_process() {
        Some(p) => p,
        None => return -9,
    };
    let in_pipe_id = match process::fd_get(proc, fd_in as usize).map(|e| e.fd_type) {
        Some(process::FdType::PipeRead(id)) => id,
        Some(process::FdType::SocketPairEnd { read_pipe, .. }) => read_pipe,
        _ => return -22, // -EINVAL
    };
    let out_pipe_id = match process::fd_get(proc, fd_out as usize).map(|e| e.fd_type) {
        Some(process::FdType::PipeWrite(id)) => id,
        Some(process::FdType::SocketPairEnd { write_pipe, .. }) => write_pipe,
        _ => return -22, // -EINVAL
    };

    let mut peek_buf = [0u8; 128];
    let to_peek = len.min(128);
    let peeked = process::pipe_peek_bytes(in_pipe_id, &mut peek_buf[..to_peek]);

    let mut written = 0usize;
    for i in 0..peeked {
        if process::pipe_write_byte(out_pipe_id, peek_buf[i]) {
            written += 1;
        } else {
            break;
        }
    }
    written as i64
}

pub(super) fn sys_vmsplice(fd: i32, iov_ptr: usize, nr_segs: usize, _flags: u32) -> i64 {
    if fd < 0 || fd as usize >= process::MAX_FDS {
        return -9; // -EBADF
    }
    let proc = match process::current_process() {
        Some(p) => p,
        None => return -9,
    };
    let entry = match process::fd_get(proc, fd as usize) {
        Some(e) => e.clone(),
        None => return -9,
    };
    // [T-188] El orden de Linux: el descriptor y que sea una tubería
    // (`get_pipe_info`: EBADF), después los segmentos (`import_iovec`: más de
    // UIO_MAXIOV, EINVAL; ninguno, 0 bytes sin leer el vector). Antes 0
    // segmentos daban EINVAL.
    if !matches!(entry.fd_type, process::FdType::PipeWrite(_) | process::FdType::PipeRead(_)) {
        return -9; // -EBADF
    }
    if nr_segs > 1024 {
        return -22; // -EINVAL
    }
    if nr_segs == 0 {
        return 0;
    }
    if iov_ptr == 0 || !verify_user_buffer(iov_ptr, nr_segs * 16) {
        return -14; // -EFAULT
    }
    match entry.fd_type {
        process::FdType::PipeWrite(pipe_id) => {
            let mut total = 0usize;
            for seg in 0..nr_segs {
                let mut iov_buf = [0u8; 16];
                if paging::copy_from_user(&mut iov_buf, iov_ptr + seg * 16, 16).is_err() {
                    return -14;
                }
                let base = usize::from_ne_bytes(iov_buf[0..8].try_into().unwrap_or([0; 8]));
                let len = usize::from_ne_bytes(iov_buf[8..16].try_into().unwrap_or([0; 8]));
                if len == 0 { continue; }
                if !verify_user_buffer(base, len) { return -14; }
                let mut chunk = [0u8; 128];
                let mut sub_total = 0;
                while sub_total < len {
                    let to_read = (len - sub_total).min(128);
                    if paging::copy_from_user(&mut chunk[..to_read], base + sub_total, to_read).is_err() {
                        break;
                    }
                    for i in 0..to_read {
                        if !process::pipe_write_byte(pipe_id, chunk[i]) {
                            return if total == 0 { -11 } else { total as i64 };
                        }
                        total += 1;
                        sub_total += 1;
                    }
                }
            }
            total as i64
        }
        process::FdType::PipeRead(pipe_id) => {
            let mut total = 0usize;
            for seg in 0..nr_segs {
                let mut iov_buf = [0u8; 16];
                if paging::copy_from_user(&mut iov_buf, iov_ptr + seg * 16, 16).is_err() {
                    return -14;
                }
                let base = usize::from_ne_bytes(iov_buf[0..8].try_into().unwrap_or([0; 8]));
                let len = usize::from_ne_bytes(iov_buf[8..16].try_into().unwrap_or([0; 8]));
                if len == 0 { continue; }
                if !verify_user_buffer(base, len) { return -14; }
                let mut chunk = [0u8; 128];
                let mut sub_total = 0;
                while sub_total < len {
                    let to_read = (len - sub_total).min(128);
                    let mut read_bytes = 0;
                    while read_bytes < to_read {
                        match process::pipe_read_byte(pipe_id) {
                            Some(b) => {
                                chunk[read_bytes] = b;
                                read_bytes += 1;
                            }
                            None => break,
                        }
                    }
                    if read_bytes == 0 { break; }
                    if paging::copy_to_user(base + sub_total, &chunk[..read_bytes]).is_err() {
                        return -14;
                    }
                    total += read_bytes;
                    sub_total += read_bytes;
                    if read_bytes < to_read { break; }
                }
            }
            total as i64
        }
        _ => -9, // [T-104] -EBADF, como Linux (fs/splice.c): vmsplice exige una tubería (antes -EINVAL)
    }
}

pub(super) fn sys_sendfile(out_fd: i32, in_fd: i32, offset_ptr: usize, count: usize) -> i64 {
    if count == 0 {
        return 0;
    }
    if out_fd < 0 || in_fd < 0 || out_fd as usize >= process::MAX_FDS || in_fd as usize >= process::MAX_FDS {
        return -9; // -EBADF
    }
    let proc = match process::current_process() {
        Some(p) => p,
        None => return -9,
    };
    if process::fd_get(proc, out_fd as usize).is_none() || process::fd_get(proc, in_fd as usize).is_none() {
        return -9; // -EBADF
    }
    if offset_ptr != 0 && !verify_user_buffer(offset_ptr, 8) {
        return -14; // -EFAULT
    }

    let cur_in_off: i64 = if offset_ptr != 0 {
        let mut b = [0u8; 8];
        if paging::copy_from_user(&mut b, offset_ptr, 8).is_err() {
            return -14;
        }
        let o = i64::from_ne_bytes(b);
        if o < 0 { return -22; }
        o
    } else {
        match process::fd_get(proc, in_fd as usize).map(|e| e.fd_type) {
            Some(process::FdType::FsFile(info)) => info.pos as i64,
            _ => 0,
        }
    };

    let mut total_transferred = 0usize;
    let mut chunk = [0u8; 512];

    while total_transferred < count {
        let to_read = (count - total_transferred).min(chunk.len());
        let read_bytes = match process::fd_get(proc, in_fd as usize).map(|e| e.fd_type) {
            Some(process::FdType::FsFile(info)) => {
                let path_str = match core::str::from_utf8(&info.path[..info.path_len]) {
                    Ok(s) => s,
                    Err(_) => break,
                };
                match crate::drivers::storage::vfs::leer_fs(path_str, (cur_in_off as u64) + (total_transferred as u64), &mut chunk[..to_read]) {
                    Ok(n) => n,
                    Err(_) => break,
                }
            }
            Some(process::FdType::PipeRead(pipe_id)) => {
                let mut read_cnt = 0;
                while read_cnt < to_read {
                    match process::pipe_read_byte(pipe_id) {
                        Some(b) => { chunk[read_cnt] = b; read_cnt += 1; }
                        None => break,
                    }
                }
                read_cnt
            }
            // [T-004] busybox `head -c N /dev/zero` usa sendfile(2): /dev/zero y /dev/null como entrada.
            Some(process::FdType::Device(info)) if info.dev_type == process::DeviceType::Zero => {
                for b in chunk[..to_read].iter_mut() { *b = 0; }
                to_read
            }
            Some(process::FdType::Device(info)) if info.dev_type == process::DeviceType::Null => 0,
            _ => break,
        };

        if read_bytes == 0 {
            break;
        }

        let written = match process::fd_get(proc, out_fd as usize).map(|e| e.fd_type) {
            Some(process::FdType::PipeWrite(pipe_id)) => {
                let mut wr = 0;
                let no_bloqueante = process::fd_get(proc, out_fd as usize).map(process::fd_no_bloqueante).unwrap_or(false);
                for i in 0..read_bytes {
                    if process::pipe_write_byte(pipe_id, chunk[i]) {
                        wr += 1;
                    } else {
                        // [T-004] tubería llena: bloquear como write(2) (tope 10 s)
                        if no_bloqueante { break; }
                        let tope = crate::time::pit::ticks().wrapping_add(TOPE_BLOQUEO_TICKS);
                        while !process::pipe_has_space(pipe_id) && process::pipe_has_readers(pipe_id)
                            && crate::time::pit::ticks() < tope && !crate::process::signals::signal_interrupts()
                        {
                            crate::process::scheduler::wait_hlt_preemptible();
                        }
                        if process::pipe_write_byte(pipe_id, chunk[i]) { wr += 1; } else { break; }
                    }
                }
                wr
            }
            Some(process::FdType::FsFile(info)) => {
                let path_str = match core::str::from_utf8(&info.path[..info.path_len]) {
                    Ok(s) => s,
                    Err(_) => break,
                };
                match crate::drivers::storage::vfs::escribir_fs(path_str, info.pos as u64, &chunk[..read_bytes]) {
                    Ok(n) => {
                        if let Some(fde) = process::fd_get_mut(proc, out_fd as usize) {
                            if let process::FdType::FsFile(ref mut i) = fde.fd_type {
                                i.pos += n as u64;
                                crate::syscall::cerrojos::guardar_posicion(i.ofd, i.pos);
                            }
                        }
                        n
                    }
                    Err(_) => break,
                }
            }
            Some(process::FdType::Stdout) | Some(process::FdType::Stderr) => {
                // [T-045] La consola sólo transporta texto: los bytes del
                // llamador se sanean (no imprimibles -> '.') como en el resto
                // de la consola. Antes se copiaban crudos al UART y un
                // `sendfile` de un binario a stdout inundaba la serie con
                // ceros, rompiendo las comprobaciones de texto.
                serial::write_bytes_texto(&chunk[..read_bytes]);
                read_bytes
            }
            _ => break,
        };

        total_transferred += written;
        if written < read_bytes {
            break;
        }
    }

    if offset_ptr != 0 {
        let new_off = cur_in_off + (total_transferred as i64);
        let _ = paging::copy_to_user(offset_ptr, &new_off.to_ne_bytes());
    } else {
        if let Some(fde) = process::fd_get_mut(proc, in_fd as usize) {
            match fde.fd_type {
                process::FdType::FsFile(ref mut info) => {
                    info.pos = (cur_in_off + (total_transferred as i64)) as u64;
                    crate::syscall::cerrojos::guardar_posicion(info.ofd, info.pos);
                }
                _ => {}
            }
        }
    }

    total_transferred as i64
}
