//! Cerrojos de PTE, `mprotect` y copia en escritura.
//!
//! Separado de `mem/paging.rs` sin cambios en el código (T-262).

use super::*;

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
// `materialize_lazy`, `materialize_anonymous_fast`) sólo escriben tablas
// de ESE espacio (las heredadas del núcleo se clonan antes, `ensure_or_create`),
// así que dos procesos distintos no tienen nada que ordenar entre sí y se
// esperaban en cada fallo de página. Los hilos comparten `cr3` y, con él, el
// mismo cerrojo.
// [T-074, RFC-0008 prop. 3] Y dentro del espacio, un cerrojo por TABLA DE
// HOJAS (por región de 2 MiB): los hilos de un proceso que fallan páginas de
// regiones distintas no se pelean el cerrojo; sólo las de la misma tabla hoja
// (se escriben la misma página de 4 KiB) se turnan. Con el cerrojo por espacio,
// dos hilos que materializaban en paralelo se abortaban el fallo con el
// cerrojo ocupado (4 376 reintentos por `pte_ocupado` en 20 000 fallos del
// banco `failures_threads`, `fallos_hilos` escalaba ×1,22 con KVM). Tabla fija
// de `PTE_LOCKS` celdas (una línea cada una) indexada por un hash de la clave
// (cr3, hoja): si dos claves caen en la misma celda sólo se turnan, como antes.
const PTE_LOCKS: usize = 128;
#[repr(align(64))]
struct PteLock(core::sync::atomic::AtomicBool);
#[allow(clippy::declare_interior_mutable_const)]
const PTE_LOCK_FREE: PteLock = PteLock(core::sync::atomic::AtomicBool::new(false));
static PTE_LOCK_TABLE: [PteLock; PTE_LOCKS] = [PTE_LOCK_FREE; PTE_LOCKS];
/// [T-074] La clave del cerrojo: (cr3, tabla hoja de `vaddr`). `cr3` es físico
/// y alineado a página (bits 0-11 a cero), así que el índice de la tabla hoja
/// (9 bits) cabe en los bits 0-8 sin colisión: dos claves iguales son la misma
/// hoja del mismo espacio, y dos distintas nunca comparten clave.
#[inline]
pub(super) fn leaf_key(cr3: u64, vaddr: usize) -> u64 {
    cr3 | ((vaddr >> 21) & 0x1FF) as u64
}
#[inline]
fn pte_lock_for(key: u64) -> &'static core::sync::atomic::AtomicBool {
    let k = (key.wrapping_mul(0x9E37_79B9_7F4A_7C15) >> 57) as usize;
    &PTE_LOCK_TABLE[k % PTE_LOCKS].0
}
/// Veces que una actualización encontró la entrada cambiada por otra CPU y tuvo
/// que rehacer la decisión con la protección vigente (la carrera, ya resuelta).
pub static PTE_RACES: core::sync::atomic::AtomicU64 = core::sync::atomic::AtomicU64::new(0);
/// [T-027] Diagnostico: materializaciones ejecutadas y cuantas encontraron la
/// entrada ya materializada por otra CPU. Separan "el camino no se ejecuta" de
/// "se ejecuta pero la ventana no se cruza", que antes se confundian.
pub static PTE_MATERIALIZADAS: crate::arch::percpu::CpuCounter = crate::arch::percpu::CpuCounter::new();
pub static PTE_ALREADY_MATERIALIZED: AtomicU64 = AtomicU64::new(0);
/// [T-027] Tiempo que el cerrojo de PTE estuvo tomado (peor caso, en ciclos TSC).
/// Es la ventana que el estresor tiene que cruzar: si es de cientos de ciclos y
/// el estresor espera un tick del planificador entre escritura y escritura, no
/// la cruza nunca. Saberlo separa "el arreglo falla" de "el estresor no llega".
pub static PTE_LOCK_WORST_CYCLES: AtomicU64 = AtomicU64::new(0);
pub static PTE_LOCK_COUNT: crate::arch::percpu::CpuCounter = crate::arch::percpu::CpuCounter::new();
/// [T-027] Reparto del peor cerrojo: que rama lo tomo.
pub static PTE_LOCK_BRANCH: AtomicU64 = AtomicU64::new(0);
/// [T-027] Peor tiempo de `private_leaf_table` MEDIDO SIN el cerrojo de PTE.
/// Si esta cifra es la grande, el coste no es la seccion critica: es el recorrido
/// de tablas, que hace `flush_tlb()` completo cuando toca un nivel intermedio.
pub static PTE_TABLE_WORST_CYCLES: AtomicU64 = AtomicU64::new(0);

/// Rama que esta dentro del cerrojo (1=perezosa, 2=protegida, 3=presente, 4=PROT_NONE).
static CURRENT_BRANCH: AtomicU64 = AtomicU64::new(0);
const BRANCH_LAZY: u64 = 1;
const BRANCH_PROTECTED: u64 = 2;
const BRANCH_PRESENT: u64 = 3;
const BRANCH_HIDE: u64 = 4;

pub(super) struct GuardPte { t0: u64, lock: &'static core::sync::atomic::AtomicBool }
/// [2.2.0] La clave cuyo cerrojo de PTE tiene esta CPU (0 = ninguno): así las
/// escrituras de hoja (`with_leaf_locked`) no lo vuelven a pedir cuando las
/// llama quien ya lo tiene (`materialize_lazy` → `map_page`).
/// [T-074] La clave es (cr3, tabla hoja), ver `leaf_key`.
#[repr(align(64))]
struct PteHeld(AtomicU64);
#[allow(clippy::declare_interior_mutable_const)]
const PTE_NONE: PteHeld = PteHeld(AtomicU64::new(0));
static PTE_HELD: [PteHeld; crate::arch::percpu::MAX_CPUS] = [PTE_NONE; crate::arch::percpu::MAX_CPUS];
#[inline]
pub(super) fn pte_held() -> &'static AtomicU64 {
    &PTE_HELD[crate::arch::percpu::current_index().min(crate::arch::percpu::MAX_CPUS - 1)].0
}

/// [T-074] Cerrojo de la tabla hoja de `vaddr` (espacio `cr3`). Lo toman las
/// secciones de una sola página; las de un recorrido por muchas tablas lo
/// toman tabla a tabla, sin anidar, así que no hay orden que mantener.
pub(super) fn pte_lock_leaf(cr3: u64, vaddr: usize) -> GuardPte {
    let key = leaf_key(cr3, vaddr);
    let lock = pte_lock_for(key);
    while lock.compare_exchange_weak(false, true,
            core::sync::atomic::Ordering::Acquire, core::sync::atomic::Ordering::Relaxed).is_err() {
        core::hint::spin_loop();
    }
    pte_held().store(key, Ordering::Relaxed);
    let t0 = crate::time::pit::read_tsc_now();
    GuardPte { t0, lock }
}

/// [2.2.0] Lee y escribe una entrada de hoja de memoria de usuario con el
/// cerrojo de PTE de su espacio. Los hilos de un proceso resuelven fallos
/// anónimos sin el cerrojo grande (`materialize_anonymous_fast`) mientras
/// otro hilo hace munmap/mmap con él: sin este cerrojo, la escritura de uno
/// pisaba la del otro (un marco perdido, o una página viva tras su munmap).
/// Sólo la hoja: crear o clonar tablas queda fuera (puede reservar memoria).
#[inline]
pub(super) fn with_leaf_locked<R>(cr3: u64, vaddr: usize, f: impl FnOnce() -> R) -> R {
    let key = leaf_key(cr3, vaddr);
    if vaddr >= crate::process::USER_STACK_TOP || pte_held().load(Ordering::Relaxed) == key { return f(); }
    let _g = pte_lock_leaf(cr3, vaddr);
    f()
}
/// [2.2.0] Como `pte_lock`, pero sin esperar: el fallo de página sin el
/// cerrojo grande corre con IF=0 y quien tiene este cerrojo puede estar
/// esperando el acuse de un TLB shootdown de esta CPU; si está tomado, se va
/// por el camino lento (que espera el cerrojo grande con IF=1).
pub(super) fn try_pte_lock_leaf(cr3: u64, vaddr: usize) -> Option<GuardPte> {
    let key = leaf_key(cr3, vaddr);
    let lock = pte_lock_for(key);
    lock.compare_exchange(false, true,
        core::sync::atomic::Ordering::Acquire, core::sync::atomic::Ordering::Relaxed).ok()?;
    pte_held().store(key, Ordering::Relaxed);
    Some(GuardPte { t0: crate::time::pit::read_tsc_now(), lock })
}
impl Drop for GuardPte {
    fn drop(&mut self) {
        let dt = crate::time::pit::read_tsc_now().wrapping_sub(self.t0);
        PTE_LOCK_COUNT.fetch_add(1, Ordering::Relaxed);
        if dt > PTE_LOCK_WORST_CYCLES.load(Ordering::Relaxed) {
            PTE_LOCK_WORST_CYCLES.store(dt, Ordering::Relaxed);
            PTE_LOCK_BRANCH.store(CURRENT_BRANCH.load(Ordering::Relaxed), Ordering::Relaxed);
        }
        pte_held().store(0, Ordering::Relaxed);
        self.lock.store(false, core::sync::atomic::Ordering::Release);
    }
}

pub fn mprotect_page(cr3: u64, vaddr: usize, prot: i32) -> Result<(), &'static str> {
    // [FIX-ALIAS] Ruta privada antes de modificar los permisos.
    let _t0_table = crate::time::pit::read_tsc_now();
    let pt_p = private_leaf_table(cr3, vaddr, false).ok_or("sin tabla")?;
    let _dt_table = crate::time::pit::read_tsc_now().wrapping_sub(_t0_table);
    if _dt_table > PTE_TABLE_WORST_CYCLES.load(Ordering::Relaxed) {
        PTE_TABLE_WORST_CYCLES.store(_dt_table, Ordering::Relaxed);
    }
    let pte_index = pt_index(vaddr);
    // [T-027] La sección crítica es SOLO leer la entrada, decidir y escribirla:
    // ninguna espera ajena (el flush de TLB, que puede ser un shootdown entre
    // CPUs de cientos de microsegundos) debe ocurrir con el cerrojo tomado. Con
    // el flush dentro, el cerrojo global serializaba a las dos CPUs y la ventana
    // de la carrera desaparecía: medido, el peor caso era de 887 986 ciclos
    // (~355 us) y `pte: carreras` no subía nunca. El flush se hace al salir.
    let (change, permission) = {
        let _g = pte_lock_leaf(cr3, vaddr);
        // SAFETY: `pt_p` es la tabla hoja privada de `vaddr` y `pte_index` < 512; con el cerrojo de
        // PTE (`_g`); el flush de la TLB se hace al salir del bloque.
        unsafe {
            let pte = read_entry(pt_p, pte_index);
            if is_lazy(pte) {
                CURRENT_BRANCH.store(BRANCH_LAZY, Ordering::Relaxed);
                reprotect_lazy(pt_p, pte_index, prot);
                (true, true)
            } else if is_protected(pte) {
                CURRENT_BRANCH.store(BRANCH_PROTECTED, Ordering::Relaxed);
                // [T-035] Página protegida con marco: se actualiza su protección
                // sin perder el marco. Si la nueva permite algún acceso, vuelve a
                // ser presente con el MISMO marco (el contenido se conserva).
                let paddr = pte & PTE_ADDR_MASK;
                let cow = pte & COW_FLAG != 0;
                let new_pte = if prot & 7 == 0 { protected_pte(paddr, 0, cow) }
                            else { paddr | flags_from_prot(prot as u32 & 7, cow) };
                // [2.2.0] La marca de página compartida sobrevive a mprotect.
                write_entry(pt_p, pte_index, new_pte | (pte & SHARED_FLAG));
                (true, true)
            } else if pte & PRESENT == 0 {
                (false, false)
            } else if prot & 7 == 0 {
                // [T-035] `PROT_NONE` sobre una página materializada: se oculta
                // (sin PRESENT) conservando marco, contenido y marca COW.
                // Dejarla presente con sólo quitar WRITABLE no protege en x86-64.
                CURRENT_BRANCH.store(BRANCH_HIDE, Ordering::Relaxed);
                let cow = pte & COW_FLAG != 0;
                let paddr = pte & PTE_ADDR_MASK;
                write_entry(pt_p, pte_index, protected_pte(paddr, 0, cow) | (pte & SHARED_FLAG));
                (true, true)
            } else {
                CURRENT_BRANCH.store(BRANCH_PRESENT, Ordering::Relaxed);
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
    if !change {
        return Err("no PTE");
    }
    if permission {
        flush_tlb_page_en(cr3, vaddr);
    }
    Ok(())
}

pub fn mprotect_range(cr3: u64, vaddr_start: usize, pages: usize, prot: i32) -> Result<(), &'static str> {
    start_tlb_batch();
    for i in 0..pages {
        let _ = mprotect_page(cr3, vaddr_start + i * PAGE_SIZE, prot);
        // [T-026] `modules` de la JVM: 34 000 páginas con un shootdown por página
        // (hilos en el otro núcleo) sumaban 1,5 s con IF=0 al final del `mmap`.
        if i & 0xFF == 0xFF { breathe(); }
    }
    end_tlb_batch();
    Ok(())
}

pub fn mark_page_cow(cr3: u64, vaddr: usize) -> Result<(), &'static str> {
    // [FIX-ALIAS] La marca COW se escribe en tablas privadas del proceso.
    let pt_p = private_leaf_table(cr3, vaddr, false).ok_or("sin tabla")?;
    let pte_index = pt_index(vaddr);
    // SAFETY: tabla hoja privada de `vaddr`, índice < 512, con el cerrojo de PTE; quien llama
    // invalida la TLB (la entrada pierde la escritura).
    with_leaf_locked(cr3, vaddr, || unsafe {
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
pub fn share_frame(paddr: usize) -> bool {
    if crate::mem::frames::retain_if_tracked(paddr).is_some() { return true; }
    if crate::mem::frames::retain(paddr) != 1 { return false; }
    crate::mem::frames::retain(paddr) == 2
}

/// [2.2.0] Marca como compartida (`SHARED_FLAG`) la página presente `vaddr`.
/// Es un bit de software: no hace falta invalidar el TLB.
pub fn mark_shared(cr3: u64, vaddr: usize) -> Result<(), &'static str> {
    let pt_p = private_leaf_table(cr3, vaddr, false).ok_or("sin tabla")?;
    let pte_index = pt_index(vaddr);
    // SAFETY: tabla hoja privada de `vaddr`, índice < 512, con el cerrojo de PTE; solo añade
    // un bit de software (COMPARTIDA_FLAG), que la CPU no mira.
    with_leaf_locked(cr3, vaddr, || unsafe {
        let pte = read_entry(pt_p, pte_index);
        if pte & PRESENT == 0 { return Err("no PTE"); }
        write_entry(pt_p, pte_index, pte | SHARED_FLAG);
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
pub fn mark_cow_read_only(cr3: u64, vaddr: usize) -> Result<u64, &'static str> {
    let pt_p = private_leaf_table(cr3, vaddr, false).ok_or("sin tabla")?;
    let pte_index = pt_index(vaddr);
    // SAFETY: tabla hoja privada de `vaddr`, índice < 512, con el cerrojo de PTE; quien llama
    // invalida la TLB.
    with_leaf_locked(cr3, vaddr, || unsafe {
        let pte = read_entry(pt_p, pte_index);
        if pte & PRESENT == 0 { return Err("no PTE"); }
        if pte & WRITABLE != 0 { return Err("escribible"); }
        // Ya COW (una página escribible tras un fork anterior, que perdió la
        // escritura, o una COW de sólo lectura): se hereda tal cual. Marcarla
        // de sólo lectura le quitaría la escritura al padre.
        if pte & COW_FLAG != 0 { return Ok(pte); }
        let new_pte = pte | COW_FLAG | COW_READ_ONLY;
        if new_pte != pte { write_entry(pt_p, pte_index, new_pte); }
        Ok(new_pte)
    })
}

pub fn mark_range_cow(cr3: u64, vaddr_start: usize, pages: usize) -> Result<(), &'static str> {
    start_tlb_batch();
    for i in 0..pages {
        if let Err(e) = mark_page_cow(cr3, vaddr_start + i * PAGE_SIZE) { end_tlb_batch(); return Err(e); }
        if i & 0xFF == 0xFF { breathe(); } // [T-026]
    }
    end_tlb_batch();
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
        match break_cow(cr3, vaddr, false) {
            Some(r) => return r,
            None => continue,
        }
    }
    false
}

/// [2.2.0] Fallo COW de Ring 3 de un proceso sin hilos, SIN el cerrojo grande
/// (como `materialize_anonymous_fast`). Desde que fork comparte brk y mmap
/// con COW, la primera escritura de cada página tras un fork pasaba por el
/// cerrojo grande. Some(true) si quedó resuelto; None para ir por el camino
/// de siempre.
pub fn break_cow_fast(cr3: u64, vaddr: usize) -> Option<bool> {
    match break_cow(cr3, vaddr, true) {
        Some(true) => Some(true),
        Some(false) => { COW_FAST_DISCARDS[0].fetch_add(1, Ordering::Relaxed); None }
        None => None,
    }
}

/// [2.2.0] Por qué un fallo COW no fue por el camino sin cerrojo grande
/// (/proc/smp): 0 no es COW escribible, 1 marco con la cuenta en la tabla
/// hash (cerrojo), 2 el espacio está cargado en otra CPU, 3 sin marco,
/// 4 cerrojo de PTE ocupado, 5 la entrada cambió mientras se copiaba.
pub static COW_FAST_DISCARDS: [AtomicU64; 6] = [const { AtomicU64::new(0) }; 6];
/// [2.2.0] Fallos COW resueltos sin el cerrojo grande (/proc/smp).
pub static COW_WITHOUT_BIG_LOCK: crate::arch::percpu::CpuCounter = crate::arch::percpu::CpuCounter::new();

/// Núcleo común de los dos fallos COW. Some(true) resuelto, Some(false) no es
/// una página COW escribible (o sin memoria, en el camino lento), None la
/// entrada cambió (el lento reintenta) o el rápido se rinde.
///
/// `fast` (IF=0, sin cerrojo grande, proceso sin hilos con este `cr3`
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
fn break_cow(cr3: u64, vaddr: usize, fast: bool) -> Option<bool> {
    let discard = |i: usize| { COW_FAST_DISCARDS[i].fetch_add(1, Ordering::Relaxed); None };
    let aligned = page_align_down(vaddr);
    let pte = match raw_pte(cr3, aligned) { Some(p) => p, None => return Some(false) };
    let required = if fast { PRESENT | USER | COW_FLAG } else { PRESENT | COW_FLAG };
    if pte & required != required || pte & COW_READ_ONLY != 0 {
        return Some(false);
    }
    let old = (pte & PTE_ADDR_MASK) as usize;
    if fast {
        if !crate::mem::frames::lockfree(old) { return discard(1); }
        if crate::arch::percpu::cr3_on_other_cpu(cr3) { return discard(2); }
    }
    let new_frame = if crate::mem::frames::count(old) == 1 {
        None
    } else {
        let m = if fast { allocate_user_frame_uncleared() } else { allocate_user_frame() }; // [Fase B.4]
        let m = match m {
            Some(m) => m,
            None => return if fast { discard(3) } else { Some(false) },
        };
        // SAFETY: `viejo` es el marco presente de la PTE COW leída arriba (sigue vivo: su cuenta
        // es > 1 y esta referencia no se suelta hasta el final) y `m` un marco recién
        // asignado que nadie más ve; dos páginas de 4 KiB distintas.
        unsafe { core::ptr::copy_nonoverlapping(phys_to_virt(old) as *const u8, m as *mut u8, PAGE_SIZE); }
        Some(m)
    };
    let g = if fast {
        match try_pte_lock_leaf(cr3, aligned) {
            Some(g) => g,
            None => { if let Some(m) = new_frame { free_user_frame(m); } return discard(4); }
        }
    } else {
        pte_lock_leaf(cr3, aligned)
    };
    if raw_pte(cr3, aligned) != Some(pte) {
        drop(g);
        if let Some(m) = new_frame { free_user_frame(m); }
        PTE_RACES.fetch_add(1, Ordering::Relaxed);
        return if fast { discard(5) } else { None };
    }
    let new_flags = (pte & PTE_FLAGS_MASK & !COW_FLAG) | WRITABLE;
    // La copia privada nace con una referencia.
    if let Some(m) = new_frame { crate::mem::frames::retain(m); }
    if map_page(cr3, aligned, new_frame.unwrap_or(old), new_flags).is_err() {
        drop(g);
        if let Some(m) = new_frame { free_user_frame(m); }
        return if fast { discard(3) } else { Some(false) };
    }
    if fast {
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
    match new_frame {
        None => crate::mem::frames::COPIES_AVOIDED.fetch_add(1, Ordering::Relaxed),
        Some(_) => {
            // El original pierde nuestra referencia; si era la última, se libera.
            if let Some(0) = crate::mem::frames::release(old) { free_page(old); }
            crate::mem::frames::COPIES_DONE.fetch_add(1, Ordering::Relaxed);
            COW_PAGES_CLONED.fetch_add(1, Ordering::Relaxed);
        }
    }
    COW_FAULTS_TOTAL.fetch_add(1, Ordering::Relaxed);
    if fast { COW_WITHOUT_BIG_LOCK.increment(); }
    Some(true)
}
