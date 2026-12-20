//! Sistemas de ficheros montados: `statfs`, `statvfs`, `statmount`, `listmount`, `mount` y `umount2`.
//!
//! Separado de `syscall/mod.rs` sin cambios en el código (T-076).

use super::*;

/// [T-021] Rellena `statvfs` con la geometría del sistema que sirve `ruta`.
/// Las cifras anteriores (16384 bloques, 12288 libres) eran constantes y podían
/// autorizar una instalación sobre un ext2 ya lleno. procfs no almacena paquetes:
/// conserva su tamaño de bloque y declara capacidad desconocida con ceros.
fn statvfs_desde_fs(ruta: &str, buf_ptr: usize) -> i32 {
    if buf_ptr == 0 || !verify_user_buffer(buf_ptr, core::mem::size_of::<Statvfs>()) {
        return -14; // -EFAULT
    }
    let (libres, totales, bloque) = if crate::drivers::storage::procfs::is_procfs_path(ruta) {
        (0, 0, 4096)
    } else {
        let Some(valores) = vfs::con_fs(ruta, |fs| fs.espacio()) else { return -2; };
        valores
    };
    let bloque = bloque as u64;
    let st = Statvfs {
        f_bsize: bloque,
        f_frsize: bloque,
        f_blocks: totales,
        f_bfree: libres,
        f_bavail: libres,
        // El contrato actual no expone inodos; cero significa desconocido, no
        // una cantidad inventada como los antiguos 1024/1000.
        f_files: 0,
        f_ffree: 0,
        f_favail: 0,
        f_fsid: 0x505458, // 'PTX'
        f_flag: 0,
        f_namemax: 255,
    };
    let st_bytes = crate::mem::plain::as_bytes(&st);
    if paging::copy_to_user(buf_ptr, st_bytes).is_err() { return -14; }
    0
}

pub(super) fn sys_statvfs(path_ptr: usize, buf_ptr: usize) -> i32 {
    if buf_ptr == 0 || !verify_user_buffer(buf_ptr, core::mem::size_of::<Statvfs>()) {
        return -14; // -EFAULT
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
    let actual_len = if raw_rel.is_empty() { 0 } else { resolver_con_cwd(&raw_rel, &mut path_buf) };
    let path = core::str::from_utf8(&path_buf[..actual_len]).unwrap_or("");

    let exists = if path == "/" || path == "." {
        true
    } else if crate::drivers::storage::procfs::is_procfs_path(path) {
        crate::drivers::storage::procfs::resolve_proc_path(path).is_some()
    } else if vfs::es_ruta_fs(path) {
        vfs::meta_fs(path).is_some()
    } else {
        false
    };
    if !exists { return -2; } // -ENOENT
    statvfs_desde_fs(path, buf_ptr)
}

pub(super) fn sys_fstatvfs(fd: i32, buf: usize) -> i64 {
    if fd < 0 || fd as usize >= process::MAX_FDS { return -9; } // -EBADF
    let proc = match process::current_process() {
        Some(p) => p,
        None => return -9,
    };
    if process::fd_get(proc, fd as usize).is_none() {
        return -9; // -EBADF
    }
    if !verify_user_buffer(buf, core::mem::size_of::<Statvfs>()) {
        return -14; // -EFAULT
    }
    // Igual que statfs(2): un fichero hereda la geometría de su propio montaje;
    // descriptores sin ruta de fichero conservan la raíz como referencia.
    match process::fd_get(proc, fd as usize).map(|e| e.fd_type) {
        Some(process::FdType::FsFile(info)) => {
            let Ok(ruta) = core::str::from_utf8(&info.path[..info.path_len]) else { return -22; };
            statvfs_desde_fs(ruta, buf) as i64
        }
        Some(_) => statvfs_desde_fs("/", buf) as i64,
        None => -9,
    }
}

/// Número mágico de `f_type` (statfs) y `fs_type` (statmount) para un tipo de
/// sistema de ficheros: una sola tabla para que los dos digan lo mismo.
fn magia_fs(tipo: &str) -> i64 {
    match tipo {
        t if t.starts_with("ext2") || t.starts_with("ext") => 0xEF53,
        t if t.starts_with("fat") || t.starts_with("vfat") => 0x4d44,
        t if t.starts_with("ramfs") || t.starts_with("tmpfs") || t == "devtmpfs" => 0x01021994,
        t if t.starts_with("proc") => 0x9fa0,
        _ => 0x50455254,
    }
}

/// [T-004] `struct statfs` de Linux x86-64 (120 bytes) rellenada con los datos
/// reales del sistema de ficheros que sirve `ruta` (`espacio()` y `tipo()`).
fn statfs_linux(ruta: &str, buf_ptr: usize) -> i64 {
    if !verify_user_buffer(buf_ptr, 120) { return -14; }
    let Some((libres, totales, bloque, tipo)) = crate::drivers::storage::vfs::con_fs(ruta, |fs| { let (l, t, b) = fs.espacio(); (l, t, b, fs.tipo()) }) else { return -2; };
    let f_type = magia_fs(tipo);
    let mut b = [0u8; 120];
    let mut w = |o: usize, v: u64| b[o..o + 8].copy_from_slice(&v.to_le_bytes());
    w(0, f_type as u64); w(8, bloque as u64); w(16, totales); w(24, libres); w(32, libres);
    w(40, 0); w(48, 0); // f_files/f_ffree: el contrato no los expone (0 = desconocido)
    w(56, 42); // f_fsid
    w(64, 255); w(72, bloque as u64); w(80, 0);
    if paging::copy_to_user(buf_ptr, &b).is_err() { return -14; }
    0
}

pub(super) fn sys_statfs_linux(path_ptr: usize, buf_ptr: usize) -> i64 {
    let mut pb = [0u8; 256];
    let Some(ruta) = read_user_path(path_ptr, &mut pb) else { return -14 };
    if ruta != "/" && crate::drivers::storage::vfs::meta_fs(ruta).is_none() && !crate::drivers::storage::vfs::es_dir_fs(ruta) { return -2; }
    statfs_linux(ruta, buf_ptr)
}

pub(super) fn sys_fstatfs_linux(fd: i32, buf_ptr: usize) -> i64 {
    if fd < 0 || fd as usize >= process::MAX_FDS { return -9; }
    let Some(proc) = process::current_process() else { return -9 };
    match process::fd_get(proc, fd as usize).map(|e| e.fd_type) {
        Some(process::FdType::FsFile(info)) => {
            let Ok(ruta) = core::str::from_utf8(&info.path[..info.path_len]) else { return -22 };
            statfs_linux(ruta, buf_ptr)
        }
        Some(_) => statfs_linux("/", buf_ptr),
        None => -9,
    }
}

pub(super) fn sys_fstatfs(fd: i32, buf_ptr: usize) -> i64 {
    if fd < 0 || fd as usize >= process::MAX_FDS {
        return -9; // -EBADF
    }
    let proc = match process::current_process() {
        Some(p) => p,
        None => return -9,
    };
    if process::fd_get(proc, fd as usize).is_none() {
        return -9;
    }
    sys_fstatvfs(fd, buf_ptr)
}

/// [T-103] statmount nativa con datos reales de la tabla de montajes (antes,
/// un montaje inventado). `req.mnt_id` es el id estable del montaje
/// (`vfs::montajes_con_id`). Rellena id, padre y tipo (el mismo número que
/// `statfs` sobre su punto); `mnt_root`/`mnt_point` quedan a 0 y fuera de
/// `mask`, que dice qué campos son válidos.
const STATMOUNT_ID: u64 = 0x1;
const STATMOUNT_PADRE: u64 = 0x2;
const STATMOUNT_TIPO: u64 = 0x4;
pub(super) fn sys_statmount(req_ptr: usize, buf_ptr: usize, bufsize: usize, flags: u64) -> i64 {
    let req_len = core::mem::size_of::<MntIdReq>();
    if req_ptr == 0 || !verify_user_buffer(req_ptr, req_len) {
        return -14;
    }
    let sm_size = core::mem::size_of::<Statmount>();
    if buf_ptr == 0 || !verify_user_buffer(buf_ptr, bufsize) {
        return -14;
    }
    if bufsize < sm_size {
        return -22;
    }
    if flags != 0 {
        return -22;
    }
    let mut rb = [0u8; core::mem::size_of::<MntIdReq>()];
    if paging::copy_from_user(&mut rb, req_ptr, req_len).is_err() {
        return -14;
    }
    let mnt_id = u64::from_ne_bytes(rb[8..16].try_into().unwrap_or_default());
    let Some((id, padre, _punto, nombre)) = crate::drivers::storage::vfs::montajes_con_id()
        .into_iter().find(|(i, _, _, _)| *i == mnt_id) else {
        return -2; // -ENOENT
    };
    // [T-158] El tipo sale de la tabla de montajes (la misma que `mountinfo`):
    // `/proc` y `/dev` no tienen un `SistemaDeFicheros` detrás.
    let tipo = magia_fs(nombre);
    let sm = Statmount {
        size: sm_size as u32,
        mnt_id: id,
        mnt_parent_id: padre,
        fs_type: tipo as u64,
        mnt_root: 0,
        mnt_point: 0,
        mask: STATMOUNT_ID | STATMOUNT_PADRE | STATMOUNT_TIPO,
        _pad0: 0,
    };
    if paging::copy_to_user(buf_ptr, crate::mem::plain::as_bytes(&sm)).is_err() {
        return -14;
    }
    0
}

/// [T-103] listmount nativa con la tabla real (antes, los ids fijos [1, 2]).
/// `req.mnt_id` = 0 lista todos los montajes; otro valor, los hijos de ese
/// montaje (-ENOENT si no existe). `req.param` = último id ya visto (0 para
/// empezar): devuelve los ids mayores, en orden, hasta `nr_mnt_ids`.
pub(super) fn sys_listmount(req_ptr: usize, mnt_ids_ptr: usize, nr_mnt_ids: usize, flags: u64) -> i64 {
    if mnt_ids_ptr == 0 || nr_mnt_ids == 0 {
        return -14;
    }
    let Some(bytes) = nr_mnt_ids.checked_mul(8) else { return -22; };
    if !verify_user_buffer(mnt_ids_ptr, bytes) {
        return -14;
    }
    if flags != 0 {
        return -22;
    }
    let req_len = core::mem::size_of::<MntIdReq>();
    if req_ptr == 0 || !verify_user_buffer(req_ptr, req_len) {
        return -14;
    }
    let mut rb = [0u8; core::mem::size_of::<MntIdReq>()];
    if paging::copy_from_user(&mut rb, req_ptr, req_len).is_err() {
        return -14;
    }
    let padre = u64::from_ne_bytes(rb[8..16].try_into().unwrap_or_default());
    let desde = u64::from_ne_bytes(rb[16..24].try_into().unwrap_or_default());
    let montajes = crate::drivers::storage::vfs::montajes_con_id();
    if padre != 0 && !montajes.iter().any(|(i, _, _, _)| *i == padre) {
        return -2; // -ENOENT
    }
    let ids: alloc::vec::Vec<u64> = montajes.iter()
        .filter(|(i, p, _, _)| *i > desde && (padre == 0 || (*p == padre && *i != padre)))
        .map(|(i, _, _, _)| *i)
        .take(nr_mnt_ids)
        .collect();
    let mut out = alloc::vec::Vec::with_capacity(ids.len() * 8);
    for i in &ids { out.extend_from_slice(&i.to_ne_bytes()); }
    if paging::copy_to_user(mnt_ids_ptr, &out).is_err() {
        return -14;
    }
    ids.len() as i64
}

/// [T-161, RFC-0025] mount(2) con el orden de Linux: primero se copian los
/// argumentos (EFAULT) y se mira la ruta (ENOENT); despues, sin root, EPERM
/// sin tocar nada (`may_mount`); con root, sin tipo EINVAL y un tipo que no
/// existe ENODEV (`get_fs_type`). [T-090] Monta de verdad el dispositivo
/// pedido: `montaje.rs`.
pub(super) fn sys_mount(dev_name_ptr: usize, dir_name_ptr: usize, type_ptr: usize, flags: u64, data_ptr: usize) -> i32 {
    montaje::sys_mount(dev_name_ptr, dir_name_ptr, type_ptr, flags, data_ptr)
}

pub(super) fn sys_umount2(target_ptr: usize, flags: i32) -> i32 {
    montaje::sys_umount2(target_ptr, flags)
}
