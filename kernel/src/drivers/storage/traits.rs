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
    fn flush_cache(&mut self) -> Result<(), AtaError>;
    fn total_sectors(&self) -> u64;
    fn device_info(&self) -> DriveInfo;
}
