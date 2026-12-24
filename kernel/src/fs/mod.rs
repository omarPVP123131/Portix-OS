// kernel/src/fs/mod.rs — [CICLO 51 / lote 1] Capa única de sistemas de ficheros
//
// Hasta este ciclo cada syscall de `syscall/mod.rs` decidía ruta a ruta si un
// camino era ramfs, FAT32, devfs o procfs y hablaba con cada uno con su API
// propia (~70 bifurcaciones). Cualquier sistema de ficheros nuevo (ext2 RW,
// el destino del ciclo 51) habría exigido tocar las 70.
//
// Este módulo define UN contrato, `FileSystem`, que implementan los
// sistemas montados por el VFS, y UN tipo de descriptor (`FsFileInfo`, antes
// `FsFileInfo`) que sólo guarda ruta + posición + banderas: el descriptor no
// sabe a qué sistema pertenece, lo resuelve el VFS en cada operación.
//
// Convenciones:
//   • Las rutas que recibe el trait son ABSOLUTAS (como las guarda ramfs);
//     cada sistema conoce su prefijo de montaje (`mount_point`) y lo retira si
//     su formato interno trabaja con rutas relativas (ext2).
//   • Los errores son `errno` POSITIVOS (`Err(libc::ENOENT)`); el syscall los
//     niega al devolverlos. Nada de `-1` genérico: cada operación distingue
//     ENOENT / EEXIST / ENOTDIR / EISDIR / ENOTEMPTY / ENOSPC / EINVAL.
//   • `verificar()` es el verificador de invariantes interno (compromiso 1 del
//     ciclo 51): cada sistema comprueba su propia coherencia y devuelve un
//     informe; la recertificación lo contrasta con `e2fsck` del host.

use alloc::string::String;
use alloc::vec::Vec;

pub mod errno {
    pub const EPERM: i32 = 1;
    pub const ENOENT: i32 = 2;
    pub const EIO: i32 = 5;
    pub const EBADF: i32 = 9;
    pub const EEXIST: i32 = 17;
    pub const ENOTDIR: i32 = 20;
    pub const EISDIR: i32 = 21;
    pub const EINVAL: i32 = 22;
    pub const EFBIG: i32 = 27;
    pub const ENOSPC: i32 = 28;
    pub const EROFS: i32 = 30;
    pub const ENAMETOOLONG: i32 = 36;
    pub const ENOTEMPTY: i32 = 39;
    pub const EMLINK: i32 = 31;
    pub const ENOSYS: i32 = 38;
    pub const ELOOP: i32 = 40;
}

pub type FsResult<T> = Result<T, i32>;

/// Metadatos de una entrada (lo que `stat` necesita).
#[derive(Clone, Copy, Debug, Default)]
pub struct Metadata {
    pub mode: u32,      // S_IFMT | permisos
    pub uid: u32,
    pub gid: u32,
    pub size: u64,
    pub ino: u64,
    pub nlink: u32,
    pub mtime: u64,
    /// [T-172] Último acceso y último cambio del inodo (época UNIX, s). Antes
    /// sólo había mtime y `stat` lo repetía en los tres campos.
    pub atime: u64,
    pub ctime: u64,
    pub blocks: u64,   // en unidades de 512 B
}

impl Metadata {
    pub fn is_dir(&self) -> bool { self.mode & 0o170000 == 0o040000 }
    pub fn is_symlink(&self) -> bool { self.mode & 0o170000 == 0o120000 }
    pub fn is_regular(&self) -> bool { self.mode & 0o170000 == 0o100000 }
}

/// Entrada de directorio tal como la devuelve `read_dir`.
#[derive(Clone, Debug)]
pub struct DirEntry {
    pub name: String,
    pub mode: u32,
    pub size: u64,
    pub ino: u64,
}

impl DirEntry {
    pub fn is_dir(&self) -> bool { self.mode & 0o170000 == 0o040000 }
}

/// Informe del verificador de invariantes de un sistema de ficheros.
#[derive(Clone, Debug, Default)]
pub struct VerifyReport {
    pub inodes_checked: u64,
    pub blocks_checked: u64,
    pub inconsistencies: Vec<String>,
}

impl VerifyReport {
    pub fn is_clean(&self) -> bool { self.inconsistencies.is_empty() }
}

/// Contrato único de un sistema de ficheros montado.
pub trait FileSystem: Send {
    /// Nombre del tipo ("ramfs", "ext2", ...).
    fn kind(&self) -> &'static str;
    /// Prefijo de montaje absoluto ("/tmp"). Se fija al montar.
    fn mount_point(&self) -> &str;
    fn set_mount_point(&mut self, prefix: &str);

    fn metadata(&self, path: &str) -> FsResult<Metadata>;
    /// [2.2.0] `metadata`/`symlink_metadata` admiten llamadas simultáneas
    /// desde varias CPU (con el cerrojo del VFS compartido): el tipo es `Sync`
    /// y su estado interno de `&self` va con cerrojos propios. Por defecto no.
    fn concurrent_metadata(&self) -> bool { false }
    /// [T-187] El sistema está montado de solo lectura: `access` con W_OK da
    /// EROFS antes de mirar los permisos (`sb_permission` de Linux). Por
    /// defecto no.
    fn read_only(&self) -> bool { false }
    /// [T-002] lstat(2): metadatos del propio nodo sin seguir un enlace simbólico final.
    fn symlink_metadata(&self, path: &str) -> FsResult<Metadata> { self.metadata(path) }
    fn read(&mut self, path: &str, offset: u64, buf: &mut [u8]) -> FsResult<usize>;
    /// [2.2.0] `read` con `&self`, para sistemas con `concurrent_metadata`
    /// cuya lectura sólo toca cachés con cerrojo propio. `None`: no lo admite.
    fn read_shared(&self, _path: &str, _offset: u64, _buf: &mut [u8]) -> Option<FsResult<usize>> { None }
    /// [T-073, RFC-0008] Operaciones POR INODO para ficheros ya abiertos: el
    /// descriptor guardó la identidad (montaje, inodo) al abrir y `read`/
    /// `write`/`fstat` la usan directamente, sin resolver la ruta otra vez.
    /// `None`: el sistema no las admite (el llamante cae al camino por ruta).
    /// Un inodo con `nlink == 0` (borrado mientras estaba abierto) da `ENOENT`.
    fn read_by_ino(&self, _ino: u64, _offset: u64, _buf: &mut [u8]) -> Option<FsResult<usize>> { None }
    fn write_by_ino(&mut self, _ino: u64, _offset: u64, _data: &[u8]) -> Option<FsResult<usize>> { None }
    fn metadata_by_ino(&self, _ino: u64) -> Option<FsResult<Metadata>> { None }
    fn write(&mut self, path: &str, offset: u64, data: &[u8]) -> FsResult<usize>;
    fn create(&mut self, path: &str, mode: u32) -> FsResult<()>;
    fn truncate(&mut self, path: &str, length: u64) -> FsResult<()>;
    fn unlink(&mut self, path: &str) -> FsResult<()>;
    fn mkdir(&mut self, path: &str, mode: u32) -> FsResult<()>;

    /// [D-Bus] Crea un nodo especial de tipo socket en la ruta indicada, con
    /// los permisos `mode` (ya con la umask aplicada, T-223). Ok(true) si lo
    /// creó, Ok(false) si la ruta ya existía.
    ///
    /// [T-223] Por defecto, EPERM: un sistema que no sabe representarlo hace
    /// fallar el bind, como Linux cuando el nodo no se puede crear. Antes
    /// devolvía Ok(false) y el bind salía bien sin nodo detrás.
    fn create_socket_node(&mut self, _path: &str, _mode: u32) -> FsResult<bool> { Err(errno::EPERM) }
    fn rmdir(&mut self, path: &str) -> FsResult<()>;
    fn read_dir(&self, path: &str) -> FsResult<Vec<DirEntry>>;
    fn rename(&mut self, source: &str, dest: &str) -> FsResult<()>;
    fn symlink(&mut self, dest: &str, path: &str) -> FsResult<()>;
    fn readlink(&self, path: &str) -> FsResult<String>;
    fn chmod(&mut self, path: &str, mode: u32) -> FsResult<()>;
    /// [T-001] chown(2): uid/gid = u32::MAX significa "no cambiar".
    fn chown(&mut self, path: &str, uid: u32, gid: u32) -> FsResult<()>;
    /// [T-172] utimensat(2): fija atime y/o mtime (época UNIX en segundos;
    /// `None` = no tocar, el UTIME_OMIT de Linux) y pone ctime a la hora
    /// actual. `seguir`: si la ruta acaba en un enlace simbólico, se cambia su
    /// destino (sin AT_SYMLINK_NOFOLLOW). Los permisos los mira la llamada.
    /// Por defecto EROFS: el sistema no guarda fechas que se puedan cambiar
    /// (la FAT de /boot se monta de solo lectura).
    fn set_times(&mut self, _path: &str, _atime: Option<u64>, _mtime: Option<u64>, _follow: bool) -> FsResult<()> {
        Err(errno::EROFS)
    }
    /// [T-001] link(2): enlace duro `new_path` -> inodo de `existing`.
    /// EPERM si `existing` es un directorio, EEXIST si `new_path` ya existe.
    fn link(&mut self, existing: &str, new_path: &str) -> FsResult<()>;
    /// Vuelca a disco lo pendiente y ESPERA a que termine. ramfs: no-op.
    fn sync(&mut self) -> FsResult<()>;
    /// [2.2.0] `fsync`/`fdatasync`: lo necesario para que el fichero (datos y
    /// metadatos) sobreviva, sin las copias de respaldo del volumen. Por
    /// defecto, lo mismo que `sync`.
    fn sync_file(&mut self) -> FsResult<()> { self.sync() }
    /// [2.2.0] Volcado diferido: si el plazo de lo pendiente ya venció
    /// (`ahora`, en ticks), lo vuelca. Devuelve el plazo de lo que quede.
    fn flush_due(&mut self, _now: u64) -> Option<u64> { None }
    /// [2.2.0] Hay cambios en memoria que aún no están en el disco.
    fn flush_pending(&self) -> bool { false }
    /// [2.2.0] Contador que cambia con CUALQUIER modificación del volumen (un
    /// bloque escrito o modificado), para cachés que dependen del contenido de
    /// un fichero (la de imágenes ELF de `execve`). `None`: el sistema no lo
    /// lleva y no se cachea nada suyo.
    fn generation(&self) -> Option<u64> { None }
    /// Verificador de invariantes interno.
    fn verify(&mut self) -> FsResult<VerifyReport>;
    /// Bloques libres/totales y tamaño de bloque, para `statvfs`.
    fn space_usage(&self) -> (u64, u64, u32);
    /// [T-001] (aciertos, fallos, bytes) de la caché de bloques; `None` si el
    /// sistema no tiene disco detrás (ramfs).
    fn block_cache(&self) -> Option<(u64, u64, usize)> { None }
    /// [T-001] Descarta la caché de bloques (segura: es de escritura inmediata).
    /// Lo usa `bench` para medir una lectura realmente fría.
    fn drop_block_cache(&mut self) {}
}

pub mod ramfs_adapter;
pub mod ext2;
pub mod fat_adapter;
pub mod open_file;
