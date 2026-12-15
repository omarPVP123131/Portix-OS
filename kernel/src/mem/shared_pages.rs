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

const RUTA_MAX: usize = 64; // "/tmp/.memfd_" + contador decimal

#[derive(Clone)]
struct Entrada {
    ruta: [u8; RUTA_MAX],
    ruta_len: u8,
    pagina: u64,
    paddr: usize,
}

static TABLA: Spinlock<Vec<Entrada>> = Spinlock::new(Vec::new());

pub fn es_memfd(ruta: &[u8]) -> bool {
    ruta.starts_with(b"/tmp/.memfd_") && ruta.len() <= RUTA_MAX
}

/// Busca una página ya publicada y toma la referencia del nuevo mapping.
pub fn buscar(ruta: &[u8], pagina: u64) -> Option<usize> {
    if !es_memfd(ruta) { return None; }
    let t = TABLA.lock();
    let paddr = t.iter().find(|e| {
        e.pagina == pagina && e.ruta_len as usize == ruta.len()
            && &e.ruta[..ruta.len()] == ruta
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
pub fn insertar(ruta: &[u8], pagina: u64, paddr: usize) -> Result<usize, usize> {
    let mut t = TABLA.lock();
    if let Some(e) = t.iter().find(|e| {
        e.pagina == pagina && e.ruta_len as usize == ruta.len()
            && &e.ruta[..ruta.len()] == ruta
    }) {
        let existente = e.paddr;
        let _ = crate::mem::frames::retain(existente);
        return Err(existente);
    }

    let mut e = Entrada { ruta: [0; RUTA_MAX], ruta_len: ruta.len() as u8, pagina, paddr };
    e.ruta[..ruta.len()].copy_from_slice(ruta);
    // Una referencia para el mapping que va a instalarse y otra para la caché.
    let _ = crate::mem::frames::retain(paddr);
    let _ = crate::mem::frames::retain(paddr);
    t.push(e);
    Ok(paddr)
}

pub enum DecisionLiberacion { Liberar, Conservar }

/// Suelta la referencia de un mapping compartido bajo el mismo cerrojo usado
/// por buscar/insertar. Así ningún mapping nuevo puede colarse entre comprobar
/// la cuenta y retirar la entrada de caché. None = no pertenece a esta caché.
pub fn liberar_mapping(paddr: usize) -> Option<DecisionLiberacion> {
    let fisica = crate::mem::paging::virt_to_phys(paddr);
    let mut t = TABLA.lock();
    let i = t.iter().position(|e| crate::mem::paging::virt_to_phys(e.paddr) == fisica)?;
    match crate::mem::frames::release(paddr) {
        Some(1) => {
            // Sólo queda la referencia de la propia entrada.
            t.remove(i);
            match crate::mem::frames::release(paddr) {
                Some(0) => Some(DecisionLiberacion::Liberar),
                _ => Some(DecisionLiberacion::Conservar),
            }
        }
        Some(_) => Some(DecisionLiberacion::Conservar),
        None => Some(DecisionLiberacion::Conservar),
    }
}

pub fn contiene(paddr: usize) -> bool {
    let fisica = crate::mem::paging::virt_to_phys(paddr);
    TABLA.lock().iter().any(|e| crate::mem::paging::virt_to_phys(e.paddr) == fisica)
}

/// (entradas, referencias de mappings estimadas). Sólo diagnóstico.
pub fn snapshot() -> (usize, u64) {
    let t = TABLA.lock();
    let n = t.len();
    let refs = t.iter().map(|e| crate::mem::frames::count(e.paddr) as u64).sum();
    (n, refs)
}
