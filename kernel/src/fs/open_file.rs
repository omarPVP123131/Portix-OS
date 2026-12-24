//! [T-073, RFC-0008] La descripción de fichero abierta: el objeto que media
//! entre el descriptor y el inodo.
//!
//! El descriptor (`FdEntry`) guarda una ruta y cada `read`/`write` la volvía a
//! resolver (PENDIENTES 665). Ahora la identidad del fichero —el montaje y el
//! número de inodo— se resuelve UNA vez al abrir y vive aquí, junto a los
//! flags de estado (`O_APPEND`, `O_NONBLOCK`) que POSIX comparte entre todos
//! los descriptores que apuntan a la misma descripción (`dup`, `fork`). La
//! posición compartida sigue en `syscall::file_locks` (`POSITIONS`), dueña de
//! los cerrojos; esta tabla lleva la identidad y los flags de estado.
//!
//! Ciclo de vida: `identify` al abrir (una sola resolución), `retain` en cada
//! `dup`/`fork` que comparte la descripción, `release` con la última `close`.
//! Si el fichero se renombra, la identidad no cambia (el inodo es el mismo);
//! si se borra, los sistemas la rechazan con `ENOENT` al usarla.

// Sin deuda de `// SAFETY:` (RFC-0024, regla 7; T-214): clippy vigila que siga así.
#![deny(clippy::undocumented_unsafe_blocks)]

use crate::arch::Spinlock;
use alloc::collections::BTreeMap;

/// Flags de estado que POSIX comparte por descripción (no por descriptor):
/// `O_APPEND` (0o04000) y `O_NONBLOCK` (0o020000).
pub const O_APPEND_SHARED: u32 = 0x0400;
pub const O_NONBLOCK_SHARED: u32 = 0x0800;

const STATUS_MASK: u32 = O_APPEND_SHARED | O_NONBLOCK_SHARED;

/// La identidad de una descripción abierta: (montaje, inodo). `ino == 0`
/// significa «sin identidad» (el montaje no la da, p. ej. FAT32 raíz) y el
/// descriptor sigue el camino por ruta de siempre.
#[derive(Clone, Copy)]
struct OpenFile {
    mount_id: u64,
    ino: u64,
    flags: u32,
}

static OFDS: Spinlock<BTreeMap<u32, OpenFile>> = Spinlock::new(BTreeMap::new());

/// Registra la identidad de la descripción `ofd` resuelta al abrir. `ino == 0`
/// no se registra (sin identidad: comportamiento por ruta).
pub fn identify(ofd: u32, flags: u32, mount_id: u64, ino: u64) {
    if ofd == 0 || ino == 0 { return; }
    OFDS.lock().insert(ofd, OpenFile { mount_id, ino, flags: flags & STATUS_MASK });
}

/// La identidad `(montaje, inodo)` de la descripción, si la tiene.
pub fn identity(ofd: u32) -> Option<(u64, u64)> {
    if ofd == 0 { return None; }
    let t = OFDS.lock();
    t.get(&ofd).map(|o| (o.mount_id, o.ino)).filter(|&(_, ino)| ino != 0)
}

/// Los flags de estado compartidos de la descripción (`None`: sin identidad,
/// valen los del descriptor, como siempre).
pub fn status_flags(ofd: u32) -> Option<u32> {
    if ofd == 0 { return None; }
    let t = OFDS.lock();
    t.get(&ofd).map(|o| o.flags)
}

/// `fcntl(F_SETFL)`: cambia los flags de estado de la descripción (los ven
/// todos los descriptores que la comparten). Con `None` no hay nada que hacer.
pub fn set_status_flags(ofd: u32, flags: u32) {
    if ofd == 0 { return; }
    let mut t = OFDS.lock();
    if let Some(o) = t.get_mut(&ofd) { o.flags = flags & STATUS_MASK; }
}

/// La última referencia cerró la descripción: se olvida su identidad.
pub fn release(ofd: u32) {
    if ofd == 0 { return; }
    OFDS.lock().remove(&ofd);
}
