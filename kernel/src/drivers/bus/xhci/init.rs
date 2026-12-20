//! Arranque del controlador xHCI: PCI, anillos, ranura y dirección del dispositivo.
//!
//! Separado de `drivers/bus/xhci.rs` sin cambios en el código (T-263).

use super::*;

impl XhciController {
    pub(super) fn escanear_pci(&mut self) {
        serial::write_str("[USB-XHCI] Buscando controlador USB 3.0 xHCI en el bus PCI...\n");
        for b in 0u8..=1u8 {
            for d in 0u8..32u8 {
                let f0_id = unsafe { pci_read32(b, d, 0, 0) };
                if (f0_id & 0xFFFF) as u16 == 0xFFFF { continue; }
                let f0_hdr = unsafe { crate::drivers::bus::pci::pci_read8(b, d, 0, 0x0E) };
                let max_func = if (f0_hdr & 0x80) != 0 { 8u8 } else { 1u8 };
                for f in 0u8..max_func {
                    let fid = if f == 0 { f0_id } else { unsafe { pci_read32(b, d, f, 0) } };
                    let vid = (fid & 0xFFFF) as u16;
                    if vid == 0xFFFF { continue; }
                    let cls = unsafe { pci_read32(b, d, f, 0x08) };
                    if ((cls >> 24) & 0xFF) as u8 == XHCI_PCI_CLASS
                        && ((cls >> 16) & 0xFF) as u8 == XHCI_PCI_SUBCLASS
                        && ((cls >> 8) & 0xFF) as u8 == XHCI_PCI_PROGIF
                    {
                        let bar0 = unsafe { pci_read32(b, d, f, 0x10) };
                        let bar1 = unsafe { pci_read32(b, d, f, 0x14) };
                        let mmio_base = ((bar1 as u64) << 32) | ((bar0 as u64) & !0xF);
                        let cmd = unsafe { pci_read32(b, d, f, 0x04) } as u16;
                        unsafe { pci_write16(b, d, f, 0x04, cmd | 0x06) };
                        self.mmio_base = mmio_base;
                        // El espacio de capacidad + operativo + puertos + timbres
                        // de un xHCI ocupa varios KiB; se mapea el doble por holgura.
                        self.is_hardware_present = crate::drivers::mmio::mapear_mmio(mmio_base, 0x10000);
                        serial::write_str("[USB-XHCI] Controlador USB 3.0 xHCI detectado en PCI ");
                        serial::write_hex(b as usize);
                        serial::write_str(":");
                        serial::write_hex(d as usize);
                        serial::write_str(" MMIO=");
                        serial::write_hex(mmio_base as usize);
                        serial::write_str("\n");
                        return;
                    }
                }
            }
        }
    }

    pub(super) fn iniciar_controlador(&mut self) -> bool {
        // ── Capacidades del silicio ─────────────────────────────────────────
        let caplen_ver = self.cap32(XHCI_REG_CAPLENGTH);
        self.cap_length = (caplen_ver & 0xFF) as u8;
        self.hci_version = ((caplen_ver >> 16) & 0xFFFF) as u16;
        let hcs1 = self.cap32(XHCI_REG_HCSPARAMS1);
        let hcs2 = self.cap32(XHCI_REG_HCSPARAMS2);
        let hcc1 = self.cap32(XHCI_REG_HCCPARAMS1);
        self.max_slots = (hcs1 & XHCI_HCSPARAMS1_MAXSLOTS) as u8;
        self.max_intrs = ((hcs1 & XHCI_HCSPARAMS1_MAXINTRS) >> 8) as u16;
        self.max_ports = ((hcs1 & XHCI_HCSPARAMS1_MAXPORTS) >> 24) as u8;
        self.ac64 = (hcc1 & XHCI_HCCPARAMS1_AC64) != 0;
        self.ctx_size = if (hcc1 & XHCI_HCCPARAMS1_CSZ) != 0 { 64 } else { 32 };
        self.op_offset = self.cap_length as usize;
        self.db_offset = (self.cap32(XHCI_REG_DBOFF) & !0x3) as usize;
        self.rt_offset = (self.cap32(XHCI_REG_RTSOFF) & !0x1F) as usize;

        serial::write_str("[USB-XHCI] CAPLENGTH=");
        serial::write_u32(self.cap_length as u32);
        serial::write_str(" HCIVERSION=");
        serial::write_u32(self.hci_version as u32 / 0x100);
        serial::write_str(".");
        serial::write_u32(self.hci_version as u32 % 0x100);
        serial::write_str(" MaxSlots=");
        serial::write_u32(self.max_slots as u32);
        serial::write_str(" MaxPuertos=");
        serial::write_u32(self.max_ports as u32);
        serial::write_str(" Contexto=");
        serial::write_u32(self.ctx_size as u32);
        serial::write_str(" B AC64=");
        serial::write_str(if self.ac64 { "si" } else { "no" });
        serial::write_str(" HCSPARAMS2=");
        serial::write_hex(hcs2 as usize);
        serial::write_str("\n");

        // ── Detener y RESETEAR el controlador ───────────────────────────────
        let cmd = self.op32(XHCI_OP_USBCMD);
        self.op_write32(XHCI_OP_USBCMD, cmd & !XHCI_CMD_RS);
        let _ = mmio::mmio_wait(|| (self.op32(XHCI_OP_USBSTS) & XHCI_STS_HCH) != 0, 10_000_000);
        self.op_write32(XHCI_OP_USBCMD, XHCI_CMD_HCRST);
        // [2.1.1] Sin esperar a que HCRST se ponga a 1: el controlador puede
        // completar el reset antes de la primera lectura (QEMU lo hace al
        // instante) y la espera agotaba siempre su límite. La especificación
        // (xHCI 1.2 §4.22.1) sólo pide esperar a que HCRST y CNR vuelvan a 0.
        let reset_ok = mmio::mmio_wait(
            || {
                let sts = self.op32(XHCI_OP_USBSTS);
                (sts & XHCI_STS_HCRST) == 0 && (sts & XHCI_STS_CNR) == 0
            },
            8_000_000,
        );
        serial::write_str("[USB-XHCI] Reset del controlador: ");
        serial::write_str(if reset_ok { "completado" } else { "NO completado" });
        serial::write_str("\n");
        if !reset_ok {
            self.errores += 1;
            return false;
        }

        // ── Memoria de los anillos ──────────────────────────────────────────
        let dcbaa = mmio::dma_alloc(2048, 2048);
        let cmd_ring = mmio::dma_alloc(64 * 16, 4096);
        let evt_ring = mmio::dma_alloc(64 * 16, 4096);
        let erst = mmio::dma_alloc(1024, 1024);
        let input_ctx = mmio::dma_alloc(33 * self.ctx_size, self.ctx_size.max(64));
        let output_ctx = mmio::dma_alloc(32 * self.ctx_size, self.ctx_size.max(64));
        let trb_buf = mmio::dma_alloc(4096, 4096);
        let data_buf = mmio::dma_alloc(4096, 4096);
        let desc_buf = mmio::dma_alloc(4096, 4096);
        let bulk_in_ring = mmio::dma_alloc(16 * 16, 4096);
        let bulk_out_ring = mmio::dma_alloc(16 * 16, 4096);
        match (dcbaa, cmd_ring, evt_ring, erst, input_ctx, output_ctx, trb_buf, data_buf, desc_buf, bulk_in_ring, bulk_out_ring) {
            (Some(a), Some(b), Some(c), Some(d), Some(e), Some(f), Some(g), Some(h), Some(i), Some(j), Some(k)) => {
                self.dcbaa = a; self.cmd_ring = b; self.evt_ring = c; self.erst = d;
                self.input_ctx = e; self.output_ctx = f; self.trb_buf = g;
                self.data_buf = h; self.desc_buf = i;
                self.bulk_in_ring = j; self.bulk_out_ring = k;
            }
            _ => {
                serial::write_str("[USB-XHCI] Sin memoria física contigua para los anillos\n");
                return false;
            }
        }
        // El anillo de comandos termina en un TRB de enlace al inicio (TC=1).
        self.escribir_trb(&self.cmd_ring, 63, self.cmd_ring.paddr, 0, TRB_LINK << 10 | (1 << 1) | 1);

        // Tabla de segmentos del anillo de eventos (1 segmento de 64 TRBs).
        unsafe {
            core::ptr::write_volatile(self.erst.vaddr as *mut u64, self.evt_ring.paddr);
            core::ptr::write_volatile((self.erst.vaddr + 8) as *mut u32, 64);
            core::ptr::write_volatile((self.erst.vaddr + 12) as *mut u32, 0);
        }
        // Interruptor 0: la estructura del interrupter empieza en RTSOFF + 0x20
        // (IMAN 0x00, IMOD 0x04, ERSTSZ 0x08, ERSTBA 0x10, ERDP 0x18). Programar
        // RTSOFF+0x08 directamente escribiría en el registro de índice de fotograma
        // y el anillo de eventos nunca se activaría: ningún evento llegaría jamás.
        const IR0: usize = 0x20;
        self.rt_write32(IR0 + 0x04, 0);            // IMOD: sin moderación
        self.rt_write32(IR0 + 0x00, 0x02);         // IMAN: limpiar IP (W1C)
        self.rt_write32(IR0 + 0x08, 1);            // ERSTSZ: un segmento
        self.rt_write64(IR0 + 0x10, self.erst.paddr);
        self.rt_write64(IR0 + 0x18, self.evt_ring.paddr | 0x08); // ERDP + EHB

        // ── Programar el host ───────────────────────────────────────────────
        self.op_write32(XHCI_OP_CONFIG, (self.max_slots as u32 & 0xFF) | (1 << 8));
        self.op_write64(XHCI_OP_DCBAAP, self.dcbaa.paddr);
        self.op_write64(XHCI_OP_CRCR, self.cmd_ring.paddr | 1); // RCS = 1
        let cmd = self.op32(XHCI_OP_USBCMD);
        self.op_write32(XHCI_OP_USBCMD, cmd | XHCI_CMD_RS);
        let corriendo = mmio::mmio_wait(|| (self.op32(XHCI_OP_USBSTS) & XHCI_STS_HCH) == 0, 20_000_000);
        self.is_running = corriendo;
        serial::write_str("[USB-XHCI] Anillos activos (comandos + eventos), RS=");
        serial::write_str(if corriendo { "1" } else { "0" });
        serial::write_str("\n");

        // ── Estado real de cada puerto raíz ─────────────────────────────────
        let mut conectados = 0u32;
        for p in 0..(self.max_ports as usize).min(32) {
            let sc = self.port32(p);
            let conectado = (sc & XHCI_PORTSC_CCS) != 0;
            let velocidad = ((sc & XHCI_PORTSC_SPEED_MASK) >> 10) as u8;
            let pls = ((sc & XHCI_PORTSC_PLS_MASK) >> 5) as u8;
            self.puertos[p].conectado = conectado;
            self.puertos[p].habilitado = (sc & XHCI_PORTSC_PED) != 0;
            self.puertos[p].velocidad = velocidad;
            self.puertos[p].pls = pls;
            self.puertos[p].speed_id = velocidad;
            if conectado {
                conectados += 1;
                if self.puerto_raiz == 0 {
                    self.puerto_raiz = (p + 1) as u8;
                    self.speed_id = velocidad;
                }
                serial::write_str("[USB-XHCI] Dispositivo en puerto ");
                serial::write_u32(p as u32 + 1);
                serial::write_str(" (velocidad=");
                serial::write_u32(velocidad as u32);
                serial::write_str(if velocidad == 4 { " SuperSpeed)" } else if velocidad == 3 { " HighSpeed)" } else { " Full/Low)" });
                serial::write_str("\n");
            }
        }
        self.connected_ports = conectados;

        if self.puerto_raiz == 0 {
            serial::write_str("[USB-XHCI] Ningún dispositivo conectado a los puertos raíz\n");
            return true;
        }

        // ── Habilitar slot y direccionar el dispositivo ─────────────────────
        if !self.habilitar_slot() {
            return true;
        }
        if !self.direccionar_dispositivo() {
            return true;
        }
        // ── Leer el descriptor de dispositivo REAL ──────────────────────────
        if !self.leer_descriptor_dispositivo() {
            return true;
        }
        // Con el descriptor en la mano se exploran las interfaces: si alguna es
        // de almacenamiento masivo se configuran los endpoints bulk. Antes se
        // condicionaba a `es_mass_storage`, bandera que sólo se enciende dentro
        // de esta misma función: un cerrojo circular que nunca la ejecutaba.
        if self.desc_device_ok {
            self.iniciar_mass_storage();
        }
        true
    }

    fn habilitar_slot(&mut self) -> bool {
        self.encolar_comando(0, 0, TRB_ENABLE_SLOT, 0);
        match self.esperar_evento(TRB_EVENT_CMD_COMPLETE, 8_000_000) {
            Some((TRB_EVENT_CMD_COMPLETE, _, _, control)) => {
                // El slot devuelto viaja en dw3 bits 31:24.
                let slot = ((control >> 24) & 0xFF) as u8;
                if slot == 0 {
                    self.errores += 1;
                    serial::write_str("[USB-XHCI] ENABLE SLOT devolvió slot 0\n");
                    return false;
                }
                self.slot_id = slot;
                self.slot_habilitado = true;
                serial::write_str("[USB-XHCI] Slot ");
                serial::write_u32(slot as u32);
                serial::write_str(" habilitado por el controlador\n");
                true
            }
            _ => {
                self.errores += 1;
                serial::write_str("[USB-XHCI] ENABLE SLOT sin evento de completación\n");
                false
            }
        }
    }

    /// Escribe el contexto de slot y de EP0 en el contexto de ENTRADA.
    fn programar_contexto_input(&mut self, entries: u32) {
        let csz = self.ctx_size;
        // Limpiar el contexto de entrada completo.
        for i in 0..(33 * csz) {
            unsafe { core::ptr::write_volatile((self.input_ctx.vaddr + i) as *mut u8, 0) };
        }
        // Input Control Context (32 B): A0 (slot) y A1 (EP0) activos.
        let flags = 0b11u32;
        unsafe {
            core::ptr::write_volatile((self.input_ctx.vaddr + 4) as *mut u32, flags);
        }
        // Slot Context (primer contexto tras los 32 B de control).
        let slot = self.input_ctx.vaddr + 32;
        let velocidad = (self.speed_id & 0xF) as u32;
        let dw0 = (velocidad << 20) | ((entries & 0x1F) << 27);
        let dw1 = ((self.puerto_raiz as u32) & 0xFF) << 16;
        unsafe {
            core::ptr::write_volatile(slot as *mut u32, dw0);
            core::ptr::write_volatile((slot + 4) as *mut u32, dw1);
            core::ptr::write_volatile((slot + 8) as *mut u32, 0);
            core::ptr::write_volatile((slot + 12) as *mut u32, 0);
        }
        // EP0 Context: MaxPacketSize según velocidad (SS 512, HS 64, FS 8).
        let mps: u32 = match self.speed_id {
            4 => 512,
            3 => 64,
            _ => 8,
        };
        let ep0 = self.input_ctx.vaddr + 32 + csz;
        unsafe {
            core::ptr::write_volatile(ep0 as *mut u32, 0);
            core::ptr::write_volatile((ep0 + 4) as *mut u32, mps << 16);
            core::ptr::write_volatile((ep0 + 8) as *mut u32, 0);
            // Dequeue del anillo de transferencia del EP0 (DCS=1) apuntando al
            // búfer de TRBs: aquí aterrizarán las transferencias de control.
            let dq = self.trb_buf.paddr | 1;
            core::ptr::write_volatile((ep0 + 8) as *mut u32, dq as u32);
            core::ptr::write_volatile((ep0 + 12) as *mut u32, (dq >> 32) as u32);
        }
    }

    fn direccionar_dispositivo(&mut self) -> bool {
        self.programar_contexto_input(1);
        // DCBAA[slot] = dirección del Device Context que el controlador rellenará
        // (y donde vive el estado de cada endpoint). Sin esta entrada el
        // controlador direcciona a 0: los contextos de salida quedan vacíos y los
        // endpoints distintos del EP0 no llegan a arrancar nunca.
        let entrada = self.slot_id as usize * 8;
        mmio::copiar_hacia_dma_offset(&self.dcbaa, entrada, &self.output_ctx.paddr.to_le_bytes());
        let leido = unsafe {
            let lo = core::ptr::read_volatile((self.dcbaa.vaddr + entrada) as *const u32) as u64;
            let hi = core::ptr::read_volatile((self.dcbaa.vaddr + entrada + 4) as *const u32) as u64;
            lo | (hi << 32)
        };
        serial::write_str("[USB-XHCI] DCBAA[");
        serial::write_u32(self.slot_id as u32);
        serial::write_str("] = ");
        serial::write_hex(leido as usize);
        serial::write_str(" (Device Context)\n");
        let ic = self.input_ctx.paddr;
        self.encolar_comando(ic, 0, TRB_ADDRESS_DEVICE, (self.slot_id as u32) << 24);
        match self.esperar_evento(TRB_EVENT_CMD_COMPLETE, 8_000_000) {
            Some((TRB_EVENT_CMD_COMPLETE, _, status, _)) => {
                let code = ((status >> 24) & 0xFF) as u8;
                if code != 1 {
                    serial::write_str("[USB-XHCI] ADDRESS DEVICE codigo ");
                    serial::write_u32(code as u32);
                    serial::write_str(" (1 = exito)
");
                    self.errores += 1;
                    return false;
                }
                self.ep0_configurado = true;
                self.direccion_usb = 1;
                serial::write_str("[USB-XHCI] ADDRESS DEVICE completado (slot ");
                serial::write_u32(self.slot_id as u32);
                serial::write_str(", código de completación ");
                serial::write_u32(code as u32);
                serial::write_str(")\n");
                true
            }
            _ => {
                self.errores += 1;
                serial::write_str("[USB-XHCI] ADDRESS DEVICE sin completación\n");
                false
            }
        }
    }
}
