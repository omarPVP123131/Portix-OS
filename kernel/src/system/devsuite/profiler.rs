//! Profiler de CPU por proceso: muestreo del RIP en cada tick con puntos calientes.
//!
//! Separado de `system/devsuite.rs` sin cambios en el código (T-266).

// Sin deuda de `// SAFETY:` (RFC-0024, regla 7; T-214): clippy vigila que siga así.
#![deny(clippy::undocumented_unsafe_blocks)]

use super::*;

// ─────────────────────────────────────────────────────────────────────────────
//  Profiler de CPU por proceso (muestreo de RIP a 100 Hz)
// ─────────────────────────────────────────────────────────────────────────────
pub const MAX_PROFILES: usize = 32;
pub const HOTSPOT_BUCKETS: usize = 8;

#[derive(Clone, Copy)]
pub struct ProcessProfile {
    pub pid: u64,
    pub in_use: bool,
    /// [CIERRE B-3] El proceso ya terminó: el perfil se conserva para
    /// `cat /proc/profiler` post-mortem, pero un PID reciclado lo reinicia.
    pub finished: bool,
    pub samples: u64,          // muestras tomadas en este proceso
    pub last_rip: u64,         // último RIP observado
    pub last_rsp: u64,         // último RSP observado
    pub last_user_cs: bool,    // la muestra se tomó en Ring 3
    pub user_samples: u64,     // muestras en modo usuario
    pub kernel_samples: u64,   // muestras en modo kernel
    pub hotspots: [u64; HOTSPOT_BUCKETS], // histograma por página de código
    // [CICLO v6.x] Histograma por función real del ELF (.symtab). El índice
    // corresponde a la entrada del símbolo en la imagen del proceso y
    // `sym_map_id` identifica la imagen: si el proceso cambia de imagen
    // (execve) el histograma se reinicia en lugar de mezclar funciones.
    pub sym_map_id: u32,
    pub sym_hits: [u32; crate::system::symbols::MAX_SYMBOLS],
}

impl ProcessProfile {
    pub const fn empty() -> Self {
        ProcessProfile {
            pid: 0, in_use: false, finished: false, samples: 0,
            last_rip: 0, last_rsp: 0, last_user_cs: true,
            user_samples: 0, kernel_samples: 0,
            hotspots: [0; HOTSPOT_BUCKETS],
            sym_map_id: 0, sym_hits: [0; crate::system::symbols::MAX_SYMBOLS],
        }
    }
}

pub struct ProfilerState {
    pub profiles: [ProcessProfile; MAX_PROFILES],
    pub total_samples: u64,
    pub enabled: bool,
    pub last_sampled_pid: u64,
}

impl ProfilerState {
    pub const fn new() -> Self {
        ProfilerState {
            profiles: [ProcessProfile::empty(); MAX_PROFILES],
            total_samples: 0,
            enabled: true,
            last_sampled_pid: 0,
        }
    }
}

pub static PROFILER: Spinlock<ProfilerState> = Spinlock::new(ProfilerState::new());

/// Atribuye la muestra a la función real del ELF del proceso. Si el proceso
/// cambió de imagen (execve) el histograma se reinicia para no mezclar tablas.
fn attribute_symbol(p: &mut ProcessProfile, pid: u64, rip: u64, user_cs: bool) {
    if !user_cs {
        return; // las funciones del ELF sólo existen en el espacio de usuario
    }
    if let Some((map_id, idx, _off)) = crate::system::symbols::attribute(pid, rip) {
        if p.sym_map_id != map_id {
            p.sym_map_id = map_id;
            p.sym_hits = [0; crate::system::symbols::MAX_SYMBOLS];
        }
        if idx < crate::system::symbols::MAX_SYMBOLS {
            p.sym_hits[idx] = p.sym_hits[idx].wrapping_add(1);
        }
    }
}

/// Registra una muestra del contador de programa (RIP) y la pila (RSP) del
/// proceso indicado. Se invoca desde el tick del planificador.
pub fn sample(pid: u64, rip: u64, rsp: u64, user_cs: bool) {
    let mut guard = match PROFILER.try_lock() {
        Some(g) => g,
        None => return,
    };
    if !guard.enabled {
        return;
    }
    guard.total_samples = guard.total_samples.wrapping_add(1);
    guard.last_sampled_pid = pid;
    for i in 0..MAX_PROFILES {
        let p = &mut guard.profiles[i];
        if p.in_use && p.pid == pid && p.finished {
            // El proceso ya terminó pero el planificador aún lo reporta como
            // "actual" (consola del kernel tras `run`): esas muestras de Ring 0
            // no le pertenecen. El perfil se conserva para el post-mortem; un
            // PID reciclado lo reinicia desde `reset_process` al crearse.
            return;
        }
        if p.in_use && p.pid == pid {
            p.samples = p.samples.wrapping_add(1);
            p.last_rip = rip;
            p.last_rsp = rsp;
            p.last_user_cs = user_cs;
            if user_cs { p.user_samples += 1; } else { p.kernel_samples += 1; }
            let bucket = ((rip >> 12) ^ (rip >> 18)) as usize % HOTSPOT_BUCKETS;
            p.hotspots[bucket] = p.hotspots[bucket].wrapping_add(1);
            attribute_symbol(p, pid, rip, user_cs);
            return;
        }
    }
    // Nueva entrada de perfil
    for i in 0..MAX_PROFILES {
        let p = &mut guard.profiles[i];
        if !p.in_use {
            *p = ProcessProfile::empty();
            p.in_use = true;
            p.pid = pid;
            p.samples = 1;
            p.last_rip = rip;
            p.last_rsp = rsp;
            p.last_user_cs = user_cs;
            if user_cs { p.user_samples = 1; } else { p.kernel_samples = 1; }
            let bucket = ((rip >> 12) ^ (rip >> 18)) as usize % HOTSPOT_BUCKETS;
            p.hotspots[bucket] = 1;
            attribute_symbol(p, pid, rip, user_cs);
            return;
        }
    }
    // Tabla llena: se reutiliza primero un perfil de proceso terminado y, si
    // no lo hay, el que tenga menos muestras.
    let mut min_idx = 0;
    let mut min_samples = u64::MAX;
    for i in 0..MAX_PROFILES {
        let weight = if guard.profiles[i].finished { guard.profiles[i].samples / 1024 } else { guard.profiles[i].samples };
        if weight < min_samples {
            min_samples = weight;
            min_idx = i;
        }
    }
    let p = &mut guard.profiles[min_idx];
    *p = ProcessProfile::empty();
    p.in_use = true;
    p.pid = pid;
    p.samples = 1;
    p.last_rip = rip;
    p.last_rsp = rsp;
    p.last_user_cs = user_cs;
    if user_cs { p.user_samples = 1; } else { p.kernel_samples = 1; }
}

/// [CIERRE B-3] Un proceso NUEVO con este PID (reciclado) empieza sin perfil.
pub fn reset_process(pid: u64) {
    if let Some(mut guard) = PROFILER.try_lock() {
        for i in 0..MAX_PROFILES {
            if guard.profiles[i].in_use && guard.profiles[i].pid == pid {
                guard.profiles[i] = ProcessProfile::empty();
            }
        }
    }
}

/// Marca el perfil de un proceso terminado: se conserva (post-mortem) pero
/// no se hereda si el PID se recicla.
pub fn forget_process(pid: u64) {
    if let Some(mut guard) = PROFILER.try_lock() {
        for i in 0..MAX_PROFILES {
            if guard.profiles[i].in_use && guard.profiles[i].pid == pid {
                guard.profiles[i].finished = true;
            }
        }
    }
}

pub fn set_profiling(enabled: bool) -> bool {
    if let Some(mut guard) = PROFILER.try_lock() {
        let prev = guard.enabled;
        guard.enabled = enabled;
        return prev;
    }
    false
}

/// Lista de perfiles ocupados ordenados por muestras descendentes.
pub fn profile_table() -> Vec<ProcessProfile> {
    let mut out: Vec<ProcessProfile> = Vec::new();
    if let Some(guard) = PROFILER.try_lock() {
        for i in 0..MAX_PROFILES {
            if guard.profiles[i].in_use {
                out.push(guard.profiles[i]);
            }
        }
    }
    out.sort_by(|a, b| b.samples.cmp(&a.samples));
    out
}

pub fn total_samples() -> u64 {
    PROFILER.try_lock().map(|g| g.total_samples).unwrap_or(0)
}
