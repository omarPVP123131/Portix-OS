// kernel/src/drivers/storage/persistence.rs — Persistencia para el arranque «live» (ISO)
//
// La raíz que trae la ISO vive en RAM (`ramdisk.rs`): sin esto, todo lo que el
// usuario escribe se pierde al apagar. Un DISCO DE PERSISTENCIA es un disco (o
// una imagen de VM) que el usuario prepara una vez con `persistence create N`;
// desde entonces cada bloque que cambia en la raíz en RAM se escribe también en
// él, y en el siguiente arranque desde la misma ISO esos bloques se cargan
// encima del blob antes de montar la raíz.
//
// Formato (sectores de 512 B; el disco no lleva tabla de particiones):
//
//   sector 0     cabecera
//     0x00  b"PXPERS01"
//     0x08  u32 versión (1)
//     0x0C  u32 tamaño de bloque (4096)
//     0x10  u64 bloques lógicos de la raíz (0 = aún sin vincular)
//     0x18  u32 suma del índice del blob vinculado
//     0x1C  u32 bloques presentes del blob vinculado
//   sector 8…    mapa de bits: bit N = el bloque lógico N está guardado
//   sector 2048… datos: el bloque N en el sector 2048 + N × 8 (correspondencia
//                directa: sin registro que compactar ni que se pueda romper)
//
// La cabecera identifica la raíz exacta (bloques lógicos + suma + presentes):
// con otra ISO los bloques guardados no tienen sentido y NO se aplican; se avisa
// y el sistema arranca limpio. Un disco recién creado por `build.py
// --persistence` lleva la identidad a cero y se vincula en el primer uso.
//
// Escritura: inmediata (cada bloque y, si es nuevo, el sector del mapa que lo
// marca). Un corte de luz puede perder el último bloque, nunca el formato.

// Sin deuda de `// SAFETY:` (RFC-0024, regla 7; T-214): clippy vigila que siga así.
#![deny(clippy::undocumented_unsafe_blocks)]
extern crate alloc;

use alloc::string::String;
use alloc::vec;
use alloc::vec::Vec;
use crate::arch::spinlock::Spinlock;
use crate::drivers::serial;
use crate::drivers::storage::ata::DriveType;
use crate::drivers::storage::ramdisk::{Header, RamDisk, BLOCK_SIZE};
use crate::drivers::storage::registry;

pub const MAGIC: &[u8; 8] = b"PXPERS01";
const SECTOR: usize = 512;
const SPB: u64 = (BLOCK_SIZE / SECTOR) as u64;
const MAP_SECTOR: u64 = 8;
const DATA_SECTOR: u64 = 2048;

struct State {
    device: usize,
    map: Vec<u8>,
    saved: usize,
    errors: usize,
}

static ACTIVE: Spinlock<Option<State>> = Spinlock::new(None);
static NOTICE: Spinlock<Option<&'static str>> = Spinlock::new(None);

/// Sectores que necesita un disco de persistencia para una raíz de `logical` bloques.
pub fn sectors_needed(logical: u64) -> u64 {
    DATA_SECTOR + logical * SPB
}

fn map_sectors(logical: u64) -> u64 {
    (logical + 8 * SECTOR as u64 - 1) / (8 * SECTOR as u64)
}

pub fn is_active() -> bool {
    ACTIVE.lock().is_some()
}

/// (dispositivo, bloques guardados, errores de escritura) si está activa.
pub fn state() -> Option<(usize, usize, usize)> {
    ACTIVE.lock().as_ref().map(|e| (e.device, e.saved, e.errors))
}

/// Por qué no se usó un disco de persistencia encontrado (otra ISO, etc.).
pub fn notice() -> Option<&'static str> {
    *NOTICE.lock()
}

fn read(dev: usize, lba: u64, buf: &mut [u8]) -> bool {
    let n = buf.len() / SECTOR;
    registry::with_device(dev, |d| match d {
        Some(d) => d.read_sectors(lba, n, buf).is_ok(),
        None => false,
    })
}

fn write(dev: usize, lba: u64, buf: &[u8]) -> bool {
    let n = buf.len() / SECTOR;
    registry::with_device(dev, |d| match d {
        Some(d) => d.write_sectors(lba, n, buf).is_ok(),
        None => false,
    })
}

fn header_for(cab: &Header) -> [u8; SECTOR] {
    let mut s = [0u8; SECTOR];
    s[0..8].copy_from_slice(MAGIC);
    s[8..12].copy_from_slice(&1u32.to_le_bytes());
    s[12..16].copy_from_slice(&(BLOCK_SIZE as u32).to_le_bytes());
    s[16..24].copy_from_slice(&cab.logical_blocks.to_le_bytes());
    s[24..28].copy_from_slice(&cab.checksum.to_le_bytes());
    s[28..32].copy_from_slice(&(cab.present_count as u32).to_le_bytes());
    s
}

fn is_disk(dev: usize) -> bool {
    registry::with_device(dev, |d| d.map(|d| d.device_info().kind.is_disk()).unwrap_or(false))
}

/// Busca un disco de persistencia para la raíz `rd` y carga sus bloques.
pub fn load_at_boot(rd: &mut RamDisk) {
    let cab = *rd.header();
    for dev in 0..registry::device_count() {
        if !is_disk(dev) { continue; }
        let mut s0 = [0u8; SECTOR];
        if !read(dev, 0, &mut s0) || &s0[0..8] != MAGIC { continue; }
        let logical = u64::from_le_bytes(s0[16..24].try_into().unwrap());
        let checksum = u32::from_le_bytes(s0[24..28].try_into().unwrap());
        let present_count = u32::from_le_bytes(s0[28..32].try_into().unwrap());
        let total = registry::with_device(dev, |d| d.map(|d| d.total_sectors()).unwrap_or(0));
        if total < sectors_needed(cab.logical_blocks) {
            serial::write_str("[PERSIST] disco de persistencia demasiado pequeno; ignorado\n");
            *NOTICE.lock() = Some("el disco de persistencia es demasiado pequeno");
            continue;
        }
        if logical == 0 {
            // Recién creado por build.py --persistence: se vincula a esta raíz.
            let new_entry = header_for(&cab);
            let zeros = vec![0u8; (map_sectors(cab.logical_blocks) * SECTOR as u64) as usize];
            if !write(dev, MAP_SECTOR, &zeros) || !write(dev, 0, &new_entry) {
                serial::write_str("[PERSIST] no se pudo vincular el disco de persistencia\n");
                continue;
            }
            serial::write_str("[PERSIST] disco de persistencia nuevo vinculado a esta raiz\n");
        } else if logical != cab.logical_blocks || checksum != cab.checksum || present_count as usize != cab.present_count {
            serial::write_str("[PERSIST] el disco de persistencia es de otra version de la ISO; no se aplica\n");
            *NOTICE.lock() = Some("el disco de persistencia es de otra version de la ISO");
            continue;
        }
        // Mapa de bits y bloques guardados.
        let mut map = vec![0u8; (map_sectors(cab.logical_blocks) * SECTOR as u64) as usize];
        if !read(dev, MAP_SECTOR, &mut map) {
            serial::write_str("[PERSIST] error leyendo el mapa; no se aplica\n");
            continue;
        }
        let mut block = vec![0u8; BLOCK_SIZE];
        let mut loaded = 0usize;
        let mut failures = 0usize;
        for (i, &byte) in map.iter().enumerate() {
            if byte == 0 { continue; }
            for bit in 0..8 {
                if byte & (1 << bit) == 0 { continue; }
                let n = (i * 8 + bit) as u64;
                if n >= cab.logical_blocks { break; }
                if read(dev, DATA_SECTOR + n * SPB, &mut block) && rd.load_block(n as u32, &block) {
                    loaded += 1;
                } else {
                    failures += 1;
                }
            }
        }
        serial::write_str("[PERSIST] disco de persistencia device=");
        serial::write_usize(dev);
        serial::write_str(": ");
        serial::write_usize(loaded);
        serial::write_str(" bloques recuperados");
        if failures > 0 {
            serial::write_str(", ");
            serial::write_usize(failures);
            serial::write_str(" ilegibles");
        }
        serial::write_str("\n");
        *ACTIVE.lock() = Some(State { device: dev, map, saved: loaded, errors: failures });
        return;
    }
}

/// Guarda un bloque de la raíz en RAM en el disco de persistencia activo.
pub fn save_block(n: u32, data: &[u8]) {
    let (dev, is_new, map_sector, copy_sector) = {
        let mut g = ACTIVE.lock();
        let Some(e) = g.as_mut() else { return };
        let i = n as usize / 8;
        if i >= e.map.len() { return; }
        let is_new = e.map[i] & (1 << (n % 8)) == 0;
        if is_new {
            e.map[i] |= 1 << (n % 8);
            e.saved += 1;
        }
        let sm = i / SECTOR;
        let mut copy = [0u8; SECTOR];
        copy.copy_from_slice(&e.map[sm * SECTOR..(sm + 1) * SECTOR]);
        (e.device, is_new, sm as u64, copy)
    };
    // Primero el bloque y después el mapa: el bit nunca apunta a datos sin escribir.
    let mut ok = write(dev, DATA_SECTOR + n as u64 * SPB, &data[..BLOCK_SIZE]);
    if ok && is_new {
        ok = write(dev, MAP_SECTOR + map_sector, &copy_sector);
    }
    if !ok {
        if let Some(e) = ACTIVE.lock().as_mut() { e.errors += 1; }
    }
}

/// Discos que pueden servir de persistencia (o de destino de instalación):
/// (id, sectores, modelo). Excluye el lector de CD y la propia raíz en RAM.
pub fn disks() -> Vec<(usize, u64, String)> {
    let mut v = Vec::new();
    for dev in 0..registry::device_count() {
        let info = registry::with_device(dev, |d| d.map(|d| (d.device_info(), d.total_sectors())));
        if let Some((inf, total)) = info {
            if !inf.kind.is_disk() { continue; }
            let model = core::str::from_utf8(&inf.model).unwrap_or("").trim();
            v.push((dev, total, String::from(model)));
        }
    }
    v
}

/// Prepara `dev` como disco de persistencia de la raíz en RAM actual. Destruye
/// su contenido. Vuelca el estado completo de la raíz (no sólo lo que cambie
/// después: un mapa de bits modificado antes y no guardado dejaría la ext2
/// incoherente en el siguiente arranque) y queda activo de inmediato.
pub fn create(dev: usize) -> Result<String, String> {
    let rd = root_ram_id().ok_or_else(|| String::from(
        "no se arranco desde la ISO: la raiz ya es un disco y sus cambios persisten"))?;
    if is_active() {
        return Err(String::from("ya hay un disco de persistencia activo"));
    }
    let cab = root_header().ok_or_else(|| String::from("no se encontro la raiz en RAM"))?;
    if !is_disk(dev) {
        return Err(alloc::format!("el dispositivo {} no es un disco (ATA/SATA)", dev));
    }
    if Some(dev) == crate::drivers::storage::vfs::root_device().map(|r| r.0) {
        return Err(String::from("ese dispositivo es la raiz del sistema"));
    }
    let total = registry::with_device(dev, |d| d.map(|d| d.total_sectors()).unwrap_or(0));
    let needed = sectors_needed(cab.logical_blocks);
    if total < needed {
        return Err(alloc::format!("el disco tiene {} MiB; hacen falta {} MiB",
            total / 2048, (needed + 2047) / 2048));
    }
    // La cabecera se escribe AL FINAL: un volcado interrumpido no deja un disco
    // que parezca válido.
    let mut s0 = [0u8; SECTOR];
    let _ = write(dev, 0, &s0);
    let mut map = vec![0u8; (map_sectors(cab.logical_blocks) * SECTOR as u64) as usize];
    let mut block = vec![0u8; BLOCK_SIZE];
    let blocks = crate::drivers::storage::ramdisk::blocks_with_data();
    let mut blocks_written = 0usize;
    for &n in &blocks {
        let ok = registry::with_device(rd, |d| match d {
            Some(d) => d.read_sectors(n as u64 * SPB, SPB as usize, &mut block).is_ok(),
            None => false,
        });
        if !ok || !write(dev, DATA_SECTOR + n as u64 * SPB, &block) {
            return Err(alloc::format!("error copiando el bloque {}", n));
        }
        map[n as usize / 8] |= 1 << (n % 8);
        blocks_written += 1;
    }
    if !write(dev, MAP_SECTOR, &map) {
        return Err(String::from("error de escritura del mapa"));
    }
    s0 = header_for(&cab);
    if !write(dev, 0, &s0) {
        return Err(String::from("error de escritura de la cabecera"));
    }
    let _ = registry::with_device(dev, |d| d.map(|d| d.flush_cache()));
    *ACTIVE.lock() = Some(State { device: dev, map, saved: blocks_written, errors: 0 });
    *NOTICE.lock() = None;
    serial::write_str("[PERSIST] disco de persistencia creado en device=");
    serial::write_usize(dev);
    serial::write_str("\n");
    Ok(alloc::format!("Persistencia activa en el dispositivo {} ({} bloques guardados).", dev, blocks_written))
}

/// Id del ramdisk de la ISO en el registro, si existe.
pub fn root_ram_id() -> Option<usize> {
    (0..registry::device_count()).find(|&d| {
        registry::with_device(d, |x| x.map(|x| x.device_info().kind == DriveType::RamDisk).unwrap_or(false))
    })
}

fn root_header() -> Option<Header> {
    let (fis, len) = crate::drivers::storage::ramdisk::root_module()?;
    crate::drivers::storage::ramdisk::validate(fis, len).ok()
}
