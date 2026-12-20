//! Cachés de ext2: bloques (asociativa por conjuntos), rutas, volcado diferido y contadores.
//!
//! Separado de `fs/ext2.rs` sin cambios en el código (T-264).

use super::*;

/// [T-001] Caché de bloques: `tags[i]` = número de bloque + 1 (0 = vacía).
/// [2.1.1] Asociativa por conjuntos (VIAS huecos por conjunto, se expulsa el
/// menos usado recientemente). Era de correspondencia directa (`b % ranuras`):
/// con bloques de 4 KiB el mapa de bits (bloque 32) y la tabla de inodos
/// (bloque 2080) caían en el MISMO hueco y cada write() releía los dos del
/// disco (146 lecturas de cada uno al escribir 72 bloques con dd).
pub(super) struct CacheBloques {
    datos: Vec<u8>,
    /// [2.2.0] Caché grande: marcos físicos de 4 KiB (direcciones virtuales del
    /// mapa directo) en vez de `datos`, que vive en el heap del núcleo (64 MiB
    /// en total y como mucho 4 MiB por reserva). Vacío = se usa `datos`.
    frames: Vec<usize>,
    tags: Vec<u32>,
    usos: Vec<u32>,
    reloj: u32,
    pub(super) ranuras: usize,
    conjuntos: usize,
    pub(super) aciertos: u64,
    pub(super) fallos: u64,
}

const VIAS: usize = 8;

const CACHE_BYTES: usize = 2 * 1024 * 1024;

/// [2.2.0] La raíz se queda con una caché de bloques de RAM/16 (entre 2 y 64
/// MiB; 32 MiB con 512 MiB) en marcos físicos. Con 2 MiB, releer un fichero de
/// 16 MiB recién escrito iba al disco entero cada vez: 89 MB/s con KVM frente
/// a 20 GB/s de Linux, que lo sirve de su caché de páginas. Se reserva entera
/// al montar —no crece ni encoge con el uso, así que no se confunde con una
/// fuga— y sólo una instancia la tiene (las demás, los 2 MiB de siempre).
const CACHE_GRANDE_MAX: usize = 64 * 1024 * 1024;
static CACHE_GRANDE_OCUPADA: core::sync::atomic::AtomicBool = core::sync::atomic::AtomicBool::new(false);

/// [2.2.0] Entradas de la caché ruta -> inodo (correspondencia directa por hash).
const PATH_CACHE_SLOTS: usize = 128;

#[inline]
fn path_hash(s: &str) -> u64 {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for b in s.bytes() { h = (h ^ b as u64).wrapping_mul(0x100_0000_01b3); }
    h
}

/// [2.2.0] Caché ruta -> número de inodo para TODAS las resoluciones (antes
/// sólo `leer`, con 16 entradas): `stat` y `open` recorrían la ruta desde la
/// raíz leyendo cada directorio. Se vacía con cualquier cambio del árbol
/// (`olvidar_rutas`); no guarda resultados negativos.
pub(super) struct PathCache {
    slots: Vec<Option<(u64, String, u32)>>,
}

impl PathCache {
    pub(super) fn new() -> PathCache { PathCache { slots: Vec::new() } }
    pub(super) fn get(&self, ruta: &str) -> Option<u32> {
        if self.slots.is_empty() { return None; }
        let h = path_hash(ruta);
        match &self.slots[(h as usize) % PATH_CACHE_SLOTS] {
            Some((hh, r, num)) if *hh == h && r == ruta => Some(*num),
            _ => None,
        }
    }
    pub(super) fn put(&mut self, ruta: &str, num: u32) {
        if self.slots.is_empty() { self.slots.resize(PATH_CACHE_SLOTS, None); }
        let h = path_hash(ruta);
        self.slots[(h as usize) % PATH_CACHE_SLOTS] = Some((h, String::from(ruta), num));
    }
    pub(super) fn remove(&mut self, ruta: &str) {
        if self.slots.is_empty() { return; }
        let h = path_hash(ruta);
        let i = (h as usize) % PATH_CACHE_SLOTS;
        if matches!(&self.slots[i], Some((hh, r, _)) if *hh == h && r == ruta) { self.slots[i] = None; }
    }
    pub(super) fn clear(&mut self) { for s in self.slots.iter_mut() { *s = None; } }
    /// [2.2.0] Quita toda ruta que lleve al inodo `num` (con cualquier
    /// grafía, por un enlace simbólico o por otro enlace duro). Al borrar un
    /// fichero que no es directorio basta con esto: nada se resuelve A TRAVÉS
    /// de él, y el número puede reutilizarse enseguida para otro fichero.
    pub(super) fn forget_inode(&mut self, num: u32) {
        for s in self.slots.iter_mut() {
            if matches!(s, Some((_, _, n)) if *n == num) { *s = None; }
        }
    }
}

/// [2.1.1] Tamaño máximo de un tramo leído de una vez (= el búfer DMA del IDE):
/// los bloques físicamente contiguos que faltan en caché se piden en UNA orden
/// al disco en vez de una por bloque. Con KVM cada orden ATA cuesta ~15 salidas
/// de la VM; leer un ELF de 1,4 MB pasa de ~700 órdenes a ~25.
pub(super) const TRAMO_BYTES: usize = 64 * 1024;

/// [2.2.0] Tramo máximo al VOLCAR bloques contiguos: lo que admite una orden
/// DMA grande del IDE (ver `ata::DMA_BYTES_LARGE`). La lectura adelantada
/// sigue en TRAMO_BYTES para no barrer la caché.
pub(super) const TRAMO_ESCRITURA_BYTES: usize = 2 * 1024 * 1024;

/// [2.1.1] Tope de bloques sucios en memoria antes de volcarlos (también a
/// mitad de una operación). [2.2.0] 4 MiB (antes 1): cada vaciado reescribe
/// también el mapa de bits y los indirectos que tocan los bloques nuevos, y
/// con KVM lo que cuesta es cada orden al disco, no su tamaño.
pub(super) const LOTE_MAX_BYTES: usize = 4 * 1024 * 1024;

/// [2.2.0] Volcado diferido, como Linux: los bloques sucios se quedan en
/// memoria hasta 5 s desde el primer cambio (o hasta `fsync`/`sync`/`syncfs`,
/// desmontar, apagar, E/S cruda al disco o `LOTE_MAX_BYTES`). Antes cada
/// operación los escribía al terminar: crear y borrar un fichero vacío
/// costaba 2,7 ms con KVM (unos 250 accesos al IDE).
pub const VOLCADO_DIFERIDO_TICKS: u64 = 500;

/// [2.2.0] Plazo vigente en ticks de 10 ms (= centisegundos), ajustable en
/// /proc/sys/vm/dirty_expire_centisecs como en Linux.
pub static VOLCADO_PLAZO: core::sync::atomic::AtomicU64 =
    core::sync::atomic::AtomicU64::new(VOLCADO_DIFERIDO_TICKS);

#[inline]
pub(super) fn plazo() -> u64 { VOLCADO_PLAZO.load(core::sync::atomic::Ordering::Relaxed) }

impl CacheBloques {
    pub(super) fn nueva(bs: usize) -> CacheBloques {
        if let Some(c) = CacheBloques::nueva_grande(bs) { return c; }
        let ranuras = ((CACHE_BYTES / bs).max(16) / VIAS).max(1) * VIAS;
        CacheBloques {
            datos: alloc::vec![0u8; ranuras * bs], frames: Vec::new(), tags: alloc::vec![0u32; ranuras],
            usos: alloc::vec![0u32; ranuras], reloj: 0, ranuras, conjuntos: ranuras / VIAS,
            aciertos: 0, fallos: 0,
        }
    }

    /// [2.2.0] Ver `CACHE_GRANDE_MAX`. `None` si ya la tiene otra instancia, si
    /// el bloque no cabe en un marco o si no hay marcos para más de 2 MiB.
    fn nueva_grande(bs: usize) -> Option<CacheBloques> {
        use core::sync::atomic::Ordering;
        const MARCO: usize = 4096;
        if bs == 0 || bs > MARCO || MARCO % bs != 0 { return None; }
        if CACHE_GRANDE_OCUPADA.swap(true, Ordering::AcqRel) { return None; }
        let (total, libres, _, _) = crate::mem::frame_alloc::stats();
        let bytes = (total * MARCO / 16).min(CACHE_GRANDE_MAX).min(libres * MARCO / 4);
        // Múltiplo de VIAS ranuras: VIAS marcos dan VIAS * (MARCO / bs) ranuras.
        let quiero = (bytes / MARCO) / VIAS * VIAS;
        if quiero * MARCO <= CACHE_BYTES {
            CACHE_GRANDE_OCUPADA.store(false, Ordering::Release);
            return None;
        }
        let mut frames: Vec<usize> = Vec::with_capacity(quiero);
        while frames.len() < quiero {
            match crate::mem::frame_alloc::allocate() {
                Some(p) => frames.push(crate::mem::paging::phys_to_virt(p)),
                None => break,
            }
        }
        frames.truncate(frames.len() / VIAS * VIAS);
        if frames.len() * MARCO <= CACHE_BYTES {
            for &v in &frames { crate::mem::frame_alloc::free(crate::mem::paging::virt_to_phys(v)); }
            CACHE_GRANDE_OCUPADA.store(false, Ordering::Release);
            return None;
        }
        let ranuras = frames.len() * (MARCO / bs);
        {
            let _linea = crate::drivers::serial::block();
            crate::drivers::serial::write_str("[EXT2] cache de bloques grande: ");
            crate::drivers::serial::write_usize(frames.len() * MARCO / 1024);
            crate::drivers::serial::write_str(" KiB en marcos fisicos\n");
        }
        Some(CacheBloques {
            datos: Vec::new(), frames, tags: alloc::vec![0u32; ranuras],
            usos: alloc::vec![0u32; ranuras], reloj: 0, ranuras, conjuntos: ranuras / VIAS,
            aciertos: 0, fallos: 0,
        })
    }

    /// Bytes de la ranura `r`.
    #[inline] pub(super) fn ranura(&self, r: usize, bs: usize) -> &[u8] {
        if self.frames.is_empty() { return &self.datos[r * bs..(r + 1) * bs]; }
        let off = r * bs;
        unsafe { core::slice::from_raw_parts((self.frames[off / 4096] + off % 4096) as *const u8, bs) }
    }
    #[inline] fn ranura_mut(&mut self, r: usize, bs: usize) -> &mut [u8] {
        if self.frames.is_empty() { return &mut self.datos[r * bs..(r + 1) * bs]; }
        let off = r * bs;
        unsafe { core::slice::from_raw_parts_mut((self.frames[off / 4096] + off % 4096) as *mut u8, bs) }
    }
    /// [2.2.0] Copia sólo `out.len()` bytes desde `off` del bloque `b` (un
    /// inodo de 128-256 bytes), sin copiar el bloque entero.
    pub(super) fn buscar_trozo(&mut self, b: u32, bs: usize, off: usize, out: &mut [u8]) -> bool {
        match self.hallar(b) {
            Some(r) => {
                let n = out.len();
                out.copy_from_slice(&self.ranura(r, bs)[off..off + n]);
                self.tocar(r);
                self.aciertos += 1;
                true
            }
            None => { self.fallos += 1; false }
        }
    }
    /// Hueco que contiene el bloque `b`, si está.
    #[inline] pub(super) fn hallar(&self, b: u32) -> Option<usize> {
        let base = ((b as usize) % self.conjuntos) * VIAS;
        let t = b.wrapping_add(1);
        (base..base + VIAS).find(|&r| self.tags[r] == t)
    }
    #[inline] pub(super) fn tocar(&mut self, r: usize) {
        self.reloj = self.reloj.wrapping_add(1);
        self.usos[r] = self.reloj;
    }
    /// Hueco libre del conjunto de `b` o, si no hay, el menos usado.
    fn victima(&self, b: u32) -> usize {
        let base = ((b as usize) % self.conjuntos) * VIAS;
        if let Some(r) = (base..base + VIAS).find(|&r| self.tags[r] == 0) { return r; }
        (base..base + VIAS).max_by_key(|&r| self.reloj.wrapping_sub(self.usos[r])).unwrap_or(base)
    }
    pub(super) fn buscar(&mut self, b: u32, bs: usize, out: &mut [u8]) -> bool {
        match self.hallar(b) {
            Some(r) => {
                out[..bs].copy_from_slice(self.ranura(r, bs));
                self.tocar(r);
                self.aciertos += 1;
                true
            }
            None => { self.fallos += 1; false }
        }
    }
    /// [2.2.0] `f` sobre el bloque `b` en su sitio, sin copiarlo (None si no
    /// está). `f` corre con el cerrojo de la caché tomado: no debe volver al ext2.
    pub(super) fn with_block<R>(&mut self, b: u32, bs: usize, f: impl FnOnce(&[u8]) -> R) -> Option<R> {
        match self.hallar(b) {
            Some(r) => {
                self.tocar(r);
                self.aciertos += 1;
                Some(f(self.ranura(r, bs)))
            }
            None => { self.fallos += 1; None }
        }
    }
    pub(super) fn guardar(&mut self, b: u32, bs: usize, src: &[u8]) {
        let r = match self.hallar(b) { Some(r) => r, None => self.victima(b) };
        self.ranura_mut(r, bs).copy_from_slice(&src[..bs]);
        self.tags[r] = b.wrapping_add(1);
        self.tocar(r);
    }
    pub(super) fn descartar_todo(&mut self) { for t in self.tags.iter_mut() { *t = 0; } }
    /// [2.1.1] ¿Está el bloque en caché? Sin copiarlo ni contar estadística.
    #[inline] pub(super) fn contiene(&self, b: u32) -> bool { self.hallar(b).is_some() }
    pub(super) fn invalidar(&mut self, b: u32) {
        if let Some(r) = self.hallar(b) { self.tags[r] = 0; }
    }
}

impl Drop for CacheBloques {
    fn drop(&mut self) {
        if self.frames.is_empty() { return; }
        for &v in &self.frames { crate::mem::frame_alloc::free(crate::mem::paging::virt_to_phys(v)); }
        CACHE_GRANDE_OCUPADA.store(false, core::sync::atomic::Ordering::Release);
    }
}

/// [2.2.0] Bytes de bloques escritos y aún no volcados, de todos los ext2
/// montados (`Dirty:` de /proc/meminfo).
pub static BYTES_SUCIOS: core::sync::atomic::AtomicU64 = core::sync::atomic::AtomicU64::new(0);

/// [2.2.0] Los últimos `FSYNCS_N` `fsync` sobre un sistema de ficheros:
/// (TSC al entrar, ciclos dentro, ciclos del vaciado de la caché del disco).
/// /proc/perfil_disco los lista (`fsync <t0> <ciclos> <vaciado>`) para ver el
/// ritmo de un bucle de escribir + `fsync` desde fuera (la línea base).
pub const FSYNCS_N: usize = 128;
pub static FSYNCS: crate::arch::spinlock::Spinlock<([(u64, u64, u64); FSYNCS_N], usize)> =
    crate::arch::spinlock::Spinlock::new(([(0, 0, 0); FSYNCS_N], 0));

pub fn anotar_fsync(t0: u64, ciclos: u64, vaciado: u64) {
    let mut g = FSYNCS.lock();
    let i = g.1 % FSYNCS_N;
    g.0[i] = (t0, ciclos, vaciado);
    g.1 += 1;
}

/// [2.2.0] Sube con cada bloque escrito o modificado en cualquier ext2
/// (`escribir_bloque`, `modificar_bloque`: los dos únicos caminos que cambian
/// el contenido; el volcado sólo copia al disco lo que ya cambió).
pub static GENERACION: core::sync::atomic::AtomicU64 = core::sync::atomic::AtomicU64::new(1);

/// [2.2.0] Volcados hechos por plazo vencido (no por `fsync`/`sync`).
pub static VOLCADOS_DIFERIDOS: core::sync::atomic::AtomicU64 = core::sync::atomic::AtomicU64::new(0);

/// [2.2.0] Contadores acumulados para /proc/perfil_disco: de dónde sale el
/// tiempo de escribir un fichero y de su `fsync` (ciclos TSC).
pub mod perfil {
    use core::sync::atomic::AtomicU64;
    pub static ESCRITURAS: AtomicU64 = AtomicU64::new(0);
    pub static CICLOS_ESCRITURA: AtomicU64 = AtomicU64::new(0);
    pub static CICLOS_ASIGNAR: AtomicU64 = AtomicU64::new(0);
    pub static CICLOS_TRUNCAR: AtomicU64 = AtomicU64::new(0);
    pub static VACIADOS_LOTE: AtomicU64 = AtomicU64::new(0);
    pub static TRAMOS: AtomicU64 = AtomicU64::new(0);
    pub static BLOQUES_VOLCADOS: AtomicU64 = AtomicU64::new(0);
    pub static CICLOS_VACIAR_LOTE: AtomicU64 = AtomicU64::new(0);
    pub static CICLOS_TRAMOS_DISCO: AtomicU64 = AtomicU64::new(0);
    pub static SUPERBLOQUES: AtomicU64 = AtomicU64::new(0);
    pub static CICLOS_SUPERBLOQUES: AtomicU64 = AtomicU64::new(0);
    pub static VOLCADOS: AtomicU64 = AtomicU64::new(0);
    pub static CICLOS_VOLCADO: AtomicU64 = AtomicU64::new(0);
    // [2.2.0] Lectura de un fichero: `sys_read` entero y sus partes (tamaño
    // por `metadatos`, validar el búfer del usuario, `leer` del ext2) y,
    // dentro de `leer`, resolver la ruta, mapear bloques, tramo y copiar bloques.
    pub static LECT_LLAMADAS: AtomicU64 = AtomicU64::new(0);
    pub static LECT_CICLOS: AtomicU64 = AtomicU64::new(0);
    pub static LECT_CICLOS_METADATOS: AtomicU64 = AtomicU64::new(0);
    pub static LECT_CICLOS_VALIDAR: AtomicU64 = AtomicU64::new(0);
    pub static LECTURAS: AtomicU64 = AtomicU64::new(0);
    pub static CICLOS_LECTURA: AtomicU64 = AtomicU64::new(0);
    pub static CICLOS_LEER_RESOLVER: AtomicU64 = AtomicU64::new(0);
    pub static CICLOS_LEER_MAPEAR: AtomicU64 = AtomicU64::new(0);
    pub static CICLOS_LEER_TRAMO: AtomicU64 = AtomicU64::new(0);
    /// Bloques enteros que `leer` copió de la caché por el camino agrupado.
    pub static LECT_BLOQUES_DIRECTOS: AtomicU64 = AtomicU64::new(0);
    pub static CICLOS_LEER_BLOQUES: AtomicU64 = AtomicU64::new(0);
}
