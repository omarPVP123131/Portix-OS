// kernel/src/drivers/storage/ahci.rs — Controlador AHCI SATA para Portix OS (100% Rust no_std)
//
// IMPLEMENTACIÓN REAL: el driver no se limita a detectar el controlador, LO OPERA.
//   * detección PCI (clase 0x01/0x06/0x01) y lectura de capacidades (CAP, CAP2, VS);
//   * habilitación del HBA (GHC.AE) y arranque del motor de comandos de cada
//     puerto (PxCMD.FRE → PxCMD.ST) con CLB/FB programados en memoria física;
//   * detección DE DISPOSITIVO por puerto: PxSSTS.DET (0x03 = presente) y
//     PxSIG (0x101 SATA / 0xEB140101 ATAPI), con velocidad negociada;
//   * IDENTIFY DEVICE (0xEC) real: modelo, serie, firmware y el número de
//     sectores LBA48 salen del propio disco;
//   * LECTURA y ESCRITURA por DMA (READ/WRITE DMA EXT, 0x25/0x35) con FIS
//     Register H2D y tabla PRDT, esperando la completación por PxCI y
//     comprobando los errores de PxIS/PxTFD.
//
// Sin dispositivo presente no se inventa NI UN sector: la telemetría declara el
// silicio ausente y las operaciones devuelven error.
#![allow(dead_code)]

use alloc::format;
use alloc::string::String;
use crate::arch::Spinlock;
use crate::drivers::mmio::{self, DmaBuffer};
use crate::drivers::serial;
use crate::drivers::bus::pci::{pci_read32, pci_write16};

// Submódulos separados de este fichero (T-263); se reexportan enteros.
mod controller;
mod io;

pub const AHCI_PCI_CLASS: u8 = 0x01;
pub const AHCI_PCI_SUBCLASS: u8 = 0x06;
pub const AHCI_PCI_PROGIF: u8 = 0x01;

// Registros Genéricos de Control de Host (Generic Host Control)
pub const HBA_GHC_HR: u32 = 1 << 0;     // HBA Reset
pub const HBA_GHC_IE: u32 = 1 << 1;     // Interrupt Enable
pub const HBA_GHC_AE: u32 = 1 << 31;    // AHCI Enable

// Tipos de FIS
pub const FIS_TYPE_REG_H2D: u8 = 0x27;
pub const FIS_TYPE_REG_D2H: u8 = 0x34;
pub const FIS_TYPE_DMA_ACT: u8 = 0x39;
pub const FIS_TYPE_DMA_SETUP: u8 = 0x41;
pub const FIS_TYPE_DATA: u8 = 0x46;

// Comandos ATA utilizados
pub const ATA_CMD_IDENTIFY: u8 = 0xEC;
pub const ATA_CMD_READ_DMA_EXT: u8 = 0x25;
pub const ATA_CMD_WRITE_DMA_EXT: u8 = 0x35;

// Registros por puerto (offsets desde la base del puerto)
pub const PORT_CLB: usize = 0x00;
pub const PORT_CLBU: usize = 0x04;
pub const PORT_FB: usize = 0x08;
pub const PORT_FBU: usize = 0x0C;
pub const PORT_IS: usize = 0x10;
pub const PORT_IE: usize = 0x14;
pub const PORT_CMD: usize = 0x18;
pub const PORT_TFD: usize = 0x20;
pub const PORT_SIG: usize = 0x24;
pub const PORT_SSTS: usize = 0x28;
pub const PORT_SCTL: usize = 0x2C;
pub const PORT_SERR: usize = 0x30;
pub const PORT_SACT: usize = 0x34;
pub const PORT_CI: usize = 0x38;

pub const PORT_CMD_ST: u32 = 1 << 0;
pub const PORT_CMD_FRE: u32 = 1 << 4;
pub const PORT_CMD_FR: u32 = 1 << 14;
pub const PORT_CMD_CR: u32 = 1 << 15;

pub const MAX_PORTS: usize = 8;

// Estructura de FIS Register Host to Device (H2D)
#[repr(C, packed)]
#[derive(Clone, Copy, Debug)]
pub struct FisRegH2D {
    pub fis_type: u8,
    pub pmport_c: u8, // bit 7: Command/Control
    pub command: u8,
    pub feature_lo: u8,
    pub lba0: u8,
    pub lba1: u8,
    pub lba2: u8,
    pub device: u8,
    pub lba3: u8,
    pub lba4: u8,
    pub lba5: u8,
    pub feature_hi: u8,
    pub count_lo: u8,
    pub count_hi: u8,
    pub icc: u8,
    pub control: u8,
    pub aux: [u8; 4],
}

impl FisRegH2D {
    pub fn new() -> Self {
        FisRegH2D {
            fis_type: FIS_TYPE_REG_H2D,
            pmport_c: 0x80, // Command bit
            command: 0,
            feature_lo: 0,
            lba0: 0, lba1: 0, lba2: 0,
            device: 0, // IDENTIFY usa 0; los comandos LBA48 lo ponen en con_lba48
            lba3: 0, lba4: 0, lba5: 0,
            feature_hi: 0,
            count_lo: 0, count_hi: 0,
            icc: 0, control: 0,
            aux: [0; 4],
        }
    }

    /// Rellena LBA de 48 bits y cuenta de sectores (1..65536).
    pub fn set_lba48(&mut self, lba: u64, count: u16) {
        self.device = 1 << 6; // Modo LBA
        self.lba0 = (lba & 0xFF) as u8;
        self.lba1 = ((lba >> 8) & 0xFF) as u8;
        self.lba2 = ((lba >> 16) & 0xFF) as u8;
        self.lba3 = ((lba >> 24) & 0xFF) as u8;
        self.lba4 = ((lba >> 32) & 0xFF) as u8;
        self.lba5 = ((lba >> 40) & 0xFF) as u8;
        self.count_lo = (count & 0xFF) as u8;
        self.count_hi = ((count >> 8) & 0xFF) as u8;
    }
}

// Entrada en la Physical Region Descriptor Table (PRDT)
#[repr(C, packed)]
#[derive(Clone, Copy, Debug)]
pub struct HbaPrdtEntry {
    pub dba: u32,
    pub dbau: u32,
    pub rsv0: u32,
    pub dbc_i: u32, // bit 0-21: byte count, bit 31: Interrupt on completion
}

// Cabecera de la lista de comandos (Command Header)
#[repr(C, packed)]
#[derive(Clone, Copy, Debug)]
pub struct HbaCmdHeader {
    pub flags: u16,   // CFL (5 bits), A, W, P, R, B, C, R, PMP
    pub prdtl: u16,   // PRDT length
    pub prdbc: u32,   // PRD byte count
    pub ctba: u32,    // Command Table Base Address (128 B alineada)
    pub ctbau: u32,   // Upper 32-bits
    pub rsv: [u32; 4],
}

/// Estado observado de un puerto SATA (todo procede de PxSSTS/PxSIG/PxCMD y del
/// IDENTIFY DEVICE del propio disco).
#[derive(Clone, Copy)]
pub struct AhciPort {
    pub number: u8,
    pub implemented: bool,
    pub present: bool,
    pub sig: u32,
    pub det: u8,
    pub speed_gen: u8,
    pub es_atapi: bool,
    pub model: [u8; 40],
    pub serial: [u8; 20],
    pub firmware: [u8; 8],
    pub lba48_sectors: u64,
    pub supports_lba48: bool,
    pub supports_dma: bool,
    pub command_slots: u32,
    pub reads: u64,
    pub writes: u64,
    pub bytes_transferred: u64,
    pub errors: u64,
    pub round_trip_ok: bool,
}

impl AhciPort {
    pub const fn empty(number: u8) -> Self {
        Self {
            number,
            implemented: false,
            present: false,
            sig: 0,
            det: 0,
            speed_gen: 0,
            es_atapi: false,
            model: [0; 40],
            serial: [0; 20],
            firmware: [0; 8],
            lba48_sectors: 0,
            supports_lba48: false,
            supports_dma: false,
            command_slots: 0,
            reads: 0,
            writes: 0,
            bytes_transferred: 0,
            errors: 0,
            round_trip_ok: false,
        }
    }
}

pub struct AhciController {
    pub abar: u64,
    pub num_ports: u32,
    pub ports_implemented: u32,
    pub is_enabled: bool,
    pub is_hardware_present: bool,
    pub cap: u32,
    pub cap2: u32,
    pub version: u32,
    pub vendor_id: u16,
    pub device_id: u16,
    pub pci_bus: u8,
    pub pci_device: u8,
    pub pci_function: u8,
    pub ports: [AhciPort; MAX_PORTS],
    pub active_disk: i8, // índice del primer puerto SATA con disco identificado
    pub probing: bool,
    pub probed_once: bool,
    pub cmd_list: DmaBuffer,
    pub fis_base: DmaBuffer,
    pub cmd_table: DmaBuffer,
    pub data: DmaBuffer,
    pub identify: DmaBuffer,
    // Contadores de comandos realmente emitidos al HBA
    pub commands_issued: u64,
    pub timeouts: u64,
}

/// Copia texto ATA (palabras de 16 bits con bytes intercambiados y relleno).
fn copy_ata_text(source: &[u8], dest: &mut [u8]) {
    let mut n = 0;
    for pair in source.chunks(2) {
        if pair.len() < 2 || n >= dest.len() { break; }
        dest[n] = pair[1];
        if n + 1 < dest.len() { dest[n + 1] = pair[0]; }
        n += 2;
    }
}

fn text(field: &[u8]) -> &str {
    let end = field.iter().position(|&c| c == 0).unwrap_or(field.len());
    core::str::from_utf8(&field[..end]).unwrap_or("").trim()
}

fn write_text(field: &[u8]) {
    for &c in field {
        if c == 0 { break; }
        if c >= 0x20 && c < 0x7F { serial::write_byte(c); }
    }
}

pub static GLOBAL_AHCI: Spinlock<AhciController> = Spinlock::new(AhciController::empty());

pub fn ahci_init() {
    let mut ctrl = GLOBAL_AHCI.lock();
    if ctrl.probing || ctrl.is_hardware_present {
        return;
    }
    ctrl.probing = true;
    serial::write_str("[AHCI] Buscando controlador AHCI SATA en el bus PCI...\n");
    let found = ctrl.scan_pci();
    if found {
        ctrl.init_controller();
    } else {
        serial::write_str("[AHCI] Controlador AHCI no presente (modo IDE ATA activo por defecto)\n");
    }
    ctrl.probing = false;
    ctrl.probed_once = true;
}

// ── Disco SATA como `BlockDevice` ──────────────────────────────────────────
//
// Hasta 2.0.0 el controlador AHCI sólo se usaba en el ensayo de silicio: los
// discos SATA no entraban en el registro, así que una VM con el disco en un
// controlador SATA (lo habitual en VirtualBox) arrancaba portix.img sin raíz
// ext2. Cada puerto con disco identificado se registra como dispositivo `Ata`
// (para el resto del núcleo es un disco más). Las transferencias van por el
// búfer DMA del controlador (4 KiB), en tramos de 8 sectores.

use crate::drivers::storage::ata::{AtaError, DriveId, DriveInfo, DriveType};

pub struct AhciDisk {
    port: usize,
    info: DriveInfo,
}

const SPAN_SECTORS: usize = 8;

impl AhciDisk {
    fn transfer(&mut self, lba: u64, count: usize, read: Option<&mut [u8]>, write: Option<&[u8]>) -> Result<(), AtaError> {
        match lba.checked_add(count as u64) {
            Some(end) if end <= self.info.total_sectors => {}
            _ => return Err(AtaError::OutOfRange),
        }
        let _io = crate::drivers::storage::traits::IO_LOCK.lock();
        let mut c = GLOBAL_AHCI.lock();
        let prev = c.active_disk;
        c.active_disk = self.port as i8;
        let mut r = Ok(());
        let mut done = 0usize;
        let mut read = read;
        while done < count {
            let n = (count - done).min(SPAN_SECTORS);
            let range = done * 512..(done + n) * 512;
            let ok = if let Some(buf) = read.as_deref_mut() {
                c.read_blocks(lba + done as u64, n as u16, &mut buf[range])
            } else if let Some(buf) = write {
                c.write_blocks(lba + done as u64, n as u16, &buf[range])
            } else { true };
            if !ok {
                c.ports[self.port].errors += 1;
                r = Err(AtaError::DriveFault);
                break;
            }
            done += n;
        }
        c.active_disk = prev;
        r
    }
}

impl crate::drivers::storage::traits::BlockDevice for AhciDisk {
    fn read_sectors(&mut self, lba: u64, count: usize, buf: &mut [u8]) -> Result<(), AtaError> {
        if buf.len() < count * 512 { return Err(AtaError::BadBuffer); }
        self.transfer(lba, count, Some(buf), None)
    }
    fn write_sectors(&mut self, lba: u64, count: usize, buf: &[u8]) -> Result<(), AtaError> {
        if buf.len() < count * 512 { return Err(AtaError::BadBuffer); }
        self.transfer(lba, count, None, Some(buf))
    }
    fn flush_cache(&mut self) -> Result<(), AtaError> { Ok(()) }
    fn total_sectors(&self) -> u64 { self.info.total_sectors }
    fn device_info(&self) -> DriveInfo { self.info }
}

/// Discos SATA identificados por `ahci_init`, listos para el registro.
pub fn sata_disks() -> alloc::vec::Vec<AhciDisk> {
    let c = GLOBAL_AHCI.lock();
    let mut v = alloc::vec::Vec::new();
    if !c.is_hardware_present { return v; }
    for p in 0..MAX_PORTS {
        let pu = &c.ports[p];
        if !pu.present || pu.es_atapi || pu.lba48_sectors == 0 { continue; }
        let mut model = [b' '; 40];
        for (i, &b) in pu.model.iter().enumerate() { model[i] = if b == 0 { b' ' } else { b }; }
        let mut serial = [b' '; 20];
        for (i, &b) in pu.serial.iter().enumerate() { serial[i] = if b == 0 { b' ' } else { b }; }
        let mut firmware = [b' '; 8];
        for (i, &b) in pu.firmware.iter().enumerate() { firmware[i] = if b == 0 { b' ' } else { b }; }
        v.push(AhciDisk {
            port: p,
            info: DriveInfo {
                id: DriveId::Primary0,
                kind: DriveType::Ata,
                total_sectors: pu.lba48_sectors,
                capacity_mib: pu.lba48_sectors / 2048,
                lba48: pu.supports_lba48,
                model,
                firmware,
                serial,
                dma_mode: 0,
            },
        });
    }
    v
}
