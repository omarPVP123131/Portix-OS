//! Arranque del controlador NVMe: PCI, colas, IDENTIFY y espacios de nombres.
//!
//! Separado de `drivers/storage/nvme.rs` sin cambios en el código (T-263).

use super::*;

impl NvmeControllerState {
    pub(super) fn escanear_pci(&mut self) {
        serial::write_str("[NVME] Escaneando bus PCI en busca de controlador NVM Express...\n");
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
                    let class_code = ((cls >> 24) & 0xFF) as u8;
                    let subclass = ((cls >> 16) & 0xFF) as u8;
                    let prog_if = ((cls >> 8) & 0xFF) as u8;
                    if class_code == NVME_PCI_CLASS && subclass == NVME_PCI_SUBCLASS && prog_if == NVME_PCI_PROGIF {
                        let bar0 = unsafe { pci_read32(b, d, f, 0x10) };
                        let bar1 = unsafe { pci_read32(b, d, f, 0x14) };
                        let mmio = ((bar1 as u64) << 32) | ((bar0 as u64) & !0x3FFF);
                        let cmd = unsafe { pci_read32(b, d, f, 0x04) } as u16;
                        unsafe { pci_write16(b, d, f, 0x04, cmd | 0x06) }; // Bus Master + MMIO
                        self.pci_bus = b;
                        self.pci_device = d;
                        self.pci_function = f;
                        self.vendor_id = vid;
                        self.device_id = (fid >> 16) as u16;
                        self.mmio_base = mmio;
                        self.is_hardware_present = crate::drivers::mmio::mapear_mmio(mmio, 0x4000);
                        serial::write_str("[NVME] Silicio NVMe detectado en PCI ");
                        serial::write_hex(b as usize);
                        serial::write_str(":");
                        serial::write_hex(d as usize);
                        serial::write_str(".");
                        serial::write_hex(f as usize);
                        serial::write_str(" MMIO=");
                        serial::write_hex(mmio as usize);
                        serial::write_str("\n");
                        return;
                    }
                }
            }
        }
        serial::write_str("[NVME] Sin controlador NVMe en el bus PCI (no se declara almacenamiento)\n");
    }

    /// Secuencia de arranque del controlador descrita por la especificación.
    pub(super) fn arrancar_controlador(&mut self) -> bool {
        let cap = self.reg64(NVME_REG_CAP);
        let vs = self.reg32(NVME_REG_VS);

        self.cap_mqes = (cap & 0xFFFF) as u32;
        self.cap_dstrd = ((cap >> 32) & 0xF) as u32;
        self.cap_mpsmin = ((cap >> 48) & 0xF) as u32;
        self.cap_css_nvm = (cap & (1 << 37)) != 0;
        self.doorbell_stride = 4u32 << self.cap_dstrd;
        self.ver_major = ((vs >> 16) & 0xFFFF) as u16;
        self.ver_minor = ((vs >> 8) & 0xFF) as u16;
        self.ver_tercio = (vs & 0xFF) as u8;

        serial::write_str("[NVME] CAP=");
        serial::write_hex(cap as usize);
        serial::write_str(" VS=");
        serial::write_u32(self.ver_major as u32);
        serial::write_str(".");
        serial::write_u32(self.ver_minor as u32);
        serial::write_str(" MQES=");
        serial::write_u32(self.cap_mqes);
        serial::write_str(" DSTRD=");
        serial::write_u32(self.cap_dstrd);
        serial::write_str(" CSS(NVM)=");
        serial::write_str(if self.cap_css_nvm { "si" } else { "no" });
        serial::write_str("\n");

        // ── 1. Deshabilitar el controlador y esperar a que se detenga ────────
        let cc = self.reg32(NVME_REG_CC);
        self.wr32(NVME_REG_CC, cc & !NVME_CC_EN);
        let detenido = mmio::mmio_wait(|| (self.reg32(NVME_REG_CSTS) & NVME_CSTS_RDY) == 0, 20_000_000);
        if !detenido {
            serial::write_str("[NVME] El controlador no se detuvo (CSTS.RDY sigue activo)\n");
            return false;
        }

        // ── 2. Reservar memoria de las colas y de los búferes de trabajo ─────
        let admin_sq = mmio::dma_alloc(NVME_ADMIN_QUEUE_ENTRIES * 64, 4096);
        let admin_cq = mmio::dma_alloc(NVME_ADMIN_QUEUE_ENTRIES * 16, 4096);
        let io_sq = mmio::dma_alloc(NVME_IO_QUEUE_ENTRIES * 64, 4096);
        let io_cq = mmio::dma_alloc(NVME_IO_QUEUE_ENTRIES * 16, 4096);
        let io_data = mmio::dma_alloc(NVME_MAX_BLOCKS_PER_CMD * 512, 4096);
        let prp_list = mmio::dma_alloc(4096, 4096);
        let identify_buf = mmio::dma_alloc(4096, 4096);
        let (admin_sq, admin_cq, io_sq, io_cq, io_data, prp_list, identify_buf) =
            match (admin_sq, admin_cq, io_sq, io_cq, io_data, prp_list, identify_buf) {
                (Some(a), Some(b), Some(c), Some(d), Some(e), Some(f), Some(g)) => (a, b, c, d, e, f, g),
                _ => {
                    serial::write_str("[NVME] Sin memoria física contigua para las colas DMA\n");
                    return false;
                }
            };
        self.admin_sq = admin_sq;
        self.admin_cq = admin_cq;
        self.io_sq = io_sq;
        self.io_cq = io_cq;
        self.io_data = io_data;
        self.prp_list = prp_list;
        self.identify_buf = identify_buf;

        self.wr32(NVME_REG_AQA, (((NVME_ADMIN_QUEUE_ENTRIES as u32) - 1) << 16) | ((NVME_ADMIN_QUEUE_ENTRIES as u32) - 1));
        self.wr64(NVME_REG_ASQ, self.admin_sq.paddr);
        self.wr64(NVME_REG_ACQ, self.admin_cq.paddr);
        self.wr32(NVME_REG_INTMS, 0xFFFF_FFFF); // Sin interrupciones: se sondea la cola

        // ── 3. Habilitar con MPS=4 KiB y los tamaños de entrada de la spec ──
        self.wr32(NVME_REG_CC, NVME_CC_EN | NVME_CC_CSS_NVM | NVME_CC_MPS_4K
                                | NVME_CC_IOSQES | NVME_CC_IOCQES);
        let listo = mmio::mmio_wait(|| (self.reg32(NVME_REG_CSTS) & NVME_CSTS_RDY) != 0, 20_000_000);
        let csts = self.reg32(NVME_REG_CSTS);
        if !listo || (csts & NVME_CSTS_CFS) != 0 {
            serial::write_str("[NVME] Fallo al habilitar: CSTS=");
            serial::write_hex(csts as usize);
            serial::write_str("\n");
            self.errors += 1;
            return false;
        }
        serial::write_str("[NVME] Controlador arrancado (CSTS.RDY=1)\n");

        // ── 4. Cola de E/S (qid 1) ───────────────────────────────────────────
        if !self.crear_cola_io() {
            return false;
        }

        // ── 5. Identificar controlador y namespace ───────────────────────────
        if !self.identify_controller() {
            return false;
        }
        if !self.enumerar_espacios() {
            return false;
        }

        self.is_initialized = true;
        self.last_status = 0;
        serial::write_str("[NVME] Subsistema NVMe OPERATIVO: ");
        serial::write_u64(self.nsze_blocks);
        serial::write_str(" bloques de ");
        serial::write_u32(self.sector_size_bytes);
        serial::write_str(" B (colas ASQ/ACQ e I/O activas)\n");
        true
    }

    fn crear_cola_io(&mut self) -> bool {
        // Create I/O Completion Queue (qid 1): CDW10 = (qid) | ((size-1) << 16),
        // CDW11 = PC=1 (físicamente contigua).
        let cid_cq = self.siguiente_cid();
        let mut sqe = [0u32; 16];
        sqe[0] = (NVME_ADMIN_CREATE_CQ as u32) | ((cid_cq as u32) << 16);
        sqe[10] = 1 | (((NVME_IO_QUEUE_ENTRIES as u32) - 1) << 16);
        sqe[11] = 1; // PC = 1
        sqe[6] = self.io_cq.paddr as u32;
        sqe[7] = (self.io_cq.paddr >> 32) as u32;
        match self.enviar_cmd(&sqe, 0, true) {
            Some((0, _)) => serial::write_str("[NVME] Cola I/O CQ creada (qid=1)\n"),
            otro => {
                serial::write_str("[NVME] Fallo al crear la cola I/O CQ (status=");
                serial::write_u32(otro.map(|(s, _)| s as u32).unwrap_or(0xFFFF));
                serial::write_str(")\n");
                return false;
            }
        }

        // Create I/O Submission Queue (qid 1): CDW11 = PC=1 | CQID(1) << 16.
        let cid_sq = self.siguiente_cid();
        let mut sqe = [0u32; 16];
        sqe[0] = (NVME_ADMIN_CREATE_SQ as u32) | ((cid_sq as u32) << 16);
        sqe[10] = 1 | (((NVME_IO_QUEUE_ENTRIES as u32) - 1) << 16);
        sqe[11] = 1 | (1 << 16); // PC=1, CQID=1
        sqe[6] = self.io_sq.paddr as u32;
        sqe[7] = (self.io_sq.paddr >> 32) as u32;
        match self.enviar_cmd(&sqe, 0, true) {
            Some((0, _)) => {
                serial::write_str("[NVME] Cola I/O SQ creada (qid=1)\n");
                true
            }
            otro => {
                serial::write_str("[NVME] Fallo al crear la cola I/O SQ (status=");
                serial::write_u32(otro.map(|(s, _)| s as u32).unwrap_or(0xFFFF));
                serial::write_str(")\n");
                false
            }
        }
    }

    /// IDENTIFY CONTROLLER: número de serie, modelo y firmware LEÍDOS del silicio.
    fn identify_controller(&mut self) -> bool {
        for b in self.identify_buf.bytes_mut().iter_mut() { *b = 0; }
        let cid = self.siguiente_cid();
        let mut sqe = [0u32; 16];
        sqe[0] = (NVME_ADMIN_IDENTIFY as u32) | ((cid as u32) << 16);
        sqe[1] = 0; // NSID = 0 para el controlador
        sqe[10] = 1; // CNS = 1 (Identify Controller)
        sqe[6] = self.identify_buf.paddr as u32;
        sqe[7] = (self.identify_buf.paddr >> 32) as u32;
        match self.enviar_cmd(&sqe, 0, true) {
            Some((0, _)) => {}
            otro => {
                serial::write_str("[NVME] IDENTIFY CONTROLLER falló (status=");
                serial::write_u32(otro.map(|(s, _)| s as u32).unwrap_or(0xFFFF));
                serial::write_str(")\n");
                return false;
            }
        }
        let mut copia = [0u8; 4096];
        mmio::copiar_desde_dma(&self.identify_buf, &mut copia);
        let datos = &copia[..];
        self.serial_num.copy_from_slice(&datos[4..24]);
        self.model_num.copy_from_slice(&datos[24..64]);
        self.firmware_rev.copy_from_slice(&datos[64..72]);
        self.nn = u32::from_le_bytes([datos[516], datos[517], datos[518], datos[519]]);
        serial::write_str("[NVME] IDENTIFY Controller: serie=\"");
        escribir_texto(&self.serial_num);
        serial::write_str("\" modelo=\"");
        escribir_texto(&self.model_num);
        serial::write_str("\" fw=\"");
        escribir_texto(&self.firmware_rev);
        serial::write_str("\"\n");
        true
    }

    /// [T-209] Namespaces activos: la lista de IDENTIFY CNS=2 (NVMe 1.1+) o,
    /// si el controlador no la da, los NSID 1…min(NN, NVME_MAX_ESPACIOS). Se
    /// guardan los que tienen bloques y un tamaño de bloque de 512 a 4096 B.
    fn enumerar_espacios(&mut self) -> bool {
        let mut ids = [0u32; NVME_MAX_ESPACIOS];
        let mut n_ids = 0usize;
        match self.lista_activos() {
            Some(lista) => {
                for nsid in lista.iter().copied().take_while(|&x| x != 0) {
                    if n_ids == NVME_MAX_ESPACIOS { break; }
                    ids[n_ids] = nsid;
                    n_ids += 1;
                }
            }
            None => {
                let tope = self.nn.max(1).min(NVME_MAX_ESPACIOS as u32);
                for nsid in 1..=tope {
                    ids[n_ids] = nsid;
                    n_ids += 1;
                }
            }
        }
        self.num_espacios = 0;
        for &nsid in &ids[..n_ids] {
            if let Some((nsze, lbads)) = self.identify_namespace(nsid) {
                self.espacios[self.num_espacios] = (nsid, nsze, lbads);
                self.num_espacios += 1;
            }
        }
        if self.num_espacios == 0 {
            serial::write_str("[NVME] Sin namespace utilizable\n");
            return false;
        }
        let (_, nsze, lbads) = self.espacios[0];
        self.nsze_blocks = nsze;
        self.total_sectors = nsze;
        self.lba_shift = lbads;
        self.sector_size_bytes = 1u32 << lbads;
        self.total_namespaces = self.num_espacios as u32;
        let bytes = nsze as u128 * self.sector_size_bytes as u128;
        self.capacity_gb = (bytes as f64 / 1_073_741_824.0) as f32;
        true
    }

    /// IDENTIFY CNS=2: hasta 16 NSID activos, en orden; `None` si falla.
    fn lista_activos(&mut self) -> Option<[u32; 16]> {
        for b in self.identify_buf.bytes_mut().iter_mut() { *b = 0; }
        let cid = self.siguiente_cid();
        let mut sqe = [0u32; 16];
        sqe[0] = (NVME_ADMIN_IDENTIFY as u32) | ((cid as u32) << 16);
        sqe[1] = 0; // los NSID mayores que 0
        sqe[10] = 2; // CNS = 2 (Active Namespace ID list)
        sqe[6] = self.identify_buf.paddr as u32;
        sqe[7] = (self.identify_buf.paddr >> 32) as u32;
        match self.enviar_cmd(&sqe, 0, true) {
            Some((0, _)) => {}
            _ => {
                // Un error de orden no es un fallo del controlador: se prueba
                // con los NSID seguidos.
                self.errors = self.errors.saturating_sub(1);
                return None;
            }
        }
        let mut copia = [0u8; 64];
        mmio::copiar_desde_dma(&self.identify_buf, &mut copia);
        let mut v = [0u32; 16];
        for (i, x) in v.iter_mut().enumerate() {
            *x = u32::from_le_bytes([copia[4 * i], copia[4 * i + 1], copia[4 * i + 2], copia[4 * i + 3]]);
        }
        Some(v)
    }

    /// IDENTIFY NAMESPACE: NSZE (bloques) y LBADS (tamaño de bloque) reales.
    fn identify_namespace(&mut self, nsid: u32) -> Option<(u64, u8)> {
        for b in self.identify_buf.bytes_mut().iter_mut() { *b = 0; }
        let cid = self.siguiente_cid();
        let mut sqe = [0u32; 16];
        sqe[0] = (NVME_ADMIN_IDENTIFY as u32) | ((cid as u32) << 16);
        sqe[1] = nsid;
        sqe[10] = 0; // CNS = 0 (Identify Namespace)
        sqe[6] = self.identify_buf.paddr as u32;
        sqe[7] = (self.identify_buf.paddr >> 32) as u32;
        match self.enviar_cmd(&sqe, 0, true) {
            Some((0, _)) => {}
            otro => {
                serial::write_str("[NVME] IDENTIFY NAMESPACE ");
                serial::write_u32(nsid);
                serial::write_str(" falló (status=");
                serial::write_u32(otro.map(|(s, _)| s as u32).unwrap_or(0xFFFF));
                serial::write_str(")\n");
                return None;
            }
        }
        let mut copia = [0u8; 4096];
        mmio::copiar_desde_dma(&self.identify_buf, &mut copia);
        let d = &copia[..];
        let nsze = u64::from_le_bytes([d[0], d[1], d[2], d[3], d[4], d[5], d[6], d[7]]);
        let flbas = d[26] & 0x0F;
        let lbads = d[128 + (flbas as usize) * 4 + 2];
        if nsze == 0 || lbads < 9 || lbads > 12 {
            serial::write_str("[NVME] Namespace ");
            serial::write_u32(nsid);
            serial::write_str(" con parámetros no utilizables\n");
            return None;
        }
        let bytes = nsze as u128 * (1u128 << lbads);
        let gib = (bytes as f64 / 1_073_741_824.0) as f32;
        serial::write_str("[NVME] Namespace ");
        serial::write_u32(nsid);
        serial::write_str(": NSZE=");
        serial::write_u64(nsze);
        serial::write_str(" LBADS=");
        serial::write_u32(1u32 << lbads);
        serial::write_str(" B -> capacidad ");
        let centesimas = (gib * 100.0) as u32;
        serial::write_u32(centesimas / 100);
        serial::write_str(if centesimas % 100 < 10 { ".0" } else { "." });
        serial::write_u32(centesimas % 100);
        serial::write_str(" GiB\n");
        Some((nsze, lbads))
    }
}
