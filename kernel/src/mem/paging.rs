// Sin deuda de `// SAFETY:` (RFC-0024, regla 7; T-214): clippy vigila que siga así.
// Documentado en T-224.
#![deny(clippy::undocumented_unsafe_blocks)]
use core::alloc::Layout;
use core::ptr;
use core::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use crate::drivers::serial;

// Submódulos separados de este fichero (T-262); se reexportan enteros.
mod tlb;
mod tables;
mod cow;
mod lazy;
mod swap;
mod address_space;
mod user_access;
pub use tlb::*;
pub use tables::*;
pub use cow::*;
pub use lazy::*;
pub use swap::*;
pub use address_space::*;
pub use user_access::*;

pub const PAGE_SIZE: usize = 4096;
pub const PAGE_ENTRIES: usize = 512;

pub const PRESENT: u64       = 1 << 0;
pub const WRITABLE: u64      = 1 << 1;
pub const USER: u64          = 1 << 2;
pub const WRITE_THROUGH: u64 = 1 << 3;
pub const CACHE_DISABLE: u64 = 1 << 4;
pub const ACCESSED: u64      = 1 << 5;
pub const DIRTY: u64         = 1 << 6;
pub const HUGE_PAGE: u64     = 1 << 7;
pub const GLOBAL: u64        = 1 << 8;
pub const NO_EXECUTE: u64    = 1 << 63;
pub const NX: u64            = NO_EXECUTE;
/// [T1b.2] `true` cuando EFER.NXE está activo: sólo entonces se escribe el bit 63.
static NX_ACTIVO: core::sync::atomic::AtomicBool = core::sync::atomic::AtomicBool::new(false);
pub fn activar_nx() { NX_ACTIVO.store(true, Ordering::SeqCst); serial::write_str("[NX] EFER.NXE=1: paginas de usuario no ejecutables salvo PROT_EXEC/PF_X\n"); }
pub fn nx_activo() -> bool { NX_ACTIVO.load(Ordering::Relaxed) }
/// Bit NX a aplicar a una página que NO debe ejecutarse (0 si la CPU no lo soporta).
#[inline] pub fn nx_bit() -> u64 { if nx_activo() { NO_EXECUTE } else { 0 } }
pub const COW_FLAG: u64      = 1 << 9; // Bit 9 disponible para software (Copy-On-Write)
pub const DEMAND_PAGING_FLAG: u64 = 1 << 10; // Bit 10 disponible para software (Demand Paging)
pub const SWAP_FLAG: u64     = 1 << 11; // Bit 11 disponible para software (Swap Space)
/// [2.2.0] Página PRESENTE de un `MAP_SHARED` anónimo: `fork` la hereda como el
/// MISMO marco (con su cuenta de referencias), no como copia. Bit 56: el
/// hardware lo ignora en una PTE presente (52-58, sin PKU) y las PTE no
/// presentes que usan 52-55 (perezosas/protegidas) nunca lo llevan.
pub const COMPARTIDA_FLAG: u64 = 1 << 56;
/// [2.2.0] Página COW PRESENTE cuya protección vigente NO permite escribir
/// (`mprotect(PROT_READ)` después de un fork). El marco sigue compartido, así
/// que la marca COW no puede quitarse (un `mprotect(PROT_WRITE)` posterior la
/// haría escribible en el sitio, encima del marco del otro proceso), pero el
/// fallo de escritura tampoco debe copiar y conceder: acaba en señal, como en
/// Linux. Bit 57, ignorado por el hardware en una PTE presente (sin PKU).
pub const COW_READ_ONLY: u64 = 1 << 57;
/// [T-251] Página de guarda de una pila de núcleo: PTE NO presente de la mitad superior que
/// conserva la dirección del marco y los permisos, más esta marca. El hardware ignora todos
/// los bits de una PTE no presente; la marca la lee el manejador de #PF/#DF para decir que el
/// fallo es un desbordamiento de pila, y `clear_kernel_stack_guard` vuelve a hacerla presente
/// con el mismo marco. Bit 58: libre (56 y 57 son de páginas de usuario presentes).
pub const KERNEL_STACK_GUARD_FLAG: u64 = 1 << 58;

pub static COW_FAULTS_TOTAL: crate::arch::percpu::ContadorCpu = crate::arch::percpu::ContadorCpu::new();
pub static COW_PAGES_CLONED: crate::arch::percpu::ContadorCpu = crate::arch::percpu::ContadorCpu::new();
pub static DEMAND_FAULTS_TOTAL: crate::arch::percpu::ContadorCpu = crate::arch::percpu::ContadorCpu::new();
pub static SWAP_IN_TOTAL: AtomicU64 = AtomicU64::new(0);
pub static SWAP_OUT_TOTAL: AtomicU64 = AtomicU64::new(0);

pub const PTE_ADDR_MASK: u64 = 0x000F_FFFF_FFFF_F000;
pub const PTE_FLAGS_MASK: u64 = !PTE_ADDR_MASK;

#[inline]
pub fn pml4_index(vaddr: usize) -> usize {
    (vaddr >> 39) & 0x1FF
}
#[inline]
pub fn pdpt_index(vaddr: usize) -> usize {
    (vaddr >> 30) & 0x1FF
}
#[inline]
pub fn pd_index(vaddr: usize) -> usize {
    (vaddr >> 21) & 0x1FF
}
#[inline]
pub fn pt_index(vaddr: usize) -> usize {
    (vaddr >> 12) & 0x1FF
}

#[inline]
pub fn page_align_down(x: usize) -> usize {
    x & !(PAGE_SIZE - 1)
}
#[inline]
pub fn page_align_up(x: usize) -> usize {
    (x + PAGE_SIZE - 1) & !(PAGE_SIZE - 1)
}

pub const KERNEL_BASE: usize = 0xFFFF_8000_0000_0000;

/// [CICLO 49] Desplazamiento virtual de la IMAGEN del núcleo (mitad superior,
/// 2 GiB altos, modelo de código `kernel`). Debe coincidir con
/// `KERNEL_VMA_OFFSET` de `kernel/linker.ld`. `_start` mapea
/// `KERNEL_VMA_OFFSET + p -> p` para p en 0..1 GiB (PML4[511], PDPT[510]).
pub const KERNEL_VMA_OFFSET: usize = 0xFFFF_FFFF_8000_0000;
/// Dirección física donde el cargador deposita la imagen (sin cambios).
pub const KERNEL_PHYS_BASE: usize = 0x20_0000;

/// [CICLO 50 / Fase B.1] Tamaño del mapa físico directo que `_start` construye
/// en la mitad superior (`HH_PD`: 512 páginas de 2 MiB = 1 GiB a partir de 0).
pub const MAPA_FISICO_DIRECTO_LEN: usize = 0x4000_0000;

/// [CICLO 50 / Fase B.1] Alias ALTO de una dirección física: el núcleo accede
/// a tablas de páginas, `PortixBootInfo` y memoria baja por aquí, nunca por la
/// identidad plana de PML4[0]. Así un proceso puede recibir mapeos de usuario
/// en esas direcciones bajas sin ocultárselas al núcleo. Para físicos por
/// encima de 1 GiB (MMIO/LFB) se conserva la identidad (pendiente de B.3).
#[inline(always)]
pub fn phys_to_virt(paddr: usize) -> usize {
    if paddr < MAPA_FISICO_DIRECTO_LEN { KERNEL_VMA_OFFSET + paddr } else { paddr }
}

pub fn virt_to_phys(vaddr: usize) -> usize {
    if vaddr >= KERNEL_VMA_OFFSET {
        vaddr - KERNEL_VMA_OFFSET
    } else if vaddr >= KERNEL_BASE {
        vaddr - KERNEL_BASE
    } else {
        vaddr
    }
}

/// [CICLO 49 / Fase A] Zonas FÍSICAS que el núcleo sigue tocando por la
/// identidad plana de PML4[0] (compartida con todo espacio de usuario):
/// tablas de arranque y memoria baja, pila de arranque + PortixBootInfo +
/// datos del cargador, montículo del núcleo y ventana MMIO/LFB bajo 4 GiB.
/// Un mapeo de usuario en estas direcciones virtuales OCULTARÍA esa memoria
/// al núcleo mientras corre sobre el CR3 del proceso, así que se prohíben.
/// [Fase B.1, ciclo 50] 0x500000–0x800000 (PortixBootInfo y tablas del cargador
/// UEFI; desde T-025 E3b viven en 0xD00000–0xF10000) YA NO está reservada: el núcleo
/// las lee por `phys_to_virt` (alias alto) y no por la identidad. Con ello los
/// ejecutables de distro enlazados por defecto (tcc: texto 0x400000, datos
/// 0x600000) cargan sin `-Ttext`. Quedan para B.2/B.3: montículo y MMIO.
/// Back buffer del compositor (físico 80 MiB, 3 MiB): el núcleo lo escribe por
/// su alias alto; se reserva porque es memoria del núcleo, no del proceso.
pub const BACKBUF_PHYS: usize = 0x0500_0000;
pub const BACKBUF_LEN: usize = 0x0030_0000;
/// Nota B.2/B.4: el núcleo YA NO toca el montículo por identidad (todo `alloc`
/// devuelve alias alto y los marcos se leen con `phys_to_virt`) y desde B.4 los
/// marcos de usuario salen de `mem::marcos` (RAM del firmware fuera del
/// montículo). El rango virtual 0x1000000–0x5000000 queda por tanto disponible
/// para los procesos (prueba 4910); el back buffer sigue reservado porque es
/// memoria del núcleo escrita por alias alto.
pub const ZONAS_IDENTIDAD_RESERVADAS: [(usize, usize); 3] = [
    (0x0, 0x20_0000),                      // IVT/BDA/EBDA, stage2, tablas de arranque BIOS (0x1000), trampolín SMP
    (BACKBUF_PHYS, BACKBUF_PHYS + BACKBUF_LEN), // back buffer de vídeo (físico, tras el montículo)
    (0xC000_0000, 0x1_0000_0000),          // BARs PCI, LFB, APIC/IOAPIC, ACPI alto — B.3
];

/// `true` si `[ini, fin)` puede concederse a un proceso de usuario sin
/// solapar la mitad del núcleo ni las zonas de identidad reservadas.
pub fn rango_usuario_permitido(ini: usize, fin: usize) -> bool {
    if fin <= ini || fin > 0x0000_8000_0000_0000 { return false; }
    for (zi, zf) in ZONAS_IDENTIDAD_RESERVADAS.iter() {
        if ini < *zf && fin > *zi { return false; }
    }
    true
}

pub fn read_cr3() -> u64 {
    let v: u64;
    // SAFETY: leer CR3 no tiene efectos; se hace en ring 0.
    unsafe { core::arch::asm!("mov {}, cr3", out(reg) v, options(nostack, nomem)) }
    v
}

pub fn write_cr3(val: u64) {
    // SAFETY: quien llama pasa la raíz de un espacio vivo que mapea el núcleo igual que el
    // maestro (`new_address_space` copia su mitad alta), así que el código y la pila de
    // este momento siguen mapeados después del cambio.
    unsafe { core::arch::asm!("mov cr3, {}", in(reg) val, options(nostack, nomem)) }
    // [T-025 E3c] registro por CPU del espacio cargado (para el shootdown de usuario).
    crate::arch::percpu::actual().cr3_actual.store(val, Ordering::SeqCst);
}

