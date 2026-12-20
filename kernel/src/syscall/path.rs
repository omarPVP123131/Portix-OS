//! Rutas: base de `dirfd`, resolución con el directorio actual y la raíz, y rutas de usuario.
//!
//! Separado de `syscall/mod.rs` sin cambios en el código (T-076).

use super::*;

// ── POSIX Syscalls ────────────────────────────────────────────────────────

/// [CICLO 44] Resuelve una ruta de usuario contra el directorio de trabajo del
/// proceso: las rutas relativas (`Makefile`, `src/main.c`, `../x`) se
/// anteponen con `cwd` antes de normalizar. Hasta ahora el nucleo trataba
/// `Makefile` como `/Makefile`, y `chdir` solo servia para `getcwd`.
/// [T-004] Base para rutas relativas de las syscalls `*at` con `dirfd` real
/// (findutils/coreutils descienden con `openat(fd, "b")`, `newfstatat(fd, "b")`).
/// Hasta b187 TODAS las `*at` ignoraban `dirfd` y resolvían contra `cwd`:
/// `find /tmp/a` fallaba con ENOENT en el primer subdirectorio.
/// [T-224] Tras un `Spinlock` en vez de dos `static mut`: solo se escribe y se lee
/// con el cerrojo grande (los intentos sin él no lo miran: `bkl::intento_activo`),
/// así que el cerrojo propio nunca espera, y las lecturas dejan de ser `unsafe`.
struct DirfdBase {
    path: [u8; 256],
    len: usize,
}

static DIRFD_BASE: crate::arch::spinlock::Spinlock<DirfdBase> =
    crate::arch::spinlock::Spinlock::new(DirfdBase { path: [0; 256], len: 0 });

/// Copia de la base del `dirfd` activo, o `None` si no hay (o en un intento sin el
/// cerrojo grande, que siempre va con AT_FDCWD y no debe leer la de otra CPU).
fn dirfd_base() -> Option<alloc::string::String> {
    if crate::arch::bkl::intento_activo() { return None; }
    let base = DIRFD_BASE.lock();
    if base.len == 0 { return None; }
    Some(alloc::string::String::from(core::str::from_utf8(&base.path[..base.len]).unwrap_or("/")))
}

/// Ejecuta `f` resolviendo las rutas relativas contra el directorio de `dirfd`.
/// Devuelve `Err(errno)` si `dirfd` no es válido o no es un fichero de FS.
pub(super) fn con_dirfd<R>(dirfd: i32, f: impl FnOnce() -> R) -> Result<R, i32> {
    if dirfd == AT_FDCWD { return Ok(f()); }
    if dirfd < 0 || dirfd as usize >= process::MAX_FDS { return Err(-9); }
    let Some(proc) = process::current_process() else { return Err(-9) };
    let (path, len) = match process::fd_get(proc, dirfd as usize) {
        Some(e) => match &e.fd_type {
            process::FdType::FsFile(info) => (info.path, info.path_len),
            _ => return Err(-20), // -ENOTDIR
        },
        None => return Err(-9),
    };
    let len = len.min(255);
    {
        let mut base = DIRFD_BASE.lock();
        base.path[..len].copy_from_slice(&path[..len]);
        base.len = len;
    }
    let r = f();
    DIRFD_BASE.lock().len = 0;
    Ok(r)
}

/// [2.2.0] ¿Es `buf[..len]` ya la ruta resuelta? Absoluta, normalizada y sin
/// chroot: `resolver_con_cwd` devolvería lo mismo (un dirfd o el cwd no
/// cuentan con una ruta absoluta), así que se usa tal cual, sin reservar.
pub(super) fn path_is_final(buf: &[u8; 256], len: usize) -> bool {
    len > 0 && len < buf.len() && buf[0] == b'/'
        && core::str::from_utf8(&buf[..len]).map(crate::drivers::storage::vfs::is_normalized).unwrap_or(false)
        && !raiz::has_own_root()
}

pub(super) fn resolver_con_cwd(raw: &str, buf: &mut [u8; 256]) -> usize {
    // [2.2.0] Con raíz propia (chroot) la ruta se compone en la vista del
    // proceso y se cuelga de su raíz; ver `raiz.rs`.
    if let Some(r) = raiz::raiz_actual() {
        let global = resolver_en_jaula(&r, raw);
        let nb = global.as_bytes();
        let n = nb.len().min(255);
        buf[..n].copy_from_slice(&nb[..n]);
        buf[n] = 0;
        return n;
    }
    let mut tmp = alloc::string::String::new();
    if !raw.starts_with('/') {
        // [2.2.0] `DIRFD_BASE` es global y lo protege el cerrojo grande: un
        // intento sin él (siempre con AT_FDCWD) no debe leer el de otra CPU.
        if let Some(base) = dirfd_base() {
            tmp.push_str(&base);
            if !tmp.ends_with('/') { tmp.push('/'); }
        } else if let Some(proc) = process::current_process() {
            if proc.cwd_len > 0 {
                if let Ok(c) = core::str::from_utf8(&proc.cwd[..proc.cwd_len]) {
                    tmp.push_str(c);
                    if !tmp.ends_with('/') { tmp.push('/'); }
                }
            }
        }
        if tmp.is_empty() { tmp.push('/'); }
    }
    tmp.push_str(raw);
    let norm = crate::drivers::storage::vfs::normalize_path(&tmp);
    let nb = norm.as_bytes();
    let n = nb.len().min(255);
    buf[..n].copy_from_slice(&nb[..n]);
    buf[n] = 0;
    n
}

/// Ruta de usuario SIN resolver contra `cwd` (nombres que no son rutas del
/// sistema de ficheros: colas POSIX `mq_*`, comprobaciones de forma).
/// [2.2.0] `resolver_con_cwd` para un proceso con raíz `r` (ruta global).
fn resolver_en_jaula(r: &str, raw: &str) -> alloc::string::String {
    use alloc::string::String;
    use crate::drivers::storage::vfs::normalize_path;
    if raw.starts_with('/') {
        return raiz::colgar(r, &normalize_path(raw));
    }
    // Base global: el dirfd de un `*at` o el cwd del hilo.
    let base: String = if let Some(base) = dirfd_base() {
        base
    } else {
        match process::current_process() {
            Some(p) if p.cwd_len > 0 => String::from(core::str::from_utf8(&p.cwd[..p.cwd_len]).unwrap_or("/")),
            _ => String::from("/"),
        }
    };
    let mut t = String::new();
    match raiz::vista_de(r, &normalize_path(&base)) {
        Some(v) => {
            // Dentro de la raíz: «..» se para en ella.
            t.push_str(&v);
            if !t.ends_with('/') { t.push('/'); }
            t.push_str(raw);
            raiz::colgar(r, &normalize_path(&t))
        }
        None => {
            // Base fuera de la raíz (chroot sin chdir): como Linux, sin tope.
            t.push_str(&base);
            if !t.ends_with('/') { t.push('/'); }
            t.push_str(raw);
            normalize_path(&t)
        }
    }
}
pub(super) fn read_user_path_raw<'a>(path_ptr: usize, buf: &'a mut [u8; 256]) -> Option<&'a str> {
    if !verify_user_string(path_ptr, 256) { return None; }
    let path_len = paging::copy_cstr_from_user(buf, path_ptr).ok()?;
    let actual_len = buf.iter().position(|&b| b == 0).unwrap_or(path_len);
    if actual_len == 0 { return Some(""); }
    let raw = alloc::string::String::from(core::str::from_utf8(&buf[..actual_len]).ok()?);
    let norm = crate::drivers::storage::vfs::normalize_path(&raw);
    let nb = norm.as_bytes();
    let n = nb.len().min(255);
    buf[..n].copy_from_slice(&nb[..n]);
    buf[n] = 0;
    core::str::from_utf8(&buf[..n]).ok()
}

/// ¿La ruta que pasó el usuario es relativa (no empieza por '/')?
pub(super) fn user_path_is_relative(path_ptr: usize) -> bool {
    let mut b = [0u8; 1];
    match paging::copy_from_user(&mut b, path_ptr, 1) { Ok(1) => b[0] != b'/', _ => false }
}

pub(super) fn read_user_path<'a>(path_ptr: usize, buf: &'a mut [u8; 256]) -> Option<&'a str> {
    if !verify_user_string(path_ptr, 256) {
        return None;
    }
    let path_len = paging::copy_cstr_from_user(buf, path_ptr).ok()?;
    let actual_len = buf.iter().position(|&b| b == 0).unwrap_or(path_len);
    if actual_len == 0 {
        return Some("");
    }
    // [2.2.0] Ruta absoluta ya normalizada y sin chroot (lo habitual): tal
    // cual, sin las tres o cuatro reservas de componerla con el cwd.
    if path_is_final(buf, actual_len) {
        return core::str::from_utf8(&buf[..actual_len]).ok();
    }
    let raw = alloc::string::String::from(core::str::from_utf8(&buf[..actual_len]).ok()?);
    let nlen = resolver_con_cwd(&raw, buf);
    core::str::from_utf8(&buf[..nlen]).ok()
}

// ── Vectorized Futex, Memory Page Locking & Scheduling (Syscalls 246-255) ────

pub(super) fn path_exists_check(path: &str) -> bool {
    if path == "/swapfile" {
        return true;
    }
    stat_path_internal(path).is_ok()
}
