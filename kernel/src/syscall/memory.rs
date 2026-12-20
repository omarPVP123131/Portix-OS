//! Resto de llamadas de memoria: `mprotect`, `mremap`, `madvise`, `mlock*`, memfd, NUMA y `process_vm_*`.
//!
//! Separado de `syscall/mod.rs` sin cambios en el código (T-076).

use super::*;

pub(super) fn sys_mprotect(addr: usize, len: usize, prot: i32) -> i64 {
    if addr % 4096 != 0 { return -22; } // -EINVAL
    if len == 0 { return 0; }
    if (prot & !7) != 0 { return -22; } // -EINVAL
    // [CICLO 50 / T1c] Los binarios de distro no-PIE viven en 0x400000.. (por
    // debajo del userland nativo de Portix en 0x2000_0000): el límite inferior
    // es el espacio de usuario real, y ENOMEM se decide página a página (toda
    // la región debe estar mapeada para el proceso), como en Linux. Así el
    // RELRO de ld-musl (`mprotect(PROT_READ)` sobre .data.rel.ro) funciona.
    if addr < 0x1000 || addr.checked_add(len).map_or(true, |end| end > crate::process::USER_STACK_TOP) {
        return -12; // -ENOMEM
    }
    let pages = (len + 4095) / 4096;
    let proc = match process::process_memory() {
        Some(p) => p,
        None => return -3, // -ESRCH
    };
    for i in 0..pages {
        if i & 0xFF == 0xFF { paging::respirar(); } // [T-026]
        if !paging::pagina_del_proceso(proc.cr3, addr + i * 4096) {
            return -12; // -ENOMEM: página no mapeada para este proceso
        }
    }
    // [T-014b] MAP_SHARED de sólo lectura sobre fichero O_RDONLY: PROT_WRITE → EACCES (Linux).
    if prot & 2 != 0 && crate::mem::vmas::hay_compartido_en(proc.cr3, addr, addr + pages * 4096) { return -13; }
    match paging::mprotect_range(proc.cr3, addr, pages, prot) {
        Ok(()) => 0,
        Err(_) => -12,
    }
}

static MEMFD_COUNTER: core::sync::atomic::AtomicU32 = core::sync::atomic::AtomicU32::new(1);

pub(super) fn sys_memfd_create(name_ptr: usize, flags: u32) -> i64 {
    const VALID_FLAGS: u32 = MFD_CLOEXEC | MFD_ALLOW_SEALING;
    if (flags & !VALID_FLAGS) != 0 {
        return -22; // -EINVAL
    }
    if !verify_user_string(name_ptr, 256) {
        return -14; // -EFAULT
    }
    let mut name_buf = [0u8; 64];
    let name_len = match paging::copy_from_user(&mut name_buf, name_ptr, 64) {
        Ok(n) => n,
        Err(()) => return -14,
    };
    let actual_len = name_buf.iter().position(|&b| b == 0).unwrap_or(name_len);
    if actual_len == 0 {
        return -22; // -EINVAL
    }
    let proc = match process::current_process() {
        Some(p) => p,
        None => return -3,
    };

    let id = MEMFD_COUNTER.fetch_add(1, core::sync::atomic::Ordering::Relaxed);
    let mut path = [0u8; 64];
    let prefix = b"/tmp/.memfd_";
    path[..prefix.len()].copy_from_slice(prefix);
    let mut p_idx = prefix.len();
    let mut id_buf = [0u8; 10];
    let mut id_val = id;
    let mut id_len = 0;
    if id_val == 0 {
        id_buf[0] = b'0';
        id_len = 1;
    } else {
        while id_val > 0 {
            id_buf[id_len] = b'0' + (id_val % 10) as u8;
            id_val /= 10;
            id_len += 1;
        }
        id_buf[..id_len].reverse();
    }
    path[p_idx..p_idx + id_len].copy_from_slice(&id_buf[..id_len]);
    p_idx += id_len;

    let path_str = match core::str::from_utf8(&path[..p_idx]) {
        Ok(s) => s,
        Err(_) => return -14,
    };

    let create_res = vfs::with_ramfs(|ram| ram.create(path_str));
    if !create_res {
        return -12; // -ENOMEM
    }

    let mut info = process::FsFileInfo {
        ofd: file_locks::new_ofd(),
        path: [0; 256],
        path_len: p_idx,
        size: 0,
        flags: 0x0002, // O_RDWR
        pos: 0,
    };
    info.path[..p_idx].copy_from_slice(&path[..p_idx]);

    let mut entry = process::FdEntry::new(process::FdType::FsFile(info));
    if (flags & MFD_CLOEXEC) != 0 {
        entry.flags = 1;
    }
    match process::fd_alloc(proc, entry) {
        Some(fd) => fd as i64,
        None => -24, // -EMFILE
    }
}

pub(super) fn sys_membarrier(cmd: i32, flags: u32, cpu_id: i32) -> i64 {
    let _ = (flags, cpu_id);
    if cmd == MEMBARRIER_CMD_QUERY {
        return (MEMBARRIER_CMD_GLOBAL
            | MEMBARRIER_CMD_GLOBAL_EXPEDITED
            | MEMBARRIER_CMD_REGISTER_GLOBAL_EXPEDITED
            | MEMBARRIER_CMD_PRIVATE_EXPEDITED
            | MEMBARRIER_CMD_REGISTER_PRIVATE_EXPEDITED) as i64;
    }
    match cmd {
        MEMBARRIER_CMD_GLOBAL
        | MEMBARRIER_CMD_GLOBAL_EXPEDITED
        | MEMBARRIER_CMD_REGISTER_GLOBAL_EXPEDITED
        | MEMBARRIER_CMD_PRIVATE_EXPEDITED
        | MEMBARRIER_CMD_REGISTER_PRIVATE_EXPEDITED => {
            core::sync::atomic::fence(core::sync::atomic::Ordering::SeqCst);
            0
        }
        _ => -22, // -EINVAL
    }
}

pub(super) fn sys_mremap(old_address: usize, old_size: usize, new_size: usize, flags: i32, new_address: usize) -> i64 {
    let _ = new_address;
    if (old_address & 0xfff) != 0 || old_size == 0 || new_size == 0 {
        return -22; // -EINVAL
    }
    let proc = match process::process_memory() {
        Some(p) => p,
        None => return -12, // -ENOMEM
    };
    let cr3 = proc.cr3;
    let old_pages = (old_size + PAGE_SIZE - 1) / PAGE_SIZE;
    let new_pages = (new_size + PAGE_SIZE - 1) / PAGE_SIZE;

    if new_pages == old_pages {
        return old_address as i64;
    }

    if new_pages < old_pages {
        // Shrink mapping: unmap and free excess pages
        for idx in new_pages..old_pages {
            let vaddr = old_address + idx * PAGE_SIZE;
            if let Some((paddr, flags_p)) = paging::translate(cr3, vaddr) {
                // Quitar la traducción y esperar su shootdown antes de devolver
                // el marco al asignador.
                if paging::unmap_page(cr3, vaddr).is_ok()
                    && (flags_p & paging::USER != 0) && paging::is_dynamic_addr(paddr) {
                    paging::liberar_marco_usuario(paddr);
                }
            }
        }
        return old_address as i64;
    }

    // Expanding: una reserva perezosa/protegida ocupa espacio aunque no tenga
    // marco y translate() devuelva None. Mirar sólo páginas presentes permitía
    // crecer in-place sobre la VMA vecina y reemplazar sus PTE (T-006/GTK4).
    let mut contiguous = true;
    for idx in old_pages..new_pages {
        let vaddr = old_address + idx * PAGE_SIZE;
        let busy = paging::translate(cr3, vaddr).is_some()
            || paging::pte_cruda(cr3, vaddr).map_or(false, |pte| pte != 0);
        if busy {
            contiguous = false;
            break;
        }
    }

    if contiguous {
        for idx in old_pages..new_pages {
            let vaddr = old_address + idx * PAGE_SIZE;
            let page_frame = match alloc_page() {
                Some(p) => p,
                None => return -12, // -ENOMEM
            };
            if paging::map_page_user(cr3, vaddr, page_frame).is_err() {
                paging::free_page(page_frame);
                return -12;
            }
            // [T-224] Sin borrarla: `alloc_page` (`asignar_marco_usuario`) ya la da a cero.
        }
        // El espacio ampliado también deja de estar disponible para mmap(0).
        // Sin avanzar este high-water, el siguiente mmap devolvía old+old_size
        // y sustituía la primera página añadida por la reallocación (GTK4).
        proc.mmap_base = proc.mmap_base.max(old_address + new_pages * PAGE_SIZE);
        return old_address as i64;
    }

    if (flags & MREMAP_MAYMOVE) == 0 {
        return -12; // -ENOMEM
    }

    // [T-224] Como Linux, un origen que no está mapeado entero da EFAULT, y se
    // mira antes de reservar el destino. Antes se copiaba sin comprobarlo y un
    // hueco era un fallo de página en el núcleo. `is_user_range_safe` además
    // materializa las reservas perezosas del origen.
    let copy_bytes = old_size.min(new_size);
    if !paging::is_user_range_safe(old_address, copy_bytes) {
        return -14; // -EFAULT
    }

    // Allocate new region from proc.mmap_base
    let dest_base = proc.mmap_base;
    proc.mmap_base += new_pages * PAGE_SIZE;

    for idx in 0..new_pages {
        let vaddr = dest_base + idx * PAGE_SIZE;
        let page_frame = match alloc_page() {
            Some(p) => p,
            None => return -12,
        };
        if paging::map_page_user(cr3, vaddr, page_frame).is_err() {
            paging::free_page(page_frame);
            return -12;
        }
        // [T-224] Sin borrarla: `alloc_page` (`asignar_marco_usuario`) ya la da a cero.
    }

    // Copy old content into new region
    if !paging::is_user_range_writable(dest_base, copy_bytes) {
        return -14; // -EFAULT
    }
    // SAFETY: el origen `[old_address, +copy_bytes)` está presente y es de usuario en el CR3
    // cargado (`is_user_range_safe` arriba) y el destino, recién mapeado, escribible
    // (`is_user_range_writable`). Con el cerrojo grande, que `mremap` lleva siempre, nadie los
    // desmapea entretanto. `copy` admite solape.
    unsafe {
        core::ptr::copy(old_address as *const u8, dest_base as *mut u8, copy_bytes);
    }

    // Unmap old region
    for idx in 0..old_pages {
        let vaddr = old_address + idx * PAGE_SIZE;
        if let Some((paddr, flags_p)) = paging::translate(cr3, vaddr) {
            if paging::unmap_page(cr3, vaddr).is_ok()
                && (flags_p & paging::USER != 0) && paging::is_dynamic_addr(paddr) {
                paging::liberar_marco_usuario(paddr);
            }
        }
    }

    dest_base as i64
}

pub(super) fn sys_msync(addr: usize, len: usize, flags: i32) -> i64 {
    if (addr & 0xfff) != 0 {
        return -22; // -EINVAL
    }
    if (flags & !(MS_ASYNC | MS_INVALIDATE | MS_SYNC)) != 0 {
        return -22; // -EINVAL
    }
    if (flags & MS_ASYNC != 0) && (flags & MS_SYNC != 0) {
        return -22; // -EINVAL
    }
    if len == 0 {
        return 0;
    }
    if addr.checked_add(len).is_none() {
        return -22; // -EINVAL
    }

    let proc = match process::process_memory() {
        Some(p) => p,
        None => return -3,
    };

    let targets: alloc::vec::Vec<SharedMmapEntry> = {
        let guard = SHARED_MMAPS.lock();
        guard.iter()
            .filter(|e| e.pid == proc.pid && (e.flags & 0x01 != 0) && addr < e.vaddr + e.len && addr + len > e.vaddr)
            .cloned()
            .collect()
    };

    for target in targets {
        // [2.2.0] Con el offset del mapeo y sin alargar el fichero.
        flush_shared(&target, proc.cr3, addr.max(target.vaddr), (addr + len).min(target.vaddr + target.len));
    }

    sys_sync();
    0
}

/// [T-240] Techo canónico del espacio de usuario: un rango de `mincore` que lo
/// pasa es ENOMEM, como `access_ok` en Linux. No es `USER_STACK_TOP`: el vDSO
/// vive encima y `mincore` sobre él sigue respondiendo.
const MINCORE_USER_END: usize = 0x0000_8000_0000_0000;
/// [T-240] Resultados que se calculan y copian de una vez (uno por página).
const MINCORE_CHUNK: usize = 256;

/// mincore(2). [T-240] Por tramos de `MINCORE_CHUNK` páginas en la pila: antes
/// reservaba `len / 4096` bytes de golpe con `vec!` y una longitud enorme
/// (32 TiB → 8 GiB; la encontró el fuzzer de T-225) paraba el núcleo con
/// «memory allocation of N bytes failed». Como Linux, la residencia de las
/// páginas mapeadas que preceden a la primera sin mapear queda escrita.
pub(super) fn sys_mincore(addr: usize, len: usize, vec_ptr: usize) -> i64 {
    if (addr & 0xfff) != 0 {
        return -22; // -EINVAL
    }
    if len == 0 {
        return 0;
    }
    match addr.checked_add(len) {
        Some(end) if end <= MINCORE_USER_END => {}
        _ => return -12, // -ENOMEM: el rango sale del espacio de usuario
    }
    let pages = len.div_ceil(4096);
    if !verify_user_buffer(vec_ptr, pages) {
        return -14; // -EFAULT
    }
    let proc = match process::current_process() {
        Some(p) => p,
        None => return -14,
    };
    let cr3 = proc.cr3;
    let mut chunk = [0u8; MINCORE_CHUNK];
    let mut done = 0;
    while done < pages {
        let count = (pages - done).min(MINCORE_CHUNK);
        match mincore_chunk(cr3, addr + done * 4096, &mut chunk[..count]) {
            Ok(()) => {}
            Err(resident_prefix) => {
                let _ = paging::copy_to_user(vec_ptr + done, &chunk[..resident_prefix]);
                return -12; // -ENOMEM
            }
        }
        if paging::copy_to_user(vec_ptr + done, &chunk[..count]).is_err() {
            return -14;
        }
        done += count;
    }
    0
}

/// [T-240] Residencia de `out.len()` páginas desde `start`. `Err(n)` si la
/// página `n` no está mapeada (las `n` anteriores ya están en `out`).
fn mincore_chunk(cr3: u64, start: usize, out: &mut [u8]) -> Result<(), usize> {
    for (i, item) in out.iter_mut().enumerate() {
        let vaddr = start + i * 4096;
        // [Fase6 / Mesa25] Semántica Linux de mincore(2): devuelve -ENOMEM si
        // ALGUNA página del rango no está mapeada ("addr..addr+len-1 contained
        // unmapped memory"). Mesa25 llama a mincore sobre la página 0 para
        // decidir si `wl_egl_window->version` (=3) es dereferenceable; si el
        // mincore tiene ÉXITO, Mesa trata el 3 como puntero a wl_surface y
        // `wl_proxy_create_wrapper(0x3)` revienta en libwayland-client con
        // #PF CR2=0x1B. En Linux real mincore(0) falla con ENOMEM y Mesa lee
        // correctamente `window->surface`. Un PTE nulo (Some(0)) o una tabla
        // ausente (None) = página no mapeada.
        match paging::pte_cruda(cr3, vaddr) {
            None | Some(0) => return Err(i),
            Some(p) => {
                // Bit de residencia: presente y materializada = 1; perezosa
                // (lazy) o protegida (mprotect) = 0, como Linux.
                *item = if !paging::es_perezosa(p) && !paging::es_protegida(p) {
                    1
                } else {
                    0
                };
            }
        }
    }
    Ok(())
}

pub(super) fn sys_madvise(addr: usize, len: usize, advice: i32) -> i64 {
    if (addr & 0xfff) != 0 {
        return -22; // -EINVAL
    }
    if advice < 0 || advice > 19 {
        return -22; // -EINVAL
    }
    if len == 0 {
        return 0;
    }
    if advice == MADV_DONTNEED {
        let proc = match process::process_memory() {
            Some(p) => p,
            None => return -12,
        };
        let cr3 = proc.cr3;
        let pages = (len + 4095) / 4096;
        for i in 0..pages {
            let vaddr = addr + i * 4096;
            if i & 0xFF == 0xFF { paging::respirar(); } // [T-026]
            if let Some((paddr, flags)) = paging::translate(cr3, vaddr) {
                if flags & paging::USER != 0 {
                    // [b191 / T-014] Semántica Linux: la página privada vuelve a ser una
                    // reserva perezosa (se libera el marco; el siguiente acceso lee ceros).
                    // Páginas no dinámicas: se limpian en el sitio como antes.
                    // [2.2.0] Las COW también vuelven a ser reserva: soltar el marco
                    // sólo baja su cuenta (el otro proceso lo conserva). Antes se
                    // dejaban intactas (no son escribibles) y seguían leyendo los
                    // datos viejos en vez de ceros; desde que fork comparte con COW
                    // el montículo y mmap, eso era cualquier página tras un fork.
                    if paging::is_dynamic_addr(paddr) {
                        // [T-036] Vale tanto para la página escribible (PROT_READ|WRITE) como
                        // para la de sólo lectura: la protección de la reserva resultante se
                        // deduce de la entrada actual, no se fija a lectura+escritura.
                        let escribible = flags & paging::WRITABLE != 0
                            || (flags & paging::COW_FLAG != 0 && flags & paging::COW_READ_ONLY == 0);
                        let mut prot = if escribible { 1u32 | 2 } else { 1 };
                        if flags & paging::NO_EXECUTE == 0 { prot |= 4; }
                        // Retirar la PTE y completar el shootdown antes de que
                        // el marco pueda volver al asignador. Si no hay acuse,
                        // paging se detiene en fail-closed y el marco no se libera.
                        if paging::unmap_page(cr3, vaddr).is_err() { return -12; }
                        paging::liberar_marco_usuario(paddr);
                        if paging::mapear_perezosa(cr3, vaddr, prot).is_err() { return -12; }
                    } else if flags & paging::WRITABLE != 0 {
                        // SAFETY: `translate` acaba de dar `vaddr` (alineada a 4 KiB) presente, de usuario y
                        // escribible en `cr3`, que es el cargado (el del proceso en curso); con el cerrojo grande
                        // nadie la desmapea antes de borrarla.
                        unsafe { core::ptr::write_bytes(vaddr as *mut u8, 0, 4096); }
                    }
                }
            } else if let Some(pte) = paging::pte_cruda(cr3, vaddr) {
                // [T-036] Página PROTEGIDA con marco (PROT_NONE/PROT_READ): no está
                // PRESENTE, así que `translate` devuelve None y el MADV_DONTNEED se
                // ignoraba; el contenido seguía ahí al volver a permitir el acceso
                // (se observaba 77 en vez de 0). Se libera el marco y se deja una
                // reserva perezosa con la MISMA protección.
                if paging::es_protegida(pte) {
                    let prot = paging::prot_guardada(pte);
                    let p = (pte & paging::PTE_ADDR_MASK) as usize;
                    if paging::unmap_page(cr3, vaddr).is_err() { return -12; }
                    if paging::is_dynamic_addr(p) { paging::liberar_marco_usuario(p); }
                    if paging::mapear_perezosa(cr3, vaddr, prot).is_err() { return -12; }
                }
            }
        }
    }
    0
}

/// [2.2.0] Rango de páginas de `mlock`/`munlock`/`mlock2`: `addr` se redondea
/// hacia abajo y el final hacia arriba (Linux); desbordar es -EINVAL.
fn mlock_bounds(addr: usize, len: usize) -> Result<(usize, usize), i64> {
    let ini = addr & !0xfff;
    let end = addr.checked_add(len).and_then(|f| f.checked_add(0xfff)).ok_or(-22i64)? & !0xfff;
    Ok((ini, end))
}

/// [2.2.0] Comprueba que todo el rango pertenece al proceso (-ENOMEM si no,
/// como Linux) y, si `populate`, materializa las reservas perezosas. Portix no
/// tiene swap: una página presente ya no puede salir de la memoria, así que
/// fijarla es traerla (antes devolvía 0 sin mirar si había algo mapeado).
fn mlock_range(addr: usize, len: usize, populate: bool) -> i64 {
    if len == 0 { return 0; }
    let (ini, end) = match mlock_bounds(addr, len) { Ok(r) => r, Err(e) => return e };
    if end > 0x0000_8000_0000_0000 { return -12; }
    let cr3 = match process::process_memory() { Some(p) => p.cr3, None => return -12 };
    let mut va = ini;
    while va < end {
        if !paging::pagina_del_proceso(cr3, va) { return -12; } // -ENOMEM
        va += PAGE_SIZE;
    }
    if populate {
        let mut va = ini;
        while va < end {
            if paging::pte_cruda(cr3, va).map_or(false, paging::es_perezosa) {
                let _ = paging::materializar_perezosa(cr3, va, false); // PROT_NONE: se queda reservada
            }
            va += PAGE_SIZE;
        }
    }
    0
}

pub(super) fn sys_mlock(addr: usize, len: usize) -> i64 {
    mlock_range(addr, len, true)
}

pub(super) fn sys_munlock(addr: usize, len: usize) -> i64 {
    mlock_range(addr, len, false)
}

pub(super) fn sys_mlockall(flags: i32) -> i64 {
    // Linux: 0, bits desconocidos o MCL_ONFAULT solo son -EINVAL.
    if flags == 0 || (flags & !(MCL_CURRENT | MCL_FUTURE | MCL_ONFAULT)) != 0 || flags == MCL_ONFAULT {
        return -22; // -EINVAL
    }
    // Sin swap, lo presente ya está fijado; las reservas perezosas se traen al
    // primer acceso (el comportamiento de MCL_ONFAULT).
    0
}

pub(super) fn sys_munlockall() -> i64 {
    0
}

pub(super) fn sys_memfd_secret(flags: u32) -> i64 {
    if (flags & !1) != 0 {
        return -22; // -EINVAL
    }
    let proc = match process::current_process() {
        Some(p) => p,
        None => return -9,
    };
    static SECRET_COUNTER: core::sync::atomic::AtomicU32 = core::sync::atomic::AtomicU32::new(1);
    let id = SECRET_COUNTER.fetch_add(1, core::sync::atomic::Ordering::Relaxed);
    let mut name = [0u8; 256];
    let prefix = b"/tmp/memfd_secret_";
    name[..prefix.len()].copy_from_slice(prefix);
    let digit = b'0' + ((id % 10) as u8);
    name[prefix.len()] = digit;
    let actual_len = prefix.len() + 1;
    let name_str = match core::str::from_utf8(&name[..actual_len]) {
        Ok(s) => s,
        Err(_) => return -22,
    };

    vfs::with_ramfs(|ram| {
        let _ = ram.create(name_str);
    });

    let info = process::FsFileInfo {
        ofd: file_locks::new_ofd(),
        path: name,
        path_len: actual_len,
        size: 0,
        pos: 0,
        flags: 2, // O_RDWR
    };
    let mut entry = process::FdEntry::new(process::FdType::FsFile(info));
    if (flags & 1) != 0 {
        entry.flags |= 1; // FD_CLOEXEC
    }
    match process::fd_alloc(proc, entry) {
        Some(fd) => fd as i64,
        None => -24, // -EMFILE
    }
}

/// [T-172] process_madvise: primero el acceso al objetivo, como Linux
/// (`mm_access` con PTRACE_MODE_READ, la regla de leer de `process_access`, y
/// CAP_SYS_NICE, es decir root, si no es el propio proceso): pid muerto,
/// ESRCH; sin permiso, EPERM. Después, EINVAL con cualquier consejo: Linux
/// acepta MADV_WILLNEED, MADV_COLD, MADV_PAGEOUT y MADV_COLLAPSE, y Portix no
/// aplica ninguno a otro espacio de direcciones (no hay swap, ni listas LRU,
/// ni páginas enormes transparentes); el que llama sabe así que no se hizo.
/// Antes no miraba el acceso y devolvía la suma de longitudes sin hacer nada.
pub(super) fn sys_process_madvise(pidfd: i32, _iov_ptr: usize, _vlen: usize, _advice: i32, flags: u32) -> i64 {
    if flags != 0 {
        return -22; // -EINVAL
    }
    if pidfd < 0 || pidfd as usize >= process::MAX_FDS {
        return -9; // -EBADF
    }
    let proc = match process::current_process() {
        Some(p) => p,
        None => return -9,
    };
    let fde = match process::fd_get(proc, pidfd as usize) {
        Some(e) => e,
        None => return -9,
    };
    let target_pid = match fde.fd_type {
        process::FdType::PidFd(p) => p as u64,
        _ => return -9, // -EBADF
    };
    if let Err(e) = process_access::check(target_pid, process_access::Mode::Read) {
        return e;
    }
    let same_one = process::process_by_pid(target_pid).map(|t| t.tgid) == Some(process::tgid_actual());
    if !same_one && process::current_euid() != 0 {
        return -1; // -EPERM: CAP_SYS_NICE
    }
    -22 // -EINVAL: ningún consejo se aplica (ver arriba)
}

pub(super) fn sys_process_mrelease(pidfd: i32, flags: u32) -> i32 {
    if flags != 0 { return -22; } // -EINVAL
    if pidfd < 0 || pidfd as usize >= process::MAX_FDS { return -9; } // -EBADF
    let cur_proc = match process::current_process() {
        Some(p) => p,
        None => return -9,
    };
    let fde = match process::fd_get(cur_proc, pidfd as usize) {
        Some(e) => e,
        None => return -9,
    };
    let target_pid = match fde.fd_type {
        process::FdType::PidFd(p) => p as u64,
        _ => return -9, // -EBADF
    };
    if let Some(snap) = process::get_process_snapshot(target_pid) {
        if snap.state != process::ProcessState::Dead && snap.state != process::ProcessState::Zombie {
            return -16; // -EBUSY
        }
    } else {
        return -3; // -ESRCH
    }
    0
}

/// [2.2.0] Politica NUMA real por proceso (`numa.rs`).
pub(super) fn sys_set_mempolicy(mode: i32, nmask_ptr: usize, maxnode: usize) -> i32 {
    numa::set_mempolicy(mode, nmask_ptr, maxnode)
}

pub(super) fn sys_get_mempolicy(mode_ptr: usize, nmask_ptr: usize, maxnode: usize, addr: usize, flags: u32) -> i32 {
    numa::get_mempolicy(mode_ptr, nmask_ptr, maxnode, addr, flags)
}

pub(super) fn sys_mlock2(start: usize, len: usize, flags: i32) -> i32 {
    const MLOCK_ONFAULT: i32 = 1;
    if (flags & !MLOCK_ONFAULT) != 0 {
        return -22; // -EINVAL
    }
    mlock_range(start, len, flags & MLOCK_ONFAULT == 0) as i32
}

pub(super) fn sys_migrate_pages(pid: i32, maxnode: usize, old_nodes_ptr: usize, new_nodes_ptr: usize) -> i64 {
    numa::migrate_pages(pid, maxnode, old_nodes_ptr, new_nodes_ptr)
}

pub(super) fn sys_move_pages(pid: i32, count: usize, pages_ptr: usize, nodes_ptr: usize, status_ptr: usize, flags: i32) -> i64 {
    numa::move_pages(pid, count, pages_ptr, nodes_ptr, status_ptr, flags)
}

pub(super) fn sys_set_mempolicy_home_node(start: usize, len: usize, home_node: u64, flags: u64) -> i32 {
    numa::set_mempolicy_home_node(start, len, home_node, flags)
}

pub(super) fn sys_cachestat(fd: i32, cstat_range_ptr: usize, cstat_ptr: usize, flags: u32) -> i32 {
    if fd < 0 || fd as usize >= process::MAX_FDS {
        return -9; // -EBADF
    }
    let proc = match process::current_process() {
        Some(p) => p,
        None => return -9,
    };
    if process::fd_get(proc, fd as usize).is_none() {
        return -9;
    }
    if cstat_range_ptr == 0 || !verify_user_buffer(cstat_range_ptr, 16) ||
       cstat_ptr == 0 || !verify_user_buffer(cstat_ptr, 40) {
        return -14; // -EFAULT
    }
    if flags != 0 {
        return -22; // -EINVAL
    }
    let cstat_data = [1u64, 0u64, 0u64, 0u64, 0u64];
    let bytes = crate::mem::plain::as_bytes(&cstat_data);
    if paging::copy_to_user(cstat_ptr, bytes).is_err() {
        return -14;
    }
    0
}

pub(super) fn sys_process_vm_readv(pid: i32, lvec_ptr: usize, liovcnt: usize, rvec_ptr: usize, riovcnt: usize, flags: u64) -> i64 {
    remote_vm::process_vm_rw(pid, lvec_ptr, liovcnt, rvec_ptr, riovcnt, flags, false)
}

pub(super) fn sys_process_vm_writev(pid: i32, lvec_ptr: usize, liovcnt: usize, rvec_ptr: usize, riovcnt: usize, flags: u64) -> i64 {
    remote_vm::process_vm_rw(pid, lvec_ptr, liovcnt, rvec_ptr, riovcnt, flags, true)
}
