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
pub(super) struct Credencial {
    pub(super) uid: u32,
    gid: u32,
    grupos: [u32; 16],
    n: usize,
}

impl Credencial {
    /// Las de ficheros (fsuid, fsgid y suplementarios), las de casi todas las
    /// llamadas; `access` sin AT_EACCESS usa las reales.
    pub(super) fn ficheros() -> Self { Self::de(true) }

    pub(super) fn de(efectivas: bool) -> Self {
        let (uid, gid, grupos, n) = process::access_credentials(efectivas);
        Credencial { uid, gid, grupos, n }
    }

    /// `generic_permission` de Linux con `pedido` en bits r=4 w=2 x=1: root
    /// (CAP_DAC_OVERRIDE) pasa r y w siempre y x si hay algún bit x o es un
    /// directorio; los demás, por la primera clase que toque (dueño, grupo
    /// o suplementario, otros), y falta un bit → no.
    pub(super) fn permite(&self, modo: u32, uid: u32, gid: u32, pedido: u32) -> bool {
        if pedido == 0 {
            return true;
        }
        if self.uid == 0 {
            return pedido & 1 == 0 || modo & 0o170000 == 0o040000 || modo & 0o111 != 0;
        }
        let clase = if uid == self.uid {
            (modo >> 6) & 7
        } else if gid == self.gid || self.grupos[..self.n].contains(&gid) {
            (modo >> 3) & 7
        } else {
            modo & 7
        };
        pedido & !clase == 0
    }
}

/// Un `stat` que no se pudo hacer sin el cerrojo grande (intento abortado):
/// la llamada se repetirá entera con él y su resultado se descarta.
pub(super) fn es_reintento(_e: i32) -> bool {
    crate::arch::bkl::intento_abortado()
}

pub(super) fn es_dir_st(st: &Stat) -> bool { st.st_mode & 0o170000 == 0o040000 }

/// ¿Sirve `path` un sistema de solo lectura (la FAT de /boot)? Ahí escribir
/// lo rechaza el propio sistema con EROFS antes que los permisos, como
/// `sb_permission` de Linux va antes que los bits del modo.
pub(super) fn solo_lectura(path: &str) -> bool {
    vfs::con_fs(path, |fs| fs.solo_lectura()) == Some(true)
}

pub(super) fn padre_de(path: &str) -> &str {
    match path.rfind('/') {
        Some(0) | None => "/",
        Some(i) => &path[..i],
    }
}

/// Búsqueda (x) en cada directorio del camino de `path` (absoluta y
/// normalizada), sin el último componente. Un componente que no existe o no
/// es un directorio se deja a la propia llamada (ENOENT, ENOTDIR).
pub(super) fn permiso_camino(c: &Credencial, path: &str) -> i32 {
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
            Ok(st) => if !c.permite(st.st_mode, st.st_uid, st.st_gid, 1) { return -13; },
            Err(e) if es_reintento(e) => return -11,
            Err(_) => return 0,
        }
    }
    0
}

/// Crear una entrada en el directorio de `path`: búsqueda y w y x en el
/// padre (`may_create` de Linux).
pub(super) fn permiso_padre(c: &Credencial, path: &str) -> i32 {
    if c.uid == 0 {
        return 0;
    }
    let r = permiso_camino(c, path);
    if r != 0 || solo_lectura(path) {
        return r;
    }
    match stat_path_internal(padre_de(path)) {
        Ok(st) if es_dir_st(&st) => if c.permite(st.st_mode, st.st_uid, st.st_gid, 3) { 0 } else { -13 },
        Err(e) if es_reintento(e) => -11,
        _ => 0,
    }
}

/// Borrar (o mover) la entrada `path`: lo de `permiso_padre` y, con el bit
/// sticky en el padre, ser el dueño del fichero o del directorio
/// (`may_delete` y `check_sticky` de Linux: EPERM).
pub(super) fn permiso_borrar(c: &Credencial, path: &str) -> i32 {
    if c.uid == 0 {
        return 0;
    }
    let r = permiso_padre(c, path);
    if r != 0 || solo_lectura(path) {
        return r;
    }
    let dir = match stat_path_internal(padre_de(path)) {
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

/// `pedido` (r=4 w=2 x=1) sobre el propio `path`, con la búsqueda en su
/// camino. Si no existe, 0: la llamada da su ENOENT.
pub(super) fn permiso_fichero(c: &Credencial, path: &str, pedido: u32) -> i32 {
    if c.uid == 0 {
        return 0;
    }
    let r = permiso_camino(c, path);
    if r != 0 || (pedido & 2 != 0 && solo_lectura(path)) {
        return r;
    }
    match stat_path_internal(path) {
        Ok(st) => if c.permite(st.st_mode, st.st_uid, st.st_gid, pedido) { 0 } else { -13 },
        Err(e) if es_reintento(e) => -11,
        Err(_) => 0,
    }
}

/// `open`: r y/o w según O_ACCMODE (3 cuenta como r y w, como Linux) y w con
/// O_TRUNC; si no existe y hay O_CREAT, w y x en el padre. O_PATH no abre el
/// contenido; O_CREAT|O_EXCL sobre uno que existe y w sobre un directorio
/// dejan su EEXIST y su EISDIR a la apertura.
pub(super) fn permiso_abrir(path: &str, flags: u32) -> i32 {
    let c = Credencial::ficheros();
    if c.uid == 0 || flags & 0x0020_0000 != 0 {
        return 0;
    }
    let r = permiso_camino(&c, path);
    if r != 0 {
        return r;
    }
    match stat_path_internal(path) {
        Ok(st) => {
            if flags & 0x40 != 0 && flags & 0x80 != 0 {
                return 0;
            }
            let mut pedido = match flags & 3 { 0 => 4, 1 => 2, _ => 6 };
            if flags & 0x200 != 0 {
                pedido |= 2;
            }
            if pedido & 2 != 0 && (es_dir_st(&st) || solo_lectura(path)) {
                return 0;
            }
            if c.permite(st.st_mode, st.st_uid, st.st_gid, pedido) { 0 } else { -13 }
        }
        Err(e) if es_reintento(e) => -11,
        Err(_) if flags & 0x40 != 0 => permiso_padre(&c, path), // (en solo lectura, EROFS)
        Err(_) => 0,
    }
}

/// `execve`: x en un fichero regular (root también necesita algún bit x) y
/// la búsqueda en el camino; un directorio u otro tipo, EACCES. /proc no se
/// mira (/proc/self/exe es un enlace).
pub(super) fn permiso_ejecutar(path: &str) -> i32 {
    if crate::drivers::storage::procfs::is_procfs_path(path) {
        return 0;
    }
    let c = Credencial::ficheros();
    let r = permiso_camino(&c, path);
    if r != 0 {
        return r;
    }
    match stat_path_internal(path) {
        Ok(st) if st.st_mode & 0o170000 != 0o100000 => -13,
        Ok(st) => if c.permite(st.st_mode, st.st_uid, st.st_gid, 1) { 0 } else { -13 },
        Err(e) if es_reintento(e) => -11,
        Err(_) => 0,
    }
}

/// `rename`: borrar el origen y crear en el destino; si el destino existe,
/// borrarlo también (sticky); mover un directorio a otro padre pide además
/// w en él (su «..» cambia).
pub(super) fn permiso_renombrar(viejo: &str, nuevo: &str) -> i32 {
    let c = Credencial::ficheros();
    if c.uid == 0 {
        return 0;
    }
    let mut r = permiso_borrar(&c, viejo);
    if r == 0 {
        r = if lstat_path_internal(nuevo).is_ok() { permiso_borrar(&c, nuevo) } else { permiso_padre(&c, nuevo) };
    }
    if r == 0 && padre_de(viejo) != padre_de(nuevo) {
        if let Ok(st) = lstat_path_internal(viejo) {
            if es_dir_st(&st) && !c.permite(st.st_mode, st.st_uid, st.st_gid, 2) {
                r = -13;
            }
        }
    }
    r
}

/// Ruta absoluta y normalizada de `raw` (relativa al cwd) en `buf`, para las
/// llamadas que trabajan con la ruta tal como llega.
pub(super) fn ruta_absoluta<'a>(raw: &str, buf: &'a mut [u8; 256]) -> &'a str {
    let n = resolver_con_cwd(raw, buf);
    core::str::from_utf8(&buf[..n]).unwrap_or("")
}

/// [T-161, RFC-0025] Root efectivo; falla cerrado si no hay proceso actual.
pub(super) fn llamador_es_root() -> bool {
    process::current_process().map(|p| p.euid == 0).unwrap_or(false)
}
