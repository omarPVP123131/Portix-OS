//! Descriptores de aviso: eventfd, signalfd e inotify.
//!
//! Separado de `syscall/mod.rs` sin cambios en el código (T-076).

use super::*;

pub(super) fn sys_eventfd2(initval: u32, flags: i32) -> i32 {
    const VALID_FLAGS: i32 = 0x80000 | 0x0800 | 1;
    if (flags & !VALID_FLAGS) != 0 {
        return -22; // -EINVAL
    }
    let id = match process::eventfd_alloc(initval as u64, flags as u32) {
        Some(i) => i,
        None => return -24, // -EMFILE
    };
    let proc = match process::current_process() {
        Some(p) => p,
        None => return -3,
    };
    let cloexec = (flags & 0x80000) != 0;
    let mut entry = process::FdEntry::new(process::FdType::EventFd(id));
    entry.flags = if cloexec { 1 } else { 0 };

    match process::fd_alloc(proc, entry) {
        Some(fd) => {
            if serial::trace_enabled() {
                { let _linea = crate::drivers::serial::bloque(); // [2.2.0] una sola linea en la serie
                    serial::write_str("[SYS] EVENTFD created fd=");
                    serial::write_usize(fd);
                    serial::write_str("\n");
                }
            }
            fd as i32
        }
        None => {
            process::eventfd_close(id);
            -24 // -EMFILE
        }
    }
}

pub(super) fn sys_signalfd4(fd: i32, mask_ptr: usize, sizemask: usize, flags: i32) -> i64 {
    if sizemask != 8 && sizemask != 128 {
        return -22; // -EINVAL
    }
    if (flags & !(SFD_CLOEXEC | SFD_NONBLOCK)) != 0 {
        return -22; // -EINVAL
    }
    if !verify_user_buffer(mask_ptr, 8) {
        return -14; // -EFAULT
    }
    let mut mask_bytes = [0u8; 8];
    if paging::copy_from_user(&mut mask_bytes, mask_ptr, 8).is_err() {
        return -14;
    }
    let mask = u64::from_ne_bytes(mask_bytes);

    if fd == -1 {
        let id = match process::signalfd_alloc(mask, flags) {
            Some(i) => i,
            None => return -24, // -EMFILE
        };
        let proc = match process::current_process() {
            Some(p) => p,
            None => {
                process::signalfd_close(id);
                return -24;
            }
        };
        let cloexec = (flags & SFD_CLOEXEC) != 0;
        let mut entry = process::FdEntry::new(process::FdType::SignalFd(id));
        entry.flags = if cloexec { 1 } else { 0 };
        if (flags & SFD_NONBLOCK) != 0 {
            entry.flags |= 0x800;
        }
        match process::fd_alloc(proc, entry) {
            Some(f) => f as i64,
            None => {
                process::signalfd_close(id);
                -24 // -EMFILE
            }
        }
    } else {
        if fd < 0 || fd as usize >= process::MAX_FDS {
            return -9; // -EBADF
        }
        let proc = match process::current_process() {
            Some(p) => p,
            None => return -9,
        };
        let fde = match process::fd_get(proc, fd as usize) {
            Some(e) => e,
            None => return -9,
        };
        let sig_id = match fde.fd_type {
            process::FdType::SignalFd(id) => id,
            _ => return -22, // -EINVAL
        };
        let mut table = process::SIGNALFD_TABLE.lock();
        if let Some(sf) = table.fds.get_mut(sig_id as usize) {
            if sf.in_use {
                sf.mask = mask;
                return fd as i64;
            }
        }
        -9
    }
}

pub(super) fn sys_inotify_init() -> i32 {
    sys_inotify_init1(0)
}

pub(super) fn sys_inotify_init1(flags: i32) -> i32 {
    if (flags & !(0x80000 | 0x800)) != 0 {
        return -22; // -EINVAL
    }
    let proc = match process::current_process() {
        Some(p) => p,
        None => return -9,
    };
    // [CICLO 48] Instancia real con cola de eventos.
    let id = match process::inotify_alloc(flags) { Some(i) => i, None => return -24 };
    let mut entry = process::FdEntry::new(process::FdType::Inotify(id));
    if (flags & 0x800) != 0 { entry.flags |= 0x800; }
    if (flags & 0x80000) != 0 { entry.flags |= 1; }
    match process::fd_alloc(proc, entry) {
        Some(fd) => fd as i32,
        None => { process::inotify_close(id); -24 }
    }
}

/// Identificador de instancia inotify de un fd, o -EINVAL si no lo es.
fn inotify_id_de(proc: &mut process::Process, fd: i32) -> Result<u32, i32> {
    if fd < 0 || fd as usize >= process::MAX_FDS { return Err(-9); }
    match process::fd_get(proc, fd as usize) {
        Some(e) => match e.fd_type { process::FdType::Inotify(id) => Ok(id), _ => Err(-22) },
        None => Err(-9),
    }
}

pub(super) fn sys_inotify_add_watch(fd: i32, path_ptr: usize, mask: u32) -> i32 {
    if fd < 0 || fd as usize >= process::MAX_FDS {
        return -9; // -EBADF
    }
    let proc = match process::current_process() {
        Some(p) => p,
        None => return -9,
    };
    let id = match inotify_id_de(proc, fd) { Ok(i) => i, Err(e) => return e };
    if mask == 0 {
        return -22; // -EINVAL
    }
    if path_ptr == 0 || !verify_user_string(path_ptr, 256) {
        return -14; // -EFAULT
    }
    let mut buf = [0u8; 256];
    let raw = match read_user_path(path_ptr, &mut buf) {
        Some(s) => s,
        None => return -14,
    };
    let mut abs = [0u8; 256];
    let n = resolver_con_cwd(raw, &mut abs);
    let path = core::str::from_utf8(&abs[..n]).unwrap_or("");
    if !path_exists_check(path) {
        return -2; // -ENOENT
    }
    process::inotify_add_watch(id, path, mask)
}

pub(super) fn sys_inotify_rm_watch(fd: i32, wd: i32) -> i32 {
    if fd < 0 || fd as usize >= process::MAX_FDS {
        return -9; // -EBADF
    }
    let proc = match process::current_process() {
        Some(p) => p,
        None => return -9,
    };
    let id = match inotify_id_de(proc, fd) { Ok(i) => i, Err(e) => return e };
    process::inotify_rm_watch(id, wd)
}

pub(super) fn sys_eventfd(initval: u32) -> i64 {
    sys_eventfd2(initval, 0) as i64
}
