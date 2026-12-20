//! Nombres en el sistema de ficheros: borrar, renombrar, enlaces y enlaces simbólicos.
//!
//! Separado de `syscall/mod.rs` sin cambios en el código (T-076).

use super::*;

pub(super) fn sys_unlink(path_ptr: usize) -> i32 {
    if !verify_user_string(path_ptr, 256) { // [T-180] 256, como las demás (antes 128)
        return -14;
    }
    let mut path_buf = [0u8; 256];
    let path = match read_user_path(path_ptr, &mut path_buf) {
        Some(s) => s,
        None => return -14,
    };
    if path.is_empty() { return -2; } // [T-180] -ENOENT con la ruta vacía, como Linux
    let r = may_delete(&Credential::for_files(), path); // [T-189]
    if r != 0 { return r; }
    if vfs::es_ruta_fs(path) {
        // [T-170] Con el último enlace se van los atributos extendidos del inodo.
        let dying = xattr::inode_dying_with(path);
        // [CICLO 51] contrato `SistemaDeFicheros`: ENOENT / EISDIR exactos
        return match vfs::con_fs(path, |fs| fs.eliminar(path)) {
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

pub(super) fn sys_rename(old_ptr: usize, new_ptr: usize) -> i32 {
    if !verify_user_string(old_ptr, 256) || !verify_user_string(new_ptr, 256) {
        return -14; // -EFAULT
    }
    let mut old_buf = [0u8; 256];
    let mut new_buf = [0u8; 256];
    let old_path = match read_user_path(old_ptr, &mut old_buf) {
        Some(s) => s,
        None => return -14,
    };
    let new_path = match read_user_path(new_ptr, &mut new_buf) {
        Some(s) => s,
        None => return -14,
    };

    if old_path.is_empty() || new_path.is_empty() {
        return -2; // -ENOENT
    }

    // [CICLO 47] POSIX: rename entre sistemas de ficheros distintos (ramfs /tmp
    // <-> FAT32) no mueve datos: devuelve EXDEV y el usuario copia+borra.
    if vfs::es_ruta_fs(old_path) != vfs::es_ruta_fs(new_path) {
        return -18; // -EXDEV
    }
    if vfs::es_ruta_fs(old_path) && vfs::es_ruta_fs(new_path) {
        // [CICLO 51] contrato `SistemaDeFicheros`; entre montajes distintos, EXDEV
        let (old_type, idx_old) = vfs::resolve_fs(old_path);
        let (new_type, idx_new) = vfs::resolve_fs(new_path);
        if idx_old != idx_new && (old_type != vfs::FsType::RamFs || new_type != vfs::FsType::RamFs) {
            return -18; // -EXDEV: montajes distintos (ramfs comparte una sola instancia)
        }
        // [T-189] Después de EXDEV, como Linux (`do_renameat2` mira el montaje
        // antes que `may_delete`/`may_create`).
        let r = may_rename(old_path, new_path);
        if r != 0 { return r; }
        // [T-170] El origen conserva su inodo (y sus atributos extendidos); un
        // destino que existía y pierde su último enlace se lleva los suyos.
        let source = lstat_path_internal(old_path).ok().map(|st| (st.st_dev, st.st_ino));
        let replaced = xattr::inode_dying_with(new_path).filter(|id| Some(*id) != source);
        return match vfs::con_fs(old_path, |fs| fs.renombrar(old_path, new_path)) {
            Some(Ok(())) => { xattr::forget_removed_inode(replaced); 0 }
            Some(Err(e)) => -e,
            None => -2,
        };
    }

    without_root(old_path);
    -19
}

pub(super) fn sys_readlink(path_ptr: usize, buf_ptr: usize, bufsiz: usize) -> i64 {
    if bufsiz == 0 { return -22; }
    if buf_ptr == 0 || !verify_user_buffer(buf_ptr, bufsiz) {
        return -14;
    }
    if !verify_user_string(path_ptr, 256) {
        return -14;
    }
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

    if path == "/proc/self/exe" {
        if let Some(proc) = process::current_process() {
            // [b191] Ruta real registrada en exec; si falta (procesos integrados), `/bin/<nombre>`.
            let registered = proc.exe_path_str();
            let exe_path = if registered.starts_with('/') { root::user_view(registered) } else { alloc::format!("/bin/{}", proc.name_str()) };
            let to_copy = exe_path.len().min(bufsiz);
            if paging::copy_to_user(buf_ptr, &exe_path.as_bytes()[..to_copy]).is_ok() {
                return to_copy as i64;
            } else {
                return -14;
            }
        }
    }

    if let Some(target) = vfs::readlink_universal(path) {
        let to_copy = target.len().min(bufsiz);
        if paging::copy_to_user(buf_ptr, &target.as_bytes()[..to_copy]).is_ok() {
            return to_copy as i64;
        } else {
            return -14;
        }
    }

    if vfs::es_ruta_fs(path) {
        // [CICLO 51] contrato `SistemaDeFicheros`: EINVAL si no es enlace, ENOENT si no existe
        match vfs::con_fs(path, |fs| fs.leer_enlace(path)) {
            Some(Ok(resolved_target)) => {
                let to_copy = resolved_target.len().min(bufsiz);
                if paging::copy_to_user(buf_ptr, &resolved_target.as_bytes()[..to_copy]).is_ok() { to_copy as i64 } else { -14 }
            }
            Some(Err(e)) => -(e as i64),
            None => -2,
        }
    } else {
        -22 // EINVAL on non-symlink filesystem
    }
}

pub(super) fn sys_symlink(target_ptr: usize, linkpath_ptr: usize) -> i32 {
    if !verify_user_string(target_ptr, 256) || !verify_user_string(linkpath_ptr, 256) {
        return -14;
    }
    let mut tbuf = [0u8; 256];
    let tlen = match paging::copy_cstr_from_user(&mut tbuf, target_ptr) {
        Ok(n) => n, Err(()) => return -14,
    };
    let actual_tlen = tbuf.iter().position(|&b| b == 0).unwrap_or(tlen);
    let target = core::str::from_utf8(&tbuf[..actual_tlen]).unwrap_or("");

    let mut lbuf = [0u8; 256];
    let llen = match paging::copy_cstr_from_user(&mut lbuf, linkpath_ptr) {
        Ok(n) => n, Err(()) => return -14,
    };
    let actual_llen = lbuf.iter().position(|&b| b == 0).unwrap_or(llen);
    let linkpath = core::str::from_utf8(&lbuf[..actual_llen]).unwrap_or("");

    if target.is_empty() || linkpath.is_empty() {
        return -2; // -ENOENT
    }
    let mut abuf = [0u8; 256];
    let r = may_write_parent(&Credential::for_files(), absolute_path(linkpath, &mut abuf)); // [T-189]
    if r != 0 { return r; }

    if vfs::es_ruta_fs(linkpath) {
        // [CICLO 51] contrato `SistemaDeFicheros`: EEXIST / ENOENT / ENOTDIR exactos
        match vfs::con_fs(linkpath, |fs| fs.enlace_simbolico(target, linkpath)) { Some(Ok(())) => 0, Some(Err(e)) => -e, None => -2 }
    } else {
        if vfs::create_symlink_universal(target, linkpath) {
            0
        } else {
            -17
        }
    }
}

pub(super) fn sys_link(oldpath_ptr: usize, newpath_ptr: usize) -> i64 {
    if !verify_user_string(oldpath_ptr, 256) || !verify_user_string(newpath_ptr, 256) {
        return -14; // -EFAULT
    }
    let mut old_buf = [0u8; 256];
    let mut new_buf = [0u8; 256];
    let old_path = match read_user_path(oldpath_ptr, &mut old_buf) {
        Some(s) => s,
        None => return -14,
    };
    let new_path = match read_user_path(newpath_ptr, &mut new_buf) {
        Some(s) => s,
        None => return -14,
    };
    if old_path.is_empty() || new_path.is_empty() {
        return -2; // -ENOENT
    }
    // [T-001] Enlaces duros por el contrato (ramfs y ext2). Ambas rutas deben
    // caer en el MISMO sistema montado: si no, EXDEV como en Linux.
    let same_one = vfs::mismo_sistema(old_path, new_path);
    if same_one == Some(false) { return -18; } // EXDEV
    // [T-189] Búsqueda hasta el origen y w y x en el padre del nuevo (después
    // de EXDEV, como Linux).
    let c = Credential::for_files();
    let r = may_walk_path(&c, old_path);
    if r != 0 { return r as i64; }
    let r = may_write_parent(&c, new_path);
    if r != 0 { return r as i64; }
    match vfs::con_fs(old_path, |fs| fs.enlazar(old_path, new_path)) {
        Some(Ok(())) => 0,
        Some(Err(e)) => -(e as i64),
        // FAT32 (/boot) y los sistemas virtuales no soportan enlaces duros:
        // EPERM, salvo que el origen no exista (ENOENT).
        None => if stat_path_internal(old_path).is_err() { -2 } else { -1 },
    }
}

pub(super) fn sys_unlinkat(dirfd: i32, path_ptr: usize, flags: i32) -> i32 {
    if dirfd != AT_FDCWD && (dirfd < 0 || dirfd as usize >= process::MAX_FDS) {
        return -9; // -EBADF
    }
    if (flags & !AT_REMOVEDIR) != 0 {
        return -22; // -EINVAL
    }
    match with_dirfd(dirfd, || if (flags & AT_REMOVEDIR) != 0 { sys_rmdir(path_ptr) } else { sys_unlink(path_ptr) }) { Ok(r) => r, Err(e) => e }
}

pub(super) fn sys_readlinkat(dirfd: i32, path_ptr: usize, buf_ptr: usize, bufsiz: usize) -> i64 {
    if dirfd != AT_FDCWD && (dirfd < 0 || dirfd as usize >= process::MAX_FDS) {
        return -9; // -EBADF
    }
    match with_dirfd(dirfd, || sys_readlink(path_ptr, buf_ptr, bufsiz)) { Ok(r) => r, Err(e) => e as i64 }
}

pub(super) fn sys_symlinkat(target_ptr: usize, newdirfd: i32, linkpath_ptr: usize) -> i32 {
    if newdirfd != AT_FDCWD && (newdirfd < 0 || newdirfd as usize >= process::MAX_FDS) {
        return -9; // -EBADF
    }
    match with_dirfd(newdirfd, || sys_symlink(target_ptr, linkpath_ptr)) { Ok(r) => r, Err(e) => e }
}

pub(super) fn sys_linkat(olddirfd: i32, oldpath_ptr: usize, newdirfd: i32, newpath_ptr: usize, flags: i32) -> i32 {
    if olddirfd != AT_FDCWD && (olddirfd < 0 || olddirfd as usize >= process::MAX_FDS) {
        return -9;
    }
    if newdirfd != AT_FDCWD && (newdirfd < 0 || newdirfd as usize >= process::MAX_FDS) {
        return -9;
    }
    if (flags & !(AT_SYMLINK_FOLLOW | AT_SYMLINK_NOFOLLOW)) != 0 {
        return -22; // -EINVAL
    }
    let proc = match process::current_process() {
        Some(p) => p,
        None => return -9,
    };
    if olddirfd >= 0 && process::fd_get(proc, olddirfd as usize).is_none() {
        return -9;
    }
    if newdirfd >= 0 && process::fd_get(proc, newdirfd as usize).is_none() {
        return -9;
    }
    sys_link(oldpath_ptr, newpath_ptr) as i32
}

pub(super) fn sys_renameat(olddirfd: i32, oldpath_ptr: usize, newdirfd: i32, newpath_ptr: usize) -> i32 {
    if olddirfd != AT_FDCWD && (olddirfd < 0 || olddirfd as usize >= process::MAX_FDS) {
        return -9;
    }
    if newdirfd != AT_FDCWD && (newdirfd < 0 || newdirfd as usize >= process::MAX_FDS) {
        return -9;
    }
    let proc = match process::current_process() {
        Some(p) => p,
        None => return -9,
    };
    if olddirfd >= 0 && process::fd_get(proc, olddirfd as usize).is_none() {
        return -9;
    }
    if newdirfd >= 0 && process::fd_get(proc, newdirfd as usize).is_none() {
        return -9;
    }
    sys_rename(oldpath_ptr, newpath_ptr)
}

pub(super) fn sys_renameat2(olddirfd: i32, oldpath_ptr: usize, newdirfd: i32, newpath_ptr: usize, flags: u32) -> i32 {
    if (flags & !(RENAME_NOREPLACE | RENAME_EXCHANGE | RENAME_WHITEOUT)) != 0 {
        return -22; // -EINVAL
    }
    if (flags & RENAME_NOREPLACE != 0) && (flags & RENAME_EXCHANGE != 0) {
        return -22; // -EINVAL
    }
    if (flags & RENAME_NOREPLACE) != 0 {
        // Verify newpath does not exist
        if !verify_user_string(newpath_ptr, 256) {
            return -14;
        }
        let mut path_buf = [0u8; 256];
        if let Some(newpath) = read_user_path(newpath_ptr, &mut path_buf) {
            if stat_path_internal(newpath).is_ok() {
                return -17; // -EEXIST
            }
        }
    }
    sys_renameat(olddirfd, oldpath_ptr, newdirfd, newpath_ptr)
}
