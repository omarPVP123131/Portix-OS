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

// Submódulos separados de este fichero (T-264); se reexportan enteros.
mod cache;
mod partition;
mod block_io;
mod mount;
mod inodes;
mod dirs;
mod ops;
mod vfs_impl;
mod read;
pub use cache::*;
pub use partition::*;
use read::*;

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

use crate::drivers::storage::ata::profile::{tsc as p_tsc, add as p_sumar};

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

