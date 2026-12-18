//! [T-170, RFC-0025] Atributos extendidos (`setxattr`, `getxattr`,
//! `listxattr`, `removexattr` y sus variantes `l*` y `f*`).
//!
//! Antes eran una tabla cuya clave era un hash de la ruta tal como llegaba (o,
//! en las `f*xattr`, el NÚMERO de fd: el fd 3 de dos procesos compartía
//! atributos), sin ninguna comprobación de permisos: cualquiera ponía
//! `trusted.*` o `security.*` en ficheros de root. El nombre se leía además
//! como una ruta (relativa al cwd).
//!
//! Ahora, como Linux (decisión del 2026-12-08):
//! - La clave es el inodo: (st_dev, st_ino). Renombrar el fichero conserva sus
//!   atributos, un enlace duro ve los mismos y borrar el último enlace (o el
//!   directorio) los borra: `sys_unlink`, `sys_rmdir` y `sys_rename` (sobre un
//!   destino que existe) llaman a [`forget_removed_inode`].
//! - Espacios de nombres: `user.*` exige permiso de lectura (para leer) o de
//!   escritura (para cambiar) sobre el fichero y solo vale en ficheros
//!   regulares y directorios (en un directorio con el bit sticky, solo su
//!   dueño); `trusted.*` es solo de root (los demás ni lo ven: ENODATA y
//!   fuera de la lista); `security.*` lo lee cualquiera y solo root lo cambia;
//!   `system.*` (ACL POSIX) y cualquier otro prefijo dan EOPNOTSUPP.
//! - Solo los sistemas que pueden guardarlos (ext2 y ramfs). En FAT, procfs,
//!   devfs, la consola, tuberías y sockets, lo que pasa los permisos da
//!   EOPNOTSUPP (`user.*` en algo que no es un fichero regular ni un
//!   directorio ya da EPERM al cambiarlo y ENODATA al leerlo, como Linux).
//!
//! Límites de Portix: los atributos viven en memoria (no se escriben en el
//! inodo de ext2, se pierden al reiniciar); como mucho [`MAX_ENTRIES`] en
//! total, nombres de hasta [`MAX_NAME_LEN`] bytes (ERANGE si es más largo) y
//! valores de hasta [`MAX_VALUE_LEN`] (EINVAL). Un fichero abierto y borrado
//! pierde los atributos al borrarlo, no al cerrar el último descriptor.

// Sin deuda de `// SAFETY:` (RFC-0024, regla 7; T-214): clippy vigila que siga así.
#![deny(clippy::undocumented_unsafe_blocks)]

use alloc::vec::Vec;

use super::{
    fstat_interno, lstat_path_internal, read_user_path, stat_path_internal, verify_user_buffer, verify_user_string,
    Credencial, Stat,
};
use crate::arch::Spinlock;
use crate::drivers::storage::vfs;
use crate::mem::paging;
use crate::process::{self, FdType};

pub const MAX_ENTRIES: usize = 64;
pub const MAX_NAME_LEN: usize = 64;
pub const MAX_VALUE_LEN: usize = 128;

const EPERM: i32 = -1;
const ENOENT: i32 = -2;
const EBADF: i32 = -9;
const ENOMEM: i32 = -12;
const EACCES: i32 = -13;
const EFAULT: i32 = -14;
const EEXIST: i32 = -17;
const EINVAL: i32 = -22;
const ENOSPC: i32 = -28;
const EROFS: i32 = -30;
const ERANGE: i32 = -34;
const ENODATA: i32 = -61;
const EOPNOTSUPP: i32 = -95;

const XATTR_CREATE: i32 = 1;
const XATTR_REPLACE: i32 = 2;

const MAY_WRITE: u32 = 2;
const MAY_READ: u32 = 4;

const S_IFMT: u32 = 0o170000;
const S_IFREG: u32 = 0o100000;
const S_IFDIR: u32 = 0o040000;
const S_ISVTX: u32 = 0o1000;

#[derive(Clone, Copy)]
struct XattrEntry {
    dev: u64,
    ino: u64,
    name: [u8; MAX_NAME_LEN],
    name_len: usize,
    value: [u8; MAX_VALUE_LEN],
    value_len: usize,
}

impl XattrEntry {
    fn belongs_to(&self, dev: u64, ino: u64) -> bool {
        self.dev == dev && self.ino == ino
    }

    fn name(&self) -> &[u8] {
        &self.name[..self.name_len]
    }

    fn matches(&self, dev: u64, ino: u64, name: &[u8]) -> bool {
        self.belongs_to(dev, ino) && self.name() == name
    }
}

static XATTRS: Spinlock<[Option<XattrEntry>; MAX_ENTRIES]> = Spinlock::new([None; MAX_ENTRIES]);

#[derive(Clone, Copy, PartialEq, Eq)]
enum Namespace {
    User,
    Trusted,
    Security,
}

impl Namespace {
    /// El espacio de nombres de `name`: EOPNOTSUPP si no es uno que Portix
    /// guarde (`system.*` u otro prefijo) y EINVAL si no hay nada tras el prefijo.
    fn of(name: &[u8]) -> Result<Namespace, i32> {
        for (prefix, namespace) in [
            (&b"user."[..], Namespace::User),
            (&b"trusted."[..], Namespace::Trusted),
            (&b"security."[..], Namespace::Security),
        ] {
            if let Some(rest) = name.strip_prefix(prefix) {
                return if rest.is_empty() { Err(EINVAL) } else { Ok(namespace) };
            }
        }
        Err(EOPNOTSUPP)
    }
}

/// El inodo sobre el que actúa la llamada, con lo que hace falta para decidir
/// los permisos.
struct Target {
    dev: u64,
    ino: u64,
    mode: u32,
    uid: u32,
    gid: u32,
    read_only: bool,
    /// ¿Lo sirve un sistema que guarda atributos (ext2, ramfs)? Si no (FAT,
    /// procfs, devfs, la consola, tuberías, sockets), lo que pasa los permisos
    /// da EOPNOTSUPP, como un sistema de Linux sin manejadores de xattr.
    storable: bool,
}

impl Target {
    /// `path`: la ruta del VFS que sirve el inodo, si la hay.
    fn new(st: &Stat, path: Option<&str>) -> Target {
        let fs = path.filter(|p| vfs::es_ruta_fs(p))
            .and_then(|p| vfs::con_fs(p, |fs| (fs.tipo(), fs.solo_lectura())));
        let (storable, read_only) = match fs {
            Some(("ext2", read_only)) | Some(("ramfs", read_only)) => (true, read_only),
            Some((_, read_only)) => (false, read_only),
            None => (false, false),
        };
        Target { dev: st.st_dev, ino: st.st_ino, mode: st.st_mode, uid: st.st_uid, gid: st.st_gid, read_only, storable }
    }

    fn by_path(path_ptr: usize, follow: bool) -> Result<Target, i32> {
        if path_ptr == 0 || !verify_user_string(path_ptr, 256) {
            return Err(EFAULT);
        }
        let mut buf = [0u8; 256];
        let path = read_user_path(path_ptr, &mut buf).ok_or(EFAULT)?;
        if path.is_empty() {
            return Err(ENOENT);
        }
        let search = super::permiso_camino(&Credencial::ficheros(), path);
        if search != 0 {
            return Err(search);
        }
        let st = if follow { stat_path_internal(path) } else { lstat_path_internal(path) }
            .map_err(|e| if e < 0 { e } else { ENOENT })?;
        Ok(Target::new(&st, Some(path)))
    }

    fn by_fd(fd: i32) -> Result<Target, i32> {
        let st = fstat_interno(fd)?;
        let proc = process::current_process().ok_or(EBADF)?;
        let entry = process::fd_get(proc, fd as usize).ok_or(EBADF)?;
        let mut buf = [0u8; 256];
        let path = match entry.fd_type {
            FdType::FsFile(ref info) => {
                let len = info.path_len.min(info.path.len()).min(buf.len());
                buf[..len].copy_from_slice(&info.path[..len]);
                core::str::from_utf8(&buf[..len]).ok()
            }
            _ => None,
        };
        Ok(Target::new(&st, path))
    }

    fn is_regular_or_dir(&self) -> bool {
        matches!(self.mode & S_IFMT, S_IFREG | S_IFDIR)
    }

    /// `xattr_permission` de Linux más la regla de `security.*` de
    /// `cap_inode_setxattr`. Un atributo que no se puede ver da ENODATA al leer.
    /// Después, EOPNOTSUPP si el sistema no guarda atributos.
    fn check_access(&self, namespace: Namespace, want: u32) -> Result<(), i32> {
        let writing = want & MAY_WRITE != 0;
        if writing && self.read_only {
            return Err(EROFS);
        }
        let privileged = process::current_euid() == 0;
        match namespace {
            Namespace::Trusted if !privileged => return Err(if writing { EPERM } else { ENODATA }),
            Namespace::Security if writing && !privileged => return Err(EPERM),
            Namespace::Trusted | Namespace::Security => {}
            Namespace::User => {
                if !self.is_regular_or_dir() {
                    return Err(if writing { EPERM } else { ENODATA });
                }
                let cred = Credencial::ficheros();
                let sticky_dir = self.mode & S_IFMT == S_IFDIR && self.mode & S_ISVTX != 0;
                if writing && sticky_dir && cred.uid != 0 && cred.uid != self.uid {
                    return Err(EPERM);
                }
                if !cred.permite(self.mode, self.uid, self.gid, want) {
                    return Err(EACCES);
                }
            }
        }
        if self.storable { Ok(()) } else { Err(EOPNOTSUPP) }
    }

    /// ¿Ve quien llama este atributo en `listxattr`? (`trusted.*`, solo root.)
    fn lists(&self, name: &[u8]) -> bool {
        self.storable && (!name.starts_with(b"trusted.") || process::current_euid() == 0)
    }
}

/// Lee el nombre del atributo (una cadena C, no una ruta).
fn read_name(name_ptr: usize, buf: &mut [u8; 256]) -> Result<usize, i32> {
    if name_ptr == 0 || !verify_user_string(name_ptr, buf.len()) {
        return Err(EFAULT);
    }
    let copied = paging::copy_cstr_from_user(buf, name_ptr).map_err(|_| EFAULT)?;
    let len = buf.iter().position(|&b| b == 0).unwrap_or(copied);
    if len == 0 {
        return Err(ERANGE);
    }
    if len > MAX_NAME_LEN {
        return Err(ERANGE);
    }
    Ok(len)
}

fn set(target: Result<Target, i32>, name_ptr: usize, value_ptr: usize, size: usize, flags: i32) -> i32 {
    if flags & !(XATTR_CREATE | XATTR_REPLACE) != 0 {
        return EINVAL;
    }
    if size > MAX_VALUE_LEN {
        return EINVAL;
    }
    if size > 0 && (value_ptr == 0 || !verify_user_buffer(value_ptr, size)) {
        return EFAULT;
    }
    let mut name_buf = [0u8; 256];
    let name_len = match read_name(name_ptr, &mut name_buf) { Ok(n) => n, Err(e) => return e };
    let name = &name_buf[..name_len];
    let namespace = match Namespace::of(name) { Ok(n) => n, Err(e) => return e };
    let target = match target { Ok(t) => t, Err(e) => return e };
    if let Err(e) = target.check_access(namespace, MAY_WRITE) {
        return e;
    }
    // El valor se copia antes de tomar el cerrojo: un fallo de página de
    // usuario no puede ocurrir con la tabla tomada.
    let mut value = [0u8; MAX_VALUE_LEN];
    if size > 0 && paging::copy_from_user(&mut value[..size], value_ptr, size).is_err() {
        return EFAULT;
    }

    let mut table = XATTRS.lock();
    let existing = table.iter().position(|e| matches!(e, Some(e) if e.matches(target.dev, target.ino, name)));
    if flags & XATTR_CREATE != 0 && existing.is_some() {
        return EEXIST;
    }
    if flags & XATTR_REPLACE != 0 && existing.is_none() {
        return ENODATA;
    }
    let slot = match existing.or_else(|| table.iter().position(Option::is_none)) {
        Some(i) => i,
        None => return ENOSPC,
    };
    let mut entry = XattrEntry {
        dev: target.dev,
        ino: target.ino,
        name: [0u8; MAX_NAME_LEN],
        name_len,
        value,
        value_len: size,
    };
    entry.name[..name_len].copy_from_slice(name);
    table[slot] = Some(entry);
    0
}

fn get(target: Result<Target, i32>, name_ptr: usize, value_ptr: usize, size: usize) -> i64 {
    let mut name_buf = [0u8; 256];
    let name_len = match read_name(name_ptr, &mut name_buf) { Ok(n) => n, Err(e) => return e as i64 };
    let name = &name_buf[..name_len];
    let namespace = match Namespace::of(name) { Ok(n) => n, Err(e) => return e as i64 };
    let target = match target { Ok(t) => t, Err(e) => return e as i64 };
    if let Err(e) = target.check_access(namespace, MAY_READ) {
        return e as i64;
    }

    let mut value = [0u8; MAX_VALUE_LEN];
    let value_len = {
        let table = XATTRS.lock();
        match table.iter().flatten().find(|e| e.matches(target.dev, target.ino, name)) {
            Some(e) => {
                value[..e.value_len].copy_from_slice(&e.value[..e.value_len]);
                e.value_len
            }
            None => return ENODATA as i64,
        }
    };
    if size == 0 {
        return value_len as i64;
    }
    if size < value_len {
        return ERANGE as i64;
    }
    if value_len > 0 && (value_ptr == 0 || !verify_user_buffer(value_ptr, value_len)) {
        return EFAULT as i64;
    }
    if paging::copy_to_user(value_ptr, &value[..value_len]).is_err() {
        return EFAULT as i64;
    }
    value_len as i64
}

fn list(target: Result<Target, i32>, list_ptr: usize, size: usize) -> i64 {
    let target = match target { Ok(t) => t, Err(e) => return e as i64 };
    // Fuera de la pila: hasta MAX_ENTRIES nombres con su NUL.
    let mut names: Vec<u8> = Vec::new();
    if names.try_reserve(MAX_ENTRIES * (MAX_NAME_LEN + 1)).is_err() {
        return ENOMEM as i64;
    }
    {
        let table = XATTRS.lock();
        for e in table.iter().flatten() {
            if e.belongs_to(target.dev, target.ino) && target.lists(e.name()) {
                names.extend_from_slice(e.name());
                names.push(0);
            }
        }
    }
    let total = names.len();
    if size == 0 {
        return total as i64;
    }
    if size < total {
        return ERANGE as i64;
    }
    if total > 0 && (list_ptr == 0 || !verify_user_buffer(list_ptr, total)) {
        return EFAULT as i64;
    }
    if total > 0 && paging::copy_to_user(list_ptr, &names[..total]).is_err() {
        return EFAULT as i64;
    }
    total as i64
}

fn remove(target: Result<Target, i32>, name_ptr: usize) -> i32 {
    let mut name_buf = [0u8; 256];
    let name_len = match read_name(name_ptr, &mut name_buf) { Ok(n) => n, Err(e) => return e };
    let name = &name_buf[..name_len];
    let namespace = match Namespace::of(name) { Ok(n) => n, Err(e) => return e };
    let target = match target { Ok(t) => t, Err(e) => return e };
    if let Err(e) = target.check_access(namespace, MAY_WRITE) {
        return e;
    }
    let mut table = XATTRS.lock();
    match table.iter_mut().find(|e| matches!(e, Some(e) if e.matches(target.dev, target.ino, name))) {
        Some(slot) => {
            *slot = None;
            0
        }
        None => ENODATA,
    }
}

/// La identidad del inodo que se queda sin nombres si se borra `path`: un
/// directorio, o un fichero con un solo enlace. `None` si sigue vivo por
/// otro enlace o si `path` no existe.
pub(crate) fn inode_dying_with(path: &str) -> Option<(u64, u64)> {
    let st = lstat_path_internal(path).ok()?;
    let is_dir = st.st_mode & S_IFMT == S_IFDIR;
    if is_dir || st.st_nlink <= 1 { Some((st.st_dev, st.st_ino)) } else { None }
}

/// Borra los atributos de un inodo que ya no existe (su último enlace se
/// borró): si el sistema reutiliza el número (ext2), el fichero nuevo no
/// hereda los del anterior.
pub(crate) fn forget_removed_inode(identity: Option<(u64, u64)>) {
    let Some((dev, ino)) = identity else { return };
    let mut table = XATTRS.lock();
    for slot in table.iter_mut() {
        if matches!(slot, Some(e) if e.belongs_to(dev, ino)) {
            *slot = None;
        }
    }
}

pub(super) fn sys_setxattr(path_ptr: usize, name_ptr: usize, value_ptr: usize, size: usize, flags: i32) -> i32 {
    set(Target::by_path(path_ptr, true), name_ptr, value_ptr, size, flags)
}

pub(super) fn sys_lsetxattr(path_ptr: usize, name_ptr: usize, value_ptr: usize, size: usize, flags: i32) -> i32 {
    set(Target::by_path(path_ptr, false), name_ptr, value_ptr, size, flags)
}

pub(super) fn sys_fsetxattr(fd: i32, name_ptr: usize, value_ptr: usize, size: usize, flags: i32) -> i32 {
    set(Target::by_fd(fd), name_ptr, value_ptr, size, flags)
}

pub(super) fn sys_getxattr(path_ptr: usize, name_ptr: usize, value_ptr: usize, size: usize) -> i64 {
    get(Target::by_path(path_ptr, true), name_ptr, value_ptr, size)
}

pub(super) fn sys_lgetxattr(path_ptr: usize, name_ptr: usize, value_ptr: usize, size: usize) -> i64 {
    get(Target::by_path(path_ptr, false), name_ptr, value_ptr, size)
}

pub(super) fn sys_fgetxattr(fd: i32, name_ptr: usize, value_ptr: usize, size: usize) -> i64 {
    get(Target::by_fd(fd), name_ptr, value_ptr, size)
}

pub(super) fn sys_listxattr(path_ptr: usize, list_ptr: usize, size: usize) -> i64 {
    list(Target::by_path(path_ptr, true), list_ptr, size)
}

pub(super) fn sys_llistxattr(path_ptr: usize, list_ptr: usize, size: usize) -> i64 {
    list(Target::by_path(path_ptr, false), list_ptr, size)
}

pub(super) fn sys_flistxattr(fd: i32, list_ptr: usize, size: usize) -> i64 {
    list(Target::by_fd(fd), list_ptr, size)
}

pub(super) fn sys_removexattr(path_ptr: usize, name_ptr: usize) -> i32 {
    remove(Target::by_path(path_ptr, true), name_ptr)
}

pub(super) fn sys_lremovexattr(path_ptr: usize, name_ptr: usize) -> i32 {
    remove(Target::by_path(path_ptr, false), name_ptr)
}

pub(super) fn sys_fremovexattr(fd: i32, name_ptr: usize) -> i32 {
    remove(Target::by_fd(fd), name_ptr)
}
