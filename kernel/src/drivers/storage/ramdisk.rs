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
// asigna un marco físico propio (`mem::marcos`). La raíz es escribible durante
// la sesión y se pierde al apagar, como en cualquier sistema «live», salvo que
// haya un disco de persistencia (`persistencia.rs`): entonces cada bloque
// escrito se guarda también allí y se recupera en el siguiente arranque.

extern crate alloc;

use alloc::collections::BTreeMap;
use crate::drivers::serial;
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
        Some(fin) if fin <= paging::MAPA_FISICO_DIRECTO_LEN => {}
        _ => return Err("fuera del mapa fisico directo (1 GiB)"),
    }
    let firma = unsafe { core::slice::from_raw_parts(paging::phys_to_virt(fisica) as *const u8, 8) };
    if firma != FIRMA { return Err("firma PXRDISK1 ausente"); }
    if leer_u32(fisica, 8) != 1 { return Err("version desconocida"); }
    if leer_u32(fisica, 12) as usize != TAM_BLOQUE { return Err("tamano de bloque no soportado"); }
    let logicos = leer_u64(fisica, 16);
    let presentes = leer_u64(fisica, 24) as usize;
    let total = leer_u64(fisica, 32) as usize;
    let datos = leer_u32(fisica, 40) as usize;
    let suma = leer_u32(fisica, 44);
    if logicos == 0 || logicos > (1u64 << 32) { return Err("bloques logicos invalidos"); }
    if presentes as u64 > logicos { return Err("mas bloques presentes que logicos"); }
    if datos % TAM_BLOQUE != 0 || datos < TAM_BLOQUE + presentes * 4 { return Err("desplazamiento de datos invalido"); }
    if total != datos + presentes * TAM_BLOQUE || total > longitud { return Err("tamano total incoherente"); }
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
    Ok(Cabecera { fisica, bloques_logicos: logicos, presentes, total, datos, suma })
}

pub struct RamDisk {
    cab: Cabecera,
    /// Bloques escritos que no estaban en el blob: bloque lógico -> marco físico.
    nuevos: BTreeMap<u32, usize>,
    info: DriveInfo,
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
        RamDisk { cab, nuevos: BTreeMap::new(), info }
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
    fn bloque_virt(&self, bloque: u32) -> Option<usize> {
        if let Some(&fis) = self.nuevos.get(&bloque) {
            return Some(paging::phys_to_virt(fis));
        }
        self.en_blob(bloque)
            .map(|i| paging::phys_to_virt(self.cab.fisica + self.cab.datos + i * TAM_BLOQUE))
    }

    /// Como `bloque_virt`, pero crea el bloque (a cero) si no existía.
    fn bloque_virt_escritura(&mut self, bloque: u32) -> Result<usize, AtaError> {
        if let Some(v) = self.bloque_virt(bloque) { return Ok(v); }
        let fis = crate::mem::marcos::asignar().ok_or(AtaError::DriveFault)?;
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
            match self.bloque_virt(bloque) {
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
                if self.bloque_virt(bloque).is_none() && src.iter().all(|&b| b == 0) { continue; }
                let v = self.bloque_virt_escritura(bloque)?;
                unsafe { core::ptr::copy_nonoverlapping(src.as_ptr(), (v + off) as *mut u8, SECTOR); }
                if tocados.last() != Some(&bloque) { tocados.push(bloque); }
            }
        }
        // Fuera de IO_BLOQUE: el disco de persistencia (ATA) lo vuelve a tomar.
        if crate::drivers::storage::persistencia::activa() {
            for b in tocados {
                if let Some(v) = self.bloque_virt(b) {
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
    serial::write_str("[RAMDISK] PXRDISK1 valido: ");
    serial::write_usize((cab.bloques_logicos as usize) * TAM_BLOQUE / (1024 * 1024));
    serial::write_str(" MiB logicos, ");
    serial::write_usize(cab.presentes);
    serial::write_str(" bloques presentes (");
    serial::write_usize(cab.total / (1024 * 1024));
    serial::write_str(" MiB en RAM)\n");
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
