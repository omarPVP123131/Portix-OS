//! Disco ATA por PIO: lectura y escritura LBA28 y LBA48, vaciado y `BlockDevice`.
//!
//! Separado de `drivers/storage/ata.rs` sin cambios en el código (T-263).

use super::*;

pub struct AtaDrive {
    pub(super) info:     DriveInfo,
    pub(super) chan:     &'static Channel,
    pub(super) is_slave: bool,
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
            crate::mem::paging::breathe(); // [T-026] un sector leído: pasan las IRQ pendientes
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
            crate::mem::paging::breathe(); // [T-026]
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
