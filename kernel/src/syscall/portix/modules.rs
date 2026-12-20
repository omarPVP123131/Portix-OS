//! Módulos cargables del núcleo (LKM): cargar, quitar y consultar.
//!
//! Separado de `syscall/mod.rs` sin cambios en el código (T-076).

use super::*;

// ── SYS_INIT_MODULE ──────────────────────────────────────────────────────
//
// [2.2.0] Carga de módulos con las reglas de Linux (kernel/module/main.c):
//   * sin CAP_SYS_MODULE (en Portix, euid != 0) -> -EPERM ANTES de mirar nada
//     más. Antes cualquier proceso podía meter código en el Ring 0;
//   * imagen menor que una cabecera ELF -> -ENOEXEC; puntero ilegible -> -EFAULT;
//     ELF no válido -> -ENOEXEC; símbolo sin resolver -> -ENOENT; sin memoria ->
//     -ENOMEM; nombre ya cargado -> -EEXIST; el init devuelve < 0 -> ese valor.
//     Antes todo fallo era un -1 genérico (que además se leía como EPERM).
// En la ABI nativa de Portix el tercer argumento es el NOMBRE del módulo (Linux
// lo usa para los parámetros; los módulos de Portix no tienen `.modinfo`).

/// Tope de imagen (Linux no tiene; aquí es memoria del núcleo sin paginar).
const LKM_TAM_MAX: usize = 16 * 1024 * 1024;

fn puede_cargar_modulos() -> bool { process::current_euid() == 0 }

fn errno_lkm(e: &str) -> i64 {
    match e {
        "Out of memory allocating module space" => -12,          // ENOMEM
        "Unresolved external symbol" => -2,                       // ENOENT (Unknown symbol)
        "Module already loaded" => -17,                           // EEXIST
        "init_module failed" => {
            let r = crate::lkm::ULTIMO_RET_INIT.load(core::sync::atomic::Ordering::Relaxed);
            if r < 0 { r as i64 } else { -22 }
        }
        _ => -8,                                                  // ENOEXEC: ELF no válido
    }
}

fn cargar_modulo(img: &[u8], nombre: Option<&str>) -> i64 {
    match crate::lkm::load_module(img, nombre) {
        Ok(_) => 0,
        Err(e) => {
            serial::write_str("[SYSCALL] carga de modulo fallida: ");
            serial::write_str(e);
            serial::write_str("\n");
            errno_lkm(e)
        }
    }
}

pub(in crate::syscall) fn sys_init_module(img_ptr: usize, len: usize, param_ptr: usize) -> i64 {
    if !puede_cargar_modulos() { return -1; }                      // EPERM
    if len < core::mem::size_of::<crate::lkm::Elf64Ehdr>() { return -8; } // ENOEXEC
    if !verify_user_buffer(img_ptr, len) { return -14; }
    if len > LKM_TAM_MAX { return -12; }
    let mut kbuf = alloc::vec![0u8; len];
    if paging::copy_from_user(&mut kbuf, img_ptr, len).is_err() {
        return -14;
    }

    let mut name_buf = [0u8; 64];
    let mut mod_name_opt = None;
    if param_ptr != 0 && verify_user_string(param_ptr, 64) {
        if let Ok(n) = paging::copy_from_user(&mut name_buf, param_ptr, 64) {
            let act_len = name_buf.iter().position(|&b| b == 0).unwrap_or(n);
            if let Ok(s) = core::str::from_utf8(&name_buf[..act_len]) {
                if !s.is_empty() {
                    mod_name_opt = Some(s);
                }
            }
        }
    }

    cargar_modulo(&kbuf, mod_name_opt)
}

// ── SYS_DELETE_MODULE ────────────────────────────────────────────────────

pub(in crate::syscall) fn sys_delete_module(name_ptr: usize, _flags: u32) -> i64 {
    // [2.2.0] Linux: sin CAP_SYS_MODULE -> -EPERM antes de leer el nombre.
    if !puede_cargar_modulos() { return -1; }
    if !verify_user_string(name_ptr, 64) {
        return -14;
    }
    let mut name_buf = [0u8; 64];
    let n = match paging::copy_from_user(&mut name_buf, name_ptr, 64) {
        Ok(n) => n,
        Err(_) => return -14,
    };
    let act_len = name_buf.iter().position(|&b| b == 0).unwrap_or(n);
    let Ok(mod_name) = core::str::from_utf8(&name_buf[..act_len]) else {
        return -14;
    };

    match crate::lkm::unload_module(mod_name) {
        Ok(_) => 0,
        Err(e) => {
            serial::write_str("[SYSCALL] sys_delete_module error: ");
            serial::write_str(e);
            serial::write_str("\n");
            -2 // -ENOENT: modulo no cargado
        }
    }
}

// ── SYS_QUERY_MODULE ─────────────────────────────────────────────────────

pub(in crate::syscall) fn sys_query_module(buf_ptr: usize, buf_len: usize) -> i64 {
    if !verify_user_buffer(buf_ptr, buf_len) || buf_len == 0 {
        return -14;
    }
    let text = crate::lkm::list_modules_text();
    let bytes = text.as_bytes();
    let to_copy = bytes.len().min(buf_len);
    if paging::copy_to_user(buf_ptr, &bytes[..to_copy]).is_err() {
        return -14;
    }
    to_copy as i64
}

/// [2.2.0] `finit_module` real: lee el módulo del descriptor y lo carga con el
/// mismo cargador que `init_module` (antes devolvía siempre -ENOEXEC). Orden de
/// comprobaciones de Linux: permiso (-EPERM), flags fuera de
/// IGNORE_MODVERSIONS|IGNORE_VERMAGIC|COMPRESSED_FILE (-EINVAL), fd no válido o
/// no abierto para leer (-EBADF), no es un fichero regular (-EINVAL), fichero
/// comprimido (-EOPNOTSUPP: Portix no descomprime), cabecera ELF (-ENOEXEC),
/// `uargs` ilegible (-EFAULT) y después lo mismo que `init_module`.
/// `uargs` es, como en `init_module` de Portix, el nombre; vacío = el nombre del
/// fichero sin `.ko`.
pub(in crate::syscall) fn sys_finit_module(fd: i32, uargs_ptr: usize, flags: i32) -> i32 {
    if !puede_cargar_modulos() { return -1; }                      // EPERM
    if (flags & !0x07) != 0 { return -22; }
    if fd < 0 || fd as usize >= process::MAX_FDS { return -9; }
    let proc = match process::current_process() { Some(p) => p, None => return -9 };
    let (ruta, ruta_len) = match process::fd_get(proc, fd as usize) {
        None => return -9,
        Some(e) => match &e.fd_type {
            process::FdType::FsFile(info) => {
                if info.flags & 3 == 1 { return -9; }              // O_WRONLY: sin FMODE_READ
                (info.path, info.path_len)
            }
            _ => return -22,                                       // tubería, socket, dispositivo...
        },
    };
    let ruta = match core::str::from_utf8(&ruta[..ruta_len]) { Ok(r) => r, Err(_) => return -22 };
    if crate::drivers::storage::vfs::es_dir_fs(ruta) { return -22; }
    if flags & 0x04 != 0 { return -95; }                           // EOPNOTSUPP
    let tam = match crate::drivers::storage::vfs::tam_fs(ruta) { Some(t) => t as usize, None => return -9 };
    if tam > LKM_TAM_MAX { return -27; }                           // EFBIG
    let mut img = alloc::vec![0u8; tam];
    let mut hecho = 0usize;
    while hecho < tam {
        match crate::drivers::storage::vfs::leer_fs(ruta, hecho as u64, &mut img[hecho..]) {
            Ok(n) if n > 0 => hecho += n,
            _ => return -5,                                        // EIO
        }
    }
    if !crate::lkm::cabecera_valida(&img) { return -8; }
    if uargs_ptr == 0 || !verify_user_string(uargs_ptr, 64) { return -14; }
    let mut nb = [0u8; 64];
    let n = match paging::copy_cstr_from_user(&mut nb, uargs_ptr) { Ok(n) => n, Err(_) => return -14 };
    let n = nb.iter().position(|&b| b == 0).unwrap_or(n).min(63);
    let nombre_arg = core::str::from_utf8(&nb[..n]).unwrap_or("");
    let base = ruta.rsplit('/').next().unwrap_or(ruta);
    let nombre = if nombre_arg.is_empty() { base.strip_suffix(".ko").unwrap_or(base) } else { nombre_arg };
    if nombre.is_empty() { return -8; }
    cargar_modulo(&img, Some(nombre)) as i32
}
