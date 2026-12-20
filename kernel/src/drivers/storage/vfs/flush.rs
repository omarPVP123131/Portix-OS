//! Volcado diferido, sincronización y verificación de los sistemas de ficheros.
//!
//! Separado de `drivers/storage/vfs.rs` sin cambios en el código (T-263).

use super::*;

/// Tick en que vence el primer volcado pendiente (`u64::MAX` = nada pendiente).
static FLUSH_DUE: core::sync::atomic::AtomicU64 = core::sync::atomic::AtomicU64::new(u64::MAX);

/// Lo llama el sistema de ficheros (con el VFS tomado) al dejar cambios sin volcar.
pub fn announce_flush(due: u64) {
    FLUSH_DUE.fetch_min(due, core::sync::atomic::Ordering::SeqCst);
}

/// ¿Hay cambios en memoria sin volcar en algún sistema?
#[inline]
pub fn flush_pending() -> bool {
    FLUSH_DUE.load(core::sync::atomic::Ordering::Relaxed) != u64::MAX
}

/// [2.2.0] ¿Hay un volcado vencido? (sin hacerlo).
#[inline]
pub fn flush_due() -> bool {
    let due = FLUSH_DUE.load(core::sync::atomic::Ordering::Relaxed);
    due != u64::MAX && crate::time::pit::ticks() >= due
}

/// Vuelca lo que ya venció. Sólo con el cerrojo grande en la mano y el VFS
/// libre: si alguien lo tiene (está dentro de una operación de ficheros, quizá
/// esta misma CPU más arriba en la pila) se deja para la próxima vez.
pub fn flush_if_due() {
    let due = FLUSH_DUE.load(core::sync::atomic::Ordering::Relaxed);
    if due == u64::MAX || crate::time::pit::ticks() < due { return; }
    if !crate::arch::bkl::is_owner() { return; }
    let Some(mut g) = VFS.try_lock() else { return; };
    FLUSH_DUE.store(u64::MAX, core::sync::atomic::Ordering::SeqCst);
    let now = crate::time::pit::ticks();
    for fs in g.generic_fs.iter_mut().flatten() {
        if let Some(next) = fs.volcar_vencido(now) { announce_flush(next); }
    }
}

/// Vuelca ya todo lo pendiente de todos los sistemas montados (`sync(2)`,
/// apagado, antes de E/S cruda al disco). Devuelve el primer error.
pub fn sync_all() -> Result<(), i32> {
    let mut g = VFS.lock();
    FLUSH_DUE.store(u64::MAX, core::sync::atomic::Ordering::SeqCst);
    let mut r = Ok(());
    for fs in g.generic_fs.iter_mut().flatten() {
        if let Err(e) = fs.sincronizar() { if r.is_ok() { r = Err(e); } }
    }
    r
}

/// [T-179] `/proc/sys/vm/drop_caches`: descarta la caché de bloques (y la de
/// rutas) de cada sistema montado. Sólo hay copias limpias: lo sucio vive en
/// el lote de ext2 hasta el volcado y no se toca, como en Linux.
pub fn drop_caches() {
    let mut g = VFS.lock();
    for fs in g.generic_fs.iter_mut().flatten() { fs.descartar_cache_bloques(); }
}

/// Como `sync_all`, sin esperar por el VFS (apagado, reinicio).
pub fn sync_all_if_free() {
    let Some(mut g) = VFS.try_lock() else { return; };
    FLUSH_DUE.store(u64::MAX, core::sync::atomic::Ordering::SeqCst);
    for fs in g.generic_fs.iter_mut().flatten() { let _ = fs.sincronizar(); }
}

/// Como `sync_all`, pero sólo si hay algo pendiente (barato si no).
/// Antes de leer o escribir el disco por debajo del sistema de ficheros: lo
/// que se lea debe ser lo que el sistema de ficheros ya escribió.
pub fn flush_pending_now() {
    if flush_pending() { let _ = sync_all(); }
}

/// [CICLO 51] Verificador de invariantes de TODOS los sistemas montados bajo
/// el contrato. Devuelve (punto de montaje, tipo, informe).
/// [2.2.0] Antes vuelca lo pendiente: se verifica lo que hay en el disco (el
/// runner pasa después `e2fsck` del anfitrión sobre la imagen).
pub fn verify_all() -> Vec<(String, &'static str, crate::fs::InformeVerificacion)> {
    flush_pending_now();
    let mut g = VFS.lock();
    let mut output = Vec::new();
    let n = g.count;
    let mut ram_done = false;
    for i in 0..n {
        let plen = g.table[i].path_len;
        let path = String::from(core::str::from_utf8(&g.table[i].path[..plen]).unwrap_or("?"));
        let kind = g.table[i].fs_type;
        if g.generic_fs[i].is_some() {
            if let Some(fs) = g.generic_fs[i].as_mut() {
                let tnombre = fs.tipo();
                if let Ok(inf) = fs.verificar() { output.push((path, tnombre, inf)); }
            }
        } else if kind == FsType::RamFs && !ram_done {
            ram_done = true;
            if let Some(ram) = g.ramfs.as_mut() {
                let inf = crate::fs::SistemaDeFicheros::verificar(ram).unwrap_or_default();
                output.push((path, "ramfs", inf));
            }
        }
    }
    output
}
