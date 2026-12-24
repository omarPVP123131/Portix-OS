//! Apertura de ficheros: rutas de ramfs, procfs y devfs, `openat` y `openat2`.
//!
//! Separado de `syscall/mod.rs` sin cambios en el código (T-076).

use super::*;

// ── SYS_OPEN ─────────────────────────────────────────────────────────────


/// [T-001] Registro único por arranque de que una ruta llegó a una syscall de
/// ficheros sin ningún sistema montado que la sirva (raíz ext2 ausente). La
/// FAT de arranque ya no actúa de rescate: el fallo es explícito (ENODEV).
static NO_ROOT_WARNED: core::sync::atomic::AtomicBool = core::sync::atomic::AtomicBool::new(false);
pub(crate) fn without_root(path: &str) {
    if !NO_ROOT_WARNED.swap(true, core::sync::atomic::Ordering::Relaxed) {
        serial::write_str("[VFS] MODO DEGRADADO: ninguna raiz montada sirve '");
        serial::write_str(path);
        serial::write_str("' -> ENODEV (sin rescate FAT)\n");
    }
}

pub(crate) fn do_open_path(path: &str, flags: u32, mode: u32) -> i64 {
    // [2.2.0] Sin copia si ya viene normalizada (lo normal desde sys_open).
    let norm_path_str;
    let path = if crate::drivers::storage::vfs::is_normalized(path) { path } else {
        norm_path_str = crate::drivers::storage::vfs::normalize_path(path);
        norm_path_str.as_str()
    };
    let mut path_buf = [0u8; 256];
    let actual_len = path.len().min(255);
    path_buf[..actual_len].copy_from_slice(&path.as_bytes()[..actual_len]);

    // [T-189] Permisos del inodo (y del padre si se crea), salvo en /proc.
    if !crate::drivers::storage::procfs::is_procfs_path(path) {
        let r = may_open(path, flags);
        if r != 0 { return r as i64; }
    }

    // [2.2.0] devfs y procfs, con el cerrojo grande.
    if crate::arch::bkl::attempt_active()
        && (crate::drivers::storage::vfs::is_devfs_path(path) || crate::drivers::storage::procfs::is_procfs_path(path))
    {
        crate::arch::bkl::abort_attempt();
        return -11;
    }
    // VFS routing: check if path belongs to devfs (/dev)
    if crate::drivers::storage::vfs::is_devfs_path(path) {
        return sys_open_devfs(path, &path_buf, actual_len, flags);
    }

    // VFS routing: check if path belongs to procfs (/proc)
    if crate::drivers::storage::procfs::is_procfs_path(path) {
        return sys_open_procfs(path, flags);
    }

    // [CICLO 51] VFS: toda ruta servida por un sistema bajo el contrato
    // `FileSystem` (ramfs, ext2...) pasa por la apertura genérica.
    if crate::drivers::storage::vfs::is_fs_path(path) {
        return sys_open_ramfs(path, &path_buf, actual_len, flags, mode);
    }
    if crate::arch::bkl::attempt_active() { crate::arch::bkl::abort_attempt(); return -11; }

    // [T-001] Sin raiz montada bajo el contrato no hay sistema de ficheros
    // que sirva esta ruta: ENODEV explicito (la FAT de rescate fue podada).
    without_root(path);
    return -19;
}

/// [T-189] `modo`: el tercer argumento de open (y el segundo de creat).
pub(super) fn sys_open(path_ptr: usize, flags: u32, mode: u32) -> i64 {
    if !verify_user_string(path_ptr, 256) {
        serial::write_str("[SYSCALL] sys_open: invalid user string\n");
        return -14;
    }
    let mut path_buf = [0u8; 256];
    let path_len = match paging::copy_cstr_from_user(&mut path_buf, path_ptr) {
        Ok(n)   => n,
        Err(()) => return -14,
    };
    let actual_len = path_buf.iter().position(|&b| b == 0).unwrap_or(path_len);
    // [2.2.0] Ruta ya resuelta: sin las reservas de componerla con el cwd.
    if path_is_final(&path_buf, actual_len) {
        let path = core::str::from_utf8(&path_buf[..actual_len]).unwrap_or("");
        return do_open_path(path, flags, mode);
    }
    let raw = alloc::string::String::from(core::str::from_utf8(&path_buf[..actual_len]).unwrap_or(""));
    if raw.is_empty() { return -2; }
    let n = resolve_with_cwd(&raw, &mut path_buf);
    let path = core::str::from_utf8(&path_buf[..n]).unwrap_or("");
    do_open_path(path, flags, mode)
}

// ── RamFS helpers (Phase 10) ──────────────────────────────────────────

/// [CICLO 51] Apertura sobre cualquier `FileSystem` (nombre histórico).
fn sys_open_ramfs(path: &str, path_buf: &[u8; 256], actual_len: usize, flags: u32, mode: u32) -> i64 {
    use crate::drivers::storage::vfs;
    // [2.2.0] Con el VFS compartido si el sistema lo admite.
    let meta = vfs::metadata_of(path, true).flatten().unwrap_or(Err(crate::fs::errno::ENOENT));
    if crate::arch::bkl::attempt_active() {
        // Un intento (sólo lectura, ver `es_intento`) no crea, no trunca y no
        // abre FIFOs; abortado, no reserva el fd.
        let es_fifo = matches!(meta, Ok(m) if m.mode & 0o170000 == 0o010000);
        if crate::arch::bkl::attempt_aborted() || es_fifo || meta.is_err() && (flags & 0x0040) != 0 {
            crate::arch::bkl::abort_attempt();
            return -11;
        }
    }
    let is_dir = matches!(meta, Ok(m) if m.is_dir());
    if is_dir {
        if (flags & (0x0001 | 0x0002 | 0x0040 | 0x0200)) != 0 {
            if serial::trace_enabled() {
                serial::write_str("[RAMFS] OPEN: path is a directory (EISDIR)\n");
            }
            return -21i64;
        }
        let proc = match process::current_process() {
            Some(p) => p,
            None => return -3i64,
        };
        let mut rpath = [0u8; 256];
        rpath[..actual_len].copy_from_slice(&path_buf[..actual_len]);
        let ofd = file_locks::new_ofd();
        let info = process::FsFileInfo {
            ofd,
            path: rpath,
            path_len: actual_len,
            size: 0,
            pos: 0,
            flags: 0,
        };
        let fd_entry = process::FdEntry::new(process::FdType::FsFile(info));
        return match process::fd_alloc(proc, fd_entry) {
            Some(fd) => fd as i64,
            // [2.2.0] Sin fd (o intento abortado, que se repetirá entero): la
            // descripción nueva no la usa nadie.
            None => { file_locks::release_ofd(ofd); -24i64 }
        };
    }
    // [CICLO 48] FIFO con nombre: se abre como tuberia compartida, no como fichero.
    let es_fifo = matches!(meta, Ok(m) if m.mode & 0o170000 == 0o010000);
    if es_fifo {
        if (flags & 0x0040) != 0 && (flags & 0x0080) != 0 { return -17; } // O_CREAT|O_EXCL sobre FIFO existente
        let proc = match process::current_process() { Some(p) => p, None => return -9 };
        let kind = match process::fifo_open(path, flags & 3, (flags & 0x800) != 0) { Ok(t) => t, Err(e) => return e as i64 };
        let mut entry = process::FdEntry::new(kind);
        if (flags & 0x800) != 0 { entry.flags |= 0x800; }
        if (flags & 0x80000) != 0 { entry.flags |= 1; }
        return match process::fd_alloc(proc, entry) { Some(fd) => fd as i64, None => -24 };
    }
    let exists = meta.is_ok();
    if exists && (flags & 0x0040) != 0 && (flags & 0x0080) != 0 {
        // O_CREAT | O_EXCL specified on existing file returns -EEXIST
        if serial::trace_enabled() {
            serial::write_str("[RAMFS] OPEN: file exists with O_CREAT | O_EXCL (EEXIST)\n");
        }
        return -17i64;
    }
    if !exists {
        if (flags & 0x0040) != 0 {
            // errno exacto del sistema de ficheros (ENOENT padre, ENOTDIR, ENOSPC)
            // [T-189] El modo pedido menos la umask, como Linux. Antes se
            // ignoraba y todo fichero nuevo salía 0666 & !umask: creat(f, 0600)
            // lo dejaba legible por todos y un binario recién escrito no tenía x.
            // Los sistemas toman 0 por «el de siempre»: un 0 pedido se fija aparte.
            let m = mode & 0o7777 & !process::current_umask();
            match vfs::with_fs(path, |fs| fs.create(path, m).and_then(|()| if m == 0 { fs.chmod(path, 0) } else { Ok(()) })) {
                Some(Ok(())) => {}
                Some(Err(e)) => return -(e as i64),
                None => return -2i64,
            }
        } else {
            // ENOENT es un resultado normal de open(2) (busquedas por PATH,
            // sondas de ficheros de configuracion, fuzzing): no se registra en
            // el puerto serie; el proceso ya recibe el errno exacto.
            return -2i64;
        }
    } else if (flags & 0x0200) != 0 && (flags & 0x0003) != 0 {
        if let Some(Err(e)) = vfs::with_fs(path, |fs| fs.truncate(path, 0)) { return -(e as i64); }
    }
    // [2.2.0] El tamaño de los metadatos de arriba si nada lo cambió (antes,
    // otra resolución de la ruta en cada `open`). Creado: 0; truncado: 0.
    let size = match &meta {
        Ok(m) if (flags & 0x0200) == 0 || (flags & 0x0003) == 0 => m.size,
        Ok(_) => 0,
        Err(_) => vfs::with_fs(path, |fs| fs.metadata(path).map(|m| m.size).unwrap_or(0)).unwrap_or(0),
    };
    let pos = if (flags & 0x0400) != 0 { size } else { 0 };
    let mut rpath = [0u8; 256];
    rpath[..actual_len].copy_from_slice(&path_buf[..actual_len]);
    let ofd = file_locks::new_ofd();
    // [T-073, RFC-0008] La identidad del fichero (montaje, inodo) se resuelve
    // UNA vez al abrir y vive en la descripción: `read`/`write`/`fstat`/`lseek`
    // dejan de resolver la ruta en cada llamada. Creado con O_CREAT (el `meta`
    // previo era Err): una resolución más, una vez por `open`.
    let ino_from_meta = match &meta {
        Ok(m) => Some(m.ino),
        Err(_) => vfs::metadata_of(path, true).flatten().and_then(|r| r.ok()).map(|m| m.ino),
    };
    if let (Some(mid), Some(ino)) = (vfs::mount_id_of(path), ino_from_meta) {
        crate::fs::open_file::identify(ofd, flags, mid, ino);
    }
    let info = process::FsFileInfo {
        ofd,
        path: rpath,
        path_len: actual_len,
        size,
        pos,
        flags,
    };
    let fd_entry = process::FdEntry::new(process::FdType::FsFile(info));
    if let Some(proc) = process::current_process() {
        match process::fd_alloc(proc, fd_entry) {
            Some(fd) => {
                if serial::trace_enabled() {
                    { let _line = crate::drivers::serial::block(); // [2.2.0] una sola linea en la serie
                        serial::write_str("[RAMFS] OPEN -> fd=");
                        serial::write_usize(fd);
                        serial::write_str(" path='");
                        serial::write_str(path);
                        serial::write_str("'\n");
                    }
                }
                return fd as i64;
            }
            None => {
                if serial::trace_enabled() {
                    serial::write_str("[RAMFS] OPEN: no free fd\n");
                }
                file_locks::release_ofd(ofd); // [2.2.0] (o intento abortado)
                return -24;
            }
        }
    }
    -1
}

pub(super) fn sys_read_ramfile(fd: i32, buf: usize, count: usize, info: &process::FsFileInfo) -> (i64, u64) {
    if fd < 0 || fd as usize >= process::MAX_FDS { return (-9, 0); }
    let t0 = crate::drivers::storage::ata::profile::tsc();
    let r = sys_read_ramfile_timed(fd, buf, count, info, t0);
    use crate::fs::ext2::profile as pf;
    crate::drivers::storage::ata::profile::add(&pf::READ_CALLS, 1);
    crate::drivers::storage::ata::profile::add(&pf::READ_CALL_CYCLES, crate::drivers::storage::ata::profile::tsc().wrapping_sub(t0));
    r
}

/// [2.2.0] Cuerpo de `sys_read_ramfile`, con el reparto de /proc/disk_profile.
fn sys_read_ramfile_timed(fd: i32, buf: usize, count: usize, info: &process::FsFileInfo, t0: u64) -> (i64, u64) {
    use crate::drivers::storage::ata::profile::{tsc, add};
    use crate::fs::ext2::profile as pf;
    let path_str = core::str::from_utf8(&info.path[..info.path_len]).unwrap_or("/tmp/f");
    // [CICLO 51] lectura por el contrato `FileSystem`
    let attempt = crate::arch::bkl::attempt_active();
    // [T-073] Con identidad guardada al abrir, los metadatos y la lectura van
    // POR INODO: ninguna resolución de ruta. Borrado abierto (ENOENT) o
    // montaje cambiado: la última talla conocida. Sin identidad, el camino
    // por ruta de siempre.
    let ident = crate::fs::open_file::identity(info.ofd);
    let actual_size = if let Some((mid, ino)) = ident {
        match crate::drivers::storage::vfs::metadata_by_mount_id(mid, ino) {
            Some(Ok(m)) => m.size,
            _ => info.size,
        }
    } else {
        match crate::drivers::storage::vfs::metadata_of(path_str, true) {
            Some(Some(Ok(m))) => m.size,
            _ => info.size,
        }
    };
    // [2.2.0] Un intento abortado no sigue: la posición no debe avanzar dos veces.
    if attempt && crate::arch::bkl::attempt_aborted() { return (-11, 0); }
    let t1 = tsc();
    add(&pf::READ_METADATA_CYCLES, t1.wrapping_sub(t0));
    if info.pos >= actual_size { return (0, 0); }
    // [T-002] lectura acotada a 1 MiB por llamada: el usuario reintenta
    // (lectura corta POSIX) y el heap del núcleo no se agota con `read(9 MiB)`.
    let to_read = (count as u64).min(actual_size - info.pos).min(1 << 20) as usize;
    if to_read == 0 { return (0, 0); }

    // [2.2.0] Directo al búfer del usuario, como Linux: antes se reservaba y
    // ponía a cero un búfer del núcleo de `to_read` bytes, el sistema de
    // ficheros lo llenaba y `copy_to_user` lo copiaba (dos pasadas de más por
    // la memoria: 10 de los 32 ms de releer 16 MiB con TCG). Es seguro igual
    // que `copy_to_user`: `is_user_range_writable` deja todas las páginas
    // presentes y escribibles (materializa las perezosas, rompe las COW), y
    // la syscall corre bajo el cerrojo grande, que la lectura no suelta (el
    // IDE va por sondeo), así que ningún otro hilo puede desmapearlas o
    // protegerlas antes de que termine. Así tampoco hay fallos de página con
    // el cerrojo del VFS tomado.
    // [2.2.0] Sin el cerrojo grande no se materializa nada: si falta alguna
    // página, el intento se repite con él.
    if attempt {
        if !paging::user_range_writable_now(buf, to_read) { crate::arch::bkl::abort_attempt(); return (-11, 0); }
    } else if !paging::is_user_range_writable(buf, to_read) { return (-14, 0); }
    // SAFETY: `[buf, buf + to_read)` está presente, es de usuario y escribible en el CR3
    // cargado (`is_user_range_writable`, o `user_range_writable_now` en un intento), y
    // sigue así hasta el final por lo que explica el comentario de arriba (cerrojo grande o
    // proceso sin hilos con IF=0). Nadie más tiene una referencia de Rust a esa memoria.
    let target = unsafe { core::slice::from_raw_parts_mut(buf as *mut u8, to_read) };
    add(&pf::READ_VALIDATE_CYCLES, tsc().wrapping_sub(t1));

    let read_count = match ident {
        Some((mid, ino)) => {
            match crate::drivers::storage::vfs::read_by_mount_id(mid, ino, info.pos as u64, target) {
                Some(r) => Some(r),
                // Red de seguridad: el montaje cambió desde el open.
                None => crate::drivers::storage::vfs::read_from(path_str, info.pos as u64, target),
            }
        }
        None => crate::drivers::storage::vfs::read_from(path_str, info.pos as u64, target),
    };
    if attempt && crate::arch::bkl::attempt_aborted() { return (-11, 0); }
    let n = match read_count {
        Some(Ok(n)) => n.min(to_read),
        Some(Err(e)) => return (-(e as i64), 0),
        None => return (-9, 0),
    };

    if n == 0 { return (0, 0); }

    if let Some(proc) = process::current_process() {
        if let Some(fd_entry) = process::fd_get_mut(proc, fd as usize) {
            if let process::FdType::FsFile(ref mut fi) = fd_entry.fd_type {
                fi.pos += n as u64;
                fi.size = actual_size;
                crate::syscall::file_locks::save_position(fi.ofd, fi.pos);
            }
        }
    }

    if serial::trace_enabled() {
        { let _line = crate::drivers::serial::block(); // [2.2.0] una sola linea en la serie
            serial::write_str("[RAMFS] READ fd=");
            serial::write_usize(fd as usize);
            serial::write_str(" bytes=");
            serial::write_usize(n);
            serial::write_str("\n");
        }
    }

    (n as i64, 0)
}

pub(super) fn sys_getdents_ramfs(path: &str, buf: usize, count: usize) -> i64 {
    let mut entries: alloc::vec::Vec<([u8; 64], usize, bool)> = alloc::vec::Vec::new();
    // [CICLO 51] listado por el contrato `FileSystem`
    match crate::drivers::storage::vfs::with_fs(path, |fs| fs.read_dir(path)) {
        Some(Ok(list)) => for e in list {
            let mut nb = [0u8; 64];
            let nl = e.name.len().min(63);
            nb[..nl].copy_from_slice(&e.name.as_bytes()[..nl]);
            entries.push((nb, nl, e.is_dir()));
        },
        Some(Err(e)) => return -(e as i64),
        None => return -2,
    }

    let mut total = 0usize;
    for (name_bytes, name_len, is_dir) in &entries {
        let d_reclen = 19 + name_len + 1;
        if total + d_reclen > count { break; }
        let mut hdr = [0u8; 512];
        let d_type: u8 = if *is_dir { 2u8 } else { 1u8 };
        hdr[0..8].copy_from_slice(&0u64.to_le_bytes());
        hdr[8..16].copy_from_slice(&(total as u64).to_le_bytes());
        hdr[16..18].copy_from_slice(&(d_reclen as u16).to_le_bytes());
        hdr[18] = d_type;
        hdr[19..19 + name_len].copy_from_slice(&name_bytes[..*name_len]);
        if paging::copy_to_user(buf + total, &hdr[..d_reclen.min(512)]).is_err() { break; }
        total += d_reclen;
    }

    if serial::trace_enabled() {
        { let _line = crate::drivers::serial::block(); // [2.2.0] una sola linea en la serie
            serial::write_str("[RAMFS] GETDIRENTS path='");
            serial::write_str(path);
            serial::write_str("' entries=");
            serial::write_usize(entries.len());
            serial::write_str(" bytes=");
            serial::write_usize(total);
            serial::write_str("\n");
        }
    }

    total as i64
}

pub(super) fn sys_getdents_devfs(path: &str, buf: usize, count: usize) -> i64 {
    let is_root = path == "/dev" || path == "/dev/";
    let es_dri = path == "/dev/dri" || path == "/dev/dri/";
    if !is_root && !es_dri { return -2; }
    let mut block_nodes: alloc::vec::Vec<crate::drivers::storage::blocks::Node> = alloc::vec::Vec::new();
    let mut entries: alloc::vec::Vec<(&str, u8)> = alloc::vec::Vec::new();
    if es_dri {
        entries.push(("card0", 1));
    } else {
        for &name in crate::drivers::storage::vfs::DEVFS_ENTRIES { entries.push((name, 1)); }
        entries.push(("dri", 2));
        // [T-090] Nodos de bloque del registro de discos (d_type DT_BLK).
        block_nodes = crate::drivers::storage::blocks::nodes();
    }
    for n in &block_nodes { entries.push((n.name.as_str(), 6)); }
    let mut total = 0usize;
    for &(name, d_type) in &entries {
        let name_bytes = name.as_bytes();
        let name_len = name_bytes.len();
        let d_reclen = 19 + name_len + 1;
        if total + d_reclen > count { break; }
        let mut hdr = [0u8; 512];
        hdr[0..8].copy_from_slice(&0u64.to_le_bytes());
        hdr[8..16].copy_from_slice(&(total as u64).to_le_bytes());
        hdr[16..18].copy_from_slice(&(d_reclen as u16).to_le_bytes());
        hdr[18] = d_type;
        hdr[19..19 + name_len].copy_from_slice(name_bytes);
        if paging::copy_to_user(buf + total, &hdr[..d_reclen.min(512)]).is_err() { break; }
        total += d_reclen;
    }

    if serial::trace_enabled() {
        serial::write_str("[DEVFS] GETDIRENTS entries=");
        serial::write_usize(entries.len());
        serial::write_str(" bytes=");
        serial::write_usize(total);
        serial::write_str("\n");
    }

    total as i64
}

pub(super) fn sys_getdents_procfs(path: &str, buf: usize, count: usize) -> i64 {
    let entries = crate::drivers::storage::procfs::list_proc_dir(path);
    if entries.is_empty() {
        return -2; // -ENOENT
    }
    let mut total = 0usize;
    for (name, is_dir) in &entries {
        let name_bytes = name.as_bytes();
        let name_len = name_bytes.len();
        let d_reclen = 19 + name_len + 1;
        if total + d_reclen > count { break; }
        let mut hdr = [0u8; 512];
        let d_type: u8 = if *is_dir { 2u8 } else { 1u8 };
        hdr[0..8].copy_from_slice(&0u64.to_le_bytes());
        hdr[8..16].copy_from_slice(&(total as u64).to_le_bytes());
        hdr[16..18].copy_from_slice(&(d_reclen as u16).to_le_bytes());
        hdr[18] = d_type;
        hdr[19..19 + name_len].copy_from_slice(name_bytes);
        if paging::copy_to_user(buf + total, &hdr[..d_reclen.min(512)]).is_err() { break; }
        total += d_reclen;
    }

    serial::write_str("[PROCFS] GETDIRENTS path='");
    serial::write_str(path);
    serial::write_str("' entries=");
    serial::write_usize(entries.len());
    serial::write_str(" bytes=");
    serial::write_usize(total);
    serial::write_str("\n");

    total as i64
}

fn sys_open_procfs(path: &str, flags: u32) -> i64 {
    use crate::drivers::storage::procfs;
    // O_WRONLY = 0x0001, O_RDWR = 0x0002, O_CREAT = 0x0040, O_TRUNC = 0x0200
    let (ft, _is_dir) = match procfs::resolve_proc_path(path) {
        Some(x) => x,
        None => return -2, // -ENOENT
    };
    // [Trazador] Los nodos de control de la suite de desarrollo admiten
    // escritura (trazador y profiler); el resto de /proc es de solo lectura.
    let writable_node = matches!(
        ft,
        process::ProcFileType::SyscallTrace
            | process::ProcFileType::SerialTrace
            | process::ProcFileType::ProcessTraces
            | process::ProcFileType::DirtyExpire
            | process::ProcFileType::DropCaches
            | process::ProcFileType::PipePollUs
            | process::ProcFileType::Keymap
            | process::ProcFileType::AbiMode
            | process::ProcFileType::BklFree
            | process::ProcFileType::ConsoleBatchUs
            | process::ProcFileType::LifeProfile
            | process::ProcFileType::CpuProfiler
            | process::ProcFileType::DebugChannel
            | process::ProcFileType::IpcStatus
    );
    if !writable_node && (flags & (0x0001 | 0x0002 | 0x0040 | 0x0200)) != 0 {
        return -30; // -EROFS
    }
    // [2.2.0] process_traces es 0644 como un sysctl de Linux: sólo root lo escribe.
    // [T-163, RFC-0025] Igual el resto de nodos de control (trazador, traza de la
    // serie, profiler y dbg), como tracefs en Linux: antes cualquiera los encendía.
    let write_side = writable_node && (flags & (0x0001 | 0x0002)) != 0;
    if write_side && process::current_euid() != 0 {
        return -13; // -EACCES
    }
    let proc = match process::current_process() {
        Some(p) => p,
        None => return -3,
    };
    let info = process::ProcFileInfo {
        file_type: ft,
        pos: 0,
        write: write_side,
    };
    let fd_entry = process::FdEntry::new(process::FdType::ProcFile(info));
    match process::fd_alloc(proc, fd_entry) {
        Some(fd) => {
            serial::write_str("[PROCFS] OPEN '");
            serial::write_str(path);
            serial::write_str("' -> fd=");
            serial::write_usize(fd);
            serial::write_str("\n");
            fd as i64
        }
        None => -24, // -EMFILE
    }
}

// ── DevFS helpers (Phase 12) ──────────────────────────────────────────

fn sys_open_devfs(path: &str, _path_buf: &[u8; 256], _actual_len: usize, flags: u32) -> i64 {
    // [T-090] Nodos de bloque (`sdX`, `sdXN`, `srN`, `ramN`): root:disk 0660.
    if let Some(n) = path.strip_prefix("/dev/").and_then(crate::drivers::storage::blocks::find) {
        let (euid, egid) = process::current_process().map(|p| (p.euid, p.egid)).unwrap_or((u32::MAX, u32::MAX));
        if euid != 0 && egid != 6 { return -13; } // -EACCES
        let info = process::DeviceInfo { dev_type: process::DeviceType::Block(n.code()), pos: 0 };
        let fd_entry = process::FdEntry::new(process::FdType::Device(info));
        return match process::current_process().and_then(|p| process::fd_alloc(p, fd_entry)) {
            Some(fd) => fd as i64,
            None => -24,
        };
    }
    let name = match crate::drivers::storage::vfs::resolve_devfs(path) {
        Some(n) => n,
        None => {
            serial::write_str("[DEVFS] no such device: '");
            serial::write_str(path);
            serial::write_str("'\n");
            return -2;
        }
    };

    if name == "ptmx" {
        return sys_posix_openpt(0x0002); // O_RDWR
    }
    if name == "pts" {
        let num_str = if path.starts_with("/dev/pts/") {
            &path[9..]
        } else {
            ""
        };
        let pty_id = match num_str.parse::<u32>() {
            Ok(id) if (id as usize) < process::MAX_PTYS => id,
            _ => return -2,
        };
        let ptable = process::PTY_TABLE.lock();
        if !ptable.ptys[pty_id as usize].in_use {
            return -2;
        }
        drop(ptable);
        let proc = match process::current_process() {
            Some(p) => p,
            None => return -3,
        };
        process::pty_retain(pty_id);
        let fd_entry = process::FdEntry::new(process::FdType::PtySlave(pty_id));
        return match process::fd_alloc(proc, fd_entry) {
            Some(fd) => fd as i64,
            None => {
                process::pty_close(pty_id);
                -1
            }
        };
    }

    let dev_type = match name {
        "kbd" => process::DeviceType::Kbd,
        "null" => process::DeviceType::Null,
        "udmabuf" => process::DeviceType::Null, // stub: open OK, ioctl ENOTTY
        "zero" => process::DeviceType::Zero,
        "urandom" | "random" => process::DeviceType::Urandom, // [T-059] mismo CSPRNG, como Linux 5.6+
        "tty" => process::DeviceType::Tty,
        "recovery" => {
            if !crate::system::recovery::es_root() { return -13; } // EACCES: crw------- root
            process::DeviceType::Recovery
        }
        "dsp" | "audio" => process::DeviceType::Dsp,
        "dri/card0" => {
            if !crate::drivers::gpu::drm_device::available() {
                let mode = *crate::graphics::driver::framebuffer::FB_MODE.lock();
                let _line = crate::drivers::serial::block(); // [2.2.0] una sola linea en la serie
                serial::write_str("[DRM] card0 sin LFB24/32: phys=");
                serial::write_hex(mode.phys as usize);
                serial::write_str(" mode=");
                serial::write_usize(mode.width);
                serial::write_byte(b'x');
                serial::write_usize(mode.height);
                serial::write_str(" bpp=");
                serial::write_usize(mode.bpp as usize);
                serial::write_byte(b'\n');
                return -19;
            }
            process::DeviceType::Drm
        }
        _ => {
            serial::write_str("[DEVFS] unknown device: ");
            serial::write_str(name);
            serial::write_str("\n");
            return -2;
        }
    };

    // En DRM, pos identifica la apertura y su cola de eventos; dup/fork la
    // comparten y close libera su referencia. Los demás dispositivos conservan
    // su interpretación previa de pos.
    let pos = if dev_type == process::DeviceType::Drm {
        match crate::drivers::gpu::drm_device::open_file(flags) {
            Ok(id) => id,
            Err(e) => return e,
        }
    } else { 0 };
    let info = process::DeviceInfo { dev_type, pos };
    let mut fd_entry = process::FdEntry::new(process::FdType::Device(info));
    if dev_type == process::DeviceType::Drm && flags & 0x80000 != 0 { fd_entry.flags |= 1; }
    if let Some(proc) = process::current_process() {
        match process::fd_alloc(proc, fd_entry) {
            Some(fd) => {
                if serial::trace_enabled() {
                    serial::write_str("[DEVFS] OPEN '");
                    serial::write_str(path);
                    serial::write_str("' -> fd=");
                    serial::write_usize(fd);
                    serial::write_str("\n");
                }
                return fd as i64;
            }
            None => {
                if dev_type == process::DeviceType::Drm { crate::drivers::gpu::drm_device::close_file(pos); }
                serial::write_str("[DEVFS] OPEN: no free fd\n");
                return -24;
            }
        }
    }
    if dev_type == process::DeviceType::Drm { crate::drivers::gpu::drm_device::close_file(pos); }
    -1
}

pub(super) fn sys_openat(dirfd: i32, path_ptr: usize, flags: u32, mode: u32) -> i64 {
    if dirfd != AT_FDCWD && (dirfd < 0 || dirfd as usize >= process::MAX_FDS) {
        return -9; // -EBADF
    }
    match with_dirfd(dirfd, || sys_open(path_ptr, flags, mode)) { Ok(r) => r, Err(e) => e as i64 }
}

pub(super) fn sys_openat2(dirfd: i32, path_ptr: usize, how_ptr: usize, size: usize) -> i64 {
    if size != core::mem::size_of::<OpenHow>() {
        return -22; // -EINVAL
    }
    if how_ptr == 0 || !verify_user_buffer(how_ptr, size) {
        return -14; // -EFAULT
    }
    let mut how_bytes = [0u8; core::mem::size_of::<OpenHow>()];
    if paging::copy_from_user(&mut how_bytes, how_ptr, size).is_err() {
        return -14;
    }
    let Some(how) = crate::mem::plain::read_from::<OpenHow>(&how_bytes) else { return -14 };
    if (how.resolve & !0x3F) != 0 {
        return -22; // -EINVAL
    }
    sys_openat(dirfd, path_ptr, how.flags as u32, how.mode as u32)
}
