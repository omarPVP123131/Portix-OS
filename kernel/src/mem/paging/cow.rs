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

pub(super) struct GuardPte { t0: u64, lock: &'static core::sync::atomic::AtomicBool }
/// [2.2.0] `cr3` cuyo cerrojo de PTE tiene esta CPU (0 = ninguno): así las
/// escrituras de hoja (`con_hoja_bloqueada`) no lo vuelven a pedir cuando las
/// llama quien ya lo tiene (`materializar_perezosa` → `map_page`).
#[repr(align(64))]
struct PteTomado(AtomicU64);
#[allow(clippy::declare_interior_mutable_const)]
const PTE_NINGUNO: PteTomado = PteTomado(AtomicU64::new(0));
static PTE_TOMADO: [PteTomado; crate::arch::percpu::MAX_CPUS] = [PTE_NINGUNO; crate::arch::percpu::MAX_CPUS];
#[inline]
pub(super) fn pte_tomado() -> &'static AtomicU64 {
    &PTE_TOMADO[crate::arch::percpu::indice_actual().min(crate::arch::percpu::MAX_CPUS - 1)].0
}

pub(super) fn cerrojo_pte(cr3: u64) -> GuardPte {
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
pub(super) fn con_hoja_bloqueada<R>(cr3: u64, vaddr: usize, f: impl FnOnce() -> R) -> R {
    if vaddr >= crate::process::USER_STACK_TOP || pte_tomado().load(Ordering::Relaxed) == cr3 { return f(); }
    let _g = cerrojo_pte(cr3);
    f()
}
/// [2.2.0] Como `cerrojo_pte`, pero sin esperar: el fallo de página sin el
/// cerrojo grande corre con IF=0 y quien tiene este cerrojo puede estar
/// esperando el acuse de un TLB shootdown de esta CPU; si está tomado, se va
/// por el camino lento (que espera el cerrojo grande con IF=1).
pub(super) fn try_cerrojo_pte(cr3: u64) -> Option<GuardPte> {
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
