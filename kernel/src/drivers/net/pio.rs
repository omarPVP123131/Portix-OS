// kernel/src/drivers/net/pio.rs — Puertos de E/S para las tarjetas de red con
// BAR de E/S (AMD PCnet y virtio-net legacy).
#![allow(dead_code)]

#[inline(always)]
pub unsafe fn inb(p: u16) -> u8 {
    let v: u8;
    core::arch::asm!("in al, dx", out("al") v, in("dx") p, options(nomem, nostack, preserves_flags));
    v
}

#[inline(always)]
pub unsafe fn outb(p: u16, v: u8) {
    core::arch::asm!("out dx, al", in("dx") p, in("al") v, options(nomem, nostack, preserves_flags));
}

#[inline(always)]
pub unsafe fn inw(p: u16) -> u16 {
    let v: u16;
    core::arch::asm!("in ax, dx", out("ax") v, in("dx") p, options(nomem, nostack, preserves_flags));
    v
}

#[inline(always)]
pub unsafe fn outw(p: u16, v: u16) {
    core::arch::asm!("out dx, ax", in("dx") p, in("ax") v, options(nomem, nostack, preserves_flags));
}

#[inline(always)]
pub unsafe fn inl(p: u16) -> u32 {
    let v: u32;
    core::arch::asm!("in eax, dx", out("eax") v, in("dx") p, options(nomem, nostack, preserves_flags));
    v
}

#[inline(always)]
pub unsafe fn outl(p: u16, v: u32) {
    core::arch::asm!("out dx, eax", in("dx") p, in("eax") v, options(nomem, nostack, preserves_flags));
}

/// BAR0 de E/S de un dispositivo PCI, con E/S y bus master activados.
pub fn bar0_io(dev: &crate::drivers::bus::pci::PciDevice) -> Option<u16> {
    use crate::drivers::bus::pci;
    let bar0 = unsafe { pci::pci_read32(dev.bus, dev.device, dev.function, 0x10) };
    if bar0 & 1 == 0 { return None; }
    let io = (bar0 & !0x3) as u16;
    if io == 0 { return None; }
    unsafe {
        let cmd = pci::pci_read32(dev.bus, dev.device, dev.function, 0x04);
        // bit0 = espacio de E/S, bit2 = bus master (DMA)
        pci::pci_write16(dev.bus, dev.device, dev.function, 0x04, ((cmd & 0xFFFF) | 0x0005) as u16);
    }
    Some(io)
}

/// Espera activa corta (~1 µs por iteración: un acceso al puerto 0x80).
pub fn espera_us(n: u32) {
    for _ in 0..n { unsafe { outb(0x80, 0); } }
}
