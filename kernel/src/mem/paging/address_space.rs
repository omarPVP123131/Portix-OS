//! Espacios de direcciones: CR3 del núcleo, recorridos, tablas vacías y liberación.
//!
//! Separado de `mem/paging.rs` sin cambios en el código (T-262).

use super::*;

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
