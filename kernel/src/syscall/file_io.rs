//! E/S de ficheros: vectorial y posicional, sincronización a disco, `fadvise`, `fallocate` y `readahead`.
//!
//! Separado de `syscall/mod.rs` sin cambios en el código (T-076).

use super::*;

pub(super) fn sys_fsync(fd: i32) -> i64 {
    if fd < 0 || fd >= process::MAX_FDS as i32 {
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
    match &entry.fd_type {
        process::FdType::PipeRead(_) | process::FdType::PipeWrite(_) | process::FdType::Socket(_) | process::FdType::SocketPairEnd { .. } | process::FdType::EventFd(_) | process::FdType::Epoll(_) => {
            -22 // -EINVAL
        }
        // [T-001] fsync real: el sistema de ficheros vuelca superbloque/GDT y
        // ordena al disco vaciar su caché de escritura (ATA FLUSH CACHE).
        process::FdType::FsFile(info) => {
            let path = match core::str::from_utf8(&info.path[..info.path_len]) { Ok(p) => p, Err(_) => return -5 };
            let t0 = perfil_exec::tsc();
            let v0 = crate::drivers::storage::ata::perfil::CICLOS_VACIADO_CACHE.load(core::sync::atomic::Ordering::Relaxed);
            let r = vfs::con_fs(path, |fs| fs.sincronizar_fichero());
            if r.is_some() {
                let v1 = crate::drivers::storage::ata::perfil::CICLOS_VACIADO_CACHE.load(core::sync::atomic::Ordering::Relaxed);
                crate::fs::ext2::anotar_fsync(t0, perfil_exec::tsc().wrapping_sub(t0), v1.wrapping_sub(v0));
            }
            match r {
                Some(Ok(())) => 0,
                Some(Err(e)) => -(e as i64),
                None => sys_sync(), // devfs/procfs/FAT RO: nada propio que volcar; vaciar el disco
            }
        }
        _ => sys_sync(),
    }
}

pub(super) fn sys_fdatasync(fd: i32) -> i64 {
    sys_fsync(fd)
}

pub(super) fn sys_writev(fd: i32, iov_ptr: usize, iovcnt: i32) -> i64 {
    if iovcnt < 0 || iovcnt > 1024 { return -22; } // -EINVAL
    if iovcnt == 0 { return 0; }
    let cnt = iovcnt as usize;
    if !verify_user_buffer(iov_ptr, cnt * core::mem::size_of::<IoVec>()) {
        return -14; // -EFAULT
    }
    let mut iovs = alloc::vec![IoVec::default(); cnt];
    let iov_bytes = crate::mem::plain::slice_as_bytes_mut(&mut iovs);
    if paging::copy_from_user(iov_bytes, iov_ptr, iov_bytes.len()).is_err() {
        return -14;
    }
    let mut total: i64 = 0;
    for iov in &iovs {
        if iov.iov_len == 0 { continue; }
        let written = sys_write(fd, iov.iov_base, iov.iov_len);
        if written < 0 {
            if total > 0 { return total; }
            return written;
        }
        total += written;
        if (written as usize) < iov.iov_len {
            break;
        }
    }
    total
}

pub(super) fn sys_readv(fd: i32, iov_ptr: usize, iovcnt: i32, current_rsp: u64) -> (i64, u64) {
    if iovcnt < 0 || iovcnt > 1024 { return (-22, 0); } // -EINVAL
    if iovcnt == 0 { return (0, 0); }
    let cnt = iovcnt as usize;
    if !verify_user_buffer(iov_ptr, cnt * core::mem::size_of::<IoVec>()) {
        return (-14, 0); // -EFAULT
    }
    let mut iovs = alloc::vec![IoVec::default(); cnt];
    let iov_bytes = crate::mem::plain::slice_as_bytes_mut(&mut iovs);
    if paging::copy_from_user(iov_bytes, iov_ptr, iov_bytes.len()).is_err() {
        return (-14, 0);
    }
    let mut total: i64 = 0;
    for iov in &iovs {
        if iov.iov_len == 0 { continue; }
        let (n, rsp) = sys_read(fd, iov.iov_base, iov.iov_len, current_rsp);
        if n < 0 {
            if total > 0 { return (total, rsp); }
            return (n, rsp);
        }
        if n == 0 {
            return (total, rsp);
        }
        total += n;
        if (n as usize) < iov.iov_len {
            return (total, rsp);
        }
    }
    (total, 0)
}

pub(super) fn sys_pread64(fd: i32, buf: usize, count: usize, offset: i64) -> i64 {
    if offset < 0 { return -22; } // -EINVAL
    if fd < 0 || fd as usize >= process::MAX_FDS { return -9; } // -EBADF
    if !verify_user_buffer(buf, count) { return -14; } // -EFAULT
    let proc = match process::current_process() {
        Some(p) => p,
        None => return -9,
    };
    let entry = match process::fd_get(&proc, fd as usize) {
        Some(e) => e.clone(),
        None => return -9,
    };
    match &entry.fd_type {
        process::FdType::Stdin | process::FdType::Stdout | process::FdType::Stderr |
        process::FdType::PipeRead(_) | process::FdType::PipeWrite(_) |
        process::FdType::Socket(_) | process::FdType::SocketPairEnd { .. } | process::FdType::EventFd(_) | process::FdType::Epoll(_) |
        process::FdType::TimerFd(_) | process::FdType::SignalFd(_) | process::FdType::PtyMaster(_) | process::FdType::PtySlave(_) | process::FdType::PidFd(_) | process::FdType::IoUring(_) | process::FdType::Mq(_) | process::FdType::Fanotify(_) | process::FdType::Inotify(_) => {
            -29 // -ESPIPE
        }
        process::FdType::FsFile(info) => {
            let path_str = match core::str::from_utf8(&info.path[..info.path_len]) {
                Ok(s) => s,
                Err(_) => return -22,
            };
            let count = count.min(1 << 20); // [T-002] lectura corta antes que agotar el heap
            let mut kbuf = alloc::vec![0u8; count];
            let res = crate::drivers::storage::vfs::leer_fs(path_str, offset as u64, &mut kbuf);
            match res {
                Ok(n) => {
                    if n > 0 && paging::copy_to_user(buf, &kbuf[..n]).is_err() {
                        -14 // -EFAULT
                    } else {
                        n as i64
                    }
                }
                Err(_) => -5,
            }
        }
        process::FdType::Device(info) => {
            match info.dev_type {
                process::DeviceType::Null => 0,
                _ => -29,
            }
        }
        process::FdType::ProcFile(info) => {
            let content = crate::drivers::storage::procfs::generate_content(info.file_type);
            if offset < 0 || (offset as usize) >= content.len() {
                return 0;
            }
            let remaining = &content[offset as usize..];
            let to_copy = remaining.len().min(count);
            if paging::copy_to_user(buf, &remaining[..to_copy]).is_err() {
                return -14;
            }
            to_copy as i64
        }
    }
}

pub(super) fn sys_pwrite64(fd: i32, buf: usize, count: usize, offset: i64) -> i64 {
    if offset < 0 { return -22; } // -EINVAL
    if fd < 0 || fd as usize >= process::MAX_FDS { return -9; } // -EBADF
    if count == 0 { return 0; }
    if !verify_user_buffer(buf, count) { return -14; } // -EFAULT
    let proc = match process::current_process() {
        Some(p) => p,
        None => return -9,
    };
    let entry = match process::fd_get(&proc, fd as usize) {
        Some(e) => e.clone(),
        None => return -9,
    };
    match &entry.fd_type {
        process::FdType::Stdin | process::FdType::Stdout | process::FdType::Stderr |
        process::FdType::PipeRead(_) | process::FdType::PipeWrite(_) |
        process::FdType::Socket(_) | process::FdType::SocketPairEnd { .. } | process::FdType::EventFd(_) | process::FdType::Epoll(_) |
        process::FdType::TimerFd(_) | process::FdType::SignalFd(_) | process::FdType::PtyMaster(_) | process::FdType::PtySlave(_) | process::FdType::PidFd(_) | process::FdType::IoUring(_) | process::FdType::Mq(_) | process::FdType::Fanotify(_) | process::FdType::Inotify(_) => {
            -29 // -ESPIPE
        }
        process::FdType::FsFile(info) => {
            let path_str = match core::str::from_utf8(&info.path[..info.path_len]) {
                Ok(s) => s,
                Err(_) => return -22,
            };
            let count = count.min(1 << 20); // [T-002] escritura corta antes que agotar el heap
            let mut kbuf = alloc::vec![0u8; count];
            if paging::copy_from_user(&mut kbuf, buf, count).is_err() {
                return -14;
            }
            let res = crate::drivers::storage::vfs::escribir_fs(path_str, offset as u64, &kbuf);
            match res {
                Ok(n) => n as i64,
                Err(_) => -5,
            }
        }
        process::FdType::Device(info) => {
            match info.dev_type {
                process::DeviceType::Null => count as i64,
                _ => -29,
            }
        }
        process::FdType::ProcFile(_) => {
            -30 // -EROFS
        }
    }
}

pub(super) fn sys_sync() -> i64 {
    // [T-012] `sync(2)` vuelca también el superbloque/GDT diferidos del ext2 raíz.
    // [2.2.0] Y los bloques diferidos de TODOS los montajes (antes sólo "/").
    let _ = vfs::sincronizar_todos();
    // [T-209] Y la caché de TODOS los discos (antes sólo la del 0): la raíz
    // puede estar en un NVMe, que recibe su FLUSH.
    crate::drivers::storage::registry::flush_all();
    0
}

/// [2.2.0] Lo que `fadvise64`/`readahead` ven de un descriptor (como Linux).
enum ClaseConsejo {
    /// Tubería o FIFO: `fadvise` → -ESPIPE.
    Fifo { legible: bool },
    /// Fichero regular: `WILLNEED` precarga de verdad la caché de bloques.
    Regular { ruta: [u8; 256], lon: usize, tam: u64, legible: bool },
    /// Dispositivo de bloques (`/dev/sda`): `readahead` vale (no hace nada).
    Bloques,
    /// Directorio, terminal, socket, eventfd...: consejo aceptado e ignorado
    /// (`noop_backing_dev_info`); `readahead` → -EINVAL.
    SinCache { legible: bool },
}

fn clase_consejo(fd: i32) -> Result<ClaseConsejo, i64> {
    if fd < 0 || fd as usize >= process::MAX_FDS { return Err(-9); }
    let proc = process::current_process().ok_or(-9i64)?;
    let e = process::fd_get(&proc, fd as usize).ok_or(-9i64)?.clone();
    Ok(match &e.fd_type {
        process::FdType::PipeRead(_) => ClaseConsejo::Fifo { legible: true },
        process::FdType::PipeWrite(_) => ClaseConsejo::Fifo { legible: false },
        process::FdType::FsFile(info) => {
            let legible = info.flags & 3 != 1; // O_WRONLY
            let ruta = core::str::from_utf8(&info.path[..info.path_len]).unwrap_or("");
            if crate::drivers::storage::vfs::es_dir_fs(ruta) {
                ClaseConsejo::SinCache { legible }
            } else {
                ClaseConsejo::Regular { ruta: info.path, lon: info.path_len, tam: info.size, legible }
            }
        }
        process::FdType::Device(d) if matches!(d.dev_type, process::DeviceType::Block(_)) => ClaseConsejo::Bloques,
        // Mismo modo de acceso que publica F_GETFL.
        process::FdType::Stdout | process::FdType::Stderr => ClaseConsejo::SinCache { legible: false },
        _ => ClaseConsejo::SinCache { legible: true },
    })
}

/// [2.2.0] `POSIX_FADV_WILLNEED`/`readahead`: lee el tramo para dejarlo en la
/// caché de bloques del sistema de ficheros (ext2: 2 MiB). `len == 0` es
/// «todo lo posible», como en Linux; se acota a 1 MiB y al final del fichero
/// para no expulsar la caché entera ni tardar más que una lectura normal.
fn precargar(ruta: &[u8], tam: u64, offset: i64, len: i64) {
    const TOPE: u64 = 1 << 20;
    const TROZO: usize = 64 * 1024;
    let ruta = match core::str::from_utf8(ruta) { Ok(s) => s, Err(_) => return };
    let ini = offset as u64;
    if ini >= tam { return; }
    let pedido = if len == 0 { u64::MAX } else { len as u64 };
    let fin = ini.saturating_add(pedido.min(TOPE)).min(tam);
    let mut buf = alloc::vec![0u8; TROZO];
    let mut pos = ini;
    while pos < fin {
        let n = ((fin - pos) as usize).min(TROZO);
        match crate::drivers::storage::vfs::leer_fs(ruta, pos, &mut buf[..n]) {
            Ok(leidos) if leidos > 0 => pos += leidos as u64,
            _ => break,
        }
    }
}

/// [2.2.0] Semántica de `generic_fadvise`: -EBADF, -ESPIPE en tuberías, -EINVAL
/// con `len`/`offset` negativos o consejo desconocido. En un fichero regular
/// `WILLNEED` precarga de verdad; el resto de consejos no tiene efecto que
/// observar en Portix (sin ventana de lectura anticipada ni páginas que soltar).
pub(super) fn sys_fadvise64(fd: i32, offset: i64, len: i64, advice: i32) -> i64 {
    let clase = match clase_consejo(fd) { Ok(c) => c, Err(e) => return e };
    if let ClaseConsejo::Fifo { .. } = clase { return -29; } // -ESPIPE
    if offset < 0 || len < 0 { return -22; }
    if !(0..=5).contains(&advice) { return -22; }
    if let ClaseConsejo::Regular { ruta, lon, tam, .. } = clase {
        if advice == 3 { precargar(&ruta[..lon], tam, offset, len); } // POSIX_FADV_WILLNEED
    }
    0
}

pub(super) fn sys_fallocate(fd: i32, mode: i32, offset: i64, len: i64) -> i64 {
    if fd < 0 || fd as usize >= process::MAX_FDS {
        return -9; // -EBADF
    }
    if offset < 0 || len <= 0 {
        return -22; // -EINVAL
    }
    if (mode & !FALLOC_FL_KEEP_SIZE) != 0 {
        return -95; // -EOPNOTSUPP
    }
    let proc = match process::current_process() {
        Some(p) => p,
        None => return -9,
    };
    let fde = match process::fd_get(proc, fd as usize) {
        Some(e) => e,
        None => return -9,
    };

    match &fde.fd_type {
        process::FdType::FsFile(info) => {
            // [T-241] `offset + len` podía desbordar, y los ceros se reservaban de
            // una vez (`vec![0u8; diff]`, de tamaño elegido por el usuario). Ahora:
            // EFBIG si el final no cabe en un i64, y ceros por trozos fijos.
            let req_size = match offset.checked_add(len) {
                Some(end) => end as usize,
                None => return -27, // -EFBIG
            };
            let path_str = core::str::from_utf8(&info.path[..info.path_len]).unwrap_or("");
            if let Some((_, _, _, cur_sz, _, _)) = vfs::meta_fs(path_str) {
                if req_size > cur_sz && mode == 0 {
                    return append_zeroes(path_str, cur_sz, req_size);
                }
            }
            0
        }
        _ => -22, // -EINVAL
    }
}

pub(super) fn sys_syncfs(fd: i32) -> i64 {
    if fd < 0 || fd as usize >= process::MAX_FDS {
        return -9; // -EBADF
    }
    let proc = match process::current_process() {
        Some(p) => p,
        None => return -9,
    };
    if process::fd_get(proc, fd as usize).is_none() {
        return -9; // -EBADF
    }
    sys_sync()
}

/// [2.2.0] Como `ksys_readahead`: -EBADF sin lectura, -EINVAL si el
/// descriptor no es un fichero regular ni un dispositivo de bloques; si lo es,
/// equivale a `fadvise(WILLNEED)` (precarga real del tramo).
pub(super) fn sys_readahead(fd: i32, offset: i64, count: usize) -> i64 {
    let clase = match clase_consejo(fd) { Ok(c) => c, Err(e) => return e };
    match clase {
        ClaseConsejo::Fifo { legible } | ClaseConsejo::SinCache { legible } => if legible { -22 } else { -9 },
        ClaseConsejo::Bloques => if offset < 0 || (count as i64) < 0 { -22 } else { 0 },
        ClaseConsejo::Regular { legible: false, .. } => -9,
        ClaseConsejo::Regular { ruta, lon, tam, .. } => {
            let len = count as i64;
            if offset < 0 || len < 0 { return -22; }
            precargar(&ruta[..lon], tam, offset, len);
            0
        }
    }
}

pub(super) fn sys_preadv(fd: i32, iov_ptr: usize, iovcnt: i32, mut offset: i64) -> i64 {
    if fd < 0 || fd as usize >= process::MAX_FDS {
        return -9; // -EBADF
    }
    if offset < 0 {
        return -22; // -EINVAL
    }
    if iovcnt < 0 || iovcnt > 1024 {
        return -22; // -EINVAL
    }
    if iovcnt == 0 {
        return 0;
    }
    let cnt = iovcnt as usize;
    if !verify_user_buffer(iov_ptr, cnt * core::mem::size_of::<IoVec>()) {
        return -14; // -EFAULT
    }
    let mut iovs = alloc::vec![IoVec::default(); cnt];
    let iov_bytes = crate::mem::plain::slice_as_bytes_mut(&mut iovs);
    if paging::copy_from_user(iov_bytes, iov_ptr, iov_bytes.len()).is_err() {
        return -14;
    }
    let mut total: i64 = 0;
    for iov in &iovs {
        if iov.iov_len == 0 {
            continue;
        }
        let nr = sys_pread64(fd, iov.iov_base, iov.iov_len, offset);
        if nr < 0 {
            if total > 0 {
                return total;
            }
            return nr;
        }
        total += nr;
        offset += nr;
        if (nr as usize) < iov.iov_len {
            break;
        }
    }
    total
}

pub(super) fn sys_pwritev(fd: i32, iov_ptr: usize, iovcnt: i32, mut offset: i64) -> i64 {
    if fd < 0 || fd as usize >= process::MAX_FDS {
        return -9; // -EBADF
    }
    if offset < 0 {
        return -22; // -EINVAL
    }
    if iovcnt < 0 || iovcnt > 1024 {
        return -22; // -EINVAL
    }
    if iovcnt == 0 {
        return 0;
    }
    let cnt = iovcnt as usize;
    if !verify_user_buffer(iov_ptr, cnt * core::mem::size_of::<IoVec>()) {
        return -14; // -EFAULT
    }
    let mut iovs = alloc::vec![IoVec::default(); cnt];
    let iov_bytes = crate::mem::plain::slice_as_bytes_mut(&mut iovs);
    if paging::copy_from_user(iov_bytes, iov_ptr, iov_bytes.len()).is_err() {
        return -14;
    }
    let mut total: i64 = 0;
    for iov in &iovs {
        if iov.iov_len == 0 {
            continue;
        }
        let nw = sys_pwrite64(fd, iov.iov_base, iov.iov_len, offset);
        if nw < 0 {
            if total > 0 {
                return total;
            }
            return nw;
        }
        total += nw;
        offset += nw;
        if (nw as usize) < iov.iov_len {
            break;
        }
    }
    total
}

pub(super) fn sys_sync_file_range(fd: i32, offset: i64, nbytes: i64, flags: u32) -> i32 {
    const SYNC_FILE_RANGE_WRITE: u32 = 2;
    if offset < 0 || nbytes < 0 || offset.checked_add(nbytes).is_none() {
        return -22; // -EINVAL
    }
    if (flags & !7) != 0 {
        return -22; // -EINVAL
    }
    if fd < 0 || fd as usize >= process::MAX_FDS {
        return -9; // -EBADF
    }
    let tipo = {
        let proc = match process::current_process() { Some(p) => p, None => return -9 };
        match process::fd_get(proc, fd as usize) { Some(e) => e.fd_type, None => return -9 }
    };
    // [2.2.0] Sólo ficheros y discos (Linux: S_ISREG/S_ISBLK/S_ISDIR); el resto
    // es -ESPIPE. Con SYNC_FILE_RANGE_WRITE se escribe de verdad por la ruta de
    // fsync (antes devolvía 0 sin escribir nada); sin ella no hay nada que hacer.
    match tipo {
        process::FdType::FsFile(_) => {}
        process::FdType::Device(d) if matches!(d.dev_type, process::DeviceType::Block(_)) => {}
        _ => return -29, // -ESPIPE
    }
    if flags & SYNC_FILE_RANGE_WRITE == 0 {
        return 0;
    }
    sys_fsync(fd) as i32
}

pub(super) fn sys_preadv2(fd: i32, iov_ptr: usize, iovcnt: i32, offset: i64, flags: i32) -> i64 {
    if fd < 0 || fd as usize >= process::MAX_FDS {
        return -9; // -EBADF
    }
    let proc = match process::current_process() {
        Some(p) => p,
        None => return -9,
    };
    if process::fd_get(proc, fd as usize).is_none() {
        return -9; // -EBADF
    }
    if (flags & !0x1f) != 0 {
        return -22; // -EINVAL
    }
    sys_preadv(fd, iov_ptr, iovcnt, offset)
}

pub(super) fn sys_pwritev2(fd: i32, iov_ptr: usize, iovcnt: i32, offset: i64, flags: i32) -> i64 {
    if fd < 0 || fd as usize >= process::MAX_FDS {
        return -9; // -EBADF
    }
    let proc = match process::current_process() {
        Some(p) => p,
        None => return -9,
    };
    if process::fd_get(proc, fd as usize).is_none() {
        return -9; // -EBADF
    }
    if (flags & !0x1f) != 0 {
        return -22; // -EINVAL
    }
    sys_pwritev(fd, iov_ptr, iovcnt, offset)
}
