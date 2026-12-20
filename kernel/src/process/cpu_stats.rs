//! [2.2.0] Contabilidad del sistema para `/proc/stat`, `/proc/loadavg`,
//! `/proc/uptime` y `sysinfo`.
//!
//! Antes esos ficheros se inventaban: `loadavg` daba siempre «0.02 0.01 0.00»,
//! `stat` repartía el reloj (`user = ticks/10`, `system = 50`, `ctxt =
//! ticks*2`, `btime 1700000000`), `uptime` daba como tiempo ocioso el mismo
//! tiempo encendido y `sysinfo` una carga fija de 1.00.
//!
//! Ahora todo sale de contadores que el núcleo mantiene de verdad:
//! - tiempo de CPU por núcleo, en ticks de 10 ms (los `USER_HZ` de Linux).
//!   `user` y `system` son los mismos ticks que se suman a `utime`/`stime` de
//!   los procesos. `idle` es el resto del tiempo que esa CPU lleva en línea;
//! - cambios de contexto: cada vez que una CPU pasa a ejecutar otro contexto
//!   (otro proceso, o el núcleo sin proceso);
//! - interrupciones atendidas por línea del PIC, más las locales (temporizador
//!   del LAPIC de los AP e IPI), que suman al total como en Linux;
//! - carga media con la misma aritmética de punto fijo que
//!   `kernel/sched/loadavg.c`: cada 5 s, media exponencial del número de tareas
//!   ejecutables (`Ready` o `Running`).
// Sin deuda de `// SAFETY:` (RFC-0024, regla 7; T-214): clippy vigila que siga así.
#![deny(clippy::undocumented_unsafe_blocks)]
use core::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use crate::arch::percpu::MAX_CPUS;

#[allow(clippy::declare_interior_mutable_const)]
const ZERO: AtomicU64 = AtomicU64::new(0);
#[allow(clippy::declare_interior_mutable_const)]
const NO: AtomicBool = AtomicBool::new(false);

static USER: [AtomicU64; MAX_CPUS] = [ZERO; MAX_CPUS];
static SYSTEM: [AtomicU64; MAX_CPUS] = [ZERO; MAX_CPUS];
/// Tick del PIT en que cada CPU entró en línea.
static ONLINE_SINCE: [AtomicU64; MAX_CPUS] = [ZERO; MAX_CPUS];
static ONLINE: [AtomicBool; MAX_CPUS] = [NO; MAX_CPUS];
static SWITCHES: AtomicU64 = AtomicU64::new(0);
static IRQ: [AtomicU64; 16] = [ZERO; 16];
/// Interrupciones sin línea del PIC: temporizador local de los AP e IPI.
static LOCALES: AtomicU64 = AtomicU64::new(0);

#[inline]
fn cpu() -> usize { crate::arch::percpu::indice_actual().min(MAX_CPUS - 1) }

/// Un tick de CPU en modo usuario a cuenta del proceso actual.
#[inline] pub fn tick_user() { USER[cpu()].fetch_add(1, Ordering::Relaxed); }
/// Un tick de CPU en el núcleo a cuenta del proceso actual.
#[inline] pub fn tick_system() { SYSTEM[cpu()].fetch_add(1, Ordering::Relaxed); }
/// La CPU actual pasa a otro contexto.
#[inline] pub fn context_switch() { SWITCHES.fetch_add(1, Ordering::Relaxed); }
/// Interrupción de la línea `n` del PIC.
#[inline] pub fn irq(n: u64) { if (n as usize) < 16 { IRQ[n as usize].fetch_add(1, Ordering::Relaxed); } }
/// Interrupciones de la línea `n` del PIC desde el arranque.
pub fn irq_counter(n: usize) -> u64 { if n < 16 { IRQ[n].load(Ordering::Relaxed) } else { 0 } }
/// Interrupción local (LAPIC o IPI).
#[inline] pub fn local_interrupt() { LOCALES.fetch_add(1, Ordering::Relaxed); }

/// La CPU `idx` entra en línea ahora.
pub fn cpu_online(idx: usize) {
    if idx >= MAX_CPUS { return; }
    ONLINE_SINCE[idx].store(crate::time::pit::ticks(), Ordering::Relaxed);
    ONLINE[idx].store(true, Ordering::SeqCst);
}

/// Tiempos de una CPU en ticks: (usuario, sistema, ocioso).
#[derive(Clone, Copy, Default)]
pub struct CpuTime { pub user: u64, pub system: u64, pub idle: u64 }

/// Tiempos de cada CPU en línea, en orden de índice.
pub fn times_per_cpu() -> alloc::vec::Vec<(usize, CpuTime)> {
    let now = crate::time::pit::ticks();
    let mut v = alloc::vec::Vec::new();
    for i in 0..MAX_CPUS {
        if !ONLINE[i].load(Ordering::SeqCst) { continue; }
        let u = USER[i].load(Ordering::Relaxed);
        let s = SYSTEM[i].load(Ordering::Relaxed);
        let total = now.saturating_sub(ONLINE_SINCE[i].load(Ordering::Relaxed));
        v.push((i, CpuTime { user: u, system: s, idle: total.saturating_sub(u + s) }));
    }
    v
}

pub fn context_switches() -> u64 { SWITCHES.load(Ordering::Relaxed) }

/// (total, por línea 0-15). El total incluye las locales, como `intr` de Linux.
pub fn interrupts() -> (u64, [u64; 16]) {
    let mut per = [0u64; 16];
    let mut total = LOCALES.load(Ordering::Relaxed);
    for i in 0..16 { per[i] = IRQ[i].load(Ordering::Relaxed); total += per[i]; }
    (total, per)
}

// ── Carga media (kernel/sched/loadavg.c) ──────────────────────────────────
pub const FSHIFT: u32 = 11;
pub const FIXED_1: u64 = 1 << FSHIFT;
const EXP: [u64; 3] = [1884, 2014, 2037]; // 1/exp(5s/1min), 5 min y 15 min
/// LOAD_FREQ = 5*HZ+1.
const LOAD_FREQ: u64 = 5 * crate::time::pit::PIT_HZ as u64 + 1;
static AVENRUN: [AtomicU64; 3] = [ZERO; 3];
static NEXT_SAMPLE: AtomicU64 = AtomicU64::new(LOAD_FREQ);
/// Tareas ejecutables en la última muestra (para depurar y para `procs_running`).
static LAST_SAMPLE: AtomicU64 = AtomicU64::new(0);

fn calc_load(load: u64, exp: u64, active: u64) -> u64 {
    let mut new = load * exp + active * (FIXED_1 - exp);
    if active >= load { new += FIXED_1 - 1; }
    new / FIXED_1
}

/// Desde el tick del BSP. Cada LOAD_FREQ ticks toma una muestra; si la tabla
/// de procesos está ocupada (el tick pudo interrumpir a quien la tiene), lo
/// reintenta en el tick siguiente.
pub fn tick_bsp(now: u64) {
    let due = NEXT_SAMPLE.load(Ordering::Relaxed);
    if now < due { return; }
    let active = match super::runnable_without_waiting() { Some(n) => n, None => return };
    // Como `calc_load_update += LOAD_FREQ`; tras una pausa larga no se
    // recuperan las muestras perdidas de golpe.
    let next = if now - due > LOAD_FREQ { now + LOAD_FREQ } else { due + LOAD_FREQ };
    NEXT_SAMPLE.store(next, Ordering::Relaxed);
    LAST_SAMPLE.store(active, Ordering::Relaxed);
    let a = active * FIXED_1;
    for i in 0..3 {
        let v = calc_load(AVENRUN[i].load(Ordering::Relaxed), EXP[i], a);
        AVENRUN[i].store(v, Ordering::Relaxed);
    }
}

/// `avenrun` en punto fijo (FSHIFT), con el desplazamiento `offset` sumado.
pub fn load_average(offset: u64) -> [u64; 3] {
    [AVENRUN[0].load(Ordering::Relaxed) + offset,
     AVENRUN[1].load(Ordering::Relaxed) + offset,
     AVENRUN[2].load(Ordering::Relaxed) + offset]
}

/// Parte entera y centésimas, como LOAD_INT/LOAD_FRAC.
pub fn whole_and_hundredths(x: u64) -> (u64, u64) {
    (x >> FSHIFT, ((x & (FIXED_1 - 1)) * 100) >> FSHIFT)
}
