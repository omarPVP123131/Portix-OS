// kernel/src/drivers/storage/nvme.rs — Controlador NVM Express (NVMe) PCIe Bare-Metal
//
// IMPLEMENTACIÓN REAL: este driver ya no describe el NVMe, LO OPERA.
//   * escaneo PCI del controlador (clase 0x01/0x08/0x02);
//   * RESET del controlador por registro (CC.EN = 0 → espera CSTS.RDY = 0) y
//     arranque de la lógica NVM (CC.EN = 1 → espera CSTS.RDY = 1);
//   * colas de administración ASQ/ACQ y cola de E/S creadas por comandos NVMe;
//   * IDENTIFY CONTROLLER (0x06, CNS=1) → número de serie, modelo, firmware y
//     MQES/MPSMIN leídos DEL SILICIO, no de constantes;
//   * IDENTIFY NAMESPACE (0x06, CNS=0, NSID=1) → NSZE (número real de bloques) y
//     LBADS (tamaño de bloque) con los que se calcula la capacidad;
//   * LECTURA (0x02) y ESCRITURA (0x01) DE BLOQUES por DMA con PRP1 + lista PRP,
//     esperando la completación por el Phase Tag de la cola de completación.
//   * [T-209] DISCO DE BLOQUES: cada namespace activo (lista CNS=2, hasta
//     NVME_MAX_ESPACIOS) es un `BlockDevice` del registro (`NvmeDisk`), con
//     nombre `nvme<c>n<n>` en /dev y /proc/diskstats. El contrato habla en
//     sectores de 512; en un namespace de 4096 B el driver traduce: las partes
//     de un bloque se leen enteras y las escrituras parciales se hacen con
//     lectura, modificación y escritura del bloque (contadas en /proc/nvme).
//     Así una ext2 de bloques de 1 KiB sirve en un disco de 4 KiB, que Linux
//     no monta. Se sigue esperando por sondeo con una sola cola de E/S (las
//     interrupciones MSI-X y las colas por CPU son T-213).
//
// Sin hardware presente, ningún dato se inventa: las lecturas y escrituras
// devuelven error y la telemetría declara el silicio ausente.
#![allow(dead_code)]

use alloc::format;
use alloc::string::String;
use crate::arch::Spinlock;
use crate::drivers::mmio::{self, DmaBuffer};
use crate::drivers::serial;
use crate::drivers::bus::pci::{pci_read32, pci_write16};

// Submódulos separados de este fichero (T-263); se reexportan enteros.
mod init;
mod io;

pub const NVME_PCI_CLASS: u8 = 0x01;
pub const NVME_PCI_SUBCLASS: u8 = 0x08;
pub const NVME_PCI_PROGIF: u8 = 0x02;

// Offsets de Registros MMIO del Controlador NVMe
pub const NVME_REG_CAP: usize = 0x0000;    // Controller Capabilities (64 bits)
pub const NVME_REG_VS: usize = 0x0008;     // Version (32 bits)
pub const NVME_REG_INTMS: usize = 0x000C;  // Interrupt Mask Set
pub const NVME_REG_INTMC: usize = 0x0010;  // Interrupt Mask Clear
pub const NVME_REG_CC: usize = 0x0014;     // Controller Configuration (32 bits)
pub const NVME_REG_CSTS: usize = 0x001C;   // Controller Status (32 bits)
pub const NVME_REG_AQA: usize = 0x0024;    // Admin Queue Attributes (32 bits)
pub const NVME_REG_ASQ: usize = 0x0028;    // Admin Submission Queue Base Address
pub const NVME_REG_ACQ: usize = 0x0030;    // Admin Completion Queue Base Address
pub const NVME_DOORBELL_BASE: usize = 0x1000;

// Bits de Control en Controller Configuration (CC)
pub const NVME_CC_EN: u32 = 1 << 0;
pub const NVME_CC_CSS_NVM: u32 = 0 << 4;
pub const NVME_CC_MPS_4K: u32 = 0 << 7;
pub const NVME_CC_IOSQES: u32 = 6 << 16;   // Entradas de 64 bytes (2^6)
pub const NVME_CC_IOCQES: u32 = 4 << 20;   // Entradas de 16 bytes (2^4)
pub const NVME_CSTS_RDY: u32 = 1 << 0;
pub const NVME_CSTS_CFS: u32 = 1 << 1;

// Códigos de operación del juego de comandos NVM
pub const NVME_ADMIN_CREATE_SQ: u8 = 0x01;
pub const NVME_ADMIN_DELETE_SQ: u8 = 0x00;
pub const NVME_ADMIN_CREATE_CQ: u8 = 0x05;
pub const NVME_ADMIN_IDENTIFY: u8 = 0x06;
pub const NVME_IO_FLUSH: u8 = 0x00;
pub const NVME_IO_WRITE: u8 = 0x01;
pub const NVME_IO_READ: u8 = 0x02;

/// [T-209] Namespaces que se registran como discos (el resto se ignora).
pub const NVME_MAX_NAMESPACES: usize = 4;

/// Entrada de la cola de completación (16 bytes, layout NVMe 1.4).
#[derive(Clone, Copy, Debug)]
pub struct NvmeCompletionQueueEntry {
    pub dw0: u32,           // Resultado específico del comando
    pub reserved: u32,
    pub sq_head: u16,       // Submission Queue Head Pointer
    pub sq_id: u16,         // Submission Queue Identifier
    pub cid: u16,           // Command Identifier
    pub status: u16,        // Phase Tag (bit 0) + Status Field (bits 1..15)
}

impl NvmeCompletionQueueEntry {
    pub const fn empty() -> Self {
        Self { dw0: 0, reserved: 0, sq_head: 0, sq_id: 0, cid: 0, status: 0 }
    }

    #[inline(always)]
    pub fn phase(&self) -> bool {
        (self.status & 1) != 0
    }

    #[inline(always)]
    pub fn is_success(&self) -> bool {
        ((self.status >> 1) & 0x7FFF) == 0
    }

    #[inline(always)]
    pub fn phase_status(&self) -> u16 {
        self.status >> 1
    }
}

pub const NVME_ADMIN_QUEUE_ENTRIES: usize = 64;
pub const NVME_IO_QUEUE_ENTRIES: usize = 256;

/// Número máximo de bloques por comando en un solo PRP (PRP1 + 128 entradas de lista).
pub const NVME_MAX_BLOCKS_PER_CMD: usize = 129;

pub struct NvmeControllerState {
    // ── Identidad PCI ────────────────────────────────────────────────────────
    pub mmio_base: u64,
    pub pci_bus: u8,
    pub pci_device: u8,
    pub pci_function: u8,
    pub vendor_id: u16,
    pub device_id: u16,
    // ── Estado del controlador ───────────────────────────────────────────────
    pub is_hardware_present: bool,
    pub is_initialized: bool,
    pub cap_css_nvm: bool,
    pub cap_mqes: u32,
    pub cap_dstrd: u32,
    pub cap_mpsmin: u32,
    pub ver_major: u16,
    pub ver_minor: u16,
    pub ver_tertiary: u8,
    pub doorbell_stride: u32,
    // ── Silicio identificado (IDENTIFY CONTROLLER) ───────────────────────────
    pub serial_num: [u8; 20],
    pub model_num: [u8; 40],
    pub firmware_rev: [u8; 8],
    // ── Namespace 1 (IDENTIFY NAMESPACE) ────────────────────────────────────
    pub total_namespaces: u32,
    pub nsze_blocks: u64,
    pub sector_size_bytes: u32,
    pub lba_shift: u8,
    pub total_sectors: u64,
    pub capacity_gb: f32,
    /// [T-209] NN de IDENTIFY CONTROLLER (namespaces que admite).
    pub nn: u32,
    /// [T-209] Namespaces activos utilizables: (NSID, bloques, LBADS). Los
    /// campos de arriba (`nsze_blocks`…) son los del primero.
    pub namespaces: [(u32, u64, u8); NVME_MAX_NAMESPACES],
    pub num_namespaces: usize,
    /// [T-209] Traducción a sectores de 512 en namespaces de bloque mayor:
    /// lecturas de una parte de un bloque y escrituras parciales (lectura,
    /// modificación y escritura del bloque entero), y FLUSH enviados.
    pub partial_reads: u64,
    pub rmw_writes: u64,
    pub flushes: u64,
    // ── Colas ────────────────────────────────────────────────────────────────
    pub admin_sq_tail: u16,
    pub admin_cq_head: u16,
    pub admin_cq_phase: bool,
    pub io_sq_tail: u16,
    pub io_cq_head: u16,
    pub io_cq_phase: bool,
    pub cid_seq: u16,
    // ── Contadores medidos (no estimados) ───────────────────────────────────
    pub total_read_ops: u64,
    pub total_write_ops: u64,
    pub total_bytes_read: u64,
    pub total_bytes_written: u64,
    pub last_status: u16,
    pub errors: u64,
    pub admin_cmds: u64,
    pub io_cmds: u64,
    /// Resultado del ensayo de ida y vuelta (escribir + leer + comparar).
    pub round_trip_ok: bool,
    pub round_trip_lba: u64,
    /// Banderas de control interno (no de telemetría).
    pub probing: bool,
    pub probed_once: bool,
    pub admin_sq: DmaBuffer,
    pub admin_cq: DmaBuffer,
    pub io_sq: DmaBuffer,
    pub io_cq: DmaBuffer,
    pub io_data: DmaBuffer,
    pub prp_list: DmaBuffer,
    pub identify_buf: DmaBuffer,
}

impl NvmeControllerState {
    pub const fn new() -> Self {
        Self {
            mmio_base: 0,
            pci_bus: 0,
            pci_device: 0,
            pci_function: 0,
            vendor_id: 0,
            device_id: 0,
            is_hardware_present: false,
            is_initialized: false,
            cap_css_nvm: false,
            cap_mqes: 0,
            cap_dstrd: 0,
            cap_mpsmin: 0,
            ver_major: 0,
            ver_minor: 0,
            ver_tertiary: 0,
            doorbell_stride: 4,
            serial_num: [0; 20],
            model_num: [0; 40],
            firmware_rev: [0; 8],
            total_namespaces: 0,
            // Sin silicio identificado no se declara NI UN bloque de capacidad.
            nsze_blocks: 0,
            sector_size_bytes: 0,
            lba_shift: 0,
            total_sectors: 0,
            capacity_gb: 0.0,
            nn: 0,
            namespaces: [(0, 0, 0); NVME_MAX_NAMESPACES],
            num_namespaces: 0,
            partial_reads: 0,
            rmw_writes: 0,
            flushes: 0,
            admin_sq_tail: 0,
            admin_cq_head: 0,
            admin_cq_phase: true,
            io_sq_tail: 0,
            io_cq_head: 0,
            io_cq_phase: true,
            cid_seq: 0,
            total_read_ops: 0,
            total_write_ops: 0,
            total_bytes_read: 0,
            total_bytes_written: 0,
            last_status: 0,
            errors: 0,
            admin_cmds: 0,
            io_cmds: 0,
            round_trip_ok: false,
            round_trip_lba: 0,
            probing: false,
            probed_once: false,
            admin_sq: DmaBuffer::empty(),
            admin_cq: DmaBuffer::empty(),
            io_sq: DmaBuffer::empty(),
            io_cq: DmaBuffer::empty(),
            io_data: DmaBuffer::empty(),
            prp_list: DmaBuffer::empty(),
            identify_buf: DmaBuffer::empty(),
        }
    }

    // ── Accesos a registros ──────────────────────────────────────────────────
    #[inline(always)]
    fn reg32(&self, off: usize) -> u32 { mmio::mmio_read32(self.mmio_base, off) }
    #[inline(always)]
    fn reg64(&self, off: usize) -> u64 { mmio::mmio_read64(self.mmio_base, off) }
    #[inline(always)]
    fn wr32(&self, off: usize, val: u32) { mmio::mmio_write32(self.mmio_base, off, val) }
    #[inline(always)]
    fn wr64(&self, off: usize, val: u64) { mmio::mmio_write64(self.mmio_base, off, val) }

    /// Timbre de puerta (doorbell) de la cola indicada: SQ es 2*qid, CQ es 2*qid+1.
    fn doorbell(&self, qid: u32, es_cq: bool, value: u32) {
        let idx = (2 * qid + if es_cq { 1 } else { 0 }) as usize;
        let off = NVME_DOORBELL_BASE + idx * self.doorbell_stride as usize;
        mmio::mmio_write32(self.mmio_base, off, value);
    }

    /// Escribe un SQE (16 dwords) en la cola indicada.
    fn write_sqe(&self, queue: &DmaBuffer, idx: u16, sqe: &[u32; 16]) {
        for (i, dw) in sqe.iter().enumerate() {
            let dir = queue.vaddr + (idx as usize) * 64 + i * 4;
            unsafe { core::ptr::write_volatile(dir as *mut u32, *dw) };
        }
    }

    /// Publica el SQE y toca el timbre; después espera la completación.
    /// Devuelve (status_field, dw0) o None si el dispositivo no responde.
    fn send_cmd(&mut self, sqe: &[u32; 16], qid: u32, es_admin: bool) -> Option<(u16, u32)> {
        if es_admin {
            let tail = self.admin_sq_tail;
            self.write_sqe(&self.admin_sq, tail, sqe);
            mmio::barrier();
            self.admin_sq_tail = (tail + 1) % NVME_ADMIN_QUEUE_ENTRIES as u16;
            self.doorbell(qid, false, self.admin_sq_tail as u32);
            self.admin_cmds += 1;

            let head = self.admin_cq_head;
            let phase = self.admin_cq_phase;
            let dir = self.admin_cq.vaddr + (head as usize) * 16;
            let ok = mmio::mmio_wait(
                || {
                    let st = unsafe { core::ptr::read_volatile((dir + 14) as *const u16) };
                    ((st & 1) != 0) == phase
                },
                20_000_000,
            );
            if !ok {
                self.errors += 1;
                return None;
            }
            let st = unsafe { core::ptr::read_volatile((dir + 14) as *const u16) };
            let dw0 = unsafe { core::ptr::read_volatile(dir as *const u32) };
            self.admin_cq_head = (head + 1) % NVME_ADMIN_QUEUE_ENTRIES as u16;
            if self.admin_cq_head == 0 {
                self.admin_cq_phase = !self.admin_cq_phase;
            }
            self.doorbell(qid, true, self.admin_cq_head as u32);
            let status = st >> 1;
            if status != 0 {
                self.errors += 1;
            }
            Some((status, dw0))
        } else {
            let tail = self.io_sq_tail;
            self.write_sqe(&self.io_sq, tail, sqe);
            mmio::barrier();
            self.io_sq_tail = (tail + 1) % NVME_IO_QUEUE_ENTRIES as u16;
            self.doorbell(qid, false, self.io_sq_tail as u32);
            self.io_cmds += 1;

            let head = self.io_cq_head;
            let phase = self.io_cq_phase;
            let dir = self.io_cq.vaddr + (head as usize) * 16;
            let ok = mmio::mmio_wait(
                || {
                    let st = unsafe { core::ptr::read_volatile((dir + 14) as *const u16) };
                    ((st & 1) != 0) == phase
                },
                20_000_000,
            );
            if !ok {
                self.errors += 1;
                return None;
            }
            let st = unsafe { core::ptr::read_volatile((dir + 14) as *const u16) };
            let dw0 = unsafe { core::ptr::read_volatile(dir as *const u32) };
            self.io_cq_head = (head + 1) % NVME_IO_QUEUE_ENTRIES as u16;
            if self.io_cq_head == 0 {
                self.io_cq_phase = !self.io_cq_phase;
            }
            self.doorbell(qid, true, self.io_cq_head as u32);
            let status = st >> 1;
            if status != 0 {
                self.errors += 1;
            }
            Some((status, dw0))
        }
    }

    fn next_cid(&mut self) -> u16 {
        self.cid_seq = self.cid_seq.wrapping_add(1);
        self.cid_seq
    }

    // ── Inicialización ───────────────────────────────────────────────────────
    pub fn probe_and_init(&mut self) {
        if self.is_initialized || self.probing {
            return;
        }
        self.probing = true;
        if !self.probed_once {
            self.scan_pci();
            self.probed_once = true;
        }
        if self.is_hardware_present {
            if !self.start_controller() {
                serial::write_str("[NVME] El controlador no completó la secuencia de arranque\n");
            }
        }
        self.probing = false;
    }

}

/// Convierte un campo de texto con relleno de espacios en `&str`.
fn text(field: &[u8]) -> &str {
    let end = field.iter().position(|&c| c == 0 || c == b' ').unwrap_or(field.len());
    core::str::from_utf8(&field[..end]).unwrap_or("")
}

fn write_text(field: &[u8]) {
    for &c in field {
        if c == 0 { break; }
        if c >= 0x20 && c < 0x7F {
            serial::write_byte(c);
        }
    }
}

pub static GLOBAL_NVME: Spinlock<NvmeControllerState> = Spinlock::new(NvmeControllerState::new());

pub fn nvme_init() {
    GLOBAL_NVME.lock().probe_and_init();
}

// ── [T-209] Cada namespace, un disco del registro ──────────────────────────

use crate::drivers::storage::ata::{AtaError, DriveId, DriveInfo, DriveType};

/// Un namespace NVMe como `BlockDevice`: sectores de 512, sea cual sea su
/// bloque nativo (ver la cabecera).
pub struct NvmeDisk {
    /// Índice en `namespaces` del controlador.
    index: usize,
    /// Sectores de 512 por bloque nativo (1 en 512 B, 8 en 4096 B).
    factor: u64,
    info: DriveInfo,
}

impl NvmeDisk {
    fn transfer(&mut self, lba: u64, count: usize, mut read: Option<&mut [u8]>, write: Option<&[u8]>) -> Result<(), AtaError> {
        if count == 0 { return Ok(()); }
        match lba.checked_add(count as u64) {
            Some(end) if end <= self.info.total_sectors => {}
            _ => return Err(AtaError::OutOfRange),
        }
        let f = self.factor;
        let bs = (f * 512) as usize;
        // Búfer de un bloque nativo para las partes (fuera de los cerrojos).
        let mut part = if f > 1 { alloc::vec![0u8; bs] } else { alloc::vec::Vec::new() };
        let max_blocks = NVME_MAX_BLOCKS_PER_CMD / f as usize;
        let _io = crate::drivers::storage::traits::IO_LOCK.lock();
        let mut c = GLOBAL_NVME.lock();
        let end = lba + count as u64;
        let mut s = lba;
        while s < end {
            let native = s / f;
            let inside = (s % f) as usize;
            let rest = end - s;
            let from = ((s - lba) * 512) as usize;
            if inside != 0 || rest < f {
                // Una parte de un bloque nativo: se lee entero; si se escribe,
                // se modifica la parte y se escribe entero.
                let n = ((f as usize - inside) as u64).min(rest) as usize;
                let span = inside * 512..(inside + n) * 512;
                if !c.read_ns(self.index, native, 1, &mut part) { return Err(AtaError::DriveFault); }
                if let Some(b) = read.as_deref_mut() {
                    b[from..from + n * 512].copy_from_slice(&part[span]);
                    c.partial_reads += 1;
                } else if let Some(b) = write {
                    part[span].copy_from_slice(&b[from..from + n * 512]);
                    if !c.write_ns(self.index, native, 1, &part) { return Err(AtaError::DriveFault); }
                    c.rmw_writes += 1;
                }
                s += n as u64;
            } else {
                let k = ((rest / f) as usize).min(max_blocks);
                let bytes = k * bs;
                let ok = if let Some(b) = read.as_deref_mut() {
                    c.read_ns(self.index, native, k as u16, &mut b[from..from + bytes])
                } else if let Some(b) = write {
                    c.write_ns(self.index, native, k as u16, &b[from..from + bytes])
                } else { true };
                if !ok { return Err(AtaError::DriveFault); }
                s += k as u64 * f;
            }
        }
        Ok(())
    }
}

impl crate::drivers::storage::traits::BlockDevice for NvmeDisk {
    fn read_sectors(&mut self, lba: u64, count: usize, buf: &mut [u8]) -> Result<(), AtaError> {
        if buf.len() < count * 512 { return Err(AtaError::BadBuffer); }
        self.transfer(lba, count, Some(buf), None)
    }
    fn write_sectors(&mut self, lba: u64, count: usize, buf: &[u8]) -> Result<(), AtaError> {
        if buf.len() < count * 512 { return Err(AtaError::BadBuffer); }
        self.transfer(lba, count, None, Some(buf))
    }
    fn flush_cache(&mut self) -> Result<(), AtaError> {
        let _io = crate::drivers::storage::traits::IO_LOCK.lock();
        if GLOBAL_NVME.lock().flush_ns(self.index) { Ok(()) } else { Err(AtaError::DriveFault) }
    }
    fn total_sectors(&self) -> u64 { self.info.total_sectors }
    fn device_info(&self) -> DriveInfo { self.info }
    fn logical_block(&self) -> u32 { (self.factor * 512) as u32 }
}

/// Namespaces del controlador arrancado, listos para el registro (vacío sin
/// NVMe: nada cambia).
pub fn nvme_disks() -> alloc::vec::Vec<NvmeDisk> {
    let c = GLOBAL_NVME.lock();
    let mut v = alloc::vec::Vec::new();
    if !c.is_initialized { return v; }
    let mut model = [b' '; 40];
    for (i, &b) in c.model_num.iter().enumerate() { model[i] = if b == 0 { b' ' } else { b }; }
    let mut serial = [b' '; 20];
    for (i, &b) in c.serial_num.iter().enumerate() { serial[i] = if b == 0 { b' ' } else { b }; }
    let mut firmware = [b' '; 8];
    for (i, &b) in c.firmware_rev.iter().enumerate() { firmware[i] = if b == 0 { b' ' } else { b }; }
    for (index, &(nsid, nsze, lbads)) in c.namespaces[..c.num_namespaces].iter().enumerate() {
        let factor = 1u64 << (lbads - 9);
        let total = nsze * factor;
        v.push(NvmeDisk {
            index,
            factor,
            info: DriveInfo {
                id: DriveId::Primary0,
                kind: DriveType::Nvme { controller: 0, namespace: nsid },
                total_sectors: total,
                capacity_mib: total / 2048,
                lba48: true,
                model,
                firmware,
                serial,
                dma_mode: 0,
            },
        });
    }
    v
}
