//! Arranque del controlador AHCI: PCI, HBA, puertos e IDENTIFY.
//!
//! Separado de `drivers/storage/ahci.rs` sin cambios en el código (T-263).

use super::*;

impl AhciController {
    pub const fn empty() -> Self {
        AhciController {
            abar: 0,
            num_ports: 0,
            ports_implemented: 0,
            is_enabled: false,
            is_hardware_present: false,
            cap: 0,
            cap2: 0,
            version: 0,
            vendor_id: 0,
            device_id: 0,
            pci_bus: 0,
            pci_device: 0,
            pci_function: 0,
            puertos: [
                AhciPuerto::vacio(0), AhciPuerto::vacio(1), AhciPuerto::vacio(2), AhciPuerto::vacio(3),
                AhciPuerto::vacio(4), AhciPuerto::vacio(5), AhciPuerto::vacio(6), AhciPuerto::vacio(7),
            ],
            disco_activo: -1,
            probing: false,
            probed_once: false,
            cmd_list: DmaBuffer::empty(),
            fis_base: DmaBuffer::empty(),
            cmd_table: DmaBuffer::empty(),
            datos: DmaBuffer::empty(),
            identify: DmaBuffer::empty(),
            comandos_emitidos: 0,
            timeouts: 0,
        }
    }

    #[inline(always)]
    pub(super) fn r32(&self, off: usize) -> u32 { mmio::mmio_read32(self.abar, off) }
    #[inline(always)]
    pub(super) fn w32(&self, off: usize, v: u32) { mmio::mmio_write32(self.abar, off, v) }

    /// Registros del puerto `p`: desde ABAR+0x100, 0x80 bytes cada uno (AHCI
    /// 1.3.1, 3.3). [T-090] Antes el paso era 0x100: el «puerto 1» leía los
    /// registros del 2, el «2» los del 4…; sólo el puerto 0 salía bien, y un
    /// segundo disco SATA no se veía nunca.
    pub(super) fn base_puerto(&self, p: usize) -> u64 { self.abar + 0x100 + 0x80 * p as u64 }

    fn detener_motor(&mut self, p: usize) {
        let base = self.base_puerto(p);
        let cmd = mmio::mmio_read32(base, PORT_CMD);
        mmio::mmio_write32(base, PORT_CMD, cmd & !(PORT_CMD_ST | PORT_CMD_FRE));
        let _ = mmio::mmio_wait(
            || {
                let c = mmio::mmio_read32(base, PORT_CMD);
                (c & (PORT_CMD_FR | PORT_CMD_CR)) == 0
            },
            5_000_000,
        );
    }

    pub(super) fn arrancar_motor(&mut self, p: usize) -> bool {
        let base = self.base_puerto(p);
        self.detener_motor(p);
        // La lista de comandos y el área de FIS se programan en memoria física.
        mmio::mmio_write32(base, PORT_CLB, self.cmd_list.paddr as u32);
        mmio::mmio_write32(base, PORT_CLBU, (self.cmd_list.paddr >> 32) as u32);
        mmio::mmio_write32(base, PORT_FB, self.fis_base.paddr as u32);
        mmio::mmio_write32(base, PORT_FBU, (self.fis_base.paddr >> 32) as u32);
        mmio::mmio_write32(base, PORT_SERR, 0xFFFF_FFFF); // limpiar todos los errores
        mmio::mmio_write32(base, PORT_IS, 0xFFFF_FFFF);
        let cmd = mmio::mmio_read32(base, PORT_CMD);
        mmio::mmio_write32(base, PORT_CMD, cmd | PORT_CMD_FRE);
        let _ = mmio::mmio_wait(|| (mmio::mmio_read32(base, PORT_CMD) & PORT_CMD_FR) != 0, 5_000_000);
        let cmd = mmio::mmio_read32(base, PORT_CMD);
        mmio::mmio_write32(base, PORT_CMD, cmd | PORT_CMD_ST);
        mmio::mmio_wait(|| (mmio::mmio_read32(base, PORT_CMD) & PORT_CMD_CR) != 0, 5_000_000)
    }

    /// Emite un comando por el puerto indicado y espera su completación.
    /// Devuelve `Some(prdbc)` cuando el HBA lo completó sin error.
    fn emitir_comando(&mut self, puerto: usize, fis: &FisRegH2D, escribir: bool, bytes: usize) -> Option<u32> {
        let base = self.base_puerto(puerto);
        let slot = 0usize;
        // ── Command table: FIS H2D (64 B) + una entrada PRDT ────────────────
        let ct = self.cmd_table.vaddr;
        for i in 0..64 {
            unsafe { core::ptr::write_volatile((ct + i) as *mut u8, 0) };
        }
        let src = fis as *const FisRegH2D as *const u8;
        for i in 0..core::mem::size_of::<FisRegH2D>() {
            unsafe { core::ptr::write_volatile((ct + i) as *mut u8, *src.add(i)) };
        }
        // OJO: la tabla de comandos reserva 0x00-0x3F para el FIS, 0x40-0x5F
        // para el ACMD y 0x60-0x7F de relleno: la PRDT empieza en 0x80.
        let prdt = ct + 0x80;
        let dbc = if bytes == 0 { 0 } else { (bytes - 1) as u32 };
        unsafe {
            core::ptr::write_volatile(prdt as *mut u32, self.datos.paddr as u32);
            core::ptr::write_volatile((prdt + 4) as *mut u32, (self.datos.paddr >> 32) as u32);
            core::ptr::write_volatile((prdt + 8) as *mut u32, 0);
            core::ptr::write_volatile((prdt + 12) as *mut u32, dbc);
        }
        // ── Command header (slot 0) ─────────────────────────────────────────
        // CFL = dwords del FIS de comando (H2D = 5 dwords = 20 B);
        // bit 6 = W (escritura HBA→dispositivo); bit 7 = P (prefetch).
        let cl = self.cmd_list.vaddr + slot * 32;
        let flags: u16 = 5 | (if escribir { 1 << 6 } else { 0 }) | (1 << 7);
        unsafe {
            core::ptr::write_volatile(cl as *mut u16, flags);
            core::ptr::write_volatile((cl + 2) as *mut u16, 1); // PRDTL = 1
            core::ptr::write_volatile((cl + 4) as *mut u32, 0); // PRDBC (lo escribe el HBA)
            core::ptr::write_volatile((cl + 8) as *mut u32, self.cmd_table.paddr as u32);
            core::ptr::write_volatile((cl + 12) as *mut u32, (self.cmd_table.paddr >> 32) as u32);
        }
        // ── Lanzar y esperar ────────────────────────────────────────────────
        mmio::mmio_write32(base, PORT_IS, 0xFFFF_FFFF); // limpiar estado (W1C)
        mmio::barrera();
        mmio::mmio_write32(base, PORT_CI, 1 << slot);
        self.comandos_emitidos += 1;
        let completado = mmio::mmio_wait(|| (mmio::mmio_read32(base, PORT_CI) & (1 << slot)) == 0, 50_000_000);
        if !completado {
            self.timeouts += 1;
            return None;
        }
        let is = mmio::mmio_read32(base, PORT_IS);
        let tfd = mmio::mmio_read32(base, PORT_TFD);
        if (tfd & 0x01) != 0 || (is & 0x4000_0000) != 0 {
            // ERR en el Task File o TaskFile Error Status
            self.puertos[puerto].errores += 1;
            serial::write_str("[AHCI] Puerto ");
            serial::write_u32(puerto as u32);
            serial::write_str(": error de comando (PxIS=");
            serial::write_hex(is as usize);
            serial::write_str(" PxTFD=");
            serial::write_hex(tfd as usize);
            serial::write_str(")\n");
            return None;
        }
        let prdbc = unsafe { core::ptr::read_volatile((cl + 4) as *const u32) };
        Some(prdbc)
    }

    /// IDENTIFY DEVICE (0xEC): modelo, serie, firmware y sectores LBA48 reales.
    pub(super) fn identify_device(&mut self, puerto: usize) -> bool {
        for b in self.identify.bytes_mut().iter_mut() { *b = 0; }
        for b in self.datos.bytes_mut().iter_mut() { *b = 0; }
        let mut fis = FisRegH2D::new();
        fis.command = ATA_CMD_IDENTIFY;
        fis.count_lo = 1;
        let motor = self.arrancar_motor(puerto);
        let prdbc = self.emitir_comando(puerto, &fis, false, 512);
        serial::write_str("[AHCI] Puerto ");
        serial::write_u32(puerto as u32);
        serial::write_str(": motor=");
        serial::write_str(if motor { "OK" } else { "FALLO" });
        serial::write_str(" PRDBC=");
        serial::write_u32(prdbc.unwrap_or(0));
        serial::write_str("\n");
        if prdbc.is_none() {
            serial::write_str("[AHCI] Puerto ");
            serial::write_u32(puerto as u32);
            serial::write_str(": IDENTIFY DEVICE falló\n");
            return false;
        }
        let mut copia = [0u8; 512];
        mmio::copiar_desde_dma(&self.datos, &mut copia);
        let d = &copia[..];
        // Palabras 27..46: modelo (bytes 54..94); 10..19: serie (20..40);
        // 23..26: firmware (46..54). ASCII con los bytes de cada palabra
        // intercambiados.
        acopiar_texto_ata(&d[20..40], &mut self.puertos[puerto].serie);
        acopiar_texto_ata(&d[54..94], &mut self.puertos[puerto].modelo);
        acopiar_texto_ata(&d[46..54], &mut self.puertos[puerto].firmware);
        let w = |i: usize| u16::from_le_bytes([d[i * 2], d[i * 2 + 1]]);
        let lba28 = (w(60) as u64) | ((w(61) as u64) << 16);
        let lba48 = (w(100) as u64)
            | ((w(101) as u64) << 16)
            | ((w(102) as u64) << 32)
            | ((w(103) as u64) << 48);
        let cap = w(83);
        self.puertos[puerto].soporta_lba48 = (cap & (1 << 10)) != 0;
        self.puertos[puerto].soporta_dma = (cap & (1 << 8)) != 0;
        self.puertos[puerto].sectores_lba48 = if self.puertos[puerto].soporta_lba48 && lba48 > 0 { lba48 } else { lba28 };
        serial::write_str("[AHCI] Puerto ");
        serial::write_u32(puerto as u32);
        serial::write_str(" IDENTIFY: modelo=\"");
        escribir_texto(&self.puertos[puerto].modelo);
        serial::write_str("\" LBA48=");
        serial::write_u64(self.puertos[puerto].sectores_lba48);
        serial::write_str(" sectores (");
        serial::write_u64(self.puertos[puerto].sectores_lba48 * 512 / 1_048_576);
        serial::write_str(" MiB) DMA=");
        serial::write_str(if self.puertos[puerto].soporta_dma { "si" } else { "no" });
        serial::write_str("\n");
        self.puertos[puerto].sectores_lba48 > 0
    }

    /// Lectura por DMA (READ DMA EXT) de `count` sectores desde `lba`.
    pub fn read_blocks(&mut self, lba: u64, count: u16, buf: &mut [u8]) -> bool {
        let bytes = count as usize * 512;
        if count == 0 || buf.len() < bytes || bytes > self.datos.len || self.disco_activo < 0 {
            return false;
        }
        let puerto = self.disco_activo as usize;
        let mut fis = FisRegH2D::new();
        fis.command = ATA_CMD_READ_DMA_EXT;
        fis.con_lba48(lba, count);
        match self.emitir_comando(puerto, &fis, false, bytes) {
            Some(_) => {
                mmio::copiar_desde_dma(&self.datos, &mut buf[..bytes]);
                self.puertos[puerto].lecturas += 1;
                self.puertos[puerto].bytes_transferidos += bytes as u64;
                true
            }
            None => false,
        }
    }

    /// Escritura por DMA (WRITE DMA EXT) de `count` sectores en `lba`.
    pub fn write_blocks(&mut self, lba: u64, count: u16, buf: &[u8]) -> bool {
        let bytes = count as usize * 512;
        if count == 0 || buf.len() < bytes || bytes > self.datos.len || self.disco_activo < 0 {
            return false;
        }
        let puerto = self.disco_activo as usize;
        {
            // Se escribe el patrón con escrituras volátiles: el HBA debe ver
            // exactamente estos bytes al ejecutar el WRITE DMA EXT.
            mmio::copiar_hacia_dma(&self.datos, &buf[..bytes]);
        }
        let mut fis = FisRegH2D::new();
        fis.command = ATA_CMD_WRITE_DMA_EXT;
        fis.con_lba48(lba, count);
        match self.emitir_comando(puerto, &fis, true, bytes) {
            Some(_) => {
                self.puertos[puerto].escrituras += 1;
                self.puertos[puerto].bytes_transferidos += bytes as u64;
                true
            }
            None => false,
        }
    }

    /// [2.1.1] Lectura del último sector, SIN escribir: lo que se ejecuta en un
    /// disco que no es de prueba (un disco real con GPT guarda ahí la cabecera
    /// de respaldo).
    pub fn prueba_lectura(&mut self) -> bool {
        if self.disco_activo < 0 { return false; }
        let lba = self.puertos[self.disco_activo as usize].sectores_lba48.saturating_sub(1);
        let mut b = [0u8; 512];
        lba != 0 && self.read_blocks(lba, 1, &mut b)
    }

    /// Ensayo de ida y vuelta sobre el último sector del disco. [2.1.1] Sólo se
    /// llama en discos de prueba (firma del anfitrión en el sector 0) y deja el
    /// sector como estaba: lee el original, escribe el patrón, relee y restaura.
    pub fn self_test(&mut self) -> bool {
        if self.disco_activo < 0 {
            return false;
        }
        let puerto = self.disco_activo as usize;
        let lba = self.puertos[puerto].sectores_lba48.saturating_sub(1);
        if lba == 0 {
            return false;
        }
        let mut patron = [0u8; 512];
        for (i, b) in patron.iter_mut().enumerate() {
            *b = ((i as u32 * 11 + 0x5C) & 0xFF) as u8;
        }
        let mut original = [0u8; 512];
        if !self.read_blocks(lba, 1, &mut original) {
            return false;
        }
        let mut leido = [0u8; 512];
        let escrito = self.write_blocks(lba, 1, &patron);
        let releido = escrito && self.read_blocks(lba, 1, &mut leido);
        let restaurado = !escrito || self.write_blocks(lba, 1, &original);
        self.puertos[puerto].round_trip_ok = releido && restaurado && patron == leido;
        self.puertos[puerto].round_trip_ok
    }

    pub fn read_lba0(&mut self, buf: &mut [u8; 512]) -> bool {
        self.read_blocks(0, 1, buf)
    }

    pub fn generate_telemetry(&self) -> String {
        let mut out = String::from("╔══════════════════════════════════════════════════════════════════════╗\n");
        out.push_str("║     CONTROLADOR AHCI/SATA — ESTADO DEL SILICIO REAL (BAR5/ABAR)      ║\n");
        out.push_str("╚══════════════════════════════════════════════════════════════════════╝\n\n");
        if !self.is_hardware_present {
            out.push_str("Estado de Silicio   : AUSENTE — ningún controlador AHCI respondió en el bus PCI\n");
            out.push_str("[SILICIO-AUSENTE] No se emiten métricas de hardware inexistente.\n");
            return out;
        }
        out.push_str(&format!("Estado de Silicio   : PRESENTE en PCI {:02x}:{:02x}.{}\n",
                              self.pci_bus, self.pci_device, self.pci_function));
        out.push_str(&format!("Identidad PCI       : {:04x}:{:04x}\n", self.vendor_id, self.device_id));
        out.push_str(&format!("ABAR (BAR5)         : 0x{:016x}\n", self.abar));
        out.push_str(&format!("Versión (VS)        : {:04x} | Puertos implementados: 0x{:08x}\n",
                              self.version, self.ports_implemented));
        out.push_str(&format!("Capacidades CAP     : NCS={} ({} slots) | CAP2=0x{:08x}\n",
                              (self.cap & 0x1F) + 1, (self.cap & 0x1F) + 1, self.cap2));
        out.push_str(&format!("Comandos Emitidos   : {} | Timeouts: {}\n", self.comandos_emitidos, self.timeouts));
        out.push_str(&format!("HBA Habilitado (AE) : {}\n", if self.is_enabled { "sí" } else { "no" }));
        let mut con_disco = 0;
        for p in self.puertos.iter() {
            if !p.implementado { continue; }
            out.push_str(&format!("\n  Puerto {} [{}] DET={} SIG=0x{:08x}{}\n",
                                  p.numero,
                                  if p.presente { "DISCO PRESENTE" } else { "vacío" },
                                  p.det, p.sig,
                                  if p.es_atapi { " (ATAPI)" } else { "" }));
            if p.presente && !p.es_atapi {
                con_disco += 1;
                out.push_str(&format!("    Modelo    : {}\n", texto(&p.modelo)));
                out.push_str(&format!("    Serie     : {}\n", texto(&p.serie)));
                out.push_str(&format!("    Capacidad : {} sectores LBA48 = {} MiB{}\n",
                                      p.sectores_lba48, p.sectores_lba48 * 512 / 1_048_576,
                                      if p.soporta_lba48 { "" } else { " (LBA28)" }));
                out.push_str(&format!("    I/O       : {} lecturas, {} escrituras, {} KiB\n",
                                      p.lecturas, p.escrituras, p.bytes_transferidos / 1024));
                if p.round_trip_ok {
                    out.push_str("    Ensayo    : ESCRITURA+LECTURA verificada [SILICIO-VERIFICADO]\n");
                }
            }
        }
        if con_disco == 0 {
            out.push_str("\n[AVISO] El controlador existe pero no hay ningún disco ATA identificado.\n");
        }
        // [Auditoria 12-11-2026] Antes imprimía el PASS aunque no hubiera ni un disco.
        if con_disco == 0 {
            out.push_str("\n[AHCI-NO-VERIFICADO] Controlador presente sin disco identificado: no se afirma operativo.\n");
        } else {
            out.push_str("\n[AHCI-OPERATIVO] Controlador AHCI/SATA operado por MMIO/DMA con disco identificado.\n");
        }
        out
    }
}
