//! Acceso al VFS: montar, desmontar, resolver y operar sobre el sistema de ficheros de una ruta.
//!
//! Separado de `drivers/storage/vfs.rs` sin cambios en el código (T-263).

use super::*;

pub fn mount(path: &str, fs_type: FsType) -> bool {
    VFS.lock().mount(path, fs_type)
}

pub fn unmount(path: &str) -> bool {
    let Some(id) = VFS.lock().unmount(path) else { return false };
    // [T-090] Se olvida su dispositivo (el volumen se puede volver a montar)
    // y, si en el punto no queda montaje, su origen.
    DISPOSITIVOS.lock().retain(|m| m.id != id);
    let queda = {
        let g = VFS.lock();
        (0..g.count).any(|i| g.table[i].path_len == path.len().min(63) && &g.table[i].path[..g.table[i].path_len] == path.as_bytes())
    };
    if !queda { ORIGENES.lock().retain(|(p, _)| p != path); }
    true
}

pub fn create_symlink_universal(target: &str, linkpath: &str) -> bool {
    VFS.lock().create_symlink(target, linkpath)
}

pub fn readlink_universal(linkpath: &str) -> Option<String> {
    VFS.lock().readlink(linkpath)
}

pub fn resolve_fs(path: &str) -> (FsType, usize) {
    VFS.read().resolve_fs(path)
}

/// [CICLO 51] Monta un sistema de ficheros que implementa el contrato
/// `SistemaDeFicheros` (ext2, ...). Devuelve false si no hay hueco.
pub fn montar_generico(path: &str, fs_type: FsType, mut fs: alloc::boxed::Box<dyn crate::fs::SistemaDeFicheros>) -> bool {
    let mut g = VFS.lock();
    if g.count >= MAX_MOUNTS { return false; }
    fs.fijar_montaje(path);
    let idx = g.count;
    if !g.mount(path, fs_type) { return false; }
    g.genericos[idx] = Some(fs);
    serial::write_str("[VFS] montaje generico (SistemaDeFicheros) -> ");
    serial::write_str(path);
    serial::write_str("\n");
    true
}

/// [CICLO 51] `true` si la ruta la sirve un sistema bajo el contrato
/// `SistemaDeFicheros` (ramfs o cualquier montaje genérico). Las rutas de
/// FAT32 (raíz), devfs y procfs devuelven false hasta su migración.
/// Rutas que nunca pertenecen a un sistema de ficheros de disco aunque la
/// raiz este montada: /dev (devfs, salvo /dev/shm que es un montaje ramfs
/// propio) y /proc (procfs).
fn es_ruta_virtual(path: &str) -> bool {
    is_devfs_path(path) || crate::drivers::storage::procfs::is_procfs_path(path)
}

const INTENTOS_VFS: u32 = 4096;

/// [2.2.0] El cerrojo del VFS; en un intento sin el cerrojo grande
/// (`bkl::attempt_active`) no se espera: si está ocupado, el intento se aborta.
fn tomar_vfs() -> Option<crate::arch::spinlock::RwSpinGuard<'static, VfsState>> {
    if crate::arch::bkl::attempt_active() {
        // Espera acotada (el dueño suele ser otro `stat` de unos cientos de
        // ciclos): nunca indefinida con IF=0, el dueño podría estar esperando
        // el acuse de TLB de esta CPU. Agotada, el intento se repite con el
        // cerrojo grande.
        for _ in 0..INTENTOS_VFS {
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
/// `metadatos_concurrentes`). No da acceso a la ramfs ni a nada `&mut`.
pub(super) struct VfsLectura(crate::arch::spinlock::RwSpinRead<'static, VfsState>);
impl VfsLectura {
    pub(super) fn resolve_fs(&self, path: &str) -> (FsType, usize) { self.0.resolve_fs(path) }
    fn tiene_generico(&self, idx: usize) -> bool { self.0.genericos[idx].is_some() }
    fn concurrente(&self, idx: usize) -> Option<&dyn crate::fs::SistemaDeFicheros> {
        let fs = self.0.genericos[idx].as_ref()?;
        if fs.metadatos_concurrentes() { Some(fs.as_ref()) } else { None }
    }
}

/// Como `tomar_vfs`, compartido.
pub(super) fn tomar_vfs_lectura() -> Option<VfsLectura> {
    if crate::arch::bkl::attempt_active() {
        for _ in 0..INTENTOS_VFS {
            if let Some(g) = VFS.try_read() { return Some(VfsLectura(g)); }
            core::hint::spin_loop();
        }
        crate::arch::bkl::abort_attempt();
        None
    } else {
        Some(VfsLectura(VFS.read()))
    }
}

pub fn es_ruta_fs(path: &str) -> bool {
    if es_ruta_virtual(path) { return false; }
    let Some(g) = tomar_vfs_lectura() else { return false };
    let (t, idx) = g.resolve_fs(path);
    if idx == usize::MAX { return false; }
    t == FsType::RamFs || g.tiene_generico(idx)
}

/// [2.2.0] `read` de `path` desde `desplazamiento`, como `metadatos_de`: con
/// el VFS compartido si el sistema tiene `leer_compartido`.
pub fn leer_de(path: &str, desplazamiento: u64, buf: &mut [u8]) -> Option<crate::fs::Resultado<usize>> {
    if es_ruta_virtual(path) { return None; }
    {
        let g = tomar_vfs_lectura()?;
        let (_t, idx) = g.resolve_fs(path);
        if idx == usize::MAX { return None; }
        if let Some(fs) = g.concurrente(idx) {
            if let Some(r) = fs.leer_compartido(path, desplazamiento, buf) { return Some(r); }
        }
    }
    con_fs(path, |fs| fs.leer(path, desplazamiento, buf))
}

/// [2.2.0] `stat`/`lstat` de `path`. `None`: no es de un sistema del contrato
/// (o se abortó un intento sin el cerrojo grande); `Some(None)`: lo es pero no
/// hay sistema que lo sirva. Si el sistema admite `metadatos` simultáneos, con
/// el cerrojo del VFS compartido: dos `stat` en dos CPU no se esperan.
pub fn metadatos_de(path: &str, seguir: bool) -> Option<Option<crate::fs::Resultado<crate::fs::Metadatos>>> {
    if es_ruta_virtual(path) { return None; }
    {
        let g = tomar_vfs_lectura()?;
        let (t, idx) = g.resolve_fs(path);
        if idx == usize::MAX { return None; }
        if let Some(fs) = g.concurrente(idx) {
            return Some(Some(if seguir { fs.metadatos(path) } else { fs.metadatos_sin_seguir(path) }));
        }
        if t != FsType::RamFs && !g.tiene_generico(idx) { return None; }
    }
    let r = con_fs(path, |fs| if seguir { fs.metadatos(path) } else { fs.metadatos_sin_seguir(path) });
    if r.is_none() && crate::arch::bkl::attempt_aborted() { return None; }
    Some(r)
}

/// [CICLO 51] Ejecuta `f` sobre el sistema de ficheros que sirve `path`
/// (como `&mut dyn SistemaDeFicheros`). `None` si la ruta no pertenece a un
/// sistema bajo el contrato (FAT32 raíz, devfs, procfs).
/// usrmerge (Debian): /bin, /sbin, /lib y /lib64 son enlaces a /usr/* en las
/// distribuciones modernas. Portix los conserva como directorios reales (como
/// dpkg en sistemas no combinados), así que las rutas combinadas — p. ej.
/// /bin/bash, /lib64/ld-linux-x86-64.so.2 — se resuelven con caída a /usr+ruta
/// cuando la ruta combinada no existe pero la /usr sí. Devuelve el sufijo.
pub fn sufijo_usrmerge(path: &str) -> Option<&str> {
    for pref in ["/bin/", "/sbin/", "/lib/", "/lib64/"] {
        if path.starts_with(pref) { return Some(&path[1..]); } // "bin/..."
    }
    None
}

pub fn con_fs<R>(path: &str, f: impl FnOnce(&mut dyn crate::fs::SistemaDeFicheros) -> R) -> Option<R> {
    if es_ruta_virtual(path) { return None; }
    let mut g = tomar_vfs()?;
    let (t, idx) = g.resolve_fs(path);
    if idx == usize::MAX { return None; }
    if g.genericos[idx].is_some() {
        let fs = g.genericos[idx].as_mut()?;
        return Some(f(fs.as_mut()));
    }
    if t == FsType::RamFs {
        // La instancia de ramfs es única y sirve varios puntos de montaje
        // (/tmp, /dev/shm, ...): se le indica cuál atiende en esta llamada
        // para que el contrato conozca la raíz del montaje.
        let mut punto = [0u8; 64];
        let n = g.table[idx].path_len.min(64);
        punto[..n].copy_from_slice(&g.table[idx].path[..n]);
        let ram = g.ramfs.as_mut()?;
        if let Ok(p) = core::str::from_utf8(&punto[..n]) { ram.fijar_prefijo_montaje(p); }
        return Some(f(ram));
    }
    None
}

/// [T-001] `Some(true)` si ambas rutas las sirve la MISMA instancia montada
/// (mismo índice de la tabla); `None` si alguna no pertenece al contrato.
pub fn mismo_sistema(a: &str, b: &str) -> Option<bool> {
    if es_ruta_virtual(a) || es_ruta_virtual(b) { return None; }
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
// el tick en que vence lo más antiguo. `volcar_si_vencido` es barato si no ha
// vencido nada (una lectura atómica) y se llama desde los puntos por los que
// el núcleo pasa siempre: el final de cada syscall, cada espera del núcleo
// (`wait_hlt_preemptible`) y el bucle ocioso de la consola.
