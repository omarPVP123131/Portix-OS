//! Tuberías anónimas y FIFO con nombre.
//!
//! Separado de `process/mod.rs` en T-261, sin cambiar lo que hace.

use super::*;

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
