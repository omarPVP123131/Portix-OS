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
// haya un disco de persistencia (`persistencia.rs`): entonces cada bloque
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

pub const FIRMA: &[u8; 8] = b"PXRDISK1";

/// Motivo por el que se rechazó la raíz en RAM que entregó el cargador (para
/// que la terminal se lo explique al usuario, no sólo el log serie).
static RECHAZO: crate::arch::spinlock::Spinlock<Option<&'static str>> = crate::arch::spinlock::Spinlock::new(None);

pub fn motivo_rechazo() -> Option<&'static str> { *RECHAZO.lock() }

/// El ramdisk registrado (el registro nunca libera sus dispositivos).
static INSTANCIA: core::sync::atomic::AtomicPtr<RamDisk> = core::sync::atomic::AtomicPtr::new(core::ptr::null_mut());

/// Bloques lógicos que tienen contenido en la raíz en RAM (los del blob más
/// los escritos en esta sesión), en orden.
pub fn bloques_con_datos() -> alloc::vec::Vec<u32> {
    let p = INSTANCIA.load(core::sync::atomic::Ordering::Acquire);
    if p.is_null() { return alloc::vec::Vec::new(); }
    let rd = unsafe { &*p };
    let _io = crate::drivers::storage::traits::IO_BLOQUE.lock();
    let mut v: alloc::vec::Vec<u32> = (0..rd.cab.presentes)
        .map(|i| leer_u32(rd.cab.fisica, TAM_BLOQUE + i * 4))
        .collect();
    v.extend(rd.nuevos.keys().copied());
    v.sort_unstable();
    v.dedup();
    v
}
pub const TAM_BLOQUE: usize = 4096;
const SECTOR: usize = 512;
const SECTORES_POR_BLOQUE: usize = TAM_BLOQUE / SECTOR;

/// Cabecera validada de un blob de raíz en RAM.
#[derive(Clone, Copy)]
pub struct Cabecera {
    pub fisica: usize,
    pub bloques_logicos: u64,
    pub presentes: usize,
    pub total: usize,
    pub datos: usize,
    /// Suma del índice: junto con `presentes` y `bloques_logicos` identifica
    /// la raíz exacta (la persistencia no se aplica sobre otra versión).
    pub suma: u32,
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

fn chunk_entry(header: &Cabecera, chunk: usize) -> ChunkEntry {
    let at = header.chunk_table + chunk * CHUNK_ENTRY_SIZE;
    ChunkEntry {
        offset: leer_u32(header.fisica, at) as usize,
        size: leer_u32(header.fisica, at + 4) as usize,
        frame_crc: leer_u32(header.fisica, at + 8),
        raw_crc: leer_u32(header.fisica, at + 12),
    }
}

/// Bytes `[offset, offset + len)` del blob. `validar` ya comprobó que el blob
/// entero está en RAM y dentro del mapa físico directo, y nadie escribe en él.
fn blob_bytes(physical: usize, offset: usize, len: usize) -> &'static [u8] {
    // SAFETY: los llamadores sólo piden tramos que `validar` acotó dentro del blob, que está en RAM,
    // en el mapa físico directo y no se escribe ni se libera mientras el núcleo vive.
    unsafe { core::slice::from_raw_parts(paging::phys_to_virt(physical + offset) as *const u8, len) }
}

fn leer_u32(fis: usize, off: usize) -> u32 {
    unsafe { core::ptr::read_unaligned(paging::phys_to_virt(fis + off) as *const u32) }
}
fn leer_u64(fis: usize, off: usize) -> u64 {
    unsafe { core::ptr::read_unaligned(paging::phys_to_virt(fis + off) as *const u64) }
}

/// `true` si el mapa de memoria del firmware cubre `[ini, fin)` con memoria
/// (no MMIO ni framebuffer). En una VM con poca RAM el blob caería más allá
/// del final de la memoria: stage2 escribe ahí sin error, pero lo que se lee
/// después es basura y no debe montarse como raíz.
fn cubierto_por_ram(ini: usize, fin: usize) -> bool {
    let Some(info) = crate::bootinfo::get() else { return false };
    let regiones = crate::bootinfo::memory_regions(info);
    let mut pos = ini;
    while pos < fin {
        let siguiente = regiones.iter()
            .filter(|r| r.kind != crate::bootinfo::MEM_MMIO && r.kind != crate::bootinfo::MEM_FRAMEBUFFER
                && r.kind != crate::bootinfo::MEM_BAD_MEMORY)
            .filter(|r| (r.base as usize) <= pos && pos < (r.base as usize).saturating_add(r.length as usize))
            .map(|r| (r.base as usize).saturating_add(r.length as usize))
            .max();
        match siguiente {
            Some(f) => pos = f,
            None => return false,
        }
    }
    true
}

/// Valida el blob que el cargador dejó en `[fisica, fisica+longitud)`.
pub fn validar(fisica: usize, longitud: usize) -> Result<Cabecera, &'static str> {
    if fisica == 0 || fisica % TAM_BLOQUE != 0 { return Err("direccion no alineada"); }
    if longitud < 2 * TAM_BLOQUE { return Err("modulo demasiado corto"); }
    if !cubierto_por_ram(fisica, fisica + longitud) {
        return Err("fuera de la RAM (la VM necesita mas memoria)");
    }
    // Todo el blob debe quedar dentro del mapa físico directo del núcleo.
    match fisica.checked_add(longitud) {
        Some(fin) if fin <= paging::DIRECT_PHYS_MAP_LEN => {}
        _ => return Err("fuera del mapa fisico directo (1 GiB)"),
    }
    let firma = unsafe { core::slice::from_raw_parts(paging::phys_to_virt(fisica) as *const u8, 8) };
    if firma != FIRMA { return Err("firma PXRDISK1 ausente"); }
    let version = leer_u32(fisica, 8);
    if version != 1 && version != 2 { return Err("version desconocida"); }
    if leer_u32(fisica, 12) as usize != TAM_BLOQUE { return Err("tamano de bloque no soportado"); }
    let logicos = leer_u64(fisica, 16);
    let presentes = leer_u64(fisica, 24) as usize;
    let total = leer_u64(fisica, 32) as usize;
    let datos = leer_u32(fisica, 40) as usize;
    let suma = leer_u32(fisica, 44);
    if logicos == 0 || logicos > (1u64 << 32) { return Err("bloques logicos invalidos"); }
    if presentes as u64 > logicos { return Err("mas bloques presentes que logicos"); }
    if datos % TAM_BLOQUE != 0 || datos < TAM_BLOQUE + presentes * 4 { return Err("desplazamiento de datos invalido"); }
    let (blocks_per_chunk, chunk_count, chunk_table) = if version == 1 {
        if total != datos + presentes * TAM_BLOQUE || total > longitud { return Err("tamano total incoherente"); }
        (0, 0, 0)
    } else {
        validate_chunk_layout(fisica, presentes, total, datos, longitud)?
    };
    let mut s: u32 = 0;
    let mut previo: Option<u32> = None;
    for i in 0..presentes {
        let b = leer_u32(fisica, TAM_BLOQUE + i * 4);
        if b as u64 >= logicos { return Err("indice fuera del disco logico"); }
        if let Some(p) = previo { if b <= p { return Err("indice desordenado"); } }
        previo = Some(b);
        s = s.wrapping_add(b);
    }
    if s != suma { return Err("suma del indice incorrecta"); }
    Ok(Cabecera { fisica, bloques_logicos: logicos, presentes, total, datos, suma, blocks_per_chunk, chunk_count, chunk_table })
}

/// [T-239] Campos y tabla de trozos de la versión 2: (bloques por trozo, trozos, tabla).
/// Los frames tienen que ir seguidos desde `datos` y acabar dentro del blob.
fn validate_chunk_layout(physical: usize, present: usize, total: usize, data: usize, len: usize)
    -> Result<(usize, usize, usize), &'static str> {
    if total % TAM_BLOQUE != 0 || total > len || data > total { return Err("tamano total incoherente"); }
    let blocks_per_chunk = leer_u32(physical, 48) as usize;
    let chunk_count = leer_u32(physical, 52) as usize;
    let chunk_table = leer_u32(physical, 56) as usize;
    if blocks_per_chunk == 0 || blocks_per_chunk > MAX_BLOCKS_PER_CHUNK { return Err("tamano de trozo no soportado"); }
    if chunk_count != present.div_ceil(blocks_per_chunk) { return Err("numero de trozos incoherente"); }
    if chunk_table < TAM_BLOQUE + present * 4 || chunk_table + chunk_count * CHUNK_ENTRY_SIZE > data {
        return Err("tabla de trozos fuera de su sitio");
    }
    if crc32(blob_bytes(physical, TAM_BLOQUE, data - TAM_BLOQUE)) != leer_u32(physical, 60) {
        return Err("CRC del indice y la tabla de trozos incorrecta");
    }
    let header = Cabecera {
        fisica: physical, bloques_logicos: 0, presentes: present, total, datos: data, suma: 0,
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
pub fn verify_chunks(header: &Cabecera) -> Result<(), &'static str> {
    for chunk in 0..header.chunk_count {
        let entry = chunk_entry(header, chunk);
        if crc32(blob_bytes(header.fisica, entry.offset, entry.size)) != entry.frame_crc {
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
fn decompress_chunk(header: &Cabecera, cache: &mut ChunkCache, chunk: usize) -> Result<(), &'static str> {
    let entry = chunk_entry(header, chunk);
    let first = chunk * header.blocks_per_chunk;
    let count = header.blocks_per_chunk.min(header.presentes - first);
    let raw_len = count * TAM_BLOQUE;
    if cache.scratch.len() < raw_len { cache.scratch.resize(raw_len, 0); }
    let raw = &mut cache.scratch[..raw_len];
    cache.decoder.decompress(blob_bytes(header.fisica, entry.offset, entry.size), raw).map_err(|e| e.describe())?;
    if crc32(raw) != entry.raw_crc { return Err("CRC del trozo descomprimido incorrecta"); }
    for (at, block) in raw.chunks_exact(TAM_BLOQUE).enumerate() {
        let slot = &mut cache.frames[first + at];
        if *slot != 0 { continue; }
        let frame = crate::mem::frame_alloc::allocate_uncleared().ok_or("sin memoria para descomprimir la raiz")?;
        // SAFETY: `frame` es un marco de 4 KiB recién asignado, sólo nuestro, y `block` mide TAM_BLOQUE.
        unsafe { core::ptr::copy_nonoverlapping(block.as_ptr(), paging::phys_to_virt(frame) as *mut u8, TAM_BLOQUE); }
        *slot = frame;
    }
    Ok(())
}

pub struct RamDisk {
    cab: Cabecera,
    /// Bloques escritos que no estaban en el blob: bloque lógico -> marco físico.
    nuevos: BTreeMap<u32, usize>,
    info: DriveInfo,
    /// [T-239] Estado de la descompresión en la versión 2 (None en la 1).
    chunks: Option<ChunkCache>,
}

impl RamDisk {
    pub fn nuevo(cab: Cabecera) -> Self {
        let mut model = [b' '; 40];
        let nombre = b"PORTIX RAMDISK (raiz ext2 de la ISO)";
        model[..nombre.len()].copy_from_slice(nombre);
        let mut serial = [b' '; 20];
        serial[..6].copy_from_slice(b"PXRD-1");
        // Revisión de firmware de ATA: 8 caracteres. Sale de la versión para que no sea un sello que
        // haya que cambiar a mano; una preversión se recorta («2.2.0-al»), como en un disco real.
        let mut firmware = [b' '; 8];
        let v = crate::version::PORTIX_VERSION.as_bytes();
        let n = v.len().min(firmware.len());
        firmware[..n].copy_from_slice(&v[..n]);
        let total_sectores = cab.bloques_logicos * SECTORES_POR_BLOQUE as u64;
        let info = DriveInfo {
            id: DriveId::Primary0,
            kind: DriveType::RamDisk,
            total_sectors: total_sectores,
            capacity_mib: total_sectores * SECTOR as u64 / (1024 * 1024),
            lba48: true,
            model,
            firmware,
            serial,
            modo_dma: 0,
        };
        let chunks = (cab.blocks_per_chunk != 0).then(|| ChunkCache {
            decoder: ZstdDecoder::new(),
            scratch: Vec::new(),
            frames: alloc::vec![0; cab.presentes],
        });
        RamDisk { cab, nuevos: BTreeMap::new(), info, chunks }
    }

    /// Posición del bloque en el índice del blob (búsqueda binaria).
    fn en_blob(&self, bloque: u32) -> Option<usize> {
        let (mut lo, mut hi) = (0usize, self.cab.presentes);
        while lo < hi {
            let mid = (lo + hi) / 2;
            let b = leer_u32(self.cab.fisica, TAM_BLOQUE + mid * 4);
            if b == bloque { return Some(mid); }
            if b < bloque { lo = mid + 1; } else { hi = mid; }
        }
        None
    }

    /// Dirección virtual del bloque, si existe (blob o escrito en esta sesión).
    /// [T-239] En la versión 2 descomprime su trozo si todavía no lo estaba.
    fn block_address(&mut self, block: u32) -> Result<Option<usize>, AtaError> {
        if let Some(&fis) = self.nuevos.get(&block) {
            return Ok(Some(paging::phys_to_virt(fis)));
        }
        let Some(position) = self.en_blob(block) else { return Ok(None) };
        let header = self.cab;
        let Some(cache) = self.chunks.as_mut() else {
            return Ok(Some(paging::phys_to_virt(header.fisica + header.datos + position * TAM_BLOQUE)));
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
    fn bloque_virt_escritura(&mut self, bloque: u32) -> Result<usize, AtaError> {
        if let Some(v) = self.block_address(bloque)? { return Ok(v); }
        let fis = crate::mem::frame_alloc::allocate().ok_or(AtaError::DriveFault)?;
        self.nuevos.insert(bloque, fis);
        Ok(paging::phys_to_virt(fis))
    }

    fn comprobar(&self, lba: u64, count: usize, buf_len: usize) -> Result<(), AtaError> {
        if buf_len < count * SECTOR { return Err(AtaError::BadBuffer); }
        match lba.checked_add(count as u64) {
            Some(fin) if fin <= self.info.total_sectors => Ok(()),
            _ => Err(AtaError::OutOfRange),
        }
    }

    pub fn bloques_nuevos(&self) -> usize { self.nuevos.len() }

    pub fn cabecera(&self) -> &Cabecera { &self.cab }

    /// Copia un bloque completo (lo usa la persistencia al arrancar).
    pub fn cargar_bloque(&mut self, bloque: u32, datos: &[u8]) -> bool {
        if (bloque as u64) >= self.cab.bloques_logicos || datos.len() < TAM_BLOQUE { return false; }
        match self.bloque_virt_escritura(bloque) {
            Ok(v) => {
                unsafe { core::ptr::copy_nonoverlapping(datos.as_ptr(), v as *mut u8, TAM_BLOQUE); }
                true
            }
            Err(_) => false,
        }
    }
}

impl BlockDevice for RamDisk {
    fn read_sectors(&mut self, lba: u64, count: usize, buf: &mut [u8]) -> Result<(), AtaError> {
        self.comprobar(lba, count, buf.len())?;
        let _io = crate::drivers::storage::traits::IO_BLOQUE.lock();
        for s in 0..count {
            let sec = lba as usize + s;
            let bloque = (sec / SECTORES_POR_BLOQUE) as u32;
            let off = (sec % SECTORES_POR_BLOQUE) * SECTOR;
            let dst = &mut buf[s * SECTOR..(s + 1) * SECTOR];
            match self.block_address(bloque)? {
                Some(v) => unsafe {
                    core::ptr::copy_nonoverlapping((v + off) as *const u8, dst.as_mut_ptr(), SECTOR);
                },
                None => dst.fill(0),
            }
        }
        Ok(())
    }

    fn write_sectors(&mut self, lba: u64, count: usize, buf: &[u8]) -> Result<(), AtaError> {
        self.comprobar(lba, count, buf.len())?;
        let mut tocados: alloc::vec::Vec<u32> = alloc::vec::Vec::new();
        {
            let _io = crate::drivers::storage::traits::IO_BLOQUE.lock();
            for s in 0..count {
                let sec = lba as usize + s;
                let bloque = (sec / SECTORES_POR_BLOQUE) as u32;
                let off = (sec % SECTORES_POR_BLOQUE) * SECTOR;
                let src = &buf[s * SECTOR..(s + 1) * SECTOR];
                // Escribir ceros en un bloque ausente no necesita marco.
                if self.en_blob(bloque).is_none() && !self.nuevos.contains_key(&bloque)
                    && src.iter().all(|&b| b == 0) { continue; }
                let v = self.bloque_virt_escritura(bloque)?;
                unsafe { core::ptr::copy_nonoverlapping(src.as_ptr(), (v + off) as *mut u8, SECTOR); }
                if tocados.last() != Some(&bloque) { tocados.push(bloque); }
            }
        }
        // Fuera de IO_BLOQUE: el disco de persistencia (ATA) lo vuelve a tomar.
        if crate::drivers::storage::persistencia::activa() {
            for b in tocados {
                if let Ok(Some(v)) = self.block_address(b) {
                    let datos = unsafe { core::slice::from_raw_parts(v as *const u8, TAM_BLOQUE) };
                    crate::drivers::storage::persistencia::guardar_bloque(b, datos);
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
pub fn modulo_raiz() -> Option<(usize, usize)> {
    let info = crate::bootinfo::get()?;
    crate::bootinfo::modules(info)
        .iter()
        .find(|m| m.kind == crate::bootinfo::MODULE_ROOTFS && m.length != 0)
        .map(|m| (m.base as usize, m.length as usize))
}

/// Valida el módulo de raíz y registra el ramdisk. Devuelve el id de dispositivo.
pub fn registrar_desde_bootinfo() -> Option<usize> {
    let (fis, len) = modulo_raiz()?;
    serial::write_str("[RAMDISK] modulo de raiz del cargador en ");
    serial::write_hex(fis);
    serial::write_str(" (");
    serial::write_usize(len);
    serial::write_str(" bytes)\n");
    let cab = match validar(fis, len) {
        Ok(c) => c,
        Err(m) => {
            serial::write_str("[RAMDISK] blob rechazado: ");
            serial::write_str(m);
            serial::write_str("\n");
            *RECHAZO.lock() = Some(m);
            return None;
        }
    };
    if let Err(m) = verify_chunks(&cab) {
        serial::write_str("[RAMDISK] blob rechazado: ");
        serial::write_str(m);
        serial::write_str("\n");
        *RECHAZO.lock() = Some(m);
        return None;
    }
    serial::write_str("[RAMDISK] PXRDISK1 valido: ");
    serial::write_usize((cab.bloques_logicos as usize) * TAM_BLOQUE / (1024 * 1024));
    serial::write_str(" MiB logicos, ");
    serial::write_usize(cab.presentes);
    serial::write_str(" bloques presentes (");
    serial::write_usize(cab.total / (1024 * 1024));
    serial::write_str(" MiB en RAM");
    if cab.blocks_per_chunk != 0 {
        serial::write_str(", v2: ");
        serial::write_usize(cab.chunk_count);
        serial::write_str(" trozos zstd con CRC correcta, se descomprimen al leerlos");
    }
    serial::write_str(")\n");
    let mut rd = RamDisk::nuevo(cab);
    // Disco de persistencia de esta raíz, si lo hay: sus bloques encima del blob.
    crate::drivers::storage::persistencia::cargar_en_arranque(&mut rd);
    let caja = alloc::boxed::Box::new(rd);
    let ptr = alloc::boxed::Box::into_raw(caja);
    INSTANCIA.store(ptr, core::sync::atomic::Ordering::Release);
    let id = crate::drivers::storage::registry::register_device(unsafe { alloc::boxed::Box::from_raw(ptr) });
    if id.is_none() {
        serial::write_str("[RAMDISK] sin hueco en el registro de dispositivos\n");
    }
    id
}
