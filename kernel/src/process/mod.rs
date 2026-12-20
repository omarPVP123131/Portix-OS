use crate::arch::Spinlock;
use crate::drivers::serial;
use crate::mem::paging::{self, PAGE_SIZE};

pub mod types;
mod exit_status;
pub mod kernel_stack;
pub use types::*;

// Submódulos separados de este fichero (T-261). Se reexportan enteros: las rutas
// `crate::process::…` no cambian.
mod pipe;
mod reaping;
mod event_fd;
mod pty;
mod mqueue;
mod fs_notify;
mod access;
mod debug;
mod tty;
mod job_control;
mod credentials;
mod create;
mod fork;
mod dispatch;
mod exit;
mod fd;
mod thread;
mod exec;
pub use pipe::*;
pub use reaping::*;
pub use event_fd::*;
pub use pty::*;
pub use mqueue::*;
pub use fs_notify::*;
pub use access::*;
pub use debug::*;
pub use tty::*;
pub use job_control::*;
pub use credentials::*;
pub use create::*;
pub use fork::*;
pub use dispatch::*;
pub use exit::*;
pub use fd::*;
pub use thread::*;
pub use exec::*;

pub const MAX_PROCS: usize = 64; // [b191] 16 ranuras no bastaban: el JVM arranca 11 hilos y la sonda Java 4 más (pthread_create EAGAIN)
pub const USER_STACK_SIZE: usize = 65536;
pub const USER_STACK_TOP: usize = 0x7F00_0000_0000;
/// [T-004] Pila de usuario extensible hasta 8 MiB (RLIMIT_STACK de Linux): los
/// 64 KiB iniciales se asignan al crear el proceso y el resto crece por fallo
/// de página en `[USER_STACK_TOP - PILA_MAX, USER_STACK_TOP - USER_STACK_SIZE)`.
pub const PILA_MAX: usize = 8 * 1024 * 1024;
/// Rango de la pila extendida (lo, hi): se copia en `fork` y se libera en `exit`/`execve`.
pub fn pila_extendida() -> (usize, usize) { (USER_STACK_TOP - PILA_MAX, USER_STACK_TOP - USER_STACK_SIZE) }
pub const TIME_SLICE: u64 = 10; // 10 ticks = 100ms at 100Hz

// ── FD table ─────────────────────────────────────────────────────────────
pub const MAX_FDS: usize = 32;
pub const PROGRAM_BREAK_BASE: usize = 0x2000_0000_0000;
pub const MMAP_BASE: usize = 0x3000_0000_0000;
pub const PAGE_SIZE_USIZE: usize = 4096;

// [T-025 E3a] El PID en ejecución es POR CPU: `crate::arch::percpu::pid_actual()` / `fijar_pid_actual()`.

// ── Process Table protegido por Spinlock ──────────────────────────────────
pub struct ProcessTable {
    pub processes: [core::mem::MaybeUninit<Process>; MAX_PROCS],
    pub next_pid: u64,
}

impl ProcessTable {
    pub const fn new() -> Self {
        ProcessTable {
            // [T-224] A cero, no sin inicializar: las ranuras nunca usadas se leen (pid y
            // estado) en cada búsqueda, y un `Process` a cero es `Dead`. En .bss ya eran
            // ceros, pero para Rust `uninit()` era memoria sin inicializar.
            processes: [core::mem::MaybeUninit::zeroed(); MAX_PROCS],
            next_pid: 1,
        }
    }

    pub fn alloc_pid(&mut self) -> Option<u64> {
        let pid = self.next_pid;
        self.next_pid = self.next_pid.checked_add(1)?;
        Some(pid)
    }

    pub fn find_slot(&self) -> Option<usize> {
        for (i, p) in self.processes.iter().enumerate() {
            unsafe {
                if (*p.as_ptr()).state == ProcessState::Dead {
                    return Some(i);
                }
            }
        }
        None
    }

    pub fn current_process_ref(&self) -> Option<&'static mut Process> {
        // [T-025 E3a] Primero el PID que ESTA CPU tiene en ejecución; el
        // barrido por estado Running queda como respaldo del arranque.
        let pid = crate::arch::percpu::pid_actual();
        if pid != 0 {
            // [2.2.0] Con la pista por CPU (misma condición que el recorrido).
            let proc = unsafe { scheduler::buscar_por_pid_actual(pid) };
            if !proc.is_null() { return Some(unsafe { &mut *proc }); }
        }
        for p in &self.processes {
            unsafe {
                let proc = p.as_ptr() as *mut Process;
                if (*proc).state == ProcessState::Running {
                    return Some(&mut *proc);
                }
            }
        }
        None
    }

    fn process_by_pid_ref(&self, pid: u64) -> Option<&'static mut Process> {
        for p in &self.processes {
            unsafe {
                let proc = p.as_ptr() as *mut Process;
                if (*proc).pid == pid {
                    return Some(&mut *proc);
                }
            }
        }
        None
    }
}

/// [T-049] Padres a los que hay que despertar en cuanto la tabla de procesos se
/// pueda tomar. `process_exit_trampoline` publica el Zombie del hijo y necesita
/// despertar al padre que espera en `waitpid`; si lo hace con `try_lock` y la
/// tabla esta ocupada, el despertar se PERDIA y el padre quedaba `Blocked` para
/// siempre (sintoma: hijo Zombie, padre Blocked, CPU en `hlt`). Ahora el PID se
/// apunta aqui (atomico, sin tocar la tabla) y el tick del planificador lo
/// consume en cuanto puede tomar el cerrojo. 0 = ranura libre.
pub static DESPERTAR_PENDIENTE: [core::sync::atomic::AtomicU64; 32] = [
    core::sync::atomic::AtomicU64::new(0), core::sync::atomic::AtomicU64::new(0),
    core::sync::atomic::AtomicU64::new(0), core::sync::atomic::AtomicU64::new(0),
    core::sync::atomic::AtomicU64::new(0), core::sync::atomic::AtomicU64::new(0),
    core::sync::atomic::AtomicU64::new(0), core::sync::atomic::AtomicU64::new(0),
    core::sync::atomic::AtomicU64::new(0), core::sync::atomic::AtomicU64::new(0),
    core::sync::atomic::AtomicU64::new(0), core::sync::atomic::AtomicU64::new(0),
    core::sync::atomic::AtomicU64::new(0), core::sync::atomic::AtomicU64::new(0),
    core::sync::atomic::AtomicU64::new(0), core::sync::atomic::AtomicU64::new(0),
    core::sync::atomic::AtomicU64::new(0), core::sync::atomic::AtomicU64::new(0),
    core::sync::atomic::AtomicU64::new(0), core::sync::atomic::AtomicU64::new(0),
    core::sync::atomic::AtomicU64::new(0), core::sync::atomic::AtomicU64::new(0),
    core::sync::atomic::AtomicU64::new(0), core::sync::atomic::AtomicU64::new(0),
    core::sync::atomic::AtomicU64::new(0), core::sync::atomic::AtomicU64::new(0),
    core::sync::atomic::AtomicU64::new(0), core::sync::atomic::AtomicU64::new(0),
    core::sync::atomic::AtomicU64::new(0), core::sync::atomic::AtomicU64::new(0),
    core::sync::atomic::AtomicU64::new(0), core::sync::atomic::AtomicU64::new(0),
];

/// [T-049] Apunta un padre para despertarlo mas tarde. Nunca falla ni bloquea.
pub fn apuntar_despertar(pid: u64) {
    if pid == 0 { return; }
    for r in DESPERTAR_PENDIENTE.iter() {
        if r.compare_exchange(0, pid, core::sync::atomic::Ordering::SeqCst,
                              core::sync::atomic::Ordering::SeqCst).is_ok() {
            return;
        }
    }
    // Sin ranura libre el despertar se perdería (lost wakeup total). Debe
    // quedar en el serial para poder diagnosticarlo si reaparece el hang.
    serial::write_str("[T-049] SIN RANURA para despertar diferido\n");
}

/// [T-049] Consume los despertares pendientes. Se llama desde el tick del
/// planificador. [FIX EXIT-DEADLOCK-2] `try_lock`, nunca `lock()`: si la tabla
/// está ocupada —incluso por el código interrumpido en ESTE CPU, en cuyo caso
/// `lock()` giraría para siempre con IF=0 (auto-deadlock de ISR)— los slots se
/// conservan intactos y el próximo tick reintenta: ningún despertar se pierde.
pub fn consumir_despertar_pendiente() {
    let mut alguno = false;
    for r in DESPERTAR_PENDIENTE.iter() {
        if r.load(core::sync::atomic::Ordering::SeqCst) != 0 { alguno = true; break; }
    }
    if !alguno { return; }
    let guard = match PROCESS_TABLE.try_lock() {
        Some(g) => g,
        None => return,
    };
    for r in DESPERTAR_PENDIENTE.iter() {
        let pid = r.swap(0, core::sync::atomic::Ordering::SeqCst);
        if pid == 0 { continue; }
        for p in &guard.processes {
            let pp = p.as_ptr() as *mut Process;
            unsafe {
                if (*pp).pid == pid {
                    // [FIX EXIT-DEADLOCK] El camino diferido (T-049) sólo hacía
                    // Blocked→Ready y NO generaba SIGCHLD. Un padre dormido en
                    // rt_sigsuspend/poll (`busybox sh`, ninja) se despertaba sin
                    // señal y volvía a dormirse para siempre: lost wakeup (firma:
                    // [T-049] ... luego silencio y CPU ociosa). El camino normal
                    // del trampolín SIEMPRE marca SIGCHLD al padre sea cual sea su
                    // estado — el bit es nivel y además cubre la carrera de
                    // consumir el despertar antes de que el padre se duerma.
                    (*pp).sig_pending |= 1u64 << 17;
                    crate::process::signals::note_sigchld();
                    // [FIX EXIT-DEADLOCK-3] Rescata también al padre huérfano
                    // (`Running` sin CPU), como en el camino normal.
                    if (*pp).state == ProcessState::Blocked
                        || ((*pp).state == ProcessState::Running
                            && (*pp).en_cpu == crate::process::types::SIN_CPU) {
                        (*pp).state = ProcessState::Ready;
                    }
                }
            }
        }
    }
}

pub static COW_PAGES_SAVED: core::sync::atomic::AtomicU64 = core::sync::atomic::AtomicU64::new(0);

pub static COW_FAULTS_RESOLVED: core::sync::atomic::AtomicU64 = core::sync::atomic::AtomicU64::new(0);
/// [2.2.0] Páginas de brk/mmap que `fork` tuvo que COPIAR (sólo lectura sin
/// COW, o sin memoria para compartir); las demás se comparten con COW.
pub static FORK_PAGES_COPIED: core::sync::atomic::AtomicU64 = core::sync::atomic::AtomicU64::new(0);

pub fn get_cow_metrics() -> (u64, u64) {
    (
        COW_PAGES_SAVED.load(core::sync::atomic::Ordering::Relaxed),
        COW_FAULTS_RESOLVED.load(core::sync::atomic::Ordering::Relaxed),
    )
}

/// [2.2.0] Tareas ejecutables (`Ready` o `Running`, hilos incluidos) para la
/// carga media. Sin esperar: desde el tick, si la tabla está ocupada, `None`.
pub fn ejecutables_sin_esperar() -> Option<u64> {
    let ptab = PROCESS_TABLE.try_lock()?;
    Some(contar_ejecutables(&ptab.processes).0)
}

fn contar_ejecutables(procs: &[core::mem::MaybeUninit<Process>]) -> (u64, u64) {
    let (mut listos, mut tareas) = (0u64, 0u64);
    for p in procs.iter() {
        let q = unsafe { &*p.as_ptr() };
        if q.pid == 0 || q.state == ProcessState::Dead || q.state == ProcessState::Zombie { continue; }
        tareas += 1;
        if q.state == ProcessState::Running || q.state == ProcessState::Ready { listos += 1; }
    }
    (listos, tareas)
}

/// [2.2.0] (ejecutables, tareas vivas): `procs_running` de `/proc/stat` y el
/// cuarto campo de `/proc/loadavg`.
pub fn ejecutables_y_tareas() -> (u64, u64) {
    let ptab = PROCESS_TABLE.lock();
    contar_ejecutables(&ptab.processes)
}

/// [2.2.0] Último PID asignado. Los PID no se reutilizan, así que es también
/// el número de tareas creadas desde el arranque (`processes` de `/proc/stat`).
/// [2.2.0] Esta CPU deja el contexto del proceso en curso: cuenta un cambio
/// voluntario (esperaba: `Blocked`, `Zombie`, `Stopped`, o venía de un punto
/// de espera del núcleo) o involuntario (seguía listo: fin de rodaja,
/// `sched_yield`). Sin cerrojos: se llama desde el tick.
pub fn contar_salida_de_cpu(en_espera: bool) {
    unsafe {
        let cur = scheduler::current_estricto();
        if cur.is_null() { return; }
        let listo = matches!((*cur).state, ProcessState::Running | ProcessState::Ready);
        if en_espera || !listo { (*cur).ev.nvcsw += 1; } else { (*cur).ev.nivcsw += 1; }
    }
}

/// [2.2.0] Fallo de página resuelto para el proceso en curso; `mayor` si hubo
/// que leer la página de un fichero o del swap. Sin cerrojos.
pub fn contar_fallo(mayor: bool) {
    unsafe {
        let cur = scheduler::current_estricto();
        if cur.is_null() { return; }
        if mayor { (*cur).ev.majflt += 1; } else { (*cur).ev.minflt += 1; }
    }
}

pub fn ultimo_pid() -> u64 {
    PROCESS_TABLE.lock().next_pid.saturating_sub(1)
}

pub fn active_process_count() -> u16 {
    let ptab = PROCESS_TABLE.lock();
    let mut count = 0u16;
    for p in ptab.processes.iter() {
        unsafe {
            if (*p.as_ptr()).state != ProcessState::Dead {
                count += 1;
            }
        }
    }
    count
}

pub static PROCESS_TABLE: Spinlock<ProcessTable> = Spinlock::new(ProcessTable::new());

/// Ejecuta `f` con una referencia de sólo lectura al proceso `pid`.
/// Devuelve `None` si el proceso no existe o ya está muerto.
pub fn with_process<R>(pid: u64, f: impl FnOnce(&Process) -> R) -> Option<R> {
    let guard = PROCESS_TABLE.lock();
    for p in &guard.processes {
        let proc = unsafe { &*(p.as_ptr() as *const Process) };
        if proc.pid == pid && proc.state != ProcessState::Dead {
            return Some(f(proc));
        }
    }
    None
}

/// Ejecuta `f` con una referencia mutable al proceso `pid` (bajo el mismo
/// cerrojo de la tabla). Devuelve `None` si el proceso no existe o está muerto.
pub fn with_process_mut<R>(pid: u64, f: impl FnOnce(&mut Process) -> R) -> Option<R> {
    let guard = PROCESS_TABLE.lock();
    for p in &guard.processes {
        let proc = unsafe { &mut *(p.as_ptr() as *mut Process) };
        if proc.pid == pid && proc.state != ProcessState::Dead {
            return Some(f(proc));
        }
    }
    None
}

pub fn pid_to_slot(pid: u64) -> Option<usize> {
    let guard = PROCESS_TABLE.lock();
    for (i, p) in guard.processes.iter().enumerate() {
        unsafe {
            let proc = p.as_ptr();
            if (*proc).pid == pid && (*proc).state != ProcessState::Dead {
                return Some(i);
            }
        }
    }
    None
}

pub fn init() {
    serial::write_str("PROC: init process table (max ");
    serial::write_usize(MAX_PROCS);
    serial::write_str(" slots)\n");
}


pub mod signals;
pub mod temporizadores;
pub mod carga; // [2.2.0] /proc/stat, /proc/loadavg, /proc/uptime y sysinfo reales
pub use signals::*;

pub mod scheduler;
pub use scheduler::*;

