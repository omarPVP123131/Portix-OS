//! DMA de bus maestro (PIIX): preparación, tabla PRD y órdenes DMA.
//!
//! Separado de `drivers/storage/ata.rs` sin cambios en el código (T-263).

use super::*;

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
pub(super) static mut DMA_BUF: crate::drivers::mmio::DmaBuffer = crate::drivers::mmio::DmaBuffer::empty();
const DMA_BYTES: usize = SECTORES_POR_ORDEN * 512; // 64 KiB: una entrada PRD (cuenta 0 = 64 KiB)
/// [2.2.0] Búfer DMA grande: 32 entradas PRD de 64 KiB, órdenes LBA48 de
/// hasta 4096 sectores (2 MiB). Con KVM una orden cuesta unas 20 salidas de la
/// VM sea cual sea su tamaño (~15 µs cada una en el runner de la CI): 16 MiB
/// eran 256 órdenes de 64 KiB y pasan a 8. Si no hay 2 MiB contiguos, se
/// prueba con 512 KiB y luego con DMA_BYTES.
const DMA_BYTES_GRANDE: usize = 32 * DMA_BYTES;
const DMA_BYTES_MEDIO: usize = 8 * DMA_BYTES;

/// Sectores que caben en una orden DMA (según el búfer que se consiguió).
pub(super) fn dma_sectores_max() -> usize {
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
    pub(super) fn dma_usable(&self) -> bool {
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
    pub(super) unsafe fn dma_orden(&mut self, lba: u64, n: usize, buf: *mut u8, primero: usize,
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
        crate::mem::paging::breathe(); // [T-026]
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
