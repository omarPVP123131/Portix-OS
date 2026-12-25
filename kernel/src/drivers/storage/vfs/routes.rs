//! Resolución de rutas SIN cerrojo (RFC-0008, T-075): la tabla de montajes
//! vive en una instantánea inmutable publicada por generación. Los lectores
//! (`resolve_fs`, la identidad de los descriptores) la leen con una `Guard`
//! del modelo de reclamación; los escritores (mount/unmount, raros) mutan el
//! estado bajo su cerrojo de siempre y reconstruyen la instantánea al final.
//! La instantánea retirada se libera «al aviso»: cota de memoria garantizada.

use super::*;

/// Una entrada de la tabla de montajes copiada para la instantánea. Los
/// índices son LOS MISMOS que los de `VfsState.table` (se copia en orden), así
/// que el `idx` que da `resolve` vale para los caminos con datos de siempre.
struct MountCopy {
    path: [u8; 64],
    len: usize,
    fs_type: FsType,
    id: u64,
    generic: bool,
}

impl MountCopy {
    const fn empty() -> Self {
        MountCopy { path: [0; 64], len: 0, fs_type: FsType::Fat32, id: 0, generic: false }
    }
}

/// La instantánea inmutable que los lectores consultan sin cerrojo.
struct RouteSnap {
    snapshot_table: [MountCopy; MAX_MOUNTS],
    count: usize,
}

static VFS_ROUTES: core::sync::atomic::AtomicPtr<RouteSnap> =
    core::sync::atomic::AtomicPtr::new(core::ptr::null_mut());

/// Reconstruye la instantánea desde el estado del VFS y publica la nueva,
/// retirando la anterior por el modelo de reclamación. Se llama DESPUÉS de que
/// la mutación de la tabla es visible (con el resultado ya en `VfsState`).
pub(super) fn rebuild() {
    let mut snapshot_table: [MountCopy; MAX_MOUNTS] = [const { MountCopy::empty() }; MAX_MOUNTS];
    let count: usize;
    {
        let g = VFS.read();
        let n = g.count.min(MAX_MOUNTS);
        for i in 0..n {
            snapshot_table[i] = MountCopy {
                path: g.table[i].path,
                len: g.table[i].path_len,
                fs_type: g.table[i].fs_type,
                id: g.table[i].id,
                generic: g.generic_fs[i].is_some(),
            };
        }
        count = n;
    }
    let new_snap = alloc::boxed::Box::into_raw(alloc::boxed::Box::new(RouteSnap { snapshot_table, count }));
    let old_snap = VFS_ROUTES.swap(new_snap, core::sync::atomic::Ordering::AcqRel);
    if !old_snap.is_null() {
        // La instantánea anterior se libera cuando ninguna CPU la esté leyendo
        // (la generación y las reservas publicadas lo deciden; si nadie la
        // reserva, el siguiente punto de reposo la suelta).
        crate::sync::generations::retire(old_snap as usize, drop_snapshot);
    }
}

/// Suelta una instantánea retirada (la función que el modelo de reclamación
/// llama al vencer la gracia).
fn drop_snapshot(ptr: usize) {
    if ptr != 0 {
        // SAFETY: `ptr` salió de `Box::into_raw` en `rebuild` y el modelo de
        // reclamación sólo la llama cuando ninguna CPU tiene la instantánea
        // reservada; la reconstrucción de la caja es exclusiva.
        unsafe { drop(alloc::boxed::Box::from_raw(ptr as *mut RouteSnap)) };
    }
}

/// Resolución SIN cerrojo: guardia sobre la instantánea publicada y el mismo
/// barrido de prefijos más largo que hace `VfsState::resolve_fs`.
pub(super) fn resolve(path: &str) -> (FsType, usize) {
    let p = VFS_ROUTES.load(core::sync::atomic::Ordering::Acquire);
    if p.is_null() {
        // Arranque (sin instantánea publicada todavía): el camino de siempre.
        return VFS.read().resolve_fs(path);
    }
    let Some(guard) = crate::sync::generations::reserve(p as usize) else {
        // Reservas llenas (no ocurre en la resolución, que reserva uno): el
        // camino de siempre.
        return VFS.read().resolve_fs(path);
    };
    let r = {
        // SAFETY: la instantánea está publicada y reservada por esta CPU: el
        // modelo de reclamación no la libera mientras la guardia viva.
        let s = unsafe { &*p };
        let path_bytes = path.as_bytes();
        let path_len = path_bytes.len();
        let mut best: Option<(usize, usize)> = None; // (longitud, índice)
        for i in 0..s.count {
            let mp_len = s.snapshot_table[i].len;
            if mp_len == 0 { continue; }
            let is_root = mp_len == 1 && s.snapshot_table[i].path[0] == b'/';
            let matches = if is_root {
                path_len >= 1 && path_bytes[0] == b'/'
            } else {
                path_len >= mp_len && &s.snapshot_table[i].path[..mp_len] == &path_bytes[..mp_len]
                    && (path_len == mp_len || path_bytes[mp_len] == b'/' || s.snapshot_table[i].path[mp_len - 1] == b'/')
            };
            if matches {
                match best {
                    Some((l, _)) if l > mp_len => {}
                    _ => best = Some((mp_len, i)),
                }
            }
        }
        match best {
            Some((_, i)) => (s.snapshot_table[i].fs_type, i),
            None => (FsType::Fat32, usize::MAX),
        }
    };
    drop(guard);
    r
}

/// ¿El montaje `idx` de la instantánea tiene `generic_fs`? (la identidad de
/// T-073 sólo cubre esos montajes: los demás dan `None`, como antes).
pub(super) fn has_generic(idx: usize) -> bool {
    let p = VFS_ROUTES.load(core::sync::atomic::Ordering::Acquire);
    if p.is_null() { return false; }
    let Some(guard) = crate::sync::generations::reserve(p as usize) else { return false };
    let r = {
        // SAFETY: instantánea publicada y reservada por esta CPU.
        let s = unsafe { &*p };
        idx < s.count && s.snapshot_table[idx].generic
    };
    drop(guard);
    r
}

/// El id estable del montaje `idx` (la identidad de T-073) desde la
/// instantánea, sin cerrojo. `None` si el índice no existe.
pub(super) fn id_at(idx: usize) -> Option<u64> {
    let p = VFS_ROUTES.load(core::sync::atomic::Ordering::Acquire);
    if p.is_null() { return None; }
    let Some(guard) = crate::sync::generations::reserve(p as usize) else { return None };
    let r = {
        // SAFETY: instantánea publicada y reservada por esta CPU.
        let s = unsafe { &*p };
        if idx < s.count { Some(s.snapshot_table[idx].id) } else { None }
    };
    drop(guard);
    r
}
