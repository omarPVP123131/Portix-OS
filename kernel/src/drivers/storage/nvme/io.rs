//! Lectura, escritura y vaciado por espacio de nombres; prueba y telemetría.
//!
//! Separado de `drivers/storage/nvme.rs` sin cambios en el código (T-263).

use super::*;

impl NvmeControllerState {
    /// Programa PRP1 y, si hace falta, la lista PRP para `bytes` contiguos.
    fn programar_prps(&mut self, paddr: u64, bytes: usize, sqe: &mut [u32; 16]) {
        let paginas = (bytes + 4095) / 4096;
        sqe[6] = paddr as u32;
        sqe[7] = (paddr >> 32) as u32;
        if paginas <= 1 {
            sqe[8] = 0;
            sqe[9] = 0;
        } else {
            for i in 1..paginas {
                let dir = self.prp_list.vaddr + (i - 1) * 8;
                unsafe { core::ptr::write_volatile(dir as *mut u64, paddr + (i as u64) * 4096) };
            }
            sqe[8] = self.prp_list.paddr as u32;
            sqe[9] = (self.prp_list.paddr >> 32) as u32;
        }
    }

    /// Lectura de bloques desde el primer namespace por DMA.
    /// Devuelve `false` si el comando no se completó con éxito.
    pub fn read_blocks(&mut self, lba: u64, count: u16, buf: &mut [u8]) -> bool {
        self.leer_ns(0, lba, count, buf)
    }

    /// Escritura de bloques en el primer namespace por DMA.
    pub fn write_blocks(&mut self, lba: u64, count: u16, buf: &[u8]) -> bool {
        self.escribir_ns(0, lba, count, buf)
    }

    /// [T-209] Bytes de una orden de `count` bloques del namespace `idx`, si
    /// caben en el búfer de DMA (129 sectores de 512: 16 bloques de 4096).
    fn bytes_orden(&self, idx: usize, count: u16) -> Option<(u32, usize)> {
        if !self.is_initialized || idx >= self.num_espacios || count == 0 { return None; }
        let (nsid, _, lbads) = self.espacios[idx];
        let bytes = (count as usize) << lbads;
        if bytes > NVME_MAX_BLOCKS_PER_CMD * 512 { return None; }
        Some((nsid, bytes))
    }

    /// [T-209] Lectura de `count` bloques nativos del namespace `idx`.
    pub fn leer_ns(&mut self, idx: usize, lba: u64, count: u16, buf: &mut [u8]) -> bool {
        let Some((nsid, bytes)) = self.bytes_orden(idx, count) else { return false };
        if buf.len() < bytes { return false; }
        let paddr = self.io_data.paddr;
        let cid = self.siguiente_cid();
        let mut sqe = [0u32; 16];
        sqe[0] = (NVME_IO_READ as u32) | ((cid as u32) << 16);
        sqe[1] = nsid;
        sqe[10] = lba as u32;
        sqe[11] = (lba >> 32) as u32;
        sqe[12] = (count as u32) - 1; // NLB (0 = un bloque)
        self.programar_prps(paddr, bytes, &mut sqe);
        let ok = matches!(self.enviar_cmd(&sqe, 1, false), Some((0, _)));
        if ok {
            mmio::copiar_desde_dma(&self.io_data, &mut buf[..bytes]);
            self.total_read_ops += 1;
            self.total_bytes_read += bytes as u64;
            self.last_status = 0;
        }
        ok
    }

    /// [T-209] Escritura de `count` bloques nativos en el namespace `idx`.
    pub fn escribir_ns(&mut self, idx: usize, lba: u64, count: u16, buf: &[u8]) -> bool {
        let Some((nsid, bytes)) = self.bytes_orden(idx, count) else { return false };
        if buf.len() < bytes { return false; }
        mmio::copiar_hacia_dma(&self.io_data, &buf[..bytes]);
        let paddr = self.io_data.paddr;
        let cid = self.siguiente_cid();
        let mut sqe = [0u32; 16];
        sqe[0] = (NVME_IO_WRITE as u32) | ((cid as u32) << 16);
        sqe[1] = nsid;
        sqe[10] = lba as u32;
        sqe[11] = (lba >> 32) as u32;
        sqe[12] = (count as u32) - 1;
        self.programar_prps(paddr, bytes, &mut sqe);
        let ok = matches!(self.enviar_cmd(&sqe, 1, false), Some((0, _)));
        if ok {
            self.total_write_ops += 1;
            self.total_bytes_written += bytes as u64;
            self.last_status = 0;
        }
        ok
    }

    /// [T-209] FLUSH del namespace `idx`: lo que el controlador tenga en su
    /// caché volátil llega al medio.
    pub fn vaciar_ns(&mut self, idx: usize) -> bool {
        if !self.is_initialized || idx >= self.num_espacios { return false; }
        let cid = self.siguiente_cid();
        let mut sqe = [0u32; 16];
        sqe[0] = (NVME_IO_FLUSH as u32) | ((cid as u32) << 16);
        sqe[1] = self.espacios[idx].0;
        let ok = matches!(self.enviar_cmd(&sqe, 1, false), Some((0, _)));
        if ok { self.vaciados += 1; }
        ok
    }

    /// [2.1.1] Lectura del último bloque, SIN escribir (discos que no son de prueba).
    pub fn prueba_lectura(&mut self) -> bool {
        if !self.is_initialized || self.nsze_blocks < 16 { return false; }
        let mut b = [0u8; 512];
        self.read_blocks(self.nsze_blocks - 1, 1, &mut b)
    }

    /// Ensayo de ida y vuelta sobre el último bloque. [2.1.1] Sólo en discos de
    /// prueba (firma del anfitrión en el bloque 0); restaura el contenido original.
    pub fn self_test(&mut self) -> bool {
        if !self.is_initialized || self.nsze_blocks < 16 {
            return false;
        }
        let lba = self.nsze_blocks - 1;
        self.round_trip_lba = lba;
        let mut patron = [0u8; 512];
        for (i, b) in patron.iter_mut().enumerate() {
            *b = ((i as u32 * 7 + 0xA5) & 0xFF) as u8;
        }
        let mut original = [0u8; 512];
        if !self.read_blocks(lba, 1, &mut original) {
            return false;
        }
        let mut leido = [0u8; 512];
        let escrito = self.write_blocks(lba, 1, &patron);
        let releido = escrito && self.read_blocks(lba, 1, &mut leido);
        let restaurado = !escrito || self.write_blocks(lba, 1, &original);
        self.round_trip_ok = releido && restaurado && patron == leido;
        self.round_trip_ok
    }

    /// Lee los primeros 512 bytes del namespace (para el ensayo cruzado con el host).
    pub fn read_lba0(&mut self, buf: &mut [u8; 512]) -> bool {
        self.read_blocks(0, 1, buf)
    }

    pub fn generate_telemetry(&self) -> String {
        let mut out = String::from("╔══════════════════════════════════════════════════════════════════════╗\n");
        out.push_str("║       CONTROLADOR NVM EXPRESS (NVMe) — ESTADO DEL SILICIO REAL       ║\n");
        out.push_str("╚══════════════════════════════════════════════════════════════════════╝\n\n");

        if !self.is_hardware_present {
            out.push_str("Estado de Silicio   : AUSENTE — ningún controlador NVMe respondió en el bus PCI\n");
            out.push_str("Almacenamiento      : ninguno declarado (el kernel no inventa capacidad)\n\n");
            out.push_str("[SILICIO-AUSENTE] No hay controlador NVMe; no se emiten métricas de hardware.\n");
            return out;
        }

        out.push_str(&format!("Estado de Silicio   : PRESENTE en PCI {:02x}:{:02x}.{}\n",
                              self.pci_bus, self.pci_device, self.pci_function));
        out.push_str(&format!("Identidad PCI       : {:04x}:{:04x}\n", self.vendor_id, self.device_id));
        out.push_str(&format!("Base MMIO (BAR0/1)  : 0x{:016x}\n", self.mmio_base));
        out.push_str(&format!("Versión (VS)        : {}.{}.{}\n", self.ver_major, self.ver_minor, self.ver_tercio));
        out.push_str(&format!("Cola Admin (MQES)   : {} entradas | Doorbell stride {} B | MPSmin {} KiB\n",
                              self.cap_mqes + 1, self.doorbell_stride, 4u32 << self.cap_mpsmin));
        out.push_str(&format!("Juego de comandos   : CSS NVM {}\n", if self.cap_css_nvm { "soportado" } else { "NO declarado" }));

        if !self.is_initialized {
            out.push_str("\n[AVISO] El controlador está presente pero NO quedó operativo:\n");
            out.push_str("        no hay colas activas ni almacenamiento utilizable.\n");
            out.push_str("[SILICIO-PRESENTE-NO-OPERATIVO] No se declaran métricas de I/O.\n");
            return out;
        }

        out.push_str(&format!("Número de serie     : {}\n", texto(&self.serial_num)));
        out.push_str(&format!("Modelo              : {}\n", texto(&self.model_num)));
        out.push_str(&format!("Firmware            : {}\n", texto(&self.firmware_rev)));
        out.push_str(&format!("Capacidad Total     : {:.2} GiB ({} bloques LEÍDOS del namespace)\n",
                              self.capacity_gb, self.nsze_blocks));
        out.push_str(&format!("Tamaño de Bloque    : {} bytes (LBADS={})\n", self.sector_size_bytes, self.lba_shift));
        out.push_str(&format!("Namespaces Activos  : {}\n", self.total_namespaces));
        // [T-209] Cada namespace con su nodo de /dev y su bloque nativo.
        for &(nsid, nsze, lbads) in &self.espacios[..self.num_espacios] {
            out.push_str(&format!("  nvme0n{:<12}: {} bloques de {} B{}\n", nsid, nsze, 1u32 << lbads,
                if lbads > 9 { " (sectores de 512 traducidos por el driver)" } else { "" }));
        }
        out.push_str(&format!("Traduccion a 512 B  : lecturas_parciales={} escrituras_rmw={} vaciados={}\n",
                              self.lecturas_parciales, self.escrituras_rmw, self.vaciados));
        out.push_str(&format!("Profundidad Colas   : Admin SQ/CQ={}, I/O SQ/CQ={}\n",
                              NVME_ADMIN_QUEUE_ENTRIES, NVME_IO_QUEUE_ENTRIES));
        out.push_str(&format!("Punteros de Cola    : IOSQ Tail={}, IOCQ Head={}\n", self.io_sq_tail, self.io_cq_head));
        out.push_str(&format!("Comandos Ejecutados : admin={}, E/S={} (acumulado)\n", self.admin_cmds, self.io_cmds));
        out.push_str(&format!("Operaciones I/O     : Lecturas={}, Escrituras={}\n", self.total_read_ops, self.total_write_ops));
        out.push_str(&format!("Transferencia Total : {} KiB leídos, {} KiB escritos\n",
                              self.total_bytes_read / 1024, self.total_bytes_written / 1024));
        out.push_str(&format!("Errores de Comando  : {}\n", self.errors));
        if self.round_trip_ok {
            out.push_str(&format!("Ensayo de Silicio   : ESCRITURA+LECTURA verificada en el bloque {} [SILICIO-VERIFICADO]\n",
                                  self.round_trip_lba));
        } else {
            out.push_str("Ensayo de Silicio   : pendiente (ejecuta `silicio` para forzarlo)\n");
        }
        // [Auditoria 12-11-2026] El PASS ya no es incondicional: el informe solo
        // puede afirmar el controlador operativo si el ensayo de lectura/escritura
        // sobre silicio se hizo de verdad. Si no, lo dice.
        if self.round_trip_ok {
            out.push_str("\n[NVME-OPERATIVO] Controlador NVMe operado por MMIO/DMA; ensayo de silicio superado.\n");
        } else {
            out.push_str("\n[NVME-NO-VERIFICADO] Controlador NVMe detectado; sin ensayo de silicio no se afirma operativo.\n");
        }
        out
    }
}
