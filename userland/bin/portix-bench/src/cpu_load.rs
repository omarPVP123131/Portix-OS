//! Carga de CPU con funciones nombradas para el profiler del núcleo.
//!
//! Separado de `main.rs` sin cambios en el código (T-269).

use super::*;

// ─────────────────────────────────────────────────────────────────────────────
//  [FRENTE C] Carga de CPU en Ring 3 con funciones NOMBRADAS, para que el
//  profiler del kernel (/proc/profiler) tenga algo real que atribuir: dos
//  funciones no inlineables con un reparto medio de trabajo 3:1 y duraciones variables por ronda (T-274).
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
    println!("[CPU-BENCH] carga de CPU en Ring 3 durante {} s: rondas de burn_fnv (3 llamadas) y burn_collatz (1) con duraciones variables (media 200000 iteraciones por llamada)", seconds);
    let start = monotonic_ms();
    let end = start + seconds * 1000;
    let mut rounds = 0u64;
    let mut acc = 0u64;
    let (mut tsc_fnv, mut tsc_collatz) = (0u64, 0u64);
    let t0 = read_tsc();
    // [T-274] Duraciones variables por llamada (LCG sembrado con el TSC,
    // 150_000..=250_000 en torno a 200_000): una ronda de duracion fija entra
    // en resonancia con el tick de 100 Hz (que muestrea y que expulsa al
    // proceso), las fases de muestreo se repiten en cada cuanto y el reparto
    // muestreado se sesga frente al TSC (en CI: 52 % frente a 75 %). Con
    // duraciones variables la fase se reparte al azar y ambos repartos
    // miden lo mismo; las ventanas TSC siguen midiendo el trabajo real.
    let mut lcg_state = t0 ^ 0x9E37_79B9_7F4A_7C15;
    let mut next_jitter = move || {
        lcg_state = lcg_state.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        150_000u64 + ((lcg_state >> 33) % 100_001)
    };
    loop {
        let a = read_tsc();
        acc ^= burn_fnv(next_jitter(), rounds);
        acc ^= burn_fnv(next_jitter(), rounds + 1);
        acc ^= burn_fnv(next_jitter(), rounds + 2);
        let b = read_tsc();
        acc ^= burn_collatz(next_jitter(), rounds);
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
    println!("[CPU-BENCH-SHARE] burn_fnv={}% burn_collatz={}% (medido con TSC por funcion)",
             tsc_fnv * 100 / total, tsc_collatz * 100 / total);
    println!("[CPU-BENCH-DONE] rondas={} cycles_tsc={} resultado={:#x}", rounds, cycles, core::hint::black_box(acc));
    0
}
