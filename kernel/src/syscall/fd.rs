//! Descriptores: `close`, `dup*`, `fcntl`, `lseek`, tuberías, `close_range` y `flock`.
//!
//! Separado de `syscall/mod.rs` sin cambios en el código (T-076).

use super::*;

// ── SYS_CLOSE ────────────────────────────────────────────────────────────

pub(super) fn sys_close(fd: i32) -> i64 {
    if fd < 0 || fd as usize >= process::MAX_FDS { return -9; }
    if let Some(mut proc) = process::current_process() {
        // [2.2.0] Sin el cerrojo grande sólo un fichero del VFS sin cerrojos
        // POSIX/flock vivos (soltarlos puede despertar a otros procesos).
        if crate::arch::bkl::attempt_active() {
            let file = matches!(process::fd_table(proc)[fd as usize], Some(process::FdEntry { fd_type: process::FdType::FsFile(_), .. }));
            if !file || file_locks::has_locks() { crate::arch::bkl::abort_attempt(); return -11; }
        }
        if process::fd_table(proc)[fd as usize].is_none() {
            if serial::trace_enabled() {
                serial::write_str("[SYS] CLOSE: fd not open (EBADF)\n");
            }
            return -9;
        }
        process::fd_close(&mut proc, fd as usize);
        if serial::trace_enabled() {
            { let _line = crate::drivers::serial::block(); // [2.2.0] una sola linea en la serie
                serial::write_str("[SYS] CLOSE fd=");
                serial::write_usize(fd as usize);
                serial::write_str("\n");
            }
        }
        0
    } else {
        -1
    }
}

// ── SYS_DUP2 ─────────────────────────────────────────────────────────────

pub(super) fn sys_dup2(oldfd: i32, newfd: i32) -> i64 {
    let proc = match process::current_process() {
        Some(p) => p,
        None => return -3,
    };
    if oldfd < 0 || oldfd as usize >= process::MAX_FDS { return -9; }
    if newfd < 0 || newfd as usize >= process::MAX_FDS { return -9; }

    // dup2(fd, fd) valida el fd pero no duplica la descripción ni sus
    // referencias; antes de clonar evita fugas en pipes, DRM y otros objetos.
    if oldfd == newfd {
        return if process::fd_get(proc, oldfd as usize).is_some() { newfd as i64 } else { -9 };
    }
    let mut src = match process::fd_get(proc, oldfd as usize) {
        Some(e) => process::fd_clone_entry(e),
        None => return -9, // oldfd is not an open file descriptor
    };
    src.flags &= !1; // [defecto 33] POSIX: dup2 no hereda FD_CLOEXEC

    // Close newfd cleanly first if already open to prevent resource/pipe leaks
    process::fd_close(proc, newfd as usize);

    let _ = process::fd_alloc_at(proc, newfd as usize, src);

    if serial::trace_enabled() {
        { let _line = crate::drivers::serial::block(); // [2.2.0] una sola linea en la serie
            serial::write_str("[SYS] DUP2 oldfd=");
            serial::write_usize(oldfd as usize);
            serial::write_str(" newfd=");
            serial::write_usize(newfd as usize);
            serial::write_str("\n");
        }
    }

    newfd as i64
}

pub(super) fn sys_dup(oldfd: i32) -> i64 {
    let proc = match process::current_process() {
        Some(p) => p,
        None => return -3,
    };
    if oldfd < 0 || oldfd as usize >= process::MAX_FDS { return -9; }

    let mut src = match process::fd_get(proc, oldfd as usize) {
        Some(e) => process::fd_clone_entry(e),
        None => return -9,
    };
    src.flags &= !1; // [defecto 33] POSIX: dup no hereda FD_CLOEXEC

    match process::fd_alloc(proc, src) {
        Some(newfd) => {
            if serial::trace_enabled() {
                { let _line = crate::drivers::serial::block(); // [2.2.0] una sola linea en la serie
                    serial::write_str("[SYS] DUP oldfd=");
                    serial::write_usize(oldfd as usize);
                    serial::write_str(" newfd=");
                    serial::write_usize(newfd);
                    serial::write_str("\n");
                }
            }
            newfd as i64
        }
        None => { process::fd_entry_release(src); -24 },
    }
}

// ── SYS_FCNTL ────────────────────────────────────────────────────────────

pub const F_DUPFD: i32 = 0;
pub const F_GETFD: i32 = 1;
pub const F_SETFD: i32 = 2;
pub const F_GETFL: i32 = 3;
pub const F_SETFL: i32 = 4;

crate::mem::plain::plain_struct! {
    #[repr(C)]
    #[derive(Clone, Copy, Debug, Default)]
    pub struct Flock {
        pub l_type: i16,   // F_RDLCK=0, F_WRLCK=1, F_UNLCK=2
        pub l_whence: i16, // SEEK_SET=0, SEEK_CUR=1, SEEK_END=2
        // [T-224] Relleno explícito (el que antes ponía el compilador): `Plain` no admite huecos.
        pub _pad0: u32,
        pub l_start: i64,
        pub l_len: i64,
        pub l_pid: i32,
        // [T-224] Relleno explícito (el que antes ponía el compilador): `Plain` no admite huecos.
        pub _pad1: u32,
    }
}

pub(super) fn sys_fcntl(fd: i32, cmd: i32, arg: usize) -> i64 {
    if fd < 0 || fd as usize >= process::MAX_FDS { return -9; }
    let proc = match process::current_process() {
        Some(p) => p,
        None => return -3,
    };

    match cmd {
        0 | 1030 => { // F_DUPFD / F_DUPFD_CLOEXEC: duplicar al menor fd libre >= arg
            // [CICLO 49 / T1] 1030 = F_DUPFD_CLOEXEC: lo usa ash (busybox) para
            // mover el guion a un fd >= 10 con close-on-exec. Faltaba -> EPERM.
            let min_fd = arg;
            if min_fd >= process::MAX_FDS { return -24; } // -EMFILE
            let mut entry = match process::fd_get(proc, fd as usize) {
                Some(e) => process::fd_clone_entry(e),
                None => return -9, // -EBADF
            };
            if cmd == 1030 { entry.flags |= 1; } else { entry.flags &= !1; }
            for i in min_fd..process::MAX_FDS {
                if process::fd_table(proc)[i].is_none() {
                    process::fd_table(proc)[i] = Some(entry);
                    if serial::trace_enabled() {
                        { let _line = crate::drivers::serial::block(); // [2.2.0] una sola linea en la serie
                            serial::write_str("[SYS] FCNTL F_DUPFD fd=");
                            serial::write_usize(fd as usize);
                            serial::write_str(" -> newfd=");
                            serial::write_usize(i);
                            serial::write_str("\n");
                        }
                    }
                    return i as i64;
                }
            }
            process::fd_entry_release(entry);
            -24 // EMFILE
        }
        1 => { // F_GETFD: Get descriptor flags (e.g. FD_CLOEXEC)
            match process::fd_get(proc, fd as usize) {
                Some(e) => (e.flags & 1) as i64,
                None => -9,
            }
        }
        2 => { // F_SETFD: Set descriptor flags
            match process::fd_get_mut(proc, fd as usize) {
                Some(e) => {
                    e.flags = (e.flags & !1) | ((arg as u32) & 1);
                    0
                }
                None => -9,
            }
        }
        3 => { // F_GETFL: Get file status flags
            match process::fd_get(proc, fd as usize) {
                Some(e) => match &e.fd_type {
                    FdType::FsFile(info) => info.flags as i64,
                    FdType::PipeRead(_) | FdType::Stdin => {
                        if process::fd_no_bloqueante(e) { 0x800 } else { 0 } // O_RDONLY
                    }
                    FdType::PipeWrite(_) | FdType::Stdout | FdType::Stderr => {
                        1 | if process::fd_no_bloqueante(e) { 0x800 } else { 0 } // O_WRONLY
                    }
                    FdType::Socket(_) | FdType::SocketPairEnd { .. } => {
                        2 | if process::fd_no_bloqueante(e) { 0x800 } else { 0 } // O_RDWR
                    }
                    FdType::Device(info) if info.dev_type == process::DeviceType::Drm => {
                        match crate::drivers::gpu::drm_device::file_flags(info.pos) {
                            Ok(flags) => flags as i64,
                            Err(e) => e,
                        }
                    }
                    _ => 0,
                },
                None => -9,
            }
        }
        4 => { // F_SETFL: Set file status flags
            match process::fd_get_mut(proc, fd as usize) {
                Some(e) => match &mut e.fd_type {
                    FdType::FsFile(ref mut info) => {
                        info.flags = arg as u32;
                        // [T-073] Los flags de estado (O_APPEND, O_NONBLOCK)
                        // son de la descripción abierta: los ven todos los
                        // descriptores que la comparten (dup/fork), como POSIX.
                        crate::fs::open_file::set_status_flags(info.ofd, arg as u32);
                        0
                    }
                    FdType::Device(info) if info.dev_type == process::DeviceType::Drm => {
                        match crate::drivers::gpu::drm_device::set_file_flags(info.pos, arg as u32) {
                            Ok(()) => 0,
                            Err(e) => e,
                        }
                    }
                    // Conservar FD_CLOEXEC y otros bits por descriptor; el bit
                    // de socketpair se guarda además en su objeto compartido.
                    _ => {
                        process::fd_set_nonblocking(e, (arg as u32 & 0x800) != 0);
                        0
                    }
                },
                None => -9,
            }
        }
        // [2.2.0] Cerrojos reales por fichero y rango (syscall::file_locks).
        5 | 6 | 7 => file_locks::fcntl_lock(fd, cmd, arg),
        _ => -22, // EINVAL
    }
}

pub(super) fn sys_lseek(fd: i32, offset: i64, whence: i32) -> i64 {
    if fd < 0 || fd as usize >= process::MAX_FDS { return -9; }
    let proc = match process::current_process() {
        Some(p) => p,
        None => return -3,
    };
    let entry = match process::fd_get_mut(proc, fd as usize) {
        Some(e) => e,
        None => return -9,
    };
    match &mut entry.fd_type {
        process::FdType::FsFile(ref mut info) => {
            let path_str = core::str::from_utf8(&info.path[..info.path_len]).unwrap_or("");
            // [T-073] Con identidad guardada al abrir, la talla va POR INODO
            // (sin resolver la ruta); borrado abierto, la última conocida.
            let size_ino = crate::fs::open_file::identity(info.ofd)
                .and_then(|(mid, ino)| crate::drivers::storage::vfs::metadata_by_mount_id(mid, ino));
            match size_ino {
                Some(Ok(m)) => { info.size = m.size; }
                _ => if let Some(actual_sz) = crate::drivers::storage::vfs::tam_fs(path_str) {
                    info.size = actual_sz as u64;
                },
            }
            let new_pos = match whence {
                0 => offset,
                1 => match (info.pos as i64).checked_add(offset) {
                    Some(p) => p,
                    None => return -22,
                },
                2 => match (info.size as i64).checked_add(offset) {
                    Some(p) => p,
                    None => return -22,
                },
                _ => return -22,
            };
            if new_pos < 0 { return -22; } // [T-001] 64 bits: sin tope de 4 GiB
            info.pos = new_pos as u64;
            crate::syscall::file_locks::save_position(info.ofd, info.pos);
            new_pos
        }
        process::FdType::ProcFile(ref mut info) => {
            let content = crate::drivers::storage::procfs::generate_content(info.file_type);
            let sz = content.len() as i64;
            let new_pos = match whence {
                0 => offset,
                1 => match (info.pos as i64).checked_add(offset) {
                    Some(p) => p,
                    None => return -22,
                },
                2 => match sz.checked_add(offset) {
                    Some(p) => p,
                    None => return -22,
                },
                _ => return -22,
            };
            if new_pos < 0 || new_pos > u32::MAX as i64 { return -22; }
            info.pos = new_pos as u32;
            new_pos
        }
        _ => -29,
    }
}

pub(super) fn sys_pipe(pipefd_ptr: usize) -> i32 {
    sys_pipe2(pipefd_ptr, 0)
}

pub(super) fn sys_pipe2(pipefd_ptr: usize, flags: i32) -> i32 {
    const VALID_FLAGS: i32 = 0x80000 | 0x0080 | 0x0800 | 0x0004;
    if (flags & !VALID_FLAGS) != 0 {
        return -22; // -EINVAL
    }
    if !verify_user_buffer(pipefd_ptr, 8) {
        return -14; // -EFAULT
    }
    let pipe_id = match process::pipe_alloc() {
        Some(id) => id,
        None => return -24, // -EMFILE
    };
    process::pipe_mark_anonymous(pipe_id);
    let proc = match process::current_process() {
        Some(p) => p,
        None => return -3,
    };

    let cloexec = (flags & (0x80000 | 0x0080)) != 0;
    let mut fd_flags = if cloexec { 1 } else { 0 };
    if (flags & (0x0800 | 0x0004)) != 0 {
        fd_flags |= 0x800;
    }

    let mut entry0 = process::FdEntry::new(process::FdType::PipeRead(pipe_id));
    entry0.flags = fd_flags;
    process::fd_set_nonblocking(&mut entry0, (fd_flags & 0x800) != 0);
    let fd0 = match process::fd_alloc(proc, entry0) {
        Some(fd) => fd,
        None => {
            process::pipe_close_reader(pipe_id);
            process::pipe_close_writer(pipe_id);
            return -24;
        }
    };

    let mut entry1 = process::FdEntry::new(process::FdType::PipeWrite(pipe_id));
    entry1.flags = fd_flags;
    process::fd_set_nonblocking(&mut entry1, (fd_flags & 0x800) != 0);
    let fd1 = match process::fd_alloc(proc, entry1) {
        Some(fd) => fd,
        None => {
            process::fd_close(proc, fd0);
            process::pipe_close_writer(pipe_id);
            return -24;
        }
    };

    let fds: [i32; 2] = [fd0 as i32, fd1 as i32];
    let fds_bytes = crate::mem::plain::as_bytes(&fds);
    if paging::copy_to_user(pipefd_ptr, fds_bytes).is_err() {
        process::fd_close(proc, fd0);
        process::fd_close(proc, fd1);
        return -14;
    }

    if serial::trace_enabled() {
        { let _line = crate::drivers::serial::block(); // [2.2.0] una sola linea en la serie
            serial::write_str("[SYS] PIPE2 created fd0=");
            serial::write_usize(fd0);
            serial::write_str(" fd1=");
            serial::write_usize(fd1);
            serial::write_str(" flags=");
            serial::write_usize(flags as usize);
            serial::write_str("\n");
        }
    }
    0
}

pub(super) fn sys_dup3(oldfd: i32, newfd: i32, flags: i32) -> i64 {
    if oldfd == newfd {
        return -22; // -EINVAL
    }
    if (flags & !0x80000) != 0 {
        return -22; // -EINVAL
    }
    if oldfd < 0 || oldfd >= process::MAX_FDS as i32 || newfd < 0 || newfd >= process::MAX_FDS as i32 {
        return -9; // -EBADF
    }
    let proc = match process::current_process() {
        Some(p) => p,
        None => return -3,
    };
    let old_entry = match process::fd_get(proc, oldfd as usize) {
        Some(e) => *e,
        None => return -9, // -EBADF
    };
    process::fd_close(proc, newfd as usize);
    let mut new_entry = process::fd_clone_entry(&old_entry);
    if (flags & 0x80000) != 0 {
        new_entry.flags |= 1;
    } else {
        new_entry.flags &= !1; // [defecto 33] sin O_CLOEXEC el nuevo fd no lo hereda
    }
    process::fd_alloc_at(proc, newfd as usize, new_entry);
    newfd as i64
}

pub(super) fn sys_close_range(first: u32, last: u32, flags: u32) -> i64 {
    if first > last {
        return -22; // -EINVAL
    }
    // [b190] CLOSE_RANGE_UNSHARE (2) se acepta y se ignora: la tabla ya es privada salvo
    // entre hilos del mismo grupo (que es justo lo que pide: no tocar la de otros).
    if (flags & !(CLOSE_RANGE_CLOEXEC | 2)) != 0 {
        return -22; // -EINVAL
    }
    let proc = match process::current_process() {
        Some(p) => p,
        None => return -9,
    };

    let end_slot = last.min((process::MAX_FDS - 1) as u32);
    for fd in first..=end_slot {
        if (flags & CLOSE_RANGE_CLOEXEC) != 0 {
            if let Some(fde) = process::fd_get_mut(proc, fd as usize) {
                fde.flags |= 1; // FD_CLOEXEC
            }
        } else {
            process::fd_close(proc, fd as usize);
        }
    }
    0
}

pub(super) fn sys_flock(fd: i32, operation: i32) -> i32 {
    // [2.2.0] Real: por descripción abierta, LOCK_NB -> -EWOULDBLOCK (syscall::file_locks).
    if fd < 0 || fd as usize >= process::MAX_FDS { return -9; }
    file_locks::flock(fd, operation)
}
