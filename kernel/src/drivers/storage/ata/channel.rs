//! Canal ATA: registros, reinicio, esperas e IDENTIFY; plazos de las esperas.
//!
//! Separado de `drivers/storage/ata.rs` sin cambios en el código (T-263).

use super::*;

pub(crate) struct Channel {
    pub(crate) base:    u16,
    pub(crate) control: u16,
}

/// [2.1.1] Sectores por orden de lectura PIO (cabe en el contador de 8 bits).
pub(super) const SECTORES_POR_ORDEN: usize = 128;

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

    pub(super) unsafe fn identify_no_reset(&self, is_slave: bool) -> Option<[u16; 256]> {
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
