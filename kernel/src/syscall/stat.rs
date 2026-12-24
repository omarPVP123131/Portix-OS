//! Metadatos de ficheros: `stat`, `fstat`, `lstat`, `fstatat` y `statx`.
//!
//! Separado de `syscall/mod.rs` sin cambios en el código (T-076).

use super::*;

/// [2.1.0] `Stat` a partir de los metadatos del contrato `FileSystem`.
/// Única copia para stat, lstat y fstat: antes eran tres y sólo stat copiaba
/// mtime, así que `ls -l`, `find -newer` o `tar` (lstat/statx NOFOLLOW) veían
/// todas las fechas en 1970. [T-172] atime y ctime son los del inodo (antes
/// `Metadata` sólo guardaba mtime y los tres campos lo repetían).
fn stat_from_metadata(st: &mut Stat, path: &str, m: &crate::fs::Metadata) {
    st.st_mode = m.mode;
    st.st_uid = m.uid;
    st.st_gid = m.gid;
    st.st_size = m.size as i64;
    st.st_ino = m.ino;
    st.st_dev = vfs::st_dev_of(path);
    st.st_blksize = 4096;
    // [T-001] bloques reales asignados (ficheros dispersos); ramfs no los cuenta
    st.st_blocks = if m.blocks > 0 || m.size == 0 { m.blocks as i64 } else { (st.st_size + 511) / 512 };
    st.st_nlink = m.nlink as u64;
    st.st_mtime = m.mtime as i64;
    st.st_atime = m.atime as i64;
    st.st_ctime = m.ctime as i64;
}

/// [T-005b] `lstat` por ruta absoluta sin copia al usuario (metadatos del propio nodo,
/// sin seguir el enlace); fuera de los sistemas de ficheros del contrato cae en `stat`.
pub(super) fn lstat_path_internal(path: &str) -> Result<Stat, i32> {
    if !path.is_empty() {
        if let Some(Some(Ok(m))) = vfs::metadata_of(path, false) {
            let mut st = Stat::default();
            stat_from_metadata(&mut st, path, &m);
            return Ok(st);
        }
    }
    stat_path_internal(path)
}

/// [T-257] Lo que encuentra `stat_one_node`: los metadatos del nodo, o la
/// ruta global a la que apunta el enlace simbólico que el sistema de ficheros
/// no siguió (ramfs guarda nodos por ruta y no puede seguir un enlace que
/// salga de su montaje).
enum StatNode {
    Done(Stat),
    Link(alloc::string::String),
}

/// [T-257] Ruta global del destino `destino` del enlace `link` (ruta global
/// normalizada): los relativos desde el directorio del enlace, los absolutos
/// desde la raíz del proceso, y «..» no sube por encima de ella.
fn link_target(link: &str, target: &str) -> alloc::string::String {
    let root = root::current_root();
    let view = match &root {
        Some(r) => root::view_of(r, link).unwrap_or_else(|| alloc::string::String::from(link)),
        None => alloc::string::String::from(link),
    };
    let joined = if target.starts_with('/') {
        alloc::string::String::from(target)
    } else {
        let dir = match view.rfind('/') { Some(0) | None => "/", Some(i) => &view[..i] };
        alloc::format!("{}/{}", dir, target)
    };
    let n = vfs::normalize_path(&joined);
    match &root { Some(r) => root::attach(r, &n), None => n }
}

/// stat(2) de una ruta: sigue los enlaces simbólicos, también el último.
/// [T-257] ext2 los sigue dentro de su montaje; los que devuelve un sistema
/// como enlace (ramfs: `/tmp`, `/dev/shm`) se siguen aquí, por el VFS, así que
/// el destino puede estar en otro montaje. Más de 40 saltos: ELOOP, como
/// `MAXSYMLINKS` de Linux. Antes `stat` de un enlace de `/tmp` daba los
/// metadatos del propio enlace, como `lstat`.
pub(crate) fn stat_path_internal(path: &str) -> Result<Stat, i32> {
    let mut next_one: Option<alloc::string::String> = None;
    for _skip in 0..=40 {
        let current_path = next_one.as_deref().unwrap_or(path);
        match stat_one_node(current_path)? {
            StatNode::Done(st) => return Ok(st),
            StatNode::Link(target) => next_one = Some(target),
        }
    }
    Err(-40) // -ELOOP
}

fn stat_one_node(path: &str) -> Result<StatNode, i32> {
    if path.is_empty() {
        return Err(-2); // -ENOENT: empty path
    }
    // [2.2.0] Sin copia si ya viene normalizada (lo normal desde read_user_path).
    let norm_path_str;
    let path = if crate::drivers::storage::vfs::is_normalized(path) { path } else {
        norm_path_str = crate::drivers::storage::vfs::normalize_path(path);
        norm_path_str.as_str()
    };
    // Sin raíz montada (modo degradado) «/» es un directorio sintético; con
    // raíz, sus metadatos reales (inodo 2, st_dev del montaje): GNU df/stat
    // suben con stat("..") hasta que dev o inodo cambian, y un «/» con
    // dev=0 ino=0 los paraba en el primer nivel (`df /usr` -> «- /usr»).
    // [2.2.0] procfs y devfs no se recorren sin el cerrojo grande.
    if crate::arch::bkl::attempt_active()
        && (crate::drivers::storage::procfs::is_procfs_path(path) || vfs::is_devfs_path(path))
    {
        crate::arch::bkl::abort_attempt();
        return Err(-11);
    }
    if path == "/" && !vfs::is_fs_path("/") && !crate::arch::bkl::attempt_aborted() {
        let mut st = Stat::default();
        st.st_mode = 0o040755;
        st.st_size = 4096;
        st.st_blksize = 512;
        st.st_blocks = 8;
        st.st_nlink = 2;
        return Ok(StatNode::Done(st));
    }
    if crate::drivers::storage::procfs::is_procfs_path(path) {
        return crate::drivers::storage::procfs::stat_proc(path).map(StatNode::Done);
    }
    // [CICLO 47] devfs: /dev es un directorio y sus nodos informan S_IFCHR o
    // S_IFBLK reales (antes stat("/dev/null") devolvia ENOENT y st_mode=0).
    if vfs::is_devfs_path(path) {
        let mut st = Stat::default();
        st.st_blksize = 512;
        st.st_nlink = 1;
        if path == "/dev" || path == "/dev/" || path == "/dev/dri" || path == "/dev/dri/" {
            st.st_mode = 0o040755;
            st.st_size = 4096;
            st.st_nlink = 2;
            return Ok(StatNode::Done(st));
        }
        if let Some(n) = path.strip_prefix("/dev/").and_then(crate::drivers::storage::blocks::find) {
            block_identity(&mut st, &n);
            return Ok(StatNode::Done(st));
        }
        return match vfs::resolve_devfs(path) {
            Some(name) => {
                st.st_mode = devfs_mode(name);
                devfs_identity(&mut st, name);
                Ok(StatNode::Done(st))
            }
            None => Err(-2),
        };
    }
    let mut st = Stat::default();
    // [CICLO 51] metadatos por el contrato `FileSystem`; errno exacto.
    // [2.2.0] Con el VFS compartido si el sistema lo admite (`vfs::metadata_of`).
    if let Some(r) = vfs::metadata_of(path, true) {
        return match r {
            Some(Ok(m)) if m.mode & 0o170000 == 0o120000 => {
                // [T-257] El sistema no lo siguió: se lee el destino y se
                // vuelve a resolver desde el VFS.
                match vfs::with_fs(path, |fs| fs.readlink(path)) {
                    Some(Ok(d)) if !d.is_empty() => Ok(StatNode::Link(link_target(path, &d))),
                    Some(Ok(_)) => Err(-2), // destino vacío: ENOENT, como Linux
                    Some(Err(e)) => Err(-e),
                    None if crate::arch::bkl::attempt_aborted() => Err(-11),
                    None => Err(-2),
                }
            }
            Some(Ok(m)) => {
                stat_from_metadata(&mut st, path, &m);
                Ok(StatNode::Done(st))
            }
            Some(Err(e)) => Err(-e),
            None => Err(-2),
        };
    }

    if crate::arch::bkl::attempt_active() { crate::arch::bkl::abort_attempt(); return Err(-11); }
    without_root(path);
    Err(-19)
}

pub(super) fn sys_stat(path_ptr: usize, statbuf_ptr: usize) -> i32 {
    if !verify_user_string(path_ptr, 256) || !verify_user_buffer(statbuf_ptr, core::mem::size_of::<Stat>()) {
        return -14;
    }
    let mut path_buf = [0u8; 256];
    let path = match read_user_path(path_ptr, &mut path_buf) {
        Some(s) => s,
        None => return -14,
    };

    match stat_path_internal(path) {
        Ok(st) => {
            let st_bytes = crate::mem::plain::as_bytes(&st);
            if paging::copy_to_user(statbuf_ptr, st_bytes).is_ok() { 0 } else { -14 }
        }
        // [CICLO 49 / T1] errno real (-ENOENT, ...), no -1 generico: `rm -rf` de
        // busybox distingue "no existe" (silencio) de EPERM (error).
        Err(e) => if e < 0 { e } else { -2 },
    }
}

/// [2.1.0] Identidad (st_dev, st_ino, st_rdev) de los nodos de /dev con los números
/// mayor/menor de Linux. Antes todos valían 0: la terminal y /dev/null eran el
/// «mismo fichero» para fstat, y GNU grep, que trata `> /dev/null` como `-q`
/// comparando dev+ino, no imprimía nada en la terminal (`grep x f` salía mudo).
const DEVFS_ST_DEV: u64 = 5;
/// Modo de un nodo de /dev: crw-rw-rw- salvo /dev/recovery, crw------- de root (T-111 L3).
fn devfs_mode(name: &str) -> u32 {
    if name == "recovery" { 0o020600 } else { 0o020666 }
}
fn devfs_identity(st: &mut Stat, name: &str) {
    let (larger, smaller): (u64, u64) = match name {
        "null" | "udmabuf" => (1, 3),
        "zero" => (1, 5),
        "random" => (1, 8),
        "urandom" => (1, 9),
        "tty" => (5, 0),
        "ptmx" => (5, 2),
        "pts" => (136, 0),
        "kbd" => (13, 64),
        "dsp" | "audio" => (14, 3),
        "dri/card0" => (226, 0),
        "recovery" => (10, 240), // misc, menor libre
        _ => (1, 0),
    };
    st.st_dev = DEVFS_ST_DEV;
    st.st_rdev = ((larger & 0xfff) << 8) | (smaller & 0xff) | ((smaller & !0xff) << 12);
    st.st_ino = match name {
        "pts" => 100,
        "dri/card0" => 101,
        _ => crate::drivers::storage::vfs::DEVFS_ENTRIES
            .iter().position(|e| *e == name).map(|i| i as u64 + 1).unwrap_or(99),
    };
}

/// [T-090] Identidad de un nodo de bloque: S_IFBLK 0660 root:disk, su
/// mayor/menor de Linux e inodo propio (0x10000 + código, fuera de los de
/// `DEVFS_ENTRIES`). `st_size` 0, como Linux (el tamaño es `BLKGETSIZE64`).
fn block_identity(st: &mut Stat, n: &crate::drivers::storage::blocks::Node) {
    st.st_mode = 0o060660;
    st.st_gid = 6;
    st.st_blksize = 512;
    st.st_nlink = 1;
    st.st_dev = DEVFS_ST_DEV;
    let (larger, smaller) = (n.major as u64, n.minor as u64);
    st.st_rdev = ((larger & 0xfff) << 8) | (smaller & 0xff) | ((smaller & !0xff) << 12);
    st.st_ino = 0x10000 + n.code() as u64;
}

pub(super) fn sys_fstat(fd: i32, statbuf_ptr: usize) -> i32 {
    if !verify_user_buffer(statbuf_ptr, core::mem::size_of::<Stat>()) {
        return -14;
    }
    let st = match fstat_inner(fd) { Ok(s) => s, Err(e) => return e };
    let st_bytes = crate::mem::plain::as_bytes(&st);
    if paging::copy_to_user(statbuf_ptr, st_bytes).is_err() {
        return -14;
    }
    0
}

/// [T-005b] `fstat` sin copia al usuario: lo comparten `fstat` y `statx(fd, "", AT_EMPTY_PATH)`
/// (así consulta `File::metadata()` de la std de Rust: rustc lo hace antes de mapear cada .rlib).
pub(super) fn fstat_inner(fd: i32) -> Result<Stat, i32> {
    if fd < 0 || fd as usize >= process::MAX_FDS { return Err(-9); }
    let proc = match process::current_process() {
        Some(p) => p,
        None => return Err(-3),
    };
    let entry = match process::fd_get(proc, fd as usize) {
        Some(e) => e,
        None => return Err(-9),
    };

    let mut st = Stat::default();
    match &entry.fd_type {
        process::FdType::Stdin | process::FdType::Stdout | process::FdType::Stderr => {
            st.st_mode = 0o020620;
            devfs_identity(&mut st, "pts");
        }
        process::FdType::FsFile(info) => {
            let path_str = core::str::from_utf8(&info.path[..info.path_len]).unwrap_or("");
            // [T-073] Con identidad guardada al abrir, los metadatos van POR
            // INODO (sin resolver la ruta). Borrado abierto: como siempre.
            let meta_ino = crate::fs::open_file::identity(info.ofd)
                .and_then(|(mid, ino)| crate::drivers::storage::vfs::metadata_by_mount_id(mid, ino));
            // [T-001] fstat por el contrato: inodo, nlink y bloques reales (no inventados).
            if let Some(Ok(m)) = meta_ino {
                stat_from_metadata(&mut st, path_str, &m);
            } else if let Some(Ok(m)) = crate::drivers::storage::vfs::with_fs(path_str, |fs| fs.metadata(path_str)) {
                stat_from_metadata(&mut st, path_str, &m);
            } else if let Some((mode, uid, gid, sz, is_dir, _is_symlink)) = crate::drivers::storage::vfs::meta_fs(path_str) {
                st.st_mode = mode;
                st.st_uid = uid;
                st.st_gid = gid;
                st.st_size = sz as i64;
                st.st_blksize = 512;
                st.st_blocks = (st.st_size + 511) / 512;
                st.st_nlink = if is_dir { 2 } else { 1 };
                st.st_dev = vfs::st_dev_of(path_str);
            } else {
                st.st_mode = 0o100644;
                st.st_size = info.size as i64;
                st.st_blksize = 512;
                st.st_blocks = (st.st_size + 511) / 512;
                st.st_nlink = 1;
            }
        }
        process::FdType::Device(info) => {
            use process::DeviceType as D;
            let name = match info.dev_type {
                D::Kbd => "kbd", D::Null => "null",
                D::Zero => "zero", D::Urandom => "urandom", D::Dsp => "dsp",
                D::Drm => "dri/card0", D::Tty => "tty",
                D::Recovery => "recovery",
                D::Block(c) => {
                    match crate::drivers::storage::blocks::by_code(c) {
                        Some(n) => block_identity(&mut st, &n),
                        None => { st.st_mode = 0o060660; st.st_rdev = c as u64; }
                    }
                    ""
                }
            };
            if !name.is_empty() {
                st.st_mode = devfs_mode(name);
                devfs_identity(&mut st, name);
            }
        }
        process::FdType::PipeRead(_) | process::FdType::PipeWrite(_) => {
            st.st_mode = 0o010666;
        }
        process::FdType::Socket(_) | process::FdType::SocketPairEnd { .. } => {
            st.st_mode = 0o140777; // S_IFSOCK
            st.st_size = 0;
        }
        process::FdType::EventFd(_) => {
            st.st_mode = 0o020666; // S_IFCHR
            st.st_size = 0;
        }
        process::FdType::Epoll(_) => {
            st.st_mode = 0o020666; // S_IFCHR
            st.st_size = 0;
        }
        process::FdType::TimerFd(_) | process::FdType::SignalFd(_) => {
            st.st_mode = 0o020666; // S_IFCHR
            st.st_size = 0;
        }
        process::FdType::PtyMaster(_) | process::FdType::PtySlave(_) | process::FdType::PidFd(_) | process::FdType::IoUring(_) | process::FdType::Mq(_) | process::FdType::Fanotify(_) | process::FdType::Inotify(_) => {
            st.st_mode = 0o020666; // S_IFCHR
            st.st_size = 0;
        }
        process::FdType::ProcFile(info) => {
            let content = crate::drivers::storage::procfs::generate_content(info.file_type);
            st.st_mode = 0o100444; // S_IFREG | 0444
            st.st_size = content.len() as i64;
            st.st_blksize = 512;
            st.st_blocks = (st.st_size + 511) / 512;
            st.st_nlink = 1;
        }
    }
    Ok(st)
}

pub(super) fn sys_lstat(path_ptr: usize, statbuf_ptr: usize) -> i64 {
    if statbuf_ptr == 0 || !verify_user_buffer(statbuf_ptr, core::mem::size_of::<Stat>()) {
        return -14;
    }
    if !verify_user_string(path_ptr, 256) {
        return -14;
    }
    let mut path_buf = [0u8; 256];
    let path_len = match paging::copy_cstr_from_user(&mut path_buf, path_ptr) {
        Ok(n) => n, Err(()) => return -14,
    };
    let actual_len = path_buf.iter().position(|&b| b == 0).unwrap_or(path_len);
    let raw_rel = alloc::string::String::from(core::str::from_utf8(&path_buf[..actual_len]).unwrap_or(""));
    let actual_len = if raw_rel.is_empty() { 0 } else { resolve_with_cwd(&raw_rel, &mut path_buf) };
    let path = core::str::from_utf8(&path_buf[..actual_len]).unwrap_or("");

    {
        // [CICLO 51] contrato `FileSystem` (lstat no sigue el enlace: metadatos del propio nodo)
        let stat_res = match vfs::metadata_of(path, false).flatten() {
            Some(Ok(m)) => {
                let mut st = Stat::default();
                stat_from_metadata(&mut st, path, &m);
                Some(st)
            }
            _ => None,
        };
        if let Some(st) = stat_res {
            let bytes = crate::mem::plain::as_bytes(&st);
            if paging::copy_to_user(statbuf_ptr, bytes).is_err() {
                return -14;
            }
            return 0;
        }
    }

    // Fallback to normal stat
    sys_stat(path_ptr, statbuf_ptr) as i64
}

pub(super) fn sys_fstatat(dirfd: i32, path_ptr: usize, stat_ptr: usize, flags: i32) -> i32 {
    const AT_NO_AUTOMOUNT: i32 = 0x800;
    if dirfd != AT_FDCWD && (dirfd < 0 || dirfd as usize >= process::MAX_FDS) {
        return -9; // -EBADF
    }
    if (flags & !(AT_SYMLINK_NOFOLLOW | AT_EMPTY_PATH | AT_NO_AUTOMOUNT)) != 0 {
        return -22; // -EINVAL
    }
    // [2.1.0] `fstatat(fd, "", AT_EMPTY_PATH)` es fstat(fd) (fstat(AT_FDCWD) es
    // el cwd): glibc lo usa en la emulación de fchmodat con AT_SYMLINK_NOFOLLOW
    // sobre un descriptor O_PATH. Antes devolvía EINVAL.
    if (flags & AT_EMPTY_PATH) != 0 && path_ptr != 0 {
        let mut b = [0u8; 1];
        if paging::copy_from_user(&mut b, path_ptr, 1).is_ok() && b[0] == 0 {
            if !verify_user_buffer(stat_ptr, core::mem::size_of::<Stat>()) { return -14; }
            let st = if dirfd == AT_FDCWD {
                match process::current_process() {
                    Some(p) => {
                        let cwd = alloc::string::String::from(core::str::from_utf8(&p.cwd[..p.cwd_len]).unwrap_or("/"));
                        stat_path_internal(if cwd.is_empty() { "/" } else { &cwd })
                    }
                    None => Err(-3),
                }
            } else {
                fstat_inner(dirfd)
            };
            return match st {
                Ok(st) => {
                    let bytes = crate::mem::plain::as_bytes(&st);
                    if paging::copy_to_user(stat_ptr, bytes).is_ok() { 0 } else { -14 }
                }
                Err(e) => if e < 0 { e } else { -2 },
            };
        }
    }
    let flags = flags & AT_SYMLINK_NOFOLLOW;
    match with_dirfd(dirfd, || if (flags & AT_SYMLINK_NOFOLLOW) != 0 { sys_lstat(path_ptr, stat_ptr) as i32 } else { sys_stat(path_ptr, stat_ptr) as i32 }) { Ok(r) => r, Err(e) => e }
}

pub(super) fn sys_statx(dirfd: i32, path_ptr: usize, flags: i32, mask: u32, statxbuf_ptr: usize) -> i64 {
    if dirfd != AT_FDCWD && (dirfd < 0 || dirfd as usize >= process::MAX_FDS) {
        return -9; // -EBADF
    }
    if !verify_user_string(path_ptr, 256) || !verify_user_buffer(statxbuf_ptr, core::mem::size_of::<Statx>()) {
        return -14; // -EFAULT
    }
    let mut path_buf = [0u8; 256];
    let path = match read_user_path(path_ptr, &mut path_buf) {
        Some(s) => s,
        None => return -14,
    };
    // [T-005b] Antes `statx` ignoraba `dirfd` y `flags`: `statx(fd, "", AT_EMPTY_PATH)`
    // (File::metadata() de la std de Rust) devolvía ENOENT y rustc fallaba con
    // "failed to mmap file ... No such file or directory" sobre cada .rlib.
    let st = if path.is_empty() {
        if (flags & AT_EMPTY_PATH) == 0 || dirfd == AT_FDCWD { return -2; } // -ENOENT (como Linux)
        match fstat_inner(dirfd) { Ok(s) => s, Err(e) => return e as i64 }
    } else {
        let r = with_dirfd(dirfd, || {
            let mut abs = [0u8; 256];
            let n = resolve_with_cwd(path, &mut abs);
            let abs_path = core::str::from_utf8(&abs[..n]).unwrap_or("");
            if (flags & AT_SYMLINK_NOFOLLOW) != 0 { lstat_path_internal(abs_path) } else { stat_path_internal(abs_path) }
        });
        match r { Ok(Ok(s)) => s, Ok(Err(e)) => return e as i64, Err(e) => return e as i64 }
    };

    let mut sx = Statx::default();
    sx.stx_mask = mask & STATX_BASIC_STATS;
    sx.stx_blksize = st.st_blksize as u32;
    sx.stx_nlink = st.st_nlink as u32;
    sx.stx_uid = st.st_uid;
    sx.stx_gid = st.st_gid;
    sx.stx_mode = st.st_mode as u16;
    sx.stx_ino = st.st_ino;
    // [2.1.0] dev/rdev: sin ellos la terminal y /dev/null eran indistinguibles.
    sx.stx_dev_major = ((st.st_dev >> 8) & 0xfff) as u32;
    sx.stx_dev_minor = ((st.st_dev & 0xff) | ((st.st_dev >> 12) & !0xff)) as u32;
    sx.stx_rdev_major = ((st.st_rdev >> 8) & 0xfff) as u32;
    sx.stx_rdev_minor = ((st.st_rdev & 0xff) | ((st.st_rdev >> 12) & !0xff)) as u32;
    sx.stx_size = st.st_size as u64;
    sx.stx_blocks = st.st_blocks as u64;
    sx.stx_atime.tv_sec = st.st_atime;
    sx.stx_mtime.tv_sec = st.st_mtime;
    sx.stx_ctime.tv_sec = st.st_ctime;
    sx.stx_btime.tv_sec = st.st_ctime;

    let sx_bytes = crate::mem::plain::as_bytes(&sx);
    if paging::copy_to_user(statxbuf_ptr, sx_bytes).is_err() {
        return -14;
    }
    0
}
