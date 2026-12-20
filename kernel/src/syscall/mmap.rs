//! Memoria del proceso: `brk`, `mmap`, `munmap` y las proyecciones compartidas.
//!
//! Separado de `syscall/mod.rs` sin cambios en el código (T-076).

use super::*;

// ── SYS_BRK ──────────────────────────────────────────────────────────────

pub(super) fn sys_brk(addr: usize) -> i64 {
    let proc = match process::process_memory() {
        Some(p) => p,
        None    => return -3,
    };
    if addr == 0 { return proc.program_break as i64; }
    // Enforce bounds: heap cannot grow into device space or kernel space
    if addr < process::PROGRAM_BREAK_BASE || addr > 0x3F00_0000_0000 {
        return proc.program_break as i64;
    }

    let cr3         = proc.cr3;
    let current_end = proc.program_break_end;
    let new_brk     = addr.max(process::PROGRAM_BREAK_BASE);

    if new_brk > current_end {
        let start_page = (current_end + PAGE_SIZE - 1) & !(PAGE_SIZE - 1);
        let end_page   = (new_brk   + PAGE_SIZE - 1) & !(PAGE_SIZE - 1);
        let pages      = (end_page - start_page) / PAGE_SIZE;
        for i in 0..pages {
            let vaddr = start_page + i * PAGE_SIZE;
            let paddr = match alloc_page() {
                Some(p) => p,
                None    => {
                    if serial::trace_enabled() { serial::write_str("[SYS] BRK: OOM\n"); }
                    return proc.program_break as i64;
                }
            };
            if paging::map_page_user(cr3, vaddr, paddr).is_err() {
                return proc.program_break as i64;
            }
        }
        proc.program_break_end = end_page;
    } else if new_brk < current_end {
        let unmap_start = (new_brk + PAGE_SIZE - 1) & !(PAGE_SIZE - 1);
        let unmap_end = (current_end + PAGE_SIZE - 1) & !(PAGE_SIZE - 1);
        let mut vaddr = unmap_start;
        while vaddr < unmap_end {
            let _ = paging::unmap_page(cr3, vaddr);
            vaddr += PAGE_SIZE;
        }
        proc.program_break_end = unmap_start;
    } else if new_brk < process::PROGRAM_BREAK_BASE {
        return -12;
    }

    proc.program_break = new_brk;
    // [CIERRE B-3] Sin traza serial por cada `brk`: a 115200 baudios costaba
    // más que la propia syscall y era la mayor parte de los ~45 730 ciclos de
    // `alloc+free` medidos por portix-bench. Las ampliaciones reales de la
    // arena (nuevas páginas) sí se registran para auditoría.
    if new_brk > current_end && serial::trace_enabled() {
        { let _linea = crate::drivers::serial::bloque(); // [2.2.0] una sola linea en la serie
            serial::write_str("[SYS] BRK arena → ");
            serial::write_hex(proc.program_break_end);
            serial::write_str("\n");
        }
    }

    new_brk as i64
}

// ── SYS_MMAP & Shared Memory Structures ───────────────────────────────────

#[derive(Clone)]
pub struct SharedMmapEntry {
    pub pid: u64,
    pub vaddr: usize,
    pub len: usize,
    pub fd: i32,
    pub flags: u32,
    pub path: [u8; 256],
    pub path_len: usize,
    pub is_ramfile: bool,
    /// [2.2.0] Posición en el fichero que corresponde a `vaddr` (el `offset`
    /// de mmap). Antes se suponía 0 y un mapeo con offset se escribía de vuelta
    /// al principio del fichero.
    pub offset: u64,
}

/// [2.2.0] Entradas vivas de SHARED_MMAPS (/proc/smp, `tablas:`).
pub fn shared_mmaps_vivas() -> usize { SHARED_MMAPS.lock().len() }

pub(super) static SHARED_MMAPS: crate::arch::Spinlock<alloc::vec::Vec<SharedMmapEntry>> =
    crate::arch::Spinlock::new(alloc::vec::Vec::new());

/// fork conserva también los metadatos de escritura de vuelta/desmapeo. Las
/// páginas memfd se comparten por shared_pages; estos registros gobiernan la
/// sincronización con el archivo cuando el último proceso desmapea.
pub(crate) fn duplicar_shared_mmaps(parent_pid: u64, child_pid: u64) {
    let mut nuevos = alloc::vec::Vec::new();
    {
        let tabla = SHARED_MMAPS.lock();
        for e in tabla.iter().filter(|e| e.pid == parent_pid) {
            let mut copia = e.clone();
            copia.pid = child_pid;
            nuevos.push(copia);
        }
    }
    if !nuevos.is_empty() { SHARED_MMAPS.lock().extend(nuevos); }
}

/// [2.2.0] Escribe de vuelta `[ini, fin)` de un `MAP_SHARED` de fichero leyendo
/// la memoria del espacio `cr3` (no hace falta que sea el cargado). No alarga
/// el fichero: como en Linux, lo mapeado más allá del final no se escribe.
pub(super) fn volcar_shared(e: &SharedMmapEntry, cr3: u64, ini: usize, fin: usize) {
    if e.flags & 0x01 == 0 || !e.is_ramfile || fin <= ini { return; }
    let ruta = match core::str::from_utf8(&e.path[..e.path_len]) { Ok(s) => s, Err(_) => return };
    let tam = match crate::drivers::storage::vfs::tam_fs(ruta) { Some(t) => t as u64, None => return };
    let mut buf = alloc::vec![0u8; PAGE_SIZE];
    let mut v = ini;
    while v < fin {
        let hasta = ((v & !(PAGE_SIZE - 1)) + PAGE_SIZE).min(fin);
        let pos = e.offset + (v - e.vaddr) as u64;
        if pos >= tam { break; }
        let n = ((hasta - v) as u64).min(tam - pos) as usize;
        if paging::read_remote(cr3, v, &mut buf[..n]) {
            let _ = crate::drivers::storage::vfs::escribir_fs(ruta, pos, &buf[..n]);
        }
        v = hasta;
    }
}

/// [2.2.0] Al morir el espacio de direcciones de `pid` (`exit` o `execve`):
/// escribe de vuelta sus `MAP_SHARED` de fichero y borra todos sus registros.
pub(crate) fn cerrar_shared_mmaps(pid: u64, cr3: u64) {
    let suyos: alloc::vec::Vec<SharedMmapEntry> = {
        let mut tabla = SHARED_MMAPS.lock();
        let suyos = tabla.iter().filter(|e| e.pid == pid).cloned().collect();
        tabla.retain(|e| e.pid != pid);
        suyos
    };
    for e in &suyos { volcar_shared(e, cr3, e.vaddr, e.vaddr + e.len); }
}

/// [CICLO 50 / T1b] Lee `kbuf.len()` bytes de un descriptor de fichero regular
/// (RamFS o FAT32) a partir de `offset`, sin tocar la posición del descriptor.
/// Es el lector que usa `mmap` para los mapeos respaldados por fichero: los
/// cargadores dinámicos (ld-musl) mapean cada PT_LOAD con su propio offset.
fn leer_fd_en(entry: &process::FdEntry, offset: usize, kbuf: &mut [u8]) -> Result<usize, i64> {
    match &entry.fd_type {
        process::FdType::FsFile(info) => {
            let path_str = core::str::from_utf8(&info.path[..info.path_len]).map_err(|_| -22i64)?;
            crate::drivers::storage::vfs::leer_fs(path_str, offset as u64, kbuf)
                .map_err(|_| -5i64)
        }
        _ => Err(-19), // -ENODEV: no es un fichero mapeable
    }
}

/// Obtiene la página física común de un memfd. El candidato se rellena desde
/// el archivo ANTES de publicarlo; una segunda CPU nunca ve una página a medias.
fn pagina_memfd_compartida(entry: &process::FdEntry, pagina: u64) -> Result<usize, i64> {
    let info = match &entry.fd_type {
        process::FdType::FsFile(info) => info,
        _ => return Err(-19),
    };
    let ruta = &info.path[..info.path_len];
    if let Some(p) = crate::mem::shared_pages::buscar(ruta, pagina) { return Ok(p); }

    let nuevo = alloc_page().ok_or(-12i64)?;
    // [T-224] Sin borrarlo aquí: `alloc_page` (`asignar_marco_usuario`) ya lo da a cero.
    let dst = paging::phys_to_virt(nuevo) as *mut u8;
    let mut temp = [0u8; 256];
    let mut hecho = 0usize;
    while hecho < PAGE_SIZE {
        let n = match leer_fd_en(entry, pagina as usize * PAGE_SIZE + hecho, &mut temp) {
            Ok(n) => n,
            Err(e) => { paging::liberar_marco_usuario(nuevo); return Err(e); }
        };
        if n == 0 { break; }
        // SAFETY: `dst` es el alias de núcleo de una página de 4 KiB recién asignada que nadie
        // más ve aún; `hecho` avanza de 256 en 256 mientras `n == temp.len()`, así que
        // `hecho + n <= PAGE_SIZE`. `temp` es local: no se solapan.
        unsafe { core::ptr::copy_nonoverlapping(temp.as_ptr(), dst.add(hecho), n); }
        hecho += n;
        if n < temp.len() { break; }
    }

    match crate::mem::shared_pages::insertar(ruta, pagina, nuevo) {
        Ok(p) => Ok(p),
        Err(existente) => {
            // Otro CPU publicó primero; el candidato no tiene referencias.
            paging::liberar_marco_usuario(nuevo);
            Ok(existente)
        }
    }
}

struct DrmMmapGuard {
    pages: alloc::vec::Vec<usize>,
    cr3: u64,
    base: usize,
    instaladas: usize,
    armado: bool,
}

impl Drop for DrmMmapGuard {
    fn drop(&mut self) {
        if !self.armado { return; }
        for i in 0..self.instaladas {
            let _ = paging::unmap_page(self.cr3, self.base + i * PAGE_SIZE);
        }
        for &page in &self.pages { paging::liberar_marco_usuario(page); }
    }
}

/// `mmap(addr, len, prot, flags, fd, offset)` con semántica Linux suficiente
/// para cargadores dinámicos:
///  * `MAP_FIXED` (0x10) sustituye lo que hubiera en el rango: las páginas ya
///    presentes se conservan físicamente y se ponen a cero (contenido nuevo),
///    las ausentes se asignan. Así `ld-musl` puede mapear PT_LOAD encima de la
///    reserva PROT_NONE inicial y el .bss anónimo sobre la cola del fichero.
///  * `offset` debe ser múltiplo de página (EINVAL si no) y se respeta de
///    verdad: se copia `fichero[offset .. offset+len]` al rango mapeado.
///  * `prot` se acepta (EINVAL si tiene bits desconocidos) y SE APLICA (T1b.2):
///    las páginas se crean RW+NX para volcar el contenido y al final se ajustan
///    con `mprotect_range(prot)`: PROT_EXEC quita NX, sin PROT_WRITE se retira
///    W. Limitación conocida: PROT_NONE queda legible (no escribible, no
///    ejecutable) porque la PTE sigue presente.
/// [T-026] Perfil (ciclos TSC acumulados) del bucle de páginas de `sys_mmap`:
/// 0 pte_cruda/unmap, 1 translate+mprotect, 2 copy_to_user(cero), 3 translate+alloc_page,
/// 4 map_page_user, 5 nº páginas sustituidas, 6 nº páginas nuevas.
#[allow(clippy::declare_interior_mutable_const)]
const CERO_U64: core::sync::atomic::AtomicU64 = core::sync::atomic::AtomicU64::new(0);
pub static MMAP_PERFIL: [core::sync::atomic::AtomicU64; 7] = [CERO_U64; 7];

pub(super) fn sys_mmap(addr: usize, len: usize, prot: u32, flags: u32, fd: i32, offset: i64) -> i64 {
    const MAP_SHARED: u32 = 0x01;
    const MAP_FIXED: u32 = 0x10;
    const MAP_ANONYMOUS: u32 = 0x20;
    const MAP_POPULATE: u32 = 0x8000;
    // [b191 / T-014] Hasta 2 GiB por mapeo: las reservas anónimas son perezosas (sólo
    // tablas de páginas: 2 GiB = 8 MiB de tablas); ENOMEM por encima, como Linux sin RAM.
    if len == 0 { return -22; }
    if len > 0x8000_0000 { return -12; }
    if (prot & !0x7) != 0 { return -22; }
    if offset < 0 || (offset as usize) % PAGE_SIZE != 0 { return -22; }
    let fixed = (flags & MAP_FIXED) != 0;
    if fixed && addr == 0 { return -22; }
    let con_fichero = (flags & MAP_ANONYMOUS) == 0;
    if con_fichero && fd < 0 { return -9; }

    let proc = match process::process_memory() {
        Some(p) => p,
        None    => return -3,
    };

    // El descriptor se valida ANTES de tocar el espacio de direcciones.
    let fd_entry = if con_fichero {
        if (fd as usize) >= process::MAX_FDS { return -9; }
        match process::fd_get(&proc, fd as usize) {
            Some(e) => Some(e.clone()),
            None => return -9,
        }
    } else { None };
    if let Some(e) = &fd_entry {
        match &e.fd_type {
            process::FdType::FsFile(_) => {}
            process::FdType::Device(info) if info.dev_type == process::DeviceType::Drm => {}
            process::FdType::Device(info) if info.dev_type == process::DeviceType::Null => {
                // [HITO2-DIAG] mmap del stub /dev/udmabuf (fase6): ¿Mesa
                // mapea el ctrl fd tras el open? Comportamiento = ENODEV.
                serial::write_str("[NULL-MMAP] fd=");
                serial::write_usize(fd as usize);
                serial::write_str(" len=");
                serial::write_usize(len);
                serial::write_str("\n");
                return -19; // -ENODEV
            }
            _ => return -19, // -ENODEV
        }
    }
    let es_drm = fd_entry.as_ref().map_or(false, |e| match &e.fd_type {
        process::FdType::Device(info) => info.dev_type == process::DeviceType::Drm,
        _ => false,
    });
    if es_drm && ((flags & MAP_SHARED) == 0 || prot != 3 || fixed) { return -22; }
    let mut drm_guard = if es_drm {
        match crate::drivers::gpu::drm_device::retain_mapping(offset as u64, len) {
            Ok(pages) => Some(DrmMmapGuard { pages, cr3: 0, base: 0, instaladas: 0, armado: true }),
            Err(e) => return e,
        }
    } else { None };
    // [T-006] wl_shm exige páginas comunes en memfd escriturable, no copias
    // privadas sincronizadas en munmap. MAP_FIXED queda explícitamente fuera
    // de este primer camino en vez de conservar semántica incorrecta.
    // [HITO2] CUALQUIER memfd (también MAP_PRIVATE/PROT_READ) mapea sus
    // páginas comunes: el camino perezoso registra el VMA por RUTA y lo lee
    // del VFS en el #PF, pero un memfd NO vive en el VFS (su contenido está
    // en shared_pages). mmap(PROT_READ, MAP_PRIVATE, fd_de_memfd) devolvía
    // ceros y xkbcommon no compilaba el keymap de wl_keyboard: GTK4 y SDL2
    // perdían TODAS las teclas (eventos=0) y sólo los clientes de codigos
    // crudos funcionaban.
    let memfd_compartido = fd_entry.as_ref().map_or(false, |e| match &e.fd_type {
        process::FdType::FsFile(info) => crate::mem::shared_pages::es_memfd(&info.path[..info.path_len]),
        _ => false,
    });
    if memfd_compartido && fixed { return -22; }

    let pages = (len + PAGE_SIZE - 1) / PAGE_SIZE;
    let cr3 = proc.cr3;
    let mut desde_base = addr == 0;
    if !desde_base {
        let a = addr & !(PAGE_SIZE - 1);
        if fixed && a != addr { return -22; } // MAP_FIXED exige alineación exacta
        // [Fase B.4] El umbral bajo ya no es 0x20000000 (origen histórico del
        // userland Rust): el único límite inferior es la zona de arranque
        // 0–0x200000 (`ZONAS_IDENTIDAD_RESERVADAS`), como `mmap_min_addr`.
        if a < 0x20_0000 || a.checked_add(pages * PAGE_SIZE).map_or(true, |end| end >= 0x0000_8000_0000_0000) {
            if fixed { return -22; }
            desde_base = true; // pista inválida: se ignora (semántica Linux)
        } else if !paging::rango_usuario_permitido(a, a + pages * PAGE_SIZE) {
            // [CICLO 49 / Fase A] ni sobre la ventana MMIO/LFB ni sobre el back buffer
            if fixed { return -22; }
            desde_base = true;
        } else if !fixed && (0..pages).any(|i| paging::pagina_del_proceso(cr3, a + i * PAGE_SIZE)) {
            // Pista sobre un rango ya ocupado: sin MAP_FIXED, Linux elige otra
            // dirección en vez de pisar el mapeo existente.
            desde_base = true;
        }
    }
    let aligned_addr = if desde_base {
        let base = proc.mmap_base;
        if base.checked_add(pages * PAGE_SIZE).map_or(true, |end| end >= 0x0000_8000_0000_0000) {
            return -12;
        }
        proc.mmap_base += pages * PAGE_SIZE;
        base
    } else {
        let pista = addr & !(PAGE_SIZE - 1);
        // [T-006/llvmpipe] Una pista no fija también consume espacio por encima
        // del high-water. Si no se avanza, el siguiente mmap(0) —o una pista
        // ocupada que vuelve a la base— reutiliza esta misma dirección y pisa el
        // mapping anterior. LLVM separa así sus bloques de código y RO-data;
        // solaparlos hacía que el mprotect(PROT_READ) de RO-data aplicara NX al
        // código JIT que acababa de quedar RX.
        if !fixed { proc.mmap_base = proc.mmap_base.max(pista + pages * PAGE_SIZE); }
        pista
    };
    if let Some(guard) = &mut drm_guard {
        guard.cr3 = cr3;
        guard.base = aligned_addr;
    }

    // [b191 / T-014] Anónimo privado sin MAP_POPULATE: reserva perezosa, sin marcos.
    // Un mapeo presente previo (MAP_FIXED) se libera; una reserva previa se sustituye.
    // [T-014b] También los mapeos PRIVADOS de fichero: el contenido se lee en el #PF
    // (`mem::vmas`). MAP_SHARED sigue siendo ansioso (tiene escritura de vuelta).
    // MAP_SHARED de sólo lectura sobre fichero (la JVM mapea así `modules`, 134 MB):
    // también perezoso, nada que escribir de vuelta.
    let compartido_ro = (flags & MAP_SHARED) != 0 && con_fichero && (prot & 2) == 0;
    let perezoso = ((flags & MAP_SHARED) == 0 || compartido_ro) && (flags & MAP_POPULATE) == 0;
    if perezoso {
        crate::mem::vmas::recortar(cr3, aligned_addr, aligned_addr + pages * PAGE_SIZE);
        if let Some(e) = &fd_entry {
            if let process::FdType::FsFile(info) = &e.fd_type {
                crate::mem::vmas::registrar(cr3, aligned_addr, aligned_addr + pages * PAGE_SIZE, &info.path[..info.path_len], offset as u64, compartido_ro);
            }
        }
        // [T-026 / T-043] Este bucle costaba 213 ms seguidos con IF=0 (medido en
        // `respirar()` con símbolos: `peor_tramo_us 212912 en mod.rs`). La causa
        // no era el recorrido de tablas, eran los **shootdowns de TLB por
        // página**: cada `unmap_page` invalidaba en el otro núcleo y esperaba
        // acuse (~830 µs bajo TCG), y el `mapear_perezosa` siguiente volvía a
        // invalidar. Ahora se invalida UNA vez por tanda de 128 páginas y los
        // marcos se liberan DESPUÉS del shootdown, así que ningún otro núcleo
        // puede reutilizar un marco cuya traducción vieja siga en su TLB.
        let mut lib: [usize; 128] = [0; 128];
        let mut n_lib = 0usize;
        paging::inicio_lote_tlb();
        for i in 0..pages {
            if i != 0 && i & 0x7F == 0 {
                paging::fin_lote_tlb();
                for k in 0..n_lib { paging::liberar_marco_usuario(lib[k]); }
                n_lib = 0;
                paging::respirar();
                paging::inicio_lote_tlb();
            }
            let vaddr = aligned_addr + i * PAGE_SIZE;
            if let Some((paddr, f)) = paging::translate(cr3, vaddr) {
                if f & paging::USER != 0 {
                    let _ = paging::unmap_page(cr3, vaddr); // sólo la PTE; el shootdown va en lote
                    if paging::is_dynamic_addr(paddr) && n_lib < lib.len() { lib[n_lib] = paddr; n_lib += 1; }
                }
            } else if let Some(pte) = paging::pte_cruda(cr3, vaddr) {
                // [T-035] MAP_FIXED sobre una página protegida con marco: se
                // devuelve el marco antes de dejar la nueva reserva.
                if paging::es_protegida(pte) {
                    let p = (pte & paging::PTE_ADDR_MASK) as usize;
                    let _ = paging::unmap_page(cr3, vaddr);
                    if paging::is_dynamic_addr(p) && n_lib < lib.len() { lib[n_lib] = p; n_lib += 1; }
                }
            }
            if paging::mapear_perezosa(cr3, vaddr, prot & 7).is_err() {
                paging::fin_lote_tlb();
                for k in 0..n_lib { paging::liberar_marco_usuario(lib[k]); }
                return -12;
            }
        }
        paging::fin_lote_tlb();
        for k in 0..n_lib { paging::liberar_marco_usuario(lib[k]); }
        if serial::trace_enabled() {
            // Una sola escritura: T1b busca esta línea literalmente (ver serial::linea).
            if con_fichero {
                serial::linea(format_args!("[SYS] MMAP perezoso addr=0x{:016X} pages={} prot={} fd={} off=0x{:016X}\n",
                    aligned_addr, pages, prot as usize, fd as usize, offset as usize));
            } else {
                serial::linea(format_args!("[SYS] MMAP perezoso addr=0x{:016X} pages={} prot={}\n",
                    aligned_addr, pages, prot as usize));
            }
        }
        return aligned_addr as i64;
    }

    let cero = [0u8; PAGE_SIZE];
    // [T-026] Cambios por lotes. Los marcos retirados se retienen hasta que
    // `fin_lote_tlb` confirma el acuse remoto; un acuse ausente detiene el
    // núcleo en fail-closed antes de que el asignador pueda reutilizarlos.
    let mut marcos_retirados = [0usize; 128];
    let mut n_retirados = 0usize;
    paging::inicio_lote_tlb();
    for i in 0..pages {
        if i != 0 && i & 0x7F == 0 {
            paging::fin_lote_tlb();
            for k in 0..n_retirados { paging::liberar_marco_usuario(marcos_retirados[k]); }
            n_retirados = 0;
            paging::inicio_lote_tlb();
        }
        let vaddr = aligned_addr + i * PAGE_SIZE;
        // [T-026] Al PRINCIPIO del cuerpo, para que cubra también la rama
        // MAP_FIXED sobre páginas ya mapeadas (`continue` más abajo): la JVM
        // mapea `modules` (34 000 páginas) sobre su reserva previa y cada
        // página costaba un shootdown con acuse (1,4 s seguidos con IF=0).
        if i & 0xFF == 0xFF { paging::respirar(); }
        // [Fase B.4] Sólo cuenta como "ya mapeado" un marco de USUARIO: la
        // identidad plana del núcleo (huge pages sin bit USER) que cubre
        // 0x200000–0x5300000 no es un mapeo del proceso; `map_page` la divide
        // en la copia privada de la tabla y superpone la página del usuario.
        let t0 = crate::time::pit::read_tsc_now();
        if paging::pte_cruda(cr3, vaddr).map_or(false, paging::es_perezosa) {
            // [b191] Reserva perezosa previa bajo un mapeo de fichero: se sustituye por marco.
            let _ = paging::unmap_page(cr3, vaddr);
        } else if let Some(pte) = paging::pte_cruda(cr3, vaddr) {
            // [T-035/T-033] PROTEGIDA con marco bajo MAP_FIXED: quitar la PTE,
            // guardar el marco y liberarlo sólo tras el acuse al cerrar el lote.
            if paging::es_protegida(pte) {
                let p = (pte & paging::PTE_ADDR_MASK) as usize;
                if paging::unmap_page(cr3, vaddr).is_ok() && paging::is_dynamic_addr(p) {
                    marcos_retirados[n_retirados] = p;
                    n_retirados += 1;
                }
            }
        }
        let t1 = crate::time::pit::read_tsc_now();
        MMAP_PERFIL[0].fetch_add(t1 - t0, core::sync::atomic::Ordering::Relaxed);
        if paging::translate(cr3, vaddr).map_or(false, |(_, f)| f & paging::USER != 0) {
            // Sólo posible con MAP_FIXED: el mapeo nuevo arranca a cero sobre
            // el marco existente (sustitución del contenido anterior).
            // [T1b.2] El marco puede venir de una reserva PROT_NONE/RO: se abre a
            // RW para volcar el contenido; el `prot` definitivo se aplica al final.
            if paging::mprotect_page(cr3, vaddr, 3).is_err() { paging::fin_lote_tlb(); for k in 0..n_retirados { paging::liberar_marco_usuario(marcos_retirados[k]); } return -12; }
            let t2 = crate::time::pit::read_tsc_now();
            MMAP_PERFIL[1].fetch_add(t2 - t1, core::sync::atomic::Ordering::Relaxed);
            if paging::copy_to_user(vaddr, &cero).is_err() { paging::fin_lote_tlb(); for k in 0..n_retirados { paging::liberar_marco_usuario(marcos_retirados[k]); } return -14; }
            let t3 = crate::time::pit::read_tsc_now();
            MMAP_PERFIL[2].fetch_add(t3 - t2, core::sync::atomic::Ordering::Relaxed);
            MMAP_PERFIL[5].fetch_add(1, core::sync::atomic::Ordering::Relaxed);
            continue;
        }
        let paddr = if let Some(guard) = &drm_guard {
            guard.pages[i]
        } else if memfd_compartido {
            match pagina_memfd_compartida(fd_entry.as_ref().unwrap(), (offset as usize / PAGE_SIZE + i) as u64) {
                Ok(p) => p,
                Err(e) => {
                    paging::fin_lote_tlb();
                    for k in 0..n_retirados { paging::liberar_marco_usuario(marcos_retirados[k]); }
                    return e;
                }
            }
        } else {
            match alloc_page() {
                Some(p) => p,
                None    => { paging::fin_lote_tlb(); for k in 0..n_retirados { paging::liberar_marco_usuario(marcos_retirados[k]); } return -12; }
            }
        };
        let t2 = crate::time::pit::read_tsc_now();
        MMAP_PERFIL[3].fetch_add(t2 - t1, core::sync::atomic::Ordering::Relaxed);
        if paging::map_page_user(cr3, vaddr, paddr).is_err() {
            if memfd_compartido { paging::liberar_marco_usuario(paddr); }
            paging::fin_lote_tlb();
            for k in 0..n_retirados { paging::liberar_marco_usuario(marcos_retirados[k]); }
            return -12;
        }
        if let Some(guard) = &mut drm_guard { guard.instaladas = i + 1; }
        let t3 = crate::time::pit::read_tsc_now();
        MMAP_PERFIL[4].fetch_add(t3 - t2, core::sync::atomic::Ordering::Relaxed);
        MMAP_PERFIL[6].fetch_add(1, core::sync::atomic::Ordering::Relaxed);
    }
    paging::fin_lote_tlb();
    for k in 0..n_retirados { paging::liberar_marco_usuario(marcos_retirados[k]); }

    // Mapeo respaldado por fichero: se copia fichero[offset .. offset+len].
    if let Some(entry) = &fd_entry {
        // [T-004] Por trozos de 256 KiB: `libcrypto.so.3` de Debian mapea 6,5 MiB de
        // golpe y `vec![0u8; len]` reventaba el montículo del núcleo (KERNEL PANIC
        // "memory allocation of 6528040 bytes failed" al arrancar `sha256sum`).
        if !memfd_compartido && !es_drm {
            const TROZO: usize = 256 * 1024;
            let mut temp = alloc::vec![0u8; TROZO.min(len)];
            let mut hecho = 0usize;
            while hecho < len {
                let n_pedir = TROZO.min(len - hecho);
                match leer_fd_en(entry, offset as usize + hecho, &mut temp[..n_pedir]) {
                    Ok(0) => break, // fin de fichero: el resto queda a cero (.bss sobre la cola del fichero)
                    Ok(n) => {
                        if paging::copy_to_user(aligned_addr + hecho, &temp[..n]).is_err() { return -14; }
                        hecho += n;
                        paging::respirar(); // [T-026] 256 KiB copiados: pasan las IRQ pendientes
                        if n < n_pedir { break; }
                    }
                    Err(e) => return e,
                }
            }
        }
        // memfd_compartido ya inicializó sólo las páginas nuevas: copiar aquí
        // desde el archivo sobrescribiría los bytes escritos por otro mapping.
        if (flags & MAP_SHARED) != 0 {
            if let process::FdType::FsFile(info) = &entry.fd_type {
                // [2.2.0] Como el anónimo: `fork` hereda el MISMO marco (memfd ya
                // lo hacía por `shared_pages`).
                if !memfd_compartido {
                    for i in 0..pages {
                        let _ = paging::marcar_compartida(cr3, aligned_addr + i * PAGE_SIZE);
                    }
                }
                let sm = SharedMmapEntry {
                    pid: proc.pid,
                    vaddr: aligned_addr,
                    len,
                    fd,
                    flags,
                    path: info.path,
                    path_len: info.path_len,
                    is_ramfile: true,
                    offset: offset as u64,
                };
                SHARED_MMAPS.lock().push(sm);
            }
        }
    } else if (flags & MAP_SHARED) != 0 {
        // MAP_SHARED anónimo
        // [2.2.0] Las páginas se marcan compartidas para que `fork` herede el
        // MISMO marco (antes el hijo recibía una copia: lo que escribía uno no
        // lo veía el otro, al contrario que en Linux).
        for i in 0..pages {
            let _ = paging::marcar_compartida(cr3, aligned_addr + i * PAGE_SIZE);
        }
        let sm = SharedMmapEntry {
            pid: proc.pid,
            vaddr: aligned_addr,
            len,
            fd: -1,
            flags,
            path: [0u8; 256],
            path_len: 0,
            is_ramfile: false,
            offset: 0,
        };
        SHARED_MMAPS.lock().push(sm);
    }

    // [T1b.2] Se aplica el `prot` pedido de verdad: PROT_EXEC quita NX; sin
    // PROT_WRITE la página queda de sólo lectura (RELRO, texto de bibliotecas).
    // Se hace DESPUÉS de volcar el contenido del fichero, que exige escritura.
    if prot != 0x3 {
        if paging::mprotect_range(cr3, aligned_addr, pages, prot as i32).is_err() { return -12; }
    }

    if serial::trace_enabled() {
        let (_, libres, _, _) = crate::mem::marcos::estadisticas(); // fuera del turno de la serie
        let _linea = crate::drivers::serial::bloque(); // [2.2.0] una sola linea en la serie
        serial::write_str("[SYS] MMAP addr=");
        serial::write_hex(aligned_addr);
        serial::write_str(" pages=");
        serial::write_usize(pages);
        if con_fichero {
            serial::write_str(" fd=");
            serial::write_usize(fd as usize);
            serial::write_str(" off=");
            serial::write_hex(offset as usize);
        }
        if fixed { serial::write_str(" FIXED"); }
        serial::write_str(" libres="); serial::write_usize(libres);
        serial::write_str("\n");
        drop(_linea);
    }

    if cr3 == paging::read_cr3() {
        paging::flush_tlb();
    }
    if let Some(guard) = &mut drm_guard { guard.armado = false; }

    aligned_addr as i64
}

pub(super) fn sys_munmap(addr: usize, len: usize) -> i32 {
    if len == 0 || addr == 0 || (addr & (PAGE_SIZE - 1)) != 0 {
        return -22;
    }
    // [Fase B.4] la ventana baja (0x200000–0x20000000) ya es desmapeable; la
    // imagen sigue protegida por la comprobación de ventanas de abajo.
    if addr < 0x20_0000 || addr.checked_add(len).map_or(true, |end| end > 0x0000_8000_0000_0000) {
        return -22;
    }
    let proc = match process::process_memory() {
        Some(p) => p,
        None => return -3,
    };
    // [CIERRE B-3] `munmap` no puede destruir la imagen ELF (texto/datos/bss),
    // el heap de `brk` ni la pila del proceso: antes `munmap(0x2000_0000, …)`
    // desmapeaba el propio código. Los mapeos con pista (`mmap(hint, …)`) en
    // otras zonas y la región MMAP_BASE.. siguen siendo desmapeables.
    {
        let end = addr + len;
        let solapa = |a: usize, b: usize| addr < b && end > a;
        let imagen = proc.image_end > 0 && { let (ii, fi) = process::image_window(proc.image_end); solapa(ii, fi) };
        let heap = solapa(process::PROGRAM_BREAK_BASE, proc.program_break_end.max(process::PROGRAM_BREAK_BASE));
        let pila = solapa(process::USER_STACK_TOP - process::USER_STACK_SIZE, process::USER_STACK_TOP);
        if imagen || heap || pila {
            if serial::trace_enabled() {
                serial::write_str("[SYS] MUNMAP rechazado: rango fuera de la region mmap (texto/heap/pila protegidos)\n");
            }
            return -22; // EINVAL
        }
    }

    // Sincronizar y desregistrar de SHARED_MMAPS.
    // [2.2.0] Un `munmap` parcial escribe de vuelta sólo lo desmapeado y CONSERVA
    // el resto del registro (antes se borraba entero y lo que se escribiera
    // después en la parte que seguía mapeada no llegaba nunca al fichero).
    {
        let fin_rango = addr.saturating_add((len + PAGE_SIZE - 1) & !(PAGE_SIZE - 1));
        let afectados: alloc::vec::Vec<SharedMmapEntry> = {
            let mut guard = SHARED_MMAPS.lock();
            let afectados: alloc::vec::Vec<SharedMmapEntry> = guard.iter()
                .filter(|e| e.pid == proc.pid && addr < e.vaddr + e.len && fin_rango > e.vaddr)
                .cloned().collect();
            guard.retain(|e| !(e.pid == proc.pid && addr < e.vaddr + e.len && fin_rango > e.vaddr));
            for e in &afectados {
                if e.vaddr < addr {
                    let mut izq = e.clone();
                    izq.len = addr - e.vaddr;
                    guard.push(izq);
                }
                if e.vaddr + e.len > fin_rango {
                    let mut der = e.clone();
                    der.vaddr = fin_rango;
                    der.len = e.vaddr + e.len - fin_rango;
                    der.offset = e.offset + (fin_rango - e.vaddr) as u64;
                    guard.push(der);
                }
            }
            afectados
        };
        for e in &afectados {
            volcar_shared(e, proc.cr3, addr.max(e.vaddr), fin_rango.min(e.vaddr + e.len));
        }
    }

    // [2.2.0] Como Linux (`update_hiwater_rss` antes de bajar el RSS): un
    // desmapeo grande muestrea antes la marca de agua de `ru_maxrss`. Los
    // pequeños no (recorrer las tablas en cada `free` de malloc costaría más
    // que lo que pueden mover del pico).
    if len >= 1024 * 1024 { process::muestrear_rss_actual(proc.cr3); }
    let pages = (len + PAGE_SIZE - 1) / PAGE_SIZE;
    let cr3 = proc.cr3;
    crate::mem::vmas::recortar(cr3, addr, addr + pages * PAGE_SIZE); // [T-014b]
    // [T-043 / T-026] Igual que en `sys_mmap`: una invalidación de TLB por tanda
    // de 128 páginas y marcos liberados DESPUÉS del shootdown de su tanda. Aquí
    // el orden anterior era además el peligroso —se liberaba el marco ANTES de
    // quitar la PTE—: con otro CPU en el mismo espacio, entre una cosa y otra el
    // marco podía reutilizarse mientras su traducción vieja seguía viva. Medido
    // antes del arreglo en el `munmap` de la JVM: `peor_tramo_us 75 380` con IF=0.
    // [2.2.0] UN shootdown por munmap (hasta `LOTE_MUNMAP` páginas con marco),
    // que cubre también las tablas que quedan vacías: antes era uno por tanda
    // de 128 páginas más otro por las tablas (~2,7 por munmap de 256 páginas
    // con KVM, cada uno esperando el acuse del otro hilo). El respiro de cada
    // 128 páginas sigue (dentro del lote, como `mprotect_range`).
    const LOTE_MUNMAP: usize = 4096;
    let mut lib: alloc::vec::Vec<usize> = alloc::vec::Vec::new();
    // Sin memoria para la lista: cada marco se libera tras su propio shootdown.
    let cap = if lib.try_reserve_exact(pages.min(LOTE_MUNMAP)).is_ok() { pages.min(LOTE_MUNMAP) } else { 0 };
    paging::inicio_lote_tlb();
    for i in 0..pages {
        if i != 0 && i & 0x7F == 0 { paging::respirar(); }
        let vaddr = addr + i * PAGE_SIZE;
        let mut marco: Option<usize> = None;
        if let Some((paddr, flags)) = paging::translate(cr3, vaddr) {
            if flags & paging::USER != 0 && paging::is_dynamic_addr(paddr) {
                marco = Some(paddr);
                let _ = paging::unmap_page(cr3, vaddr);
            }
        } else if let Some(pte) = paging::pte_cruda(cr3, vaddr) {
            if paging::es_perezosa(pte) {
                let _ = paging::unmap_page(cr3, vaddr); // [b191] reserva perezosa: sólo la PTE
            } else if paging::es_protegida(pte) {
                // [T-035] Página protegida con marco: el marco es del proceso y
                // se devuelve; después se quita la entrada.
                let p = (pte & paging::PTE_ADDR_MASK) as usize;
                if paging::is_dynamic_addr(p) { marco = Some(p); }
                let _ = paging::unmap_page(cr3, vaddr);
            }
        }
        if let Some(m) = marco {
            if lib.len() >= cap {
                // Lista llena: shootdown de lo retirado hasta aquí y a liberar.
                paging::fin_lote_tlb();
                for &k in &lib { paging::liberar_marco_usuario(k); }
                lib.clear();
                if cap == 0 { paging::liberar_marco_usuario(m); paging::inicio_lote_tlb(); continue; }
                paging::inicio_lote_tlb();
            }
            lib.push(m);
        }
    }
    // [2.2.0] Las tablas que este munmap dejó vacías, fuera (sólo en la zona
    // de mmap, que no comparte tablas con el núcleo), en el mismo lote.
    let lo = addr.max(process::MMAP_BASE);
    let hi = addr + pages * PAGE_SIZE;
    let mut tablas: [usize; 64] = [0; 64];
    let n_tablas = if hi > lo { paging::retirar_tablas_vacias_en_lote(cr3, lo, hi, &mut tablas) } else { 0 };
    paging::fin_lote_tlb();
    for &k in &lib { paging::liberar_marco_usuario(k); }
    paging::liberar_tablas_retiradas(&tablas[..n_tablas]);
    // Sólo esta CPU: las demás ya recibieron el shootdown del lote (antes
    // `flush_tlb` mandaba OTRO, con acuse, si un hilo tenía el espacio cargado).
    if cr3 == paging::read_cr3() {
        paging::flush_tlb_local();
    }
    0
}
