//! Directorios: listar, crear, borrar, directorio actual y nodos especiales.
//!
//! Separado de `syscall/mod.rs` sin cambios en el código (T-076).

use super::*;

// ── SYS_GETDIRENTS ─────────────────────────────────────────────────────────

const DIRENT_HEADER_SIZE: usize = 19; // matches portix.h: d_ino(8)+d_off(8)+d_reclen(2)+d_type(1)
const DT_FILE: u8 = 1;
const DT_DIR: u8 = 2;


pub(super) fn sys_getdents(path_ptr: usize, buf: usize, count: usize) -> i64 {
    if !verify_user_string(path_ptr, 256) || !verify_user_buffer(buf, count) {
        serial::write_str("[SYSCALL] sys_getdents: invalid user pointers\n");
        return -14;
    }
    let mut path_buf = [0u8; 256];
    let path_len = match paging::copy_cstr_from_user(&mut path_buf, path_ptr) {
        Ok(n) => n,
        Err(_) => return -14,
    };
    let actual_len = path_buf.iter().position(|&b| b == 0).unwrap_or(path_len);
    let raw_rel = alloc::string::String::from(core::str::from_utf8(&path_buf[..actual_len]).unwrap_or(""));
    let actual_len = if raw_rel.is_empty() { 0 } else { resolve_with_cwd(&raw_rel, &mut path_buf) };
    let path = core::str::from_utf8(&path_buf[..actual_len]).unwrap_or("");

    if crate::drivers::storage::procfs::is_procfs_path(path) {
        return sys_getdents_procfs(path, buf, count);
    }

    // [CICLO 51 / L3c] cualquier montaje bajo el contrato (raiz ext2, ramfs,
    // /boot): antes solo ramfs, y la FAT (ya sin arbol) devolvia 0 entradas.
    if crate::drivers::storage::vfs::is_fs_path(path) {
        return sys_getdents_ramfs(path, buf, count);
    }

    if crate::drivers::storage::vfs::is_devfs_path(path) {
        return sys_getdents_devfs(path, buf, count);
    }

    // [T-001] Sin raiz montada bajo el contrato no hay sistema de ficheros
    // que sirva esta ruta: ENODEV explicito (la FAT de rescate fue podada).
    without_root(path);
    -19
}

pub(super) fn sys_getcwd(buf_ptr: usize, size: usize) -> i64 {
    if !verify_user_buffer(buf_ptr, size) {
        return -14;
    }
    let proc = match process::current_process() {
        Some(p) => p,
        None => return -3,
    };
    // [2.2.0] Con chroot, el cwd sin el prefijo de la raíz (o «(unreachable)»
    // delante si quedó fuera), como `d_path` de Linux.
    let global = alloc::string::String::from(core::str::from_utf8(&proc.cwd[..proc.cwd_len]).unwrap_or("/"));
    let view = root::user_view(&global);
    let vb = view.as_bytes();
    if size < vb.len() + 1 {
        return -34;
    }
    let mut slice = alloc::vec![0u8; vb.len() + 1];
    slice[..vb.len()].copy_from_slice(vb);
    if paging::copy_to_user(buf_ptr, &slice).is_err() {
        return -14;
    }
    // [HITO2] Linux devuelve la LONGITUD (con NUL), no el puntero: glibc
    // comparaba el retorno con el bufer y cmake abortaba en getcwd.
    (vb.len() + 1) as i64
}

pub(super) fn sys_chdir(path_ptr: usize) -> i32 {
    // [T-180] Hasta 256 bytes, como las demás llamadas con ruta (antes 128).
    if !verify_user_string(path_ptr, 256) {
        return -14;
    }
    let mut path_buf = [0u8; 256];
    let path = match read_user_path(path_ptr, &mut path_buf) {
        Some(s) => s,
        None => return -14,
    };
    if path.is_empty() { return -2; } // -ENOENT, como Linux

    // [T-180] El errno de Linux: búsqueda (x) en los directorios del camino;
    // si la ruta no existe, -ENOENT (antes -ENOTDIR siempre); si existe y no
    // es un directorio, -ENOTDIR; un fichero en medio del camino, lo que diga
    // el sistema de ficheros (-ENOTDIR en ext2).
    let c = Credential::for_files();
    let r = may_walk_path(&c, path);
    if r != 0 { return r; }
    match stat_path_internal(path) {
        Ok(st) if !es_dir_st(&st) => return -20, // -ENOTDIR
        Ok(_) => {}
        Err(e) if es_reintento(e) => return -11,
        Err(e) => return e,
    }
    let r = may_access_file(&c, path, 1); // [T-189] x en el directorio
    if r != 0 { return r; }

    let proc = match process::current_process() {
        Some(p) => p,
        None => return -3,
    };
    // [T-180] `proc.cwd` mide 256 bytes, lo que admite `read_user_path`: la
    // ruta entra entera (antes se cortaba en silencio a 63 bytes y el proceso
    // quedaba en otro directorio). Si no cupiera, -ENAMETOOLONG.
    if path.len() > proc.cwd.len() { return -36; }
    let len = path.len();
    proc.cwd[..len].copy_from_slice(path.as_bytes());
    proc.cwd_len = len;
    0
}

pub(super) fn sys_mkdir(path_ptr: usize, mode: u32) -> i64 {
    if !verify_user_string(path_ptr, 256) { return -14; }
    let mut path_buf = [0u8; 256];
    let path_len = match paging::copy_cstr_from_user(&mut path_buf, path_ptr) {
        Ok(n) => n,
        Err(()) => return -14,
    };
    let actual_len = path_buf.iter().position(|&b| b == 0).unwrap_or(path_len);
    let raw_rel = alloc::string::String::from(core::str::from_utf8(&path_buf[..actual_len]).unwrap_or(""));
    let actual_len = if raw_rel.is_empty() { 0 } else { resolve_with_cwd(&raw_rel, &mut path_buf) };
    let path = core::str::from_utf8(&path_buf[..actual_len]).unwrap_or("");
    if path.is_empty() { return -2; } // [T-180] -ENOENT con la ruta vacía, como Linux

    // [CICLO 49 / T1] `mkdir -p` de busybox recorre los componentes y espera
    // -EEXIST (17) para los que ya existen (incluida "/"); -1 (EPERM) lo aborta.
    if path == "/" || stat_path_internal(path).is_ok() {
        return -17;
    }
    let r = may_write_parent(&Credential::for_files(), path); // [T-189]
    if r != 0 { return r as i64; }
    if vfs::is_fs_path(path) {
        // [CICLO 51] contrato `SistemaDeFicheros`: EEXIST / ENOENT / ENOTDIR / ENOSPC exactos
        // [T-189] El modo pedido (permisos y sticky) menos la umask, como
        // Linux; antes siempre 0777 & !umask (ramfs) o 0755 (ext2).
        let m = mode & 0o1777 & !process::current_umask();
        return match vfs::with_fs(path, |fs| fs.crear_directorio(path, m).and_then(|()| if m == 0 { fs.cambiar_modo(path, 0) } else { Ok(()) })) { Some(Ok(())) => 0, Some(Err(e)) => -(e as i64), None => -2 };
    }

    // [T-001] Sin raiz montada bajo el contrato no hay sistema de ficheros
    // que sirva esta ruta: ENODEV explicito (la FAT de rescate fue podada).
    without_root(path);
    -19i64
}

pub(super) fn sys_rmdir(path_ptr: usize) -> i32 {
    if !verify_user_string(path_ptr, 256) {
        return -14;
    }
    let mut path_buf = [0u8; 256];
    let path = match read_user_path(path_ptr, &mut path_buf) {
        Some(s) => s,
        None => return -14,
    };
    if path.is_empty() { return -2; } // [T-180] -ENOENT con la ruta vacía, como Linux (antes -EINVAL)
    if path == "/" || path == "/tmp" {
        return -22;
    }
    let r = may_delete(&Credential::for_files(), path); // [T-189]
    if r != 0 { return r; }

    if vfs::is_fs_path(path) {
        let dying = xattr::inode_dying_with(path); // [T-170]
        // [CICLO 51] contrato `SistemaDeFicheros`: ENOENT / ENOTDIR / ENOTEMPTY exactos
        return match vfs::with_fs(path, |fs| fs.eliminar_directorio(path)) {
            Some(Ok(())) => { xattr::forget_removed_inode(dying); 0 }
            Some(Err(e)) => -e,
            None => -2,
        };
    }

    // [T-001] Sin raiz montada bajo el contrato no hay sistema de ficheros
    // que sirva esta ruta: ENODEV explicito (la FAT de rescate fue podada).
    without_root(path);
    -19
}

pub(super) fn sys_mkdirat(dirfd: i32, path_ptr: usize, mode: u32) -> i32 {
    if dirfd != AT_FDCWD && (dirfd < 0 || dirfd as usize >= process::MAX_FDS) {
        return -9; // -EBADF
    }
    match with_dirfd(dirfd, || sys_mkdir(path_ptr, mode) as i32) { Ok(r) => r, Err(e) => e }
}

pub(super) fn sys_mknod(path_ptr: usize, mode: u32, _dev: u64) -> i64 {
    if !verify_user_string(path_ptr, 256) {
        return -14; // -EFAULT
    }
    let mut path_buf = [0u8; 256];
    let path = match read_user_path(path_ptr, &mut path_buf) {
        Some(s) => s,
        None => return -14,
    };
    let file_type = mode & 0o170000;
    if file_type != 0o010000 && file_type != 0o020000 && file_type != 0o100000 && file_type != 0o060000 {
        return -22; // -EINVAL
    }
    if (file_type == 0o020000 || file_type == 0o060000) && process::current_euid() != 0 {
        return -1; // -EPERM
    }
    if file_type == 0o060000 { return MKNOD_BLOCKS; }
    create_special_node(path, mode) as i64
}

/// [T-172] mknod/mknodat de un dispositivo de bloques (S_IFBLK): EPERM
/// también para root, documentado, «hasta que haga falta». Ningún controlador
/// de Portix atiende un nodo de bloques creado por el usuario (los discos se
/// leen por el VFS, no por /dev/sdX): es lo que Linux devuelve cuando el
/// sistema de ficheros no sabe crear nodos (`vfs_mknod` sin `->mknod`). Sin
/// root también es EPERM, como Linux sin CAP_MKNOD. Antes mknod daba EINVAL
/// (tipo desconocido) y mknodat, con root, creaba en /tmp un nodo que no
/// llevaba a ningún disco.
const MKNOD_BLOCKS: i64 = -1;

/// [CICLO 48] Crea un nodo en ramfs con el tipo pedido (S_IFIFO real: `open`
/// lo tratara como tuberia con nombre). Devuelve 0, -EEXIST o -ENOENT.
fn create_special_node(raw: &str, mode: u32) -> i32 {
    let mut buf = [0u8; 256];
    let n = resolve_with_cwd(raw, &mut buf);
    let path = core::str::from_utf8(&buf[..n]).unwrap_or("");
    let r = may_write_parent(&Credential::for_files(), path); // [T-189]
    if r != 0 { return r; }
    let umask = process::current_umask();
    if !vfs::is_ramfs_path(path) {
        // [T-001] En ext2 (y cualquier sistema del contrato) mknod de un
        // fichero regular es crear(2) y un FIFO es un inodo S_IFIFO real.
        // Dispositivos fuera de ramfs: EPERM, nunca un 0 sin nodo detrás.
        if mode & 0o170000 == 0o100000 || mode & 0o170000 == 0o010000 {
            // [T-001] fichero regular o FIFO: el contrato recibe tipo + permisos
            return match vfs::with_fs(path, |fs| fs.crear(path, (mode & 0o170000) | (mode & 0o777 & !umask))) {
                Some(Ok(())) => 0,
                Some(Err(e)) => -e,
                None => -30, // EROFS: /boot FAT, devfs
            };
        }
        return if vfs::with_fs(path, |_| ()).is_some() { -1 } else { -30 };
    }
    if vfs::with_ramfs(|ram| ram.get_metadata(path).is_some()) { return -17; } // -EEXIST
    let ok = vfs::with_ramfs(|ram| ram.create(path) && ram.set_type(path, mode & 0o170000, mode & 0o777 & !umask));
    if ok { 0 } else { -2 }
}

pub(super) fn sys_fchdir(dirfd: i32) -> i32 {
    if dirfd < 0 || dirfd as usize >= process::MAX_FDS {
        return -9; // -EBADF
    }
    let proc = match process::current_process() {
        Some(p) => p,
        None => return -9,
    };
    let (path_buf, path_len) = match process::fd_get(proc, dirfd as usize) {
        Some(entry) => match &entry.fd_type {
            process::FdType::FsFile(info) => (info.path, info.path_len),
            _ => return -20, // -ENOTDIR
        },
        None => return -9,
    };

    let path_str = match core::str::from_utf8(&path_buf[..path_len]) {
        Ok(s) => s,
        Err(_) => return -20, // -ENOTDIR
    };
    if !crate::drivers::storage::vfs::es_dir_fs(path_str) {
        return -20; // -ENOTDIR
    }
    if path_len > proc.cwd.len() { return -36; } // -ENAMETOOLONG (cwd de 256 B; antes `copy_from_slice` habría hecho PANIC)
    proc.cwd[..path_len].copy_from_slice(&path_buf[..path_len]);
    proc.cwd_len = path_len;
    0
}

pub(super) fn sys_getdents64(fd: i32, buf_ptr: usize, count: usize) -> i64 {
    if fd < 0 || fd as usize >= process::MAX_FDS {
        return -9; // -EBADF
    }
    if buf_ptr == 0 || count == 0 || !verify_user_buffer(buf_ptr, count) {
        return -14; // -EFAULT
    }
    let proc = match process::current_process() {
        Some(p) => p,
        None => return -9,
    };
    let entry = match process::fd_get(proc, fd as usize) {
        Some(e) => e.clone(),
        None => return -9,
    };

    let entries: alloc::vec::Vec<(alloc::string::String, bool)> = match entry.fd_type {
        process::FdType::ProcFile(info) => {
            match info.file_type {
                process::ProcFileType::Directory(pid) => {
                    if pid == 0 {
                        crate::drivers::storage::procfs::list_proc_dir("/proc")
                    } else {
                        crate::drivers::storage::procfs::list_proc_dir(&alloc::format!("/proc/{}", pid))
                    }
                }
                process::ProcFileType::SysDirectory(0) => {
                    crate::drivers::storage::procfs::list_proc_dir("/proc/sys")
                }
                process::ProcFileType::SysDirectory(1) => {
                    crate::drivers::storage::procfs::list_proc_dir("/proc/sys/portix")
                }
                process::ProcFileType::SysDirectory(2) => {
                    crate::drivers::storage::procfs::list_proc_dir("/proc/net")
                }
                process::ProcFileType::SysDirectory(3) => {
                    crate::drivers::storage::procfs::list_proc_dir("/proc/sys/vm")
                }
                _ => return -20, // -ENOTDIR
            }
        }
        process::FdType::FsFile(info) => {
            let path_str = core::str::from_utf8(&info.path[..info.path_len]).unwrap_or("");
            let mut list = alloc::vec::Vec::new();
            list.extend(crate::drivers::storage::vfs::list_fs(path_str));
            list
        }
        _ => return -20, // -ENOTDIR
    };

    // [CICLO 49 / T1] Cursor REAL de directorio. Antes cada llamada devolvía el
    // listado completo desde el principio y nunca 0: cualquier bucle readdir()
    // de musl/glibc (busybox `ls`) giraba para siempre reservando memoria.
    // El cursor es `pos` del descriptor (índice de la siguiente entrada);
    // `lseek(fd, 0, SEEK_SET)` lo devuelve a 0 (rewinddir). Al agotarse: 0.
    let start = match &entry.fd_type {
        process::FdType::FsFile(i) => i.pos as usize,
        process::FdType::ProcFile(i) => i.pos as usize,
        _ => 0,
    };
    if start >= entries.len() { return 0; }
    let mut total = 0usize;
    let mut emitted = 0usize;
    for (idx, (name, is_dir)) in entries.iter().enumerate().skip(start) {
        let name_bytes = name.as_bytes();
        let name_len = name_bytes.len();
        // d_reclen alineado a 8 como en Linux (cabecera 19 B + nombre + NUL)
        let d_reclen = (19 + name_len + 1 + 7) & !7;
        if total + d_reclen > count {
            // Si ni la primera entrada cabe: EINVAL (como Linux), no un bucle sin fin
            if emitted == 0 { return -22; }
            break;
        }
        let mut hdr = [0u8; 512];
        let d_type: u8 = if *is_dir { 4u8 } else { 8u8 }; // DT_DIR / DT_REG
        // d_ino nunca 0 (algunas libc descartan las entradas con inodo 0)
        let mut ino: u64 = 1469598103934665603;
        for b in name_bytes { ino ^= *b as u64; ino = ino.wrapping_mul(1099511628211); }
        hdr[0..8].copy_from_slice(&(ino | 1).to_le_bytes());
        hdr[8..16].copy_from_slice(&((idx + 1) as u64).to_le_bytes()); // d_off = siguiente cursor
        hdr[16..18].copy_from_slice(&(d_reclen as u16).to_le_bytes());
        hdr[18] = d_type;
        hdr[19..19 + name_len].copy_from_slice(name_bytes);
        if paging::copy_to_user(buf_ptr + total, &hdr[..d_reclen.min(512)]).is_err() { break; }
        total += d_reclen;
        emitted += 1;
    }
    if let Some(e) = process::fd_get_mut(proc, fd as usize) {
        let new_value = (start + emitted) as u32;
        match &mut e.fd_type {
            process::FdType::FsFile(i) => { i.pos = new_value as u64; crate::syscall::file_locks::save_position(i.ofd, i.pos); }
            process::FdType::ProcFile(i) => i.pos = new_value,
            _ => {}
        }
    }
    total as i64
}

pub(super) fn sys_mknodat(dfd: i32, path_ptr: usize, mode: u32, _dev: u64) -> i32 {
    if dfd != -100 && (dfd < 0 || dfd as usize >= process::MAX_FDS) {
        return -9; // -EBADF
    }
    if path_ptr == 0 || !verify_user_string(path_ptr, 256) {
        return -14;
    }
    let mut buf = [0u8; 256];
    let path = match read_user_path(path_ptr, &mut buf) {
        Some(s) => s,
        None => return -14,
    };
    let ftype = mode & 0o170000;
    if ftype != 0o100000 && ftype != 0o020000 && ftype != 0o060000 && ftype != 0o010000 && ftype != 0o140000 {
        return -22; // -EINVAL: invalid file type
    }
    if path_exists_check(path) {
        return -17; // -EEXIST
    }
    if (ftype == 0o020000 || ftype == 0o060000) && process::current_euid() != 0 {
        return -1; // -EPERM
    }
    if ftype == 0o060000 { return MKNOD_BLOCKS as i32; } // [T-172]
    create_special_node(path, mode)
}
