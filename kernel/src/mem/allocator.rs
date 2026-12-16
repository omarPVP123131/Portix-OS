// kernel/src/mem/allocator.rs
//
// Buddy System Allocator — O(log N) alloc/free, sin fragmentación externa.
//
// Sin deuda de `// SAFETY:` (RFC-0024, regla 7; T-214): clippy vigila que siga así.
// Documentado en T-224.
//
// Cambios respecto a v1:
//   • AllocStats: contadores atómicos visibles desde la UI (sin lock).
//   • Serial debug en init() — imprime mapa de bloques iniciales.
//   • Trazas alloc/free bajo cfg(debug_assertions).

#![deny(clippy::undocumented_unsafe_blocks)]

use super::{HEAP_SIZE, HEAP_START, MAX_ORDER, MIN_ORDER, ORDER_COUNT};
use crate::drivers::serial::{self, Level};
use core::alloc::{GlobalAlloc, Layout};
use core::ptr;
use core::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

// ── Estadísticas públicas (accesibles desde la UI sin bloqueo) ────────────────

pub struct AllocStats {
    pub total_allocs:  AtomicUsize,
    pub total_frees:   AtomicUsize,
    pub failed_allocs: AtomicUsize,
    /// [T-011] bytes realmente ocupados (suma de 1<<orden de los bloques entregados).
    pub bytes_en_uso:  AtomicUsize,
    pub free_blocks:   [AtomicUsize; ORDER_COUNT],
}

// Macro auxiliar para inicializar el array en const context
macro_rules! atomic_array {
    ($n:expr) => {{
        // Rust permite esto en nightly con feature(inline_const) pero en stable
        // la única forma es listar literalmente. Como ORDER_COUNT = 19, lo listamos.
        [
            AtomicUsize::new(0), AtomicUsize::new(0), AtomicUsize::new(0),
            AtomicUsize::new(0), AtomicUsize::new(0), AtomicUsize::new(0),
            AtomicUsize::new(0), AtomicUsize::new(0), AtomicUsize::new(0),
            AtomicUsize::new(0), AtomicUsize::new(0), AtomicUsize::new(0),
            AtomicUsize::new(0), AtomicUsize::new(0), AtomicUsize::new(0),
            AtomicUsize::new(0), AtomicUsize::new(0), AtomicUsize::new(0),
            AtomicUsize::new(0), // 19 elementos = ORDER_COUNT
        ]
    }};
}

impl AllocStats {
    const fn new() -> Self {
        Self {
            total_allocs:  AtomicUsize::new(0),
            total_frees:   AtomicUsize::new(0),
            failed_allocs: AtomicUsize::new(0),
            bytes_en_uso:  AtomicUsize::new(0),
            free_blocks:   atomic_array!(ORDER_COUNT),
        }
    }
}

// [T-224] Sin `unsafe impl Sync`: todos los campos son atómicos, así que ya es `Sync`.

pub static ALLOC_STATS: AllocStats = AllocStats::new();

// ── Tipos internos ────────────────────────────────────────────────────────────

#[repr(C)]
struct FreeNode {
    next: *mut FreeNode,
    prev: *mut FreeNode,
}

impl FreeNode {
    #[inline]
    unsafe fn init(ptr: *mut u8) -> *mut FreeNode {
        let node = ptr as *mut FreeNode;
        (*node).next = ptr::null_mut();
        (*node).prev = ptr::null_mut();
        node
    }
}

// ── Estado del allocator ──────────────────────────────────────────────────────

struct BuddyInner {
    free_lists: [*mut FreeNode; ORDER_COUNT],
}

// SAFETY: los punteros de las listas apuntan a bloques libres del montículo, que es
// memoria global del núcleo y no de un hilo: pasar la estructura a otro hilo no
// invalida nada. (No es `Sync`: solo se toca por `BuddyAllocator`, con su cerrojo.)
unsafe impl Send for BuddyInner {}

impl BuddyInner {
    const fn new() -> Self {
        Self {
            free_lists: [ptr::null_mut(); ORDER_COUNT],
        }
    }
}

pub struct BuddyAllocator {
    inner:   core::cell::UnsafeCell<BuddyInner>,
    inited:  AtomicBool,
    locked:  AtomicBool,
}

// SAFETY: `inner` solo se toca entre `lock_irqsave` y `unlock_irqrestore` (cerrojo
// `locked` con IF=0, así que tampoco una interrupción de esta CPU entra a la vez) o en
// `init`, que corre una vez antes de que haya otro hilo; el resto son atómicos.
unsafe impl Sync for BuddyAllocator {}

impl BuddyAllocator {
    pub const fn new() -> Self {
        Self {
            inner:  core::cell::UnsafeCell::new(BuddyInner::new()),
            inited: AtomicBool::new(false),
            locked: AtomicBool::new(false),
        }
    }

    /// Inicializa el heap y emite el mapa de bloques por serial.
    ///
    /// # Safety
    /// Llamar exactamente una vez, antes de cualquier alloc/free.
    pub unsafe fn init(&self) {
        if self.inited.swap(true, Ordering::AcqRel) {
            return;
        }

        serial::log_level(Level::Info, "HEAP", "Inicializando buddy allocator...");
        serial::write_str("[  INF ] HEAP  rango: ");
        serial::write_hex(HEAP_START);
        serial::write_str(" - ");
        serial::write_hex(HEAP_START + HEAP_SIZE);
        serial::write_byte(b'\n');

        let inner = &mut *self.inner.get();
        let mut addr  = HEAP_START;
        let end       = HEAP_START + HEAP_SIZE;
        let mut count = 0usize;

        while addr < end {
            let remaining = end - addr;
            let mut ord = MAX_ORDER;
            loop {
                let sz = 1usize << ord;
                if sz <= remaining && (addr & (sz - 1)) == 0 {
                    break;
                }
                if ord == MIN_ORDER { break; }
                ord -= 1;
            }
            let sz = 1usize << ord;

            // Log de cada bloque inicial
            serial::write_str("[  INF ] HEAP  bloque ord=");
            serial::write_u32(ord as u32);
            serial::write_str(" sz=");
            serial::write_usize(sz >> 10); // KiB
            serial::write_str("K @ ");
            serial::write_hex(addr);
            serial::write_byte(b'\n');

            inner_push(inner, ord, addr as *mut u8);
            ALLOC_STATS.free_blocks[ord_idx(ord)].fetch_add(1, Ordering::Relaxed);
            addr  += sz;
            count += 1;
        }

        serial::write_str("[   OK ] HEAP  listo — ");
        serial::write_usize(count);
        serial::write_str(" bloques libres, ");
        serial::write_usize(HEAP_SIZE >> 10);
        serial::write_str(" KiB totales\n");
    }

    #[inline(always)]
    fn lock_irqsave(&self) -> u64 {
        let flags: u64;
        // SAFETY: lee RFLAGS por la pila (push y pop equilibrados); no toca otra memoria.
        unsafe { core::arch::asm!("pushfq; pop {}", out(reg) flags, options(nostack)); }
        // SAFETY: ring 0; `unlock_irqrestore` devuelve IF a su valor de `flags`. Sin
        // `nomem`: hace de barrera del compilador para la sección crítica.
        unsafe { core::arch::asm!("cli", options(nostack)); }
        while self.locked
            .compare_exchange_weak(false, true, Ordering::Acquire, Ordering::Relaxed)
            .is_err()
        {
            core::hint::spin_loop();
        }
        flags
    }

    #[inline(always)]
    fn unlock_irqrestore(&self, flags: u64) {
        self.locked.store(false, Ordering::Release);
        if flags & 0x200 != 0 {
            // SAFETY: IF estaba a 1 al tomar el cerrojo (`flags`): se restaura tal cual.
            unsafe { core::arch::asm!("sti", options(nostack)); }
        }
    }
}

// ── Mapa de bloques libres ───────────────────────────────────────────────────
//
// [2.2.0] Un bit por bloque posible de cada orden: 1 = ese bloque está en su
// lista libre. Antes, saber si el compañero de un bloque estaba libre
// (`find_buddy`) recorría la lista entera de su orden, y `dealloc` la recorría
// otra vez para detectar una doble liberación: con miles de bloques de 16-64
// bytes en lista, cada `free` costaba miles de saltos de puntero. En `stat`
// (con TCG) el asignador era el 18 % del tiempo del núcleo. Ahora las dos
// preguntas son un bit. Tamaño: Σ HEAP_SIZE >> o bits ≈ 1 MiB en .bss (el
// núcleo termina hacia los 8 MiB físicos y el montículo empieza en 16).

const fn order_words(o: usize) -> usize {
    let bits = HEAP_SIZE >> o;
    if bits < 64 { 1 } else { bits / 64 }
}

const fn order_offset(o: usize) -> usize {
    let mut d = 0;
    let mut i = MIN_ORDER;
    while i < o { d += order_words(i); i += 1; }
    d
}

const MAP_WORDS: usize = order_offset(MAX_ORDER + 1);

static mut FREE_MAP: [u64; MAP_WORDS] = [0; MAP_WORDS];

#[inline(always)]
fn map_position(order: usize, addr: usize) -> (usize, u64) {
    let i = (addr - HEAP_START) >> order;
    (order_offset_rt(order) + i / 64, 1u64 << (i % 64))
}

/// Desplazamientos precalculados (const) indexados por orden.
static ORDER_OFFSETS: [usize; ORDER_COUNT] = {
    let mut t = [0usize; ORDER_COUNT];
    let mut o = MIN_ORDER;
    while o <= MAX_ORDER { t[o - MIN_ORDER] = order_offset(o); o += 1; }
    t
};

#[inline(always)]
fn order_offset_rt(order: usize) -> usize { ORDER_OFFSETS[order - MIN_ORDER] }

/// Sólo con el cerrojo del asignador tomado.
#[inline(always)]
unsafe fn mark_free(order: usize, addr: usize, libre: bool) {
    let (w, m) = map_position(order, addr);
    let p = core::ptr::addr_of_mut!(FREE_MAP) as *mut u64;
    if libre { *p.add(w) |= m; } else { *p.add(w) &= !m; }
}

#[inline(always)]
unsafe fn is_free(order: usize, addr: usize) -> bool {
    let (w, m) = map_position(order, addr);
    let p = core::ptr::addr_of!(FREE_MAP) as *const u64;
    *p.add(w) & m != 0
}

/// Contadores de estadística que sólo se tocan con el cerrojo del asignador
/// tomado: carga y guarda sin `lock` (un `lock xadd` por contador costaba más
/// que la propia operación de lista).
#[inline(always)]
fn add_locked(c: &AtomicUsize, v: usize) {
    c.store(c.load(Ordering::Relaxed).wrapping_add(v), Ordering::Relaxed);
}
#[inline(always)]
fn sub_locked(c: &AtomicUsize, v: usize) {
    c.store(c.load(Ordering::Relaxed).wrapping_sub(v), Ordering::Relaxed);
}

// ── Operaciones sobre listas libres ──────────────────────────────────────────

#[inline(always)]
fn ord_idx(order: usize) -> usize {
    order - MIN_ORDER
}

#[inline]
unsafe fn inner_push(inner: &mut BuddyInner, order: usize, ptr: *mut u8) {
    let idx  = ord_idx(order);
    mark_free(order, ptr as usize, true);
    let node = FreeNode::init(ptr);
    let head = inner.free_lists[idx];
    (*node).next = head;
    (*node).prev = ptr::null_mut();
    if !head.is_null() {
        (*head).prev = node;
    }
    inner.free_lists[idx] = node;
}

#[inline]
unsafe fn inner_pop(inner: &mut BuddyInner, order: usize) -> Option<*mut u8> {
    let idx  = ord_idx(order);
    let node = inner.free_lists[idx];
    if node.is_null() {
        return None;
    }
    let next = (*node).next;
    inner.free_lists[idx] = next;
    if !next.is_null() {
        (*next).prev = ptr::null_mut();
    }
    mark_free(order, node as usize, false);
    Some(node as *mut u8)
}

#[inline]
unsafe fn inner_remove(inner: &mut BuddyInner, order: usize, ptr: *mut u8) {
    let idx  = ord_idx(order);
    mark_free(order, ptr as usize, false);
    let node = ptr as *mut FreeNode;
    let prev = (*node).prev;
    let next = (*node).next;
    if prev.is_null() {
        inner.free_lists[idx] = next;
    } else {
        (*prev).next = next;
    }
    if !next.is_null() {
        (*next).prev = prev;
    }
}

/// ¿Está el bloque `buddy_addr` de orden `order` en su lista libre? (un bit)
#[inline]
unsafe fn find_buddy(_inner: &mut BuddyInner, order: usize, buddy_addr: usize) -> bool {
    is_free(order, buddy_addr)
}

#[inline(always)]
fn buddy_of(addr: usize, order: usize) -> usize {
    let size   = 1usize << order;
    let offset = addr - HEAP_START;
    HEAP_START + (offset ^ size)
}

impl BuddyAllocator {
    /// [T-242] Encoger sin mover: el bloque queda en el orden de `new_size` y las
    /// mitades altas sobrantes (una por orden, disjuntas) vuelven a sus listas.
    /// Antes `realloc` devolvía el mismo bloque sin más, pero el `dealloc`
    /// posterior llega con el tamaño nuevo y solo liberaba su primera parte: el
    /// resto se perdía para siempre (`shrink_to_fit`, `into_boxed_slice`...).
    /// Partir en el sitio nunca falla, a diferencia de reservar otro y copiar.
    ///
    /// Sólo con `old_ptr` reservado por este asignador con `old_layout`.
    unsafe fn shrink_in_place(&self, old_ptr: *mut u8, old_layout: Layout, new_size: usize) {
        let old_order = order_for(old_layout.size().max(old_layout.align()).max(1 << MIN_ORDER));
        let new_order = order_for(new_size.max(old_layout.align()).max(1 << MIN_ORDER));
        if new_order >= old_order || old_order > MAX_ORDER {
            return;
        }
        let flags = self.lock_irqsave();
        let inner = &mut *self.inner.get();
        let base = old_ptr as usize;
        for ord in new_order..old_order {
            // El compañero de cada mitad es la parte que se queda (no está libre),
            // así que `buddy_free` la deja tal cual en el orden `ord`.
            buddy_free(inner, (base + (1usize << ord)) as *mut u8, ord);
        }
        sub_locked(&ALLOC_STATS.bytes_en_uso, (1usize << old_order) - (1usize << new_order));
        self.unlock_irqrestore(flags);
    }
}

// ── GlobalAlloc ───────────────────────────────────────────────────────────────

// SAFETY: `alloc` devuelve null o un bloque del montículo de `need >= size` bytes
// alineado a `need >= align` (los bloques buddy de orden k están alineados a 2^k), que
// nadie más tiene hasta su `dealloc`; `dealloc` calcula el mismo orden con el mismo
// `layout` (contrato de `GlobalAlloc`) y devuelve el bloque a su lista con el cerrojo.
unsafe impl GlobalAlloc for BuddyAllocator {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        if !self.inited.load(Ordering::Acquire) {
            return ptr::null_mut();
        }
        let need  = layout.size().max(layout.align()).max(1 << MIN_ORDER);
        if need > (1usize << MAX_ORDER) {
            ALLOC_STATS.failed_allocs.fetch_add(1, Ordering::Relaxed);
            return ptr::null_mut();
        }
        let order = order_for(need);
        if order > MAX_ORDER {
            ALLOC_STATS.failed_allocs.fetch_add(1, Ordering::Relaxed);
            return ptr::null_mut();
        }

        let flags = self.lock_irqsave();
        let result = buddy_alloc(&mut *self.inner.get(), order);
        if !result.is_null() {
            add_locked(&ALLOC_STATS.total_allocs, 1);
            // [T-011] free_blocks se ajusta dentro de buddy_alloc (pop en found_ord,
            // push de cada mitad al partir); aqui solo los bytes entregados.
            add_locked(&ALLOC_STATS.bytes_en_uso, 1usize << order);
        }
        self.unlock_irqrestore(flags);

        if result.is_null() {
            ALLOC_STATS.failed_allocs.fetch_add(1, Ordering::Relaxed);
            #[cfg(debug_assertions)]
            serial::log_level(Level::Warn, "HEAP", "OOM — alloc fallida");
        } else {
            #[cfg(debug_assertions)]
            {
                serial::write_str("[ DBG ] HEAP  alloc ord=");
                serial::write_u32(order as u32);
                serial::write_str(" @ ");
                serial::write_hex(result as usize);
                serial::write_byte(b'\n');
            }
        }
        result
    }

    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        let need  = layout.size().max(layout.align()).max(1 << MIN_ORDER);
        if need > (1usize << MAX_ORDER) {
            serial::log_level(Level::Warn, "HEAP", "dealloc: size exceeds max order, leaking");
            return;
        }
        let order = order_for(need);

        let flags = self.lock_irqsave();
        if buddy_free(&mut *self.inner.get(), ptr, order) {
            add_locked(&ALLOC_STATS.total_frees, 1);
            // [T-011] free_blocks se ajusta dentro de buddy_free (orden final tras fusion).
            sub_locked(&ALLOC_STATS.bytes_en_uso, 1usize << order);
        }
        self.unlock_irqrestore(flags);

        #[cfg(debug_assertions)]
        {
            serial::write_str("[ DBG ] HEAP  free  ord=");
            serial::write_u32(order as u32);
            serial::write_str(" @ ");
            serial::write_hex(ptr as usize);
            serial::write_byte(b'\n');
        }
    }

    unsafe fn alloc_zeroed(&self, layout: Layout) -> *mut u8 {
        let ptr = self.alloc(layout);
        if !ptr.is_null() {
            ptr::write_bytes(ptr, 0, layout.size());
        }
        ptr
    }

    unsafe fn realloc(&self, old_ptr: *mut u8, old_layout: Layout, new_size: usize) -> *mut u8 {
        if old_ptr.is_null() {
            let new_layout = match Layout::from_size_align(new_size, old_layout.align()) {
                Ok(l)  => l,
                Err(_) => return ptr::null_mut(),
            };
            return self.alloc(new_layout);
        }
        if new_size <= old_layout.size() {
            self.shrink_in_place(old_ptr, old_layout, new_size);
            return old_ptr;
        }
        let new_layout = match Layout::from_size_align(new_size, old_layout.align()) {
            Ok(l)  => l,
            Err(_) => return ptr::null_mut(),
        };
        let need = new_layout.size().max(new_layout.align()).max(1 << MIN_ORDER);
        // [T-005b, defecto 31 — autorizado por el usuario, 30-10-2026] La misma guarda
        // que `alloc`/`dealloc`: por encima del orden máximo `order_for` satura y
        // `new_order <= old_order` devolvía el MISMO bloque de 4 MiB para una
        // petición de 8 MiB (el ramfs creciendo un `Vec`): el llamador escribía
        // fuera del bloque y corrompía las kernel stacks vecinas (#UD/#GP en dos CPUs).
        if need > (1usize << MAX_ORDER) {
            ALLOC_STATS.failed_allocs.fetch_add(1, Ordering::Relaxed);
            return ptr::null_mut();
        }
        let new_order = order_for(need);
        let old_need = old_layout.size().max(old_layout.align()).max(1 << MIN_ORDER);
        let old_order = order_for(old_need);
        if new_order <= old_order {
            return old_ptr;
        }
        let flags = self.lock_irqsave();
        let inner = &mut *self.inner.get();
        // [T-242] Crecer en el sitio absorbiendo a los compañeros libres. Antes se
        // sacaban de su lista según se encontraban y, si uno de más arriba no estaba
        // libre, los ya sacados se perdían para siempre; y al crecer no se tocaban
        // los contadores: `bytes_en_uso` se quedaba en el orden viejo (el `dealloc`
        // del nuevo lo hacía dar la vuelta por debajo de cero, y con él
        // `monticulo_con_margen`) y `free_blocks` seguía contando a los absorbidos.
        // Ahora primero se comprueba que estén libres todos y después se absorben.
        if all_buddies_free(old_ptr as usize, old_order, new_order) {
            let mut addr = old_ptr as usize;
            for ord in old_order..new_order {
                let buddy_addr = buddy_of(addr, ord);
                inner_remove(inner, ord, buddy_addr as *mut u8);
                sub_locked(&ALLOC_STATS.free_blocks[ord_idx(ord)], 1);
                addr = addr.min(buddy_addr);
            }
            add_locked(&ALLOC_STATS.bytes_en_uso, (1usize << new_order) - (1usize << old_order));
            self.unlock_irqrestore(flags);
            if addr != old_ptr as usize {
                ptr::copy(old_ptr, addr as *mut u8, old_layout.size());
            }
            addr as *mut u8
        } else {
            self.unlock_irqrestore(flags);
            let new_ptr = self.alloc(new_layout);
            if !new_ptr.is_null() {
                let copy_size = old_layout.size().min(new_size);
                ptr::copy_nonoverlapping(old_ptr, new_ptr, copy_size);
                self.dealloc(old_ptr, old_layout);
            }
            new_ptr
        }
    }
}

// ── Lógica core alloc/free ────────────────────────────────────────────────────

/// [T-242] ¿Están libres los compañeros de `addr` en cada orden de `from` a
/// `to` (sin incluir `to`)? Son bloques disjuntos entre sí y con `addr`, así que
/// mirarlos todos antes de sacar ninguno equivale a sacarlos uno a uno.
/// Sólo con el cerrojo del asignador tomado (lee el mapa de bloques libres).
unsafe fn all_buddies_free(start: usize, from: usize, to: usize) -> bool {
    let mut addr = start;
    for ord in from..to {
        let buddy_addr = buddy_of(addr, ord);
        if ord >= MAX_ORDER || buddy_addr < HEAP_START || buddy_addr >= HEAP_START + HEAP_SIZE
            || !is_free(ord, buddy_addr)
        {
            return false;
        }
        addr = addr.min(buddy_addr);
    }
    true
}

#[inline]
fn order_for(size: usize) -> usize {
    let mut ord = MIN_ORDER;
    let mut blk = 1usize << MIN_ORDER;
    while blk < size && ord < MAX_ORDER {
        ord += 1;
        blk <<= 1;
    }
    ord
}

unsafe fn buddy_alloc(inner: &mut BuddyInner, order: usize) -> *mut u8 {
    let mut found_ord = MAX_ORDER + 1;
    for o in order..=MAX_ORDER {
        if !inner.free_lists[ord_idx(o)].is_null() {
            found_ord = o;
            break;
        }
    }
    if found_ord > MAX_ORDER {
        return ptr::null_mut();
    }

    let ptr = match inner_pop(inner, found_ord) {
        Some(p) => p,
        None => {
            serial::log("ALLOCATOR", "CRITICAL: buddy allocation failed - list corruption?\n");
            return ptr::null_mut();
        }
    };
    // [T-011] el bloque extraido deja de estar libre en su orden de origen
    sub_locked(&ALLOC_STATS.free_blocks[ord_idx(found_ord)], 1);
    let mut cur_ord = found_ord;

    while cur_ord > order {
        cur_ord -= 1;
        let buddy_ptr = (ptr as usize + (1 << cur_ord)) as *mut u8;
        inner_push(inner, cur_ord, buddy_ptr);
        // Actualizar contador de bloques libres por split
        add_locked(&ALLOC_STATS.free_blocks[ord_idx(cur_ord)], 1);

        #[cfg(target_arch = "x86_64")]
        core::arch::x86_64::_mm_prefetch(
            buddy_ptr as *const i8,
            core::arch::x86_64::_MM_HINT_T0,
        );
    }
    ptr
}

/// Devuelve false si era una doble liberación (no se toca nada).
unsafe fn buddy_free(inner: &mut BuddyInner, ptr: *mut u8, order: usize) -> bool {
    let mut addr = ptr as usize;
    let mut ord  = order;
    if addr < HEAP_START || addr >= HEAP_START + HEAP_SIZE || (addr - HEAP_START) & ((1usize << order) - 1) != 0 {
        serial::log("ALLOCATOR", "CRITICAL: free de un puntero fuera del montículo o desalineado\n");
        return false;
    }
    // [2.2.0] El propio bloque ya en su lista libre: doble liberación (antes
    // sólo se veía si el bloque no se había fusionado, y recorriendo la lista).
    if is_free(ord, addr) {
        serial::log("ALLOCATOR", "CRITICAL: double-free detected\n");
        return false;
    }

    loop {
        if ord >= MAX_ORDER { break; }
        let buddy_addr = buddy_of(addr, ord);
        if buddy_addr < HEAP_START || buddy_addr >= HEAP_START + HEAP_SIZE { break; }
        if !find_buddy(inner, ord, buddy_addr) { break; }

        inner_remove(inner, ord, buddy_addr as *mut u8);
        // El bloque del buddy desaparece de su orden
        sub_locked(&ALLOC_STATS.free_blocks[ord_idx(ord)], 1);

        addr  = addr.min(buddy_addr);
        ord  += 1;
    }

    if find_buddy(inner, ord, addr) {
        serial::log("ALLOCATOR", "CRITICAL: double-free detected\n");
        return false;
    }
    inner_push(inner, ord, addr as *mut u8);
    // [T-011] el bloque (posiblemente fusionado) queda libre en su orden final
    add_locked(&ALLOC_STATS.free_blocks[ord_idx(ord)], 1);
    true
}