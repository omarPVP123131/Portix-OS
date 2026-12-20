// drivers/src/storage/ata.rs — PORTIX Kernel v0.8.0
//
// CAMBIOS v0.8.0 — Fix "no se detecta drive ATA" en comandos del terminal:
//
//   PROBLEMA RAÍZ:
//     mount_vol() en disk.rs llamaba AtaBus::scan() en CADA comando de disco.
//     scan() → identify() → reset_and_init() (soft-reset del canal ATA).
//     QEMU/VirtualBox no toleran un segundo reset mientras el canal ya está
//     activo → el drive "desaparece" y todos los comandos fallan tras el primero.
//     Síntoma visible: ls y diskpart funcionan, edit/touch/cat fallan con
//     "no se detecta ningún drive ATA".
//
//   SOLUCIÓN — DriveInfo estático en BSS (sin Mutex, sin std):
//
//     ┌─────────────────────────────────────────────────────────────────┐
//     │  main.rs (boot)                                                 │
//     │    AtaBus::scan()  ← único scan(), único reset_and_init()       │
//     │    store_primary_drive_info(info)  ← guarda DriveInfo en BSS    │
//     │                                                                 │
//     │  disk.rs (cada comando)                                         │
//     │    get_cached_drive_info()   ← lee BSS, NO toca hardware        │
//     │    AtaDrive::from_info(info) ← construye handle (ya existía)    │
//     │    Fat32Volume::mount(drive) ← monta FAT32 normalmente          │
//     └─────────────────────────────────────────────────────────────────┘
//
//   POR QUÉ NO Mutex/Spinlock:
//     - Kernel bare-metal single-threaded → no hay carreras de datos.
//     - Mutex requeriría implementar un tipo de sincronización custom o
//       importar una crate externa (spin), añadiendo complejidad innecesaria.
//     - DriveInfo es Copy, la escritura en boot es atómica en términos
//       de secuenciación del programa.
//
//   ARCHIVOS MODIFICADOS:
//     - drivers/src/storage/ata.rs   ← este archivo (añade CACHED_DRIVE + fns)
//     - console/terminal/commands/disk.rs ← mount_vol usa get_cached_drive_info
//     - kernel/src/main.rs           ← llama store_primary_drive_info en boot
//
//   INVARIANTES GARANTIZADOS POST-PATCH:
//     1. reset_and_init() solo se ejecuta UNA vez (durante scan() en boot).
//     2. Todos los comandos del terminal usan el DriveInfo cacheado.
//     3. diskpart conserva su scan() propio (comando de diagnóstico).
//     4. diskread/diskedit para drives != Primary0 pueden hacer scan puntual.
//     5. Si no hay drive cacheado → error descriptivo, no panic.
//
// ─────────────────────────────────────────────────────────────────────────────
// Driver ATA PIO (Programmed I/O) para acceso a discos duros.
//
// Canales soportados:
//   Canal primario   → base 0x1F0, control 0x3F6
//   Canal secundario → base 0x170, control 0x376
//
// Modos:
//   LBA28  → hasta 128 GiB  (sector < 0x0FFF_FFFF)
//   LBA48  → hasta 128 PiB  (sector ≤ 0xFFFF_FFFF_FFFF)
//
// CAMBIOS v0.7.5 (robustez) — conservados íntegros:
//   - Inicialización del canal: soft reset + deshabilitar IRQs (nIEN)
//   - drive_select(): espera BSY=0 Y RDY=1 tras seleccionar drive
//   - features register a 0 antes de cada comando
//   - wait_drq(): timeout finito (100 000 iteraciones)
//   - pio_write_sector(): pequeña pausa entre palabras
//   - Escritura: poll DRQ después de enviar el comando
//   - flush() comprueba ERR/DF en el status final
//   - Todos los timeout devuelven AtaError::Timeout

#![allow(dead_code)]

use core::fmt;
use crate::arch::Spinlock;
use crate::drivers::serial;
use crate::drivers::storage::traits::BlockDevice;

// Submódulos separados de este fichero (T-263); se reexportan enteros.
mod channel;
mod pio;
mod bus;
mod dma;
pub(crate) use channel::*;
pub use pio::*;
pub use bus::*;
pub use dma::*;

// ── Puertos ATA ────────────────────────────────────────────────────────────────

/// Offsets desde la base del canal
pub(crate) mod reg {
    pub const DATA:       u16 = 0;
    pub const ERROR:      u16 = 1;
    pub const FEATURES:   u16 = 1;
    pub const SECTOR_CNT: u16 = 2;
    pub const LBA_LO:     u16 = 3;
    pub const LBA_MID:    u16 = 4;
    pub const LBA_HI:     u16 = 5;
    pub const DRIVE_HEAD: u16 = 6;
    pub const STATUS:     u16 = 7;
    pub const COMMAND:    u16 = 7;
}

mod status {
    pub const ERR: u8 = 1 << 0;
    pub const DRQ: u8 = 1 << 3;
    pub const DF:  u8 = 1 << 5;
    pub const RDY: u8 = 1 << 6;
    pub const BSY: u8 = 1 << 7;
}

mod dctl {
    pub const NIEN:  u8 = 1 << 1;
    pub const SRST:  u8 = 1 << 2;
    pub const HOB:   u8 = 1 << 7;
}

pub(crate) mod cmd {
    pub const READ_DMA:        u8 = 0xC8;
    pub const READ_DMA_EXT:    u8 = 0x25;
    pub const WRITE_DMA:       u8 = 0xCA;
    pub const WRITE_DMA_EXT:   u8 = 0x35;
    pub const READ_PIO:        u8 = 0x20;
    pub const READ_PIO_EXT:    u8 = 0x24;
    pub const WRITE_PIO:       u8 = 0x30;
    pub const WRITE_PIO_EXT:   u8 = 0x34;
    pub const CACHE_FLUSH:     u8 = 0xE7;
    pub const CACHE_FLUSH_EXT: u8 = 0xEA;
    pub const IDENTIFY:        u8 = 0xEC;
    pub const IDENTIFY_PACKET: u8 = 0xA1;
    pub const PACKET:          u8 = 0xA0;
}

// ── Tipos públicos ─────────────────────────────────────────────────────────────

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum DriveId {
    Primary0   = 0,
    Primary1   = 1,
    Secondary0 = 2,
    Secondary1 = 3,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum DriveType {
    Ata,
    Atapi,
    /// Raíz ext2 en RAM que entrega el cargador al arrancar desde ISO.
    RamDisk,
    /// [T-209] Namespace `espacio` (NSID) del controlador NVMe `controlador`:
    /// en /dev y /proc/diskstats es `nvme<c>n<n>` (mayor 259).
    Nvme { controlador: u8, espacio: u32 },
}

impl DriveType {
    /// [T-209] Disco de datos (IDE/SATA o NVMe): ni un lector óptico ni la
    /// raíz en RAM de la ISO. Es lo que puede llevar la raíz, montarse y
    /// recibir el instalador.
    pub fn es_disco(self) -> bool {
        matches!(self, DriveType::Ata | DriveType::Nvme { .. })
    }
}

#[derive(Clone, Copy)]
pub struct DriveInfo {
    pub id:            DriveId,
    pub kind:          DriveType,
    pub total_sectors: u64,
    pub capacity_mib:  u64,
    pub lba48:         bool,
    pub model:         [u8; 40],
    pub firmware:      [u8; 8],
    pub serial:        [u8; 20],
    /// [2.1.1] DMA según IDENTIFY: 0 = no lo declara (o no es un disco IDE),
    /// 1 = lo declara sin modo seleccionado, 2 = con un modo (MWDMA/UDMA)
    /// ya seleccionado (lo deja la BIOS en hardware real).
    pub modo_dma:      u8,
}

impl DriveInfo {
    pub fn model_str(&self) -> &str {
        let end = self.model
            .iter()
            .rposition(|&b| b != b' ' && b != 0)
            .map(|i| i + 1)
            .unwrap_or(0);
        core::str::from_utf8(&self.model[..end]).unwrap_or("?")
    }
    pub fn serial_str(&self) -> &str {
        let end = self.serial
            .iter()
            .rposition(|&b| b != b' ' && b != 0)
            .map(|i| i + 1)
            .unwrap_or(0);
        core::str::from_utf8(&self.serial[..end]).unwrap_or("?")
    }
    pub fn firmware_str(&self) -> &str {
        let end = self.firmware
            .iter()
            .rposition(|&b| b != b' ' && b != 0)
            .map(|i| i + 1)
            .unwrap_or(0);
        core::str::from_utf8(&self.firmware[..end]).unwrap_or("?")
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum AtaError {
    NoDrive,
    DeviceError(u8),
    DriveFault,
    Timeout,
    OutOfRange,
    BadBuffer,
}

impl fmt::Display for AtaError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            AtaError::NoDrive        => write!(f, "no hay drive"),
            AtaError::DeviceError(e) => write!(f, "error del dispositivo (0x{:02X})", e),
            AtaError::DriveFault     => write!(f, "fallo del drive"),
            AtaError::Timeout        => write!(f, "timeout"),
            AtaError::OutOfRange     => write!(f, "sector fuera de rango"),
            AtaError::BadBuffer      => write!(f, "buffer debe ser múltiplo de 512 bytes"),
        }
    }
}

pub type AtaResult<T> = Result<T, AtaError>;

// ── Canal ATA (privado) ────────────────────────────────────────────────────────

