//! Bus ATA: canales, sondeo de discos, caché del disco primario e IDENTIFY.
//!
//! Separado de `drivers/storage/ata.rs` sin cambios en el código (T-263).

use super::*;

pub(crate) fn resolve_channel(id: DriveId) -> (&'static Channel, bool) {
    match id {
        DriveId::Primary0   => (&PRIMARY,   false),
        DriveId::Primary1   => (&PRIMARY,   true),
        DriveId::Secondary0 => (&SECONDARY, false),
        DriveId::Secondary1 => (&SECONDARY, true),
    }
}

pub(crate) static PRIMARY:   Channel = Channel::primary();
pub(crate) static SECONDARY: Channel = Channel::secondary();

pub struct AtaBus {
    drives: [Option<DriveInfo>; 4],
    pub(super) count:  usize,
}

impl AtaBus {
    /// Detecta todos los drives ATA presentes.
    /// ⚠️  Llama reset_and_init() internamente.
    ///     Debe invocarse UNA SOLA VEZ en main.rs durante el arranque.
    ///     Llamarlo de nuevo mata el canal en QEMU/VirtualBox.
    pub fn scan() -> Self {
        let slots: [(DriveId, &'static Channel, bool); 4] = [
            (DriveId::Primary0,   &PRIMARY,   false),
            (DriveId::Primary1,   &PRIMARY,   true),
            (DriveId::Secondary0, &SECONDARY, false),
            (DriveId::Secondary1, &SECONDARY, true),
        ];

        let mut drives = [None; 4];
        let mut count  = 0;

        // Un único SRST por canal. No enviar IDENTIFY si el reset no terminó.
        let primary_ready = unsafe { PRIMARY.reset_and_init() };
        let secondary_ready = unsafe { SECONDARY.reset_and_init() };
        if !primary_ready { serial::log("ATA", "SRST primario no confirmado; se omite el canal"); }
        if !secondary_ready { serial::log("ATA", "SRST secundario no confirmado; se omite el canal"); }

        for (id, chan, is_slave) in slots {
            let channel_ready = match id {
                DriveId::Primary0 | DriveId::Primary1 => primary_ready,
                DriveId::Secondary0 | DriveId::Secondary1 => secondary_ready,
            };
            if !channel_ready { continue; }
            if let Some(words) = unsafe { chan.identify_no_reset(is_slave) } {
                drives[id as usize] = Some(parse_identify(words, id));
                count += 1;
            }
        }

        AtaBus { drives, count }
    }

    pub fn count(&self) -> usize { self.count }

    pub fn info(&self, id: DriveId) -> Option<&DriveInfo> {
        self.drives[id as usize].as_ref()
    }

    pub fn drive(&self, id: DriveId) -> Option<AtaDrive> {
        let info = self.drives[id as usize]?;
        Some(AtaDrive::from_info(info))
    }

    pub fn iter(&self) -> impl Iterator<Item = &DriveInfo> {
        self.drives.iter().filter_map(|d| d.as_ref())
    }
}

// ═══════════════════════════════════════════════════════════════════════════════
//  CACHÉ GLOBAL DE DriveInfo — NUEVO en v0.8.0
// ═══════════════════════════════════════════════════════════════════════════════
//
// Por qué un static mut con bool en lugar de Option<DriveInfo>:
//   Option<T> no es const-initializable en no_std cuando T no implementa
//   el trait const Default. DriveInfo contiene enums que no tienen valor
//   "cero" claro para el inicializador estático. Usar un struct wrapper
//   con un campo `valid: bool` es el patrón idiomático en kernels Rust
//   bare-metal (ver también Linux/Redox).
//
// Seguridad:
//   El kernel PORTIX es single-threaded. No existen preemption ni ISRs
//   que modifiquen este dato. La escritura ocurre una sola vez en boot
//   y todas las lecturas son posteriores → no hay carreras de datos.
//   El compilador no puede reordenar más allá de la barrera de boot
//   porque la escritura y las lecturas están en funciones distintas
//   compiladas por separado.

struct CachedDrive {
    pub(super) info:  DriveInfo,
    valid: bool,
}

// Valor dummy para inicialización estática. Solo usado para que el
// compilador pueda inicializar la BSS. Nunca se lee si valid == false.
const DUMMY_INFO: DriveInfo = DriveInfo {
    id:            DriveId::Primary0,
    kind:          DriveType::Ata,
    total_sectors: 0,
    capacity_mib:  0,
    lba48:         false,
    model:         [b' '; 40],
    firmware:      [b' ';  8],
    serial:        [b' '; 20],
    dma_mode:      0,
};

static CACHED_DRIVE: Spinlock<CachedDrive> = Spinlock::new(CachedDrive {
    info:  DUMMY_INFO,
    valid: false,
});

/// Guarda el DriveInfo del Primary0 en el caché global.
///
/// **Llamar UNA SOLA VEZ desde `main.rs`**, justo después del primer
/// `AtaBus::scan()` exitoso, antes de lanzar el loop principal.
///
/// Ejemplo en main.rs:
/// ```rust
/// let ata = ata::AtaBus::scan();
/// ata::log_drives(&ata);
/// if let Some(info) = ata.info(ata::DriveId::Primary0) {
///     ata::store_primary_drive_info(*info);
/// }
/// ```
pub fn store_primary_drive_info(info: DriveInfo) {
    let mut guard = CACHED_DRIVE.lock();
    guard.info  = info;
    guard.valid = true;
}

/// Devuelve el DriveInfo cacheado del Primary0.
///
/// Returns `None` si `store_primary_drive_info` no fue llamado todavía
/// (no debería ocurrir en operación normal).
///
/// **NO toca el hardware.** Seguro de llamar en cualquier momento.
/// Usar junto con `AtaDrive::from_info()` para acceso sin re-escanear.
///
/// Ejemplo en disk.rs:
/// ```rust
/// let info = match get_cached_drive_info() {
///     Some(i) => i,
///     None => { /* error */ return; }
/// };
/// let drive = AtaDrive::from_info(info);
/// let vol = Fat32Volume::mount(drive)?;
/// ```
pub fn get_cached_drive_info() -> Option<DriveInfo> {
    let guard = CACHED_DRIVE.lock();
    if guard.valid {
        Some(guard.info)
    } else {
        None
    }
}

// ── Parseo de IDENTIFY ────────────────────────────────────────────────────────

fn parse_identify(words: [u16; 256], id: DriveId) -> DriveInfo {
    let kind = if words[0] & 0x8000 != 0 { DriveType::Atapi } else { DriveType::Ata };

    let mut model    = [b' '; 40];
    let mut firmware = [b' ';  8];
    let mut serial   = [b' '; 20];

    for i in 0..20usize {
        let w = words[27 + i];
        model[i * 2]     = (w >> 8) as u8;
        model[i * 2 + 1] = (w & 0xFF) as u8;
    }
    for i in 0..4usize {
        let w = words[23 + i];
        firmware[i * 2]     = (w >> 8) as u8;
        firmware[i * 2 + 1] = (w & 0xFF) as u8;
    }
    for i in 0..10usize {
        let w = words[10 + i];
        serial[i * 2]     = (w >> 8) as u8;
        serial[i * 2 + 1] = (w & 0xFF) as u8;
    }

    let lba48 = words[83] & (1 << 10) != 0;

    let total_sectors = if lba48 {
        (words[100] as u64)
        | ((words[101] as u64) << 16)
        | ((words[102] as u64) << 32)
        | ((words[103] as u64) << 48)
    } else {
        (words[60] as u64) | ((words[61] as u64) << 16)
    };

    // Palabra 49 bit 8: DMA. Modo seleccionado: palabra 63 bits 10:8 (MWDMA) o,
    // si la 88 es válida (palabra 53 bit 2), sus bits 14:8 (UDMA).
    let dma_mode = if words[49] & (1 << 8) == 0 {
        0
    } else if words[63] & 0x0700 != 0 || (words[53] & (1 << 2) != 0 && words[88] & 0x7F00 != 0) {
        2
    } else {
        1
    };

    DriveInfo {
        id, kind, total_sectors,
        capacity_mib: total_sectors / 2048,
        lba48, model, firmware, serial, dma_mode,
    }
}

// ── Helpers de log ────────────────────────────────────────────────────────────

pub fn log_drives(bus: &AtaBus) {

    if bus.count() == 0 {
        serial::log("ATA", "ningun drive detectado");
        return;
    }

    for info in bus.iter() {
        let label = match info.id {
            DriveId::Primary0   => "pri/master",
            DriveId::Primary1   => "pri/slave ",
            DriveId::Secondary0 => "sec/master",
            DriveId::Secondary1 => "sec/slave ",
        };
        let kind_s = match info.kind { DriveType::Atapi => "ATAPI", DriveType::RamDisk => "RAM  ", DriveType::Ata => "ATA  ", DriveType::Nvme { .. } => "NVMe " };
        let lba_s  = if info.lba48 { "LBA48" } else { "LBA28" };

        let mut tmp = [0u8; 20];
        let mib_s = crate::util::fmt::fmt_u64(info.capacity_mib, &mut tmp);

        serial::write_str("ATA ["); serial::write_str(label);
        serial::write_str("] ");    serial::write_str(kind_s);
        serial::write_str(" ");     serial::write_str(lba_s);
        serial::write_str("  ");    serial::write_str(mib_s);
        serial::write_str(" MiB  ");serial::write_str(info.model_str());
        serial::write_str("\n");
    }
}
