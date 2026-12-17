// Sin deuda de `// SAFETY:` (RFC-0024, regla 7; T-214): clippy vigila que siga así.
// Documentado en T-224.
#![deny(clippy::undocumented_unsafe_blocks)]
use core::alloc::Layout;
use core::ptr;
use core::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use crate::drivers::serial;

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

pub fn flush_tlb() {
    let cr3 = read_cr3();
    write_cr3(cr3);
    // [T-025 E2] Si lo que cambió es el espacio del NÚCLEO (compartido por todos
    // los núcleos), los demás deben invalidar también: IPI 0xF1 con acuse.
    // Los cambios en un espacio de usuario sólo afectan a los núcleos que lo
    // tengan cargado; hasta E3 ningún AP ejecuta procesos, así que no se
    // difunden (E3 añadirá la máscara de CPUs por `mm`).
    let hace_falta = cr3 == KERNEL_CR3.load(Ordering::Relaxed)
        || (crate::arch::smp::planificacion_smp_activa() && crate::arch::percpu::cr3_en_otra_cpu(cr3));
    if hace_falta && !crate::arch::smp::tlb_shootdown() {
        // No continuar después de un acuse perdido: quien llama puede liberar
        // marcos inmediatamente tras el flush y una CPU remota conservaría la
        // traducción vieja. Fallar cerrado evita reutilizar memoria en silencio.
        panic!("TLB shootdown sin acuse; se detiene antes de poder reutilizar marcos");
    }
}

/// [T-026] Lote de invalidaciones: mientras una CPU está "en lote", `flush_tlb_page`
/// sólo hace el `invlpg` local y apunta que hay un shootdown pendiente; `fin_lote_tlb`
/// lo difunde UNA vez. Motivo medido: el `mmap` MAP_FIXED de `modules` por la JVM
/// (34 000 páginas sobre una reserva previa, hilos en el otro núcleo) enviaba una
/// IPI con acuse por página, ~1,8 ms cada una en QEMU TCG: 1,5 s con IF=0.
/// Es correcto porque ningún marco se libera dentro del lote (sólo cambian
/// permisos o se superponen marcos nuevos): la otra CPU puede usar una
/// traducción vieja durante el lote, nunca una traducción a memoria ajena.
#[allow(clippy::declare_interior_mutable_const)]
const CERO_U32: core::sync::atomic::AtomicU32 = core::sync::atomic::AtomicU32::new(0);
static LOTE_TLB: [core::sync::atomic::AtomicU32; crate::arch::percpu::MAX_CPUS] = [CERO_U32; crate::arch::percpu::MAX_CPUS];
static LOTE_TLB_PENDIENTE: [core::sync::atomic::AtomicU32; crate::arch::percpu::MAX_CPUS] = [CERO_U32; crate::arch::percpu::MAX_CPUS];
pub static LOTES_TLB_AHORRADOS: core::sync::atomic::AtomicU64 = core::sync::atomic::AtomicU64::new(0);

/// [T-027] Invalidacion TOTAL que respeta el lote de T-026. `flush_tlb()`
/// difunde un shootdown con acuse a la otra CPU; si estamos dentro de un lote de
/// `mprotect_range`, ese coste se paga UNA vez al cerrar el lote, no por pagina
/// ni por nivel de tabla. Medido antes del cambio: `private_leaf_table` llegaba
/// a 526 434 ciclos (~210 us) porque `ensure_or_create` llamaba a `flush_tlb()`
/// completo DENTRO del cerrojo de PTE; el cerrojo serializaba las dos CPUs y la
/// ventana de la carrera desaparecia (`pte: carreras` = 0 en todas las corridas).
/// [2.2.0] Tablas creadas sin invalidar la TLB (ver `ensure_or_create`).
pub static TABLAS_NUEVAS_SIN_INVALIDAR: AtomicU64 = AtomicU64::new(0);

/// [2.2.0] Recarga CR3 sólo en esta CPU (sin shootdown): para quien ya tiene
/// el de las demás en un lote de TLB.
pub fn flush_tlb_local() {
    write_cr3(read_cr3());
}

pub fn flush_tlb_respetando_lote() {
    let i = crate::arch::percpu::indice_actual().min(crate::arch::percpu::MAX_CPUS - 1);
    if LOTE_TLB[i].load(core::sync::atomic::Ordering::SeqCst) != 0 {
        // Dentro del lote: basta invalidar lo local y apuntar el shootdown.
        write_cr3(read_cr3());
        LOTE_TLB_PENDIENTE[i].store(1, core::sync::atomic::Ordering::SeqCst);
        LOTES_TLB_AHORRADOS.fetch_add(1, core::sync::atomic::Ordering::Relaxed);
        return;
    }
    flush_tlb();
}

pub fn inicio_lote_tlb() {
    let i = crate::arch::percpu::indice_actual().min(crate::arch::percpu::MAX_CPUS - 1);
    LOTE_TLB[i].fetch_add(1, core::sync::atomic::Ordering::SeqCst);
}

pub fn fin_lote_tlb() {
    use core::sync::atomic::Ordering as O;
    let i = crate::arch::percpu::indice_actual().min(crate::arch::percpu::MAX_CPUS - 1);
    if LOTE_TLB[i].load(O::SeqCst) == 0 { return; }
    if LOTE_TLB[i].fetch_sub(1, O::SeqCst) == 1 && LOTE_TLB_PENDIENTE[i].swap(0, O::SeqCst) != 0
        && !crate::arch::smp::tlb_shootdown() {
        // Los lotes que retiran marcos sólo los liberan después de esta función.
        // Sin acuse, detenerse aquí mantiene los marcos fuera del asignador.
        panic!("TLB shootdown por lote sin acuse; marcos retenidos");
    }
}

/// [2.2.0] `invlpg` sólo en esta CPU (sin shootdown).
#[inline]
fn invlpg_local(vaddr: usize) {
    // SAFETY: `invlpg` solo invalida la TLB de esta CPU; no lee ni escribe memoria.
    unsafe { core::arch::asm!("invlpg [{}]", in(reg) vaddr, options(nostack, nomem)) }
}

pub fn flush_tlb_page(vaddr: usize) {
    // SAFETY: `invlpg` solo invalida la TLB de esta CPU; no lee ni escribe memoria.
    unsafe { core::arch::asm!("invlpg [{}]", in(reg) vaddr, options(nostack, nomem)) }
    // [T-025 E2] Página de la mitad superior (núcleo): invalidar en todos los núcleos.
    let hace_falta = if vaddr >= KERNEL_VMA_OFFSET.min(KERNEL_BASE) {
        true
    } else {
        // [T-025 E3c] página de usuario de un espacio compartido con otro núcleo (hilos).
        crate::arch::smp::planificacion_smp_activa() && crate::arch::percpu::cr3_en_otra_cpu(read_cr3())
    };
    #[cfg(portix_tlb_fault_test)]
    let hace_falta = hace_falta || crate::arch::smp::tlb_test_fallo_pendiente();
    if !hace_falta { return; }
    let i = crate::arch::percpu::indice_actual().min(crate::arch::percpu::MAX_CPUS - 1);
    if LOTE_TLB[i].load(core::sync::atomic::Ordering::SeqCst) != 0 {
        LOTE_TLB_PENDIENTE[i].store(1, core::sync::atomic::Ordering::SeqCst);
        LOTES_TLB_AHORRADOS.fetch_add(1, core::sync::atomic::Ordering::Relaxed);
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
    if !(crate::arch::smp::planificacion_smp_activa() && crate::arch::percpu::cr3_en_otra_cpu(cr3)) { return; }
    TLB_AJENAS.fetch_add(1, core::sync::atomic::Ordering::Relaxed);
    let i = crate::arch::percpu::indice_actual().min(crate::arch::percpu::MAX_CPUS - 1);
    if LOTE_TLB[i].load(core::sync::atomic::Ordering::SeqCst) != 0 {
        LOTE_TLB_PENDIENTE[i].store(1, core::sync::atomic::Ordering::SeqCst);
        LOTES_TLB_AHORRADOS.fetch_add(1, core::sync::atomic::Ordering::Relaxed);
        return;
    }
    if !crate::arch::smp::tlb_shootdown() {
        panic!("TLB shootdown de pagina ajena sin acuse; marco no reutilizable");
    }
}

/// [2.2.0] Invalidaciones de páginas de un espacio ajeno cargado en otra CPU
/// (antes se omitían). Se publica en /proc/smp como `tlb_ajenas`.
pub static TLB_AJENAS: core::sync::atomic::AtomicU64 = core::sync::atomic::AtomicU64::new(0);

// [Fase B.1] Las tablas se tocan SIEMPRE por su alias alto: funciona igual
// sobre el CR3 del núcleo que sobre el de un proceso que haya mapeado esa
// dirección baja para sí (p. ej. las tablas UEFI en 0x700000).
//
// [T-224] Invariante del módulo: toda función que recibe un `cr3` lo recibe de
// un espacio de direcciones vivo (el del núcleo, el cargado o el de un proceso
// que no se libera mientras dura la llamada), y cada tabla de una ruta sale de
// una entrada presente y no grande de la tabla de arriba. Los comentarios
// `// SAFETY:` del módulo se apoyan en ella.

/// Lee la entrada `index` de una tabla de paginación.
///
/// # Safety
///
/// `table_phys` es una tabla de paginación de 4 KiB viva: su dirección física
/// (la de una entrada o un CR3) o la dirección del núcleo que devolvió
/// `alloc_page_table`, que `phys_to_virt` deja igual; e `index < PAGE_ENTRIES`.
pub(crate) unsafe fn read_entry(table_phys: usize, index: usize) -> u64 {
    // SAFETY: lo garantiza quien llama (ver `# Safety`); la lectura es volátil
    // porque la CPU escribe los bits de acceso y de sucio en la misma entrada.
    unsafe { ptr::read_volatile((phys_to_virt(table_phys) as *const u64).add(index)) }
}

/// Escribe la entrada `index` de una tabla de paginación.
///
/// # Safety
///
/// Lo mismo que `read_entry`, y además: nadie escribe esa entrada a la vez
/// (cerrojo grande o cerrojo de PTE del espacio, o una tabla que todavía no
/// enlaza nadie), y el valor deja una traducción correcta; quien llama
/// invalida la TLB si la entrada vieja estaba presente.
pub(crate) unsafe fn write_entry(table_phys: usize, index: usize, val: u64) {
    // SAFETY: lo garantiza quien llama (ver `# Safety`).
    unsafe { ptr::write_volatile((phys_to_virt(table_phys) as *mut u64).add(index), val); }
}

pub fn entry_paddr(entry: u64) -> usize {
    (entry & PTE_ADDR_MASK) as usize
}

pub fn translate(cr3: u64, vaddr: usize) -> Option<(usize, u64)> {
    let cr3_p = cr3 as usize;
    // SAFETY: `cr3` es la raíz de un espacio vivo (invariante del módulo); cada tabla sale de
    // una entrada presente y no grande (las grandes se devuelven antes de bajar) y los
    // índices de `pml4_index` … `pt_index` son < 512.
    unsafe {
        let pml4e = read_entry(cr3_p, pml4_index(vaddr));
        if pml4e & PRESENT == 0 { return None; }
        let pdpt_p = entry_paddr(pml4e);
        let pdpte = read_entry(pdpt_p, pdpt_index(vaddr));
        if pdpte & PRESENT == 0 { return None; }
        if pdpte & HUGE_PAGE != 0 {
            let offset = vaddr & 0x3FFF_FFFF;
            let paddr = entry_paddr(pdpte) + offset;
            let flags = pdpte & PTE_FLAGS_MASK;
            return Some((paddr, flags));
        }
        let pd_p = entry_paddr(pdpte);
        let pde = read_entry(pd_p, pd_index(vaddr));
        if pde & PRESENT == 0 {
            return None;
        }
        if pde & HUGE_PAGE != 0 {
            let offset = vaddr & 0x1F_FFFF;
            let paddr = entry_paddr(pde) + offset;
            let flags = pde & PTE_FLAGS_MASK;
            return Some((paddr, flags));
        }
        let pt_p = entry_paddr(pde);
        let pte = read_entry(pt_p, pt_index(vaddr));
        if pte & PRESENT == 0 {
            return None;
        }
        let paddr = entry_paddr(pte) + (vaddr & 0xFFF);
        let flags = pte & PTE_FLAGS_MASK;
        Some((paddr, flags))
    }
}

fn alloc_page_table() -> Option<usize> {
    let layout = Layout::from_size_align(PAGE_SIZE, PAGE_SIZE).ok()?;
    // SAFETY: `layout` tiene tamaño PAGE_SIZE, no nulo, y alineamiento válido.
    let ptr = unsafe { alloc::alloc::alloc_zeroed(layout) };
    if ptr.is_null() { return None; }
    Some(ptr as usize)
}

/// [Fase B.4] Marco de 4 KiB para el espacio de USUARIO (imagen, brk, mmap,
/// copias COW). Sale del asignador de marcos; si éste no tiene mapa o se agotó,
/// se recurre al montículo y se contabiliza (`marcos::RESPALDO_HEAP`).
/// Devuelve el ALIAS ALTO (escribible directamente; `map_page` lo normaliza).
/// [T-003] Reserva del montículo que el respaldo de marcos NUNCA invade: si
/// los procesos agotan la RAM física (pkg + curl con 240 MiB de brk), el
/// respaldo llegó a comerse 42 de los 64 MiB del montículo y el núcleo
/// acabó sin memoria para tablas de páginas (PTE con bits reservados, triple
/// fallo en `execve`). Mejor devolver ENOMEM al proceso que corromper el núcleo.
pub const RESERVA_MONTICULO: usize = 24 * 1024 * 1024;

/// [T-042] Asignaciones de marco de usuario denegadas por AGOTAMIENTO. El
/// manejador de #PF toma una instantánea bajo el cerrojo grande y, si este
/// contador avanza durante un fallo sobre un acceso legítimo, la terminación
/// es OOM (SIGKILL), nunca un SIGSEGV falso: gcc reporta «internal compiler
/// error» ante un SIGSEGV en memoria válida y el diagnóstico miente.
pub static ASIGNACION_DENEGADA_TOTAL: core::sync::atomic::AtomicU64 =
    core::sync::atomic::AtomicU64::new(0);

#[inline]
fn monticulo_con_margen() -> bool {
    let en_uso = crate::mem::allocator::ALLOC_STATS.bytes_en_uso.load(Ordering::Relaxed);
    crate::mem::HEAP_SIZE.saturating_sub(en_uso) > RESERVA_MONTICULO
}

pub fn asignar_marco_usuario() -> Option<usize> {
    if let Some(p) = crate::mem::marcos::asignar() {
        return Some(phys_to_virt(p));
    }
    if !monticulo_con_margen() {
        crate::mem::marcos::RESPALDO_DENEGADO.fetch_add(1, Ordering::Relaxed);
        ASIGNACION_DENEGADA_TOTAL.fetch_add(1, Ordering::Relaxed);
        return None;
    }
    crate::mem::marcos::RESPALDO_HEAP.fetch_add(1, Ordering::Relaxed);
    match alloc_page_table() {
        Some(p) => Some(p),
        None => {
            ASIGNACION_DENEGADA_TOTAL.fetch_add(1, Ordering::Relaxed);
            None
        }
    }
}

/// [2.2.0] Marco de usuario SIN poner a cero (alias alto): sólo para quien lo
/// sobrescribe entero antes de mapearlo donde el usuario lo vea. Sin marcos
/// libres cae al montículo como `asignar_marco_usuario` (a cero).
pub fn asignar_marco_usuario_sin_limpiar() -> Option<usize> {
    if let Some(p) = crate::mem::marcos::asignar_sin_limpiar() {
        return Some(phys_to_virt(p));
    }
    asignar_marco_usuario()
}

/// [Fase B.4] `n` marcos contiguos para la pila de usuario (alias alto).
pub fn asignar_marcos_usuario_contiguos(n: usize) -> Option<usize> {
    if n == 0 { return None; }
    if let Some(p) = crate::mem::marcos::asignar_contiguos(n) {
        return Some(phys_to_virt(p));
    }
    if !monticulo_con_margen() {
        crate::mem::marcos::RESPALDO_DENEGADO.fetch_add(1, Ordering::Relaxed);
        ASIGNACION_DENEGADA_TOTAL.fetch_add(1, Ordering::Relaxed);
        return None;
    }
    crate::mem::marcos::RESPALDO_HEAP.fetch_add(1, Ordering::Relaxed);
    let layout = Layout::from_size_align(n * PAGE_SIZE, PAGE_SIZE).ok()?;
    // SAFETY: `layout` tiene tamaño `n * PAGE_SIZE` y `n > 0` (se descarta arriba);
    // alineamiento válido.
    let ptr = unsafe { alloc::alloc::alloc_zeroed(layout) };
    if ptr.is_null() {
        ASIGNACION_DENEGADA_TOTAL.fetch_add(1, Ordering::Relaxed);
        None
    } else { Some(ptr as usize) }
}

/// [Fase B.4] Libera lo que entregó `asignar_marcos_usuario_contiguos`
/// (física o alias alto), devolviéndolo a su dueño real.
pub fn liberar_marcos_usuario_contiguos(base: usize, n: usize) {
    if base == 0 || n == 0 { return; }
    if crate::mem::marcos::es_marco(base) {
        crate::mem::marcos::liberar_contiguos(virt_to_phys(base), n);
        return;
    }
    if let Ok(layout) = Layout::from_size_align(n * PAGE_SIZE, PAGE_SIZE) {
        // SAFETY: contrato de esta función: `base` y `n` son los que devolvió
        // `asignar_marcos_usuario_contiguos` y, si no es un marco del mapa, salió del
        // montículo con este mismo `layout`; se libera por su alias, como se reservó.
        unsafe { alloc::alloc::dealloc(phys_to_virt(virt_to_phys(base)) as *mut u8, layout); }
    } else {
        serial::log("PAGING", "CRITICAL: layout invalido al liberar marcos contiguos\n");
    }
}

pub(crate) fn free_page(paddr: usize) {
    // [Fase B.4] Los marcos del asignador físico vuelven a su mapa de bits; el
    // resto (tablas de páginas, respaldo) al montículo.
    if crate::mem::marcos::es_marco(paddr) {
        crate::mem::marcos::liberar(paddr);
        return;
    }
    // SAFETY: `paddr` no es un marco del mapa (lo comprueba `es_marco` arriba): es una tabla o
    // un marco de respaldo que salió del montículo con `Layout(PAGE_SIZE, PAGE_SIZE)`
    // (`alloc_page_table`, `asignar_marco_usuario`) y que ya no enlaza ninguna tabla.
    unsafe {
        let layout = match Layout::from_size_align(PAGE_SIZE, PAGE_SIZE) {
            Ok(l) => l,
            Err(_) => {
                serial::log("PAGING", "CRITICAL: invalid layout in free_page\n");
                return;
            }
        };
        // [Fase B.2] Puede llegar la física (desde una PTE) o el alias alto.
        alloc::alloc::dealloc(phys_to_virt(paddr) as *mut u8, layout);
    }
}

/// [FIX-ALIAS] Tabla del MAESTRO correspondiente a una entrada de un espacio de
/// direcciones de usuario. `new_address_space()` copia por referencia las
/// entradas del PML4 del núcleo (la identidad de la memoria física en la mitad
/// baja), así que un proceso comparte esas TABLAS con el maestro: tocarlas
/// (crear entradas, marcar USER/WRITABLE, dividir páginas gigantes) alteraría a
/// TODOS los espacios de direcciones a la vez, y liberarlas al salir destruiría
/// el mapeo del propio núcleo. Con esta ruta se sabe, nivel a nivel, qué tabla
/// es compartida y cuándo hay que clonarla.
fn master_subtable(master: Option<usize>, index: usize) -> Option<usize> {
    let m = master?;
    // SAFETY: `m` es una tabla del maestro (su raíz o una entrada presente de él) e `index`
    // viene de `pml4_index` … `pd_index`, < 512.
    unsafe {
        let e = read_entry(m, index);
        if e & PRESENT == 0 || e & HUGE_PAGE != 0 {
            return None;
        }
        Some(entry_paddr(e))
    }
}

/// [FIX-ALIAS] Copia el contenido de una tabla para que el proceso tenga una
/// versión privada antes de modificarla.
fn clone_table(src: usize) -> Option<usize> {
    let nueva = alloc_page_table()?;
    // SAFETY: `src` es una tabla viva del maestro (4 KiB) y `nueva` una página recién
    // reservada por `alloc_page_table`: no se solapan y ambas miden 4096 bytes.
    unsafe {
        core::ptr::copy_nonoverlapping(phys_to_virt(src) as *const u8, nueva as *mut u8, 4096);
    }
    Some(nueva)
}

fn ensure_or_create(
    phys: usize,
    index: usize,
    user: bool,
    master: Option<usize>,
) -> Option<usize> {
    // SAFETY: `phys` es una tabla de la ruta de un espacio vivo e `index` < 512 (invariante
    // del módulo); quien llama modifica el espacio con el cerrojo grande o con el de PTE,
    // y la entrada nueva apunta a una copia privada de la misma tabla.
    unsafe {
        let entry = read_entry(phys, index);
        if entry & PRESENT != 0 {
            let child_tbl = entry_paddr(entry);
            // Si la tabla es la MISMA que usa el maestro (heredada de
            // `new_address_space`), primero se clona: a partir de aquí el
            // proceso trabaja sobre su propia copia y el núcleo queda intacto.
            if master_subtable(master, index) == Some(child_tbl) {
                let privada = clone_table(child_tbl)?;
                let mut flags = entry & 0xFFF;
                flags |= PRESENT;
                write_entry(phys, index, virt_to_phys(privada) as u64 | flags);
                flush_tlb_respetando_lote();
                let mut updated = read_entry(phys, index);
                if user && updated & USER == 0 {
                    updated |= USER;
                    write_entry(phys, index, updated);
                }
                return Some(privada);
            }
            let mut updated = entry;
            if entry & WRITABLE == 0 {
                updated |= WRITABLE;
            }
            if user && entry & USER == 0 && entry & HUGE_PAGE == 0 {
                updated |= USER;
            }
            if updated != entry {
                write_entry(phys, index, updated);
                flush_tlb_respetando_lote();
            }
            return Some(child_tbl);
        }
    }
    let new_tbl = alloc_page_table()?;
    let mut flags: u64 = PRESENT | WRITABLE;
    if user { flags |= USER; }
    // SAFETY: como arriba; `new_tbl` es una tabla a cero recién reservada que nadie enlaza
    // todavía, así que la entrada nueva no deja traducciones a medias.
    unsafe {
        write_entry(phys, index, virt_to_phys(new_tbl) as u64 | flags);
    }
    // [2.2.0] Sin invalidar: la entrada no era presente y ninguna TLB ni caché
    // de estructuras de paginación guarda una no presente. Antes era una
    // recarga de CR3 y, si otro hilo tenía el espacio cargado, un shootdown
    // con acuse por cada tabla nueva (un mmap de cada 2 MiB nuevos).
    TABLAS_NUEVAS_SIN_INVALIDAR.fetch_add(1, Ordering::Relaxed);
    Some(new_tbl)
}

/// [FIX-ALIAS] Ruta privada hasta la tabla de último nivel de una dirección.
/// Clona, si hace falta, las tablas heredadas del núcleo y devuelve el puntero
/// de la tabla de páginas que el proceso puede modificar sin efectos colaterales.
fn private_leaf_table(cr3: u64, vaddr: usize, user: bool) -> Option<usize> {
    let master_root = master_pml4();
    let m1 = master_subtable(Some(master_root), pml4_index(vaddr));
    let l2 = ensure_or_create(cr3 as usize, pml4_index(vaddr), user, Some(master_root))?;
    // [b191] Igual que `map_page`: si el rango está cubierto por una página
    // grande (identidad de 1 GiB / 2 MiB de la memoria baja), se parte ANTES de
    // descender. Sin esto, `ensure_or_create` tomaba la dirección física de la
    // página grande como si fuera una tabla y `mapear_perezosa` escribía la
    // PTE dentro de la propia memoria del rango (TEST 4910: MAP_FIXED 0x2000000
    // -> #PF EC=7 y corrupción silenciosa).
    // SAFETY: `l2` es una tabla de la ruta de `cr3` (invariante del módulo, ver `read_entry`) y `pdpt_index` da un índice < 512.
    unsafe {
        let pdpte = read_entry(l2, pdpt_index(vaddr));
        if pdpte & PRESENT != 0 && pdpte & HUGE_PAGE != 0 { split_huge_pdpt(l2, pdpt_index(vaddr))?; }
    }
    let m2 = master_subtable(m1, pdpt_index(vaddr));
    let l3 = ensure_or_create(l2, pdpt_index(vaddr), user, m1)?;
    // SAFETY: `l3` es una tabla de la ruta de `cr3` (invariante del módulo, ver `read_entry`) y `pd_index` da un índice < 512.
    unsafe {
        let pde = read_entry(l3, pd_index(vaddr));
        if pde & PRESENT != 0 && pde & HUGE_PAGE != 0 { split_huge_pde(l3, pd_index(vaddr))?; }
    }
    let m3 = master_subtable(m2, pd_index(vaddr));
    ensure_or_create(l3, pd_index(vaddr), user, m2).map(|pt| { let _ = m3; pt })
}

/// PML4 del maestro (el espacio de direcciones del núcleo).
pub fn master_pml4() -> usize {
    let master_cr3 = KERNEL_CR3.load(Ordering::SeqCst);
    if master_cr3 != 0 { master_cr3 as usize } else { read_cr3() as usize }
}

fn split_huge_pde(pd_p: usize, pde_index: usize) -> Option<()> {
    // SAFETY: `pd_p` es una tabla de la ruta de un espacio vivo y `pde_index` < 512; la tabla
    // nueva es de `alloc_page_table` y se rellena entera antes de enlazarla, con el cerrojo
    // grande tomado; `flush_tlb` invalida la traducción de 2 MiB vieja.
    unsafe {
        let pde = read_entry(pd_p, pde_index);
        if pde & PRESENT == 0 || pde & HUGE_PAGE == 0 {
            return None;
        }
        let huge_paddr = entry_paddr(pde);
        let huge_flags = ((pde & PTE_FLAGS_MASK) & !HUGE_PAGE) | WRITABLE;
        let pt_p = alloc_page_table()?;
        for i in 0..PAGE_ENTRIES {
            let pte = (huge_paddr + i * PAGE_SIZE) as u64 | huge_flags;
            write_entry(pt_p, i, pte);
        }
        let new_pde_flags = PRESENT | WRITABLE | ACCESSED | (pde & (USER | NO_EXECUTE));
        write_entry(pd_p, pde_index, virt_to_phys(pt_p) as u64 | new_pde_flags);
        flush_tlb();
        Some(())
    }
}

fn split_huge_pdpt(pdpt_p: usize, pdpt_index: usize) -> Option<()> {
    // SAFETY: como en `split_huge_pde`, con el directorio de 1 GiB (`pdpt_p`, `pdpt_index`).
    unsafe {
        let pdpte = read_entry(pdpt_p, pdpt_index);
        if pdpte & PRESENT == 0 || pdpte & HUGE_PAGE == 0 {
            return None;
        }
        let huge_paddr = entry_paddr(pdpte);
        let huge_flags = (pdpte & PTE_FLAGS_MASK) | WRITABLE;
        let pd_p = alloc_page_table()?;
        for i in 0..PAGE_ENTRIES {
            let pde = (huge_paddr + i * 0x200000) as u64 | huge_flags | HUGE_PAGE;
            write_entry(pd_p, i, pde);
        }
        let new_pdpte_flags = PRESENT | WRITABLE | ACCESSED | (pdpte & (USER | NO_EXECUTE));
        write_entry(pdpt_p, pdpt_index, virt_to_phys(pd_p) as u64 | new_pdpte_flags);
        flush_tlb();
        Some(())
    }
}

pub fn map_page(cr3: u64, vaddr: usize, paddr: usize, flags: u64) -> Result<(), &'static str> {
    // [Fase B.2] Los marcos de usuario salen del montículo (alias alto): a la
    // tabla de páginas siempre va la dirección FÍSICA.
    let paddr = virt_to_phys(paddr);
    let cr3_p = cr3 as usize;
    let user = flags & USER != 0;
    let master_root = master_pml4();

    let pdpt_p = ensure_or_create(cr3_p, pml4_index(vaddr), user, Some(master_root))
        .ok_or("no PDPT")?;

    let pdpt_idx = pdpt_index(vaddr);
    // SAFETY: `pdpt_p` es una tabla de la ruta de `cr3` (invariante del módulo, ver `read_entry`) y `pdpt_idx` da un índice < 512.
    unsafe {
        let pdpte = read_entry(pdpt_p, pdpt_idx);
        if pdpte & PRESENT != 0 && pdpte & HUGE_PAGE != 0 {
            split_huge_pdpt(pdpt_p, pdpt_idx).ok_or("split 1G failed")?;
        }
    }

    let pd_p = ensure_or_create(
        pdpt_p,
        pdpt_idx,
        user,
        master_subtable(Some(master_root), pml4_index(vaddr)),
    )
    .ok_or("no PD")?;

    let pde_index = pd_index(vaddr);
    // SAFETY: `pd_p` es una tabla de la ruta de `cr3` (invariante del módulo, ver `read_entry`) y `pde_index` da un índice < 512.
    unsafe {
        let pde = read_entry(pd_p, pde_index);
        if pde & PRESENT != 0 && pde & HUGE_PAGE != 0 {
            split_huge_pde(pd_p, pde_index).ok_or("split 2M failed")?;
        }
    }

    let pt_p = ensure_or_create(
        pd_p,
        pde_index,
        user,
        master_subtable(
            master_subtable(Some(master_root), pml4_index(vaddr)),
            pdpt_idx,
        ),
    )
    .ok_or("no PT")?;

    let pte_index = pt_index(vaddr);
    let clean_flags = flags & PTE_FLAGS_MASK;
    let pte_val = (paddr as u64 & PTE_ADDR_MASK) | clean_flags;
    // SAFETY: `pt_p` es la tabla hoja de `vaddr` (privada de este espacio), `pte_index` < 512
    // y la escritura va con el cerrojo de PTE (`con_hoja_bloqueada`).
    con_hoja_bloqueada(cr3, vaddr, || unsafe { write_entry(pt_p, pte_index, pte_val); });

    // Con el cerrojo de PTE tomado (materializar una página perezosa) no se
    // espera ningún acuse de otra CPU, que podría estar esperando este mismo
    // cerrojo con IF=0: ausente → presente no lo necesita y quien materializa
    // invalida otra vez al soltarlo.
    // Sólo `invlpg` local: `flush_tlb_page` haría el shootdown a los demás
    // hilos del espacio con el cerrojo tomado (y, en el fallo sin cerrojo
    // grande, con IF=0: dos CPUs así se esperaban el acuse la una a la otra).
    if pte_tomado().load(Ordering::Relaxed) == cr3 {
        if cr3 == read_cr3() { invlpg_local(vaddr); }
        return Ok(());
    }
    flush_tlb_page_en(cr3, vaddr);

    Ok(())
}

pub fn unmap_page(cr3: u64, vaddr: usize) -> Result<(), &'static str> {
    // [FIX-ALIAS] Se recorre la ruta privada: si la tabla venía heredada del
    // núcleo se clona antes de tocar nada.
    let antes = ruta_cruda(cr3, vaddr);
    let pt_p = private_leaf_table(cr3, vaddr, false).ok_or("sin tabla")?;
    let pte_index = pt_index(vaddr);
    // SAFETY: `pt_p` es la tabla hoja privada de `vaddr` y `pte_index` < 512; con el cerrojo
    // de PTE; la TLB se invalida después si la entrada vieja estaba presente.
    let vieja = con_hoja_bloqueada(cr3, vaddr, || unsafe {
        let pte = read_entry(pt_p, pte_index);
        if pte & PRESENT == 0 && !es_perezosa(pte) && !es_protegida(pte) { return Err("no PTE"); }
        write_entry(pt_p, pte_index, 0);
        Ok(pte)
    })?;
    if hace_falta_invalidar(&antes, &ruta_cruda(cr3, vaddr), vieja) { flush_tlb_page_en(cr3, vaddr); }

    Ok(())
}

// ── [T-027] Cerrojo de actualización de PTE ────────────────────────────────
// Leer una entrada, decidir y escribirla NO era atómico entre CPUs. Dos casos
// reales se pisaban:
//   * `mprotect` en una CPU (p. ej. HotSpot haciendo escribible la pila de un
//     hilo nuevo) y un fallo de página en otra, materializando la misma página
//     perezosa. El que escribía segundo partía de su lectura vieja y dejaba la
//     página con la protección ANTERIOR; si esa anterior era PROT_NONE, el
//     primer `push rbp` del hilo daba SIGSEGV con la pila «no escribible».
//   * `munmap`/`map_page` sobre la misma tabla.
// La sección crítica es corta (leer, decidir, escribir): la asignación de marco
// y el relleno desde fichero quedan FUERA del cerrojo.
// [2.2.0] Un cerrojo por espacio de direcciones (por `cr3`) en vez de uno para
// toda la máquina: las tres secciones que lo toman (`mprotect_page`,
// `materializar_perezosa`, `materializar_anonima_rapida`) sólo escriben tablas
// de ESE espacio (las heredadas del núcleo se clonan antes, `ensure_or_create`),
// así que dos procesos distintos no tienen nada que ordenar entre sí y se
// esperaban en cada fallo de página. Los hilos comparten `cr3` y, con él, el
// mismo cerrojo. Tabla fija de `PTE_LOCKS` celdas (una línea cada una) indexada
// por un hash del `cr3`: si dos espacios caen en la misma celda sólo se
// turnan, como antes.
const PTE_LOCKS: usize = 64;
#[repr(align(64))]
struct PteLock(core::sync::atomic::AtomicBool);
#[allow(clippy::declare_interior_mutable_const)]
const PTE_LOCK_FREE: PteLock = PteLock(core::sync::atomic::AtomicBool::new(false));
static CERROJO_PTE: [PteLock; PTE_LOCKS] = [PTE_LOCK_FREE; PTE_LOCKS];
#[inline]
fn pte_lock_for(cr3: u64) -> &'static core::sync::atomic::AtomicBool {
    let k = ((cr3 >> 12).wrapping_mul(0x9E37_79B9_7F4A_7C15) >> 58) as usize;
    &CERROJO_PTE[k % PTE_LOCKS].0
}
/// Veces que una actualización encontró la entrada cambiada por otra CPU y tuvo
/// que rehacer la decisión con la protección vigente (la carrera, ya resuelta).
pub static PTE_CARRERAS: core::sync::atomic::AtomicU64 = core::sync::atomic::AtomicU64::new(0);
/// [T-027] Diagnostico: materializaciones ejecutadas y cuantas encontraron la
/// entrada ya materializada por otra CPU. Separan "el camino no se ejecuta" de
/// "se ejecuta pero la ventana no se cruza", que antes se confundian.
pub static PTE_MATERIALIZADAS: crate::arch::percpu::ContadorCpu = crate::arch::percpu::ContadorCpu::new();
pub static PTE_YA_MATERIALIZADA: AtomicU64 = AtomicU64::new(0);
/// [T-027] Tiempo que el cerrojo de PTE estuvo tomado (peor caso, en ciclos TSC).
/// Es la ventana que el estresor tiene que cruzar: si es de cientos de ciclos y
/// el estresor espera un tick del planificador entre escritura y escritura, no
/// la cruza nunca. Saberlo separa "el arreglo falla" de "el estresor no llega".
pub static PTE_CERROJO_PEOR_CICLOS: AtomicU64 = AtomicU64::new(0);
pub static PTE_CERROJO_VECES: crate::arch::percpu::ContadorCpu = crate::arch::percpu::ContadorCpu::new();
/// [T-027] Reparto del peor cerrojo: que rama lo tomo.
pub static PTE_CERROJO_RAMA: AtomicU64 = AtomicU64::new(0);
/// [T-027] Peor tiempo de `private_leaf_table` MEDIDO SIN el cerrojo de PTE.
/// Si esta cifra es la grande, el coste no es la seccion critica: es el recorrido
/// de tablas, que hace `flush_tlb()` completo cuando toca un nivel intermedio.
pub static PTE_TABLA_PEOR_CICLOS: AtomicU64 = AtomicU64::new(0);

/// Rama que esta dentro del cerrojo (1=perezosa, 2=protegida, 3=presente, 4=PROT_NONE).
static RAMA_ACTUAL: AtomicU64 = AtomicU64::new(0);
const RAMA_PEREZOSA: u64 = 1;
const RAMA_PROTEGIDA: u64 = 2;
const RAMA_PRESENTE: u64 = 3;
const RAMA_OCULTAR: u64 = 4;

struct GuardPte { t0: u64, lock: &'static core::sync::atomic::AtomicBool }
/// [2.2.0] `cr3` cuyo cerrojo de PTE tiene esta CPU (0 = ninguno): así las
/// escrituras de hoja (`con_hoja_bloqueada`) no lo vuelven a pedir cuando las
/// llama quien ya lo tiene (`materializar_perezosa` → `map_page`).
#[repr(align(64))]
struct PteTomado(AtomicU64);
#[allow(clippy::declare_interior_mutable_const)]
const PTE_NINGUNO: PteTomado = PteTomado(AtomicU64::new(0));
static PTE_TOMADO: [PteTomado; crate::arch::percpu::MAX_CPUS] = [PTE_NINGUNO; crate::arch::percpu::MAX_CPUS];
#[inline]
fn pte_tomado() -> &'static AtomicU64 {
    &PTE_TOMADO[crate::arch::percpu::indice_actual().min(crate::arch::percpu::MAX_CPUS - 1)].0
}

fn cerrojo_pte(cr3: u64) -> GuardPte {
    let lock = pte_lock_for(cr3);
    while lock.compare_exchange_weak(false, true,
            core::sync::atomic::Ordering::Acquire, core::sync::atomic::Ordering::Relaxed).is_err() {
        core::hint::spin_loop();
    }
    pte_tomado().store(cr3, Ordering::Relaxed);
    let t0 = crate::time::pit::read_tsc_now();
    GuardPte { t0, lock }
}

/// [2.2.0] Lee y escribe una entrada de hoja de memoria de usuario con el
/// cerrojo de PTE de su espacio. Los hilos de un proceso resuelven fallos
/// anónimos sin el cerrojo grande (`materializar_anonima_rapida`) mientras
/// otro hilo hace munmap/mmap con él: sin este cerrojo, la escritura de uno
/// pisaba la del otro (un marco perdido, o una página viva tras su munmap).
/// Sólo la hoja: crear o clonar tablas queda fuera (puede reservar memoria).
#[inline]
fn con_hoja_bloqueada<R>(cr3: u64, vaddr: usize, f: impl FnOnce() -> R) -> R {
    if vaddr >= crate::process::USER_STACK_TOP || pte_tomado().load(Ordering::Relaxed) == cr3 { return f(); }
    let _g = cerrojo_pte(cr3);
    f()
}
/// [2.2.0] Como `cerrojo_pte`, pero sin esperar: el fallo de página sin el
/// cerrojo grande corre con IF=0 y quien tiene este cerrojo puede estar
/// esperando el acuse de un TLB shootdown de esta CPU; si está tomado, se va
/// por el camino lento (que espera el cerrojo grande con IF=1).
fn try_cerrojo_pte(cr3: u64) -> Option<GuardPte> {
    let lock = pte_lock_for(cr3);
    lock.compare_exchange(false, true,
        core::sync::atomic::Ordering::Acquire, core::sync::atomic::Ordering::Relaxed).ok()?;
    pte_tomado().store(cr3, Ordering::Relaxed);
    Some(GuardPte { t0: crate::time::pit::read_tsc_now(), lock })
}
impl Drop for GuardPte {
    fn drop(&mut self) {
        let dt = crate::time::pit::read_tsc_now().wrapping_sub(self.t0);
        PTE_CERROJO_VECES.fetch_add(1, Ordering::Relaxed);
        if dt > PTE_CERROJO_PEOR_CICLOS.load(Ordering::Relaxed) {
            PTE_CERROJO_PEOR_CICLOS.store(dt, Ordering::Relaxed);
            PTE_CERROJO_RAMA.store(RAMA_ACTUAL.load(Ordering::Relaxed), Ordering::Relaxed);
        }
        pte_tomado().store(0, Ordering::Relaxed);
        self.lock.store(false, core::sync::atomic::Ordering::Release);
    }
}

pub fn mprotect_page(cr3: u64, vaddr: usize, prot: i32) -> Result<(), &'static str> {
    // [FIX-ALIAS] Ruta privada antes de modificar los permisos.
    let _t0_tabla = crate::time::pit::read_tsc_now();
    let pt_p = private_leaf_table(cr3, vaddr, false).ok_or("sin tabla")?;
    let _dt_tabla = crate::time::pit::read_tsc_now().wrapping_sub(_t0_tabla);
    if _dt_tabla > PTE_TABLA_PEOR_CICLOS.load(Ordering::Relaxed) {
        PTE_TABLA_PEOR_CICLOS.store(_dt_tabla, Ordering::Relaxed);
    }
    let pte_index = pt_index(vaddr);
    // [T-027] La sección crítica es SOLO leer la entrada, decidir y escribirla:
    // ninguna espera ajena (el flush de TLB, que puede ser un shootdown entre
    // CPUs de cientos de microsegundos) debe ocurrir con el cerrojo tomado. Con
    // el flush dentro, el cerrojo global serializaba a las dos CPUs y la ventana
    // de la carrera desaparecía: medido, el peor caso era de 887 986 ciclos
    // (~355 us) y `pte: carreras` no subía nunca. El flush se hace al salir.
    let (cambio, permiso) = {
        let _g = cerrojo_pte(cr3);
        // SAFETY: `pt_p` es la tabla hoja privada de `vaddr` y `pte_index` < 512; con el cerrojo de
        // PTE (`_g`); el flush de la TLB se hace al salir del bloque.
        unsafe {
            let pte = read_entry(pt_p, pte_index);
            if es_perezosa(pte) {
                RAMA_ACTUAL.store(RAMA_PEREZOSA, Ordering::Relaxed);
                reproteger_perezosa(pt_p, pte_index, prot);
                (true, true)
            } else if es_protegida(pte) {
                RAMA_ACTUAL.store(RAMA_PROTEGIDA, Ordering::Relaxed);
                // [T-035] Página protegida con marco: se actualiza su protección
                // sin perder el marco. Si la nueva permite algún acceso, vuelve a
                // ser presente con el MISMO marco (el contenido se conserva).
                let paddr = pte & PTE_ADDR_MASK;
                let cow = pte & COW_FLAG != 0;
                let nueva = if prot & 7 == 0 { pte_protegida(paddr, 0, cow) }
                            else { paddr | flags_desde_prot(prot as u32 & 7, cow) };
                // [2.2.0] La marca de página compartida sobrevive a mprotect.
                write_entry(pt_p, pte_index, nueva | (pte & COMPARTIDA_FLAG));
                (true, true)
            } else if pte & PRESENT == 0 {
                (false, false)
            } else if prot & 7 == 0 {
                // [T-035] `PROT_NONE` sobre una página materializada: se oculta
                // (sin PRESENT) conservando marco, contenido y marca COW.
                // Dejarla presente con sólo quitar WRITABLE no protege en x86-64.
                RAMA_ACTUAL.store(RAMA_OCULTAR, Ordering::Relaxed);
                let cow = pte & COW_FLAG != 0;
                let paddr = pte & PTE_ADDR_MASK;
                write_entry(pt_p, pte_index, pte_protegida(paddr, 0, cow) | (pte & COMPARTIDA_FLAG));
                (true, true)
            } else {
                RAMA_ACTUAL.store(RAMA_PRESENTE, Ordering::Relaxed);
                let paddr = pte & PTE_ADDR_MASK;
                let mut new_flags = pte & PTE_FLAGS_MASK;
                // [T1b.2] PROT_EXEC (4) quita NX; sin él, deja de ser ejecutable.
                if prot & 4 != 0 { new_flags &= !NO_EXECUTE; } else { new_flags |= nx_bit(); }
                if prot & 2 != 0 {
                    // [CICLO 50 / T1c] Una página COW compartida tras fork NO se
                    // vuelve escribible aquí: el permiso lo concede el manejador
                    // de COW al copiar el marco.
                    if pte & COW_FLAG == 0 { new_flags |= WRITABLE; }
                    new_flags &= !COW_READ_ONLY;
                } else {
                    new_flags &= !WRITABLE;
                    // [2.2.0] COW sin permiso de escritura: ver `COW_READ_ONLY`.
                    if pte & COW_FLAG != 0 { new_flags |= COW_READ_ONLY; }
                }
                write_entry(pt_p, pte_index, paddr | new_flags);
                (true, true)
            }
        }
    };
    if !cambio {
        return Err("no PTE");
    }
    if permiso {
        flush_tlb_page_en(cr3, vaddr);
    }
    Ok(())
}

pub fn mprotect_range(cr3: u64, vaddr_start: usize, pages: usize, prot: i32) -> Result<(), &'static str> {
    inicio_lote_tlb();
    for i in 0..pages {
        let _ = mprotect_page(cr3, vaddr_start + i * PAGE_SIZE, prot);
        // [T-026] `modules` de la JVM: 34 000 páginas con un shootdown por página
        // (hilos en el otro núcleo) sumaban 1,5 s con IF=0 al final del `mmap`.
        if i & 0xFF == 0xFF { respirar(); }
    }
    fin_lote_tlb();
    Ok(())
}

pub fn mark_page_cow(cr3: u64, vaddr: usize) -> Result<(), &'static str> {
    // [FIX-ALIAS] La marca COW se escribe en tablas privadas del proceso.
    let pt_p = private_leaf_table(cr3, vaddr, false).ok_or("sin tabla")?;
    let pte_index = pt_index(vaddr);
    // SAFETY: tabla hoja privada de `vaddr`, índice < 512, con el cerrojo de PTE; quien llama
    // invalida la TLB (la entrada pierde la escritura).
    con_hoja_bloqueada(cr3, vaddr, || unsafe {
        let pte = read_entry(pt_p, pte_index);
        if pte & PRESENT == 0 { return Err("no PTE"); }
        let paddr = pte & PTE_ADDR_MASK;
        let new_flags = (pte & PTE_FLAGS_MASK & !WRITABLE) | COW_FLAG;
        write_entry(pt_p, pte_index, paddr | new_flags);
        Ok(())
    })?;
    flush_tlb_page_en(cr3, vaddr);
    Ok(())
}

/// [2.2.0] Toma la referencia de otro espacio de direcciones sobre el marco
/// físico `paddr` de una página compartida (`fork`). Un marco no rastreado tiene
/// un dueño implícito: se registra con cuenta 2. Devuelve false si la tabla de
/// cuentas está llena (el llamador copia, como antes).
pub fn compartir_marco(paddr: usize) -> bool {
    if crate::mem::frames::retain_if_tracked(paddr).is_some() { return true; }
    if crate::mem::frames::retain(paddr) != 1 { return false; }
    crate::mem::frames::retain(paddr) == 2
}

/// [2.2.0] Marca como compartida (`COMPARTIDA_FLAG`) la página presente `vaddr`.
/// Es un bit de software: no hace falta invalidar el TLB.
pub fn marcar_compartida(cr3: u64, vaddr: usize) -> Result<(), &'static str> {
    let pt_p = private_leaf_table(cr3, vaddr, false).ok_or("sin tabla")?;
    let pte_index = pt_index(vaddr);
    // SAFETY: tabla hoja privada de `vaddr`, índice < 512, con el cerrojo de PTE; solo añade
    // un bit de software (COMPARTIDA_FLAG), que la CPU no mira.
    con_hoja_bloqueada(cr3, vaddr, || unsafe {
        let pte = read_entry(pt_p, pte_index);
        if pte & PRESENT == 0 { return Err("no PTE"); }
        write_entry(pt_p, pte_index, pte | COMPARTIDA_FLAG);
        Ok(())
    })
}

/// [T-165] `fork`: marca la página de sólo lectura y sin marca COW `vaddr`
/// (código de la imagen o del intérprete) como COW de sólo lectura (`COW_FLAG | COW_READ_ONLY`) y
/// devuelve la entrada resultante, que es la que debe recibir el hijo. Antes el
/// hijo heredaba el MISMO marco sin marca y un `mprotect(PROT_WRITE)` posterior
/// (de cualquiera de los dos) lo hacía escribible en el sitio, encima del
/// código del otro. Con la marca, `mprotect` quita `COW_READ_ONLY` sin
/// conceder la escritura y el primer fallo copia el marco. Los dos bits son de
/// software (la página ya era de sólo lectura): no hace falta invalidar el TLB.
pub fn marcar_cow_solo_lectura(cr3: u64, vaddr: usize) -> Result<u64, &'static str> {
    let pt_p = private_leaf_table(cr3, vaddr, false).ok_or("sin tabla")?;
    let pte_index = pt_index(vaddr);
    // SAFETY: tabla hoja privada de `vaddr`, índice < 512, con el cerrojo de PTE; quien llama
    // invalida la TLB.
    con_hoja_bloqueada(cr3, vaddr, || unsafe {
        let pte = read_entry(pt_p, pte_index);
        if pte & PRESENT == 0 { return Err("no PTE"); }
        if pte & WRITABLE != 0 { return Err("escribible"); }
        // Ya COW (una página escribible tras un fork anterior, que perdió la
        // escritura, o una COW de sólo lectura): se hereda tal cual. Marcarla
        // de sólo lectura le quitaría la escritura al padre.
        if pte & COW_FLAG != 0 { return Ok(pte); }
        let nueva = pte | COW_FLAG | COW_READ_ONLY;
        if nueva != pte { write_entry(pt_p, pte_index, nueva); }
        Ok(nueva)
    })
}

pub fn mark_range_cow(cr3: u64, vaddr_start: usize, pages: usize) -> Result<(), &'static str> {
    inicio_lote_tlb();
    for i in 0..pages {
        if let Err(e) = mark_page_cow(cr3, vaddr_start + i * PAGE_SIZE) { fin_lote_tlb(); return Err(e); }
        if i & 0xFF == 0xFF { respirar(); } // [T-026]
    }
    fin_lote_tlb();
    Ok(())
}

/// Fallo de escritura en una página COW, con el cerrojo grande: copia (o, si
/// este espacio ya es el único dueño, la recupera sin copiar). También la
/// llaman quienes escriben en memoria de usuario desde el núcleo
/// (`is_user_range_writable`, `write_remote_user`).
pub fn handle_cow_fault(cr3: u64, vaddr: usize) -> bool {
    // La entrada puede cambiar entre la decisión y el cerrojo (el fallo sin
    // cerrojo grande del propio proceso, si esto es `process_vm_writev`): se
    // rehace la decisión con la entrada nueva.
    for _ in 0..4 {
        match romper_cow(cr3, vaddr, false) {
            Some(r) => return r,
            None => continue,
        }
    }
    false
}

/// [2.2.0] Fallo COW de Ring 3 de un proceso sin hilos, SIN el cerrojo grande
/// (como `materializar_anonima_rapida`). Desde que fork comparte brk y mmap
/// con COW, la primera escritura de cada página tras un fork pasaba por el
/// cerrojo grande. Some(true) si quedó resuelto; None para ir por el camino
/// de siempre.
pub fn romper_cow_rapida(cr3: u64, vaddr: usize) -> Option<bool> {
    match romper_cow(cr3, vaddr, true) {
        Some(true) => Some(true),
        Some(false) => { COW_RAPIDA_DESCARTES[0].fetch_add(1, Ordering::Relaxed); None }
        None => None,
    }
}

/// [2.2.0] Por qué un fallo COW no fue por el camino sin cerrojo grande
/// (/proc/smp): 0 no es COW escribible, 1 marco con la cuenta en la tabla
/// hash (cerrojo), 2 el espacio está cargado en otra CPU, 3 sin marco,
/// 4 cerrojo de PTE ocupado, 5 la entrada cambió mientras se copiaba.
pub static COW_RAPIDA_DESCARTES: [AtomicU64; 6] = [const { AtomicU64::new(0) }; 6];
/// [2.2.0] Fallos COW resueltos sin el cerrojo grande (/proc/smp).
pub static COW_SIN_CERROJO_GRANDE: crate::arch::percpu::ContadorCpu = crate::arch::percpu::ContadorCpu::new();

/// Núcleo común de los dos fallos COW. Some(true) resuelto, Some(false) no es
/// una página COW escribible (o sin memoria, en el camino lento), None la
/// entrada cambió (el lento reintenta) o el rápido se rinde.
///
/// `rapida` (IF=0, sin cerrojo grande, proceso sin hilos con este `cr3`
/// cargado): sólo marcos con cuenta sin cerrojo, nunca espera el cerrojo de
/// PTE (quien lo tiene puede estar esperando un acuse de TLB de esta CPU) y
/// sólo invalida la TLB local: si el espacio está cargado en otra CPU, se va
/// por el lento. Nadie más escribe las PTE de este espacio a la vez salvo
/// `write_remote_user`, que pasa por aquí con el mismo cerrojo de PTE.
///
/// La cuenta se lee ANTES del cerrojo. Si vale 1, sólo este espacio tiene el
/// marco y nadie puede tomar otra referencia sin pasar por una PTE de este
/// espacio (un fork del propio proceso no corre a la vez que su fallo). Si
/// baja de 2 a 1 mientras se copia, sobra una copia, nada más. El marco viejo
/// se suelta DESPUÉS de invalidar la TLB.
fn romper_cow(cr3: u64, vaddr: usize, rapida: bool) -> Option<bool> {
    let descarte = |i: usize| { COW_RAPIDA_DESCARTES[i].fetch_add(1, Ordering::Relaxed); None };
    let aligned = page_align_down(vaddr);
    let pte = match pte_cruda(cr3, aligned) { Some(p) => p, None => return Some(false) };
    let requerido = if rapida { PRESENT | USER | COW_FLAG } else { PRESENT | COW_FLAG };
    if pte & requerido != requerido || pte & COW_READ_ONLY != 0 {
        return Some(false);
    }
    let viejo = (pte & PTE_ADDR_MASK) as usize;
    if rapida {
        if !crate::mem::frames::lockfree(viejo) { return descarte(1); }
        if crate::arch::percpu::cr3_en_otra_cpu(cr3) { return descarte(2); }
    }
    let nuevo = if crate::mem::frames::count(viejo) == 1 {
        None
    } else {
        let m = if rapida { asignar_marco_usuario_sin_limpiar() } else { asignar_marco_usuario() }; // [Fase B.4]
        let m = match m {
            Some(m) => m,
            None => return if rapida { descarte(3) } else { Some(false) },
        };
        // SAFETY: `viejo` es el marco presente de la PTE COW leída arriba (sigue vivo: su cuenta
        // es > 1 y esta referencia no se suelta hasta el final) y `m` un marco recién
        // asignado que nadie más ve; dos páginas de 4 KiB distintas.
        unsafe { core::ptr::copy_nonoverlapping(phys_to_virt(viejo) as *const u8, m as *mut u8, PAGE_SIZE); }
        Some(m)
    };
    let g = if rapida {
        match try_cerrojo_pte(cr3) {
            Some(g) => g,
            None => { if let Some(m) = nuevo { liberar_marco_usuario(m); } return descarte(4); }
        }
    } else {
        cerrojo_pte(cr3)
    };
    if pte_cruda(cr3, aligned) != Some(pte) {
        drop(g);
        if let Some(m) = nuevo { liberar_marco_usuario(m); }
        PTE_CARRERAS.fetch_add(1, Ordering::Relaxed);
        return if rapida { descarte(5) } else { None };
    }
    let new_flags = (pte & PTE_FLAGS_MASK & !COW_FLAG) | WRITABLE;
    // La copia privada nace con una referencia.
    if let Some(m) = nuevo { crate::mem::frames::retain(m); }
    if map_page(cr3, aligned, nuevo.unwrap_or(viejo), new_flags).is_err() {
        drop(g);
        if let Some(m) = nuevo { liberar_marco_usuario(m); }
        return if rapida { descarte(3) } else { Some(false) };
    }
    if rapida {
        // Sólo esta CPU tiene el espacio cargado (comprobado arriba; no puede
        // cargarlo otra mientras este proceso corre aquí): basta `invlpg`.
        // SAFETY: `invlpg` solo invalida la TLB de esta CPU; no lee ni escribe memoria.
        unsafe { core::arch::asm!("invlpg [{}]", in(reg) aligned, options(nostack, nomem)) }
        drop(g);
    } else {
        // Fuera del cerrojo de PTE: el shootdown espera acuses.
        drop(g);
        flush_tlb_page_en(cr3, aligned);
    }
    match nuevo {
        None => crate::mem::frames::COPIAS_EVITADAS.fetch_add(1, Ordering::Relaxed),
        Some(_) => {
            // El original pierde nuestra referencia; si era la última, se libera.
            if let Some(0) = crate::mem::frames::release(viejo) { free_page(viejo); }
            crate::mem::frames::COPIAS_REALIZADAS.fetch_add(1, Ordering::Relaxed);
            COW_PAGES_CLONED.fetch_add(1, Ordering::Relaxed);
        }
    }
    COW_FAULTS_TOTAL.fetch_add(1, Ordering::Relaxed);
    if rapida { COW_SIN_CERROJO_GRANDE.sumar(); }
    Some(true)
}

// ─────────────────────────────────────────────────────────────────────────────
//  [b191 / T-014] Páginas PEREZOSAS: reserva de espacio de direcciones sin marco.
//
//  `mmap` anónimo ya no asigna un marco por página al instante: escribe una PTE
//  NO presente con `DEMAND_PAGING_FLAG` y la protección pedida en los bits
//  52..54 (R=1 W=2 X=4). El primer acceso provoca #PF y `materializar_perezosa`
//  asigna un marco a cero con esa protección; un acceso que la protección no
//  permite (PROT_NONE, escritura en sólo lectura) NO materializa y acaba en
//  SIGSEGV, exactamente como en Linux. Así el JVM de OpenJDK puede reservar
//  cientos de MB (montículo, caché de código, espacio de clases) sobre 428 MB
//  de RAM, y un `calloc` grande deja de costar RAM hasta que se usa.
// ─────────────────────────────────────────────────────────────────────────────
pub const PEREZOSA_PROT_SHIFT: u64 = 52;
/// [T-035] Restauraciones de una página protegida con marco al permitir el acceso.
pub static PROTEGIDAS_RESTAURADAS: core::sync::atomic::AtomicU64 = core::sync::atomic::AtomicU64::new(0);
pub const PEREZOSA_PROT_MASK: u64 = 0x7 << PEREZOSA_PROT_SHIFT;

#[inline] pub fn es_perezosa(pte: u64) -> bool { pte & PRESENT == 0 && pte & DEMAND_PAGING_FLAG != 0 }
#[inline] pub fn prot_perezosa(pte: u64) -> u32 { ((pte & PEREZOSA_PROT_MASK) >> PEREZOSA_PROT_SHIFT) as u32 }

// ─────────────────────────────────────────────────────────────────────────────
//  [T-035] Páginas PROTEGIDAS con marco.
//
//  x86-64 no tiene páginas PRESENTES ilegibles para Ring 3: el bit R/W sólo
//  limita la ESCRITURA, así que una página "presente de sólo lectura" siempre
//  se puede leer. `mprotect(PROT_NONE)` sobre una página ya materializada
//  tiene que QUITAR `PRESENT`, como hace Linux, y guardar en la entrada la
//  dirección física y la protección pedida. El bit 55 distingue esta página
//  (existe, tiene marco, está prohibida) de una reserva perezosa (bit 10, sin
//  marco) y de un hueco (PTE cero). La protección se codifica igual que en las
//  perezosas (bits 52..54) para reutilizar lectores.
//
//  Al no estar presente, `translate` no la devuelve (el núcleo no puede
//  tocarla por la dirección de usuario: las copias darán error), pero los
//  recorridos de propiedad, `fork`, `munmap` y liberación DEBEN verla o se
//  perdería el marco.
// ─────────────────────────────────────────────────────────────────────────────
pub const PROTEGIDA_FLAG: u64 = 1 << 55;

#[inline] pub fn es_protegida(pte: u64) -> bool { pte & PRESENT == 0 && pte & PROTEGIDA_FLAG != 0 }
#[inline] pub fn prot_guardada(pte: u64) -> u32 { ((pte & PEREZOSA_PROT_MASK) >> PEREZOSA_PROT_SHIFT) as u32 }

/// Entrada de una página protegida con marco: sin `PRESENT`, con su dirección
/// física, su protección y, si venía de un `mprotect` sobre una página COW, la
/// marca COW (que impide conceder escritura sin copiar el marco).
fn pte_protegida(paddr: u64, prot: u32, cow: bool) -> u64 {
    let mut v = (paddr & PTE_ADDR_MASK) | PROTEGIDA_FLAG | nx_bit() | ((prot as u64 & 7) << PEREZOSA_PROT_SHIFT);
    if cow { v |= COW_FLAG; }
    v
}

/// Flags de una PTE presente a partir de la protección pedida. No incluye la
/// dirección física. Igual que antes: `PROT_EXEC` quita NX y una página COW no
/// nace escribible aunque se pida `PROT_WRITE` (lo concede el manejador de COW).
fn flags_desde_prot(prot: u32, cow: bool) -> u64 {
    let mut f = PRESENT | USER;
    if prot & 2 != 0 && !cow { f |= WRITABLE; }
    if prot & 4 == 0 { f |= nx_bit(); }
    if cow { f |= COW_FLAG; }
    if cow && prot & 2 == 0 { f |= COW_READ_ONLY; }
    f
}

/// Valor de PTE perezosa para `prot`. USER sólo si es accesible (prot != 0): así
/// `for_each_user_page` y las comprobaciones de ocupación la ven como del proceso.
fn pte_perezosa(prot: u32) -> u64 {
    let mut v = DEMAND_PAGING_FLAG | ((prot as u64 & 7) << PEREZOSA_PROT_SHIFT);
    if prot != 0 { v |= USER; }
    if prot & 2 != 0 { v |= WRITABLE; }
    if prot & 4 == 0 { v |= nx_bit(); }
    v
}

/// PTE cruda (presente o no) de `vaddr`; None si no hay tabla hoja o es página grande.
pub fn pte_cruda(cr3: u64, vaddr: usize) -> Option<u64> {
    let cr3_p = cr3 as usize;
    // SAFETY: `cr3` es la raíz de un espacio vivo (invariante del módulo); solo se baja por
    // entradas presentes y no grandes, con índices < 512.
    unsafe {
        let pml4e = read_entry(cr3_p, pml4_index(vaddr));
        if pml4e & PRESENT == 0 { return None; }
        let pdpte = read_entry(entry_paddr(pml4e), pdpt_index(vaddr));
        if pdpte & PRESENT == 0 || pdpte & HUGE_PAGE != 0 { return None; }
        let pde = read_entry(entry_paddr(pdpte), pd_index(vaddr));
        if pde & PRESENT == 0 || pde & HUGE_PAGE != 0 { return None; }
        Some(read_entry(entry_paddr(pde), pt_index(vaddr)))
    }
}

/// [T-251] Cerrojo de las tablas COMPARTIDAS de la mitad superior que tocan las guardas de
/// las pilas de núcleo: partir una página de 2 MiB del mapa directo y escribir su PTE es un
/// leer-modificar-escribir, y dos CPU que partieran la misma acabarían con dos tablas y una
/// guarda perdida. Se toma con las interrupciones abiertas: partir una página llama a
/// `flush_tlb`, que puede esperar el acuse de las demás CPU, y una CPU que esperase este
/// cerrojo con IF=0 no podría darlo. Ninguna interrupción lo toma.
static KERNEL_GUARD_LOCK: crate::arch::spinlock::Spinlock<()> = crate::arch::spinlock::Spinlock::new(());

/// [T-251] PTE de 4 KiB de `vaddr` (mitad superior) en las tablas del maestro, partiendo las
/// páginas grandes de la ruta. Todos los espacios de direcciones comparten esas tablas: copian
/// las entradas del PML4 del maestro (`new_address_space`), que apuntan a los mismos PDPT, así
/// que lo que se cambia aquí lo ven todos. Devuelve la tabla de último nivel y el índice.
fn kernel_leaf_entry(vaddr: usize) -> Option<(usize, usize)> {
    if vaddr < KERNEL_VMA_OFFSET { return None; }
    let root = master_pml4();
    // SAFETY: `root` es el PML4 del maestro; se baja solo por entradas presentes, con índices
    // < 512, y las páginas grandes se parten antes de tratarlas como tablas. Quien llama
    // tiene `KERNEL_GUARD_LOCK`.
    unsafe {
        let pml4e = read_entry(root, pml4_index(vaddr));
        if pml4e & PRESENT == 0 { return None; }
        let pdpt = entry_paddr(pml4e);
        let pdpte = read_entry(pdpt, pdpt_index(vaddr));
        if pdpte & PRESENT == 0 { return None; }
        if pdpte & HUGE_PAGE != 0 { split_huge_pdpt(pdpt, pdpt_index(vaddr))?; }
        let pd = entry_paddr(read_entry(pdpt, pdpt_index(vaddr)));
        let pde = read_entry(pd, pd_index(vaddr));
        if pde & PRESENT == 0 { return None; }
        if pde & HUGE_PAGE != 0 { split_huge_pde(pd, pd_index(vaddr))?; }
        let pt = entry_paddr(read_entry(pd, pd_index(vaddr)));
        Some((pt, pt_index(vaddr)))
    }
}

/// [T-251] Quita del mapa la página `vaddr` (la más baja de una pila de núcleo) y la deja
/// marcada como guarda. Invalida la TLB de todas las CPU: la página era del montículo y otra
/// CPU puede tener la traducción (también la de 2 MiB anterior a la partición).
pub fn set_kernel_stack_guard(vaddr: usize) -> Result<(), &'static str> {
    if vaddr & (PAGE_SIZE - 1) != 0 { return Err("guarda sin alinear"); }
    {
        let _g = KERNEL_GUARD_LOCK.lock();
        let (pt, idx) = kernel_leaf_entry(vaddr).ok_or("guarda sin tabla")?;
        // SAFETY: `pt`/`idx` vienen de `kernel_leaf_entry` con el cerrojo tomado.
        unsafe {
            let pte = read_entry(pt, idx);
            if pte & PRESENT == 0 { return Err("guarda sobre una pagina no presente"); }
            write_entry(pt, idx, (pte & !PRESENT) | KERNEL_STACK_GUARD_FLAG);
        }
    }
    flush_tlb_page(vaddr);
    Ok(())
}

/// [T-251] Devuelve la guarda `vaddr` al mapa con su marco y permisos, antes de que el bloque
/// vuelva al montículo. Una PTE no presente no está en ninguna TLB: no hace falta invalidar.
pub fn clear_kernel_stack_guard(vaddr: usize) {
    let _g = KERNEL_GUARD_LOCK.lock();
    if let Some((pt, idx)) = kernel_leaf_entry(vaddr) {
        // SAFETY: como en `set_kernel_stack_guard`.
        unsafe {
            let pte = read_entry(pt, idx);
            if pte & PRESENT == 0 && pte & KERNEL_STACK_GUARD_FLAG != 0 {
                write_entry(pt, idx, (pte & !KERNEL_STACK_GUARD_FLAG) | PRESENT);
            }
        }
    }
}

/// [T-251] ¿`vaddr` cae en la guarda de una pila de núcleo? Sin cerrojos ni memoria
/// dinámica: lo llama el manejador de #DF, que puede llegar con cualquier cerrojo tomado.
pub fn is_kernel_stack_guard(vaddr: usize) -> bool {
    if vaddr < KERNEL_VMA_OFFSET { return false; }
    pte_cruda(master_pml4() as u64, vaddr)
        .map_or(false, |pte| pte & PRESENT == 0 && pte & KERNEL_STACK_GUARD_FLAG != 0)
}

/// ¿`vaddr` pertenece al proceso (página de usuario presente o reserva perezosa)?
pub fn pagina_del_proceso(cr3: u64, vaddr: usize) -> bool {
    match pte_cruda(cr3, vaddr) {
        Some(pte) => (pte & PRESENT != 0 && pte & USER != 0) || es_perezosa(pte) || es_protegida(pte),
        None => translate(cr3, vaddr).map_or(false, |(_, f)| f & USER != 0),
    }
}

/// [2.2.0] Entradas PML4, PDPT y PD que llevan a `vaddr` (0 donde la ruta ya
/// no sigue). Sirve para saber si `private_leaf_table` cambió alguna entrada
/// PRESENTE de la ruta (clonar una tabla heredada, partir una página grande).
fn ruta_cruda(cr3: u64, vaddr: usize) -> [u64; 3] {
    let mut r = [0u64; 3];
    // SAFETY: como en `pte_cruda`: solo se baja por entradas presentes y no grandes.
    unsafe {
        r[0] = read_entry(cr3 as usize, pml4_index(vaddr));
        if r[0] & PRESENT == 0 { return r; }
        r[1] = read_entry(entry_paddr(r[0]), pdpt_index(vaddr));
        if r[1] & PRESENT == 0 || r[1] & HUGE_PAGE != 0 { return r; }
        r[2] = read_entry(entry_paddr(r[1]), pd_index(vaddr));
    }
    r
}

/// [2.2.0] ¿Hace falta invalidar la TLB tras cambiar la hoja de `vaddr`? No si
/// la entrada vieja no era presente y ninguna entrada presente de la ruta
/// cambió: ninguna TLB ni caché de estructuras de paginación guarda una entrada
/// no presente (y un fallo sobre ella las invalida para esa dirección). Así un
/// mmap o munmap de reservas sin tocar no manda shootdowns a los demás hilos.
fn hace_falta_invalidar(antes: &[u64; 3], despues: &[u64; 3], hoja_vieja: u64) -> bool {
    if hoja_vieja & PRESENT != 0 { return true; }
    let cambio = (0..3).any(|i| antes[i] & PRESENT != 0 && antes[i] != despues[i]);
    if !cambio { INVALIDACIONES_EVITADAS.fetch_add(1, Ordering::Relaxed); }
    cambio
}

/// [2.2.0] Invalidaciones de TLB que `mapear_perezosa`/`unmap_page` se ahorran
/// porque la entrada no era presente (/proc/smp `tlb_evitadas`).
pub static INVALIDACIONES_EVITADAS: AtomicU64 = AtomicU64::new(0);

/// Reserva perezosa de una página con `prot` (sin marco). Sustituye cualquier
/// reserva perezosa previa; si había una página presente, el llamador debe
/// liberarla antes.
pub fn mapear_perezosa(cr3: u64, vaddr: usize, prot: u32) -> Result<(), &'static str> {
    let aligned = page_align_down(vaddr);
    let antes = ruta_cruda(cr3, aligned);
    let pt_p = private_leaf_table(cr3, aligned, true).ok_or("sin tabla")?;
    // SAFETY: `pt_p` es la tabla hoja privada de `aligned` e índice < 512, con el cerrojo de
    // PTE; la TLB se invalida después si la entrada vieja estaba presente.
    let vieja = con_hoja_bloqueada(cr3, aligned, || unsafe {
        let v = read_entry(pt_p, pt_index(aligned));
        write_entry(pt_p, pt_index(aligned), pte_perezosa(prot));
        v
    });
    if hace_falta_invalidar(&antes, &ruta_cruda(cr3, aligned), vieja) { flush_tlb_page_en(cr3, aligned); }
    Ok(())
}

/// Cambia la protección de una reserva perezosa sin materializarla.
fn reproteger_perezosa(pt_p: usize, idx: usize, prot: i32) {
    // SAFETY: quien llama (`mprotect_page`) pasa la tabla hoja privada y su índice, con el
    // cerrojo de PTE tomado; una reserva perezosa no está presente: nada que invalidar.
    unsafe { write_entry(pt_p, idx, pte_perezosa(prot as u32 & 7)); }
}

/// Materializa la página perezosa que contiene `vaddr` si su protección permite
/// el acceso (`escritura` exige PROT_WRITE; lectura/ejecución exigen prot != 0).
/// Devuelve false si no es perezosa, si el acceso no está permitido o sin memoria.
pub fn materializar_perezosa(cr3: u64, vaddr: usize, escritura: bool) -> bool {
    crate::arch::percpu::actual().fallo_de_fichero.store(false, Ordering::Relaxed);
    let aligned = page_align_down(vaddr);
    let pte = match pte_cruda(cr3, aligned) { Some(p) => p, None => return false };
    // [T-035] Página protegida CON marco: el fallo es legítimo si la protección
    // permite el acceso; basta devolver la entrada a presente con su mismo
    // marco (no se asigna memoria ni se pierde el contenido). Si la protección
    // no lo permite, se devuelve false y el fallo acaba en SIGSEGV/ACCERR.
    if es_protegida(pte) {
        let prot = prot_guardada(pte);
        if prot == 0 || (escritura && prot & 2 == 0) { return false; }
        let cow = pte & COW_FLAG != 0;
        let nueva = (pte & PTE_ADDR_MASK) | flags_desde_prot(prot, cow);
        let pt_p = match private_leaf_table(cr3, aligned, true) { Some(t) => t, None => return false };
        // SAFETY: tabla hoja privada de `aligned`, índice < 512, con el cerrojo de PTE; la TLB se
        // invalida justo después.
        con_hoja_bloqueada(cr3, aligned, || unsafe { write_entry(pt_p, pt_index(aligned), nueva); });
        flush_tlb_page_en(cr3, aligned);
        PROTEGIDAS_RESTAURADAS.fetch_add(1, Ordering::Relaxed);
        return true;
    }
    if !es_perezosa(pte) { return false; }
    let prot = prot_perezosa(pte);
    if prot == 0 || (escritura && prot & 2 == 0) { return false; }
    PTE_MATERIALIZADAS.fetch_add(1, Ordering::Relaxed);
    // [2.2.0] Sin limpiar al asignar: se pone a cero aquí una sola vez.
    let marco = match asignar_marco_usuario_sin_limpiar() { Some(p) => p, None => return false };
    // SAFETY: `marco` es un marco de usuario de 4 KiB recién asignado (alias del núcleo, escribible) que todavía no está en ninguna tabla: nadie más lo ve.
    unsafe { core::ptr::write_bytes(marco as *mut u8, 0, PAGE_SIZE); }
    // [T-014b] Reserva respaldada por fichero (mmap privado perezoso): el marco
    // se rellena con su trozo de fichero antes de aparecer en el espacio.
    // [T-179] Si no se pudo leer, el marco no se mapea: una página a cero en
    // lugar de datos del fichero era una corrupción silenciosa y permanente.
    // Desde el #PF acaba en señal; desde la validación de un puntero, en
    // EFAULT, o, en un intento sin el cerrojo grande (ya abortado), en la
    // repetición de la syscall con el cerrojo, que sí lee del disco.
    {
        // SAFETY: `marco` es propio (recién asignado, aún sin mapear) y mide PAGE_SIZE; el
        // préstamo `buf` acaba antes de mapearlo o de liberarlo.
        let buf = unsafe { core::slice::from_raw_parts_mut(marco as *mut u8, PAGE_SIZE) };
        let r = crate::mem::vmas::rellenar_desde_fichero(cr3, aligned, buf);
        if r == crate::mem::vmas::Relleno::Fallido {
            liberar_marco_usuario(marco);
            return false;
        }
        crate::arch::percpu::actual().fallo_de_fichero.store(r == crate::mem::vmas::Relleno::Hecho, Ordering::Relaxed);
    }
    // [T-027] La decisión se REHACE con la entrada vigente: entre la lectura de
    // arriba (donde se vio perezosa) y este instante, otra CPU pudo aplicar un
    // `mprotect` (escribible la pila de un hilo nuevo, por ejemplo). Escribir
    // con la protección vieja dejaba la página materializada con los permisos
    // ANTERIORES —PROT_NONE incluido— y el primer acceso del dueño acababa en
    // SIGSEGV. La instrucción de página manda sobre la reserva.
    let _g = cerrojo_pte(cr3);
    let mut prot = prot;
    if let Some(actual) = pte_cruda(cr3, aligned) {
        if es_perezosa(actual) {
            let p2 = prot_perezosa(actual);
            if p2 != prot { PTE_CARRERAS.fetch_add(1, Ordering::Relaxed); prot = p2; }
        } else if actual & PRESENT != 0 {
            // Otra CPU ya la materializó: no se duplica el marco.
            PTE_YA_MATERIALIZADA.fetch_add(1, Ordering::Relaxed);
            drop(_g);
            liberar_marco_usuario(marco);
            // Ausente → presente (la puso otra CPU): ninguna TLB guardaba la
            // ausente; basta la de ésta si el espacio está cargado aquí.
            if cr3 == read_cr3() { invlpg_local(aligned); }
            return true;
        }
    }
    if prot == 0 || (escritura && prot & 2 == 0) {
        // La reserva cambió a PROT_NONE mientras materializábamos: el acceso ya
        // no está permitido y debe acabar en señal, como en Linux.
        liberar_marco_usuario(marco);
        return false;
    }
    let mut flags = PRESENT | USER;
    if prot & 2 != 0 { flags |= WRITABLE; }
    if prot & 4 == 0 { flags |= nx_bit(); }
    let antes = ruta_cruda(cr3, aligned);
    if map_page(cr3, aligned, marco, flags).is_err() { liberar_marco_usuario(marco); return false; }
    let despues = ruta_cruda(cr3, aligned);
    drop(_g);
    DEMAND_FAULTS_TOTAL.fetch_add(1, Ordering::Relaxed);
    // [2.2.0] La entrada vieja no era presente (perezosa, protegida sin acceso
    // o ninguna): `map_page` ya hizo el `invlpg` local y no hay traducción que
    // quitar en otras CPU, salvo que cambiara una entrada presente de la ruta.
    // Antes, en un proceso con hilos, cada fallo (también los de fichero, que
    // siempre van por aquí) mandaba un shootdown con acuse.
    if hace_falta_invalidar(&antes, &despues, 0) { flush_tlb_page_en(cr3, aligned); }
    true
}

/// [2.2.0] Fallo de página de una reserva ANÓNIMA perezosa sin el cerrojo
/// grande (lo llama el #PF de Ring 3). Some(true) si quedó resuelto;
/// Some(false) si hay que repetir la instrucción (tabla de VMA o cerrojo de PTE
/// ocupados un instante); None si hay que ir por el camino de siempre: página
/// protegida, de fichero, sin permiso (acaba en señal), sin memoria o con un
/// cerrojo tomado por otra CPU (no se espera con IF=0, ver `try_cerrojo_pte`).
/// [2.2.0] También con hilos: otro hilo puede hacer mmap/munmap/mprotect a la
/// vez (con el cerrojo grande), pero toda escritura de hoja de usuario toma el
/// mismo cerrojo de PTE (`con_hoja_bloqueada`, `mprotect_page`), y aquí sólo se
/// escribe una entrada que, con él tomado, sigue siendo perezosa. Ausente →
/// presente no pide shootdown (ninguna TLB guarda una entrada ausente) y el
/// `map_page` de abajo sólo invalida en esta CPU (es el espacio cargado).
pub fn materializar_anonima_rapida(cr3: u64, vaddr: usize, escritura: bool) -> Option<bool> {
    let descarte = |i: usize| { RAPIDA_DESCARTES[i].fetch_add(1, Ordering::Relaxed); None };
    let aligned = page_align_down(vaddr);
    let pte = match pte_cruda(cr3, aligned) { Some(p) => p, None => return descarte(0) };
    if es_protegida(pte) || !es_perezosa(pte) { return descarte(0); }
    let prot = prot_perezosa(pte);
    if prot == 0 || (escritura && prot & 2 == 0) { return descarte(0); }
    // [2.2.0] Tabla de VMA o cerrojo de PTE ocupados un instante (otro hilo
    // en mmap/munmap): Some(false) = repetir la instrucción, que vuelve a
    // fallar con IF=1 en medio (atiende el shootdown de ese mismo munmap). Por
    // el camino lento esperaba al cerrojo grande, es decir, al munmap ENTERO
    // del otro hilo con sus shootdowns. Tras `REINTENTOS_MAX` seguidos, el
    // camino lento de siempre.
    let ocupado = |i: usize| -> Option<bool> {
        RAPIDA_DESCARTES[i].fetch_add(1, Ordering::Relaxed);
        let r = &REINTENTOS_SEGUIDOS[crate::arch::percpu::indice_actual().min(crate::arch::percpu::MAX_CPUS - 1)].0;
        if r.fetch_add(1, Ordering::Relaxed) < REINTENTOS_MAX {
            FALLOS_REINTENTADOS.fetch_add(1, Ordering::Relaxed);
            Some(false)
        } else {
            r.store(0, Ordering::Relaxed);
            None
        }
    };
    match crate::mem::vmas::de_fichero(cr3, aligned) {
        Some(false) => {}
        Some(true) => return descarte(1),
        None => return ocupado(2),
    }
    // Un solo borrado de 4 KiB (antes dos: `asignar` ya lo ponía a cero).
    let marco = match asignar_marco_usuario_sin_limpiar() { Some(m) => m, None => return descarte(3) };
    // SAFETY: `marco` es un marco de usuario de 4 KiB recién asignado (alias del núcleo, escribible) que todavía no está en ninguna tabla: nadie más lo ve.
    unsafe { core::ptr::write_bytes(marco as *mut u8, 0, PAGE_SIZE); }
    let g = match try_cerrojo_pte(cr3) {
        Some(g) => g,
        None => { liberar_marco_usuario(marco); return ocupado(4); }
    };
    REINTENTOS_SEGUIDOS[crate::arch::percpu::indice_actual().min(crate::arch::percpu::MAX_CPUS - 1)].0.store(0, Ordering::Relaxed);
    let actual = pte_cruda(cr3, aligned);
    let prot = match actual {
        Some(a) if es_perezosa(a) && !es_protegida(a) => prot_perezosa(a),
        Some(a) if a & PRESENT != 0 => {
            drop(g);
            PTE_YA_MATERIALIZADA.fetch_add(1, Ordering::Relaxed);
            liberar_marco_usuario(marco);
            // Ausente → presente (la puso otra CPU): basta la TLB de ésta, y
            // con IF=0 no se espera el acuse de nadie.
            invlpg_local(aligned);
            return Some(true);
        }
        _ => { drop(g); liberar_marco_usuario(marco); return None; }
    };
    if prot == 0 || (escritura && prot & 2 == 0) { drop(g); liberar_marco_usuario(marco); return None; }
    let mut flags = PRESENT | USER;
    if prot & 2 != 0 { flags |= WRITABLE; }
    if prot & 4 == 0 { flags |= nx_bit(); }
    if map_page(cr3, aligned, marco, flags).is_err() { drop(g); liberar_marco_usuario(marco); return None; }
    drop(g);
    PTE_MATERIALIZADAS.fetch_add(1, Ordering::Relaxed);
    DEMAND_FAULTS_TOTAL.fetch_add(1, Ordering::Relaxed);
    FALLOS_SIN_CERROJO_GRANDE.fetch_add(1, Ordering::Relaxed);
    Some(true)
}

/// [2.2.0] Por qué un fallo no fue por `materializar_anonima_rapida` (/proc/smp):
/// 0 no es perezosa anónima o falta permiso, 1 de fichero, 2 tabla de VMA
/// en escritura, 3 sin marco, 4 cerrojo de PTE de este espacio ocupado.
pub static RAPIDA_DESCARTES: [AtomicU64; 5] = [AtomicU64::new(0), AtomicU64::new(0), AtomicU64::new(0), AtomicU64::new(0), AtomicU64::new(0)];

/// [2.2.0] Reintentos seguidos del fallo anónimo sin cerrojo grande en cada CPU
/// (ver `materializar_anonima_rapida`) y total de fallos repetidos así.
const REINTENTOS_MAX: u32 = 256;
#[repr(align(64))]
struct Reintentos(core::sync::atomic::AtomicU32);
#[allow(clippy::declare_interior_mutable_const)]
const SIN_REINTENTOS: Reintentos = Reintentos(core::sync::atomic::AtomicU32::new(0));
static REINTENTOS_SEGUIDOS: [Reintentos; crate::arch::percpu::MAX_CPUS] = [SIN_REINTENTOS; crate::arch::percpu::MAX_CPUS];
pub static FALLOS_REINTENTADOS: AtomicU64 = AtomicU64::new(0);

/// [2.2.0] Fallos de página resueltos sin el cerrojo grande (/proc/smp).
pub static FALLOS_SIN_CERROJO_GRANDE: crate::arch::percpu::ContadorCpu = crate::arch::percpu::ContadorCpu::new();

/// [T-025 E3d] Fallo de página ESPURIO: la PTE ya está presente, de usuario y
/// con el permiso que se pedía. Pasa con dos CPU sobre el mismo espacio: dos
/// hilos tocan la misma página perezosa a la vez; el segundo espera el cerrojo
/// grande y, cuando entra, el primero ya la materializó (o la TLB de esta CPU
/// guarda una traducción vieja que otra CPU cambió). Antes se entregaba un
/// SIGSEGV a la JVM en `memset`. Se purga la TLB local y se reintenta.
pub fn fallo_espurio(cr3: u64, vaddr: usize, escritura: bool, ejecucion: bool) -> bool {
    let aligned = page_align_down(vaddr);
    let pte = match pte_cruda(cr3, aligned) { Some(p) => p, None => return false };
    if pte & PRESENT == 0 || pte & USER == 0 { return false; }
    if escritura && pte & WRITABLE == 0 { return false; }
    // [88ª, defecto 26] Fallo de CAPTACIÓN de instrucción (EC bit 4) sobre una
    // página ya presente y ejecutable: dos hilos de la JVM entraban a la vez en
    // la misma página de texto de libjvm.so (mmap de fichero perezoso, T-014b)
    // desde dos CPUs; la segunda llegaba con la PTE ya puesta por la primera y
    // se le entregaba SIGSEGV con pc == CR2 (abort de HotSpot en `java -version`,
    // suite 95b). Antes el reintento espurio excluía toda captación.
    if ejecucion && pte & nx_bit() != 0 { return false; }
    FALLOS_ESPURIOS.fetch_add(1, Ordering::Relaxed);
    flush_tlb_page_en(cr3, aligned);
    true
}
pub static FALLOS_ESPURIOS: core::sync::atomic::AtomicU64 = core::sync::atomic::AtomicU64::new(0);

/// [T-027] #UD ESPURIO: la CPU decodificó bytes obsoletos de una página de
/// código que otra CPU (o el GC de la JVM) ya había reescrito, y la entrada de
/// TLB de esta CPU seguía apuntando a la traducción vieja.
///
/// El caso medido: al terminar los tres hilos del `ExecutorService`, el JIT
/// reescribe el código compilado mientras otro hilo lo ejecuta; una CPU puede
/// captar una instrucción a medias. `#UD` no es un fallo de página, así que no
/// pasaba por `fallo_espurio` y el proceso moría con SIGILL (132) — el aborto
/// de HotSpot que T-027 llevaba sin atribuir.
///
/// No se puede re-ejecutar a ciegas: si la instrucción de verdad es inválida,
/// reintentar sería un bucle infinito (#UD -> reintento -> #UD ...). Se compara
/// la PTE VIGENTE con lo que va a captar la CPU: si la página es presente, de
/// usuario, ejecutable, y el byte del RIP NO es `0x0F 0x0B` (el `ud2` que emite
/// el compilador para marcar código muerto), el código es válido y la excepción
/// fue espuria: se purga la TLB local y se reintenta una vez.
///
/// Devuelve `true` sólo si hay que reanudar en el mismo RIP.
pub fn fallo_ud_espurio(cr3: u64, rip: usize) -> bool {
    let pte = match pte_cruda(cr3, rip) {
        Some(p) => p,
        None => return false,
    };
    if pte & PRESENT == 0 || pte & USER == 0 { return false; }
    // La página debe ser captable en Ring 3.
    if pte & nx_bit() != 0 { return false; }
    // La instrucción tiene que ser válida: si es el `ud2` del compilador
    // (0x0F 0x0B), el fallo es legítimo y debe acabar en SIGILL.
    let (paddr, _flags) = match translate(cr3, rip) {
        Some(t) => t,
        None => return false,
    };
    // Se leen 2 bytes por el alias del núcleo del marco (`phys_to_virt`), como el
    // resto del módulo. [T-224] Antes se leía `paddr` como dirección virtual: la
    // identidad plana de PML4[0], que un mapeo de usuario en esa dirección baja
    // tapa (Fase B.1), así que podía leer memoria del proceso en vez del marco.
    // El segundo byte puede caer en la página siguiente: se traduce aparte.
    // SAFETY: `paddr` es la traducción presente de `rip` en `cr3`, y su alias del
    // núcleo está siempre mapeado (el mapa directo de 1 GiB o, por encima, la
    // identidad que conserva el núcleo; ver `phys_to_virt`).
    let b0 = unsafe { core::ptr::read_volatile(phys_to_virt(paddr) as *const u8) };
    if b0 == 0x0F {
        let paddr1 = match translate(cr3, rip + 1) {
            Some((p, _)) => p,
            None => return false,
        };
        // SAFETY: como arriba, con la traducción presente de `rip + 1`.
        let b1 = unsafe { core::ptr::read_volatile(phys_to_virt(paddr1) as *const u8) };
        if b1 == 0x0B { return false; } // ud2: opcode inválido DE VERDAD
    }
    UD_ESPURIOS.fetch_add(1, Ordering::Relaxed);
    flush_tlb_page_en(cr3, rip);
    true
}

/// [2.1.1] Copia hasta `out.len()` bytes del espacio `cr3` desde `va` por la
/// ventana física (para diagnosticar un #UD: qué instrucción rechazó la CPU).
/// Se detiene en la primera página no traducible; devuelve los bytes leídos.
pub fn leer_codigo(cr3: u64, va: usize, out: &mut [u8]) -> usize {
    let mut n = 0;
    while n < out.len() {
        let (paddr, _) = match translate(cr3, va + n) {
            Some(t) => t,
            None => break,
        };
        // [T-224] Por el alias del núcleo, no por la identidad plana (ver `fallo_ud_espurio`).
        // SAFETY: `paddr` es la traducción presente de `va + n` en `cr3`, y su alias del
        // núcleo está siempre mapeado (ver `phys_to_virt`).
        out[n] = unsafe { core::ptr::read_volatile(phys_to_virt(paddr) as *const u8) };
        n += 1;
    }
    n
}

/// [T-027] #UD que resultaron ser código obsoleto en la TLB (publicado en /proc/smp).
pub static UD_ESPURIOS: core::sync::atomic::AtomicU64 = core::sync::atomic::AtomicU64::new(0);

/// Copia las reservas perezosas de `[lo, hi)` de un espacio a otro (fork).
pub fn copiar_perezosas(cr3_origen: u64, cr3_destino: u64, lo: usize, hi: usize) {
    if hi <= lo { return; }
    let src = cr3_origen as usize;
    let mut v = lo & !(PAGE_SIZE - 1);
    while v < hi {
        // SAFETY: `src` es la raíz de un espacio vivo (invariante del módulo, ver `read_entry`) y `pml4_index` da un índice < 512.
        let pml4e = unsafe { read_entry(src, pml4_index(v)) };
        if pml4e & PRESENT == 0 { v = ((v >> 39) + 1) << 39; continue; }
        // SAFETY: tabla de la entrada presente y no grande de arriba; índice < 512.
        let pdpte = unsafe { read_entry(entry_paddr(pml4e), pdpt_index(v)) };
        if pdpte & PRESENT == 0 || pdpte & HUGE_PAGE != 0 { v = ((v >> 30) + 1) << 30; continue; }
        // SAFETY: tabla de la entrada presente y no grande de arriba; índice < 512.
        let pde = unsafe { read_entry(entry_paddr(pdpte), pd_index(v)) };
        if pde & PRESENT == 0 || pde & HUGE_PAGE != 0 { v = ((v >> 21) + 1) << 21; continue; }
        // SAFETY: tabla de la entrada presente y no grande de arriba; índice < 512.
        let pte = unsafe { read_entry(entry_paddr(pde), pt_index(v)) };
        if es_perezosa(pte) {
            let _ = mapear_perezosa(cr3_destino, v, prot_perezosa(pte));
        }
        v += PAGE_SIZE;
    }
}

/// [2.2.0] `fork`: hereda las páginas PRESENTES de usuario de `[lo, hi)`
/// (mmap anónimo y brk) compartiendo el marco con copia diferida en vez de
/// copiarlo. Antes se copiaba cada página entera aunque el hijo hiciera
/// `execve` enseguida.
///   * memfd `MAP_SHARED`: el MISMO marco, con su cuenta (como antes).
///   * `MAP_SHARED` anónimo o de fichero (`COMPARTIDA_FLAG`): el MISMO marco.
///   * Privada escribible o ya COW: los dos la ven de sólo lectura con la
///     marca COW y la cuenta del marco sube (`compartir_marco`); el primero
///     que escriba copia (o, si ya es el único dueño, la recupera sin copiar).
///     `COW_READ_ONLY` se hereda tal cual.
///   * Privada de sólo lectura sin COW, o sin sitio en las cuentas: copia,
///     como antes (compartirla sin COW dejaría que un `mprotect(PROT_WRITE)`
///     posterior la hiciera escribible encima del marco del otro).
/// Recorre por tablas (salta lo que no tiene tabla) y escribe la entrada del
/// hijo en su tabla hoja, que busca una vez por cada 2 MiB. Las entradas del
/// padre que pierden la escritura se invalidan en lote (un shootdown al final
/// si otra CPU tiene cargado su espacio, p. ej. un hilo). Devuelve
/// (compartidas con COW, copiadas).
pub fn fork_share_range(cr3_origen: u64, cr3_destino: u64, lo: usize, hi: usize) -> (usize, usize) {
    if hi <= lo { return (0, 0); }
    let src = cr3_origen as usize;
    let mut compartidas = 0usize;
    let mut copiadas = 0usize;
    let mut vistas = 0usize;
    let mut v = lo & !(PAGE_SIZE - 1);
    inicio_lote_tlb();
    while v < hi {
        // SAFETY: `src` es la raíz de un espacio vivo (invariante del módulo, ver `read_entry`) y `pml4_index` da un índice < 512.
        let pml4e = unsafe { read_entry(src, pml4_index(v)) };
        if pml4e & PRESENT == 0 { v = ((v >> 39) + 1) << 39; continue; }
        // SAFETY: tabla de la entrada presente y no grande de arriba; índice < 512.
        let pdpte = unsafe { read_entry(entry_paddr(pml4e), pdpt_index(v)) };
        if pdpte & PRESENT == 0 || pdpte & HUGE_PAGE != 0 { v = ((v >> 30) + 1) << 30; continue; }
        // SAFETY: tabla de la entrada presente y no grande de arriba; índice < 512.
        let pde = unsafe { read_entry(entry_paddr(pdpte), pd_index(v)) };
        if pde & PRESENT == 0 || pde & HUGE_PAGE != 0 { v = ((v >> 21) + 1) << 21; continue; }
        let pt = entry_paddr(pde);
        let fin_tabla = ((((v >> 21) + 1) << 21)).min(hi);
        let mut pt_hijo: Option<usize> = None;
        while v < fin_tabla {
            let i = pt_index(v);
            // SAFETY: tabla de la entrada presente y no grande de arriba; `i` viene de `pt_index`.
            let pte = unsafe { read_entry(pt, i) };
            if pte & PRESENT != 0 && pte & USER != 0 {
                let paddr = (pte & PTE_ADDR_MASK) as usize;
                let flags = pte & PTE_FLAGS_MASK;
                // (entrada del hijo, marco del hijo a soltar si no hay tabla)
                let memfd = crate::mem::shared_pages::contiene(paddr);
                let (entrada, propio) = if memfd {
                    let _ = crate::mem::frames::retain(paddr);
                    (Some(pte), paddr)
                } else if flags & COMPARTIDA_FLAG != 0 && compartir_marco(paddr) {
                    (Some(pte), paddr)
                } else if flags & (WRITABLE | COW_FLAG) != 0 && compartir_marco(paddr) {
                    let nueva = (pte & !WRITABLE) | COW_FLAG;
                    if nueva != pte {
                        // SAFETY: entrada `i` de la tabla hoja `pt` del padre, en fork con el cerrojo grande; se
                        // invalida justo después (pierde la escritura).
                        unsafe { write_entry(pt, i, nueva); }
                        flush_tlb_page_en(cr3_origen, v);
                    }
                    compartidas += 1;
                    (Some(nueva), paddr)
                } else {
                    match asignar_marco_usuario() {
                        Some(m) => {
                            // SAFETY: `paddr` es el marco presente de la PTE leída arriba y `m` un marco recién
                            // asignado que nadie más ve; dos páginas de 4 KiB distintas.
                            unsafe { core::ptr::copy_nonoverlapping(phys_to_virt(paddr) as *const u8, m as *mut u8, PAGE_SIZE); }
                            // La copia es sólo del hijo: sin marca COW; escribible
                            // si la del padre lo era (o lo sería al romper su COW).
                            let mut f = flags & !(COW_FLAG | COW_READ_ONLY);
                            if flags & COW_FLAG != 0 && flags & COW_READ_ONLY == 0 { f |= WRITABLE; }
                            copiadas += 1;
                            (Some((virt_to_phys(m) as u64 & PTE_ADDR_MASK) | f), m)
                        }
                        None => (None, 0),
                    }
                };
                if let Some(e) = entrada {
                    if pt_hijo.is_none() { pt_hijo = private_leaf_table(cr3_destino, v, true); }
                    match pt_hijo {
                        // SAFETY: `t` es la tabla hoja privada del hijo para `v` e `i` = `pt_index(v)`; el hijo
                        // aún no corre (fork, con el cerrojo grande).
                        Some(t) => unsafe { write_entry(t, i, e); },
                        // Sin memoria para la tabla del hijo: se deshace la
                        // referencia que acababa de tomar (o su copia).
                        None if memfd => { let _ = crate::mem::frames::release(propio); }
                        None => liberar_marco_usuario(propio),
                    }
                }
                vistas += 1;
                if vistas & 0xFF == 0 {
                    fin_lote_tlb();
                    respirar();
                    inicio_lote_tlb();
                }
            }
            v += PAGE_SIZE;
        }
    }
    fin_lote_tlb();
    (compartidas, copiadas)
}

/// [T-035] `fork`: copia profunda de las páginas protegidas con marco de
/// `[lo, hi)`. Se copia el contenido en un marco nuevo en vez de compartirlo
/// con COW porque la página está prohibida: compartir el marco obligaría a
/// tratarla como COW en cuanto se restaure, y ese camino no está probado. El
/// padre conserva su marco y su protección; el hijo recibe una copia con la
/// misma protección. Devuelve cuántas copió.
pub fn copiar_protegidas(cr3_origen: u64, cr3_destino: u64, lo: usize, hi: usize) -> usize {
    if hi <= lo { return 0; }
    let mut pendientes: alloc::vec::Vec<(usize, usize, u64)> = alloc::vec::Vec::new();
    for_each_user_page(cr3_origen, lo, hi, &mut |v, p, f| {
        if es_protegida(f) { pendientes.push((v, p, f)); }
    });
    let mut copiadas = 0usize;
    for (i, (v, paddr, flags)) in pendientes.into_iter().enumerate() {
        if i & 63 == 63 { respirar(); }
        // [2.2.0] Página compartida oculta con PROT_NONE: el hijo hereda el MISMO marco.
        if flags & COMPARTIDA_FLAG != 0 && compartir_marco(paddr) {
            match private_leaf_table(cr3_destino, v, true) {
                Some(pt_p) => {
                    // SAFETY: tabla hoja privada del hijo para `v`, índice < 512; el hijo aún no corre.
                    unsafe { write_entry(pt_p, pt_index(v), (paddr as u64 & PTE_ADDR_MASK) | (flags & PTE_FLAGS_MASK)); }
                    copiadas += 1;
                }
                None => liberar_marco_usuario(paddr),
            }
            continue;
        }
        let marco = match asignar_marco_usuario() { Some(m) => m, None => break };
        // SAFETY: `paddr` es el marco de una página protegida del padre (vivo mientras dura el
        // fork) y `marco` uno recién asignado que nadie más ve; 4 KiB cada uno, distintos.
        unsafe {
            core::ptr::copy_nonoverlapping(phys_to_virt(paddr) as *const u8, marco as *mut u8, PAGE_SIZE);
        }
        let pte_nueva = (virt_to_phys(marco) as u64 & PTE_ADDR_MASK) | (flags & PTE_FLAGS_MASK);
        match private_leaf_table(cr3_destino, v, true) {
            Some(pt_p) => {
                // SAFETY: tabla hoja privada del hijo para `v`, índice < 512; el hijo aún no corre.
                unsafe { write_entry(pt_p, pt_index(v), pte_nueva); }
                copiadas += 1;
            }
            None => liberar_marco_usuario(marco),
        }
    }
    if copiadas > 0 && cr3_destino == read_cr3() { flush_tlb(); }
    copiadas
}

/// Compatibilidad: el #PF llama aquí con el bit de escritura del código de error.
pub fn handle_demand_fault(cr3: u64, vaddr: usize, escritura: bool) -> bool {
    materializar_perezosa(cr3, vaddr, escritura)
}

/// Resuelve un fallo de página por asignación diferida (Demand Paging)
/// [T-004] Crecimiento de la pila de usuario por fallo de página: si `vaddr`
/// cae en la pila extendida y no está mapeada, se asigna un marco a cero,
/// escribible, de usuario y NX. Devuelve false fuera del rango o sin memoria.
pub fn crecer_pila(cr3: u64, vaddr: usize) -> bool {
    let (lo, hi) = crate::process::pila_extendida();
    if vaddr < lo || vaddr >= hi { return false; }
    let aligned = page_align_down(vaddr);
    if let Some((_, f)) = translate(cr3, aligned) { if f & PRESENT != 0 { return false; } }
    let marco = match asignar_marco_usuario() { Some(p) => p, None => return false };
    // SAFETY: `marco` es un marco de usuario de 4 KiB recién asignado (alias del núcleo, escribible) que todavía no está en ninguna tabla: nadie más lo ve.
    unsafe { core::ptr::write_bytes(marco as *mut u8, 0, PAGE_SIZE); }
    if map_page(cr3, aligned, marco, PRESENT | WRITABLE | USER | NO_EXECUTE).is_err() { liberar_marco_usuario(marco); return false; }
    flush_tlb_page_en(cr3, aligned);
    true
}

// ── Gestor de Espacio de Intercambio (Swap Space) ───────────────────────────
pub const SWAP_SLOTS_MAX: usize = 1024; // 1024 páginas = 4 MB de swap

pub struct SwapManager {
    pub slots: [bool; SWAP_SLOTS_MAX],
    pub pages: alloc::collections::BTreeMap<u32, alloc::vec::Vec<u8>>,
}

impl SwapManager {
    pub const fn new() -> Self {
        Self {
            slots: [false; SWAP_SLOTS_MAX],
            pages: alloc::collections::BTreeMap::new(),
        }
    }

    pub fn alloc_slot(&mut self) -> Option<u32> {
        for (i, used) in self.slots.iter_mut().enumerate() {
            if !*used {
                *used = true;
                return Some(i as u32);
            }
        }
        None
    }

    pub fn free_slot(&mut self, slot: u32) {
        if (slot as usize) < SWAP_SLOTS_MAX {
            self.slots[slot as usize] = false;
            self.pages.remove(&slot);
        }
    }

    pub fn swap_out(&mut self, slot: u32, paddr: usize) -> bool {
        if (slot as usize) >= SWAP_SLOTS_MAX {
            return false;
        }
        let mut buf = alloc::vec::Vec::with_capacity(PAGE_SIZE);
        buf.resize(PAGE_SIZE, 0);
        // SAFETY: `paddr` es la traducción presente de una página alineada (`swap_page_out`):
        // 4 KiB de RAM accesibles por su alias; `buf` mide PAGE_SIZE y es otro objeto.
        unsafe {
            core::ptr::copy_nonoverlapping(phys_to_virt(paddr) as *const u8, buf.as_mut_ptr(), PAGE_SIZE);
        }
        self.pages.insert(slot, buf);
        SWAP_OUT_TOTAL.fetch_add(1, Ordering::Relaxed);
        true
    }

    pub fn swap_in(&mut self, slot: u32, paddr: usize) -> bool {
        if let Some(buf) = self.pages.get(&slot) {
            // SAFETY: `paddr` es una página de 4 KiB recién reservada (`swap_page_in`, con
            // `alloc_page_table`) que nadie más ve; `buf` mide PAGE_SIZE (`swap_out`).
            unsafe {
                core::ptr::copy_nonoverlapping(buf.as_ptr(), phys_to_virt(paddr) as *mut u8, PAGE_SIZE);
            }
            SWAP_IN_TOTAL.fetch_add(1, Ordering::Relaxed);
            true
        } else {
            false
        }
    }

    pub fn used_count(&self) -> usize {
        self.slots.iter().filter(|&&u| u).count()
    }
}

pub static SWAP_MANAGER: crate::arch::spinlock::Spinlock<SwapManager> =
    crate::arch::spinlock::Spinlock::new(SwapManager::new());

/// Desaloja una página de memoria física y la transfiere al espacio de intercambio (Swap Out)
pub fn swap_page_out(cr3: u64, vaddr: usize) -> Result<u32, &'static str> {
    let aligned = page_align_down(vaddr);
    let (paddr, _) = translate(cr3, aligned).ok_or("pagina no traducible")?;
    let mut sm = SWAP_MANAGER.lock();
    let slot = sm.alloc_slot().ok_or("swap lleno")?;
    if !sm.swap_out(slot, paddr) {
        sm.free_slot(slot);
        return Err("fallo al volcar en swap");
    }
    let swap_pte = ((slot as u64) << 12) | SWAP_FLAG | USER;
    let _ = map_page(cr3, aligned, 0, swap_pte);
    flush_tlb_page_en(cr3, aligned);
    Ok(slot)
}

/// Recupera una página desde el espacio de intercambio a la memoria física (Swap In)
pub fn swap_page_in(cr3: u64, vaddr: usize) -> Result<(), &'static str> {
    let aligned = page_align_down(vaddr);
    let (pte_val, flags) = translate(cr3, aligned).ok_or("pagina no traducible")?;
    if flags & SWAP_FLAG == 0 {
        return Err("pagina no en swap");
    }
    let slot = ((pte_val >> 12) & 0xFFFFF) as u32;
    let new_page = alloc_page_table().ok_or("sin memoria para swap-in")?;
    let mut sm = SWAP_MANAGER.lock();
    if !sm.swap_in(slot, new_page) {
        return Err("error leyendo de swap");
    }
    sm.free_slot(slot);
    let new_flags = PRESENT | WRITABLE | USER | ACCESSED | DIRTY;
    let _ = map_page(cr3, aligned, new_page, new_flags);
    flush_tlb_page_en(cr3, aligned);
    Ok(())
}

/// Devuelve métricas de memoria virtual avanzada: (cow_faults, cow_cloned, demand_faults, swap_in, swap_out, swap_used)
pub fn get_vm_advanced_stats() -> (u64, u64, u64, u64, u64, usize) {
    let cow_f = COW_FAULTS_TOTAL.load(Ordering::Relaxed);
    let cow_c = COW_PAGES_CLONED.load(Ordering::Relaxed);
    let dem_f = DEMAND_FAULTS_TOTAL.load(Ordering::Relaxed);
    let sw_in = SWAP_IN_TOTAL.load(Ordering::Relaxed);
    let sw_out = SWAP_OUT_TOTAL.load(Ordering::Relaxed);
    let sw_used = SWAP_MANAGER.lock().used_count();
    (cow_f, cow_c, dem_f, sw_in, sw_out, sw_used)
}

pub fn map_range(cr3: u64, vaddr_start: usize, paddr_start: usize, pages: usize, flags: u64) -> Result<(), &'static str> {
    for i in 0..pages {
        map_page(cr3, vaddr_start + i * PAGE_SIZE, paddr_start + i * PAGE_SIZE, flags)?;
    }
    Ok(())
}

pub fn map_page_user(cr3: u64, vaddr: usize, paddr: usize) -> Result<(), &'static str> {
    // [T1b.2] Pila, brk y mmap anónimo nacen NO ejecutables (W^X); PROT_EXEC se
    // concede después con `mprotect_range` (sys_mmap aplica `prot` real).
    map_page(cr3, vaddr, paddr, PRESENT | WRITABLE | USER | ACCESSED | DIRTY | nx_bit())
}

pub static KERNEL_CR3: AtomicU64 = AtomicU64::new(0);
static EXPECT_USER_FAULT: AtomicBool = AtomicBool::new(false);

/// [T-025 E3d] Espacio de direcciones de la CONSOLA del núcleo: una copia del
/// maestro creada una sola vez y nunca liberada. Cuando una CPU abandona el
/// contexto de un proceso que muere (vuelta al intérprete, bucle de espera de
/// salida, `kill_current_process`) no puede quedarse sobre las tablas del
/// muerto (otra CPU las libera y reutiliza → PML4 basura → triple fallo) ni
/// tampoco sobre el PML4 maestro directamente: `map_page`/`ensure_or_create`
/// clonan "la tabla heredada del maestro" al escribir y, si el CR3 activo ES
/// el maestro, lo mutan a sí mismo (el framebuffer dejó de estar mapeado →
/// #PF en `Framebuffer::present` tras `run java`).
pub static CR3_CONSOLA: AtomicU64 = AtomicU64::new(0);

pub fn cr3_consola() -> u64 {
    let v = CR3_CONSOLA.load(Ordering::SeqCst);
    if v != 0 { return v; }
    match new_address_space() {
        Some(nuevo) => {
            // Si otra CPU lo creó antes, se queda con el suyo (el nuestro se pierde:
            // una página, una sola vez; no merece un cerrojo).
            match CR3_CONSOLA.compare_exchange(0, nuevo, Ordering::SeqCst, Ordering::SeqCst) {
                Ok(_) => nuevo,
                Err(existente) => existente,
            }
        }
        None => KERNEL_CR3.load(Ordering::SeqCst),
    }
}

pub fn set_kernel_cr3(cr3: u64) {
    KERNEL_CR3.store(cr3, Ordering::SeqCst);
}

pub fn is_expecting_user_fault() -> bool {
    EXPECT_USER_FAULT.load(Ordering::SeqCst)
}

pub fn clear_expect_user_fault() {
    EXPECT_USER_FAULT.store(false, Ordering::SeqCst);
}

pub fn set_expect_user_fault(val: bool) {
    EXPECT_USER_FAULT.store(val, Ordering::SeqCst);
}

pub fn init() {
    let cr3 = read_cr3();
    set_kernel_cr3(cr3);
    serial::write_str("PAGING: ready\n");
}

pub fn new_address_space() -> Option<u64> {
    let master_cr3 = KERNEL_CR3.load(Ordering::SeqCst);
    let master_pml4_p = if master_cr3 != 0 { master_cr3 as usize } else { read_cr3() as usize };
    let new_pml4 = alloc_page_table()?;
    // SAFETY: `master_pml4_p` es la raíz del maestro y `new_pml4` una tabla a cero recién
    // reservada que nadie enlaza todavía; `i` < PAGE_ENTRIES.
    unsafe {
        for i in 0..PAGE_ENTRIES {
            let entry = read_entry(master_pml4_p, i);
            if entry & PRESENT != 0 {
                write_entry(new_pml4, i, entry);
            }
        }
    }
    Some(virt_to_phys(new_pml4) as u64)
}

pub(crate) fn is_dynamic_addr(paddr: usize) -> bool {
    // [Fase B.2] Acepta física o alias alto; compara siempre en física.
    let p = virt_to_phys(paddr);
    (p >= crate::mem::HEAP_PHYS_START && p < crate::mem::HEAP_PHYS_START + crate::mem::HEAP_SIZE)
        || crate::mem::marcos::es_marco(p) // [Fase B.4] marcos de usuario fuera del montículo
}

/// [FRENTE C] Devuelve un marco de usuario al asignador respetando el conteo
/// de referencias: si está rastreado (imagen ELF compartible por COW) sólo se
/// libera cuando era la última referencia; si no, se libera directamente.
pub fn liberar_marco_usuario(paddr: usize) {
    if let Some(decision) = crate::mem::shared_pages::liberar_mapping(paddr) {
        if let crate::mem::shared_pages::DecisionLiberacion::Liberar = decision {
            free_page(paddr);
        }
        return;
    }
    match crate::mem::frames::release(paddr) {
        Some(0) => free_page(paddr),
        Some(_) => {}
        None => free_page(paddr),
    }
}

/// [Fase B.4] Fin de la "ventana baja" de usuario: 0x200000–0x20000000, donde
/// un proceso puede pedir `MAP_FIXED` (antiguo montículo incluido) y donde
/// cargan los binarios no-PIE de distro. `fork`/`exit`/`execve` la recorren de
/// forma DISPERSA (por tablas, no página a página) con `for_each_user_page`.
pub const VENTANA_BAJA_FIN: usize = 0x2000_0000;

/// Recorre las páginas de USUARIO presentes en `[lo, hi)` saltando tablas
/// enteras no presentes o del núcleo (identidad plana: PDE gigante sin USER).
/// `f(vaddr, paddr, flags)`. No modifica nada.
pub fn for_each_user_page(cr3: u64, lo: usize, hi: usize, f: &mut dyn FnMut(usize, usize, u64)) {
    if cr3 == 0 || hi <= lo { return; }
    let cr3_p = cr3 as usize;
    let mut v = lo & !(PAGE_SIZE - 1);
    while v < hi {
        // SAFETY: `cr3` es la raíz de un espacio vivo (invariante del módulo, ver `read_entry`) y `pml4_index` da un índice < 512.
        let pml4e = unsafe { read_entry(cr3_p, pml4_index(v)) };
        if pml4e & PRESENT == 0 || pml4e & USER == 0 {
            v = ((v >> 39) + 1) << 39; continue;
        }
        let pdpt_p = entry_paddr(pml4e);
        // SAFETY: tabla de la entrada presente y no grande de arriba; índice < 512.
        let pdpte = unsafe { read_entry(pdpt_p, pdpt_index(v)) };
        if pdpte & PRESENT == 0 || pdpte & HUGE_PAGE != 0 || pdpte & USER == 0 {
            v = ((v >> 30) + 1) << 30; continue;
        }
        let pd_p = entry_paddr(pdpte);
        // SAFETY: tabla de la entrada presente y no grande de arriba; índice < 512.
        let pde = unsafe { read_entry(pd_p, pd_index(v)) };
        if pde & PRESENT == 0 || pde & HUGE_PAGE != 0 || pde & USER == 0 {
            v = ((v >> 21) + 1) << 21; continue;
        }
        let pt_p = entry_paddr(pde);
        // SAFETY: tabla de la entrada presente y no grande de arriba; índice < 512.
        let pte = unsafe { read_entry(pt_p, pt_index(v)) };
        // [T-035] Una página protegida con marco no está presente pero SÍ es del
        // proceso: si este recorrido la ignorara, su marco no se liberaría
        // (fuga) y `fork` no la heredaría.
        if (pte & PRESENT != 0 && pte & USER != 0) || es_protegida(pte) {
            f(v, entry_paddr(pte), pte & PTE_FLAGS_MASK);
        }
        v += PAGE_SIZE;
    }
}

/// [2.2.0] Primera dirección `>= v` (y `< hi`) cuya tabla de último nivel
/// existe en `cr3`; `hi` si no hay ninguna. Para recorridos página a página
/// que deben saltar los huecos (fork sobre la zona de mmap).
pub fn siguiente_con_tabla(cr3: u64, mut v: usize, hi: usize) -> usize {
    let cr3_p = cr3 as usize;
    while v < hi {
        // SAFETY: `cr3` es la raíz de un espacio vivo (invariante del módulo, ver `read_entry`) y `pml4_index` da un índice < 512.
        let pml4e = unsafe { read_entry(cr3_p, pml4_index(v)) };
        if pml4e & PRESENT == 0 { v = ((v >> 39) + 1) << 39; continue; }
        // SAFETY: tabla de la entrada presente y no grande de arriba; índice < 512.
        let pdpte = unsafe { read_entry(entry_paddr(pml4e), pdpt_index(v)) };
        if pdpte & PRESENT == 0 { v = ((v >> 30) + 1) << 30; continue; }
        if pdpte & HUGE_PAGE != 0 { return v; }
        // SAFETY: tabla de la entrada presente y no grande de arriba; índice < 512.
        let pde = unsafe { read_entry(entry_paddr(pdpte), pd_index(v)) };
        if pde & PRESENT == 0 { v = ((v >> 21) + 1) << 21; continue; }
        return v;
    }
    hi
}

/// [2.2.0] Páginas de usuario presentes en la mitad baja de `cr3`, con el mismo
/// criterio que `for_each_user_page` sobre todo el espacio + `PRESENT`, pero
/// con un bucle por tabla en vez de una llamada por página: lo usan munmap
/// (antes de bajar el RSS), execve, getrusage y la salida.
pub fn contar_paginas_usuario_presentes(cr3: u64) -> u64 {
    if cr3 == 0 { return 0; }
    let mut n = 0u64;
    let cr3_p = cr3 as usize;
    for i in 0..PAGE_ENTRIES / 2 {
        // SAFETY: `cr3` es la raíz de un espacio vivo (invariante del módulo) e `i` < 256.
        let pml4e = unsafe { read_entry(cr3_p, i) };
        if pml4e & PRESENT == 0 || pml4e & USER == 0 { continue; }
        let pdpt_p = entry_paddr(pml4e);
        for j in 0..PAGE_ENTRIES {
            // SAFETY: tabla de la entrada presente y no grande de arriba; `j` < PAGE_ENTRIES.
            let pdpte = unsafe { read_entry(pdpt_p, j) };
            if pdpte & PRESENT == 0 || pdpte & HUGE_PAGE != 0 || pdpte & USER == 0 { continue; }
            let pd_p = entry_paddr(pdpte);
            for k in 0..PAGE_ENTRIES {
                // SAFETY: tabla de la entrada presente y no grande de arriba; `k` < PAGE_ENTRIES.
                let pde = unsafe { read_entry(pd_p, k) };
                if pde & PRESENT == 0 || pde & HUGE_PAGE != 0 || pde & USER == 0 { continue; }
                // [T-224] Entrada a entrada con `read_entry` (volátil), no con un `&[u64]` de la
                // tabla: un fallo sin el cerrojo grande puede escribir en ella a la vez.
                let pt_p = entry_paddr(pde);
                n += (0..PAGE_ENTRIES)
                    // SAFETY: tabla de la entrada presente y no grande de arriba; `e` < PAGE_ENTRIES.
                    .filter(|&e| unsafe { read_entry(pt_p, e) } & (PRESENT | USER) == (PRESENT | USER))
                    .count() as u64;
            }
        }
    }
    n
}

/// [2.2.0] Libera las tablas de último nivel que han quedado vacías en
/// `[lo, hi)` (munmap). Antes no se liberaban nunca: como cada mmap estrena
/// direcciones (`mmap_base` sólo crece), un proceso que hace mmap/munmap
/// acumulaba una tabla vacía por cada 2 MiB que había usado alguna vez, y cada
/// recorrido del espacio (el RSS de cada munmap de 1 MiB o más, fork, la
/// salida) las leía enteras: el munmap de una página pasaba de ~5 000 a ~32 000
/// ciclos (TCG) en unos segundos de mmap/munmap de 1 MiB. Sólo tablas privadas
/// (no las heredadas del maestro). La entrada del directorio se borra, se
/// invalida la TLB (local y, si el espacio está cargado en otra CPU, con
/// shootdown) y después se libera; si el shootdown no tiene acuse, la tabla no
/// se reutiliza (se pierde una página antes que arriesgar una traducción vieja).
pub fn liberar_tablas_vacias(cr3: u64, lo: usize, hi: usize) -> usize {
    let mut vacias: [usize; 64] = [0; 64];
    let n = quitar_tablas_vacias(cr3, lo, hi, &mut vacias);
    if n == 0 { return 0; }
    if cr3 == read_cr3() { flush_tlb(); }
    if crate::arch::smp::planificacion_smp_activa() && crate::arch::percpu::cr3_en_otra_cpu(cr3)
        && !crate::arch::smp::tlb_shootdown()
    {
        TABLAS_VACIAS_RETENIDAS.fetch_add(n as u64, Ordering::Relaxed);
        return 0;
    }
    for &t in &vacias[..n] { free_page(t); }
    TABLAS_VACIAS_LIBERADAS.fetch_add(n as u64, Ordering::Relaxed);
    n
}

/// [2.2.0] Quita del directorio las tablas de último nivel vacías de `[lo, hi)`
/// (con el cerrojo de PTE) y las deja en `vacias`, SIN invalidar ni liberar:
/// quien llama invalida la TLB (local y shootdown) y después las libera.
fn quitar_tablas_vacias(cr3: u64, lo: usize, hi: usize, vacias: &mut [usize; 64]) -> usize {
    if cr3 == 0 || hi <= lo { return 0; }
    let cr3_p = cr3 as usize;
    let master_root = master_pml4();
    let mut n = 0usize;
    let mut v = lo & !(0x20_0000 - 1);
    while v < hi && n < vacias.len() {
        // SAFETY: `cr3` es la raíz de un espacio vivo (invariante del módulo, ver `read_entry`) y `pml4_index` da un índice < 512.
        let pml4e = unsafe { read_entry(cr3_p, pml4_index(v)) };
        let pdpt_p = entry_paddr(pml4e);
        if pml4e & PRESENT == 0 || master_subtable(Some(master_root), pml4_index(v)) == Some(pdpt_p) {
            v = ((v >> 39) + 1) << 39; continue;
        }
        let m1 = master_subtable(Some(master_root), pml4_index(v));
        // SAFETY: tabla de la entrada presente (comprobado arriba) de arriba; índice < 512.
        let pdpte = unsafe { read_entry(pdpt_p, pdpt_index(v)) };
        let pd_p = entry_paddr(pdpte);
        if pdpte & PRESENT == 0 || pdpte & HUGE_PAGE != 0 || master_subtable(m1, pdpt_index(v)) == Some(pd_p) {
            v = ((v >> 30) + 1) << 30; continue;
        }
        let m2 = master_subtable(m1, pdpt_index(v));
        // SAFETY: tabla de la entrada presente y no grande (comprobado arriba) de arriba; índice < 512.
        let pde = unsafe { read_entry(pd_p, pd_index(v)) };
        let pt_p = entry_paddr(pde);
        if pde & PRESENT != 0 && pde & HUGE_PAGE == 0 && is_dynamic_addr(pt_p)
            && master_subtable(m2, pd_index(v)) != Some(pt_p)
        {
            // [2.2.0] Con el cerrojo de PTE: un hilo que resuelve un fallo
            // anónimo sin el cerrojo grande comprueba su entrada y escribe con
            // él tomado; así no escribe en una tabla que ya se está soltando
            // (o ve la entrada del directorio borrada y va por el camino lento).
            // [T-224] La tabla se lee DESPUÉS de tomarlo y entrada a entrada.
            let _g = cerrojo_pte(cr3);
            // SAFETY: `pt_p` es la tabla hoja presente, no grande y privada de `v`; `e` < PAGE_ENTRIES.
            if (0..PAGE_ENTRIES).all(|e| unsafe { read_entry(pt_p, e) } == 0) {
                // SAFETY: directorio de la ruta de `v`, índice < 512, con el cerrojo de PTE; quien llama
                // invalida la TLB antes de liberar la tabla (`liberar_tablas_vacias`).
                unsafe { write_entry(pd_p, pd_index(v), 0); }
                vacias[n] = pt_p;
                n += 1;
            }
        }
        v += 0x20_0000;
    }
    n
}

/// [2.2.0] Para munmap: quita las tablas vacías de `[lo, hi)` dentro del lote
/// de TLB en curso (el shootdown de `fin_lote_tlb` cubre también estas
/// entradas de directorio: la IPI recarga CR3, lo que vacía también la caché
/// de estructuras de paginación). Hay que liberarlas con
/// `liberar_tablas_retiradas` DESPUÉS de `fin_lote_tlb`.
pub fn retirar_tablas_vacias_en_lote(cr3: u64, lo: usize, hi: usize, vacias: &mut [usize; 64]) -> usize {
    let n = quitar_tablas_vacias(cr3, lo, hi, vacias);
    if n == 0 { return 0; }
    if cr3 == read_cr3() { flush_tlb_local(); }
    if crate::arch::smp::planificacion_smp_activa() && crate::arch::percpu::cr3_en_otra_cpu(cr3) {
        let i = crate::arch::percpu::indice_actual().min(crate::arch::percpu::MAX_CPUS - 1);
        if LOTE_TLB[i].load(Ordering::SeqCst) != 0 {
            LOTE_TLB_PENDIENTE[i].store(1, Ordering::SeqCst);
        } else if !crate::arch::smp::tlb_shootdown() {
            panic!("TLB shootdown de tablas vacias sin acuse; tablas retenidas");
        }
    }
    n
}

/// [2.2.0] Libera las tablas que dejó `retirar_tablas_vacias_en_lote`.
pub fn liberar_tablas_retiradas(tablas: &[usize]) {
    for &t in tablas { free_page(t); }
    TABLAS_VACIAS_LIBERADAS.fetch_add(tablas.len() as u64, Ordering::Relaxed);
}

/// [2.2.0] Tablas de último nivel liberadas por munmap al quedar vacías, y
/// las que se quedaron sin liberar por un shootdown sin acuse (/proc/smp).
pub static TABLAS_VACIAS_LIBERADAS: AtomicU64 = AtomicU64::new(0);
pub static TABLAS_VACIAS_RETENIDAS: AtomicU64 = AtomicU64::new(0);

/// [Fase B.4] Libera los marcos de usuario de `[lo, hi)` por recorrido disperso
/// (mapeos `MAP_FIXED` fuera de brk/mmap). Mismo criterio que
/// `free_user_heap_pages`: sólo marcos dinámicos, respetando el conteo COW.
pub fn free_user_pages_dispersos(cr3: u64, lo: usize, hi: usize) {
    let cpu = crate::arch::percpu::indice_actual().min(crate::arch::percpu::MAX_CPUS - 1);
    assert!(LOTE_TLB[cpu].load(Ordering::SeqCst) == 0,
        "limpieza de rangos dentro de lote TLB; reclamacion detenida");
    let mut lista: alloc::vec::Vec<(usize, usize)> = alloc::vec::Vec::new();
    for_each_user_page(cr3, lo, hi, &mut |v, p, _| {
        if is_dynamic_addr(p) { lista.push((v, p)); }
    });
    for (i, (v, p)) in lista.into_iter().enumerate() {
        // No devolver el marco hasta quitar la traducción y recibir el acuse.
        if unmap_page(cr3, v).is_ok() { liberar_marco_usuario(p); }
        if i % 256 == 255 { respirar(); }
    }
}

/// [85ª, defecto 20] Punto de respiro: si esta CPU tiene IF=0 (toda syscall
/// entra así por FMASK), deja pasar las interrupciones pendientes un instante
/// y vuelve a cerrarlas. En un bucle largo del núcleo (liberar cientos de
/// miles de páginas al morir la JVM) el BSP pasaba hasta 884 ms sin atender
/// el PIT: `irq0_perdidos` en `/proc/smp` lo delataba. Con IF=1 no hace nada.
/// [T-026] Diagnóstico (/proc/smp): respiros que abrieron IF, los saltados por
/// una sección irqsave, y el peor tramo con IF=0 que ALCANZÓ un respiro
/// (microsegundos desde el último tick del PIT) con el fichero:línea del sitio.
pub static RESPIROS_ABIERTOS: core::sync::atomic::AtomicU64 = core::sync::atomic::AtomicU64::new(0);
pub static RESPIROS_SALTADOS: core::sync::atomic::AtomicU64 = core::sync::atomic::AtomicU64::new(0);
pub static RESPIRO_ULTIMO_TSC: core::sync::atomic::AtomicU64 = core::sync::atomic::AtomicU64::new(0);
pub static RESPIRO_PEOR_INTERVALO_US: core::sync::atomic::AtomicU64 = core::sync::atomic::AtomicU64::new(0);
pub static RESPIRO_PEOR_US: core::sync::atomic::AtomicU64 = core::sync::atomic::AtomicU64::new(0);
pub static RESPIRO_PEOR_LINEA: core::sync::atomic::AtomicU64 = core::sync::atomic::AtomicU64::new(0);
/// [T-224] Sitio (`Location` de `respirar`) del peor tramo. Un solo atómico: antes eran
/// el puntero y la longitud del nombre del fichero en dos, y quien leía a la vez que
/// otro escribía podía juntar el puntero de un sitio con la longitud de otro.
static WORST_BREATH_LOCATION: core::sync::atomic::AtomicPtr<core::panic::Location<'static>> =
    core::sync::atomic::AtomicPtr::new(core::ptr::null_mut());

#[inline]
#[track_caller]
pub fn respirar() {
    use core::sync::atomic::Ordering as O;
    let rf: u64;
    // SAFETY: lee RFLAGS por la pila (push y pop equilibrados); no toca memoria del programa.
    unsafe { core::arch::asm!("pushfq; pop {}", out(reg) rf, options(nomem)); }
    if rf & (1 << 9) != 0 { return; }
    if crate::arch::spinlock::en_seccion_irqsave() { RESPIROS_SALTADOS.fetch_add(1, O::Relaxed); return; }
    // Sólo el BSP recibe el PIT: el tramo se mide frente a su último tick.
    if crate::arch::percpu::indice_actual() == 0 {
        let hz = crate::time::pit::TSC_HZ.load(O::Relaxed);
        let antes = crate::time::pit::TSC_ULTIMO_TICK.load(O::Relaxed);
        let ahora = crate::time::pit::read_tsc_now();
        // Intervalo entre dos respiros consecutivos del BSP (¿es lento el trabajo
        // entre respiros, o el respiro no deja entrar la IRQ?).
        let previo = RESPIRO_ULTIMO_TSC.swap(ahora, O::Relaxed);
        if hz > 0 && antes != 0 {
            let us = ahora.wrapping_sub(antes) / (hz / 1_000_000).max(1);
            if us > RESPIRO_PEOR_US.load(O::Relaxed) {
                RESPIRO_PEOR_US.store(us, O::Relaxed);
                // Intervalo desde el respiro anterior EN ese peor tramo.
                let iu = if previo != 0 { ahora.wrapping_sub(previo) / (hz / 1_000_000).max(1) } else { 0 };
                RESPIRO_PEOR_INTERVALO_US.store(iu, O::Relaxed);
                let l = core::panic::Location::caller();
                RESPIRO_PEOR_LINEA.store(l.line() as u64, O::Relaxed);
                WORST_BREATH_LOCATION.store(l as *const _ as *mut _, O::Relaxed);
            }
        }
    }
    RESPIROS_ABIERTOS.fetch_add(1, O::Relaxed);
    // SAFETY: se llega con IF=0 y fuera de toda sección irqsave (comprobado arriba): abrir
    // las interrupciones un instante y cerrarlas de nuevo deja el mismo estado.
    unsafe { core::arch::asm!("sti; nop; nop; nop; cli", options(nomem, nostack)); }
}

/// Nombre corto (sin ruta) del fichero del peor respiro, para /proc/smp.
pub fn respiro_peor_fichero() -> &'static str {
    use core::sync::atomic::Ordering as O;
    let p = WORST_BREATH_LOCATION.load(O::Relaxed);
    if p.is_null() { return "-"; }
    // SAFETY: `WORST_BREATH_LOCATION` solo guarda punteros sacados de un
    // `&'static Location<'static>` (`Location::caller()` en `respirar`).
    let s = unsafe { &*p }.file();
    s.rsplit('/').next().unwrap_or(s)
}

pub fn free_user_heap_pages(cr3: u64, start: usize, end: usize) {
    let cpu = crate::arch::percpu::indice_actual().min(crate::arch::percpu::MAX_CPUS - 1);
    assert!(LOTE_TLB[cpu].load(Ordering::SeqCst) == 0,
        "limpieza de rangos dentro de lote TLB; reclamacion detenida");
    if cr3 == 0 || start >= end { return; }
    let v0 = start & !(PAGE_SIZE - 1);
    let end_aligned = match end.checked_add(PAGE_SIZE - 1) {
        Some(e) => e & !(PAGE_SIZE - 1),
        None => return,
    };
    // [85ª, defecto 20] Recorrido DISPERSO (salta tablas no presentes) en vez de
    // `translate` página a página: el rango mmap de la JVM (cientos de MB, en
    // su mayoría huecos) costaba 884 ms con IF=0. `unmap_page` sólo toca la PTE
    // ya visitada, así que es seguro hacerlo dentro del recorrido. Cada 256
    // páginas liberadas se deja respirar a las interrupciones.
    let mut liberadas: usize = 0;
    for_each_user_page(cr3, v0, end_aligned, &mut |v, paddr, _flags| {
        if is_dynamic_addr(paddr) && unmap_page(cr3, v).is_ok() {
            // `unmap_page` completa el shootdown (o se detiene si falta acuse)
            // antes de que el marco vuelva al asignador.
            liberar_marco_usuario(paddr);
            liberadas += 1;
            if liberadas % 256 == 0 { respirar(); }
        }
    });
}

pub fn free_address_space(cr3: u64) {
    let cr3_p = cr3 as usize;
    if !is_dynamic_addr(cr3_p) { return; }
    // Contrato: espacio retirado del scheduler por el caller. No liberar una
    // raíz activa; el flush final del CR3 local no protege este espacio.
    assert!(cr3 != read_cr3() && !crate::arch::percpu::cr3_en_otra_cpu(cr3),
        "free_address_space: CR3 activo; reclamacion detenida");
    crate::mem::vmas::olvidar(cr3); // [T-014b]
    // [FIX-ALIAS] Las tablas heredadas del maestro NO se liberan: siguen siendo
    // las del núcleo (y las comparten todos los procesos). Sólo se devuelven al
    // asignador las tablas privadas de este espacio de direcciones.
    let master_root = master_pml4();

    for i in 0..PAGE_ENTRIES {
        // SAFETY: `cr3` es una raíz retirada del planificador pero aún viva (la afirmación de
        // arriba) e `i` < PAGE_ENTRIES.
        let entry = unsafe { read_entry(cr3_p, i) };
        if entry & PRESENT == 0 { continue; }
        let pdpt_p = entry_paddr(entry);
        if !is_dynamic_addr(pdpt_p) { continue; }
        let m1 = master_subtable(Some(master_root), i);
        for j in 0..PAGE_ENTRIES {
            // SAFETY: tabla de la entrada presente de arriba; `j` < PAGE_ENTRIES.
            let pdpte = unsafe { read_entry(pdpt_p, j) };
            if pdpte & PRESENT == 0 { continue; }
            if pdpte & HUGE_PAGE != 0 { continue; }
            let pd_p = entry_paddr(pdpte);
            if !is_dynamic_addr(pd_p) { continue; }
            let m2 = master_subtable(m1, j);
            for k in 0..PAGE_ENTRIES {
                // SAFETY: tabla de la entrada presente y no grande de arriba; `k` < PAGE_ENTRIES.
                let pde = unsafe { read_entry(pd_p, k) };
                if pde & PRESENT == 0 { continue; }
                if pde & HUGE_PAGE != 0 { continue; }
                let pt_p = entry_paddr(pde);
                if is_dynamic_addr(pt_p) && master_subtable(m2, k) != Some(pt_p) {
                    // [FRENTE C] Antes de soltar la tabla, este espacio de
                    // direcciones devuelve su referencia a cada marco de imagen
                    // que mapeaba; el marco se libera sólo si era el último
                    // dueño. Los marcos no rastreados (pila de usuario, montículo
                    // ya liberado por `free_user_heap_pages`) no se tocan.
                    for e in 0..PAGE_ENTRIES {
                        // SAFETY: tabla de la entrada presente y no grande de arriba; `e` < PAGE_ENTRIES.
                        let pte = unsafe { read_entry(pt_p, e) };
                        // [T-035] También las protegidas con marco devuelven su
                        // referencia al morir el espacio de direcciones.
                        if (pte & PRESENT == 0 || pte & USER == 0) && !es_protegida(pte) { continue; }
                        let frame = entry_paddr(pte);
                        if let Some(0) = crate::mem::frames::release(frame) {
                            free_page(frame);
                        }
                    }
                    free_page(pt_p);
                }
            }
            if m2 != Some(pd_p) {
                free_page(pd_p);
            }
        }
        if master_subtable(Some(master_root), i) != Some(pdpt_p) {
            free_page(pdpt_p);
        }
    }
    free_page(cr3_p);
    flush_tlb();
}

pub fn dump_page_tables(cr3: u64) {
    let cr3_p = cr3 as usize;
    serial::write_str("=== Page Table Dump ===\n");
    serial::write_str("CR3=");
    serial::write_hex(cr3_p);
    serial::write_str("\n");

    for i in 0..PAGE_ENTRIES {
        // SAFETY: `cr3` es la raíz de un espacio vivo (invariante del módulo) e `i` < PAGE_ENTRIES.
        let pml4e = unsafe { read_entry(cr3_p, i) };
        if pml4e & PRESENT == 0 { continue; }
        let pdpt_p = entry_paddr(pml4e);
        serial::write_str("  PML4[");
        serial::write_usize(i);
        serial::write_str("] -> ");
        serial::write_hex(pdpt_p);
        serial::write_str("\n");

        for j in 0..PAGE_ENTRIES {
            // SAFETY: tabla de la entrada presente de arriba; `j` < PAGE_ENTRIES.
            let pdpte = unsafe { read_entry(pdpt_p, j) };
            if pdpte & PRESENT == 0 { continue; }
            if pdpte & HUGE_PAGE != 0 {
                serial::write_str("    PDPT[");
                serial::write_usize(j);
                serial::write_str("] 1G page paddr=");
                serial::write_hex(entry_paddr(pdpte));
                serial::write_str("\n");
                continue;
            }
            let pd_p = entry_paddr(pdpte);
            serial::write_str("    PDPT[");
            serial::write_usize(j);
            serial::write_str("] -> ");
            serial::write_hex(pd_p);
            serial::write_str("\n");

            for k in 0..PAGE_ENTRIES {
                // SAFETY: tabla de la entrada presente y no grande de arriba; `k` < PAGE_ENTRIES.
                let pde = unsafe { read_entry(pd_p, k) };
                if pde & PRESENT == 0 { continue; }
                if pde & HUGE_PAGE != 0 {
                    serial::write_str("      PD[");
                    serial::write_usize(k);
                    serial::write_str("] 2M page paddr=");
                    serial::write_hex(entry_paddr(pde));
                    serial::write_str(" flags=");
                    serial::write_hex(pde as usize);
                    serial::write_str("\n");
                    continue;
                }
                serial::write_str("      PD[");
                serial::write_usize(k);
                serial::write_str("] -> PT\n");
            }
        }
    }
    serial::write_str("=== End Dump ===\n");
}

pub fn probe_readable(vaddr: usize, count: usize) -> bool {
    is_user_range_safe(vaddr, count)
}

pub fn is_user_range_safe(vaddr: usize, count: usize) -> bool {
    if count == 0 { return true; }
    let end = match vaddr.checked_add(count) {
        Some(e) => e,
        None => return false,
    };
    if vaddr < 0x1000 || end > crate::process::USER_STACK_TOP {
        return false;
    }

    let cr3 = read_cr3();
    let start_page = vaddr & !(PAGE_SIZE - 1);
    let end_page = (end - 1) & !(PAGE_SIZE - 1);

    let mut page = start_page;
    loop {
        match translate(cr3, page) {
            Some((_, flags)) => {
                if flags & PRESENT == 0 || flags & USER == 0 {
                    return false;
                }
            }
            // [b191] Reserva perezosa: el núcleo la materializa en nombre del usuario
            None => if !materializar_perezosa(cr3, page, false) { return false; },
        }
        if page == end_page {
            break;
        }
        page += PAGE_SIZE;
    }
    true
}

/// Igual que [`is_user_range_writable`], pero materializando las páginas que
/// falten en vez de rechazar el rango.
///
/// [HITO2] Para entregar una señal hay que escribir un marco justo debajo del
/// puntero de pila del usuario, y esa zona puede no estar mapeada todavía (el
/// proceso no la ha tocado: es lo normal si la interrupción llega mientras
/// empuja un marco pequeño). Linux mapea la pila bajo demanda también ahí; si se
/// devuelve EFAULT, el proceso muere con la señal por defecto —el `code=145` de
/// `cmake`—. `materializar_perezosa` ya se niega fuera de la zona de pila, así
/// que esto no permite escribir en memoria arbitraria.
pub fn preparar_rango_de_pila(vaddr: usize, count: usize) -> bool {
    if count == 0 { return true; }
    let end = match vaddr.checked_add(count) {
        Some(e) => e,
        None => return false,
    };
    if vaddr < 0x1000 || end > crate::process::USER_STACK_TOP {
        return false;
    }
    let cr3 = read_cr3();
    let start_page = vaddr & !(PAGE_SIZE - 1);
    let end_page = (end - 1) & !(PAGE_SIZE - 1);
    let mut page = start_page;
    loop {
        match translate(cr3, page) {
            Some((_, flags)) => {
                if flags & PRESENT == 0 || flags & USER == 0 || flags & WRITABLE == 0 {
                    return false;
                }
            }
            // [HITO2] Hueco bajo la pila: se extiende con la misma ruta que el
            // #PF (`crecer_pila`, que valida el límite de 8 MiB y la distancia).
            // Sin esto, un manejador de señal que toca mucha pila —`alloca`,
            // `pthread_join` de glibc— quedaba sin marco y el proceso moría con
            // la señal por defecto (`code=145` de CMake).
            None => if !materializar_perezosa(cr3, page, true)
                       && !crecer_pila(cr3, page) { return false; },
        }
        if page == end_page {
            break;
        }
        page += PAGE_SIZE;
    }
    true
}

/// [2.2.0] Como `is_user_range_writable` pero sin tocar nada: true sólo si
/// todas las páginas ya están presentes, son de usuario y escribibles (no COW).
/// Para los intentos sin el cerrojo grande (IF=0): sin fallos de página con el
/// cerrojo del VFS tomado. Proceso sin hilos: nadie más cambia sus tablas.
pub fn rango_usuario_escribible_ya(vaddr: usize, count: usize) -> bool {
    if count == 0 { return true; }
    let end = match vaddr.checked_add(count) { Some(e) => e, None => return false };
    if vaddr < 0x1000 || end > crate::process::USER_STACK_TOP { return false; }
    let cr3 = read_cr3();
    let mut page = vaddr & !(PAGE_SIZE - 1);
    let end_page = (end - 1) & !(PAGE_SIZE - 1);
    loop {
        match translate(cr3, page) {
            Some((_, f)) if f & PRESENT != 0 && f & USER != 0 && f & WRITABLE != 0 && f & COW_FLAG == 0 => {}
            _ => return false,
        }
        if page == end_page { return true; }
        page += PAGE_SIZE;
    }
}

pub fn is_user_range_writable(vaddr: usize, count: usize) -> bool {
    if count == 0 { return true; }
    let end = match vaddr.checked_add(count) {
        Some(e) => e,
        None => return false,
    };
    if vaddr < 0x1000 || end > crate::process::USER_STACK_TOP {
        return false;
    }

    let cr3 = read_cr3();
    let start_page = vaddr & !(PAGE_SIZE - 1);
    let end_page = (end - 1) & !(PAGE_SIZE - 1);

    let mut page = start_page;
    loop {
        match translate(cr3, page) {
            Some((_, flags)) => {
                if flags & PRESENT == 0 || flags & USER == 0 {
                    return false;
                }
                if flags & COW_FLAG != 0 {
                    // [T-044] Una página COW es escribible de verdad: quien
                    // escriba (marco de señal, copy_to_user de un read/recv…)
                    // rompe la copia, igual que el #PF de usuario. Antes se
                    // rechazaba como sólo lectura y todo read/recv del hijo de
                    // un fork acababa en -EFAULT.
                    if !handle_cow_fault(cr3, page) { return false; }
                } else if flags & WRITABLE == 0 {
                    return false;
                }
            }
            None => if !materializar_perezosa(cr3, page, true) { return false; },
        }
        if page == end_page {
            break;
        }
        page += PAGE_SIZE;
    }
    true
}

// ─────────────────────────────────────────────────────────────────────────────
//  Acceso a memoria de OTRO espacio de direcciones (depurador de Ring 3)
// ─────────────────────────────────────────────────────────────────────────────
//
// El kernel accede al marco físico a través de su alias identidad, de modo que
// puede leer y escribir la memoria de un proceso ajeno sin cambiar CR3 y sin
// respetar el bit de sólo lectura del PTE de usuario. Es exactamente la
// semántica que necesita un depurador (equivalente a `FOLL_FORCE` en Linux) y
// permite parchear la página de código de un proceso ajeno para instalar un
// punto de parada `INT3`.

fn remote_range_ok(vaddr: usize, count: usize) -> bool {
    match vaddr.checked_add(count) {
        Some(end) => vaddr >= 0x1000 && end <= crate::process::USER_STACK_TOP,
        None => false,
    }
}

/// Lee `out.len()` bytes del espacio de direcciones `cr3` a partir de `vaddr`.
pub fn read_remote(cr3: u64, vaddr: usize, out: &mut [u8]) -> bool {
    let n = out.len();
    if !remote_range_ok(vaddr, n) { return false; }
    let mut done = 0usize;
    while done < n {
        let va = vaddr + done;
        let (paddr, flags) = match translate(cr3, va) {
            Some(v) => v,
            None => return false,
        };
        if flags & PRESENT == 0 || flags & USER == 0 { return false; }
        let chunk = (PAGE_SIZE - (va & (PAGE_SIZE - 1))).min(n - done);
        // SAFETY: `paddr` es la traducción presente y de usuario de `va` en `cr3`; `chunk` no pasa
        // del final de esa página ni de `out` (`done + chunk <= n`).
        unsafe {
            core::ptr::copy_nonoverlapping(phys_to_virt(paddr) as *const u8, out.as_mut_ptr().add(done), chunk);
        }
        done += chunk;
    }
    true
}

/// Escritura equivalente a `put_user`, a diferencia de `write_remote` que es
/// para ptrace y fuerza la escritura incluso sobre páginas de sólo lectura.
/// El llamador debe mantener estable el espacio de direcciones; para el hijo de
/// clone se usa ANTES de publicarlo al planificador. Materializa reservas de
/// escritura y rompe COW antes de tocar el marco, nunca el del otro proceso.
pub fn write_remote_user(cr3: u64, vaddr: usize, data: &[u8]) -> bool {
    if !remote_range_ok(vaddr, data.len()) { return false; }
    let mut done = 0usize;
    while done < data.len() {
        let va = vaddr + done;
        if translate(cr3, va).is_none() && !materializar_perezosa(cr3, va, true) {
            return false;
        }
        let (_, flags) = match translate(cr3, va) {
            Some(p) => p,
            None => return false,
        };
        if flags & (PRESENT | USER) != (PRESENT | USER) { return false; }
        if flags & WRITABLE == 0 {
            if flags & COW_FLAG == 0 || !handle_cow_fault(cr3, va) { return false; }
        }
        let (paddr, flags) = match translate(cr3, va) {
            Some(p) => p,
            None => return false,
        };
        if flags & (PRESENT | USER | WRITABLE) != (PRESENT | USER | WRITABLE) {
            return false;
        }
        let chunk = (PAGE_SIZE - (va & (PAGE_SIZE - 1))).min(data.len() - done);
        // SAFETY: `paddr` es la traducción presente, de usuario y escribible de `va` (con el COW
        // roto arriba si hacía falta: el marco no es de otro espacio); `chunk` no pasa del final de la
        // página ni de `data`. Quien llama mantiene estable el espacio (ver arriba).
        unsafe {
            core::ptr::copy_nonoverlapping(data.as_ptr().add(done), phys_to_virt(paddr) as *mut u8, chunk);
        }
        done += chunk;
    }
    true
}

/// Escribe `data` en el espacio de direcciones `cr3` a partir de `vaddr`, en el
/// marco físico tal cual (sin mirar COW ni permisos). Ya no la usa ptrace
/// (`escribir_forzado`, T-160).
pub fn write_remote(cr3: u64, vaddr: usize, data: &[u8]) -> bool {
    let n = data.len();
    if !remote_range_ok(vaddr, n) { return false; }
    let mut done = 0usize;
    while done < n {
        let va = vaddr + done;
        let (paddr, flags) = match translate(cr3, va) {
            Some(v) => v,
            None => return false,
        };
        if flags & PRESENT == 0 || flags & USER == 0 { return false; }
        let chunk = (PAGE_SIZE - (va & (PAGE_SIZE - 1))).min(n - done);
        // SAFETY: `paddr` es la traducción presente y de usuario de `va`; `chunk` no pasa del final
        // de la página ni de `data`.
        unsafe {
            core::ptr::copy_nonoverlapping(data.as_ptr().add(done), phys_to_virt(paddr) as *mut u8, chunk);
        }
        done += chunk;
    }
    true
}

/// [T-160, RFC-0025] Escritura de `ptrace(POKE)`, como `FOLL_WRITE | FOLL_FORCE`
/// de Linux: llega aunque la página no tenga permiso de escritura (los puntos de
/// parada van en el código), pero SIEMPRE a una página que sea sólo del
/// objetivo. Antes (`write_remote`) se escribía en el marco físico tal cual:
/// tras un `fork`, la página de datos compartida con COW y la de código (de
/// sólo lectura y compartida) cambiaban también en el otro proceso.
///   * Escribible y sin COW (privada, o `MAP_SHARED` escribible): en el sitio.
///   * COW escribible: se rompe el COW como en un fallo de escritura.
///   * Sólo lectura privada (código, `.rodata`, COW de sólo lectura): si el
///     marco es sólo de este espacio, en el sitio; si no, una copia privada que
///     SIGUE sin permiso de escritura (el proceso no gana nada por su cuenta).
///   * `MAP_SHARED` o memfd sin permiso de escritura, o memoria que no es un
///     marco de usuario (vDSO, dispositivos): no se escribe, como Linux con
///     `VM_SHARED` sin `VM_MAYWRITE` o con `VM_IO`.
/// Las mismas condiciones de vida que `write_remote_user`: el llamador mantiene
/// estable el espacio de direcciones (ptrace corre con el cerrojo grande).
pub fn escribir_forzado(cr3: u64, vaddr: usize, data: &[u8]) -> bool {
    if !remote_range_ok(vaddr, data.len()) { return false; }
    let mut done = 0usize;
    while done < data.len() {
        let va = vaddr + done;
        let chunk = (PAGE_SIZE - (va & (PAGE_SIZE - 1))).min(data.len() - done);
        if !escribir_forzado_pagina(cr3, va, &data[done..done + chunk]) { return false; }
        done += chunk;
    }
    true
}

/// [T-160] Copias privadas hechas por `escribir_forzado` (/proc/frames).
pub static POKE_COPIAS: AtomicU64 = AtomicU64::new(0);

fn escribir_forzado_pagina(cr3: u64, va: usize, trozo: &[u8]) -> bool {
    let aligned = page_align_down(va);
    let off = va - aligned;
    // La entrada puede cambiar entre la decisión y el cerrojo de PTE (el propio
    // objetivo corre en otra CPU): se rehace la decisión, como `handle_cow_fault`.
    for _ in 0..4 {
        if translate(cr3, va).is_none() && !materializar_perezosa(cr3, va, false) { return false; }
        let pte = match pte_cruda(cr3, aligned) { Some(p) => p, None => return false };
        if pte & (PRESENT | USER) != (PRESENT | USER) { return false; }
        let viejo = (pte & PTE_ADDR_MASK) as usize;
        if !is_dynamic_addr(viejo) { return false; }
        if pte & WRITABLE != 0 && pte & COW_FLAG == 0 {
            // SAFETY: `viejo` es el marco presente, escribible y no COW de `aligned`, de este espacio
            // (es dinámico); `off + trozo.len()` no pasa de la página (`escribir_forzado` corta
            // por páginas).
            unsafe { core::ptr::copy_nonoverlapping(trozo.as_ptr(), (phys_to_virt(viejo) + off) as *mut u8, trozo.len()); }
            return true;
        }
        if pte & COMPARTIDA_FLAG != 0 || crate::mem::shared_pages::contiene(viejo) { return false; }
        if pte & COW_FLAG != 0 && pte & COW_READ_ONLY == 0 {
            if !handle_cow_fault(cr3, va) { return false; }
            continue;
        }
        match copia_privada_sin_escritura(cr3, aligned, pte, off, trozo) {
            Some(r) => return r,
            None => continue,
        }
    }
    false
}

/// [T-160] Página de sólo lectura que no es `MAP_SHARED`: escribe `trozo` en
/// `off` dejando la página sólo para `cr3`. Some(true) hecho, Some(false) sin
/// memoria, None la entrada cambió (el llamador reintenta).
fn copia_privada_sin_escritura(cr3: u64, aligned: usize, pte: u64, off: usize, trozo: &[u8]) -> Option<bool> {
    let viejo = (pte & PTE_ADDR_MASK) as usize;
    let cuenta = crate::mem::frames::count(viejo);
    if cuenta == 1 {
        // Sólo este espacio tiene el marco: ya es privado (nadie puede tomar
        // otra referencia sin pasar por una PTE de este espacio).
        let _g = cerrojo_pte(cr3);
        if pte_cruda(cr3, aligned) != Some(pte) { return None; }
        // SAFETY: la PTE sigue siendo la misma con el cerrojo de PTE tomado, así que `viejo` es
        // el único dueño del marco; `off + trozo.len()` no pasa de la página.
        unsafe { core::ptr::copy_nonoverlapping(trozo.as_ptr(), (phys_to_virt(viejo) + off) as *mut u8, trozo.len()); }
        return Some(true);
    }
    let m = match asignar_marco_usuario() { Some(m) => m, None => return Some(false) };
    // SAFETY: `viejo` es el marco presente de la PTE leída arriba y `m` uno recién asignado
    // que nadie ve; `off + trozo.len()` no pasa de la página.
    unsafe {
        core::ptr::copy_nonoverlapping(phys_to_virt(viejo) as *const u8, m as *mut u8, PAGE_SIZE);
        core::ptr::copy_nonoverlapping(trozo.as_ptr(), (m + off) as *mut u8, trozo.len());
    }
    let g = cerrojo_pte(cr3);
    if pte_cruda(cr3, aligned) != Some(pte) {
        drop(g);
        liberar_marco_usuario(m);
        PTE_CARRERAS.fetch_add(1, Ordering::Relaxed);
        return None;
    }
    // La copia ya no comparte nada: sin marca COW y, como antes, sin escritura.
    let flags = pte & PTE_FLAGS_MASK & !(COW_FLAG | COW_READ_ONLY);
    crate::mem::frames::retain(m);
    if map_page(cr3, aligned, m, flags).is_err() {
        drop(g);
        liberar_marco_usuario(m);
        return Some(false);
    }
    drop(g);
    // Fuera del cerrojo de PTE: el shootdown espera acuses.
    flush_tlb_page_en(cr3, aligned);
    // El original pierde la referencia de este espacio. Un marco NO rastreado
    // (cuenta 0) no se suelta: `fork` puede haberlo compartido sin cuenta (tabla
    // llena) y liberarlo dejaría al otro proceso con un marco ajeno; en el peor
    // caso se pierde una página.
    if cuenta != 0 {
        if let Some(0) = crate::mem::frames::release(viejo) { free_page(viejo); }
    }
    POKE_COPIAS.fetch_add(1, Ordering::Relaxed);
    Some(true)
}

pub fn copy_from_user(dst: &mut [u8], src: usize, count: usize) -> Result<usize, ()> {
    if count == 0 { return Ok(0); }
    if dst.len() < count { return Err(()); }
    if !is_user_range_safe(src, count) {
        return Err(());
    }
    // SAFETY: `[src, src + count)` está presente y es de usuario en el CR3 cargado
    // (`is_user_range_safe`), y nadie puede desmapearlo antes de copiar: quien llama está
    // en el núcleo con el cerrojo grande, por el que pasa todo munmap/mprotect, y el fallo
    // rápido sin él solo pasa entradas de ausente a presente. `dst` tiene `count` bytes.
    unsafe {
        core::ptr::copy_nonoverlapping(src as *const u8, dst.as_mut_ptr(), count);
    }
    Ok(count)
}

/// [CICLO 49 / T1] Copia una cadena C de usuario hasta el NUL o hasta llenar
/// `dst`, validando PÁGINA A PÁGINA. Un binario Linux pasa rutas que viven
/// justo bajo el tope de la pila o al final de su .rodata: exigir que los 256
/// bytes siguientes estén mapeados (como hacía `copy_from_user(.., 256)`)
/// rechazaba cadenas perfectamente válidas (`open("/etc/os-release")` -> EPERM).
/// Devuelve el índice del NUL (o los bytes copiados si no apareció).
pub fn copy_cstr_from_user(dst: &mut [u8], src: usize) -> Result<usize, ()> {
    let mut i = 0usize;
    while i < dst.len() {
        let va = match src.checked_add(i) { Some(v) => v, None => return Err(()) };
        let fin_pagina = (va & !(PAGE_SIZE - 1)) + PAGE_SIZE;
        let n = (fin_pagina - va).min(dst.len() - i);
        if !is_user_range_safe(va, n) {
            return if i == 0 { Err(()) } else { Ok(i) };
        }
        for k in 0..n {
            // SAFETY: `[va, va + n)` está dentro de una página presente y de usuario del CR3
            // cargado (`is_user_range_safe` justo arriba), estable por el cerrojo grande como en
            // `copy_from_user`.
            let b = unsafe { core::ptr::read_volatile((va + k) as *const u8) };
            dst[i + k] = b;
            if b == 0 { return Ok(i + k); }
        }
        i += n;
    }
    Ok(i)
}

/// [2.2.0] Pone a cero `count` bytes de usuario validando el rango UNA vez
/// (un recorrido de la tabla por página), no una por trozo. `Err` si alguna
/// página no es escribible: el llamador decide si quiere la copia parcial.
pub fn zero_user(dst: usize, count: usize) -> Result<usize, ()> {
    if count == 0 { return Ok(0); }
    if !is_user_range_writable(dst, count) {
        return Err(());
    }
    // SAFETY: `[dst, dst + count)` está presente, es de usuario y escribible en el CR3
    // cargado (`is_user_range_writable`), estable por el cerrojo grande como en
    // `copy_from_user`.
    unsafe { core::ptr::write_bytes(dst as *mut u8, 0, count); }
    Ok(count)
}

pub fn copy_to_user(dst: usize, src: &[u8]) -> Result<usize, ()> {
    let count = src.len();
    if count == 0 { return Ok(0); }
    if !is_user_range_writable(dst, count) {
        return Err(());
    }
    // SAFETY: `[dst, dst + count)` está presente, es de usuario y escribible en el CR3
    // cargado (`is_user_range_writable`), estable por el cerrojo grande como en
    // `copy_from_user`; `src` es memoria del núcleo, no se solapa.
    unsafe {
        core::ptr::copy_nonoverlapping(src.as_ptr(), dst as *mut u8, count);
    }
    Ok(count)
}
