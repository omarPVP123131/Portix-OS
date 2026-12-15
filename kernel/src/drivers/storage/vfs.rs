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
static SIGUIENTE_ID_MONTAJE: core::sync::atomic::AtomicU64 = core::sync::atomic::AtomicU64::new(1);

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

struct VfsState {
    table: [MountEntry; MAX_MOUNTS],
    count: usize,
    ramfs: Option<RamFs>,
    /// [CICLO 51] sistemas montados bajo el contrato `SistemaDeFicheros`
    /// (ext2 y sucesores), indexados igual que `table`.
    genericos: [Option<alloc::boxed::Box<dyn crate::fs::SistemaDeFicheros>>; MAX_MOUNTS],
    symlinks: [UniversalSymlink; MAX_SYMLINKS],
    symlink_count: usize,
}

impl VfsState {
    const fn new() -> Self {
        VfsState {
            table: [
                MountEntry { path: [0; 64], path_len: 0, fs_type: FsType::Fat32, id: 0 },
                MountEntry { path: [0; 64], path_len: 0, fs_type: FsType::Fat32, id: 0 },
                MountEntry { path: [0; 64], path_len: 0, fs_type: FsType::Fat32, id: 0 },
                MountEntry { path: [0; 64], path_len: 0, fs_type: FsType::Fat32, id: 0 },
                MountEntry { path: [0; 64], path_len: 0, fs_type: FsType::Fat32, id: 0 },
                MountEntry { path: [0; 64], path_len: 0, fs_type: FsType::Fat32, id: 0 },
                MountEntry { path: [0; 64], path_len: 0, fs_type: FsType::Fat32, id: 0 },
                MountEntry { path: [0; 64], path_len: 0, fs_type: FsType::Fat32, id: 0 },
                MountEntry { path: [0; 64], path_len: 0, fs_type: FsType::Fat32, id: 0 },
                MountEntry { path: [0; 64], path_len: 0, fs_type: FsType::Fat32, id: 0 },
                MountEntry { path: [0; 64], path_len: 0, fs_type: FsType::Fat32, id: 0 },
                MountEntry { path: [0; 64], path_len: 0, fs_type: FsType::Fat32, id: 0 },
                MountEntry { path: [0; 64], path_len: 0, fs_type: FsType::Fat32, id: 0 },
                MountEntry { path: [0; 64], path_len: 0, fs_type: FsType::Fat32, id: 0 },
                MountEntry { path: [0; 64], path_len: 0, fs_type: FsType::Fat32, id: 0 },
                MountEntry { path: [0; 64], path_len: 0, fs_type: FsType::Fat32, id: 0 },
            ],
            count: 0,
            ramfs: None,
            genericos: [const { None }; MAX_MOUNTS],
            symlinks: [UniversalSymlink::empty(); MAX_SYMLINKS],
            symlink_count: 0,
        }
    }

    fn mount(&mut self, path: &str, fs_type: FsType) -> bool { self.mount_id(path, fs_type).is_some() }

    /// Como `mount`, con el id del montaje nuevo.
    fn mount_id(&mut self, path: &str, fs_type: FsType) -> Option<u64> {
        if self.count >= MAX_MOUNTS { return None; }
        let n = path.len().min(63);
        let bytes = path.as_bytes();
        self.table[self.count].path[..n].copy_from_slice(&bytes[..n]);
        self.table[self.count].path[n] = 0;
        self.table[self.count].path_len = n;
        self.table[self.count].fs_type = fs_type;
        let id = SIGUIENTE_ID_MONTAJE.fetch_add(1, core::sync::atomic::Ordering::Relaxed);
        self.table[self.count].id = id;
        self.count += 1;

        if fs_type == FsType::RamFs && self.ramfs.is_none() {
            self.ramfs = Some(RamFs::new());
        }

        let type_name = match fs_type {
            FsType::RamFs => "ramfs",
            FsType::Fat32 => "fat32",
            FsType::Ext2  => "ext2",
        };
        serial::write_str("[VFS] mount ");
        serial::write_str(type_name);
        serial::write_str(" -> ");
        serial::write_str(path);
        serial::write_str("\n");
        Some(id)
    }

    /// Desmonta el montaje de `path` de más arriba (el último montado ahí,
    /// como Linux) y devuelve su id. [T-090] Antes quitaba el primero: con dos
    /// montajes en el mismo punto se iba el de debajo.
    fn unmount(&mut self, path: &str) -> Option<u64> {
        let n = path.len().min(63);
        let bytes = path.as_bytes();
        for i in (0..self.count).rev() {
            if self.table[i].path_len == n && &self.table[i].path[..n] == &bytes[..n] {
                // [2.2.0] Lo pendiente del sistema se vuelca antes de soltarlo, y
                // su instancia se desplaza con la tabla: antes sólo se movía la
                // tabla y cada montaje posterior quedaba con la instancia del
                // siguiente (o sin ella).
                let id_saliente = self.table[i].id;
                let saliente = self.genericos[i].take();
                if let Some(mut fs) = saliente { let _ = fs.sincronizar(); }
                for j in i..(self.count - 1) {
                    self.table[j] = self.table[j + 1];
                    self.genericos[j] = self.genericos[j + 1].take();
                }
                self.count -= 1;
                serial::write_str("[VFS] unmounted ");
                serial::write_str(path);
                serial::write_str("\n");
                return Some(id_saliente);
            }
        }
        None
    }

    fn create_symlink(&mut self, target: &str, linkpath: &str) -> bool {
        if self.symlink_count >= MAX_SYMLINKS { return false; }
        let t_bytes = target.as_bytes();
        let t_len = t_bytes.len().min(127);
        let l_bytes = linkpath.as_bytes();
        let l_len = l_bytes.len().min(127);
        for i in 0..self.symlink_count {
            if self.symlinks[i].linkpath_len == l_len && &self.symlinks[i].linkpath[..l_len] == &l_bytes[..l_len] {
                return false;
            }
        }
        let mut sl = UniversalSymlink::empty();
        sl.target[..t_len].copy_from_slice(&t_bytes[..t_len]);
        sl.target_len = t_len;
        sl.linkpath[..l_len].copy_from_slice(&l_bytes[..l_len]);
        sl.linkpath_len = l_len;
        self.symlinks[self.symlink_count] = sl;
        self.symlink_count += 1;
        serial::write_str("[VFS] symlink ");
        serial::write_str(linkpath);
        serial::write_str(" -> ");
        serial::write_str(target);
        serial::write_str("\n");
        true
    }

    fn readlink(&self, linkpath: &str) -> Option<String> {
        let l_bytes = linkpath.as_bytes();
        let l_len = l_bytes.len();
        for i in 0..self.symlink_count {
            if self.symlinks[i].linkpath_len == l_len && &self.symlinks[i].linkpath[..l_len] == l_bytes {
                if let Ok(tgt) = core::str::from_utf8(&self.symlinks[i].target[..self.symlinks[i].target_len]) {
                    return Some(String::from(tgt));
                }
            }
        }
        None
    }

    /// [CICLO 51 / L3] Gana el punto de montaje MAS LARGO que sea prefijo de
    /// la ruta (como en Linux), con independencia del orden de montaje: la
    /// raiz ext2 ("/") sirve todo lo que no tenga un montaje mas especifico
    /// (/tmp, /dev/shm, ...). A igual longitud, el ultimo montado.
    fn resolve_fs(&self, path: &str) -> (FsType, usize) {
        let path_bytes = path.as_bytes();
        let path_len = path_bytes.len();
        let mut mejor: Option<(usize, usize)> = None; // (longitud, indice)
        for i in 0..self.count {
            let mp_len = self.table[i].path_len;
            if mp_len == 0 { continue; }
            let es_raiz = mp_len == 1 && self.table[i].path[0] == b'/';
            let coincide = if es_raiz {
                path_len >= 1 && path_bytes[0] == b'/'
            } else {
                path_len >= mp_len && &self.table[i].path[..mp_len] == &path_bytes[..mp_len]
                    && (path_len == mp_len || path_bytes[mp_len] == b'/' || self.table[i].path[mp_len - 1] == b'/')
            };
            if coincide {
                match mejor {
                    Some((l, _)) if l > mp_len => {}
                    _ => mejor = Some((mp_len, i)),
                }
            }
        }
        match mejor {
            Some((_, i)) => (self.table[i].fs_type, i),
            None => (FsType::Fat32, usize::MAX),
        }
    }

    fn resolve_path(&self, path: &str) -> Option<([u8; 256], usize)> {
        let (_fs_type, idx) = self.resolve_fs(path);
        if idx == usize::MAX { return None; }
        let mp_len = self.table[idx].path_len;
        let path_bytes = path.as_bytes();
        let rel_start = if mp_len > 0 && self.table[idx].path[mp_len - 1] == b'/' { mp_len - 1 } else { mp_len };
        let rel_path = if path_bytes.len() > rel_start { &path_bytes[rel_start..] } else { b"/" };
        let mut full = [0u8; 256];
        let plen = rel_path.len().min(255);
        full[..plen].copy_from_slice(&rel_path[..plen]);
        if plen < 256 { full[plen] = 0; }
        Some((full, plen))
    }
}

/// [2.2.0] Cerrojo de lectores y escritor: `lock()` es exclusivo, como antes;
/// `read()` sólo para `VfsLectura` (resolver montajes y `metadatos` de los
/// sistemas que declaran `metadatos_concurrentes`).
static VFS: crate::arch::spinlock::RwSpin<VfsState> = crate::arch::spinlock::RwSpin::new(VfsState::new());

/// [T-001] Modo degradado: el arranque no encontró raíz ext2 (o no tenía
/// /bin/init). No hay PID 1 ni rescate FAT; sólo la consola del núcleo.
/// Dispositivo de origen de cada montaje (`/dev/ram0`, `/dev/sda3`...), para
/// `/proc/mounts` y `df`. Lo fija quien monta; sin entrada se usa el tipo.
static ORIGENES: Spinlock<Vec<(String, String)>> = Spinlock::new(Vec::new());

pub fn fijar_origen(punto: &str, origen: &str) {
    let mut g = ORIGENES.lock();
    g.retain(|(p, _)| p != punto);
    g.push((String::from(punto), String::from(origen)));
}

/// Dispositivo que sirve la raíz ext2: (id en el registro, LBA, sectores).
static RAIZ_DISPOSITIVO: Spinlock<Option<(usize, u64, u64)>> = Spinlock::new(None);

pub fn fijar_raiz_dispositivo(id: usize, lba: u64, sectores: u64) {
    *RAIZ_DISPOSITIVO.lock() = Some((id, lba, sectores));
}

pub fn raiz_dispositivo() -> Option<(usize, u64, u64)> {
    *RAIZ_DISPOSITIVO.lock()
}

pub fn origen_de(punto: &str) -> Option<String> {
    ORIGENES.lock().iter().find(|(p, _)| p == punto).map(|(_, o)| o.clone())
}

/// [T-090] Un montaje de `mount(2)` con dispositivo de bloques detrás.
#[derive(Clone)]
pub struct MontajeDispositivo {
    /// Id del montaje (0 hasta que entra en la tabla).
    pub id: u64,
    /// Nodo de origen (`/dev/sdc1`), lo que dicen `/proc/mounts` y `mountinfo`.
    pub origen: String,
    pub dispositivo: usize,
    pub lba: u64,
    pub sectores: u64,
    pub solo_lectura: bool,
    /// Si es de solo lectura sin pedirlo: por qué (sale en `mountinfo`).
    pub motivo_ro: Option<String>,
}

/// [T-090] Los montajes con dispositivo, por id. Cerrojo antes que el del
/// VFS, nunca al revés.
static DISPOSITIVOS: Spinlock<Vec<MontajeDispositivo>> = Spinlock::new(Vec::new());

/// [T-090] Monta `fs`, que lee `info.dispositivo` desde `info.lba`, en
/// `punto`. Un volumen sólo se monta una vez: si sus sectores se solapan con
/// los de otro montaje (o con la raíz), EBUSY y el motivo. Dos instancias
/// del mismo ext2 tendrían cada una sus mapas de bits y su caché, y la
/// segunda pisaría lo que escribe la primera; Linux, en cambio, comparte el
/// superbloque y deja montar el mismo volumen en dos sitios.
/// [T-090] EBUSY y el motivo si los sectores de `info` se solapan con los de
/// otro montaje o con la raíz.
pub fn comprobar_libre(info: &MontajeDispositivo) -> Result<(), (i32, String)> {
    let puntos = montajes();
    comprobar_libre_en(&DISPOSITIVOS.lock(), &puntos, info)
}

fn comprobar_libre_en(d: &[MontajeDispositivo], puntos: &[Montaje], info: &MontajeDispositivo) -> Result<(), (i32, String)> {
    let fin = info.lba + info.sectores;
    let solapa = |dev: usize, lba: u64, n: u64| dev == info.dispositivo && lba < fin && info.lba < lba + n;
    if let Some((rd, rl, rn)) = raiz_dispositivo() {
        if solapa(rd, rl, rn) {
            return Err((16, alloc::format!("{} ya está montado: es el volumen de la raíz /", info.origen)));
        }
    }
    if let Some(m) = d.iter().find(|m| solapa(m.dispositivo, m.lba, m.sectores)) {
        let donde = puntos.iter().find(|p| p.id == m.id).map(|p| p.punto.clone()).unwrap_or_default();
        return Err((16, alloc::format!("{} ya está montado en {} (desde {}): un volumen se monta una sola vez",
            info.origen, donde, m.origen)));
    }
    Ok(())
}

/// [T-090] Monta `fs`, que lee `info.dispositivo` desde `info.lba`, en
/// `punto`. Un volumen sólo se monta una vez: si sus sectores se solapan con
/// los de otro montaje (o con la raíz), EBUSY y el motivo. Dos instancias
/// del mismo ext2 tendrían cada una sus mapas de bits y su caché, y la
/// segunda pisaría lo que escribe la primera; Linux, en cambio, comparte el
/// superbloque y deja montar el mismo volumen en dos sitios.
pub fn montar_dispositivo(punto: &str, fs_type: FsType, fs: alloc::boxed::Box<dyn crate::fs::SistemaDeFicheros>,
                          mut info: MontajeDispositivo) -> Result<u64, (i32, String)> {
    // La tabla antes del cerrojo: `montajes()` también lo toma.
    let puntos = montajes();
    let mut d = DISPOSITIVOS.lock();
    comprobar_libre_en(&d, &puntos, &info)?;
    let id = {
        let mut g = VFS.lock();
        if g.count >= MAX_MOUNTS { None } else {
            let mut fs = fs;
            fs.fijar_montaje(punto);
            let idx = g.count;
            let id = g.mount_id(punto, fs_type);
            if id.is_some() { g.genericos[idx] = Some(fs); }
            id
        }
    };
    let Some(id) = id else {
        return Err((16, alloc::format!("la tabla de montajes está llena ({} montajes)", MAX_MOUNTS)));
    };
    info.id = id;
    d.push(info);
    Ok(id)
}

/// [T-090] El montaje con dispositivo de id `id`, si lo es.
pub fn dispositivo_de_montaje(id: u64) -> Option<MontajeDispositivo> {
    DISPOSITIVOS.lock().iter().find(|m| m.id == id).cloned()
}

/// [2.1.0] `st_dev` del sistema de ficheros que sirve `path`: makedev(0, 16+i),
/// con i el índice del montaje. Hasta 2.1.0 todos los ficheros tenían st_dev 0:
/// GNU df/find/cp no distinguían /boot ni /tmp de la raíz (y dos ficheros de
/// sistemas distintos con el mismo inodo parecían el mismo). Coincide con el
/// MAJ:MIN de `/proc/self/mountinfo`.
pub fn st_dev_de(path: &str) -> u64 {
    let Some(g) = tomar_vfs_lectura() else { return 0 };
    let (_, i) = g.resolve_fs(path);
    drop(g);
    if i == usize::MAX { 0 } else { 16 + i as u64 }
}

/// [T-158] Montajes que no viven en la tabla de rutas del VFS (los sirve el
/// propio núcleo por prefijo) pero son montajes como los demás: tienen id del
/// mismo contador, padre, tipo y origen, y salen en `mountinfo`, `/proc/mounts`,
/// `statmount` y `listmount`. (punto, tipo, origen, opciones, MAJ:MIN).
const MONTAJES_DEL_NUCLEO: [(&str, &str, &str, &str, u32); 2] = [
    ("/proc", "proc", "proc", "rw,nosuid,nodev,noexec,relatime", 0),
    ("/dev", "devtmpfs", "devfs", "rw,nosuid,relatime", 5),
];
/// Ids de `MONTAJES_DEL_NUCLEO`, tomados de `SIGUIENTE_ID_MONTAJE` una sola vez
/// (0 = sin registrar todavía).
static IDS_DEL_NUCLEO: [core::sync::atomic::AtomicU64; 2] =
    [core::sync::atomic::AtomicU64::new(0), core::sync::atomic::AtomicU64::new(0)];

/// [T-158] Da id a `/proc` y `/dev`. `kmain` lo llama antes del primer montaje;
/// si nadie lo ha llamado, lo hace la primera lectura de la tabla. Un id que
/// pierde la carrera se queda sin usar: nunca se reutiliza.
pub fn registrar_montajes_del_nucleo() {
    use core::sync::atomic::Ordering;
    for celda in IDS_DEL_NUCLEO.iter() {
        if celda.load(Ordering::Acquire) == 0 {
            let id = SIGUIENTE_ID_MONTAJE.fetch_add(1, Ordering::Relaxed);
            let _ = celda.compare_exchange(0, id, Ordering::AcqRel, Ordering::Acquire);
        }
    }
}

/// [T-158] Un montaje tal como lo cuentan `/proc/self/mountinfo`, `/proc/mounts`,
/// `statmount` y `listmount`, que salen todos de `montajes()`.
pub struct Montaje {
    /// Id estable: el de la tabla (`SIGUIENTE_ID_MONTAJE`), nunca reutilizado.
    pub id: u64,
    /// Montaje que contiene su punto (prefijo más largo); la raíz es su propio padre.
    pub padre: u64,
    pub punto: String,
    pub tipo: &'static str,
    pub origen: String,
    pub opciones: String,
    /// Opciones del superbloque (última columna de `mountinfo`).
    pub opciones_sb: String,
    pub dev_menor: u32,
}

/// [T-158] La tabla de montajes entera, la única fuente de las cuatro vistas:
/// la raíz primero, luego los de la tabla del VFS en su orden y al final los
/// del núcleo. Antes `mountinfo` se inventaba los ids (20, 21…) y no casaban
/// con los de `statmount`/`listmount`.
pub fn montajes() -> Vec<Montaje> {
    use core::sync::atomic::Ordering;
    if IDS_DEL_NUCLEO.iter().any(|c| c.load(Ordering::Acquire) == 0) {
        registrar_montajes_del_nucleo();
    }
    let guard = VFS.lock();
    let mut tabla: Vec<(usize, u64, String, &'static str)> = Vec::new();
    for i in 0..guard.count {
        let plen = guard.table[i].path_len;
        if let Ok(p) = core::str::from_utf8(&guard.table[i].path[..plen]) {
            let t = match guard.table[i].fs_type {
                FsType::Fat32 => "vfat",
                FsType::RamFs => "ramfs",
                FsType::Ext2  => "ext2",
            };
            tabla.push((i, guard.table[i].id, String::from(p), t));
        }
    }
    drop(guard);
    // La raíz primero, como en Linux.
    tabla.sort_by_key(|(_, _, p, _)| if p == "/" { 0 } else { 1 });
    let mut v: Vec<Montaje> = Vec::new();
    let disp = DISPOSITIVOS.lock().clone();
    for (i, id, p, t) in tabla {
        // [T-090] Los de `mount(2)` con dispositivo llevan su nodo y sus
        // opciones; el motivo de un solo lectura automático va en las del
        // superbloque, sin espacios (mountinfo separa por ellos).
        let (origen, sb, opciones_sb) = match disp.iter().find(|m| m.id == id) {
            Some(m) => {
                let ro = if m.solo_lectura { "ro" } else { "rw" };
                let osb = match &m.motivo_ro {
                    Some(mo) => alloc::format!("ro,portix_ro_auto={}",
                        mo.replace(": ", ":").replace(", ", "+").replace(" (", "(").replace(' ', "_").replace(',', "+")),
                    None => String::from(ro),
                };
                (m.origen.clone(), ro, osb)
            }
            None => {
                let sb = if p == "/boot" { "ro" } else { "rw" };
                (origen_de(&p).unwrap_or_else(|| String::from(t)), sb, String::from(sb))
            }
        };
        v.push(Montaje {
            id, padre: id, opciones: alloc::format!("{},relatime", sb), opciones_sb,
            punto: p, tipo: t, origen, dev_menor: 16 + i as u32,
        });
    }
    for (k, (punto, tipo, origen, opciones, menor)) in MONTAJES_DEL_NUCLEO.iter().enumerate() {
        let id = IDS_DEL_NUCLEO[k].load(Ordering::Acquire);
        if id == 0 { continue; }
        v.push(Montaje {
            id, padre: id, punto: String::from(*punto), tipo: *tipo, origen: String::from(*origen),
            opciones: String::from(*opciones), opciones_sb: String::from("rw"), dev_menor: *menor,
        });
    }
    let contiene = |padre: &str, hijo: &str| -> bool {
        if padre == hijo { return false; }
        if padre == "/" { return hijo.starts_with('/'); }
        hijo.len() > padre.len() && hijo.starts_with(padre) && hijo.as_bytes()[padre.len()] == b'/'
    };
    let padres: Vec<u64> = v.iter().map(|m| {
        v.iter().filter(|q| contiene(&q.punto, &m.punto))
            .max_by_key(|q| q.punto.len()).map(|q| q.id).unwrap_or(m.id)
    }).collect();
    for (m, pd) in v.iter_mut().zip(padres) { m.padre = pd; }
    v
}

/// [T-103] (id, padre, punto, tipo) de cada montaje, ordenados por id. Lo leen
/// `statmount` y `listmount`; desde T-158 sale de `montajes()`, como
/// `mountinfo`, e incluye `/proc` y `/dev`.
pub fn montajes_con_id() -> Vec<(u64, u64, String, &'static str)> {
    let mut out: Vec<(u64, u64, String, &'static str)> =
        montajes().into_iter().map(|m| (m.id, m.padre, m.punto, m.tipo)).collect();
    out.sort_by_key(|(id, _, _, _)| *id);
    out
}

/// Contenido real de `/proc/mounts` (formato de Linux: origen, punto, tipo,
/// opciones, 0 0). Hasta 2.0.0 era un texto fijo que decía `/` en FAT32.
pub fn proc_mounts() -> String {
    let mut out = String::new();
    for m in montajes() {
        out.push_str(&alloc::format!("{} {} {} {} 0 0\n", m.origen, m.punto, m.tipo, m.opciones));
    }
    out
}

/// `/proc/self/mountinfo` (formato de Linux): lo que leen GNU df y findmnt.
/// `ID PADRE MAJ:MIN RAIZ PUNTO OPCIONES - TIPO ORIGEN OPCIONES_SB`, con los
/// mismos ids y padres que `statmount`/`listmount` (T-158).
pub fn proc_mountinfo() -> String {
    let mut out = String::new();
    for m in montajes() {
        out.push_str(&alloc::format!("{} {} 0:{} / {} {} - {} {} {}\n",
            m.id, m.padre, m.dev_menor, m.punto, m.opciones, m.tipo, m.origen, m.opciones_sb));
    }
    out
}

static MODO_DEGRADADO: core::sync::atomic::AtomicBool = core::sync::atomic::AtomicBool::new(false);
pub fn marcar_modo_degradado() { MODO_DEGRADADO.store(true, core::sync::atomic::Ordering::Relaxed); }
pub fn en_modo_degradado() -> bool { MODO_DEGRADADO.load(core::sync::atomic::Ordering::Relaxed) }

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

pub fn list_mounts() -> Vec<(String, &'static str)> {
    let guard = VFS.lock();
    let mut list = Vec::new();
    list.push((String::from("/"), "fat32"));
    for i in 0..guard.count {
        let plen = guard.table[i].path_len;
        if let Ok(p) = core::str::from_utf8(&guard.table[i].path[..plen]) {
            let tname = match guard.table[i].fs_type {
                FsType::Fat32 => "fat32",
                FsType::RamFs => "ramfs",
                FsType::Ext2  => "ext2",
            };
            list.push((String::from(p), tname));
        }
    }
    list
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
/// (`bkl::intento_activo`) no se espera: si está ocupado, el intento se aborta.
fn tomar_vfs() -> Option<crate::arch::spinlock::RwSpinGuard<'static, VfsState>> {
    if crate::arch::bkl::intento_activo() {
        // Espera acotada (el dueño suele ser otro `stat` de unos cientos de
        // ciclos): nunca indefinida con IF=0, el dueño podría estar esperando
        // el acuse de TLB de esta CPU. Agotada, el intento se repite con el
        // cerrojo grande.
        for _ in 0..INTENTOS_VFS {
            if let Some(g) = VFS.try_lock() { return Some(g); }
            core::hint::spin_loop();
        }
        crate::arch::bkl::abortar_intento();
        None
    } else {
        Some(VFS.lock())
    }
}

/// [2.2.0] El VFS compartido con otras CPU: sólo lo que admite lectores
/// simultáneos (la tabla de montajes y los sistemas con
/// `metadatos_concurrentes`). No da acceso a la ramfs ni a nada `&mut`.
struct VfsLectura(crate::arch::spinlock::RwSpinLectura<'static, VfsState>);
impl VfsLectura {
    fn resolve_fs(&self, path: &str) -> (FsType, usize) { self.0.resolve_fs(path) }
    fn tiene_generico(&self, idx: usize) -> bool { self.0.genericos[idx].is_some() }
    fn concurrente(&self, idx: usize) -> Option<&dyn crate::fs::SistemaDeFicheros> {
        let fs = self.0.genericos[idx].as_ref()?;
        if fs.metadatos_concurrentes() { Some(fs.as_ref()) } else { None }
    }
}

/// Como `tomar_vfs`, compartido.
fn tomar_vfs_lectura() -> Option<VfsLectura> {
    if crate::arch::bkl::intento_activo() {
        for _ in 0..INTENTOS_VFS {
            if let Some(g) = VFS.try_read() { return Some(VfsLectura(g)); }
            core::hint::spin_loop();
        }
        crate::arch::bkl::abortar_intento();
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
    if r.is_none() && crate::arch::bkl::intento_abortado() { return None; }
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

/// Tick en que vence el primer volcado pendiente (`u64::MAX` = nada pendiente).
static VOLCADO_VENCE: core::sync::atomic::AtomicU64 = core::sync::atomic::AtomicU64::new(u64::MAX);

/// Lo llama el sistema de ficheros (con el VFS tomado) al dejar cambios sin volcar.
pub fn anunciar_volcado(vence: u64) {
    VOLCADO_VENCE.fetch_min(vence, core::sync::atomic::Ordering::SeqCst);
}

/// ¿Hay cambios en memoria sin volcar en algún sistema?
#[inline]
pub fn volcado_pendiente() -> bool {
    VOLCADO_VENCE.load(core::sync::atomic::Ordering::Relaxed) != u64::MAX
}

/// [2.2.0] ¿Hay un volcado vencido? (sin hacerlo).
#[inline]
pub fn volcado_vencido() -> bool {
    let vence = VOLCADO_VENCE.load(core::sync::atomic::Ordering::Relaxed);
    vence != u64::MAX && crate::time::pit::ticks() >= vence
}

/// Vuelca lo que ya venció. Sólo con el cerrojo grande en la mano y el VFS
/// libre: si alguien lo tiene (está dentro de una operación de ficheros, quizá
/// esta misma CPU más arriba en la pila) se deja para la próxima vez.
pub fn volcar_si_vencido() {
    let vence = VOLCADO_VENCE.load(core::sync::atomic::Ordering::Relaxed);
    if vence == u64::MAX || crate::time::pit::ticks() < vence { return; }
    if !crate::arch::bkl::soy_dueno() { return; }
    let Some(mut g) = VFS.try_lock() else { return; };
    VOLCADO_VENCE.store(u64::MAX, core::sync::atomic::Ordering::SeqCst);
    let ahora = crate::time::pit::ticks();
    for fs in g.genericos.iter_mut().flatten() {
        if let Some(siguiente) = fs.volcar_vencido(ahora) { anunciar_volcado(siguiente); }
    }
}

/// Vuelca ya todo lo pendiente de todos los sistemas montados (`sync(2)`,
/// apagado, antes de E/S cruda al disco). Devuelve el primer error.
pub fn sincronizar_todos() -> Result<(), i32> {
    let mut g = VFS.lock();
    VOLCADO_VENCE.store(u64::MAX, core::sync::atomic::Ordering::SeqCst);
    let mut r = Ok(());
    for fs in g.genericos.iter_mut().flatten() {
        if let Err(e) = fs.sincronizar() { if r.is_ok() { r = Err(e); } }
    }
    r
}

/// [T-179] `/proc/sys/vm/drop_caches`: descarta la caché de bloques (y la de
/// rutas) de cada sistema montado. Sólo hay copias limpias: lo sucio vive en
/// el lote de ext2 hasta el volcado y no se toca, como en Linux.
pub fn descartar_caches() {
    let mut g = VFS.lock();
    for fs in g.genericos.iter_mut().flatten() { fs.descartar_cache_bloques(); }
}

/// Como `sincronizar_todos`, sin esperar por el VFS (apagado, reinicio).
pub fn sincronizar_todos_si_libre() {
    let Some(mut g) = VFS.try_lock() else { return; };
    VOLCADO_VENCE.store(u64::MAX, core::sync::atomic::Ordering::SeqCst);
    for fs in g.genericos.iter_mut().flatten() { let _ = fs.sincronizar(); }
}

/// Como `sincronizar_todos`, pero sólo si hay algo pendiente (barato si no).
/// Antes de leer o escribir el disco por debajo del sistema de ficheros: lo
/// que se lea debe ser lo que el sistema de ficheros ya escribió.
pub fn volcar_pendientes() {
    if volcado_pendiente() { let _ = sincronizar_todos(); }
}

/// [CICLO 51] Verificador de invariantes de TODOS los sistemas montados bajo
/// el contrato. Devuelve (punto de montaje, tipo, informe).
/// [2.2.0] Antes vuelca lo pendiente: se verifica lo que hay en el disco (el
/// runner pasa después `e2fsck` del anfitrión sobre la imagen).
pub fn verificar_todos() -> Vec<(String, &'static str, crate::fs::InformeVerificacion)> {
    volcar_pendientes();
    let mut g = VFS.lock();
    let mut salida = Vec::new();
    let n = g.count;
    let mut ram_hecho = false;
    for i in 0..n {
        let plen = g.table[i].path_len;
        let ruta = String::from(core::str::from_utf8(&g.table[i].path[..plen]).unwrap_or("?"));
        let tipo = g.table[i].fs_type;
        if g.genericos[i].is_some() {
            if let Some(fs) = g.genericos[i].as_mut() {
                let tnombre = fs.tipo();
                if let Ok(inf) = fs.verificar() { salida.push((ruta, tnombre, inf)); }
            }
        } else if tipo == FsType::RamFs && !ram_hecho {
            ram_hecho = true;
            if let Some(ram) = g.ramfs.as_mut() {
                let inf = crate::fs::SistemaDeFicheros::verificar(ram).unwrap_or_default();
                salida.push((ruta, "ramfs", inf));
            }
        }
    }
    salida
}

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
