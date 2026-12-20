// kernel/src/drivers/silicon.rs — Ensayo de SILICIO REAL (verificación de drivers)
//
// Un driver no está terminado cuando compila: está terminado cuando se comprueba
// sobre el hardware. Este módulo ejecuta el ensayo de aceptación de los cuatro
// controladores bare-metal y publica el resultado en el registro del kernel con
// marcadores estables (los mismos que consume `scripts/silicon_probe.py`).
//
// Qué se comprueba, y por qué cada comprobación vale:
//
//   * NVMe — identidad LEÍDA del controlador (número de serie, modelo y firma
//     "PORTIX-NVME-SILICIO-LBA0" escrita por el HOST en el bloque 0 del disco) y
//     ensayo de ida y vuelta: el kernel escribe un patrón en el último bloque y
//     lo relee. Si el camino MMIO/DMA estuviera mal (direcciones físicas mal
//     calculadas, colas mal programadas), la firma no aparecería y el patrón no
//     volvería.
//   * AHCI/SATA — modelo y capacidad LBA48 del disco real, firma del host en el
//     bloque 0 e ida y vuelta por DMA (READ/WRITE DMA EXT).
//   * xHCI/USB — descriptor de dispositivo leído por transferencias de control
//     EP0 (VID:PID, clase), endpoints bulk del descriptor de configuración y,
//     si el dispositivo es de almacenamiento masivo, firma del host en el
//     bloque 0 leída por SCSI READ(10) sobre Bulk-Only Transport.
//   * HDA — códecs que responden en el enlace (STATESTS) y su identidad leída
//     por verbos inmediatos (Vendor/Revision/AFG).
//
// Y hay una comprobación NEGATIVA: arrancando sin los dispositivos
// (`silicon=False` en el runner), los drivers deben declarar el silicio ausente
// en lugar de informar de hardware inexistente.
#![allow(dead_code)]

// Sin deuda de `// SAFETY:` (RFC-0024, regla 7; T-214): clippy vigila que siga así.
#![deny(clippy::undocumented_unsafe_blocks)]
use alloc::string::String;
use crate::drivers::serial;

/// Firma que el anfitrión escribe en el bloque 0 de cada disco de prueba.
pub const NVME_SIGNATURE: &[u8] = b"PORTIX-NVME-SILICIO-LBA0";
pub const SATA_SIGNATURE: &[u8] = b"PORTIX-AHCI-SATA-LBA0";
pub const USB_SIGNATURE: &[u8] = b"PORTIX-XHCI-USB-LBA0";

#[derive(Clone, Copy)]
pub struct SiliconResult {
    pub nvme_present: bool,
    pub nvme_operational: bool,
    pub nvme_signature_ok: bool,
    pub nvme_round_trip: bool,
    pub sata_present: bool,
    pub sata_disk: bool,
    pub sata_signature_ok: bool,
    pub sata_round_trip: bool,
    pub usb_present: bool,
    pub usb_descriptor: bool,
    pub usb_mass_storage: bool,
    pub usb_signature_ok: bool,
    pub usb_round_trip: bool,
    pub hda_present: bool,
    pub hda_codec: bool,
    pub nvme_capacity: u64,
    pub sata_capacity: u64,
    pub usb_capacity: u64,
}

impl SiliconResult {
    pub const fn empty() -> Self {
        Self {
            nvme_present: false, nvme_operational: false, nvme_signature_ok: false, nvme_round_trip: false,
            sata_present: false, sata_disk: false, sata_signature_ok: false, sata_round_trip: false,
            usb_present: false, usb_descriptor: false, usb_mass_storage: false, usb_signature_ok: false,
            usb_round_trip: false, hda_present: false, hda_codec: false,
            nvme_capacity: 0, sata_capacity: 0, usb_capacity: 0,
        }
    }

    /// ¿Se ha ejecutado ya un ensayo? (distingue "aún no medido" de "ausente")
    pub const fn measured(&self) -> bool { self.nvme_present || self.sata_present || self.usb_present || self.hda_present }

    /// Veredicto estricto: el ensayo sólo se declara superado cuando los CUATRO
    /// controladores están presentes y además verificados con medidas reales
    /// (identidad leída del controlador, firma del anfitrión y ensayo de ida y
    /// vuelta). Antes bastaba con que "lo ausente no fallara", lo que convertía
    /// un arranque sin hardware en un PASS vacío: exactamente la telemetría
    /// falsa que este frente debe eliminar.
    pub fn all_ok(&self) -> bool {
        let nvme_ok = self.nvme_present && self.nvme_operational && self.nvme_signature_ok && self.nvme_round_trip;
        let sata_ok = self.sata_present && self.sata_disk && self.sata_signature_ok && self.sata_round_trip;
        let usb_ok = self.usb_present && self.usb_descriptor && self.usb_mass_storage
            && self.usb_signature_ok && self.usb_round_trip;
        let hda_ok = self.hda_present && self.hda_codec;
        nvme_ok && sata_ok && usb_ok && hda_ok
    }

    /// ¿Faltó absolutamente todo el silicio? (ningún controlador en el bus)
    pub const fn all_absent(&self) -> bool { !self.measured() }

    /// Veredicto en una sola cadena, para que la consola nunca improvise:
    /// PASS sólo con los cuatro verificados, AUSENTE si no hay nada que medir.
    pub fn verdict(&self) -> &'static str {
        if self.all_ok() { "[SILICIO-PASS]" }
        else if self.all_absent() { "[SILICIO-AUSENTE]" }
        else { "[SILICIO-FAIL]" }
    }
}

/// [2.1.1] El ensayo corre en CADA arranque. Antes escribía un patrón en el
/// último sector de todo disco NVMe, SATA y USB: en un disco real con GPT ahí
/// está la cabecera de respaldo, y en un pen drive puede estar el propio
/// Portix. Ahora sólo se escribe (y se restaura) si el sector 0 lleva la firma
/// que el anfitrión de la suite pone en sus discos de prueba; en cualquier
/// otro disco se lee el último sector y no se escribe nada.
fn report_read_only(device: &str, ok: bool) {
    serial::write_str("[SILICIO-");
    serial::write_str(device);
    serial::write_str("-LECTURA] disco sin firma de prueba: ultimo sector leido, nada escrito -> ");
    serial::write_str(if ok { "OK" } else { "FALLO" });
    serial::write_str("\n");
}

/// Ejecuta el ensayo completo y publica los marcadores en el registro del kernel.
pub fn run_test() -> SiliconResult {
    let mut r = SiliconResult::empty();
    serial::write_str("\n[SILICIO] ===== ENSAYO DE SILICIO REAL (drivers bare-metal) =====\n");

    // ── NVMe ────────────────────────────────────────────────────────────────
    {
        let mut nvme = crate::drivers::storage::nvme::GLOBAL_NVME.lock();
        nvme.probe_and_init();
        r.nvme_present = nvme.is_hardware_present;
        r.nvme_operational = nvme.is_initialized;
        r.nvme_capacity = nvme.nsze_blocks;
        if r.nvme_operational {
            let mut block = [0u8; 512];
            if nvme.read_lba0(&mut block) {
                r.nvme_signature_ok = block.starts_with(NVME_SIGNATURE);
                { let _line = crate::drivers::serial::block(); // [2.2.0] una sola linea en la serie
                    serial::write_str("[SILICIO-NVME-LBA0] bloque 0 del namespace leido por DMA: \"");
                    write_ascii(&block[..NVME_SIGNATURE.len()]);
                    serial::write_str("\" (firma del anfitrion=");
                    serial::write_str(if r.nvme_signature_ok { "COINCIDE" } else { "NO COINCIDE" });
                    serial::write_str(")\n");
                }
            }
            if r.nvme_signature_ok {
                r.nvme_round_trip = nvme.self_test();
                { let _line = crate::drivers::serial::block(); // [2.2.0] una sola linea en la serie
                    serial::write_str("[SILICIO-NVME-ROUNDTRIP] patron escrito, releido y restaurado en el bloque ");
                    serial::write_u64(nvme.round_trip_lba);
                    serial::write_str(" -> ");
                    serial::write_str(if r.nvme_round_trip { "COINCIDE" } else { "NO COINCIDE" });
                    serial::write_str("\n");
                }
            } else {
                report_read_only("NVME", nvme.read_test());
            }
        }
        serial::write_str("[SILICIO-NVME] presente=");
        serial::write_str(if r.nvme_present { "SI" } else { "NO" });
        serial::write_str(" operativo=");
        serial::write_str(if r.nvme_operational { "SI" } else { "NO" });
        serial::write_str(" bloques=");
        serial::write_u64(r.nvme_capacity);
        serial::write_str(" errores=");
        serial::write_u64(nvme.errors);
        serial::write_str("\n");
    }

    // ── AHCI/SATA ───────────────────────────────────────────────────────────
    {
        let mut ahci = crate::drivers::storage::ahci::GLOBAL_AHCI.lock();
        r.sata_present = ahci.is_hardware_present;
        if r.sata_present && ahci.active_disk >= 0 {
            let p = ahci.active_disk as usize;
            r.sata_disk = true;
            r.sata_capacity = ahci.ports[p].lba48_sectors;
            let mut block = [0u8; 512];
            if ahci.read_lba0(&mut block) {
                r.sata_signature_ok = block.starts_with(SATA_SIGNATURE);
                { let _line = crate::drivers::serial::block(); // [2.2.0] una sola linea en la serie
                    serial::write_str("[SILICIO-SATA-LBA0] bloque 0 del disco leido por READ DMA EXT: \"");
                    write_ascii(&block[..SATA_SIGNATURE.len()]);
                    serial::write_str("\" (firma del anfitrion=");
                    serial::write_str(if r.sata_signature_ok { "COINCIDE" } else { "NO COINCIDE" });
                    serial::write_str(")\n");
                }
            }
            if r.sata_signature_ok {
                r.sata_round_trip = ahci.self_test();
                serial::write_str("[SILICIO-SATA-ROUNDTRIP] patron escrito, releido y restaurado en el bloque ");
                serial::write_u64(ahci.ports[p].lba48_sectors.saturating_sub(1));
                serial::write_str(" -> ");
                serial::write_str(if r.sata_round_trip { "COINCIDE" } else { "NO COINCIDE" });
                serial::write_str("\n");
            } else {
                report_read_only("SATA", ahci.read_test());
            }
        }
        serial::line(format_args!("[SILICIO-SATA] controlador={} disco={} comandos={} timeouts={}\n",
            if r.sata_present { "SI" } else { "NO" }, if r.sata_disk { "SI" } else { "NO" },
            ahci.commands_issued, ahci.timeouts));
    }

    // ── xHCI/USB ────────────────────────────────────────────────────────────
    {
        let mut usb = crate::drivers::bus::xhci::XHCI_DEV.lock();
        usb.probe_and_init();
        r.usb_present = usb.is_hardware_present;
        r.usb_descriptor = usb.desc_device_ok;
        r.usb_mass_storage = usb.es_mass_storage;
        r.usb_capacity = usb.capacity_sectors;
        if r.usb_descriptor {
            { let _line = crate::drivers::serial::block(); // [2.2.0] una sola linea en la serie
                serial::write_str("[SILICIO-USB-DESCRIPTOR] VID:PID=");
                serial::write_hex(usb.vid as usize);
                serial::write_str(":");
                serial::write_hex(usb.pid as usize);
                serial::write_str(" clase=");
                serial::write_hex(usb.class as usize);
                serial::write_str("/");
                serial::write_hex(usb.subclass as usize);
                serial::write_str("/");
                serial::write_hex(usb.protocol as usize);
                serial::write_str(" (leido por control EP0)\n");
            }
        }
        if r.usb_mass_storage {
            let mut block = [0u8; 512];
            if usb.read_lba0(&mut block) {
                r.usb_signature_ok = block.starts_with(USB_SIGNATURE);
                { let _line = crate::drivers::serial::block(); // [2.2.0] una sola linea en la serie
                    serial::write_str("[SILICIO-USB-LBA0] bloque 0 leido por SCSI READ(10) sobre Bulk-Only: \"");
                    write_ascii(&block[..USB_SIGNATURE.len()]);
                    serial::write_str("\" (firma del anfitrion=");
                    serial::write_str(if r.usb_signature_ok { "COINCIDE" } else { "NO COINCIDE" });
                    serial::write_str(")\n");
                }
            }
            if r.usb_signature_ok {
                r.usb_round_trip = usb.self_test();
                serial::write_str("[SILICIO-USB-ROUNDTRIP] patron escrito, releido y restaurado en el bloque ");
                serial::write_u32(usb.round_trip_lba);
                serial::write_str(" -> ");
                serial::write_str(if r.usb_round_trip { "COINCIDE" } else { "NO COINCIDE" });
                serial::write_str("\n");
            } else {
                report_read_only("USB", usb.read_test());
            }
        }
        serial::line(format_args!("[SILICIO-USB] controlador={} descriptor={} almacenamiento={} puertos_conectados={}\n",
            if r.usb_present { "SI" } else { "NO" }, if r.usb_descriptor { "SI" } else { "NO" },
            if r.usb_mass_storage { "SI" } else { "NO" }, usb.connected_ports));
    }

    // ── HDA ─────────────────────────────────────────────────────────────────
    {
        let hda = crate::drivers::audio::hda::INTEL_HDA.lock();
        r.hda_present = hda.is_hardware_present;
        r.hda_codec = hda.verb_ok;
        serial::line(format_args!("[SILICIO-HDA] controlador={} codecs={} identidad_por_verbos={} vendor=0x{:016X}\n",
            if r.hda_present { "SI" } else { "NO" }, hda.codecs_detected.count_ones(),
            if r.hda_codec { "SI" } else { "NO" }, hda.codec_vendor_id as usize));
    }

    // ── Veredicto ───────────────────────────────────────────────────────────
    let all_good = r.all_ok();
    if all_good {
        serial::write_str("[SILICIO-PASS] los cuatro controladores bare-metal operados sobre hardware real:\n");
        serial::write_str("               NVMe (IDENTIFY + DMA), AHCI/SATA (DMA EXT), xHCI (descriptor EP0) y HDA (verbos)\n");
    } else if r.all_absent() {
        // Prueba negativa: sin dispositivos en el bus no se declara nada
        // operativo ni se inventan métricas. La suite exige esta línea cuando
        // arranca sin silicio, para que un PASS falso sea imposible.
        serial::write_str("[SILICIO-AUSENTE] sin controladores NVMe/SATA/USB/HDA en el bus: nada que medir\n");
    } else {
        serial::write_str("[SILICIO-FAIL] algun controlador PRESENTE no completo su ensayo (ver lineas anteriores)\n");
    }
    r
}

/// Informe completo del estado del silicio (para el comando `silicio`).
pub fn report() -> String {
    let mut out = String::new();
    out.push_str("===== ESTADO DEL SILICIO (medido, no estimado) =====\n");
    out.push_str(&crate::drivers::storage::nvme::GLOBAL_NVME.lock().generate_telemetry());
    out.push('\n');
    out.push_str(&crate::drivers::storage::ahci::GLOBAL_AHCI.lock().generate_telemetry());
    out.push('\n');
    out.push_str(&crate::drivers::bus::xhci::XHCI_DEV.lock().generate_telemetry());
    out.push('\n');
    out.push_str(&crate::drivers::audio::hda::INTEL_HDA.lock().generate_telemetry());
    out
}

/// Último resultado del ensayo (publicado por el arranque y consultable por la
/// terminal y por `/proc/silicon`).
pub static LAST_TEST: crate::arch::Spinlock<SiliconResult> =
    crate::arch::Spinlock::new(SiliconResult::empty());

pub fn record_result(r: SiliconResult) {
    *LAST_TEST.lock() = r;
}

pub fn last_result() -> SiliconResult {
    *LAST_TEST.lock()
}

fn write_ascii(bytes: &[u8]) {
    for &b in bytes {
        if b >= 0x20 && b < 0x7F {
            serial::write_byte(b);
        } else {
            serial::write_str(".");
        }
    }
}
