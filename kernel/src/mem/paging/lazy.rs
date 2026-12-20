//! Páginas perezosas y protegidas, guardas de pila de núcleo, fallos espurios y copia en `fork`.
//!
//! Separado de `mem/paging.rs` sin cambios en el código (T-262).

use super::*;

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
pub(super) fn pte_protegida(paddr: u64, prot: u32, cow: bool) -> u64 {
    let mut v = (paddr & PTE_ADDR_MASK) | PROTEGIDA_FLAG | nx_bit() | ((prot as u64 & 7) << PEREZOSA_PROT_SHIFT);
    if cow { v |= COW_FLAG; }
    v
}

/// Flags de una PTE presente a partir de la protección pedida. No incluye la
/// dirección física. Igual que antes: `PROT_EXEC` quita NX y una página COW no
/// nace escribible aunque se pida `PROT_WRITE` (lo concede el manejador de COW).
pub(super) fn flags_desde_prot(prot: u32, cow: bool) -> u64 {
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
pub(super) fn ruta_cruda(cr3: u64, vaddr: usize) -> [u64; 3] {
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
pub(super) fn hace_falta_invalidar(antes: &[u64; 3], despues: &[u64; 3], hoja_vieja: u64) -> bool {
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
pub(super) fn reproteger_perezosa(pt_p: usize, idx: usize, prot: i32) {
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
    let (lo, hi) = crate::process::extended_stack();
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
