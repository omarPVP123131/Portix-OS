//! Permisos con la regla de Linux: la credencial y las comprobaciones por operación.
//!
//! Separado de `syscall/mod.rs` sin cambios en el código (T-076).

use super::*;

// ── [T-189] Permisos de ficheros con la regla de Linux ──────────────────────
// Antes solo `access` (T-187) miraba el modo: `open` abría para leer o escribir
// un fichero 0600 ajeno, `execve` ejecutaba uno sin bit x y cualquiera creaba,
// borraba o renombraba en un directorio 0755 de root. Ahora:
// - abrir pide r y/o w en el fichero (O_TRUNC, w) y crearlo, w y x en el padre;
// - ejecutar pide x en un fichero regular (root: algún bit x);
// - crear, borrar o renombrar pide w y x en el padre y, con el bit sticky,
//   ser el dueño del fichero o del directorio (si no, EPERM);
// - chdir pide x en el directorio y truncate, w en el fichero;
// - todas piden la búsqueda (x) en cada directorio del camino.
// Root (fsuid 0) no pasa por nada de esto salvo el bit x de `execve`.
// No se miran: /proc (sus dueños no son los del proceso), ni stat, readlink,
// xattr, chmod, chown o utimes en cuanto a la búsqueda del camino.

/// Credenciales con las que se miran los permisos de un fichero.
pub(super) struct Credential {
    pub(super) uid: u32,
    gid: u32,
    groups: [u32; 16],
    n: usize,
}

impl Credential {
    /// Las de ficheros (fsuid, fsgid y suplementarios), las de casi todas las
    /// llamadas; `access` sin AT_EACCESS usa las reales.
    pub(super) fn for_files() -> Self { Self::with_ids(true) }

    pub(super) fn with_ids(effective: bool) -> Self {
        let (uid, gid, groups, n) = process::access_credentials(effective);
        Credential { uid, gid, groups, n }
    }

    /// `generic_permission` de Linux con `requested` en bits r=4 w=2 x=1: root
    /// (CAP_DAC_OVERRIDE) pasa r y w siempre y x si hay algún bit x o es un
    /// directorio; los demás, por la primera clase que toque (dueño, grupo
    /// o suplementario, otros), y falta un bit → no.
    pub(super) fn allows(&self, mode: u32, uid: u32, gid: u32, requested: u32) -> bool {
        if requested == 0 {
            return true;
        }
        if self.uid == 0 {
            return requested & 1 == 0 || mode & 0o170000 == 0o040000 || mode & 0o111 != 0;
        }
        let class = if uid == self.uid {
            (mode >> 6) & 7
        } else if gid == self.gid || self.groups[..self.n].contains(&gid) {
            (mode >> 3) & 7
        } else {
            mode & 7
        };
        requested & !class == 0
    }
}

/// Un `stat` que no se pudo hacer sin el cerrojo grande (intento abortado):
/// la llamada se repetirá entera con él y su resultado se descarta.
pub(super) fn es_reintento(_e: i32) -> bool {
    crate::arch::bkl::attempt_aborted()
}

pub(super) fn es_dir_st(st: &Stat) -> bool { st.st_mode & 0o170000 == 0o040000 }

/// ¿Sirve `path` un sistema de solo lectura (la FAT de /boot)? Ahí escribir
/// lo rechaza el propio sistema con EROFS antes que los permisos, como
/// `sb_permission` de Linux va antes que los bits del modo.
pub(super) fn is_read_only(path: &str) -> bool {
    vfs::with_fs(path, |fs| fs.solo_lectura()) == Some(true)
}

pub(super) fn parent_of(path: &str) -> &str {
    match path.rfind('/') {
        Some(0) | None => "/",
        Some(i) => &path[..i],
    }
}

/// Búsqueda (x) en cada directorio del camino de `path` (absoluta y
/// normalizada), sin el último componente. Un componente que no existe o no
/// es un directorio se deja a la propia llamada (ENOENT, ENOTDIR).
pub(super) fn may_walk_path(c: &Credential, path: &str) -> i32 {
    if c.uid == 0 {
        return 0;
    }
    let b = path.as_bytes();
    for i in 0..b.len() {
        if b[i] != b'/' {
            continue;
        }
        let dir = if i == 0 { "/" } else { &path[..i] };
        match stat_path_internal(dir) {
            Ok(st) if !es_dir_st(&st) => return 0,
            Ok(st) => if !c.allows(st.st_mode, st.st_uid, st.st_gid, 1) { return -13; },
            Err(e) if es_reintento(e) => return -11,
            Err(_) => return 0,
        }
    }
    0
}

/// Crear una entrada en el directorio de `path`: búsqueda y w y x en el
/// padre (`may_create` de Linux).
pub(super) fn may_write_parent(c: &Credential, path: &str) -> i32 {
    if c.uid == 0 {
        return 0;
    }
    let r = may_walk_path(c, path);
    if r != 0 || is_read_only(path) {
        return r;
    }
    match stat_path_internal(parent_of(path)) {
        Ok(st) if es_dir_st(&st) => if c.allows(st.st_mode, st.st_uid, st.st_gid, 3) { 0 } else { -13 },
        Err(e) if es_reintento(e) => -11,
        _ => 0,
    }
}

/// Borrar (o mover) la entrada `path`: lo de `may_write_parent` y, con el bit
/// sticky en el padre, ser el dueño del fichero o del directorio
/// (`may_delete` y `check_sticky` de Linux: EPERM).
pub(super) fn may_delete(c: &Credential, path: &str) -> i32 {
    if c.uid == 0 {
        return 0;
    }
    let r = may_write_parent(c, path);
    if r != 0 || is_read_only(path) {
        return r;
    }
    let dir = match stat_path_internal(parent_of(path)) {
        Ok(st) => st,
        Err(e) => return if es_reintento(e) { -11 } else { 0 },
    };
    if dir.st_mode & 0o1000 == 0 || dir.st_uid == c.uid {
        return 0;
    }
    match lstat_path_internal(path) {
        Ok(st) if st.st_uid != c.uid => -1, // -EPERM
        Err(e) if es_reintento(e) => -11,
        _ => 0,
    }
}

/// `requested` (r=4 w=2 x=1) sobre el propio `path`, con la búsqueda en su
/// camino. Si no existe, 0: la llamada da su ENOENT.
pub(super) fn may_access_file(c: &Credential, path: &str, requested: u32) -> i32 {
    if c.uid == 0 {
        return 0;
    }
    let r = may_walk_path(c, path);
    if r != 0 || (requested & 2 != 0 && is_read_only(path)) {
        return r;
    }
    match stat_path_internal(path) {
        Ok(st) => if c.allows(st.st_mode, st.st_uid, st.st_gid, requested) { 0 } else { -13 },
        Err(e) if es_reintento(e) => -11,
        Err(_) => 0,
    }
}

/// `open`: r y/o w según O_ACCMODE (3 cuenta como r y w, como Linux) y w con
/// O_TRUNC; si no existe y hay O_CREAT, w y x en el padre. O_PATH no abre el
/// contenido; O_CREAT|O_EXCL sobre uno que existe y w sobre un directorio
/// dejan su EEXIST y su EISDIR a la apertura.
pub(super) fn may_open(path: &str, flags: u32) -> i32 {
    let c = Credential::for_files();
    if c.uid == 0 || flags & 0x0020_0000 != 0 {
        return 0;
    }
    let r = may_walk_path(&c, path);
    if r != 0 {
        return r;
    }
    match stat_path_internal(path) {
        Ok(st) => {
            if flags & 0x40 != 0 && flags & 0x80 != 0 {
                return 0;
            }
            let mut requested = match flags & 3 { 0 => 4, 1 => 2, _ => 6 };
            if flags & 0x200 != 0 {
                requested |= 2;
            }
            if requested & 2 != 0 && (es_dir_st(&st) || is_read_only(path)) {
                return 0;
            }
            if c.allows(st.st_mode, st.st_uid, st.st_gid, requested) { 0 } else { -13 }
        }
        Err(e) if es_reintento(e) => -11,
        Err(_) if flags & 0x40 != 0 => may_write_parent(&c, path), // (en solo lectura, EROFS)
        Err(_) => 0,
    }
}

/// `execve`: x en un fichero regular (root también necesita algún bit x) y
/// la búsqueda en el camino; un directorio u otro tipo, EACCES. /proc no se
/// mira (/proc/self/exe es un enlace).
pub(super) fn may_execute(path: &str) -> i32 {
    if crate::drivers::storage::procfs::is_procfs_path(path) {
        return 0;
    }
    let c = Credential::for_files();
    let r = may_walk_path(&c, path);
    if r != 0 {
        return r;
    }
    match stat_path_internal(path) {
        Ok(st) if st.st_mode & 0o170000 != 0o100000 => -13,
        Ok(st) => if c.allows(st.st_mode, st.st_uid, st.st_gid, 1) { 0 } else { -13 },
        Err(e) if es_reintento(e) => -11,
        Err(_) => 0,
    }
}

/// `rename`: borrar el origen y crear en el destino; si el destino existe,
/// borrarlo también (sticky); mover un directorio a otro padre pide además
/// w en él (su «..» cambia).
pub(super) fn may_rename(old: &str, new_value: &str) -> i32 {
    let c = Credential::for_files();
    if c.uid == 0 {
        return 0;
    }
    let mut r = may_delete(&c, old);
    if r == 0 {
        r = if lstat_path_internal(new_value).is_ok() { may_delete(&c, new_value) } else { may_write_parent(&c, new_value) };
    }
    if r == 0 && parent_of(old) != parent_of(new_value) {
        if let Ok(st) = lstat_path_internal(old) {
            if es_dir_st(&st) && !c.allows(st.st_mode, st.st_uid, st.st_gid, 2) {
                r = -13;
            }
        }
    }
    r
}

/// Ruta absoluta y normalizada de `raw` (relativa al cwd) en `buf`, para las
/// llamadas que trabajan con la ruta tal como llega.
pub(super) fn absolute_path<'a>(raw: &str, buf: &'a mut [u8; 256]) -> &'a str {
    let n = resolve_with_cwd(raw, buf);
    core::str::from_utf8(&buf[..n]).unwrap_or("")
}

/// [T-161, RFC-0025] Root efectivo; falla cerrado si no hay proceso actual.
pub(super) fn caller_is_root() -> bool {
    process::current_process().map(|p| p.euid == 0).unwrap_or(false)
}
