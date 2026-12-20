//! [T-014b] Mapeos PRIVADOS respaldados por fichero, perezosos.
//!
//! `mmap(fd, MAP_PRIVATE)` ya no copia el fichero entero al instante: deja las
//! páginas como reservas perezosas (`paging::map_lazy`) y apunta aquí el
//! tramo `[inicio, fin)` con su fichero y su desplazamiento. En el primer
//! acceso, `paging::materialize_lazy` asigna el marco, pregunta a esta
//! tabla y rellena el marco con el trozo de fichero (lo que quede más allá del
//! fin del fichero son ceros, como el .bss sobre la cola de un PT_LOAD).
//! Motivo medido (T-026): la JVM mapea `modules` (134 MB) y sólo toca una
//! fracción; copiarlo entero costaba 21,7 s con IF=0 y 34 000 marcos.
//!
//! Clave: el CR3 (los hilos comparten espacio). `fork` duplica las entradas del
//! padre; `munmap` recorta; `free_address_space` olvida el espacio entero.

// Sin deuda de `// SAFETY:` (RFC-0024, regla 7; T-214): clippy vigila que siga así.
#![deny(clippy::undocumented_unsafe_blocks)]
use alloc::vec::Vec;
use core::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};
use crate::arch::spinlock::Spinlock;

#[derive(Clone)]
pub struct FileVma {
    pub cr3: u64,
    pub start: usize,
    pub end: usize,
    pub path: [u8; 256],
    pub path_len: usize,
    /// Desplazamiento del fichero que corresponde a `inicio`.
    pub offset: u64,
    /// MAP_SHARED de sólo lectura (el fichero se abrió O_RDONLY): nunca se
    /// escribe de vuelta; `mprotect(PROT_WRITE)` sobre él da EACCES, como Linux.
    pub shared: bool,
}

static TABLE: Spinlock<Vec<FileVma>> = Spinlock::new(Vec::new());

// [2.2.0] Lectura sin cerrojo para el fallo de página sin el cerrojo grande.
// `file_backed` se pregunta en CADA fallo anónimo; con `TABLE.try_lock()` dos
// CPU llenando memoria se quitaban la línea del cerrojo en cada página (y la
// que perdía se iba al camino lento). Ahora el lector sólo marca su celda (de
// su CPU), comprueba que nadie está escribiendo y recorre la tabla; quien la
// MODIFICA (`registrar`, `trim`, `forget`, `duplicate`) toma `TABLE`,
// anuncia `WRITING` y espera a que no quede ningún lector dentro antes de
// tocar el Vec (que puede reubicarse). Un lector que ve `WRITING` no espera:
// devuelve None y el fallo va por el camino de siempre. Con orden SeqCst en
// los dos lados (marca-y-mira contra anuncia-y-mira) uno de los dos ve al otro.
#[repr(align(64))]
struct ReaderCount(AtomicU32);
#[allow(clippy::declare_interior_mutable_const)]
const NO_READERS: ReaderCount = ReaderCount(AtomicU32::new(0));
static READERS: [ReaderCount; crate::arch::percpu::MAX_CPUS] = [NO_READERS; crate::arch::percpu::MAX_CPUS];
static WRITING: AtomicBool = AtomicBool::new(false);

struct WriteGuard {
    table: crate::arch::spinlock::SpinlockGuard<'static, Vec<FileVma>>,
}
impl core::ops::Deref for WriteGuard {
    type Target = Vec<FileVma>;
    fn deref(&self) -> &Vec<FileVma> { &self.table }
}
impl core::ops::DerefMut for WriteGuard {
    fn deref_mut(&mut self) -> &mut Vec<FileVma> { &mut self.table }
}
impl Drop for WriteGuard {
    // Corre antes de soltar `table`: la tabla ya está escrita.
    fn drop(&mut self) { WRITING.store(false, Ordering::SeqCst); }
}
fn lock_for_write() -> WriteGuard {
    let table = TABLE.lock();
    WRITING.store(true, Ordering::SeqCst);
    for r in READERS.iter() {
        while r.0.load(Ordering::SeqCst) != 0 { core::hint::spin_loop(); }
    }
    WriteGuard { table }
}
/// Medidas (/proc/smp): páginas materializadas desde fichero y bytes leídos.
pub static PAGES_FROM_FILE: AtomicU64 = AtomicU64::new(0);
pub static BYTES_FROM_FILE: AtomicU64 = AtomicU64::new(0);
/// [T-179] Rellenos que se quedaron cortos ANTES del fin del fichero con el
/// cerrojo grande en la mano (error real de lectura): la página no se mapea.
pub static FAILED_FILLS: AtomicU64 = AtomicU64::new(0);
/// [T-179] Rellenos que no pudieron leer dentro de un intento sin el cerrojo
/// grande (bloque fuera de la caché, VFS ocupado): se aborta el intento y la
/// syscall se repite con el cerrojo, donde el relleno sí lee del disco.
pub static DEFERRED_FILLS: AtomicU64 = AtomicU64::new(0);

/// [T-179] Resultado de `fill_from_file`.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Fill {
    /// `vaddr` no cae en ningún tramo de fichero (reserva anónima).
    NoSpan,
    /// Marco relleno con el fichero (y ceros más allá de su fin).
    Done,
    /// No se pudo leer: el marco NO vale y no debe mapearse.
    Failed,
}
pub static VMAS_REGISTERED: AtomicU64 = AtomicU64::new(0);

/// VMA que contiene `addr` en el espacio `cr3` → (inicio, fin, path,
/// path_len, offset de fichero). Diagnóstico #PF: nombra la imagen en la
/// que cae un RIP (fase6: offset real en libgallium sin asumir base).
pub fn find(cr3: u64, addr: usize) -> Option<(usize, usize, [u8; 256], usize, u64)> {
    let t = TABLE.lock();
    for v in t.iter() {
        if v.cr3 == cr3 && addr >= v.start && addr < v.end {
            return Some((v.start, v.end, v.path, v.path_len, v.offset));
        }
    }
    None
}

/// Registra `[inicio, fin)` como respaldado por `path` desde `offset`. Recorta
/// cualquier tramo previo del mismo espacio que se solape (MAP_FIXED encima).
pub fn registrar(cr3: u64, start: usize, end: usize, path: &[u8], offset: u64, shared: bool) {
    if end <= start || path.len() > 256 { return; }
    let mut t = lock_for_write();
    trim_locked(&mut t, cr3, start, end);
    let mut p = [0u8; 256];
    p[..path.len()].copy_from_slice(path);
    t.push(FileVma { cr3, start, end, path: p, path_len: path.len(), offset, shared });
    VMAS_REGISTERED.fetch_add(1, Ordering::Relaxed);
}

/// Quita `[inicio, fin)` de los tramos del espacio `cr3` (munmap, mapeo anónimo encima).
pub fn trim(cr3: u64, start: usize, end: usize) {
    if end <= start { return; }
    let mut t = lock_for_write();
    trim_locked(&mut t, cr3, start, end);
}

fn trim_locked(t: &mut Vec<FileVma>, cr3: u64, start: usize, end: usize) {
    let mut new_items: Vec<FileVma> = Vec::new();
    t.retain_mut(|v| {
        if v.cr3 != cr3 || v.end <= start || v.start >= end { return true; }
        // Solape. Cola que sobrevive a la derecha:
        if v.end > end {
            let mut tail = v.clone();
            tail.offset = v.offset + (end - v.start) as u64;
            tail.start = end;
            new_items.push(tail);
        }
        // Cabeza que sobrevive a la izquierda:
        if v.start < start { v.end = start; true } else { false }
    });
    t.extend(new_items);
}

/// Olvida todos los tramos de un espacio de direcciones (exit/execve).
pub fn forget(cr3: u64) {
    let mut t = lock_for_write();
    t.retain(|v| v.cr3 != cr3);
}

/// `fork`: el hijo hereda los tramos del padre (sus PTE perezosas ya se copiaron).
pub fn duplicate(cr3_parent: u64, cr3_child: u64) {
    let mut t = lock_for_write();
    let copy: Vec<FileVma> = t.iter().filter(|v| v.cr3 == cr3_parent).map(|v| { let mut c = v.clone(); c.cr3 = cr3_child; c }).collect();
    t.extend(copy);
}

/// [2.2.0] ¿Cae `vaddr` en un tramo respaldado por fichero de `cr3`? None si
/// alguien está modificando la tabla (quien pregunta va entonces por el
/// camino lento). Sin cerrojo: ver `READERS`.
pub fn file_backed(cr3: u64, vaddr: usize) -> Option<bool> {
    let r = &READERS[crate::arch::percpu::current_index().min(crate::arch::percpu::MAX_CPUS - 1)].0;
    r.fetch_add(1, Ordering::SeqCst);
    if WRITING.load(Ordering::SeqCst) {
        r.fetch_sub(1, Ordering::SeqCst);
        return None;
    }
    // SAFETY: ningún escritor toca el Vec mientras este lector está marcado
    // (lo esperan en `lock_for_write`); los demás lectores sólo leen.
    let t = unsafe { &*TABLE.as_mut_ptr() };
    let found = t.iter().any(|v| v.cr3 == cr3 && vaddr >= v.start && vaddr < v.end);
    r.fetch_sub(1, Ordering::SeqCst);
    Some(found)
}

/// Si `vaddr` (alineada) cae en un tramo de `cr3`, rellena `frame` (4 KiB, ya a
/// cero) con el trozo de fichero correspondiente.
/// Se llama desde el #PF bajo el cerrojo grande, y también desde la
/// validación de punteros de usuario (`is_user_range_safe`), que corre SIN él
/// en los intentos de `stat`/`open`/`read`; la tabla se suelta ANTES de leer
/// del VFS (la lectura puede respirar y tardar).
/// [T-179] Una lectura que se queda corta antes del fin del fichero devuelve
/// `Failed`: antes el error se ignoraba y la página quedaba a cero para
/// siempre. En un intento, ext2 no va al disco (aborta con EIO); la página a
/// cero se mapeaba igual y la syscall repetida con el cerrojo leía ceros: la
/// ruta "/dev/null" de libuv salía vacía, el hijo de uv_spawn moría con 127
/// antes de execve y AutoMoc no compilaba Qt6 (T-109).
pub fn fill_from_file(cr3: u64, vaddr: usize, frame: &mut [u8]) -> Fill {
    let (path, path_len, off) = {
        let t = TABLE.lock();
        match t.iter().find(|v| v.cr3 == cr3 && vaddr >= v.start && vaddr < v.end) {
            Some(v) => (v.path, v.path_len, v.offset + (vaddr - v.start) as u64),
            None => return Fill::NoSpan,
        }
    };
    let Ok(path_str) = core::str::from_utf8(&path[..path_len]) else {
        return fill_failed("ruta no UTF-8", vaddr, off, 0, -1, "");
    };
    // Más allá del fin del fichero: ceros (Linux daría SIGBUS a partir de la
    // página siguiente al fin; aquí la cola queda a cero, como el .bss).
    let mut done = 0usize;
    while done < frame.len() {
        let (reason, err) = match crate::drivers::storage::vfs::with_fs(path_str, |fs| fs.read(path_str, off + done as u64, &mut frame[done..])) {
            Some(Ok(n)) if n > 0 => { done += n; continue }
            Some(Ok(_)) => ("lectura 0", 0),
            Some(Err(e)) => ("error del fs", e as i64),
            None => ("VFS no disponible", -1),
        };
        // Corto en el fin del fichero: lo normal en la última página.
        let tam = crate::drivers::storage::vfs::tam_fs(path_str).unwrap_or(0) as u64;
        if off + done as u64 >= tam { break }
        return fill_failed(reason, vaddr, off, done, err, path_str);
    }
    PAGES_FROM_FILE.fetch_add(1, Ordering::Relaxed);
    BYTES_FROM_FILE.fetch_add(done as u64, Ordering::Relaxed);
    Fill::Done
}

/// [T-179] Relleno que no pudo leer su trozo de fichero. En un intento sin el
/// cerrojo grande es lo esperado (no se espera al disco ni al VFS): se aborta
/// el intento, en silencio. Con el cerrojo es un error de lectura real: se
/// cuenta y se anuncia por serie.
fn fill_failed(reason: &str, vaddr: usize, off: u64, done: usize, err: i64, path: &str) -> Fill {
    if crate::arch::bkl::in_attempt() {
        crate::arch::bkl::abort_attempt();
        DEFERRED_FILLS.fetch_add(1, Ordering::Relaxed);
        return Fill::Failed;
    }
    FAILED_FILLS.fetch_add(1, Ordering::Relaxed);
    use crate::drivers::serial::{write_str, write_hex};
    let _line = crate::drivers::serial::block(); // una sola línea en la serie
    write_str("[VMA] relleno incompleto: ");
    write_str(reason);
    write_str(" vaddr=");
    write_hex(vaddr);
    write_str(" off=");
    write_hex(off as usize);
    write_str(" hecho=");
    write_hex(done);
    write_str(" err=");
    write_hex(err as usize);
    write_str(" ruta=");
    write_str(path);
    write_str("\n");
    Fill::Failed
}

/// ¿Hay algún tramo MAP_SHARED de sólo lectura que solape `[lo, hi)`?
pub fn has_shared_in(cr3: u64, lo: usize, hi: usize) -> bool {
    TABLE.lock().iter().any(|v| v.cr3 == cr3 && v.shared && v.end > lo && v.start < hi)
}

/// Nº de tramos vivos (diagnóstico).
pub fn live_count() -> usize { TABLE.lock().len() }
