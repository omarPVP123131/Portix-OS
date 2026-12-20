// kernel/src/syscall/root.rs
//
// [2.2.0] Raíz por proceso: `chroot(2)` con la semántica de Linux.
//
// Antes de la limpieza `chroot` fingía éxito y desde la etapa 2c daba -ENOSYS.
// Ahora cada proceso guarda su raíz como ruta GLOBAL (`Process::raiz`, vacía =
// «/»), igual que `cwd`: los descriptores, `cwd` y la base de los `*at` siguen
// siendo rutas globales del VFS, y sólo cambia cómo se interpreta lo que llega
// del usuario y lo que se le devuelve:
//
//   - una ruta absoluta del usuario se normaliza contra «/» (así «..» no sube
//     por encima de la raíz) y se cuelga de la raíz del proceso;
//   - una relativa parte de `cwd` (o del dirfd); si esa base está dentro de la
//     raíz, se compone en la vista del proceso y «..» se para en la raíz; si
//     está fuera (chroot sin chdir), se resuelve como siempre, igual que en
//     Linux, donde «..» sólo se detiene al cruzar la raíz;
//   - `getcwd` devuelve `cwd` sin el prefijo de la raíz y, si `cwd` quedó
//     fuera, «(unreachable)» delante, como Linux;
//   - los enlaces simbólicos de ext2 con destino absoluto se cuelgan de la
//     raíz, y su «..» se para en ella (`fs/ext2.rs`, `root_relative_to`);
//   - el intérprete de PT_INTERP y el de «#!» se buscan dentro de la raíz.
//
// `chroot(path)` comprueba en el orden de Linux (ksys_chroot): la ruta
// (-EFAULT, -ENOENT, -ENOTDIR), después CAP_SYS_CHROOT (euid 0 en Portix,
// -EPERM). No cambia `cwd`. Se hereda en fork/clone y se conserva en execve.

// Sin deuda de `// SAFETY:` (RFC-0024, regla 7; T-214): clippy vigila que siga así.
#![deny(clippy::undocumented_unsafe_blocks)]
use alloc::string::String;
use crate::process;
use crate::drivers::storage::vfs;

/// Raíz del proceso actual como ruta global, o `None` si es «/» (o no hay
/// proceso: hilos del núcleo, consola).
/// [2.2.0] ¿Tiene el proceso actual una raíz distinta de «/»? Sin reservar.
pub fn has_own_root() -> bool {
    let Some(p) = process::current_process() else { return false; };
    p.root_len != 0 && &p.root[..p.root_len] != b"/"
}

pub fn current_root() -> Option<String> {
    let p = process::current_process()?;
    if p.root_len == 0 { return None; }
    let r = core::str::from_utf8(&p.root[..p.root_len]).ok()?;
    if r == "/" { return None; }
    Some(String::from(r))
}

/// Cuelga de la raíz `r` una ruta absoluta ya normalizada en la vista del
/// proceso («/» es la propia raíz).
pub fn attach(r: &str, view: &str) -> String {
    if view == "/" || view.is_empty() { return String::from(r); }
    let mut g = String::from(r);
    g.push_str(view);
    g
}

/// Vista del proceso de una ruta global: la ruta sin el prefijo de la raíz `r`
/// («/» si es la propia raíz), o `None` si cae fuera.
pub fn view_of(r: &str, global: &str) -> Option<String> {
    if global == r { return Some(String::from("/")); }
    let rest = global.strip_prefix(r)?;
    if rest.starts_with('/') { Some(String::from(rest)) } else { None }
}

/// Lo que ve el proceso actual de una ruta global (para `getcwd`, el guion de
/// «#!» en argv y `/proc/self/exe`). Fuera de la raíz: «(unreachable)» + ruta,
/// como `d_path` de Linux.
pub fn user_view(global: &str) -> String {
    match current_root() {
        None => String::from(global),
        Some(r) => match view_of(&r, global) {
            Some(v) => v,
            None => { let mut s = String::from("(unreachable)"); s.push_str(global); s }
        },
    }
}

/// Ruta global de una ruta absoluta que el núcleo busca en nombre del proceso
/// (intérprete de PT_INTERP o de «#!»): dentro de su raíz.
pub fn in_root(abs: &str) -> String {
    match current_root() {
        None => String::from(abs),
        Some(r) => {
            let mut t = String::from("/");
            t.push_str(abs);
            attach(&r, &vfs::normalize_path(&t))
        }
    }
}

/// Para ext2: la raíz del proceso relativa al montaje con prefijo `prefijo`
/// («» si coincide con la raíz del montaje), o `None` si el proceso no está
/// enjaulado o su raíz no está en este montaje. Con `None` el recorrido de
/// enlaces se comporta como antes de 2.2.0.
pub fn root_relative_to(prefix: &str) -> Option<String> {
    let r = current_root()?;
    let p = if prefix.is_empty() { "/" } else { prefix };
    let v = if p == "/" { Some(r.clone()) } else { view_of(p, &r) }?;
    Some(if v == "/" { String::new() } else { v })
}

pub fn sys_chroot(path_ptr: usize) -> i64 {
    let mut buf = [0u8; 256];
    let path = match super::read_user_path(path_ptr, &mut buf) {
        Some(r) => r,
        None => return -14, // -EFAULT
    };
    if path.is_empty() { return -2; } // -ENOENT, como cualquier ruta vacía
    let is_root = path == "/";
    if !is_root && !vfs::existe_fs(path) { return -2; } // -ENOENT
    if !is_root && !vfs::es_dir_fs(path) { return -20; } // -ENOTDIR
    let Some(p) = process::current_process() else { return -3 };
    if p.euid != 0 { return -1; } // -EPERM: sin CAP_SYS_CHROOT
    if path.len() > p.root.len() { return -36; } // -ENAMETOOLONG (64 B, como cwd)
    if is_root {
        p.root_len = 0;
    } else {
        p.root = [0u8; 64];
        p.root[..path.len()].copy_from_slice(path.as_bytes());
        p.root_len = path.len();
    }
    0
}
