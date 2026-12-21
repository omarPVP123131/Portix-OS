//! Atajos sobre ramfs, devfs y el sistema de ficheros de una ruta.
//!
//! Separado de `drivers/storage/vfs.rs` sin cambios en el código (T-263).

use super::*;

pub fn is_ramfs_path(path: &str) -> bool {
    resolve_fs(path).0 == FsType::RamFs
}

pub fn is_devfs_path(path: &str) -> bool {
    (path == "/dev" || path.starts_with("/dev/")) && !path.starts_with("/dev/shm")
}

/// Known device names under /dev/. [T-090] Los nodos de bloque (antes un
/// `sda` fijo) salen del registro de discos: `blocks::nodes()`.
pub const DEVFS_ENTRIES: &[&str] = &[
    "kbd", "null", "zero", "urandom", "ptmx", "dsp", "audio",
    "tty",
    // [T-111 L3] Órdenes de mantenimiento (install, persistencia, dmesg, depuracion): sólo root.
    "recuperacion",
    // Stub: Mesa (libgallium) y GTK4/SDL2 abren /dev/udmabuf al iniciar la
    // pila grafica. Abrirlo como dispositivo Null (ioctl falla limpio)
    // desvia el camino que terminaba en un #PF (CR2=0x1B) cuando open()
    // devolvia ENOENT.
    "udmabuf",
    // [T-059] Mismo CSPRNG que /dev/urandom; al final, para no mover los inodos de los demás.
    "random"
];

/// Check if a devfs path is valid and return the device name (static)
pub fn resolve_devfs(path: &str) -> Option<&'static str> {
    if !is_devfs_path(path) {
        return None;
    }
    if path == "/dev" || path == "/dev/" {
        return None; // directory listing
    }
    let name = if path.starts_with("/dev/") {
        &path[5..]
    } else {
        path
    };
    if name.is_empty() {
        return None;
    }
    if name.starts_with("pts/") {
        return Some("pts");
    }
    if name == "dri/card0" {
        return Some("dri/card0");
    }
    for entry in DEVFS_ENTRIES {
        if *entry == name {
            return Some(entry);
        }
    }
    None
}

pub fn with_ramfs<F, R>(f: F) -> R
where F: FnOnce(&mut RamFs) -> R
{
    let mut guard = VFS.lock();
    match guard.ramfs.as_mut() {
        Some(ram) => f(ram),
        None => {
            serial::log("VFS", "CRITICAL: RAMFS not mounted - kernel panic\n");
            panic!("RAMFS not mounted - this is a fatal initialization error");
        }
    }
}
// ── [CICLO 51] Ayudas de compatibilidad sobre el contrato `FileSystem` ──
// Permiten migrar los puntos de `syscall/mod.rs` que hablaban con ramfs por su
// API propia sin reescribirlos uno a uno; el errno exacto queda en `with_fs`.

pub fn read_fs(path: &str, off: u64, buf: &mut [u8]) -> Result<usize, ()> {
    match with_fs(path, |fs| fs.read(path, off, buf)) { Some(Ok(n)) => Ok(n), _ => Err(()) }
}

pub fn write_fs(path: &str, off: u64, data: &[u8]) -> Result<usize, ()> {
    match with_fs(path, |fs| fs.write(path, off, data)) { Some(Ok(n)) => Ok(n), _ => Err(()) }
}

/// Tamaño si existe y no es directorio (como `RamFs::file_size`).
pub fn tam_fs(path: &str) -> Option<usize> {
    match with_fs(path, |fs| fs.metadata(path)) { Some(Ok(m)) if !m.is_dir() => Some(m.size as usize), _ => None }
}

/// `true` si `path` existe en un sistema bajo el contrato (fichero, carpeta o
/// enlace). `is_fs_path` sólo dice qué sistema atendería la ruta, no si existe.
pub fn exists_fs(path: &str) -> bool {
    matches!(with_fs(path, |fs| fs.metadata(path)), Some(Ok(_)))
}

pub fn es_dir_fs(path: &str) -> bool {
    matches!(with_fs(path, |fs| fs.metadata(path)), Some(Ok(m)) if m.is_dir())
}

/// (modo, uid, gid, tamaño, es_dir, es_enlace) — misma forma que `RamFs::get_metadata`.
pub fn meta_fs(path: &str) -> Option<(u32, u32, u32, usize, bool, bool)> {
    match with_fs(path, |fs| fs.metadata(path)) {
        Some(Ok(m)) => Some((m.mode, m.uid, m.gid, m.size as usize, m.is_dir(), m.is_symlink())),
        _ => None,
    }
}

pub fn list_fs(path: &str) -> Vec<(String, bool)> {
    match with_fs(path, |fs| fs.read_dir(path)) {
        Some(Ok(l)) => l.into_iter().map(|e| (e.name.clone(), e.is_dir())).collect(),
        _ => Vec::new(),
    }
}

pub fn truncate_fs(path: &str, len: u64) -> bool {
    matches!(with_fs(path, |fs| fs.truncate(path, len)), Some(Ok(())))
}

pub fn chmod_fs(path: &str, mode: u32) -> Result<(), i32> {
    match with_fs(path, |fs| fs.chmod(path, mode)) { Some(Ok(())) => Ok(()), Some(Err(e)) => Err(-e), None => Err(-2) }
}

/// (nombre, es_dir, tamaño) para el `ls` del terminal del nucleo.
pub fn list_fs_sized(path: &str) -> Result<Vec<(String, bool, u64)>, i32> {
    match with_fs(path, |fs| fs.read_dir(path)) {
        Some(Ok(l)) => Ok(l.into_iter().map(|e| (e.name.clone(), e.is_dir(), e.size)).collect()),
        Some(Err(e)) => Err(e),
        None => Err(2),
    }
}

/// Escribe un fichero completo (crea si no existe, trunca) por el contrato.
/// [2.1.1] `mkdir -p` sobre el contrato (el escritorio guarda aquí sus marcas).
pub fn create_directories(path: &str) -> bool {
    let mut actual = String::new();
    for part in path.split('/').filter(|p| !p.is_empty()) {
        actual.push('/');
        actual.push_str(part);
        if es_dir_fs(&actual) { continue; }
        match with_fs(&actual, |fs| fs.mkdir(&actual, 0o755)) {
            Some(Ok(())) => {}
            _ => return false,
        }
    }
    true
}

pub fn write_file_fs(path: &str, data: &[u8]) -> bool {
    match with_fs(path, |fs| {
        if fs.metadata(path).is_err() { fs.create(path, 0o644)?; }
        fs.truncate(path, 0)?;
        fs.write(path, 0, data)
    }) {
        Some(Ok(n)) => n == data.len(),
        _ => false,
    }
}
