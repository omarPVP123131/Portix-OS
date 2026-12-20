// kernel/src/drivers/bus/xhci.rs — Controlador USB 3.x (xHCI) Bare-Metal
//
// IMPLEMENTACIÓN REAL: el driver habla con el controlador por sus anillos de
// Transferencia/Comando/Evento, no por tablas de constantes.
//   * registro CAPLENGTH/HCIVERSION/HCSPARAMS1-2/HCCPARAMS1/DBOFF/RTSOFF leídos
//     del silicio (número de puertos, slots, tamaño de contexto, AC64);
//   * estado de cada puerto raíz por PORTSC (CCS, PED, velocidad, PLS);
//   * RESET del controlador (USBCMD.HCRST + espera de USBSTS.HCRST/CNR);
//   * configuración de la base de contextos (DCBAAP), anillo de comandos (CRCR
//     con RCS=1) y anillo de eventos con su tabla de segmentos (ERSTSZ/ERSTBA/ERDP);
//   * ENABLE SLOT (opcode 9) y ADDRESS DEVICE (opcode 11) con contextos de slot y
//     de EP0 programados en memoria física;
//   * transferencia de CONTROL por EP0 (SETUP/DATA/STATUS) para leer el
//     DESCRIPTOR DE DISPOSITIVO real del dispositivo conectado;
//   * si el dispositivo es de ALMACENAMIENTO MASIVO (Bulk-Only), se leen sus
//     descriptores de configuración y se ejecuta READ(10) por SCSI sobre el par
//     de endpoints bulk.
//
// Sin dispositivo conectado no se informa de ningún dispositivo.
#![allow(dead_code)]

use alloc::format;
use alloc::string::String;
use crate::arch::Spinlock;
use crate::drivers::mmio::{self, DmaBuffer};
use crate::drivers::serial;
use crate::drivers::bus::pci::{pci_read32, pci_write16};

// Submódulos separados de este fichero (T-263); se reexportan enteros.
mod init;
mod control;
mod bulk;

pub const XHCI_PCI_CLASS: u8 = 0x0C;
pub const XHCI_PCI_SUBCLASS: u8 = 0x03;
pub const XHCI_PCI_PROGIF: u8 = 0x30;

// Registros del espacio de capacidad del host
pub const XHCI_REG_CAPLENGTH: usize = 0x00;
pub const XHCI_REG_HCIVERSION: usize = 0x02;
pub const XHCI_REG_HCSPARAMS1: usize = 0x04;
pub const XHCI_REG_HCSPARAMS2: usize = 0x08;
pub const XHCI_REG_HCCPARAMS1: usize = 0x10;
pub const XHCI_REG_DBOFF: usize = 0x14;
pub const XHCI_REG_RTSOFF: usize = 0x18;
pub const XHCI_REG_HCCPARAMS2: usize = 0x1C;

// Capacidades del controlador
pub const XHCI_HCSPARAMS1_MAXSLOTS: u32 = 0xFF;
pub const XHCI_HCSPARAMS1_MAXINTRS: u32 = 0x7FF << 8;
pub const XHCI_HCSPARAMS1_MAXPORTS: u32 = 0xFF << 24;
pub const XHCI_HCCPARAMS1_AC64: u32 = 1 << 0;
pub const XHCI_HCCPARAMS1_CSZ: u32 = 1 << 2;

// Registros operativos (desde mmio_base + CAPLENGTH)
pub const XHCI_OP_USBCMD: usize = 0x00;
pub const XHCI_OP_USBSTS: usize = 0x04;
pub const XHCI_OP_PAGESIZE: usize = 0x08;
pub const XHCI_OP_DNCTRL: usize = 0x14;
pub const XHCI_OP_CRCR: usize = 0x18;
pub const XHCI_OP_DCBAAP: usize = 0x30;
pub const XHCI_OP_CONFIG: usize = 0x38;

pub const XHCI_CMD_RS: u32 = 1 << 0;
pub const XHCI_CMD_HCRST: u32 = 1 << 1;
pub const XHCI_CMD_INTE: u32 = 1 << 2;
pub const XHCI_STS_HCH: u32 = 1 << 0;
pub const XHCI_STS_CNR: u32 = 1 << 11;
pub const XHCI_STS_HCRST: u32 = 1 << 7;

pub const XHCI_PORTSC_CCS: u32 = 1 << 0;
pub const XHCI_PORTSC_PED: u32 = 1 << 1;
pub const XHCI_PORTSC_PLS_MASK: u32 = 0xF << 5;
pub const XHCI_PORTSC_SPEED_MASK: u32 = 0xF << 10;
pub const XHCI_PORTSC_PR: u32 = 1 << 4;
pub const XHCI_PORTSC_W1C: u32 = 0x00FE_0000; // CSC..CEC

// Tipos de TRB
pub const TRB_NORMAL: u32 = 1;
pub const TRB_SETUP_STAGE: u32 = 2;
pub const TRB_DATA_STAGE: u32 = 3;
pub const TRB_STATUS_STAGE: u32 = 4;
pub const TRB_LINK: u32 = 6;
pub const TRB_ENABLE_SLOT: u32 = 9;
pub const TRB_ADDRESS_DEVICE: u32 = 11;
pub const TRB_CONFIGURE_ENDPOINT: u32 = 12;
pub const TRB_EVENT_TRANSFER: u32 = 32;
pub const TRB_EVENT_CMD_COMPLETE: u32 = 33;
pub const TRB_EVENT_PORT_STATUS: u32 = 34;

/// Un puerto raíz con su estado LEÍDO de PORTSC.
#[derive(Clone, Copy)]
pub struct XhciPort {
    pub number: u8,
    pub connected: bool,
    pub enabled: bool,
    pub pls: u8,
    pub speed: u8,
    pub speed_id: u8,
}

impl XhciPort {
    pub const fn empty(n: u8) -> Self {
        Self { number: n, connected: false, enabled: false, pls: 0, speed: 0, speed_id: 0 }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct UsbHidKeyboardReport {
    pub modifier_keys: u8,
    pub reserved: u8,
    pub keycodes: [u8; 6],
}

#[derive(Clone, Copy, Debug)]
pub struct UsbHidMouseReport {
    pub buttons: u8,
    pub delta_x: i8,
    pub delta_y: i8,
    pub wheel: i8,
}

pub struct XhciController {
    pub mmio_base: u64,
    pub op_offset: usize,
    pub db_offset: usize,
    pub rt_offset: usize,
    pub cap_length: u8,
    pub hci_version: u16,
    pub max_slots: u8,
    pub max_ports: u8,
    pub max_intrs: u16,
    pub ctx_size: usize,
    pub ac64: bool,
    pub is_running: bool,
    pub is_hardware_present: bool,
    pub ports: [XhciPort; 32],
    pub root_port: u8,
    pub speed_id: u8,
    // Slot y dispositivo direccionado
    pub slot_id: u8,
    pub usb_address: u8,
    pub slot_enabled: bool,
    pub ep0_configured: bool,
    // Descriptores LEÍDOS del dispositivo
    pub desc_device: [u8; 18],
    pub desc_device_ok: bool,
    pub desc_config: [u8; 512],
    pub desc_config_len: u16,
    pub desc_config_ok: bool,
    pub vid: u16,
    pub pid: u16,
    pub bcd_usb: u16,
    pub num_configs: u8,
    pub class: u8,
    pub subclass: u8,
    pub protocol: u8,
    // Almacenamiento masivo (si el descriptor lo declara)
    pub es_mass_storage: bool,
    pub bulk_in_ep: u8,
    pub bulk_out_ep: u8,
    pub bulk_in_maxpkt: u16,
    pub bulk_out_maxpkt: u16,
    pub capacity_sectors: u64,
    pub round_trip_ok: bool,
    pub round_trip_lba: u32,
    // Campos que consume la interfaz (semántica real ahora)
    pub mass_storage_attached: bool,
    pub mass_storage_capacity_sectors: u64,
    pub connected_ports: u32,
    pub hotplug_events_count: u32,
    pub automount_active: bool,
    pub mount_path: [u8; 32],
    pub device_node: [u8; 16],
    pub sectors_transferred: u64,
    pub commands: u64,
    pub errors: u64,
    pub probing: bool,
    // Buffers DMA del controlador
    pub dcbaa: DmaBuffer,
    pub cmd_ring: DmaBuffer,
    pub evt_ring: DmaBuffer,
    pub erst: DmaBuffer,
    pub input_ctx: DmaBuffer,
    pub output_ctx: DmaBuffer,
    pub trb_buf: DmaBuffer,
    pub data_buf: DmaBuffer,
    pub desc_buf: DmaBuffer,
    // Carreras de los anillos
    pub cmd_cycle: bool,
    pub cmd_enqueue: usize,
    pub evt_cycle: bool,
    pub evt_dequeue: usize,
    // Anillos de transferencia: cada endpoint tiene el suyo, y el ciclo se
    // invierte al dar la vuelta. Reutilizar el índice 0 sin llevar la cuenta
    // deja al controlador desincronizado del anillo (deja de ver TRBs).
    pub ep0_idx: usize,
    pub ep0_cycle: bool,
    pub bulk_in_ring: DmaBuffer,
    pub bulk_out_ring: DmaBuffer,
    pub bulk_in_idx: usize,
    pub bulk_in_cycle: bool,
    pub bulk_out_idx: usize,
    pub bulk_out_cycle: bool,
    /// Device Context Index real de cada endpoint (2*EP + sentido), tal como
    /// los declara el descriptor de interfaz: no siempre EP1=OUT y EP2=IN.
    pub dci_in: u8,
    pub dci_out: u8,
}

impl XhciController {
    pub const fn empty() -> Self {
        XhciController {
            mmio_base: 0,
            op_offset: 0,
            db_offset: 0,
            rt_offset: 0,
            cap_length: 0,
            hci_version: 0,
            max_slots: 0,
            max_ports: 0,
            max_intrs: 0,
            ctx_size: 32,
            ac64: false,
            is_running: false,
            is_hardware_present: false,
            ports: [
                XhciPort::empty(0), XhciPort::empty(1), XhciPort::empty(2), XhciPort::empty(3),
                XhciPort::empty(4), XhciPort::empty(5), XhciPort::empty(6), XhciPort::empty(7),
                XhciPort::empty(8), XhciPort::empty(9), XhciPort::empty(10), XhciPort::empty(11),
                XhciPort::empty(12), XhciPort::empty(13), XhciPort::empty(14), XhciPort::empty(15),
                XhciPort::empty(16), XhciPort::empty(17), XhciPort::empty(18), XhciPort::empty(19),
                XhciPort::empty(20), XhciPort::empty(21), XhciPort::empty(22), XhciPort::empty(23),
                XhciPort::empty(24), XhciPort::empty(25), XhciPort::empty(26), XhciPort::empty(27),
                XhciPort::empty(28), XhciPort::empty(29), XhciPort::empty(30), XhciPort::empty(31),
            ],
            root_port: 0,
            speed_id: 0,
            slot_id: 0,
            usb_address: 0,
            slot_enabled: false,
            ep0_configured: false,
            desc_device: [0; 18],
            desc_device_ok: false,
            desc_config: [0; 512],
            desc_config_len: 0,
            desc_config_ok: false,
            vid: 0,
            pid: 0,
            bcd_usb: 0,
            num_configs: 0,
            class: 0,
            subclass: 0,
            protocol: 0,
            es_mass_storage: false,
            bulk_in_ep: 0,
            bulk_out_ep: 0,
            bulk_in_maxpkt: 0,
            bulk_out_maxpkt: 0,
            capacity_sectors: 0,
            round_trip_ok: false,
            round_trip_lba: 0,
            mass_storage_attached: false,
            mass_storage_capacity_sectors: 0,
            connected_ports: 0,
            hotplug_events_count: 0,
            automount_active: false,
            mount_path: *b"/media/usb0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0",
            device_node: *b"/dev/sdb\0\0\0\0\0\0\0\0",
            sectors_transferred: 0,
            commands: 0,
            errors: 0,
            probing: false,
            dcbaa: DmaBuffer::empty(),
            cmd_ring: DmaBuffer::empty(),
            evt_ring: DmaBuffer::empty(),
            erst: DmaBuffer::empty(),
            input_ctx: DmaBuffer::empty(),
            output_ctx: DmaBuffer::empty(),
            trb_buf: DmaBuffer::empty(),
            data_buf: DmaBuffer::empty(),
            desc_buf: DmaBuffer::empty(),
            cmd_cycle: true,
            cmd_enqueue: 0,
            evt_cycle: true,
            evt_dequeue: 0,
            ep0_idx: 0,
            ep0_cycle: true,
            bulk_in_ring: DmaBuffer::empty(),
            bulk_out_ring: DmaBuffer::empty(),
            bulk_in_idx: 0,
            bulk_in_cycle: true,
            bulk_out_idx: 0,
            bulk_out_cycle: true,
            dci_in: 3,
            dci_out: 2,
        }
    }

    // ── Accesos a registros ──────────────────────────────────────────────────
    #[inline(always)]
    fn cap32(&self, off: usize) -> u32 { mmio::mmio_read32(self.mmio_base, off) }
    #[inline(always)]
    fn op32(&self, off: usize) -> u32 { mmio::mmio_read32(self.mmio_base, self.op_offset + off) }
    #[inline(always)]
    fn op_write32(&self, off: usize, val: u32) { mmio::mmio_write32(self.mmio_base, self.op_offset + off, val) }
    #[inline(always)]
    fn op_write64(&self, off: usize, val: u64) { mmio::mmio_write64(self.mmio_base, self.op_offset + off, val) }
    #[inline(always)]
    fn rt32(&self, off: usize) -> u32 { mmio::mmio_read32(self.mmio_base, self.rt_offset + off) }
    #[inline(always)]
    fn rt_write32(&self, off: usize, val: u32) { mmio::mmio_write32(self.mmio_base, self.rt_offset + off, val) }
    #[inline(always)]
    fn rt_write64(&self, off: usize, val: u64) { mmio::mmio_write64(self.mmio_base, self.rt_offset + off, val) }
    #[inline(always)]
    fn port32(&self, port: usize) -> u32 {
        mmio::mmio_read32(self.mmio_base, self.cap_length as usize + 0x400 + port * 0x10)
    }
    #[inline(always)]
    fn port_write32(&self, port: usize, val: u32) {
        mmio::mmio_write32(self.mmio_base, self.cap_length as usize + 0x400 + port * 0x10, val)
    }
    /// Timbre de puerta del anillo de comandos del slot 0 / dispositivo.
    fn doorbell(&self, index: usize, value: u32) {
        mmio::mmio_write32(self.mmio_base, self.db_offset + index * 4, value);
    }

    // ── Anillo de comandos ───────────────────────────────────────────────────
    fn write_trb(&self, ring: &DmaBuffer, idx: usize, p0: u64, status: u32, control: u32) {
        let dir = ring.vaddr + idx * 16;
        unsafe {
            core::ptr::write_volatile(dir as *mut u32, p0 as u32);
            core::ptr::write_volatile((dir + 4) as *mut u32, (p0 >> 32) as u32);
            core::ptr::write_volatile((dir + 8) as *mut u32, status);
            core::ptr::write_volatile((dir + 12) as *mut u32, control);
        }
    }

    /// Encola un TRB de comando y toca el timbre del host.
    fn enqueue_command(&mut self, p0: u64, status: u32, kind: u32, extra: u32) {
        let idx = self.cmd_enqueue;
        let control = kind << 10 | (if self.cmd_cycle { 1 } else { 0 }) | extra;
        self.write_trb(&self.cmd_ring, idx, p0, status, control);
        mmio::barrier();
        self.cmd_enqueue = idx + 1;
        if self.cmd_enqueue >= 255 {
            // La vuelta se cierra con el TRB de enlace; el anillo se reutiliza.
            let ring = self.cmd_ring.clone();
            Self::advance(&mut self.cmd_enqueue, &mut self.cmd_cycle, 256, &ring);
            self.cmd_enqueue = 0;
        }
        self.commands += 1;
        self.doorbell(0, 0);
    }

    /// Espera el siguiente evento del anillo y devuelve (tipo, p0, status, control).
    /// Espera el siguiente evento y devuelve (tipo, p0, status, control).
    ///
    /// Los eventos que NO son el esperado se consumen y se descartan (con su
    /// traza): el controlador intercala eventos de cambio de puerto, de anillo
    /// de host, etc. Antes se devolvía el primero que llegara y quien llamaba lo
    /// tomaba como "el transfer falló", desincronizando el anillo de eventos.
    fn wait_event(&mut self, expected_type: u32, limit: u32) -> Option<(u32, u64, u32, u32)> {
        for _ in 0..16 {
            let dir = self.evt_ring.vaddr + self.evt_dequeue * 16;
            let mut seen = false;
            let _ = mmio::mmio_wait(
                || {
                    let ctrl = unsafe { core::ptr::read_volatile((dir + 12) as *const u32) };
                    let cycle = (ctrl & 1) != 0;
                    if cycle == self.evt_cycle {
                        seen = true;
                        return true;
                    }
                    false
                },
                limit,
            );
            if !seen {
                self.errors += 1;
                return None;
            }
            let p0 = unsafe {
                let lo = core::ptr::read_volatile(dir as *const u32) as u64;
                let hi = core::ptr::read_volatile((dir + 4) as *const u32) as u64;
                lo | (hi << 32)
            };
            let status = unsafe { core::ptr::read_volatile((dir + 8) as *const u32) };
            let control = unsafe { core::ptr::read_volatile((dir + 12) as *const u32) };
            let kind = (control >> 10) & 0x3F;
            // Avanzar el desencolador del anillo de eventos.
            self.evt_dequeue += 1;
            if self.evt_dequeue >= 64 {
                self.evt_dequeue = 0;
                self.evt_cycle = !self.evt_cycle;
            }
            // Publicar el nuevo desencolador (ERDP con EHB para desenmascarar).
            let erdp = self.evt_ring.paddr + (self.evt_dequeue * 16) as u64;
            self.rt_write64(0x20 + 0x18, erdp | 0x08);
            if expected_type == 0 || kind == expected_type {
                return Some((kind, p0, status, control));
            }
            serial::write_str("[USB-XHCI] Evento intercalado tipo=");
            serial::write_u32(kind);
            serial::write_str(" (se descarta y se sigue esperando)\n");
        }
        self.errors += 1;
        None
    }

    /// Espera un evento de completación de comando y devuelve el código.
    fn complete_command(&mut self) -> Option<(u8, u8)> {
        for _ in 0..4 {
            match self.wait_event(TRB_EVENT_CMD_COMPLETE, 8_000_000) {
                Some((TRB_EVENT_CMD_COMPLETE, _, state, control)) => {
                    // El código de completación está en el dword de estado
                    // (dw2, bits 31:24) y el Slot ID en dw3 (bits 31:24).
                    // Leerlo de dw3 devolvía el slot y hacía pasar por buenos
                    // comandos que en realidad habían fallado.
                    let code = ((state >> 24) & 0xFF) as u8;
                    let slot = ((control >> 24) & 0xFF) as u8;
                    return Some((slot, code));
                }
                Some(_) => continue,
                None => return None,
            }
        }
        None
    }

    // ── Arranque del controlador ─────────────────────────────────────────────
    pub fn probe_and_init(&mut self) {
        if self.probing || self.is_running {
            return;
        }
        self.probing = true;
        if !self.is_hardware_present {
            self.scan_pci();
        }
        if self.is_hardware_present {
            self.init_controller();
        } else {
            serial::write_str("[USB-XHCI] Sin controlador xHCI en el bus PCI\n");
        }
        self.probing = false;
    }

}

fn write_text(field: &[u8]) {
    for &c in field {
        if c == 0 { break; }
        if c >= 0x20 && c < 0x7F { serial::write_byte(c); }
    }
}

pub static XHCI_DEV: Spinlock<XhciController> = Spinlock::new(XhciController::empty());

pub fn xhci_init() {
    XHCI_DEV.lock().probe_and_init();
}
