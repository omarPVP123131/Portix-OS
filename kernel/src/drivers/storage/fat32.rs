// drivers/storage/fat32.rs — PORTIX Kernel v0.7.5
// Driver FAT32 sobre ATA PIO.
//
// CAMBIOS v0.7.5:
//   - accumulate_lfn(): eliminado el bloque de código duplicado que
//     añadía los caracteres LFN dos veces (una vía macro push! y otra
//     vía los bucles manuales posteriores), corrompiendo los nombres.

#![allow(dead_code)]

use alloc::vec;
use alloc::boxed::Box;
use crate::drivers::storage::ata::AtaError;
use crate::drivers::storage::gpt;
use crate::drivers::storage::traits::BlockDevice;

// Submódulos separados de este fichero (T-263); se reexportan enteros.
mod volume;

// ── Errores ───────────────────────────────────────────────────────────────────

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum FatError {
    Ata(AtaError),
    NotFat32,
    NotFound,
    NoSpace,
    IsDir,
    IsFile,
    NameTooLong,
    InvalidPath,
    Corrupt,
}

impl From<AtaError> for FatError {
    fn from(e: AtaError) -> Self { FatError::Ata(e) }
}

pub type FatResult<T> = Result<T, FatError>;

// ── Constantes FAT ────────────────────────────────────────────────────────────

const FAT_EOC:        u32  = 0x0FFF_FFF8;
const FAT_FREE:       u32  = 0x0000_0000;
const ATTR_DIR:       u8   = 0x10;
const ATTR_ARCH:      u8   = 0x20;
const ATTR_LFN:       u8   = 0x0F;
const DIR_ENTRY_SIZE: usize = 32;

// ── BPB ───────────────────────────────────────────────────────────────────────

#[repr(C, packed)]
#[derive(Clone, Copy)]
struct Bpb {
    _jump:          [u8; 3],
    _oem:           [u8; 8],
    bytes_per_sec:  u16,
    sec_per_clus:   u8,
    reserved_secs:  u16,
    num_fats:       u8,
    _root_entries:  u16,
    _total16:       u16,
    _media:         u8,
    _fat16:         u16,
    _sec_per_track: u16,
    _num_heads:     u16,
    _hidden:        u32,
    _total32:       u32,
    // FAT32 extended
    fat_size32:     u32,
    _ext_flags:     u16,
    _fs_ver:        u16,
    root_clus:      u32,
    _fs_info:       u16,
    _backup:        u16,
    _reserved:      [u8; 12],
    _drive_num:     u8,
    _reserved1:     u8,
    _boot_sig:      u8,
    _vol_id:        u32,
    _vol_label:     [u8; 11],
    fs_type:        [u8; 8],
}

// ── DirEntry 8.3 ──────────────────────────────────────────────────────────────

#[repr(C, packed)]
#[derive(Clone, Copy, Default)]
struct DirEntry83 {
    name:      [u8; 8],
    ext:       [u8; 3],
    attr:      u8,
    _nt:       u8,
    _crt_ms:   u8,
    _crt_time: u16,
    _crt_date: u16,
    _acc_date: u16,
    clus_hi:   u16,
    wrt_time:  u16,
    wrt_date:  u16,
    clus_lo:   u16,
    file_size: u32,
}

impl DirEntry83 {
    /// [2.1.0] Fecha de escritura FAT -> epoch Unix. FAT guarda hora local sin
    /// zona; Portix la trata como UTC (igual que su RTC). Fecha 0 = sin fecha.
    fn mtime(&self) -> u64 {
        let d: u16 = unsafe { core::ptr::read_unaligned(core::ptr::addr_of!(self.wrt_date)) };
        let t: u16 = unsafe { core::ptr::read_unaligned(core::ptr::addr_of!(self.wrt_time)) };
        let (y, m, day) = (1980 + (d >> 9) as i64, ((d >> 5) & 0xF) as i64, (d & 0x1F) as i64);
        if d == 0 || !(1..=12).contains(&m) || day == 0 { return 0; }
        let (h, mi, se) = ((t >> 11) as i64, ((t >> 5) & 0x3F) as i64, ((t & 0x1F) * 2) as i64);
        let e = crate::time::rtc::days_from_civil(y, m, day) * 86400 + h * 3600 + mi * 60 + se;
        if e < 0 { 0 } else { e as u64 }
    }
    fn cluster(&self) -> u32 {
        let hi: u16 = unsafe { core::ptr::read_unaligned(core::ptr::addr_of!(self.clus_hi)) };
        let lo: u16 = unsafe { core::ptr::read_unaligned(core::ptr::addr_of!(self.clus_lo)) };
        ((hi as u32) << 16) | (lo as u32)
    }
    fn file_size(&self) -> u32 {
        unsafe { core::ptr::read_unaligned(core::ptr::addr_of!(self.file_size)) }
    }
    fn is_free(&self) -> bool { self.name[0] == 0xE5 || self.name[0] == 0x00 }
    fn is_end(&self)  -> bool { self.name[0] == 0x00 }
    fn is_lfn(&self)  -> bool { self.attr == ATTR_LFN }
    fn is_dir(&self)  -> bool { self.attr & ATTR_DIR != 0 }
}

// ── LFN ───────────────────────────────────────────────────────────────────────

#[repr(C, packed)]
#[derive(Clone, Copy)]
struct LfnEntry {
    order:    u8,
    name1:    [u16; 5],
    attr:     u8,
    _type:    u8,
    checksum: u8,
    name2:    [u16; 6],
    _clus:    u16,
    name3:    [u16; 2],
}

// ── Entrada pública ────────────────────────────────────────────────────────────

#[derive(Clone)]
pub struct DirEntryInfo {
    pub name:       [u8; 256],
    pub name_len:   usize,
    pub is_dir:     bool,
    pub size:       u32,
    pub cluster:    u32,
    pub dir_sector: u64,
    pub dir_offset: usize,
    /// Fecha de última escritura (epoch Unix, UTC; 0 si la entrada no tiene fecha válida).
    pub mtime:      u64,
}

impl DirEntryInfo {
    pub fn name_str(&self) -> &str {
        core::str::from_utf8(&self.name[..self.name_len]).unwrap_or("?")
    }
}

// ── Volumen ───────────────────────────────────────────────────────────────────

pub struct Fat32Volume<'a> {
    drive:         &'a mut dyn BlockDevice,
    part_lba:      u64,
    bytes_per_sec: u16,
    sec_per_clus:  u32,
    reserved_secs: u32,
    num_fats:      u32,
    fat_size:      u32,
    root_clus:     u32,
    data_start:    u64,
    clus_count:    u32,
    next_free_clus: u32,
}

// ── Helpers ───────────────────────────────────────────────────────────────────

/// Acumula los caracteres de una entrada LFN en el buffer compartido.
///
/// BUG CORREGIDO: la versión anterior tenía el cuerpo duplicado — primero
/// un bloque `macro_rules! push!` que insertaba los caracteres, y luego
/// los mismos tres bucles manuales que los volvían a insertar, doblando
/// la longitud del nombre y corrompiendo todos los LFN.
/// Ahora solo existe una ruta de código (los tres bucles seguros con
/// `read_unaligned`), que es la correcta para structs `packed`.
fn accumulate_lfn(lfn: &LfnEntry, buf: &mut [u16; 256], len: &mut usize) {
    let order = (lfn.order & 0x1F) as usize;
    if order == 0 || order > 20 { return; }
    let base = (order - 1) * 13;
    let mut pos = base;

    // Leer los 13 caracteres UTF-16 de la entrada LFN de forma segura
    // (los campos son unaligned en el struct packed, por lo que se debe
    // usar read_unaligned en lugar de acceso directo).
    let base_ptr = lfn as *const LfnEntry as *const u8;

    // name1: 5 u16 desde offset 1
    for k in 0..5usize {
        let w: u16 = unsafe {
            core::ptr::read_unaligned(base_ptr.add(1 + k * 2) as *const u16)
        };
        if pos < 256 { buf[pos] = w; pos += 1; }
    }
    // name2: 6 u16 desde offset 14
    for k in 0..6usize {
        let w: u16 = unsafe {
            core::ptr::read_unaligned(base_ptr.add(14 + k * 2) as *const u16)
        };
        if pos < 256 { buf[pos] = w; pos += 1; }
    }
    // name3: 2 u16 desde offset 28
    for k in 0..2usize {
        let w: u16 = unsafe {
            core::ptr::read_unaligned(base_ptr.add(28 + k * 2) as *const u16)
        };
        if pos < 256 { buf[pos] = w; pos += 1; }
    }

    if pos > *len { *len = pos.min(256); }
}

fn build_entry(raw: &DirEntry83, lfn: &[u16; 256], lfn_len: usize, dir_sector: u64, dir_offset: usize) -> DirEntryInfo {
    let lfn_len = lfn_len.min(256);
    let mut name = [0u8; 256];
    let name_len;
    if lfn_len > 0 {
        let mut nl = 0;
        for i in 0..lfn_len {
            let w = lfn[i];
            if w == 0 { break; }
            if nl < 255 { name[nl] = if w < 0x80 { w as u8 } else { b'?' }; nl += 1; }
        }
        name_len = nl;
    } else {
        let mut nl = 0;
        for &b in raw.name.iter() { if b == b' ' { break; } if nl < 255 { name[nl] = b; nl += 1; } }
        if raw.ext[0] != b' ' {
            if nl < 255 { name[nl] = b'.'; nl += 1; }
            for &b in raw.ext.iter() { if b == b' ' { break; } if nl < 255 { name[nl] = b; nl += 1; } }
        }
        name_len = nl;
    }
    DirEntryInfo {
        name, name_len,
        is_dir:     raw.is_dir(),
        size:       raw.file_size(),
        cluster:    raw.cluster(),
        dir_sector,
        dir_offset,
        mtime:      raw.mtime(),
    }
}

fn names_eq(a: &str, b: &str) -> bool {
    a.len() == b.len() &&
    a.bytes().zip(b.bytes()).all(|(x,y)| x.to_ascii_lowercase() == y.to_ascii_lowercase())
}

fn make_83(name: &str) -> ([u8; 8], [u8; 3]) {
    let mut n8 = [b' '; 8]; let mut e3 = [b' '; 3];
    let dot = name.rfind('.');
    let (base, ext) = if let Some(d) = dot { (&name[..d], &name[d+1..]) } else { (name, "") };
    for (i, b) in base.bytes().take(8).enumerate() { n8[i] = b.to_ascii_uppercase(); }
    for (i, b) in ext.bytes().take(3).enumerate()  { e3[i] = b.to_ascii_uppercase(); }
    (n8, e3)
}

// ── ClusterBuf ────────────────────────────────────────────────────────────────

const MAX_BPC: usize = 512 * 128; // 64 KiB

struct ClusterBuf {
    data: Box<[u8]>,
    len:  usize,
}

impl ClusterBuf {
    fn new(len: usize) -> Self {
        let actual = len.min(MAX_BPC);
        ClusterBuf {
            data: vec![0u8; actual].into_boxed_slice(),
            len: actual,
        }
    }
}
/// [T-001] Resolución de ruta FAT (antes en `elf.rs`): sólo la usa el adaptador
/// de solo lectura de /boot.
pub fn resolve_path<'p>(
    vol: &mut Fat32Volume,
    root_cluster: u32,
    path: &'p str,
) -> Result<(u32, &'p str), &'static str> {
    let path = path.trim_start_matches('/');
    if !path.contains('/') {
        return Ok((root_cluster, path));
    }

    let mut cluster = root_cluster;
    let mut remaining = path;

    loop {
        let slash = match remaining.find('/') {
            Some(i) => i,
            None => return Ok((cluster, remaining)),
        };

        let component = &remaining[..slash];
        if component.is_empty() || component == "." {
            remaining = &remaining[slash + 1..];
            continue;
        }

        let entry = vol.find_entry(cluster, component).map_err(|_| "path component not found")?;
        if !entry.is_dir {
            return Err("not a directory");
        }
        cluster = entry.cluster;
        remaining = &remaining[slash + 1..];
    }
}
