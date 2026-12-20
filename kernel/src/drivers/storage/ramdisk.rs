// kernel/src/drivers/storage/ramdisk.rs — Raíz ext2 en RAM para el arranque desde ISO
//
// Al arrancar desde CD (portix.iso, BIOS o UEFI) no hay disco con la raíz
// ext2: el núcleo arrancaba sin /bin/init, sin bash ni nano. El núcleo tampoco
// puede leer el CD por su cuenta en todos los entornos (AHCI no implementa
// ATAPI, y VirtualBox suele poner el lector en SATA). Por eso el CARGADOR, que
// ya lee el núcleo del medio con el firmware (INT 13h en BIOS, Block I/O en
// UEFI), deja también en RAM un blob con la raíz ext2 y lo declara en
// `PortixBootInfo` como módulo `MODULE_ROOTFS`.
//
// Formato del blob (lo genera `scripts/build.py`, `_empaquetar_raiz_ram`):
//
//   0x0000  b"PXRDISK1"           firma
//   0x0008  u32 versión (1)
//   0x000C  u32 tamaño de bloque  (4096)
//   0x0010  u64 bloques lógicos   (tamaño del sistema de ficheros / 4096)
//   0x0018  u64 bloques presentes (n)
//   0x0020  u64 tamaño total del blob en bytes
//   0x0028  u32 desplazamiento de los datos (múltiplo de 4096)
//   0x002C  u32 suma de comprobación (suma u32 del índice)
//   0x1000  u32[n]  índice: número de bloque lógico, ordenado y sin repetir
//   datos   n × 4096 bytes, en el orden del índice
//
// Sólo se guardan los bloques que no son todo ceros (la raíz de 2 GiB ocupa
// unos 40 MiB), así que el disco lógico es grande y el blob pequeño. Los
// bloques ausentes se leen como ceros; la primera escritura en uno de ellos le
// asigna un marco físico propio (`mem::frame_alloc`). La raíz es escribible durante
// la sesión y se pierde al apagar, como en cualquier sistema «live», salvo que
// haya un disco de persistencia (`persistence.rs`): entonces cada bloque
// escrito se guarda también allí y se recupera en el siguiente arranque.
//
// [T-239] Versión 2 (la que genera el build; formato completo en
// `scripts/rootfs_pack.py`): la cabecera, el índice y la suma son los de la 1,
// pero los bloques presentes van en trozos de 64 comprimidos con zstd (~40 →
// ~12 MiB) y una tabla de trozos con sus CRC-32. Al registrar el disco se
// comprueba la CRC de todos los frames (un CD dañado rechaza la raíz con un
// motivo); cada trozo se descomprime (`zstd.rs`) la primera vez que se lee uno
// de sus bloques, a marcos propios, así que la RAM y el tiempo de arranque sólo
// pagan lo que se usa. La versión 1 se sigue aceptando.

extern crate alloc;

use alloc::collections::BTreeMap;
use alloc::vec::Vec;
use crate::drivers::serial;
use crate::drivers::storage::crc32::crc32;
use crate::drivers::storage::zstd::ZstdDecoder;
use crate::drivers::storage::ata::{AtaError, DriveId, DriveInfo, DriveType};
use crate::drivers::storage::traits::BlockDevice;
use crate::mem::paging;

pub const SIGNATURE: &[u8; 8] = b"PXRDISK1";

/// Motivo por el que se rechazó la raíz en RAM que entregó el cargador (para
/// que la terminal se lo explique al usuario, no sólo el log serie).
static REJECTION: crate::arch::spinlock::Spinlock<Option<&'static str>> = crate::arch::spinlock::Spinlock::new(None);

pub fn rejection_reason() -> Option<&'static str> { *REJECTION.lock() }

/// El ramdisk registrado (el registro nunca libera sus dispositivos).
static INSTANCE: core::sync::atomic::AtomicPtr<RamDisk> = core::sync::atomic::AtomicPtr::new(core::ptr::null_mut());

/// Bloques lógicos que tienen contenido en la raíz en RAM (los del blob más
/// los escritos en esta sesión), en orden.
pub fn blocks_with_data() -> alloc::vec::Vec<u32> {
    let p = INSTANCE.load(core::sync::atomic::Ordering::Acquire);
    if p.is_null() { return alloc::vec::Vec::new(); }
    let rd = unsafe { &*p };
    let _io = crate::drivers::storage::traits::IO_LOCK.lock();
    let mut v: alloc::vec::Vec<u32> = (0..rd.cab.present_count)
        .map(|i| read_u32(rd.cab.phys, BLOCK_SIZE + i * 4))
        .collect();
    v.extend(rd.added.keys().copied());
    v.sort_unstable();
    v.dedup();
    v
}
pub const BLOCK_SIZE: usize = 4096;
const SECTOR: usize = 512;
const SECTORS_PER_BLOCK: usize = BLOCK_SIZE / SECTOR;

/// Cabecera validada de un blob de raíz en RAM.
#[derive(Clone, Copy)]
pub struct Header {
    pub phys: usize,
    pub logical_blocks: u64,
    pub present_count: usize,
    pub total: usize,
    pub data: usize,
    /// Suma del índice: junto con `present_count` y `logical_blocks` identifica
    /// la raíz exacta (la persistencia no se aplica sobre otra versión).
    pub checksum: u32,
    /// [T-239] Bloques presentes por trozo comprimido; 0 en la versión 1 (sin comprimir).
    pub blocks_per_chunk: usize,
    pub chunk_count: usize,
    /// Desplazamiento de la tabla de trozos en el blob.
    pub chunk_table: usize,
}

/// [T-239] Un trozo pasa de 1 MiB descomprimido: el build usa 256 KiB.
const MAX_BLOCKS_PER_CHUNK: usize = 256;
const CHUNK_ENTRY_SIZE: usize = 16;

/// Entrada de la tabla de trozos de la versión 2.
#[derive(Clone, Copy)]
struct ChunkEntry {
    offset: usize,
    size: usize,
    frame_crc: u32,
    raw_crc: u32,
}

fn chunk_entry(header: &Header, chunk: usize) -> ChunkEntry {
    let at = header.chunk_table + chunk * CHUNK_ENTRY_SIZE;
    ChunkEntry {
        offset: read_u32(header.phys, at) as usize,
        size: read_u32(header.phys, at + 4) as usize,
        frame_crc: read_u32(header.phys, at + 8),
        raw_crc: read_u32(header.phys, at + 12),
    }
}

/// Bytes `[offset, offset + len)` del blob. `validate` ya comprobó que el blob
/// entero está en RAM y dentro del mapa físico directo, y nadie escribe en él.
fn blob_bytes(physical: usize, offset: usize, len: usize) -> &'static [u8] {
    // SAFETY: los llamadores sólo piden tramos que `validate` acotó dentro del blob, que está en RAM,
    // en el mapa físico directo y no se escribe ni se libera mientras el núcleo vive.
    unsafe { core::slice::from_raw_parts(paging::phys_to_virt(physical + offset) as *const u8, len) }
}

fn read_u32(fis: usize, off: usize) -> u32 {
    unsafe { core::ptr::read_unaligned(paging::phys_to_virt(fis + off) as *const u32) }
}
fn read_u64(fis: usize, off: usize) -> u64 {
    unsafe { core::ptr::read_unaligned(paging::phys_to_virt(fis + off) as *const u64) }
}

/// `true` si el mapa de memoria del firmware cubre `[ini, fin)` con memoria
/// (no MMIO ni framebuffer). En una VM con poca RAM el blob caería más allá
/// del final de la memoria: stage2 escribe ahí sin error, pero lo que se lee
/// después es basura y no debe montarse como raíz.
fn covered_by_ram(ini: usize, end: usize) -> bool {
    let Some(info) = crate::bootinfo::get() else { return false };
    let regions = crate::bootinfo::memory_regions(info);
    let mut pos = ini;
    while pos < end {
        let next = regions.iter()
            .filter(|r| r.kind != crate::bootinfo::MEM_MMIO && r.kind != crate::bootinfo::MEM_FRAMEBUFFER
                && r.kind != crate::bootinfo::MEM_BAD_MEMORY)
            .filter(|r| (r.base as usize) <= pos && pos < (r.base as usize).saturating_add(r.length as usize))
            .map(|r| (r.base as usize).saturating_add(r.length as usize))
            .max();
        match next {
            Some(f) => pos = f,
            None => return false,
        }
    }
    true
}

/// Valida el blob que el cargador dejó en `[fisica, fisica+longitud)`.
pub fn validate(phys: usize, length: usize) -> Result<Header, &'static str> {
    if phys == 0 || phys % BLOCK_SIZE != 0 { return Err("direccion no alineada"); }
    if length < 2 * BLOCK_SIZE { return Err("modulo demasiado corto"); }
    if !covered_by_ram(phys, phys + length) {
        return Err("fuera de la RAM (la VM necesita mas memoria)");
    }
    // Todo el blob debe quedar dentro del mapa físico directo del núcleo.
    match phys.checked_add(length) {
        Some(end) if end <= paging::DIRECT_PHYS_MAP_LEN => {}
        _ => return Err("fuera del mapa fisico directo (1 GiB)"),
    }
    let signature = unsafe { core::slice::from_raw_parts(paging::phys_to_virt(phys) as *const u8, 8) };
    if signature != SIGNATURE { return Err("firma PXRDISK1 ausente"); }
    let version = read_u32(phys, 8);
    if version != 1 && version != 2 { return Err("version desconocida"); }
    if read_u32(phys, 12) as usize != BLOCK_SIZE { return Err("tamano de bloque no soportado"); }
    let logical = read_u64(phys, 16);
    let present_count = read_u64(phys, 24) as usize;
    let total = read_u64(phys, 32) as usize;
    let data = read_u32(phys, 40) as usize;
    let checksum = read_u32(phys, 44);
    if logical == 0 || logical > (1u64 << 32) { return Err("bloques logicos invalidos"); }
    if present_count as u64 > logical { return Err("mas bloques presentes que logicos"); }
    if data % BLOCK_SIZE != 0 || data < BLOCK_SIZE + present_count * 4 { return Err("desplazamiento de datos invalido"); }
    let (blocks_per_chunk, chunk_count, chunk_table) = if version == 1 {
        if total != data + present_count * BLOCK_SIZE || total > length { return Err("tamano total incoherente"); }
        (0, 0, 0)
    } else {
        validate_chunk_layout(phys, present_count, total, data, length)?
    };
    let mut s: u32 = 0;
    let mut prev: Option<u32> = None;
    for i in 0..present_count {
        let b = read_u32(phys, BLOCK_SIZE + i * 4);
        if b as u64 >= logical { return Err("indice fuera del disco logico"); }
        if let Some(p) = prev { if b <= p { return Err("indice desordenado"); } }
        prev = Some(b);
        s = s.wrapping_add(b);
    }
    if s != checksum { return Err("suma del indice incorrecta"); }
    Ok(Header { phys, logical_blocks: logical, present_count, total, data, checksum, blocks_per_chunk, chunk_count, chunk_table })
}

/// [T-239] Campos y tabla de trozos de la versión 2: (bloques por trozo, trozos, tabla).
/// Los frames tienen que ir seguidos desde `datos` y acabar dentro del blob.
fn validate_chunk_layout(physical: usize, present: usize, total: usize, data: usize, len: usize)
    -> Result<(usize, usize, usize), &'static str> {
    if total % BLOCK_SIZE != 0 || total > len || data > total { return Err("tamano total incoherente"); }
    let blocks_per_chunk = read_u32(physical, 48) as usize;
    let chunk_count = read_u32(physical, 52) as usize;
    let chunk_table = read_u32(physical, 56) as usize;
    if blocks_per_chunk == 0 || blocks_per_chunk > MAX_BLOCKS_PER_CHUNK { return Err("tamano de trozo no soportado"); }
    if chunk_count != present.div_ceil(blocks_per_chunk) { return Err("numero de trozos incoherente"); }
    if chunk_table < BLOCK_SIZE + present * 4 || chunk_table + chunk_count * CHUNK_ENTRY_SIZE > data {
        return Err("tabla de trozos fuera de su sitio");
    }
    if crc32(blob_bytes(physical, BLOCK_SIZE, data - BLOCK_SIZE)) != read_u32(physical, 60) {
        return Err("CRC del indice y la tabla de trozos incorrecta");
    }
    let header = Header {
        phys: physical, logical_blocks: 0, present_count: present, total, data: data, checksum: 0,
        blocks_per_chunk, chunk_count, chunk_table,
    };
    let mut expected = data;
    for chunk in 0..chunk_count {
        let entry = chunk_entry(&header, chunk);
        if entry.offset != expected || entry.size == 0 || entry.size > total - entry.offset {
            return Err("tabla de trozos incoherente");
        }
        expected += entry.size;
    }
    Ok((blocks_per_chunk, chunk_count, chunk_table))
}

/// [T-239] Comprueba la CRC-32 de todos los frames comprimidos (al registrar el
/// disco: un medio dañado rechaza la raíz entera, no falla a mitad de sesión).
pub fn verify_chunks(header: &Header) -> Result<(), &'static str> {
    for chunk in 0..header.chunk_count {
        let entry = chunk_entry(header, chunk);
        if crc32(blob_bytes(header.phys, entry.offset, entry.size)) != entry.frame_crc {
            return Err("trozo comprimido danado (CRC del frame incorrecta)");
        }
    }
    Ok(())
}

/// [T-239] Descompresión perezosa de la versión 2.
struct ChunkCache {
    decoder: ZstdDecoder,
    /// Un trozo descomprimido antes de repartirlo en marcos.
    scratch: Vec<u8>,
    /// Marco físico con cada bloque presente ya descomprimido (0: todavía no).
    frames: Vec<usize>,
}

/// Descomprime el trozo `chunk` y deja cada uno de sus bloques en un marco propio.
/// Los bloques que ya tienen marco no se tocan (pueden estar escritos).
fn decompress_chunk(header: &Header, cache: &mut ChunkCache, chunk: usize) -> Result<(), &'static str> {
    let entry = chunk_entry(header, chunk);
    let first = chunk * header.blocks_per_chunk;
    let count = header.blocks_per_chunk.min(header.present_count - first);
    let raw_len = count * BLOCK_SIZE;
    if cache.scratch.len() < raw_len { cache.scratch.resize(raw_len, 0); }
    let raw = &mut cache.scratch[..raw_len];
    cache.decoder.decompress(blob_bytes(header.phys, entry.offset, entry.size), raw).map_err(|e| e.describe())?;
    if crc32(raw) != entry.raw_crc { return Err("CRC del trozo descomprimido incorrecta"); }
    for (at, block) in raw.chunks_exact(BLOCK_SIZE).enumerate() {
        let slot = &mut cache.frames[first + at];
        if *slot != 0 { continue; }
        let frame = crate::mem::frame_alloc::allocate_uncleared().ok_or("sin memoria para descomprimir la raiz")?;
        // SAFETY: `frame` es un marco de 4 KiB recién asignado, sólo nuestro, y `block` mide TAM_BLOQUE.
        unsafe { core::ptr::copy_nonoverlapping(block.as_ptr(), paging::phys_to_virt(frame) as *mut u8, BLOCK_SIZE); }
        *slot = frame;
    }
    Ok(())
}

pub struct RamDisk {
    cab: Header,
    /// Bloques escritos que no estaban en el blob: bloque lógico -> marco físico.
    added: BTreeMap<u32, usize>,
    info: DriveInfo,
    /// [T-239] Estado de la descompresión en la versión 2 (None en la 1).
    chunks: Option<ChunkCache>,
}

impl RamDisk {
    pub fn new(cab: Header) -> Self {
        let mut model = [b' '; 40];
        let name = b"PORTIX RAMDISK (raiz ext2 de la ISO)";
        model[..name.len()].copy_from_slice(name);
        let mut serial = [b' '; 20];
        serial[..6].copy_from_slice(b"PXRD-1");
        // Revisión de firmware de ATA: 8 caracteres. Sale de la versión para que no sea un sello que
        // haya que cambiar a mano; una preversión se recorta («2.2.0-al»), como en un disco real.
        let mut firmware = [b' '; 8];
        let v = crate::version::PORTIX_VERSION.as_bytes();
        let n = v.len().min(firmware.len());
        firmware[..n].copy_from_slice(&v[..n]);
        let total_sectors = cab.logical_blocks * SECTORS_PER_BLOCK as u64;
        let info = DriveInfo {
            id: DriveId::Primary0,
            kind: DriveType::RamDisk,
            total_sectors: total_sectors,
            capacity_mib: total_sectors * SECTOR as u64 / (1024 * 1024),
            lba48: true,
            model,
            firmware,
            serial,
            dma_mode: 0,
        };
        let chunks = (cab.blocks_per_chunk != 0).then(|| ChunkCache {
            decoder: ZstdDecoder::new(),
            scratch: Vec::new(),
            frames: alloc::vec![0; cab.present_count],
        });
        RamDisk { cab, added: BTreeMap::new(), info, chunks }
    }

    /// Posición del bloque en el índice del blob (búsqueda binaria).
    fn en_blob(&self, block: u32) -> Option<usize> {
        let (mut lo, mut hi) = (0usize, self.cab.present_count);
        while lo < hi {
            let mid = (lo + hi) / 2;
            let b = read_u32(self.cab.phys, BLOCK_SIZE + mid * 4);
            if b == block { return Some(mid); }
            if b < block { lo = mid + 1; } else { hi = mid; }
        }
        None
    }

    /// Dirección virtual del bloque, si existe (blob o escrito en esta sesión).
    /// [T-239] En la versión 2 descomprime su trozo si todavía no lo estaba.
    fn block_address(&mut self, block: u32) -> Result<Option<usize>, AtaError> {
        if let Some(&fis) = self.added.get(&block) {
            return Ok(Some(paging::phys_to_virt(fis)));
        }
        let Some(position) = self.en_blob(block) else { return Ok(None) };
        let header = self.cab;
        let Some(cache) = self.chunks.as_mut() else {
            return Ok(Some(paging::phys_to_virt(header.phys + header.data + position * BLOCK_SIZE)));
        };
        if cache.frames[position] == 0 {
            let chunk = position / header.blocks_per_chunk;
            if let Err(reason) = decompress_chunk(&header, cache, chunk) {
                serial::write_str("[RAMDISK] trozo ");
                serial::write_usize(chunk);
                serial::write_str(": ");
                serial::write_str(reason);
                serial::write_str("\n");
                return Err(AtaError::DriveFault);
            }
        }
        Ok(Some(paging::phys_to_virt(cache.frames[position])))
    }

    /// Como `block_address`, pero crea el bloque (a cero) si no existía.
    fn write_block_virt(&mut self, block: u32) -> Result<usize, AtaError> {
        if let Some(v) = self.block_address(block)? { return Ok(v); }
        let fis = crate::mem::frame_alloc::allocate().ok_or(AtaError::DriveFault)?;
        self.added.insert(block, fis);
        Ok(paging::phys_to_virt(fis))
    }

    fn check(&self, lba: u64, count: usize, buf_len: usize) -> Result<(), AtaError> {
        if buf_len < count * SECTOR { return Err(AtaError::BadBuffer); }
        match lba.checked_add(count as u64) {
            Some(end) if end <= self.info.total_sectors => Ok(()),
            _ => Err(AtaError::OutOfRange),
        }
    }

    pub fn new_blocks(&self) -> usize { self.added.len() }

    pub fn header(&self) -> &Header { &self.cab }

    /// Copia un bloque completo (lo usa la persistencia al arrancar).
    pub fn load_block(&mut self, block: u32, data: &[u8]) -> bool {
        if (block as u64) >= self.cab.logical_blocks || data.len() < BLOCK_SIZE { return false; }
        match self.write_block_virt(block) {
            Ok(v) => {
                unsafe { core::ptr::copy_nonoverlapping(data.as_ptr(), v as *mut u8, BLOCK_SIZE); }
                true
            }
            Err(_) => false,
        }
    }
}

impl BlockDevice for RamDisk {
    fn read_sectors(&mut self, lba: u64, count: usize, buf: &mut [u8]) -> Result<(), AtaError> {
        self.check(lba, count, buf.len())?;
        let _io = crate::drivers::storage::traits::IO_LOCK.lock();
        for s in 0..count {
            let sec = lba as usize + s;
            let block = (sec / SECTORS_PER_BLOCK) as u32;
            let off = (sec % SECTORS_PER_BLOCK) * SECTOR;
            let dst = &mut buf[s * SECTOR..(s + 1) * SECTOR];
            match self.block_address(block)? {
                Some(v) => unsafe {
                    core::ptr::copy_nonoverlapping((v + off) as *const u8, dst.as_mut_ptr(), SECTOR);
                },
                None => dst.fill(0),
            }
        }
        Ok(())
    }

    fn write_sectors(&mut self, lba: u64, count: usize, buf: &[u8]) -> Result<(), AtaError> {
        self.check(lba, count, buf.len())?;
        let mut touched: alloc::vec::Vec<u32> = alloc::vec::Vec::new();
        {
            let _io = crate::drivers::storage::traits::IO_LOCK.lock();
            for s in 0..count {
                let sec = lba as usize + s;
                let block = (sec / SECTORS_PER_BLOCK) as u32;
                let off = (sec % SECTORS_PER_BLOCK) * SECTOR;
                let src = &buf[s * SECTOR..(s + 1) * SECTOR];
                // Escribir ceros en un bloque ausente no necesita marco.
                if self.en_blob(block).is_none() && !self.added.contains_key(&block)
                    && src.iter().all(|&b| b == 0) { continue; }
                let v = self.write_block_virt(block)?;
                unsafe { core::ptr::copy_nonoverlapping(src.as_ptr(), (v + off) as *mut u8, SECTOR); }
                if touched.last() != Some(&block) { touched.push(block); }
            }
        }
        // Fuera de IO_BLOQUE: el disco de persistencia (ATA) lo vuelve a tomar.
        if crate::drivers::storage::persistence::is_active() {
            for b in touched {
                if let Ok(Some(v)) = self.block_address(b) {
                    let data = unsafe { core::slice::from_raw_parts(v as *const u8, BLOCK_SIZE) };
                    crate::drivers::storage::persistence::save_block(b, data);
                }
            }
        }
        Ok(())
    }

    fn flush_cache(&mut self) -> Result<(), AtaError> { Ok(()) }
    fn total_sectors(&self) -> u64 { self.info.total_sectors }
    fn device_info(&self) -> DriveInfo { self.info }
}

/// Módulo de raíz que entregó el cargador, si lo hay: (física, longitud).
pub fn root_module() -> Option<(usize, usize)> {
    let info = crate::bootinfo::get()?;
    crate::bootinfo::modules(info)
        .iter()
        .find(|m| m.kind == crate::bootinfo::MODULE_ROOTFS && m.length != 0)
        .map(|m| (m.base as usize, m.length as usize))
}

/// Valida el módulo de raíz y registra el ramdisk. Devuelve el id de dispositivo.
pub fn register_from_bootinfo() -> Option<usize> {
    let (fis, len) = root_module()?;
    serial::write_str("[RAMDISK] modulo de raiz del cargador en ");
    serial::write_hex(fis);
    serial::write_str(" (");
    serial::write_usize(len);
    serial::write_str(" bytes)\n");
    let cab = match validate(fis, len) {
        Ok(c) => c,
        Err(m) => {
            serial::write_str("[RAMDISK] blob rechazado: ");
            serial::write_str(m);
            serial::write_str("\n");
            *REJECTION.lock() = Some(m);
            return None;
        }
    };
    if let Err(m) = verify_chunks(&cab) {
        serial::write_str("[RAMDISK] blob rechazado: ");
        serial::write_str(m);
        serial::write_str("\n");
        *REJECTION.lock() = Some(m);
        return None;
    }
    serial::write_str("[RAMDISK] PXRDISK1 valido: ");
    serial::write_usize((cab.logical_blocks as usize) * BLOCK_SIZE / (1024 * 1024));
    serial::write_str(" MiB logicos, ");
    serial::write_usize(cab.present_count);
    serial::write_str(" bloques presentes (");
    serial::write_usize(cab.total / (1024 * 1024));
    serial::write_str(" MiB en RAM");
    if cab.blocks_per_chunk != 0 {
        serial::write_str(", v2: ");
        serial::write_usize(cab.chunk_count);
        serial::write_str(" trozos zstd con CRC correcta, se descomprimen al leerlos");
    }
    serial::write_str(")\n");
    let mut rd = RamDisk::new(cab);
    // Disco de persistencia de esta raíz, si lo hay: sus bloques encima del blob.
    crate::drivers::storage::persistence::load_at_boot(&mut rd);
    let boxed = alloc::boxed::Box::new(rd);
    let ptr = alloc::boxed::Box::into_raw(boxed);
    INSTANCE.store(ptr, core::sync::atomic::Ordering::Release);
    let id = crate::drivers::storage::registry::register_device(unsafe { alloc::boxed::Box::from_raw(ptr) });
    if id.is_none() {
        serial::write_str("[RAMDISK] sin hueco en el registro de dispositivos\n");
    }
    id
}
