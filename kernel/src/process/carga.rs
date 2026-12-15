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
const CERO: AtomicU64 = AtomicU64::new(0);
#[allow(clippy::declare_interior_mutable_const)]
const NO: AtomicBool = AtomicBool::new(false);

static USUARIO: [AtomicU64; MAX_CPUS] = [CERO; MAX_CPUS];
static SISTEMA: [AtomicU64; MAX_CPUS] = [CERO; MAX_CPUS];
/// Tick del PIT en que cada CPU entró en línea.
static DESDE: [AtomicU64; MAX_CPUS] = [CERO; MAX_CPUS];
static EN_LINEA: [AtomicBool; MAX_CPUS] = [NO; MAX_CPUS];
static CAMBIOS: AtomicU64 = AtomicU64::new(0);
static IRQ: [AtomicU64; 16] = [CERO; 16];
/// Interrupciones sin línea del PIC: temporizador local de los AP e IPI.
static LOCALES: AtomicU64 = AtomicU64::new(0);

#[inline]
fn cpu() -> usize { crate::arch::percpu::indice_actual().min(MAX_CPUS - 1) }

/// Un tick de CPU en modo usuario a cuenta del proceso actual.
#[inline] pub fn tick_usuario() { USUARIO[cpu()].fetch_add(1, Ordering::Relaxed); }
/// Un tick de CPU en el núcleo a cuenta del proceso actual.
#[inline] pub fn tick_sistema() { SISTEMA[cpu()].fetch_add(1, Ordering::Relaxed); }
/// La CPU actual pasa a otro contexto.
#[inline] pub fn cambio_de_contexto() { CAMBIOS.fetch_add(1, Ordering::Relaxed); }
/// Interrupción de la línea `n` del PIC.
#[inline] pub fn irq(n: u64) { if (n as usize) < 16 { IRQ[n as usize].fetch_add(1, Ordering::Relaxed); } }
/// Interrupciones de la línea `n` del PIC desde el arranque.
pub fn irq_contador(n: usize) -> u64 { if n < 16 { IRQ[n].load(Ordering::Relaxed) } else { 0 } }
/// Interrupción local (LAPIC o IPI).
#[inline] pub fn interrupcion_local() { LOCALES.fetch_add(1, Ordering::Relaxed); }

/// La CPU `idx` entra en línea ahora.
pub fn cpu_en_linea(idx: usize) {
    if idx >= MAX_CPUS { return; }
    DESDE[idx].store(crate::time::pit::ticks(), Ordering::Relaxed);
    EN_LINEA[idx].store(true, Ordering::SeqCst);
}

/// Tiempos de una CPU en ticks: (usuario, sistema, ocioso).
#[derive(Clone, Copy, Default)]
pub struct TiempoCpu { pub usuario: u64, pub sistema: u64, pub ocioso: u64 }

/// Tiempos de cada CPU en línea, en orden de índice.
pub fn tiempos_por_cpu() -> alloc::vec::Vec<(usize, TiempoCpu)> {
    let ahora = crate::time::pit::ticks();
    let mut v = alloc::vec::Vec::new();
    for i in 0..MAX_CPUS {
        if !EN_LINEA[i].load(Ordering::SeqCst) { continue; }
        let u = USUARIO[i].load(Ordering::Relaxed);
        let s = SISTEMA[i].load(Ordering::Relaxed);
        let total = ahora.saturating_sub(DESDE[i].load(Ordering::Relaxed));
        v.push((i, TiempoCpu { usuario: u, sistema: s, ocioso: total.saturating_sub(u + s) }));
    }
    v
}

pub fn cambios_de_contexto() -> u64 { CAMBIOS.load(Ordering::Relaxed) }

/// (total, por línea 0-15). El total incluye las locales, como `intr` de Linux.
pub fn interrupciones() -> (u64, [u64; 16]) {
    let mut por = [0u64; 16];
    let mut total = LOCALES.load(Ordering::Relaxed);
    for i in 0..16 { por[i] = IRQ[i].load(Ordering::Relaxed); total += por[i]; }
    (total, por)
}

// ── Carga media (kernel/sched/loadavg.c) ──────────────────────────────────
pub const FSHIFT: u32 = 11;
pub const FIXED_1: u64 = 1 << FSHIFT;
const EXP: [u64; 3] = [1884, 2014, 2037]; // 1/exp(5s/1min), 5 min y 15 min
/// LOAD_FREQ = 5*HZ+1.
const LOAD_FREQ: u64 = 5 * crate::time::pit::PIT_HZ as u64 + 1;
static AVENRUN: [AtomicU64; 3] = [CERO; 3];
static PROXIMA: AtomicU64 = AtomicU64::new(LOAD_FREQ);
/// Tareas ejecutables en la última muestra (para depurar y para `procs_running`).
static ULTIMA_MUESTRA: AtomicU64 = AtomicU64::new(0);

fn calc_load(load: u64, exp: u64, active: u64) -> u64 {
    let mut nuevo = load * exp + active * (FIXED_1 - exp);
    if active >= load { nuevo += FIXED_1 - 1; }
    nuevo / FIXED_1
}

/// Desde el tick del BSP. Cada LOAD_FREQ ticks toma una muestra; si la tabla
/// de procesos está ocupada (el tick pudo interrumpir a quien la tiene), lo
/// reintenta en el tick siguiente.
pub fn tick_bsp(ahora: u64) {
    let toca = PROXIMA.load(Ordering::Relaxed);
    if ahora < toca { return; }
    let activos = match super::ejecutables_sin_esperar() { Some(n) => n, None => return };
    // Como `calc_load_update += LOAD_FREQ`; tras una pausa larga no se
    // recuperan las muestras perdidas de golpe.
    let siguiente = if ahora - toca > LOAD_FREQ { ahora + LOAD_FREQ } else { toca + LOAD_FREQ };
    PROXIMA.store(siguiente, Ordering::Relaxed);
    ULTIMA_MUESTRA.store(activos, Ordering::Relaxed);
    let a = activos * FIXED_1;
    for i in 0..3 {
        let v = calc_load(AVENRUN[i].load(Ordering::Relaxed), EXP[i], a);
        AVENRUN[i].store(v, Ordering::Relaxed);
    }
}

/// `avenrun` en punto fijo (FSHIFT), con el desplazamiento `offset` sumado.
pub fn carga(offset: u64) -> [u64; 3] {
    [AVENRUN[0].load(Ordering::Relaxed) + offset,
     AVENRUN[1].load(Ordering::Relaxed) + offset,
     AVENRUN[2].load(Ordering::Relaxed) + offset]
}

/// Parte entera y centésimas, como LOAD_INT/LOAD_FRAC.
pub fn entero_y_centesimas(x: u64) -> (u64, u64) {
    (x >> FSHIFT, ((x & (FIXED_1 - 1)) * 100) >> FSHIFT)
}
