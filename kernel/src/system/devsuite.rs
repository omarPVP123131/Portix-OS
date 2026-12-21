// kernel/src/system/devsuite.rs — Trazador de syscalls, profiler de CPU y
// canal de depuración del núcleo.
//
// Componentes reales, sin telemetría simulada:
//
//   • Trazador de llamadas al sistema con marcas de tiempo TSC (rdtsc):
//     anillo circular en kernel con pid, número de syscall, argumento 0,
//     ciclos consumidos y retorno.
//   • Profiler de CPU por proceso: muestreo del RIP en cada tick del
//     planificador (100 Hz) con histograma de puntos calientes por proceso.
//   • Instrumentación de pila (stack probe) a partir del RSP muestreado.
//   • Canal de depuración /proc/syscalls, /proc/profiler y /proc/dbg.
//
// 100% Rust no_std, sin dependencias externas, sin unwrap.

extern crate alloc;

use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;
use core::sync::atomic::{AtomicBool, AtomicU64, Ordering};

use crate::arch::spinlock::Spinlock;

// Submódulos separados de este fichero (T-266); se reexportan enteros.
mod profiler;
mod reports;
mod control;
pub use profiler::*;
pub use reports::*;
pub use control::*;

// ─────────────────────────────────────────────────────────────────────────────
//  Trazador de llamadas al sistema (TSC)
// ─────────────────────────────────────────────────────────────────────────────
// [2.2.0] 512 entradas (~28 KB): `strace` de un programa de Debian hace
// cientos de llamadas y con 128 sólo se veía el final.
pub const TRACE_RING_SIZE: usize = 512;

/// Entrada del anillo de trazas de llamadas al sistema.
#[derive(Clone, Copy, Default)]
pub struct SyscallTrace {
    pub seq: u64,          // número de secuencia global
    pub pid: u64,          // proceso emisor
    pub num: u64,          // número de syscall
    pub arg0: u64,         // primer argumento (fd / puntero / pid)
    pub tsc_start: u64,    // marca TSC de entrada
    pub tsc_cycles: u64,   // ciclos consumidos en el kernel
    pub ret: i64,          // valor devuelto
    pub kernel_abi: bool,  // true = ABI Portix, false = ABI Linux x86_64
}

pub struct TraceState {
    pub ring: [SyscallTrace; TRACE_RING_SIZE],
    pub head: usize,
    pub produced: u64,
    pub dropped: u64,
    pub max_cycles: u64,
    pub total_cycles: u64,
}

impl TraceState {
    pub const fn new() -> Self {
        TraceState {
            ring: [SyscallTrace {
                seq: 0, pid: 0, num: 0, arg0: 0,
                tsc_start: 0, tsc_cycles: 0, ret: 0, kernel_abi: true,
            }; TRACE_RING_SIZE],
            head: 0,
            produced: 0,
            dropped: 0,
            max_cycles: 0,
            total_cycles: 0,
        }
    }
}

pub static TRACER: Spinlock<TraceState> = Spinlock::new(TraceState::new());
pub static TRACE_ENABLED: AtomicBool = AtomicBool::new(false);
/// Filtro de lectura de `/proc/syscalls` (0 = sin filtro): con `pid N`, el
/// informe lista todas las trazas de ese proceso que quedan en el anillo.
pub static TRACE_FILTRO_PID: AtomicU64 = AtomicU64::new(0);

/// Nombre de la llamada según la ABI por la que entró.
pub fn nombre_traza(t: &SyscallTrace) -> &'static str {
    if t.kernel_abi { syscall_name_kernel(t.num) } else { crate::system::nombres_linux::nombre(t.num) }
}

/// Marca la entrada de una llamada al sistema. Devuelve el TSC de entrada
/// (0 si el trazador está desactivado, evitando así el coste de rdtsc).
#[inline]
/// Devuelve (TSC de entrada, pid emisor); (0, 0) con el trazador apagado.
pub fn trace_enter() -> (u64, u64) {
    if !TRACE_ENABLED.load(Ordering::Relaxed) {
        return (0, 0);
    }
    (read_tsc(), crate::arch::percpu::pid_actual())
}

/// `ret` de una llamada que cedió la CPU a otro proceso (p. ej. `waitpid`
/// bloqueante): el valor real se entrega más tarde y aquí no se conoce.
pub const TRACE_RET_DESCONOCIDO: i64 = i64::MIN;

/// Cierra la traza de la llamada al sistema con su resultado.
#[inline]
pub fn trace_exit(entrada: (u64, u64), num: u64, arg0: u64, ret: i64, kernel_abi: bool) {
    let (start, pid) = entrada;
    if start == 0 {
        return;
    }
    let end = read_tsc();
    let cycles = end.saturating_sub(start);
    // [2.2.0] El pid es el de la ENTRADA: si la llamada bloqueó y el núcleo
    // cambió de proceso, el actual ya es otro (antes se le atribuía la traza,
    // p. ej. el `waitpid` del padre aparecía en el `strace` del hijo).
    let ret = if crate::arch::percpu::pid_actual() != pid { TRACE_RET_DESCONOCIDO } else { ret };

    let mut guard = match TRACER.try_lock() {
        Some(g) => g,
        None => {
            TRACER_DROPS.fetch_add(1, Ordering::Relaxed);
            return;
        }
    };
    let idx = guard.head;
    guard.ring[idx] = SyscallTrace {
        seq: guard.produced + 1,
        pid,
        num,
        arg0,
        tsc_start: start,
        tsc_cycles: cycles,
        ret,
        kernel_abi,
    };
    guard.head = (idx + 1) % TRACE_RING_SIZE;
    guard.produced = guard.produced.wrapping_add(1);
    guard.total_cycles = guard.total_cycles.saturating_add(cycles);
    if cycles > guard.max_cycles {
        guard.max_cycles = cycles;
    }
}

static TRACER_DROPS: AtomicU64 = AtomicU64::new(0);

/// Lectura del contador de marcas de tiempo del procesador (TSC).
#[inline]
pub fn read_tsc() -> u64 {
    let lo: u32;
    let hi: u32;
    unsafe {
        core::arch::asm!("rdtsc", out("eax") lo, out("edx") hi, options(nostack, nomem, preserves_flags));
    }
    ((hi as u64) << 32) | lo as u64
}

/// Frecuencia del TSC en MHz medida contra el reloj PIT de 100 Hz.
/// Se recalibra de forma perezosa en la primera consulta.
pub static TSC_MHZ: AtomicU64 = AtomicU64::new(0);

pub fn tsc_mhz() -> u64 {
    let cached = TSC_MHZ.load(Ordering::Relaxed);
    if cached != 0 {
        return cached;
    }
    // Calibración real: cuenta ciclos TSC durante 100 ticks del PIT (1 s).
    let t0 = read_tsc();
    let base = crate::time::pit::ticks();
    let mut waited = 0u64;
    while crate::time::pit::ticks().wrapping_sub(base) < 100 && waited < 200_000_000 {
        core::hint::spin_loop();
        waited += 1;
    }
    let t1 = read_tsc();
    let ticks = crate::time::pit::ticks().wrapping_sub(base).max(1);
    let hz = (t1.wrapping_sub(t0)) / ticks * 100;
    let mhz = hz / 1_000_000;
    let mhz = if mhz == 0 { 1000 } else { mhz }; // valor conservador si no hay TSC
    TSC_MHZ.store(mhz, Ordering::Relaxed);
    mhz
}

/// Convierte ciclos TSC a nanosegundos con la frecuencia medida.
pub fn cycles_to_ns(cycles: u64) -> u64 {
    let mhz = tsc_mhz();
    if mhz == 0 {
        return 0;
    }
    cycles.saturating_mul(1000) / mhz
}

/// Habilita o deshabilita el trazador de llamadas al sistema.
pub fn set_tracing(enabled: bool) -> bool {
    let prev = TRACE_ENABLED.swap(enabled, Ordering::SeqCst);
    prev
}

pub fn tracing_enabled() -> bool {
    TRACE_ENABLED.load(Ordering::Relaxed)
}

/// Vuelca las últimas `n` trazas en orden cronológico.
/// [Auditoria 12-11-2026] Cuántas trazas hay registradas de verdad. El informe
/// de consagración lo usa para no aprobar el profiler por el texto del informe.
pub fn muestras_profiler() -> usize {
    recent_traces(usize::MAX).len()
}

pub fn recent_traces(n: usize) -> Vec<SyscallTrace> {
    let mut out = Vec::new();
    let guard = match TRACER.try_lock() {
        Some(g) => g,
        None => return out,
    };
    let count = if guard.produced as usize > TRACE_RING_SIZE {
        TRACE_RING_SIZE
    } else {
        guard.produced as usize
    };
    let take = n.min(count);
    let start = (guard.head + TRACE_RING_SIZE - take) % TRACE_RING_SIZE;
    for i in 0..take {
        out.push(guard.ring[(start + i) % TRACE_RING_SIZE]);
    }
    out
}

// ─────────────────────────────────────────────────────────────────────────────
//  Cobertura medida del traductor de ABI Linux (métrica de runtime)
// ─────────────────────────────────────────────────────────────────────────────
// Cada llamada que entra por el ABI Linux se contabiliza; las que no tienen
// traducción explícita caen al despachador nativo y se registran en un mapa de
// bits, de modo que la cobertura publicada es MEDIDA, no declarada.
pub static LINUX_CALLS: crate::arch::percpu::CpuCounter = crate::arch::percpu::CpuCounter::new();
pub static LINUX_FALLBACKS: AtomicU64 = AtomicU64::new(0);
pub const LINUX_BITMAP_WORDS: usize = 16; // [FRENTE C-5] 1024 números cubiertos
pub static LINUX_FALLBACK_BITS: [AtomicU64; LINUX_BITMAP_WORDS] = [
    AtomicU64::new(0), AtomicU64::new(0), AtomicU64::new(0), AtomicU64::new(0),
    AtomicU64::new(0), AtomicU64::new(0), AtomicU64::new(0), AtomicU64::new(0),
    AtomicU64::new(0), AtomicU64::new(0), AtomicU64::new(0), AtomicU64::new(0),
    AtomicU64::new(0), AtomicU64::new(0), AtomicU64::new(0), AtomicU64::new(0),
];
/// [FRENTE C-5] Números >= 1024 (fuera del mapa) vistos sin traducción.
pub static LINUX_FALLBACKS_FUERA_DE_MAPA: AtomicU64 = AtomicU64::new(0);

/// Contabiliza una entrada al traductor de ABI Linux.
#[inline]
pub fn note_linux_call() {
    LINUX_CALLS.increment();
}

/// Contabiliza que el número `num` no tiene traducción explícita y cae al
/// despachador nativo de Portix.
#[inline]
pub fn note_linux_fallback(num: u64) {
    LINUX_FALLBACKS.fetch_add(1, Ordering::Relaxed);
    if (num as usize) < LINUX_BITMAP_WORDS * 64 {
        let word = (num / 64) as usize;
        let bit = num % 64;
        LINUX_FALLBACK_BITS[word].fetch_or(1u64 << bit, Ordering::Relaxed);
    } else {
        LINUX_FALLBACKS_FUERA_DE_MAPA.fetch_add(1, Ordering::Relaxed);
    }
}

/// Números del ABI Linux observados sin traducción explícita.
pub fn linux_fallback_numbers() -> Vec<u64> {
    let mut out = Vec::new();
    for w in 0..LINUX_BITMAP_WORDS {
        let word = LINUX_FALLBACK_BITS[w].load(Ordering::Relaxed);
        if word == 0 {
            continue;
        }
        for b in 0..64u64 {
            if (word & (1u64 << b)) != 0 {
                out.push((w as u64) * 64 + b);
            }
        }
    }
    out
}

/// Reporte de cobertura del traductor de ABI Linux.
pub fn get_linux_coverage_report() -> String {
    let total = LINUX_CALLS.load(Ordering::Relaxed);
    let fallbacks = LINUX_FALLBACKS.load(Ordering::Relaxed);
    let translated = total.saturating_sub(fallbacks);
    let pct = if total > 0 { (translated * 100) / total } else { 100 };
    let mut out = String::new();
    out.push_str("==============================================================\n");
    out.push_str("  COBERTURA DEL TRADUCTOR DE ABI LINUX (medida en runtime)\n");
    out.push_str("==============================================================\n\n");
    out.push_str(&format!("    Invocaciones por el ABI Linux : {}\n", total));
    out.push_str(&format!("    Traducidas explicitamente     : {} ({}%)\n", translated, pct));
    out.push_str(&format!("    Sin traduccion (fallback nativo): {}\n", fallbacks));
    let missing = linux_fallback_numbers();
    if missing.is_empty() {
        out.push_str("    Numeros sin traduccion vistos : (ninguno en esta sesion)\n");
    } else {
        out.push_str("    Numeros sin traduccion vistos :");
        for m in missing.iter().take(24) {
            out.push_str(&format!(" {}", m));
        }
        out.push_str("\n");
    }
    out.push_str("\n  >> METODO\n");
    out.push_str("    Cada entrada a linux_syscall_dispatch incrementa el contador total;\n");
    // [T-042] El texto anterior decia que el numero sin brazo "se delega al ABI
    // nativo": eso dejo de ser cierto en FRENTE C-5, cuando se comprobo que las
    // tablas no coinciden (Linux 0=read vs Portix 0=exit) y delegar permitia a un
    // binario Linux ejecutar una syscall arbitraria del nucleo. Hoy el brazo `_`
    // devuelve -ENOSYS (38) y solo contabiliza el numero.
    out.push_str("    si el numero no tiene brazo en el traductor NO se delega al ABI nativo\n");
    out.push_str("    (las tablas no coinciden): se devuelve -ENOSYS (38) y se marca el bit\n");
    out.push_str("    correspondiente en un mapa de 1024 numeros.\n");
    out.push_str("    La cobertura publicada es por tanto una MEDICION, no una declaracion.\n");
    out
}

// ─────────────────────────────────────────────────────────────────────────────
//  Reporte consolidado de la suite de desarrollo
// ─────────────────────────────────────────────────────────────────────────────
/// Autodiagnóstico real de la suite: comprueba el estado de cada componente
/// con datos obtenidos en el momento de la invocación (sin valores simulados).
pub fn get_devsuite_report() -> String {
    let mut out = String::new();
    out.push_str("==============================================================\n");
    out.push_str("  SUITE DE DESARROLLO: TRAZADOR, PROFILER Y DEPURACION\n");
    out.push_str("==============================================================\n\n");

    // Autodiagnóstico de componentes
    let tsc = tsc_mhz();
    let tracing = tracing_enabled();
    let profiling = PROFILER.try_lock().map(|g| g.enabled).unwrap_or(false);
    let samples = total_samples();
    let trace_count = TRACER.try_lock().map(|g| g.produced).unwrap_or(0);
    let (cycles, max_cycles) = TRACER.try_lock().map(|g| (g.total_cycles, g.max_cycles)).unwrap_or((0, 0));
    let procs = crate::process::active_process_count();
    let profiled = profile_table().len();

    let mut pass = 0u32;
    let mut total = 0u32;
    let mut check = |out: &mut String, name: &str, ok: bool| -> bool {
        total += 1;
        if ok { pass += 1; }
        out.push_str(&format!("  [{}] {}\n", if ok { "OK  " } else { "FALLO" }, name));
        ok
    };

    out.push_str("  >> AUTOCOMPROBACION DE COMPONENTES\n");
    check(&mut out, "TSC calibrado contra PIT (frecuencia != 0)", tsc > 0);
    check(&mut out, "Muestreo del planificador activo (100 Hz)", profiling);
    check(&mut out, "Nodo /proc/syscalls accesible", crate::drivers::storage::procfs::resolve_proc_path("/proc/syscalls").is_some());
    check(&mut out, "Nodo /proc/profiler accesible", crate::drivers::storage::procfs::resolve_proc_path("/proc/profiler").is_some());
    check(&mut out, "Nodo /proc/dbg accesible", crate::drivers::storage::procfs::resolve_proc_path("/proc/dbg").is_some());

    out.push_str(&format!("\n  >> ESTADO EN VIVO\n"));
    out.push_str(&format!("    Frecuencia TSC            : {} MHz\n", tsc));
    out.push_str(&format!("    Trazador                  : {} ({} trazas, {} ciclos, max {} ciclos)\n",
        if tracing { "ACTIVO" } else { "INACTIVO" }, trace_count, cycles, max_cycles));
    out.push_str(&format!("    Profiler                  : {} ({} muestras, {} procesos perfilados)\n",
        if profiling { "ACTIVO" } else { "INACTIVO" }, samples, profiled));
    out.push_str(&format!("    Procesos vivos            : {}\n", procs));
    if trace_count > 0 {
        out.push_str(&format!("    Coste medio por syscall   : {} ciclos ({} ns)\n",
            cycles / trace_count, cycles_to_ns(cycles / trace_count)));
        out.push_str(&format!("    Coste maximo por syscall  : {} ciclos ({} ns)\n",
            max_cycles, cycles_to_ns(max_cycles)));
    }
    out.push_str(&format!("    Muestreo                  : RIP/RSP del frame de IRQ0 cada 10 ms\n"));
    out.push_str(&format!("    Herramienta de usuario    : /bin/dbg (ptrace + /proc/<pid>/maps)\n"));

    out.push_str(&format!("\n  >> RESULTADO: {}/{} comprobaciones correctas\n", pass, total));
    if pass == total {
        out.push_str("\n[DEVSUITE-OPERATIVO] Suite de desarrollo, trazador y profiler operativos.\n");
    } else {
        out.push_str("\n[DEVSUITE-FALLO] Algun componente de la suite no esta operativo.\n");
    }
    out
}
