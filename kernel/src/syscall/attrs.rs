//! Atributos de ficheros: permisos, dueño, tiempos, acceso y truncado.
//!
//! Separado de `syscall/mod.rs` sin cambios en el código (T-076).

use super::*;

pub(super) fn sys_access(path_ptr: usize, mode: i32) -> i32 {
    acceso_ruta(path_ptr, mode, false, false)
}

/// [T-187] access(2) y faccessat(2) con la regla de Linux (`do_faccessat` e
/// `inode_permission`). Antes solo se miraba que la ruta existiera y se
/// devolvía 0 con cualquier modo (y /dev daba ENODEV).
/// - Los metadatos salen de `stat` (o `lstat` con AT_SYMLINK_NOFOLLOW), así
///   que vale para ramfs, ext2, la FAT de /boot, /dev y /proc.
/// - W_OK en un sistema de solo lectura da EROFS antes que los permisos, para
///   ficheros, directorios y enlaces.
/// - Con el uid real (o el de ficheros con AT_EACCESS), por `Credencial::permite`.
/// - [T-189] Y la búsqueda (x) en los directorios del camino.
fn acceso_ruta(path_ptr: usize, mode: i32, efectivas: bool, sin_seguir: bool) -> i32 {
    if (mode & !7) != 0 {
        return -22; // -EINVAL
    }
    if !verify_user_string(path_ptr, 256) {
        return -14; // -EFAULT
    }
    let mut path_buf = [0u8; 256];
    let path = match read_user_path(path_ptr, &mut path_buf) {
        Some(s) => s,
        None => return -14, // -EFAULT
    };
    if path.is_empty() {
        return -2; // -ENOENT
    }
    let c = Credencial::de(efectivas);
    let r = permiso_camino(&c, path);
    if r != 0 {
        return r;
    }
    let st = match if sin_seguir { lstat_path_internal(path) } else { stat_path_internal(path) } {
        Ok(st) => st,
        Err(e) => return if e < 0 { e } else { -2 },
    };
    if mode == 0 {
        return 0; // F_OK
    }
    let tipo = st.st_mode & 0o170000;
    if mode & 2 != 0 && matches!(tipo, 0o100000 | 0o040000 | 0o120000)
        && vfs::con_fs(path, |fs| fs.solo_lectura()) == Some(true)
    {
        return -30; // -EROFS
    }
    if c.permite(st.st_mode, st.st_uid, st.st_gid, mode as u32) { 0 } else { -13 } // -EACCES
}

pub(super) fn sys_ftruncate(fd: i32, length: i64) -> i64 {
    if length < 0 { return -22; } // -EINVAL
    if fd < 0 || fd as usize >= process::MAX_FDS {
        return -9; // -EBADF
    }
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
            let path = match core::str::from_utf8(&info.path[..info.path_len]) {
                Ok(s) => s,
                Err(_) => return -14,
            };
            // [CICLO 51] contrato `SistemaDeFicheros`
            match vfs::con_fs(path, |fs| fs.truncar(path, length as u64)) {
                Some(Ok(())) => { info.size = length as u64; 0 }
                Some(Err(e)) => -(e as i64),
                None => -2,
            }
        }
        _ => -22, // EINVAL: fd does not refer to a regular file
    }
}

pub(super) fn sys_truncate(path_ptr: usize, length: i64) -> i64 {
    if length < 0 { return -22; } // -EINVAL
    if !verify_user_string(path_ptr, 256) {
        return -14; // -EFAULT
    }
    let mut path_buf = [0u8; 256];
    let path = match read_user_path(path_ptr, &mut path_buf) {
        Some(s) => s,
        None => return -14,
    };
    if path.is_empty() { return -2; } // [T-180] -ENOENT con la ruta vacía, como Linux
    let r = permiso_fichero(&Credencial::ficheros(), path, 2); // [T-189] w en el fichero
    if r != 0 { return r as i64; }
    if vfs::es_ruta_fs(path) {
        // [CICLO 51] contrato `SistemaDeFicheros`
        return match vfs::con_fs(path, |fs| fs.truncar(path, length as u64)) { Some(Ok(())) => 0, Some(Err(e)) => -(e as i64), None => -2 };
    }

    // [T-001] Sin raiz montada bajo el contrato no hay sistema de ficheros
    // que sirva esta ruta: ENODEV explicito (la FAT de rescate fue podada).
    sin_raiz(path);
    -19
}

pub(super) fn sys_chmod(path_ptr: usize, mode: u32) -> i64 {
    if !verify_user_string(path_ptr, 256) {
        return -14; // -EFAULT
    }
    let mut path_buf = [0u8; 256];
    let path = match read_user_path(path_ptr, &mut path_buf) {
        Some(s) => s,
        None => return -14,
    };
    if path.is_empty() { return -2; } // [T-180] -ENOENT con la ruta vacía, como Linux

    // [L3c] todo montaje bajo el contrato (raiz ext2 persiste el modo; /boot
    // devuelve EROFS); antes solo ramfs y la raiz ext2 "aceptaba" sin hacer nada.
    if vfs::es_ruta_fs(path) {
        let cur_euid = process::current_euid();
        let cur_fsuid = process::current_fsuid(); // [2.1.1] privilegio por euid; propiedad por fsuid, como Linux
        let res = match vfs::meta_fs(path) {
            Some((_m, uid, ..)) if cur_euid != 0 && cur_fsuid != uid => Err(-1), // -EPERM
            Some(_) => vfs::chmod_fs(path, mode),
            None => Err(-2), // -ENOENT
        };
        return match res {
            Ok(()) => 0,
            Err(e) => e as i64,
        };
    }

    // In FAT32/VFS fallback
    0
}

pub(super) fn sys_fchmod(fd: i32, mode: u32) -> i64 {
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
        process::FdType::FsFile(info) => {
            let path_str = match core::str::from_utf8(&info.path[..info.path_len]) {
                Ok(s) => s,
                Err(_) => return -22,
            };
            let cur_euid = process::current_euid();
            let cur_fsuid = process::current_fsuid(); // [2.1.1] privilegio por euid; propiedad por fsuid, como Linux
            let res = match vfs::meta_fs(path_str) {
                Some((_m, uid, ..)) if cur_euid != 0 && cur_fsuid != uid => Err(-1), // -EPERM
                Some(_) => vfs::chmod_fs(path_str, mode),
                None => Err(-2), // -ENOENT
            };
            match res {
                Ok(()) => 0,
                Err(e) => e as i64,
            }
        }
        _ => 0,
    }
}

pub(super) fn sys_chown(path_ptr: usize, owner: u32, group: u32) -> i64 {
    if !verify_user_string(path_ptr, 256) {
        return -14; // -EFAULT
    }
    let mut path_buf = [0u8; 256];
    let path = match read_user_path(path_ptr, &mut path_buf) {
        Some(s) => s,
        None => return -14,
    };
    chown_en_ruta(path, owner, group)
}

/// [T-001] Regla POSIX (como Linux sin CAP_CHOWN): root puede todo; el
/// propietario solo puede "cambiar" el uid a si mismo y el gid a uno de sus
/// grupos. [T-172] La comparten chown y fchown (antes fchown negaba al dueño
/// y, con root, solo tocaba ramfs); el grupo vale también si es suplementario.
fn chown_en_ruta(path: &str, owner: u32, group: u32) -> i64 {
    let cur_euid = process::current_euid();
    let cur_fsuid = process::current_fsuid(); // [2.1.1] privilegio por euid; propiedad por fsuid, como Linux
    if cur_euid != 0 {
        let m = match vfs::con_fs(path, |fs| fs.metadatos(path)) {
            Some(Ok(m)) => m,
            Some(Err(e)) => return -(e as i64),
            // [T-172] devfs y /proc: sus nodos son de root; al que no es el
            // dueño, EPERM (como Linux) antes que EROFS.
            None => return match stat_path_internal(path) {
                Err(_) => -2,
                Ok(st) if st.st_uid != cur_fsuid => -1,
                Ok(_) => -30,
            },
        };
        if m.uid != cur_fsuid { return -1; } // -EPERM: no es el dueño
        if owner != u32::MAX && owner != m.uid { return -1; }
        if group != u32::MAX && group != m.gid && !process::in_current_group(group) { return -1; }
    }

    // [T-001] Por el contrato: ramfs y ext2. Nada de "0 sin hacer nada".
    match vfs::con_fs(path, |fs| fs.cambiar_propietario(path, owner, group)) {
        Some(Ok(())) => 0,
        Some(Err(e)) => -(e as i64),
        None => if stat_path_internal(path).is_err() { -2 } else { -30 }, // EROFS: /boot FAT, devfs
    }
}

pub(super) fn sys_fchown(fd: i32, owner: u32, group: u32) -> i64 {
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
        // Sin inodo con dueño guardado: sin root, EPERM (como antes); con root, EINVAL.
        process::FdType::PipeRead(_) | process::FdType::PipeWrite(_) | process::FdType::Socket(_) | process::FdType::SocketPairEnd { .. } | process::FdType::EventFd(_) | process::FdType::Epoll(_) => {
            if process::current_euid() != 0 { -1 } else { -22 } // -EPERM / -EINVAL
        }
        process::FdType::FsFile(info) => {
            // [T-172] La misma regla que chown sobre la ruta del fd, por el
            // contrato (ramfs y ext2). Antes: sin root, EPERM siempre (Linux
            // deja al dueño pasar el grupo a uno suyo) y, con root, solo ramfs.
            let mut ruta = [0u8; 256];
            let n = info.path_len.min(255);
            ruta[..n].copy_from_slice(&info.path[..n]);
            match core::str::from_utf8(&ruta[..n]) {
                Ok(p) => chown_en_ruta(p, owner, group),
                Err(_) => -22,
            }
        }
        // Consola y dispositivos sin inodo propio: son de root; el resto, EPERM.
        _ => if process::current_euid() == 0 { 0 } else { -1 },
    }
}

pub(super) fn sys_fchmodat(dirfd: i32, path_ptr: usize, mode: u32, flags: i32) -> i32 {
    if dirfd != AT_FDCWD && (dirfd < 0 || dirfd as usize >= process::MAX_FDS) {
        return -9;
    }
    if (flags & !AT_SYMLINK_NOFOLLOW) != 0 {
        return -22;
    }
    match con_dirfd(dirfd, || sys_chmod(path_ptr, mode) as i32) { Ok(r) => r, Err(e) => e }
}

/// fchmodat2 (Linux 6.6): como fchmodat, más AT_EMPTY_PATH (= fchmod(dirfd)).
/// Con AT_SYMLINK_NOFOLLOW sobre un enlace simbólico Linux devuelve EOPNOTSUPP
/// (los enlaces no tienen modo propio); sobre el resto equivale a chmod.
pub(super) fn sys_fchmodat2(dirfd: i32, path_ptr: usize, mode: u32, flags: i32) -> i32 {
    if (flags & !(AT_SYMLINK_NOFOLLOW | AT_EMPTY_PATH)) != 0 { return -22; }
    if (flags & AT_EMPTY_PATH) != 0 && path_ptr != 0 {
        let mut b = [0u8; 1];
        if paging::copy_from_user(&mut b, path_ptr, 1).is_ok() && b[0] == 0 {
            if dirfd == AT_FDCWD { return -22; }
            return sys_fchmod(dirfd, mode) as i32;
        }
    }
    if (flags & AT_SYMLINK_NOFOLLOW) != 0 {
        let mut pb = [0u8; 256];
        let es_enlace = match con_dirfd(dirfd, || {
            match read_user_path(path_ptr, &mut pb) {
                Some(p) => matches!(lstat_path_internal(p), Ok(st) if (st.st_mode & 0o170000) == 0o120000) as i32,
                None => 0,
            }
        }) { Ok(r) => r == 1, Err(_) => false };
        if es_enlace { return -95; } // -EOPNOTSUPP
    }
    sys_fchmodat(dirfd, path_ptr, mode, 0)
}

pub(super) fn sys_fchownat(dirfd: i32, path_ptr: usize, owner: u32, group: u32, flags: i32) -> i32 {
    if dirfd != AT_FDCWD && (dirfd < 0 || dirfd as usize >= process::MAX_FDS) {
        return -9;
    }
    if (flags & !AT_SYMLINK_NOFOLLOW) != 0 {
        return -22;
    }
    match con_dirfd(dirfd, || sys_chown(path_ptr, owner, group) as i32) { Ok(r) => r, Err(e) => e }
}

pub(super) fn sys_faccessat(dirfd: i32, path_ptr: usize, mode: i32, flags: i32) -> i32 {
    if dirfd != AT_FDCWD && (dirfd < 0 || dirfd as usize >= process::MAX_FDS) {
        return -9;
    }
    if (flags & !(AT_EACCESS | AT_SYMLINK_NOFOLLOW)) != 0 {
        return -22;
    }
    // [T-187] AT_EACCESS: con el uid efectivo; AT_SYMLINK_NOFOLLOW: el propio enlace.
    let efectivas = flags & AT_EACCESS != 0;
    let sin_seguir = flags & AT_SYMLINK_NOFOLLOW != 0;
    match con_dirfd(dirfd, || acceso_ruta(path_ptr, mode, efectivas, sin_seguir)) { Ok(r) => r, Err(e) => e }
}

/// [T-172] Valores especiales de `tv_nsec` en utimensat (Linux).
const UTIME_NOW: i64 = (1 << 30) - 1;
const UTIME_OMIT: i64 = (1 << 30) - 2;

/// [T-172] Lo que pide una llamada de fechas: `None` = las dos a la hora
/// actual (tiempos NULL o los dos UTIME_NOW); si no, cada fecha es
/// `Some(segundos)`, `Some(ahora)` con UTIME_NOW o `None` con UTIME_OMIT, y
/// `explicitos` dice que es un cambio explícito (ATTR_TIMES_SET de Linux).
struct PeticionTiempos {
    atime: Option<u64>,
    mtime: Option<u64>,
    explicitos: bool,
}

fn ahora_segundos() -> u64 {
    crate::time::rtc::now_epoch().max(0) as u64
}

/// [T-172] Traduce los dos `timespec` de utimensat. Err(-EINVAL) si un
/// `tv_nsec` no es válido ni especial, o un segundo es negativo (los
/// sistemas guardan segundos sin signo de 32 bits; el resto lo dice el FS).
fn peticion_de_timespec(t: Option<[(i64, i64); 2]>) -> Result<PeticionTiempos, i32> {
    let ahora = ahora_segundos();
    let v = match t {
        None => return Ok(PeticionTiempos { atime: Some(ahora), mtime: Some(ahora), explicitos: false }),
        Some(v) => v,
    };
    for &(sec, ns) in &v {
        if ns != UTIME_NOW && ns != UTIME_OMIT && !(0..1_000_000_000).contains(&ns) { return Err(-22); }
        if ns != UTIME_NOW && ns != UTIME_OMIT && sec < 0 { return Err(-22); }
    }
    if v[0].1 == UTIME_NOW && v[1].1 == UTIME_NOW {
        return Ok(PeticionTiempos { atime: Some(ahora), mtime: Some(ahora), explicitos: false });
    }
    let uno = |(sec, ns): (i64, i64)| match ns { UTIME_OMIT => None, UTIME_NOW => Some(ahora), _ => Some(sec as u64) };
    Ok(PeticionTiempos { atime: uno(v[0]), mtime: uno(v[1]), explicitos: true })
}

/// [T-172] Fija las fechas de `path` con la regla de Linux (`vfs_utimes` y
/// `setattr_prepare`): un cambio explícito exige ser el dueño (fsuid) o root,
/// si no EPERM; poner las dos a la hora actual vale también con permiso de
/// escritura, si no EACCES. ctime pasa a la hora actual. Antes utimensat y
/// utimes solo validaban los argumentos y devolvían 0 sin cambiar nada.
fn fijar_tiempos_ruta(path: &str, p: &PeticionTiempos, seguir: bool) -> i32 {
    if path.is_empty() { return -2; } // -ENOENT
    let m = match vfs::con_fs(path, |fs| if seguir { fs.metadatos(path) } else { fs.metadatos_sin_seguir(path) }) {
        Some(Ok(m)) => m,
        Some(Err(e)) => return -e,
        // devfs y /proc no guardan fechas: EROFS (como un montaje de solo lectura).
        None => return if stat_path_internal(path).is_err() { -2 } else { -30 },
    };
    if process::current_euid() != 0 {
        let fsuid = process::current_fsuid();
        if m.uid != fsuid {
            if p.explicitos { return -1; } // -EPERM
            let w = if process::in_current_group(m.gid) { m.modo & 0o020 } else { m.modo & 0o002 };
            if w == 0 { return -13; } // -EACCES
        }
    }
    match vfs::con_fs(path, |fs| fs.fijar_tiempos(path, p.atime, p.mtime, seguir)) {
        Some(Ok(())) => 0,
        Some(Err(e)) => -e,
        None => -30,
    }
}

pub(super) fn sys_utimensat(dirfd: i32, path_ptr: usize, times_ptr: usize, flags: i32) -> i32 {
    if dirfd != AT_FDCWD && (dirfd < 0 || dirfd as usize >= process::MAX_FDS) {
        return -9;
    }
    if (flags & !AT_SYMLINK_NOFOLLOW) != 0 {
        return -22;
    }
    let proc = match process::current_process() {
        Some(p) => p,
        None => return -9,
    };
    if dirfd >= 0 && process::fd_get(proc, dirfd as usize).is_none() {
        return -9;
    }
    let mut t: Option<[(i64, i64); 2]> = None;
    if times_ptr != 0 {
        if !verify_user_buffer(times_ptr, 32) {
            return -14;
        }
        let mut b = [0u8; 32];
        if paging::copy_from_user(&mut b, times_ptr, 32).is_err() {
            return -14;
        }
        let rd = |o: usize| i64::from_ne_bytes(b[o..o + 8].try_into().unwrap_or_default());
        t = Some([(rd(0), rd(8)), (rd(16), rd(24))]);
        // Linux: «nada que hacer; ni siquiera se mira la ruta».
        if rd(8) == UTIME_OMIT && rd(24) == UTIME_OMIT { return 0; }
    }
    let peticion = match peticion_de_timespec(t) {
        Ok(p) => p,
        Err(e) => return e,
    };
    let seguir = flags & AT_SYMLINK_NOFOLLOW == 0;
    // utimensat(fd, NULL, ...) opera sobre el propio fd (futimens)
    if path_ptr == 0 {
        if dirfd < 0 { return -14; }
        if !seguir { return -22; }
        let (ruta, n) = match process::fd_get(proc, dirfd as usize).map(|e| match &e.fd_type {
            process::FdType::FsFile(info) => Some((info.path, info.path_len.min(255))),
            _ => None,
        }) {
            Some(Some(v)) => v,
            // Tuberías, sockets y demás no guardan fechas en Portix (fstat da 0).
            _ => return 0,
        };
        return match core::str::from_utf8(&ruta[..n]) {
            Ok(p) => fijar_tiempos_ruta(p, &peticion, true),
            Err(_) => -22,
        };
    }
    let r = con_dirfd(dirfd, || {
        let mut buf = [0u8; 256];
        match read_user_path(path_ptr, &mut buf) {
            Some(p) => fijar_tiempos_ruta(p, &peticion, seguir),
            None => -14,
        }
    });
    match r { Ok(v) => v, Err(e) => e }
}

pub(super) fn sys_faccessat2(dirfd: i32, path_ptr: usize, mode: i32, flags: i32) -> i32 {
    sys_faccessat(dirfd, path_ptr, mode, flags)
}

pub(super) fn sys_lchown(path_ptr: usize, _owner: u32, _group: u32) -> i32 {
    if path_ptr == 0 || !verify_user_string(path_ptr, 256) {
        return -14; // -EFAULT
    }
    let mut buf = [0u8; 256];
    let path_str = match read_user_path(path_ptr, &mut buf) {
        Some(s) => s,
        None => return -14,
    };
    if !path_exists_check(path_str) {
        return -2; // -ENOENT
    }
    // [T-001] Si la ruta es un enlace simbolico, cambiar el dueño del propio
    // enlace no esta soportado: EOPNOTSUPP (nunca un 0 sin efecto). Si no,
    // es chown(2).
    if let Some(Ok(m)) = vfs::con_fs(path_str, |fs| fs.metadatos(path_str)) { if m.es_enlace() { return -95; } }
    sys_chown(path_ptr, _owner, _group) as i32
}

pub(super) fn sys_utimes(path_ptr: usize, times_ptr: usize) -> i32 {
    if path_ptr == 0 || !verify_user_string(path_ptr, 256) {
        return -14; // -EFAULT
    }
    let mut buf = [0u8; 256];
    let path_str = match read_user_path(path_ptr, &mut buf) {
        Some(s) => s,
        None => return -14,
    };
    // [T-172] utimes(2) son dos `timeval` (segundos, microsegundos) sin
    // valores especiales; NULL, la hora actual. Hace el cambio con la regla
    // de utimensat (antes solo validaba y devolvía 0).
    let mut t: Option<[(i64, i64); 2]> = None;
    if times_ptr != 0 {
        if !verify_user_buffer(times_ptr, 32) {
            return -14; // -EFAULT
        }
        let mut tv_buf = [0u8; 32];
        if paging::copy_from_user(&mut tv_buf, times_ptr, 32).is_err() {
            return -14;
        }
        let rd = |o: usize| i64::from_ne_bytes(tv_buf[o..o + 8].try_into().unwrap_or_default());
        let (sec1, usec1, sec2, usec2) = (rd(0), rd(8), rd(16), rd(24));
        if usec1 < 0 || usec1 >= 1_000_000 || usec2 < 0 || usec2 >= 1_000_000 {
            return -22; // -EINVAL
        }
        t = Some([(sec1, usec1 * 1000), (sec2, usec2 * 1000)]);
    }
    let peticion = match peticion_de_timespec(t) {
        Ok(p) => p,
        Err(e) => return e,
    };
    fijar_tiempos_ruta(path_str, &peticion, true)
}

// ── Syscalls 331 - 345: Modern POSIX Primitives & Process Virtualization ─────
