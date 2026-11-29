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
        let (y, m, dia) = (1980 + (d >> 9) as i64, ((d >> 5) & 0xF) as i64, (d & 0x1F) as i64);
        if d == 0 || !(1..=12).contains(&m) || dia == 0 { return 0; }
        let (h, mi, se) = ((t >> 11) as i64, ((t >> 5) & 0x3F) as i64, ((t & 0x1F) * 2) as i64);
        let e = crate::time::rtc::days_from_civil(y, m, dia) * 86400 + h * 3600 + mi * 60 + se;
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

impl<'a> Fat32Volume<'a> {
    pub fn mount(drive: &'a mut dyn BlockDevice) -> FatResult<Self> {
        let mut mbr = [0u8; 512];
        drive.read_sectors(0, 1, &mut mbr).map_err(FatError::Ata)?;
        let part_lba = Self::find_fat32_partition(&mbr, drive)?;

        let mut vbr = [0u8; 512];
        drive.read_sectors(part_lba, 1, &mut vbr).map_err(FatError::Ata)?;

        if vbr[510] != 0x55 || vbr[511] != 0xAA { return Err(FatError::NotFat32); }

        let bytes_per_sec = u16::from_le_bytes([vbr[11], vbr[12]]);
        if bytes_per_sec != 512 { return Err(FatError::NotFat32); }
        let sec_per_clus  = vbr[13] as u32;
        let reserved_secs = u16::from_le_bytes([vbr[14], vbr[15]]) as u32;
        let num_fats      = vbr[16] as u32;
        let fat_size      = u32::from_le_bytes([vbr[36], vbr[37], vbr[38], vbr[39]]);
        let root_clus     = u32::from_le_bytes([vbr[44], vbr[45], vbr[46], vbr[47]]);
        let fs_type       = &vbr[82..90];

        if fs_type != b"FAT32   " { return Err(FatError::NotFat32); }

        let data_start = part_lba
            + reserved_secs as u64
            + num_fats as u64 * fat_size as u64;

        let total32 = u32::from_le_bytes([vbr[32], vbr[33], vbr[34], vbr[35]]);
        let clus_count = total32
            .saturating_sub(reserved_secs + num_fats * fat_size)
            / sec_per_clus.max(1);

        Ok(Fat32Volume {
            drive, part_lba, bytes_per_sec, sec_per_clus,
            reserved_secs, num_fats, fat_size, root_clus,
            data_start, clus_count,
            next_free_clus: 2,
        })
    }

    fn find_fat32_partition(mbr: &[u8; 512], drive: &mut dyn BlockDevice) -> FatResult<u64> {
        if gpt::is_gpt_disk(mbr) {
            crate::drivers::serial::log("FS", "GPT detectado — buscando particion FAT32 en tabla GPT");
            if let Some(lba) = gpt::find_fat32_partition_gpt(drive) {
                crate::drivers::serial::log("FS", "Particion FAT32 encontrada via GPT");
                return Ok(lba);
            }
            crate::drivers::serial::log("FS", "GPT sin particion FAT32 — intentando MBR legacy");
        }
        for i in 0..4usize {
            let off   = 0x1BE + i * 16;
            let ptype = mbr[off + 4];
            // 0xEF: partición de sistema EFI (la FAT de arranque de portix.img
            // desde 2.1.0, para que el mismo disco arranque también en UEFI).
            if ptype == 0x0B || ptype == 0x0C || ptype == 0x0E || ptype == 0xEF {
                let lba = u32::from_le_bytes([mbr[off+8], mbr[off+9], mbr[off+10], mbr[off+11]]) as u64;
                if lba > 0 { return Ok(lba); }
            }
        }
        if &mbr[82..90] == b"FAT32   " { return Ok(0); }
        Err(FatError::NotFat32)
    }

    // ── FAT I/O ───────────────────────────────────────────────────────────────

    fn fat_lba(&self, cluster: u32) -> u64 {
        self.part_lba + self.reserved_secs as u64
            + (cluster as u64 * 4) / self.bytes_per_sec as u64
    }
    fn fat_offset(&self, cluster: u32) -> usize {
        ((cluster as u64 * 4) % self.bytes_per_sec as u64) as usize
    }
    fn cluster_lba(&self, cluster: u32) -> u64 {
        self.data_start + (cluster as u64 - 2) * self.sec_per_clus as u64
    }
    fn bpc(&self) -> usize { self.bytes_per_sec as usize * self.sec_per_clus as usize }
    fn is_eoc(&self, c: u32) -> bool { c >= FAT_EOC }

    fn read_fat(&mut self, cluster: u32) -> FatResult<u32> {
        let lba = self.fat_lba(cluster);
        let off = self.fat_offset(cluster);
        let mut sec = [0u8; 512];
        self.drive.read_sectors(lba, 1, &mut sec)?;
        Ok(u32::from_le_bytes([sec[off], sec[off+1], sec[off+2], sec[off+3]]) & 0x0FFF_FFFF)
    }

    fn write_fat(&mut self, cluster: u32, value: u32) -> FatResult<()> {
        let lba = self.fat_lba(cluster);
        let off = self.fat_offset(cluster);
        let mut sec = [0u8; 512];
        self.drive.read_sectors(lba, 1, &mut sec)?;
        let old = u32::from_le_bytes([sec[off], sec[off+1], sec[off+2], sec[off+3]]);
        let new = (old & 0xF000_0000) | (value & 0x0FFF_FFFF);
        sec[off..off+4].copy_from_slice(&new.to_le_bytes());
        self.drive.write_sectors(lba, 1, &sec)?;
        for f in 1..self.num_fats {
            let lba2 = lba + f as u64 * self.fat_size as u64;
            self.drive.write_sectors(lba2, 1, &sec)?;
        }
        Ok(())
    }

    fn alloc_cluster(&mut self) -> FatResult<u32> {
        let max = self.clus_count.saturating_add(2);
        let start = if self.next_free_clus >= 2 && self.next_free_clus < max { self.next_free_clus } else { 2 };
        let start_sec = start / 128;
        let num_fat_secs = (max + 127) / 128;
        let mut sec = [0u8; 512];

        for pass in 0..2 {
            let (begin_s, end_s) = if pass == 0 { (start_sec, num_fat_secs) } else { (0, start_sec) };
            for s in begin_s..end_s {
                let lba = self.part_lba + self.reserved_secs as u64 + s as u64;
                if self.drive.read_sectors(lba, 1, &mut sec).is_err() { continue; }
                let base_clus = s * 128;
                for i in 0..128 {
                    let clus = base_clus + i;
                    if clus < 2 || clus >= max { continue; }
                    if pass == 0 && clus < start { continue; }
                    let off = (i as usize) * 4;
                    let val = u32::from_le_bytes([sec[off], sec[off+1], sec[off+2], sec[off+3]]) & 0x0FFF_FFFF;
                    if val == FAT_FREE {
                        let old_val = u32::from_le_bytes([sec[off], sec[off+1], sec[off+2], sec[off+3]]);
                        let new_val = (old_val & 0xF000_0000) | 0x0FFF_FFFF;
                        sec[off..off+4].copy_from_slice(&new_val.to_le_bytes());
                        self.drive.write_sectors(lba, 1, &sec)?;
                        for f in 1..self.num_fats {
                            let lba2 = lba + f as u64 * self.fat_size as u64;
                            self.drive.write_sectors(lba2, 1, &sec)?;
                        }
                        self.next_free_clus = clus + 1;
                        return Ok(clus);
                    }
                }
            }
        }
        Err(FatError::NoSpace)
    }

    fn free_chain(&mut self, start: u32) -> FatResult<()> {
        let mut cur = start;
        let mut iter = 0u32;
        while !self.is_eoc(cur) && cur >= 2 {
            if iter >= self.clus_count + 2 { return Err(FatError::Corrupt); }
            let next = self.read_fat(cur)?;
            self.write_fat(cur, FAT_FREE)?;
            cur = next;
            iter += 1;
        }
        Ok(())
    }

    fn read_cluster(&mut self, cluster: u32, buf: &mut ClusterBuf) -> FatResult<()> {
        self.drive.read_sectors(self.cluster_lba(cluster), self.sec_per_clus as usize, &mut buf.data[..buf.len])?;
        Ok(())
    }

    fn write_cluster(&mut self, cluster: u32, buf: &ClusterBuf) -> FatResult<()> {
        self.drive.write_sectors(self.cluster_lba(cluster), self.sec_per_clus as usize, &buf.data[..buf.len])?;
        Ok(())
    }

    // ── API pública ────────────────────────────────────────────────────────────

    pub fn root_cluster(&self) -> u32 { self.root_clus }

    /// (clústeres libres, clústeres de datos, bytes por clúster), contando las
    /// entradas a cero de la primera FAT (para statvfs/`df`). No se fía del
    /// FSInfo, que puede estar desfasado.
    pub fn espacio(&mut self) -> FatResult<(u64, u64, u32)> {
        let total = self.clus_count as u64;
        let mut libres = 0u64;
        let por_sector = (self.bytes_per_sec as u64) / 4;
        let mut buf = [0u8; 4096];
        let sectores_buf = (buf.len() / self.bytes_per_sec as usize) as u64;
        let mut cluster = 0u64; // índice de entrada FAT
        let ultimo = total + 2; // entradas 2..total+2 describen datos
        let mut lba = self.part_lba + self.reserved_secs as u64;
        while cluster < ultimo {
            let n = sectores_buf.min((ultimo - cluster + por_sector - 1) / por_sector).max(1);
            self.drive.read_sectors(lba, n as usize, &mut buf[..(n as usize) * self.bytes_per_sec as usize])
                .map_err(FatError::Ata)?;
            for i in 0..(n * por_sector) as usize {
                let c = cluster + i as u64;
                if c < 2 || c >= ultimo { continue; }
                let v = u32::from_le_bytes([buf[i * 4], buf[i * 4 + 1], buf[i * 4 + 2], buf[i * 4 + 3]]) & 0x0FFF_FFFF;
                if v == 0 { libres += 1; }
            }
            cluster += n * por_sector;
            lba += n;
        }
        Ok((libres, total, self.sec_per_clus * self.bytes_per_sec as u32))
    }

    pub fn list_dir<F>(&mut self, dir_cluster: u32, mut cb: F) -> FatResult<()>
    where F: FnMut(&DirEntryInfo)
    {
        let mut clus = dir_cluster;
        let bpc = self.bpc();
        let mut lfn_buf = [0u16; 256];
        let mut lfn_len = 0usize;

        while !self.is_eoc(clus) && clus >= 2 {
            let mut buf = ClusterBuf::new(bpc);
            self.read_cluster(clus, &mut buf)?;
            let entries = bpc / DIR_ENTRY_SIZE;

            for i in 0..entries {
                let off = i * DIR_ENTRY_SIZE;
                let raw: DirEntry83 = unsafe {
                    core::ptr::read_unaligned(buf.data[off..].as_ptr() as *const DirEntry83)
                };
                if raw.is_end() { return Ok(()); }
                if raw.name[0] == 0xE5 { lfn_len = 0; continue; }
                if raw.is_lfn() {
                    let lfn: LfnEntry = unsafe {
                        core::ptr::read_unaligned(buf.data[off..].as_ptr() as *const LfnEntry)
                    };
                    accumulate_lfn(&lfn, &mut lfn_buf, &mut lfn_len);
                    continue;
                }
                if raw.attr & 0x08 != 0 { lfn_len = 0; continue; }

                let entry_lba = self.cluster_lba(clus) + (off / 512) as u64;
                let entry_off = off % 512;
                let info = build_entry(&raw, &lfn_buf, lfn_len, entry_lba, entry_off);
                cb(&info);
                lfn_len = 0;
            }
            clus = self.read_fat(clus)?;
        }
        Ok(())
    }

    pub fn find_entry(&mut self, dir_cluster: u32, name: &str) -> FatResult<DirEntryInfo> {
        let mut found: Option<DirEntryInfo> = None;
        let (n8, e3) = make_83(name);
        let mut short_buf = [0u8; 13];
        let mut slen = 0;
        for &b in n8.iter() {
            if b == b' ' { break; }
            short_buf[slen] = b;
            slen += 1;
        }
        if e3[0] != b' ' {
            short_buf[slen] = b'.';
            slen += 1;
            for &b in e3.iter() {
                if b == b' ' { break; }
                short_buf[slen] = b;
                slen += 1;
            }
        }
        let short_name = core::str::from_utf8(&short_buf[..slen]).unwrap_or("");

        self.list_dir(dir_cluster, |e| {
            if found.is_none() {
                if names_eq(e.name_str(), name) || (!short_name.is_empty() && names_eq(e.name_str(), short_name)) {
                    found = Some(e.clone());
                }
            }
        })?;
        found.ok_or(FatError::NotFound)
    }

    pub fn read_file(&mut self, entry: &DirEntryInfo, buf: &mut [u8]) -> FatResult<usize> {
        if entry.is_dir { return Err(FatError::IsDir); }
        let to_read = buf.len().min(entry.size as usize);
        let bpc = self.bpc();
        let mut clus = entry.cluster;
        let mut done = 0usize;
        while done < to_read && !self.is_eoc(clus) && clus >= 2 {
            let mut cb = ClusterBuf::new(bpc);
            self.read_cluster(clus, &mut cb)?;
            let chunk = (to_read - done).min(bpc);
            buf[done..done + chunk].copy_from_slice(&cb.data[..chunk]);
            done += chunk;
            clus = self.read_fat(clus)?;
        }
        Ok(done)
    }

    pub fn read_file_at(&mut self, entry: &DirEntryInfo, offset: usize, buf: &mut [u8]) -> FatResult<usize> {
        if entry.is_dir { return Err(FatError::IsDir); }
        if offset >= entry.size as usize { return Ok(0); }
        let to_read = buf.len().min((entry.size as usize).saturating_sub(offset));
        if to_read == 0 { return Ok(0); }
        // [2.1.1] Un sector de FAT por cada 128 clústeres (antes uno por clúster
        // en cada llamada) y lecturas agrupadas por tramos contiguos.
        let cadena = self.cadena(entry.cluster)?;
        self.leer_cadena(&cadena, offset, &mut buf[..to_read])
    }

    /// [2.1.1] Cadena completa de clústeres a partir de `primero`. Cada sector
    /// de la FAT se lee una sola vez mientras la cadena siga dentro de él
    /// (128 entradas por sector), en lugar de un sector por clúster.
    pub fn cadena(&mut self, primero: u32) -> FatResult<alloc::vec::Vec<u32>> {
        let mut v = alloc::vec::Vec::new();
        let mut clus = primero;
        let mut sec = [0u8; 512];
        let mut sec_lba = u64::MAX;
        while clus >= 2 && !self.is_eoc(clus) {
            if v.len() as u64 > self.clus_count as u64 + 2 { return Err(FatError::Corrupt); }
            v.push(clus);
            let lba = self.fat_lba(clus);
            if lba != sec_lba {
                self.drive.read_sectors(lba, 1, &mut sec)?;
                sec_lba = lba;
            }
            let off = self.fat_offset(clus);
            clus = u32::from_le_bytes([sec[off], sec[off + 1], sec[off + 2], sec[off + 3]]) & 0x0FFF_FFFF;
        }
        Ok(v)
    }

    /// [2.1.1] Lee desde `offset` con la cadena ya conocida. Los sectores
    /// completos van directos a `buf` y los clústeres contiguos se piden en una
    /// sola orden; sólo los bordes no alineados pasan por un sector temporal.
    /// `buf` ya viene recortado al tamaño del fichero.
    pub fn leer_cadena(&mut self, cadena: &[u32], offset: usize, buf: &mut [u8]) -> FatResult<usize> {
        const MAX_SECTORES: usize = 256; // 128 KiB por orden
        let bps = self.bytes_per_sec as usize;
        let spc = self.sec_per_clus as usize;
        let bpc = bps * spc;
        let mut done = 0usize;
        while done < buf.len() {
            let pos = offset + done;
            let idx = pos / bpc;
            if idx >= cadena.len() { break; }
            let dentro = pos % bpc;
            let mut tramo = 1usize; // clústeres contiguos desde idx
            while idx + tramo < cadena.len()
                && cadena[idx + tramo] == cadena[idx] + tramo as u32
                && tramo * spc < MAX_SECTORES + spc
            {
                tramo += 1;
            }
            let lba = self.cluster_lba(cadena[idx]) + (dentro / bps) as u64;
            let quedan_tramo = tramo * spc - dentro / bps; // sectores hasta el fin del tramo
            let resto = buf.len() - done;
            if dentro % bps == 0 && resto >= bps {
                let n = (resto / bps).min(quedan_tramo).min(MAX_SECTORES);
                self.drive.read_sectors(lba, n, &mut buf[done..done + n * bps])?;
                done += n * bps;
            } else {
                let mut sec = [0u8; 512];
                self.drive.read_sectors(lba, 1, &mut sec[..bps.min(512)])?;
                let ini = dentro % bps;
                let n = (bps - ini).min(resto);
                buf[done..done + n].copy_from_slice(&sec[ini..ini + n]);
                done += n;
            }
        }
        Ok(done)
    }

    pub fn write_file(&mut self, entry: &mut DirEntryInfo, data: &[u8]) -> FatResult<()> {
        if entry.is_dir { return Err(FatError::IsDir); }
        let bpc = self.bpc();
        let old_chain = if entry.cluster != 0 { Some(entry.cluster) } else { None };
        let first = self.alloc_cluster()?;
        if let Some(old) = old_chain { self.free_chain(old)?; }
        entry.cluster = first;
        self.update_cluster_field(entry, first)?;

        let mut written = 0usize;
        let mut prev = first;
        while written < data.len() {
            let end = (written + bpc).min(data.len());
            let mut cb = ClusterBuf::new(bpc);
            let chunk = end - written;
            cb.data[..chunk].copy_from_slice(&data[written..end]);
            self.write_cluster(prev, &cb)?;
            written = end;
            if written < data.len() {
                let next = self.alloc_cluster()?;
                self.write_fat(prev, next)?;
                prev = next;
            }
        }
        entry.size = data.len() as u32;
        self.update_size_field(entry, data.len() as u32)?;
        Ok(())
    }

    pub fn create_file(&mut self, dir_cluster: u32, name: &str) -> FatResult<DirEntryInfo> {
        self.create_entry(dir_cluster, name, false)
    }

    pub fn create_dir(&mut self, dir_cluster: u32, name: &str) -> FatResult<DirEntryInfo> {
        self.create_entry(dir_cluster, name, true)
    }

    fn create_entry(&mut self, dir_cluster: u32, name: &str, is_dir: bool) -> FatResult<DirEntryInfo> {
        if name.len() > 255 { return Err(FatError::NameTooLong); }
        let clus = if is_dir {
            let c = self.alloc_cluster()?;
            let cb = ClusterBuf::new(self.bpc());
            self.write_cluster(c, &cb)?;
            c
        } else { 0u32 };

        let (name83, ext83) = make_83(name);
        let attr = if is_dir { ATTR_DIR } else { ATTR_ARCH };
        let raw = DirEntry83 {
            name: name83, ext: ext83, attr,
            clus_hi: (clus >> 16) as u16,
            clus_lo: clus as u16,
            ..DirEntry83::default()
        };
        let (dir_sector, dir_offset) = self.write_dir_entry(dir_cluster, &raw)?;
        let mut nb = [0u8; 256];
        let nl = name.len().min(255);
        nb[..nl].copy_from_slice(name.as_bytes());
        Ok(DirEntryInfo { name: nb, name_len: nl, is_dir, size: 0, cluster: clus, dir_sector, dir_offset, mtime: 0 })
    }

    pub fn delete_entry(&mut self, entry: &DirEntryInfo) -> FatResult<()> {
        if entry.cluster != 0 { self.free_chain(entry.cluster)?; }
        let mut sec = [0u8; 512];
        self.drive.read_sectors(entry.dir_sector, 1, &mut sec)?;
        sec[entry.dir_offset] = 0xE5;
        self.drive.write_sectors(entry.dir_sector, 1, &sec)?;
        Ok(())
    }

    pub fn rename_entry(&mut self, entry: &DirEntryInfo, new_name: &str) -> FatResult<()> {
        let (name8, ext3) = make_83(new_name);
        let mut sec = [0u8; 512];
        self.drive.read_sectors(entry.dir_sector, 1, &mut sec)?;
        let off = entry.dir_offset;
        sec[off..off + 8].copy_from_slice(&name8);
        sec[off + 8..off + 11].copy_from_slice(&ext3);
        self.drive.write_sectors(entry.dir_sector, 1, &sec)?;
        Ok(())
    }

    fn write_dir_entry(&mut self, dir_cluster: u32, entry: &DirEntry83) -> FatResult<(u64, usize)> {
        let bpc = self.bpc();
        let mut clus = dir_cluster;
        let mut iter = 0u32;
        while !self.is_eoc(clus) && clus >= 2 {
            if iter >= self.clus_count + 2 { return Err(FatError::Corrupt); }
            iter += 1;
            let mut buf = ClusterBuf::new(bpc);
            self.read_cluster(clus, &mut buf)?;
            for i in 0..bpc / DIR_ENTRY_SIZE {
                let off = i * DIR_ENTRY_SIZE;
                if buf.data[off] == 0x00 || buf.data[off] == 0xE5 {
                    let raw = entry as *const DirEntry83 as *const u8;
                    let bytes = unsafe { core::slice::from_raw_parts(raw, DIR_ENTRY_SIZE) };
                    buf.data[off..off + DIR_ENTRY_SIZE].copy_from_slice(bytes);
                    self.write_cluster(clus, &buf)?;
                    let sector = self.cluster_lba(clus) + (off / 512) as u64;
                    return Ok((sector, off % 512));
                }
            }
            let next = self.read_fat(clus)?;
            if self.is_eoc(next) {
                let nc = self.alloc_cluster()?;
                self.write_fat(clus, nc)?;
                let cb = ClusterBuf::new(bpc);
                self.write_cluster(nc, &cb)?;
                clus = nc;
            } else {
                clus = next;
            }
        }
        Err(FatError::NoSpace)
    }

    fn update_cluster_field(&mut self, entry: &DirEntryInfo, cluster: u32) -> FatResult<()> {
        let mut sec = [0u8; 512];
        self.drive.read_sectors(entry.dir_sector, 1, &mut sec)?;
        let off = entry.dir_offset;
        let hi = (cluster >> 16) as u16;
        let lo = cluster as u16;
        sec[off + 20..off + 22].copy_from_slice(&hi.to_le_bytes());
        sec[off + 26..off + 28].copy_from_slice(&lo.to_le_bytes());
        self.drive.write_sectors(entry.dir_sector, 1, &sec)?;
        Ok(())
    }

    fn update_size_field(&mut self, entry: &DirEntryInfo, size: u32) -> FatResult<()> {
        let mut sec = [0u8; 512];
        self.drive.read_sectors(entry.dir_sector, 1, &mut sec)?;
        let off = entry.dir_offset;
        sec[off + 28..off + 32].copy_from_slice(&size.to_le_bytes());
        self.drive.write_sectors(entry.dir_sector, 1, &sec)?;
        Ok(())
    }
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
