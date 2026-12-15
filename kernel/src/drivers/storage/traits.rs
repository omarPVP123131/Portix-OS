// Sin deuda de `// SAFETY:` (RFC-0024, regla 7; T-214): clippy vigila que siga así.
#![deny(clippy::undocumented_unsafe_blocks)]
use crate::arch::Spinlock;
use crate::drivers::storage::ata::{AtaError, DriveInfo};

/// [Cierre familia intermitente 2026-11-26] Cerrojo único de E/S de bloque.
///
/// `registry::get_static_device`/`with_device` entregan `&mut` aliasables al
/// mismo `BlockDevice` (el registro asumía «kernel single-threaded /
/// cooperativo», falso desde SMP): dos CPUs podían entrar a la vez en el PIO
/// del mismo canal ATA (`Channel::wait_drq` en ambas CPUs) y atascar la cola
/// de E/S del invitado durante minutos (ninja/cmake sin salida; observado en
/// vivo el 26-11-2026 en la cola de compilación del ecosistema). Toda la E/S
/// de bloque pasa por aquí: un único turno por operación de dispositivo.
///
/// No hay puntos de conmutación dentro de las secciones (el PIO son bucles de
/// sondeo con `respirar()`), así que un `Spinlock` llano basta: nadie puede
/// reentrar en la misma CPU. No usar desde contexto de interrupción.
pub static IO_BLOQUE: Spinlock<()> = Spinlock::new(());

pub trait BlockDevice: Send {
    fn read_sectors(&mut self, lba: u64, count: usize, buf: &mut [u8]) -> Result<(), AtaError>;
    fn write_sectors(&mut self, lba: u64, count: usize, buf: &[u8]) -> Result<(), AtaError>;
    /// [2.2.0] Como `write_sectors`, con los datos en trozos seguidos (la suma
    /// de sus largos es `count` × 512): el volcado del ext2 pasa sus bloques
    /// sin juntarlos antes. Por defecto se juntan en un búfer; el IDE con DMA
    /// los copia directamente a su búfer de DMA (una copia de menos).
    fn write_sectors_trozos(&mut self, lba: u64, count: usize, trozos: &[&[u8]]) -> Result<(), AtaError> {
        let mut v = alloc::vec::Vec::with_capacity(count * 512);
        for t in trozos { v.extend_from_slice(t); }
        self.write_sectors(lba, count, &v)
    }
    fn flush_cache(&mut self) -> Result<(), AtaError>;
    fn total_sectors(&self) -> u64;
    fn device_info(&self) -> DriveInfo;
    /// [T-209] Bloque lógico NATIVO del dispositivo en bytes. Toda la E/S de
    /// este contrato va en sectores de 512 (un NVMe de 4096 traduce dentro
    /// del driver), pero las tablas de particiones de un disco de 4 KiB
    /// cuentan en bloques de 4096: quien las lea multiplica por
    /// `bloque_logico() / 512`.
    fn bloque_logico(&self) -> u32 { 512 }
}
