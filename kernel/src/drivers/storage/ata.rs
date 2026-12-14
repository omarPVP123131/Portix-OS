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

pub(crate) struct Channel {
    pub(crate) base:    u16,
    pub(crate) control: u16,
}

/// [2.1.1] Sectores por orden de lectura PIO (cabe en el contador de 8 bits).
const SECTORES_POR_ORDEN: usize = 128;

impl Channel {
    pub(crate) const fn primary()   -> Self { Channel { base: 0x1F0, control: 0x3F6 } }
    pub(crate) const fn secondary() -> Self { Channel { base: 0x170, control: 0x376 } }

    #[inline] pub(crate) unsafe fn inb(&self, r: u16) -> u8 {
        let v: u8;
        core::arch::asm!("in al, dx",
            out("al") v, in("dx") self.base + r,
            options(nostack, nomem));
        v
    }
    #[inline] pub(crate) unsafe fn outb(&self, r: u16, v: u8) {
        core::arch::asm!("out dx, al",
            in("dx") self.base + r, in("al") v,
            options(nostack, nomem));
    }
    #[inline] pub(crate) unsafe fn inw(&self) -> u16 {
        let v: u16;
        core::arch::asm!("in ax, dx",
            out("ax") v, in("dx") self.base + reg::DATA,
            options(nostack, nomem));
        v
    }
    #[inline] pub(crate) unsafe fn outw(&self, v: u16) {
        core::arch::asm!("out dx, ax",
            in("dx") self.base + reg::DATA, in("ax") v,
            options(nostack, nomem));
    }
    /// [2.1.1] Un sector (256 palabras) con `rep insw`. Con KVM o VirtualBox
    /// cada `in` suelto es una salida de la máquina virtual (256 por sector);
    /// la E/S de cadena el hipervisor la agrupa. Es también lo que hace Linux.
    #[inline] pub(crate) unsafe fn insw_sector(&self, dst: *mut u8) {
        core::arch::asm!("cld", "rep insw",
            in("dx") self.base + reg::DATA,
            inout("rdi") dst => _, inout("rcx") 256usize => _,
            options(nostack));
    }
    #[inline] pub(crate) unsafe fn outsw_sector(&self, src: *const u8) {
        core::arch::asm!("cld", "rep outsw",
            in("dx") self.base + reg::DATA,
            inout("rsi") src => _, inout("rcx") 256usize => _,
            options(nostack, readonly));
    }
    #[inline] pub(crate) unsafe fn ctrl_inb(&self) -> u8 {
        let v: u8;
        core::arch::asm!("in al, dx",
            out("al") v, in("dx") self.control,
            options(nostack, nomem));
        v
    }
    #[inline] pub(crate) unsafe fn ctrl_outb(&self, v: u8) {
        core::arch::asm!("out dx, al",
            in("dx") self.control, in("al") v,
            options(nostack, nomem));
    }

    /// 400 ns de espera. [2.1.1] Medidos con el TSC si ya está calibrado: las 4
    /// lecturas del estado alternativo de antes son 4 salidas de la máquina
    /// virtual con KVM/VirtualBox (más de 1 µs cada una). Sin TSC, como antes.
    #[inline] pub(crate) unsafe fn delay400ns(&self) {
        if !espera_ns(400) {
            for _ in 0..4 { let _ = self.ctrl_inb(); }
        }
    }

    /// Pausa mínima entre palabras en escritura PIO (≈ "jmp $+2").
    #[inline] pub(crate) unsafe fn tiny_pause(&self) {
        let _ = self.ctrl_inb();
    }

    /// Resetea una vez el canal completo y espera la ventana ATA post-SRST.
    ///
    /// Importante: ATA SRST afecta master y slave. Se selecciona el master ANTES
    /// de pulsar SRST; si el slave ausente quedara seleccionado, algunos buses
    /// reportan STATUS=0 mientras el reset del master aún está pendiente.
    ///
    /// 13 pausas de 400 ns mantienen SRST >= 5 us; 5000 pausas añaden >= 2 ms
    /// antes de interpretar el estado. La lectura de Alternate Status durante
    /// esas pausas también deja avanzar callbacks diferidos del emulador, pero
    /// sus valores no se usan como señal de finalización.
    pub(crate) unsafe fn reset_and_init(&self) -> bool {
        self.outb(reg::DRIVE_HEAD, 0xA0);
        self.delay400ns();

        self.ctrl_outb(dctl::NIEN | dctl::SRST);
        for _ in 0..13 { self.delay400ns(); }
        self.ctrl_outb(dctl::NIEN);

        for _ in 0..5_000 { self.delay400ns(); }

        for _ in 0..100_000u32 {
            let st = self.ctrl_inb();
            if st == 0xFF { return false; }
            if st & status::BSY == 0 { return true; }
        }
        self.volcar_estado_timeout();
        false
    }

    /// [b190] Diagnóstico: qué decía el dispositivo cuando se agotó el plazo.
    pub(crate) unsafe fn volcar_estado_timeout(&self) {
        let st = self.ctrl_inb();
        { let _linea = crate::drivers::serial::bloque(); // [2.2.0] una sola linea en la serie
            crate::drivers::serial::write_str("[ATA] TIMEOUT con estado alternativo=");
            crate::drivers::serial::write_hex(st as usize);
            crate::drivers::serial::write_str(" error=");
            crate::drivers::serial::write_hex(self.inb(reg::ERROR) as usize);
            crate::drivers::serial::write_str(" base=");
            crate::drivers::serial::write_hex(self.base as usize);
            crate::drivers::serial::write_str("\n");
        }
    }

    pub(crate) unsafe fn wait_not_busy(&self) -> AtaResult<u8> {
        let mut plazo = PlazoAta::nuevo("BSY=0");
        while plazo.sigue() {
            let st = self.ctrl_inb();
            if st & status::BSY == 0 {
                return Ok(self.inb(reg::STATUS));
            }
        }
        self.volcar_estado_timeout();
        Err(AtaError::Timeout)
    }

    pub(crate) unsafe fn wait_ready(&self) -> AtaResult<()> {
        let mut plazo = PlazoAta::nuevo("RDY");
        while plazo.sigue() {
            let st = self.ctrl_inb();
            if st & status::BSY == 0 && st & status::RDY != 0 {
                let _ = self.inb(reg::STATUS);
                return Ok(());
            }
        }
        self.volcar_estado_timeout();
        Err(AtaError::Timeout)
    }

    pub(crate) unsafe fn wait_drq(&self) -> AtaResult<()> {
        let mut plazo = PlazoAta::nuevo("DRQ");
        while plazo.sigue() {
            let st = self.ctrl_inb();
            if st & status::BSY != 0 { continue; }
            if st & status::ERR != 0 {
                let _ = self.inb(reg::STATUS);
                return Err(AtaError::DeviceError(self.inb(reg::ERROR)));
            }
            if st & status::DF  != 0 {
                let _ = self.inb(reg::STATUS);
                return Err(AtaError::DriveFault);
            }
            if st & status::DRQ != 0 {
                let _ = self.inb(reg::STATUS);
                return Ok(());
            }
        }
        self.volcar_estado_timeout();
        Err(AtaError::Timeout)
    }

    pub(crate) unsafe fn select_drive(&self, head_val: u8) -> AtaResult<()> {
        self.wait_not_busy()?;
        self.outb(reg::DRIVE_HEAD, head_val);
        self.delay400ns();
        self.wait_ready()?;
        Ok(())
    }

    unsafe fn identify_no_reset(&self, is_slave: bool) -> Option<[u16; 256]> {
        let head = if is_slave { 0xB0u8 } else { 0xA0u8 };
        self.outb(reg::DRIVE_HEAD, head);
        self.delay400ns();

        for r in [reg::FEATURES, reg::SECTOR_CNT, reg::LBA_LO, reg::LBA_MID, reg::LBA_HI] {
            self.outb(r, 0);
        }

        self.outb(reg::COMMAND, cmd::IDENTIFY);
        self.delay400ns();

        if self.ctrl_inb() == 0 { return None; }
        if self.wait_not_busy().is_err() { return None; }

        if self.inb(reg::LBA_MID) != 0 || self.inb(reg::LBA_HI) != 0 {
            self.outb(reg::COMMAND, cmd::IDENTIFY_PACKET);
            self.delay400ns();
            if self.wait_not_busy().is_err() { return None; }
        }

        if self.wait_drq().is_err() { return None; }

        let mut buf = [0u16; 256];
        for w in buf.iter_mut() { *w = self.inw(); }
        self.delay400ns();
        Some(buf)
    }
}

/// [b189] Plazo de espera del bus ATA basado en TIEMPO, no en iteraciones.
/// Antes eran 1 000 000 lecturas del registro de estado (≈1 s bajo TCG): un
/// disco lento de verdad —o una imagen en un disco del anfitrión saturado de
/// escrituras pendientes— superaba ese presupuesto y la escritura del
/// superbloque fallaba por "timeout" en el arranque (raíz ext2 sin montar, modo
/// degradado, de forma intermitente). Ahora: mínimo el presupuesto antiguo y,
/// agotado, se sigue esperando hasta ~30·10⁹ ciclos de TSC (10 s a 3 GHz).
/// Un dispositivo colgado sigue dando `Timeout`: el plazo es finito.
///
/// [2.1.1] Con *backoff*: los 16 primeros sondeos van seguidos y luego se
/// intercalan pausas de 1, 2, 4… hasta 64 µs medidas con el TSC (cada 16
/// sondeos se dobla). QEMU completa las lecturas del fichero imagen en otro
/// hilo; sondear sin pausa eran ~220 lecturas de 0x3F6 por orden y, con KVM,
/// cada una una salida de la VM que además disputa el cerrojo de QEMU al hilo
/// que debe terminar la lectura.
pub(crate) struct PlazoAta { iter: u32, tsc_ini: u64, etiqueta: &'static str }

/// [2.1.1] Espera activa de `ns` nanosegundos con el TSC (sin E/S: con KVM no
/// sale de la VM). Devuelve `false`, sin esperar, si el TSC aún no está calibrado.
#[inline]
pub(crate) fn espera_ns(ns: u64) -> bool {
    let hz = crate::time::pit::tsc_hz_cacheado();
    if hz == 0 { return false; }
    let ciclos = (hz / 1_000_000).max(1) * ns / 1000;
    let t0 = unsafe { core::arch::x86_64::_rdtsc() };
    while unsafe { core::arch::x86_64::_rdtsc() }.wrapping_sub(t0) < ciclos {
        core::hint::spin_loop();
    }
    true
}

impl PlazoAta {
    /// Sondeos antes de avisar de lentitud: ~1 s con *backoff* (TSC calibrado)
    /// o el presupuesto antiguo, sin pausas, si aún no lo está.
    const ITER_RAPIDAS: u32 = 1_000_000;
    const ITER_RAPIDAS_CON_PAUSAS: u32 = 16_000;
    const CICLOS_MAX: u64 = 30_000_000_000;
    #[inline] pub(crate) fn nuevo(etiqueta: &'static str) -> Self { PlazoAta { iter: 0, tsc_ini: 0, etiqueta } }
    #[inline] pub(crate) fn sigue(&mut self) -> bool {
        let calibrado = crate::time::pit::tsc_hz_cacheado() != 0;
        let limite = if calibrado { Self::ITER_RAPIDAS_CON_PAUSAS } else { Self::ITER_RAPIDAS };
        if self.iter < limite {
            self.iter += 1;
            if self.iter > 16 && calibrado {
                let _ = espera_ns(1000u64 << ((self.iter - 16) / 16).min(6));
            }
            return true;
        }
        let ahora = unsafe { core::arch::x86_64::_rdtsc() };
        if self.tsc_ini == 0 {
            self.tsc_ini = ahora;
            { let _linea = crate::drivers::serial::bloque(); // [2.2.0] una sola linea en la serie
                crate::drivers::serial::write_str("[ATA] el dispositivo tarda mas de lo habitual: se espera hasta 10 s (");
                crate::drivers::serial::write_str(self.etiqueta);
                crate::drivers::serial::write_str(")\n");
            }
            return true;
        }
        // Fase larga (más de ~1 s): pausa máxima entre sondeos.
        if calibrado { let _ = espera_ns(64_000); }
        ahora.wrapping_sub(self.tsc_ini) < Self::CICLOS_MAX
    }
}

impl Drop for PlazoAta {
    /// Telemetría honesta: cuánto duró de verdad una espera larga (en ms,
    /// con el TSC calibrado si ya lo está; si no, en millones de ciclos).
    fn drop(&mut self) {
        if self.tsc_ini == 0 { return; }
        let ciclos = unsafe { core::arch::x86_64::_rdtsc() }.wrapping_sub(self.tsc_ini);
        let hz = crate::time::pit::tsc_hz_cacheado();
        let _linea = crate::drivers::serial::bloque(); // [2.2.0] una sola linea en la serie
        crate::drivers::serial::write_str("[ATA] espera larga terminada (");
        crate::drivers::serial::write_str(self.etiqueta);
        crate::drivers::serial::write_str("): ");
        if hz > 0 {
            crate::drivers::serial::write_usize((ciclos / (hz / 1000).max(1)) as usize);
            crate::drivers::serial::write_str(" ms");
        } else {
            crate::drivers::serial::write_usize((ciclos / 1_000_000) as usize);
            crate::drivers::serial::write_str(" Mciclos");
        }
        crate::drivers::serial::write_str(if ciclos < Self::CICLOS_MAX { " (completada)\n" } else { " (TIMEOUT)\n" });
    }
}

// ── Drive ──────────────────────────────────────────────────────────────────────

pub struct AtaDrive {
    info:     DriveInfo,
    chan:     &'static Channel,
    is_slave: bool,
}

impl AtaDrive {
    /// Crea un handle de E/S desde un DriveInfo ya conocido, sin re-escanear el bus.
    /// ✅ NO llama reset_and_init() — seguro de usar en cualquier momento.
    pub fn from_info(info: DriveInfo) -> Self {
        let (chan, is_slave) = resolve_channel(info.id);
        AtaDrive { info, chan, is_slave }
    }

    pub fn info(&self) -> &DriveInfo { &self.info }

    pub fn read_sectors(&mut self, lba: u64, count: usize, buf: &mut [u8]) -> AtaResult<()> {
        let _io = crate::drivers::storage::traits::IO_BLOQUE.lock();
        self.check(lba, count, buf.len())?;
        if count == 0 { return Ok(()); }
        if self.info.lba48 || lba >= (1 << 28) {
            unsafe { self.read48(lba, count, buf) }
        } else {
            unsafe { self.read28(lba, count, buf) }
        }
    }

    pub fn write_sectors(&mut self, lba: u64, count: usize, buf: &[u8]) -> AtaResult<()> {
        let _io = crate::drivers::storage::traits::IO_BLOQUE.lock();
        self.check(lba, count, buf.len())?;
        if count == 0 { return Ok(()); }
        if self.info.lba48 || lba >= (1 << 28) {
            unsafe { self.write48(lba, count, buf) }
        } else {
            unsafe { self.write28(lba, count, buf) }
        }
    }

    /// [2.2.0] `write_sectors` con los datos en trozos seguidos. Si cabe en
    /// una orden DMA (LBA48), los trozos se copian directamente al búfer de
    /// DMA; si no, o si el DMA falla, se juntan y se escribe como siempre.
    pub fn write_sectors_trozos(&mut self, lba: u64, count: usize, trozos: &[&[u8]]) -> AtaResult<()> {
        let total: usize = trozos.iter().map(|t| t.len()).sum();
        {
            let _io = crate::drivers::storage::traits::IO_BLOQUE.lock();
            self.check(lba, count, total)?;
            if count == 0 { return Ok(()); }
            if self.info.lba48 && count <= dma_sectores_max() && self.dma_usable() {
                unsafe {
                    let dbuf = &*core::ptr::addr_of!(DMA_BUF);
                    let mut off = 0usize;
                    for t in trozos {
                        core::ptr::copy_nonoverlapping(t.as_ptr(), (dbuf.vaddr as *mut u8).add(off), t.len());
                        off += t.len();
                    }
                    // Puntero nulo: los datos ya están en el búfer de DMA.
                    if self.dma_orden(lba, count, core::ptr::null_mut(), 0, true, true).is_ok() { return Ok(()); }
                }
            }
        }
        let mut v = alloc::vec::Vec::with_capacity(total);
        for t in trozos { v.extend_from_slice(t); }
        self.write_sectors(lba, count, &v)
    }

    pub fn flush(&mut self) -> AtaResult<()> {
        let _io = crate::drivers::storage::traits::IO_BLOQUE.lock();
        let t0 = perfil::tsc();
        let r = self.flush_sin_cerrojo();
        perfil::sumar(&perfil::VACIADOS_CACHE, 1);
        perfil::sumar(&perfil::CICLOS_VACIADO_CACHE, perfil::tsc().wrapping_sub(t0));
        r
    }

    fn flush_sin_cerrojo(&mut self) -> AtaResult<()> {
        unsafe {
            let c = self.chan;
            let head = if self.is_slave { 0xB0u8 } else { 0xA0u8 };
            c.select_drive(head)?;
            c.outb(reg::FEATURES, 0);
            c.outb(reg::COMMAND,
                if self.info.lba48 { cmd::CACHE_FLUSH_EXT } else { cmd::CACHE_FLUSH });
            c.delay400ns();
            let st = c.wait_not_busy()?;
            if st & status::DF != 0 {
                return Err(AtaError::DriveFault);
            }
            if st & status::ERR != 0 {
                return Err(AtaError::DeviceError(c.inb(reg::ERROR)));
            }
            Ok(())
        }
    }

    unsafe fn read28(&mut self, lba: u64, count: usize, buf: &mut [u8]) -> AtaResult<()> {
        let c = self.chan;
        let slave_bit = if self.is_slave { 0x10u8 } else { 0x00u8 };
        // [2.1.1] Hasta SECTORES_POR_ORDEN sectores por comando (antes uno):
        // la preparación del comando son ~12 accesos a puertos por orden.
        let mut s = 0usize;
        while s < count {
            let n = (count - s).min(SECTORES_POR_ORDEN);
            let cur = lba + s as u64;
            if self.dma_usable() && self.dma_orden(cur, n, buf.as_mut_ptr(), s, false, false).is_ok() {
                s += n;
                continue;
            }
            c.select_drive(0xE0 | slave_bit | ((cur >> 24) as u8 & 0x0F))?;
            c.outb(reg::FEATURES,    0);
            c.outb(reg::SECTOR_CNT,  n as u8);
            c.outb(reg::LBA_LO,      cur as u8);
            c.outb(reg::LBA_MID,    (cur >>  8) as u8);
            c.outb(reg::LBA_HI,     (cur >> 16) as u8);
            c.outb(reg::COMMAND,     cmd::READ_PIO);
            c.delay400ns();
            Self::leer_sectores_orden(c, buf, s, n)?;
            s += n;
        }
        Ok(())
    }

    unsafe fn write28(&mut self, lba: u64, count: usize, buf: &[u8]) -> AtaResult<()> {
        let c = self.chan;
        let slave_bit = if self.is_slave { 0x10u8 } else { 0x00u8 };
        // [2.1.1] Hasta SECTORES_POR_ORDEN sectores por orden (antes uno).
        let mut s = 0usize;
        while s < count {
            let n = (count - s).min(SECTORES_POR_ORDEN);
            let cur = lba + s as u64;
            if self.dma_usable() && self.dma_orden(cur, n, buf.as_ptr() as *mut u8, s, true, false).is_ok() {
                s += n;
                continue;
            }
            c.select_drive(0xE0 | slave_bit | ((cur >> 24) as u8 & 0x0F))?;
            c.outb(reg::FEATURES,    0);
            c.outb(reg::SECTOR_CNT,  n as u8);
            c.outb(reg::LBA_LO,      cur as u8);
            c.outb(reg::LBA_MID,    (cur >>  8) as u8);
            c.outb(reg::LBA_HI,     (cur >> 16) as u8);
            c.outb(reg::COMMAND,     cmd::WRITE_PIO);
            c.delay400ns();
            Self::escribir_sectores_orden(c, buf, s, n)?;
            s += n;
        }
        // [T-012, 89ª] Sin FLUSH CACHE por cada escritura: era un fsync del fichero
        // imagen en el anfitrión por cada bloque de 4 KiB (y por cada copia del
        // superbloque). El vaciado lo ordena quien lo necesita: `fsync`/`sync`,
        // el volcado diferido del ext2 (≤ 1 s) y la vuelta a la consola tras `run`.
        Ok(())
    }

    unsafe fn read48(&mut self, lba: u64, count: usize, buf: &mut [u8]) -> AtaResult<()> {
        let c = self.chan;
        let slave_bit = if self.is_slave { 0x10u8 } else { 0x00u8 };
        let mut s = 0usize;
        while s < count {
            let cur = lba + s as u64;
            if self.dma_usable() {
                let n = (count - s).min(dma_sectores_max()); // [2.2.0] órdenes grandes
                if self.dma_orden(cur, n, buf.as_mut_ptr(), s, false, true).is_ok() {
                    s += n;
                    continue;
                }
            }
            let n = (count - s).min(SECTORES_POR_ORDEN);
            c.select_drive(0xE0 | slave_bit)?;
            c.outb(reg::FEATURES,    0);
            c.outb(reg::SECTOR_CNT,  0); // byte alto del contador (n <= 128)
            c.outb(reg::LBA_LO,     (cur >> 24) as u8);
            c.outb(reg::LBA_MID,    (cur >> 32) as u8);
            c.outb(reg::LBA_HI,     (cur >> 40) as u8);
            c.outb(reg::FEATURES,    0);
            c.outb(reg::SECTOR_CNT,  n as u8);
            c.outb(reg::LBA_LO,      cur as u8);
            c.outb(reg::LBA_MID,    (cur >>  8) as u8);
            c.outb(reg::LBA_HI,     (cur >> 16) as u8);
            c.outb(reg::COMMAND,     cmd::READ_PIO_EXT);
            c.delay400ns();
            Self::leer_sectores_orden(c, buf, s, n)?;
            s += n;
        }
        Ok(())
    }

    unsafe fn write48(&mut self, lba: u64, count: usize, buf: &[u8]) -> AtaResult<()> {
        let c = self.chan;
        let slave_bit = if self.is_slave { 0x10u8 } else { 0x00u8 };
        let mut s = 0usize;
        while s < count {
            let cur = lba + s as u64;
            if self.dma_usable() {
                let n = (count - s).min(dma_sectores_max()); // [2.2.0] órdenes grandes
                if self.dma_orden(cur, n, buf.as_ptr() as *mut u8, s, true, true).is_ok() {
                    s += n;
                    continue;
                }
            }
            let n = (count - s).min(SECTORES_POR_ORDEN);
            c.select_drive(0xE0 | slave_bit)?;
            c.outb(reg::FEATURES,    0);
            c.outb(reg::SECTOR_CNT,  0); // byte alto del contador (n <= 128)
            c.outb(reg::LBA_LO,     (cur >> 24) as u8);
            c.outb(reg::LBA_MID,    (cur >> 32) as u8);
            c.outb(reg::LBA_HI,     (cur >> 40) as u8);
            c.outb(reg::FEATURES,    0);
            c.outb(reg::SECTOR_CNT,  n as u8);
            c.outb(reg::LBA_LO,      cur as u8);
            c.outb(reg::LBA_MID,    (cur >>  8) as u8);
            c.outb(reg::LBA_HI,     (cur >> 16) as u8);
            c.outb(reg::COMMAND,     cmd::WRITE_PIO_EXT);
            c.delay400ns();
            Self::escribir_sectores_orden(c, buf, s, n)?;
            s += n;
        }
        // [T-012, 89ª] Sin FLUSH CACHE por cada escritura: era un fsync del fichero
        // imagen en el anfitrión por cada bloque de 4 KiB (y por cada copia del
        // superbloque). El vaciado lo ordena quien lo necesita: `fsync`/`sync`,
        // el volcado diferido del ext2 (≤ 1 s) y la vuelta a la consola tras `run`.
        Ok(())
    }

    #[inline]
    unsafe fn pio_read_sector(c: &Channel, buf: &mut [u8], offset: usize) {
        let dst = &mut buf[offset..offset + 512]; // comprueba los límites
        c.insw_sector(dst.as_mut_ptr());
        c.delay400ns();
    }

    /// Recoge los `n` sectores de una orden de lectura PIO: el disco levanta DRQ
    /// para cada uno. Tras cada sector pasan las IRQ pendientes ([T-026]).
    unsafe fn leer_sectores_orden(c: &Channel, buf: &mut [u8], primero: usize, n: usize) -> AtaResult<()> {
        for k in 0..n {
            c.wait_drq()?;
            Self::pio_read_sector(c, buf, (primero + k) * 512);
            crate::mem::paging::respirar(); // [T-026] un sector leído: pasan las IRQ pendientes
            let st = c.inb(reg::STATUS);
            if st & status::ERR != 0 {
                return Err(AtaError::DeviceError(c.inb(reg::ERROR)));
            }
            if st & status::DF != 0 {
                return Err(AtaError::DriveFault);
            }
        }
        Ok(())
    }

    /// [2.1.1] Entrega los `n` sectores de una orden de escritura PIO: el disco
    /// pide cada uno con DRQ. Tras el último se espera a que lo grabe y se mira
    /// el estado (antes, con un sector por orden, el error del último no se veía
    /// hasta la orden siguiente).
    unsafe fn escribir_sectores_orden(c: &Channel, buf: &[u8], primero: usize, n: usize) -> AtaResult<()> {
        for k in 0..n {
            c.wait_drq()?;
            Self::pio_write_sector(c, buf, (primero + k) * 512);
            crate::mem::paging::respirar(); // [T-026]
        }
        let st = c.wait_not_busy()?;
        if st & status::ERR != 0 {
            return Err(AtaError::DeviceError(c.inb(reg::ERROR)));
        }
        if st & status::DF != 0 {
            return Err(AtaError::DriveFault);
        }
        Ok(())
    }

    #[inline]
    unsafe fn pio_write_sector(c: &Channel, buf: &[u8], offset: usize) {
        let src = &buf[offset..offset + 512];
        c.outsw_sector(src.as_ptr()); // [2.1.1] sin pausa por palabra (ATA no la pide)
        c.delay400ns();
    }

    fn check(&self, lba: u64, count: usize, buf_len: usize) -> AtaResult<()> {
        if buf_len != count * 512 { return Err(AtaError::BadBuffer); }
        let end = lba.checked_add(count as u64).ok_or(AtaError::OutOfRange)?;
        if end > self.info.total_sectors { return Err(AtaError::OutOfRange); }
        Ok(())
    }
}

impl BlockDevice for AtaDrive {
    fn read_sectors(&mut self, lba: u64, count: usize, buf: &mut [u8]) -> Result<(), AtaError> {
        self.read_sectors(lba, count, buf)
    }

    fn write_sectors(&mut self, lba: u64, count: usize, buf: &[u8]) -> Result<(), AtaError> {
        self.write_sectors(lba, count, buf)
    }

    fn write_sectors_trozos(&mut self, lba: u64, count: usize, trozos: &[&[u8]]) -> Result<(), AtaError> {
        self.write_sectors_trozos(lba, count, trozos)
    }

    fn flush_cache(&mut self) -> Result<(), AtaError> {
        self.flush()
    }

    fn total_sectors(&self) -> u64 {
        self.info.total_sectors
    }

    fn device_info(&self) -> DriveInfo {
        self.info
    }
}

// ── Bus ────────────────────────────────────────────────────────────────────────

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
    count:  usize,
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
    info:  DriveInfo,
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
    modo_dma:      0,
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
    let modo_dma = if words[49] & (1 << 8) == 0 {
        0
    } else if words[63] & 0x0700 != 0 || (words[53] & (1 << 2) != 0 && words[88] & 0x7F00 != 0) {
        2
    } else {
        1
    };

    DriveInfo {
        id, kind, total_sectors,
        capacity_mib: total_sectors / 2048,
        lba48, model, firmware, serial, modo_dma,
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

// ── [2.1.1] DMA de bus maestro (SFF-8038i) ────────────────────────────────────
// Con PIO cada palabra del sector es un acceso a puerto: con KVM `rep outsw`
// sale de la VM una vez por palabra (256 por sector; medido en la CI: 1,2
// millones de salidas para escribir 2,4 MB en `test_posix`). Con DMA el
// controlador IDE PCI copia los datos solo y una orden de hasta 64 KiB cuesta
// unos diez accesos a puertos. Se usa si:
//   * hay un controlador IDE PCI con bus maestro (prog-if bit 7, BAR4 de E/S),
//   * el búfer intermedio de 64 KiB es contiguo y está por debajo de 4 GiB,
//   * el disco declara DMA y, o bien la BIOS ya dejó un modo seleccionado
//     (hardware real), o bien Portix corre en un hipervisor (CPUID.1:ECX.31),
//     donde no hay tiempos del bus que programar.
// Cualquier fallo lo desactiva para siempre (queda en el registro) y la orden
// se repite por PIO. Todo acceso ocurre con `IO_BLOQUE` tomado.

const DMA_SIN_PROBAR: u8 = 0;
const DMA_ACTIVO: u8 = 1;
const DMA_NO: u8 = 2;
static DMA_ESTADO: core::sync::atomic::AtomicU8 = core::sync::atomic::AtomicU8::new(DMA_SIN_PROBAR);
static DMA_BM_BASE: core::sync::atomic::AtomicU16 = core::sync::atomic::AtomicU16::new(0);
static DMA_ORDENES: core::sync::atomic::AtomicU64 = core::sync::atomic::AtomicU64::new(0);

/// [2.2.0] Contadores acumulados del IDE para /proc/perfil_disco (de dónde
/// sale el tiempo de un `fsync`): órdenes, sectores y ciclos TSC.
pub mod perfil {
    use core::sync::atomic::{AtomicU64, Ordering};
    pub static ORDENES_ESCRITURA: AtomicU64 = AtomicU64::new(0);
    pub static ORDENES_LECTURA: AtomicU64 = AtomicU64::new(0);
    pub static SECTORES_ESCRITOS: AtomicU64 = AtomicU64::new(0);
    pub static SECTORES_LEIDOS: AtomicU64 = AtomicU64::new(0);
    /// Ciclos dentro de `dma_orden` (copia al búfer, programar, esperar).
    pub static CICLOS_ORDEN: AtomicU64 = AtomicU64::new(0);
    /// De ellos, esperando a que el disco termine (sondeos incluidos).
    pub static CICLOS_ESPERA: AtomicU64 = AtomicU64::new(0);
    pub static SONDEOS: AtomicU64 = AtomicU64::new(0);
    pub static VACIADOS_CACHE: AtomicU64 = AtomicU64::new(0);
    pub static CICLOS_VACIADO_CACHE: AtomicU64 = AtomicU64::new(0);
    #[inline] pub fn tsc() -> u64 { unsafe { core::arch::x86_64::_rdtsc() } }
    #[inline] pub fn sumar(c: &AtomicU64, v: u64) { c.fetch_add(v, Ordering::Relaxed); }
}
/// [2.2.0] Por canal (primario, secundario): dirección de la tabla PRD ya
/// escrita en el bus maestro (0 = ninguna) y bits 5-6 de su estado (> 0xFF =
/// sin leer todavía). Evitan dos o tres salidas de la VM por orden.
static BM_PRD_PUESTA: [core::sync::atomic::AtomicU32; 2] =
    [core::sync::atomic::AtomicU32::new(0), core::sync::atomic::AtomicU32::new(0)];
static BM_BITS_DMA: [core::sync::atomic::AtomicU16; 2] =
    [core::sync::atomic::AtomicU16::new(0x100), core::sync::atomic::AtomicU16::new(0x100)];
/// [2.2.0] Espera antes del primer sondeo, por sector (64 ns = 8 GB/s). Con
/// 256 (2 GB/s) casi todas las órdenes habían terminado al primer sondeo (1,45
/// sondeos por orden con KVM, run 47486919520), y con 128 también (1,6 por
/// orden, run 47491281809: 4,2 de los 5,0 ms de espera de 16 MiB eran esta
/// pausa fija). Si la orden no ha terminado, los sondeos siguen de 1 a 32 µs.
const ESPERA_NS_POR_SECTOR: u64 = 64;
static mut DMA_PRD: crate::drivers::mmio::DmaBuffer = crate::drivers::mmio::DmaBuffer::empty();
static mut DMA_BUF: crate::drivers::mmio::DmaBuffer = crate::drivers::mmio::DmaBuffer::empty();
const DMA_BYTES: usize = SECTORES_POR_ORDEN * 512; // 64 KiB: una entrada PRD (cuenta 0 = 64 KiB)
/// [2.2.0] Búfer DMA grande: 32 entradas PRD de 64 KiB, órdenes LBA48 de
/// hasta 4096 sectores (2 MiB). Con KVM una orden cuesta unas 20 salidas de la
/// VM sea cual sea su tamaño (~15 µs cada una en el runner de la CI): 16 MiB
/// eran 256 órdenes de 64 KiB y pasan a 8. Si no hay 2 MiB contiguos, se
/// prueba con 512 KiB y luego con DMA_BYTES.
const DMA_BYTES_GRANDE: usize = 32 * DMA_BYTES;
const DMA_BYTES_MEDIO: usize = 8 * DMA_BYTES;

/// Sectores que caben en una orden DMA (según el búfer que se consiguió).
fn dma_sectores_max() -> usize {
    let len = unsafe { (*core::ptr::addr_of!(DMA_BUF)).len };
    (len / 512).clamp(1, DMA_BYTES_GRANDE / 512)
}

mod bm {
    pub const CMD: u16 = 0;      // bit 0 = arrancar, bit 3 = hacia memoria (lectura del disco)
    pub const STATUS: u16 = 2;   // bit 0 = activo, bit 1 = error, bit 2 = interrupción
    pub const PRD: u16 = 4;
}

#[inline] unsafe fn port_inb(p: u16) -> u8 {
    let v: u8; core::arch::asm!("in al, dx", out("al") v, in("dx") p, options(nostack, nomem)); v
}
#[inline] unsafe fn port_outb(p: u16, v: u8) {
    core::arch::asm!("out dx, al", in("dx") p, in("al") v, options(nostack, nomem));
}
#[inline] unsafe fn port_outl(p: u16, v: u32) {
    core::arch::asm!("out dx, eax", in("dx") p, in("eax") v, options(nostack, nomem));
}

fn dma_desactivar(motivo: &str) {
    DMA_ESTADO.store(DMA_NO, core::sync::atomic::Ordering::SeqCst);
    serial::write_str("[ATA-DMA] desactivado, se sigue por PIO: ");
    serial::write_str(motivo);
    serial::write_str("\n");
}

/// Dirección física de un búfer del núcleo si es contiguo y < 4 GiB.
fn dma_fisico_contiguo(b: &crate::drivers::mmio::DmaBuffer) -> Option<u32> {
    let cr3 = crate::mem::paging::read_cr3();
    let mut pag = 0usize;
    while pag < b.len {
        let (p, _) = crate::mem::paging::translate(cr3, b.vaddr + pag)?;
        if p as u64 != b.paddr + pag as u64 { return None; }
        pag += 4096;
    }
    if b.paddr + b.len as u64 > 0x1_0000_0000 { return None; }
    Some(b.paddr as u32)
}

/// Prepara el DMA la primera vez. Devuelve si está activo.
fn dma_preparar() -> bool {
    use core::sync::atomic::Ordering;
    match DMA_ESTADO.load(Ordering::SeqCst) {
        DMA_ACTIVO => return true,
        DMA_NO => return false,
        _ => {}
    }
    let pci = crate::drivers::bus::pci::PciBus::scan();
    let ide = pci.devices[..pci.count].iter()
        .find(|d| d.class_code == 0x01 && d.subclass == 0x01 && d.prog_if & 0x80 != 0);
    let Some(d) = ide else { dma_desactivar("sin controlador IDE PCI con bus maestro"); return false; };
    let bar4 = unsafe { crate::drivers::bus::pci::pci_read32(d.bus, d.device, d.function, 0x20) };
    let base = (bar4 & 0xFFFC) as u16;
    if bar4 & 1 == 0 || base == 0 { dma_desactivar("BAR4 del IDE no es de E/S"); return false; }
    unsafe {
        let cmd = crate::drivers::bus::pci::pci_read32(d.bus, d.device, d.function, 0x04);
        // E/S + bus maestro.
        crate::drivers::bus::pci::pci_write16(d.bus, d.device, d.function, 0x04, (cmd as u16) | 0x0005);
    }
    // [2.2.0] Primero el búfer grande (alineado a 64 KiB: ninguna entrada PRD
    // cruza un límite de 64 KiB); si no es contiguo, el mediano y el de siempre.
    let mut grande = None;
    for tam in [DMA_BYTES_GRANDE, DMA_BYTES_MEDIO] {
        grande = match crate::drivers::mmio::dma_alloc(tam, DMA_BYTES) {
            Some(b) if dma_fisico_contiguo(&b).is_some() => Some(b),
            Some(mut b) => { crate::drivers::mmio::dma_free(&mut b); None }
            None => None,
        };
        if grande.is_some() { break; }
    }
    let (Some(prd), Some(buf)) = (
        crate::drivers::mmio::dma_alloc(4096, 4096),
        grande.or_else(|| crate::drivers::mmio::dma_alloc(DMA_BYTES, DMA_BYTES)),
    ) else { dma_desactivar("sin memoria para el búfer DMA"); return false; };
    if dma_fisico_contiguo(&prd).is_none() || dma_fisico_contiguo(&buf).is_none() {
        dma_desactivar("búfer DMA no contiguo o por encima de 4 GiB");
        return false;
    }
    unsafe { DMA_PRD = prd; DMA_BUF = buf; }
    DMA_BM_BASE.store(base, Ordering::SeqCst);
    DMA_ESTADO.store(DMA_ACTIVO, Ordering::SeqCst);
    serial::write_str("[ATA-DMA] bus maestro en E/S ");
    serial::write_hex(base as usize);
    serial::write_str(" (IDE PCI ");
    serial::write_hex(d.vendor_id as usize);
    serial::write_str(":");
    serial::write_hex(d.device_id as usize);
    serial::write_str("), hasta ");
    serial::write_usize(dma_sectores_max());
    serial::write_str(" sectores por orden\n");
    true
}

/// [2.2.0] Se pregunta una vez (CPUID sale de la VM y esto va en cada orden DMA).
fn en_hipervisor() -> bool {
    use core::sync::atomic::{AtomicU8, Ordering};
    static HYPERVISOR_CACHE: AtomicU8 = AtomicU8::new(0); // 0 = sin saber, 1 = no, 2 = sí
    match HYPERVISOR_CACHE.load(Ordering::Relaxed) {
        1 => false,
        2 => true,
        _ => {
            let present = core::arch::x86_64::__cpuid(1).ecx & (1 << 31) != 0;
            HYPERVISOR_CACHE.store(if present { 2 } else { 1 }, Ordering::Relaxed);
            present
        }
    }
}

/// Órdenes atendidas por DMA desde el arranque (para `/proc` y diagnóstico).
pub fn dma_ordenes() -> u64 { DMA_ORDENES.load(core::sync::atomic::Ordering::Relaxed) }

impl AtaDrive {
    fn dma_usable(&self) -> bool {
        match self.info.modo_dma {
            2 => {}
            1 if en_hipervisor() => {}
            _ => return false,
        }
        dma_preparar()
    }

    /// Una orden DMA de `n` sectores (hasta `dma_sectores_max()`; 256 en LBA28) desde `lba`, sobre
    /// `buf[primero*512 ..]`. `Err` = no se pudo por DMA (el llamante repite
    /// por PIO); el DMA queda desactivado.
    unsafe fn dma_orden(&mut self, lba: u64, n: usize, buf: *mut u8, primero: usize,
                        escribir: bool, ext: bool) -> Result<(), ()> {
        use core::sync::atomic::Ordering;
        let t_orden = perfil::tsc();
        let c = self.chan;
        let bmb = DMA_BM_BASE.load(Ordering::SeqCst) + if c.base == 0x170 { 8 } else { 0 };
        let bytes = n * 512;
        let (prd, dbuf) = (&*core::ptr::addr_of!(DMA_PRD), &*core::ptr::addr_of!(DMA_BUF));
        if bytes == 0 || bytes > dbuf.len { return Err(()); }
        // Sin `buf` (nulo), quien llama ya dejó los datos en el búfer de DMA.
        if escribir && !buf.is_null() {
            core::ptr::copy_nonoverlapping(buf.add(primero * 512), dbuf.vaddr as *mut u8, bytes);
        }
        // Entradas PRD de hasta 64 KiB: dirección física, bytes (0 = 64 KiB) y,
        // en la última, fin de tabla. El búfer está alineado a 64 KiB.
        let ent = prd.vaddr as *mut u32;
        let entradas = (bytes + DMA_BYTES - 1) / DMA_BYTES;
        for i in 0..entradas {
            let len = (bytes - i * DMA_BYTES).min(DMA_BYTES);
            let fin = if i + 1 == entradas { 0x8000_0000u32 } else { 0 };
            core::ptr::write_volatile(ent.add(2 * i), (dbuf.paddr + (i * DMA_BYTES) as u64) as u32);
            core::ptr::write_volatile(ent.add(2 * i + 1), (len as u32 & 0xFFFF) | fin);
        }
        core::sync::atomic::fence(Ordering::SeqCst);
        let hacia_memoria: u8 = if escribir { 0 } else { 0x08 };
        // [2.2.0] Con KVM cada acceso a un puerto es una salida de la VM (~15 µs
        // en el runner de la CI, que anida KVM): sólo los imprescindibles.
        // - CMD ya está a 0: lo deja así el final de la orden anterior (y todo
        //   camino de error) y el arranque.
        // - La tabla PRD es siempre la misma: su dirección se escribe una vez.
        // - El estado del bus maestro se limpia (bits 1 y 2, se borran con 1)
        //   conservando los bits 5-6 (DMA posible en maestro/esclavo), que se
        //   leen una vez y luego se toman del último sondeo.
        let canal = if c.base == 0x170 { 1 } else { 0 };
        if BM_PRD_PUESTA[canal].load(Ordering::Relaxed) != prd.paddr as u32 {
            port_outl(bmb + bm::PRD, prd.paddr as u32);
            BM_PRD_PUESTA[canal].store(prd.paddr as u32, Ordering::Relaxed);
        }
        let bits = match BM_BITS_DMA[canal].load(Ordering::Relaxed) {
            b if b <= 0xFF => b as u8,
            _ => port_inb(bmb + bm::STATUS) & 0x60,
        };
        port_outb(bmb + bm::STATUS, bits | 0x06); // limpia error e interrupción
        port_outb(bmb + bm::CMD, hacia_memoria);

        let slave_bit = if self.is_slave { 0x10u8 } else { 0x00u8 };
        let r = (|| -> AtaResult<()> {
            // [2.2.0] Selección corta: escribir DRIVE_HEAD, 400 ns (por TSC) y
            // una lectura del estado alternativo. La orden anterior terminó
            // con BSY y DRQ a 0; si aun así no está listo (u otro camino dejó
            // el canal ocupado: el disco ignora la escritura), la de siempre,
            // que espera y vuelve a seleccionar. Antes eran 5 accesos.
            let cabeza = if ext { 0xE0 | slave_bit } else { 0xE0 | slave_bit | ((lba >> 24) as u8 & 0x0F) };
            c.outb(reg::DRIVE_HEAD, cabeza);
            c.delay400ns();
            let st = c.ctrl_inb();
            if st & (status::BSY | status::DRQ) != 0 || st & status::RDY == 0 {
                c.select_drive(cabeza)?;
            }
            // FEATURES no se escribe: READ/WRITE DMA (EXT) no lo usan.
            if ext {
                c.outb(reg::SECTOR_CNT,  (n >> 8) as u8); // [2.2.0] byte alto (n hasta 4096)
                c.outb(reg::LBA_LO,     (lba >> 24) as u8);
                c.outb(reg::LBA_MID,    (lba >> 32) as u8);
                c.outb(reg::LBA_HI,     (lba >> 40) as u8);
            }
            c.outb(reg::SECTOR_CNT,  n as u8);
            c.outb(reg::LBA_LO,      lba as u8);
            c.outb(reg::LBA_MID,    (lba >>  8) as u8);
            c.outb(reg::LBA_HI,     (lba >> 16) as u8);
            c.outb(reg::COMMAND, match (escribir, ext) {
                (false, false) => cmd::READ_DMA,
                (false, true)  => cmd::READ_DMA_EXT,
                (true,  false) => cmd::WRITE_DMA,
                (true,  true)  => cmd::WRITE_DMA_EXT,
            });
            Ok(())
        })();
        if r.is_err() {
            port_outb(bmb + bm::CMD, 0);
            dma_desactivar("el disco no aceptó la orden");
            return Err(());
        }
        port_outb(bmb + bm::CMD, hacia_memoria | 0x01);
        c.delay400ns();
        // Fin: el bus maestro deja de estar activo (o avisa de interrupción) y
        // el disco suelta BSY. Con el mismo backoff que el resto de esperas.
        let mut plazo = PlazoAta::nuevo("DMA");
        let mut fin = false;
        let mut st_bm = 0u8;
        let mut sondeos = 0u32;
        // [2.1.1] Con KVM cada lectura de estado es una salida de la VM. Antes
        // del primer sondeo se espera (por TSC, sin salidas) lo que tardaría la
        // orden a ESPERA_NS_POR_SECTOR, muy por encima de un IDE real; después, sondeos
        // espaciados de 1 a 32 µs. PlazoAta sigue marcando el límite.
        let t_espera = perfil::tsc();
        let _ = espera_ns((n as u64) * ESPERA_NS_POR_SECTOR);
        let mut pausa_ns = 1000u64;
        while plazo.sigue() {
            sondeos += 1;
            if sondeos > 1 {
                let _ = espera_ns(pausa_ns);
                pausa_ns = (pausa_ns * 2).min(32_000);
            }
            st_bm = port_inb(bmb + bm::STATUS);
            if st_bm & 0x02 != 0 { break; }
            // [2.2.0] Bus parado: la transferencia acabó. No se lee además el
            // estado alternativo (una salida más): si el disco sigue con BSY,
            // la lectura de STATUS de abajo espera a que lo suelte. El bit de
            // interrupción no sirve de aviso: el canal va con nIEN.
            if st_bm & 0x01 == 0 { fin = true; break; }
            if st_bm & 0x04 != 0 && c.ctrl_inb() & status::BSY == 0 {
                fin = true;
                break;
            }
        }
        drop(plazo);
        perfil::sumar(&perfil::CICLOS_ESPERA, perfil::tsc().wrapping_sub(t_espera));
        perfil::sumar(&perfil::SONDEOS, sondeos as u64);
        port_outb(bmb + bm::CMD, 0);
        let mut st = c.inb(reg::STATUS);
        if fin && st & status::BSY != 0 {
            st = c.wait_not_busy().unwrap_or(status::ERR);
        }
        // Limpia error e interrupción con los bits 5-6 del último sondeo.
        port_outb(bmb + bm::STATUS, (st_bm & 0x60) | 0x06);
        BM_BITS_DMA[canal].store((st_bm & 0x60) as u16, Ordering::Relaxed);
        crate::mem::paging::respirar(); // [T-026]
        // Las tres primeras órdenes dejan constancia (diagnóstico en la CI).
        if DMA_ORDENES.load(Ordering::Relaxed) < 3 {
            serial::write_str(if escribir { "[ATA-DMA] escritura lba=" } else { "[ATA-DMA] lectura lba=" });
            serial::write_usize(lba as usize);
            serial::write_str(" n=");
            serial::write_usize(n);
            serial::write_str(" bm=");
            serial::write_hex(st_bm as usize);
            serial::write_str(" estado=");
            serial::write_hex(st as usize);
            serial::write_str(" sondeos=");
            serial::write_usize(sondeos as usize);
            serial::write_str(if fin { " fin\n" } else { " SIN FIN\n" });
        }
        if !fin || st_bm & 0x02 != 0 || st & (status::ERR | status::DF | status::DRQ) != 0 {
            if !fin { c.volcar_estado_timeout(); }
            dma_desactivar(if !fin { "plazo agotado" } else if st_bm & 0x02 != 0 { "error del bus maestro" } else { "error del disco" });
            return Err(());
        }
        if !escribir {
            core::sync::atomic::fence(Ordering::SeqCst);
            core::ptr::copy_nonoverlapping(dbuf.vaddr as *const u8, buf.add(primero * 512), bytes);
        }
        DMA_ORDENES.fetch_add(1, Ordering::Relaxed);
        if escribir {
            perfil::sumar(&perfil::ORDENES_ESCRITURA, 1);
            perfil::sumar(&perfil::SECTORES_ESCRITOS, n as u64);
        } else {
            perfil::sumar(&perfil::ORDENES_LECTURA, 1);
            perfil::sumar(&perfil::SECTORES_LEIDOS, n as u64);
        }
        perfil::sumar(&perfil::CICLOS_ORDEN, perfil::tsc().wrapping_sub(t_orden));
        Ok(())
    }
}
