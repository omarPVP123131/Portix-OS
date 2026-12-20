//! Volcado diferido, sincronización y verificación de los sistemas de ficheros.
//!
//! Separado de `drivers/storage/vfs.rs` sin cambios en el código (T-263).

use super::*;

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
    if !crate::arch::bkl::is_owner() { return; }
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
