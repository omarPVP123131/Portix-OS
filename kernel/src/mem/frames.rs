// kernel/src/mem/frames.rs — Conteo de referencias de marcos físicos (frente C)
//
// Antes de este módulo los marcos de la imagen ELF (texto, datos, BSS) se
// asignaban del montículo del núcleo y NUNCA se devolvían: `free_address_space`
// liberaba sólo las tablas de páginas porque, con copy-on-write tras `fork`, no
// había forma de saber si otro proceso seguía mapeando el mismo marco. Cada
// `fork`+`exec` filtraba la imagen completa.
//
// Ahora cada marco de imagen lleva un contador de referencias:
//   • `retain` al asignarlo en el cargador ELF (cuenta = 1);
//   • `retain_if_tracked` por cada proceso que lo comparte en `fork`;
//   • en un fallo COW, si la cuenta es 1 el escritor es el ÚNICO dueño y la
//     página se vuelve escribible SIN copiar (copia evitada, medible);
//     si es > 1 se copia, se `release` el original y se `retain` la copia;
//   • `release` al destruir un espacio de direcciones (exit/exec): el marco se
//     devuelve al asignador sólo cuando la cuenta llega a 0.
//
// Tabla hash de direccionamiento abierto, estática (sin asignaciones dinámicas
// dentro del propio gestor de memoria) y protegida por un cerrojo de giro.
//
// [2.2.0] Los marcos del asignador de marcos (`mem::frame_alloc`, casi toda la RAM
// de usuario) llevan la cuenta en un contador atómico POR MARCO (`COUNTS`,
// 2 bytes cada uno, índice = número de marco): sin cerrojo y sin límite. La
// tabla hash queda para lo que viene del montículo (el respaldo cuando no hay
// marcos). Motivo: `fork` comparte ya con COW la memoria anónima (mmap y brk)
// y cada página compartida pasa a estar rastreada; con 16 384 ranuras la tabla
// se llenaba con 64 MiB, y cada munmap y cada salida tomaba su cerrojo global
// por página. La semántica no cambia: cuenta 0 = no rastreado.

// Sin deuda de `// SAFETY:` (RFC-0024, regla 7; T-214): clippy vigila que siga así.
#![deny(clippy::undocumented_unsafe_blocks)]
use core::sync::atomic::{AtomicU16, AtomicU64, Ordering};
use crate::arch::spinlock::Spinlock;
use crate::mem::frame_alloc::{FRAMES_BASE, FRAMES_LIMIT};

/// [2.2.0] Cuenta por marco del asignador de marcos (0 = no rastreado).
const FRAME_COUNT: usize = (FRAMES_LIMIT - FRAMES_BASE) / 4096;
#[allow(clippy::declare_interior_mutable_const)]
const ZERO_COUNT: AtomicU16 = AtomicU16::new(0);
static COUNTS: [AtomicU16; FRAME_COUNT] = [ZERO_COUNT; FRAME_COUNT];
/// Marcos con cuenta > 0 en `COUNTS` (por CPU: sube al pasar de 0 a 1 y baja
/// al volver a 0; la suma de las celdas da la cifra).
static TRACKED_FRAMES: crate::arch::percpu::CpuCounter = crate::arch::percpu::CpuCounter::new();

#[inline]
fn frame_slot(paddr: usize) -> Option<&'static AtomicU16> {
    if paddr >= FRAMES_BASE && paddr < FRAMES_LIMIT { Some(&COUNTS[(paddr - FRAMES_BASE) >> 12]) } else { None }
}

/// Suma 1 a la cuenta del marco. `only_tracked`: sólo si ya era > 0.
/// Devuelve la cuenta nueva, o None si no se tocó. Satura en u16::MAX (el
/// marco no se liberaría nunca: imposible con la tabla de procesos actual).
fn slot_add(c: &AtomicU16, only_tracked: bool) -> Option<u32> {
    let mut v = c.load(Ordering::Relaxed);
    loop {
        if v == 0 && only_tracked { return None; }
        if v == u16::MAX { return Some(v as u32); }
        match c.compare_exchange_weak(v, v + 1, Ordering::AcqRel, Ordering::Relaxed) {
            Ok(_) => {
                if v == 0 { TRACKED_FRAMES.add_n(1); }
                return Some(v as u32 + 1);
            }
            Err(actual) => v = actual,
        }
    }
}

const SLOTS: usize = 16384; // 16384 marcos = 64 MiB de imágenes rastreables
const EMPTY: u64 = 0;
// [2.2.0] Sin lápidas: borrar desplaza hacia atrás el resto del racimo
// (`Table::remove`). Antes un marco liberado dejaba una lápida que nadie
// limpiaba; cada fork + exit sumaba más, y buscar un marco NO rastreado (cada
// página anónima que libera munmap o exit) recorría las lápidas hasta un hueco
// vacío: el munmap de una página pasaba de ~5 200 a ~18 000 ciclos (TCG) sólo
// por haber hecho antes unos fork, y crecía con el tiempo encendido, hasta
// 16 384 sondeos por página con el cerrojo de la tabla tomado.

struct Table {
    key: [u64; SLOTS],
    count: [u32; SLOTS],
    tracked: usize,
}

static TABLE: Spinlock<Table> = Spinlock::new(Table {
    key: [EMPTY; SLOTS],
    count: [0; SLOTS],
    tracked: 0,
});

pub static COPIES_AVOIDED: crate::arch::percpu::CpuCounter = crate::arch::percpu::CpuCounter::new();
pub static COPIES_DONE: crate::arch::percpu::CpuCounter = crate::arch::percpu::CpuCounter::new();
pub static FREED: crate::arch::percpu::CpuCounter = crate::arch::percpu::CpuCounter::new();
pub static FORK_RETAINS: crate::arch::percpu::CpuCounter = crate::arch::percpu::CpuCounter::new();
pub static PEAK_TRACKED: AtomicU64 = AtomicU64::new(0);
pub static TABLE_FULL: AtomicU64 = AtomicU64::new(0);

#[inline]
fn hash(paddr: u64) -> usize {
    // Mezcla multiplicativa sobre el número de marco (los 12 bits bajos son 0).
    let x = (paddr >> 12).wrapping_mul(0x9E37_79B9_7F4A_7C15);
    ((x >> 20) as usize) & (SLOTS - 1)
}

impl Table {
    fn find(&self, paddr: u64) -> Option<usize> {
        let mut i = hash(paddr);
        for _ in 0..SLOTS {
            let k = self.key[i];
            if k == EMPTY { return None; }
            if k == paddr { return Some(i); }
            i = (i + 1) & (SLOTS - 1);
        }
        None
    }

    fn insert(&mut self, paddr: u64) -> Option<usize> {
        let mut i = hash(paddr);
        for _ in 0..SLOTS {
            let k = self.key[i];
            if k == paddr { return Some(i); }
            if k == EMPTY {
                self.key[i] = paddr;
                self.count[i] = 0;
                return Some(i);
            }
            i = (i + 1) & (SLOTS - 1);
        }
        None
    }
    /// Borra la ranura `i` sin lápida (Knuth, algoritmo R del sondeo lineal):
    /// cada clave siguiente del racimo cuyo hueco de origen no cae en (i, j]
    /// se adelanta a `i`, que pasa a ser su ranura antigua; al llegar a un
    /// hueco vacío, la última ranura liberada queda vacía.
    fn remove(&mut self, mut i: usize) {
        let mut j = i;
        loop {
            j = (j + 1) & (SLOTS - 1);
            let k = self.key[j];
            if k == EMPTY { break; }
            let h = hash(k);
            let in_range = if i <= j { i < h && h <= j } else { i < h || h <= j };
            if !in_range {
                self.key[i] = k;
                self.count[i] = self.count[j];
                i = j;
            }
        }
        self.key[i] = EMPTY;
        self.count[i] = 0;
    }
}

#[inline]
fn valid(paddr: usize) -> bool {
    paddr != 0 && (paddr & 0xFFF) == 0 && crate::mem::paging::is_dynamic_addr(paddr)
}

/// Registra el marco (o incrementa su cuenta). Devuelve la cuenta resultante.
pub fn retain(paddr: usize) -> u32 {
    let paddr = crate::mem::paging::virt_to_phys(paddr); // [Fase B.2] clave siempre física
    if !valid(paddr) { return 0; }
    if let Some(c) = frame_slot(paddr) { return slot_add(c, false).unwrap_or(0); }
    let mut t = TABLE.lock();
    let Some(i) = t.insert(paddr as u64) else {
        TABLE_FULL.fetch_add(1, Ordering::Relaxed);
        return 0;
    };
    if t.count[i] == 0 {
        t.tracked += 1;
        let r = t.tracked as u64 + TRACKED_FRAMES.load(Ordering::Relaxed);
        if r > PEAK_TRACKED.load(Ordering::Relaxed) { PEAK_TRACKED.store(r, Ordering::Relaxed); }
    }
    t.count[i] = t.count[i].saturating_add(1);
    t.count[i]
}

/// Incrementa la cuenta SÓLO si el marco ya está rastreado (compartición en
/// `fork`): un marco desconocido no se adopta a medias, porque liberarlo
/// desde un único dueño dejaría colgado al otro.
pub fn retain_if_tracked(paddr: usize) -> Option<u32> {
    let paddr = crate::mem::paging::virt_to_phys(paddr); // [Fase B.2] clave siempre física
    if !valid(paddr) { return None; }
    if let Some(c) = frame_slot(paddr) {
        let r = slot_add(c, true)?;
        FORK_RETAINS.fetch_add(1, Ordering::Relaxed);
        return Some(r);
    }
    let mut t = TABLE.lock();
    let i = t.find(paddr as u64)?;
    if t.count[i] == 0 { return None; }
    t.count[i] = t.count[i].saturating_add(1);
    FORK_RETAINS.fetch_add(1, Ordering::Relaxed);
    Some(t.count[i])
}

/// Decrementa la cuenta. `Some(0)` = el llamador era el último dueño y DEBE
/// liberar el marco; `None` = marco no rastreado (no tocar).
pub fn release(paddr: usize) -> Option<u32> {
    let paddr = crate::mem::paging::virt_to_phys(paddr); // [Fase B.2] clave siempre física
    if !valid(paddr) { return None; }
    if let Some(c) = frame_slot(paddr) {
        let mut v = c.load(Ordering::Relaxed);
        loop {
            if v == 0 { return None; }
            if v == u16::MAX { return Some(v as u32); } // saturado: no se libera
            match c.compare_exchange_weak(v, v - 1, Ordering::AcqRel, Ordering::Relaxed) {
                Ok(_) => break,
                Err(actual) => v = actual,
            }
        }
        if v == 1 {
            TRACKED_FRAMES.add_n(u64::MAX); // -1
            FREED.fetch_add(1, Ordering::Relaxed);
        }
        return Some(v as u32 - 1);
    }
    let mut t = TABLE.lock();
    let i = t.find(paddr as u64)?;
    if t.count[i] == 0 { return None; }
    t.count[i] -= 1;
    let c = t.count[i];
    if c == 0 {
        t.remove(i);
        t.tracked = t.tracked.saturating_sub(1);
        FREED.fetch_add(1, Ordering::Relaxed);
    }
    Some(c)
}

/// [2.2.0] ¿La cuenta de este marco se lleva sin cerrojo (`COUNTS`)? El fallo
/// COW sin el cerrojo grande corre con IF=0 y no debe esperar el de `TABLA`.
pub fn lockfree(paddr: usize) -> bool {
    let paddr = crate::mem::paging::virt_to_phys(paddr);
    valid(paddr) && frame_slot(paddr).is_some()
}

/// Cuenta actual del marco (0 = no rastreado).
pub fn count(paddr: usize) -> u32 {
    let paddr = crate::mem::paging::virt_to_phys(paddr); // [Fase B.2] clave siempre física
    if !valid(paddr) { return 0; }
    if let Some(c) = frame_slot(paddr) { return c.load(Ordering::Acquire) as u32; }
    let t = TABLE.lock();
    match t.find(paddr as u64) { Some(i) => t.count[i], None => 0 }
}

/// Instantánea: (rastreados, compartidos ≥2, suma de referencias).
/// [2.2.0] Suma también los marcos de `COUNTS` (recorrido entero: sólo para
/// procfs y diagnóstico) y actualiza el pico con esa cifra.
pub fn snapshot() -> (usize, usize, u64) {
    let (mut tracked, mut shared_frames, mut refs) = {
        let t = TABLE.lock();
        let mut shared_frames = 0usize;
        let mut refs = 0u64;
        for i in 0..SLOTS {
            let k = t.key[i];
            if k == EMPTY { continue; }
            let c = t.count[i];
            if c >= 2 { shared_frames += 1; }
            refs += c as u64;
        }
        (t.tracked, shared_frames, refs)
    };
    for c in COUNTS.iter() {
        let v = c.load(Ordering::Relaxed);
        if v == 0 { continue; }
        tracked += 1;
        if v >= 2 { shared_frames += 1; }
        refs += v as u64;
    }
    let r = tracked as u64;
    if r > PEAK_TRACKED.load(Ordering::Relaxed) { PEAK_TRACKED.store(r, Ordering::Relaxed); }
    (tracked, shared_frames, refs)
}


/// Informe textual para `/proc/frames` y el comando `cow`.
pub fn report() -> alloc::string::String {
    use core::fmt::Write;
    let (tracked, shared_frames, refs) = snapshot();
    let mut s = alloc::string::String::new();
    let _ = writeln!(s, "[COW-REFCOUNT] marcos rastreados={} compartidos={} referencias={} pico={}",
                     tracked, shared_frames, refs, PEAK_TRACKED.load(Ordering::Relaxed));
    let _ = writeln!(s, "[COW-REFCOUNT] copias evitadas (ultimo dueno)={} copias realizadas={} liberados al llegar a 0={} retenciones en fork={} tabla llena={}",
                     COPIES_AVOIDED.load(Ordering::Relaxed), COPIES_DONE.load(Ordering::Relaxed),
                     FREED.load(Ordering::Relaxed), FORK_RETAINS.load(Ordering::Relaxed),
                     TABLE_FULL.load(Ordering::Relaxed));
    // [T-160] Copias privadas de ptrace(POKE) sobre paginas de solo lectura compartidas.
    let _ = writeln!(s, "[COW-REFCOUNT] copias privadas de ptrace POKE={}",
                     crate::mem::paging::POKE_COPIES.load(Ordering::Relaxed));
    s
}
