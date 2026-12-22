//! Invalidación de la TLB: local, por página, en lote y en otras CPU.
//!
//! Separado de `mem/paging.rs` sin cambios en el código (T-262).

use super::*;

pub fn flush_tlb() {
    let cr3 = read_cr3();
    write_cr3(cr3);
    // [T-025 E2] Si lo que cambió es el espacio del NÚCLEO (compartido por todos
    // los núcleos), los demás deben invalidar también: IPI 0xF1 con acuse.
    // Los cambios en un espacio de usuario sólo afectan a los núcleos que lo
    // tengan cargado; hasta E3 ningún AP ejecuta procesos, así que no se
    // difunden (E3 añadirá la máscara de CPUs por `mm`).
    let needed = cr3 == KERNEL_CR3.load(Ordering::Relaxed)
        || (crate::arch::smp::smp_scheduling_active() && crate::arch::percpu::cr3_on_other_cpu(cr3));
    if needed && !crate::arch::smp::tlb_shootdown() {
        // No continuar después de un acuse perdido: quien llama puede liberar
        // marcos inmediatamente tras el flush y una CPU remota conservaría la
        // traducción vieja. Fallar cerrado evita reutilizar memoria en silencio.
        panic!("TLB shootdown sin acuse; se detiene antes de poder reutilizar marcos");
    }
}

/// [T-026] Lote de invalidaciones: mientras una CPU está "en lote", `flush_tlb_page`
/// sólo hace el `invlpg` local y apunta que hay un shootdown pendiente; `end_tlb_batch`
/// lo difunde UNA vez. Motivo medido: el `mmap` MAP_FIXED de `modules` por la JVM
/// (34 000 páginas sobre una reserva previa, hilos en el otro núcleo) enviaba una
/// IPI con acuse por página, ~1,8 ms cada una en QEMU TCG: 1,5 s con IF=0.
/// Es correcto porque ningún marco se libera dentro del lote (sólo cambian
/// permisos o se superponen marcos nuevos): la otra CPU puede usar una
/// traducción vieja durante el lote, nunca una traducción a memoria ajena.
#[allow(clippy::declare_interior_mutable_const)]
const ZERO_U32: core::sync::atomic::AtomicU32 = core::sync::atomic::AtomicU32::new(0);
pub(super) static TLB_BATCH: [core::sync::atomic::AtomicU32; crate::arch::percpu::MAX_CPUS] = [ZERO_U32; crate::arch::percpu::MAX_CPUS];
pub(super) static TLB_BATCH_PENDING: [core::sync::atomic::AtomicU32; crate::arch::percpu::MAX_CPUS] = [ZERO_U32; crate::arch::percpu::MAX_CPUS];
pub static TLB_BATCHES_SAVED: core::sync::atomic::AtomicU64 = core::sync::atomic::AtomicU64::new(0);

/// [T-027] Invalidacion TOTAL que respeta el lote de T-026. `flush_tlb()`
/// difunde un shootdown con acuse a la otra CPU; si estamos dentro de un lote de
/// `mprotect_range`, ese coste se paga UNA vez al cerrar el lote, no por pagina
/// ni por nivel de tabla. Medido antes del cambio: `private_leaf_table` llegaba
/// a 526 434 ciclos (~210 us) porque `ensure_or_create` llamaba a `flush_tlb()`
/// completo DENTRO del cerrojo de PTE; el cerrojo serializaba las dos CPUs y la
/// ventana de la carrera desaparecia (`pte: carreras` = 0 en todas las corridas).
/// [2.2.0] Tablas creadas sin invalidar la TLB (ver `ensure_or_create`).
pub static NEW_TABLES_WITHOUT_INVALIDATE: AtomicU64 = AtomicU64::new(0);

/// [2.2.0] Recarga CR3 sólo en esta CPU (sin shootdown): para quien ya tiene
/// el de las demás en un lote de TLB.
pub fn flush_tlb_local() {
    write_cr3(read_cr3());
}

pub fn flush_tlb_respecting_batch() {
    let i = crate::arch::percpu::current_index().min(crate::arch::percpu::MAX_CPUS - 1);
    if TLB_BATCH[i].load(core::sync::atomic::Ordering::SeqCst) != 0 {
        // Dentro del lote: basta invalidar lo local y apuntar el shootdown.
        write_cr3(read_cr3());
        TLB_BATCH_PENDING[i].store(1, core::sync::atomic::Ordering::SeqCst);
        TLB_BATCHES_SAVED.fetch_add(1, core::sync::atomic::Ordering::Relaxed);
        return;
    }
    flush_tlb();
}

pub fn start_tlb_batch() {
    let i = crate::arch::percpu::current_index().min(crate::arch::percpu::MAX_CPUS - 1);
    TLB_BATCH[i].fetch_add(1, core::sync::atomic::Ordering::SeqCst);
}

pub fn end_tlb_batch() {
    use core::sync::atomic::Ordering as O;
    let i = crate::arch::percpu::current_index().min(crate::arch::percpu::MAX_CPUS - 1);
    if TLB_BATCH[i].load(O::SeqCst) == 0 { return; }
    if TLB_BATCH[i].fetch_sub(1, O::SeqCst) == 1 && TLB_BATCH_PENDING[i].swap(0, O::SeqCst) != 0
        && !crate::arch::smp::tlb_shootdown() {
        // Los lotes que retiran marcos sólo los liberan después de esta función.
        // Sin acuse, detenerse aquí mantiene los marcos fuera del asignador.
        panic!("TLB shootdown por lote sin acuse; marcos retenidos");
    }
}

/// [2.2.0] `invlpg` sólo en esta CPU (sin shootdown).
#[inline]
pub(super) fn invlpg_local(vaddr: usize) {
    // SAFETY: `invlpg` solo invalida la TLB de esta CPU; no lee ni escribe memoria.
    unsafe { core::arch::asm!("invlpg [{}]", in(reg) vaddr, options(nostack, nomem)) }
}

pub fn flush_tlb_page(vaddr: usize) {
    // SAFETY: `invlpg` solo invalida la TLB de esta CPU; no lee ni escribe memoria.
    unsafe { core::arch::asm!("invlpg [{}]", in(reg) vaddr, options(nostack, nomem)) }
    // [T-025 E2] Página de la mitad superior (núcleo): invalidar en todos los núcleos.
    let needed = if vaddr >= KERNEL_VMA_OFFSET.min(KERNEL_BASE) {
        true
    } else {
        // [T-025 E3c] página de usuario de un espacio compartido con otro núcleo (hilos).
        crate::arch::smp::smp_scheduling_active() && crate::arch::percpu::cr3_on_other_cpu(read_cr3())
    };
    #[cfg(portix_tlb_fault_test)]
    let needed = needed || crate::arch::smp::tlb_test_failure_pending();
    if !needed { return; }
    let i = crate::arch::percpu::current_index().min(crate::arch::percpu::MAX_CPUS - 1);
    if TLB_BATCH[i].load(core::sync::atomic::Ordering::SeqCst) != 0 {
        TLB_BATCH_PENDING[i].store(1, core::sync::atomic::Ordering::SeqCst);
        TLB_BATCHES_SAVED.fetch_add(1, core::sync::atomic::Ordering::Relaxed);
        return;
    }
    if !crate::arch::smp::tlb_shootdown() {
        panic!("TLB shootdown de página sin acuse; marco no reutilizable");
    }
}

/// [2.2.0] Invalidación de una página del espacio `cr3`, que no tiene por qué
/// ser el cargado en esta CPU. Antes cada función que recibe un `cr3` hacía
/// `if cr3 == read_cr3() { flush_tlb_page(..) }`: si el espacio era AJENO
/// (`write_remote_user` de ptrace/process_vm_writev con su ruptura de COW,
/// `swap_page_out` de otro proceso, …) no se invalidaba nada, aunque ese espacio
/// estuviera cargado en la otra CPU, que seguía usando la traducción vieja; y en
/// `swap_page_out` el marco se reutiliza. Ahora:
///   - espacio cargado aquí: `flush_tlb_page` de siempre (invlpg local y
///     shootdown con acuse si otra CPU comparte el espacio);
///   - espacio ajeno, página de usuario: aquí no hace falta (sin PCID, cargar otro CR3 ya vació
///     las entradas de usuario), pero si otra CPU lo tiene cargado se le manda
///     el shootdown con acuse, respetando el lote de T-026.
pub fn flush_tlb_page_en(cr3: u64, vaddr: usize) {
    if cr3 == read_cr3() {
        flush_tlb_page(vaddr);
        return;
    }
    // Páginas del núcleo tocadas desde un espacio que no es el cargado: igual
    // que antes (no se invalidaban aquí; en TCG cada shootdown con acuse cuesta
    // ~1,8 ms con IF=0, ver T-026). Este cambio sólo cubre memoria de usuario.
    if vaddr >= KERNEL_VMA_OFFSET.min(KERNEL_BASE) { return; }
    if !(crate::arch::smp::smp_scheduling_active() && crate::arch::percpu::cr3_on_other_cpu(cr3)) { return; }
    TLB_FOREIGN.fetch_add(1, core::sync::atomic::Ordering::Relaxed);
    let i = crate::arch::percpu::current_index().min(crate::arch::percpu::MAX_CPUS - 1);
    if TLB_BATCH[i].load(core::sync::atomic::Ordering::SeqCst) != 0 {
        TLB_BATCH_PENDING[i].store(1, core::sync::atomic::Ordering::SeqCst);
        TLB_BATCHES_SAVED.fetch_add(1, core::sync::atomic::Ordering::Relaxed);
        return;
    }
    if !crate::arch::smp::tlb_shootdown() {
        panic!("TLB shootdown de pagina ajena sin acuse; marco no reutilizable");
    }
}

/// [2.2.0] Invalidaciones de páginas de un espacio ajeno cargado en otra CPU
/// (antes se omitían). Se publica en /proc/smp como `tlb_foreign`.
pub static TLB_FOREIGN: core::sync::atomic::AtomicU64 = core::sync::atomic::AtomicU64::new(0);

// [Fase B.1] Las tablas se tocan SIEMPRE por su alias alto: funciona igual
// sobre el CR3 del núcleo que sobre el de un proceso que haya mapeado esa
// dirección baja para sí (p. ej. las tablas UEFI en 0x700000).
//
// [T-224] Invariante del módulo: toda función que recibe un `cr3` lo recibe de
// un espacio de direcciones vivo (el del núcleo, el cargado o el de un proceso
// que no se libera mientras dura la llamada), y cada tabla de una ruta sale de
// una entrada presente y no grande de la tabla de arriba. Los comentarios
// `// SAFETY:` del módulo se apoyan en ella.
