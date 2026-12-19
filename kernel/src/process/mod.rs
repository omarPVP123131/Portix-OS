use crate::arch::Spinlock;
use crate::drivers::serial;
use crate::mem::paging::{self, PAGE_SIZE};

pub mod types;
mod exit_status;
pub mod kernel_stack;
pub use types::*;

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

pub const MAX_PIPES: usize = 64;
pub const PIPE_BUF_SIZE: usize = 4096;

#[derive(Copy, Clone)]
pub struct Pipe {
    pub buf: [u8; PIPE_BUF_SIZE],
    pub head: usize,
    pub tail: usize,
    pub count: usize,
    pub readers: usize,
    pub writers: usize,
    pub in_use: bool,
    /// [CICLO 48] Bytes acumulados escritos/leidos (anclan los SCM_RIGHTS a su mensaje).
    pub total_in: u64,
    pub total_out: u64,
    /// O_NONBLOCK de un extremo SocketPairEnd cuya tubería de lectura es
    /// ésta. Está en el objeto compartido: dup, fork y SCM_RIGHTS conservan
    /// la misma descripción abierta, no copias independientes del bit.
    pub socket_no_bloqueante: bool,
    /// En una pipe anónima hay exactamente una descripción abierta inicial
    /// por extremo. Sus copias por dup/fork/SCM comparten el estado.
    /// Una FIFO nombrada puede tener varias aperturas independientes y NO
    /// debe compartir estos bits indiscriminadamente.
    pub pipe_anonima: bool,
    pub pipe_lectura_no_bloqueante: bool,
    pub pipe_escritura_no_bloqueante: bool,
    /// [2.2.0] Lectores que esperan datos. `esperan_pids`: procesos que se
    /// bloquearon (`Blocked`) y cedieron la CPU; el escritor los pone `Ready`.
    /// `esperan_cpus`: CPUs cuyo proceso actual espera en `hlt` dentro de la
    /// lectura; el escritor les manda una IPI. Antes el lector sólo volvía a
    /// mirar en el siguiente tick (10 ms por cada ida y vuelta).
    pub esperan_pids: [u64; 4],
    pub esperan_cpus: u64,
}

impl Pipe {
    pub const fn new() -> Self {
        Pipe {
            buf: [0; PIPE_BUF_SIZE],
            head: 0,
            tail: 0,
            count: 0,
            readers: 0,
            writers: 0,
            in_use: false,
            total_in: 0,
            total_out: 0,
            socket_no_bloqueante: false,
            pipe_anonima: false,
            pipe_lectura_no_bloqueante: false,
            pipe_escritura_no_bloqueante: false,
            esperan_pids: [0; 4],
            esperan_cpus: 0,
        }
    }
}

/// (bytes escritos en total, bytes leidos en total) de una tuberia.
pub fn pipe_totales(pipe_id: u32) -> (u64, u64) {
    let table = PIPE_TABLE.lock();
    table.pipes.get(pipe_id as usize).map(|p| (p.total_in, p.total_out)).unwrap_or((0, 0))
}

pub struct PipeTable {
    pub pipes: [Pipe; MAX_PIPES],
}

pub static PIPE_TABLE: Spinlock<PipeTable> = Spinlock::new(PipeTable {
    pipes: [Pipe::new(); MAX_PIPES],
});

pub fn pipe_alloc() -> Option<u32> {
    let mut table = PIPE_TABLE.lock();
    for (i, p) in table.pipes.iter_mut().enumerate() {
        if !p.in_use {
            p.in_use = true;
            p.head = 0;
            p.tail = 0;
            p.count = 0;
            p.readers = 1;
            p.writers = 1;
            p.total_in = 0;
            p.total_out = 0;
            p.socket_no_bloqueante = false;
            p.pipe_anonima = false;
            p.pipe_lectura_no_bloqueante = false;
            p.pipe_escritura_no_bloqueante = false;
            p.esperan_pids = [0; 4];
            p.esperan_cpus = 0;
            return Some(i as u32);
        }
    }
    None
}

/// Identifica la tubería anónima para compartir por extremo los flags de su
/// única descripción abierta. La FIFO nombrada sigue distinguiéndose.
pub fn pipe_marcar_anonima(pipe_id: u32) {
    let mut tabla = PIPE_TABLE.lock();
    if let Some(p) = tabla.pipes.get_mut(pipe_id as usize) {
        if p.in_use { p.pipe_anonima = true; }
    }
}

/// Una FIFO con nombre retiene su tubería desde FIFOS, no mediante un lector y
/// un escritor ficticios. Los contadores vuelven a representar sólo aperturas
/// reales (incluidas las que están bloqueadas esperando al otro extremo).
fn pipe_alloc_fifo() -> Option<u32> {
    let id = pipe_alloc()?;
    let mut table = PIPE_TABLE.lock();
    let p = table.pipes.get_mut(id as usize)?;
    p.readers = 0;
    p.writers = 0;
    Some(id)
}

pub fn pipe_read_byte(pipe_id: u32) -> Option<u8> {
    let mut table = PIPE_TABLE.lock();
    let p = table.pipes.get_mut(pipe_id as usize)?;
    if !p.in_use || p.count == 0 {
        return None;
    }
    let b = p.buf[p.tail];
    p.tail = (p.tail + 1) % PIPE_BUF_SIZE;
    p.count -= 1;
    p.total_out += 1;
    Some(b)
}

/// [2.2.0] Lee hasta `out.len()` bytes de una vez, con un solo cerrojo (antes
/// se tomaba el cerrojo una vez por byte).
pub fn pipe_read_bytes(pipe_id: u32, out: &mut [u8]) -> usize {
    let mut table = PIPE_TABLE.lock();
    let p = match table.pipes.get_mut(pipe_id as usize) {
        Some(p) if p.in_use => p,
        _ => return 0,
    };
    let n = out.len().min(p.count);
    let primero = n.min(PIPE_BUF_SIZE - p.tail);
    out[..primero].copy_from_slice(&p.buf[p.tail..p.tail + primero]);
    out[primero..n].copy_from_slice(&p.buf[..n - primero]);
    p.tail = (p.tail + n) % PIPE_BUF_SIZE;
    p.count -= n;
    p.total_out += n as u64;
    n
}

/// [2.2.0] Escribe lo que quepa de `datos` con un solo cerrojo. Devuelve los
/// bytes escritos (0 si no hay lectores o la tubería está llena).
pub fn pipe_write_bytes(pipe_id: u32, datos: &[u8]) -> usize {
    let mut table = PIPE_TABLE.lock();
    let p = match table.pipes.get_mut(pipe_id as usize) {
        Some(p) if p.in_use && p.readers > 0 => p,
        _ => return 0,
    };
    let n = datos.len().min(PIPE_BUF_SIZE - p.count);
    let primero = n.min(PIPE_BUF_SIZE - p.head);
    p.buf[p.head..p.head + primero].copy_from_slice(&datos[..primero]);
    p.buf[..n - primero].copy_from_slice(&datos[primero..n]);
    p.head = (p.head + n) % PIPE_BUF_SIZE;
    p.count += n;
    p.total_in += n as u64;
    if n > 0 { PIPE_WRITE_SEQ.fetch_add(1, core::sync::atomic::Ordering::Release); }
    n
}

/// [2.2.0] Veces que un escritor despertó a un lector dormido en una tubería.
pub static PIPE_DESPERTARES: core::sync::atomic::AtomicU64 = core::sync::atomic::AtomicU64::new(0);

/// [2.2.0] Sube con cada escritura en cualquier tubería y con cada cierre del
/// último escritor. El lector que sondea antes de dormir sólo mira este
/// contador (sin el cerrojo de la tabla, que necesita el escritor).
pub static PIPE_WRITE_SEQ: core::sync::atomic::AtomicU64 = core::sync::atomic::AtomicU64::new(0);
/// [2.2.0] Esperas de lectura resueltas sondeando (sin `hlt` ni IPI) y esperas
/// en las que el sondeo se agotó y el lector durmió.
pub static PIPE_POLL_HITS: core::sync::atomic::AtomicU64 = core::sync::atomic::AtomicU64::new(0);
pub static PIPE_POLL_MISSES: core::sync::atomic::AtomicU64 = core::sync::atomic::AtomicU64::new(0);

/// [2.2.0] Tope del sondeo antes de dormir, en µs (como `guest_halt_poll_ns`
/// de Linux, 200 µs, que Alpine y Debian usan bajo KVM). 0 = sin sondeo.
/// Ajustable en /proc/sys/portix/pipe_poll_us (el perfil mide con y sin).
pub static PIPE_POLL_WINDOW_US: core::sync::atomic::AtomicU64 = core::sync::atomic::AtomicU64::new(100);

/// [2.2.0] Sondeo antes de dormir en una tubería vacía. Con los dos extremos
/// en CPUs distintas cada ida y vuelta eran dos esperas en `hlt` despertadas
/// por IPI: con KVM en AMD sin AVIC (y anidado, como en la CI) eso son varias
/// salidas de la VM por lado, y la línea base medía 67,7 µs frente a 17,2 de
/// Alpine. Mientras se sondea el lector no está inscrito, así que el
/// escritor no manda IPI: el dato se ve aquí y no hay ni `hlt` ni interrupción.
/// Se suelta el cerrojo grande y se admiten interrupciones, igual que en
/// `wait_hlt_preemptible`. `true` si algo cambió (hay que volver a mirar).
pub fn pipe_poll_before_sleep(still_idle: &dyn Fn() -> bool) -> bool {
    use core::sync::atomic::Ordering;
    let hz = crate::time::pit::tsc_hz_cacheado();
    let window_us = PIPE_POLL_WINDOW_US.load(Ordering::Relaxed);
    // Sin calibrar, apagado, o con una sola CPU (nadie puede escribir mientras tanto).
    if hz == 0 || window_us == 0 || crate::arch::smp::smp_online_count() < 2 { return false; }
    let seen = PIPE_WRITE_SEQ.load(Ordering::Acquire);
    if !still_idle() { return true; }
    let end = crate::time::pit::read_tsc_now().saturating_add(hz / 1_000_000 * window_us);
    let mut changed = false;
    unsafe {
        let held = crate::arch::bkl::soltar_todo();
        crate::arch::percpu::actual().preempt_ok.store(true, Ordering::SeqCst);
        core::arch::asm!("sti", options(nomem, nostack));
        loop {
            if PIPE_WRITE_SEQ.load(Ordering::Acquire) != seen { changed = true; break; }
            if crate::time::pit::read_tsc_now() >= end { break; }
            core::hint::spin_loop();
        }
        core::arch::asm!("cli", options(nomem, nostack));
        crate::arch::percpu::actual().preempt_ok.store(false, Ordering::SeqCst);
        crate::arch::bkl::retomar(held);
    }
    if changed { PIPE_POLL_HITS.fetch_add(1, Ordering::Relaxed); } else { PIPE_POLL_MISSES.fetch_add(1, Ordering::Relaxed); }
    changed
}

/// [2.2.0] Inscribe al lector `pid` como dormido en la tubería, pero sólo si
/// de verdad tiene que esperar (vacía y con escritores): la comprobación y la
/// inscripción van bajo el mismo cerrojo que usa el escritor, así que un
/// `write` no puede colarse entre las dos. `cpu = Some(i)`: espera en `hlt`
/// en la CPU `i` sin dejarla; `None`: se bloquea y cede la CPU.
pub fn pipe_inscribir_lector(pipe_id: u32, pid: u64, cpu: Option<usize>) -> bool {
    let mut table = PIPE_TABLE.lock();
    let p = match table.pipes.get_mut(pipe_id as usize) {
        Some(p) if p.in_use => p,
        _ => return false,
    };
    if p.count > 0 || p.writers == 0 { return false; }
    match cpu {
        Some(c) if c < 64 => p.esperan_cpus |= 1u64 << c,
        Some(_) => {}
        None => {
            if !p.esperan_pids.contains(&pid) {
                // Si no queda hueco el lector despierta igual con el tick
                // (`sleep_until`): más lento, nunca colgado.
                if let Some(h) = p.esperan_pids.iter_mut().find(|x| **x == 0) { *h = pid; }
            }
        }
    }
    true
}

pub fn pipe_retirar_lector(pipe_id: u32, pid: u64, cpu: Option<usize>) {
    let mut table = PIPE_TABLE.lock();
    if let Some(p) = table.pipes.get_mut(pipe_id as usize) {
        match cpu {
            Some(c) if c < 64 => p.esperan_cpus &= !(1u64 << c),
            Some(_) => {}
            None => for h in p.esperan_pids.iter_mut() { if *h == pid { *h = 0; } },
        }
    }
}

/// [2.2.0] Despierta a los lectores dormidos en la tubería: hay datos nuevos o
/// se cerró el último escritor (EOF). Se llama sin el cerrojo de la tubería.
pub fn pipe_despertar_lectores(pipe_id: u32) {
    // También el EOF (último escritor cerrado) tiene que cortar un sondeo.
    PIPE_WRITE_SEQ.fetch_add(1, core::sync::atomic::Ordering::Release);
    let (pids, cpus) = {
        let mut table = PIPE_TABLE.lock();
        match table.pipes.get_mut(pipe_id as usize) {
            Some(p) if p.esperan_cpus != 0 || p.esperan_pids.iter().any(|x| *x != 0) => {
                let r = (p.esperan_pids, p.esperan_cpus);
                p.esperan_pids = [0; 4];
                p.esperan_cpus = 0;
                r
            }
            _ => return,
        }
    };
    PIPE_DESPERTARES.fetch_add(1, core::sync::atomic::Ordering::Relaxed);
    for &pid in pids.iter() {
        if pid != 0 { crate::syscall::futex::poner_listo(pid, false); }
    }
    let yo = crate::arch::percpu::indice_actual();
    let mut m = cpus;
    while m != 0 {
        let c = m.trailing_zeros() as usize;
        m &= m - 1;
        if c != yo { let _ = crate::arch::smp::notify_reschedule(c as u8); }
    }
}

pub fn pipe_peek_bytes(pipe_id: u32, out: &mut [u8]) -> usize {
    let table = PIPE_TABLE.lock();
    let p = match table.pipes.get(pipe_id as usize) {
        Some(p) if p.in_use => p,
        _ => return 0,
    };
    let to_read = out.len().min(p.count);
    let mut tail = p.tail;
    for i in 0..to_read {
        out[i] = p.buf[tail];
        tail = (tail + 1) % PIPE_BUF_SIZE;
    }
    to_read
}

/// [T-111] Escribe `datos` enteros o nada (no hay sitio, o la tubería no tiene lectores).
pub fn pipe_write_atomico(pipe_id: u32, datos: &[u8]) -> bool {
    let mut table = PIPE_TABLE.lock();
    let p = match table.pipes.get_mut(pipe_id as usize) {
        Some(p) if p.in_use && p.readers > 0 && PIPE_BUF_SIZE - p.count >= datos.len() => p,
        _ => return false,
    };
    for &b in datos {
        p.buf[p.head] = b;
        p.head = (p.head + 1) % PIPE_BUF_SIZE;
    }
    p.count += datos.len();
    p.total_in += datos.len() as u64;
    PIPE_WRITE_SEQ.fetch_add(1, core::sync::atomic::Ordering::Release);
    true
}

pub fn pipe_write_byte(pipe_id: u32, b: u8) -> bool {
    let mut table = PIPE_TABLE.lock();
    let p = match table.pipes.get_mut(pipe_id as usize) {
        Some(p) => p,
        None => return false,
    };
    if !p.in_use || p.readers == 0 || p.count >= PIPE_BUF_SIZE {
        return false;
    }
    p.buf[p.head] = b;
    p.head = (p.head + 1) % PIPE_BUF_SIZE;
    p.count += 1;
    p.total_in += 1;
    PIPE_WRITE_SEQ.fetch_add(1, core::sync::atomic::Ordering::Release);
    true
}

pub fn find_zombie_child(parent_pid: u64, target_pid: i64, caller_pgid: u64) -> (bool, Option<(u64, i32)>) {
    let guard = PROCESS_TABLE.lock();
    let mut has_children = false;
    for p in &guard.processes {
        unsafe {
            let proc = p.as_ptr();
            if (*proc).ppid == parent_pid && (*proc).state != ProcessState::Dead {
                let matches = if target_pid == -1 {
                    true
                } else if target_pid == 0 {
                    (*proc).pgid == caller_pgid
                } else if target_pid < -1 {
                    (*proc).pgid == (-target_pid) as u64
                } else {
                    target_pid as u64 == (*proc).pid
                };

                if matches {
                    has_children = true;
                    if (*proc).state == ProcessState::Zombie {
                        return (true, Some(((*proc).pid, (*proc).wait_status())));
                    }
                }
            }
        }
    }
    (has_children, None)
}

pub fn pipe_close_reader(pipe_id: u32) {
    // Mismo orden FIFOS -> PIPE_TABLE que fifo_open: el último cierre y la
    // retención de una nueva apertura no pueden cruzarse dejando una entrada
    // que apunte a una tubería muerta (o a un ID ya reutilizado).
    let mut fifos = FIFOS.lock();
    let mut table = PIPE_TABLE.lock();
    if let Some(p) = table.pipes.get_mut(pipe_id as usize) {
        if p.readers > 0 { p.readers -= 1; }
        if p.readers == 0 && p.writers == 0 {
            p.in_use = false;
            fifos.retain(|f| f.tuberia != pipe_id);
        }
    }
}

pub fn pipe_close_writer(pipe_id: u32) {
    let mut ultimo = false;
    {
        let mut fifos = FIFOS.lock();
        let mut table = PIPE_TABLE.lock();
        if let Some(p) = table.pipes.get_mut(pipe_id as usize) {
            if p.writers > 0 { p.writers -= 1; }
            ultimo = p.writers == 0 && p.in_use;
            if p.readers == 0 && p.writers == 0 {
                p.in_use = false;
                fifos.retain(|f| f.tuberia != pipe_id);
            }
        }
    }
    // [2.2.0] El último escritor se fue: los lectores dormidos deben ver EOF ya.
    if ultimo { pipe_despertar_lectores(pipe_id); }
}

fn pipe_retain(pipe_id: u32, lector: bool) {
    let mut table = PIPE_TABLE.lock();
    if let Some(p) = table.pipes.get_mut(pipe_id as usize) {
        if lector { p.readers += 1; } else { p.writers += 1; }
    }
}

// ─────────────────────────────────────────────────────────────────────────────
//  [CICLO 48] FIFO con nombre (mkfifo / mknod S_IFIFO): el nodo vive en ramfs
//  con tipo S_IFIFO y, mientras hay algun extremo abierto, se respalda en una
//  tuberia del nucleo compartida por todos los que abren la misma ruta.
// ─────────────────────────────────────────────────────────────────────────────
struct FifoAbierta {
    ruta: alloc::string::String,
    tuberia: u32,
    /// Generaciones de aperturas completadas en ESTA instancia. Un extremo
    /// puede abrir y cerrar antes de que el otro CPU sea planificado. Cada
    /// espera recuerda la generación inicial: sólo le sirve un extremo actual
    /// o una generación posterior, nunca una apertura anterior ya terminada.
    lectores_completados: u64,
    escritores_completados: u64,
}

static FIFOS: crate::arch::Spinlock<alloc::vec::Vec<FifoAbierta>> = crate::arch::Spinlock::new(alloc::vec::Vec::new());

fn fifo_marcar_apertura(pipe_id: u32, lector: bool, escritor: bool) {
    let mut tabla = FIFOS.lock();
    if let Some(f) = tabla.iter_mut().find(|f| f.tuberia == pipe_id) {
        if lector { f.lectores_completados = f.lectores_completados.wrapping_add(1); }
        if escritor { f.escritores_completados = f.escritores_completados.wrapping_add(1); }
    }
}

fn fifo_extremo_listo(pipe_id: u32, lector: bool, base_lectores: u64, base_escritores: u64) -> bool {
    // Los intentos presentes permiten que dos open() bloqueados se encuentren.
    let presente = if lector { pipe_has_writers(pipe_id) } else { pipe_has_readers(pipe_id) };
    if presente { return true; }
    // Si el contrario terminó open() y close() después de empezar esta espera,
    // la nueva generación conserva el encuentro. Una generación anterior a la
    // base no puede desbloquear una apertura posterior.
    let tabla = FIFOS.lock();
    tabla.iter().find(|f| f.tuberia == pipe_id).map(|f| {
        if lector {
            f.escritores_completados != base_escritores
        } else {
            f.lectores_completados != base_lectores
        }
    }).unwrap_or(false)
}

/// Abre un FIFO con nombre. `acceso` = flags & 3 (0 lectura, 1 escritura,
/// 2 ambos). La apertura bloqueante espera al extremo contrario sin convertir
/// un plazo en éxito; una señal que realmente interrumpe devuelve EINTR y
/// deshace la referencia. Con O_NONBLOCK la lectura no bloquea y la escritura
/// sin lector devuelve ENXIO.
pub fn fifo_open(ruta: &str, acceso: u32, nonblock: bool) -> Result<FdType, i32> {
    let lector = acceso == 0 || acceso == 2;
    let escritor = acceso == 1 || acceso == 2;
    let (tuberia, base_lectores, base_escritores) = {
        let mut tabla = FIFOS.lock();
        let pos = match tabla.iter().position(|f| f.ruta == ruta) {
            Some(p) => p,
            None => {
                let id = pipe_alloc_fifo().ok_or(-24)?;
                tabla.push(FifoAbierta { ruta: alloc::string::String::from(ruta), tuberia: id, lectores_completados: 0, escritores_completados: 0 });
                tabla.len() - 1
            }
        };
        let id = tabla[pos].tuberia;
        if acceso == 1 && nonblock && !pipe_has_readers(id) {
            // Si tampoco hay escritores, esta era una entrada vacía recién
            // creada: se libera como antes, sin dejar ocupada una ranura.
            if !pipe_has_writers(id) {
                tabla.remove(pos);
                drop(tabla); // pipe_close_* también toma FIFOS
                pipe_close_reader(id);
                return Err(-6); // -ENXIO
            }
            return Err(-6); // -ENXIO
        }
        // Desde aquí los contadores son aperturas reales. Una apertura que aún
        // espera también cuenta: es lo que permite que lector y escritor se
        // encuentren cuando ambos están bloqueados en open().
        let base_lectores = tabla[pos].lectores_completados;
        let base_escritores = tabla[pos].escritores_completados;
        if lector { pipe_retain(id, true); }
        if escritor { pipe_retain(id, false); }
        (id, base_lectores, base_escritores)
    };
    if !nonblock && acceso != 2 {
        loop {
            if fifo_extremo_listo(tuberia, lector, base_lectores, base_escritores) { break; }
            if signals::senal_interrumpe() {
                if lector { pipe_close_reader(tuberia); }
                if escritor { pipe_close_writer(tuberia); }
                return Err(-4); // -EINTR: nunca una apertura ficticia
            }
            scheduler::wait_hlt_preemptible();
        }
    }
    fifo_marcar_apertura(tuberia, lector, escritor);
    Ok(match (lector, escritor) {
        (true, false) => FdType::PipeRead(tuberia),
        (false, true) => FdType::PipeWrite(tuberia),
        _ => FdType::SocketPairEnd { read_pipe: tuberia, write_pipe: tuberia },
    })
}

pub fn pipe_has_readers(pipe_id: u32) -> bool {
    let table = PIPE_TABLE.lock();
    table.pipes.get(pipe_id as usize).map(|p| p.in_use && p.readers > 0).unwrap_or(false)
}

/// [CICLO 47] ¿Hay bytes sin leer en la tuberia? (para el read() bloqueante)
/// [T-004] ¿Queda sitio en la tubería? (false también si no existe o no tiene lectores)
pub fn pipe_has_space(pipe_id: u32) -> bool {
    let table = PIPE_TABLE.lock();
    match table.pipes.get(pipe_id as usize) { Some(p) => p.in_use && p.readers > 0 && p.count < PIPE_BUF_SIZE, None => false }
}

pub fn pipe_has_data(pipe_id: u32) -> bool {
    let table = PIPE_TABLE.lock();
    table.pipes.get(pipe_id as usize).map(|p| p.in_use && p.count > 0).unwrap_or(false)
}

pub fn pipe_has_writers(pipe_id: u32) -> bool {
    let table = PIPE_TABLE.lock();
    table.pipes.get(pipe_id as usize).map(|p| p.in_use && p.writers > 0).unwrap_or(false)
}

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

/// [Auditoria 12-11-2026] Estado de tuberías sin formatear, para que quien
/// compruebe no tenga que buscar cadenas dentro de un informe.
/// Devuelve (tuberías en uso, bytes en tránsito, capacidad total).
pub fn pipe_stats() -> (usize, usize, usize) {
    let table = PIPE_TABLE.lock();
    let mut en_uso = 0usize;
    let mut bytes = 0usize;
    for p in table.pipes.iter() {
        if p.in_use {
            en_uso += 1;
            bytes += p.count;
        }
    }
    (en_uso, bytes, MAX_PIPES)
}

pub fn get_pipes_report() -> alloc::string::String {
    use alloc::format;
    use alloc::string::String;

    let table = PIPE_TABLE.lock();
    let mut in_use_count = 0;
    let mut total_bytes = 0;
    for p in table.pipes.iter() {
        if p.in_use {
            in_use_count += 1;
            total_bytes += p.count;
        }
    }

    let mut out = String::from("╔══════════════════════════════════════════════════════════════════════╗\n");
    out.push_str("║       SUBSISTEMA DE TUBERÍAS POSIX (PIPES & DUP2/DUP3)               ║\n");
    out.push_str("╚══════════════════════════════════════════════════════════════════════╝\n\n");
    out.push_str(&format!("Capacidad de Tuberías : {} instancias simultáneas\n", MAX_PIPES));
    out.push_str(&format!("Tamaño de Búfer Pipe  : {} bytes por tubería (Circular Ring)\n", PIPE_BUF_SIZE));
    out.push_str(&format!("Tuberías Activas      : {}\n", in_use_count));
    out.push_str(&format!("Bytes en Tránsito     : {} bytes\n", total_bytes));
    out.push_str("Soporte de Llamadas   : sys_pipe (22), sys_pipe2 (293), sys_dup (32), sys_dup2 (33), sys_dup3 (292)\n");
    out.push_str("Encadenamiento Shell  : /bin/sh con pipes multi-etapa (cmd1 | cmd2 | cmd3) y redirección 2>&1 [OK]\n");
    {
        use core::sync::atomic::Ordering::Relaxed;
        out.push_str(&format!("Despertares de lector : {}\n", PIPE_DESPERTARES.load(Relaxed)));
        out.push_str(&format!("Esperas sin dormir    : {} resueltas sondeando, {} durmieron\n",
                              PIPE_POLL_HITS.load(Relaxed), PIPE_POLL_MISSES.load(Relaxed)));
    }
    // [Auditoria 12-11-2026] Antes afirmaba "verificado" aunque no hubiera ni una
    // tubería abierta. Ahora el PASS exige uso real.
    if in_use_count > 0 {
        out.push_str("\n[PIPES-OPERATIVO] Tuberías anónimas y dup/dup2/dup3 en uso ahora mismo.\n");
    } else {
        out.push_str("\n[PIPES-SIN-USO] El subsistema está compilado pero no hay ninguna tubería abierta.\n");
    }
    out
}

pub const MAX_EVENTFDS: usize = 16;

#[derive(Copy, Clone)]
pub struct EventFdEntry {
    pub val: u64,
    pub flags: u32,
    pub in_use: bool,
    pub ref_count: usize,
}

pub struct EventFdTable {
    pub fds: [EventFdEntry; MAX_EVENTFDS],
}

pub static EVENTFD_TABLE: Spinlock<EventFdTable> = Spinlock::new(EventFdTable {
    fds: [EventFdEntry { val: 0, flags: 0, in_use: false, ref_count: 0 }; MAX_EVENTFDS],
});

pub fn eventfd_alloc(initval: u64, flags: u32) -> Option<u32> {
    let mut table = EVENTFD_TABLE.lock();
    for (i, ef) in table.fds.iter_mut().enumerate() {
        if !ef.in_use {
            ef.val = initval;
            ef.flags = flags;
            ef.in_use = true;
            ef.ref_count = 1;
            return Some(i as u32);
        }
    }
    None
}

pub fn eventfd_retain(id: u32) {
    let mut table = EVENTFD_TABLE.lock();
    if let Some(ef) = table.fds.get_mut(id as usize) {
        if ef.in_use {
            ef.ref_count += 1;
        }
    }
}

pub fn eventfd_close(id: u32) {
    let mut table = EVENTFD_TABLE.lock();
    if let Some(ef) = table.fds.get_mut(id as usize) {
        if ef.in_use {
            if ef.ref_count > 1 {
                ef.ref_count -= 1;
            } else {
                ef.in_use = false;
                ef.ref_count = 0;
                ef.val = 0;
            }
        }
    }
}

pub const MAX_EPOLLS: usize = 16;
pub const MAX_EPOLL_WATCHES: usize = 16;

crate::mem::plain::plain_struct! {
    #[repr(C)]
    #[derive(Copy, Clone, Default, PartialEq, Eq, Debug)]
    pub struct EpollEvent {
        pub events: u32,
        // [T-224] Relleno explícito (el que antes ponía el compilador): `Plain` no admite huecos.
        pub _pad0: u32,
        pub data: u64,
    }
}

#[derive(Copy, Clone)]
pub struct EpollWatch {
    pub fd: i32,
    pub event: EpollEvent,
    pub in_use: bool,
}

#[derive(Copy, Clone)]
pub struct EpollInstance {
    pub watches: [EpollWatch; MAX_EPOLL_WATCHES],
    pub flags: u32,
    pub in_use: bool,
    pub ref_count: usize,
}

pub struct EpollTable {
    pub instances: [EpollInstance; MAX_EPOLLS],
}

pub static EPOLL_TABLE: Spinlock<EpollTable> = Spinlock::new(EpollTable {
    instances: [EpollInstance {
        watches: [EpollWatch { fd: -1, event: EpollEvent { events: 0, _pad0: 0, data: 0 }, in_use: false }; MAX_EPOLL_WATCHES],
        flags: 0,
        in_use: false,
        ref_count: 0,
    }; MAX_EPOLLS],
});

pub fn epoll_alloc(flags: u32) -> Option<u32> {
    let mut table = EPOLL_TABLE.lock();
    for (i, inst) in table.instances.iter_mut().enumerate() {
        if !inst.in_use {
            inst.flags = flags;
            inst.in_use = true;
            inst.ref_count = 1;
            for w in inst.watches.iter_mut() {
                w.in_use = false;
                w.fd = -1;
                w.event = EpollEvent { events: 0, _pad0: 0, data: 0 };
            }
            return Some(i as u32);
        }
    }
    None
}

pub fn epoll_retain(id: u32) {
    let mut table = EPOLL_TABLE.lock();
    if let Some(inst) = table.instances.get_mut(id as usize) {
        if inst.in_use {
            inst.ref_count += 1;
        }
    }
}

pub fn epoll_close(id: u32) {
    let mut table = EPOLL_TABLE.lock();
    if let Some(inst) = table.instances.get_mut(id as usize) {
        if inst.in_use {
            if inst.ref_count > 1 {
                inst.ref_count -= 1;
            } else {
                inst.in_use = false;
                inst.ref_count = 0;
                for w in inst.watches.iter_mut() {
                    w.in_use = false;
                    w.fd = -1;
                }
            }
        }
    }
}

// ── TimerFd subsystem ──────────────────────────────────────────────────
pub const MAX_TIMERFDS: usize = 16;

#[derive(Copy, Clone)]
pub struct TimerFdEntry {
    pub clock_id: i32,
    pub flags: i32,
    pub interval_ticks: u64,
    pub expire_ticks: u64,
    pub expirations: u64,
    pub in_use: bool,
    pub ref_count: usize,
}

pub struct TimerFdTable {
    pub fds: [TimerFdEntry; MAX_TIMERFDS],
}

pub static TIMERFD_TABLE: Spinlock<TimerFdTable> = Spinlock::new(TimerFdTable {
    fds: [TimerFdEntry {
        clock_id: 0,
        flags: 0,
        interval_ticks: 0,
        expire_ticks: 0,
        expirations: 0,
        in_use: false,
        ref_count: 0,
    }; MAX_TIMERFDS],
});

pub fn timerfd_alloc(clock_id: i32, flags: i32) -> Option<u32> {
    let mut table = TIMERFD_TABLE.lock();
    for (i, tf) in table.fds.iter_mut().enumerate() {
        if !tf.in_use {
            tf.clock_id = clock_id;
            tf.flags = flags;
            tf.interval_ticks = 0;
            tf.expire_ticks = 0;
            tf.expirations = 0;
            tf.in_use = true;
            tf.ref_count = 1;
            return Some(i as u32);
        }
    }
    None
}

pub fn timerfd_retain(id: u32) {
    let mut table = TIMERFD_TABLE.lock();
    if let Some(tf) = table.fds.get_mut(id as usize) {
        if tf.in_use {
            tf.ref_count += 1;
        }
    }
}

pub fn timerfd_close(id: u32) {
    let mut table = TIMERFD_TABLE.lock();
    if let Some(tf) = table.fds.get_mut(id as usize) {
        if tf.in_use {
            if tf.ref_count > 1 {
                tf.ref_count -= 1;
            } else {
                tf.in_use = false;
                tf.ref_count = 0;
                tf.expire_ticks = 0;
                tf.expirations = 0;
            }
        }
    }
}

// ── SignalFd subsystem ─────────────────────────────────────────────────
pub const MAX_SIGNALFDS: usize = 16;

#[derive(Copy, Clone)]
pub struct SignalFdEntry {
    pub mask: u64,
    pub flags: i32,
    pub in_use: bool,
    pub ref_count: usize,
}

pub struct SignalFdTable {
    pub fds: [SignalFdEntry; MAX_SIGNALFDS],
}

pub static SIGNALFD_TABLE: Spinlock<SignalFdTable> = Spinlock::new(SignalFdTable {
    fds: [SignalFdEntry { mask: 0, flags: 0, in_use: false, ref_count: 0 }; MAX_SIGNALFDS],
});

pub fn signalfd_alloc(mask: u64, flags: i32) -> Option<u32> {
    let mut table = SIGNALFD_TABLE.lock();
    for (i, sf) in table.fds.iter_mut().enumerate() {
        if !sf.in_use {
            sf.mask = mask;
            sf.flags = flags;
            sf.in_use = true;
            sf.ref_count = 1;
            return Some(i as u32);
        }
    }
    None
}

pub fn signalfd_retain(id: u32) {
    let mut table = SIGNALFD_TABLE.lock();
    if let Some(sf) = table.fds.get_mut(id as usize) {
        if sf.in_use {
            sf.ref_count += 1;
        }
    }
}

pub fn signalfd_close(id: u32) {
    let mut table = SIGNALFD_TABLE.lock();
    if let Some(sf) = table.fds.get_mut(id as usize) {
        if sf.in_use {
            if sf.ref_count > 1 {
                sf.ref_count -= 1;
            } else {
                sf.in_use = false;
                sf.ref_count = 0;
                sf.mask = 0;
            }
        }
    }
}

// ── PTY (Pseudoterminal) subsystem ─────────────────────────────────────
pub const MAX_PTYS: usize = 8;

#[derive(Copy, Clone)]
pub struct PtyEntry {
    pub master_pipe: u32,
    pub slave_pipe: u32,
    pub in_use: bool,
    pub locked: bool,
    pub ref_count: usize,
    pub controlling_sid: u64,
    pub fg_pgid: u64,
    /// Estado termios real (36 bytes: 4 flags + c_line + cc[19]).
    /// Por defecto TODO a cero (crudo, sin disciplina): el comportamiento
    /// histórico se conserva; `stty`/tcsetattr activan ICANON/ECHO/ISIG.
    pub termios: [u8; 36],
    /// Búfer de línea para el modo ICANON (ensamblado hasta VEOF/EOL/NL).
    pub linea: [u8; 256],
    pub linea_len: u16,
    /// VEOF pendiente: la próxima lectura del slave devuelve EOF (0 bytes).
    pub eof_pend: bool,
    /// [T-111] Tamaño de la ventana de ESTE pty (struct winsize: filas, columnas, ancho y alto
    /// en píxeles). Lo pone el emulador con TIOCSWINSZ y lo leen bash y nano con TIOCGWINSZ.
    pub winsize: [u16; 4],
}

/// [T-111] Tamaño de un pty recién abierto: el 25x80 que TIOCGWINSZ daba siempre.
pub const PTY_WINSIZE_INICIAL: [u16; 4] = [25, 80, 640, 400];
/// Termios de un pty recién abierto: solo ISIG con VINTR=^C (ver `PTY_TABLE`).
pub const PTY_TERMIOS_INICIAL: [u8; 36] = [
    0, 0, 0, 0,
    0, 0, 0, 0,
    0xbf, 0x04, 0x00, 0x00,
    0x01, 0x00, 0x00, 0x00,
    0,
    3, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
];

pub struct PtyTable {
    pub ptys: [PtyEntry; MAX_PTYS],
}

pub static PTY_TABLE: Spinlock<PtyTable> = Spinlock::new(PtyTable {
    ptys: [PtyEntry {
        master_pipe: 0,
        slave_pipe: 0,
        in_use: false,
        locked: true,
        ref_count: 0,
        controlling_sid: 0,
        fg_pgid: 0,
        // Termios por defecto: sólo ISIG con VINTR=^C (réplica exacta del
        // manejo histórico de 0x03). El resto a cero = crudo efectivo, como
        // siempre; `stty sane`/tcsetattr activan ICANON/ECHO/etc.
        // Layout: iflag[0..4] oflag[4..8] cflag[8..12]=B38400|CS8|CREAD|HUPCL
        // lflag[12..16]=ISIG c_line[16] cc[17..36] (cc[0]=VINTR=3).
        termios: PTY_TERMIOS_INICIAL,
        linea: [0u8; 256],
        linea_len: 0,
        eof_pend: false,
        winsize: PTY_WINSIZE_INICIAL,
    }; MAX_PTYS],
});

// Bits de c_lflag Linux (los consume la disciplina de entrada del PTY).
pub const TTY_ISIG: u32 = 0o0001;
pub const TTY_ICANON: u32 = 0o0002;
pub const TTY_ECHO: u32 = 0o0010;
pub const TTY_ECHOE: u32 = 0o0020;
pub const TTY_ICRNL: u32 = 0o0400; // c_iflag: CR -> NL en la entrada
pub const TTY_OPOST: u32 = 0o0001; // c_oflag: procesar la salida
pub const TTY_ONLCR: u32 = 0o0004; // c_oflag: NL -> CR NL en la salida

#[inline]
fn termios_flags(t: &[u8; 36], off: usize) -> u32 {
    u32::from_le_bytes([t[off], t[off + 1], t[off + 2], t[off + 3]])
}

/// Acceso de solo lectura al estado termios de un PTY.
pub fn pty_termios(id: u32) -> [u8; 36] {
    let tabla = PTY_TABLE.lock();
    tabla.ptys.get(id as usize).map(|p| p.termios).unwrap_or([0u8; 36])
}

/// [T-111] ¿La salida del esclavo (y el eco) convierte NL en CR NL? OPOST|ONLCR en c_oflag,
/// como el `stty sane` de Linux. Sin ello `printf 'a\nb'` deja la «b» en la columna de la «a».
pub fn pty_onlcr(id: u32) -> bool {
    let o = termios_flags(&pty_termios(id), 4);
    o & TTY_OPOST != 0 && o & TTY_ONLCR != 0
}

/// [T-111] Un byte de salida hacia el maestro con ONLCR aplicado. El CR NL entra entero o no
/// entra (tubería llena): así el reintento del escritor no duplica el CR.
pub fn pty_salida_byte(pipe_id: u32, b: u8, onlcr: bool) -> bool {
    if b == b'\n' && onlcr { pipe_write_atomico(pipe_id, b"\r\n") } else { pipe_write_byte(pipe_id, b) }
}

/// [T-111] Tamaño de la ventana del pty `id` (TIOCGWINSZ).
pub fn pty_winsize(id: u32) -> [u16; 4] {
    let tabla = PTY_TABLE.lock();
    tabla.ptys.get(id as usize).map(|p| p.winsize).unwrap_or(PTY_WINSIZE_INICIAL)
}

/// [T-111] TIOCSWINSZ: guarda el tamaño y, si cambió, manda SIGWINCH al grupo en primer plano
/// del pty (como Linux en `tty_do_resize`). bash y nano rehacen la pantalla al recibirla.
pub fn pty_set_winsize(id: u32, ws: [u16; 4]) {
    let pg = {
        let mut tabla = PTY_TABLE.lock();
        match tabla.ptys.get_mut(id as usize) {
            Some(p) if p.in_use => {
                if p.winsize == ws { return; }
                p.winsize = ws;
                p.fg_pgid
            }
            _ => return,
        }
    };
    if pg != 0 {
        let _ = crate::process::signals::kill_matching(-(pg as i64), crate::process::signals::SIGWINCH as i32, pg);
    }
}

/// Actualiza el estado termios de un PTY (TCSETS).
pub fn pty_set_termios(id: u32, datos: &[u8; 36]) {
    let mut tabla = PTY_TABLE.lock();
    if let Some(p) = tabla.ptys.get_mut(id as usize) {
        p.termios = *datos;
    }
}

/// Disciplina de entrada de un PTY (procesa un byte "escrito" por el master,
/// es decir, tecleado por el emulador de terminal):
///   - ISIG: VINTR/VSUSP/VQUIT generan señal al grupo de primer plano.
///   - ICANON: ensambla línea (VERASE/VKILL/VEOF) y la publica completa.
///   - ECHO: devuelve el eco al master (el terminal lo pinta).
/// El estado por defecto sólo activa ISIG con VINTR=^C (idéntico al manejo
/// histórico de 0x03 en la escritura del master); `stty`/tcsetattr activan
/// ICANON/ECHO y el resto de la disciplina.
pub fn pty_entrada_disiplina(id: u32, b: u8) -> bool {
    // 1. Estado local (sin mantener el cerrojo durante las operaciones de tubería).
    let estado = {
        let tabla = PTY_TABLE.lock();
        match tabla.ptys.get(id as usize) {
            Some(p) => {
                let t = &p.termios;
                (
                    termios_flags(t, 12),           // lflag
                    termios_flags(t, 0),            // iflag
                    t[17], t[18], t[19], t[20],     // vintr vquit verase vkill
                    t[21], t[27], t[28],            // veof vsusp veol
                    p.master_pipe, p.slave_pipe,
                    { let o = termios_flags(t, 4); o & TTY_OPOST != 0 && o & TTY_ONLCR != 0 },
                )
            }
            None => return true,
        }
    };
    let (lflag, iflag, vintr, vquit, verase, vkill, veof, vsusp, veol, mr, sr, onlcr) = estado;

    // ICRNL: CR -> NL en la entrada (sólo si se activó).
    let b = if b == b'\r' && iflag & TTY_ICRNL != 0 { b'\n' } else { b };

    // ISIG: señal al grupo de primer plano del PTY.
    if lflag & TTY_ISIG != 0 {
        let senal = if vintr != 0 && b == vintr { Some(crate::process::signals::SIGINT as i32) }
            else if vsusp != 0 && b == vsusp { Some(20) } // SIGTSTP
            else if vquit != 0 && b == vquit { Some(3) }  // SIGQUIT
            else { None };
        if let Some(sig) = senal {
            let pg = pty_fg_pgid(id).unwrap_or(0);
            if pg != 0 {
                let _ = crate::process::signals::kill_matching(-(pg as i64), sig, pg);
            } else {
                crate::process::signals::raise_current(sig as u32);
            }
            return true;
        }
    }

    // Eco al master (el terminal pinta el carácter tecleado).
    // [T-111] Con OPOST|ONLCR el eco del NL es CR NL, como la salida del programa.
    let eco_byte = |x: u8| { let _ = pty_salida_byte(mr, x, onlcr); };
    let eco = lflag & TTY_ECHO != 0;

    if lflag & TTY_ICANON != 0 {
        // Modo canónico: ensamblar hasta NL/VEOL/VEOF.
        if verase != 0 && b == verase {
            let mut rehacer = false;
            {
                let mut tabla = PTY_TABLE.lock();
                if let Some(p) = tabla.ptys.get_mut(id as usize) {
                    if p.linea_len > 0 {
                        p.linea_len -= 1;
                        rehacer = lflag & TTY_ECHOE != 0;
                    }
                }
            }
            if rehacer {
                eco_byte(8); eco_byte(b' '); eco_byte(8);
            }
            return true;
        }
        if vkill != 0 && b == vkill {
            {
                let mut tabla = PTY_TABLE.lock();
                if let Some(p) = tabla.ptys.get_mut(id as usize) {
                    p.linea_len = 0;
                }
            }
            if eco { eco_byte(b'\n'); }
            return true;
        }
        if veof != 0 && b == veof {
            // VEOF: publica lo acumulado sin NL; sin nada pendiente, marca EOF.
            let mut datos = [0u8; 256];
            let n;
            {
                let mut tabla = PTY_TABLE.lock();
                if let Some(p) = tabla.ptys.get_mut(id as usize) {
                    n = p.linea_len as usize;
                    datos[..n].copy_from_slice(&p.linea[..n]);
                    p.linea_len = 0;
                    p.eof_pend = n == 0;
                } else { return true; }
            }
            for x in &datos[..n] {
                let _ = pipe_write_byte(sr, *x);
            }
            return true;
        }
        if eco { eco_byte(b); }
        let fin_linea = b == b'\n' || (veol != 0 && b == veol);
        let mut publicar: [u8; 257] = [0u8; 257];
        let n;
        {
            let mut tabla = PTY_TABLE.lock();
            if let Some(p) = tabla.ptys.get_mut(id as usize) {
                n = p.linea_len as usize;
                if fin_linea {
                    publicar[..n].copy_from_slice(&p.linea[..n]);
                    publicar[n] = b;
                    p.linea_len = 0;
                } else {
                    if n < p.linea.len() {
                        p.linea[n] = b;
                        p.linea_len += 1;
                    }
                    return true;
                }
            } else { return true; }
        }
        for x in &publicar[..=n] {
            let _ = pipe_write_byte(sr, *x);
        }
        return true;
    }

    // Sin ICANON: paso directo (con eco opcional).
    if eco { eco_byte(b); }
    pipe_write_byte(sr, b)
}

pub fn pty_alloc() -> Option<u32> {
    let p0 = pipe_alloc()?;
    let p1 = match pipe_alloc() {
        Some(p) => p,
        None => {
            pipe_close_reader(p0);
            pipe_close_writer(p0);
            return None;
        }
    };
    let mut table = PTY_TABLE.lock();
    for (i, pty) in table.ptys.iter_mut().enumerate() {
        if !pty.in_use {
            pty.master_pipe = p0;
            pty.slave_pipe = p1;
            pty.in_use = true;
            pty.locked = true;
            pty.ref_count = 1;
            pty.controlling_sid = 0;
            pty.fg_pgid = 0;
            // [T-111] Un pty reutilizado empieza como uno nuevo: sin el tamaño, el termios ni la
            // línea a medias de quien lo tuvo antes.
            pty.winsize = PTY_WINSIZE_INICIAL;
            pty.termios = PTY_TERMIOS_INICIAL;
            pty.linea_len = 0;
            pty.eof_pend = false;
            return Some(i as u32);
        }
    }
    pipe_close_reader(p0);
    pipe_close_writer(p0);
    pipe_close_reader(p1);
    pipe_close_writer(p1);
    None
}

pub fn pty_retain(id: u32) {
    let mut table = PTY_TABLE.lock();
    if let Some(pty) = table.ptys.get_mut(id as usize) {
        if pty.in_use {
            pty.ref_count += 1;
        }
    }
}

pub fn pty_close(id: u32) {
    let mut table = PTY_TABLE.lock();
    if let Some(pty) = table.ptys.get_mut(id as usize) {
        if pty.in_use {
            if pty.ref_count > 1 {
                pty.ref_count -= 1;
            } else {
                pty.in_use = false;
                pty.ref_count = 0;
                pty.controlling_sid = 0;
                pty.fg_pgid = 0;
                pipe_close_reader(pty.master_pipe);
                pipe_close_writer(pty.master_pipe);
                pipe_close_reader(pty.slave_pipe);
                pipe_close_writer(pty.slave_pipe);
            }
        }
    }
}

/// [T-006] Asocia un PTY esclavo como terminal de control del líder de sesión.
/// Devuelve 0 o un errno negativo; no es un ioctl simulado.
pub fn tiocsctty(id: u32) -> i64 {
    let guard = PROCESS_TABLE.lock();
    let cur = match guard.current_process_ref() { Some(p) => p, None => return -3 };
    if cur.sid != cur.pid || cur.ctty != 0 { return -1; } // EPERM
    let sid = cur.sid;
    let pgid = cur.pgid;
    let mut table = PTY_TABLE.lock();
    let pty = match table.ptys.get_mut(id as usize) {
        Some(p) if p.in_use => p,
        _ => return -25, // ENOTTY
    };
    if pty.controlling_sid != 0 && pty.controlling_sid != sid { return -1; }
    pty.controlling_sid = sid;
    pty.fg_pgid = pgid;
    cur.ctty = id as i32 + 1;
    0
}

pub fn pty_fg_pgid(id: u32) -> Option<u64> {
    let table = PTY_TABLE.lock();
    table.ptys.get(id as usize).and_then(|p| if p.in_use { Some(p.fg_pgid) } else { None })
}

pub fn pty_set_fg_pgid(id: u32, pgid: u64) -> i64 {
    if pgid == 0 { return -22; }
    let guard = PROCESS_TABLE.lock();
    let cur = match guard.current_process_ref() { Some(p) => p, None => return -3 };
    if cur.ctty != id as i32 + 1 { return -25; }
    let sid = cur.sid;
    let group_found = guard.processes.iter().any(|p| unsafe {
        let proc = p.as_ptr() as *const Process;
        (*proc).state != ProcessState::Dead && (*proc).pgid == pgid && (*proc).sid == sid
    });
    if !group_found { return -1; } // EPERM: el grupo no pertenece a esta sesión
    let mut table = PTY_TABLE.lock();
    let pty = match table.ptys.get_mut(id as usize) {
        Some(p) if p.in_use && p.controlling_sid == sid => p,
        _ => return -25,
    };
    pty.fg_pgid = pgid;
    0
}

// ── POSIX Message Queues ──────────────────────────────────────────────────
pub const MQ_MAX_QUEUES: usize = 16;
pub const MQ_MAX_MSG_COUNT: usize = 16;
pub const MQ_MAX_MSG_SIZE: usize = 256;

#[derive(Copy, Clone)]
pub struct MqMessage {
    pub len: usize,
    pub prio: u32,
    pub data: [u8; MQ_MAX_MSG_SIZE],
}

#[derive(Copy, Clone)]
pub struct PosixMqQueue {
    pub in_use: bool,
    pub ref_count: usize,
    pub name: [u8; 64],
    pub name_len: usize,
    pub flags: i64,
    pub maxmsg: i64,
    pub msgsize: i64,
    pub curmsgs: usize,
    pub messages: [MqMessage; MQ_MAX_MSG_COUNT],
}

impl PosixMqQueue {
    pub const fn empty() -> Self {
        Self {
            in_use: false,
            ref_count: 0,
            name: [0u8; 64],
            name_len: 0,
            flags: 0,
            maxmsg: 10,
            msgsize: 128,
            curmsgs: 0,
            messages: [MqMessage { len: 0, prio: 0, data: [0u8; MQ_MAX_MSG_SIZE] }; MQ_MAX_MSG_COUNT],
        }
    }
}

pub struct PosixMqTable {
    pub queues: [PosixMqQueue; MQ_MAX_QUEUES],
}

pub static POSIX_MQ_TABLE: Spinlock<PosixMqTable> = Spinlock::new(PosixMqTable {
    queues: [PosixMqQueue::empty(); MQ_MAX_QUEUES],
});

pub fn mq_retain(id: u32) {
    let mut table = POSIX_MQ_TABLE.lock();
    if let Some(q) = table.queues.get_mut(id as usize) {
        if q.in_use {
            q.ref_count += 1;
        }
    }
}

pub fn mq_close(id: u32) {
    let mut table = POSIX_MQ_TABLE.lock();
    if let Some(q) = table.queues.get_mut(id as usize) {
        if q.in_use {
            if q.ref_count > 1 {
                q.ref_count -= 1;
            } else {
                q.ref_count = 0;
            }
        }
    }
}

// ── Fanotify ──────────────────────────────────────────────────────────────
pub const MAX_FANOTIFY_INSTANCES: usize = 8;
pub const MAX_FANOTIFY_MARKS: usize = 16;

#[derive(Copy, Clone)]
pub struct FanotifyMark {
    pub in_use: bool,
    pub mask: u64,
    pub path: [u8; 64],
    pub path_len: usize,
}

#[derive(Copy, Clone)]
pub struct FanotifyInstance {
    pub in_use: bool,
    pub ref_count: usize,
    pub flags: u32,
    pub event_f_flags: u32,
    pub marks: [FanotifyMark; MAX_FANOTIFY_MARKS],
}

impl FanotifyInstance {
    pub const fn empty() -> Self {
        Self {
            in_use: false,
            ref_count: 0,
            flags: 0,
            event_f_flags: 0,
            marks: [FanotifyMark { in_use: false, mask: 0, path: [0u8; 64], path_len: 0 }; MAX_FANOTIFY_MARKS],
        }
    }
}

pub struct FanotifyTable {
    pub instances: [FanotifyInstance; MAX_FANOTIFY_INSTANCES],
}

pub static FANOTIFY_TABLE: Spinlock<FanotifyTable> = Spinlock::new(FanotifyTable {
    instances: [FanotifyInstance::empty(); MAX_FANOTIFY_INSTANCES],
});

pub fn fanotify_retain(id: u32) {
    let mut table = FANOTIFY_TABLE.lock();
    if let Some(inst) = table.instances.get_mut(id as usize) {
        if inst.in_use {
            inst.ref_count += 1;
        }
    }
}

pub fn fanotify_close(id: u32) {
    let mut table = FANOTIFY_TABLE.lock();
    if let Some(inst) = table.instances.get_mut(id as usize) {
        if inst.in_use {
            if inst.ref_count > 1 {
                inst.ref_count -= 1;
            } else {
                inst.in_use = false;
                inst.ref_count = 0;
            }
        }
    }
}

// ── Inotify Subsystem ──────────────────────────────────────────────────────

pub const MAX_INOTIFY_INSTANCES: usize = 16;
pub const MAX_INOTIFY_WATCHES: usize = 32;

#[derive(Copy, Clone)]
pub struct InotifyWatch {
    pub in_use: bool,
    pub wd: i32,
    pub mask: u32,
    pub path: [u8; 64],
    pub path_len: usize,
}

/// [CICLO 48] Evento inotify encolado (formato `struct inotify_event` al leer).
#[derive(Copy, Clone)]
pub struct InotifyEvento {
    pub wd: i32,
    pub mask: u32,
    pub cookie: u32,
    pub name: [u8; 64],
    pub name_len: u8,
}

pub const MAX_INOTIFY_EVENTOS: usize = 16;
pub const IN_MODIFY: u32 = 0x2;
pub const IN_CLOSE_WRITE: u32 = 0x8;
pub const IN_CREATE: u32 = 0x100;
pub const IN_DELETE: u32 = 0x200;
pub const IN_DELETE_SELF: u32 = 0x400;
pub const IN_Q_OVERFLOW: u32 = 0x4000;
pub const IN_IGNORED: u32 = 0x8000;
pub const IN_ISDIR: u32 = 0x4000_0000;

#[derive(Copy, Clone)]
pub struct InotifyInstance {
    pub in_use: bool,
    pub ref_count: usize,
    pub flags: i32,
    pub next_wd: i32,
    pub watches: [InotifyWatch; MAX_INOTIFY_WATCHES],
    pub eventos: [InotifyEvento; MAX_INOTIFY_EVENTOS],
    pub n_eventos: usize,
}

impl InotifyInstance {
    pub const fn empty() -> Self {
        Self {
            in_use: false,
            ref_count: 0,
            flags: 0,
            next_wd: 1,
            watches: [InotifyWatch { in_use: false, wd: 0, mask: 0, path: [0u8; 64], path_len: 0 }; MAX_INOTIFY_WATCHES],
            eventos: [InotifyEvento { wd: 0, mask: 0, cookie: 0, name: [0u8; 64], name_len: 0 }; MAX_INOTIFY_EVENTOS],
            n_eventos: 0,
        }
    }
}

/// Reserva una instancia inotify (inotify_init1). `flags` conserva IN_NONBLOCK.
pub fn inotify_alloc(flags: i32) -> Option<u32> {
    let mut table = INOTIFY_TABLE.lock();
    for (i, inst) in table.instances.iter_mut().enumerate() {
        if !inst.in_use {
            *inst = InotifyInstance::empty();
            inst.in_use = true;
            inst.ref_count = 1;
            inst.flags = flags;
            return Some(i as u32);
        }
    }
    None
}

/// Anade (o actualiza) una vigilancia sobre `path`. Devuelve el wd o -ENOSPC.
pub fn inotify_add_watch(id: u32, path: &str, mask: u32) -> i32 {
    let mut table = INOTIFY_TABLE.lock();
    let inst = match table.instances.get_mut(id as usize) { Some(i) if i.in_use => i, _ => return -9 };
    let limpio = path.trim_end_matches('/');
    let b = limpio.as_bytes();
    if b.len() > 64 { return -36; } // -ENAMETOOLONG
    if let Some(w) = inst.watches.iter_mut().find(|w| w.in_use && &w.path[..w.path_len] == b) {
        w.mask = if (mask & 0x2000_0000) != 0 { w.mask | mask } else { mask }; // IN_MASK_ADD
        return w.wd;
    }
    let wd = inst.next_wd;
    for w in inst.watches.iter_mut() {
        if !w.in_use {
            w.in_use = true; w.wd = wd; w.mask = mask;
            w.path = [0u8; 64]; w.path[..b.len()].copy_from_slice(b); w.path_len = b.len();
            inst.next_wd += 1;
            return wd;
        }
    }
    -28 // -ENOSPC
}

fn inotify_push(inst: &mut InotifyInstance, wd: i32, mask: u32, name: &[u8]) {
    if inst.n_eventos >= MAX_INOTIFY_EVENTOS {
        // Cola llena: el ultimo hueco pasa a IN_Q_OVERFLOW (como Linux).
        let ult = &mut inst.eventos[MAX_INOTIFY_EVENTOS - 1];
        ult.wd = -1; ult.mask = IN_Q_OVERFLOW; ult.name_len = 0;
        return;
    }
    let e = &mut inst.eventos[inst.n_eventos];
    e.wd = wd; e.mask = mask; e.cookie = 0;
    let n = name.len().min(63);
    e.name = [0u8; 64]; e.name[..n].copy_from_slice(&name[..n]); e.name_len = n as u8;
    inst.n_eventos += 1;
}

/// Retira una vigilancia; encola IN_IGNORED. -EINVAL si el wd no existe.
pub fn inotify_rm_watch(id: u32, wd: i32) -> i32 {
    let mut table = INOTIFY_TABLE.lock();
    let inst = match table.instances.get_mut(id as usize) { Some(i) if i.in_use => i, _ => return -9 };
    match inst.watches.iter().position(|w| w.in_use && w.wd == wd) {
        Some(pos) => { inst.watches[pos].in_use = false; inotify_push(inst, wd, IN_IGNORED, &[]); 0 }
        None => -22,
    }
}

/// Punto de enganche del VFS: `path` acaba de sufrir `mask` (IN_CREATE,
/// IN_MODIFY, IN_DELETE...). Se notifica a las vigilancias del propio nodo
/// (sin nombre) y a las de su directorio padre (con el nombre base).
pub fn inotify_notify(path: &str, mask: u32) {
    let limpio = path.trim_end_matches('/');
    let (padre, base) = match limpio.rfind('/') {
        Some(0) => ("/", &limpio[1..]),
        Some(i) => (&limpio[..i], &limpio[i + 1..]),
        None => return,
    };
    let mut table = INOTIFY_TABLE.lock();
    for inst in table.instances.iter_mut() {
        if !inst.in_use { continue; }
        let mut pendientes: [(i32, u32, bool); MAX_INOTIFY_WATCHES] = [(0, 0, false); MAX_INOTIFY_WATCHES];
        let mut n = 0;
        for w in inst.watches.iter() {
            if !w.in_use { continue; }
            let wp = &w.path[..w.path_len];
            if wp == limpio.as_bytes() {
                let m = if (mask & IN_DELETE) != 0 { IN_DELETE_SELF } else { mask };
                if (m & w.mask) != 0 { pendientes[n] = (w.wd, m, false); n += 1; }
            } else if wp == padre.as_bytes() && (mask & w.mask) != 0 {
                pendientes[n] = (w.wd, mask, true); n += 1;
            }
        }
        for i in 0..n {
            let (wd, m, con_nombre) = pendientes[i];
            inotify_push(inst, wd, m, if con_nombre { base.as_bytes() } else { &[] });
        }
    }
}

pub fn inotify_has_events(id: u32) -> bool {
    let table = INOTIFY_TABLE.lock();
    table.instances.get(id as usize).map(|i| i.in_use && i.n_eventos > 0).unwrap_or(false)
}

pub fn inotify_flags(id: u32) -> i32 {
    let table = INOTIFY_TABLE.lock();
    table.instances.get(id as usize).map(|i| i.flags).unwrap_or(0)
}

/// Serializa eventos en `out` con el formato de `struct inotify_event`
/// (wd, mask, cookie, len, name[len] con NUL y relleno a multiplo de 16).
/// Devuelve los bytes escritos; -EINVAL si no cabe ni el primer evento.
pub fn inotify_read(id: u32, out: &mut [u8]) -> i64 {
    let mut table = INOTIFY_TABLE.lock();
    let inst = match table.instances.get_mut(id as usize) { Some(i) if i.in_use => i, _ => return -9 };
    let mut off = 0usize;
    let mut consumidos = 0usize;
    while consumidos < inst.n_eventos {
        let e = inst.eventos[consumidos];
        let len = if e.name_len == 0 { 0 } else { ((e.name_len as usize + 1) + 15) & !15 };
        if off + 16 + len > out.len() {
            if consumidos == 0 { return -22; }
            break;
        }
        out[off..off + 4].copy_from_slice(&e.wd.to_ne_bytes());
        out[off + 4..off + 8].copy_from_slice(&e.mask.to_ne_bytes());
        out[off + 8..off + 12].copy_from_slice(&e.cookie.to_ne_bytes());
        out[off + 12..off + 16].copy_from_slice(&(len as u32).to_ne_bytes());
        for b in out[off + 16..off + 16 + len].iter_mut() { *b = 0; }
        out[off + 16..off + 16 + e.name_len as usize].copy_from_slice(&e.name[..e.name_len as usize]);
        off += 16 + len;
        consumidos += 1;
    }
    let restantes = inst.n_eventos - consumidos;
    for i in 0..restantes { inst.eventos[i] = inst.eventos[i + consumidos]; }
    inst.n_eventos = restantes;
    off as i64
}

pub struct InotifyTable {
    pub instances: [InotifyInstance; MAX_INOTIFY_INSTANCES],
}

pub static INOTIFY_TABLE: Spinlock<InotifyTable> = Spinlock::new(InotifyTable {
    instances: [InotifyInstance::empty(); MAX_INOTIFY_INSTANCES],
});

pub fn inotify_retain(id: u32) {
    let mut table = INOTIFY_TABLE.lock();
    if let Some(inst) = table.instances.get_mut(id as usize) {
        if inst.in_use {
            inst.ref_count += 1;
        }
    }
}

pub fn inotify_close(id: u32) {
    let mut table = INOTIFY_TABLE.lock();
    if let Some(inst) = table.instances.get_mut(id as usize) {
        if inst.in_use {
            if inst.ref_count > 1 {
                inst.ref_count -= 1;
            } else {
                inst.in_use = false;
                inst.ref_count = 0;
            }
        }
    }
}

fn alloc_slot_and_pid() -> Option<(usize, u64)> {
    let mut guard = PROCESS_TABLE.lock();
    let slot = guard.find_slot()?;
    let pid = guard.alloc_pid()?;
    // [T-017]/[T-020] las ranuras se reutilizan: estos contadores/banderas no
    // los pone nadie al crear el proceso.
    unsafe {
        let pp = guard.processes[slot].as_mut_ptr();
        (*pp).salir_solo = false;
        (*pp).exec_retirando = false;
        (*pp).exec_estacionado = false;
        (*pp).retiro_reclamando = false;
        (*pp).exec_transaccion = 0;
        (*pp).senales_excepcion = 0;
    }
    Some((slot, pid))
}

pub fn current_process() -> Option<&'static mut Process> {
    // [2.2.0] El proceso de ESTA CPU, sin el cerrojo de la tabla: la misma
    // búsqueda por la pista por CPU que hace `current_process_ref` (y
    // `current_raw`, que ya la hacía sin cerrojo: las ranuras son estáticas y
    // el proceso actual de un núcleo no lo mueve nadie más). El cerrojo sólo
    // protegía la búsqueda —la referencia devuelta vive más que él— y costaba
    // un `lock cmpxchg` en cada una de las ~170 llamadas (varias por `stat`).
    let pid = crate::arch::percpu::pid_actual();
    if pid != 0 {
        let p = unsafe { scheduler::buscar_por_pid_actual(pid) };
        if !p.is_null() { return Some(unsafe { &mut *p }); }
    }
    PROCESS_TABLE.lock().current_process_ref()
}

pub fn current_pid() -> u64 {
    let pid = crate::arch::percpu::pid_actual();
    if pid != 0 && !unsafe { scheduler::buscar_por_pid_actual(pid) }.is_null() { return pid; }
    let guard = PROCESS_TABLE.lock();
    guard.current_process_ref().map(|p| p.pid).unwrap_or(0)
}

pub fn get_process_snapshot(pid: u64) -> Option<ProcessSnapshot> {
    // [2.2.0] RSS real: páginas presentes del espacio del proceso (antes se
    // publicaba vmsize/4). El recorrido va fuera de la tabla de procesos.
    let mut snap = snapshot_sin_rss(pid)?;
    let cr3 = with_process(pid, |p| p.cr3).unwrap_or(0);
    snap.rss_paginas = paginas_residentes(cr3);
    Some(snap)
}

fn snapshot_sin_rss(pid: u64) -> Option<ProcessSnapshot> {
    let ptab = PROCESS_TABLE.lock();
    for p in &ptab.processes {
        unsafe {
            let proc = &*p.as_ptr();
            if proc.pid == pid && proc.state != ProcessState::Dead {
                let vmsize = (proc.program_break.saturating_sub(PROGRAM_BREAK_BASE) + 
                              proc.mmap_base.saturating_sub(MMAP_BASE) + 
                              USER_STACK_SIZE) / 1024;
                return Some(ProcessSnapshot {
                    pid: proc.pid,
                    ppid: proc.ppid,
                    state: proc.state,
                    name: proc.name,
                    name_len: proc.name_len,
                    uid: proc.uid,
                    gid: proc.gid,
                    ticks_used: proc.ticks_used,
                    exit_code: proc.exit_code,
                    // [T-207] Un Zombie ya no tiene espacio: 0, como Linux.
                    vmsize_kb: if proc.state == ProcessState::Zombie && proc.cr3 == 0 { 0 } else { (vmsize.max(64)) as u64 },
                    maxrss_pag: proc.maxrss_pag,
                    rss_al_morir: proc.rss_al_morir,
                    liberados_al_salir: proc.liberados_al_salir,
                    sin_mm: proc.cr3 == 0,
                    cpu_ticks: proc.utime + proc.stime,
                    utime: proc.utime,
                    stime: proc.stime,
                    rss_paginas: 0,
                    ev: proc.ev,
                });
            }
        }
    }
    None
}

pub fn get_all_active_pids() -> alloc::vec::Vec<u64> {
    let mut pids = alloc::vec::Vec::new();
    let ptab = PROCESS_TABLE.lock();
    for p in &ptab.processes {
        unsafe {
            let proc = &*p.as_ptr();
            if proc.state != ProcessState::Dead {
                pids.push(proc.pid);
            }
        }
    }
    pids
}

/// [CIERRE B-3] Registra el fin de la imagen ELF del proceso `pid`.
/// [CICLO 49] Ventana virtual que ocupa la imagen ELF de un proceso a partir
/// de su `image_end`: programas nativos de Portix (0x20000000..), binarios
/// no-PIE de distribución (0x400000..) o PIE (`elf::PIE_LOAD_BASE`..).
pub fn ventana_imagen(image_end: usize) -> (usize, usize) {
    let pie = crate::elf::PIE_LOAD_BASE as usize;
    if image_end > 0 && image_end < 0x2000_0000 {
        (0x20_0000, image_end)
    } else if image_end >= pie {
        (pie, image_end)
    } else {
        (0x2000_0000, 0x2100_0000usize.max(image_end))
    }
}

/// [Fase B.4] Parte de la ventana baja (0x200000–0x20000000) que NO ocupa la
/// imagen: ahí viven los `MAP_FIXED` del proceso (p. ej. 0x2000000). La imagen
/// se excluye porque sus marcos los gobierna el conteo de referencias.
pub fn ventana_baja_libre(image_end: usize) -> (usize, usize) {
    let (ii, fi) = ventana_imagen(image_end);
    let lo = if ii == 0x20_0000 { (fi + PAGE_SIZE - 1) & !(PAGE_SIZE - 1) } else { 0x20_0000 };
    (lo, paging::VENTANA_BAJA_FIN)
}

pub fn set_process_image_end(pid: u64, end: usize) {
    let mut ptab = PROCESS_TABLE.lock();
    for p in &mut ptab.processes {
        unsafe {
            let proc = &mut *p.as_mut_ptr();
            if proc.pid == pid { proc.image_end = end; break; }
        }
    }
}

pub fn set_process_tls(pid: u64, tls: u64) {
    let mut ptab = PROCESS_TABLE.lock();
    for p in &mut ptab.processes {
        unsafe {
            let proc = &mut *p.as_mut_ptr();
            if proc.pid == pid {
                proc.fs_base = tls;
                break;
            }
        }
    }
}

pub fn get_process_regs(pid: u64) -> Option<UserRegs> {
    // [CICLO v6.x] Los registros que interesan a un depurador son los del
    // FRAME vivo (el que el `iretq` va a restaurar), no la copia estática del
    // PCB: un proceso detenido en un breakpoint tiene su RIP/RSP/EFLAGS reales
    // en el tope de su kernel stack. Se leen de ahí.
    let mut regs = None;
    let frame = {
        let ptab = PROCESS_TABLE.lock();
        let mut f = None;
        for p in &ptab.processes {
            unsafe {
                let proc = &*p.as_ptr();
                if proc.pid == pid && proc.state != ProcessState::Dead {
                    let mut r = proc.regs;
                    r.rip = proc.user_rip;
                    r.rsp = proc.user_rsp;
                    r.fs_base = proc.fs_base;
                    regs = Some(r);
                    let krsp = proc.kernel_rsp;
                    if krsp >= 0x1000 {
                        f = Some(krsp);
                    }
                    break;
                }
            }
        }
        f
    };
    if let (Some(r), Some(base)) = (regs.as_mut(), frame) {
        unsafe {
            use crate::process::signals::*;
            let rd = |off: usize| core::ptr::read_unaligned((base + off as u64) as *const u64);
            let rip = rd(FRAME_RIP);
            let rsp = rd(FRAME_RSP);
            let cs = rd(FRAME_CS);
            // Sólo se adopta el frame si es de Ring 3 (el proceso está detenido
            // o en el CPU ejecutando código de usuario).
            if (cs & 3) == 3 && rip >= 0x1000 {
                r.rip = rip;
                r.rsp = rsp;
                r.cs = cs;
                r.ss = rd(FRAME_SS);
                r.eflags = rd(FRAME_RFLAGS);
                r.rax = rd(FRAME_RAX);
                r.rcx = rd(FRAME_RCX);
                r.rdx = rd(FRAME_RDX);
                r.rsi = rd(FRAME_RSI);
                r.rdi = rd(FRAME_RDI);
                r.r8 = rd(FRAME_R8);
                r.r9 = rd(FRAME_R9);
                r.r10 = rd(FRAME_R10);
                r.r11 = rd(FRAME_R11);
                r.rbx = rd(FRAME_RBX);
                r.rbp = rd(FRAME_RBP);
                r.r12 = rd(FRAME_R12);
                r.r13 = rd(FRAME_R13);
                r.r14 = rd(FRAME_R14);
                r.r15 = rd(FRAME_R15);
            }
        }
    }
    regs
}

pub fn set_process_regs(pid: u64, regs: &UserRegs) -> bool {
    // [CICLO v6.x] Simétrico a `get_process_regs`: los registros de un proceso
    // DEPURADO viven en el frame IRET que el `iretq` restaurará. Escribirlos
    // sólo en la copia del PCB era inútil para un trazador, y es precisamente
    // lo que permite la maniobra clásica del depurador: al retirar el byte
    // 0xCC de un breakpoint hay que REBOBINAR el RIP a la dirección del
    // breakpoint (si no, el objetivo reanudaría en medio de la instrucción,
    // perdiendo su prefijo REX.W: `48 83 ec 18` se convertiría en `83 ec 18`
    // = `sub esp,0x18`, que anula la mitad alta de RSP y hace caer al proceso).
    // El marco VIVO sólo se escribe para OTRO proceso: si el llamador se
    // modifica a sí mismo, escribir su frame de syscall en curso haría que el
    // `iretq` lo devolviera a un punto anterior de su propio código (un
    // `GETREGS`+`SETREGS` sobre sí mismo se convertiría en un bucle infinito).
    // Es la misma restricción que aplica Linux: un proceso no se depura a sí
    // mismo; para eso existe `PTRACE_TRACEME` y un trazador distinto.
    let es_actual = crate::arch::percpu::pid_actual() == pid;
    let frame = {
        let mut ptab = PROCESS_TABLE.lock();
        let mut f = None;
        let mut encontrado = false;
        for p in ptab.processes.iter_mut() {
            unsafe {
                let proc = &mut *p.as_mut_ptr();
                if proc.pid == pid && proc.state != ProcessState::Dead {
                    proc.regs = *regs;
                    proc.user_rip = regs.rip;
                    proc.user_rsp = regs.rsp;
                    proc.fs_base = regs.fs_base;
                    let krsp = proc.kernel_rsp;
                    if !es_actual && krsp >= 0x1000 {
                        f = Some(krsp);
                    }
                    encontrado = true;
                    break;
                }
            }
        }
        if !encontrado { return false; }
        f
    };
    if let Some(base) = frame {
        unsafe {
            use crate::process::signals::*;
            let rd = |off: usize| core::ptr::read_unaligned((base + off as u64) as *const u64);
            let wr = |off: usize, v: u64| core::ptr::write_unaligned((base + off as u64) as *mut u64, v);
            let cs = rd(FRAME_CS);
            let rip = rd(FRAME_RIP);
            // Sólo se escribe si el frame es de Ring 3 (proceso detenido en una
            // excepción o en el CPU ejecutando código de usuario).
            if (cs & 3) == 3 && rip >= 0x1000 {
                wr(FRAME_RIP, regs.rip);
                wr(FRAME_RSP, regs.rsp);
                wr(FRAME_RFLAGS, regs.eflags);
                wr(FRAME_RAX, regs.rax);
                wr(FRAME_RCX, regs.rcx);
                wr(FRAME_RDX, regs.rdx);
                wr(FRAME_RSI, regs.rsi);
                wr(FRAME_RDI, regs.rdi);
                wr(FRAME_R8, regs.r8);
                wr(FRAME_R9, regs.r9);
                wr(FRAME_R10, regs.r10);
                wr(FRAME_R11, regs.r11);
                wr(FRAME_RBX, regs.rbx);
                wr(FRAME_RBP, regs.rbp);
                wr(FRAME_R12, regs.r12);
                wr(FRAME_R13, regs.r13);
                wr(FRAME_R14, regs.r14);
                wr(FRAME_R15, regs.r15);
            }
        }
    }
    true
}

// ─────────────────────────────────────────────────────────────────────────────
//  Puntos de vigilancia por hardware (DR0-DR3)
// ─────────────────────────────────────────────────────────────────────────────

/// Instala un punto de vigilancia en la primera ranura libre del proceso.
/// Devuelve el índice de ranura o -errno (-ENOSPC si las cuatro están ocupadas).
pub fn set_watchpoint(pid: u64, addr: u64, len_code: u8, rw: u8) -> i64 {
    if addr == 0 { return -22; }
    // [T-174] Camino de syscall: espera el cerrojo de la tabla, como
    // `clear_watchpoints` (T-167). Con `try_lock`, la tabla en manos de otra
    // CPU daba EAGAIN.
    let mut guard = PROCESS_TABLE.lock();
    for p in guard.processes.iter_mut() {
        let pp = p.as_mut_ptr();
        unsafe {
            if (*pp).pid != pid || (*pp).state == ProcessState::Dead { continue; }
            let n = ((*pp).watch_count as usize).min(4);
            for i in 0..n {
                if (*pp).watch_addr[i] == addr {
                    (*pp).watch_len[i] = len_code;
                    (*pp).watch_rw[i] = rw;
                    return i as i64;
                }
            }
            if n >= 4 { return -28; } // -ENOSPC
            (*pp).watch_addr[n] = addr;
            (*pp).watch_len[n] = len_code;
            (*pp).watch_rw[n] = rw;
            (*pp).watch_count = (n + 1) as u8;
            // Si el proceso es el que está en ejecución, se programa ya mismo.
            // Si el proceso ya está en ejecución, la vigilancia se programa en
            // el propio CPU al instante; si no, se cargará al conmutar contexto.
            if (*pp).pid == crate::arch::percpu::pid_actual() {
                crate::arch::debug_regs::apply_for(&*pp);
            }
            return n as i64;
        }
    }
    -3 // -ESRCH
}

/// [T-167] Camino de syscall (PTRACE_CLEARWATCHPOINTS): espera el cerrojo de la
/// tabla. Antes usaba `try_lock` y, si otra CPU tenía la tabla (su
/// planificador, desde la IRQ del temporizador), devolvía `false` y la syscall
/// daba ESRCH con el objetivo vivo. Es seguro esperar: las ISR toman la tabla
/// con `try_lock`, así que la CPU que la tiene la suelta sin depender de ésta.
/// [T-186] `ipc::notify_irq` ya no la toma (era la excepción): la IRQ sólo
/// suma un aviso pendiente y el tick lo entrega con `try_lock`.
pub fn clear_watchpoints(pid: u64) -> bool {
    let mut guard = PROCESS_TABLE.lock();
    limpiar_vigilancia(&mut guard, pid)
}

/// [T-167] Desde la trampa de depuración (contexto de excepción) se conserva
/// `try_lock`: si la tabla está ocupada, el proceso muere igual con SIGTRAP y
/// sus registros de depuración se descartan con él.
pub fn clear_watchpoints_desde_trampa(pid: u64) -> bool {
    match PROCESS_TABLE.try_lock() {
        Some(mut guard) => limpiar_vigilancia(&mut guard, pid),
        None => false,
    }
}

fn limpiar_vigilancia(guard: &mut ProcessTable, pid: u64) -> bool {
    for p in guard.processes.iter_mut() {
        let pp = p.as_mut_ptr();
        unsafe {
            if (*pp).pid == pid {
                (*pp).watch_count = 0;
            (*pp).bp_cond_count = 0;
            (*pp).bp_cond_rearm = 0xFF;
            (*pp).bp_cond_ignore = [0u32; 4];
                (*pp).watch_addr = [0u64; 4];
                (*pp).watch_len = [0u8; 4];
                (*pp).watch_rw = [0u8; 4];
                if (*pp).pid == crate::arch::percpu::pid_actual() {
                    crate::arch::debug_regs::disable_all();
                }
                return true;
            }
        }
    }
    false
}

/// [T-174] Camino de syscall (PTRACE_GETWATCHPOINTS): espera el cerrojo. Con
/// `try_lock`, la tabla ocupada por otra CPU devolvía un conjunto vacío sin
/// decir nada, indistinguible de «sin puntos».
pub fn get_watchpoints(pid: u64) -> (usize, [u64; 4], [u8; 4], [u8; 4]) {
    let mut out = (0usize, [0u64; 4], [0u8; 4], [0u8; 4]);
    let guard = PROCESS_TABLE.lock();
    for p in guard.processes.iter() {
        let pp = p.as_ptr();
        unsafe {
            if (*pp).pid == pid {
                out = ((*pp).watch_count as usize, (*pp).watch_addr, (*pp).watch_len, (*pp).watch_rw);
                break;
            }
        }
    }
    out
}

/// CR3 del proceso indicado (para el acceso a memoria del depurador).
/// [T-167] Espera el cerrojo: con `try_lock`, la tabla ocupada por otra CPU
/// se leía como «no existe» y PTRACE_PEEK*/POKE* daban ESRCH con el objetivo
/// vivo (la TEST 4948 falló así una vez). Sólo lo llaman syscalls.
pub fn get_process_cr3(pid: u64) -> Option<u64> {
    let guard = PROCESS_TABLE.lock();
    for p in guard.processes.iter() {
        let pp = p.as_ptr() as *const Process;
        unsafe {
            // [T-207] Un Zombie no tiene espacio que leer (ESRCH, como Linux).
            if (*pp).pid == pid && (*pp).state != ProcessState::Dead {
                if (*pp).state == ProcessState::Zombie || (*pp).cr3 == 0 { return None; }
                return Some((*pp).cr3);
            }
        }
    }
    None
}

pub fn set_process_traced(pid: u64, tracer: u64) -> bool {
    let mut ptab = PROCESS_TABLE.lock();
    for p in &mut ptab.processes {
        unsafe {
            let proc = &mut *p.as_mut_ptr();
            if proc.pid == pid && proc.state != ProcessState::Dead {
                proc.ptrace_traced = true;
                proc.ptrace_tracer = tracer;
                return true;
            }
        }
    }
    false
}

pub fn set_process_singlestep(pid: u64, enable: bool) -> bool {
    let mut ptab = PROCESS_TABLE.lock();
    for p in &mut ptab.processes {
        unsafe {
            let proc = &mut *p.as_mut_ptr();
            if proc.pid == pid && proc.state != ProcessState::Dead {
                proc.ptrace_singlestep = enable;
                if enable {
                    proc.regs.eflags |= 0x100;
                } else {
                    proc.regs.eflags &= !0x100;
                }
                return true;
            }
        }
    }
    false
}

// ─────────────────────────────────────────────────────────────────────────────
//  [CICLO v6.x] Parada y reanudación de procesos trazados (depuración real)
//
//  Modelo POSIX: un proceso bajo `ptrace` que encuentra un punto de parada
//  (breakpoint, watchpoint, paso a paso o `execve`) queda en estado `Stopped`
//  conservando su contexto en el kernel stack. El trazador lo percibe con
//  `waitpid`, que devuelve `WIFSTOPPED` = (señal << 8) | 0x7f, y decide
//  después si reanuda (`PTRACE_CONT`), da un paso (`PTRACE_SINGLESTEP`) o se
//  desengancha (`PTRACE_DETACH`).
// ─────────────────────────────────────────────────────────────────────────────


// ─────────────────────────────────────────────────────────────────────────────
//  [CONTROL DE TRABAJOS] Terminal de control (consola): grupo de primer plano
//  y disciplina de línea mínima (^C → SIGINT, ^Z → SIGTSTP al grupo).
// ─────────────────────────────────────────────────────────────────────────────
static FG_PGID: core::sync::atomic::AtomicU64 = core::sync::atomic::AtomicU64::new(0);
pub fn fg_pgid() -> u64 { FG_PGID.load(core::sync::atomic::Ordering::Relaxed) }
pub fn set_fg_pgid(pg: u64) { FG_PGID.store(pg, core::sync::atomic::Ordering::Relaxed); }

const TTY_RX_SIZE: usize = 512;
static mut TTY_RX: [u8; TTY_RX_SIZE] = [0; TTY_RX_SIZE];
static TTY_HEAD: core::sync::atomic::AtomicUsize = core::sync::atomic::AtomicUsize::new(0);
static TTY_TAIL: core::sync::atomic::AtomicUsize = core::sync::atomic::AtomicUsize::new(0);
/// Señal de terminal pendiente de entregar (si la tabla estaba ocupada al llegar la tecla).
static TTY_SIG_PENDING: core::sync::atomic::AtomicU32 = core::sync::atomic::AtomicU32::new(0);

// [2.2.0] Cerrojo del anillo de la terminal entre CPUs. El anillo tiene dos
// productores (el temporizador del BSP y `tty_read_byte`, que vacía la UART
// desde la CPU del lector) y puede tener varios consumidores, y su `cli` sólo
// protegía la CPU local. Con el lector en un AP los dos productores escribían
// el mismo `TTY_RX[h]` y el mismo `TTY_HEAD`: se perdían bytes y otros se
// releían de vueltas anteriores (`portix-bench teclas`: 7 de 9 ráfagas mal en
// TCG). El temporizador sólo lo INTENTA (si está tomado, otro ya vacía la
// UART); `tty_read_byte` espera, con IF=0, lo que dura un drenado.
static TTY_CERROJO: core::sync::atomic::AtomicBool = core::sync::atomic::AtomicBool::new(false);

fn tty_tomar(esperar: bool) -> bool {
    use core::sync::atomic::Ordering;
    loop {
        if TTY_CERROJO.compare_exchange_weak(false, true, Ordering::Acquire, Ordering::Relaxed).is_ok() {
            return true;
        }
        if !esperar { return false; }
        core::hint::spin_loop();
    }
}

fn tty_soltar() {
    TTY_CERROJO.store(false, core::sync::atomic::Ordering::Release);
}

/// Vacía la UART hacia el anillo. Sólo con `TTY_CERROJO` tomado.
fn tty_drenar_uart() -> bool {
    use core::sync::atomic::Ordering;
    let mut nuevos = false;
    while crate::drivers::serial::rx_ready() {
        // Comprobar el cupo ANTES de extraer: si el anillo está lleno, el byte
        // debe permanecer en la UART. Leerlo y abandonar después perdía datos;
        // en una ráfaga larga podía desaparecer justo el CR/LF final.
        let h = TTY_HEAD.load(Ordering::Relaxed);
        let next = (h + 1) % TTY_RX_SIZE;
        if next == TTY_TAIL.load(Ordering::Relaxed) { break; }
        let Some(b) = crate::drivers::serial::read_byte() else { break };
        if b == 0x1D { volcado_smp(); continue; } // [E3d] ^] = volcado de diagnóstico SMP por serie
        if tty_handle_byte(b) { continue; }
        unsafe { TTY_RX[h] = b; }
        TTY_HEAD.store(next, Ordering::Release);
        nuevos = true;
    }
    nuevos
}

/// Saca el siguiente byte del anillo. Sólo con `TTY_CERROJO` tomado.
fn tty_sacar() -> Option<u8> {
    use core::sync::atomic::Ordering;
    let t = TTY_TAIL.load(Ordering::Relaxed);
    if t == TTY_HEAD.load(Ordering::Acquire) { return None; }
    let b = unsafe { TTY_RX[t] };
    TTY_TAIL.store((t + 1) % TTY_RX_SIZE, Ordering::Release);
    Some(b)
}
/// Contadores: [^C entregados, ^Z entregados].
static TTY_SIG_STATS: [core::sync::atomic::AtomicU32; 2] = [core::sync::atomic::AtomicU32::new(0), core::sync::atomic::AtomicU32::new(0)];
pub fn tty_signal_stats() -> (u32, u32) { (TTY_SIG_STATS[0].load(core::sync::atomic::Ordering::Relaxed), TTY_SIG_STATS[1].load(core::sync::atomic::Ordering::Relaxed)) }

fn tty_try_signal(sig: u32) -> bool {
    use core::sync::atomic::Ordering;
    let pg = fg_pgid();
    if pg == 0 { return true; }
    let Some(guard) = PROCESS_TABLE.try_lock() else { return false };
    // ^Z sólo tiene sentido si hay un shell Ring 3 que pueda reanudar el trabajo:
    // un proceso lanzado directamente por la consola del núcleo (ppid 0) quedaría
    // detenido para siempre, así que la petición se ignora con aviso.
    if sig == signals::SIGTSTP {
        let sin_shell = guard.processes.iter().all(|p| unsafe {
            let q = p.as_ptr() as *const Process;
            (*q).pgid != pg || (*q).pid == 0 || (*q).state == ProcessState::Dead || (*q).state == ProcessState::Zombie || (*q).ppid == 0
        });
        if sin_shell {
            drop(guard);
            crate::drivers::serial::write_str("\n[TTY] ^Z ignorado: el proceso de primer plano no tiene shell de control de trabajos\n");
            return true;
        }
    }
    let mut n = 0usize;
    for p in &guard.processes {
        unsafe {
            let proc = p.as_ptr() as *mut Process;
            if (*proc).pgid == pg && (*proc).state != ProcessState::Dead && (*proc).state != ProcessState::Zombie && (*proc).pid != 0 {
                if sig == signals::SIGTSTP { (*proc).sig_pending &= !(1u64 << signals::SIGCONT); }
                (*proc).sig_pending |= 1u64 << sig;
                // Un `sleep` en curso se interrumpe para que la señal actúe de inmediato.
                // Si el dormido es el proceso que ocupa la CPU (espera en `hlt` dentro
                // del syscall) NO se toca su estado: su propio bucle ve `sig_pending`.
                if (*proc).state == ProcessState::Blocked && (*proc).sleep_until > 0 && (*proc).pid != crate::arch::percpu::pid_actual() {
                    (*proc).sleep_until = 0;
                    (*proc).state = ProcessState::Ready;
                }
                n += 1;
            }
        }
    }
    drop(guard);
    TTY_SIG_STATS[if sig == signals::SIGINT { 0 } else { 1 }].fetch_add(1, Ordering::Relaxed);
    crate::drivers::serial::write_str(if sig == signals::SIGINT { "\n[TTY] ^C -> SIGINT al grupo de primer plano " } else { "\n[TTY] ^Z -> SIGTSTP al grupo de primer plano " });
    crate::drivers::serial::write_usize(pg as usize);
    crate::drivers::serial::write_str(" ("); crate::drivers::serial::write_usize(n); crate::drivers::serial::write_str(" procesos)\n");
    true
}

fn tty_handle_byte(b: u8) -> bool {
    use core::sync::atomic::Ordering;
    if (b == 0x03 || b == 0x1A) && fg_pgid() != 0 {
        let sig = if b == 0x03 { signals::SIGINT } else { signals::SIGTSTP };
        if !tty_try_signal(sig) { TTY_SIG_PENDING.store(sig, Ordering::Relaxed); }
        return true;
    }
    false
}

/// La llama el temporizador: vacía la UART en el anillo de la terminal y
/// despacha ^C/^Z aunque ningún proceso esté leyendo stdin (p. ej. `sleep`).
pub fn tty_pump_from_irq() {
    use core::sync::atomic::Ordering;
    let pend = TTY_SIG_PENDING.swap(0, Ordering::Relaxed);
    if pend != 0 && !tty_try_signal(pend) { TTY_SIG_PENDING.store(pend, Ordering::Relaxed); }
    // [TERM-R3] Teclado PS/2 del terminal del escritorio (^C sin lector de stdin).
    crate::syscall::bombear_teclado_desde_irq();
    let mut nuevos = false;
    if tty_tomar(false) {
        nuevos = tty_drenar_uart();
        tty_soltar();
    }
    // Hay bytes nuevos: despertar al proceso bloqueado en stdin (la UART no
    // tiene IRQ en esta consola; antes sólo IRQ1 del teclado despertaba y un
    // shell interactivo por la serie se quedaba dormido para siempre).
    if nuevos || TTY_TAIL.load(Ordering::Relaxed) != TTY_HEAD.load(Ordering::Relaxed) {
        let pid = crate::arch::isr_handlers::stdin_blocked_pid();
        if pid != 0 {
            if let Some(guard) = PROCESS_TABLE.try_lock() {
                for p in &guard.processes {
                    unsafe {
                        let proc = p.as_ptr() as *mut Process;
                        if (*proc).pid == pid && (*proc).state == ProcessState::Blocked {
                            (*proc).state = ProcessState::Ready; (*proc).sleep_until = 0;
                            crate::arch::isr_handlers::clear_stdin_blocked();
                        }
                    }
                }
            }
        }
    }
}

/// [T-025 E3d] Volcado de diagnóstico SMP por el puerto serie (lo dispara ^]
/// desde la IRQ0 del BSP; la suite lo envía cuando una prueba agota su plazo):
/// PID por CPU, última syscall por CPU, dueño del cerrojo grande y estado de
/// cada proceso vivo. Sólo lee; no toma cerrojos.
pub fn volcado_smp() {
    use crate::drivers::serial as ser;
    ser::write_str("[VOLCADO-SMP] cpus=");
    ser::write_usize(crate::arch::smp::nucleos_en_linea());
    ser::write_str(" cerrojo_grande dueno=");
    ser::write_usize(crate::arch::bkl::dueno() as usize);
    ser::write_str("\n");
    for i in 0..crate::arch::smp::nucleos_en_linea().min(crate::arch::percpu::MAX_CPUS) {
        let b = crate::arch::percpu::por_indice(i);
        ser::write_str("  cpu "); ser::write_usize(i);
        ser::write_str(" pid="); ser::write_usize(b.pid_actual.load(core::sync::atomic::Ordering::Relaxed) as usize);
        let (nr, fase) = crate::syscall::ultima_syscall(i);
        ser::write_str(" ultima_syscall="); ser::write_usize(nr as usize);
        ser::write_str(if fase == 1 { " (dentro)" } else { " (salio)" });
        ser::write_str("\n");
    }
    let tabla = unsafe { &*PROCESS_TABLE.as_mut_ptr() };
    for p in &tabla.processes {
        let q = unsafe { &*(p.as_ptr() as *const Process) };
        if q.pid == 0 || q.state == ProcessState::Dead { continue; }
        ser::write_str("  pid "); ser::write_usize(q.pid as usize);
        ser::write_str(" ppid "); ser::write_usize(q.ppid as usize);
        ser::write_str(" '"); ser::write_str(q.name_str()); ser::write_str("' ");
        ser::write_str(match q.state {
            ProcessState::Running => "Running", ProcessState::Ready => "Ready",
            ProcessState::Blocked => "Blocked", ProcessState::Zombie => "Zombie",
            ProcessState::Stopped => "Stopped", _ => "?" });
        ser::write_str(" cpu "); ser::write_usize(q.last_cpu as usize);
        ser::write_str(" sleep_until "); ser::write_usize(q.sleep_until as usize);
        ser::write_str("\n");
    }
}

/// Siguiente byte de la terminal serie (anillo del temporizador y, si está vacío, la UART).
pub fn tty_read_byte() -> Option<u8> {
    // [2.2.0] Todo bajo `TTY_CERROJO` (ver arriba) y con IF=0, para que el
    // temporizador de ESTA CPU no intente tomarlo a mitad. [CICLO 51] La UART
    // sólo se vacía hacia el anillo y se consume siempre del anillo, en orden.
    let rflags: u64;
    unsafe {
        core::arch::asm!("pushfq; pop {}; cli", out(reg) rflags, options(nomem, nostack));
    }
    tty_tomar(true);
    let mut b = tty_sacar();
    if b.is_none() {
        tty_drenar_uart();
        b = tty_sacar();
    }
    tty_soltar();
    if rflags & 0x200 != 0 {
        unsafe { core::arch::asm!("sti", options(nomem, nostack)); }
    }
    b
}

/// [85ª, defecto 22] El proceso en curso acaba de quedar `Stopped` (parada de
/// `execve`, breakpoint, SIGTSTP) y NO puede volver a Ring 3. Cede la CPU si
/// hay alguien listo (devuelve su `kernel_rsp`); si no, espera en `hlt` con el
/// cerrojo grande suelto hasta que el trazador/SIGCONT lo saque de `Stopped`
/// y devuelve 0 (continuar con el frame actual). Mientras espera conserva
/// `en_cpu`, así que ninguna otra CPU puede reanudarlo por su cuenta.
/// Antes, en un AP sin nadie listo, `switch_away()` devolvía 0 y el hijo
/// trazado seguía ejecutando como si nada (dbg: "no se detuvo en el breakpoint");
/// y en el #BP el AP se iba a `halt_loop` (cli;hlt) para siempre.
pub fn esperar_mientras_detenido() -> u64 {
    let d_cgn = crate::arch::bkl::soltar_todo();
    loop {
        let next = switch_away();
        if next != 0 { return next; }
        if !current_is_stopped() { break; }
        unsafe { core::arch::asm!("sti; hlt; cli", options(nomem, nostack)); }
        if !current_is_stopped() { break; }
    }
    crate::arch::bkl::retomar(d_cgn);
    unsafe { let cur = current_raw(); if !cur.is_null() && (*cur).state == ProcessState::Ready { (*cur).state = ProcessState::Running; } }
    // [2.2.0] Si se reanuda aquí mismo (un AP sin nadie más listo: no hubo
    // cambio de contexto ni `preparar_cpu_para`), los watchpoints que el
    // trazador armó desde otra CPU mientras estaba detenido sólo están en el
    // `Process`: hay que cargarlos en los DR de esta CPU. Sin esto la sesión de
    // `dbg --buftest` no veía ninguna parada cuando el hijo caía en un AP.
    unsafe { let cur = current_raw(); if !cur.is_null() { crate::arch::debug_regs::apply_for(&*cur); } }
    0
}

/// ¿El proceso en curso quedó `Stopped` (señal de parada o trazador)?
pub fn current_is_stopped() -> bool {
    unsafe { let cur = current_raw(); !cur.is_null() && (*cur).state == ProcessState::Stopped }
}

/// Detiene un proceso para su trazador: estado `Stopped`, señal de la parada
/// registrada y despertar del trazador si estaba esperando en `waitpid`.
pub fn stop_for_tracer(pid: u64, signum: u8, addr: u64) -> bool {
    let mut ptab = PROCESS_TABLE.lock();
    let mut idx: Option<usize> = None;
    for (i, p) in ptab.processes.iter().enumerate() {
        unsafe {
            let proc = &*p.as_ptr();
            if proc.pid == pid && proc.state != ProcessState::Dead {
                idx = Some(i);
                break;
            }
        }
    }
    let Some(i) = idx else { return false };
    let es_actual = crate::arch::percpu::pid_actual() == pid;
    let (interesado, es_hijo) = unsafe {
        let proc = &mut *ptab.processes[i].as_mut_ptr();
        proc.state = ProcessState::Stopped;
        proc.stop_signal = signum;
        proc.stop_reported = false;
        proc.stop_addr = addr;
        proc.ptrace_singlestep = false;
        // [FIX] El evento de depuración llega mientras el proceso está EN EL
        // CPU: su frame vivo es el que yace en el tope de su kernel stack
        // (los stubs de ISR/syscall lo construyen siempre ahí). Hay que
        // registrarlo como `kernel_rsp` para que, al reanudar, el cambio de
        // contexto restaure ESTE frame y no uno antiguo (p. ej. el heredado
        // del fork). Sin esta línea el proceso reanudaba en el contexto
        // equivocado: el hijo trazado volvía al `waitpid` de su padre.
        if es_actual {
            let top = proc.kernel_stack_top as u64;
            if top >= crate::process::signals::KERNEL_FRAME_SIZE as u64 {
                proc.kernel_rsp = top - crate::process::signals::KERNEL_FRAME_SIZE as u64;
            }
        }
        // El trazador (o el padre, si no hay trazador designado) deja de estar
        // bloqueado: tiene una parada que recoger con `waitpid`.
        let interesado = if proc.ptrace_traced && proc.ptrace_tracer != 0 {
            proc.ptrace_tracer
        } else {
            proc.ppid
        };
        (interesado, proc.ppid)
    };
    let _ = es_hijo;
    for p in ptab.processes.iter_mut() {
        unsafe {
            let qq = p.as_mut_ptr();
            if (*qq).pid == interesado && (*qq).state == ProcessState::Blocked {
                (*qq).state = ProcessState::Ready;
            }
        }
    }
    true
}

/// Reanuda un proceso detenido. Con `singlestep` activa la bandera TF del
/// frame guardado, de modo que la ejecución se detenga tras UNA instrucción.
pub fn cont_process(pid: u64, singlestep: bool) -> bool {
    let mut ptab = PROCESS_TABLE.lock();
    let mut encontrado = false;
    for p in ptab.processes.iter_mut() {
        unsafe {
            let proc = &mut *p.as_mut_ptr();
            if proc.pid == pid && proc.state != ProcessState::Dead {
                if proc.state == ProcessState::Stopped {
                    proc.state = ProcessState::Ready;
                }
                proc.stop_signal = 0;
                proc.stop_reported = true;
                proc.stop_addr = 0;
                proc.ptrace_singlestep = singlestep;
                encontrado = true;
                break;
            }
        }
    }
    drop(ptab);
    if !encontrado {
        return false;
    }
    // TF se escribe en el frame que el `iretq` restaurará (bandera de paso a
    // paso del procesador), no en la copia de registros del kernel.
    if let Some(base) = saved_frame_of(pid) {
        unsafe {
            let slot = (base + crate::process::signals::FRAME_RFLAGS as u64) as *mut u64;
            let rf = core::ptr::read_unaligned(slot);
            core::ptr::write_unaligned(slot, if singlestep { rf | 0x100 } else { rf & !0x100u64 });
        }
    }
    true
}

/// Frame de excepción guardado de un proceso: los stubs de ISR construyen
/// siempre el frame inmediatamente por debajo de `kernel_stack_top`, esté el
/// proceso en el CPU o suspendido.
pub fn saved_frame_of(pid: u64) -> Option<u64> {
    let ptab = PROCESS_TABLE.lock();
    for p in &ptab.processes {
        unsafe {
            let proc = &*p.as_ptr();
            if proc.pid == pid && proc.state != ProcessState::Dead {
                let top = proc.kernel_stack_top as u64;
                if top < crate::process::signals::KERNEL_FRAME_SIZE as u64 {
                    return None;
                }
                return Some(top - crate::process::signals::KERNEL_FRAME_SIZE as u64);
            }
        }
    }
    None
}

/// Salta a otro proceso listo y devuelve su `kernel_rsp` para que el stub de
/// interrupción haga el cambio de contexto (mismo contrato que
/// `schedule_tick`: 0 = continuar el proceso actual).
pub fn switch_away() -> u64 {
    unsafe {
        // [T-015/28 huérfanos] Identidad estricta (ver `current_estricto`): el
        // fallback de `current_raw` podía des-promover y "liberar" un proceso
        // ajeno si el lookup por pid fallaba.
        let cur = crate::process::scheduler::current_estricto();
        let next = pick_next_ready();
        if next.is_null() {
            return 0;
        }
        // [FIX] El cambio de contexto debe ser COMPLETO: no basta con devolver
        // el kernel_rsp del entrante. Si no se actualiza CURRENT_PID, el kernel
        // sigue creyendo que corre el proceso recién detenido y atribuye a ése
        // los syscalls del siguiente (se veía como "caller=3" ejecutando el
        // `waitpid` del padre). También hay que conmutar TSS.RSP0, CR3 y
        // FS_BASE (TLS), igual que el planificador.
        crate::process::scheduler::avisar_si_doble((*next).pid, "switch_away");
        { let _linea = crate::drivers::serial::process_line_block(); // [2.2.0] una sola linea; process_traces
            serial::write_str("SCHED[");
            serial::write_usize(crate::arch::percpu::indice_actual());
            serial::write_str("]: switch_away -> PID ");
            serial::write_usize((*next).pid as usize);
            serial::write_str("\n");
        }
        (*next).state = ProcessState::Running;
        (*next).ticks_used = 0;
        if !cur.is_null() {
            // Park the outgoing process at its syscall entry frame, which the
            // ISR/syscall stubs always build at top - KERNEL_FRAME_SIZE (that
            // is exactly what setup_kernel_stack initializes kernel_rsp to).
            // Its kernel_rsp may still hold a deep continuation address saved
            // by a kernel-mode preemption; once that continuation finishes the
            // region is reused by later syscalls (argv staging, locals), and
            // resuming from it executes unrelated data as a register frame.
            // That was the orphan factory (T-015/28): a claimed process
            // "resumed" into garbage and left Running with en_cpu set while no
            // CPU was executing it. The entry frame holds the syscall result
            // the stub stored in its RAX slot, so a later resume returns to
            // user space (or restarts the syscall) exactly as intended.
            let top = (*cur).kernel_stack_top as u64;
            if top >= crate::process::signals::KERNEL_FRAME_SIZE as u64 {
                (*cur).kernel_rsp = top - crate::process::signals::KERNEL_FRAME_SIZE as u64;
            }
            crate::process::scheduler::diferir_liberacion(cur);
        } // [E3d]
        (*next).en_cpu = crate::arch::percpu::indice_actual() as u8;
        set_tss_rsp0((*next).kernel_stack_top as u64);
        crate::arch::percpu::fijar_pid_actual((*next).pid);
        crate::arch::debug_regs::apply_for(&*next);
        crate::arch::fpu::entrar(next);

        let current_cr3 = crate::mem::paging::read_cr3();
        if (*next).cr3 != current_cr3 {
            crate::mem::paging::write_cr3((*next).cr3);
        }

        if !cur.is_null() {
            // Guardar TLS del saliente y restaurar el del entrante.
            let low: u32;
            let high: u32;
            core::arch::asm!("rdmsr", in("ecx") 0xC0000100u32, out("eax") low, out("edx") high,
                             options(nostack, preserves_flags));
            (*cur).fs_base = ((high as u64) << 32) | (low as u64);
            if (*cur).fs_base != (*next).fs_base {
                let n_low = (*next).fs_base as u32;
                let n_high = ((*next).fs_base >> 32) as u32;
                core::arch::asm!("wrmsr", in("ecx") 0xC0000100u32, in("eax") n_low, in("edx") n_high,
                                 options(nostack, preserves_flags));
            }
        }
        (*next).kernel_rsp
    }
}

/// Parada disponible para `waitpid`. Devuelve `(pid, status, es_parada)`:
///   * un hijo zombie (salida)  -> status = código de salida,  es_parada = false
///   * un proceso detenido      -> status = (señal << 8) | 0x7f, es_parada = true
///
/// Una parada se reporta si el llamador ES el trazador designado del proceso
/// (comportamiento de `ptrace`: el trazador siempre observa las paradas) o si
/// pidió explícitamente `WUNTRACED`.
pub fn find_waitable(
    parent_pid: u64, target_pid: i64, caller_pgid: u64, want_stops: bool,
) -> (bool, Option<(u64, i32, bool)>) {
    let ptab = PROCESS_TABLE.lock();
    find_waitable_guardado(&ptab, parent_pid, target_pid, caller_pgid, want_stops)
}

/// [FIX EXIT-DEADLOCK-2] Variante con la tabla YA tomada: `sys_waitpid` la usa
/// para re-escanear y bloquearse de forma atómica (sin la ventana de lost
/// wakeup entre el escaneo y el `Blocked`).
pub fn find_waitable_guardado(
    ptab: &ProcessTable,
    parent_pid: u64, target_pid: i64, caller_pgid: u64, want_stops: bool,
) -> (bool, Option<(u64, i32, bool)>) {
    let mut has_children = false;
    for p in ptab.processes.iter() {
        unsafe {
            let proc = &mut *(p.as_ptr() as *mut Process);
            if proc.state == ProcessState::Dead { continue; }
            let es_hijo = proc.ppid == parent_pid;
            let es_trazado_por_mi = proc.ptrace_traced && proc.ptrace_tracer == parent_pid;
            if !es_hijo && !es_trazado_por_mi { continue; }
            let matches = if target_pid == -1 {
                true
            } else if target_pid == 0 {
                proc.pgid == caller_pgid
            } else if target_pid < -1 {
                proc.pgid == (-target_pid) as u64
            } else {
                target_pid as u64 == proc.pid
            };
            if !matches { continue; }
            has_children = true;
            if proc.state == ProcessState::Zombie {
                return (true, Some((proc.pid, proc.wait_status(), false)));
            }
            if proc.state == ProcessState::Stopped && !proc.stop_reported
                && (want_stops || es_trazado_por_mi)
            {
                let sig = if proc.stop_signal == 0 { 5u8 } else { proc.stop_signal };
                proc.stop_reported = true;
                let status = ((sig as i32) << 8) | 0x7f;
                return (true, Some((proc.pid, status, true)));
            }
        }
    }
    (has_children, None)
}

/// Carácter de estado de un PID (diagnóstico).
pub fn get_state_char(pid: u64) -> char {
    let ptab = PROCESS_TABLE.lock();
    for p in &ptab.processes {
        unsafe {
            let proc = &*p.as_ptr();
            if proc.pid == pid {
                return match proc.state {
                    ProcessState::Dead => 'X',
                    ProcessState::Ready => 'R',
                    ProcessState::Running => 'A',
                    ProcessState::Blocked => 'B',
                    ProcessState::Zombie => 'Z',
                    ProcessState::Stopped => 'T',
                };
            }
        }
    }
    '?'
}

/// [CICLO v6.x] El trazador ha realizado al menos una operación real de
/// depuración sobre este proceso (no basta con `PTRACE_TRACEME`).
/// [T-159, RFC-0025] ¿El proceso `pid` es del grupo `tgid` o desciende de él?
/// Sube por `ppid` hasta encontrar un proceso del grupo (verdadero) o quedarse
/// sin padre (falso). Como `task_is_descendant` de Yama: cuenta la igualdad y
/// compara grupos, no hilos. El recorrido está acotado por el tamaño de la tabla.
pub fn desciende_de(pid: u64, tgid: u64) -> bool {
    let ptab = PROCESS_TABLE.lock();
    let buscar = |pid: u64| -> Option<(u64, u64)> {
        for p in &ptab.processes {
            let proc = unsafe { &*p.as_ptr() };
            if proc.pid == pid && proc.state != ProcessState::Dead {
                return Some((proc.tgid, proc.ppid));
            }
        }
        None
    };
    let mut actual = pid;
    for _ in 0..=MAX_PROCS {
        let Some((g, padre)) = buscar(actual) else { return false };
        if g == tgid { return true; }
        if padre == 0 || padre == actual { return false; }
        actual = padre;
    }
    false
}

pub fn mark_tracer_engaged(pid: u64) {
    let ptab = PROCESS_TABLE.lock();
    for p in &ptab.processes {
        unsafe {
            let proc = &mut *(p.as_ptr() as *mut Process);
            if proc.pid == pid && proc.state != ProcessState::Dead {
                proc.ptrace_engaged = true;
                return;
            }
        }
    }
}

/// [CICLO v6.x] Hay una sesión de depuración ACTIVA: el proceso se declaró
/// trazable, su trazador es otro proceso vivo y éste ya ha operado sobre él.
/// Sólo en ese caso el trap detiene al objetivo y se notifica por `waitpid`;
/// si el proceso únicamente verificó el ABI de `TRACEME`, conserva el
/// comportamiento normal (SIGTRAP entregado a su manejador).
// ═══════════════════════════════════════════════════════════════════════════
//  Condiciones de puntos de parada (breakpoints condicionales)
//
//  A diferencia de un `if` en el trazador (que obligaría a despertarlo en cada
//  paso), la condición se evalúa DENTRO del manejo del trap, con los registros
//  reales del frame, y el kernel decide: si no se cumple, reanuda al objetivo
//  sin notificar a nadie. Es la semántica de `break ... if <cond>` de un
//  depurador de verdad, y la única forma de que el coste no dependa del
//  trazador.
// ═══════════════════════════════════════════════════════════════════════════

pub const COND_OP_EQ: u8 = 0;
pub const COND_OP_NE: u8 = 1;
pub const COND_OP_LT: u8 = 2;
pub const COND_OP_LE: u8 = 3;
pub const COND_OP_GT: u8 = 4;
pub const COND_OP_GE: u8 = 5;

/// Índices de registro usados por las condiciones (deben coincidir con
/// `portix-rt::syscall`, que es quien los publica al usuario).
pub const COND_REG_RAX: u8 = 0;
pub const COND_REG_RBX: u8 = 1;
pub const COND_REG_RCX: u8 = 2;
pub const COND_REG_RDX: u8 = 3;
pub const COND_REG_RSI: u8 = 4;
pub const COND_REG_RDI: u8 = 5;
pub const COND_REG_RBP: u8 = 6;
pub const COND_REG_RSP: u8 = 7;
pub const COND_REG_R8: u8 = 8;
pub const COND_REG_RIP: u8 = 16;
pub const COND_REG_RFLAGS: u8 = 17;
/// Pseudo-registro `addr`: en un accceso vigilado resuelve a la dirección que
/// disparó el trap. No es un registro del procesador: es la dirección del
/// evento, y permite expresar rangos sobre lo que se está vigilando.
pub const COND_REG_ADDR: u8 = 18;

fn reg_de_condicion(reg: u8, f: &crate::arch::isr_handlers::CrashFrame, addr: u64) -> u64 {
    match reg {
        COND_REG_RAX => f.rax,
        COND_REG_RBX => f.rbx,
        COND_REG_RCX => f.rcx,
        COND_REG_RDX => f.rdx,
        COND_REG_RSI => f.rsi,
        COND_REG_RDI => f.rdi,
        COND_REG_RBP => f.rbp,
        COND_REG_RSP => f.rsp,
        8 => f.r8,
        9 => f.r9,
        10 => f.r10,
        11 => f.r11,
        12 => f.r12,
        13 => f.r13,
        14 => f.r14,
        15 => f.r15,
        COND_REG_RIP => f.rip,
        COND_REG_RFLAGS => f.rflags,
        COND_REG_ADDR => addr,
        _ => 0,
    }
}

/// Nombre simbólico del registro, para el relato del kernel.
pub fn cond_reg_name(reg: u8) -> &'static str {
    match reg {
        COND_REG_RAX => "rax", COND_REG_RBX => "rbx", COND_REG_RCX => "rcx",
        COND_REG_RDX => "rdx", COND_REG_RSI => "rsi", COND_REG_RDI => "rdi",
        COND_REG_RBP => "rbp", COND_REG_RSP => "rsp",
        8 => "r8", 9 => "r9", 10 => "r10", 11 => "r11",
        12 => "r12", 13 => "r13", 14 => "r14", 15 => "r15",
        COND_REG_RIP => "rip", COND_REG_RFLAGS => "rflags", COND_REG_ADDR => "addr",
        _ => "?",
    }
}

pub fn cond_op_name(op: u8) -> &'static str {
    match op {
        COND_OP_EQ => "==", COND_OP_NE => "!=", COND_OP_LT => "<",
        COND_OP_LE => "<=", COND_OP_GT => ">", COND_OP_GE => ">=",
        _ => "?",
    }
}

fn evaluar_op(op: u8, actual: u64, valor: u64) -> bool {
    match op {
        COND_OP_NE => actual != valor,
        COND_OP_LT => (actual as i64) < (valor as i64),
        COND_OP_LE => (actual as i64) <= (valor as i64),
        COND_OP_GT => (actual as i64) > (valor as i64),
        COND_OP_GE => (actual as i64) >= (valor as i64),
        _ => actual == valor,
    }
}

/// Define (o reemplaza) la condición de un punto de parada en una dirección.
pub fn set_bp_cond(pid: u64, addr: u64, reg: u8, op: u8, value: u64) -> i64 {
    set_bp_condn(pid, addr, 1, 0, &[(reg, op, value), (0, 0, 0), (0, 0, 0), (0, 0, 0)])
}

/// Define una condición de DOS cláusulas unidas por Y lógico: se cumple si se
/// cumplen ambas. Es la forma de expresar un rango (`reg >= A` y `reg < B`).
pub fn set_bp_cond2(
    pid: u64, addr: u64,
    reg: u8, op: u8, value: u64,
    reg2: u8, op2: u8, value2: u64,
) -> i64 {
    set_bp_condn(pid, addr, 2, 0, &[(reg, op, value), (reg2, op2, value2), (0, 0, 0), (0, 0, 0)])
}

/// Forma general del lenguaje de condiciones: hasta CUATRO comparaciones
/// (`n` cláusulas) repartidas en DOS grupos; las cláusulas de un mismo grupo se
/// unen por Y lógico y los grupos por O lógico. `g2` es el índice de la primera
/// cláusula del segundo grupo (0 = no hay segundo grupo).
///
/// Con esto se expresa sin operadores nuevos:
///   * un rango ................ `A <= x < B`        -> n=2, g2=0
///   * una disyunción .......... `x == A || x == B`  -> n=2, g2=1
///   * un rango con guarda ..... `A <= x < B && y != 0` -> n=3, g2=0
///   * rango o valor exacto .... `(A <= x < B) || x == C` -> n=3, g2=2
pub fn set_bp_condn(pid: u64, addr: u64, n: u8, g2: u8, cl: &[(u8, u8, u64); 4]) -> i64 {
    if addr == 0 { return -22; }
    let n = n.clamp(1, 4);
    let g2 = if g2 >= n { 0 } else { g2 };
    // [T-174] Camino de syscall: espera el cerrojo de la tabla, como
    // `clear_watchpoints` (T-167). Con `try_lock`, la tabla en manos de otra
    // CPU daba EAGAIN.
    let mut guard = PROCESS_TABLE.lock();
    for p in guard.processes.iter_mut() {
        unsafe {
            let pp = p.as_mut_ptr();
            if (*pp).pid != pid || (*pp).state == ProcessState::Dead { continue; }
            let usadas = ((*pp).bp_cond_count as usize).min(4);
            let mut slot = usadas;
            for i in 0..usadas {
                if (*pp).bp_cond_addr[i] == addr { slot = i; break; }
            }
            if slot >= 4 { return -28; } // -ENOSPC
            (*pp).bp_cond_addr[slot] = addr;
            (*pp).bp_cond_clauses[slot] = n;
            (*pp).bp_cond_g2[slot] = g2;
            for c in 0..4usize {
                let (r, o, v) = cl[c];
                (*pp).bp_cond_regs[slot][c] = r;
                (*pp).bp_cond_ops[slot][c] = o;
                (*pp).bp_cond_vals[slot][c] = v;
            }
            (*pp).bp_cond_hits[slot] = 0;
            (*pp).bp_cond_skips[slot] = 0;
            (*pp).bp_cond_ignore[slot] = 0;
            if slot == usadas {
                (*pp).bp_cond_count = (usadas + 1) as u8;
            }
            return slot as i64;
        }
    }
    -3 // -ESRCH
}

pub fn clear_bp_cond(pid: u64, addr: u64) -> i64 {
    // [T-174] Camino de syscall: espera el cerrojo de la tabla, como
    // `clear_watchpoints` (T-167). Con `try_lock`, la tabla en manos de otra
    // CPU daba EAGAIN.
    let mut guard = PROCESS_TABLE.lock();
    for p in guard.processes.iter_mut() {
        unsafe {
            let pp = p.as_mut_ptr();
            if (*pp).pid != pid || (*pp).state == ProcessState::Dead { continue; }
            let n = ((*pp).bp_cond_count as usize).min(4);
            for i in 0..n {
                if (*pp).bp_cond_addr[i] == addr {
                    // Compactación de la tabla de condiciones del proceso.
                    for j in i..n.saturating_sub(1) {
                        (*pp).bp_cond_addr[j] = (*pp).bp_cond_addr[j + 1];
                        (*pp).bp_cond_clauses[j] = (*pp).bp_cond_clauses[j + 1];
                        (*pp).bp_cond_g2[j] = (*pp).bp_cond_g2[j + 1];
                        (*pp).bp_cond_regs[j] = (*pp).bp_cond_regs[j + 1];
                        (*pp).bp_cond_ops[j] = (*pp).bp_cond_ops[j + 1];
                        (*pp).bp_cond_vals[j] = (*pp).bp_cond_vals[j + 1];
                        (*pp).bp_cond_hits[j] = (*pp).bp_cond_hits[j + 1];
                        (*pp).bp_cond_skips[j] = (*pp).bp_cond_skips[j + 1];
                        (*pp).bp_cond_ignore[j] = (*pp).bp_cond_ignore[j + 1];
                    }
                    (*pp).bp_cond_count = n.saturating_sub(1) as u8;
                    return 0;
                }
            }
            return -2; // -ENOENT
        }
    }
    -3
}

/// Define una condición de DOS cláusulas unidas por Y lógico: se cumple si se
/// cumplen ambas. Es la forma de expresar un rango (`reg >= A` y `reg < B`).
pub fn set_bp_cond_ignore(pid: u64, addr: u64, n: u32) -> i64 {
    // [T-174] Camino de syscall: espera el cerrojo de la tabla, como
    // `clear_watchpoints` (T-167). Con `try_lock`, la tabla en manos de otra
    // CPU daba EAGAIN.
    let mut guard = PROCESS_TABLE.lock();
    for p in guard.processes.iter_mut() {
        unsafe {
            let pp = p.as_mut_ptr();
            if (*pp).pid != pid || (*pp).state == ProcessState::Dead { continue; }
            let cnt = ((*pp).bp_cond_count as usize).min(4);
            for i in 0..cnt {
                if (*pp).bp_cond_addr[i] == addr {
                    (*pp).bp_cond_ignore[i] = n;
                    return i as i64;
                }
            }
            return -2; // -ENOENT
        }
    }
    -3
}

/// Contadores de una condición: (aciertos, saltos).
pub fn bp_cond_stats(pid: u64, addr: u64) -> Option<(u32, u32, u32, u8, u8, [(u8, u8, u64); 4])> {
    let guard = PROCESS_TABLE.lock();
    for p in &guard.processes {
        unsafe {
            let pp = &*p.as_ptr();
            if pp.pid != pid || pp.state == ProcessState::Dead { continue; }
            let n = (pp.bp_cond_count as usize).min(4);
            for i in 0..n {
                if pp.bp_cond_addr[i] == addr {
                    let mut cl = [(0u8, 0u8, 0u64); 4];
                    for c in 0..4usize {
                        cl[c] = (pp.bp_cond_regs[i][c], pp.bp_cond_ops[i][c], pp.bp_cond_vals[i][c]);
                    }
                    return Some((pp.bp_cond_hits[i], pp.bp_cond_skips[i], pp.bp_cond_ignore[i], pp.bp_cond_clauses[i], pp.bp_cond_g2[i], cl));
                }
            }
            return None;
        }
    }
    None
}
pub enum CondEval {
    /// No hay condición para esta dirección: el trap se trata como siempre.
    SinCondicion,
    /// Hay condición y se cumple: el trazador debe ser notificado.
    Verdadera,
    /// Hay condición y no se cumple: el kernel reanuda sin despertar a nadie.
    Falsa,
}

/// Evalúa, si existe, la condición asociada a la dirección `addr` (la del punto
/// de parada) contra los registros del frame que provocó el trap.
pub fn eval_bp_cond(pid: u64, addr: u64, f: &crate::arch::isr_handlers::CrashFrame) -> CondEval {
    let mut guard = match PROCESS_TABLE.try_lock() { Some(g) => g, None => return CondEval::SinCondicion };
    for p in guard.processes.iter_mut() {
        unsafe {
            let pp = p.as_mut_ptr();
            if (*pp).pid != pid || (*pp).state == ProcessState::Dead { continue; }
            let total = ((*pp).bp_cond_count as usize).min(4);
            for i in 0..total {
                if (*pp).bp_cond_addr[i] != addr { continue; }
                let n = ((*pp).bp_cond_clauses[i] as usize).clamp(1, 4);
                let g2 = ((*pp).bp_cond_g2[i] as usize).min(4);
                // Y lógico dentro de cada grupo; el resultado es la O de los grupos.
                let mut grupo1 = true;
                let mut grupo2 = g2 > 0;
                crate::drivers::serial::write_str("[BPCOND] PID=");
                crate::drivers::serial::write_usize(pid as usize);
                crate::drivers::serial::write_str(" addr=");
                crate::drivers::serial::write_hex(addr as usize);
                for c in 0..n {
                    let reg = (*pp).bp_cond_regs[i][c];
                    let op = (*pp).bp_cond_ops[i][c];
                    let valor = (*pp).bp_cond_vals[i][c];
                    let actual = reg_de_condicion(reg, f, addr);
                    let cumple = evaluar_op(op, actual, valor);
                    let en_g2 = g2 > 0 && c >= g2;
                    if en_g2 { grupo2 = grupo2 && cumple; } else { grupo1 = grupo1 && cumple; }
                    crate::drivers::serial::write_str(if c == 0 { " " } else if en_g2 && c == g2 { " || " } else { " && " });
                    crate::drivers::serial::write_str(cond_reg_name(reg));
                    crate::drivers::serial::write_str(cond_op_name(op));
                    crate::drivers::serial::write_hex(valor as usize);
                    crate::drivers::serial::write_str(" actual=");
                    crate::drivers::serial::write_hex(actual as usize);
                }
                let cumple = grupo1 || grupo2;
                if cumple {
                    (*pp).bp_cond_hits[i] = (*pp).bp_cond_hits[i].wrapping_add(1);
                    // `ignore N`: las N primeras evaluaciones verdaderas se
                    // consumen sin despertar al trazador.
                    if (*pp).bp_cond_ignore[i] > 0 {
                        (*pp).bp_cond_ignore[i] -= 1;
                        (*pp).bp_cond_skips[i] = (*pp).bp_cond_skips[i].wrapping_add(1);
                        crate::drivers::serial::write_str(" -> CIERTA (grupo1=");
                        crate::drivers::serial::write_str(if grupo1 { "1" } else { "0" });
                        crate::drivers::serial::write_str(" grupo2=");
                        crate::drivers::serial::write_str(if grupo2 { "1" } else { "0" });
                        crate::drivers::serial::write_str(") pero IGNORADA (ignore restante=");
                        crate::drivers::serial::write_usize((*pp).bp_cond_ignore[i] as usize);
                        crate::drivers::serial::write_str("): reanudado por el kernel\n");
                        return CondEval::Falsa;
                    }
                    crate::drivers::serial::write_str(" -> CIERTA (aciertos=");
                    crate::drivers::serial::write_usize((*pp).bp_cond_hits[i] as usize);
                    crate::drivers::serial::write_str("): parada notificada al trazador\n");
                    return CondEval::Verdadera;
                }
                (*pp).bp_cond_skips[i] = (*pp).bp_cond_skips[i].wrapping_add(1);
                crate::drivers::serial::write_str(" -> FALSA (saltos=");
                crate::drivers::serial::write_usize((*pp).bp_cond_skips[i] as usize);
                crate::drivers::serial::write_str("): reanudado por el kernel sin notificar\n");
                return CondEval::Falsa;
            }
            return CondEval::SinCondicion;
        }
    }
    CondEval::SinCondicion
}

pub fn bp_trap_addr(pid: u64, rip: u64, es_int3: bool, dr6: u64) -> u64 {
    if es_int3 {
        return rip.wrapping_sub(1);
    }
    if crate::arch::debug_regs::dr6_is_data_breakpoint(dr6) {
        if let Some(slot) = crate::arch::debug_regs::fired_slot(dr6) {
            let guard = PROCESS_TABLE.lock();
            for p in &guard.processes {
                unsafe {
                    let pp = &*p.as_ptr();
                    if pp.pid == pid && pp.state != ProcessState::Dead {
                        if slot < (pp.watch_count as usize).min(4) {
                            return pp.watch_addr[slot];
                        }
                        break;
                    }
                }
            }
        }
    }
    rip
}

/// ¿La ranura que disparó el trap es un punto de parada de ejecución?
pub fn bp_trap_es_ejecucion(pid: u64, dr6: u64) -> bool {
    let Some(slot) = crate::arch::debug_regs::fired_slot(dr6) else { return false };
    let guard = PROCESS_TABLE.lock();
    for p in &guard.processes {
        unsafe {
            let pp = &*p.as_ptr();
            if pp.pid == pid && pp.state != ProcessState::Dead {
                return crate::arch::debug_regs::slot_is_exec(pp, slot);
            }
        }
    }
    false
}

/// Marca que la ranura `slot` debe volver a armarse en el próximo trap (tras
/// ejecutar UNA instrucción con el punto de parada de ejecución desactivado).
/// [FRENTE C] Guarda el DR6 de la parada en curso para que el trazador pueda
/// consultarlo (`PTRACE_GETTRAPINFO`).
pub fn anotar_dr6(pid: u64, dr6: u64) {
    let guard = PROCESS_TABLE.lock();
    for p in &guard.processes {
        unsafe {
            let pp = p.as_ptr() as *mut Process;
            if (*pp).pid == pid && (*pp).state != ProcessState::Dead {
                (*pp).stop_dr6 = dr6;
                return;
            }
        }
    }
}

/// [FRENTE C] Información de la última parada: (DR6, ranura que disparó o 0xFF,
/// dirección vigilada por esa ranura, código de longitud, RIP de la parada).
pub fn trap_info(pid: u64) -> Option<(u64, u8, u64, u8, u64)> {
    let guard = PROCESS_TABLE.lock();
    for p in &guard.processes {
        unsafe {
            let pp = &*p.as_ptr();
            if pp.pid == pid && pp.state != ProcessState::Dead {
                let dr6 = pp.stop_dr6;
                let n = (pp.watch_count as usize).min(4);
                let (slot, addr, len) = match crate::arch::debug_regs::fired_slot(dr6) {
                    Some(sl) if sl < n => (sl as u8, pp.watch_addr[sl], pp.watch_len[sl]),
                    _ => (0xFF, 0, 0),
                };
                return Some((dr6, slot, addr, len, pp.stop_addr));
            }
        }
    }
    None
}

pub fn marcar_rearmado(pid: u64, slot: usize) {
    let mut guard = match PROCESS_TABLE.try_lock() { Some(g) => g, None => return };
    for p in guard.processes.iter_mut() {
        unsafe {
            let pp = p.as_mut_ptr();
            if (*pp).pid == pid && (*pp).state != ProcessState::Dead {
                (*pp).bp_cond_rearm = slot as u8;
                return;
            }
        }
    }
}

/// Si hay un re-armado pendiente: devuelve la ranura, la re-arma y limpia el
/// estado. El trap que lo provoca (el paso de una instrucción) se consume.
pub fn tomar_rearmado(pid: u64) -> Option<usize> {
    let mut guard = match PROCESS_TABLE.try_lock() { Some(g) => g, None => return None };
    for p in guard.processes.iter_mut() {
        unsafe {
            let pp = p.as_mut_ptr();
            if (*pp).pid == pid && (*pp).state != ProcessState::Dead {
                let slot = (*pp).bp_cond_rearm;
                if slot == 0xFF {
                    return None;
                }
                (*pp).bp_cond_rearm = 0xFF;
                crate::arch::debug_regs::apply_for(&*pp);
                return Some(slot as usize);
            }
        }
    }
    None
}

pub fn is_process_actively_traced(pid: u64) -> bool {
    let ptab = PROCESS_TABLE.lock();
    for p in &ptab.processes {
        unsafe {
            let proc = &*p.as_ptr();
            if proc.pid == pid && proc.state != ProcessState::Dead {
                return proc.ptrace_traced
                    && proc.ptrace_tracer != 0
                    && proc.ptrace_tracer != pid
                    && proc.ptrace_engaged;
            }
        }
    }
    false
}

/// [CICLO v6.x] El proceso pidió el paso a paso PARA SÍ MISMO
/// (`ptrace(PTRACE_SINGLESTEP, propio_pid)`): es una auto-observación, así que
/// el trap resultante se consume en el kernel y la ejecución continúa, en
/// lugar de matar al proceso con un SIGTRAP que nadie pidió. Si además existe
/// un trazador externo activo, la parada se le entrega a él
/// (`is_process_actively_traced` tiene prioridad).
pub fn consume_self_singlestep(pid: u64) -> bool {
    let mut ptab = PROCESS_TABLE.lock();
    for p in ptab.processes.iter_mut() {
        unsafe {
            let proc = &mut *p.as_mut_ptr();
            if proc.pid == pid && proc.state != ProcessState::Dead && proc.ptrace_singlestep {
                proc.ptrace_singlestep = false;
                proc.stop_reported = true;
                return true;
            }
        }
    }
    false
}

pub fn is_process_traced(pid: u64) -> bool {
    let ptab = PROCESS_TABLE.lock();
    for p in &ptab.processes {
        unsafe {
            let proc = &*p.as_ptr();
            if proc.pid == pid && proc.state != ProcessState::Dead {
                return proc.ptrace_traced;
            }
        }
    }
    false
}

pub fn current_uid() -> u32 {
    let guard = PROCESS_TABLE.lock();
    guard.current_process_ref().map(|p| p.uid).unwrap_or(0)
}

pub fn current_gid() -> u32 {
    let guard = PROCESS_TABLE.lock();
    guard.current_process_ref().map(|p| p.gid).unwrap_or(0)
}

pub fn current_euid() -> u32 {
    let guard = PROCESS_TABLE.lock();
    guard.current_process_ref().map(|p| p.euid).unwrap_or(0)
}

pub fn current_egid() -> u32 {
    let guard = PROCESS_TABLE.lock();
    guard.current_process_ref().map(|p| p.egid).unwrap_or(0)
}

/// [2.1.1] uid con el que se comprueban los permisos de ficheros (fsuid):
/// el efectivo salvo que setfsuid lo haya cambiado.
pub fn current_fsuid() -> u32 {
    let guard = PROCESS_TABLE.lock();
    guard.current_process_ref()
        .map(|p| if p.fsuid_desvio == 0 { p.euid } else { (p.fsuid_desvio - 1) as u32 })
        .unwrap_or(0)
}

/// [T-172] ¿Pertenece el proceso actual al grupo `gid`? Su fsgid o uno de
/// sus grupos suplementarios, como `in_group_p` de Linux.
pub fn en_grupo_actual(gid: u32) -> bool {
    let guard = PROCESS_TABLE.lock();
    guard.current_process_ref()
        .map(|p| {
            let fsgid = if p.fsgid_desvio == 0 { p.egid } else { (p.fsgid_desvio - 1) as u32 };
            fsgid == gid || p.groups[..p.ngroups.min(16)].contains(&gid)
        })
        .unwrap_or(false)
}

/// [T-187] Credenciales con las que `access` mira los permisos, como
/// `do_faccessat` de Linux: el uid y el gid REALES, o con AT_EACCESS los de
/// ficheros (fsuid y fsgid); los grupos suplementarios cuentan en los dos.
/// Devuelve (uid, gid, grupos, cuántos grupos).
pub fn credenciales_acceso(efectivas: bool) -> (u32, u32, [u32; 16], usize) {
    let guard = PROCESS_TABLE.lock();
    guard.current_process_ref()
        .map(|p| {
            let (u, g) = if efectivas {
                (if p.fsuid_desvio == 0 { p.euid } else { (p.fsuid_desvio - 1) as u32 },
                 if p.fsgid_desvio == 0 { p.egid } else { (p.fsgid_desvio - 1) as u32 })
            } else {
                (p.uid, p.gid)
            };
            (u, g, p.groups, p.ngroups.min(16))
        })
        .unwrap_or((0, 0, [0; 16], 0))
}

pub fn current_fsgid() -> u32 {
    let guard = PROCESS_TABLE.lock();
    guard.current_process_ref()
        .map(|p| if p.fsgid_desvio == 0 { p.egid } else { (p.fsgid_desvio - 1) as u32 })
        .unwrap_or(0)
}

/// setfsuid(2) con la semántica de Linux: devuelve SIEMPRE el fsuid anterior
/// y sólo lo cambia si el proceso es privilegiado (euid 0) o el valor pedido
/// es uno de sus uid real, efectivo, guardado o el fsuid actual. Antes
/// cambiaba el uid real sin comprobar nada: cualquier proceso se hacía root.
pub fn setfsuid(nuevo: u32) -> u32 {
    let guard = PROCESS_TABLE.lock();
    let Some(p) = guard.current_process_ref() else { return u32::MAX };
    let actual = if p.fsuid_desvio == 0 { p.euid } else { (p.fsuid_desvio - 1) as u32 };
    if nuevo != u32::MAX
        && (p.euid == 0 || nuevo == p.uid || nuevo == p.euid || nuevo == p.suid || nuevo == actual)
    {
        p.fsuid_desvio = if nuevo == p.euid { 0 } else { nuevo as u64 + 1 };
    }
    actual
}

pub fn setfsgid(nuevo: u32) -> u32 {
    let guard = PROCESS_TABLE.lock();
    let Some(p) = guard.current_process_ref() else { return u32::MAX };
    let actual = if p.fsgid_desvio == 0 { p.egid } else { (p.fsgid_desvio - 1) as u32 };
    if nuevo != u32::MAX
        && (p.euid == 0 || nuevo == p.gid || nuevo == p.egid || nuevo == p.sgid || nuevo == actual)
    {
        p.fsgid_desvio = if nuevo == p.egid { 0 } else { nuevo as u64 + 1 };
    }
    actual
}

pub fn set_current_uid(uid: u32) -> bool {
    let guard = PROCESS_TABLE.lock();
    if let Some(p) = guard.current_process_ref() {
        // [T-164, RFC-0025] Como Linux (__sys_setuid): con euid 0 (CAP_SETUID)
        // cambian el real, el efectivo y el guardado, así que root no puede
        // volver; sin él, solo al uid real o al guardado, y solo el efectivo.
        // Antes root dejaba el guardado en 0 y sin root no se aceptaba.
        if p.euid == 0 {
            p.uid = uid;
            p.euid = uid;
            p.suid = uid;
            p.fsuid_desvio = 0; // Linux: fsuid = euid tras cualquier cambio de credenciales
            return true;
        }
        if p.uid == uid || p.suid == uid {
            p.euid = uid;
            p.fsuid_desvio = 0;
            return true;
        }
    }
    false
}

pub fn set_current_gid(gid: u32) -> bool {
    let guard = PROCESS_TABLE.lock();
    if let Some(p) = guard.current_process_ref() {
        // [T-163, RFC-0025] Como Linux (__sys_setgid): el privilegio es el euid
        // 0 (CAP_SETGID), no el egid 0, y cambia los tres gid; sin él, solo al
        // gid real o al guardado, y solo cambia el efectivo.
        if p.euid == 0 {
            p.gid = gid;
            p.egid = gid;
            p.sgid = gid;
            p.fsgid_desvio = 0;
            return true;
        }
        if p.gid == gid || p.sgid == gid {
            p.egid = gid;
            p.fsgid_desvio = 0;
            return true;
        }
    }
    false
}

pub fn set_current_euid(euid: u32) -> bool {
    let guard = PROCESS_TABLE.lock();
    if let Some(p) = guard.current_process_ref() {
        // [T-164, RFC-0025] Como Linux (seteuid = setresuid(-1, e, -1)): sin
        // root, el real, el efectivo o el guardado; y el fsuid vuelve a seguir
        // al efectivo. Antes no se aceptaba el guardado ni se reiniciaba el fsuid.
        if p.euid == 0 || p.uid == euid || p.euid == euid || p.suid == euid {
            p.euid = euid;
            p.fsuid_desvio = 0;
            return true;
        }
    }
    false
}

pub fn set_current_egid(egid: u32) -> bool {
    let guard = PROCESS_TABLE.lock();
    if let Some(p) = guard.current_process_ref() {
        // [T-164, RFC-0025] Como Linux (setegid = setresgid(-1, e, -1)): sin
        // root, el gid real, el efectivo o el guardado; el fsgid sigue al egid.
        if p.euid == 0 || p.gid == egid || p.egid == egid || p.sgid == egid {
            p.egid = egid;
            p.fsgid_desvio = 0;
            return true;
        }
    }
    false
}

pub fn current_pgid() -> u64 {
    let guard = PROCESS_TABLE.lock();
    guard.current_process_ref().map(|p| p.pgid).unwrap_or(0)
}

pub fn current_sid() -> u64 {
    let guard = PROCESS_TABLE.lock();
    guard.current_process_ref().map(|p| p.sid).unwrap_or(0)
}

pub fn current_umask() -> u32 {
    let guard = PROCESS_TABLE.lock();
    guard.current_process_ref().map(|p| p.umask).unwrap_or(0o022)
}

pub fn set_current_umask(mask: u32) -> u32 {
    let guard = PROCESS_TABLE.lock();
    if let Some(p) = guard.current_process_ref() {
        let old = p.umask;
        p.umask = mask & 0o777;
        old
    } else {
        0o022
    }
}

pub fn get_pgid(pid: u64) -> Option<u64> {
    let guard = PROCESS_TABLE.lock();
    if pid == 0 {
        return guard.current_process_ref().map(|p| p.pgid);
    }
    for p in &guard.processes {
        unsafe {
            let proc = p.as_ptr() as *const Process;
            if (*proc).pid == pid && (*proc).state != ProcessState::Dead {
                return Some((*proc).pgid);
            }
        }
    }
    None
}

pub fn set_pgid(pid: u64, mut pgid: u64) -> Result<(), i32> {
    let guard = PROCESS_TABLE.lock();
    let cur_pid = guard.current_process_ref().map(|p| p.pid).ok_or(-3)?;
    let cur_sid = guard.current_process_ref().map(|p| p.sid).ok_or(-3)?;
    let target_pid = if pid == 0 { cur_pid } else { pid };

    let mut target_ptr: *mut Process = core::ptr::null_mut();
    for p in &guard.processes {
        unsafe {
            let proc = p.as_ptr() as *mut Process;
            if (*proc).pid == target_pid && (*proc).state != ProcessState::Dead {
                target_ptr = proc;
                break;
            }
        }
    }
    if target_ptr.is_null() {
        return Err(-3); // -ESRCH
    }

    unsafe {
        if (*target_ptr).pid != cur_pid && (*target_ptr).ppid != cur_pid {
            return Err(-3); // -ESRCH
        }
        if (*target_ptr).sid == (*target_ptr).pid && (*target_ptr).pid != cur_pid {
            return Err(-1); // -EPERM
        }
        if (*target_ptr).sid != cur_sid {
            return Err(-1); // -EPERM
        }
        if pgid == 0 {
            pgid = target_pid;
        }
        let mut group_found = false;
        for p in &guard.processes {
            let proc = p.as_ptr() as *const Process;
            if (*proc).pgid == pgid && (*proc).state != ProcessState::Dead {
                if (*proc).sid != cur_sid {
                    return Err(-1); // -EPERM
                }
                group_found = true;
                break;
            }
        }
        if pgid != target_pid && !group_found {
            return Err(-1); // -EPERM
        }
        (*target_ptr).pgid = pgid;
    }
    Ok(())
}

pub fn setsid() -> Result<u64, i32> {
    let guard = PROCESS_TABLE.lock();
    let cur = guard.current_process_ref().ok_or(-3)?;
    if cur.pgid == cur.pid {
        return Err(-1); // -EPERM
    }
    cur.sid = cur.pid;
    cur.pgid = cur.pid;
    cur.ctty = 0; // una sesión nueva comienza sin terminal de control
    Ok(cur.sid)
}

pub fn getsid(pid: u64) -> Option<u64> {
    let guard = PROCESS_TABLE.lock();
    if pid == 0 {
        return guard.current_process_ref().map(|p| p.sid);
    }
    for p in &guard.processes {
        unsafe {
            let proc = p.as_ptr() as *const Process;
            if (*proc).pid == pid && (*proc).state != ProcessState::Dead {
                return Some((*proc).sid);
            }
        }
    }
    None
}

/// [T-172] Número de recursos (RLIM_NLIMITS de Linux x86_64).
pub const RLIM_NLIMITS: i32 = 16;

/// [b191 / T-011] Valores iniciales VERDADEROS: la pila de usuario crece hasta
/// 8 MiB (T-004); el núcleo no impone límite de datos ni de espacio de
/// direcciones (RLIM_INFINITY). Antes RLIMIT_AS decía 64 MiB y el JVM recortaba
/// su montículo a esa cifra.
fn rlimite_inicial(resource: i32) -> (u64, u64) {
    match resource {
        3 => (8 * 1024 * 1024, 8 * 1024 * 1024),         // RLIMIT_STACK
        2 | 9 => (u64::MAX, u64::MAX),                   // RLIMIT_DATA / RLIMIT_AS
        6 => (MAX_PROCS as u64, MAX_PROCS as u64),       // RLIMIT_NPROC: ranuras reales
        0 | 1 => (u64::MAX, u64::MAX),                   // RLIMIT_CPU / RLIMIT_FSIZE
        4 => (0, u64::MAX),                              // RLIMIT_CORE
        _ => (1024 * 1024, 1024 * 1024),
    }
}

fn rlimite_de(p: &Process, resource: i32) -> (u64, u64) {
    if resource == 7 { return (p.rlimit_nofile, p.rlimit_nofile_max); } // RLIMIT_NOFILE
    if p.rlim_fijados & (1 << resource) != 0 {
        let v = p.rlim[resource as usize];
        (v[0], v[1])
    } else {
        rlimite_inicial(resource)
    }
}

pub fn getrlimit(resource: i32) -> Result<(u64, u64), i32> {
    rlimite_de_pid(0, resource)
}

/// [T-172] Límite `resource` del proceso `pid` (0 = el actual). Los permisos
/// los mira quien llama (`prlimit64`).
pub fn rlimite_de_pid(pid: u64, resource: i32) -> Result<(u64, u64), i32> {
    if !(0..RLIM_NLIMITS).contains(&resource) { return Err(-22); } // -EINVAL
    let guard = PROCESS_TABLE.lock();
    let p = if pid == 0 { guard.current_process_ref() } else { guard.process_by_pid_ref(pid) };
    let p = p.filter(|p| p.state != ProcessState::Dead).ok_or(-3)?; // -ESRCH
    Ok(rlimite_de(p, resource))
}

pub fn setrlimit(resource: i32, soft: u64, hard: u64) -> Result<(), i32> {
    fijar_rlimite(0, resource, soft, hard).map(|_| ())
}

/// [T-172] setrlimit/prlimit64 con la regla de `do_prlimit` de Linux: blando
/// mayor que duro, EINVAL; subir el duro por encima del actual exige
/// CAP_SYS_RESOURCE (euid 0 de quien llama), si no EPERM; bajarlo o mover el
/// blando por debajo del duro lo puede cualquiera. Los límites son del proceso
/// entero (todos sus hilos), como el `signal_struct` de Linux, y se heredan en
/// fork. Devuelve el límite anterior. Antes solo NOFILE se guardaba; el resto
/// devolvía 0 sin efecto. NOFILE sigue sin poder pasar de MAX_FDS (EINVAL).
pub fn fijar_rlimite(pid: u64, resource: i32, soft: u64, hard: u64) -> Result<(u64, u64), i32> {
    if !(0..RLIM_NLIMITS).contains(&resource) { return Err(-22); } // -EINVAL
    if soft > hard {
        return Err(-22); // -EINVAL
    }
    if resource == 7 && hard > MAX_FDS as u64 {
        return Err(-22); // -EINVAL
    }
    let guard = PROCESS_TABLE.lock();
    let privilegiado = guard.current_process_ref().map(|c| c.euid == 0).unwrap_or(false);
    let objetivo = if pid == 0 { guard.current_process_ref() } else { guard.process_by_pid_ref(pid) };
    let objetivo = objetivo.filter(|p| p.state != ProcessState::Dead).ok_or(-3)?; // -ESRCH
    let viejo = rlimite_de(objetivo, resource);
    if hard > viejo.1 && !privilegiado {
        return Err(-1); // -EPERM
    }
    let (tgid, yo) = (objetivo.tgid, objetivo as *const Process);
    for q in &guard.processes {
        unsafe {
            let q = &mut *(q.as_ptr() as *mut Process);
            // tgid 0 (sin grupo): solo el propio objetivo.
            let del_grupo = core::ptr::eq(q, yo) || (tgid != 0 && q.tgid == tgid);
            if !del_grupo || q.state == ProcessState::Dead { continue; }
            if resource == 7 {
                q.rlimit_nofile = soft;
                q.rlimit_nofile_max = hard;
            } else {
                q.rlim[resource as usize] = [soft, hard];
                q.rlim_fijados |= 1 << resource;
            }
        }
    }
    Ok(viejo)
}

pub fn get_times(tms: &mut Tms) -> Result<u64, i32> {
    // [2.2.0] times() es del proceso entero (todos sus hilos), como en Linux.
    let tg = tgid_actual();
    if tg == 0 { return Err(-3); }
    let u = uso_grupo(tg).ok_or(-3)?;
    tms.tms_utime = u.utime as i64;
    tms.tms_stime = u.stime as i64;
    tms.tms_cutime = u.cutime as i64;
    tms.tms_cstime = u.cstime as i64;
    Ok(crate::time::pit::ticks())
}

pub fn getgroups(size: usize, list: &mut [u32]) -> Result<usize, i32> {
    let guard = PROCESS_TABLE.lock();
    let cur = guard.current_process_ref().ok_or(-3)?;
    if size == 0 {
        return Ok(cur.ngroups);
    }
    if size < cur.ngroups {
        return Err(-22); // -EINVAL
    }
    list[..cur.ngroups].copy_from_slice(&cur.groups[..cur.ngroups]);
    Ok(cur.ngroups)
}

pub fn setgroups(groups: &[u32]) -> Result<(), i32> {
    if groups.len() > 16 {
        return Err(-22); // -EINVAL
    }
    let guard = PROCESS_TABLE.lock();
    let cur = guard.current_process_ref().ok_or(-3)?;
    if cur.euid != 0 {
        return Err(-1); // -EPERM
    }
    cur.groups[..groups.len()].copy_from_slice(groups);
    cur.ngroups = groups.len();
    Ok(())
}

pub fn getresuid() -> Option<(u32, u32, u32)> {
    let guard = PROCESS_TABLE.lock();
    guard.current_process_ref().map(|p| (p.uid, p.euid, p.suid))
}

pub fn setresuid(ruid: u32, euid: u32, suid: u32) -> Result<(), i32> {
    let guard = PROCESS_TABLE.lock();
    let cur = guard.current_process_ref().ok_or(-3)?;
    if cur.euid != 0 {
        if ruid != 0xFFFFFFFF && ruid != cur.uid && ruid != cur.euid && ruid != cur.suid {
            return Err(-1); // -EPERM
        }
        if euid != 0xFFFFFFFF && euid != cur.uid && euid != cur.euid && euid != cur.suid {
            return Err(-1); // -EPERM
        }
        if suid != 0xFFFFFFFF && suid != cur.uid && suid != cur.euid && suid != cur.suid {
            return Err(-1); // -EPERM
        }
    }
    if ruid != 0xFFFFFFFF { cur.uid = ruid; }
    if euid != 0xFFFFFFFF { cur.euid = euid; }
    if suid != 0xFFFFFFFF { cur.suid = suid; }
    cur.fsuid_desvio = 0;
    Ok(())
}

pub fn getresgid() -> Option<(u32, u32, u32)> {
    let guard = PROCESS_TABLE.lock();
    guard.current_process_ref().map(|p| (p.gid, p.egid, p.sgid))
}

pub fn setresgid(rgid: u32, egid: u32, sgid: u32) -> Result<(), i32> {
    let guard = PROCESS_TABLE.lock();
    let cur = guard.current_process_ref().ok_or(-3)?;
    if cur.euid != 0 {
        if rgid != 0xFFFFFFFF && rgid != cur.gid && rgid != cur.egid && rgid != cur.sgid {
            return Err(-1); // -EPERM
        }
        if egid != 0xFFFFFFFF && egid != cur.gid && egid != cur.egid && egid != cur.sgid {
            return Err(-1); // -EPERM
        }
        if sgid != 0xFFFFFFFF && sgid != cur.gid && sgid != cur.egid && sgid != cur.sgid {
            return Err(-1); // -EPERM
        }
    }
    if rgid != 0xFFFFFFFF { cur.gid = rgid; }
    if egid != 0xFFFFFFFF { cur.egid = egid; }
    if sgid != 0xFFFFFFFF { cur.sgid = sgid; }
    cur.fsgid_desvio = 0;
    Ok(())
}

pub fn process_by_pid(pid: u64) -> Option<&'static mut Process> {
    PROCESS_TABLE.lock().process_by_pid_ref(pid)
}

/// [T-191] Blocked → Ready sin esperar por la tabla de procesos (para la IRQ y
/// el tick): None si la tabla está ocupada; Some(true) si lo despertó.
pub fn despertar_bloqueado_sin_espera(pid: u64) -> Option<bool> {
    let g = PROCESS_TABLE.try_lock()?;
    let Some(p) = g.process_by_pid_ref(pid) else { return Some(false) };
    if p.state != ProcessState::Blocked { return Some(false); }
    p.state = ProcessState::Ready;
    p.sleep_until = 0;
    Some(true)
}

pub fn process_create(entry: u64, name: &str) -> Option<u64> {
    let cr3 = paging::new_address_space()?;
    process_create_into(cr3, entry, name)
}

pub fn process_create_into(cr3: u64, entry: u64, name: &str) -> Option<u64> {
    process_create_into_args(cr3, entry, name, name)
}

pub fn process_create_into_args(cr3: u64, entry: u64, name: &str, cmdline: &str) -> Option<u64> {
    process_create_into_args_auxv(cr3, entry, name, cmdline, None)
}

pub fn process_create_into_args_auxv(
    cr3: u64,
    entry: u64,
    name: &str,
    cmdline: &str,
    aux_info: Option<AuxvInfo>,
) -> Option<u64> {
    if entry as usize >= USER_STACK_TOP { return None; }
    let (slot, pid) = alloc_slot_and_pid()?;

    // [T-251] Pila de núcleo con página de guarda (process/kernel_stack.rs).
    let kernel_stack = kernel_stack::allocate()?;
    let ks_base = kernel_stack.base;
    let ks_top = kernel_stack.top;

    // [Fase B.4] pila de usuario: marcos físicos contiguos del asignador de marcos
    let us_base = paging::asignar_marcos_usuario_contiguos(USER_STACK_SIZE / PAGE_SIZE)?;

    let us_vaddr = USER_STACK_TOP - USER_STACK_SIZE;
    for i in 0..(USER_STACK_SIZE / PAGE_SIZE) {
        paging::map_page_user(cr3, us_vaddr + i * PAGE_SIZE, us_base + i * PAGE_SIZE).ok()?;
    }

    // Set up initial user stack with argc, argv, envp, and auxv conforming to AMD64 ABI
    let us_top_phys = us_base + USER_STACK_SIZE;
    let (user_rsp_va, proc) = unsafe {
        let mut sp = us_top_phys;

        let tokens: alloc::vec::Vec<&str> = cmdline.split_whitespace().collect();
        let final_tokens = if tokens.is_empty() {
            alloc::vec![name]
        } else {
            tokens
        };

        let mut arg_vaddrs: alloc::vec::Vec<u64> = alloc::vec::Vec::new();
        for tok in &final_tokens {
            let bytes = tok.as_bytes();
            sp -= bytes.len() + 1;
            core::ptr::copy_nonoverlapping(bytes.as_ptr(), sp as *mut u8, bytes.len());
            *((sp + bytes.len()) as *mut u8) = 0;
            let va = (us_vaddr + (sp - us_base)) as u64;
            arg_vaddrs.push(va);
        }

        // [CICLO 47-b] Entorno de arranque REAL para los procesos creados por el
        // nucleo (consola de rescate / init): equivale a lo que `login` exporta
        // en un Unix. Los hijos lo heredan y modifican via execve(envp).
        // [D-BUS] La direccion del bus de sesion viaja en el entorno REAL del
        // arranque y no en una variable global del nucleo: asi `run` la hereda
        // igual que PATH, y quien la necesite (GTK, libdbus) la lee de envp sin
        // que el kernel tenga que saber nada del protocolo. `portix-bus` escucha
        // en esta misma ruta por defecto, de modo que arranca el bus y la
        // variable ya apunta a el.
        const ENTORNO_ARRANQUE: [&str; 7] = [
            "PATH=/bin:/usr/bin", "HOME=/root", "USER=root",
            "SHELL=/bin/sh", "TERM=xterm-256color", "OS=Portix",
            "DBUS_SESSION_BUS_ADDRESS=unix:path=/tmp/dbus-0",
        ];
        let mut env_vaddrs: alloc::vec::Vec<u64> = alloc::vec::Vec::new();
        for kv in ENTORNO_ARRANQUE.iter() {
            let bytes = kv.as_bytes();
            sp -= bytes.len() + 1;
            core::ptr::copy_nonoverlapping(bytes.as_ptr(), sp as *mut u8, bytes.len());
            *((sp + bytes.len()) as *mut u8) = 0;
            env_vaddrs.push((us_vaddr + (sp - us_base)) as u64);
        }

        // Push 16 pseudo-random bytes for AT_RANDOM
        sp -= 16;
        let random_va = (us_vaddr + (sp - us_base)) as u64;
        let rand_slice = core::slice::from_raw_parts_mut(sp as *mut u8, 16);
        for (i, b) in rand_slice.iter_mut().enumerate() {
            *b = (pid as u8).wrapping_mul(37).wrapping_add(i as u8).wrapping_mul(73) ^ 0xA5;
        }

        // [T-004] Base alineada a 16 (ABI AMD64: RSP % 16 == 0 en _start); la
        // paridad de palabras de abajo sólo lo garantiza partiendo de 16.
        sp &= !15;

        let ai = aux_info.unwrap_or(AuxvInfo {
            phdr: 0x0040_0040,
            phent: 56,
            phnum: 1,
            base: 0,
            entry,
            execfn: arg_vaddrs.first().copied().unwrap_or(0),
        });

        // Auxiliary Vector (type, value) pairs
        let auxv_pairs: [(u64, u64); 16] = [
            (AT_NULL, 0),
            (AT_SYSINFO_EHDR, crate::time::vdso::auxv_value()),
            (AT_EXECFN, arg_vaddrs.first().copied().unwrap_or(ai.execfn)),
            (AT_RANDOM, random_va),
            (AT_SECURE, 0),
            (AT_CLKTCK, 100),
            (AT_EGID, 1000),
            (AT_GID, 1000),
            (AT_EUID, 1000),
            (AT_UID, 1000),
            (AT_ENTRY, ai.entry),
            (AT_FLAGS, 0),
            (AT_BASE, ai.base),
            (AT_PAGESZ, 4096),
            (AT_PHNUM, ai.phnum),
            (AT_PHENT, ai.phent),
        ];
        let auxv_hdr = (AT_PHDR, ai.phdr);

        // Ensure 16-byte alignment at _start
        // Total words pushed:
        // argc (1) + argv (final_tokens.len()) + argv_null (1) + envp_null (1) + auxv (34) = 37 + N
        let total_words = 1 + final_tokens.len() + 1 + env_vaddrs.len() + 1 + (auxv_pairs.len() + 1) * 2;
        if total_words % 2 != 0 {
            sp -= 8;
            *(sp as *mut u64) = 0;
        }

        // Push auxv in reverse
        for &(tag, val) in auxv_pairs.iter() {
            sp -= 8;
            *(sp as *mut u64) = val;
            sp -= 8;
            *(sp as *mut u64) = tag;
        }
        sp -= 8;
        *(sp as *mut u64) = auxv_hdr.1;
        sp -= 8;
        *(sp as *mut u64) = auxv_hdr.0;

        // Push envp (NULL + punteros en orden inverso)
        sp -= 8;
        *(sp as *mut u64) = 0;
        for va in env_vaddrs.iter().rev() {
            sp -= 8;
            *(sp as *mut u64) = *va;
        }

        // Push argv NULL terminator
        sp -= 8;
        *(sp as *mut u64) = 0;

        // Push argv pointers in reverse order
        for va in arg_vaddrs.iter().rev() {
            sp -= 8;
            *(sp as *mut u64) = *va;
        }

        // Push argc
        sp -= 8;
        *(sp as *mut u64) = final_tokens.len() as u64;

        let rsp = us_vaddr + (sp - us_base);
        let mut guard = PROCESS_TABLE.lock();
        let p = &mut *guard.processes[slot].as_mut_ptr();
        (rsp, &mut *(p as *mut Process))
    };
    let name_len = name.len().min(31);
    proc.name[..name_len].copy_from_slice(&name.as_bytes()[..name_len]);
    proc.name_len = name_len;
    proc.set_exe_path(name);
    proc.fpu_lista = false; // ranura reutilizada: estado FPU inicial
    proc.pid = pid;
    proc.state = ProcessState::Ready;
    proc.cr3 = cr3;
    proc.cr3_compartido = 0;
    proc.kernel_stack_base = ks_base;
    proc.kernel_stack_top = ks_top;
    proc.kernel_rsp = 0;
    proc.user_stack_phys = us_base;
    proc.user_rsp = user_rsp_va as u64;
    proc.user_rip = entry;
    proc.exit_code = 0;
    proc.term_signal = 0;
    proc.ticks_used = 0;
    proc.sleep_until = 0;
    proc.ring3_ret_rsp = 0;
    proc.ring3_ret_addr = 0;
    const NONE: Option<FdEntry> = None;
    proc.fds = [NONE; MAX_FDS];
    proc.fds[0] = Some(FdEntry::new(FdType::Stdin));
    proc.fds[1] = Some(FdEntry::new(FdType::Stdout));
    proc.fds[2] = Some(FdEntry::new(FdType::Stderr));
    proc.program_break = PROGRAM_BREAK_BASE;
    proc.program_break_end = PROGRAM_BREAK_BASE;
    proc.mmap_base = MMAP_BASE;
    proc.image_end = 0;
    crate::system::devsuite::reset_process(pid);
    proc.registered_ports = [0u16; 16];
    proc.registered_port_count = 0;
    proc.ppid = 0;
    proc.pgid = pid;
    proc.sid = pid;
    proc.ctty = 0;
    proc.umask = 0o022;
    proc.sig_actions = [0usize; 65];
    proc.sig_flags = [0u32; 65];
    proc.sig_masks = [0u64; 65];
    proc.sig_restorers = [0usize; 65];
    proc.sig_src = [types::SigOrigen::default(); 65];
    proc.sig_rt_cola = [(0u8, types::SigOrigen::default()); types::SIG_RT_COLA_MAX];
    proc.sig_rt_n = 0;
    proc.sig_blocked = 0;
    proc.sig_suspend_activo = false;
    proc.espera_interrumpible = crate::process::ESPERA_NO;
    proc.sig_suspend_prev = 0;
    proc.sig_pending = 0;
    proc.ultimo_nr = 0;
    proc.ultimo_nr2 = 0;
    proc.ultimo_nr3 = 0;
    proc.niceness = 0;
    proc.rlimit_nofile = MAX_FDS as u64;
    proc.rlimit_nofile_max = MAX_FDS as u64;
    proc.rlim_fijados = 0;
    proc.utime = 0;
    proc.stime = 0;
    proc.cutime = 0;
    proc.cstime = 0;
    proc.hilos_utime = 0;
    proc.hilos_stime = 0;
    proc.maxrss_pag = 0;
    proc.cmaxrss_pag = 0;
    proc.rss_al_morir = 0;
    proc.liberados_al_salir = 0;
    proc.ev = Default::default();
    proc.hilos_ev = Default::default();
    proc.cev = Default::default();
    proc.groups = [0u32; 16];
    proc.ngroups = 0;
    proc.suid = 0;
    proc.sgid = 0;
    proc.fsuid_desvio = 0;
    proc.fsgid_desvio = 0;
    proc.alarm_ticks = 0;
    temporizadores::borrar_todos(proc);
    proc.robust_list_head = 0;
    proc.robust_list_len = 0;
    proc.personalidad = 0;
    proc.ioprio = 0;
    proc.mempol_modo = 0;
    proc.mempol_nodos = 0;
    proc.sueno_fin = 0;
    proc.sueno_rem = 0;
    proc.sueno_req = 0;
    proc.sueno_nr = 0;
    proc.sueno_reinicio = false;
    proc.sys_rebobinada = false;
    proc.eintr_restart_rip = 0;
    proc.itimer_real_intervalo = 0;
    proc.itimer_virt = [0; 2];
    proc.itimer_prof = [0; 2];
    proc.tgid = pid;            // [T-005]
    proc.es_hilo = false;
    proc.clear_child_tid = 0;
    proc.lider_salio = false;
    proc.en_cpu = crate::process::types::SIN_CPU;
    proc.affinity_mask = 0; // [T-025 E3c] 0 = cualquier CPU (antes 1: sólo el BSP, y ningún AP tomaba procesos)
    proc.last_cpu = 0;
    proc.cwd = [0u8; 256];
    proc.cwd[0] = b'/';
    proc.cwd_len = 1;
    proc.raiz = [0u8; 64];
    proc.raiz_len = 0;
    proc.uid = 0;
    proc.gid = 0;
    proc.euid = 0;
    proc.egid = 0;
    proc.fs_base = 0;
    proc.gs_base = 0;
    proc.ptrace_traced = false;
    proc.ptrace_tracer = 0;
    proc.ptracer_autorizado = 0;
    proc.child_subreaper = false;
    proc.ptrace_singlestep = false;
    proc.stop_signal = 0;
    proc.stop_reported = false;
    proc.stop_addr = 0;
    proc.stop_dr6 = 0;
    proc.watch_count = 0;
    proc.bp_cond_count = 0;
    proc.bp_cond_rearm = 0xFF;
    proc.bp_cond_ignore = [0u32; 4];
    proc.watch_addr = [0u64; 4];
    proc.watch_len = [0u8; 4];
    proc.watch_rw = [0u8; 4];
    proc.regs = UserRegs::default();
    proc.regs.rip = entry as u64;
    proc.regs.cs = 0x23;
    proc.regs.ss = 0x1b;
    proc.regs.eflags = 0x202;
    proc.regs.rsp = USER_STACK_TOP as u64;

    setup_kernel_stack(proc);

    serial::write_str("PROC: create PID=");
    serial::write_usize(pid as usize);
    serial::write_str(" name='");
    serial::write_str(proc.name_str());
    serial::write_str("' entry=");
    serial::write_hex(entry as usize);
    serial::write_str(" cr3=");
    serial::write_hex(cr3 as usize);
    serial::write_str("\n");

    Some(pid)
}

pub fn process_fork(parent_rsp: u64) -> Option<u64> {
    process_fork_with_stack(parent_rsp, 0, 0, 0, None)
}

/// Los TID de `clone` se inicializan en el espacio correspondiente ANTES de
/// publicar el hijo como Ready. `tls` es Some incluso si CLONE_SETTLS pide 0.
pub fn process_fork_with_stack(parent_rsp: u64, child_stack: usize,
                               set_child_tid: usize, clear_child_tid: usize,
                               tls: Option<u64>) -> Option<u64> {
    // [2.2.0] /proc/perfil_exec: ciclos de los forks completados.
    let t0 = crate::syscall::perfil_exec::tsc();
    let r = process_fork_with_stack_interno(parent_rsp, child_stack, set_child_tid, clear_child_tid, tls);
    if let Some(hijo) = r {
        crate::syscall::perfil_exec::tramo(None, hijo, Some(&crate::syscall::perfil_exec::MARCA_FORK));
        crate::syscall::perfil_exec::sumar(&crate::syscall::perfil_exec::FORKS, 1);
        crate::syscall::perfil_exec::sumar(&crate::syscall::perfil_exec::CICLOS_FORK, crate::syscall::perfil_exec::tsc().wrapping_sub(t0));
    }
    r
}

fn process_fork_with_stack_interno(parent_rsp: u64, child_stack: usize,
                                   set_child_tid: usize, clear_child_tid: usize,
                                   tls: Option<u64>) -> Option<u64> {
    let parent_ptr = unsafe { current_raw() };
    if parent_ptr.is_null() { return None; }
    let parent = unsafe { &*parent_ptr };
    // [T-005] Si quien bifurca es un hilo, el estado del espacio de direcciones
    // (brk, mmap, imagen, pila de usuario) vive en su líder.
    let mem: &Process = unsafe { &*lider_raw(parent_ptr) };

    let (slot, child_pid) = alloc_slot_and_pid()?;

    // [T-251] Pila de núcleo con página de guarda (process/kernel_stack.rs).
    let kernel_stack = kernel_stack::allocate()?;
    let ks_base = kernel_stack.base;
    let ks_top = kernel_stack.top;

    // [Fase B.4] pila de usuario: marcos físicos contiguos del asignador de marcos
    let us_base = paging::asignar_marcos_usuario_contiguos(USER_STACK_SIZE / PAGE_SIZE)?;

    unsafe {
        core::ptr::copy_nonoverlapping(
            mem.user_stack_phys as *const u8,
            us_base as *mut u8,
            USER_STACK_SIZE,
        );
    }

    let child_cr3 = paging::new_address_space()?;

    let us_vaddr = USER_STACK_TOP - USER_STACK_SIZE;
    for i in 0..(USER_STACK_SIZE / PAGE_SIZE) {
        if paging::map_page_user(child_cr3, us_vaddr + i * PAGE_SIZE, us_base + i * PAGE_SIZE).is_err() {
            return None;
        }
    }

    // Map user ELF text and data pages con Copy-On-Write real
    // [CICLO 49 / T1] La imagen no siempre vive en 0x20000000: un binario
    // estático de distro (no-PIE) se carga en 0x400000 y un PIE en
    // PIE_LOAD_BASE. Antes el hijo del fork salía SIN esas páginas y moría
    // con #PF al ejecutar su primera instrucción (CR2 == RIP).
    let (img_ini, img_fin) = ventana_imagen(mem.image_end);
    let mut v = img_ini;
    while v < img_fin {
        if let Some((paddr, flags)) = paging::translate(parent.cr3, v) {
            if (flags & paging::USER != 0) && (flags & paging::HUGE_PAGE == 0) {
                if flags & paging::WRITABLE != 0 {
                    let _ = paging::mark_page_cow(parent.cr3, v);
                    let cow_flags = (flags & !paging::WRITABLE) | paging::COW_FLAG;
                    let _ = paging::map_page(child_cr3, v, paddr, cow_flags);
                } else {
                    // [T-165] El código (sólo lectura) también va con marca COW,
                    // de sólo lectura, en los dos: ver `marcar_cow_solo_lectura`.
                    let e = paging::marcar_cow_solo_lectura(parent.cr3, v).unwrap_or(
                        if flags & paging::COW_FLAG != 0 { flags } else { flags | paging::COW_FLAG | paging::COW_READ_ONLY });
                    let _ = paging::map_page(child_cr3, v, paddr, e & paging::PTE_FLAGS_MASK);
                }
                // [FRENTE C] El hijo pasa a ser un dueño más del marco: su
                // cuenta de referencias sube y sólo se liberará cuando el
                // último de los dos lo suelte.
                let _ = crate::mem::frames::retain_if_tracked(paddr);
                COW_PAGES_SAVED.fetch_add(1, core::sync::atomic::Ordering::Relaxed);
            }
        }
        v += PAGE_SIZE;
        if (v >> 12) & 0xFF == 0 { paging::respirar(); } // [T-026] cada 256 páginas
    }

    // [CICLO 50 / T1b] Intérprete dinámico (ld-musl / ld-linux) mapeado en
    // INTERP_LOAD_BASE: el hijo lo hereda con Copy-On-Write como la imagen.
    // Sin esto el hijo del fork moría con #PF (CR2 == RIP) dentro del cargador
    // al primer `execve` de un guion de ash dinámico.
    {
        let ini = crate::elf::INTERP_LOAD_BASE as usize;
        let mut v = ini;
        while v < ini + crate::elf::INTERP_WINDOW {
            if let Some((paddr, flags)) = paging::translate(parent.cr3, v) {
                if (flags & paging::USER != 0) && (flags & paging::HUGE_PAGE == 0) {
                    if flags & paging::WRITABLE != 0 {
                        let _ = paging::mark_page_cow(parent.cr3, v);
                        let cow_flags = (flags & !paging::WRITABLE) | paging::COW_FLAG;
                        let _ = paging::map_page(child_cr3, v, paddr, cow_flags);
                    } else {
                        // [T-165] Como en la imagen.
                        let e = paging::marcar_cow_solo_lectura(parent.cr3, v).unwrap_or(
                            if flags & paging::COW_FLAG != 0 { flags } else { flags | paging::COW_FLAG | paging::COW_READ_ONLY });
                        let _ = paging::map_page(child_cr3, v, paddr, e & paging::PTE_FLAGS_MASK);
                    }
                    let _ = crate::mem::frames::retain_if_tracked(paddr);
                    COW_PAGES_SAVED.fetch_add(1, core::sync::atomic::Ordering::Relaxed);
                }
            }
            v += PAGE_SIZE;
        }
    }

    // [Fase B.4] Mapeos de usuario fuera de las ventanas conocidas (MAP_FIXED en
    // la ventana baja, antiguo montículo incluido): copia profunda como brk/mmap.
    {
        let (lo, hi) = ventana_baja_libre(mem.image_end);
        let mut pendientes: alloc::vec::Vec<(usize, usize, u64)> = alloc::vec::Vec::new();
        paging::for_each_user_page(parent.cr3, lo, hi, &mut |v, p, f| pendientes.push((v, p, f)));
        for (k, (v, paddr, flags)) in pendientes.into_iter().enumerate() {
            if k & 63 == 63 { paging::respirar(); } // [T-026]
            if let Some(child_p) = paging::asignar_marco_usuario() {
                unsafe {
                    core::ptr::copy_nonoverlapping(paging::phys_to_virt(paddr) as *const u8, child_p as *mut u8, PAGE_SIZE);
                }
                let _ = paging::map_page(child_cr3, v, child_p, flags & paging::PTE_FLAGS_MASK & !paging::COW_FLAG);
            }
        }
    }

    // [T-004] Pila extendida (páginas crecidas por fallo): copia profunda.
    {
        let (lo, hi) = pila_extendida();
        let mut pendientes: alloc::vec::Vec<(usize, usize, u64)> = alloc::vec::Vec::new();
        paging::for_each_user_page(parent.cr3, lo, hi, &mut |v, p, f| pendientes.push((v, p, f)));
        for (k, (v, paddr, flags)) in pendientes.into_iter().enumerate() {
            if k & 63 == 63 { paging::respirar(); } // [T-026]
            if let Some(child_p) = paging::asignar_marco_usuario() {
                unsafe { core::ptr::copy_nonoverlapping(paging::phys_to_virt(paddr) as *const u8, child_p as *mut u8, PAGE_SIZE); }
                let _ = paging::map_page(child_cr3, v, child_p, flags & paging::PTE_FLAGS_MASK & !paging::COW_FLAG);
            }
        }
    }

    // [2.2.0] brk y mmap anónimo: copia diferida (`paging::fork_share_range`).
    // Antes se copiaba cada página presente (fork de un proceso con 64 MiB
    // tocados: 16 384 copias de 4 KiB aunque el hijo hiciera `execve` al
    // momento). Las reservas perezosas y los tramos de fichero se heredan como
    // antes; las memfd y `MAP_SHARED` siguen compartiendo el MISMO marco.
    let end_break = mem.program_break_end.max(mem.program_break);
    if end_break > PROGRAM_BREAK_BASE {
        let (c, k) = paging::fork_share_range(parent.cr3, child_cr3, PROGRAM_BREAK_BASE, end_break);
        COW_PAGES_SAVED.fetch_add(c as u64, core::sync::atomic::Ordering::Relaxed);
        FORK_PAGES_COPIED.fetch_add(k as u64, core::sync::atomic::Ordering::Relaxed);
    }
    if mem.mmap_base > MMAP_BASE {
        // [b191 / T-014] Las reservas perezosas (sin marco) se heredan como reservas.
        paging::copiar_perezosas(parent.cr3, child_cr3, MMAP_BASE, mem.mmap_base);
        crate::mem::vmas::duplicar(parent.cr3, child_cr3); // [T-014b] tramos de fichero perezosos
        let (c, k) = paging::fork_share_range(parent.cr3, child_cr3, MMAP_BASE, mem.mmap_base);
        COW_PAGES_SAVED.fetch_add(c as u64, core::sync::atomic::Ordering::Relaxed);
        FORK_PAGES_COPIED.fetch_add(k as u64, core::sync::atomic::Ordering::Relaxed);
    }

    // [T-035] Páginas PROTEGIDAS con marco (p. ej. `mprotect(PROT_NONE)` sobre
    // datos ya escritos): el hijo hereda una COPIA profunda con la misma
    // protección. Sin este recorrido el hijo vería un hueco (perdería datos y
    // permisos) y al liberar el padre se devolvería el marco.
    {
        let mut copiadas = paging::copiar_protegidas(parent.cr3, child_cr3, img_ini, img_fin);
        let ini = crate::elf::INTERP_LOAD_BASE as usize;
        copiadas += paging::copiar_protegidas(parent.cr3, child_cr3, ini, ini + crate::elf::INTERP_WINDOW);
        let (lo, hi) = ventana_baja_libre(mem.image_end);
        copiadas += paging::copiar_protegidas(parent.cr3, child_cr3, lo, hi);
        let (plo, phi) = pila_extendida();
        copiadas += paging::copiar_protegidas(parent.cr3, child_cr3, plo, phi);
        copiadas += paging::copiar_protegidas(parent.cr3, child_cr3, PROGRAM_BREAK_BASE, mem.program_break_end.max(mem.program_break));
        copiadas += paging::copiar_protegidas(parent.cr3, child_cr3, MMAP_BASE, mem.mmap_base);
        if copiadas > 0 { paging::respirar(); }
    }

    // CLONE_CHILD_SETTID actúa en el hijo, no en la TCB del padre. No se
    // fuerza una página protegida como hace ptrace; si no es escribible,
    // Linux ignora el error de esta escritura al devolver clone al hijo.
    if set_child_tid != 0 {
        let _ = paging::write_remote_user(child_cr3, set_child_tid, &(child_pid as i32).to_le_bytes());
    }

    let child_kernel_rsp = unsafe {
        let frame_size = if parent.kernel_stack_top > (parent_rsp as usize)
            && parent.kernel_stack_top - (parent_rsp as usize) <= KERNEL_STACK_SIZE
            && parent.kernel_stack_top - (parent_rsp as usize) >= 416
        {
            parent.kernel_stack_top - (parent_rsp as usize)
        } else {
            // Invocado via instrucción SYSCALL de AMD64 sobre el stack estático __stack_top
            // El frame sintético de IRETQ + PUSH_REGS ocupa exactamente 416 bytes
            416
        };
        let child_rsp_ptr = (ks_top - frame_size) as *mut u8;
        core::ptr::copy_nonoverlapping(parent_rsp as *const u8, child_rsp_ptr, frame_size);
        let rax_ptr = (child_rsp_ptr as usize + 256) as *mut u64;
        *rax_ptr = 0;
        if child_stack != 0 {
            let rsp_ptr = (child_rsp_ptr as usize + 400) as *mut u64;
            *rsp_ptr = child_stack as u64;
        }
        child_rsp_ptr as u64
    };

    let mut guard = PROCESS_TABLE.lock();
    let child = unsafe { &mut *guard.processes[slot].as_mut_ptr() };

    child.pid = child_pid;
    unsafe { crate::arch::fpu::heredar(child); }
    crate::syscall::duplicar_shared_mmaps(parent.pid, child_pid);
    child.ppid = parent.pid;
    child.state = ProcessState::Ready;
    child.name = parent.name;
    child.name_len = parent.name_len;
    child.exe_path = parent.exe_path;
    child.exe_len = parent.exe_len;
    child.cr3 = child_cr3;
    child.cr3_compartido = 0;
    child.kernel_stack_base = ks_base;
    child.kernel_stack_top = ks_top;
    child.kernel_rsp = child_kernel_rsp;
    child.user_stack_phys = us_base;
    child.user_rsp = if child_stack != 0 { child_stack as u64 } else { parent.user_rsp };
    child.user_rip = parent.user_rip;
    child.exit_code = 0;
    child.term_signal = 0;
    child.ticks_used = 0;
    child.sleep_until = 0;
    child.ring3_ret_rsp = 0;
    child.ring3_ret_addr = 0;
    child.fds = *tabla_fds(parent);                 // [T-005] la tabla real (la del líder si es hilo)
    child.program_break = mem.program_break;
    child.program_break_end = mem.program_break_end;
    child.mmap_base = mem.mmap_base;
    child.image_end = mem.image_end;
    crate::system::devsuite::reset_process(child.pid);
    child.cwd = parent.cwd;
    child.cwd_len = parent.cwd_len;
    child.raiz = parent.raiz;
    child.raiz_len = parent.raiz_len;
    child.uid = parent.uid;
    child.gid = parent.gid;
    child.euid = parent.euid;
    child.egid = parent.egid;
    child.pgid = parent.pgid;
    child.sid = parent.sid;
    child.ctty = parent.ctty;
    child.umask = parent.umask;
    child.sig_actions = parent.sig_actions;
    child.sig_flags = parent.sig_flags;
    child.sig_masks = parent.sig_masks;
    child.sig_restorers = parent.sig_restorers;
    child.sig_src = parent.sig_src;
    child.sig_rt_n = 0; // las senales pendientes no se heredan (POSIX fork)
    child.sig_blocked = parent.sig_blocked;
    child.sig_suspend_activo = false;
    child.espera_interrumpible = crate::process::ESPERA_NO;
    child.sig_suspend_prev = 0;
    child.sig_pending = 0;
    child.niceness = parent.niceness;
    child.rlimit_nofile = parent.rlimit_nofile;
    child.rlimit_nofile_max = parent.rlimit_nofile_max;
    child.rlim = parent.rlim; // [T-172] se heredan, como en Linux
    child.rlim_fijados = parent.rlim_fijados;
    child.utime = 0;
    child.stime = 0;
    child.cutime = 0;
    child.cstime = 0;
    child.hilos_utime = 0;
    child.hilos_stime = 0;
    child.maxrss_pag = 0;
    child.cmaxrss_pag = 0;
    child.rss_al_morir = 0;
    child.liberados_al_salir = 0;
    child.ev = Default::default();
    child.hilos_ev = Default::default();
    child.cev = Default::default();
    child.groups = parent.groups;
    child.ngroups = parent.ngroups;
    child.suid = parent.suid;
    child.sgid = parent.sgid;
    child.fsuid_desvio = parent.fsuid_desvio;
    child.fsgid_desvio = parent.fsgid_desvio;
    child.alarm_ticks = 0; // POSIX alarm timer is cleared across fork
    temporizadores::borrar_todos(child); // [2.2.0] fork no hereda timer_create
    child.robust_list_head = 0;
    child.robust_list_len = 0;
    child.personalidad = parent.personalidad;
    child.ioprio = parent.ioprio;
    child.mempol_modo = parent.mempol_modo;
    child.mempol_nodos = parent.mempol_nodos;
    child.sueno_fin = 0;
    child.sueno_rem = 0;
    child.sueno_req = 0;
    child.sueno_nr = 0;
    child.sueno_reinicio = false;
    child.sys_rebobinada = false;
    child.eintr_restart_rip = 0;
    child.itimer_real_intervalo = 0;
    child.itimer_virt = [0; 2];
    child.itimer_prof = [0; 2];
    child.tgid = child_pid;     // [T-005] fork desde un hilo crea un proceso de un solo hilo
    child.es_hilo = false;
    child.clear_child_tid = clear_child_tid as u64;
    child.lider_salio = false;
    child.en_cpu = crate::process::types::SIN_CPU;
    child.affinity_mask = parent.affinity_mask;
    child.last_cpu = parent.last_cpu;
    child.fs_base = tls.unwrap_or(parent.fs_base);
    child.gs_base = parent.gs_base;
    child.ptrace_traced = false;
    child.ptrace_tracer = 0;
    child.ptracer_autorizado = 0;
    child.child_subreaper = false;
    child.ptrace_singlestep = false;
    child.ptrace_engaged = false;
    child.stop_signal = 0;
    child.stop_reported = false;
    child.stop_addr = 0;
    child.stop_dr6 = 0;
    child.watch_count = 0;
    child.bp_cond_count = 0;
    child.bp_cond_rearm = 0xFF;
    child.bp_cond_ignore = [0u32; 4];
    child.watch_addr = [0u64; 4];
    child.watch_len = [0u8; 4];
    child.watch_rw = [0u8; 4];
    child.regs = parent.regs;
    child.regs.rax = 0;

    for fd_opt in &child.fds {
        if let Some(fd) = fd_opt {
            match fd.fd_type {
                FdType::FsFile(info) => crate::syscall::cerrojos::retener_ofd(info.ofd),
                FdType::PipeRead(id) => {
                    let mut ptab = PIPE_TABLE.lock();
                    if let Some(p) = ptab.pipes.get_mut(id as usize) { p.readers += 1; }
                }
                FdType::PipeWrite(id) => {
                    let mut ptab = PIPE_TABLE.lock();
                    if let Some(p) = ptab.pipes.get_mut(id as usize) { p.writers += 1; }
                }
                FdType::Socket(sock_id) => {
                    crate::net::socket::socket_retain(sock_id);
                }
                FdType::SocketPairEnd { read_pipe, write_pipe } => {
                    let mut ptab = PIPE_TABLE.lock();
                    if let Some(p) = ptab.pipes.get_mut(read_pipe as usize) { p.readers += 1; }
                    if let Some(p) = ptab.pipes.get_mut(write_pipe as usize) { p.writers += 1; }
                }
                FdType::Device(info) if info.dev_type == DeviceType::Drm => {
                    crate::drivers::gpu::drm_device::retener_archivo(info.pos);
                }
                FdType::EventFd(id) => {
                    eventfd_retain(id);
                }
                FdType::Epoll(id) => {
                    epoll_retain(id);
                }
                FdType::TimerFd(id) => {
                    timerfd_retain(id);
                }
                FdType::SignalFd(id) => {
                    signalfd_retain(id);
                }
                FdType::PtyMaster(id) | FdType::PtySlave(id) => {
                    pty_retain(id);
                }
                FdType::Mq(id) => {
                    mq_retain(id);
                }
                FdType::Fanotify(id) => {
                    fanotify_retain(id);
                }
                FdType::Inotify(id) => {
                    inotify_retain(id);
                }
                _ => {}
            }
        }
    }

    {
        let _linea = serial::process_line_block(); // [2.2.0] una sola linea; process_traces
        serial::write_str("[FORK] parent PID=");
        serial::write_usize(parent.pid as usize);
        serial::write_str(" created child PID=");
        serial::write_usize(child_pid as usize);
        serial::write_str("\n");
    }

    Some(child_pid)
}

pub fn set_current(pid: u64) -> Option<()> {
    let guard = PROCESS_TABLE.lock();
    let target = {
        let mut t: *mut Process = core::ptr::null_mut();
        for p in &guard.processes {
            unsafe {
                let pp = p.as_ptr() as *mut Process;
                if (*pp).pid == pid && (*pp).state != ProcessState::Dead {
                    t = pp;
                    break;
                }
            }
        }
        t
    };
    if target.is_null() || unsafe { (*target).retiro_reclamando } {
        drop(guard);
        return None;
    }
    // [E3d] Sólo se degrada el proceso que ESTA CPU tenía como actual: antes se
    // ponían en Ready TODOS los Running, incluido el que otro núcleo ejecuta.
    let mio = crate::arch::percpu::pid_actual();
    for p in &guard.processes {
        unsafe {
            let pp = p.as_ptr() as *mut Process;
            if (*pp).state == ProcessState::Running && (*pp).pid == mio {
                if mio != pid { crate::arch::fpu::salir(pp); }
                (*pp).state = ProcessState::Ready;
                (*pp).en_cpu = crate::process::types::SIN_CPU;
            }
        }
    }
    unsafe {
        if mio != pid { crate::arch::fpu::entrar(target); }
        (*target).state = ProcessState::Running;
        (*target).en_cpu = crate::arch::percpu::indice_actual() as u8;
        set_tss_rsp0((*target).kernel_stack_top as u64);
    }
    crate::arch::percpu::fijar_pid_actual(pid);
    drop(guard);
    serial::write_str("PROC: set_current PID=");
    serial::write_usize(pid as usize);
    serial::write_str("\n");
    Some(())
}

/// [T-005 / T-025 E3d] Kernel stack del último contexto muerto EN ESTA CPU,
/// pendiente de liberar. Es por CPU: la CPU que sale de un proceso sigue
/// ejecutando sobre su kernel stack (trampolín de salida, bucle de espera,
/// `ap_ir_a_ocioso`) hasta conmutar; sólo ella sabe cuándo la ha abandonado
/// (la próxima vez que pase por aquí ya está sobre otra pila). Con una ranura
/// global, un hilo que moría en el AP veía su pila liberada por el siguiente
/// exit en el BSP mientras aún la usaba (montículo corrupto tras `run java`).
const PILA_HUERFANA_INIT: core::sync::atomic::AtomicUsize = core::sync::atomic::AtomicUsize::new(0);
static PILA_HUERFANA: [core::sync::atomic::AtomicUsize; crate::arch::percpu::MAX_CPUS] =
    [PILA_HUERFANA_INIT; crate::arch::percpu::MAX_CPUS];

fn ranura_pila_huerfana() -> &'static core::sync::atomic::AtomicUsize {
    &PILA_HUERFANA[crate::arch::percpu::indice_actual().min(crate::arch::percpu::MAX_CPUS - 1)]
}

fn liberar_pila_huerfana_pendiente() {
    let ks = ranura_pila_huerfana().swap(0, core::sync::atomic::Ordering::SeqCst);
    if ks != 0 {
        // [T-018, defecto 25] NUNCA la pila sobre la que se está ejecutando: el
        // trampolín de salida la deja en la ranura (`diferir_pila_propia`) y
        // acto seguido `process_exit`, aún sobre ella, llamaba aquí y la
        // devolvía al montículo. Si otra CPU creaba un hilo en ese instante
        // (una pila nueva = este mismo bloque) copiaba su frame
        // encima y la CPU saliente retornaba a basura (#UD RIP=3 en `exit`
        // de un hilo mientras main creaba el siguiente). Se queda en la
        // ranura y la libera la siguiente salida en esta CPU.
        let rsp: usize;
        unsafe { core::arch::asm!("mov {}, rsp", out(reg) rsp, options(nomem, nostack)); }
        if rsp >= ks && rsp < ks + KERNEL_STACK_SIZE {
            ranura_pila_huerfana().store(ks, core::sync::atomic::Ordering::SeqCst);
            return;
        }
        kernel_stack::release(ks);
    }
}

/// [T-018, defecto 25] Deja `ks` en la ranura diferida de esta CPU. Si la
/// ranura retiene la pila sobre la que se ejecuta ahora mismo (ver arriba),
/// `ks` no puede ser esa misma pila: se libera directamente.
fn diferir_pila(ks: usize) {
    if ks == 0 { return; }
    liberar_pila_huerfana_pendiente();
    if ranura_pila_huerfana().load(core::sync::atomic::Ordering::SeqCst) != 0 {
        let rsp: usize;
        unsafe { core::arch::asm!("mov {}, rsp", out(reg) rsp, options(nomem, nostack)); }
        if !(rsp >= ks && rsp < ks + KERNEL_STACK_SIZE) {
            kernel_stack::release(ks);
        }
        return;
    }
    ranura_pila_huerfana().store(ks, core::sync::atomic::Ordering::SeqCst);
}

/// [T-025 E3d] La CPU que va a abandonar el contexto del proceso `pid` (que
/// muere) se queda con la propiedad de su kernel stack: la retira del
/// `Process` (para que `process_exit`, lo ejecute quien lo ejecute —esta CPU o
/// el padre que recoge al zombi desde otra—, no la libere) y la deja en la
/// ranura diferida de esta CPU. Debe llamarse ANTES de marcar Zombie.
pub fn diferir_pila_propia(pid: u64) {
    let ks = {
        let guard = PROCESS_TABLE.lock();
        let mut ks = 0usize;
        for p in &guard.processes {
            let pp = p.as_ptr() as *mut Process;
            unsafe {
                if (*pp).pid == pid && (*pp).state != ProcessState::Dead {
                    ks = (*pp).kernel_stack_base;
                    (*pp).kernel_stack_base = 0;
                    break;
                }
            }
        }
        ks
    };
    diferir_pila(ks);
}

/// [T-025 E3d] Índice de OTRA CPU que esté ejecutando ahora mismo el proceso
/// `pid` (su `pid_actual`), o `None`.
pub fn cpu_que_ejecuta(pid: u64) -> Option<usize> {
    if pid == 0 { return None; }
    let yo = crate::arch::percpu::indice_actual();
    let n = crate::arch::smp::nucleos_en_linea().min(crate::arch::percpu::MAX_CPUS);
    for i in 0..n {
        if i == yo { continue; }
        if crate::arch::percpu::por_indice(i).pid_actual.load(core::sync::atomic::Ordering::SeqCst) == pid {
            return Some(i);
        }
    }
    None
}

// Disposable-image handshake at the real idle-AP dispatch boundary.
#[cfg(portix_tlb_fault_test)]
static DISPATCH_TEST_GROUP: core::sync::atomic::AtomicU64 = core::sync::atomic::AtomicU64::new(0);
#[cfg(portix_tlb_fault_test)]
static DISPATCH_TEST_HELD: core::sync::atomic::AtomicU64 = core::sync::atomic::AtomicU64::new(0);
#[cfg(portix_tlb_fault_test)]
static DISPATCH_TEST_RELEASE: core::sync::atomic::AtomicBool = core::sync::atomic::AtomicBool::new(false);
#[cfg(portix_tlb_fault_test)]
static DISPATCH_TEST_LEADER: core::sync::atomic::AtomicBool = core::sync::atomic::AtomicBool::new(false);
#[cfg(portix_tlb_fault_test)]
pub fn exec_test_dispatch_arm(leader: bool) -> i64 {
    let cur = unsafe { current_raw() };
    if cur.is_null() { return -3; }
    DISPATCH_TEST_HELD.store(0, core::sync::atomic::Ordering::SeqCst);
    DISPATCH_TEST_RELEASE.store(false, core::sync::atomic::Ordering::SeqCst);
    let group = unsafe { if (*cur).es_hilo { (*cur).tgid } else { (*cur).pid } };
    DISPATCH_TEST_LEADER.store(leader, core::sync::atomic::Ordering::SeqCst);
    DISPATCH_TEST_GROUP.store(group, core::sync::atomic::Ordering::SeqCst);
    0
}
#[cfg(portix_tlb_fault_test)]
pub fn exec_test_dispatch_held() -> u64 {
    DISPATCH_TEST_HELD.load(core::sync::atomic::Ordering::SeqCst)
}
#[cfg(portix_tlb_fault_test)]
pub unsafe fn exec_test_dispatch_pause(next: *mut Process) {
    use core::sync::atomic::Ordering::SeqCst;
    let group = DISPATCH_TEST_GROUP.load(SeqCst);
    let eligible = if DISPATCH_TEST_LEADER.load(SeqCst) {
        !(*next).es_hilo && (*next).pid == group
    } else { (*next).es_hilo && (*next).tgid == group };
    if group == 0 || !eligible { return; }
    if DISPATCH_TEST_GROUP.compare_exchange(group, 0, SeqCst, SeqCst).is_err() { return; }
    assert!(!crate::arch::bkl::soy_dueno(), "dispatch hook must not hold BKL");
    assert_eq!(crate::arch::percpu::pid_actual(), 0);
    assert_eq!((*next).en_cpu as usize, crate::arch::percpu::indice_actual());
    DISPATCH_TEST_HELD.store((*next).pid, SeqCst);
    let t0 = crate::time::pit::ticks();
    while !DISPATCH_TEST_RELEASE.load(SeqCst) {
        assert!(crate::time::pit::ticks().wrapping_sub(t0) < 500, "dispatch test handshake timed out");
        core::hint::spin_loop();
    }
}

/// [T-025 E3d] Termina el hilo `t` del grupo que muere. Si `t` está ejecutándose
/// en otra CPU no se puede desmontar desde aquí (su kernel stack y su contexto
/// están en uso allí): se le deja SIGKILL pendiente y se le avisa con una IPI;
/// su propia CPU lo matará en el siguiente tick/retorno a Ring 3 por el camino
/// normal de señales. Si no corre en ninguna CPU, su contexto está guardado y
/// se desmonta aquí mismo. Devuelve `true` si se desmontó ya.
pub fn terminar_hilo_del_grupo(t: u64, code: i32) -> bool {
    // BKL pins identity until process_exit consumes the retirement claim.
    // PROCESS_TABLE makes the claim atomic against pick_next_ready.
    assert!(crate::arch::bkl::soy_dueno(), "thread retirement requires BKL");
    crate::syscall::futex::retirar(t);
    let cpu = {
        let guard = PROCESS_TABLE.lock();
        let mut target: *mut Process = core::ptr::null_mut();
        for slot in &guard.processes {
            let p = slot.as_ptr() as *mut Process;
            unsafe { if (*p).pid == t && (*p).state != ProcessState::Dead {
                target = p;
                break;
            } }
        }
        if target.is_null() { return true; }
        unsafe {
            let p = &mut *target;
            // Zombie acknowledgement follows CR3 switch + stack deferral in
            // process_exit_trampoline. A lingering published PID is harmless
            // only after that handoff; do not infer this from Zombie alone.
            let zombi_quieto = p.state == ProcessState::Zombie
                && p.en_cpu == types::SIN_CPU && p.kernel_stack_base == 0;
            let owner = if p.en_cpu != types::SIN_CPU {
                Some(p.en_cpu as usize)
            } else if zombi_quieto { None } else { cpu_que_ejecuta(t) };
            if owner.is_some() {
                p.sig_pending |= 1u64 << (signals::SIGKILL as u64);
                p.exit_code = code;
                p.salir_solo = true;
            } else {
                // Signals/wakeups may change state; the independent exclusion
                // remains set until alloc_slot_and_pid resets a dead slot.
                p.retiro_reclamando = true;
            }
            owner
        }
    };
    if let Some(cpu) = cpu {
        #[cfg(portix_tlb_fault_test)]
        if DISPATCH_TEST_HELD.load(core::sync::atomic::Ordering::SeqCst) == t {
            assert_ne!(crate::arch::percpu::por_indice(cpu).pid_actual.load(core::sync::atomic::Ordering::SeqCst), t);
            {
                let guard = PROCESS_TABLE.lock();
                let p = guard.processes.iter().find_map(|slot| {
                    let p = unsafe { &*slot.as_ptr() };
                    if p.pid == t { Some(p) } else { None }
                }).expect("reserved thread was detached");
                assert_eq!(p.en_cpu as usize, cpu);
                assert!(p.kernel_stack_base != 0 && !p.retiro_reclamando);
                assert!(p.salir_solo && p.sig_pending & (1u64 << signals::SIGKILL) != 0);
            }
            serial::write_str("[T033-DISPATCH-RETIRE] reserved=1 pid_unpublished=1 stack_owned=1 signal=1\n");
            DISPATCH_TEST_RELEASE.store(true, core::sync::atomic::Ordering::SeqCst);
        }
        let apic = crate::arch::smp::apic_id_de(cpu);
        if apic != u32::MAX { let _ = crate::arch::smp::send_ipi(apic as u8, crate::arch::smp::IPI_VECTOR_RESCHEDULE); }
        { let _linea = crate::drivers::serial::process_line_block(); // [2.2.0] una sola linea; process_traces
            serial::write_str("[T-005] hilo tid=");
            serial::write_usize(t as usize);
            serial::write_str(" reservado/en ejecucion en cpu ");
            serial::write_usize(cpu);
            serial::write_str(": SIGKILL pendiente, lo termina su CPU\n");
        }
        false
    } else {
        // Never clean resources while holding the table spinlock.
        process_exit(t, code);
        true
    }
}

// A retirement claim excludes future dispatch; a zero stack base records
// transfer to the owning CPU's deferred-stack slot. Neither overrides a CPU.
fn salida_tiene_handoff(en_cpu: u8, pila: usize, retiro: bool) -> bool {
    en_cpu == types::SIN_CPU && (retiro || pila == 0)
}

/// [T-166] Pid del proceso que adopta a los huérfanos (como en Linux).
pub const INIT_PID: u64 = 1;

/// [T-166] `/bin/init` corre como pid 1 de verdad y recoge a los huérfanos que
/// se le reasignan. Lo marca `rust_main` al dejarlo listo; sin él (modo
/// degradado, o `/bin/sh` de respaldo como pid 1, que sigue sin ejecutarse)
/// los huérfanos pasan a `ppid` 0 y se recogen solos, como desde T-190.
static INIT_ADOPTS_ORPHANS: core::sync::atomic::AtomicBool = core::sync::atomic::AtomicBool::new(false);

/// [T-112 L2] ¿`/bin/init` corre como pid 1 de verdad? Entonces también lo puede tomar un AP
/// (`scheduler::pick_next_ready`): abre el escritorio al arrancar y lo vuelve a abrir si muere, y
/// la consola ociosa del BSP no ejecuta procesos (antes init sólo corría cuando el BSP ejecutaba
/// alguna orden `run`).
pub fn init_corre() -> bool {
    INIT_ADOPTS_ORPHANS.load(core::sync::atomic::Ordering::SeqCst)
}

/// [T-166] Llamada una vez al arrancar, con el pid 1 ya creado y `Ready`.
pub fn mark_init_adopts_orphans() {
    INIT_ADOPTS_ORPHANS.store(true, core::sync::atomic::Ordering::SeqCst);
}

/// [T-190, T-166, RFC-0025] Los hijos de `pid`, que muere, pasan a otro padre.
/// Antes de T-190 nadie los adoptaba: el `ppid` seguía apuntando al muerto y el
/// hijo que terminaba después se quedaba Zombie para siempre. Desde T-166 los
/// adopta el pid 1 (`/bin/init`), como en Linux: `getppid` devuelve 1 (los
/// demonios que vigilan `getppid() == 1` para saber que su padre murió
/// funcionan), los vivos que salen después quedan Zombie con su SIGCHLD para
/// init, y los que ya eran Zombie se le pasan con un SIGCHLD; init los recoge
/// con `waitpid` (`userland/bin/init`). Si init no corre (ver
/// `INIT_ADOPTS_ORPHANS`) o el que muere es el propio pid 1, se sigue como en
/// T-190: los vivos pasan a `ppid` 0 y el trampolín de salida los recoge solos,
/// y los Zombie se recogen aquí mismo. Los DETENIDOS reciben SIGHUP y SIGCONT
/// (POSIX, grupo huérfano con miembros parados) para no quedarse congelados.
/// [T-208] Si un antepasado pidió `PR_SET_CHILD_SUBREAPER`, el más cercano
/// vivo los adopta en lugar del pid 1 (ver `orphan_reaper`), aunque init no corra.
/// Requiere el BKL, que serializa esto con los trampolines de los hijos: o el
/// hijo ya publicó su Zombie y se trata aquí, o leerá el `ppid` nuevo.
pub fn recoger_huerfanos(pid: u64) {
    if pid == 0 { return; }
    assert!(crate::arch::bkl::soy_dueno(), "recoger_huerfanos requires BKL");
    loop {
        let mut zombies = [(0u64, 0i32); 16];
        let mut stopped = [0u64; 8];
        let (mut zombie_count, mut stopped_count, mut more_left) = (0usize, 0usize, false);
        {
            let guard = PROCESS_TABLE.lock();
            let reaper = orphan_reaper(&guard, pid);
            let mut adopted_zombies = 0usize;
            for slot in &guard.processes {
                let child = slot.as_ptr() as *mut Process;
                // SAFETY: ranura estática de la tabla, con el cerrojo tomado.
                unsafe {
                    if (*child).ppid != pid || (*child).pid == 0 || (*child).pid == pid
                        || (*child).state == ProcessState::Dead || (*child).exec_estacionado { continue; }
                    if (*child).state == ProcessState::Zombie {
                        // Un trazador vivo distinto todavía puede recogerlo él.
                        let other_tracer = (*child).ptrace_traced && (*child).ptrace_tracer != pid
                            && (*child).ptrace_tracer != 0;
                        if !reaper.is_null() {
                            adopted_zombies += 1;
                        } else if !other_tracer {
                            if zombie_count == zombies.len() { more_left = true; continue; }
                            zombies[zombie_count] = ((*child).pid, (*child).wait_status());
                            zombie_count += 1;
                        }
                    } else if (*child).state == ProcessState::Stopped && stopped_count < stopped.len() {
                        stopped[stopped_count] = (*child).pid;
                        stopped_count += 1;
                    }
                    (*child).ppid = if reaper.is_null() { 0 } else { (*reaper).pid };
                }
            }
            // SAFETY: `reaper` apunta a una ranura estática de la tabla, que sigue tomada.
            if adopted_zombies > 0 { unsafe { notify_parent_of_zombie(reaper); } }
        }
        for &(zombie_pid, status) in &zombies[..zombie_count] {
            { let _line = crate::drivers::serial::process_line_block();
                serial::write_str("[T-190] huerfano Zombie PID ");
                serial::write_usize(zombie_pid as usize);
                serial::write_str(" recogido al morir su padre\n");
            }
            process_exit(zombie_pid, status);
        }
        for &stopped_pid in &stopped[..stopped_count] {
            { let _line = crate::drivers::serial::bloque(); // [2.2.0] una sola linea en la serie
                crate::drivers::serial::write_str("[JOB] proceso detenido huerfano PID ");
                crate::drivers::serial::write_usize(stopped_pid as usize);
                crate::drivers::serial::write_str(" -> SIGHUP + SIGCONT\n");
            }
            signals::raise_for_pid(stopped_pid, signals::SIGHUP);
            signals::raise_for_pid(stopped_pid, signals::SIGCONT);
        }
        if !more_left { break; }
    }
}

/// [T-166, T-208] Ranura del proceso que adopta a los huérfanos de `dying`:
/// el subreaper vivo más cercano entre sus antepasados (`find_new_reaper` de
/// Linux) o, si no hay, el pid 1; nula si tampoco (init no corre, ya no vive,
/// o el que muere es él).
fn orphan_reaper(table: &ProcessTable, dying: u64) -> *mut Process {
    let subreaper = nearest_subreaper(table, dying);
    if !subreaper.is_null() {
        return subreaper;
    }
    if dying == INIT_PID || !INIT_ADOPTS_ORPHANS.load(core::sync::atomic::Ordering::SeqCst) {
        return core::ptr::null_mut();
    }
    for slot in &table.processes {
        let p = slot.as_ptr() as *mut Process;
        // SAFETY: ranura estática de la tabla, leída con el cerrojo tomado por el llamador.
        let alive = unsafe {
            (*p).pid == INIT_PID && !matches!((*p).state, ProcessState::Zombie | ProcessState::Dead)
        };
        if alive { return p; }
    }
    core::ptr::null_mut()
}

/// [T-208] Ranura de `pid` en la tabla (nula si no está).
fn slot_of_pid(table: &ProcessTable, pid: u64) -> *mut Process {
    for slot in &table.processes {
        let p = slot.as_ptr() as *mut Process;
        // SAFETY: ranura estática de la tabla, leída con el cerrojo tomado por el llamador.
        if unsafe { (*p).pid == pid && (*p).state != ProcessState::Dead } {
            return p;
        }
    }
    core::ptr::null_mut()
}

/// [T-208] El antepasado vivo más cercano de `dying` cuyo grupo pidió
/// `PR_SET_CHILD_SUBREAPER`; nula si ninguno lo hizo antes de llegar al pid 1.
fn nearest_subreaper(table: &ProcessTable, dying: u64) -> *mut Process {
    let dying_slot = slot_of_pid(table, dying);
    if dying_slot.is_null() {
        return core::ptr::null_mut();
    }
    // SAFETY: ranura estática de la tabla, con el cerrojo tomado por el llamador.
    let mut ancestor = unsafe { (*dying_slot).ppid };
    // El tope corta un ciclo de `ppid` que no debería existir.
    for _ in 0..table.processes.len() {
        if ancestor == 0 || ancestor == INIT_PID || ancestor == dying {
            break;
        }
        let p = slot_of_pid(table, ancestor);
        if p.is_null() {
            break;
        }
        // SAFETY: `p` y el líder de su grupo son ranuras estáticas de la tabla,
        // con el cerrojo tomado por el llamador.
        unsafe {
            let leader = slot_of_pid(table, (*p).tgid);
            let marked = (*p).child_subreaper || (!leader.is_null() && (*leader).child_subreaper);
            if marked && (*p).state != ProcessState::Zombie {
                return p;
            }
            ancestor = (*p).ppid;
        }
    }
    core::ptr::null_mut()
}

/// [T-208] `prctl(PR_SET_CHILD_SUBREAPER)`: marca (o desmarca) el grupo del
/// proceso actual.
pub fn set_child_subreaper(enabled: bool) -> bool {
    let Some(p) = current_process() else { return false };
    let tgid = p.tgid;
    match process_by_pid(tgid) {
        Some(leader) if leader.state != ProcessState::Dead => leader.child_subreaper = enabled,
        _ => p.child_subreaper = enabled,
    }
    true
}

/// [T-208] `prctl(PR_GET_CHILD_SUBREAPER)`: ¿está marcado el grupo actual?
pub fn is_child_subreaper() -> bool {
    let Some(p) = current_process() else { return false };
    let tgid = p.tgid;
    match process_by_pid(tgid) {
        Some(leader) if leader.state != ProcessState::Dead => leader.child_subreaper,
        _ => p.child_subreaper,
    }
}

/// [T-166] SIGCHLD al padre de un Zombie que acaba de recibir y, si dormía,
/// despertarlo: lo mismo que hace el trampolín de salida al publicar un Zombie.
///
/// # Safety
/// `parent` es una ranura de `PROCESS_TABLE` y el llamador tiene la tabla tomada.
unsafe fn notify_parent_of_zombie(parent: *mut Process) {
    (*parent).sig_pending |= 1u64 << signals::SIGCHLD;
    signals::note_sigchld();
    if (*parent).state == ProcessState::Blocked
        || ((*parent).state == ProcessState::Running && (*parent).en_cpu == types::SIN_CPU) {
        (*parent).state = ProcessState::Ready;
    }
}

// ── [T-207] Liberación del espacio de direcciones al salir ──────────────────
//
// Un proceso con padre pasaba a Zombie con TODO su espacio (páginas, tablas,
// pila de usuario) hasta que el padre lo recogía: un padre que no recoge N
// hijos muertos retenía sus marcos. Ahora el trampolín de salida entrega el
// espacio aquí y el Zombie se queda sólo con su ficha (pid, estado de espera,
// tiempos, rusage, `rss_al_morir`, `liberados_al_salir`).
//
// Si en ese momento otra CPU sigue sobre ese CR3 (un hilo matado por
// `exit_group` que aún no ha muerto en su CPU) o queda otra ranura viva que
// lo usa, NO se espera: el espacio entra en `MM_PENDIENTES` y se reintenta
// en cada salida, recogida y fork hasta que nadie lo tiene. `process_exit`
// usa la misma cola: se acabó la espera activa de 2 s y la fuga «tablas
// huérfanas». Sólo con la cola llena se cae al camino antiguo.

/// Lo que hace falta para liberar un espacio de direcciones ya sin dueño.
#[derive(Clone, Copy)]
pub struct MmSuelto {
    /// Pid del Zombie que recibe la cuenta de marcos (0: nadie).
    pub pid: u64,
    pub cr3: u64,
    pub us_phys: usize,
    pub end_break: usize,
    pub mmap_end: usize,
    pub image_end: usize,
}

const MM_PENDIENTES_MAX: usize = 32;
static MM_PENDIENTES: Spinlock<[Option<MmSuelto>; MM_PENDIENTES_MAX]> = Spinlock::new([None; MM_PENDIENTES_MAX]);
/// Espacios que esperaron en la cola (para la traza y las pruebas).
pub static MM_DIFERIDOS: core::sync::atomic::AtomicU64 = core::sync::atomic::AtomicU64::new(0);

/// ¿Alguien sigue usando `cr3`? Otra CPU lo tiene cargado, esta CPU también,
/// o una ranura viva distinta de `excepto` lo lleva (hilos del grupo, un
/// líder estacionado por exec).
fn mm_en_uso(cr3: u64, excepto: u64) -> bool {
    if cr3 == 0 { return false; }
    if crate::arch::percpu::cr3_en_otra_cpu(cr3) || paging::read_cr3() == cr3 { return true; }
    let guard = PROCESS_TABLE.lock();
    guard.processes.iter().any(|p| unsafe {
        let q = p.as_ptr() as *const Process;
        (*q).state != ProcessState::Dead && (*q).pid != excepto && (*q).cr3 == cr3
    })
}

fn hueco_en_cola() -> bool {
    MM_PENDIENTES.lock().iter().any(|e| e.is_none())
}

/// Libera de verdad. BKL y nadie sobre `m.cr3`. Devuelve los marcos que volvieron
/// a la lista libre (los compartidos por COW que aún tienen otro dueño no).
fn liberar_mm(m: &MmSuelto) -> u64 {
    assert!(crate::arch::bkl::soy_dueno(), "liberar_mm requires BKL");
    assert!(paging::read_cr3() != m.cr3, "liberar_mm: espacio cargado en esta CPU");
    // Marcos devueltos por ESTA CPU (con el BKL y sin ceder la CPU): la
    // diferencia del contador global mezclaba lo que asignaban las demás.
    let antes = crate::mem::marcos::LIBERADOS_TOTAL.de_esta_cpu();
    let t_lib = crate::syscall::perfil_exec::tsc(); // [2.2.0] /proc/perfil_exec
    if m.us_phys != 0 {
        paging::liberar_marcos_usuario_contiguos(m.us_phys, USER_STACK_SIZE / PAGE_SIZE);
    }
    if m.end_break > PROGRAM_BREAK_BASE {
        paging::free_user_heap_pages(m.cr3, PROGRAM_BREAK_BASE, m.end_break);
    }
    if m.mmap_end > MMAP_BASE {
        paging::free_user_heap_pages(m.cr3, MMAP_BASE, m.mmap_end);
    }
    { let (lo, hi) = ventana_baja_libre(m.image_end); paging::free_user_pages_dispersos(m.cr3, lo, hi); } // [Fase B.4]
    { let (lo, hi) = pila_extendida(); paging::free_user_pages_dispersos(m.cr3, lo, hi); } // [T-004]
    paging::free_address_space(m.cr3);
    crate::syscall::perfil_exec::sumar(&crate::syscall::perfil_exec::SALIDAS, 1);
    crate::syscall::perfil_exec::sumar(&crate::syscall::perfil_exec::CICLOS_SALIDA_LIBERAR, crate::syscall::perfil_exec::tsc().wrapping_sub(t_lib));
    let n = crate::mem::marcos::LIBERADOS_TOTAL.de_esta_cpu().wrapping_sub(antes);
    if m.pid != 0 {
        anotar_liberados(m.pid, n);
        let (tot, libres, _, _) = crate::mem::marcos::estadisticas();
        let _linea = serial::process_line_block(); // [2.2.0] una sola linea; process_traces
        serial::write_str("PROC: zombie PID=");
        serial::write_usize(m.pid as usize);
        serial::write_str(" liberados=");
        serial::write_usize(n as usize);
        serial::write_str(" marcos_libres=");
        serial::write_usize(libres);
        serial::write_str("/");
        serial::write_usize(tot);
        serial::write_str("\n");
    }
    n
}

/// Suma `n` a la ficha del Zombie `pid`, si sigue ahí.
fn anotar_liberados(pid: u64, n: u64) {
    let guard = PROCESS_TABLE.lock();
    for p in &guard.processes {
        let q = p.as_ptr() as *mut Process;
        unsafe {
            if (*q).pid == pid && (*q).state != ProcessState::Dead {
                (*q).liberados_al_salir += n;
                break;
            }
        }
    }
}

/// Entrega un espacio sin dueño: se libera ya si nadie lo usa; si no, a la
/// cola. `Err(m)` sólo con la cola llena (el llamador decide). Con BKL.
pub fn entregar_mm(m: MmSuelto, excepto: u64) -> Result<(), MmSuelto> {
    if m.cr3 == 0 { return Ok(()); }
    if !mm_en_uso(m.cr3, excepto) {
        liberar_mm(&m);
        return Ok(());
    }
    let mut cola = MM_PENDIENTES.lock();
    match cola.iter_mut().find(|e| e.is_none()) {
        Some(h) => {
            *h = Some(m);
            drop(cola);
            MM_DIFERIDOS.fetch_add(1, core::sync::atomic::Ordering::Relaxed);
            let _linea = serial::process_line_block();
            serial::write_str("[T-207] espacio de PID=");
            serial::write_usize(m.pid as usize);
            serial::write_str(" en uso por otra CPU o hilo: a la cola de pendientes\n");
            Ok(())
        }
        None => Err(m),
    }
}

/// Reintenta la cola: libera los espacios que ya nadie usa. Con BKL (todos
/// los que tocan la cola lo tienen); barato si está vacía.
pub fn reintentar_mm_pendientes() {
    if !crate::arch::bkl::soy_dueno() { return; }
    let todos = {
        let mut cola = MM_PENDIENTES.lock();
        if cola.iter().all(|e| e.is_none()) { return; }
        core::mem::replace(&mut *cola, [None; MM_PENDIENTES_MAX])
    };
    // `mm_en_uso` toma PROCESS_TABLE: nunca con la cola tomada.
    for m in todos.iter().flatten() {
        if mm_en_uso(m.cr3, m.pid) {
            let mut cola = MM_PENDIENTES.lock();
            if let Some(h) = cola.iter_mut().find(|e| e.is_none()) { *h = Some(*m); }
        } else {
            liberar_mm(m);
        }
    }
}

/// [T-207] Desde el trampolín de salida, antes de publicar el Zombie: el
/// espacio de `pid` (líder con padre, no estacionado por exec) se libera ya o
/// pasa a la cola. Queda en la ranura la ficha: `maxrss_pag` (con el RSS
/// final), `rss_al_morir` y `liberados_al_salir`. Con la cola llena y el
/// espacio en uso no se toca nada: lo libera `process_exit` al recogerlo.
pub fn liberar_mm_al_salir(pid: u64) {
    assert!(crate::arch::bkl::soy_dueno(), "liberar_mm_al_salir requires BKL");
    reintentar_mm_pendientes();
    let datos = with_process(pid, |p| {
        if p.es_hilo || p.exec_retirando || p.exec_estacionado || p.cr3 == 0 { None }
        else { Some(MmSuelto {
            pid,
            cr3: p.cr3,
            us_phys: p.user_stack_phys,
            end_break: p.program_break_end.max(p.program_break),
            mmap_end: p.mmap_base,
            image_end: p.image_end,
        }) }
    }).flatten();
    let Some(m) = datos else { return };
    if mm_en_uso(m.cr3, pid) && !hueco_en_cola() { return; }
    // Último muestreo del RSS y los MAP_SHARED de fichero, con el espacio vivo.
    let rss = paginas_residentes(m.cr3);
    crate::syscall::cerrar_shared_mmaps(pid, m.cr3);
    {
        let guard = PROCESS_TABLE.lock();
        for p in &guard.processes {
            let q = p.as_ptr() as *mut Process;
            unsafe {
                if (*q).pid == pid && (*q).state != ProcessState::Dead {
                    if rss > (*q).maxrss_pag { (*q).maxrss_pag = rss; }
                    (*q).rss_al_morir = rss;
                    (*q).liberados_al_salir = 0;
                    // El Zombie ya no tiene espacio: nadie lo lee (ptrace,
                    // process_vm_readv, /proc) ni lo libera otra vez al recogerlo.
                    (*q).cr3 = 0;
                    (*q).cr3_compartido = 0;
                    (*q).user_stack_phys = 0;
                    break;
                }
            }
        }
    }
    // Sin espera: libre ya o a la cola (se comprobó arriba que hay hueco si
    // estaba en uso; nadie más toca la cola sin el BKL).
    let r = entregar_mm(m, pid);
    debug_assert!(r.is_ok());
    let _ = r;
}

pub fn process_exit(pid: u64, code: i32) {
    assert!(crate::arch::bkl::soy_dueno(), "process_exit requires BKL");
    // [2.2.0] Último muestreo del RSS antes de liberar la memoria (fuera de la
    // tabla: recorrer las tablas de páginas no debe retener su spinlock).
    let rss_final = with_process(pid, |p| if p.es_hilo { 0 } else { p.cr3 })
        .map(paginas_residentes).unwrap_or(0);
    // [T-247] Si tenía el teclado (`poll_key`), lo suelta y vacía el anillo.
    crate::syscall::release_keyboard(pid);
    // [T-112] Si tenía el framebuffer, la pantalla vuelve a la consola de texto.
    crate::ui::terminal_r3::soltar_pantalla(pid);
    // [T-112 L2] Si era la sesión de escritorio de init, la consola queda al frente.
    crate::ui::escritorio::al_terminar(pid);
    let guard = PROCESS_TABLE.lock();
    let (es_hilo, cr3, ks_base, us_phys, end_break, mmap_end, slot, image_end_fin) = {
        let mut ptr: *mut Process = core::ptr::null_mut();
        let mut sl = None;
        for (i, p) in guard.processes.iter().enumerate() {
            unsafe {
                let pp = p.as_ptr() as *mut Process;
                if (*pp).pid == pid && (*pp).state != ProcessState::Dead {
                    ptr = pp;
                    sl = Some(i);
                    break;
                }
            }
        }
        if ptr.is_null() {
            drop(guard);
            // [2.2.0] Traza del ciclo de vida: con process_traces a 0, sólo a dmesg.
            let _linea = crate::drivers::serial::process_line_block();
            serial::write_str("PROC: exit unknown PID=");
            serial::write_usize(pid as usize);
            serial::write_str("\n");
            return;
        }
        unsafe {
            assert!(salida_tiene_handoff((*ptr).en_cpu, (*ptr).kernel_stack_base, (*ptr).retiro_reclamando),
                "process_exit without exclusive retirement or stack handoff");
            let rsp: usize;
            core::arch::asm!("mov {}, rsp", out(reg) rsp, options(nomem, nostack, preserves_flags));
            let base = (*ptr).kernel_stack_base;
            assert!(base == 0 || !base.checked_add(KERNEL_STACK_SIZE)
                .map_or(true, |end| rsp >= base && rsp < end),
                "process_exit would release its active kernel stack");
        }
        unsafe {
            // [T-003] balance de marcos físicos al salir (detecta fugas); antes de
            // tomar la línea, que corta las interrupciones.
            let (tot, libres, pico, respaldo) = crate::mem::marcos::estadisticas();
            { // la línea se suelta al acabar: lo que sigue puede esperar a otras CPU
            let _linea = serial::process_line_block(); // [2.2.0] una sola linea; process_traces
            serial::write_str("PROC: exit PID=");
            serial::write_usize(pid as usize);
            serial::write_str(" name='");
            serial::write_str((*ptr).name_str());
            serial::write_str("' code=");
            serial::write_usize(code as usize);
            {
                serial::write_str(" marcos_libres="); serial::write_usize(libres);
                serial::write_str("/"); serial::write_usize(tot);
                serial::write_str(" pico="); serial::write_usize(pico);
                serial::write_str(" respaldo_heap="); serial::write_usize(respaldo as usize);
                // [T-041] Liberaciones rechazadas por no ser RAM del firmware.
                serial::write_str(" liberados_ignorados=");
                serial::write_usize(crate::mem::marcos::LIBERADOS_IGNORADOS.load(core::sync::atomic::Ordering::Relaxed) as usize);
            }
            if (*ptr).senales_excepcion > 0 { // [T-020]
                serial::write_str(" senales_por_excepcion="); serial::write_usize((*ptr).senales_excepcion as usize);
            }
            serial::write_str("\n");
            }

            // Capturar el tipo antes de limpiar la ranura: un hilo no posee
            // el CR3, la pila de usuario ni la imagen del líder. Leer es_hilo
            // después de ponerlo a false lo enviaba por la ruta de proceso
            // líder y liberaba esos recursos compartidos una segunda vez.
            let es_hilo_val = (*ptr).es_hilo;
            let cr3_val = (*ptr).cr3;
            let ks_val = (*ptr).kernel_stack_base;
            let us_val = (*ptr).user_stack_phys;
            let end_break = (*ptr).program_break_end.max((*ptr).program_break);
            let mmap_end = (*ptr).mmap_base;
            let image_end_val = (*ptr).image_end; // [Fase B.4]

            let ppid = (*ptr).ppid;
            // [2.2.0] El hijo recogido aporta la CPU de TODO su grupo (sus hilos
            // terminados incluidos) más la de sus propios hijos, como Linux.
            let u_ticks = (*ptr).utime + (*ptr).hilos_utime + (*ptr).cutime;
            let s_ticks = (*ptr).stime + (*ptr).hilos_stime + (*ptr).cstime;
            if !es_hilo_val && rss_final > (*ptr).maxrss_pag { (*ptr).maxrss_pag = rss_final; }
            let rss_hijo = (*ptr).maxrss_pag.max((*ptr).cmaxrss_pag);
            let ev_hijo = (*ptr).ev.mas(&(*ptr).hilos_ev).mas(&(*ptr).cev);
            // [2.2.0] Un hilo que termina deja su CPU en el líder del grupo: si
            // no, desaparecía de RUSAGE_SELF, de times() y del reloj del proceso.
            if es_hilo_val {
                let tg = (*ptr).tgid;
                for q in &guard.processes {
                    let lp = q.as_ptr() as *mut Process;
                    if (*lp).pid == tg && !(*lp).es_hilo && (*lp).state != ProcessState::Dead {
                        (*lp).hilos_utime += (*ptr).utime;
                        (*lp).hilos_stime += (*ptr).stime;
                        (*lp).hilos_ev.sumar(&(*ptr).ev);
                        break;
                    }
                }
            }
            (*ptr).utime = 0; (*ptr).stime = 0;
            (*ptr).hilos_utime = 0; (*ptr).hilos_stime = 0;
            (*ptr).ev = Default::default(); (*ptr).hilos_ev = Default::default();
            if ppid != 0 {
                for p_parent in &guard.processes {
                    let parent_p = p_parent.as_ptr() as *mut Process;
                    if (*parent_p).pid == ppid && (*parent_p).state != ProcessState::Dead {
                        (*parent_p).cutime += u_ticks;
                        (*parent_p).cstime += s_ticks;
                        if rss_hijo > (*parent_p).cmaxrss_pag { (*parent_p).cmaxrss_pag = rss_hijo; }
                        (*parent_p).cev.sumar(&ev_hijo);
                        // Notificación SIGCHLD al progenitor (POSIX)
                        (*parent_p).sig_pending |= 1u64 << 17;
                        signals::note_sigchld();
                        break;
                    }
                }
            }

            (*ptr).state = ProcessState::Dead;
            (*ptr).pid = 0;
            (*ptr).pgid = 0;
            (*ptr).sid = 0;
            (*ptr).ctty = 0;
            (*ptr).umask = 0o022;
            (*ptr).sig_actions = [0usize; 65];
            (*ptr).sig_flags = [0u32; 65];
            (*ptr).sig_masks = [0u64; 65];
            (*ptr).sig_restorers = [0usize; 65];
            (*ptr).sig_src = [types::SigOrigen::default(); 65];
            (*ptr).sig_rt_n = 0;
            temporizadores::borrar_todos(&mut *ptr);
            (*ptr).sig_blocked = 0;
            (*ptr).sig_suspend_activo = false;
            (*ptr).espera_interrumpible = crate::process::ESPERA_NO;
            (*ptr).sig_pending = 0;
            (*ptr).niceness = 0;
            (*ptr).rlimit_nofile = MAX_FDS as u64;
            (*ptr).rlimit_nofile_max = MAX_FDS as u64;
            (*ptr).rlim_fijados = 0;
            (*ptr).cr3 = 0;
            (*ptr).cr3_compartido = 0;
            (*ptr).kernel_stack_base = 0;
            (*ptr).kernel_stack_top = 0;
            (*ptr).user_stack_phys = 0;
            (*ptr).es_hilo = false;
            (*ptr).tgid = 0;
            (*ptr).clear_child_tid = 0;
            (*ptr).lider_salio = false;

            (es_hilo_val, cr3_val, ks_val, us_val, end_break, mmap_end, sl, image_end_val)
        }
    };
    drop(guard);
    // Profiling cleanup only after the handoff contract has been validated,
    // and outside PROCESS_TABLE to avoid adding a nested lock order.
    crate::system::devsuite::forget_process(pid);


    // [T-190] Normalmente ya los recogió el trampolín de salida; aquí quedan
    // los de los caminos que no pasan por él (hilos desmontados en remoto).
    recoger_huerfanos(pid);

    if let Some(s) = slot {
        crate::ipc::cleanup_process(s);
    }

    // [T-207] Esta ranura ya está muerta (y su CPU, si salía por el trampolín,
    // ya dejó su CR3): quizá era lo único que retenía un espacio pendiente.
    reintentar_mm_pendientes();

    if es_hilo {
        // [T-005] Un hilo no posee el espacio de direcciones ni la pila de
        // usuario: sólo se libera su kernel stack, y se hace en DIFERIDO porque
        // `exit` de un hilo llega aquí ejecutando sobre esa misma pila (la
        // libera el siguiente hilo/proceso que muera).
        liberar_pila_huerfana_pendiente();
        diferir_pila(ks_base);
        return;
    }
    liberar_pila_huerfana_pendiente();

    kernel_stack::release(ks_base);


    // [2.2.0] Los `MAP_SHARED` de fichero que el proceso no desmapeó se escriben
    // de vuelta (en Linux ya estarían en la caché de páginas) y sus registros se
    // olvidan: antes se perdían esas escrituras y el registro quedaba vivo con
    // un pid que otro proceso podía heredar.
    if cr3 != 0 { crate::syscall::cerrar_shared_mmaps(pid, cr3); }

    // [FRENTE C] Si el espacio de direcciones que muere es el que está cargado
    // en CR3 (proceso sin padre que reaprovechar, p. ej. lanzado con `run`),
    // antes se saltaba la liberación entera: tablas, montículo e imagen
    // quedaban huérfanos para siempre. Ahora se conmuta al espacio maestro del
    // núcleo (que mapea todo lo que el kernel necesita, incluida esta pila) y
    // se libera igual que cuando lo reaprovecha el padre.
    let mut cr3_liberable = cr3 != 0;
    if cr3_liberable && cr3 == paging::read_cr3() {
        let maestro = paging::KERNEL_CR3.load(core::sync::atomic::Ordering::SeqCst);
        if maestro != 0 && maestro != cr3 {
            paging::write_cr3(maestro);
        } else {
            cr3_liberable = false;
        }
    }
    // [T-025 E3d] Nunca liberar unas tablas que otra CPU tiene cargadas: al
    // `exit_group` de la JVM, un hilo con SIGKILL pendiente seguía en el AP
    // sobre este CR3 (lo termina su propia CPU); el BSP liberaba las tablas,
    // se reutilizaban, y el AP fallaba en el núcleo al tocar la LAPIC
    // (#PF CR2=0xFEE000B0 en `ipi_handler_rust`, 17000 veces en cascada).
    // [T-207] Ya no se espera: si otra CPU (o una ranura viva) lo usa, el
    // espacio va a la cola de pendientes y se libera en cuanto lo sueltan.
    // Antes se esperaba hasta 2 s girando y, al vencer, las tablas quedaban
    // huérfanas para siempre. Sólo con la cola llena se vuelve a ese camino.
    if cr3_liberable {
        let m = MmSuelto { pid: 0, cr3, us_phys, end_break, mmap_end, image_end: image_end_fin };
        if let Err(m) = entregar_mm(m, 0) {
            let d_cgn = crate::arch::bkl::soltar_todo();
            let rf: u64; unsafe { core::arch::asm!("pushfq; pop {}", out(reg) rf, options(nomem)); }
            let t0 = crate::time::pit::ticks();
            unsafe { core::arch::asm!("sti", options(nomem, nostack)); }
            while crate::arch::percpu::cr3_en_otra_cpu(cr3) && crate::time::pit::ticks().wrapping_sub(t0) < 200 {
                core::hint::spin_loop();
            }
            if rf & (1 << 9) == 0 { unsafe { core::arch::asm!("cli", options(nomem, nostack)); } }
            crate::arch::bkl::retomar(d_cgn);
            if mm_en_uso(cr3, 0) {
                serial::write_str("[E3d] exit PID=");
                serial::write_usize(pid as usize);
                serial::write_str(": cola de pendientes llena y otra CPU sigue sobre su CR3 tras 2 s; tablas huerfanas (no se liberan)\n");
            } else {
                liberar_mm(&m);
            }
        }
    }
}

// ── FD helpers ───────────────────────────────────────────────────────────

pub fn fd_clone_entry(entry: &FdEntry) -> FdEntry {
    match entry.fd_type {
        FdType::FsFile(info) => crate::syscall::cerrojos::retener_ofd(info.ofd),
        FdType::PipeRead(id) => {
            let mut ptab = PIPE_TABLE.lock();
            if let Some(p) = ptab.pipes.get_mut(id as usize) {
                p.readers += 1;
            }
        }
        FdType::PipeWrite(id) => {
            let mut ptab = PIPE_TABLE.lock();
            if let Some(p) = ptab.pipes.get_mut(id as usize) {
                p.writers += 1;
            }
        }
        FdType::Socket(sock_id) => {
            crate::net::socket::socket_retain(sock_id);
        }
        FdType::SocketPairEnd { read_pipe, write_pipe } => {
            let mut ptab = PIPE_TABLE.lock();
            if let Some(p) = ptab.pipes.get_mut(read_pipe as usize) {
                p.readers += 1;
            }
            if let Some(p) = ptab.pipes.get_mut(write_pipe as usize) {
                p.writers += 1;
            }
        }
        FdType::Device(info) if info.dev_type == DeviceType::Drm => {
            crate::drivers::gpu::drm_device::retener_archivo(info.pos);
        }
        FdType::EventFd(id) => {
            eventfd_retain(id);
        }
        FdType::Epoll(id) => {
            epoll_retain(id);
        }
        FdType::TimerFd(id) => {
            timerfd_retain(id);
        }
        FdType::SignalFd(id) => {
            signalfd_retain(id);
        }
        FdType::PtyMaster(id) | FdType::PtySlave(id) => {
            pty_retain(id);
        }
        FdType::Mq(id) => {
            mq_retain(id);
        }
        FdType::Fanotify(id) => {
            fanotify_retain(id);
        }
        FdType::Inotify(id) => {
            inotify_retain(id);
        }
        _ => {}
    }
    *entry
}

/// [T-005] Ranura del líder del grupo de hilos de `p` (el propio `p` si no
/// es un hilo o si el líder ya no existe).
pub fn lider_raw(p: *mut Process) -> *mut Process {
    unsafe {
        if p.is_null() || !(*p).es_hilo { return p; }
        let tgid = (*p).tgid;
        let Some(guard) = PROCESS_TABLE.try_lock() else {
            // Sin el cerrojo (reentrada desde una IRQ) se recorre igual: la
            // tabla es estática y sólo se lee `pid`/`state`.
            return buscar_lider_sin_cerrojo(p, tgid);
        };
        for q in &guard.processes {
            let qp = q.as_ptr() as *mut Process;
            if (*qp).pid == tgid && (*qp).state != ProcessState::Dead && !(*qp).es_hilo {
                return qp;
            }
        }
        p
    }
}

unsafe fn buscar_lider_sin_cerrojo(p: *mut Process, tgid: u64) -> *mut Process {
    let tabla = &*PROCESS_TABLE.as_mut_ptr();
    for q in &tabla.processes {
        let qp = q.as_ptr() as *mut Process;
        if (*qp).pid == tgid && (*qp).state != ProcessState::Dead && !(*qp).es_hilo {
            return qp;
        }
    }
    p
}

/// [T-005] Proceso que posee el espacio de direcciones del hilo en curso
/// (brk, mmap, imagen): el líder si el actual es un hilo.
pub fn proceso_memoria() -> Option<&'static mut Process> {
    let cur = unsafe { current_raw() };
    if cur.is_null() { return None; }
    Some(unsafe { &mut *lider_raw(cur) })
}

/// [T-005] Tabla de descriptores efectiva: los hilos comparten la del líder
/// (`CLONE_FILES`), así un `open` en un hilo es visible en todos y un `close`
/// cierra para todos, como en Linux.
pub fn tabla_fds(proc: &Process) -> &'static mut [Option<FdEntry>; MAX_FDS] {
    let p = proc as *const Process as *mut Process;
    unsafe { &mut (*lider_raw(p)).fds }
}

/// [T-005] `true` si `pid` es el líder de un grupo con otros hilos vivos.
pub fn tiene_hilos_vivos(tgid: u64) -> bool {
    hilos_del_grupo(tgid, 0) > 0
}

/// [T-005] Número de hilos secundarios vivos del grupo `tgid`, sin contar
/// `excepto`.
/// [2.2.0] Páginas de usuario residentes (presentes de verdad) en el espacio
/// `cr3`. Sólo con el BKL: munmap/execve/exit liberan tablas bajo él, y sin él
/// el recorrido podría leer una tabla ya devuelta. Sin BKL devuelve 0 (no se
/// inventa un valor). Se llama sin la tabla de procesos tomada.
pub fn paginas_residentes(cr3: u64) -> u64 {
    if cr3 == 0 || !crate::arch::bkl::soy_dueno() { return 0; }
    paging::contar_paginas_usuario_presentes(cr3)
}

/// [2.2.0] Contabilidad de un grupo de hilos (ticks de 10 ms y páginas).
#[derive(Clone, Copy, Default)]
pub struct UsoGrupo {
    /// Líder + hilos vivos + hilos ya terminados.
    pub utime: u64,
    pub stime: u64,
    /// Hijos recogidos (con sus grupos y sus propios hijos).
    pub cutime: u64,
    pub cstime: u64,
    pub maxrss_pag: u64,
    pub cmaxrss_pag: u64,
    pub cr3: u64,
    /// Cambios de contexto y fallos del grupo (como `utime`) y de los hijos.
    pub ev: Eventos,
    pub cev: Eventos,
}

/// [2.2.0] Uso del grupo `tgid`; `None` si su líder no existe.
pub fn uso_grupo(tgid: u64) -> Option<UsoGrupo> {
    let guard = PROCESS_TABLE.lock();
    let mut r = UsoGrupo::default();
    let mut hallado = false;
    for q in &guard.processes {
        let qp = q.as_ptr() as *const Process;
        unsafe {
            if (*qp).pid == 0 || (*qp).state == ProcessState::Dead { continue; }
            if (*qp).pid == tgid && !(*qp).es_hilo {
                hallado = true;
                r.utime += (*qp).utime + (*qp).hilos_utime;
                r.stime += (*qp).stime + (*qp).hilos_stime;
                r.cutime = (*qp).cutime;
                r.cstime = (*qp).cstime;
                r.maxrss_pag = (*qp).maxrss_pag;
                r.cmaxrss_pag = (*qp).cmaxrss_pag;
                r.cr3 = (*qp).cr3;
                r.ev.sumar(&(*qp).ev);
                r.ev.sumar(&(*qp).hilos_ev);
                r.cev = (*qp).cev;
            } else if (*qp).es_hilo && (*qp).tgid == tgid {
                r.utime += (*qp).utime;
                r.stime += (*qp).stime;
                r.ev.sumar(&(*qp).ev);
            }
        }
    }
    if hallado { Some(r) } else { None }
}

/// [2.2.0] Grupo de hilos (tgid) de la tarea actual.
pub fn tgid_actual() -> u64 {
    let guard = PROCESS_TABLE.lock();
    guard.current_process_ref().map(|p| if p.es_hilo { p.tgid } else { p.pid }).unwrap_or(0)
}

/// [2.2.0] Sube la marca de agua de RSS del líder `tgid` con `paginas` (un
/// muestreo recién hecho) y devuelve la marca resultante.
pub fn anotar_rss(tgid: u64, paginas: u64) -> u64 {
    with_process_mut(tgid, |p| {
        if paginas > p.maxrss_pag { p.maxrss_pag = paginas; }
        p.maxrss_pag
    }).unwrap_or(paginas)
}

/// [2.2.0] Muestreo del RSS del grupo actual sobre el espacio `cr3` antes de
/// que baje (munmap grande, execve): la marca de agua no pierde el pico.
pub fn muestrear_rss_actual(cr3: u64) {
    let tg = tgid_actual();
    if tg == 0 { return; }
    let n = paginas_residentes(cr3);
    let _ = anotar_rss(tg, n);
}

pub fn hilos_del_grupo(tgid: u64, excepto: u64) -> usize {
    // [E3d] cerrojo real: con `try_lock`, la contención de otra CPU devolvía "0 hilos"
    // y el líder cerraba el proceso con hilos vivos (T-005 pthread_exit en main).
    let guard = PROCESS_TABLE.lock();
    let mut n = 0;
    for q in &guard.processes {
        let qp = q.as_ptr() as *const Process;
        unsafe {
            if (*qp).es_hilo && (*qp).tgid == tgid && (*qp).pid != excepto
                && (*qp).pid != 0 && (*qp).state != ProcessState::Dead { n += 1; }
        }
    }
    n
}

/// [T-005] PIDs (tids) de los hilos secundarios vivos del grupo, hasta 64.
pub fn tids_del_grupo(tgid: u64, excepto: u64, salida: &mut [u64; 64]) -> usize {
    // [E3d] cerrojo real: con `try_lock`, la contención de otra CPU devolvía "0 hilos"
    // y el líder cerraba el proceso con hilos vivos (T-005 pthread_exit en main).
    let guard = PROCESS_TABLE.lock();
    let mut n = 0;
    for q in &guard.processes {
        let qp = q.as_ptr() as *const Process;
        unsafe {
            if (*qp).es_hilo && (*qp).tgid == tgid && (*qp).pid != excepto
                && (*qp).pid != 0 && (*qp).state != ProcessState::Dead {
                if n < 64 { salida[n] = (*qp).pid; n += 1; }
            }
        }
    }
    n
}

/// [T-005] Crea un hilo del proceso actual: misma CR3 (sin copiar nada),
/// misma tabla de descriptores, pila de usuario `child_stack` provista por
/// la libc, TLS propio (`FS_BASE = tls`), kernel stack propio. Devuelve el
/// tid. El hilo arranca en la instrucción siguiente al `syscall` con RAX=0.
pub fn process_clone_thread(parent_rsp: u64, child_stack: usize, tls: u64,
                            set_child_tid: usize, clear_child_tid: usize) -> Option<u64> {
    // BKL spans this check through publication: an exec claim cannot enter
    // between checking the group token and making the new thread Ready.
    assert!(crate::arch::bkl::soy_dueno(), "clone thread requires BKL");
    let parent_ptr = unsafe { current_raw() };
    if parent_ptr.is_null() || child_stack == 0 { return None; }
    let parent = unsafe { &*parent_ptr };
    let lider = unsafe { &*lider_raw(parent_ptr) };

    {
        let _tabla_exec = PROCESS_TABLE.lock();
        if lider.exec_transaccion != 0 {
            #[cfg(portix_tlb_fault_test)]
            EXEC_TEST_RECHAZADO.store(true, core::sync::atomic::Ordering::SeqCst);
            return None; // sys_clone/clone3 translate this to EAGAIN
        }
    }
    // [2.2.0] Desde aquí el espacio puede tener dos hilos: sus fallos de página
    // dejan el camino sin el cerrojo grande (ver `cr3_compartido`).
    unsafe { (*lider_raw(parent_ptr)).cr3_compartido = parent.cr3; }

    let (slot, tid) = alloc_slot_and_pid()?;

    // [T-251] Pila de núcleo con página de guarda (process/kernel_stack.rs).
    let kernel_stack = kernel_stack::allocate()?;
    let ks_base = kernel_stack.base;
    let ks_top = kernel_stack.top;

    let child_kernel_rsp = unsafe {
        let frame_size = if parent.kernel_stack_top > (parent_rsp as usize)
            && parent.kernel_stack_top - (parent_rsp as usize) <= KERNEL_STACK_SIZE
            && parent.kernel_stack_top - (parent_rsp as usize) >= 416
        {
            parent.kernel_stack_top - (parent_rsp as usize)
        } else {
            416
        };
        let child_rsp_ptr = (ks_top - frame_size) as *mut u8;
        core::ptr::copy_nonoverlapping(parent_rsp as *const u8, child_rsp_ptr, frame_size);
        *((child_rsp_ptr as usize + 256) as *mut u64) = 0;                 // RAX = 0 en el hijo
        *((child_rsp_ptr as usize + 400) as *mut u64) = child_stack as u64; // RSP = pila del hilo
        child_rsp_ptr as u64
    };

    // También para hilos compartidos: el nuevo hilo no debe ejecutar ni salir
    // antes de que CHILD_SETTID/CLEARTID se hayan establecido.
    if set_child_tid != 0 {
        let _ = paging::write_remote_user(parent.cr3, set_child_tid, &(tid as i32).to_le_bytes());
    }
    let mut guard = PROCESS_TABLE.lock();
    let child = unsafe { &mut *guard.processes[slot].as_mut_ptr() };

    child.pid = tid;
    unsafe { crate::arch::fpu::heredar(child); }
    child.ppid = 0;                 // no es hijo de nadie: no se espera con waitpid ni manda SIGCHLD
    child.tgid = lider.pid;
    child.es_hilo = true;
    child.clear_child_tid = clear_child_tid as u64;
    child.lider_salio = false;
    child.en_cpu = crate::process::types::SIN_CPU;
    child.state = ProcessState::Ready;
    child.name = parent.name;
    child.name_len = parent.name_len;
    child.exe_path = parent.exe_path;
    child.exe_len = parent.exe_len;
    child.cr3 = parent.cr3;         // MISMO espacio de direcciones
    child.kernel_stack_base = ks_base;
    child.kernel_stack_top = ks_top;
    child.kernel_rsp = child_kernel_rsp;
    child.user_stack_phys = 0;      // la pila la puso la libc con mmap: no es del núcleo
    child.user_rsp = child_stack as u64;
    child.user_rip = parent.user_rip;
    child.exit_code = 0;
    child.term_signal = 0;
    child.ticks_used = 0;
    child.sleep_until = 0;
    child.ring3_ret_rsp = 0;
    child.ring3_ret_addr = 0;
    const NONE: Option<FdEntry> = None;
    child.fds = [NONE; MAX_FDS];    // nunca se usa: `tabla_fds` redirige al líder
    child.program_break = lider.program_break;
    child.program_break_end = lider.program_break_end;
    child.mmap_base = lider.mmap_base;
    child.image_end = lider.image_end;
    crate::system::devsuite::reset_process(child.pid);
    child.cwd = lider.cwd;
    child.cwd_len = lider.cwd_len;
    child.raiz = lider.raiz;
    child.raiz_len = lider.raiz_len;
    child.uid = parent.uid;
    child.gid = parent.gid;
    child.euid = parent.euid;
    child.egid = parent.egid;
    child.pgid = parent.pgid;
    child.sid = parent.sid;
    child.ctty = parent.ctty;
    child.umask = parent.umask;
    child.sig_actions = parent.sig_actions;   // CLONE_SIGHAND: misma disposición
    child.sig_flags = parent.sig_flags;
    child.sig_masks = parent.sig_masks;
    child.sig_restorers = parent.sig_restorers;
    child.sig_src = parent.sig_src;
    child.sig_rt_n = 0;
    child.sig_blocked = parent.sig_blocked;
    child.sig_suspend_activo = false;
    child.espera_interrumpible = crate::process::ESPERA_NO;
    child.sig_suspend_prev = 0;
    child.sig_pending = 0;
    child.niceness = parent.niceness;
    child.rlimit_nofile = parent.rlimit_nofile;
    child.rlimit_nofile_max = parent.rlimit_nofile_max;
    child.rlim = parent.rlim; // [T-172] se heredan, como en Linux
    child.rlim_fijados = parent.rlim_fijados;
    child.utime = 0;
    child.stime = 0;
    child.cutime = 0;
    child.cstime = 0;
    child.hilos_utime = 0;
    child.hilos_stime = 0;
    child.maxrss_pag = 0;
    child.cmaxrss_pag = 0;
    child.rss_al_morir = 0;
    child.liberados_al_salir = 0;
    child.ev = Default::default();
    child.hilos_ev = Default::default();
    child.cev = Default::default();
    child.groups = parent.groups;
    child.ngroups = parent.ngroups;
    child.suid = parent.suid;
    child.sgid = parent.sgid;
    child.fsuid_desvio = parent.fsuid_desvio;
    child.fsgid_desvio = parent.fsgid_desvio;
    child.alarm_ticks = 0;
    temporizadores::borrar_todos(child);
    child.robust_list_head = 0;
    child.robust_list_len = 0;
    child.personalidad = parent.personalidad;
    child.ioprio = parent.ioprio;
    child.mempol_modo = parent.mempol_modo;
    child.mempol_nodos = parent.mempol_nodos;
    child.sueno_fin = 0;
    child.sueno_rem = 0;
    child.sueno_req = 0;
    child.sueno_nr = 0;
    child.sueno_reinicio = false;
    child.sys_rebobinada = false;
    child.eintr_restart_rip = 0;
    child.itimer_real_intervalo = 0;
    child.itimer_virt = [0; 2];
    child.itimer_prof = [0; 2];
    child.affinity_mask = parent.affinity_mask;
    child.last_cpu = parent.last_cpu;
    child.fs_base = tls;
    child.gs_base = parent.gs_base;
    child.ptrace_traced = false;
    child.ptrace_tracer = 0;
    child.ptracer_autorizado = 0;
    child.child_subreaper = false;
    child.ptrace_singlestep = false;
    child.ptrace_engaged = false;
    child.stop_signal = 0;
    child.stop_reported = false;
    child.stop_addr = 0;
    child.stop_dr6 = 0;
    child.watch_count = 0;
    child.bp_cond_count = 0;
    child.bp_cond_rearm = 0xFF;
    child.bp_cond_ignore = [0u32; 4];
    child.watch_addr = [0u64; 4];
    child.watch_len = [0u8; 4];
    child.watch_rw = [0u8; 4];
    child.regs = parent.regs;
    child.regs.rax = 0;
    drop(guard);

    { let _linea = crate::drivers::serial::process_line_block(); // [2.2.0] una sola linea; process_traces
        serial::write_str("[T-005] hilo tid=");
        serial::write_usize(tid as usize);
        serial::write_str(" del proceso ");
        serial::write_usize(lider.pid as usize);
        serial::write_str(" pila=0x");
        serial::write_hex(child_stack);
        serial::write_str(" tls=0x");
        serial::write_hex(tls as usize);
        serial::write_str("\n");
    }
    Some(tid)
}

/// Request leader closure by identity. Never publish a remote Zombie: only
/// the leader's own trampoline may hand off its stack/CR3 and notify parent.
pub fn solicitar_cierre_lider(pid: u64, code: i32, term_signal: u8) {
    assert!(crate::arch::bkl::soy_dueno(), "leader closure requires BKL");
    let cpu = {
        let guard = PROCESS_TABLE.lock();
        let mut owner = None;
        let mut found = false;
        for slot in &guard.processes {
            let p = slot.as_ptr() as *mut Process;
            unsafe {
                if (*p).pid != pid || (*p).state == ProcessState::Dead { continue; }
                if (*p).es_hilo || (*p).state == ProcessState::Zombie || (*p).retiro_reclamando { return; }
                (*p).lider_salio = true;
                (*p).exit_code = code;
                (*p).term_signal = term_signal;
                (*p).salir_solo = true;
                (*p).sig_pending |= 1u64 << (signals::SIGKILL as u64);
                if matches!((*p).state, ProcessState::Blocked | ProcessState::Stopped) {
                    (*p).state = ProcessState::Ready;
                    (*p).sleep_until = 0;
                }
                owner = if (*p).en_cpu != types::SIN_CPU {
                    Some((*p).en_cpu as usize)
                } else { cpu_que_ejecuta(pid) };
                found = true;
                break;
            }
        }
        if !found { return; }
        owner
    };
    crate::syscall::futex::retirar(pid);
    if let Some(cpu) = cpu {
        #[cfg(portix_tlb_fault_test)]
        if DISPATCH_TEST_LEADER.load(core::sync::atomic::Ordering::SeqCst)
            && DISPATCH_TEST_HELD.load(core::sync::atomic::Ordering::SeqCst) == pid {
            assert_ne!(crate::arch::percpu::por_indice(cpu).pid_actual.load(core::sync::atomic::Ordering::SeqCst), pid);
            {
                let guard = PROCESS_TABLE.lock();
                let p = guard.processes.iter().find_map(|slot| {
                    let p = unsafe { &*slot.as_ptr() };
                    if p.pid == pid { Some(p) } else { None }
                }).expect("leader detached before own handoff");
                assert!(!p.es_hilo && p.ppid != 0 && p.state != ProcessState::Zombie);
                assert_eq!(p.en_cpu as usize, cpu);
                assert!(p.kernel_stack_base != 0 && !p.retiro_reclamando);
                assert!(p.salir_solo && p.lider_salio && p.term_signal == term_signal);
                assert!(p.sig_pending & (1u64 << signals::SIGKILL) != 0);
            }
            serial::write_str("[T033-LEADER-DISPATCH] reserved=1 pid_unpublished=1 zombie=0 stack_owned=1 signal=1\n");
            DISPATCH_TEST_RELEASE.store(true, core::sync::atomic::Ordering::SeqCst);
        }
        let apic = crate::arch::smp::apic_id_de(cpu);
        if apic != u32::MAX { let _ = crate::arch::smp::send_ipi(apic as u8, crate::arch::smp::IPI_VECTOR_RESCHEDULE); }
    }
    // Unowned leaders remain schedulable. Console eligibility already confines
    // their continuation to BSP; children can resume on an eligible CPU.
}

/// [T-017] Espera, con el cerrojo grande suelto e IF=1, a que `cond` sea
/// cierta o pasen `max_ticks` del PIT. Devuelve `true` si se cumplió.
fn esperar_sin_cgn(max_ticks: u64, mut cond: impl FnMut() -> bool) -> bool {
    if cond() { return true; }
    let d_cgn = crate::arch::bkl::soltar_todo();
    let rf: u64; unsafe { core::arch::asm!("pushfq; pop {}", out(reg) rf, options(nomem)); }
    let t0 = crate::time::pit::ticks();
    unsafe { core::arch::asm!("sti", options(nomem, nostack)); }
    let mut ok = false;
    while crate::time::pit::ticks().wrapping_sub(t0) < max_ticks {
        if cond() { ok = true; break; }
        core::hint::spin_loop();
    }
    if rf & (1 << 9) == 0 { unsafe { core::arch::asm!("cli", options(nomem, nostack)); } }
    crate::arch::bkl::retomar(d_cgn);
    ok || cond()
}

static EXEC_TOKEN: core::sync::atomic::AtomicU64 = core::sync::atomic::AtomicU64::new(1);

// This guard stores a unique value, never a pointer to a reusable Process slot.
pub struct ExecTransaccion { token: u64 }
impl ExecTransaccion { pub fn token(&self) -> u64 { self.token } }
impl Drop for ExecTransaccion {
    fn drop(&mut self) {
        let guard = PROCESS_TABLE.lock();
        for slot in &guard.processes {
            let p = slot.as_ptr() as *mut Process;
            unsafe { if (*p).exec_transaccion == self.token { (*p).exec_transaccion = 0; } }
        }
    }
}

pub fn iniciar_exec() -> Result<ExecTransaccion, i64> {
    let guard = PROCESS_TABLE.lock();
    let pid = crate::arch::percpu::pid_actual();
    let mut grupo = 0;
    for slot in &guard.processes {
        let p = unsafe { &*slot.as_ptr() };
        if p.pid == pid && p.state != ProcessState::Dead {
            grupo = if p.es_hilo { p.tgid } else { p.pid }; break;
        }
    }
    if grupo == 0 { return Err(-3); }
    for slot in &guard.processes {
        let p = slot.as_ptr() as *mut Process;
        unsafe { if (*p).pid == grupo && !(*p).es_hilo && (*p).state != ProcessState::Dead {
            if (*p).exec_transaccion != 0 {
                #[cfg(portix_tlb_fault_test)]
                EXEC_TEST_RECHAZADO.store(true, core::sync::atomic::Ordering::SeqCst);
                return Err(-11);
            }
            let token = EXEC_TOKEN.fetch_add(1, core::sync::atomic::Ordering::SeqCst);
            assert!(token != 0, "exec transaction token exhausted");
            (*p).exec_transaccion = token;
            return Ok(ExecTransaccion { token });
        } }
    }
    Err(-3)
}

#[cfg(portix_tlb_fault_test)]
static EXEC_TEST_RECHAZADO: core::sync::atomic::AtomicBool = core::sync::atomic::AtomicBool::new(false);
#[cfg(portix_tlb_fault_test)]
pub fn exec_test_retener_propiedad() -> i64 {
    let _owner = match iniciar_exec() { Ok(g) => g, Err(e) => return e };
    EXEC_TEST_RECHAZADO.store(false, core::sync::atomic::Ordering::SeqCst);
    if esperar_sin_cgn(200, || EXEC_TEST_RECHAZADO.load(core::sync::atomic::Ordering::SeqCst)) { 0 } else { -11 }
}
#[cfg(portix_tlb_fault_test)]
pub fn exec_test_propiedad_ocupada() -> bool {
    let cur = unsafe { current_raw() };
    let l = lider_raw(cur);
    if l.is_null() { return false; }
    let _guard = PROCESS_TABLE.lock();
    unsafe { (*l).exec_transaccion != 0 }
}

#[cfg(portix_tlb_fault_test)]
static EXEC_TEST_SIN_ACUSE: core::sync::atomic::AtomicBool = core::sync::atomic::AtomicBool::new(false);
#[cfg(portix_tlb_fault_test)]
pub fn exec_test_sin_acuse() { EXEC_TEST_SIN_ACUSE.store(true, core::sync::atomic::Ordering::SeqCst); }

pub fn exec_retiro_permitido() -> bool {
    #[cfg(portix_tlb_fault_test)]
    if EXEC_TEST_SIN_ACUSE.load(core::sync::atomic::Ordering::SeqCst) { return false; }
    true
}

// PROCESS_TABLE excludes scheduler selection while observing/parking an
// inactive leader. An active one acknowledges in the exit trampoline.
fn exec_lider_acusado(tgid: u64, token: u64) -> bool {
    let guard = PROCESS_TABLE.lock();
    for slot in &guard.processes {
        let p = slot.as_ptr() as *mut Process;
        unsafe {
            if (*p).pid != tgid { continue; }
            if (*p).exec_transaccion != token { return false; }
            if !(*p).exec_estacionado && (*p).exec_retirando
                && (*p).en_cpu == types::SIN_CPU
                && !crate::arch::percpu::pid_en_otra_cpu(tgid)
                && exec_retiro_permitido() {
                (*p).exec_estacionado = true;
                (*p).espera_interrumpible = crate::process::ESPERA_NO; // [T-190] espera interna: ninguna señal la toca
                (*p).state = ProcessState::Blocked;
                (*p).sleep_until = 0;
            }
            return (*p).exec_estacionado && !crate::arch::percpu::pid_en_otra_cpu(tgid);
        }
    }
    false
}

fn exec_solicitar_retiro_lider(tgid: u64, token: u64) -> Result<(), i64> {
    // Caller holds BKL. No SIGKILL, exit status, fds or user context changed.
    {
        let guard = PROCESS_TABLE.lock();
        let mut found = false;
        for slot in &guard.processes {
            let l = slot.as_ptr() as *mut Process;
            unsafe { if (*l).pid == tgid {
                if (*l).exec_transaccion != token { return Err(-11); }
                (*l).exec_retirando = true;
                found = true;
                break;
            } }
        }
        if !found { return Err(-3); }
    }
    if let Some(cpu) = cpu_que_ejecuta(tgid) {
        let apic = crate::arch::smp::apic_id_de(cpu);
        if apic != u32::MAX { let _ = crate::arch::smp::send_ipi(apic as u8, crate::arch::smp::IPI_VECTOR_RESCHEDULE); }
    }
    let observado = esperar_sin_cgn(200, || exec_lider_acusado(tgid, token));
    // Do not rely on the wait helper's cached success: verify token and ack
    // again after reacquiring BKL, before the identity is adopted.
    let ok = observado && exec_lider_acusado(tgid, token);
    // BKL has been reacquired: deliver_pending rechecks the request under BKL
    // before entering the irreversible trampoline. A cancelled request cannot
    // produce a late acknowledgement/park after returning EAGAIN.
    if !ok {
        let guard = PROCESS_TABLE.lock();
        for slot in &guard.processes {
            let l = slot.as_ptr() as *mut Process;
            unsafe { if (*l).pid == tgid {
                assert!((*l).exec_transaccion == token, "exec cancellation by non-owner");
                assert!(!(*l).exec_estacionado, "exec cancellation after acknowledgement");
                (*l).exec_retirando = false;
                break;
            } }
        }
    }
    #[cfg(portix_tlb_fault_test)]
    EXEC_TEST_SIN_ACUSE.store(false, core::sync::atomic::Ordering::SeqCst);
    if ok { Ok(()) } else {
        serial::write_str("[EXEC] leader retirement cancelled before acknowledgement\n");
        Err(-11)
    }
}

/// Retire siblings before exec. A secondary caller requests cancellable,
/// cooperative leader retirement only after all fallible sibling waits.
/// Before acknowledgement timeout returns EAGAIN without parking the leader;
/// after acknowledgement identity transfer completes without another errno.
/// Returns whether the caller adopted the leader identity.
pub fn execve_desde_hilo(token: u64) -> Result<bool, i64> {
    let cur = unsafe { current_raw() };
    if cur.is_null() { return Err(-3); }
    if unsafe { !(*cur).es_hilo } {
        // El líder también debe retirar a sus hermanos antes de publicar el
        // nuevo mm. Los Ready se desmontan bajo BKL; los Running reciben
        // SIGKILL y se espera su salida, no sólo una instantánea de CR3.
        let (pid, cr3) = unsafe { ((*cur).pid, (*cur).cr3) };
        let mut tids = [0u64; 64];
        let n = tids_del_grupo(pid, pid, &mut tids);
        for &t in tids.iter().take(n) { terminar_hilo_del_grupo(t, 0); }
        if !esperar_sin_cgn(200, || hilos_del_grupo(pid, pid) == 0
            && !crate::arch::percpu::cr3_en_otra_cpu(cr3)) {
            return Err(-11);
        }
        return Ok(false);
    }
    let (tid, tgid) = unsafe { ((*cur).pid, (*cur).tgid) };
    // 1. Los demás hilos secundarios.
    let mut tids = [0u64; 64];
    let n = tids_del_grupo(tgid, tid, &mut tids);
    for &t in tids.iter().take(n) {
        if let Some(h) = process_by_pid(t) { h.salir_solo = true; }
        terminar_hilo_del_grupo(t, 0);
    }
    let solos = esperar_sin_cgn(200, || hilos_del_grupo(tgid, tid) == 0);
    if !solos {
        serial::write_str("[T-017] execve desde hilo: quedan hilos vivos tras 2 s (EAGAIN)\n");
        return Err(-11);
    }
    // No fallible sibling waits remain after this cancellable request. Once
    // acknowledged, complete identity transfer; any lingering old CR3 from
    // exited siblings is handled by sys_execve's post-switch retention barrier.
    exec_solicitar_retiro_lider(tgid, token)?;
    // 2. Intercambio de identidad con el líder.
    crate::syscall::futex::retirar(tgid); // el líder dormía en un futex bajo su pid
    let l = lider_raw(cur);
    let tabla_identidad = PROCESS_TABLE.lock();
    // SAFETY: `l` (el líder) y `cur` son ranuras estáticas de la tabla de
    // procesos; se tocan con su cerrojo tomado (`tabla_identidad`), solo si no
    // son nulas ni la misma, y la transacción de exec impide que el líder cambie.
    unsafe {
        if l != cur && !l.is_null() {
            assert!((*l).pid == tgid && (*l).exec_transaccion == token, "exec identity owner changed");
            let lp = &mut *l;
            let cp = &mut *cur;
            cp.exec_transaccion = lp.exec_transaccion;
            lp.exec_transaccion = 0;
            cp.ppid = lp.ppid; lp.ppid = 0;
            cp.pgid = lp.pgid; cp.sid = lp.sid; cp.ctty = lp.ctty;
            cp.uid = lp.uid; cp.gid = lp.gid; cp.euid = lp.euid; cp.egid = lp.egid;
            cp.suid = lp.suid; cp.sgid = lp.sgid; cp.umask = lp.umask;
            cp.fsuid_desvio = lp.fsuid_desvio; cp.fsgid_desvio = lp.fsgid_desvio;
            cp.groups = lp.groups; cp.ngroups = lp.ngroups;
            cp.cwd = lp.cwd; cp.cwd_len = lp.cwd_len;
            cp.raiz = lp.raiz; cp.raiz_len = lp.raiz_len;
            cp.rlimit_nofile = lp.rlimit_nofile; cp.rlimit_nofile_max = lp.rlimit_nofile_max;
            cp.rlim = lp.rlim; cp.rlim_fijados = lp.rlim_fijados;
            cp.niceness = lp.niceness;
            cp.fds = lp.fds;
            const NONE: Option<FdEntry> = None;
            lp.fds = [NONE; MAX_FDS];
            cp.user_stack_phys = lp.user_stack_phys; lp.user_stack_phys = 0;
            cp.program_break = lp.program_break; cp.program_break_end = lp.program_break_end;
            cp.mmap_base = lp.mmap_base; cp.image_end = lp.image_end;
            cp.ring3_ret_addr = lp.ring3_ret_addr; cp.ring3_ret_rsp = lp.ring3_ret_rsp;
            lp.ring3_ret_addr = 0; lp.ring3_ret_rsp = 0;
            cp.utime += lp.utime; cp.stime += lp.stime; cp.cutime = lp.cutime; cp.cstime = lp.cstime;
            // [2.2.0] La CPU del líder viejo ya pasó al nuevo: a cero, o al salir
            // como hilo se sumaría otra vez a `hilos_utime` del grupo.
            lp.utime = 0; lp.stime = 0;
            cp.hilos_utime += lp.hilos_utime; cp.hilos_stime += lp.hilos_stime;
            lp.hilos_utime = 0; lp.hilos_stime = 0;
            cp.maxrss_pag = cp.maxrss_pag.max(lp.maxrss_pag); cp.cmaxrss_pag = lp.cmaxrss_pag;
            let ev_lider = lp.ev.mas(&lp.hilos_ev);
            cp.ev.sumar(&ev_lider); cp.cev = lp.cev;
            lp.ev = Default::default(); lp.hilos_ev = Default::default();
            cp.alarm_ticks = lp.alarm_ticks;
            cp.itimer_real_intervalo = lp.itimer_real_intervalo;
            cp.itimer_virt = lp.itimer_virt;
            cp.itimer_prof = lp.itimer_prof;
            // execve borra los temporizadores POSIX; el líder viejo sigue vivo como
            // hilo estacionado con otro tid y no debe disparar contra la imagen nueva.
            temporizadores::borrar_todos(lp);
            cp.ptrace_traced = lp.ptrace_traced; cp.ptrace_tracer = lp.ptrace_tracer;
            cp.ptracer_autorizado = lp.ptracer_autorizado;
            cp.child_subreaper = lp.child_subreaper;
            cp.registered_ports = lp.registered_ports; cp.registered_port_count = lp.registered_port_count;
            // El líder antiguo pasa a ser un hilo cualquiera con el tid viejo.
            lp.exec_retirando = false;
            // Keep the old slot ineligible until process_exit removes its PID;
            // an alarm/signal wake must not revive its abandoned user frame.
            lp.exec_estacionado = true;
            lp.pid = tid; lp.es_hilo = true; lp.tgid = tgid; lp.lider_salio = false;
            lp.clear_child_tid = 0; lp.sig_pending = 0;
            if lp.state == ProcessState::Running { lp.state = ProcessState::Ready; }
        }
        (*cur).pid = tgid;
        (*cur).tgid = tgid;
        (*cur).es_hilo = false;
        (*cur).exec_retirando = false;
        (*cur).exec_estacionado = false;
        (*cur).lider_salio = false;
        (*cur).clear_child_tid = 0;
        crate::arch::percpu::renombrar_pid_actual(tgid);
    }
    drop(tabla_identidad);
    crate::syscall::futex::retirar(tid);
    // 3. La ranura del líder antiguo (ahora hilo `tid`) se termina.
    if l != cur && !l.is_null() {
        terminar_hilo_del_grupo(tid, 0);
        let _ = esperar_sin_cgn(200, || hilos_del_grupo(tgid, 0) == 0);
    }
    serial::write_str("[T-017] execve desde el hilo tid=");
    serial::write_usize(tid as usize);
    serial::write_str(": pasa a ser el lider pid=");
    serial::write_usize(tgid as usize);
    serial::write_str(" (");
    serial::write_usize(n);
    serial::write_str(" hilos terminados)\n");
    Ok(true)
}

/// [T-005] Una señal fatal (o una excepción) en cualquier hilo termina el
/// grupo entero, como en Linux. Mata a los demás hilos de `pid`; si `pid` es
/// un hilo secundario cierra además al líder con `code`/`term_signal`.
/// Devuelve cuántos hilos adicionales murieron.
pub fn matar_grupo_por_senal(pid: u64, code: i32, term_signal: u8) -> usize {
    let Some(p) = process_by_pid(pid) else { return 0 };
    let (es_hilo, tgid) = (p.es_hilo, p.tgid);
    let grupo = if es_hilo { tgid } else { pid };
    let mut tids = [0u64; 64];
    let n = tids_del_grupo(grupo, pid, &mut tids);
    for &t in tids.iter().take(n) {
        terminar_hilo_del_grupo(t, code); // [E3d] los que corren en otra CPU mueren allí
    }
    if es_hilo {
        solicitar_cierre_lider(tgid, code, term_signal);
    }
    if n > 0 || es_hilo {
        { let _linea = crate::drivers::serial::bloque(); // [2.2.0] una sola linea en la serie
            serial::write_str("[T-005] senal fatal en el grupo ");
            serial::write_usize(grupo as usize);
            serial::write_str(": ");
            serial::write_usize(n);
            serial::write_str(" hilos mas terminados\n");
        }
    }
    n
}

pub fn fd_alloc(proc: &mut Process, entry: FdEntry) -> Option<usize> {
    let limit = (proc.rlimit_nofile as usize).min(MAX_FDS);
    // [2.2.0] En un intento sin el cerrojo grande (ver `bkl::marcar_fds`).
    let intento = crate::arch::bkl::intento_activo();
    if intento && !crate::arch::bkl::marcar_fds(proc.pid) { return None; }
    let fds = tabla_fds(proc);
    let mut r = None;
    for i in 0..limit {
        if fds[i].is_none() {
            fds[i] = Some(entry);
            r = Some(i);
            break;
        }
    }
    if intento { crate::arch::bkl::desmarcar_fds(); }
    r
}

pub fn fd_alloc_at(proc: &mut Process, fd: usize, entry: FdEntry) -> Option<usize> {
    if fd >= MAX_FDS { return None; }
    tabla_fds(proc)[fd] = Some(entry);
    Some(fd)
}

/// [2.2.0] Trae a la copia del fd la posición compartida de su descripción
/// (`cerrojos::posicion`): así todo el que lee `info.pos` ve la de `dup`/`fork`.
fn refrescar_posicion(e: &mut Option<FdEntry>) {
    if let Some(FdEntry { fd_type: FdType::FsFile(ref mut i), .. }) = e {
        if let Some(p) = crate::syscall::cerrojos::posicion(i.ofd) { i.pos = p; }
    }
}

pub fn fd_get(proc: &Process, fd: usize) -> Option<&FdEntry> {
    if fd >= MAX_FDS { return None; }
    let t = tabla_fds(proc);
    refrescar_posicion(&mut t[fd]);
    t[fd].as_ref()
}

pub fn clone_fd_from_pid(target_pid: u64, target_fd: usize) -> Option<FdEntry> {
    if target_fd >= MAX_FDS { return None; }
    // Un hilo usa la tabla de su líder: se espera a cualquier intento.
    crate::arch::bkl::leer_fds_ajenas(u64::MAX, || clone_fd_from_pid_interno(target_pid, target_fd))
}

fn clone_fd_from_pid_interno(target_pid: u64, target_fd: usize) -> Option<FdEntry> {
    let ptab = PROCESS_TABLE.lock();
    for p in &ptab.processes {
        unsafe {
            let proc = &*p.as_ptr();
            if proc.pid == target_pid && proc.state != ProcessState::Dead {
                let entry = tabla_fds(proc).get(target_fd)?.as_ref()?;
                return Some(fd_clone_entry(entry));
            }
        }
    }
    None
}

/// [T-090] ¿Quién usa algo bajo `punto`? El primer proceso vivo con un
/// descriptor abierto en una ruta de ese árbol o con su directorio de trabajo
/// dentro: (pid, qué). Lo usa `umount2` para negarse con EBUSY y decir quién
/// lo retiene (Linux sólo da EBUSY; hay que buscarlo con `fuser -m`).
pub fn quien_usa_ruta(punto: &str) -> Option<(u64, alloc::string::String)> {
    let dentro = |r: &[u8]| -> bool {
        let p = punto.as_bytes();
        if p == b"/" { return r.first() == Some(&b'/'); }
        r.len() >= p.len() && &r[..p.len()] == p && (r.len() == p.len() || r[p.len()] == b'/')
    };
    crate::arch::bkl::leer_fds_ajenas(u64::MAX, || {
        let ptab = PROCESS_TABLE.lock();
        for p in &ptab.processes {
            let proc = unsafe { &*p.as_ptr() };
            if matches!(proc.state, ProcessState::Dead | ProcessState::Zombie) { continue; }
            let cwd = &proc.cwd[..proc.cwd_len.min(proc.cwd.len())];
            if dentro(cwd) {
                return Some((proc.pid, alloc::format!("su directorio de trabajo es {}",
                    core::str::from_utf8(cwd).unwrap_or("?"))));
            }
            for (fd, e) in tabla_fds(proc).iter().enumerate() {
                if let Some(FdEntry { fd_type: FdType::FsFile(info), .. }) = e {
                    let ruta = &info.path[..info.path_len.min(info.path.len())];
                    if dentro(ruta) {
                        return Some((proc.pid, alloc::format!("tiene abierto {} en el fd {}",
                            core::str::from_utf8(ruta).unwrap_or("?"), fd)));
                    }
                }
            }
        }
        None
    })
}

pub fn fd_get_mut(proc: &mut Process, fd: usize) -> Option<&mut FdEntry> {
    if fd >= MAX_FDS { return None; }
    let t = tabla_fds(proc);
    refrescar_posicion(&mut t[fd]);
    t[fd].as_mut()
}

/// Estado O_NONBLOCK de la descripción abierta. Se comparte para cada
/// extremo de pipe anónima y AF_UNIX (dup, fork y SCM_RIGHTS). La FIFO
/// nombrada y los demás tipos conservan por ahora el flag por entrada.
pub fn fd_no_bloqueante(entry: &FdEntry) -> bool {
    let tabla = PIPE_TABLE.lock();
    match entry.fd_type {
        FdType::SocketPairEnd { read_pipe, write_pipe } if read_pipe != write_pipe => {
            return tabla.pipes.get(read_pipe as usize)
                .map(|p| p.in_use && p.socket_no_bloqueante).unwrap_or(false);
        }
        FdType::PipeRead(id) => {
            if let Some(p) = tabla.pipes.get(id as usize) {
                if p.in_use && p.pipe_anonima { return p.pipe_lectura_no_bloqueante; }
            }
        }
        FdType::PipeWrite(id) => {
            if let Some(p) = tabla.pipes.get(id as usize) {
                if p.in_use && p.pipe_anonima { return p.pipe_escritura_no_bloqueante; }
            }
        }
        _ => {}
    }
    (entry.flags & 0x800) != 0
}

/// Cambia sólo O_NONBLOCK; FD_CLOEXEC y los demás bits son independientes.
pub fn fd_fijar_no_bloqueante(entry: &mut FdEntry, activar: bool) {
    if activar { entry.flags |= 0x800; } else { entry.flags &= !0x800; }
    match &mut entry.fd_type {
        FdType::SocketPairEnd { read_pipe, write_pipe } if read_pipe != write_pipe => {
            let mut tabla = PIPE_TABLE.lock();
            if let Some(p) = tabla.pipes.get_mut(*read_pipe as usize) {
                if p.in_use { p.socket_no_bloqueante = activar; }
            }
        }
        FdType::PipeRead(id) => {
            let mut tabla = PIPE_TABLE.lock();
            if let Some(p) = tabla.pipes.get_mut(*id as usize) {
                if p.in_use && p.pipe_anonima { p.pipe_lectura_no_bloqueante = activar; }
            }
        }
        FdType::PipeWrite(id) => {
            let mut tabla = PIPE_TABLE.lock();
            if let Some(p) = tabla.pipes.get_mut(*id as usize) {
                if p.in_use && p.pipe_anonima { p.pipe_escritura_no_bloqueante = activar; }
            }
        }
        FdType::FsFile(info) => {
            if activar { info.flags |= 0x800; } else { info.flags &= !0x800; }
        }
        _ => {}
    }
}

pub fn fd_close(proc: &mut Process, fd: usize) {
    if fd < MAX_FDS {
        let intento = crate::arch::bkl::intento_activo();
        if intento && !crate::arch::bkl::marcar_fds(proc.pid) { return; }
        let quitada = tabla_fds(proc)[fd].take();
        if intento { crate::arch::bkl::desmarcar_fds(); }
        if let Some(entry) = quitada {
            // [2.2.0] cerrar cualquier fd de un fichero suelta los cerrojos POSIX del proceso.
            let tgid = if proc.es_hilo { proc.tgid } else { proc.pid };
            crate::syscall::cerrojos::al_cerrar(tgid, fd, &entry);
            fd_entry_release(entry);
        }
    }
}

/// [CICLO 48] Libera las referencias de una entrada de descriptor que ya no
/// pertenece a ninguna tabla (p. ej. un fd recibido por SCM_RIGHTS que el
/// receptor no recoge).
pub fn fd_entry_release(entry: FdEntry) {
    match entry.fd_type {
        FdType::FsFile(info) => crate::syscall::cerrojos::soltar_ofd(info.ofd),
        FdType::PipeRead(id) => pipe_close_reader(id),
        FdType::PipeWrite(id) => pipe_close_writer(id),
        FdType::Socket(sock_id) => crate::net::socket::socket_close(sock_id),
        FdType::SocketPairEnd { read_pipe, write_pipe } => {
            pipe_close_reader(read_pipe);
            pipe_close_writer(write_pipe);
        }
        FdType::Device(info) if info.dev_type == DeviceType::Drm => {
            crate::drivers::gpu::drm_device::cerrar_archivo(info.pos);
        }
        FdType::EventFd(id) => {
            eventfd_close(id);
        }
        FdType::Epoll(id) => {
            epoll_close(id);
        }
        FdType::TimerFd(id) => {
            timerfd_close(id);
        }
        FdType::SignalFd(id) => {
            signalfd_close(id);
        }
        FdType::PtyMaster(id) | FdType::PtySlave(id) => {
            pty_close(id);
        }
        FdType::Mq(id) => {
            mq_close(id);
        }
        FdType::Fanotify(id) => {
            fanotify_close(id);
        }
        FdType::Inotify(id) => {
            inotify_close(id);
        }
        _ => {}
    }
}

/// [2.2.0] Descriptores (de todos los procesos) que comparten la descripción
/// abierta `ofd`: referencias iniciales de un `flock`. Los hilos usan la tabla
/// del líder, así que sólo se recorren líderes.
pub fn contar_ofd(ofd: u32) -> u32 {
    crate::arch::bkl::leer_fds_ajenas(u64::MAX, || contar_ofd_interno(ofd))
}

fn contar_ofd_interno(ofd: u32) -> u32 {
    let guard = PROCESS_TABLE.lock();
    let mut n = 0u32;
    for p in guard.processes.iter() {
        unsafe {
            let q = p.as_ptr();
            if (*q).state == ProcessState::Dead || (*q).es_hilo { continue; }
            for e in (*q).fds.iter().flatten() {
                if let FdType::FsFile(ref i) = e.fd_type {
                    if i.ofd == ofd { n += 1; }
                }
            }
        }
    }
    n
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

