//! [T-014b] Mapeos PRIVADOS respaldados por fichero, perezosos.
//!
//! `mmap(fd, MAP_PRIVATE)` ya no copia el fichero entero al instante: deja las
//! páginas como reservas perezosas (`paging::mapear_perezosa`) y apunta aquí el
//! tramo `[inicio, fin)` con su fichero y su desplazamiento. En el primer
//! acceso, `paging::materializar_perezosa` asigna el marco, pregunta a esta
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
pub struct VmaFichero {
    pub cr3: u64,
    pub inicio: usize,
    pub fin: usize,
    pub path: [u8; 256],
    pub path_len: usize,
    /// Desplazamiento del fichero que corresponde a `inicio`.
    pub offset: u64,
    /// MAP_SHARED de sólo lectura (el fichero se abrió O_RDONLY): nunca se
    /// escribe de vuelta; `mprotect(PROT_WRITE)` sobre él da EACCES, como Linux.
    pub compartido: bool,
}

static TABLA: Spinlock<Vec<VmaFichero>> = Spinlock::new(Vec::new());

// [2.2.0] Lectura sin cerrojo para el fallo de página sin el cerrojo grande.
// `de_fichero` se pregunta en CADA fallo anónimo; con `TABLA.try_lock()` dos
// CPU llenando memoria se quitaban la línea del cerrojo en cada página (y la
// que perdía se iba al camino lento). Ahora el lector sólo marca su celda (de
// su CPU), comprueba que nadie está escribiendo y recorre la tabla; quien la
// MODIFICA (`registrar`, `recortar`, `olvidar`, `duplicar`) toma `TABLA`,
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
    table: crate::arch::spinlock::SpinlockGuard<'static, Vec<VmaFichero>>,
}
impl core::ops::Deref for WriteGuard {
    type Target = Vec<VmaFichero>;
    fn deref(&self) -> &Vec<VmaFichero> { &self.table }
}
impl core::ops::DerefMut for WriteGuard {
    fn deref_mut(&mut self) -> &mut Vec<VmaFichero> { &mut self.table }
}
impl Drop for WriteGuard {
    // Corre antes de soltar `table`: la tabla ya está escrita.
    fn drop(&mut self) { WRITING.store(false, Ordering::SeqCst); }
}
fn lock_for_write() -> WriteGuard {
    let table = TABLA.lock();
    WRITING.store(true, Ordering::SeqCst);
    for r in READERS.iter() {
        while r.0.load(Ordering::SeqCst) != 0 { core::hint::spin_loop(); }
    }
    WriteGuard { table }
}
/// Medidas (/proc/smp): páginas materializadas desde fichero y bytes leídos.
pub static PAGINAS_DESDE_FICHERO: AtomicU64 = AtomicU64::new(0);
pub static BYTES_DESDE_FICHERO: AtomicU64 = AtomicU64::new(0);
/// [T-179] Rellenos que se quedaron cortos ANTES del fin del fichero con el
/// cerrojo grande en la mano (error real de lectura): la página no se mapea.
pub static RELLENOS_FALLIDOS: AtomicU64 = AtomicU64::new(0);
/// [T-179] Rellenos que no pudieron leer dentro de un intento sin el cerrojo
/// grande (bloque fuera de la caché, VFS ocupado): se aborta el intento y la
/// syscall se repite con el cerrojo, donde el relleno sí lee del disco.
pub static RELLENOS_APLAZADOS: AtomicU64 = AtomicU64::new(0);

/// [T-179] Resultado de `rellenar_desde_fichero`.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Relleno {
    /// `vaddr` no cae en ningún tramo de fichero (reserva anónima).
    SinTramo,
    /// Marco relleno con el fichero (y ceros más allá de su fin).
    Hecho,
    /// No se pudo leer: el marco NO vale y no debe mapearse.
    Fallido,
}
pub static VMAS_REGISTRADAS: AtomicU64 = AtomicU64::new(0);

/// VMA que contiene `addr` en el espacio `cr3` → (inicio, fin, path,
/// path_len, offset de fichero). Diagnóstico #PF: nombra la imagen en la
/// que cae un RIP (fase6: offset real en libgallium sin asumir base).
pub fn buscar(cr3: u64, addr: usize) -> Option<(usize, usize, [u8; 256], usize, u64)> {
    let t = TABLA.lock();
    for v in t.iter() {
        if v.cr3 == cr3 && addr >= v.inicio && addr < v.fin {
            return Some((v.inicio, v.fin, v.path, v.path_len, v.offset));
        }
    }
    None
}

/// Registra `[inicio, fin)` como respaldado por `path` desde `offset`. Recorta
/// cualquier tramo previo del mismo espacio que se solape (MAP_FIXED encima).
pub fn registrar(cr3: u64, inicio: usize, fin: usize, path: &[u8], offset: u64, compartido: bool) {
    if fin <= inicio || path.len() > 256 { return; }
    let mut t = lock_for_write();
    recortar_bloqueada(&mut t, cr3, inicio, fin);
    let mut p = [0u8; 256];
    p[..path.len()].copy_from_slice(path);
    t.push(VmaFichero { cr3, inicio, fin, path: p, path_len: path.len(), offset, compartido });
    VMAS_REGISTRADAS.fetch_add(1, Ordering::Relaxed);
}

/// Quita `[inicio, fin)` de los tramos del espacio `cr3` (munmap, mapeo anónimo encima).
pub fn recortar(cr3: u64, inicio: usize, fin: usize) {
    if fin <= inicio { return; }
    let mut t = lock_for_write();
    recortar_bloqueada(&mut t, cr3, inicio, fin);
}

fn recortar_bloqueada(t: &mut Vec<VmaFichero>, cr3: u64, inicio: usize, fin: usize) {
    let mut nuevos: Vec<VmaFichero> = Vec::new();
    t.retain_mut(|v| {
        if v.cr3 != cr3 || v.fin <= inicio || v.inicio >= fin { return true; }
        // Solape. Cola que sobrevive a la derecha:
        if v.fin > fin {
            let mut cola = v.clone();
            cola.offset = v.offset + (fin - v.inicio) as u64;
            cola.inicio = fin;
            nuevos.push(cola);
        }
        // Cabeza que sobrevive a la izquierda:
        if v.inicio < inicio { v.fin = inicio; true } else { false }
    });
    t.extend(nuevos);
}

/// Olvida todos los tramos de un espacio de direcciones (exit/execve).
pub fn olvidar(cr3: u64) {
    let mut t = lock_for_write();
    t.retain(|v| v.cr3 != cr3);
}

/// `fork`: el hijo hereda los tramos del padre (sus PTE perezosas ya se copiaron).
pub fn duplicar(cr3_padre: u64, cr3_hijo: u64) {
    let mut t = lock_for_write();
    let copia: Vec<VmaFichero> = t.iter().filter(|v| v.cr3 == cr3_padre).map(|v| { let mut c = v.clone(); c.cr3 = cr3_hijo; c }).collect();
    t.extend(copia);
}

/// [2.2.0] ¿Cae `vaddr` en un tramo respaldado por fichero de `cr3`? None si
/// alguien está modificando la tabla (quien pregunta va entonces por el
/// camino lento). Sin cerrojo: ver `READERS`.
pub fn de_fichero(cr3: u64, vaddr: usize) -> Option<bool> {
    let r = &READERS[crate::arch::percpu::indice_actual().min(crate::arch::percpu::MAX_CPUS - 1)].0;
    r.fetch_add(1, Ordering::SeqCst);
    if WRITING.load(Ordering::SeqCst) {
        r.fetch_sub(1, Ordering::SeqCst);
        return None;
    }
    // SAFETY: ningún escritor toca el Vec mientras este lector está marcado
    // (lo esperan en `lock_for_write`); los demás lectores sólo leen.
    let t = unsafe { &*TABLA.as_mut_ptr() };
    let hay = t.iter().any(|v| v.cr3 == cr3 && vaddr >= v.inicio && vaddr < v.fin);
    r.fetch_sub(1, Ordering::SeqCst);
    Some(hay)
}

/// Si `vaddr` (alineada) cae en un tramo de `cr3`, rellena `marco` (4 KiB, ya a
/// cero) con el trozo de fichero correspondiente.
/// Se llama desde el #PF bajo el cerrojo grande, y también desde la
/// validación de punteros de usuario (`is_user_range_safe`), que corre SIN él
/// en los intentos de `stat`/`open`/`read`; la tabla se suelta ANTES de leer
/// del VFS (la lectura puede respirar y tardar).
/// [T-179] Una lectura que se queda corta antes del fin del fichero devuelve
/// `Fallido`: antes el error se ignoraba y la página quedaba a cero para
/// siempre. En un intento, ext2 no va al disco (aborta con EIO); la página a
/// cero se mapeaba igual y la syscall repetida con el cerrojo leía ceros: la
/// ruta "/dev/null" de libuv salía vacía, el hijo de uv_spawn moría con 127
/// antes de execve y AutoMoc no compilaba Qt6 (T-109).
pub fn rellenar_desde_fichero(cr3: u64, vaddr: usize, marco: &mut [u8]) -> Relleno {
    let (path, path_len, off) = {
        let t = TABLA.lock();
        match t.iter().find(|v| v.cr3 == cr3 && vaddr >= v.inicio && vaddr < v.fin) {
            Some(v) => (v.path, v.path_len, v.offset + (vaddr - v.inicio) as u64),
            None => return Relleno::SinTramo,
        }
    };
    let Ok(path_str) = core::str::from_utf8(&path[..path_len]) else {
        return relleno_fallido("ruta no UTF-8", vaddr, off, 0, -1, "");
    };
    // Más allá del fin del fichero: ceros (Linux daría SIGBUS a partir de la
    // página siguiente al fin; aquí la cola queda a cero, como el .bss).
    let mut hecho = 0usize;
    while hecho < marco.len() {
        let (motivo, err) = match crate::drivers::storage::vfs::con_fs(path_str, |fs| fs.leer(path_str, off + hecho as u64, &mut marco[hecho..])) {
            Some(Ok(n)) if n > 0 => { hecho += n; continue }
            Some(Ok(_)) => ("lectura 0", 0),
            Some(Err(e)) => ("error del fs", e as i64),
            None => ("VFS no disponible", -1),
        };
        // Corto en el fin del fichero: lo normal en la última página.
        let tam = crate::drivers::storage::vfs::tam_fs(path_str).unwrap_or(0) as u64;
        if off + hecho as u64 >= tam { break }
        return relleno_fallido(motivo, vaddr, off, hecho, err, path_str);
    }
    PAGINAS_DESDE_FICHERO.fetch_add(1, Ordering::Relaxed);
    BYTES_DESDE_FICHERO.fetch_add(hecho as u64, Ordering::Relaxed);
    Relleno::Hecho
}

/// [T-179] Relleno que no pudo leer su trozo de fichero. En un intento sin el
/// cerrojo grande es lo esperado (no se espera al disco ni al VFS): se aborta
/// el intento, en silencio. Con el cerrojo es un error de lectura real: se
/// cuenta y se anuncia por serie.
fn relleno_fallido(motivo: &str, vaddr: usize, off: u64, hecho: usize, err: i64, ruta: &str) -> Relleno {
    if crate::arch::bkl::en_intento() {
        crate::arch::bkl::abortar_intento();
        RELLENOS_APLAZADOS.fetch_add(1, Ordering::Relaxed);
        return Relleno::Fallido;
    }
    RELLENOS_FALLIDOS.fetch_add(1, Ordering::Relaxed);
    use crate::drivers::serial::{write_str, write_hex};
    let _linea = crate::drivers::serial::bloque(); // una sola línea en la serie
    write_str("[VMA] relleno incompleto: ");
    write_str(motivo);
    write_str(" vaddr=");
    write_hex(vaddr);
    write_str(" off=");
    write_hex(off as usize);
    write_str(" hecho=");
    write_hex(hecho);
    write_str(" err=");
    write_hex(err as usize);
    write_str(" ruta=");
    write_str(ruta);
    write_str("\n");
    Relleno::Fallido
}

/// ¿Hay algún tramo MAP_SHARED de sólo lectura que solape `[lo, hi)`?
pub fn hay_compartido_en(cr3: u64, lo: usize, hi: usize) -> bool {
    TABLA.lock().iter().any(|v| v.cr3 == cr3 && v.compartido && v.fin > lo && v.inicio < hi)
}

/// Nº de tramos vivos (diagnóstico).
pub fn vivas() -> usize { TABLA.lock().len() }
