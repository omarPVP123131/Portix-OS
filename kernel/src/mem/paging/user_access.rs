//! Volcado de tablas y acceso a memoria de usuario y de otros procesos.
//!
//! Separado de `mem/paging.rs` sin cambios en el código (T-262).

use super::*;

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
            None => if !materialize_lazy(cr3, page, false) { return false; },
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
/// [MILESTONE2] Para entregar una señal hay que escribir un marco justo debajo del
/// puntero de pila del usuario, y esa zona puede no estar mapeada todavía (el
/// proceso no la ha tocado: es lo normal si la interrupción llega mientras
/// empuja un marco pequeño). Linux mapea la pila bajo demanda también ahí; si se
/// devuelve EFAULT, el proceso muere con la señal por defecto —el `code=145` de
/// `cmake`—. `materialize_lazy` ya se niega fuera de la zona de pila, así
/// que esto no permite escribir en memoria arbitraria.
pub fn prepare_stack_range(vaddr: usize, count: usize) -> bool {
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
            // [MILESTONE2] Hueco bajo la pila: se extiende con la misma ruta que el
            // #PF (`grow_stack`, que valida el límite de 8 MiB y la distancia).
            // Sin esto, un manejador de señal que toca mucha pila —`alloca`,
            // `pthread_join` de glibc— quedaba sin marco y el proceso moría con
            // la señal por defecto (`code=145` de CMake).
            None => if !materialize_lazy(cr3, page, true)
                       && !grow_stack(cr3, page) { return false; },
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
pub fn user_range_writable_now(vaddr: usize, count: usize) -> bool {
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
            None => if !materialize_lazy(cr3, page, true) { return false; },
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
        if translate(cr3, va).is_none() && !materialize_lazy(cr3, va, true) {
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
/// (`force_write`, T-160).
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
pub fn force_write(cr3: u64, vaddr: usize, data: &[u8]) -> bool {
    if !remote_range_ok(vaddr, data.len()) { return false; }
    let mut done = 0usize;
    while done < data.len() {
        let va = vaddr + done;
        let chunk = (PAGE_SIZE - (va & (PAGE_SIZE - 1))).min(data.len() - done);
        if !force_write_page(cr3, va, &data[done..done + chunk]) { return false; }
        done += chunk;
    }
    true
}

/// [T-160] Copias privadas hechas por `force_write` (/proc/frames).
pub static POKE_COPIES: AtomicU64 = AtomicU64::new(0);

fn force_write_page(cr3: u64, va: usize, chunk: &[u8]) -> bool {
    let aligned = page_align_down(va);
    let off = va - aligned;
    // La entrada puede cambiar entre la decisión y el cerrojo de PTE (el propio
    // objetivo corre en otra CPU): se rehace la decisión, como `handle_cow_fault`.
    for _ in 0..4 {
        if translate(cr3, va).is_none() && !materialize_lazy(cr3, va, false) { return false; }
        let pte = match raw_pte(cr3, aligned) { Some(p) => p, None => return false };
        if pte & (PRESENT | USER) != (PRESENT | USER) { return false; }
        let old = (pte & PTE_ADDR_MASK) as usize;
        if !is_dynamic_addr(old) { return false; }
        if pte & WRITABLE != 0 && pte & COW_FLAG == 0 {
            // SAFETY: `viejo` es el marco presente, escribible y no COW de `aligned`, de este espacio
            // (es dinámico); `off + trozo.len()` no pasa de la página (`force_write` corta
            // por páginas).
            unsafe { core::ptr::copy_nonoverlapping(chunk.as_ptr(), (phys_to_virt(old) + off) as *mut u8, chunk.len()); }
            return true;
        }
        if pte & SHARED_FLAG != 0 || crate::mem::shared_pages::contains(old) { return false; }
        if pte & COW_FLAG != 0 && pte & COW_READ_ONLY == 0 {
            if !handle_cow_fault(cr3, va) { return false; }
            continue;
        }
        match private_copy_without_write(cr3, aligned, pte, off, chunk) {
            Some(r) => return r,
            None => continue,
        }
    }
    false
}

/// [T-160] Página de sólo lectura que no es `MAP_SHARED`: escribe `trozo` en
/// `off` dejando la página sólo para `cr3`. Some(true) hecho, Some(false) sin
/// memoria, None la entrada cambió (el llamador reintenta).
fn private_copy_without_write(cr3: u64, aligned: usize, pte: u64, off: usize, chunk: &[u8]) -> Option<bool> {
    let old = (pte & PTE_ADDR_MASK) as usize;
    let count = crate::mem::frames::count(old);
    if count == 1 {
        // Sólo este espacio tiene el marco: ya es privado (nadie puede tomar
        // otra referencia sin pasar por una PTE de este espacio).
        let _g = pte_lock_leaf(cr3, aligned);
        if raw_pte(cr3, aligned) != Some(pte) { return None; }
        // SAFETY: la PTE sigue siendo la misma con el cerrojo de PTE tomado, así que `viejo` es
        // el único dueño del marco; `off + trozo.len()` no pasa de la página.
        unsafe { core::ptr::copy_nonoverlapping(chunk.as_ptr(), (phys_to_virt(old) + off) as *mut u8, chunk.len()); }
        return Some(true);
    }
    let m = match allocate_user_frame() { Some(m) => m, None => return Some(false) };
    // SAFETY: `viejo` es el marco presente de la PTE leída arriba y `m` uno recién asignado
    // que nadie ve; `off + trozo.len()` no pasa de la página.
    unsafe {
        core::ptr::copy_nonoverlapping(phys_to_virt(old) as *const u8, m as *mut u8, PAGE_SIZE);
        core::ptr::copy_nonoverlapping(chunk.as_ptr(), (m + off) as *mut u8, chunk.len());
    }
    let g = pte_lock_leaf(cr3, aligned);
    if raw_pte(cr3, aligned) != Some(pte) {
        drop(g);
        free_user_frame(m);
        PTE_RACES.fetch_add(1, Ordering::Relaxed);
        return None;
    }
    // La copia ya no comparte nada: sin marca COW y, como antes, sin escritura.
    let flags = pte & PTE_FLAGS_MASK & !(COW_FLAG | COW_READ_ONLY);
    crate::mem::frames::retain(m);
    if map_page(cr3, aligned, m, flags).is_err() {
        drop(g);
        free_user_frame(m);
        return Some(false);
    }
    drop(g);
    // Fuera del cerrojo de PTE: el shootdown espera acuses.
    flush_tlb_page_en(cr3, aligned);
    // El original pierde la referencia de este espacio. Un marco NO rastreado
    // (cuenta 0) no se suelta: `fork` puede haberlo compartido sin cuenta (tabla
    // llena) y liberarlo dejaría al otro proceso con un marco ajeno; en el peor
    // caso se pierde una página.
    if count != 0 {
        if let Some(0) = crate::mem::frames::release(old) { free_page(old); }
    }
    POKE_COPIES.fetch_add(1, Ordering::Relaxed);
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
        let page_end = (va & !(PAGE_SIZE - 1)) + PAGE_SIZE;
        let n = (page_end - va).min(dst.len() - i);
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
