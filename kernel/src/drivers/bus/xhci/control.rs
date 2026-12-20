//! Transferencias de control, descriptores y arranque del almacenamiento masivo.
//!
//! Separado de `drivers/bus/xhci.rs` sin cambios en el código (T-263).

use super::*;

impl XhciController {
    /// Escribe un TRB en un anillo concreto en la posición indicada.
    pub(super) fn write_trb_in_ring(&self, ring: &DmaBuffer, idx: usize, cycle: bool, p0: u64, status: u32, kind: u32, extra: u32) {
        let control = (kind << 10) | (if cycle { 1 } else { 0 }) | extra;
        self.write_trb(ring, idx, p0, status, control);
    }

    /// Escribe el TRB de enlace (Link) del final de un anillo con el ciclo de la
    /// vuelta que se acaba de llenar. Al seguirlo, el controlador invierte su
    /// ciclo y vuelve al principio: así el anillo es circular de verdad. Sin
    /// este TRB el controlador se sale del anillo y deja de responder.
    /// Avanza el índice de un anillo; al dar la vuelta cierra la vuelta con el
    /// TRB de enlace y conmuta el ciclo del productor.
    pub(super) fn advance(idx: &mut usize, cycle: &mut bool, total: usize, ring: &DmaBuffer) {
        *idx += 1;
        if *idx >= total - 1 {
            let control = (TRB_LINK << 10) | (1 << 1) | (if *cycle { 1 } else { 0 });
            // Se escribe el enlace con el ciclo de la vuelta que termina.
            let dir = ring.vaddr + (total - 1) * 16;
            unsafe {
                core::ptr::write_volatile(dir as *mut u32, ring.paddr as u32);
                core::ptr::write_volatile((dir + 4) as *mut u32, (ring.paddr >> 32) as u32);
                core::ptr::write_volatile((dir + 8) as *mut u32, 0);
                core::ptr::write_volatile((dir + 12) as *mut u32, control);
            }
            *idx = 0;
            *cycle = !*cycle;
        }
    }

    /// Transferencia de control por EP0 (SETUP + DATA + STATUS) sobre el anillo
    /// de transferencia del endpoint, que avanza transferencia a transferencia:
    /// así el controlador siempre encuentra TRBs nuevos con el ciclo correcto.
    fn control_transfer(
        &mut self,
        bm_request_type: u8,
        b_request: u8,
        w_value: u16,
        w_index: u16,
        data: &mut [u8],
        es_in: bool,
    ) -> bool {
        const TRBS_EP0: usize = 256; // 4096 B / 16
        let setup = (bm_request_type as u64)
            | ((b_request as u64) << 8)
            | ((w_value as u64) << 16)
            | ((w_index as u64) << 32)
            | ((data.len() as u64) << 48);
        let trt: u32 = if data.is_empty() { 0 } else if es_in { 3 } else { 2 };
        self.write_trb_in_ring(&self.trb_buf.clone(), self.ep0_idx, self.ep0_cycle, setup, 8,
                                 TRB_SETUP_STAGE, (1 << 6) | (trt << 16));
        let ep0_ring = self.trb_buf.clone();
        Self::advance(&mut self.ep0_idx, &mut self.ep0_cycle, TRBS_EP0, &ep0_ring);
        if !data.is_empty() {
            self.write_trb_in_ring(&self.trb_buf.clone(), self.ep0_idx, self.ep0_cycle,
                                     self.desc_buf.paddr, data.len() as u32,
                                     TRB_DATA_STAGE, (es_in as u32) << 16);
            let ep0_ring = self.trb_buf.clone();
        Self::advance(&mut self.ep0_idx, &mut self.ep0_cycle, TRBS_EP0, &ep0_ring);
        }
        self.write_trb_in_ring(&self.trb_buf.clone(), self.ep0_idx, self.ep0_cycle, 0, 0,
                                 TRB_STATUS_STAGE, (1 << 5)
                                     | (if es_in { 0 } else { 1 << 16 }));
        let ep0_ring = self.trb_buf.clone();
        Self::advance(&mut self.ep0_idx, &mut self.ep0_cycle, TRBS_EP0, &ep0_ring);
        mmio::barrier();
        // La puerta del dispositivo es su Slot ID; el objetivo es el DCI del
        // endpoint (EP0 = 1).
        let door = self.slot_id as usize;
        self.doorbell(door, 1);

        match self.wait_event(TRB_EVENT_TRANSFER, 8_000_000) {
            Some((TRB_EVENT_TRANSFER, _, status, _control)) => {
                let code = ((status >> 24) & 0xFF) as u8;
                let residual = (status & 0x00FF_FFFF) as usize;
                if code != 1 {
                    serial::write_str("[USB-XHCI] Transferencia de control: código ");
                    serial::write_u32(code as u32);
                    serial::write_str("\n");
                    self.errors += 1;
                    return false;
                }
                if !data.is_empty() {
                    let nread = data.len().saturating_sub(residual).min(data.len());
                    mmio::copy_from_dma(&self.desc_buf, &mut data[..nread]);
                }
                true
            }
            _ => {
                self.errors += 1;
                serial::write_str("[USB-XHCI] Transferencia de control sin evento\n");
                false
            }
        }
    }

    /// GET_DESCRIPTOR(DEVICE): los 18 bytes que el dispositivo declara de sí mismo.
    pub(super) fn read_device_descriptor(&mut self) -> bool {
        let mut desc = [0u8; 18];
        if !self.control_transfer(0x80, 0x06, 0x0100, 0, &mut desc, true) {
            return false;
        }
        if desc[0] < 18 || desc[1] != 0x01 {
            serial::write_str("[USB-XHCI] Descriptor de dispositivo no válido\n");
            return false;
        }
        self.desc_device = desc;
        self.desc_device_ok = true;
        self.bcd_usb = u16::from_le_bytes([desc[2], desc[3]]);
        self.class = desc[4];
        self.subclass = desc[5];
        self.protocol = desc[6];
        self.vid = u16::from_le_bytes([desc[8], desc[9]]);
        self.pid = u16::from_le_bytes([desc[10], desc[11]]);
        self.num_configs = desc[17];
        self.hotplug_events_count += 1;
        serial::write_str("[USB-XHCI] DESCRIPTOR de dispositivo: VID:PID=");
        serial::write_hex(self.vid as usize);
        serial::write_str(":");
        serial::write_hex(self.pid as usize);
        serial::write_str(" USB ");
        serial::write_u32((self.bcd_usb >> 8) as u32);
        serial::write_str(".");
        serial::write_u32((self.bcd_usb & 0xFF) as u32);
        serial::write_str(" clase=");
        serial::write_hex(self.class as usize);
        serial::write_str("/");
        serial::write_hex(self.subclass as usize);
        serial::write_str("/");
        serial::write_hex(self.protocol as usize);
        serial::write_str(" configuraciones=");
        serial::write_u32(self.num_configs as u32);
        serial::write_str("\n");
        true
    }

    /// Descriptor de configuración completo y localización de los endpoints bulk.
    pub(super) fn init_mass_storage(&mut self) -> bool {
        // Primero 9 bytes para conocer wTotalLength, después el bloque completo.
        let mut header = [0u8; 9];
        if !self.control_transfer(0x80, 0x06, 0x0200, 0, &mut header, true) {
            serial::write_str("[USB-XHCI] GET_DESCRIPTOR(Configuration) falló\n");
            return false;
        }
        serial::write_str("[USB-XHCI] Configuracion: wTotalLength=");
        serial::write_u32(u16::from_le_bytes([header[2], header[3]]) as u32);
        serial::write_str("\n");
        let total = u16::from_le_bytes([header[2], header[3]]) as usize;
        let total = total.min(512);
        if total < 9 {
            return false;
        }
        let mut conf = [0u8; 512];
        if !self.control_transfer(0x80, 0x06, 0x0200, 0, &mut conf[..total], true) {
            return false;
        }
        self.desc_config[..total].copy_from_slice(&conf[..total]);
        self.desc_config_len = total as u16;
        self.desc_config_ok = true;

        // Recorrer los descriptores buscando la interfaz de almacenamiento
        // masivo (clase 8, subclase 6, protocolo 0x50) y sus endpoints bulk.
        let mut i = 0usize;
        let mut en_mass = false;
        while i + 1 < total {
            let desc_len = conf[i] as usize;
            let kind = conf[i + 1];
            if desc_len < 2 || i + desc_len > total { break; }
            if kind == 0x04 && desc_len >= 9 {
                self.class = conf[i + 5];
                self.subclass = conf[i + 6];
                self.protocol = conf[i + 7];
                en_mass = self.class == 0x08 && self.subclass == 0x06 && (self.protocol == 0x50 || self.protocol == 0x62);
            } else if kind == 0x05 && desc_len >= 7 && en_mass {
                let dir = conf[i + 2] & 0x80 != 0;
                let attr = conf[i + 3] & 0x03;
                let mps = u16::from_le_bytes([conf[i + 4], conf[i + 5]]);
                if attr == 0x02 {
                    if dir {
                        self.bulk_in_ep = conf[i + 2] & 0x0F;
                        self.bulk_in_maxpkt = mps;
                    } else {
                        self.bulk_out_ep = conf[i + 2] & 0x0F;
                        self.bulk_out_maxpkt = mps;
                    }
                }
            }
            i += desc_len;
        }
        if self.bulk_in_ep != 0 && self.bulk_out_ep != 0 {
            self.es_mass_storage = true;
            self.mass_storage_attached = true;
            self.automount_active = true;
            serial::write_str("[USB-XHCI] Interfaz de ALMACENAMIENTO MASIVO: bulk IN=EP");
            serial::write_u32(self.bulk_in_ep as u32);
            serial::write_str(" bulk OUT=EP");
            serial::write_u32(self.bulk_out_ep as u32);
            serial::write_str(" (mps ");
            serial::write_u32(self.bulk_in_maxpkt as u32);
            serial::write_str("/");
            serial::write_u32(self.bulk_out_maxpkt as u32);
            serial::write_str(")\n");
            // Elegir la configuración 1 del dispositivo.
            if self.control_transfer(0x00, 0x09, 1, 0, &mut [], false) {
                serial::write_str("[USB-XHCI] Configuración 1 seleccionada\n");
            }
            self.configure_bulk_endpoints();
            self.read_scsi_capacity();
        } else {
            serial::write_str("[USB-XHCI] El dispositivo no expone almacenamiento masivo\n");
        }
        true
    }

    /// Vuelca el contexto de dispositivo que el controlador mantiene en memoria:
    /// es la prueba de qué aceptó realmente el Configure Endpoint (estado del
    /// endpoint, tipo, tamaño de paquete y puntero de desencolado).
    pub(super) fn dump_output_context(&self) {
        let csz = self.ctx_size;
        let out = self.output_ctx.vaddr;
        // Contexto de slot en el desplazamiento 0; el contexto del endpoint DCI n
        // está en n*csz (el EP0 es el DCI 1).
        let slot = out;
        let dw0 = unsafe { core::ptr::read_volatile(slot as *const u32) };
        serial::write_str("[USB-XHCI] Contexto de salida: slot entradas=");
        serial::write_u32((dw0 >> 27) & 0x1F);
        serial::write_str(" velocidad=");
        serial::write_u32((dw0 >> 20) & 0xF);
        serial::write_str("\n");
        for dci in 1..=4usize {
            let ep = out + csz * dci;
            let e0 = unsafe { core::ptr::read_volatile(ep as *const u32) };
            let e1 = unsafe { core::ptr::read_volatile((ep + 4) as *const u32) };
            let dq = unsafe {
                let lo = core::ptr::read_volatile((ep + 8) as *const u32) as u64;
                let hi = core::ptr::read_volatile((ep + 12) as *const u32) as u64;
                lo | (hi << 32)
            };
            serial::write_str("[USB-XHCI]   DCI ");
            serial::write_u32(dci as u32);
            serial::write_str(": estado=");
            serial::write_u32(e0 & 0x7);
            serial::write_str(" tipo=");
            serial::write_u32((e0 >> 3) & 0x7);
            serial::write_str(" mps=");
            serial::write_u32((e1 >> 16) & 0xFFFF);
            serial::write_str(" DQ=");
            serial::write_hex(dq as usize);
            serial::write_str("\n");
        }
    }
}
