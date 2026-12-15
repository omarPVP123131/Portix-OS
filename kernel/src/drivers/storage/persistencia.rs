// kernel/src/drivers/storage/persistencia.rs — Persistencia para el arranque «live» (ISO)
//
// La raíz que trae la ISO vive en RAM (`ramdisk.rs`): sin esto, todo lo que el
// usuario escribe se pierde al apagar. Un DISCO DE PERSISTENCIA es un disco (o
// una imagen de VM) que el usuario prepara una vez con `persistencia crear N`;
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
use crate::drivers::storage::ramdisk::{Cabecera, RamDisk, TAM_BLOQUE};
use crate::drivers::storage::registry;

pub const MAGIA: &[u8; 8] = b"PXPERS01";
const SECTOR: usize = 512;
const SPB: u64 = (TAM_BLOQUE / SECTOR) as u64;
const SECTOR_MAPA: u64 = 8;
const SECTOR_DATOS: u64 = 2048;

struct Estado {
    dispositivo: usize,
    mapa: Vec<u8>,
    guardados: usize,
    errores: usize,
}

static ACTIVA: Spinlock<Option<Estado>> = Spinlock::new(None);
static AVISO: Spinlock<Option<&'static str>> = Spinlock::new(None);

/// Sectores que necesita un disco de persistencia para una raíz de `logicos` bloques.
pub fn sectores_necesarios(logicos: u64) -> u64 {
    SECTOR_DATOS + logicos * SPB
}

fn sectores_mapa(logicos: u64) -> u64 {
    (logicos + 8 * SECTOR as u64 - 1) / (8 * SECTOR as u64)
}

pub fn activa() -> bool {
    ACTIVA.lock().is_some()
}

/// (dispositivo, bloques guardados, errores de escritura) si está activa.
pub fn estado() -> Option<(usize, usize, usize)> {
    ACTIVA.lock().as_ref().map(|e| (e.dispositivo, e.guardados, e.errores))
}

/// Por qué no se usó un disco de persistencia encontrado (otra ISO, etc.).
pub fn aviso() -> Option<&'static str> {
    *AVISO.lock()
}

fn leer(dev: usize, lba: u64, buf: &mut [u8]) -> bool {
    let n = buf.len() / SECTOR;
    registry::with_device(dev, |d| match d {
        Some(d) => d.read_sectors(lba, n, buf).is_ok(),
        None => false,
    })
}

fn escribir(dev: usize, lba: u64, buf: &[u8]) -> bool {
    let n = buf.len() / SECTOR;
    registry::with_device(dev, |d| match d {
        Some(d) => d.write_sectors(lba, n, buf).is_ok(),
        None => false,
    })
}

fn cabecera_para(cab: &Cabecera) -> [u8; SECTOR] {
    let mut s = [0u8; SECTOR];
    s[0..8].copy_from_slice(MAGIA);
    s[8..12].copy_from_slice(&1u32.to_le_bytes());
    s[12..16].copy_from_slice(&(TAM_BLOQUE as u32).to_le_bytes());
    s[16..24].copy_from_slice(&cab.bloques_logicos.to_le_bytes());
    s[24..28].copy_from_slice(&cab.suma.to_le_bytes());
    s[28..32].copy_from_slice(&(cab.presentes as u32).to_le_bytes());
    s
}

fn es_disco(dev: usize) -> bool {
    registry::with_device(dev, |d| d.map(|d| d.device_info().kind.es_disco()).unwrap_or(false))
}

/// Busca un disco de persistencia para la raíz `rd` y carga sus bloques.
pub fn cargar_en_arranque(rd: &mut RamDisk) {
    let cab = *rd.cabecera();
    for dev in 0..registry::device_count() {
        if !es_disco(dev) { continue; }
        let mut s0 = [0u8; SECTOR];
        if !leer(dev, 0, &mut s0) || &s0[0..8] != MAGIA { continue; }
        let logicos = u64::from_le_bytes(s0[16..24].try_into().unwrap());
        let suma = u32::from_le_bytes(s0[24..28].try_into().unwrap());
        let presentes = u32::from_le_bytes(s0[28..32].try_into().unwrap());
        let total = registry::with_device(dev, |d| d.map(|d| d.total_sectors()).unwrap_or(0));
        if total < sectores_necesarios(cab.bloques_logicos) {
            serial::write_str("[PERSIST] disco de persistencia demasiado pequeno; ignorado\n");
            *AVISO.lock() = Some("el disco de persistencia es demasiado pequeno");
            continue;
        }
        if logicos == 0 {
            // Recién creado por build.py --persistence: se vincula a esta raíz.
            let nueva = cabecera_para(&cab);
            let ceros = vec![0u8; (sectores_mapa(cab.bloques_logicos) * SECTOR as u64) as usize];
            if !escribir(dev, SECTOR_MAPA, &ceros) || !escribir(dev, 0, &nueva) {
                serial::write_str("[PERSIST] no se pudo vincular el disco de persistencia\n");
                continue;
            }
            serial::write_str("[PERSIST] disco de persistencia nuevo vinculado a esta raiz\n");
        } else if logicos != cab.bloques_logicos || suma != cab.suma || presentes as usize != cab.presentes {
            serial::write_str("[PERSIST] el disco de persistencia es de otra version de la ISO; no se aplica\n");
            *AVISO.lock() = Some("el disco de persistencia es de otra version de la ISO");
            continue;
        }
        // Mapa de bits y bloques guardados.
        let mut mapa = vec![0u8; (sectores_mapa(cab.bloques_logicos) * SECTOR as u64) as usize];
        if !leer(dev, SECTOR_MAPA, &mut mapa) {
            serial::write_str("[PERSIST] error leyendo el mapa; no se aplica\n");
            continue;
        }
        let mut bloque = vec![0u8; TAM_BLOQUE];
        let mut cargados = 0usize;
        let mut fallos = 0usize;
        for (i, &byte) in mapa.iter().enumerate() {
            if byte == 0 { continue; }
            for bit in 0..8 {
                if byte & (1 << bit) == 0 { continue; }
                let n = (i * 8 + bit) as u64;
                if n >= cab.bloques_logicos { break; }
                if leer(dev, SECTOR_DATOS + n * SPB, &mut bloque) && rd.cargar_bloque(n as u32, &bloque) {
                    cargados += 1;
                } else {
                    fallos += 1;
                }
            }
        }
        serial::write_str("[PERSIST] disco de persistencia device=");
        serial::write_usize(dev);
        serial::write_str(": ");
        serial::write_usize(cargados);
        serial::write_str(" bloques recuperados");
        if fallos > 0 {
            serial::write_str(", ");
            serial::write_usize(fallos);
            serial::write_str(" ilegibles");
        }
        serial::write_str("\n");
        *ACTIVA.lock() = Some(Estado { dispositivo: dev, mapa, guardados: cargados, errores: fallos });
        return;
    }
}

/// Guarda un bloque de la raíz en RAM en el disco de persistencia activo.
pub fn guardar_bloque(n: u32, datos: &[u8]) {
    let (dev, nuevo, sector_mapa, copia_sector) = {
        let mut g = ACTIVA.lock();
        let Some(e) = g.as_mut() else { return };
        let i = n as usize / 8;
        if i >= e.mapa.len() { return; }
        let nuevo = e.mapa[i] & (1 << (n % 8)) == 0;
        if nuevo {
            e.mapa[i] |= 1 << (n % 8);
            e.guardados += 1;
        }
        let sm = i / SECTOR;
        let mut copia = [0u8; SECTOR];
        copia.copy_from_slice(&e.mapa[sm * SECTOR..(sm + 1) * SECTOR]);
        (e.dispositivo, nuevo, sm as u64, copia)
    };
    // Primero el bloque y después el mapa: el bit nunca apunta a datos sin escribir.
    let mut ok = escribir(dev, SECTOR_DATOS + n as u64 * SPB, &datos[..TAM_BLOQUE]);
    if ok && nuevo {
        ok = escribir(dev, SECTOR_MAPA + sector_mapa, &copia_sector);
    }
    if !ok {
        if let Some(e) = ACTIVA.lock().as_mut() { e.errores += 1; }
    }
}

/// Discos que pueden servir de persistencia (o de destino de instalación):
/// (id, sectores, modelo). Excluye el lector de CD y la propia raíz en RAM.
pub fn discos() -> Vec<(usize, u64, String)> {
    let mut v = Vec::new();
    for dev in 0..registry::device_count() {
        let info = registry::with_device(dev, |d| d.map(|d| (d.device_info(), d.total_sectors())));
        if let Some((inf, total)) = info {
            if !inf.kind.es_disco() { continue; }
            let modelo = core::str::from_utf8(&inf.model).unwrap_or("").trim();
            v.push((dev, total, String::from(modelo)));
        }
    }
    v
}

/// Prepara `dev` como disco de persistencia de la raíz en RAM actual. Destruye
/// su contenido. Vuelca el estado completo de la raíz (no sólo lo que cambie
/// después: un mapa de bits modificado antes y no guardado dejaría la ext2
/// incoherente en el siguiente arranque) y queda activo de inmediato.
pub fn crear(dev: usize) -> Result<String, String> {
    let rd = raiz_ram_id().ok_or_else(|| String::from(
        "no se arranco desde la ISO: la raiz ya es un disco y sus cambios persisten"))?;
    if activa() {
        return Err(String::from("ya hay un disco de persistencia activo"));
    }
    let cab = cabecera_raiz().ok_or_else(|| String::from("no se encontro la raiz en RAM"))?;
    if !es_disco(dev) {
        return Err(alloc::format!("el dispositivo {} no es un disco (ATA/SATA)", dev));
    }
    if Some(dev) == crate::drivers::storage::vfs::raiz_dispositivo().map(|r| r.0) {
        return Err(String::from("ese dispositivo es la raiz del sistema"));
    }
    let total = registry::with_device(dev, |d| d.map(|d| d.total_sectors()).unwrap_or(0));
    let necesarios = sectores_necesarios(cab.bloques_logicos);
    if total < necesarios {
        return Err(alloc::format!("el disco tiene {} MiB; hacen falta {} MiB",
            total / 2048, (necesarios + 2047) / 2048));
    }
    // La cabecera se escribe AL FINAL: un volcado interrumpido no deja un disco
    // que parezca válido.
    let mut s0 = [0u8; SECTOR];
    let _ = escribir(dev, 0, &s0);
    let mut mapa = vec![0u8; (sectores_mapa(cab.bloques_logicos) * SECTOR as u64) as usize];
    let mut bloque = vec![0u8; TAM_BLOQUE];
    let bloques = crate::drivers::storage::ramdisk::bloques_con_datos();
    let mut volcados = 0usize;
    for &n in &bloques {
        let ok = registry::with_device(rd, |d| match d {
            Some(d) => d.read_sectors(n as u64 * SPB, SPB as usize, &mut bloque).is_ok(),
            None => false,
        });
        if !ok || !escribir(dev, SECTOR_DATOS + n as u64 * SPB, &bloque) {
            return Err(alloc::format!("error copiando el bloque {}", n));
        }
        mapa[n as usize / 8] |= 1 << (n % 8);
        volcados += 1;
    }
    if !escribir(dev, SECTOR_MAPA, &mapa) {
        return Err(String::from("error de escritura del mapa"));
    }
    s0 = cabecera_para(&cab);
    if !escribir(dev, 0, &s0) {
        return Err(String::from("error de escritura de la cabecera"));
    }
    let _ = registry::with_device(dev, |d| d.map(|d| d.flush_cache()));
    *ACTIVA.lock() = Some(Estado { dispositivo: dev, mapa, guardados: volcados, errores: 0 });
    *AVISO.lock() = None;
    serial::write_str("[PERSIST] disco de persistencia creado en device=");
    serial::write_usize(dev);
    serial::write_str("\n");
    Ok(alloc::format!("Persistencia activa en el dispositivo {} ({} bloques guardados).", dev, volcados))
}

/// Id del ramdisk de la ISO en el registro, si existe.
pub fn raiz_ram_id() -> Option<usize> {
    (0..registry::device_count()).find(|&d| {
        registry::with_device(d, |x| x.map(|x| x.device_info().kind == DriveType::RamDisk).unwrap_or(false))
    })
}

fn cabecera_raiz() -> Option<Cabecera> {
    let (fis, len) = crate::drivers::storage::ramdisk::modulo_raiz()?;
    crate::drivers::storage::ramdisk::validar(fis, len).ok()
}
