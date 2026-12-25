//! Reclamación propia «generaciones con publicación al aviso» (RFC-0008, T-075).
//!
//! Lectura sin cerrojo: el lector toma una `Guard` y apunta el puntero que
//! usa en el arreglo LOCAL de su CPU (sin barreras ni escrituras compartidas,
//! como POP). Cada objeto retirado lleva la generación del retiro; cada CPU
//! publica, en sus puntos de reposo naturales (tick, reposo), el conjunto de
//! sus reservas y la generación que ya no toca. Si lo retirado supera la cota
//! y una CPU va atrasada, llega el AVISO (IPI 0xF4): la CPU publica sus
//! reservas al instante y sigue con lo que hacía, sin reiniciar nada. Entonces
//! se libera todo lo retirado salvo lo que esté reservado de verdad: cota de
//! memoria, que es lo que RCU no da (RFC-0008, pregunta 2).
//!
//! Reglas que impone el compilador (regla 5 del RFC): la `Guard` no es
//! `Send` — la reserva vive y muere en la CPU que la tomó. Referencias largas
//! (un descriptor abierto horas) van con `Arc`, no con guardia (regla 6).
//!
//! Glosario T-289: retiro = retire, reserva = reserve, guardia = guard,
//! punto de reposo = rest point, aviso (IPI) = notify.

#![deny(clippy::undocumented_unsafe_blocks)]

use core::sync::atomic::{AtomicU64, Ordering};
use crate::arch::spinlock::Spinlock;

/// La generación global. La escalera de TLB (RFC-0006) la comparte cuando
/// adopte el mismo mecanismo; hoy avanza con cada retiro.
pub static GENERATION: AtomicU64 = AtomicU64::new(1);

/// Cota de memoria: lo retirado pendiente de gracia no supera esto sin aviso.
pub const RETIRED_CAP: u64 = 64;

/// Reservas locales por CPU. Si un lector necesita más, su objeto pasa a `Arc`
/// (regla 6 del RFC-0008); `reserve` da `None` y el llamante cae al camino
/// con cerrojo.
pub const RESERVES_MAX: usize = 16;

const MAX_CPUS: usize = crate::arch::percpu::MAX_CPUS;

/// Un objeto retirado: puntero, su función de liberación y la generación en
/// que se retiró.
struct Retired {
    ptr: usize,
    drop_fn: fn(usize),
    gen: u64,
}

/// Lo retirado y aún no liberado. En proceso normal tiene unos pocos elementos
/// (la cota dispara el aviso antes de que crezca).
static RETIRED: Spinlock<alloc::vec::Vec<Retired>> = Spinlock::new(alloc::vec::Vec::new());

/// Reservas privadas de cada CPU: sólo las toca su dueño (el reificador mira
/// la copia publicada, nunca éstas). El acceso está `unsafe` acotado a la CPU
/// que corre (`current_cpu_id`), la misma disciplina de `percpu::BLOCKS`.
#[derive(Clone, Copy)]
struct Reserves {
    slots: [usize; RESERVES_MAX],
    len: usize,
}

static mut RESERVES: [Reserves; MAX_CPUS] = [Reserves { slots: [0; RESERVES_MAX], len: 0 }; MAX_CPUS];

/// La copia PUBLICADA de las reservas de una CPU, con la generación que
/// garantiza («lo retirado antes de esta generación y fuera de este conjunto,
/// ya no lo toco»). La escribe su dueño (en reposo o al aviso); el reificador
/// la lee con su cerrojo `irqsave` (el aviso llega en IRQ).
struct Published {
    slots: [usize; RESERVES_MAX],
    len: usize,
    gen: u64,
}

impl Published {
    const fn new() -> Self {
        Published { slots: [0; RESERVES_MAX], len: 0, gen: 0 }
    }
}

static PUBLISHED: [Spinlock<Published>; MAX_CPUS] =
    [const { Spinlock::new(Published::new()) }; MAX_CPUS];

// ── Instrumentación (/proc/reclamacion) ──────────────────────────────────────

/// Retiros registrados desde el arranque.
pub static RETIRED_TOTAL: AtomicU64 = AtomicU64::new(0);
/// Objetos liberados tras la gracia (los que nadie reservaba).
pub static RELEASED_TOTAL: AtomicU64 = AtomicU64::new(0);
/// Avisos (IPI 0xF4) enviados por la cota.
pub static NOTIFIES_TOTAL: AtomicU64 = AtomicU64::new(0);
/// Publicaciones de reservas (reposos con pendiente + avisos).
pub static PUBLICATIONS_TOTAL: AtomicU64 = AtomicU64::new(0);
/// Reservas que no cupieron (el llamante debe pasar a `Arc` o al cerrojo).
pub static RESERVES_LOST: AtomicU64 = AtomicU64::new(0);

fn cpu_id() -> usize {
    crate::arch::smp::current_cpu_id() as usize
}

/// Reserva `ptr` en el arreglo local de esta CPU. `None`: no cupo (el llamante
/// pasa a `Arc` o cae al camino con cerrojo — regla 6 del RFC-0008).
pub fn reserve(ptr: usize) -> Option<Guard> {
    let cpu = cpu_id();
    // SAFETY: `RESERVES[cpu]` sólo lo toca la CPU `cpu` (owner-percpu); aquí
    // `cpu` es la CPU en ejecución y no hay reentrada concurrente de esta CPU
    // consigo misma (sin interrupciones que reserven).
    let r = unsafe { &mut *core::ptr::addr_of_mut!(RESERVES[cpu]) };
    if r.len >= RESERVES_MAX {
        RESERVES_LOST.fetch_add(1, Ordering::Relaxed);
        return None;
    }
    r.slots[r.len] = ptr;
    r.len += 1;
    Some(Guard { cpu, slot: r.len - 1, _no_send: core::marker::PhantomData })
}

/// Guardia de lectura (RFC-0008, regla 1). No es `Send`: la reserva vive en el
/// arreglo local de la CPU que la tomó. Al soltarse, quita la reserva.
pub struct Guard {
    cpu: usize,
    slot: usize,
    _no_send: core::marker::PhantomData<*mut ()>,
}

impl Drop for Guard {
    fn drop(&mut self) {
        // SAFETY: misma disciplina de dueño: sólo la CPU `self.cpu` toca su
        // fila, y una `Guard` no puede migrar de CPU (no es `Send`).
        let r = unsafe { &mut *core::ptr::addr_of_mut!(RESERVES[self.cpu]) };
        if self.slot < r.len {
            r.slots[self.slot] = 0;
            // Compactar desde el hueco: mantener el orden estable.
            let mut i = self.slot;
            while i + 1 < r.len {
                r.slots[i] = r.slots[i + 1];
                i += 1;
            }
            r.slots[r.len - 1] = 0;
            r.len -= 1;
        }
    }
}

/// Retiro: `ptr` ya no lo usa el escritor; se libera cuando ninguna CPU lo
/// tenga reservado de verdad (por generación o por conjunto publicado). Va en
/// contexto de proceso (nunca en IRQ): los llamantes son mount/unmount/reap.
pub fn retire(ptr: usize, drop_fn: fn(usize)) {
    if ptr == 0 { return; }
    let gen = GENERATION.fetch_add(1, Ordering::AcqRel) + 1;
    RETIRED.lock().push(Retired { ptr, drop_fn, gen });
    RETIRED_TOTAL.fetch_add(1, Ordering::Relaxed);
    if RETIRED.lock().len() as u64 > RETIRED_CAP {
        notify_lagging(gen);
    }
}

/// ¿Hay algo pendiente? Lectura barata para los puntos de reposo.
fn pending_work() -> bool {
    RETIRED.try_lock().map(|r| !r.is_empty()).unwrap_or(false)
}

/// Copia las reservas locales de esta CPU al conjunto publicado y adelanta su
/// generación garantizada. Idempotente y barato si no hay nada.
fn publish_reserves() {
    let cpu = cpu_id();
    // SAFETY: fila de la CPU en ejecución (dueño), como en `reserve`.
    let r = unsafe { &mut *core::ptr::addr_of_mut!(RESERVES[cpu]) };
    let mut p = PUBLISHED[cpu].lock_irqsave();
    let n = r.len.min(RESERVES_MAX);
    p.slots[..n].copy_from_slice(&r.slots[..n]);
    p.len = n;
    // La publicación MISMA avanza la generación (RFC-0008): la escalera corre
    // con el tiempo, no sólo con los retiros. Si no, con pocos retiros (montes
    // raros) la generación se congela y lo retirado en ella —p. ej. una ranura
    // de la tabla de procesos reap-ada— jamás entraría en gracia y la tabla se
    // agotaría (fork devolvía EAGAIN en masa, failures_fork=140/200).
    p.gen = GENERATION.fetch_add(1, Ordering::AcqRel) + 1;
    drop(p);
    PUBLICATIONS_TOTAL.fetch_add(1, Ordering::Relaxed);
}

/// El aviso (IPI 0xF4) llegó a esta CPU: publicar ya y seguir (POP: sin
/// reiniciar nada). El intento de liberar lo hace el siguiente tick, fuera de
/// la IRQ: en el manejador no se libera memoria.
pub fn publish_on_notify() {
    publish_reserves();
}

/// Aviso a las CPU cuya generación publicada va atrasada respecto a `gen`.
/// `pub` porque el camino de fork espera la gracia en línea (T-075).
pub fn notify_lagging(gen: u64) {
    let mut sent = 0u64;
    for i in 0..MAX_CPUS {
        if i >= crate::arch::smp::cores_online() { break; }
        // La guardia se suelta ANTES de enviar la IPI: el manejador de la
        // IPI en la CPU destino publica sobre ESTE MISMO cerrojo, y la
        // temporal de la condición de un `if` vive hasta el final de la
        // sentencia (se sostendría durante todo el bloque).
        let atrasada = PUBLISHED[i].lock_irqsave().gen < gen;
        if atrasada {
            let apic = crate::arch::smp::apic_id_of(i);
            if crate::arch::smp::send_ipi(apic as u8, crate::arch::idt::VECTOR_IPI_NOTIFY) {
                sent += 1;
            }
        }
    }
    if sent > 0 {
        NOTIFIES_TOTAL.fetch_add(sent, Ordering::Relaxed);
    }
}

/// Punto de reposo natural (tick, cambio de contexto, reposo): publicar SIEMPRE
/// (la escalera avanza con cada publicación; saltársela dejaría a esta CPU con
/// una generación congelada y bloquearía la gracia de lo retirado) y, si hay
/// retirado pendiente, intentar liberar lo que la gracia ya cubre.
pub fn rest_point() {
    publish_reserves();
    if pending_work() {
        try_release();
    }
}

/// Generación mínima publicada entre las CPU en línea (0 si ninguna).
fn min_published_gen() -> u64 {
    let mut m = u64::MAX;
    for i in 0..crate::arch::smp::cores_online().min(MAX_CPUS) {
        let g = PUBLISHED[i].lock_irqsave().gen;
        if g < m { m = g; }
    }
    if m == u64::MAX { 0 } else { m }
}

/// ¿Está `ptr` en el conjunto publicado de alguna CPU?
fn reserved_published(ptr: usize) -> bool {
    for i in 0..crate::arch::smp::cores_online().min(MAX_CPUS) {
        let p = PUBLISHED[i].lock_irqsave();
        if p.slots[..p.len].contains(&ptr) { return true; }
    }
    false
}

/// Libera lo retirado que ninguna CPU tiene reservado: retirado antes de la
/// generación mínima publicada Y fuera de todos los conjuntos publicados.
fn try_release() {
    let min = min_published_gen();
    if min == 0 { return; }
    let mut dropped: alloc::vec::Vec<(usize, fn(usize))> = alloc::vec::Vec::new();
    {
        // Puntos de reposo con IF=0 (tick, reposo): si otra CPU o el proceso
        // interrumpido de ESTA CPU tiene el cerrojo (está en `retire`), se
        // salta la ronda; el siguiente punto de reposo la reintenta. Un giro
        // bloqueante aquí se cuelga para siempre: quien lo sostiene no puede
        // correr porque esta interrupción no lo deja.
        let Some(mut r) = RETIRED.try_lock() else { return };
        let mut i = 0;
        while i < r.len() {
            let e = &r[i];
            if e.gen < min && !reserved_published(e.ptr) {
                let e = r.remove(i);
                dropped.push((e.ptr, e.drop_fn));
            } else {
                i += 1;
            }
        }
    }
    for (ptr, drop_fn) in dropped {
        drop_fn(ptr);
        RELEASED_TOTAL.fetch_add(1, Ordering::Relaxed);
    }
}

/// La generación al momento de la llamada (para marcar retiros externos,
/// como la reutilización de ranuras de la tabla de procesos).
pub fn current_generation() -> u64 {
    GENERATION.load(Ordering::Relaxed)
}

/// ¿La gracia ya cubrió `gen`? (`gen == 0` = no aplica: en gracia desde luego).
pub fn in_grace(gen: u64) -> bool {
    gen == 0 || gen < min_published_gen()
}

/// (generación, retirados, liberados, pendientes, avisos) para /proc.
pub fn stats() -> (u64, u64, u64, u64, u64) {
    let pend = RETIRED.lock().len() as u64;
    (
        GENERATION.load(Ordering::Relaxed),
        RETIRED_TOTAL.load(Ordering::Relaxed),
        RELEASED_TOTAL.load(Ordering::Relaxed),
        pend,
        NOTIFIES_TOTAL.load(Ordering::Relaxed),
    )
}

/// Reservas publicadas de la CPU `i` (para /proc).
pub fn published_reserves(i: usize) -> usize {
    if i >= MAX_CPUS { return 0; }
    PUBLISHED[i].lock_irqsave().len
}

/// Generación publicada de la CPU `i` (para /proc).
pub fn published_gen(i: usize) -> u64 {
    if i >= MAX_CPUS { return 0; }
    PUBLISHED[i].lock_irqsave().gen
}

/// Reservas locales vivas de esta CPU (para /proc; sólo lectura propia).
pub fn local_reserves() -> usize {
    // SAFETY: fila de la CPU en ejecución (dueño).
    unsafe { (&*core::ptr::addr_of!(RESERVES[cpu_id()])).len }
}
