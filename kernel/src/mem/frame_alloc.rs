// kernel/src/mem/frame_alloc.rs — [CICLO 50 / Fase B.4] Asignador de marcos físicos
//
// Hasta B.4 TODOS los marcos de usuario (imagen ELF, pila, brk, mmap, copias
// COW) salían del montículo del núcleo (`alloc_zeroed`), que vive en los 64 MiB
// físicos 0x1000000–0x5000000. Consecuencias reales:
//   • el espacio de usuario de toda la máquina cabía en lo que sobrase del
//     montículo (compartido con tablas de páginas, buffers de disco, red, etc.);
//   • el resto de la RAM utilizable que anuncia el firmware (E820/UEFI) quedaba
//     sin usar: con `-m 512M` se desperdiciaban ~430 MiB;
//   • el rango virtual 0x1000000–0x5000000 se mantenía vedado a los procesos
//     (`RESERVED_IDENTITY_ZONES`) por precaución.
//
// Este módulo es un asignador de marcos de 4 KiB independiente del montículo:
//   • mapa de bits estático (sin asignaciones dinámicas dentro del gestor de
//     memoria), protegido por cerrojo de giro; bit a 1 = marco LIBRE;
//   • cubre la RAM utilizable que el mapa de memoria del arranque (bootinfo,
//     BIOS o UEFI) declara entre el fin del back buffer (0x5300000) y el límite
//     del mapa físico directo del núcleo (1 GiB), de modo que todo marco es
//     accesible por `phys_to_virt` sin tocar la identidad plana;
//   • `allocate` devuelve el marco a cero; `allocate_contiguous` sirve la pila de
//     usuario (16 marcos seguidos) con primer ajuste;
//   • si el firmware no entregó mapa (o se agotan los marcos) el llamador cae al
//     montículo y se CONTABILIZA (`HEAP_FALLBACK`): la prueba exige 0.
//
// El montículo (`allocator.rs`, zona protegida) no se toca: sigue sirviendo
// tablas de páginas, pilas de núcleo y estructuras internas.

// Sin deuda de `// SAFETY:` (RFC-0024, regla 7; T-214): clippy vigila que siga así.
// Documentado en T-224.
#![deny(clippy::undocumented_unsafe_blocks)]
use core::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use crate::arch::percpu::{CpuCounter, MAX_CPUS};
use crate::arch::spinlock::Spinlock;
use crate::drivers::serial;
use crate::mem::paging::{BACKBUF_PHYS, BACKBUF_LEN, PAGE_SIZE};

/// Primer marco administrable: justo tras el back buffer del compositor.
pub const FRAMES_BASE: usize = BACKBUF_PHYS + BACKBUF_LEN; // 0x0530_0000
/// Límite: el mapa físico directo del núcleo cubre 1 GiB (HH_PD, 512 × 2 MiB).
pub const FRAMES_LIMIT: usize = 0x4000_0000;
const TOTAL_POSSIBLE: usize = (FRAMES_LIMIT - FRAMES_BASE) / PAGE_SIZE; // 241 408
const WORDS: usize = (TOTAL_POSSIBLE + 63) / 64;

// ── Mapas de bits ───────────────────────────────────────────────────────────
// [2.2.0] Fuera del cerrojo, como atómicos: se ESCRIBEN sólo con `ESTADO`
// tomado (el cerrojo ordena a los escritores), pero `free` y `is_frame` los
// LEEN sin cerrojo para no pasar por una línea compartida en cada marco.
#[allow(clippy::declare_interior_mutable_const)]
const ZERO_WORD: AtomicU64 = AtomicU64::new(0);
/// Bit a 1 = marco libre en el mapa global (los que están en la caché de una
/// CPU NO cuentan aquí: para el mapa están ocupados).
static FREE_MAP: [AtomicU64; WORDS] = [ZERO_WORD; WORDS];
/// [T-041] Marco que el firmware declaró RAM utilizable. `free` sólo
/// acepta estos: un físico del hueco PCI/MMIO está dentro de
/// [MARCOS_BASE, MARCOS_LIMITE) pero no es memoria (escribir ahí se pierde
/// y leer devuelve 0), y marcarlo libre lo entregaba al espacio de usuario.
/// No cambia tras `init`.
static EXISTS_MAP: [AtomicU64; WORDS] = [ZERO_WORD; WORDS];
/// [2.2.0] Bit a 1 = el marco está guardado en la caché de alguna CPU. Con él
/// `free` sigue detectando la doble liberación sin tomar `ESTADO`: un marco
/// libre está en FREE_MAP o en CACHED_MAP, nunca en ninguno si está asignado.
/// Al pasar de un sitio a otro se marca el destino ANTES de borrar el origen,
/// así que una doble liberación concurrente siempre ve al menos uno de los dos.
static CACHED_MAP: [AtomicU64; WORDS] = [ZERO_WORD; WORDS];
static INITIALIZED: AtomicBool = AtomicBool::new(false);

struct State {
    total: usize,
    /// Libres en el mapa global (sin contar las cachés por CPU).
    free_count: usize,
    peak_used: usize,
    next: usize, // pista de búsqueda (palabra)
    initialized: bool,
}

static STATE: Spinlock<State> = Spinlock::new(State {
    total: 0,
    free_count: 0,
    peak_used: 0,
    next: 0,
    initialized: false,
});

// ── [2.2.0] Caché de marcos por CPU ─────────────────────────────────────────
// Con dos CPU llenando memoria a la vez, cada fallo de página tomaba `ESTADO`
// (una línea que rebotaba entre CPU) para un solo marco, y cada munmap otra vez
// para devolverlo. Cada CPU guarda ahora una pila corta de marcos: se rellena
// de `CACHE_BATCH` en `CACHE_BATCH` con una sola toma de `ESTADO` y `free`
// devuelve a ella; sólo cuando se llena vuelve medio lote al mapa global.
// El cerrojo de cada caché es de su CPU (no lo comparte nadie en el caso
// normal) y se toma con `try_lock`: el fallo de página corre con IF=0 y una
// interrupción que asigne marcos sobre una CPU que estaba en la caché no debe
// esperar; si está tomada se va al mapa global como antes.
// Sin marcos en el mapa global, `allocate` toma prestado de las cachés de las
// demás CPU antes de rendirse: ningún marco queda inalcanzable.
// `stats` suma los de las cachés a `libres`: la cifra no cambia de
// significado. `peak_used` se mide al pedir al mapa global (cada lote): puede
// quedarse corto, como mucho, en lo que quepa en las cachés.
const CACHE_CAP: usize = 64;
const CACHE_BATCH: usize = 32;

struct CacheFrames {
    n: usize,
    frames: [u32; CACHE_CAP],
}

#[repr(align(64))]
struct CpuCache {
    lock: Spinlock<CacheFrames>,
    /// Copia de `n` para leerla sin cerrojo (`stats`).
    count: AtomicUsize,
}

#[allow(clippy::declare_interior_mutable_const)]
const EMPTY_CACHE: CpuCache = CpuCache {
    lock: Spinlock::new(CacheFrames { n: 0, frames: [0; CACHE_CAP] }),
    count: AtomicUsize::new(0),
};
static CACHES: [CpuCache; MAX_CPUS] = [EMPTY_CACHE; MAX_CPUS];

#[inline]
fn this_cache() -> &'static CpuCache {
    &CACHES[crate::arch::percpu::current_index().min(MAX_CPUS - 1)]
}

fn cached_total() -> usize {
    CACHES.iter().map(|c| c.count.load(Ordering::Relaxed)).sum()
}

#[inline]
fn bit(i: usize) -> (usize, u64) { (i / 64, 1u64 << (i % 64)) }

/// Veces que un llamador tuvo que recurrir al montículo por falta de marcos.
pub static HEAP_FALLBACK: AtomicU64 = AtomicU64::new(0);
/// [2.2.0] Por CPU: se suman en cada fallo de página y en cada munmap; un
/// `lock xadd` global rebotaba la línea entre las CPU que llenan memoria.
pub static ALLOCATED_TOTAL: CpuCounter = CpuCounter::new();
pub static FREED_TOTAL: CpuCounter = CpuCounter::new();
/// [T-041] Liberaciones de físicos que el firmware nunca declaró RAM (huecos). Se
/// ignoran: si se aceptaran, `allocate` las entregaría como marcos de usuario.
pub static FREES_IGNORED: AtomicU64 = AtomicU64::new(0);
/// [T-003] Peticiones rechazadas por falta de marcos Y de margen en el montículo.
pub static FALLBACK_DENIED: AtomicU64 = AtomicU64::new(0);

#[inline]
fn index(paddr: usize) -> usize { (paddr - FRAMES_BASE) / PAGE_SIZE }

/// `true` si `paddr` (física o alias alto) pertenece al rango administrado.
/// No implica que esté asignado: sólo que su dueño es este asignador.
pub fn is_frame(paddr: usize) -> bool {
    let p = crate::mem::paging::virt_to_phys(paddr);
    if p < FRAMES_BASE || p >= FRAMES_LIMIT { return false; }
    let i = index(p);
    INITIALIZED.load(Ordering::Acquire) && EXISTS_MAP[i / 64].load(Ordering::Relaxed) & (1u64 << (i % 64)) != 0
}

/// Construye el mapa de bits a partir del mapa de memoria del arranque.
/// Devuelve el número de marcos utilizables registrados.
pub fn init() -> usize {
    let mut e = STATE.lock();
    if e.initialized { return e.total; }
    let mut registered = 0usize;
    if let Some(boot) = crate::bootinfo::get() {
        for r in crate::bootinfo::memory_regions(boot) {
            if r.kind != crate::bootinfo::MEM_USABLE_MAPPED && r.kind != crate::bootinfo::MEM_USABLE_UNMAPPED {
                continue;
            }
            let ini = (r.base as usize).max(FRAMES_BASE);
            let end_raw = match (r.base as usize).checked_add(r.length as usize) { Some(f) => f, None => usize::MAX };
            let end = end_raw.min(FRAMES_LIMIT);
            // Redondeo hacia dentro: sólo marcos COMPLETOS dentro de la región.
            let ini_al = (ini + PAGE_SIZE - 1) & !(PAGE_SIZE - 1);
            let end_aligned = end & !(PAGE_SIZE - 1);
            if end_aligned <= ini_al { continue; }
            let mut p = ini_al;
            while p < end_aligned {
                let i = index(p);
                FREE_MAP[i / 64].fetch_or(1u64 << (i % 64), Ordering::Relaxed);
                EXISTS_MAP[i / 64].fetch_or(1u64 << (i % 64), Ordering::Relaxed);
                registered += 1;
                p += PAGE_SIZE;
            }
        }
    }
    // Los módulos del cargador (raíz ext2 en RAM al arrancar desde ISO) viven
    // en RAM que el firmware declara utilizable: no pueden entregarse.
    if let Some(boot) = crate::bootinfo::get() {
        for m in crate::bootinfo::modules(boot) {
            let ini = (m.base as usize) & !(PAGE_SIZE - 1);
            let end = (m.base as usize).saturating_add(m.length as usize);
            let mut p = ini.max(FRAMES_BASE);
            while p < end.min(FRAMES_LIMIT) {
                let i = index(p);
                if EXISTS_MAP[i / 64].load(Ordering::Relaxed) & (1u64 << (i % 64)) != 0 {
                    FREE_MAP[i / 64].fetch_and(!(1u64 << (i % 64)), Ordering::Relaxed);
                    EXISTS_MAP[i / 64].fetch_and(!(1u64 << (i % 64)), Ordering::Relaxed);
                    registered -= 1;
                }
                p += PAGE_SIZE;
            }
        }
    }
    e.total = registered;
    e.free_count = registered;
    e.initialized = true;
    INITIALIZED.store(true, Ordering::Release);
    drop(e);
    { let _line = crate::drivers::serial::bloque(); // [2.2.0] una sola linea en la serie
        serial::write_str("[MARCOS] asignador de marcos fisicos: ");
        serial::write_usize(registered);
        serial::write_str(" marcos (");
        serial::write_usize(registered * PAGE_SIZE / (1024 * 1024));
        serial::write_str(" MiB) utilizables en ");
        serial::write_hex(FRAMES_BASE);
        serial::write_str("-");
        serial::write_hex(FRAMES_LIMIT);
        serial::write_str(" segun el mapa del firmware; montículo del núcleo intacto\n");
    }
    registered
}

fn clear(paddr: usize) {
    let v = crate::mem::paging::phys_to_virt(paddr) as *mut u8;
    // SAFETY: `paddr` es un marco del mapa recién asignado (lo llama `allocate_with` o la
    // asignación contigua, antes de entregarlo): 4 KiB de RAM con alias del núcleo que
    // nadie más tiene todavía.
    unsafe { core::ptr::write_bytes(v, 0, PAGE_SIZE); }
}

/// [T-026] Perfil de `allocate` (ciclos TSC acumulados): 0 espera del cerrojo,
/// 1 recorrido del mapa, 2 `limpiar`, 3 palabras recorridas.
/// [2.2.0] Sólo se mide al ir al mapa global (cada lote de la caché), no en
/// cada marco: el `rdtsc` y la suma global por marco eran parte de lo que no
/// escalaba. `limpiar` deja de medirse aquí (lo hace quien pide el marco).
#[allow(clippy::declare_interior_mutable_const)]
const ZERO_U64: AtomicU64 = AtomicU64::new(0);
pub static PROFILE: [AtomicU64; 4] = [ZERO_U64; 4];

/// Un marco de 4 KiB a cero. Devuelve la dirección FÍSICA.
pub fn allocate() -> Option<usize> { allocate_with(true) }

/// [2.2.0] Un marco SIN poner a cero, para quien lo va a sobrescribir entero
/// antes de que nadie más lo vea (las páginas de imagen que el ELF cubre de
/// punta a punta). Con contenido de otro proceso: nunca se mapea a medias.
pub fn allocate_uncleared() -> Option<usize> { allocate_with(false) }

fn allocate_with(zeroed: bool) -> Option<usize> {
    if !INITIALIZED.load(Ordering::Acquire) { return None; }
    let i = match take_from_cache() {
        Some(i) => i,
        None => match take_from_global() {
            Some(i) => i,
            None => steal_from_caches()?,
        },
    };
    let paddr = FRAMES_BASE + i * PAGE_SIZE;
    if zeroed { clear(paddr); }
    ALLOCATED_TOTAL.fetch_add(1, Ordering::Relaxed);
    Some(paddr)
}

/// Busca un marco libre en el mapa global y lo quita de él. Con `ESTADO` tomado.
/// `to_cache`: va a una caché por CPU; su bit de caché se pone ANTES de
/// quitarlo del mapa global (ver `CACHED_MAP`).
fn find_free(e: &mut State, to_cache: bool) -> Option<usize> {
    if !e.initialized || e.free_count == 0 { return None; }
    let n = WORDS;
    let start = e.next.min(n - 1);
    for step in 0..n {
        let w = (start + step) % n;
        let word = FREE_MAP[w].load(Ordering::Relaxed);
        if word == 0 { continue; }
        let b = word.trailing_zeros() as usize;
        let i = w * 64 + b;
        if i >= TOTAL_POSSIBLE { continue; }
        if to_cache { CACHED_MAP[w].fetch_or(1u64 << b, Ordering::SeqCst); }
        FREE_MAP[w].store(word & !(1u64 << b), Ordering::SeqCst);
        e.free_count -= 1;
        e.next = w;
        PROFILE[3].fetch_add(step as u64 + 1, Ordering::Relaxed);
        return Some(i);
    }
    None
}

/// Devuelve un marco (que no está en ninguna caché) al mapa global. Con `ESTADO` tomado.
fn return_to_global(e: &mut State, i: usize) {
    let (w, b) = bit(i);
    FREE_MAP[w].store(FREE_MAP[w].load(Ordering::Relaxed) | b, Ordering::SeqCst);
    e.free_count += 1;
    if w < e.next { e.next = w; }
}

fn update_peak(e: &mut State) {
    let used = e.total.saturating_sub(e.free_count + cached_total());
    if used > e.peak_used { e.peak_used = used; }
}

/// Un marco de la caché de esta CPU; si está vacía, la rellena con un lote.
fn take_from_cache() -> Option<usize> {
    let c = this_cache();
    let mut g = c.lock.try_lock()?;
    if g.n == 0 {
        let t0 = crate::time::pit::read_tsc_now();
        let mut e = STATE.lock();
        let t1 = crate::time::pit::read_tsc_now();
        while g.n < CACHE_BATCH {
            let i = match find_free(&mut e, true) { Some(i) => i, None => break };
            let k = g.n;
            g.frames[k] = i as u32;
            g.n += 1;
        }
        c.count.store(g.n, Ordering::Relaxed);
        update_peak(&mut e);
        drop(e);
        PROFILE[0].fetch_add(t1.wrapping_sub(t0), Ordering::Relaxed);
        PROFILE[1].fetch_add(crate::time::pit::read_tsc_now().wrapping_sub(t1), Ordering::Relaxed);
        if g.n == 0 { return None; }
    }
    g.n -= 1;
    let k = g.n;
    let i = g.frames[k] as usize;
    c.count.store(g.n, Ordering::Relaxed);
    drop(g);
    let (w, b) = bit(i);
    CACHED_MAP[w].fetch_and(!b, Ordering::Relaxed);
    Some(i)
}

/// Un marco directamente del mapa global (caché ocupada o vacía sin lote).
fn take_from_global() -> Option<usize> {
    let mut e = STATE.lock();
    let i = find_free(&mut e, false)?;
    update_peak(&mut e);
    Some(i)
}

/// Sin marcos en el mapa global: uno de la caché de cualquier CPU.
fn steal_from_caches() -> Option<usize> {
    for c in CACHES.iter() {
        if c.count.load(Ordering::Relaxed) == 0 { continue; }
        let mut g = match c.lock.try_lock() { Some(g) => g, None => continue };
        if g.n == 0 { continue; }
        g.n -= 1;
        let k = g.n;
        let i = g.frames[k] as usize;
        c.count.store(g.n, Ordering::Relaxed);
        drop(g);
        let (w, b) = bit(i);
        CACHED_MAP[w].fetch_and(!b, Ordering::Relaxed);
        return Some(i);
    }
    None
}

/// `n` marcos físicamente contiguos a cero (pila de usuario). Primer ajuste.
/// Sólo mira el mapa global: lo que está en las cachés cuenta como ocupado.
pub fn allocate_contiguous(n: usize) -> Option<usize> {
    if n == 0 { return None; }
    if n == 1 { return allocate(); }
    let mut e = STATE.lock();
    if !e.initialized || e.free_count < n { return None; }
    let mut run_len = 0usize;
    let mut i = 0usize;
    while i < TOTAL_POSSIBLE {
        let w = i / 64;
        let word = FREE_MAP[w].load(Ordering::Relaxed);
        if word == 0 { run_len = 0; i = (w + 1) * 64; continue; }
        if word & (1u64 << (i % 64)) != 0 {
            run_len += 1;
            if run_len == n {
                let first = i + 1 - n;
                for k in first..=i {
                    let (wk, bk) = bit(k);
                    FREE_MAP[wk].store(FREE_MAP[wk].load(Ordering::Relaxed) & !bk, Ordering::Relaxed);
                }
                e.free_count -= n;
                update_peak(&mut e);
                drop(e);
                let paddr = FRAMES_BASE + first * PAGE_SIZE;
                for k in 0..n { clear(paddr + k * PAGE_SIZE); }
                ALLOCATED_TOTAL.fetch_add(n as u64, Ordering::Relaxed);
                return Some(paddr);
            }
        } else {
            run_len = 0;
        }
        i += 1;
    }
    None
}

fn warn_double_free(p: usize) {
    let _line = crate::drivers::serial::bloque(); // [2.2.0] una sola linea en la serie
    serial::write_str("[MARCOS] AVISO: doble liberacion de 0x");
    serial::write_hex(p);
    serial::write_str("\n");
}

/// Devuelve un marco. Ignora (y cuenta) direcciones fuera de rango o dobles
/// liberaciones: nunca corrompe el mapa.
/// [2.2.0] Sin `ESTADO` en el caso normal: va a la caché de esta CPU.
pub fn free(paddr: usize) {
    let p = crate::mem::paging::virt_to_phys(paddr) & !(PAGE_SIZE - 1);
    if p < FRAMES_BASE || p >= FRAMES_LIMIT { return; }
    if !INITIALIZED.load(Ordering::Acquire) { return; }
    let i = index(p);
    let (w, b) = bit(i);
    if EXISTS_MAP[w].load(Ordering::Relaxed) & b == 0 {
        // [T-041] No es RAM declarada por el firmware: el hueco PCI/MMIO
        // cae dentro del rango del mapa de bits. Marcarlo libre lo hacía
        // asignable y el espacio de usuario acababa mapeado a memoria
        // inexistente (lecturas 0 -> ejecución de ceros -> #PF CR2=0).
        FREES_IGNORED.fetch_add(1, Ordering::Relaxed);
        return;
    }
    // Ya libre en el mapa global, o ya en una caché: doble liberación. El
    // orden (mapa global primero, luego el bit de caché con fetch_or) casa con
    // el de los traspasos, que marcan el destino antes de borrar el origen.
    if FREE_MAP[w].load(Ordering::SeqCst) & b != 0 { warn_double_free(p); return; }
    if CACHED_MAP[w].fetch_or(b, Ordering::SeqCst) & b != 0 { warn_double_free(p); return; }
    FREED_TOTAL.fetch_add(1, Ordering::Relaxed);
    let c = this_cache();
    if let Some(mut g) = c.lock.try_lock() {
        if g.n == CACHE_CAP {
            // Llena: medio lote vuelve al mapa global con una sola toma.
            let mut e = STATE.lock();
            for _ in 0..CACHE_BATCH {
                g.n -= 1;
                let k = g.n;
                let j = g.frames[k] as usize;
                return_to_global(&mut e, j);
                let (wj, bj) = bit(j);
                CACHED_MAP[wj].fetch_and(!bj, Ordering::SeqCst);
            }
            drop(e);
        }
        let k = g.n;
        g.frames[k] = i as u32;
        g.n += 1;
        c.count.store(g.n, Ordering::Relaxed);
        return;
    }
    // Caché ocupada (una interrupción sobre esta CPU mientras la usaba): al
    // mapa global, marcado libre ANTES de quitar el bit de caché.
    let mut e = STATE.lock();
    return_to_global(&mut e, i);
    CACHED_MAP[w].fetch_and(!b, Ordering::SeqCst);
}

pub fn free_contiguous(paddr: usize, n: usize) {
    for k in 0..n { free(paddr + k * PAGE_SIZE); }
}

/// (total, libres, pico_usados, respaldo_heap). `libres` incluye los marcos
/// guardados en las cachés por CPU (son libres: cualquiera puede recibirlos).
pub fn stats() -> (usize, usize, usize, u64) {
    let e = STATE.lock();
    (e.total, e.free_count + cached_total(), e.peak_used, HEAP_FALLBACK.load(Ordering::Relaxed))
}
