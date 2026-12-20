// kernel/src/fs/fat_adaptador.rs — [CICLO 51 / L3c] la partición FAT32 de
// arranque bajo el contrato `FileSystem`, de SOLO LECTURA, montada en
// `/boot`. Contiene el cargador (boot.bin, stage2.bin), el núcleo (kernel.bin)
// y el cargador UEFI; es lo que un Linux llamaría la partición de arranque.
//
// Toda escritura devuelve EROFS: el contenido de /boot lo produce la imagen
// (scripts/build.py) y el instalador, nunca el sistema en marcha.
//
// Implementación: cada operación monta el volumen (`Fat32Volume::mount`, que
// solo lee el BPB) sobre el dispositivo 0 del registro, como hace el resto del
// núcleo. El coste es una lectura de sector por operación; aceptable para una
// partición de arranque que se consulta rara vez.

// Sin deuda de `// SAFETY:` (RFC-0024, regla 7; T-214): clippy vigila que siga así.
#![deny(clippy::undocumented_unsafe_blocks)]
use alloc::string::String;
use alloc::vec::Vec;
use crate::drivers::storage::fat32::{DirEntryInfo, Fat32Volume};
use crate::drivers::storage::registry;
use super::{errno, DirEntry, VerifyReport, Metadata, FsResult, FileSystem};

pub struct FatReadOnly {
    prefix: String,
    device: usize,
    /// [2.1.1] Cadena de clústeres del último fichero leído: (ruta, primer
    /// clúster, tamaño, cadena). Sin ella cada `read` recorría la FAT desde el
    /// principio y copiar `kernel.bin` costaba minutos. Si el fichero se
    /// reescribe (desde la consola) cambian el primer clúster o el tamaño.
    cache: Option<(String, u32, u32, Vec<u32>)>,
}

impl FatReadOnly {
    pub fn new(device: usize) -> Self {
        FatReadOnly { prefix: String::from("/boot"), device, cache: None }
    }

    /// Ruta relativa al punto de montaje, sin barras sobrantes ("" = raíz).
    fn relative<'a>(&self, path: &'a str) -> &'a str {
        let r = path.trim_end_matches('/');
        let r = if r.starts_with(self.prefix.as_str()) { &r[self.prefix.len()..] } else { r };
        r.trim_start_matches('/')
    }

    fn with_volume<R>(&self, f: impl FnOnce(&mut Fat32Volume) -> FsResult<R>) -> FsResult<R> {
        registry::with_device(self.device, |d| match d {
            Some(drive) => match Fat32Volume::mount(drive) {
                Ok(mut vol) => f(&mut vol),
                Err(_) => Err(errno::EIO),
            },
            None => Err(errno::EIO),
        })
    }

    /// Entrada FAT de `rel` (None = raíz del volumen).
    fn lookup(vol: &mut Fat32Volume, rel: &str) -> FsResult<Option<DirEntryInfo>> {
        if rel.is_empty() { return Ok(None); }
        let root = vol.root_cluster();
        let (dir, name) = crate::drivers::storage::fat32::resolve_path(vol, root, rel).map_err(|_| errno::ENOENT)?;
        if name.is_empty() { return Ok(None); }
        match vol.find_entry(dir, name) {
            Ok(e) => Ok(Some(e)),
            Err(_) => Err(errno::ENOENT),
        }
    }

    fn meta_of(e: &DirEntryInfo, ino: u64) -> Metadata {
        let mode = if e.is_dir { 0o040555 } else { 0o100555 };
        let size = if e.is_dir { 4096 } else { e.size as u64 };
        Metadata { mode, uid: 0, gid: 0, size, ino, nlink: 1, mtime: e.mtime, atime: e.mtime, ctime: e.mtime, blocks: (size + 511) / 512 }
    }
}

impl FileSystem for FatReadOnly {
    fn kind(&self) -> &'static str { "fat32-ro" }
    fn read_only(&self) -> bool { true }
    fn mount_point(&self) -> &str { &self.prefix }
    fn set_mount_point(&mut self, prefix: &str) { self.prefix = String::from(prefix.trim_end_matches('/')); }

    fn metadata(&self, path: &str) -> FsResult<Metadata> {
        let rel = self.relative(path);
        self.with_volume(|vol| match Self::lookup(vol, rel)? {
            None => Ok(Metadata { mode: 0o040555, size: 4096, ino: 1, nlink: 2, blocks: 8, ..Default::default() }),
            Some(e) => Ok(Self::meta_of(&e, e.cluster as u64 + 2)),
        })
    }

    fn read(&mut self, path: &str, offset: u64, buf: &mut [u8]) -> FsResult<usize> {
        let rel = String::from(self.relative(path));
        let mut cache = self.cache.take();
        let r = self.with_volume(|vol| {
            let e = Self::lookup(vol, &rel)?.ok_or(errno::EISDIR)?;
            if e.is_dir { return Err(errno::EISDIR); }
            let size = e.size as u64;
            if offset >= size { return Ok(0); }
            let n = ((size - offset) as usize).min(buf.len());
            let valid = matches!(&cache, Some((r, c, t, _)) if *r == rel && *c == e.cluster && *t == e.size);
            if !valid {
                let chain = vol.chain(e.cluster).map_err(|_| errno::EIO)?;
                cache = Some((rel.clone(), e.cluster, e.size, chain));
            }
            let chain = &cache.as_ref().unwrap().3;
            vol.read_chain(chain, offset as usize, &mut buf[..n]).map_err(|_| errno::EIO)
        });
        self.cache = cache;
        r
    }

    fn write(&mut self, _path: &str, _d: u64, _data: &[u8]) -> FsResult<usize> { Err(errno::EROFS) }
    fn create(&mut self, _path: &str, _mode: u32) -> FsResult<()> { Err(errno::EROFS) }
    fn truncate(&mut self, _path: &str, _l: u64) -> FsResult<()> { Err(errno::EROFS) }
    fn unlink(&mut self, _path: &str) -> FsResult<()> { Err(errno::EROFS) }
    fn mkdir(&mut self, _path: &str, _mode: u32) -> FsResult<()> { Err(errno::EROFS) }
    fn rmdir(&mut self, _path: &str) -> FsResult<()> { Err(errno::EROFS) }
    fn rename(&mut self, _o: &str, _d: &str) -> FsResult<()> { Err(errno::EROFS) }
    fn symlink(&mut self, _d: &str, _r: &str) -> FsResult<()> { Err(errno::EROFS) }
    fn chmod(&mut self, _path: &str, _mode: u32) -> FsResult<()> { Err(errno::EROFS) }
    fn chown(&mut self, _path: &str, _uid: u32, _gid: u32) -> FsResult<()> { Err(errno::EROFS) }
    fn link(&mut self, _existing: &str, _new: &str) -> FsResult<()> { Err(errno::EPERM) }
    fn readlink(&self, _path: &str) -> FsResult<String> { Err(errno::EINVAL) }
    fn sync(&mut self) -> FsResult<()> { Ok(()) }

    fn read_dir(&self, path: &str) -> FsResult<Vec<DirEntry>> {
        let rel = self.relative(path);
        self.with_volume(|vol| {
            let cluster = match Self::lookup(vol, rel)? {
                None => vol.root_cluster(),
                Some(e) if e.is_dir => e.cluster,
                Some(_) => return Err(errno::ENOTDIR),
            };
            let mut output = Vec::new();
            output.push(DirEntry { name: String::from("."), mode: 0o040555, size: 4096, ino: cluster as u64 + 2 });
            output.push(DirEntry { name: String::from(".."), mode: 0o040555, size: 4096, ino: 1 });
            vol.list_dir(cluster, |e| {
                let n = e.name_str();
                if n == "." || n == ".." { return; }
                let m = Self::meta_of(e, e.cluster as u64 + 2);
                output.push(DirEntry { name: String::from(n), mode: m.mode, size: m.size, ino: m.ino });
            }).map_err(|_| errno::EIO)?;
            Ok(output)
        })
    }

    /// Invariantes mínimas de la partición de arranque: BPB montable, raíz
    /// listable y presencia del núcleo (`kernel.bin`).
    fn verify(&mut self) -> FsResult<VerifyReport> {
        let mut inf = VerifyReport::default();
        let r = self.with_volume(|vol| {
            let root = vol.root_cluster();
            let mut n = 0u64;
            vol.list_dir(root, |_| n += 1).map_err(|_| errno::EIO)?;
            let kernel = vol.find_entry(root, "kernel.bin").is_ok();
            Ok((n, kernel))
        });
        match r {
            Ok((n, kernel)) => {
                inf.inodes_checked = n;
                if !kernel { inf.inconsistencies.push(String::from("/boot sin kernel.bin")); }
            }
            Err(_) => inf.inconsistencies.push(String::from("FAT de arranque no montable")),
        }
        Ok(inf)
    }

    /// (libres, totales, tamaño de bloque) en clústeres, contados en la FAT.
    fn space_usage(&self) -> (u64, u64, u32) {
        self.with_volume(|vol| vol.namespace().map_err(|_| errno::EIO)).unwrap_or((0, 0, 512))
    }
}
