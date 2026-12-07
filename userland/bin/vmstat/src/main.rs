//! vmstat — Memoria virtual, leída de /proc/meminfo.
//!
//! [2.2.0] Antes completaba la línea de Linux con cifras fijas (1 proceso
//! ejecutable, 100 interrupciones, 200 cambios de contexto, CPU 100 % ociosa).
//! Ahora sólo muestra la memoria, que es lo que el núcleo publica; procesos,
//! E/S, sistema y CPU llegarán con los contadores reales de /proc/stat
//! (T-088 en docs/plan/TICKETS.md).
#![no_std]
#![no_main]

extern crate alloc;

use portix_rt::println;

fn kb(texto: &str, clave: &str) -> u64 {
    for l in texto.lines() {
        if let Some(resto) = l.strip_prefix(clave) {
            return resto.trim().split_whitespace().next().and_then(|s| s.parse().ok()).unwrap_or(0);
        }
    }
    0
}

#[no_mangle]
pub extern "C" fn main(_argc: i32, _argv: *const *const u8, _envp: *const *const u8) -> i32 {
    let bytes = match portix_rt::fs::read("/proc/meminfo") {
        Ok(b) => b,
        Err(e) => {
            println!("vmstat: no se pudo leer /proc/meminfo (error {})", e);
            return 1;
        }
    };
    let t = core::str::from_utf8(&bytes).unwrap_or("");
    let swpd = kb(t, "SwapTotal:").saturating_sub(kb(t, "SwapFree:"));
    println!("-----------memory----------");
    println!("  swpd   free   buff  cache");
    println!("{:6} {:6} {:6} {:6}", swpd, kb(t, "MemFree:"), kb(t, "Buffers:"), kb(t, "Cached:"));
    println!("(procs, io, system y cpu: el nucleo aun no publica esos contadores)");
    0
}
