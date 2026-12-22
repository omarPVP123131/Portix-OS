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
pub extern "C" fn burn_fnv(iterations: u64, seed: u64) -> u64 {
    let mut h = 0xcbf29ce484222325u64 ^ seed;
    let mut i = 0u64;
    while i < iterations {
        h ^= i & 0xFF;
        h = h.wrapping_mul(0x100000001b3);
        i += 1;
    }
    core::hint::black_box(h)
}

#[inline(never)]
#[no_mangle]
pub extern "C" fn burn_collatz(iterations: u64, seed: u64) -> u64 {
    let mut n = (seed | 1).max(3);
    let mut accumulated = 0u64;
    let mut i = 0u64;
    while i < iterations {
        n = if n & 1 == 0 { n >> 1 } else { n.wrapping_mul(3).wrapping_add(1) };
        if n <= 1 { n = seed.wrapping_add(i) | 1; }
        // El resultado depende de la órbita entera: el compilador no puede
        // sustituir el bucle por una fórmula cerrada.
        accumulated = accumulated.wrapping_add(n);
        i += 1;
    }
    core::hint::black_box(accumulated)
}

fn monotonic_ms() -> u64 {
    let mut ts = portix_rt::syscall::Timespec { tv_sec: 0, tv_nsec: 0 };
    let _ = portix_rt::syscall::sys_clock_gettime(1, &mut ts as *mut _);
    (ts.tv_sec as u64) * 1000 + (ts.tv_nsec as u64) / 1_000_000
}

pub(super) fn cpu_load(seconds: u64) -> i32 {
    println!("[CPU-BENCH] carga de CPU en Ring 3 durante {} s: burn_fnv (3 llamadas por ronda) + burn_collatz (1 llamada por ronda)", seconds);
    let start = monotonic_ms();
    let end = start + seconds * 1000;
    let mut rounds = 0u64;
    let mut acc = 0u64;
    let (mut tsc_fnv, mut tsc_collatz) = (0u64, 0u64);
    let t0 = read_tsc();
    loop {
        let a = read_tsc();
        acc ^= burn_fnv(200_000, rounds);
        acc ^= burn_fnv(200_000, rounds + 1);
        acc ^= burn_fnv(200_000, rounds + 2);
        let b = read_tsc();
        acc ^= burn_collatz(200_000, rounds);
        let c = read_tsc();
        tsc_fnv += b.saturating_sub(a);
        tsc_collatz += c.saturating_sub(b);
        rounds += 1;
        if rounds % 4 == 0 && monotonic_ms() >= end { break; }
    }
    let cycles = read_tsc().saturating_sub(t0);
    let total = (tsc_fnv + tsc_collatz).max(1);
    // Reparto REAL medido con el TSC: es contra esto contra lo que se debe
    // comparar el reparto de muestras que publique /proc/profiler.
    // La traza conserva los nombres de antes (`quemar_*`): la comprobación del runner la busca así.
    println!("[CPU-BENCH-SHARE] quemar_fnv={}% quemar_collatz={}% (medido con TSC por funcion)",
             tsc_fnv * 100 / total, tsc_collatz * 100 / total);
    println!("[CPU-BENCH-DONE] rondas={} ciclos_tsc={} resultado={:#x}", rounds, cycles, core::hint::black_box(acc));
    0
}
