// kernel/src/fs/ext2.rs — ext2 de LECTURA/ESCRITURA bajo el contrato
// `SistemaDeFicheros` (ciclo 51, lote 2).
//
// Principios:
//   • Formato ext2 estándar rev 1 (lo que crea `mke2fs -t ext2` en Linux): el
//     volumen que escribe Portix debe pasar `e2fsck -fn` en el anfitrión y
//     poder leerse con `debugfs`. Nada de "ext2 propio".
//   • [T-001] Caché de bloques: arena fija (2 MiB; la raíz, RAM/16 entre 2 y
//     64 MiB, ver CACHE_GRANDE_MAX), asociativa por conjuntos. Las lecturas
//     repetidas de inodos, directorios, mapas de bits e indirectos se sirven
//     de memoria. [2.2.0] Las escrituras ya no van al disco en el acto: se
//     quedan en el lote hasta VOLCADO_DIFERIDO_TICKS (5 s, como Linux), un
//     fsync/sync/syncfs, desmontar, apagar o LOTE_MAX_BYTES; el volumen
//     volcado pasa `e2fsck -fn`. Aciertos y fallos se cuentan y `bench` los
//     publica. El superbloque y la tabla de descriptores de grupo viven en
//     memoria y se vuelcan (primario + copias de respaldo) con el lote.
//   • Se rechaza montar cualquier volumen con características `incompat`
//     desconocidas (p. ej. extents de ext4) o `ro_compat` que no sepamos
//     mantener: antes "no montado" que "corrompido".
//   • [T-001] Mapeo de bloques: 12 directos + indirecto simple, doble y
//     triple (tabla genérica por niveles); más allá, EFBIG.
//   • Sin `unwrap`; los errores son errno positivos (`Resultado`).

use alloc::string::String;
use alloc::vec::Vec;
use crate::drivers::storage::registry;
use super::{errno, EntradaDir, InformeVerificacion, Metadatos, Resultado, SistemaDeFicheros};

const MAGIA: u16 = 0xEF53;
const RAIZ: u32 = 2;
const INCOMPAT_FILETYPE: u32 = 0x0002;
const ROCOMPAT_SPARSE_SUPER: u32 = 0x0001;
const ROCOMPAT_LARGE_FILE: u32 = 0x0002;
/// [T-090] Nombres de las características de ext2/3/4, para el motivo de un
/// montaje rechazado o de solo lectura (los de `mke2fs -O`).
const NOMBRES_INCOMPAT: [(u32, &str); 16] = [
    (0x1, "compression"), (0x2, "filetype"), (0x4, "needs_recovery"), (0x8, "journal_dev"),
    (0x10, "meta_bg"), (0x40, "extents"), (0x80, "64bit"), (0x100, "mmp"),
    (0x200, "flex_bg"), (0x400, "ea_inode"), (0x1000, "dirdata"), (0x2000, "metadata_csum_seed"),
    (0x4000, "large_dir"), (0x8000, "inline_data"), (0x10000, "encrypt"), (0x20000, "casefold"),
];
const NOMBRES_ROCOMPAT: [(u32, &str); 14] = [
    (0x1, "sparse_super"), (0x2, "large_file"), (0x4, "btree_dir"), (0x8, "huge_file"),
    (0x10, "uninit_bg"), (0x20, "dir_nlink"), (0x40, "extra_isize"), (0x100, "quota"),
    (0x200, "bigalloc"), (0x400, "metadata_csum"), (0x1000, "read-only"), (0x2000, "project"),
    (0x8000, "verity"), (0x10000, "orphan_present"),
];

/// "extents, 64bit (0xc0)": los nombres de los bits de `bits` y su valor.
fn nombrar(bits: u32, tabla: &[(u32, &str)]) -> String {
    let mut s = String::new();
    let mut resto = bits;
    for (b, n) in tabla {
        if bits & b != 0 {
            if !s.is_empty() { s.push_str(", "); }
            s.push_str(n);
            resto &= !b;
        }
    }
    if resto != 0 {
        if !s.is_empty() { s.push_str(", "); }
        s.push_str(&alloc::format!("bits desconocidos {:#x}", resto));
    }
    alloc::format!("{} ({:#x})", s, bits)
}

/// [T-090] Por qué no se montó un volumen.
pub enum Rechazo {
    /// Motivo fijo (superbloque ilegible, geometría…).
    Fijo(&'static str),
    /// Características `incompat` que este ext2 no sabe leer (ext3 por
    /// recuperar, ext4 con extents, …): el valor desconocido.
    Incompat(u32),
    /// Características `ro_compat` desconocidas con escritura pedida y sin
    /// solo lectura automática (el montaje de la raíz).
    RoCompat(u32),
}

impl Rechazo {
    pub fn texto(&self) -> String {
        match self {
            Rechazo::Fijo(m) => String::from(*m),
            Rechazo::Incompat(b) => alloc::format!(
                "características incompat que ext2 no sabe mantener: {}; antes no montado que corrompido",
                nombrar(*b, &NOMBRES_INCOMPAT)),
            Rechazo::RoCompat(b) => alloc::format!(
                "características ro_compat desconocidas: {}", nombrar(*b, &NOMBRES_ROCOMPAT)),
        }
    }
}
const S_IFMT: u16 = 0o170000;
const S_IFDIR: u16 = 0o040000;
const S_IFREG: u16 = 0o100000;
const S_IFLNK: u16 = 0o120000;
const S_IFIFO: u16 = 0o010000;
const S_IFSOCK: u16 = 0o140000;
const TIPO_REG: u8 = 1;
const TIPO_SOCK: u8 = 12; // ext2 dir_entry file_type: 0xC = socket
const TIPO_DIR: u8 = 2;
const TIPO_LNK: u8 = 7;
const TIPO_FIFO: u8 = 5;
const NOMBRE_MAX: usize = 255;

fn rd16(b: &[u8], o: usize) -> u16 { u16::from_le_bytes([b[o], b[o + 1]]) }
fn rd32(b: &[u8], o: usize) -> u32 { u32::from_le_bytes([b[o], b[o + 1], b[o + 2], b[o + 3]]) }
fn wr16(b: &mut [u8], o: usize, v: u16) { b[o..o + 2].copy_from_slice(&v.to_le_bytes()); }
fn wr32(b: &mut [u8], o: usize, v: u32) { b[o..o + 4].copy_from_slice(&v.to_le_bytes()); }

fn ahora() -> u32 {
    let t = crate::time::rtc::now_epoch();
    if t < 0 { 0 } else if t > u32::MAX as i64 { u32::MAX } else { t as u32 }
}

fn limpiar(ruta: &str) -> &str {
    let c = ruta.trim_end_matches('/');
    if c.is_empty() { "/" } else { c }
}

/// Inodo en memoria (los campos de los 128 bytes estándar que se usan).
#[derive(Clone)]
struct Inodo {
    modo: u16,
    uid: u16,
    tam: u32,
    atime: u32,
    ctime: u32,
    mtime: u32,
    dtime: u32,
    gid: u16,
    enlaces: u16,
    bloques512: u32,
    flags: u32,
    bloque: [u32; 15],
    tam_alto: u32,
    /// [2.2.0] Inodo recién creado: al escribirlo se pone a cero su hueco en
    /// la tabla (los campos que no se interpretan no heredan nada del inodo
    /// que ocupó antes ese número). Antes cada `Inodo` llevaba una copia cruda
    /// de sus bytes en un `Vec` (una reserva por `leer_inodo`, tres por `stat`)
    /// sólo para reescribir igual esos campos; ahora se escriben los campos
    /// conocidos encima de los bytes que hay en disco al escribir, que es lo
    /// mismo y no deshace cambios ajenos.
    fresh: bool,
}

/// [2.2.0] Desplazamiento de la entrada de un bloque de directorio con hueco
/// para una nueva de `necesario` bytes. Err(EIO) si un `rec_len` no es válido
/// (las mismas comprobaciones que tenía `anadir_entrada`).
fn dir_room(d: &[u8], necesario: usize) -> Result<Option<usize>, i32> {
    let bs = d.len();
    let mut o = 0usize;
    while o + 8 <= bs {
        let e_ino = rd32(d, o);
        let rec = rd16(d, o + 4) as usize;
        if rec < 8 || o + rec > bs { return Err(errno::EIO); }
        let usado = if e_ino == 0 { 0 } else { (8 + d[o + 6] as usize + 3) & !3 };
        if rec >= usado && rec - usado >= necesario { return Ok(Some(o)); }
        o += rec;
    }
    Ok(None)
}

/// [2.2.0] (desplazamiento, anterior) de la entrada `nombre` en un bloque de
/// directorio (las mismas comprobaciones que tenía `quitar_entrada`).
fn dir_entry_pos(d: &[u8], nombre: &[u8]) -> Result<Option<(usize, Option<usize>)>, i32> {
    let bs = d.len();
    let mut o = 0usize;
    let mut prev: Option<usize> = None;
    while o + 8 <= bs {
        let e_ino = rd32(d, o);
        let rec = rd16(d, o + 4) as usize;
        let nl = d[o + 6] as usize;
        if rec < 8 || o + rec > bs { return Err(errno::EIO); }
        if e_ino != 0 && o + 8 + nl <= bs && &d[o + 8..o + 8 + nl] == nombre { return Ok(Some((o, prev))); }
        prev = Some(o);
        o += rec;
    }
    Ok(None)
}

/// [2.2.0] Inodo de la entrada `nombre` en un bloque de directorio (las mismas
/// comprobaciones que `recorrer_dir`). Err(EIO) si un `rec_len` no es válido.
fn scan_dir_block(d: &[u8], nombre: &[u8]) -> Result<Option<u32>, i32> {
    let bs = d.len();
    let mut o = 0usize;
    while o + 8 <= bs {
        let ino = rd32(d, o);
        let rec = rd16(d, o + 4) as usize;
        let nl = d[o + 6] as usize;
        if rec < 8 || o + rec > bs { return Err(errno::EIO); }
        if ino != 0 && nl > 0 && nl == nombre.len() && o + 8 + nl <= bs && &d[o + 8..o + 8 + nl] == nombre {
            return Ok(Some(ino));
        }
        o += rec;
    }
    Ok(None)
}

impl Inodo {
    fn de_bytes(b: &[u8]) -> Inodo {
        let mut bloque = [0u32; 15];
        for i in 0..15 { bloque[i] = rd32(b, 40 + i * 4); }
        Inodo {
            modo: rd16(b, 0), uid: rd16(b, 2), tam: rd32(b, 4), atime: rd32(b, 8), ctime: rd32(b, 12),
            mtime: rd32(b, 16), dtime: rd32(b, 20), gid: rd16(b, 24), enlaces: rd16(b, 26),
            bloques512: rd32(b, 28), flags: rd32(b, 32), bloque, tam_alto: rd32(b, 108),
            fresh: false,
        }
    }
    fn nuevo(modo: u16, tam_inodo: usize) -> Inodo {
        let t = ahora();
        let _ = tam_inodo;
        let mut i = Inodo::de_bytes(&[0u8; 128]);
        i.fresh = true;
        i.modo = modo; i.atime = t; i.ctime = t; i.mtime = t; i.enlaces = 1;
        // [T-001] el nodo pertenece a quien lo crea (euid/egid del proceso), como en Linux
        i.uid = crate::process::current_fsuid().min(0xFFFF) as u16;
        i.gid = crate::process::current_fsgid().min(0xFFFF) as u16;
        i
    }
    /// Escribe los campos conocidos en los primeros 128 bytes de `b`.
    fn write_fields(&self, b: &mut [u8]) {
        wr16(b, 0, self.modo); wr16(b, 2, self.uid); wr32(b, 4, self.tam);
        wr32(b, 8, self.atime); wr32(b, 12, self.ctime); wr32(b, 16, self.mtime);
        wr32(b, 20, self.dtime); wr16(b, 24, self.gid); wr16(b, 26, self.enlaces);
        wr32(b, 28, self.bloques512); wr32(b, 32, self.flags);
        for i in 0..15 { wr32(b, 40 + i * 4, self.bloque[i]); }
        wr32(b, 108, self.tam_alto);
    }
    fn es_dir(&self) -> bool { self.modo & S_IFMT == S_IFDIR }
    fn es_reg(&self) -> bool { self.modo & S_IFMT == S_IFREG }
    fn es_lnk(&self) -> bool { self.modo & S_IFMT == S_IFLNK }
    fn tamano(&self) -> u64 {
        if self.es_reg() { ((self.tam_alto as u64) << 32) | self.tam as u64 } else { self.tam as u64 }
    }
    /// Enlace "rápido": destino guardado en el propio campo i_block.
    fn enlace_rapido(&self) -> bool { self.es_lnk() && self.bloques512 == 0 }
}

/// [T-001] Caché de bloques: `tags[i]` = número de bloque + 1 (0 = vacía).
/// [2.1.1] Asociativa por conjuntos (VIAS huecos por conjunto, se expulsa el
/// menos usado recientemente). Era de correspondencia directa (`b % ranuras`):
/// con bloques de 4 KiB el mapa de bits (bloque 32) y la tabla de inodos
/// (bloque 2080) caían en el MISMO hueco y cada write() releía los dos del
/// disco (146 lecturas de cada uno al escribir 72 bloques con dd).
struct CacheBloques {
    datos: Vec<u8>,
    /// [2.2.0] Caché grande: marcos físicos de 4 KiB (direcciones virtuales del
    /// mapa directo) en vez de `datos`, que vive en el heap del núcleo (64 MiB
    /// en total y como mucho 4 MiB por reserva). Vacío = se usa `datos`.
    frames: Vec<usize>,
    tags: Vec<u32>,
    usos: Vec<u32>,
    reloj: u32,
    ranuras: usize,
    conjuntos: usize,
    aciertos: u64,
    fallos: u64,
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
struct PathCache {
    slots: Vec<Option<(u64, String, u32)>>,
}

impl PathCache {
    fn new() -> PathCache { PathCache { slots: Vec::new() } }
    fn get(&self, ruta: &str) -> Option<u32> {
        if self.slots.is_empty() { return None; }
        let h = path_hash(ruta);
        match &self.slots[(h as usize) % PATH_CACHE_SLOTS] {
            Some((hh, r, num)) if *hh == h && r == ruta => Some(*num),
            _ => None,
        }
    }
    fn put(&mut self, ruta: &str, num: u32) {
        if self.slots.is_empty() { self.slots.resize(PATH_CACHE_SLOTS, None); }
        let h = path_hash(ruta);
        self.slots[(h as usize) % PATH_CACHE_SLOTS] = Some((h, String::from(ruta), num));
    }
    fn remove(&mut self, ruta: &str) {
        if self.slots.is_empty() { return; }
        let h = path_hash(ruta);
        let i = (h as usize) % PATH_CACHE_SLOTS;
        if matches!(&self.slots[i], Some((hh, r, _)) if *hh == h && r == ruta) { self.slots[i] = None; }
    }
    fn clear(&mut self) { for s in self.slots.iter_mut() { *s = None; } }
    /// [2.2.0] Quita toda ruta que lleve al inodo `num` (con cualquier
    /// grafía, por un enlace simbólico o por otro enlace duro). Al borrar un
    /// fichero que no es directorio basta con esto: nada se resuelve A TRAVÉS
    /// de él, y el número puede reutilizarse enseguida para otro fichero.
    fn forget_inode(&mut self, num: u32) {
        for s in self.slots.iter_mut() {
            if matches!(s, Some((_, _, n)) if *n == num) { *s = None; }
        }
    }
}

/// [2.1.1] Tamaño máximo de un tramo leído de una vez (= el búfer DMA del IDE):
/// los bloques físicamente contiguos que faltan en caché se piden en UNA orden
/// al disco en vez de una por bloque. Con KVM cada orden ATA cuesta ~15 salidas
/// de la VM; leer un ELF de 1,4 MB pasa de ~700 órdenes a ~25.
const TRAMO_BYTES: usize = 64 * 1024;

/// [2.2.0] Tramo máximo al VOLCAR bloques contiguos: lo que admite una orden
/// DMA grande del IDE (ver `ata::DMA_BYTES_GRANDE`). La lectura adelantada
/// sigue en TRAMO_BYTES para no barrer la caché.
const TRAMO_ESCRITURA_BYTES: usize = 2 * 1024 * 1024;

/// [2.1.1] Tope de bloques sucios en memoria antes de volcarlos (también a
/// mitad de una operación). [2.2.0] 4 MiB (antes 1): cada vaciado reescribe
/// también el mapa de bits y los indirectos que tocan los bloques nuevos, y
/// con KVM lo que cuesta es cada orden al disco, no su tamaño.
const LOTE_MAX_BYTES: usize = 4 * 1024 * 1024;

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
fn plazo() -> u64 { VOLCADO_PLAZO.load(core::sync::atomic::Ordering::Relaxed) }

impl CacheBloques {
    fn nueva(bs: usize) -> CacheBloques {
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
            let _linea = crate::drivers::serial::bloque();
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
    #[inline] fn ranura(&self, r: usize, bs: usize) -> &[u8] {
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
    fn buscar_trozo(&mut self, b: u32, bs: usize, off: usize, out: &mut [u8]) -> bool {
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
    #[inline] fn hallar(&self, b: u32) -> Option<usize> {
        let base = ((b as usize) % self.conjuntos) * VIAS;
        let t = b.wrapping_add(1);
        (base..base + VIAS).find(|&r| self.tags[r] == t)
    }
    #[inline] fn tocar(&mut self, r: usize) {
        self.reloj = self.reloj.wrapping_add(1);
        self.usos[r] = self.reloj;
    }
    /// Hueco libre del conjunto de `b` o, si no hay, el menos usado.
    fn victima(&self, b: u32) -> usize {
        let base = ((b as usize) % self.conjuntos) * VIAS;
        if let Some(r) = (base..base + VIAS).find(|&r| self.tags[r] == 0) { return r; }
        (base..base + VIAS).max_by_key(|&r| self.reloj.wrapping_sub(self.usos[r])).unwrap_or(base)
    }
    fn buscar(&mut self, b: u32, bs: usize, out: &mut [u8]) -> bool {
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
    fn with_block<R>(&mut self, b: u32, bs: usize, f: impl FnOnce(&[u8]) -> R) -> Option<R> {
        match self.hallar(b) {
            Some(r) => {
                self.tocar(r);
                self.aciertos += 1;
                Some(f(self.ranura(r, bs)))
            }
            None => { self.fallos += 1; None }
        }
    }
    fn guardar(&mut self, b: u32, bs: usize, src: &[u8]) {
        let r = match self.hallar(b) { Some(r) => r, None => self.victima(b) };
        self.ranura_mut(r, bs).copy_from_slice(&src[..bs]);
        self.tags[r] = b.wrapping_add(1);
        self.tocar(r);
    }
    fn descartar_todo(&mut self) { for t in self.tags.iter_mut() { *t = 0; } }
    /// [2.1.1] ¿Está el bloque en caché? Sin copiarlo ni contar estadística.
    #[inline] fn contiene(&self, b: u32) -> bool { self.hallar(b).is_some() }
    fn invalidar(&mut self, b: u32) {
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
use crate::drivers::storage::ata::perfil::{tsc as p_tsc, sumar as p_sumar};

/// [2.2.0] Al desmontar (se suelta la instancia) no se pierde lo pendiente.
impl Drop for Ext2 {
    fn drop(&mut self) {
        if self.sucio_desde != 0 { let _ = self.volcar_ahora(); }
    }
}

pub struct Ext2 {
    device_id: usize,
    cache: crate::arch::spinlock::Spinlock<CacheBloques>,
    prefijo: String,
    lba_base: u64,
    sectores: u64,
    bs: u32,
    sb: Vec<u8>,   // 1024 bytes
    gdt: Vec<u8>,  // grupos * 32, redondeado a bloques
    bloques_total: u32,
    inodos_total: u32,
    bpg: u32,
    ipg: u32,
    primer_dato: u32,
    tam_inodo: usize,
    grupos: u32,
    primer_inodo: u32,
    con_filetype: bool,
    sparse: bool,
    sucio: bool,
    /// [2.2.0] Las copias de respaldo del superbloque y la GDT van por detrás
    /// del primario (un `fsync` sólo escribe el primario; ver `volcar_con`).
    respaldos_pendientes: bool,
    /// [T-012] tick del PIT del último volcado de superbloque/GDT (debounce).
    ultimo_volcado: u64,
    /// [2.1.1] ruta -> número de inodo de las últimas lecturas: cada `read()`
    /// volvía a recorrer todos los directorios de la ruta. Sólo guarda el
    /// NÚMERO (el inodo se relee siempre: tamaño y bloques nunca quedan
    /// viejos) y se vacía en toda operación que cambia el árbol.
    rutas: crate::arch::spinlock::Spinlock<PathCache>,
    /// [2.1.1] Bloques escritos y aún no volcados: bloque -> contenido. Las
    /// lecturas los miran antes que la caché y el disco. [2.2.0] Siempre
    /// `Some` desde el montaje: el lote dura entre operaciones (volcado
    /// diferido); `None` sería escritura inmediata.
    lote: crate::arch::spinlock::Spinlock<Option<alloc::collections::BTreeMap<u32, Vec<u8>>>>,
    /// [2.2.0] Operaciones anidadas en curso (`en_lote`).
    en_operacion: u32,
    /// [2.2.0] Tick del primer cambio sin volcar (0 = todo en disco).
    sucio_desde: u64,
    /// [2.1.1] Por grupo: índice desde el que buscar el siguiente bloque libre.
    pista: Vec<u32>,
    /// [T-090] Montado de solo lectura (`MS_RDONLY` o automático): no se
    /// escribe nada, ni el superbloque al montar; lo que cambia el volumen
    /// da EROFS.
    solo_lectura: bool,
}

// ─── Descubrimiento de la partición ────────────────────────────────────────

/// GUID "Linux filesystem data" (0FC63DAF-8483-4772-8E79-3D69D8477DE4) en el
/// orden mixto con que GPT lo serializa.
const GUID_LINUX_FS: [u8; 16] = [
    0xAF, 0x3D, 0xC6, 0x0F, 0x83, 0x84, 0x72, 0x47,
    0x8E, 0x79, 0x3D, 0x69, 0xD8, 0x47, 0x7D, 0xE4,
];

fn tiene_magia_ext2(d: &mut dyn crate::drivers::storage::traits::BlockDevice, lba: u64) -> bool {
    let mut sec = [0u8; 1024];
    if d.read_sectors(lba + 2, 2, &mut sec).is_err() { return false; }
    rd16(&sec, 56) == MAGIA
}

/// Busca la partición ext2 del disco 0: MBR tipo 0x83 con magia válida, o
/// entrada GPT "Linux filesystem". Devuelve (lba_inicio, sectores).
pub fn hallar_particion() -> Option<(u64, u64)> {
    hallar_particion_en(0)
}

/// Busca una partición ext2 en el dispositivo registrado indicado.
pub fn hallar_particion_en(device_id: usize) -> Option<(u64, u64)> {
    registry::with_device(device_id, |d| {
        let d = d?;
        // [T-209] Las tablas de un disco de 4 KiB cuentan en bloques de 4096.
        let f = (d.bloque_logico() / 512).max(1) as u64;
        let mut mbr = [0u8; 512];
        d.read_sectors(0, 1, &mut mbr).ok()?;
        if crate::drivers::storage::gpt::is_gpt_disk(&mbr) {
            let mut cab = [0u8; 512];
            d.read_sectors(f, 1, &mut cab).ok()?;
            if &cab[0..8] != b"EFI PART" { return None; }
            let lba_ent = u64::from_le_bytes(cab[72..80].try_into().ok()?) * f;
            let n = rd32(&cab, 80).min(128) as usize;
            let tam = rd32(&cab, 84) as usize;
            if tam < 128 { return None; }
            let por_sector = 512 / tam;
            if por_sector == 0 { return None; }
            let mut buf = [0u8; 512];
            for i in 0..n {
                let s = i / por_sector;
                let o = (i % por_sector) * tam;
                if o == 0 && d.read_sectors(lba_ent + s as u64, 1, &mut buf).is_err() { return None; }
                if buf[o..o + 16] == GUID_LINUX_FS {
                    let ini = u64::from_le_bytes(buf[o + 32..o + 40].try_into().ok()?) * f;
                    let fin = (u64::from_le_bytes(buf[o + 40..o + 48].try_into().ok()?) + 1) * f - 1;
                    if fin >= ini && tiene_magia_ext2(d, ini) { return Some((ini, fin - ini + 1)); }
                }
            }
            return None;
        }
        for i in 0..4usize {
            let o = 0x1BE + i * 16;
            if mbr[o + 4] != 0x83 { continue; }
            let ini = rd32(&mbr, o + 8) as u64 * f;
            let n = rd32(&mbr, o + 12) as u64 * f;
            if ini > 0 && n > 4 && tiene_magia_ext2(d, ini) { return Some((ini, n)); }
        }
        None
    })
}

// ─── E/S de bajo nivel ─────────────────────────────────────────────────────

impl Ext2 {
    fn spb(&self) -> u64 { (self.bs / 512) as u64 }

    fn leer_bloque(&self, b: u32, buf: &mut [u8]) -> Resultado<()> {
        if b >= self.bloques_total || buf.len() < self.bs as usize {
            crate::drivers::serial::log("EXT2", "leer_bloque: bloque fuera de rango o buffer corto");
            return Err(errno::EIO);
        }
        let bs = self.bs as usize;
        if let Some(m) = self.lote.lock().as_ref() {
            if let Some(d) = m.get(&b) { buf[..bs].copy_from_slice(&d[..bs]); return Ok(()); }
        }
        if self.cache.lock().buscar(b, bs, buf) { return Ok(()); }
        // [2.2.0] Sin el cerrojo grande no se va al disco: el intento se repite con él.
        if crate::arch::bkl::attempt_active() { crate::arch::bkl::abort_attempt(); return Err(errno::EIO); }
        let lba = self.lba_base + b as u64 * self.spb();
        let r = registry::with_device(self.device_id, |d| match d {
            Some(d) => d.read_sectors(lba, self.spb() as usize, &mut buf[..bs]).map_err(|_| errno::EIO),
            None => Err(errno::EIO),
        });
        if r.is_ok() { self.cache.lock().guardar(b, bs, buf); }
        if r.is_err() {
            { let _linea = crate::drivers::serial::bloque(); // [2.2.0] una sola linea en la serie
                crate::drivers::serial::write_str("[EXT2] fallo de lectura en bloque ");
                crate::drivers::serial::write_usize(b as usize);
                crate::drivers::serial::write_str("\n");
            }
        }
        r
    }

    /// [2.2.0] Un `u32` del bloque `b` (un puntero de un bloque indirecto) sin
    /// copiar el bloque entero: del lote, de la caché o, si falta, del disco.
    fn leer_u32(&self, b: u32, off: usize) -> Resultado<u32> {
        if b >= self.bloques_total || off + 4 > self.bs as usize { return Err(errno::EIO); }
        if let Some(m) = self.lote.lock().as_ref() {
            if let Some(d) = m.get(&b) { return Ok(rd32(d, off)); }
        }
        let mut x = [0u8; 4];
        if self.cache.lock().buscar_trozo(b, self.bs as usize, off, &mut x) { return Ok(u32::from_le_bytes(x)); }
        let mut buf = alloc::vec![0u8; self.bs as usize];
        self.leer_bloque(b, &mut buf)?;
        Ok(rd32(&buf, off))
    }

    /// [2.2.0] `f` sobre el bloque `b` sin copiarlo si está en memoria (en el
    /// lote o en la caché); si no, se lee del disco a un búfer. `f` puede
    /// correr con el cerrojo del lote o de la caché tomado: no debe volver al
    /// ext2.
    fn with_block_ro<R>(&self, b: u32, f: impl FnOnce(&[u8]) -> R) -> Resultado<R> {
        if b >= self.bloques_total { return Err(errno::EIO); }
        let bs = self.bs as usize;
        let mut f = Some(f);
        // Cada cerrojo en su propia sentencia (el temporal de un `match` vive
        // hasta su final y `leer_bloque` vuelve a tomarlos).
        let in_batch = match self.lote.lock().as_ref() {
            Some(m) => m.get(&b).map(|d| (f.take().unwrap())(&d[..bs])),
            None => None,
        };
        if let Some(r) = in_batch { return Ok(r); }
        let cached = self.cache.lock().with_block(b, bs, |d| (f.take().unwrap())(d));
        if let Some(r) = cached { return Ok(r); }
        let mut buf = alloc::vec![0u8; bs];
        self.leer_bloque(b, &mut buf)?;
        Ok((f.take().unwrap())(&buf))
    }

    /// [2.2.0] Modifica el bloque `b` en sitio. Si ya está sucio en el lote se
    /// cambia allí mismo; si no, se lee una vez y entra en el lote. Antes, cada
    /// bit de un mapa o puntero de un indirecto costaba leer el bloque entero a
    /// un búfer nuevo y volver a copiarlo al lote (unos 20 KiB copiados y 3
    /// reservas por cada bloque de datos asignado).
    fn modificar_bloque<R>(&self, b: u32, f: impl FnOnce(&mut [u8]) -> R) -> Resultado<R> {
        GENERACION.fetch_add(1, core::sync::atomic::Ordering::SeqCst);
        if b >= self.bloques_total || b < self.primer_dato { return Err(errno::EIO); }
        let bs = self.bs as usize;
        let hay_lote = {
            let mut l = self.lote.lock();
            match l.as_mut() {
                Some(m) => {
                    if let Some(d) = m.get_mut(&b) { return Ok(f(&mut d[..bs])); }
                    true
                }
                None => false,
            }
        };
        let mut d = alloc::vec![0u8; bs];
        self.leer_bloque(b, &mut d)?;
        let r = f(&mut d[..bs]);
        if !hay_lote {
            self.escribir_bloque(b, &d)?;
            return Ok(r);
        }
        let lleno = {
            let mut l = self.lote.lock();
            match l.as_mut() {
                Some(m) => {
                    if m.insert(b, d).is_none() {
                        BYTES_SUCIOS.fetch_add(bs as u64, core::sync::atomic::Ordering::Relaxed);
                    }
                    m.len() * bs >= LOTE_MAX_BYTES
                }
                None => false,
            }
        };
        if lleno { self.vaciar_lote_lleno()?; }
        Ok(r)
    }

    /// [2.1.1] Si el bloque físico `b` (lógico `lb`) falta en caché, lee de una
    /// vez los bloques físicamente contiguos que le siguen en el fichero, hasta
    /// TRAMO_BYTES o el primero ya cacheado, y los deja en la caché. Hace a la
    /// vez de lectura adelantada para lecturas secuenciales con `read()` corto.
    /// Si el tramo falla, no pasa nada: `leer_bloque` reintenta bloque a bloque.
    fn leer_tramo(&self, ino: &Inodo, lb: u32, b: u32, ult_lb: u32,
                  cache_ind: &mut CacheInd, tramo: &mut Vec<u8>) {
        if self.cache.lock().contiene(b) { return; }
        if crate::arch::bkl::attempt_active() { return; } // [2.2.0] sin disco (ver `leer_bloque`)
        let bs = self.bs as usize;
        let mut max = (TRAMO_BYTES / bs).max(1) as u32;
        // [2.2.0] Un bloque sucio (aún no volcado) no puede leerse del disco:
        // el tramo se corta antes del primero. Antes, con un lote abierto,
        // no se adelantaba nada (el lote sólo vivía dentro de una operación).
        if let Some(m) = self.lote.lock().as_ref() {
            if let Some((&sucio, _)) = m.range(b..b.saturating_add(max)).next() {
                max = sucio - b;
                if max < 2 { return; }
            }
        }
        let mut n = 1u32;
        while n < max && lb + n <= ult_lb {
            let b2 = match self.mapear_cacheado(ino, lb + n, cache_ind) { Ok(x) => x, Err(_) => break };
            if b2 != b + n || b2 >= self.bloques_total || self.cache.lock().contiene(b2) { break; }
            n += 1;
        }
        if n < 2 || b + n > self.bloques_total { return; }
        let bytes = n as usize * bs;
        if tramo.len() < bytes { tramo.resize(bytes, 0); }
        let lba = self.lba_base + b as u64 * self.spb();
        let sectores = n as usize * self.spb() as usize;
        let r = registry::with_device(self.device_id, |d| match d {
            Some(d) => d.read_sectors(lba, sectores, &mut tramo[..bytes]).is_ok(),
            None => false,
        });
        if !r { return; }
        let mut c = self.cache.lock();
        for i in 0..n as usize { c.guardar(b + i as u32, bs, &tramo[i * bs..(i + 1) * bs]); }
    }

    /// [2.1.1] Resolución para `leer` con la caché ruta -> inodo.
    fn resolver_lectura(&self, ruta: &str) -> Resultado<(u32, Inodo)> {
        // [2.2.0] Con chroot los enlaces absolutos se resuelven distinto según
        // la raíz del proceso: la caché (compartida) no se usa ni se llena.
        // [2.2.0] La caché ruta -> inodo la usa ya `resolver` para todos.
        self.resolver(ruta)
    }

    /// [2.1.1] Ejecuta una operación que modifica el volumen con las escrituras
    /// de bloques aplazadas: cada bloque (mapa de bits, indirecto, tabla de
    /// inodos, directorio, datos) se escribe UNA vez, ordenado y en tramos
    /// contiguos de hasta TRAMO_BYTES, en vez de una vez por cada cambio.
    /// [2.2.0] Ya no al final de cada operación: los bloques quedan sucios en
    /// memoria y se vuelcan juntos (ver `VOLCADO_DIFERIDO_TICKS`); un error de
    /// disco sale en el volcado (`fsync`, `sync`), como en Linux.
    fn en_lote<T>(&mut self, f: impl FnOnce(&mut Ext2) -> Resultado<T>) -> Resultado<T> {
        // [T-090] Toda operación que cambia el volumen pasa por aquí.
        if self.solo_lectura { return Err(errno::EROFS); }
        self.en_operacion += 1;
        let r = f(self);
        self.en_operacion -= 1;
        if self.en_operacion == 0 { self.armar_volcado(); }
        r
    }

    /// [2.2.0] Si queda algo sin volcar, anota desde cuándo y avisa al VFS del
    /// plazo (`vfs::anunciar_volcado`).
    fn armar_volcado(&mut self) {
        let hay_bloques = self.lote.lock().as_ref().map_or(false, |m| !m.is_empty());
        if !hay_bloques && !self.sucio { return; }
        if self.sucio_desde == 0 { self.sucio_desde = crate::time::pit::ticks().max(1); }
        crate::drivers::storage::vfs::anunciar_volcado(self.sucio_desde + plazo());
    }

    /// [2.1.1] Escribe los bloques pendientes del lote (sigue abierto).
    fn vaciar_lote(&self) -> Resultado<()> {
        let pend = match self.lote.lock().as_mut() {
            Some(m) => core::mem::take(m),
            None => return Ok(()),
        };
        if pend.is_empty() { return Ok(()); }
        let t0 = p_tsc();
        p_sumar(&perfil::VACIADOS_LOTE, 1);
        p_sumar(&perfil::BLOQUES_VOLCADOS, pend.len() as u64);
        let r = self.vaciar_pendientes(pend);
        p_sumar(&perfil::CICLOS_VACIAR_LOTE, p_tsc().wrapping_sub(t0));
        r
    }

    /// [2.2.0] El lote llegó a `LOTE_MAX_BYTES` a mitad de una escritura: se
    /// vuelcan sólo los tramos largos (los datos, con sus indirectos), y los
    /// bloques sueltos (mapas de bits, tabla de inodos, descriptores, que la
    /// misma escritura vuelve a tocar enseguida) esperan al volcado de
    /// `fsync`/`sync`/plazo. Con KVM cada orden al disco son ~19 salidas de la
    /// VM (~400 µs en el runner): antes cada vaciado los reescribía, 3 o 4
    /// órdenes más por cada 4 MiB. Si lo que queda sigue llegando a la mitad
    /// del tope (escrituras dispersas), se vuelca todo, como antes.
    fn vaciar_lote_lleno(&self) -> Resultado<()> {
        const TRAMO_LARGO: usize = 16;
        let bs = self.bs as usize;
        let largos = {
            let mut l = self.lote.lock();
            let Some(m) = l.as_mut() else { return Ok(()) };
            let claves: Vec<u32> = m.keys().copied().collect();
            let mut sacar: Vec<u32> = Vec::new();
            let mut i = 0;
            while i < claves.len() {
                let mut j = i + 1;
                while j < claves.len() && claves[j] == claves[j - 1] + 1 { j += 1; }
                if j - i >= TRAMO_LARGO { sacar.extend_from_slice(&claves[i..j]); }
                i = j;
            }
            if sacar.is_empty() || (claves.len() - sacar.len()) * bs >= LOTE_MAX_BYTES / 2 {
                None
            } else {
                let mut p = alloc::collections::BTreeMap::new();
                for b in sacar { if let Some(d) = m.remove(&b) { p.insert(b, d); } }
                Some(p)
            }
        };
        let Some(pend) = largos else { return self.vaciar_lote() };
        let t0 = p_tsc();
        p_sumar(&perfil::VACIADOS_LOTE, 1);
        p_sumar(&perfil::BLOQUES_VOLCADOS, pend.len() as u64);
        let r = self.vaciar_pendientes(pend);
        p_sumar(&perfil::CICLOS_VACIAR_LOTE, p_tsc().wrapping_sub(t0));
        r
    }

    fn vaciar_pendientes(&self, pend: alloc::collections::BTreeMap<u32, Vec<u8>>) -> Resultado<()> {
        let bs = self.bs as usize;
        BYTES_SUCIOS.fetch_sub((pend.len() * bs) as u64, core::sync::atomic::Ordering::Relaxed);
        let max = (TRAMO_ESCRITURA_BYTES / bs).max(1) as u32;
        let mut it = pend.into_iter().peekable();
        // [2.2.0] Los bloques del tramo se pasan al disco tal cual
        // (`write_sectors_trozos`), sin juntarlos antes en un búfer: con DMA van
        // directos al búfer del IDE (16 MiB copiados de menos por cada 16 MiB).
        let mut tramo: Vec<Vec<u8>> = Vec::new();
        let mut error = false;
        while let Some((b0, d0)) = it.next() {
            tramo.clear();
            tramo.push(d0);
            let mut n = 1u32;
            while n < max {
                match it.peek() {
                    Some((b, _)) if *b == b0 + n => {
                        let (_, d) = it.next().unwrap();
                        tramo.push(d);
                        n += 1;
                    }
                    _ => break,
                }
            }
            let lba = self.lba_base + b0 as u64 * self.spb();
            let td = p_tsc();
            let trozos: Vec<&[u8]> = tramo.iter().map(|d| &d[..bs]).collect();
            let r = registry::with_device(self.device_id, |d| match d {
                Some(d) => d.write_sectors_trozos(lba, n as usize * self.spb() as usize, &trozos).is_ok(),
                None => false,
            });
            drop(trozos);
            p_sumar(&perfil::TRAMOS, 1);
            p_sumar(&perfil::CICLOS_TRAMOS_DISCO, p_tsc().wrapping_sub(td));
            let mut c = self.cache.lock();
            for i in 0..n as usize {
                // Misma regla que la escritura inmediata: la caché refleja el disco.
                if r { c.guardar(b0 + i as u32, bs, &tramo[i][..bs]); } else { c.invalidar(b0 + i as u32); }
            }
            if !r {
                error = true;
                { let _linea = crate::drivers::serial::bloque(); // [2.2.0] una sola linea en la serie
                    crate::drivers::serial::write_str("[EXT2] fallo al volcar el lote en el bloque ");
                    crate::drivers::serial::write_usize(b0 as usize);
                    crate::drivers::serial::write_str("\n");
                }
            }
        }
        if error { Err(errno::EIO) } else { Ok(()) }
    }

    /// [2.1.1] El árbol cambia: la caché de rutas deja de valer.
    #[inline] fn olvidar_rutas(&mut self) { self.rutas.lock().clear(); }

    fn escribir_bloque(&self, b: u32, buf: &[u8]) -> Resultado<()> {
        if b >= self.bloques_total || b < self.primer_dato { return Err(errno::EIO); }
        GENERACION.fetch_add(1, core::sync::atomic::Ordering::SeqCst);
        let bs = self.bs as usize;
        let lleno = {
            let mut l = self.lote.lock();
            match l.as_mut() {
                Some(m) => {
                    match m.get_mut(&b) {
                        Some(d) => d[..bs].copy_from_slice(&buf[..bs]),
                        None => {
                            m.insert(b, buf[..bs].to_vec());
                            BYTES_SUCIOS.fetch_add(bs as u64, core::sync::atomic::Ordering::Relaxed);
                        }
                    }
                    Some(m.len() * bs >= LOTE_MAX_BYTES)
                }
                None => None,
            }
        };
        if let Some(lleno) = lleno {
            if lleno { self.vaciar_lote_lleno()?; }
            return Ok(());
        }
        let lba = self.lba_base + b as u64 * self.spb();
        let r = registry::with_device(self.device_id, |d| match d {
            Some(d) => d.write_sectors(lba, self.spb() as usize, &buf[..self.bs as usize]).map_err(|_| errno::EIO),
            None => Err(errno::EIO),
        });
        // Escritura inmediata: la ranura refleja el disco; si el disco fallo,
        // se invalida para no servir un bloque que no esta escrito.
        let mut c = self.cache.lock();
        if r.is_ok() { c.guardar(b, self.bs as usize, buf); } else { c.invalidar(b); }
        r
    }

    /// [T-001] (aciertos, fallos, ranuras, bytes) de la caché de bloques.
    pub fn estadisticas_cache(&self) -> (u64, u64, usize, usize) {
        let c = self.cache.lock();
        (c.aciertos, c.fallos, c.ranuras, c.ranuras * self.bs as usize)
    }

    /// Escritura de bytes a un desplazamiento arbitrario de la partición
    /// (sólo para el superbloque, que vive a 1024 bytes).
    /// Escribe `datos` en el byte `off` del sistema de ficheros, dentro de un
    /// solo bloque (el superbloque y sus copias). [2.2.0] A través del lote,
    /// como el resto de metadatos: antes vaciaba el lote, leía los sectores y
    /// los escribía aparte (3 órdenes al disco), y ahora el bloque 0 sale en el
    /// mismo tramo que la tabla de grupos que le sigue.
    fn escribir_bytes(&self, off: u64, datos: &[u8]) -> Resultado<()> {
        let t0 = p_tsc();
        let bs = self.bs as u64;
        let (b, o) = ((off / bs) as u32, (off % bs) as usize);
        let r = if o + datos.len() <= bs as usize {
            self.modificar_bloque(b, |d| d[o..o + datos.len()].copy_from_slice(datos))
        } else {
            Err(errno::EIO)
        };
        p_sumar(&perfil::SUPERBLOQUES, 1);
        p_sumar(&perfil::CICLOS_SUPERBLOQUES, p_tsc().wrapping_sub(t0));
        r
    }

    fn vaciar_cache_disco(&self) -> Resultado<()> {
        registry::with_device(self.device_id, |d| match d {
            Some(d) => d.flush_cache().map_err(|_| errno::EIO),
            None => Err(errno::EIO),
        })
    }

    // ─── Montaje ───────────────────────────────────────────────────────────

    pub fn montar(lba_base: u64, sectores: u64) -> Result<Ext2, &'static str> {
        Self::montar_en(0, lba_base, sectores)
    }

    /// Montaje de lectura y escritura, estricto (la raíz y /usr/local): con
    /// características que no sabe mantener, no monta.
    pub fn montar_en(device_id: usize, lba_base: u64, sectores: u64) -> Result<Ext2, &'static str> {
        Self::montar_con(device_id, lba_base, sectores, false, false).map(|(fs, _)| fs).map_err(|r| match r {
            Rechazo::Fijo(m) => m,
            Rechazo::Incompat(_) => "caracteristicas incompat desconocidas (¿ext3/ext4?)",
            Rechazo::RoCompat(_) => "caracteristicas ro_compat no mantenibles",
        })
    }

    /// [T-090] Montaje de `mount(2)`. `solo_lectura`: `MS_RDONLY`, no se
    /// escribe nada (tampoco el contador de montajes del superbloque).
    /// `ro_auto`: con características `ro_compat` desconocidas monta de solo
    /// lectura en vez de fallar (se pueden leer, no mantener), y devuelve el
    /// motivo para `mountinfo`.
    pub fn montar_con(device_id: usize, lba_base: u64, sectores: u64, solo_lectura: bool, ro_auto: bool)
        -> Result<(Ext2, Option<String>), Rechazo> {
        let mut sb = alloc::vec![0u8; 1024];
        let ok = registry::with_device(device_id, |d| match d {
            Some(d) => d.read_sectors(lba_base + 2, 2, &mut sb).is_ok(),
            None => false,
        });
        use Rechazo::Fijo;
        if !ok { return Err(Fijo("no se pudo leer el superbloque")); }
        if rd16(&sb, 56) != MAGIA { return Err(Fijo("no hay ext2: falta la firma 0xEF53 del superbloque")); }
        let rev = rd32(&sb, 76);
        let log_bs = rd32(&sb, 24);
        if log_bs > 2 { return Err(Fijo("tamaño de bloque no soportado")); }
        let bs = 1024u32 << log_bs;
        let (incompat, ro_compat) = if rev >= 1 { (rd32(&sb, 96), rd32(&sb, 100)) } else { (0, 0) };
        if incompat & !INCOMPAT_FILETYPE != 0 { return Err(Rechazo::Incompat(incompat & !INCOMPAT_FILETYPE)); }
        let ro_desconocidas = ro_compat & !(ROCOMPAT_SPARSE_SUPER | ROCOMPAT_LARGE_FILE);
        let mut motivo_ro = None;
        if ro_desconocidas != 0 && !solo_lectura {
            if !ro_auto { return Err(Rechazo::RoCompat(ro_desconocidas)); }
            motivo_ro = Some(alloc::format!("ro_compat desconocidas: {}", nombrar(ro_desconocidas, &NOMBRES_ROCOMPAT)));
        }
        let solo_lectura = solo_lectura || motivo_ro.is_some();
        let tam_inodo = if rev >= 1 { rd16(&sb, 88) as usize } else { 128 };
        if tam_inodo < 128 || tam_inodo as u32 > bs { return Err(Fijo("tamaño de inodo invalido")); }
        let bloques_total = rd32(&sb, 4);
        let bpg = rd32(&sb, 32);
        let ipg = rd32(&sb, 40);
        if bpg == 0 || ipg == 0 || bloques_total == 0 { return Err(Fijo("geometria invalida")); }
        if (bloques_total as u64) * (bs as u64) > sectores * 512 { return Err(Fijo("el volumen excede la particion")); }
        let primer_dato = rd32(&sb, 20);
        let grupos = (bloques_total - primer_dato + bpg - 1) / bpg;
        let gdt_bloques = (grupos * 32 + bs - 1) / bs;
        let mut fs = Ext2 {
            device_id,
            cache: crate::arch::spinlock::Spinlock::new(CacheBloques::nueva(bs as usize)),
            prefijo: String::new(), lba_base, sectores, bs, sb, gdt: alloc::vec![0u8; (gdt_bloques * bs) as usize],
            bloques_total, inodos_total: 0, bpg, ipg, primer_dato, tam_inodo, grupos,
            primer_inodo: if rev >= 1 { 11 } else { 11 },
            con_filetype: incompat & INCOMPAT_FILETYPE != 0,
            sparse: ro_compat & ROCOMPAT_SPARSE_SUPER != 0,
            sucio: false,
            respaldos_pendientes: false,
            ultimo_volcado: 0,
            rutas: crate::arch::spinlock::Spinlock::new(PathCache::new()),
            lote: crate::arch::spinlock::Spinlock::new(Some(alloc::collections::BTreeMap::new())),
            en_operacion: 0,
            sucio_desde: 0,
            pista: alloc::vec![0u32; grupos as usize],
            solo_lectura,
        };
        fs.inodos_total = rd32(&fs.sb, 0);
        if rev >= 1 { fs.primer_inodo = rd32(&fs.sb, 84).max(11); }
        let gdt_ini = primer_dato + 1;
        for i in 0..gdt_bloques {
            let o = (i * bs) as usize;
            let mut tmp = alloc::vec![0u8; bs as usize];
            fs.leer_bloque(gdt_ini + i, &mut tmp).map_err(|_| Fijo("no se pudo leer la tabla de grupos"))?;
            fs.gdt[o..o + bs as usize].copy_from_slice(&tmp);
        }
        // [T-090] De solo lectura no se escribe nada, como Linux con `ro`.
        if fs.solo_lectura { return Ok((fs, motivo_ro)); }
        // Estado: montado (como hace Linux: mnt_count+1, mtime). `state` se
        // deja en 1 (limpio) porque toda operación confirma antes de volver.
        let mnt = rd16(&fs.sb, 52).wrapping_add(1);
        wr16(&mut fs.sb, 52, mnt);
        wr32(&mut fs.sb, 44, ahora());
        fs.sucio = true;
        fs.volcar_ahora().map_err(|_| Fijo("no se pudo escribir el superbloque (¿disco de solo lectura?)"))?;
        Ok((fs, None))
    }

    fn tiene_super(&self, g: u32) -> bool {
        if !self.sparse || g <= 1 { return true; }
        let mut p = 3u32; while p < g { p *= 3; } if p == g { return true; }
        let mut p = 5u32; while p < g { p *= 5; } if p == g { return true; }
        let mut p = 7u32; while p < g { p *= 7; } p == g
    }

    /// Fin de una operación que cambió el volumen.
    ///
    /// [T-012, 89ª] Antes CADA `create`/`write`/`chmod` reescribía las 5 copias
    /// del superbloque y de la GDT y ordenaba un FLUSH CACHE: ~60 ms por fichero
    /// desplegado. Se difería 1 s. [2.2.0] Ahora el superbloque, la GDT y los
    /// bloques se vuelcan juntos, con el plazo del volcado diferido.
    fn confirmar(&mut self) -> Resultado<()> {
        self.armar_volcado();
        Ok(())
    }

    /// Vuelca lo pendiente: superbloque y GDT (primario y copias) si cambiaron
    /// los contadores, los bloques sucios y la caché de escritura del disco.
    fn volcar_ahora(&mut self) -> Resultado<()> { self.volcar_con(true) }

    /// [2.2.0] `respaldos = false` (fsync) escribe sólo el superbloque y la
    /// GDT primarios: con bloques de 4 KiB en 2 GiB eran 6 superbloques (cada
    /// uno una lectura y una escritura al disco) y 6 GDT, 10,6 ms de los 11 de
    /// un `fsync` con KVM (run 47483081200). Linux tampoco actualiza las copias
    /// en marcha, y e2fsck no compara con ellas los contadores de libres ni la
    /// hora, que es lo único que cambia aquí. Las copias se ponen al día en el
    /// siguiente `sync`, volcado diferido, desmontaje o apagado.
    fn volcar_con(&mut self, respaldos: bool) -> Resultado<()> {
        let t0 = p_tsc();
        let r = self.volcar_ahora_medido(respaldos);
        p_sumar(&perfil::VOLCADOS, 1);
        p_sumar(&perfil::CICLOS_VOLCADO, p_tsc().wrapping_sub(t0));
        r
    }

    fn volcar_ahora_medido(&mut self, respaldos: bool) -> Resultado<()> {
        self.ultimo_volcado = crate::time::pit::ticks();
        // [T-090] De solo lectura no hay nada que volcar ni que pedir al disco.
        if self.solo_lectura { self.sucio_desde = 0; return Ok(()); }
        let con_respaldos = respaldos && (self.sucio || self.respaldos_pendientes);
        if !self.sucio && !con_respaldos {
            self.vaciar_lote()?;
            self.vaciar_cache_disco()?;
            self.sucio_desde = 0;
            return Ok(());
        }
        if self.sucio { wr32(&mut self.sb, 48, ahora()); }
        let gdt_bloques = (self.gdt.len() as u32) / self.bs;
        for g in 0..self.grupos {
            if !self.tiene_super(g) { continue; }
            if g == 0 && !self.sucio { continue; }      // el primario ya está al día
            if g != 0 && !con_respaldos { continue; }   // copia: en el próximo volcado completo
            let ini = self.primer_dato + g * self.bpg;
            if g == 0 {
                self.escribir_bytes(1024, &self.sb)?;
            } else {
                let mut sbg = self.sb.clone();
                wr16(&mut sbg, 90, g as u16); // s_block_group_nr
                self.escribir_bytes(ini as u64 * self.bs as u64, &sbg)?;
            }
            for i in 0..gdt_bloques {
                let o = (i * self.bs) as usize;
                self.escribir_bloque(ini + 1 + i, &self.gdt[o..o + self.bs as usize])?;
            }
        }
        self.vaciar_lote()?; // [2.1.1] antes del FLUSH CACHE del disco
        self.vaciar_cache_disco()?;
        self.respaldos_pendientes = !con_respaldos && (self.sucio || self.respaldos_pendientes);
        self.sucio = false;
        self.sucio_desde = 0;
        Ok(())
    }

    // ─── Descriptores de grupo ─────────────────────────────────────────────

    fn gd(&self, g: u32, campo: usize) -> u32 {
        let o = (g * 32) as usize + campo;
        if campo >= 12 { rd16(&self.gdt, o) as u32 } else { rd32(&self.gdt, o) }
    }
    fn gd_set16(&mut self, g: u32, campo: usize, v: u16) { let o = (g * 32) as usize + campo; wr16(&mut self.gdt, o, v); self.sucio = true; }
    fn sb_libres_bloques(&self) -> u32 { rd32(&self.sb, 12) }
    fn sb_libres_inodos(&self) -> u32 { rd32(&self.sb, 16) }

    fn bloques_en_grupo(&self, g: u32) -> u32 {
        let ini = self.primer_dato + g * self.bpg;
        (self.bloques_total - ini).min(self.bpg)
    }

    // ─── Inodos ────────────────────────────────────────────────────────────

    fn pos_inodo(&self, num: u32) -> Resultado<(u32, usize)> {
        if num == 0 || num > self.inodos_total { return Err(errno::EIO); }
        let g = (num - 1) / self.ipg;
        let idx = ((num - 1) % self.ipg) as usize;
        let tabla = self.gd(g, 8);
        let off = idx * self.tam_inodo;
        Ok((tabla + (off / self.bs as usize) as u32, off % self.bs as usize))
    }

    fn leer_inodo(&self, num: u32) -> Resultado<Inodo> {
        let (b, o) = self.pos_inodo(num)?;
        // [2.2.0] Los campos se leen en su sitio si el bloque está en memoria
        // (en el lote o en la caché): antes se reservaba, ponía a cero y copiaba
        // el bloque entero (4 KiB) para sacar 128-256 bytes, tres veces por
        // `stat`, y después, un búfer de 1 KiB puesto a cero en cada lectura.
        let n = self.tam_inodo;
        self.with_block_ro(b, |d| Inodo::de_bytes(&d[o..o + n]))
    }

    fn escribir_inodo(&self, num: u32, ino: &Inodo) -> Resultado<()> {
        let (b, o) = self.pos_inodo(num)?;
        // [2.2.0] En sitio (ver `modificar_bloque`): antes, reservar, leer y
        // volver a copiar al lote el bloque entero de la tabla de inodos.
        let tam = self.tam_inodo.max(128);
        self.modificar_bloque(b, |buf| {
            let n = tam.min(buf.len() - o);
            if ino.fresh { buf[o..o + n].fill(0); }
            ino.write_fields(&mut buf[o..o + 128]);
        })
    }

    fn asignar_inodo(&mut self, g_pref: u32, es_dir: bool) -> Resultado<u32> {
        for k in 0..self.grupos {
            let g = (g_pref + k) % self.grupos;
            if self.gd(g, 14) == 0 { continue; }
            let mapa_b = self.gd(g, 4);
            let n = self.ipg as usize;
            let (ipg, primer) = (self.ipg, self.primer_inodo);
            // [2.2.0] Búsqueda en sitio (se saltan los bytes llenos) y marca
            // sobre el mapa del lote (ver `modificar_bloque`).
            let hallado = self.with_block_ro(mapa_b, |mapa| {
                let mut i = 0usize;
                while i < n {
                    if i % 8 == 0 && i + 8 <= n && mapa[i / 8] == 0xFF { i += 8; continue; }
                    if mapa[i / 8] & (1 << (i % 8)) == 0 && g * ipg + i as u32 + 1 >= primer { return Some(i); }
                    i += 1;
                }
                None
            })?;
            if let Some(i) = hallado {
                {
                    let num = g * self.ipg + i as u32 + 1;
                    self.modificar_bloque(mapa_b, |mapa| mapa[i / 8] |= 1 << (i % 8))?;
                    let li = self.gd(g, 14) as u16 - 1;
                    self.gd_set16(g, 14, li);
                    if es_dir { let d = self.gd(g, 16) as u16 + 1; self.gd_set16(g, 16, d); }
                    let sl = self.sb_libres_inodos().saturating_sub(1);
                    wr32(&mut self.sb, 16, sl);
                    self.sucio = true;
                    return Ok(num);
                }
            }
        }
        Err(errno::ENOSPC)
    }

    fn liberar_inodo(&mut self, num: u32, es_dir: bool) -> Resultado<()> {
        if num < self.primer_inodo && num != RAIZ { return Err(errno::EIO); }
        let g = (num - 1) / self.ipg;
        let i = ((num - 1) % self.ipg) as usize;
        let mapa_b = self.gd(g, 4);
        // [2.2.0] En sitio. Doble liberación: incoherencia real (EIO, sin tocar el mapa).
        let estaba = self.with_block_ro(mapa_b, |mapa| mapa[i / 8] & (1 << (i % 8)) != 0)?;
        if !estaba { return Err(errno::EIO); }
        self.modificar_bloque(mapa_b, |mapa| mapa[i / 8] &= !(1 << (i % 8)))?;
        let li = self.gd(g, 14) as u16 + 1;
        self.gd_set16(g, 14, li);
        if es_dir { let d = (self.gd(g, 16) as u16).saturating_sub(1); self.gd_set16(g, 16, d); }
        let sl = self.sb_libres_inodos() + 1;
        wr32(&mut self.sb, 16, sl);
        self.sucio = true;
        Ok(())
    }

    // ─── Bloques ───────────────────────────────────────────────────────────

    fn asignar_bloque(&mut self, g_pref: u32, poner_a_cero: bool) -> Resultado<u32> {
        for k in 0..self.grupos {
            let g = (g_pref + k) % self.grupos;
            if self.gd(g, 12) == 0 { continue; }
            let mapa_b = self.gd(g, 0);
            let n = self.bloques_en_grupo(g) as usize;
            // [2.1.1] Se busca desde la pista del grupo (el siguiente al último
            // asignado; liberar la baja) y se saltan bytes llenos: antes cada
            // asignación recorría el mapa desde el bit 0 (hasta 32768 bits).
            let pista = (self.pista.get(g as usize).copied().unwrap_or(0) as usize).min(n);
            // [2.2.0] Búsqueda y marca en sitio, sobre el mapa del lote.
            let hallado = self.modificar_bloque(mapa_b, |mapa| {
                let mut hallado: Option<usize> = None;
                for (desde, hasta) in [(pista, n), (0, pista)] {
                    let mut i = desde;
                    while i < hasta {
                        if i % 8 == 0 && i + 8 <= hasta && mapa[i / 8] == 0xFF { i += 8; continue; }
                        if mapa[i / 8] & (1 << (i % 8)) == 0 { hallado = Some(i); break; }
                        i += 1;
                    }
                    if hallado.is_some() { break; }
                }
                if let Some(i) = hallado { mapa[i / 8] |= 1 << (i % 8); }
                hallado
            })?;
            if let Some(i) = hallado {
                {
                    if let Some(p) = self.pista.get_mut(g as usize) { *p = (i + 1) as u32; }
                    let lb = self.gd(g, 12) as u16 - 1;
                    self.gd_set16(g, 12, lb);
                    let sl = self.sb_libres_bloques().saturating_sub(1);
                    wr32(&mut self.sb, 12, sl);
                    self.sucio = true;
                    let b = self.primer_dato + g * self.bpg + i as u32;
                    if poner_a_cero {
                        let ceros = alloc::vec![0u8; self.bs as usize];
                        self.escribir_bloque(b, &ceros)?;
                    }
                    return Ok(b);
                }
            }
        }
        Err(errno::ENOSPC)
    }

    fn liberar_bloque(&mut self, b: u32) -> Resultado<()> {
        if b < self.primer_dato || b >= self.bloques_total { return Err(errno::EIO); }
        let g = (b - self.primer_dato) / self.bpg;
        let i = ((b - self.primer_dato) % self.bpg) as usize;
        let mapa_b = self.gd(g, 0);
        // [2.2.0] En sitio (ver `modificar_bloque`). Liberar un bit ya libre es
        // una incoherencia real: EIO, y el mapa queda como estaba.
        let estaba = self.modificar_bloque(mapa_b, |mapa| {
            let estaba = mapa[i / 8] & (1 << (i % 8)) != 0;
            mapa[i / 8] &= !(1 << (i % 8));
            estaba
        })?;
        if !estaba { return Err(errno::EIO); }
        if let Some(p) = self.pista.get_mut(g as usize) { if (i as u32) < *p { *p = i as u32; } }
        let lb = self.gd(g, 12) as u16 + 1;
        self.gd_set16(g, 12, lb);
        let sl = self.sb_libres_bloques() + 1;
        wr32(&mut self.sb, 12, sl);
        self.sucio = true;
        Ok(())
    }

    fn grupo_de_inodo(&self, num: u32) -> u32 { (num.saturating_sub(1)) / self.ipg }
    fn punteros_por_bloque(&self) -> u32 { self.bs / 4 }

    /// [T-001] Geometría del bloque lógico `n`: (nivel, índices por nivel).
    /// nivel 0 = directo (índice en i_block), 1..3 = indirecto simple/doble/
    /// triple con los índices de cada salto. `EFBIG` si excede el triple.
    fn geometria(&self, n: u32) -> Resultado<(usize, [u32; 3])> {
        // [2.2.0] Con desplazamientos: los punteros por bloque (bs/4) son
        // siempre potencia de dos, y esto corre una vez por bloque leído (antes
        // dos o tres divisiones de 64 bits por cada uno).
        let ppb = self.punteros_por_bloque() as u64;
        let sh = ppb.trailing_zeros();
        let m = ppb - 1;
        let n = n as u64;
        if n < 12 { return Ok((0, [n as u32, 0, 0])); }
        let n1 = n - 12;
        if n1 < ppb { return Ok((1, [n1 as u32, 0, 0])); }
        let n2 = n1 - ppb;
        if n2 < ppb << sh { return Ok((2, [(n2 >> sh) as u32, (n2 & m) as u32, 0])); }
        let n3 = n2 - (ppb << sh);
        if n3 < ppb << (2 * sh) {
            return Ok((3, [(n3 >> (2 * sh)) as u32, ((n3 >> sh) & m) as u32, (n3 & m) as u32]));
        }
        Err(errno::EFBIG)
    }

    /// [L3] Como `mapear`, pero reutiliza el último bloque indirecto leído
    /// (`cache` = (número de bloque, contenido)): en una lectura secuencial de
    /// un ELF de varios MiB evita releer el mismo indirecto por cada bloque.
    fn mapear_cacheado(&self, ino: &Inodo, n: u32, cache: &mut CacheInd) -> Resultado<u32> {
        let (nivel, idx) = self.geometria(n)?;
        if nivel == 0 { return Ok(ino.bloque[idx[0] as usize]); }
        let mut b = ino.bloque[11 + nivel];
        for paso in 0..nivel {
            if b == 0 { return Ok(0); }
            if paso + 1 == nivel {
                // último salto: es el que se repite en lecturas secuenciales
                if cache.hoja != b {
                    if cache.datos.len() != self.bs as usize { cache.datos = alloc::vec![0u8; self.bs as usize]; }
                    self.leer_bloque(b, &mut cache.datos)?;
                    cache.hoja = b;
                }
                return Ok(rd32(&cache.datos, (idx[paso] * 4) as usize));
            }
            // [2.2.0] Saltos intermedios (indirecto doble y triple): sólo el
            // puntero, sin copiar el bloque. Antes, por CADA bloque de datos
            // más allá de 4 MiB, se reservaba y ponía a cero un bloque y se
            // copiaba entero el indirecto: 11 de los 21 ms de `leer` al releer
            // 16 MiB con TCG.
            // [2.2.0] Y el puntero se recuerda: en una lectura secuencial el
            // mismo salto vale para 1024 bloques de datos (antes, dos cerrojos y
            // una búsqueda en la caché por cada bloque más allá de 4 MiB).
            let (mb, mi, mv) = cache.medio[paso];
            b = if mb == b && mi == idx[paso] {
                mv
            } else {
                let v = self.leer_u32(b, (idx[paso] * 4) as usize)?;
                cache.medio[paso] = (b, idx[paso], v);
                v
            };
        }
        Ok(b)
    }

    /// Bloque físico del bloque lógico `n` (0 = agujero).
    fn mapear(&self, ino: &Inodo, n: u32) -> Resultado<u32> {
        let (nivel, idx) = self.geometria(n)?;
        if nivel == 0 { return Ok(ino.bloque[idx[0] as usize]); }
        let mut b = ino.bloque[11 + nivel];
        for paso in 0..nivel {
            if b == 0 { return Ok(0); }
            b = self.leer_u32(b, (idx[paso] * 4) as usize)?; // [2.2.0] sin copiar el indirecto
        }
        Ok(b)
    }

    /// Como `mapear`, pero asigna el bloque (y los indirectos) si no existe.
    fn mapear_o_asignar(&mut self, num: u32, ino: &mut Inodo, n: u32) -> Resultado<u32> {
        let existente = self.mapear(ino, n)?;
        if existente != 0 { return Ok(existente); }
        let g = self.grupo_de_inodo(num);
        let spb = self.bs / 512;
        let (nivel, idx) = self.geometria(n)?;
        if nivel == 0 {
            let b = self.asignar_bloque(g, false)?;
            ino.bloque[idx[0] as usize] = b; ino.bloques512 += spb;
            return Ok(b);
        }
        if ino.bloque[11 + nivel] == 0 {
            ino.bloque[11 + nivel] = self.asignar_bloque(g, true)?; ino.bloques512 += spb;
        }
        let mut cur = ino.bloque[11 + nivel];
        for paso in 0..nivel {
            let o = (idx[paso] * 4) as usize;
            let mut hijo = self.leer_u32(cur, o)?;
            if hijo == 0 {
                let es_dato = paso + 1 == nivel;
                hijo = self.asignar_bloque(g, !es_dato)?; ino.bloques512 += spb;
                // [2.2.0] El puntero se escribe en sitio (ver `modificar_bloque`).
                self.modificar_bloque(cur, |buf| wr32(buf, o, hijo))?;
            }
            cur = hijo;
        }
        Ok(cur)
    }

    /// [T-001] Libera, dentro del subárbol indirecto `b` de `nivel` saltos, los
    /// bloques lógicos con índice relativo >= `ini`. Devuelve si quedan
    /// bloques vivos (si no, el llamador libera `b` también).
    fn liberar_subarbol(&mut self, b: u32, nivel: usize, ini: u64, ino: &mut Inodo) -> Resultado<bool> {
        let ppb = self.punteros_por_bloque() as u64;
        let spb = self.bs / 512;
        let span: u64 = if nivel == 1 { 1 } else if nivel == 2 { ppb } else { ppb * ppb };
        let mut buf = alloc::vec![0u8; self.bs as usize];
        self.leer_bloque(b, &mut buf)?;
        let mut quedan = false;
        let mut cambiado = false;
        for j in 0..ppb {
            let o = (j * 4) as usize;
            let hijo = rd32(&buf, o);
            if hijo == 0 { continue; }
            let desde_hijo = ini.saturating_sub(j * span);
            if desde_hijo >= span { quedan = true; continue; }   // intacto
            let vivo = if nivel == 1 {
                false
            } else {
                self.liberar_subarbol(hijo, nivel - 1, desde_hijo, ino)?
            };
            if vivo { quedan = true; }
            else {
                self.liberar_bloque(hijo)?;
                wr32(&mut buf, o, 0); cambiado = true;
                ino.bloques512 = ino.bloques512.saturating_sub(spb);
            }
        }
        if quedan && cambiado { self.escribir_bloque(b, &buf)?; }
        Ok(quedan)
    }

    /// Libera todos los bloques lógicos >= `desde` (y los indirectos que queden vacíos).
    fn liberar_desde(&mut self, ino: &mut Inodo, desde: u32) -> Resultado<()> {
        let ppb = self.punteros_por_bloque() as u64;
        let spb = self.bs / 512;
        for i in (desde.min(12) as usize)..12 {
            if ino.bloque[i] != 0 { self.liberar_bloque(ino.bloque[i])?; ino.bloque[i] = 0; ino.bloques512 = ino.bloques512.saturating_sub(spb); }
        }
        let bases = [12u64, 12 + ppb, 12 + ppb + ppb * ppb];
        for nivel in 1..=3usize {
            let raiz = ino.bloque[11 + nivel];
            if raiz == 0 { continue; }
            let ini = (desde as u64).saturating_sub(bases[nivel - 1]);
            let quedan = self.liberar_subarbol(raiz, nivel, ini, ino)?;
            if !quedan {
                self.liberar_bloque(raiz)?; ino.bloque[11 + nivel] = 0;
                ino.bloques512 = ino.bloques512.saturating_sub(spb);
            }
        }
        Ok(())
    }

    // ─── Directorios ───────────────────────────────────────────────────────

    /// Recorre las entradas válidas de un directorio: f(ino, tipo, nombre).
    /// [2.2.0] Cada bloque en su sitio (`with_block_ro`), sin reservar ni
    /// copiar 4 KiB por bloque: `f` corre con el cerrojo del lote o de la
    /// caché tomado, así que no debe volver al ext2 (los llamadores sólo
    /// apuntan en vectores propios).
    fn recorrer_dir(&self, dir: &Inodo, f: &mut dyn FnMut(u32, u8, &[u8]) -> bool) -> Resultado<()> {
        let bs = self.bs as usize;
        let nb = (dir.tam as u64 + bs as u64 - 1) / bs as u64;
        for lb in 0..nb as u32 {
            let b = self.mapear(dir, lb)?;
            if b == 0 { continue; }
            // Some(true) = seguir, Some(false) = parar, None = entrada inválida.
            let seguir = self.with_block_ro(b, |buf| {
                let mut o = 0usize;
                while o + 8 <= bs {
                    let ino = rd32(buf, o);
                    let rec = rd16(buf, o + 4) as usize;
                    let nl = buf[o + 6] as usize;
                    if rec < 8 || o + rec > bs { return None; }
                    if ino != 0 && nl > 0 && o + 8 + nl <= bs {
                        if !f(ino, buf[o + 7], &buf[o + 8..o + 8 + nl]) { return Some(false); }
                    }
                    o += rec;
                }
                Some(true)
            })?;
            match seguir {
                Some(true) => {}
                Some(false) => return Ok(()),
                None => {
                    crate::drivers::serial::log("EXT2", "entrada de directorio con rec_len invalido");
                    return Err(errno::EIO);
                }
            }
        }
        Ok(())
    }

    /// [2.2.0] Busca `nombre` en cada bloque del directorio en su sitio (en el
    /// lote o en la caché), sin reservar, poner a cero ni copiar 4 KiB por
    /// bloque como `recorrer_dir`: dos veces por `stat` de `/root/x`. Si el
    /// bloque no está en memoria, se lee como siempre.
    fn buscar(&self, dir: &Inodo, nombre: &str) -> Resultado<Option<u32>> {
        let bs = self.bs as usize;
        let nb = (dir.tam as u64 + bs as u64 - 1) / bs as u64;
        let nombre = nombre.as_bytes();
        for lb in 0..nb as u32 {
            let b = self.mapear(dir, lb)?;
            if b == 0 { continue; }
            match self.with_block_ro(b, |d| scan_dir_block(d, nombre))? {
                Ok(Some(ino)) => return Ok(Some(ino)),
                Ok(None) => {}
                Err(e) => {
                    crate::drivers::serial::log("EXT2", "entrada de directorio con rec_len invalido");
                    return Err(e);
                }
            }
        }
        Ok(None)
    }

    fn dir_vacio(&self, dir: &Inodo) -> Resultado<bool> {
        let mut vacio = true;
        self.recorrer_dir(dir, &mut |_i, _t, n| {
            if n != b"." && n != b".." { vacio = false; false } else { true }
        })?;
        Ok(vacio)
    }

    fn tipo_entrada(&self, modo: u16) -> u8 {
        if !self.con_filetype { return 0; }
        match modo & S_IFMT { S_IFDIR => TIPO_DIR, S_IFLNK => TIPO_LNK, S_IFREG => TIPO_REG, S_IFIFO => TIPO_FIFO, S_IFSOCK => TIPO_SOCK, _ => 0 }
    }

    fn anadir_entrada(&mut self, dnum: u32, dir: &mut Inodo, nombre: &str, ino: u32, tipo: u8) -> Resultado<()> {
        let nl = nombre.len();
        if nl == 0 || nl > NOMBRE_MAX { return Err(errno::ENAMETOOLONG); }
        let necesario = (8 + nl + 3) & !3;
        let nb = (dir.tam as u64 + self.bs as u64 - 1) / self.bs as u64;
        // [2.2.0] Cada bloque se examina en sitio y sólo el que tiene hueco
        // se modifica (en el lote, ver `modificar_bloque`): antes, reservar,
        // poner a cero, leer y copiar 4 KiB por bloque y otra copia al escribir.
        for lb in 0..nb as u32 {
            let b = self.mapear(dir, lb)?;
            if b == 0 { continue; }
            match self.with_block_ro(b, |d| dir_room(d, necesario))? {
                Err(e) => return Err(e),
                Ok(None) => continue,
                Ok(Some(_)) => {}
            }
            let puesto = self.modificar_bloque(b, |buf| match dir_room(buf, necesario) {
                Ok(Some(o)) => {
                    let e_ino = rd32(buf, o);
                    let rec = rd16(buf, o + 4) as usize;
                    let usado = if e_ino == 0 { 0 } else { (8 + buf[o + 6] as usize + 3) & !3 };
                    let pos = if e_ino == 0 { o } else { wr16(buf, o + 4, usado as u16); o + usado };
                    let rec_nuevo = if e_ino == 0 { rec } else { rec - usado };
                    wr32(buf, pos, ino);
                    wr16(buf, pos + 4, rec_nuevo as u16);
                    buf[pos + 6] = nl as u8;
                    buf[pos + 7] = tipo;
                    buf[pos + 8..pos + 8 + nl].copy_from_slice(nombre.as_bytes());
                    true
                }
                _ => false,
            })?;
            if puesto {
                dir.mtime = ahora(); dir.ctime = dir.mtime;
                return self.escribir_inodo(dnum, dir);
            }
        }
        // Sin hueco: bloque nuevo al final del directorio.
        let lb = nb as u32;
        let b = self.mapear_o_asignar(dnum, dir, lb)?;
        let mut buf = alloc::vec![0u8; self.bs as usize];
        wr32(&mut buf, 0, ino);
        wr16(&mut buf, 4, self.bs as u16);
        buf[6] = nl as u8; buf[7] = tipo;
        buf[8..8 + nl].copy_from_slice(nombre.as_bytes());
        self.escribir_bloque(b, &buf)?;
        dir.tam += self.bs;
        dir.mtime = ahora(); dir.ctime = dir.mtime;
        self.escribir_inodo(dnum, dir)
    }

    fn quitar_entrada(&mut self, dnum: u32, dir: &mut Inodo, nombre: &str) -> Resultado<()> {
        let nb = (dir.tam as u64 + self.bs as u64 - 1) / self.bs as u64;
        let nombre = nombre.as_bytes();
        // [2.2.0] En sitio, como `anadir_entrada`.
        for lb in 0..nb as u32 {
            let b = self.mapear(dir, lb)?;
            if b == 0 { continue; }
            match self.with_block_ro(b, |d| dir_entry_pos(d, nombre))? {
                Err(e) => return Err(e),
                Ok(None) => continue,
                Ok(Some(_)) => {}
            }
            let quitado = self.modificar_bloque(b, |buf| match dir_entry_pos(buf, nombre) {
                Ok(Some((o, prev))) => {
                    let rec = rd16(buf, o + 4) as usize;
                    match prev {
                        Some(p) => { let pr = rd16(buf, p + 4) as usize; wr16(buf, p + 4, (pr + rec) as u16); }
                        None => { wr32(buf, o, 0); }
                    }
                    true
                }
                _ => false,
            })?;
            if quitado {
                dir.mtime = ahora(); dir.ctime = dir.mtime;
                return self.escribir_inodo(dnum, dir);
            }
        }
        Err(errno::ENOENT)
    }

    /// Reescribe la entrada ".." de un directorio (al moverlo de padre).
    fn fijar_padre(&mut self, dir: &Inodo, nuevo_padre: u32) -> Resultado<()> {
        let b = self.mapear(dir, 0)?;
        if b == 0 { return Err(errno::EIO); }
        // [2.2.0] En sitio, en el lote (antes: reservar, leer y copiar 4 KiB).
        let bs = self.bs as usize;
        self.modificar_bloque(b, |buf| {
            let rec0 = rd16(buf, 4) as usize;
            if rec0 < 12 || rec0 + 10 > bs || &buf[rec0 + 8..rec0 + 10] != b".." { return Err(errno::EIO); }
            wr32(buf, rec0, nuevo_padre);
            Ok(())
        })?
    }

    // ─── Rutas ─────────────────────────────────────────────────────────────

    /// Ruta relativa al montaje, sin barras sobrantes.
    fn relativa<'a>(&self, ruta: &'a str) -> Resultado<&'a str> {
        let c = limpiar(ruta);
        let p = self.prefijo.as_str();
        if p.is_empty() || p == "/" { return Ok(c); }
        if c == p { return Ok("/"); }
        if let Some(resto) = c.strip_prefix(p) {
            if resto.starts_with('/') { return Ok(resto); }
        }
        Err(errno::ENOENT)
    }

    /// [T-002] Destino de un enlace simbólico (rápido en `i_block` o en su bloque 0).
    fn destino_enlace(&self, ino: &Inodo) -> Resultado<String> {
        let n = (ino.tam as usize).min(self.bs as usize);
        let mut bytes = alloc::vec![0u8; n];
        if ino.enlace_rapido() {
            let mut crudo = [0u8; 60];
            for i in 0..15 { wr32(&mut crudo, i * 4, ino.bloque[i]); }
            bytes.copy_from_slice(&crudo[..n.min(60)]);
        } else {
            let b = self.mapear(ino, 0)?;
            if b == 0 { return Err(errno::EIO); }
            let mut buf = alloc::vec![0u8; self.bs as usize];
            self.leer_bloque(b, &mut buf)?;
            bytes.copy_from_slice(&buf[..n]);
        }
        String::from_utf8(bytes).map_err(|_| errno::EIO)
    }

    /// [T-002] Recorrido de ruta que SIGUE los enlaces simbólicos (los
    /// intermedios siempre; el último sólo si `seguir_ultimo`), como hace el
    /// VFS de Linux: destinos relativos se resuelven desde el directorio del
    /// enlace, absolutos desde la raíz de este montaje; más de 40 saltos →
    /// ELOOP. Antes `/usr/lib/libc.so -> ../../lib/ld-musl-x86_64.so.1` (musl-dev
    /// de Alpine) se "leía" como fichero regular y salían bloques basura.
    ///
    /// [2.2.0] Si el proceso tiene raíz propia (chroot) dentro de este montaje,
    /// un destino absoluto se cuelga de ella y «..» no sube por encima, como
    /// `follow_dotdot`/`nd_jump_root` de Linux. Sin raíz propia, como antes.
    /// [2.2.0] `resolver_con` sin reservar nada: recorre los componentes sobre
    /// la propia ruta. None si hay que seguir un enlace simbólico (entonces lo
    /// hace `resolver_con` entero). Mismos errores y en el mismo orden.
    fn resolve_no_links(&self, rel: &str, seguir_ultimo: bool) -> Resultado<Option<(u32, Inodo)>> {
        let mut num = RAIZ;
        let mut ino = self.leer_inodo(num)?;
        let mut comps = rel.split('/').filter(|c| !c.is_empty() && *c != ".").peekable();
        while let Some(comp) = comps.next() {
            if !ino.es_dir() { return Err(errno::ENOTDIR); }
            if comp.len() > NOMBRE_MAX { return Err(errno::ENAMETOOLONG); }
            num = self.buscar(&ino, comp)?.ok_or(errno::ENOENT)?;
            ino = self.leer_inodo(num)?;
            let ultimo = comps.peek().is_none();
            if ino.es_lnk() && (!ultimo || seguir_ultimo) { return Ok(None); }
        }
        Ok(Some((num, ino)))
    }

    fn resolver_con(&self, ruta: &str, seguir_ultimo: bool) -> Resultado<(u32, Inodo)> {
        let rel0 = self.relativa(ruta)?;
        let jaula: Option<String> = crate::syscall::root::root_relative_to(self.prefijo.as_str());
        if jaula.is_none() {
            if let Some(r) = self.resolve_no_links(rel0, seguir_ultimo)? { return Ok(r); }
        }
        let mut rel = String::from(rel0);
        for _salto in 0..40 {
            let comps: Vec<String> = rel.split('/').filter(|c| !c.is_empty() && *c != ".").map(String::from).collect();
            let mut num = RAIZ;
            let mut ino = self.leer_inodo(num)?;
            let mut recorrido = String::new();
            let mut reinicio: Option<String> = None;
            for (i, comp) in comps.iter().enumerate() {
                if !ino.es_dir() { return Err(errno::ENOTDIR); }
                if comp.len() > NOMBRE_MAX { return Err(errno::ENAMETOOLONG); }
                if let Some(j) = &jaula {
                    if comp == ".." && recorrido == *j { continue; } // tope: la raíz
                }
                num = self.buscar(&ino, comp)?.ok_or(errno::ENOENT)?;
                ino = self.leer_inodo(num)?;
                let ultimo = i + 1 == comps.len();
                if ino.es_lnk() && (!ultimo || seguir_ultimo) {
                    let destino = self.destino_enlace(&ino)?;
                    let resto = comps[i + 1..].join("/");
                    let mut nueva = if destino.starts_with('/') {
                        match &jaula {
                            Some(j) => {
                                let d = crate::drivers::storage::vfs::normalize_path(&destino);
                                if d == "/" && !j.is_empty() { j.clone() } else { alloc::format!("{}{}", j, d) }
                            }
                            None => String::from(self.relativa(&destino)?),
                        }
                    } else {
                        alloc::format!("{}/{}", recorrido, destino)
                    };
                    if !resto.is_empty() { nueva.push('/'); nueva.push_str(&resto); }
                    reinicio = Some(nueva);
                    break;
                }
                if jaula.is_some() && comp == ".." {
                    // En la jaula el recorrido va normalizado para poder
                    // compararlo con la raíz.
                    match recorrido.rfind('/') { Some(k) => recorrido.truncate(k), None => recorrido.clear() }
                } else {
                    recorrido.push('/');
                    recorrido.push_str(comp);
                }
            }
            match reinicio {
                Some(n) => rel = n,
                None => return Ok((num, ino)),
            }
        }
        Err(errno::ELOOP)
    }

    /// [2.2.0] Con la caché ruta -> inodo (ver `PathCache`). Con chroot los
    /// enlaces absolutos se resuelven distinto según la raíz del proceso: la
    /// caché (compartida) ni se usa ni se llena.
    fn resolver(&self, ruta: &str) -> Resultado<(u32, Inodo)> {
        if crate::syscall::root::root_relative_to(self.prefijo.as_str()).is_some() {
            return self.resolver_con(ruta, true);
        }
        let cached = self.rutas.lock().get(ruta);
        if let Some(num) = cached {
            if let Ok(ino) = self.leer_inodo(num) {
                // Defensa: un inodo liberado (enlaces 0 / modo 0) no se sirve.
                if ino.enlaces > 0 && ino.modo != 0 && !ino.es_lnk() { return Ok((num, ino)); }
            }
            self.rutas.lock().remove(ruta);
        }
        let (num, ino) = self.resolver_con(ruta, true)?;
        self.rutas.lock().put(ruta, num);
        Ok((num, ino))
    }

    /// (número del padre, inodo del padre, nombre final). ENOTDIR si algún
    /// componente intermedio no es directorio; ENOENT si no existe.
    fn resolver_padre<'a>(&self, ruta: &'a str) -> Resultado<(u32, Inodo, &'a str)> {
        let rel = self.relativa(ruta)?;
        if rel == "/" { return Err(errno::EEXIST); }
        let (padre, nombre) = match rel.rfind('/') { Some(i) => (&rel[..i], &rel[i + 1..]), None => ("/", rel) };
        if nombre.is_empty() || nombre == "." || nombre == ".." { return Err(errno::EINVAL); }
        if nombre.len() > NOMBRE_MAX { return Err(errno::ENAMETOOLONG); }
        let padre_abs = if padre.is_empty() { "/" } else { padre };
        // [T-002] el directorio padre se resuelve siguiendo enlaces simbólicos
        // (p. ej. `/usr/lib64 -> lib`), el nombre final nunca.
        let abs = if self.prefijo.is_empty() || self.prefijo == "/" { String::from(padre_abs) } else if padre_abs == "/" { self.prefijo.clone() } else { alloc::format!("{}{}", self.prefijo, padre_abs) };
        let (num, ino) = self.resolver_con(&abs, true)?;
        if !ino.es_dir() { return Err(errno::ENOTDIR); }
        Ok((num, ino, nombre))
    }

    fn metadatos_de(&self, num: u32, ino: &Inodo) -> Metadatos {
        Metadatos {
            modo: ino.modo as u32, uid: ino.uid as u32, gid: ino.gid as u32, tam: ino.tamano(),
            ino: num as u64, nlink: ino.enlaces as u32, mtime: ino.mtime as u64, bloques: ino.bloques512 as u64,
            atime: ino.atime as u64, ctime: ino.ctime as u64,
        }
    }

    /// Libera el contenido y el inodo (cuando el contador de enlaces llega a 0).
    fn destruir_inodo(&mut self, num: u32, ino: &mut Inodo) -> Resultado<()> {
        let es_dir = ino.es_dir();
        if !ino.enlace_rapido() { self.liberar_desde(ino, 0)?; }
        ino.dtime = ahora(); ino.enlaces = 0; ino.tam = 0; ino.tam_alto = 0;
        if ino.enlace_rapido() { ino.bloque = [0; 15]; }
        self.escribir_inodo(num, ino)?;
        self.liberar_inodo(num, es_dir)
    }

    fn crear_nodo(&mut self, ruta: &str, modo: u16) -> Resultado<(u32, Inodo, u32, Inodo)> {
        let (pnum, mut padre, nombre) = self.resolver_padre(ruta)?;
        if self.buscar(&padre, nombre)?.is_some() { return Err(errno::EEXIST); }
        let num = self.asignar_inodo(self.grupo_de_inodo(pnum), modo & S_IFMT == S_IFDIR)?;
        let ino = Inodo::nuevo(modo, self.tam_inodo);
        self.escribir_inodo(num, &ino)?;
        let tipo = self.tipo_entrada(modo);
        if let Err(e) = self.anadir_entrada(pnum, &mut padre, nombre, num, tipo) {
            let _ = self.liberar_inodo(num, modo & S_IFMT == S_IFDIR);
            return Err(e);
        }
        Ok((num, ino, pnum, padre))
    }

    pub fn resumen(&self) -> (u32, u32, u32, u32, u32) {
        (self.bs, self.bloques_total, self.sb_libres_bloques(), self.inodos_total, self.sb_libres_inodos())
    }
}

// ─── Contrato ──────────────────────────────────────────────────────────────


/// [2.1.1] Operaciones que modifican el volumen. El contrato las llama a
/// través de envolturas que abren un lote de escrituras (ver `en_lote`).
impl Ext2 {
    fn escribir_lote(&mut self, ruta: &str, desplazamiento: u64, datos: &[u8]) -> Resultado<usize> {
        let (num, mut ino) = self.resolver(ruta)?;
        if ino.es_dir() { return Err(errno::EISDIR); }
        if !ino.es_reg() { return Err(errno::EINVAL); }
        let mut hecho = 0usize;
        let mut bloque = alloc::vec![0u8; self.bs as usize];
        let resultado: Resultado<()> = (|| {
            while hecho < datos.len() {
                let pos = desplazamiento + hecho as u64;
                if pos >= (u32::MAX as u64) << 1 { return Err(errno::EFBIG); }
                let lb = (pos / self.bs as u64) as u32;
                let o = (pos % self.bs as u64) as usize;
                let n = (self.bs as usize - o).min(datos.len() - hecho);
                let ta = p_tsc();
                let b = self.mapear_o_asignar(num, &mut ino, lb);
                p_sumar(&perfil::CICLOS_ASIGNAR, p_tsc().wrapping_sub(ta));
                let b = b?;
                if n == self.bs as usize {
                    // [2.2.0] Bloque entero: directo de los datos, sin pasar por `bloque`.
                    self.escribir_bloque(b, &datos[hecho..hecho + n])?;
                } else {
                    self.leer_bloque(b, &mut bloque)?;
                    bloque[o..o + n].copy_from_slice(&datos[hecho..hecho + n]);
                    self.escribir_bloque(b, &bloque)?;
                }
                hecho += n;
            }
            Ok(())
        })();
        let fin = desplazamiento + hecho as u64;
        if fin > ino.tamano() { ino.tam = fin as u32; ino.tam_alto = (fin >> 32) as u32; }
        ino.mtime = ahora(); ino.ctime = ino.mtime;
        self.escribir_inodo(num, &ino)?;
        self.confirmar()?;
        match resultado { Ok(()) => Ok(hecho), Err(e) if hecho > 0 => { let _ = e; Ok(hecho) } Err(e) => Err(e) }
    }
    fn crear_lote(&mut self, ruta: &str, modo: u32) -> Resultado<()> {
        // [2.2.0] Crear no cambia ninguna ruta que ya existiera (la caché no guarda
        // negativos): no se vacía. Borrar, renombrar y desmontar sí.
        let perm = if modo & 0o7777 == 0 { 0o644 } else { (modo & 0o7777) as u16 };
        // [T-001] El contrato admite el tipo en `modo`: sin tipo (open O_CREAT) o
        // S_IFREG -> fichero regular; S_IFIFO -> tubería con nombre persistente
        // (inodo sin bloques, d_type FIFO; `open` la enruta a la tubería).
        // Dispositivos (char/block) requieren rdev y no se admiten: EPERM.
        let tipo = match (modo & 0o170000) as u16 {
            0 | S_IFREG => S_IFREG,
            S_IFIFO => S_IFIFO,
            _ => return Err(errno::EPERM),
        };
        self.crear_nodo(ruta, tipo | perm)?;
        self.confirmar()
    }
    fn truncar_lote(&mut self, ruta: &str, longitud: u64) -> Resultado<()> {
        let (num, mut ino) = self.resolver(ruta)?;
        if ino.es_dir() { return Err(errno::EISDIR); }
        if !ino.es_reg() { return Err(errno::EINVAL); }
        if longitud >= (u32::MAX as u64) << 1 { return Err(errno::EFBIG); }
        let actual = ino.tamano();
        if longitud < actual {
            let desde = ((longitud + self.bs as u64 - 1) / self.bs as u64) as u32;
            self.liberar_desde(&mut ino, desde)?;
            // Cero en la cola del último bloque parcial (lo que `read` devolvería).
            let o = (longitud % self.bs as u64) as usize;
            if o != 0 {
                let b = self.mapear(&ino, (longitud / self.bs as u64) as u32)?;
                if b != 0 {
                    let mut bloque = alloc::vec![0u8; self.bs as usize];
                    self.leer_bloque(b, &mut bloque)?;
                    for x in bloque[o..].iter_mut() { *x = 0; }
                    self.escribir_bloque(b, &bloque)?;
                }
            }
        }
        ino.tam = longitud as u32; ino.tam_alto = (longitud >> 32) as u32;
        ino.mtime = ahora(); ino.ctime = ino.mtime;
        self.escribir_inodo(num, &ino)?;
        self.confirmar()
    }
    fn eliminar_lote(&mut self, ruta: &str) -> Resultado<()> {
        let (pnum, mut padre, nombre) = self.resolver_padre(ruta)?;
        let num = self.buscar(&padre, nombre)?.ok_or(errno::ENOENT)?;
        let mut ino = self.leer_inodo(num)?;
        if ino.es_dir() { return Err(errno::EISDIR); }
        // [2.2.0] Sólo las rutas que llevan a este inodo, no la caché entera:
        // un fichero que no es directorio no está en medio de ninguna otra.
        self.rutas.lock().forget_inode(num);
        self.quitar_entrada(pnum, &mut padre, nombre)?;
        ino.enlaces = ino.enlaces.saturating_sub(1);
        if ino.enlaces == 0 { self.destruir_inodo(num, &mut ino)?; } else { ino.ctime = ahora(); self.escribir_inodo(num, &ino)?; }
        self.confirmar()
    }
    fn crear_directorio_lote(&mut self, ruta: &str, modo: u32) -> Resultado<()> {
        // [2.2.0] Crear no cambia ninguna ruta que ya existiera (la caché no guarda
        // negativos): no se vacía. Borrar, renombrar y desmontar sí.
        if self.relativa(ruta)? == "/" { return Err(errno::EEXIST); }
        let perm = if modo & 0o7777 == 0 { 0o755 } else { (modo & 0o7777) as u16 };
        let nombre = String::from(self.resolver_padre(ruta)?.2);
        let (num, mut ino, pnum, mut padre) = self.crear_nodo(ruta, S_IFDIR | perm)?;
        // Bloque inicial con "." y "..".
        let b = match self.mapear_o_asignar(num, &mut ino, 0) {
            Ok(b) => b,
            Err(e) => { let _ = self.quitar_entrada(pnum, &mut padre, &nombre); let _ = self.liberar_inodo(num, true); let _ = self.confirmar(); return Err(e); }
        };
        let mut buf = alloc::vec![0u8; self.bs as usize];
        wr32(&mut buf, 0, num); wr16(&mut buf, 4, 12); buf[6] = 1; buf[7] = if self.con_filetype { TIPO_DIR } else { 0 }; buf[8] = b'.';
        wr32(&mut buf, 12, pnum); wr16(&mut buf, 16, (self.bs - 12) as u16); buf[18] = 2; buf[19] = buf[7]; buf[20] = b'.'; buf[21] = b'.';
        self.escribir_bloque(b, &buf)?;
        ino.tam = self.bs; ino.enlaces = 2;
        self.escribir_inodo(num, &ino)?;
        padre.enlaces += 1; padre.ctime = ahora();
        self.escribir_inodo(pnum, &padre)?;
        self.confirmar()
    }
    fn crear_nodo_socket_lote(&mut self, ruta: &str, modo: u32) -> Resultado<bool> {
        // [2.2.0] Crear no cambia ninguna ruta que ya existiera (la caché no guarda
        // negativos): no se vacía. Borrar, renombrar y desmontar sí.
        // [T-223] Los permisos llegan con la umask ya aplicada (antes, 0777 fijo).
        match self.crear_nodo(ruta, S_IFSOCK | (modo & 0o7777) as u16) {
            Ok(_) => Ok(true),
            Err(e) if e == errno::EEXIST => Ok(false),
            Err(e) => Err(e),
        }
    }
    fn eliminar_directorio_lote(&mut self, ruta: &str) -> Resultado<()> {
        self.olvidar_rutas();
        if self.relativa(ruta)? == "/" { return Err(errno::EPERM); }
        let (pnum, mut padre, nombre) = self.resolver_padre(ruta)?;
        let num = self.buscar(&padre, nombre)?.ok_or(errno::ENOENT)?;
        let mut ino = self.leer_inodo(num)?;
        if !ino.es_dir() { return Err(errno::ENOTDIR); }
        if !self.dir_vacio(&ino)? { return Err(errno::ENOTEMPTY); }
        self.quitar_entrada(pnum, &mut padre, nombre)?;
        padre.enlaces = padre.enlaces.saturating_sub(1);
        self.escribir_inodo(pnum, &padre)?;
        self.destruir_inodo(num, &mut ino)?;
        self.confirmar()
    }
    fn renombrar_lote(&mut self, origen: &str, destino: &str) -> Resultado<()> {
        self.olvidar_rutas();
        let (po, mut padre_o, nombre_o) = self.resolver_padre(origen)?;
        let num = self.buscar(&padre_o, nombre_o)?.ok_or(errno::ENOENT)?;
        let ino = self.leer_inodo(num)?;
        let (pd, mut padre_d, nombre_d) = self.resolver_padre(destino)?;
        if ino.es_dir() {
            // No se puede mover un directorio dentro de sí mismo.
            let ro = self.relativa(origen)?; let rd = self.relativa(destino)?;
            if rd.starts_with(ro) && rd[ro.len()..].starts_with('/') { return Err(errno::EINVAL); }
        }
        if let Some(existente) = self.buscar(&padre_d, nombre_d)? {
            if existente == num { return Ok(()); }
            let mut ex = self.leer_inodo(existente)?;
            if ex.es_dir() {
                if !ino.es_dir() { return Err(errno::EISDIR); }
                if !self.dir_vacio(&ex)? { return Err(errno::ENOTEMPTY); }
                self.quitar_entrada(pd, &mut padre_d, nombre_d)?;
                padre_d.enlaces = padre_d.enlaces.saturating_sub(1);
                self.destruir_inodo(existente, &mut ex)?;
            } else {
                if ino.es_dir() { return Err(errno::ENOTDIR); }
                self.quitar_entrada(pd, &mut padre_d, nombre_d)?;
                ex.enlaces = ex.enlaces.saturating_sub(1);
                if ex.enlaces == 0 { self.destruir_inodo(existente, &mut ex)?; } else { self.escribir_inodo(existente, &ex)?; }
            }
        }
        let tipo = self.tipo_entrada(ino.modo);
        self.anadir_entrada(pd, &mut padre_d, nombre_d, num, tipo)?;
        if po == pd { padre_o = self.leer_inodo(po)?; }
        self.quitar_entrada(po, &mut padre_o, nombre_o)?;
        if ino.es_dir() && po != pd {
            self.fijar_padre(&ino, pd)?;
            padre_o.enlaces = padre_o.enlaces.saturating_sub(1);
            self.escribir_inodo(po, &padre_o)?;
            let mut pdn = self.leer_inodo(pd)?;
            pdn.enlaces += 1;
            self.escribir_inodo(pd, &pdn)?;
        } else if po == pd {
            // `quitar_entrada` ya escribió `padre_o`; nada más.
        } else {
            self.escribir_inodo(po, &padre_o)?;
        }
        self.confirmar()
    }
    fn enlace_simbolico_lote(&mut self, destino: &str, ruta: &str) -> Resultado<()> {
        // [2.2.0] Crear no cambia ninguna ruta que ya existiera (la caché no guarda
        // negativos): no se vacía. Borrar, renombrar y desmontar sí.
        if destino.is_empty() || destino.len() > self.bs as usize { return Err(errno::ENAMETOOLONG); }
        let (num, mut ino, _p, _pi) = self.crear_nodo(ruta, S_IFLNK | 0o777)?;
        if destino.len() < 60 {
            let mut crudo = [0u8; 60];
            crudo[..destino.len()].copy_from_slice(destino.as_bytes());
            for i in 0..15 { ino.bloque[i] = rd32(&crudo, i * 4); }
        } else {
            let b = self.mapear_o_asignar(num, &mut ino, 0)?;
            let mut buf = alloc::vec![0u8; self.bs as usize];
            buf[..destino.len()].copy_from_slice(destino.as_bytes());
            self.escribir_bloque(b, &buf)?;
        }
        ino.tam = destino.len() as u32;
        self.escribir_inodo(num, &ino)?;
        self.confirmar()
    }
    fn cambiar_modo_lote(&mut self, ruta: &str, modo: u32) -> Resultado<()> {
        let (num, mut ino) = self.resolver(ruta)?;
        ino.modo = (ino.modo & S_IFMT) | (modo as u16 & 0o7777);
        ino.ctime = ahora();
        self.escribir_inodo(num, &ino)?;
        self.confirmar()
    }
    fn cambiar_propietario_lote(&mut self, ruta: &str, uid: u32, gid: u32) -> Resultado<()> {
        let (num, mut ino) = self.resolver(ruta)?;
        // ext2 rev1 guarda 16 bits (los altos viven en osd2; no los usamos).
        if uid != u32::MAX { if uid > 0xFFFF { return Err(errno::EINVAL); } ino.uid = uid as u16; }
        if gid != u32::MAX { if gid > 0xFFFF { return Err(errno::EINVAL); } ino.gid = gid as u16; }
        // POSIX: chown borra setuid/setgid de ficheros regulares.
        if ino.es_reg() { ino.modo &= !0o6000; }
        ino.ctime = ahora();
        self.escribir_inodo(num, &ino)?;
        self.confirmar()
    }
    /// [T-172] utimensat(2): el inodo guarda segundos de 32 bits sin signo
    /// (ext2 rev1, hasta 2106); fuera de rango, EINVAL sin tocar nada.
    fn fijar_tiempos_lote(&mut self, ruta: &str, atime: Option<u64>, mtime: Option<u64>, seguir: bool) -> Resultado<()> {
        let (num, mut ino) = self.resolver_con(ruta, seguir)?;
        if atime.map_or(false, |t| t > u32::MAX as u64) || mtime.map_or(false, |t| t > u32::MAX as u64) {
            return Err(errno::EINVAL);
        }
        if let Some(t) = atime { ino.atime = t as u32; }
        if let Some(t) = mtime { ino.mtime = t as u32; }
        ino.ctime = ahora();
        self.escribir_inodo(num, &ino)?;
        self.confirmar()
    }
    fn enlazar_lote(&mut self, existente: &str, nuevo: &str) -> Resultado<()> {
        // [2.2.0] Crear no cambia ninguna ruta que ya existiera (la caché no guarda
        // negativos): no se vacía. Borrar, renombrar y desmontar sí.
        let (num, mut ino) = self.resolver_con(existente, false)?; // link(2) no sigue el enlace final
        if ino.es_dir() { return Err(errno::EPERM); }
        if ino.enlaces == u16::MAX { return Err(errno::EMLINK); }
        let (pnum, mut padre, nombre) = self.resolver_padre(nuevo)?;
        if self.buscar(&padre, nombre)?.is_some() { return Err(errno::EEXIST); }
        let nombre = String::from(nombre);
        let tipo = if ino.es_lnk() { TIPO_LNK } else { TIPO_REG };
        self.anadir_entrada(pnum, &mut padre, &nombre, num, tipo)?;
        ino.enlaces += 1;
        ino.ctime = ahora();
        self.escribir_inodo(num, &ino)?;
        self.confirmar()
    }
}

// [2.2.0] `metadatos_concurrentes`: Ext2 debe ser `Sync` (cachés de bloques
// y rutas con cerrojo propio); si deja de serlo, esto no compila.
const _: () = { const fn es_sync<T: Sync>() {} es_sync::<Ext2>() };

impl SistemaDeFicheros for Ext2 {
    fn metadatos_concurrentes(&self) -> bool { true }
    fn solo_lectura(&self) -> bool { self.solo_lectura }
    fn tipo(&self) -> &'static str { "ext2" }
    fn generacion(&self) -> Option<u64> { Some(GENERACION.load(core::sync::atomic::Ordering::SeqCst)) }
    fn montado_en(&self) -> &str { &self.prefijo }
    fn fijar_montaje(&mut self, prefijo: &str) { self.prefijo = String::from(limpiar(prefijo)); self.olvidar_rutas(); }

    fn metadatos(&self, ruta: &str) -> Resultado<Metadatos> {
        let (num, ino) = self.resolver(ruta)?;
        Ok(self.metadatos_de(num, &ino))
    }

    fn leer(&mut self, ruta: &str, desplazamiento: u64, buf: &mut [u8]) -> Resultado<usize> {
        self.leer_compartido(ruta, desplazamiento, buf).unwrap_or(Err(errno::EIO))
    }

    /// [2.2.0] La lectura no modifica el volumen (sólo las cachés, con sus
    /// cerrojos): con el VFS compartido, varias CPU leen a la vez.
    fn leer_compartido(&self, ruta: &str, desplazamiento: u64, buf: &mut [u8]) -> Option<Resultado<usize>> {
        let t0 = p_tsc();
        let r = self.leer_medido(ruta, desplazamiento, buf);
        p_sumar(&perfil::LECTURAS, 1);
        p_sumar(&perfil::CICLOS_LECTURA, p_tsc().wrapping_sub(t0));
        Some(r)
    }

    fn escribir(&mut self, ruta: &str, desplazamiento: u64, datos: &[u8]) -> Resultado<usize> {
        let t0 = p_tsc();
        let r = self.en_lote(|s| s.escribir_lote(ruta, desplazamiento, datos));
        p_sumar(&perfil::ESCRITURAS, 1);
        p_sumar(&perfil::CICLOS_ESCRITURA, p_tsc().wrapping_sub(t0));
        r
    }

    fn crear(&mut self, ruta: &str, modo: u32) -> Resultado<()> { self.en_lote(|s| s.crear_lote(ruta, modo)) }

    fn truncar(&mut self, ruta: &str, longitud: u64) -> Resultado<()> {
        let t0 = p_tsc();
        let r = self.en_lote(|s| s.truncar_lote(ruta, longitud));
        p_sumar(&perfil::CICLOS_TRUNCAR, p_tsc().wrapping_sub(t0));
        r
    }

    fn eliminar(&mut self, ruta: &str) -> Resultado<()> { self.en_lote(|s| s.eliminar_lote(ruta)) }

    fn crear_directorio(&mut self, ruta: &str, modo: u32) -> Resultado<()> { self.en_lote(|s| s.crear_directorio_lote(ruta, modo)) }

    /// [D-Bus] Nodo S_IFSOCK real: sin el, un cliente no puede descubrir el
    /// socket por su ruta y `ls /tmp` no muestra nada aunque haya bind().
    fn crear_nodo_socket(&mut self, ruta: &str, modo: u32) -> Resultado<bool> { self.en_lote(|s| s.crear_nodo_socket_lote(ruta, modo)) }

    fn eliminar_directorio(&mut self, ruta: &str) -> Resultado<()> { self.en_lote(|s| s.eliminar_directorio_lote(ruta)) }

    fn listar(&self, ruta: &str) -> Resultado<Vec<EntradaDir>> {
        let (_num, dir) = self.resolver(ruta)?;
        if !dir.es_dir() { return Err(errno::ENOTDIR); }
        let mut crudas: Vec<(u32, String)> = Vec::new();
        self.recorrer_dir(&dir, &mut |ino, _t, n| {
            if n != b"." && n != b".." {
                if let Ok(s) = core::str::from_utf8(n) { crudas.push((ino, String::from(s))); }
            }
            true
        })?;
        let mut salida = Vec::with_capacity(crudas.len());
        for (ino, nombre) in crudas {
            let i = self.leer_inodo(ino)?;
            salida.push(EntradaDir { nombre, modo: i.modo as u32, tam: i.tamano(), ino: ino as u64 });
        }
        Ok(salida)
    }

    fn renombrar(&mut self, origen: &str, destino: &str) -> Resultado<()> { self.en_lote(|s| s.renombrar_lote(origen, destino)) }

    fn enlace_simbolico(&mut self, destino: &str, ruta: &str) -> Resultado<()> { self.en_lote(|s| s.enlace_simbolico_lote(destino, ruta)) }

    fn leer_enlace(&self, ruta: &str) -> Resultado<String> {
        let (_num, ino) = self.resolver_con(ruta, false)?;
        if !ino.es_lnk() { return Err(errno::EINVAL); }
        self.destino_enlace(&ino)
    }

    fn metadatos_sin_seguir(&self, ruta: &str) -> Resultado<Metadatos> {
        let (num, ino) = self.resolver_con(ruta, false)?;
        Ok(self.metadatos_de(num, &ino))
    }

    fn cambiar_modo(&mut self, ruta: &str, modo: u32) -> Resultado<()> { self.en_lote(|s| s.cambiar_modo_lote(ruta, modo)) }

    fn cambiar_propietario(&mut self, ruta: &str, uid: u32, gid: u32) -> Resultado<()> { self.en_lote(|s| s.cambiar_propietario_lote(ruta, uid, gid)) }
    fn fijar_tiempos(&mut self, ruta: &str, atime: Option<u64>, mtime: Option<u64>, seguir: bool) -> Resultado<()> { self.en_lote(|s| s.fijar_tiempos_lote(ruta, atime, mtime, seguir)) }

    fn enlazar(&mut self, existente: &str, nuevo: &str) -> Resultado<()> { self.en_lote(|s| s.enlazar_lote(existente, nuevo)) }

    fn sincronizar(&mut self) -> Resultado<()> {
        self.volcar_ahora()
    }

    fn sincronizar_fichero(&mut self) -> Resultado<()> {
        self.volcar_con(false)
    }

    fn volcar_vencido(&mut self, ahora: u64) -> Option<u64> {
        if self.sucio_desde == 0 { return None; }
        let vence = self.sucio_desde + plazo();
        if ahora < vence { return Some(vence); }
        VOLCADOS_DIFERIDOS.fetch_add(1, core::sync::atomic::Ordering::Relaxed);
        match self.volcar_ahora() {
            Ok(()) => None,
            Err(_) => {
                // Se reintenta con el siguiente plazo; el error ya salió por la serie.
                self.sucio_desde = ahora.max(1);
                Some(ahora + plazo())
            }
        }
    }

    fn pendiente_de_volcar(&self) -> bool { self.sucio_desde != 0 }

    fn descartar_cache_bloques(&mut self) { self.cache.lock().descartar_todo(); self.olvidar_rutas(); }

    fn cache_bloques(&self) -> Option<(u64, u64, usize)> {
        let (a, f, _, bytes) = self.estadisticas_cache();
        Some((a, f, bytes))
    }

    /// Verificador real: (1) recuenta los mapas de bits de bloques e inodos y
    /// los contrasta con los contadores de cada grupo y del superbloque;
    /// (2) recorre el árbol desde la raíz y comprueba que el conjunto de inodos
    /// alcanzables coincide con el mapa de inodos, que los enlaces de cada
    /// directorio cuadran y que ningún bloque de datos está marcado libre.
    fn verificar(&mut self) -> Resultado<InformeVerificacion> {
        let mut inf = InformeVerificacion::default();
        let mut mapa_b = alloc::vec![0u8; self.bs as usize];
        let mut mapa_i = alloc::vec![0u8; self.bs as usize];
        let mut libres_b_total = 0u32;
        let mut libres_i_total = 0u32;
        let mut bits_bloques: Vec<u8> = Vec::new();
        let mut bits_inodos: Vec<u8> = Vec::new();
        for g in 0..self.grupos {
            self.leer_bloque(self.gd(g, 0), &mut mapa_b)?;
            self.leer_bloque(self.gd(g, 4), &mut mapa_i)?;
            let nb = self.bloques_en_grupo(g) as usize;
            let mut lb = 0u32;
            for i in 0..nb { if mapa_b[i / 8] & (1 << (i % 8)) == 0 { lb += 1; } }
            let mut li = 0u32;
            for i in 0..self.ipg as usize { if mapa_i[i / 8] & (1 << (i % 8)) == 0 { li += 1; } }
            if lb != self.gd(g, 12) { inf.incoherencias.push(alloc::format!("grupo {}: bloques libres mapa={} descriptor={}", g, lb, self.gd(g, 12))); }
            if li != self.gd(g, 14) { inf.incoherencias.push(alloc::format!("grupo {}: inodos libres mapa={} descriptor={}", g, li, self.gd(g, 14))); }
            libres_b_total += lb; libres_i_total += li;
            bits_bloques.extend_from_slice(&mapa_b[..(self.bpg as usize + 7) / 8]);
            bits_inodos.extend_from_slice(&mapa_i[..(self.ipg as usize + 7) / 8]);
            inf.bloques_revisados += nb as u64;
        }
        if libres_b_total != self.sb_libres_bloques() { inf.incoherencias.push(alloc::format!("superbloque: bloques libres {} frente a {} contados", self.sb_libres_bloques(), libres_b_total)); }
        if libres_i_total != self.sb_libres_inodos() { inf.incoherencias.push(alloc::format!("superbloque: inodos libres {} frente a {} contados", self.sb_libres_inodos(), libres_i_total)); }
        let bit_bloque = |b: u32| -> bool {
            let r = b - self.primer_dato; let g = r / self.bpg; let i = (r % self.bpg) as usize;
            let base = (g as usize) * ((self.bpg as usize + 7) / 8);
            bits_bloques.get(base + i / 8).map(|x| x & (1 << (i % 8)) != 0).unwrap_or(false)
        };
        let bit_inodo = |n: u32| -> bool {
            let g = (n - 1) / self.ipg; let i = ((n - 1) % self.ipg) as usize;
            let base = (g as usize) * ((self.ipg as usize + 7) / 8);
            bits_inodos.get(base + i / 8).map(|x| x & (1 << (i % 8)) != 0).unwrap_or(false)
        };
        // Recorrido del árbol.
        let mut alcanzados: Vec<u32> = Vec::new();
        let mut enlaces: Vec<(u32, u32)> = Vec::new(); // (ino, referencias vistas)
        let mut pila: Vec<u32> = alloc::vec![RAIZ];
        let cuenta = |v: &mut Vec<(u32, u32)>, n: u32| { if let Some(e) = v.iter_mut().find(|e| e.0 == n) { e.1 += 1; } else { v.push((n, 1)); } };
        cuenta(&mut enlaces, RAIZ); // ".." de la raíz apunta a sí misma: se cuenta abajo
        while let Some(d) = pila.pop() {
            if alcanzados.contains(&d) { continue; }
            alcanzados.push(d);
            let ino = self.leer_inodo(d)?;
            inf.inodos_revisados += 1;
            if !bit_inodo(d) { inf.incoherencias.push(alloc::format!("inodo {} en uso pero libre en el mapa", d)); }
            // bloques del inodo marcados en uso
            let nb = ((ino.tamano() + self.bs as u64 - 1) / self.bs as u64) as u32;
            if !ino.enlace_rapido() {
                for lb in 0..nb {
                    let b = self.mapear(&ino, lb)?;
                    if b != 0 && !bit_bloque(b) { inf.incoherencias.push(alloc::format!("inodo {}: bloque {} en uso pero libre en el mapa", d, b)); }
                }
            }
            if ino.es_dir() {
                let mut hijos: Vec<(u32, bool)> = Vec::new();
                let mut vistos_punto = 0;
                self.recorrer_dir(&ino, &mut |n, _t, nombre| {
                    if nombre == b"." { vistos_punto += 1; if n != d { hijos.push((0, false)); } }
                    else if nombre == b".." { vistos_punto += 1; hijos.push((n, true)); }
                    else { hijos.push((n, false)); }
                    true
                })?;
                if vistos_punto != 2 { inf.incoherencias.push(alloc::format!("directorio {}: faltan '.' o '..'", d)); }
                for (n, es_pp) in hijos {
                    if n == 0 { inf.incoherencias.push(alloc::format!("directorio {}: '.' no apunta a si mismo", d)); continue; }
                    if es_pp { if d != RAIZ { cuenta(&mut enlaces, n); } continue; }
                    cuenta(&mut enlaces, n);
                    let h = self.leer_inodo(n)?;
                    if h.es_dir() { pila.push(n); } else if !alcanzados.contains(&n) {
                        alcanzados.push(n);
                        inf.inodos_revisados += 1;
                        if !bit_inodo(n) { inf.incoherencias.push(alloc::format!("inodo {} en uso pero libre en el mapa", n)); }
                        if !h.enlace_rapido() {
                            let nbh = ((h.tamano() + self.bs as u64 - 1) / self.bs as u64) as u32;
                            for lb in 0..nbh.min(12 + self.punteros_por_bloque() * 2) {
                                let b = self.mapear(&h, lb)?;
                                if b != 0 && !bit_bloque(b) { inf.incoherencias.push(alloc::format!("inodo {}: bloque {} en uso pero libre en el mapa", n, b)); }
                            }
                        }
                    }
                }
            }
        }
        // Contadores de enlaces (directorios: 1 por entrada + 1 por "." + 1 por cada hijo "..").
        for (n, refs) in &enlaces {
            let i = self.leer_inodo(*n)?;
            let esperado = if i.es_dir() { refs + 1 } else { *refs };
            if esperado != i.enlaces as u32 { inf.incoherencias.push(alloc::format!("inodo {}: enlaces {} pero {} referencias", n, i.enlaces, esperado)); }
        }
        // Inodos marcados en uso que nadie alcanza (salvo los reservados < primer_inodo).
        let mut huerfanos = 0u32;
        for n in self.primer_inodo..=self.inodos_total {
            if bit_inodo(n) && !alcanzados.contains(&n) { huerfanos += 1; }
        }
        if huerfanos > 0 { inf.incoherencias.push(alloc::format!("{} inodos marcados en uso sin entrada de directorio", huerfanos)); }
        Ok(inf)
    }

    fn espacio(&self) -> (u64, u64, u32) {
        (self.sb_libres_bloques() as u64, self.bloques_total as u64, self.bs)
    }
}

/// [2.2.0] Bloques enteros que `leer` traduce y copia de la caché de una vez.
const LOTE_COPIA: usize = 16;

/// [2.2.0] Lo que `mapear_cacheado` recuerda durante una lectura: el último
/// bloque indirecto hoja (entero) y, de los saltos intermedios (indirecto
/// doble y triple), el último puntero leído en cada nivel (bloque, índice, valor).
#[derive(Default)]
struct CacheInd {
    hoja: u32,
    datos: Vec<u8>,
    medio: [(u32, u32, u32); 2],
}

// [2.2.0] Cuerpo de `leer`, con el reparto de /proc/perfil_disco.
impl Ext2 {
    /// Copia a `dst` los bloques físicos `fis` (enteros y seguidos en `dst`)
    /// que estén en la caché, hasta el primero que falte o que esté sucio en el
    /// lote (ese se lee por `leer_bloque`). Devuelve cuántos copió. Un cerrojo
    /// del lote y uno de la caché para todos, no dos por bloque.
    fn copiar_de_cache(&self, fis: &[u32], dst: &mut [u8]) -> usize {
        let bs = self.bs as usize;
        let mut lim = fis.len();
        if let Some(m) = self.lote.lock().as_ref() {
            if !m.is_empty() {
                if let Some(i) = fis.iter().position(|b| m.contains_key(b)) { lim = i; }
            }
        }
        let mut c = self.cache.lock();
        let mut i = 0usize;
        while i < lim {
            let b = fis[i];
            if b >= self.bloques_total { break; }
            let Some(r) = c.hallar(b) else { break };
            dst[i * bs..(i + 1) * bs].copy_from_slice(c.ranura(r, bs));
            c.tocar(r);
            c.aciertos += 1;
            i += 1;
        }
        i
    }

    fn leer_medido(&self, ruta: &str, desplazamiento: u64, buf: &mut [u8]) -> Resultado<usize> {
        let tr = p_tsc();
        let (_num, ino) = self.resolver_lectura(ruta)?;
        p_sumar(&perfil::CICLOS_LEER_RESOLVER, p_tsc().wrapping_sub(tr));
        if ino.es_dir() { return Err(errno::EISDIR); }
        let tam = ino.tamano();
        if desplazamiento >= tam { return Ok(0); }
        let total = ((tam - desplazamiento) as usize).min(buf.len());
        let mut hecho = 0usize;
        let mut bloque: Vec<u8> = Vec::new();
        let mut tramo: Vec<u8> = Vec::new();
        let mut cache_ind = CacheInd::default();
        let ult_lb = ((tam - 1) / self.bs as u64).min(u32::MAX as u64) as u32;
        while hecho < total {
            let pos = desplazamiento + hecho as u64;
            let lb = (pos / self.bs as u64) as u32;
            let o = (pos % self.bs as u64) as usize;
            let n = (self.bs as usize - o).min(total - hecho);
            // [2.2.0] Bloques enteros: se traducen hasta LOTE_COPIA seguidos y se
            // copian de la caché al destino con un solo paso por sus cerrojos.
            // El primero que falte (o un agujero) sigue por el camino de siempre,
            // que lo lee del disco con su lectura adelantada.
            if o == 0 && n == self.bs as usize {
                let bs = self.bs as usize;
                let mut fis = [0u32; LOTE_COPIA];
                let mut k = 0usize;
                let tm = p_tsc();
                while k < LOTE_COPIA && hecho + (k + 1) * bs <= total {
                    match self.mapear_cacheado(&ino, lb + k as u32, &mut cache_ind) {
                        Ok(b) if b != 0 => { fis[k] = b; k += 1; }
                        Ok(_) => break,
                        Err(e) => { if k == 0 { return Err(e); } break; }
                    }
                }
                p_sumar(&perfil::CICLOS_LEER_MAPEAR, p_tsc().wrapping_sub(tm));
                if k > 0 {
                    let tb = p_tsc();
                    let copiados = self.copiar_de_cache(&fis[..k], &mut buf[hecho..hecho + k * bs]);
                    p_sumar(&perfil::CICLOS_LEER_BLOQUES, p_tsc().wrapping_sub(tb));
                    if copiados > 0 {
                        p_sumar(&perfil::LECT_BLOQUES_DIRECTOS, copiados as u64);
                        hecho += copiados * bs;
                        continue;
                    }
                }
            }
            let tm = p_tsc();
            let b = self.mapear_cacheado(&ino, lb, &mut cache_ind)?;
            p_sumar(&perfil::CICLOS_LEER_MAPEAR, p_tsc().wrapping_sub(tm));
            if b == 0 {
                for x in buf[hecho..hecho + n].iter_mut() { *x = 0; }
                hecho += n;
                continue;
            }
            let tt = p_tsc();
            self.leer_tramo(&ino, lb, b, ult_lb, &mut cache_ind, &mut tramo);
            let tb = p_tsc();
            p_sumar(&perfil::CICLOS_LEER_TRAMO, tb.wrapping_sub(tt));
            if o == 0 && n == self.bs as usize {
                // bloque completo: directamente al destino, sin copia intermedia
                self.leer_bloque(b, &mut buf[hecho..hecho + n])?;
            } else {
                if bloque.is_empty() { bloque = alloc::vec![0u8; self.bs as usize]; }
                self.leer_bloque(b, &mut bloque)?;
                buf[hecho..hecho + n].copy_from_slice(&bloque[o..o + n]);
            }
            p_sumar(&perfil::CICLOS_LEER_BLOQUES, p_tsc().wrapping_sub(tb));
            hecho += n;
        }
        Ok(hecho)
    }
}
