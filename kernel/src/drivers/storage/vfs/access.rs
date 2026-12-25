//! Acceso al VFS: montar, desmontar, resolver y operar sobre el sistema de ficheros de una ruta.
//!
//! Separado de `drivers/storage/vfs.rs` sin cambios en el código (T-263).

use super::*;

pub fn mount(path: &str, fs_type: FsType) -> bool {
    let ok = VFS.lock().mount(path, fs_type);
    if ok { routes::rebuild(); } // [T-075] tabla cambiada: instantánea publicada
    ok
}

pub fn unmount(path: &str) -> bool {
    let Some(id) = VFS.lock().unmount(path) else { return false };
    routes::rebuild(); // [T-075] la tabla cambió: nueva instantánea publicada
    // [T-090] Se olvida su dispositivo (el volumen se puede volver a montar)
    // y, si en el punto no queda montaje, su origen.
    DEVICES.lock().retain(|m| m.id != id);
    let remaining = {
        let g = VFS.lock();
        (0..g.count).any(|i| g.table[i].path_len == path.len().min(63) && &g.table[i].path[..g.table[i].path_len] == path.as_bytes())
    };
    if !remaining { SOURCES.lock().retain(|(p, _)| p != path); }
    true
}

pub fn create_symlink_universal(target: &str, linkpath: &str) -> bool {
    VFS.lock().create_symlink(target, linkpath)
}

pub fn readlink_universal(linkpath: &str) -> Option<String> {
    VFS.lock().readlink(linkpath)
}

pub fn resolve_fs(path: &str) -> (FsType, usize) {
    // [T-075] Sin cerrojo: la tabla publicada por generación (RFC-0008).
    routes::resolve(path)
}

/// [CICLO 51] Monta un sistema de ficheros que implementa el contrato
/// `FileSystem` (ext2, ...). Devuelve false si no hay hueco.
pub fn mount_generic(path: &str, fs_type: FsType, mut fs: alloc::boxed::Box<dyn crate::fs::FileSystem>) -> bool {
    let mut g = VFS.lock();
    if g.count >= MAX_MOUNTS { return false; }
    fs.set_mount_point(path);
    let idx = g.count;
    if !g.mount(path, fs_type) { return false; }
    g.generic_fs[idx] = Some(fs);
    serial::write_str("[VFS] montaje generico (SistemaDeFicheros) -> ");
    serial::write_str(path);
    serial::write_str("\n");
    drop(g);
    routes::rebuild(); // [T-075] tabla cambiada: instantánea publicada
    true
}

/// [CICLO 51] `true` si la ruta la sirve un sistema bajo el contrato
/// `FileSystem` (ramfs o cualquier montaje genérico). Las rutas de
/// FAT32 (raíz), devfs y procfs devuelven false hasta su migración.
/// Rutas que nunca pertenecen a un sistema de ficheros de disco aunque la
/// raiz este montada: /dev (devfs, salvo /dev/shm que es un montaje ramfs
/// propio) y /proc (procfs).
fn is_virtual_path(path: &str) -> bool {
    is_devfs_path(path) || crate::drivers::storage::procfs::is_procfs_path(path)
}

const VFS_ATTEMPTS: u32 = 4096;

/// [2.2.0] El cerrojo del VFS; en un intento sin el cerrojo grande
/// (`bkl::attempt_active`) no se espera: si está ocupado, el intento se aborta.
fn acquire_vfs() -> Option<crate::arch::spinlock::RwSpinGuard<'static, VfsState>> {
    if crate::arch::bkl::attempt_active() {
        // Espera acotada (el dueño suele ser otro `stat` de unos cientos de
        // ciclos): nunca indefinida con IF=0, el dueño podría estar esperando
        // el acuse de TLB de esta CPU. Agotada, el intento se repite con el
        // cerrojo grande.
        for _ in 0..VFS_ATTEMPTS {
            if let Some(g) = VFS.try_lock() { return Some(g); }
            core::hint::spin_loop();
        }
        crate::arch::bkl::abort_attempt();
        None
    } else {
        Some(VFS.lock())
    }
}

/// [2.2.0] El VFS compartido con otras CPU: sólo lo que admite lectores
/// simultáneos (la tabla de montajes y los sistemas con
/// `concurrent_metadata`). No da acceso a la ramfs ni a nada `&mut`.
pub(super) struct VfsRead(crate::arch::spinlock::RwSpinRead<'static, VfsState>);
impl VfsRead {
    pub(super) fn resolve_fs(&self, path: &str) -> (FsType, usize) { self.0.resolve_fs(path) }
    fn has_generic(&self, idx: usize) -> bool { self.0.generic_fs[idx].is_some() }
    /// [T-073] El id estable del montaje `idx` (la identidad de la descripción abierta).
    fn mount_id(&self, idx: usize) -> Option<u64> { self.0.table.get(idx).map(|m| m.id) }
    fn concurrent(&self, idx: usize) -> Option<&dyn crate::fs::FileSystem> {
        let fs = self.0.generic_fs[idx].as_ref()?;
        if fs.concurrent_metadata() { Some(fs.as_ref()) } else { None }
    }
}

/// Como `acquire_vfs`, compartido.
pub(super) fn acquire_vfs_read() -> Option<VfsRead> {
    if crate::arch::bkl::attempt_active() {
        for _ in 0..VFS_ATTEMPTS {
            if let Some(g) = VFS.try_read() { return Some(VfsRead(g)); }
            core::hint::spin_loop();
        }
        crate::arch::bkl::abort_attempt();
        None
    } else {
        Some(VfsRead(VFS.read()))
    }
}

pub fn is_fs_path(path: &str) -> bool {
    if is_virtual_path(path) { return false; }
    let Some(g) = acquire_vfs_read() else { return false };
    let (t, idx) = g.resolve_fs(path);
    if idx == usize::MAX { return false; }
    t == FsType::RamFs || g.has_generic(idx)
}

/// [2.2.0] `read` de `path` desde `desplazamiento`, como `metadata_of`: con
/// el VFS compartido si el sistema tiene `read_shared`.
pub fn read_from(path: &str, offset: u64, buf: &mut [u8]) -> Option<crate::fs::FsResult<usize>> {
    if is_virtual_path(path) { return None; }
    {
        let g = acquire_vfs_read()?;
        let (_t, idx) = g.resolve_fs(path);
        if idx == usize::MAX { return None; }
        if let Some(fs) = g.concurrent(idx) {
            if let Some(r) = fs.read_shared(path, offset, buf) { return Some(r); }
        }
    }
    with_fs(path, |fs| fs.read(path, offset, buf))
}

/// [2.2.0] `stat`/`lstat` de `path`. `None`: no es de un sistema del contrato
/// (o se abortó un intento sin el cerrojo grande); `Some(None)`: lo es pero no
/// hay sistema que lo sirva. Si el sistema admite `metadata` simultáneos, con
/// el cerrojo del VFS compartido: dos `stat` en dos CPU no se esperan.
pub fn metadata_of(path: &str, follow: bool) -> Option<Option<crate::fs::FsResult<crate::fs::Metadata>>> {
    if is_virtual_path(path) { return None; }
    {
        let g = acquire_vfs_read()?;
        let (t, idx) = g.resolve_fs(path);
        if idx == usize::MAX { return None; }
        if let Some(fs) = g.concurrent(idx) {
            return Some(Some(if follow { fs.metadata(path) } else { fs.symlink_metadata(path) }));
        }
        if t != FsType::RamFs && !g.has_generic(idx) { return None; }
    }
    let r = with_fs(path, |fs| if follow { fs.metadata(path) } else { fs.symlink_metadata(path) });
    if r.is_none() && crate::arch::bkl::attempt_aborted() { return None; }
    Some(r)
}

/// [CICLO 51] Ejecuta `f` sobre el sistema de ficheros que sirve `path`
/// (como `&mut dyn FileSystem`). `None` si la ruta no pertenece a un
/// sistema bajo el contrato (FAT32 raíz, devfs, procfs).
/// usrmerge (Debian): /bin, /sbin, /lib y /lib64 son enlaces a /usr/* en las
/// distribuciones modernas. Portix los conserva como directorios reales (como
/// dpkg en sistemas no combinados), así que las rutas combinadas — p. ej.
/// /bin/bash, /lib64/ld-linux-x86-64.so.2 — se resuelven con caída a /usr+ruta
/// cuando la ruta combinada no existe pero la /usr sí. Devuelve el sufijo.
pub fn usrmerge_suffix(path: &str) -> Option<&str> {
    for pref in ["/bin/", "/sbin/", "/lib/", "/lib64/"] {
        if path.starts_with(pref) { return Some(&path[1..]); } // "bin/..."
    }
    None
}

pub fn with_fs<R>(path: &str, f: impl FnOnce(&mut dyn crate::fs::FileSystem) -> R) -> Option<R> {
    if is_virtual_path(path) { return None; }
    let mut g = acquire_vfs()?;
    let (t, idx) = g.resolve_fs(path);
    if idx == usize::MAX { return None; }
    if g.generic_fs[idx].is_some() {
        let fs = g.generic_fs[idx].as_mut()?;
        return Some(f(fs.as_mut()));
    }
    if t == FsType::RamFs {
        // La instancia de ramfs es única y sirve varios puntos de montaje
        // (/tmp, /dev/shm, ...): se le indica cuál atiende en esta llamada
        // para que el contrato conozca la raíz del montaje.
        let mut point = [0u8; 64];
        let n = g.table[idx].path_len.min(64);
        point[..n].copy_from_slice(&g.table[idx].path[..n]);
        let ram = g.ramfs.as_mut()?;
        if let Ok(p) = core::str::from_utf8(&point[..n]) { ram.set_mount_prefix(p); }
        return Some(f(ram));
    }
    None
}

/// [T-001] `Some(true)` si ambas rutas las sirve la MISMA instancia montada
/// (mismo índice de la tabla); `None` si alguna no pertenece al contrato.
pub fn same_fs(a: &str, b: &str) -> Option<bool> {
    if is_virtual_path(a) || is_virtual_path(b) { return None; }
    let g = VFS.lock();
    let (ta, ia) = g.resolve_fs(a);
    let (tb, ib) = g.resolve_fs(b);
    if ia == usize::MAX || ib == usize::MAX { return None; }
    // La ramfs es una sola instancia para varios puntos de montaje: para ella
    // el enlace entre /tmp y /dev/shm es legítimo (mismo árbol en memoria).
    if ta == FsType::RamFs && tb == FsType::RamFs { return Some(true); }
    Some(ia == ib)
}

// ── [2.2.0] Volcado diferido ───────────────────────────────────────────────
// Los sistemas con disco (ext2) dejan los cambios en memoria y anuncian aquí
// el tick en que vence lo más antiguo. `flush_if_due` es barato si no ha
// vencido nada (una lectura atómica) y se llama desde los puntos por los que
// el núcleo pasa siempre: el final de cada syscall, cada espera del núcleo
// (`wait_hlt_preemptible`) y el bucle ocioso de la consola.


// ── [T-073, RFC-0008] Operación por IDENTIDAD (montaje, inodo) ───────────
//
// La descripción de fichero abierta (`fs::open_file`) guardó la identidad al
// abrir; `read`/`write`/`fstat` la usan directamente y NO resuelven la ruta.
// `None`: el montaje ya no está (o el sistema no opera por inodo) y el
// llamante cae al camino por ruta de siempre.

/// El id estable del montaje que sirve `path`, si es de un sistema bajo el
/// contrato (los únicos que pueden dar identidad por inodo).
pub fn mount_id_of(path: &str) -> Option<u64> {
    if is_virtual_path(path) { return None; }
    // [T-073/T-075] La identidad se resuelve sin cerrojo sobre la instantánea
    // de montajes publicada por generación (RFC-0008), con la MISMA guardia de
    // siempre: los RamFs y los montajes sin `generic_fs` no dan identidad.
    let (t, idx) = routes::resolve(path);
    if idx == usize::MAX { return None; }
    if t != FsType::RamFs && !routes::has_generic(idx) { return None; }
    routes::id_at(idx)
}

/// Índice del montaje con ese id, bajo el cerrojo compartido.
fn idx_of_mount_id(g: &VfsRead, mount_id: u64) -> Option<usize> {
    (0..g.0.count).find(|&i| g.0.table[i].id == mount_id && g.0.generic_fs[i].is_some()
        || g.0.table[i].id == mount_id && g.0.table[i].fs_type == FsType::RamFs)
}

/// `read` por inodo (cerrojo compartido: lectura simultánea, como `read_from`).
pub fn read_by_mount_id(mount_id: u64, ino: u64, offset: u64, buf: &mut [u8]) -> Option<crate::fs::FsResult<usize>> {
    let g = acquire_vfs_read()?;
    let idx = idx_of_mount_id(&g, mount_id)?;
    if let Some(fs) = g.0.generic_fs[idx].as_ref() { return fs.read_by_ino(ino, offset, buf); }
    // ramfs no está en `generic_fs` (es la ranura propia del estado).
    g.0.ramfs.as_ref()?.read_ino(ino, offset, buf)
}

/// Metadatos por inodo (cerrojo compartido).
pub fn metadata_by_mount_id(mount_id: u64, ino: u64) -> Option<crate::fs::FsResult<crate::fs::Metadata>> {
    let g = acquire_vfs_read()?;
    let idx = idx_of_mount_id(&g, mount_id)?;
    if let Some(fs) = g.0.generic_fs[idx].as_ref() { return fs.metadata_by_ino(ino); }
    g.0.ramfs.as_ref()?.metadata_ino(ino)
}

/// `write` por inodo (cerrojo exclusivo, como `with_fs`).
pub fn write_by_mount_id(mount_id: u64, ino: u64, offset: u64, data: &[u8]) -> Option<crate::fs::FsResult<usize>> {
    let mut g = acquire_vfs()?;
    let idx = (0..g.count).find(|&i| g.table[i].id == mount_id)?;
    if let Some(fs) = g.generic_fs[idx].as_mut() { return fs.write_by_ino(ino, offset, data); }
    if g.table[idx].fs_type != FsType::RamFs { return None; }
    g.ramfs.as_mut()?.write_ino(ino, offset, data)
}
