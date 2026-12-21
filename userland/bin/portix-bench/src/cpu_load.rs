//! Carga de CPU con funciones nombradas para el profiler del núcleo.
//!
//! Separado de `main.rs` sin cambios en el código (T-269).

use super::*;

// ─────────────────────────────────────────────────────────────────────────────
//  [FRENTE C] Carga de CPU en Ring 3 con funciones NOMBRADAS, para que el
//  profiler del kernel (/proc/profiler) tenga algo real que atribuir: dos
//  funciones no inlineables con un reparto de trabajo conocido (3:1).
// ─────────────────────────────────────────────────────────────────────────────
#[inline(never)]
#[no_mangle]
pub extern "C" fn quemar_fnv(iteraciones: u64, semilla: u64) -> u64 {
    let mut h = 0xcbf29ce484222325u64 ^ semilla;
    let mut i = 0u64;
    while i < iteraciones {
        h ^= i & 0xFF;
        h = h.wrapping_mul(0x100000001b3);
        i += 1;
    }
    core::hint::black_box(h)
}

#[inline(never)]
#[no_mangle]
pub extern "C" fn quemar_collatz(iteraciones: u64, semilla: u64) -> u64 {
    let mut n = (semilla | 1).max(3);
    let mut acumulado = 0u64;
    let mut i = 0u64;
    while i < iteraciones {
        n = if n & 1 == 0 { n >> 1 } else { n.wrapping_mul(3).wrapping_add(1) };
        if n <= 1 { n = semilla.wrapping_add(i) | 1; }
        // El resultado depende de la órbita entera: el compilador no puede
        // sustituir el bucle por una fórmula cerrada.
        acumulado = acumulado.wrapping_add(n);
        i += 1;
    }
    core::hint::black_box(acumulado)
}

fn monotonic_ms() -> u64 {
    let mut ts = portix_rt::syscall::Timespec { tv_sec: 0, tv_nsec: 0 };
    let _ = portix_rt::syscall::sys_clock_gettime(1, &mut ts as *mut _);
    (ts.tv_sec as u64) * 1000 + (ts.tv_nsec as u64) / 1_000_000
}

pub(super) fn carga_cpu(segundos: u64) -> i32 {
    println!("[CPU-BENCH] carga de CPU en Ring 3 durante {} s: quemar_fnv (3 llamadas por ronda) + quemar_collatz (1 llamada por ronda)", segundos);
    let inicio = monotonic_ms();
    let fin = inicio + segundos * 1000;
    let mut rondas = 0u64;
    let mut acc = 0u64;
    let (mut tsc_fnv, mut tsc_collatz) = (0u64, 0u64);
    let t0 = read_tsc();
    loop {
        let a = read_tsc();
        acc ^= quemar_fnv(200_000, rondas);
        acc ^= quemar_fnv(200_000, rondas + 1);
        acc ^= quemar_fnv(200_000, rondas + 2);
        let b = read_tsc();
        acc ^= quemar_collatz(200_000, rondas);
        let c = read_tsc();
        tsc_fnv += b.saturating_sub(a);
        tsc_collatz += c.saturating_sub(b);
        rondas += 1;
        if rondas % 4 == 0 && monotonic_ms() >= fin { break; }
    }
    let ciclos = read_tsc().saturating_sub(t0);
    let total = (tsc_fnv + tsc_collatz).max(1);
    // Reparto REAL medido con el TSC: es contra esto contra lo que se debe
    // comparar el reparto de muestras que publique /proc/profiler.
    println!("[CPU-BENCH-SHARE] quemar_fnv={}% quemar_collatz={}% (medido con TSC por funcion)",
             tsc_fnv * 100 / total, tsc_collatz * 100 / total);
    println!("[CPU-BENCH-DONE] rondas={} ciclos_tsc={} resultado={:#x}", rondas, ciclos, core::hint::black_box(acc));
    0
}
