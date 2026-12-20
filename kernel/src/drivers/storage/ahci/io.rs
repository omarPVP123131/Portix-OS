//! Órdenes DMA de lectura, escritura y vaciado en un puerto AHCI.
//!
//! Separado de `drivers/storage/ahci.rs` sin cambios en el código (T-263).

use super::*;

impl AhciController {
    pub(super) fn scan_pci(&mut self) -> bool {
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
                    if ((cls >> 24) & 0xFF) as u8 == AHCI_PCI_CLASS
                        && ((cls >> 16) & 0xFF) as u8 == AHCI_PCI_SUBCLASS
                        && ((cls >> 8) & 0xFF) as u8 == AHCI_PCI_PROGIF
                    {
                        let bar5 = unsafe { pci_read32(b, d, f, 0x24) };
                        let abar = (bar5 as u64) & !0x7FF;
                        let cmd = unsafe { pci_read32(b, d, f, 0x04) } as u16;
                        unsafe { pci_write16(b, d, f, 0x04, cmd | 0x06) };
                        self.pci_bus = b;
                        self.pci_device = d;
                        self.pci_function = f;
                        self.vendor_id = vid;
                        self.device_id = (fid >> 16) as u16;
                        self.abar = abar;
                        self.is_hardware_present = crate::drivers::mmio::map_mmio(abar, 0x2000);
                        serial::write_str("[AHCI] Controlador AHCI detectado en PCI ");
                        serial::write_hex(b as usize);
                        serial::write_str(":");
                        serial::write_hex(d as usize);
                        serial::write_str(" ABAR=");
                        serial::write_hex(abar as usize);
                        serial::write_str(" [OK]\n");
                        return true;
                    }
                }
            }
        }
        false
    }

    pub(super) fn init_controller(&mut self) -> bool {
        self.cap = self.r32(0x00);
        self.cap2 = self.r32(0x24);
        self.version = self.r32(0x10);
        self.num_ports = (self.cap & 0x1F) + 1;
        let pi = self.r32(0x0C);
        self.ports_implemented = pi;
        serial::write_str("[AHCI] CAP=");
        serial::write_hex(self.cap as usize);
        serial::write_str(" VS=");
        serial::write_hex(self.version as usize);
        serial::write_str(" PI=");
        serial::write_hex(pi as usize);
        serial::write_str(" (");
        serial::write_u32(self.num_ports);
        serial::write_str(" puertos)\n");

        // Habilitar AHCI (GHC.AE) sin tocar el reset ni las interrupciones.
        let ghc = self.r32(0x04);
        self.w32(0x04, ghc | HBA_GHC_AE);
        self.is_enabled = (self.r32(0x04) & HBA_GHC_AE) != 0;

        // Memoria del HBA: lista de comandos (1 KiB), FIS (256 B), tabla de
        // comando (256 B, alineada a 128) y búferes de datos.
        let cmd_list = mmio::dma_alloc(1024, 1024);
        let fis_base = mmio::dma_alloc(256, 256);
        let cmd_table = mmio::dma_alloc(256, 256);
        let data = mmio::dma_alloc(4096, 4096);
        let identify = mmio::dma_alloc(512, 512);
        match (cmd_list, fis_base, cmd_table, data, identify) {
            (Some(a), Some(b), Some(c), Some(d), Some(e)) => {
                self.cmd_list = a;
                self.fis_base = b;
                self.cmd_table = c;
                self.data = d;
                self.identify = e;
            }
            _ => {
                serial::write_str("[AHCI] Sin memoria física contigua para el HBA\n");
                return false;
            }
        }

        // ── Reconocimiento de puertos: DET y SIG leídos del silicio ─────────
        let mut any_disk = false;
        for p in 0..MAX_PORTS {
            let imp = (pi & (1 << p)) != 0;
            self.ports[p].implemented = imp;
            if !imp { continue; }
            let base = self.port_base(p);
            let ssts = mmio::mmio_read32(base, PORT_SSTS);
            let det = (ssts & 0x0F) as u8;
            let sig = mmio::mmio_read32(base, PORT_SIG);
            self.ports[p].det = det;
            self.ports[p].sig = sig;
            self.ports[p].speed_gen = ((ssts >> 4) & 0x0F) as u8;
            self.ports[p].present = det == 0x03;
            self.ports[p].es_atapi = sig == 0xEB14_0101;
            serial::write_str("[AHCI] Puerto ");
            serial::write_u32(p as u32);
            serial::write_str(": DET=");
            serial::write_u32(det as u32);
            serial::write_str(" SIG=");
            serial::write_hex(sig as usize);
            serial::write_str(if self.ports[p].present { " -> DISCO PRESENTE" } else { " -> sin dispositivo" });
            serial::write_str("\n");
            if self.ports[p].present && !self.ports[p].es_atapi {
                if self.start_engine(p) {
                    if self.identify_device(p) {
                        if self.active_disk < 0 {
                            self.active_disk = p as i8;
                        }
                        any_disk = true;
                    }
                }
            }
        }
        if !any_disk && self.active_disk < 0 {
            serial::write_str("[AHCI] Controlador operativo sin disco ATA identificado\n");
        }
        true
    }
}
