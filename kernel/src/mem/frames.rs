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
// [2.2.0] Los marcos del asignador de marcos (`mem::marcos`, casi toda la RAM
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
use crate::mem::marcos::{MARCOS_BASE, MARCOS_LIMITE};

/// [2.2.0] Cuenta por marco del asignador de marcos (0 = no rastreado).
const FRAME_COUNT: usize = (MARCOS_LIMITE - MARCOS_BASE) / 4096;
#[allow(clippy::declare_interior_mutable_const)]
const ZERO_COUNT: AtomicU16 = AtomicU16::new(0);
static COUNTS: [AtomicU16; FRAME_COUNT] = [ZERO_COUNT; FRAME_COUNT];
/// Marcos con cuenta > 0 en `COUNTS` (por CPU: sube al pasar de 0 a 1 y baja
/// al volver a 0; la suma de las celdas da la cifra).
static TRACKED_FRAMES: crate::arch::percpu::ContadorCpu = crate::arch::percpu::ContadorCpu::new();

#[inline]
fn frame_slot(paddr: usize) -> Option<&'static AtomicU16> {
    if paddr >= MARCOS_BASE && paddr < MARCOS_LIMITE { Some(&COUNTS[(paddr - MARCOS_BASE) >> 12]) } else { None }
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
const VACIO: u64 = 0;
// [2.2.0] Sin lápidas: borrar desplaza hacia atrás el resto del racimo
// (`Tabla::quitar`). Antes un marco liberado dejaba una lápida que nadie
// limpiaba; cada fork + exit sumaba más, y buscar un marco NO rastreado (cada
// página anónima que libera munmap o exit) recorría las lápidas hasta un hueco
// vacío: el munmap de una página pasaba de ~5 200 a ~18 000 ciclos (TCG) sólo
// por haber hecho antes unos fork, y crecía con el tiempo encendido, hasta
// 16 384 sondeos por página con el cerrojo de la tabla tomado.

struct Tabla {
    clave: [u64; SLOTS],
    cuenta: [u32; SLOTS],
    rastreados: usize,
}

static TABLA: Spinlock<Tabla> = Spinlock::new(Tabla {
    clave: [VACIO; SLOTS],
    cuenta: [0; SLOTS],
    rastreados: 0,
});

pub static COPIAS_EVITADAS: crate::arch::percpu::ContadorCpu = crate::arch::percpu::ContadorCpu::new();
pub static COPIAS_REALIZADAS: crate::arch::percpu::ContadorCpu = crate::arch::percpu::ContadorCpu::new();
pub static LIBERADOS: crate::arch::percpu::ContadorCpu = crate::arch::percpu::ContadorCpu::new();
pub static RETENCIONES_FORK: crate::arch::percpu::ContadorCpu = crate::arch::percpu::ContadorCpu::new();
pub static PICO_RASTREADOS: AtomicU64 = AtomicU64::new(0);
pub static TABLA_LLENA: AtomicU64 = AtomicU64::new(0);

#[inline]
fn hash(paddr: u64) -> usize {
    // Mezcla multiplicativa sobre el número de marco (los 12 bits bajos son 0).
    let x = (paddr >> 12).wrapping_mul(0x9E37_79B9_7F4A_7C15);
    ((x >> 20) as usize) & (SLOTS - 1)
}

impl Tabla {
    fn buscar(&self, paddr: u64) -> Option<usize> {
        let mut i = hash(paddr);
        for _ in 0..SLOTS {
            let k = self.clave[i];
            if k == VACIO { return None; }
            if k == paddr { return Some(i); }
            i = (i + 1) & (SLOTS - 1);
        }
        None
    }

    fn insertar(&mut self, paddr: u64) -> Option<usize> {
        let mut i = hash(paddr);
        for _ in 0..SLOTS {
            let k = self.clave[i];
            if k == paddr { return Some(i); }
            if k == VACIO {
                self.clave[i] = paddr;
                self.cuenta[i] = 0;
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
    fn quitar(&mut self, mut i: usize) {
        let mut j = i;
        loop {
            j = (j + 1) & (SLOTS - 1);
            let k = self.clave[j];
            if k == VACIO { break; }
            let h = hash(k);
            let en_rango = if i <= j { i < h && h <= j } else { i < h || h <= j };
            if !en_rango {
                self.clave[i] = k;
                self.cuenta[i] = self.cuenta[j];
                i = j;
            }
        }
        self.clave[i] = VACIO;
        self.cuenta[i] = 0;
    }
}

#[inline]
fn valido(paddr: usize) -> bool {
    paddr != 0 && (paddr & 0xFFF) == 0 && crate::mem::paging::is_dynamic_addr(paddr)
}

/// Registra el marco (o incrementa su cuenta). Devuelve la cuenta resultante.
pub fn retain(paddr: usize) -> u32 {
    let paddr = crate::mem::paging::virt_to_phys(paddr); // [Fase B.2] clave siempre física
    if !valido(paddr) { return 0; }
    if let Some(c) = frame_slot(paddr) { return slot_add(c, false).unwrap_or(0); }
    let mut t = TABLA.lock();
    let Some(i) = t.insertar(paddr as u64) else {
        TABLA_LLENA.fetch_add(1, Ordering::Relaxed);
        return 0;
    };
    if t.cuenta[i] == 0 {
        t.rastreados += 1;
        let r = t.rastreados as u64 + TRACKED_FRAMES.load(Ordering::Relaxed);
        if r > PICO_RASTREADOS.load(Ordering::Relaxed) { PICO_RASTREADOS.store(r, Ordering::Relaxed); }
    }
    t.cuenta[i] = t.cuenta[i].saturating_add(1);
    t.cuenta[i]
}

/// Incrementa la cuenta SÓLO si el marco ya está rastreado (compartición en
/// `fork`): un marco desconocido no se adopta a medias, porque liberarlo
/// desde un único dueño dejaría colgado al otro.
pub fn retain_if_tracked(paddr: usize) -> Option<u32> {
    let paddr = crate::mem::paging::virt_to_phys(paddr); // [Fase B.2] clave siempre física
    if !valido(paddr) { return None; }
    if let Some(c) = frame_slot(paddr) {
        let r = slot_add(c, true)?;
        RETENCIONES_FORK.fetch_add(1, Ordering::Relaxed);
        return Some(r);
    }
    let mut t = TABLA.lock();
    let i = t.buscar(paddr as u64)?;
    if t.cuenta[i] == 0 { return None; }
    t.cuenta[i] = t.cuenta[i].saturating_add(1);
    RETENCIONES_FORK.fetch_add(1, Ordering::Relaxed);
    Some(t.cuenta[i])
}

/// Decrementa la cuenta. `Some(0)` = el llamador era el último dueño y DEBE
/// liberar el marco; `None` = marco no rastreado (no tocar).
pub fn release(paddr: usize) -> Option<u32> {
    let paddr = crate::mem::paging::virt_to_phys(paddr); // [Fase B.2] clave siempre física
    if !valido(paddr) { return None; }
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
            LIBERADOS.fetch_add(1, Ordering::Relaxed);
        }
        return Some(v as u32 - 1);
    }
    let mut t = TABLA.lock();
    let i = t.buscar(paddr as u64)?;
    if t.cuenta[i] == 0 { return None; }
    t.cuenta[i] -= 1;
    let c = t.cuenta[i];
    if c == 0 {
        t.quitar(i);
        t.rastreados = t.rastreados.saturating_sub(1);
        LIBERADOS.fetch_add(1, Ordering::Relaxed);
    }
    Some(c)
}

/// [2.2.0] ¿La cuenta de este marco se lleva sin cerrojo (`COUNTS`)? El fallo
/// COW sin el cerrojo grande corre con IF=0 y no debe esperar el de `TABLA`.
pub fn lockfree(paddr: usize) -> bool {
    let paddr = crate::mem::paging::virt_to_phys(paddr);
    valido(paddr) && frame_slot(paddr).is_some()
}

/// Cuenta actual del marco (0 = no rastreado).
pub fn count(paddr: usize) -> u32 {
    let paddr = crate::mem::paging::virt_to_phys(paddr); // [Fase B.2] clave siempre física
    if !valido(paddr) { return 0; }
    if let Some(c) = frame_slot(paddr) { return c.load(Ordering::Acquire) as u32; }
    let t = TABLA.lock();
    match t.buscar(paddr as u64) { Some(i) => t.cuenta[i], None => 0 }
}

/// Instantánea: (rastreados, compartidos ≥2, suma de referencias).
/// [2.2.0] Suma también los marcos de `COUNTS` (recorrido entero: sólo para
/// procfs y diagnóstico) y actualiza el pico con esa cifra.
pub fn snapshot() -> (usize, usize, u64) {
    let (mut rastreados, mut compartidos, mut refs) = {
        let t = TABLA.lock();
        let mut compartidos = 0usize;
        let mut refs = 0u64;
        for i in 0..SLOTS {
            let k = t.clave[i];
            if k == VACIO { continue; }
            let c = t.cuenta[i];
            if c >= 2 { compartidos += 1; }
            refs += c as u64;
        }
        (t.rastreados, compartidos, refs)
    };
    for c in COUNTS.iter() {
        let v = c.load(Ordering::Relaxed);
        if v == 0 { continue; }
        rastreados += 1;
        if v >= 2 { compartidos += 1; }
        refs += v as u64;
    }
    let r = rastreados as u64;
    if r > PICO_RASTREADOS.load(Ordering::Relaxed) { PICO_RASTREADOS.store(r, Ordering::Relaxed); }
    (rastreados, compartidos, refs)
}


/// Informe textual para `/proc/frames` y el comando `cow`.
pub fn informe() -> alloc::string::String {
    use core::fmt::Write;
    let (rastreados, compartidos, refs) = snapshot();
    let mut s = alloc::string::String::new();
    let _ = writeln!(s, "[COW-REFCOUNT] marcos rastreados={} compartidos={} referencias={} pico={}",
                     rastreados, compartidos, refs, PICO_RASTREADOS.load(Ordering::Relaxed));
    let _ = writeln!(s, "[COW-REFCOUNT] copias evitadas (ultimo dueno)={} copias realizadas={} liberados al llegar a 0={} retenciones en fork={} tabla llena={}",
                     COPIAS_EVITADAS.load(Ordering::Relaxed), COPIAS_REALIZADAS.load(Ordering::Relaxed),
                     LIBERADOS.load(Ordering::Relaxed), RETENCIONES_FORK.load(Ordering::Relaxed),
                     TABLA_LLENA.load(Ordering::Relaxed));
    // [T-160] Copias privadas de ptrace(POKE) sobre paginas de solo lectura compartidas.
    let _ = writeln!(s, "[COW-REFCOUNT] copias privadas de ptrace POKE={}",
                     crate::mem::paging::POKE_COPIAS.load(Ordering::Relaxed));
    s
}
