// userland/bin/portix-bench/src/main.rs — Mediciones TSC reales desde Ring 3 (syscall, asignador, yield, carga CPU nombrada, estres fork/exec)
#![no_std]
#![no_main]

extern crate alloc;

use alloc::vec::Vec;
use portix_rt::println;
use portix_rt::syscall::{sys_getpid, sys_sched_yield, sys_fork, sys_execve, sys_waitpid, sys_exit};

// Submódulos separados de este fichero (T-269); se reexportan enteros.
mod cpu_load;
mod fork;
mod scaling;
mod scheduling;
mod profiles;
use cpu_load::*;
use fork::*;
use scaling::*;
use scheduling::*;
use profiles::*;

#[inline(always)]
fn read_tsc() -> u64 {
    #[cfg(target_arch = "x86_64")]
    unsafe {
        core::arch::x86_64::_rdtsc()
    }
    #[cfg(not(target_arch = "x86_64"))]
    {
        0
    }
}

fn arg_str(argv: *const *const u8, i: usize) -> &'static str {
    unsafe {
        let p = *argv.add(i);
        if p.is_null() { return ""; }
        let mut n = 0usize;
        while *p.add(n) != 0 { n += 1; }
        core::str::from_utf8(core::slice::from_raw_parts(p, n)).unwrap_or("")
    }
}

#[no_mangle]
pub extern "C" fn main(_argc: i32, _argv: *const *const u8, _envp: *const *const u8) -> i32 {
    if _argc >= 2 && !_argv.is_null() && arg_str(_argv, 1) == "cpu" {
        let seconds = if _argc >= 3 { arg_str(_argv, 2).parse::<u64>().unwrap_or(2) } else { 2 };
        return cpu_load(seconds.clamp(1, 30));
    }
    if _argc >= 2 && !_argv.is_null() && arg_str(_argv, 1) == "preemption" {
        let mode = if _argc >= 3 { arg_str(_argv, 2) } else { "syscall" };
        let meter = if _argc >= 4 { arg_str(_argv, 3) } else { "sleeping" };
        return measure_preemption(mode, meter);
    }
    if _argc >= 2 && !_argv.is_null() && arg_str(_argv, 1) == "keys" {
        let n = if _argc >= 3 { arg_str(_argv, 2).parse::<usize>().unwrap_or(512) } else { 512 };
        return key_burst(n.clamp(1, 8192));
    }
    if _argc >= 2 && !_argv.is_null() && arg_str(_argv, 1) == "wm-keyboard" {
        return wm_keyboard_with_stdin_reader();
    }
    if _argc >= 2 && !_argv.is_null() && arg_str(_argv, 1) == "pipe" {
        let n = if _argc >= 3 { arg_str(_argv, 2).parse::<u64>().unwrap_or(2000) } else { 2000 };
        let cross = _argc >= 4 && arg_str(_argv, 3) == "cross";
        return pipe_round_trips(n.clamp(1, 1_000_000), cross);
    }
    if _argc >= 2 && !_argv.is_null() && arg_str(_argv, 1) == "syscall" {
        let n = if _argc >= 3 { arg_str(_argv, 2).parse::<u64>().unwrap_or(200_000) } else { 200_000 };
        return syscall_breakdown(n.clamp(1000, 10_000_000));
    }
    if _argc >= 2 && !_argv.is_null() && arg_str(_argv, 1) == "meta" {
        let n = if _argc >= 3 { arg_str(_argv, 2).parse::<u64>().unwrap_or(20_000) } else { 20_000 };
        let dir = if _argc >= 4 { arg_str(_argv, 3) } else { "/root" };
        let only = if _argc >= 5 { arg_str(_argv, 4) } else { "" };
        return metadata_ops(n.clamp(5, 10_000_000), dir, only);
    }
    if _argc >= 2 && !_argv.is_null() && arg_str(_argv, 1) == "file" {
        let mib = if _argc >= 3 { arg_str(_argv, 2).parse::<usize>().unwrap_or(16) } else { 16 };
        let rounds = if _argc >= 4 { arg_str(_argv, 3).parse::<u32>().unwrap_or(3) } else { 3 };
        return file_write_breakdown(mib.clamp(1, 256), rounds.clamp(1, 20));
    }
    if _argc >= 2 && !_argv.is_null() && arg_str(_argv, 1) == "scale" {
        let n = if _argc >= 3 { arg_str(_argv, 2).parse::<u64>().unwrap_or(200_000) } else { 200_000 };
        if _argc >= 4 && arg_str(_argv, 3) == "munmap" { return munmap_after_fork(n.clamp(1000, 10_000_000)); }
        if _argc >= 4 && arg_str(_argv, 3) == "fork" { return fork_cow(n.clamp(1000, 10_000_000)); }
        return scalability(n.clamp(1000, 10_000_000));
    }
    if _argc >= 2 && !_argv.is_null() && arg_str(_argv, 1) == "forkexec" {
        let cycles = if _argc >= 3 { arg_str(_argv, 2).parse::<u64>().unwrap_or(50) } else { 50 };
        let nargs = if _argc >= 4 { (_argc - 3) as usize } else { 0 };
        let rest = if nargs > 0 { unsafe { _argv.add(3) } } else { core::ptr::null() };
        return forkexec_stress(cycles.clamp(1, 2000), rest, nargs);
    }
    // ─────────────────────────────────────────────────────────────────────
    //  [FRENTE C] Sólo mediciones REALES en ciclos TSC. Se purgaron las
    //  conversiones a nanosegundos "asumiendo 2,5 GHz", los Mops/s y la
    //  matriz comparativa con Linux/Windows: ninguno de esos números se
    //  medía aquí. Para convertir a tiempo, el lector usa su propia
    //  frecuencia de TSC; aquí sólo se publica lo que el contador midió.
    // ─────────────────────────────────────────────────────────────────────
    println!("======================================================================");
    println!("  PORTIX-BENCH — mediciones TSC desde Ring 3 (sin estimaciones)");
    println!("  modos: portix-bench [cpu [s]] [forkexec [N] [ruta [args]]] [keys [N]] [wm-keyboard] [pipe [N] [cross]] [syscall [N]] [meta [N] [dir] [stat|open|create]] [file [MiB] [vueltas]] [scale [N] [munmap|fork]] [preemption [syscall|read|compute|none] [sleeping|busy]]");
    println!("======================================================================\n");

    // 1. Ida y vuelta de syscall (100 000 getpid)
    let iterations = 100_000u64;
    let t0 = read_tsc();
    for _ in 0..iterations {
        let _ = sys_getpid();
    }
    let syscall_cycles = read_tsc().saturating_sub(t0);
    println!("[BENCH 1/3] syscall getpid x{}: total={} ciclos, media={} ciclos/llamada",
             iterations, syscall_cycles, syscall_cycles / iterations);

    // 2. Asignador de usuario (50 000 Vec::with_capacity + push + drop)
    let alloc_iters = 50_000u64;
    let a0 = read_tsc();
    for i in 0..alloc_iters {
        let size = ((i % 256) + 16) as usize;
        let mut v: Vec<u8> = Vec::with_capacity(size);
        v.push((i & 0xFF) as u8);
        core::hint::black_box(&v);
    }
    let alloc_cycles = read_tsc().saturating_sub(a0);
    println!("[BENCH 2/3] alloc+free x{}: total={} ciclos, media={} ciclos/operacion",
             alloc_iters, alloc_cycles, alloc_cycles / alloc_iters);

    // 3. sched_yield (10 000 cesiones de CPU al planificador)
    let yield_iters = 10_000u64;
    let y0 = read_tsc();
    for _ in 0..yield_iters {
        let _ = sys_sched_yield();
    }
    let yield_cycles = read_tsc().saturating_sub(y0);
    println!("[BENCH 3/3] sched_yield x{}: total={} ciclos, media={} ciclos/cesion",
             yield_iters, yield_cycles, yield_cycles / yield_iters);

    if syscall_cycles > 0 && alloc_cycles > 0 && yield_cycles > 0 {
        println!("\n[PORTIX-BENCH-PASS] tres mediciones TSC reales completadas (syscall={} alloc={} yield={} ciclos/op)",
                 syscall_cycles / iterations, alloc_cycles / alloc_iters, yield_cycles / yield_iters);
        0
    } else {
        println!("\n[PORTIX-BENCH-FAIL] el TSC no avanzo durante alguna medicion");
        1
    }
}
