//! [2.2.0] Operaciones de metadatos de la línea base (las de px-bench), en ciclos TSC por
//! operación, sobre `<dir>/meta.fijo`: stat, open+close y crear y borrar un fichero vacío. Con
//! `kvm_profile.py --load meta_samples` el monitor toma además muestras del RIP: en qué
//! funciones del núcleo se van.

use linux_rt::println;
use linux_rt::sys::{self, call};

use crate::read_tsc;
use crate::smp::smp_number;

const O_CREAT_WRONLY_TRUNC: u64 = 0x241;

/// Reservas del montículo del núcleo desde el arranque (`heap:` de /proc/smp). Leer /proc/smp
/// reserva también: el que mide resta dos lecturas iguales.
fn heap_allocs() -> u64 {
    smp_number("heap:", " reservas ")
}

/// `<dir>/<name>` terminado en 0 en `out` (vacío si no cabe).
fn join<'a>(out: &'a mut [u8; 256], dir: &[u8], name: &[u8]) -> &'a [u8] {
    let len = dir.len() + 1 + name.len();
    if len + 1 > out.len() {
        return &[];
    }
    out[..dir.len()].copy_from_slice(dir);
    out[dir.len()] = b'/';
    out[dir.len() + 1..len].copy_from_slice(name);
    out[len] = 0;
    &out[..len + 1]
}

pub(crate) fn metadata_ops(n: u64, dir: &[u8], only: &[u8]) -> i32 {
    let shown = core::str::from_utf8(dir).unwrap_or("?");
    let (mut fixed_buf, mut tmp_buf) = ([0u8; 256], [0u8; 256]);
    let fixed = join(&mut fixed_buf, dir, b"meta.fijo");
    let tmp = join(&mut tmp_buf, dir, b"meta.tmp");
    if fixed.is_empty() || tmp.is_empty() {
        println!("[META] FALLO: ruta demasiado larga ({})", shown);
        return 1;
    }
    let (fixed, tmp) = (fixed.as_ptr() as u64, tmp.as_ptr() as u64);
    let mut st = [0u8; 144];
    let st_ptr = st.as_mut_ptr() as u64;
    // SAFETY (todas las llamadas de esta función): `fixed` y `tmp` son rutas terminadas en 0 de
    // esta pila y `st` es un `struct stat` de Linux (144 bytes); open/close/unlink no escriben
    // memoria del proceso.
    let fd = unsafe { call(sys::OPEN, fixed, O_CREAT_WRONLY_TRUNC, 0o644) };
    if fd < 0 {
        println!("[META] FALLO: no se pudo crear {}/meta.fijo ({})", shown, fd);
        return 1;
    }
    sys::close(fd as u64);
    // SAFETY: ver arriba.
    let stat_op = || unsafe { call(sys::STAT, fixed, st_ptr, 0) } == 0;
    let open_op = || {
        // SAFETY: ver arriba.
        let fd = unsafe { call(sys::OPEN, fixed, 0, 0) };
        fd >= 0 && sys::close(fd as u64) == 0
    };
    let create_op = || {
        // SAFETY: ver arriba.
        let fd = unsafe { call(sys::OPEN, tmp, O_CREAT_WRONLY_TRUNC, 0o644) };
        // SAFETY: ver arriba.
        fd >= 0 && sys::close(fd as u64) == 0 && unsafe { call(sys::UNLINK, tmp, 0, 0) } == 0
    };
    let measure = |f: &dyn Fn() -> bool| -> Option<u64> {
        for _ in 0..200 {
            if !f() {
                return None;
            }
        }
        let mut best = u64::MAX;
        for _ in 0..5 {
            let t0 = read_tsc();
            for _ in 0..n / 5 {
                if !f() {
                    return None;
                }
            }
            best = best.min(read_tsc().saturating_sub(t0) / (n / 5).max(1));
        }
        Some(best)
    };
    // `solo` (stat, open o create) mide sólo una: así las muestras del RIP son de esa operación.
    let selected = |o: &[u8]| only.is_empty() || only == o;
    // Reservas del montículo del núcleo por operación (100 de cada una).
    let allocs_per_op = |f: &dyn Fn() -> bool| -> u64 {
        let r0 = heap_allocs();
        for _ in 0..100 {
            f();
        }
        heap_allocs().saturating_sub(r0) / 100
    };
    let (allocs_stat, allocs_open, allocs_create) = (allocs_per_op(&stat_op), allocs_per_op(&open_op), allocs_per_op(&create_op));
    println!("[META] reservas del monticulo por op: stat={} open+close={} crear+borrar={}", allocs_stat, allocs_open, allocs_create);
    let stat = if selected(b"stat") { measure(&stat_op) } else { Some(0) };
    let open = if selected(b"open") { measure(&open_op) } else { Some(0) };
    let create = if selected(b"create") { measure(&create_op) } else { Some(0) };
    // SAFETY: ver arriba.
    unsafe { call(sys::UNLINK, fixed, 0, 0) };
    match (stat, open, create) {
        (Some(s), Some(a), Some(c)) => {
            println!("[META] ciclos/op (mejor de 5 x {}): stat={} open+close={} crear+borrar={}", n / 5, s, a, c);
            0
        }
        _ => {
            println!("[META] FALLO: una operacion devolvio error");
            1
        }
    }
}
