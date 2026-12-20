use alloc::boxed::Box;
use crate::arch::Spinlock;
use super::ata::DriveType;
use super::traits::BlockDevice;

const MAX_DEVICES: usize = 8;

struct DeviceRegistry {
    devices: [Option<*mut dyn BlockDevice>; MAX_DEVICES],
    count: usize,
}

impl DeviceRegistry {
    const fn new() -> Self {
        const NONE: Option<*mut dyn BlockDevice> = None;
        DeviceRegistry {
            devices: [NONE; MAX_DEVICES],
            count: 0,
        }
    }

    fn register(&mut self, dev: Box<dyn BlockDevice>) -> Option<usize> {
        let id = self.count;
        if id < MAX_DEVICES {
            let leaked = Box::leak(dev) as *mut dyn BlockDevice;
            self.devices[id] = Some(leaked);
            self.count += 1;
            Some(id)
        } else {
            None
        }
    }

    fn get_static(&self, id: usize) -> Option<&'static mut dyn BlockDevice> {
        let ptr = (*self.devices.get(id)?)?;
        Some(unsafe { &mut *ptr })
    }

    fn len(&self) -> usize { self.count }
}

// SAFETY: El kernel PORTIX es single-threaded / cooperativo.
unsafe impl Send for DeviceRegistry {}
unsafe impl Sync for DeviceRegistry {}

static REGISTRY: Spinlock<DeviceRegistry> = Spinlock::new(DeviceRegistry::new());

// ── [2.2.0] Contadores de E/S por dispositivo (/proc/diskstats) ─────────────
// Cada dispositivo registrado va envuelto en `TrackedDevice`, que cuenta las órdenes
// y los sectores antes de pasarlas al controlador real.
use core::sync::atomic::{AtomicU64, Ordering};
const ZERO: AtomicU64 = AtomicU64::new(0);
static READS: [AtomicU64; MAX_DEVICES] = [ZERO; MAX_DEVICES];
static SECTORS_READ: [AtomicU64; MAX_DEVICES] = [ZERO; MAX_DEVICES];
static WRITES: [AtomicU64; MAX_DEVICES] = [ZERO; MAX_DEVICES];
static SECTORS_WRITTEN: [AtomicU64; MAX_DEVICES] = [ZERO; MAX_DEVICES];
static FLUSHES: [AtomicU64; MAX_DEVICES] = [ZERO; MAX_DEVICES];

struct TrackedDevice { dev: Box<dyn BlockDevice>, id: usize }

impl BlockDevice for TrackedDevice {
    fn read_sectors(&mut self, lba: u64, count: usize, buf: &mut [u8]) -> Result<(), super::ata::AtaError> {
        let r = self.dev.read_sectors(lba, count, buf);
        if r.is_ok() {
            READS[self.id].fetch_add(1, Ordering::Relaxed);
            SECTORS_READ[self.id].fetch_add(count as u64, Ordering::Relaxed);
        }
        r
    }
    fn write_sectors(&mut self, lba: u64, count: usize, buf: &[u8]) -> Result<(), super::ata::AtaError> {
        let r = self.dev.write_sectors(lba, count, buf);
        if r.is_ok() {
            WRITES[self.id].fetch_add(1, Ordering::Relaxed);
            SECTORS_WRITTEN[self.id].fetch_add(count as u64, Ordering::Relaxed);
        }
        r
    }
    fn write_sectors_chunks(&mut self, lba: u64, count: usize, chunks: &[&[u8]]) -> Result<(), super::ata::AtaError> {
        let r = self.dev.write_sectors_chunks(lba, count, chunks);
        if r.is_ok() {
            WRITES[self.id].fetch_add(1, Ordering::Relaxed);
            SECTORS_WRITTEN[self.id].fetch_add(count as u64, Ordering::Relaxed);
        }
        r
    }
    fn flush_cache(&mut self) -> Result<(), super::ata::AtaError> {
        let r = self.dev.flush_cache();
        if r.is_ok() { FLUSHES[self.id].fetch_add(1, Ordering::Relaxed); }
        r
    }
    fn total_sectors(&self) -> u64 { self.dev.total_sectors() }
    fn device_info(&self) -> super::ata::DriveInfo { self.dev.device_info() }
    fn logical_block(&self) -> u32 { self.dev.logical_block() }
}

pub fn register_device(dev: Box<dyn BlockDevice>) -> Option<usize> {
    let mut r = REGISTRY.lock();
    let id = r.count;
    if id >= MAX_DEVICES { return None; }
    r.register(Box::new(TrackedDevice { dev, id }))
}

/// [2.2.0] Contenido de /proc/diskstats, con los campos de Linux 5.5+: tras
/// mayor, menor y nombre, lecturas, lecturas fusionadas, sectores leídos, ms
/// leyendo, escrituras, fusionadas, sectores escritos, ms escribiendo, en
/// curso, ms de E/S, ms ponderados, 4 de descarte, vaciados y ms vaciando.
/// Los tiempos y lo que no se cuenta van a 0. Discos `sdX` (mayor 8, menor
/// 16·n), lectores ópticos `srN` (mayor 11), discos en RAM `ramN` (mayor 1)
/// y namespaces NVMe `nvme<c>n<n>` (mayor 259, menor fijo 16·i por orden:
/// Linux los da dinámicos), por orden de registro.
pub fn diskstats() -> alloc::string::String {
    use core::fmt::Write;
    let mut s = alloc::string::String::new();
    let (mut disks, mut opticals, mut ram, mut nvme) = (0u32, 0u32, 0u32, 0u32);
    for id in 0..device_count() {
        let Some(dev) = get_static_device(id) else { continue };
        let (major, minor, name) = match dev.device_info().kind {
            DriveType::Atapi => {
                opticals += 1;
                (11, opticals - 1, alloc::format!("sr{}", opticals - 1))
            }
            DriveType::RamDisk => {
                ram += 1;
                (1, ram - 1, alloc::format!("ram{}", ram - 1))
            }
            DriveType::Ata => {
                disks += 1;
                (8, (disks - 1) * 16, alloc::format!("sd{}", (b'a' + (disks - 1) as u8) as char))
            }
            DriveType::Nvme { controller, namespace } => {
                nvme += 1;
                (259, (nvme - 1) * 16, alloc::format!("nvme{}n{}", controller, namespace))
            }
        };
        let _ = writeln!(s, "{:4} {:7} {} {} 0 {} 0 {} 0 {} 0 0 0 0 0 0 0 0 {} 0",
            major, minor, name,
            READS[id].load(Ordering::Relaxed), SECTORS_READ[id].load(Ordering::Relaxed),
            WRITES[id].load(Ordering::Relaxed), SECTORS_WRITTEN[id].load(Ordering::Relaxed),
            FLUSHES[id].load(Ordering::Relaxed));
    }
    s
}

pub fn get_static_device(id: usize) -> Option<&'static mut dyn BlockDevice> {
    REGISTRY.lock().get_static(id)
}

pub fn take_device(id: usize) -> Option<Box<dyn BlockDevice>> {
    // Redirigido o no utilizado; conservado por firma publica si se requiere
    let _ = id;
    None
}

pub fn with_device<F, R>(id: usize, f: F) -> R
where F: FnOnce(Option<&mut dyn BlockDevice>) -> R
{
    let dev_opt = REGISTRY.lock().get_static(id);
    let mut dev = dev_opt.map(|d| d as &mut dyn BlockDevice);
    f(dev.as_deref_mut())
}

pub fn device_count() -> usize {
    REGISTRY.lock().len()
}

pub fn flush_all() {
    let count = device_count();
    for id in 0..count {
        if let Some(dev) = get_static_device(id) {
            if dev.device_info().kind != DriveType::Atapi {
                let _ = dev.flush_cache();
            }
        }
    }
}
