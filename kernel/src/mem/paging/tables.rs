//! Tablas de páginas: lectura y escritura de entradas, marcos de usuario, `map_page` y `unmap_page`.
//!
//! Separado de `mem/paging.rs` sin cambios en el código (T-262).

use super::*;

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

pub(super) fn alloc_page_table() -> Option<usize> {
    let layout = Layout::from_size_align(PAGE_SIZE, PAGE_SIZE).ok()?;
    // SAFETY: `layout` tiene tamaño PAGE_SIZE, no nulo, y alineamiento válido.
    let ptr = unsafe { alloc::alloc::alloc_zeroed(layout) };
    if ptr.is_null() { return None; }
    Some(ptr as usize)
}

/// [Fase B.4] Marco de 4 KiB para el espacio de USUARIO (imagen, brk, mmap,
/// copias COW). Sale del asignador de marcos; si éste no tiene mapa o se agotó,
/// se recurre al montículo y se contabiliza (`frame_alloc::HEAP_FALLBACK`).
/// Devuelve el ALIAS ALTO (escribible directamente; `map_page` lo normaliza).
/// [T-003] Reserva del montículo que el respaldo de marcos NUNCA invade: si
/// los procesos agotan la RAM física (pkg + curl con 240 MiB de brk), el
/// respaldo llegó a comerse 42 de los 64 MiB del montículo y el núcleo
/// acabó sin memoria para tablas de páginas (PTE con bits reservados, triple
/// fallo en `execve`). Mejor devolver ENOMEM al proceso que corromper el núcleo.
pub const HEAP_RESERVE: usize = 24 * 1024 * 1024;

/// [T-042] Asignaciones de marco de usuario denegadas por AGOTAMIENTO. El
/// manejador de #PF toma una instantánea bajo el cerrojo grande y, si este
/// contador avanza durante un fallo sobre un acceso legítimo, la terminación
/// es OOM (SIGKILL), nunca un SIGSEGV falso: gcc reporta «internal compiler
/// error» ante un SIGSEGV en memoria válida y el diagnóstico miente.
pub static ALLOCATION_DENIED_TOTAL: core::sync::atomic::AtomicU64 =
    core::sync::atomic::AtomicU64::new(0);

#[inline]
fn heap_has_margin() -> bool {
    let in_use = crate::mem::allocator::ALLOC_STATS.bytes_in_use.load(Ordering::Relaxed);
    crate::mem::HEAP_SIZE.saturating_sub(in_use) > HEAP_RESERVE
}

pub fn allocate_user_frame() -> Option<usize> {
    if let Some(p) = crate::mem::frame_alloc::allocate() {
        return Some(phys_to_virt(p));
    }
    if !heap_has_margin() {
        crate::mem::frame_alloc::FALLBACK_DENIED.fetch_add(1, Ordering::Relaxed);
        ALLOCATION_DENIED_TOTAL.fetch_add(1, Ordering::Relaxed);
        return None;
    }
    crate::mem::frame_alloc::HEAP_FALLBACK.fetch_add(1, Ordering::Relaxed);
    match alloc_page_table() {
        Some(p) => Some(p),
        None => {
            ALLOCATION_DENIED_TOTAL.fetch_add(1, Ordering::Relaxed);
            None
        }
    }
}

/// [2.2.0] Marco de usuario SIN poner a cero (alias alto): sólo para quien lo
/// sobrescribe entero antes de mapearlo donde el usuario lo vea. Sin marcos
/// libres cae al montículo como `allocate_user_frame` (a cero).
pub fn allocate_user_frame_uncleared() -> Option<usize> {
    if let Some(p) = crate::mem::frame_alloc::allocate_uncleared() {
        return Some(phys_to_virt(p));
    }
    allocate_user_frame()
}

/// [Fase B.4] `n` marcos contiguos para la pila de usuario (alias alto).
pub fn allocate_user_frames_contiguous(n: usize) -> Option<usize> {
    if n == 0 { return None; }
    if let Some(p) = crate::mem::frame_alloc::allocate_contiguous(n) {
        return Some(phys_to_virt(p));
    }
    if !heap_has_margin() {
        crate::mem::frame_alloc::FALLBACK_DENIED.fetch_add(1, Ordering::Relaxed);
        ALLOCATION_DENIED_TOTAL.fetch_add(1, Ordering::Relaxed);
        return None;
    }
    crate::mem::frame_alloc::HEAP_FALLBACK.fetch_add(1, Ordering::Relaxed);
    let layout = Layout::from_size_align(n * PAGE_SIZE, PAGE_SIZE).ok()?;
    // SAFETY: `layout` tiene tamaño `n * PAGE_SIZE` y `n > 0` (se descarta arriba);
    // alineamiento válido.
    let ptr = unsafe { alloc::alloc::alloc_zeroed(layout) };
    if ptr.is_null() {
        ALLOCATION_DENIED_TOTAL.fetch_add(1, Ordering::Relaxed);
        None
    } else { Some(ptr as usize) }
}

/// [Fase B.4] Libera lo que entregó `allocate_user_frames_contiguous`
/// (física o alias alto), devolviéndolo a su dueño real.
pub fn free_user_frames_contiguous(base: usize, n: usize) {
    if base == 0 || n == 0 { return; }
    if crate::mem::frame_alloc::is_frame(base) {
        crate::mem::frame_alloc::free_contiguous(virt_to_phys(base), n);
        return;
    }
    if let Ok(layout) = Layout::from_size_align(n * PAGE_SIZE, PAGE_SIZE) {
        // SAFETY: contrato de esta función: `base` y `n` son los que devolvió
        // `allocate_user_frames_contiguous` y, si no es un marco del mapa, salió del
        // montículo con este mismo `layout`; se libera por su alias, como se reservó.
        unsafe { alloc::alloc::dealloc(phys_to_virt(virt_to_phys(base)) as *mut u8, layout); }
    } else {
        serial::log("PAGING", "CRITICAL: layout invalido al liberar marcos contiguos\n");
    }
}

pub(crate) fn free_page(paddr: usize) {
    // [Fase B.4] Los marcos del asignador físico vuelven a su mapa de bits; el
    // resto (tablas de páginas, respaldo) al montículo.
    if crate::mem::frame_alloc::is_frame(paddr) {
        crate::mem::frame_alloc::free(paddr);
        return;
    }
    // SAFETY: `paddr` no es un marco del mapa (lo comprueba `is_frame` arriba): es una tabla o
    // un marco de respaldo que salió del montículo con `Layout(PAGE_SIZE, PAGE_SIZE)`
    // (`alloc_page_table`, `allocate_user_frame`) y que ya no enlaza ninguna tabla.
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
pub(super) fn master_subtable(master: Option<usize>, index: usize) -> Option<usize> {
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
    let new_table = alloc_page_table()?;
    // SAFETY: `src` es una tabla viva del maestro (4 KiB) y `nueva` una página recién
    // reservada por `alloc_page_table`: no se solapan y ambas miden 4096 bytes.
    unsafe {
        core::ptr::copy_nonoverlapping(phys_to_virt(src) as *const u8, new_table as *mut u8, 4096);
    }
    Some(new_table)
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
                let private_copy = clone_table(child_tbl)?;
                let mut flags = entry & 0xFFF;
                flags |= PRESENT;
                write_entry(phys, index, virt_to_phys(private_copy) as u64 | flags);
                flush_tlb_respecting_batch();
                let mut updated = read_entry(phys, index);
                if user && updated & USER == 0 {
                    updated |= USER;
                    write_entry(phys, index, updated);
                }
                return Some(private_copy);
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
                flush_tlb_respecting_batch();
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
    NEW_TABLES_WITHOUT_INVALIDATE.fetch_add(1, Ordering::Relaxed);
    Some(new_tbl)
}

/// [FIX-ALIAS] Ruta privada hasta la tabla de último nivel de una dirección.
/// Clona, si hace falta, las tablas heredadas del núcleo y devuelve el puntero
/// de la tabla de páginas que el proceso puede modificar sin efectos colaterales.
pub(super) fn private_leaf_table(cr3: u64, vaddr: usize, user: bool) -> Option<usize> {
    let master_root = master_pml4();
    let m1 = master_subtable(Some(master_root), pml4_index(vaddr));
    let l2 = ensure_or_create(cr3 as usize, pml4_index(vaddr), user, Some(master_root))?;
    // [b191] Igual que `map_page`: si el rango está cubierto por una página
    // grande (identidad de 1 GiB / 2 MiB de la memoria baja), se parte ANTES de
    // descender. Sin esto, `ensure_or_create` tomaba la dirección física de la
    // página grande como si fuera una tabla y `map_lazy` escribía la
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

pub(super) fn split_huge_pde(pd_p: usize, pde_index: usize) -> Option<()> {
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

pub(super) fn split_huge_pdpt(pdpt_p: usize, pdpt_index: usize) -> Option<()> {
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
    // y la escritura va con el cerrojo de PTE (`with_leaf_locked`).
    with_leaf_locked(cr3, vaddr, || unsafe { write_entry(pt_p, pte_index, pte_val); });

    // Con el cerrojo de PTE tomado (materializar una página perezosa) no se
    // espera ningún acuse de otra CPU, que podría estar esperando este mismo
    // cerrojo con IF=0: ausente → presente no lo necesita y quien materializa
    // invalida otra vez al soltarlo.
    // Sólo `invlpg` local: `flush_tlb_page` haría el shootdown a los demás
    // hilos del espacio con el cerrojo tomado (y, en el fallo sin cerrojo
    // grande, con IF=0: dos CPUs así se esperaban el acuse la una a la otra).
    // [T-074] La clave del held es (cr3, tabla hoja): quien materializa esta
    // página ya tiene el cerrojo de ESTA hoja y no espera ningún acuse.
    if pte_held().load(Ordering::Relaxed) == crate::mem::paging::cow::leaf_key(cr3, vaddr) {
        if cr3 == read_cr3() { invlpg_local(vaddr); }
        return Ok(());
    }
    flush_tlb_page_en(cr3, vaddr);

    Ok(())
}

pub fn unmap_page(cr3: u64, vaddr: usize) -> Result<(), &'static str> {
    // [FIX-ALIAS] Se recorre la ruta privada: si la tabla venía heredada del
    // núcleo se clona antes de tocar nada.
    let before = raw_path(cr3, vaddr);
    let pt_p = private_leaf_table(cr3, vaddr, false).ok_or("sin tabla")?;
    let pte_index = pt_index(vaddr);
    // SAFETY: `pt_p` es la tabla hoja privada de `vaddr` y `pte_index` < 512; con el cerrojo
    // de PTE; la TLB se invalida después si la entrada vieja estaba presente.
    let old_pte = with_leaf_locked(cr3, vaddr, || unsafe {
        let pte = read_entry(pt_p, pte_index);
        if pte & PRESENT == 0 && !is_lazy(pte) && !is_protected(pte) { return Err("no PTE"); }
        write_entry(pt_p, pte_index, 0);
        Ok(pte)
    })?;
    if needs_invalidation(&before, &raw_path(cr3, vaddr), old_pte) { flush_tlb_page_en(cr3, vaddr); }

    Ok(())
}
