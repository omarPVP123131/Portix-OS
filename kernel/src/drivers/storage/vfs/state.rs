//! Estado del VFS: tabla de montajes y enlaces universales.
//!
//! Separado de `drivers/storage/vfs.rs` sin cambios en el código (T-263).

use super::*;

pub(super) struct VfsState {
    pub(super) table: [MountEntry; MAX_MOUNTS],
    pub(super) count: usize,
    pub(super) ramfs: Option<RamFs>,
    /// [CICLO 51] sistemas montados bajo el contrato `SistemaDeFicheros`
    /// (ext2 y sucesores), indexados igual que `table`.
    pub(super) genericos: [Option<alloc::boxed::Box<dyn crate::fs::SistemaDeFicheros>>; MAX_MOUNTS],
    symlinks: [UniversalSymlink; MAX_SYMLINKS],
    symlink_count: usize,
}

impl VfsState {
    pub(super) const fn new() -> Self {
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

    pub(super) fn mount(&mut self, path: &str, fs_type: FsType) -> bool { self.mount_id(path, fs_type).is_some() }

    /// Como `mount`, con el id del montaje nuevo.
    pub(super) fn mount_id(&mut self, path: &str, fs_type: FsType) -> Option<u64> {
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
    pub(super) fn unmount(&mut self, path: &str) -> Option<u64> {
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

    pub(super) fn create_symlink(&mut self, target: &str, linkpath: &str) -> bool {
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

    pub(super) fn readlink(&self, linkpath: &str) -> Option<String> {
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
    pub(super) fn resolve_fs(&self, path: &str) -> (FsType, usize) {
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
pub(super) static VFS: crate::arch::spinlock::RwSpin<VfsState> = crate::arch::spinlock::RwSpin::new(VfsState::new());
