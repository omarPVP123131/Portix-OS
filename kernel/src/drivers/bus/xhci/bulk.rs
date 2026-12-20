//! Endpoints bulk, órdenes SCSI y lectura y escritura de sectores.
//!
//! Separado de `drivers/bus/xhci.rs` sin cambios en el código (T-263).

use super::*;

impl XhciController {
    /// Programa los contextos de los endpoints bulk y los habilita.
    pub(super) fn configurar_endpoints_bulk(&mut self) -> bool {
        let csz = self.ctx_size;
        for i in 0..(33 * csz) {
            unsafe { core::ptr::write_volatile((self.input_ctx.vaddr + i) as *mut u8, 0) };
        }
        // El DCI sale del número de endpoint que declaró el dispositivo:
        // DCI = 2*EP + sentido (0 = OUT, 1 = IN). Los contextos se colocan en su
        // ranura real, no en posiciones fijas.
        let dci_in = 2 * self.bulk_in_ep as u32 + 1;
        let dci_out = 2 * self.bulk_out_ep as u32;
        self.dci_in = dci_in as u8;
        self.dci_out = dci_out as u8;
        let max_dci = dci_in.max(dci_out);
        // Banderas A: bit 0 (slot) obligatorio y un bit por DCI. El bit 1 (EP0)
        // debe quedar a cero: el contexto del EP0 ya lo fijó ADDRESS DEVICE y
        // volver a añadirlo invalida el comando (el controlador exige que la
        // parte baja sea exactamente 0b01 y si no responde TRB_ERROR).
        let banderas_a = 1u32 | (1 << dci_in) | (1 << dci_out);
        unsafe { core::ptr::write_volatile((self.input_ctx.vaddr + 4) as *mut u32, banderas_a) };
        let slot = self.input_ctx.vaddr + 32;
        let velocidad = (self.speed_id & 0xF) as u32;
        let dw0 = (velocidad << 20) | (max_dci << 27); // Context Entries = DCI mayor
        let dw1 = ((self.puerto_raiz as u32) & 0xFF) << 16;
        unsafe {
            core::ptr::write_volatile(slot as *mut u32, dw0);
            core::ptr::write_volatile((slot + 4) as *mut u32, dw1);
        }
        // EP0 (sin cambios): el contexto de entrada ya está a cero, el
        // controlador conserva el contexto de salida del EP0.
        let mps_ep0: u32 = match self.speed_id { 4 => 512, 3 => 64, _ => 8 };
        let ep0 = self.input_ctx.vaddr + 32 + csz;
        unsafe {
            core::ptr::write_volatile((ep0 + 4) as *mut u32, mps_ep0 << 16);
            let dq = self.trb_buf.paddr | 1;
            core::ptr::write_volatile((ep0 + 8) as *mut u32, dq as u32);
            core::ptr::write_volatile((ep0 + 12) as *mut u32, (dq >> 32) as u32);
        }
        // Contexto del endpoint en su ranura real: 32 + DCI*csz.
        let ep_out = self.input_ctx.vaddr + 32 + (dci_out as usize) * csz;
        let ep_in = self.input_ctx.vaddr + 32 + (dci_in as usize) * csz;
        serial::write_str("[USB-XHCI] Buffers DMA: ctx_in=");
        serial::write_hex(self.input_ctx.paddr as usize);
        serial::write_str(" ctx_out=");
        serial::write_hex(self.output_ctx.paddr as usize);
        serial::write_str(" anillo_in=");
        serial::write_hex(self.bulk_in_ring.paddr as usize);
        serial::write_str(" anillo_out=");
        serial::write_hex(self.bulk_out_ring.paddr as usize);
        serial::write_str(" datos=");
        serial::write_hex(self.data_buf.paddr as usize);
        serial::write_str("\n");
        serial::write_str("[USB-XHCI] Contextos bulk: DCI OUT=");
        serial::write_u32(dci_out);
        serial::write_str(" (EP");
        serial::write_u32(self.bulk_out_ep as u32);
        serial::write_str(") DCI IN=");
        serial::write_u32(dci_in);
        serial::write_str(" (EP");
        serial::write_u32(self.bulk_in_ep as u32);
        serial::write_str(")\n");
        let anillo_out = self.bulk_out_ring.paddr;
        let anillo_in = self.bulk_in_ring.paddr;
        for (dir_ctx, mps, anillo) in [
            (ep_out, self.bulk_out_maxpkt as u32, anillo_out),
            (ep_in, self.bulk_in_maxpkt as u32, anillo_in),
        ] {
            // El tipo de endpoint NO va en dw0: vive en dw1 bits 5:3, junto a
            // CErr (2:1) y MaxPacketSize (31:16). Ponerlo en dw0 deja al
            // controlador con tipo INVALID y toda transferencia se descarta con
            // "unimplemented endpoint type". 2 = Bulk OUT, 6 = Bulk IN.
            let tipo_ep: u32 = if dir_ctx == ep_out { 2 } else { 6 };
            // dw0: EP State=0, Interval=0, LSA=0, MaxPStreams=0, Mult=0.
            let dw0 = 0u32;
            // dw1: tipo (5:3) | CErr=3 (2:1) | MaxPacketSize (31:16). MaxBurst
            // (dw2 bits 7:0) queda a 0: lo manda el descriptor companion.
            let dw1 = (tipo_ep << 3) | (3u32 << 1) | ((mps & 0x7FF) << 16);
            unsafe {
                core::ptr::write_volatile(dir_ctx as *mut u32, dw0);
                core::ptr::write_volatile((dir_ctx + 4) as *mut u32, dw1);
                core::ptr::write_volatile((dir_ctx + 8) as *mut u32, (anillo | 1) as u32);
                core::ptr::write_volatile((dir_ctx + 12) as *mut u32, (anillo >> 32) as u32);
            }
        }
        let ic = self.input_ctx.paddr;
        self.encolar_comando(ic, 0, TRB_CONFIGURE_ENDPOINT, (self.slot_id as u32) << 24);
        match self.esperar_evento(TRB_EVENT_CMD_COMPLETE, 8_000_000) {
            Some((TRB_EVENT_CMD_COMPLETE, _, status, _)) => {
                let code = ((status >> 24) & 0xFF) as u8;
                serial::write_str("[USB-XHCI] CONFIGURE ENDPOINT (bulk) código ");
                serial::write_u32(code as u32);
                serial::write_str("\n");
                self.volcar_contexto_salida();
                true
            }
            _ => {
                self.errores += 1;
                false
            }
        }
    }

    /// Ejecuta una transferencia bulk por el endpoint correspondiente, sobre su
    /// propio anillo (índice y ciclo independientes) y con el búfer de datos real.
    fn transferencia_bulk(&mut self, es_in: bool, datos: &mut [u8]) -> bool {
        const TRBS_BULK: usize = 16;
        let anillo_ring = if es_in { self.bulk_in_ring.clone() } else { self.bulk_out_ring.clone() };
        let idx = if es_in { self.bulk_in_idx } else { self.bulk_out_idx };
        let ciclo = if es_in { self.bulk_in_cycle } else { self.bulk_out_cycle };
        // El TRB apunta SIEMPRE al búfer de datos: en IN el controlador escribe
        // allí, y en OUT lee de allí lo que el CPU ya depositó.
        self.escribir_trb_anillo(&anillo_ring, idx, ciclo, self.data_buf.paddr, datos.len() as u32,
                                 TRB_NORMAL, 1 << 5);
        mmio::barrera();
        if es_in {
            Self::avanzar(&mut self.bulk_in_idx, &mut self.bulk_in_cycle, TRBS_BULK, &anillo_ring);
        } else {
            Self::avanzar(&mut self.bulk_out_idx, &mut self.bulk_out_cycle, TRBS_BULK, &anillo_ring);
        }
        // La puerta es el Slot ID y el valor es el DCI del endpoint real.
        let puerta = self.slot_id as usize;
        self.doorbell(puerta, if es_in { self.dci_in as u32 } else { self.dci_out as u32 });
        match self.esperar_evento(TRB_EVENT_TRANSFER, 12_000_000) {
            Some((TRB_EVENT_TRANSFER, _, status, _control)) => {
                let code = ((status >> 24) & 0xFF) as u8;
                let residual = (status & 0x00FF_FFFF) as usize;
                serial::write_str("[USB-XHCI] Bulk ");
                serial::write_str(if es_in { "IN " } else { "OUT" });
                serial::write_str(" len=");
                serial::write_u32(datos.len() as u32);
                serial::write_str(" codigo=");
                serial::write_u32(code as u32);
                serial::write_str(" residual=");
                serial::write_u32(residual as u32);
                serial::write_str("\n");
                if code != 1 {
                    self.errores += 1;
                    return false;
                }
                if es_in {
                    let n = datos.len().saturating_sub(residual).min(datos.len());
                    mmio::copiar_desde_dma(&self.data_buf, &mut datos[..n]);
                }
                true
            }
            _ => {
                serial::write_str("[USB-XHCI] Bulk ");
                serial::write_str(if es_in { "IN " } else { "OUT" });
                serial::write_str(" len=");
                serial::write_u32(datos.len() as u32);
                serial::write_str(" SIN EVENTO\n");
                self.errores += 1;
                false
            }
        }
    }

    /// Construye un CBW (Command Block Wrapper) de Bulk-Only Transport.
    ///
    /// El CBW tiene 31 bytes: firma "USBC" (0..3), etiqueta (4..7), longitud de
    /// datos (8..11), banderas (12), LUN (13), longitud del CDB (14) y **el CDB a
    /// partir del byte 15**. Escribir el opcode en el byte 14 metía la orden en
    /// el campo de longitud: el dispositivo recibía un CDB inválido
    /// (TEST UNIT READY) y nunca ejecutaba la orden pedida.
    fn construir_cbw(tag: u32, longitud_datos: u32, entrada: bool, cdb: &[u8]) -> [u8; 31] {
        let mut cbw = [0u8; 31];
        cbw[0] = 0x55; cbw[1] = 0x53; cbw[2] = 0x42; cbw[3] = 0x43; // "USBC"
        cbw[4..8].copy_from_slice(&tag.to_le_bytes());
        cbw[8..12].copy_from_slice(&longitud_datos.to_le_bytes());
        cbw[12] = if entrada { 0x80 } else { 0x00 };
        cbw[13] = 0; // LUN 0
        let n = cdb.len().min(16);
        cbw[14] = n as u8;
        cbw[15..15 + n].copy_from_slice(&cdb[..n]);
        cbw
    }

    /// Deposita bytes en el búfer de datos de bulk (camino de salida).
    fn cargar_bulk(&mut self, bytes: &[u8]) {
        let mut off = 0;
        while off < bytes.len() {
            let n = (bytes.len() - off).min(4096);
            mmio::copiar_hacia_dma_offset(&self.data_buf, off, &bytes[off..off + n]);
            off += n;
        }
    }

    /// SCSI INQUIRY + READ CAPACITY(10): capacidad real del dispositivo USB.
    pub(super) fn leer_capacidad_scsi(&mut self) -> bool {
        // INQUIRY con 36 bytes de asignación.
        let cbw = Self::construir_cbw(1, 36, true, &[0x12, 0, 0, 0, 36, 0]);
        self.cargar_bulk(&cbw);
        if !self.transferencia_bulk(false, &mut [0u8; 31]) {
            serial::write_str("[USB-XHCI] CBW de INQUIRY no se pudo enviar\n");
            return false;
        }
        let mut inquiry = [0u8; 36];
        if !self.transferencia_bulk(true, &mut inquiry) {
            return false;
        }
        let mut csw = [0u8; 13];
        if !self.transferencia_bulk(true, &mut csw) {
            return false;
        }
        serial::write_str("[USB-XHCI] SCSI INQUIRY: fabricante=\"");
        escribir_texto(&inquiry[8..16]);
        serial::write_str("\" producto=\"");
        escribir_texto(&inquiry[16..32]);
        serial::write_str("\"\n");

        // READ CAPACITY(10) → últimos LBA y tamaño de bloque.
        let cbw2 = Self::construir_cbw(2, 8, true, &[0x25, 0, 0, 0, 0, 0, 0, 0, 0, 0]);
        self.cargar_bulk(&cbw2);
        if !self.transferencia_bulk(false, &mut [0u8; 31]) {
            return false;
        }
        let mut cap = [0u8; 8];
        if !self.transferencia_bulk(true, &mut cap) {
            return false;
        }
        let mut csw2 = [0u8; 13];
        let _ = self.transferencia_bulk(true, &mut csw2);
        let ultimo_lba = u32::from_be_bytes([cap[0], cap[1], cap[2], cap[3]]) as u64;
        let tam_bloque = u32::from_be_bytes([cap[4], cap[5], cap[6], cap[7]]);
        if tam_bloque == 0 {
            return false;
        }
        self.capacidad_sectores = (ultimo_lba + 1) * (tam_bloque as u64 / 512).max(1);
        self.mass_storage_capacity_sectors = self.capacidad_sectores;
        serial::write_str("[USB-XHCI] READ CAPACITY(10): ");
        serial::write_u64(ultimo_lba + 1);
        serial::write_str(" bloques de ");
        serial::write_u32(tam_bloque);
        serial::write_str(" B -> capacidad ");
        serial::write_u64(self.capacidad_sectores * 512 / 1_048_576);
        serial::write_str(" MiB\n");
        true
    }

    /// READ(10) de un sector por SCSI sobre el transporte Bulk-Only.
    pub fn read_sector(&mut self, lba: u32, buf: &mut [u8; 512]) -> bool {
        if !self.es_mass_storage {
            return false;
        }
        // READ(10): el LBA va en big-endian en el CDB[2..6] y la cuenta en CDB[7..9].
        let cbw = Self::construir_cbw(3, 512, true, &[
            0x28, 0,
            ((lba >> 24) & 0xFF) as u8, ((lba >> 16) & 0xFF) as u8,
            ((lba >> 8) & 0xFF) as u8, (lba & 0xFF) as u8,
            0, 0, 1, 0,
        ]);
        self.cargar_bulk(&cbw);
        if !self.transferencia_bulk(false, &mut [0u8; 31]) {
            return false;
        }
        let mut datos = [0u8; 512];
        if !self.transferencia_bulk(true, &mut datos) {
            return false;
        }
        let mut csw = [0u8; 13];
        if !self.transferencia_bulk(true, &mut csw) {
            return false;
        }
        if csw[12] != 0 {
            serial::write_str("[USB-XHCI] CSW con estado no nulo\n");
            return false;
        }
        buf.copy_from_slice(&datos);
        self.sectors_transferred += 1;
        true
    }

    /// Escribe un sector por SCSI WRITE(10).
    pub fn write_sector(&mut self, lba: u32, buf: &[u8; 512]) -> bool {
        if !self.es_mass_storage {
            return false;
        }
        let cbw = Self::construir_cbw(4, 512, false, &[
            0x2A, 0,
            ((lba >> 24) & 0xFF) as u8, ((lba >> 16) & 0xFF) as u8,
            ((lba >> 8) & 0xFF) as u8, (lba & 0xFF) as u8,
            0, 0, 1, 0,
        ]);
        // El CBW y los datos viajan en DOS transferencias: el dispositivo
        // espera un paquete de exactamente 31 bytes para el CBW y otro con los
        // datos. Mandarlos juntos en un paquete de 543 B hace que rechace la
        // orden con STALL (código 6).
        self.cargar_bulk(&cbw);
        if !self.transferencia_bulk(false, &mut [0u8; 31]) {
            serial::write_str("[USB-XHCI] CBW de WRITE(10) rechazado\n");
            return false;
        }
        mmio::copiar_hacia_dma_offset(&self.data_buf, 0, buf);
        if !self.transferencia_bulk(false, &mut [0u8; 512]) {
            serial::write_str("[USB-XHCI] datos de WRITE(10) rechazados\n");
            return false;
        }
        let mut csw = [0u8; 13];
        if !self.transferencia_bulk(true, &mut csw) {
            return false;
        }
        if csw[12] != 0 {
            return false;
        }
        self.sectors_transferred += 1;
        true
    }

    /// [2.1.1] Lectura del último sector, SIN escribir (pen drives que no son de
    /// prueba, incluido aquel desde el que arranca Portix).
    pub fn prueba_lectura(&mut self) -> bool {
        if !self.es_mass_storage || self.capacidad_sectores < 8 { return false; }
        let mut b = [0u8; 512];
        self.read_sector((self.capacidad_sectores - 1) as u32, &mut b)
    }

    /// Ensayo de ida y vuelta sobre el pen drive. [2.1.1] Sólo en discos de
    /// prueba (firma del anfitrión en el sector 0); restaura el sector original.
    pub fn self_test(&mut self) -> bool {
        if !self.es_mass_storage || self.capacidad_sectores < 8 {
            return false;
        }
        let lba = (self.capacidad_sectores - 1) as u32;
        self.round_trip_lba = lba;
        let mut patron = [0u8; 512];
        for (i, b) in patron.iter_mut().enumerate() {
            *b = ((i as u32 * 13 + 0x77) & 0xFF) as u8;
        }
        let mut original = [0u8; 512];
        if !self.read_sector(lba, &mut original) {
            return false;
        }
        let mut leido = [0u8; 512];
        let escrito = self.write_sector(lba, &patron);
        let releido = escrito && self.read_sector(lba, &mut leido);
        let restaurado = !escrito || self.write_sector(lba, &original);
        self.round_trip_ok = releido && restaurado && patron == leido;
        self.round_trip_ok
    }

    pub fn read_lba0(&mut self, buf: &mut [u8; 512]) -> bool {
        self.read_sector(0, buf)
    }

    pub fn generate_telemetry(&self) -> String {
        let mut out = String::from("╔══════════════════════════════════════════════════════════════════════╗\n");
        out.push_str("║     [XHCI] CONTROLADOR USB 3.x (xHCI) — ESTADO DEL SILICIO REAL      ║\n");
        out.push_str("╚══════════════════════════════════════════════════════════════════════╝\n\n");
        if !self.is_hardware_present {
            out.push_str("Estado de Silicio   : AUSENTE — ningún controlador xHCI respondió en el bus PCI\n");
            out.push_str("[SILICIO-AUSENTE] No se emiten métricas de hardware inexistente.\n");
            return out;
        }
        out.push_str(&format!("Estado de Silicio   : PRESENTE (MMIO=0x{:016x})\n", self.mmio_base));
        out.push_str(&format!("Versión xHCI        : {}.{} | Contextos de {} B | AC64={}\n",
                              self.hci_version >> 8, self.hci_version & 0xFF, self.ctx_size,
                              if self.ac64 { "sí" } else { "no" }));
        out.push_str(&format!("Capacidad           : MaxSlots={} MaxPuertos={} Intrs={} (leído de HCSPARAMS1)\n",
                              self.max_slots, self.max_ports, self.max_intrs));
        out.push_str(&format!("Anillos             : comandos y eventos activos={} | comandos emitidos={} | errores={}\n",
                              if self.is_running { "sí" } else { "no" }, self.comandos, self.errores));
        out.push_str(&format!("Puertos con Dispositivo: {} de {}\n", self.connected_ports, self.max_ports));
        for p in self.puertos.iter() {
            if !p.conectado { continue; }
            let nombre = match p.velocidad { 4 => "SuperSpeed (5 Gbps)", 3 => "HighSpeed (480 Mbps)", 2 => "LowSpeed", 1 => "FullSpeed", _ => "desconocida" };
            out.push_str(&format!("  Puerto {} : CONECTADO — {} | PLS={} | PED={}\n",
                                  p.numero + 1, nombre, p.pls, if p.habilitado { 1 } else { 0 }));
        }
        if self.slot_habilitado {
            out.push_str(&format!("\nSlot asignado       : {} (address device completado) | EP0 configurado={}\n",
                                  self.slot_id, if self.ep0_configurado { "sí" } else { "no" }));
        }
        if self.desc_device_ok {
            out.push_str(&format!("Descriptor Device   : VID:PID = {:04x}:{:04x} | USB {}.{}\n",
                                  self.vid, self.pid, self.bcd_usb >> 8, self.bcd_usb & 0xFF));
            out.push_str(&format!("Clase               : 0x{:02x}/0x{:02x}/0x{:02x}{}\n",
                                  self.clase, self.subclase, self.protocolo,
                                  if self.es_mass_storage { " (ALMACENAMIENTO MASIVO)" } else { "" }));
        } else if self.is_hardware_present {
            out.push_str("Descriptor Device   : no leído (sin dispositivo o transferencia fallida)\n");
        }
        if self.es_mass_storage {
            out.push_str(&format!("Endpoints Bulk      : IN=EP{} ({} B) OUT=EP{} ({} B)\n",
                                  self.bulk_in_ep, self.bulk_in_maxpkt, self.bulk_out_ep, self.bulk_out_maxpkt));
            out.push_str(&format!("Capacidad (SCSI)    : {} sectores = {} MiB\n",
                                  self.capacidad_sectores, self.capacidad_sectores * 512 / 1_048_576));
            out.push_str(&format!("Sectores Transferidos: {}\n", self.sectors_transferred));
            if self.round_trip_ok {
                out.push_str(&format!("Ensayo de Silicio   : ESCRITURA+LECTURA verificada en el bloque {} [SILICIO-VERIFICADO]\n",
                                      self.round_trip_lba));
            }
        }
        // [Auditoria 12-11-2026] El PASS solo si hubo ensayo real sobre el dispositivo.
        if self.round_trip_ok {
            out.push_str("\n[XHCI-OPERATIVO] Controlador xHCI operado por anillos TRB; ensayo superado.\n");
        } else {
            out.push_str("\n[XHCI-NO-VERIFICADO] Controlador presente sin ensayo: no se afirma operativo.\n");
        }
        out
    }
}
