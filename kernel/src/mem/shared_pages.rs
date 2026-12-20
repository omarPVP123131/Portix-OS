// kernel/src/mem/shared_pages.rs — Páginas compartidas de memfd para wl_shm
//
// Un MAP_SHARED escriturable sobre memfd no puede implementarse copiando el
// archivo a marcos privados: el productor pinta en su espacio y el consumidor
// debe observar esos bytes sin msync/munmap. Esta tabla es una pequeña caché
// de página por (ruta memfd, índice de página). Cada mapping posee una
// referencia y la entrada de caché posee otra; al soltar el último mapping se
// retira la entrada y se libera el marco.

// Sin deuda de `// SAFETY:` (RFC-0024, regla 7; T-214): clippy vigila que siga así.
#![deny(clippy::undocumented_unsafe_blocks)]
use alloc::vec::Vec;
use crate::arch::spinlock::Spinlock;

const MEMFD_PATH_MAX: usize = 64; // "/tmp/.memfd_" + contador decimal

#[derive(Clone)]
struct Entry {
    path: [u8; MEMFD_PATH_MAX],
    path_len: u8,
    page: u64,
    paddr: usize,
}

static TABLE: Spinlock<Vec<Entry>> = Spinlock::new(Vec::new());

pub fn es_memfd(path: &[u8]) -> bool {
    path.starts_with(b"/tmp/.memfd_") && path.len() <= MEMFD_PATH_MAX
}

/// Busca una página ya publicada y toma la referencia del nuevo mapping.
pub fn find(path: &[u8], page: u64) -> Option<usize> {
    if !es_memfd(path) { return None; }
    let t = TABLE.lock();
    let paddr = t.iter().find(|e| {
        e.page == page && e.path_len as usize == path.len()
            && &e.path[..path.len()] == path
    })?.paddr;
    // La referencia de caché mantiene vivo el marco mientras TABLA está
    // cerrada; retain_if_tracked no sería suficiente para adoptar un marco
    // desconocido, pero aquí siempre fue registrado al insertarlo.
    let _ = crate::mem::frames::retain(paddr);
    Some(paddr)
}

/// Publica una página nueva ya inicializada. Devuelve Ok si se insertó; si
/// otro CPU ganó la carrera, devuelve el marco existente con una referencia de
/// mapping tomada y el llamador debe liberar el candidato no publicado.
pub fn insert(path: &[u8], page: u64, paddr: usize) -> Result<usize, usize> {
    let mut t = TABLE.lock();
    if let Some(e) = t.iter().find(|e| {
        e.page == page && e.path_len as usize == path.len()
            && &e.path[..path.len()] == path
    }) {
        let existing = e.paddr;
        let _ = crate::mem::frames::retain(existing);
        return Err(existing);
    }

    let mut e = Entry { path: [0; MEMFD_PATH_MAX], path_len: path.len() as u8, page, paddr };
    e.path[..path.len()].copy_from_slice(path);
    // Una referencia para el mapping que va a instalarse y otra para la caché.
    let _ = crate::mem::frames::retain(paddr);
    let _ = crate::mem::frames::retain(paddr);
    t.push(e);
    Ok(paddr)
}

pub enum ReleaseDecision { Free, Keep }

/// Suelta la referencia de un mapping compartido bajo el mismo cerrojo usado
/// por buscar/insertar. Así ningún mapping nuevo puede colarse entre comprobar
/// la cuenta y retirar la entrada de caché. None = no pertenece a esta caché.
pub fn release_mapping(paddr: usize) -> Option<ReleaseDecision> {
    let physical = crate::mem::paging::virt_to_phys(paddr);
    let mut t = TABLE.lock();
    let i = t.iter().position(|e| crate::mem::paging::virt_to_phys(e.paddr) == physical)?;
    match crate::mem::frames::release(paddr) {
        Some(1) => {
            // Sólo queda la referencia de la propia entrada.
            t.remove(i);
            match crate::mem::frames::release(paddr) {
                Some(0) => Some(ReleaseDecision::Free),
                _ => Some(ReleaseDecision::Keep),
            }
        }
        Some(_) => Some(ReleaseDecision::Keep),
        None => Some(ReleaseDecision::Keep),
    }
}

pub fn contains(paddr: usize) -> bool {
    let physical = crate::mem::paging::virt_to_phys(paddr);
    TABLE.lock().iter().any(|e| crate::mem::paging::virt_to_phys(e.paddr) == physical)
}

/// (entradas, referencias de mappings estimadas). Sólo diagnóstico.
pub fn snapshot() -> (usize, u64) {
    let t = TABLE.lock();
    let n = t.len();
    let refs = t.iter().map(|e| crate::mem::frames::count(e.paddr) as u64).sum();
    (n, refs)
}
