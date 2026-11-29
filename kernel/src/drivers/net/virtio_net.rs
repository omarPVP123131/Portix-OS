// kernel/src/drivers/net/virtio_net.rs — virtio-net por PCI, interfaz legacy
// (virtio 0.9.5, BAR0 de E/S). Es la «Red paravirtualizada (virtio-net)» de
// VirtualBox y el `-device virtio-net-pci` de QEMU/KVM (transicional por
// defecto, así que expone también la interfaz legacy).
//
// Sin MRG_RXBUF: cabecera virtio_net_hdr de 10 bytes. Cada paquete usa dos
// descriptores (cabecera + datos), como exige la interfaz legacy sin
// ANY_LAYOUT. Sin interrupciones (VRING_AVAIL_F_NO_INTERRUPT): se sondea.
#![allow(dead_code)]

use super::pio::{self, inb, inl, inw, outb, outl, outw};
use crate::arch::Spinlock;
use crate::drivers::bus::pci::PciDevice;
use crate::drivers::serial;
use crate::mem::paging;
use core::sync::atomic::{fence, Ordering};

// Registros legacy
const DEV_FEATURES: u16 = 0x00;
const GUEST_FEATURES: u16 = 0x04;
const QUEUE_PFN: u16 = 0x08;
const QUEUE_SIZE: u16 = 0x0C;
const QUEUE_SEL: u16 = 0x0E;
const QUEUE_NOTIFY: u16 = 0x10;
const STATUS: u16 = 0x12;
const CFG_MAC: u16 = 0x14; // configuración del dispositivo (sin MSI-X)

const S_ACK: u8 = 1;
const S_DRIVER: u8 = 2;
const S_DRIVER_OK: u8 = 4;
const S_FAILED: u8 = 128;
const F_MAC: u32 = 1 << 5;

const D_NEXT: u16 = 1;
const D_WRITE: u16 = 2;
const AVAIL_NO_INT: u16 = 1;

const QMAX: usize = 1024; // tamaño de cola máximo admitido (VirtualBox: 256; QEMU: hasta 1024)
const PAG: usize = 4096;
const BYTES_COLA: usize = 8 * PAG; // vring legacy de 1024 entradas: 16384 + 2054 → 20480 + 8198
const HDR: usize = 10;
const BUF: usize = 2048;
const NUM_RX: usize = 32;
const NUM_TX: usize = 16;

#[repr(C, align(4096))]
struct Cola([u8; BYTES_COLA]);

struct Vring {
    base: usize, // dirección virtual de la cola
    n: usize,
    ultimo_usado: u16,
}

impl Vring {
    const fn vacia() -> Self { Vring { base: 0, n: 0, ultimo_usado: 0 } }
    fn desc(&self, i: usize) -> *mut u8 { (self.base + 16 * i) as *mut u8 }
    fn avail(&self) -> usize { self.base + 16 * self.n }
    fn used(&self) -> usize { (self.avail() + 6 + 2 * self.n + PAG - 1) & !(PAG - 1) }
    unsafe fn poner_desc(&self, i: usize, addr: u64, len: u32, flags: u16, next: u16) {
        let d = self.desc(i);
        core::ptr::write_volatile(d as *mut u64, addr);
        core::ptr::write_volatile(d.add(8) as *mut u32, len);
        core::ptr::write_volatile(d.add(12) as *mut u16, flags);
        core::ptr::write_volatile(d.add(14) as *mut u16, next);
    }
    unsafe fn ofrecer(&self, cabeza: u16) {
        let a = self.avail();
        let idx = core::ptr::read_volatile((a + 2) as *const u16);
        core::ptr::write_volatile((a + 4 + 2 * (idx as usize % self.n)) as *mut u16, cabeza);
        fence(Ordering::SeqCst);
        core::ptr::write_volatile((a + 2) as *mut u16, idx.wrapping_add(1));
        fence(Ordering::SeqCst);
    }
    /// Siguiente elemento usado por el dispositivo: (cabeza, bytes escritos).
    unsafe fn usado(&mut self) -> Option<(u16, u32)> {
        let u = self.used();
        let idx = core::ptr::read_volatile((u + 2) as *const u16);
        if idx == self.ultimo_usado { return None; }
        fence(Ordering::SeqCst);
        let e = u + 4 + 8 * (self.ultimo_usado as usize % self.n);
        let id = core::ptr::read_volatile(e as *const u32) as u16;
        let len = core::ptr::read_volatile((e + 4) as *const u32);
        self.ultimo_usado = self.ultimo_usado.wrapping_add(1);
        Some((id, len))
    }
}

struct Estado {
    io: u16,
    mac: [u8; 6],
    rxq: Vring,
    txq: Vring,
    rx_hdr: [[u8; HDR]; NUM_RX],
    rx_buf: [[u8; BUF]; NUM_RX],
    tx_hdr: [[u8; HDR]; NUM_TX],
    tx_buf: [[u8; BUF]; NUM_TX],
    tx_ocupado: [bool; NUM_TX],
    n_rx: usize,
    n_tx: usize,
    cur_tx: usize,
    rx_paquetes: u64,
    tx_paquetes: u64,
    activo: bool,
}

static mut COLA_RX: Cola = Cola([0; BYTES_COLA]);
static mut COLA_TX: Cola = Cola([0; BYTES_COLA]);

static VIRTIO: Spinlock<Estado> = Spinlock::new(Estado {
    io: 0,
    mac: [0; 6],
    rxq: Vring::vacia(),
    txq: Vring::vacia(),
    rx_hdr: [[0; HDR]; NUM_RX],
    rx_buf: [[0; BUF]; NUM_RX],
    tx_hdr: [[0; HDR]; NUM_TX],
    tx_buf: [[0; BUF]; NUM_TX],
    tx_ocupado: [false; NUM_TX],
    n_rx: 0,
    n_tx: 0,
    cur_tx: 0,
    rx_paquetes: 0,
    tx_paquetes: 0,
    activo: false,
});

fn fis(p: usize) -> u64 { paging::virt_to_phys(p) as u64 }

pub fn es_virtio_net(dev: &PciDevice) -> bool {
    // 0x1000 = virtio-net transicional/legacy. (0x1041 es sólo «moderno»,
    // sin BAR de E/S: no lo admite este driver.)
    dev.vendor_id == 0x1AF4 && dev.device_id == 0x1000
}

/// Configura la cola `q` sobre `mem`. Devuelve su tamaño o None.
unsafe fn preparar_cola(io: u16, q: u16, mem: usize) -> Option<Vring> {
    outw(io + QUEUE_SEL, q);
    let n = inw(io + QUEUE_SIZE) as usize;
    if n == 0 || n > QMAX || !n.is_power_of_two() {
        serial::write_str("[NET] virtio-net: tamano de cola no admitido: ");
        serial::write_usize(n);
        serial::write_str("\n");
        return None;
    }
    core::ptr::write_bytes(mem as *mut u8, 0, BYTES_COLA);
    let v = Vring { base: mem, n, ultimo_usado: 0 };
    // Sin interrupciones: la pila sondea.
    core::ptr::write_volatile(v.avail() as *mut u16, AVAIL_NO_INT);
    let f = fis(mem);
    if f >> 44 != 0 { return None; }
    outl(io + QUEUE_PFN, (f / PAG as u64) as u32);
    Some(v)
}

pub fn init(dev: &PciDevice) -> bool {
    serial::write_str("[NET] Probando virtio-net (legacy)\n");
    let Some(io) = pio::bar0_io(dev) else {
        serial::write_str("[NET] virtio-net: BAR0 no es de E/S (dispositivo solo moderno)\n");
        return false;
    };
    let mut g = VIRTIO.lock();
    g.io = io;
    unsafe {
        outb(io + STATUS, 0); // reinicio
        outb(io + STATUS, S_ACK);
        outb(io + STATUS, S_ACK | S_DRIVER);
        let feats = inl(io + DEV_FEATURES);
        outl(io + GUEST_FEATURES, feats & F_MAC);

        let (rx_mem, tx_mem) = (core::ptr::addr_of_mut!(COLA_RX) as usize, core::ptr::addr_of_mut!(COLA_TX) as usize);
        let (Some(rxq), Some(txq)) = (preparar_cola(io, 0, rx_mem), preparar_cola(io, 1, tx_mem)) else {
            outb(io + STATUS, S_FAILED);
            return false;
        };
        g.n_rx = NUM_RX.min(rxq.n / 2);
        g.n_tx = NUM_TX.min(txq.n / 2);
        g.rxq = rxq;
        g.txq = txq;

        if feats & F_MAC != 0 {
            for i in 0..6 { g.mac[i] = inb(io + CFG_MAC + i as u16); }
        } else {
            // Sin MAC del dispositivo: una localmente administrada fija.
            g.mac = [0x02, 0x50, 0x58, 0x00, 0x00, 0x01];
        }

        // Búferes de recepción: cabecera (desc 2i) + datos (desc 2i+1).
        for i in 0..g.n_rx {
            let (h, d) = (fis(g.rx_hdr[i].as_ptr() as usize), fis(g.rx_buf[i].as_ptr() as usize));
            g.rxq.poner_desc(2 * i, h, HDR as u32, D_NEXT | D_WRITE, (2 * i + 1) as u16);
            g.rxq.poner_desc(2 * i + 1, d, BUF as u32, D_WRITE, 0);
            g.rxq.ofrecer((2 * i) as u16);
        }
        for i in 0..g.n_tx {
            let (h, d) = (fis(g.tx_hdr[i].as_ptr() as usize), fis(g.tx_buf[i].as_ptr() as usize));
            g.txq.poner_desc(2 * i, h, HDR as u32, D_NEXT, (2 * i + 1) as u16);
            g.txq.poner_desc(2 * i + 1, d, 0, 0, 0);
        }
        outb(io + STATUS, S_ACK | S_DRIVER | S_DRIVER_OK);
        outw(io + QUEUE_NOTIFY, 0);
    }
    g.activo = true;
    serial::write_str("[NET] virtio-net inicializada. MAC: ");
    super::escribir_mac(&g.mac);
    serial::write_str("\n");
    true
}

pub fn get_mac() -> [u8; 6] { VIRTIO.lock().mac }
pub fn is_active() -> bool { VIRTIO.lock().activo }
pub fn get_stats() -> (u64, u64) { let g = VIRTIO.lock(); (g.rx_paquetes, g.tx_paquetes) }

pub fn send_packet(p: &[u8]) -> Result<(), &'static str> {
    if p.len() > BUF { return Err("trama demasiado grande"); }
    let mut g = VIRTIO.lock();
    if !g.activo { return Err(super::nic::ERR_SIN_NIC); }
    // Recuperar las transmisiones ya terminadas.
    unsafe {
        while let Some((id, _)) = g.txq.usado() {
            let s = id as usize / 2;
            if s < NUM_TX { g.tx_ocupado[s] = false; }
        }
    }
    let s = g.cur_tx;
    if g.tx_ocupado[s] { return Err("cola de transmision llena"); }
    g.tx_hdr[s] = [0; HDR];
    g.tx_buf[s][..p.len()].copy_from_slice(p);
    // Relleno hasta 60 bytes (el dispositivo no lo hace por nosotros).
    let len = p.len().max(60);
    if len > p.len() { for b in &mut g.tx_buf[s][p.len()..len] { *b = 0; } }
    unsafe {
        let d = fis(g.tx_buf[s].as_ptr() as usize);
        g.txq.poner_desc(2 * s + 1, d, len as u32, 0, 0);
        g.txq.ofrecer((2 * s) as u16);
        outw(g.io + QUEUE_NOTIFY, 1);
    }
    g.tx_ocupado[s] = true;
    g.cur_tx = (s + 1) % g.n_tx;
    g.tx_paquetes += 1;
    Ok(())
}

pub fn poll_packet(buf: &mut [u8]) -> Option<usize> {
    let mut g = VIRTIO.lock();
    if !g.activo { return None; }
    let (id, len) = unsafe { g.rxq.usado()? };
    let i = id as usize / 2;
    if i >= g.n_rx { return None; }
    let n = (len as usize).saturating_sub(HDR).min(BUF).min(buf.len());
    buf[..n].copy_from_slice(&g.rx_buf[i][..n]);
    unsafe {
        g.rxq.ofrecer(id);
        outw(g.io + QUEUE_NOTIFY, 0);
    }
    g.rx_paquetes += 1;
    if n == 0 { return None; }
    Some(n)
}

// La cola de QMAX entradas cabe en BYTES_COLA (descriptores + avail, alineado
// a página, + used).
const _: () = assert!(((16 * QMAX + 6 + 2 * QMAX + PAG - 1) & !(PAG - 1)) + 6 + 8 * QMAX <= BYTES_COLA);
