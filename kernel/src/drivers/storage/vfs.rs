// drivers/storage/vfs.rs — PORTIX Virtual Filesystem v2.0
//
// CAPA: drivers/storage
//
// VFS abstraction: mount points, path routing, filesystem dispatch.
// Supports FAT32 (default) and ramfs (/tmp).

#![allow(dead_code)]

// Sin deuda de `// SAFETY:` (RFC-0024, regla 7; T-214): clippy vigila que siga así.
#![deny(clippy::undocumented_unsafe_blocks)]
use crate::arch::Spinlock;
use crate::drivers::serial;
use crate::drivers::storage::ramfs::RamFs;
use alloc::string::String;
use alloc::vec::Vec;

// Submódulos separados de este fichero (T-263); se reexportan enteros.
mod state;
mod mounts;
mod access;
mod routes;
mod flush;
mod helpers;
pub use mounts::*;
pub use access::*;
pub use flush::*;
pub use helpers::*;
use state::*;

/// Canonicaliza un path POSIX: resuelve '.', '..', elimina barras dobles y normaliza el resultado.
/// Ejemplo: "/tmp/../tmp/./edge_path.txt" -> "/tmp/edge_path.txt"
/// [2.2.0] ¿Ya está `path` en la forma que devuelve `normalize_path`? Absoluta,
/// sin componentes vacíos, «.» ni «..», y sin «/» final (salvo «/»).
pub fn is_normalized(path: &str) -> bool {
    let b = path.as_bytes();
    if b.first() != Some(&b'/') { return false; }
    if b.len() == 1 { return true; }
    if b[b.len() - 1] == b'/' { return false; }
    for comp in path[1..].split('/') {
        if comp.is_empty() || comp == "." || comp == ".." { return false; }
    }
    true
}

pub fn normalize_path(path: &str) -> String {
    // [2.2.0] Lo normal (las rutas de las syscalls ya pasaron por aquí): una
    // sola reserva del tamaño justo, sin el `Vec` de componentes ni los
    // crecimientos de la cadena.
    if is_normalized(path) { return String::from(path); }
    let mut parts: Vec<&str> = Vec::with_capacity(8);
    for seg in path.split('/') {
        if seg.is_empty() || seg == "." {
            continue;
        } else if seg == ".." {
            parts.pop();
        } else {
            parts.push(seg);
        }
    }
    let mut res = String::with_capacity(path.len() + 1);
    if path.starts_with('/') {
        res.push('/');
    }
    for (i, p) in parts.iter().enumerate() {
        if i > 0 && !res.ends_with('/') {
            res.push('/');
        }
        res.push_str(p);
    }
    if res.is_empty() {
        res.push('/');
    }
    res
}

// ─────────────────────────────────────────────────────────────────────────────
// Árbol VFS predefinido (for UI explorer)
// ─────────────────────────────────────────────────────────────────────────────

#[derive(Clone, Copy)]
pub struct VfsEntry {
    pub path:    &'static str,
    pub label:   &'static str,
    pub icon:    &'static str,
    pub is_user: bool,
}

impl VfsEntry {
    const fn sys(path: &'static str, label: &'static str, icon: &'static str) -> Self {
        VfsEntry { path, label, icon, is_user: false }
    }
    const fn usr(path: &'static str, label: &'static str, icon: &'static str) -> Self {
        VfsEntry { path, label, icon, is_user: true }
    }
}

pub const VFS_TREE: &[VfsEntry] = &[
    VfsEntry::sys("/",          "Raíz",         "[/]"),
    VfsEntry::sys("/bin",       "Sistema",      "[S]"),
    VfsEntry::sys("/dev",       "Dispositivos", "[D]"),
    VfsEntry::sys("/etc",       "Config",       "[C]"),
    VfsEntry::usr("/home",      "Usuario",      "[H]"),
    VfsEntry::usr("/home/user", "Mis archivos", "[~]"),
    VfsEntry::sys("/proc",      "Procesos",     "[P]"),
    VfsEntry::usr("/tmp",       "Temporal",     "[T]"),
    VfsEntry::sys("/usr",       "Herramientas", "[U]"),
    VfsEntry::sys("/var",       "Logs/Datos",   "[V]"),
];

// ─────────────────────────────────────────────────────────────────────────────
// Utilidades de paths — SIN &str con lifetime ambiguo
//
// El error "lifetime may not live long enough" en la versión anterior venía de:
//   pub fn path_components(path: &str, out: &mut [&str]) -> usize
//
// El problema: `out[n] = &path[start..i]` intenta guardar una referencia a
// `path` dentro de `out`, pero Rust no puede saber que el lifetime de `out`
// es el mismo que el de `path` — necesitaría `<'a>(path: &'a str, out: &mut [&'a str])`.
//
// Solución adoptada: las funciones copian bytes a buffers propios del caller.
// Sin referencias cruzadas, sin anotaciones de lifetime, sin errores.
// ─────────────────────────────────────────────────────────────────────────────

/// Descompone un path en componentes, copiando cada uno en su buffer.
/// Devuelve el número de componentes encontrados.
///
/// "/home/user/main.rs"  →  bufs[0]="home" | bufs[1]="user" | bufs[2]="main.rs"
pub fn path_split(path: &str, bufs: &mut [[u8; 64]], lens: &mut [usize]) -> usize {
    let bytes = path.as_bytes();
    let mut n     = 0usize;
    let mut start = 0usize;
    let mut i     = 0usize;

    if i < bytes.len() && bytes[i] == b'/' { i += 1; start = i; }

    while i <= bytes.len() {
        let at_boundary = i == bytes.len() || bytes[i] == b'/';
        if at_boundary {
            if i > start && n < bufs.len() {
                let len = (i - start).min(64);
                bufs[n][..len].copy_from_slice(&bytes[start..start + len]);
                lens[n] = len;
                n += 1;
            }
            i += 1; start = i;
        } else {
            i += 1;
        }
    }
    n
}

/// Recupera el componente `idx` como &str desde los buffers de `path_split`.
#[inline]
pub fn component_str<'a>(bufs: &'a [[u8; 64]], lens: &[usize], idx: usize) -> &'a str {
    core::str::from_utf8(&bufs[idx][..lens[idx]]).unwrap_or("?")
}

/// Construye un path: dir + "/" + name en `out`, devuelve bytes escritos.
pub fn path_join(dir: &str, name: &str, out: &mut [u8]) -> Result<usize, ()> {
    let needed = dir.len() + 1 + name.len();
    if needed > out.len() { return Err(()); }
    let mut p = 0usize;
    for &b in dir.as_bytes()  { out[p] = b; p += 1; }
    if p > 0 && out.get(p - 1) != Some(&b'/') {
        out[p] = b'/'; p += 1;
    }
    for &b in name.as_bytes() { out[p] = b; p += 1; }
    Ok(p)
}

/// Nombre base: "/home/user/foo.txt" → "foo.txt"
/// Lifetime ligado a `path` (mismo str, sin problema).
pub fn basename(path: &str) -> &str {
    let bytes = path.as_bytes();
    let mut last = 0usize;
    for i in 0..bytes.len() { if bytes[i] == b'/' { last = i + 1; } }
    &path[last..]
}

/// Copia el directorio padre en `out`. Devuelve bytes escritos.
pub fn parent_copy(path: &str, out: &mut [u8]) -> usize {
    let bytes = path.as_bytes();
    let mut last = 0usize;
    for i in 0..bytes.len() { if bytes[i] == b'/' { last = i; } }
    if last == 0 { if !out.is_empty() { out[0] = b'/'; } return 1; }
    let n = last.min(out.len());
    out[..n].copy_from_slice(&bytes[..n]);
    n
}

// ─────────────────────────────────────────────────────────────────────────────
// VfsMount — tabla path → cluster FAT32
// ─────────────────────────────────────────────────────────────────────────────

const VFS_MOUNT_MAX: usize = 16;

pub struct VfsMount {
    keys:     [[u8; 64]; VFS_MOUNT_MAX],
    key_lens: [usize;    VFS_MOUNT_MAX],
    clusters: [u32;      VFS_MOUNT_MAX],
    count:    usize,
}

impl VfsMount {
    pub const fn new() -> Self {
        VfsMount {
            keys:     [[0u8; 64]; VFS_MOUNT_MAX],
            key_lens: [0usize;    VFS_MOUNT_MAX],
            clusters: [0u32;      VFS_MOUNT_MAX],
            count:    0,
        }
    }

    pub fn register(&mut self, path: &str, cluster: u32) {
        let n  = path.len().min(64);
        let pb = &path.as_bytes()[..n];
        for i in 0..self.count {
            if self.key_lens[i] == n && &self.keys[i][..n] == pb {
                self.clusters[i] = cluster; return;
            }
        }
        if self.count >= VFS_MOUNT_MAX { return; }
        self.keys[self.count][..n].copy_from_slice(pb);
        self.key_lens[self.count] = n;
        self.clusters[self.count] = cluster;
        self.count += 1;
    }

    pub fn resolve(&self, path: &str) -> Option<u32> {
        let n  = path.len().min(64);
        let pb = &path.as_bytes()[..n];
        for i in 0..self.count {
            if self.key_lens[i] == n && &self.keys[i][..n] == pb {
                return Some(self.clusters[i]);
            }
        }
        None
    }

    pub fn root_cluster(&self) -> u32 { self.resolve("/").unwrap_or(2) }
    pub fn count(&self) -> usize { self.count }
}

// ─────────────────────────────────────────────────────────────────────────────
// VFS Mount System — Phase 10: mount points + FS routing
// ─────────────────────────────────────────────────────────────────────────────

#[derive(Copy, Clone, PartialEq)]
pub enum FsType {
    Fat32,
    RamFs,
    Ext2,
}

#[derive(Copy, Clone)]
pub struct MountEntry {
    pub path:    [u8; 64],
    pub path_len: usize,
    pub fs_type: FsType,
    /// [T-103] Identificador estable del montaje (`statmount`/`listmount`):
    /// la tabla se compacta al desmontar, así que el índice no sirve.
    pub id: u64,
}

/// [T-103] Siguiente id de montaje; nunca se reutiliza (como en Linux).
static NEXT_MOUNT_ID: core::sync::atomic::AtomicU64 = core::sync::atomic::AtomicU64::new(1);

#[derive(Copy, Clone)]
pub struct UniversalSymlink {
    pub target: [u8; 128],
    pub target_len: usize,
    pub linkpath: [u8; 128],
    pub linkpath_len: usize,
}

impl UniversalSymlink {
    const fn empty() -> Self {
        UniversalSymlink {
            target: [0; 128],
            target_len: 0,
            linkpath: [0; 128],
            linkpath_len: 0,
        }
    }
}

const MAX_MOUNTS: usize = 16;
const MAX_SYMLINKS: usize = 32;

