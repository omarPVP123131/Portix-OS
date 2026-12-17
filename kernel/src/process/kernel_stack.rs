// kernel/src/process/kernel_stack.rs
//
// [T-251] Pilas de núcleo de los procesos con página de guarda.
//
// Cada proceso e hilo tiene una pila de núcleo propia: la usan sus llamadas al sistema, sus
// fallos de página y las interrupciones que llegan mientras corre. Antes eran 16 KiB del
// montículo sin nada debajo, y un desbordamiento escribía en silencio en el bloque vecino
// (T-244: la descompresión zstd pisó el PML4 del proceso y el núcleo quedó en un bucle de #PF).
//
// Ahora cada pila es un bloque de 32 KiB del montículo, alineado a su tamaño:
//
//   base                base + GUARD_SIZE                                 base + BLOCK_SIZE
//   | guarda (4 KiB, sin mapear) | pila utilizable (28 KiB, crece hacia abajo) | <- tope (RSP0)
//
// La guarda es una PTE no presente en las tablas compartidas de la mitad superior
// (`paging::set_kernel_stack_guard`). Lo primero que la toca es un `call`, un `push` o la
// sonda de pila de una función con un marco grande: kernel/x86_64-portix.json lleva
// `"stack-probes": {"kind": "inline"}` desde T-251, así que un marco de más de 4 KiB baja de
// página en página y no puede saltarse la guarda (antes `cmd_mv` restaba 66 KiB de golpe). El acceso da #PF; si la CPU ya no puede apilar
// el marco del #PF, da #DF, que corre en su propia pila (IST1). Los dos manejadores
// reconocen la guarda y escriben `[PILA-DESBORDADA]` antes de parar.
//
// Reservar una guarda nueva parte, si hace falta, la página de 2 MiB del mapa directo e
// invalida la TLB de todas las CPU. Para no pagar ese shootdown en cada `fork`, los bloques
// liberados se guardan con su guarda puesta en una caché pequeña (`CACHE_SLOTS`) y la
// siguiente reserva los reutiliza.

// Sin deuda de `// SAFETY:` (RFC-0024, regla 7; T-214): clippy vigila que siga así.
#![deny(clippy::undocumented_unsafe_blocks)]

use core::alloc::Layout;
use core::sync::atomic::{AtomicU64, AtomicUsize, Ordering};

use crate::drivers::serial;
use crate::mem::paging::{self, PAGE_SIZE};

/// Bloque entero de una pila: guarda + parte utilizable. `base + BLOCK_SIZE` es el tope.
pub const BLOCK_SIZE: usize = 32 * 1024;
/// Página sin mapear en la base del bloque.
pub const GUARD_SIZE: usize = PAGE_SIZE;
/// Lo que la pila puede crecer antes de tocar la guarda.
pub const USABLE_SIZE: usize = BLOCK_SIZE - GUARD_SIZE;

/// Bloques liberados que se conservan con la guarda puesta (como mucho 512 KiB).
const CACHE_SLOTS: usize = 16;
#[allow(clippy::declare_interior_mutable_const)]
const EMPTY_SLOT: AtomicUsize = AtomicUsize::new(0);
static CACHE: [AtomicUsize; CACHE_SLOTS] = [EMPTY_SLOT; CACHE_SLOTS];

/// Guardas puestas desde el arranque (cada una costó un shootdown) y reservas servidas desde
/// la caché.
pub static GUARDS_SET: AtomicU64 = AtomicU64::new(0);
pub static CACHE_HITS: AtomicU64 = AtomicU64::new(0);

/// Una pila de núcleo reservada: `base` es el principio del bloque (la guarda) y `top` el
/// valor inicial de RSP.
#[derive(Clone, Copy)]
pub struct KernelStack {
    pub base: usize,
    pub top: usize,
}

fn block_layout() -> Option<Layout> {
    Layout::from_size_align(BLOCK_SIZE, BLOCK_SIZE).ok()
}

fn zero_usable(base: usize) {
    // SAFETY: `base` es un bloque de pila de BLOCK_SIZE bytes que nadie usa (recién reservado
    // o sacado de la caché); su parte utilizable, por encima de la guarda, está mapeada.
    unsafe { core::ptr::write_bytes((base + GUARD_SIZE) as *mut u8, 0, USABLE_SIZE) };
}

/// Reserva una pila de núcleo a cero con su guarda. `None` si el montículo no tiene un bloque
/// libre o la guarda no se puede poner (sin memoria para partir la página de 2 MiB).
pub fn allocate() -> Option<KernelStack> {
    for slot in CACHE.iter() {
        let base = slot.swap(0, Ordering::AcqRel);
        if base != 0 {
            CACHE_HITS.fetch_add(1, Ordering::Relaxed);
            zero_usable(base);
            return Some(KernelStack { base, top: base + BLOCK_SIZE });
        }
    }
    let layout = block_layout()?;
    // SAFETY: `layout` tiene tamaño y alineamiento no nulos.
    let ptr = unsafe { alloc::alloc::alloc_zeroed(layout) };
    if ptr.is_null() { return None; }
    let base = ptr as usize;
    if let Err(motivo) = paging::set_kernel_stack_guard(base) {
        serial::write_str("[PILA] no se pudo poner la guarda: ");
        serial::write_str(motivo);
        serial::write_str("\n");
        // SAFETY: el bloque es de `alloc_zeroed` con este mismo `layout` y no se ha publicado.
        unsafe { alloc::alloc::dealloc(ptr, layout) };
        return None;
    }
    GUARDS_SET.fetch_add(1, Ordering::Relaxed);
    Some(KernelStack { base, top: base + BLOCK_SIZE })
}

/// Devuelve la pila que empieza en `base`. Nadie puede estar ejecutando sobre ella (lo
/// garantizan `diferir_pila` y `process_exit`). Va a la caché si hay hueco; si no, la guarda
/// vuelve al mapa y el bloque al montículo.
pub fn release(base: usize) {
    if base == 0 { return; }
    for slot in CACHE.iter() {
        if slot.compare_exchange(0, base, Ordering::AcqRel, Ordering::Relaxed).is_ok() {
            return;
        }
    }
    paging::clear_kernel_stack_guard(base);
    if let Some(layout) = block_layout() {
        // SAFETY: `base` salió de `allocate` con este mismo `layout`, su guarda ya está otra vez
        // mapeada y nadie la usa.
        unsafe { alloc::alloc::dealloc(base as *mut u8, layout) };
    }
}

/// ¿`fault_addr` cae en la guarda de una pila de núcleo? Sin cerrojos: sirve en #DF.
pub fn is_guard_address(fault_addr: u64) -> bool {
    paging::is_kernel_stack_guard(fault_addr as usize)
}

/// Línea de serie de un desbordamiento: la lee el runner (T-251) y la ve quien depure.
/// Sin memoria dinámica ni cerrojos propios; `source` dice qué manejador lo vio. Las
/// direcciones salen con `serial::write_hex`, que ya pone el `0x`.
pub fn report_overflow(source: &str, fault_addr: u64, rip: u64, rsp: u64) {
    let guard = (fault_addr as usize) & !(PAGE_SIZE - 1);
    // La línea sale entera aunque otra CPU escriba a la vez (el runner la busca literal).
    let _line = serial::bloque();
    serial::write_str("[PILA-DESBORDADA] pila de nucleo desbordada (");
    serial::write_str(source);
    serial::write_str("): pid=");
    serial::write_usize(crate::arch::percpu::pid_actual() as usize);
    serial::write_str(" cpu=");
    serial::write_usize(crate::arch::percpu::indice_actual());
    serial::write_str(" cr2=");
    serial::write_hex(fault_addr as usize);
    serial::write_str(" guarda=[");
    serial::write_hex(guard);
    serial::write_str(",");
    serial::write_hex(guard + GUARD_SIZE);
    serial::write_str(") rsp=");
    serial::write_hex(rsp as usize);
    serial::write_str(" rip=");
    serial::write_hex(rip as usize);
    serial::write_str("; nada pisado: el primer acceso fuera de la pila fue a la guarda\n");
}

/// [T-251] Prueba: recursión sin fin sobre la pila de núcleo del proceso que escribe
/// `desbordar_pila` en `/proc/dbg` (solo root). Con la guarda acaba en `[PILA-DESBORDADA]` y
/// el núcleo se para; sin ella escribe debajo de la pila (lo que pasó en T-244). La usa una
/// arrancada aparte del runner, nunca la suite principal.
pub fn exhaust_for_test() -> i64 {
    if let Some(p) = crate::process::current_process() {
        let _line = serial::bloque();
        serial::write_str("[PILA-PRUEBA] recursion sin fin en la pila de nucleo: pid=");
        serial::write_usize(p.pid as usize);
        serial::write_str(" base=");
        serial::write_hex(p.kernel_stack_base);
        serial::write_str(" tope=");
        serial::write_hex(p.kernel_stack_top);
        serial::write_str("\n");
    }
    recurse(0) as i64
}

#[allow(unconditional_recursion)]
#[inline(never)]
fn recurse(depth: u64) -> u64 {
    // Un marco de 1 KiB por nivel; `black_box` impide que el compilador lo quite o convierta
    // la recursión en un bucle.
    let mut frame = [0u8; 1024];
    frame[0] = depth as u8;
    core::hint::black_box(&mut frame);
    let below = recurse(depth + 1);
    core::hint::black_box(below).wrapping_add(frame[(depth % 1024) as usize] as u64)
}
