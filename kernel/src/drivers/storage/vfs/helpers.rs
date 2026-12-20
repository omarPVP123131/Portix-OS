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
/// `sda` fijo) salen del registro de discos: `bloques::nodos()`.
pub const DEVFS_ENTRIES: &[&str] = &[
    "kbd", "null", "zero", "urandom", "ptmx", "dsp", "audio",
    "tty",
    // [T-111 L3] Órdenes de mantenimiento (install, persistencia, dmesg, depuracion): sólo root.
    "recuperacion",
    // Stub: Mesa (libgallium) y GTK4/SDL2 abren /dev/udmabuf al iniciar la
    // pila grafica. Abrirlo como dispositivo Null (ioctl falla limpio)
    // desvia el camino que terminaba en un #PF (CR2=0x1B) cuando open()
    // devolvia ENOENT.
    "udmabuf"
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
// ── [CICLO 51] Ayudas de compatibilidad sobre el contrato `SistemaDeFicheros` ──
// Permiten migrar los puntos de `syscall/mod.rs` que hablaban con ramfs por su
// API propia sin reescribirlos uno a uno; el errno exacto queda en `con_fs`.

pub fn leer_fs(path: &str, off: u64, buf: &mut [u8]) -> Result<usize, ()> {
    match con_fs(path, |fs| fs.leer(path, off, buf)) { Some(Ok(n)) => Ok(n), _ => Err(()) }
}

pub fn escribir_fs(path: &str, off: u64, datos: &[u8]) -> Result<usize, ()> {
    match con_fs(path, |fs| fs.escribir(path, off, datos)) { Some(Ok(n)) => Ok(n), _ => Err(()) }
}

/// Tamaño si existe y no es directorio (como `RamFs::file_size`).
pub fn tam_fs(path: &str) -> Option<usize> {
    match con_fs(path, |fs| fs.metadatos(path)) { Some(Ok(m)) if !m.es_dir() => Some(m.tam as usize), _ => None }
}

/// `true` si `path` existe en un sistema bajo el contrato (fichero, carpeta o
/// enlace). `es_ruta_fs` sólo dice qué sistema atendería la ruta, no si existe.
pub fn existe_fs(path: &str) -> bool {
    matches!(con_fs(path, |fs| fs.metadatos(path)), Some(Ok(_)))
}

pub fn es_dir_fs(path: &str) -> bool {
    matches!(con_fs(path, |fs| fs.metadatos(path)), Some(Ok(m)) if m.es_dir())
}

/// (modo, uid, gid, tamaño, es_dir, es_enlace) — misma forma que `RamFs::get_metadata`.
pub fn meta_fs(path: &str) -> Option<(u32, u32, u32, usize, bool, bool)> {
    match con_fs(path, |fs| fs.metadatos(path)) {
        Some(Ok(m)) => Some((m.modo, m.uid, m.gid, m.tam as usize, m.es_dir(), m.es_enlace())),
        _ => None,
    }
}

pub fn listar_fs(path: &str) -> Vec<(String, bool)> {
    match con_fs(path, |fs| fs.listar(path)) {
        Some(Ok(l)) => l.into_iter().map(|e| (e.nombre.clone(), e.es_dir())).collect(),
        _ => Vec::new(),
    }
}

pub fn truncar_fs(path: &str, len: u64) -> bool {
    matches!(con_fs(path, |fs| fs.truncar(path, len)), Some(Ok(())))
}

pub fn chmod_fs(path: &str, modo: u32) -> Result<(), i32> {
    match con_fs(path, |fs| fs.cambiar_modo(path, modo)) { Some(Ok(())) => Ok(()), Some(Err(e)) => Err(-e), None => Err(-2) }
}

/// (nombre, es_dir, tamaño) para el `ls` del terminal del nucleo.
pub fn listar_fs_tam(path: &str) -> Result<Vec<(String, bool, u64)>, i32> {
    match con_fs(path, |fs| fs.listar(path)) {
        Some(Ok(l)) => Ok(l.into_iter().map(|e| (e.nombre.clone(), e.es_dir(), e.tam)).collect()),
        Some(Err(e)) => Err(e),
        None => Err(2),
    }
}

/// Escribe un fichero completo (crea si no existe, trunca) por el contrato.
/// [2.1.1] `mkdir -p` sobre el contrato (el escritorio guarda aquí sus marcas).
pub fn crear_directorios(path: &str) -> bool {
    let mut actual = String::new();
    for parte in path.split('/').filter(|p| !p.is_empty()) {
        actual.push('/');
        actual.push_str(parte);
        if es_dir_fs(&actual) { continue; }
        match con_fs(&actual, |fs| fs.crear_directorio(&actual, 0o755)) {
            Some(Ok(())) => {}
            _ => return false,
        }
    }
    true
}

pub fn escribir_fichero_fs(path: &str, datos: &[u8]) -> bool {
    match con_fs(path, |fs| {
        if fs.metadatos(path).is_err() { fs.crear(path, 0o644)?; }
        fs.truncar(path, 0)?;
        fs.escribir(path, 0, datos)
    }) {
        Some(Ok(n)) => n == datos.len(),
        _ => false,
    }
}
