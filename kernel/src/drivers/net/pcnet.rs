// kernel/src/drivers/net/pcnet.rs — AMD PCnet-PCI II / PCnet-FAST III
// (Am79C970A, Am79C973). Es la tarjeta que VirtualBox pone por defecto a las
// VM de tipo «Other» («PCnet-FAST III») y la que emula `qemu -device pcnet`.
//
// Modo de 32 bits (DWIO) por puertos de E/S, estructuras SWSTYLE 2 (32 bits),
// sin interrupciones (IENA=0): la pila de red sondea igual que con el e1000.
//
// Referencias: hoja de datos Am79C973/Am79C975 (§ «Software Style», CSR0-4,
// CSR58, BCR2, bloque de inicialización y descriptores de 16 bytes).
#![allow(dead_code)]

use super::pio::{self, inl, outl};
use crate::arch::Spinlock;
use crate::drivers::bus::pci::PciDevice;
use crate::drivers::serial;
use crate::mem::paging;

// Registros en modo DWIO (32 bits)
const APROM: u16 = 0x00;
const RDP: u16 = 0x10;
const RAP: u16 = 0x14;
const RESET: u16 = 0x18;
const BDP: u16 = 0x1C;

const NUM_RX: usize = 32; // 2^5
const NUM_TX: usize = 16; // 2^4
const LOG2_RX: u8 = 5;
const LOG2_TX: u8 = 4;
const BUF: usize = 2048;

const OWN: u32 = 1 << 31;
const ERR: u32 = 1 << 30;
const STP: u32 = 1 << 25;
const ENP: u32 = 1 << 24;
const ONES: u32 = 0xF000;

#[repr(C, align(16))]
#[derive(Copy, Clone)]
struct Desc {
    addr: u32,
    flags: u32,
    misc: u32,
    reservado: u32,
}

#[repr(C, align(16))]
#[derive(Copy, Clone)]
struct BloqueInit {
    modo: u16,
    rlen: u8,
    tlen: u8,
    mac: [u8; 6],
    reservado: u16,
    ladrf: [u32; 2], // 64 bits en dos u32: con u64 repr(C) lo alinearía a 16
    rdra: u32,
    tdra: u32,
}

struct Estado {
    io: u16,
    mac: [u8; 6],
    init: BloqueInit,
    rx: [Desc; NUM_RX],
    tx: [Desc; NUM_TX],
    rx_buf: [[u8; BUF]; NUM_RX],
    tx_buf: [[u8; BUF]; NUM_TX],
    cur_rx: usize,
    cur_tx: usize,
    rx_paquetes: u64,
    tx_paquetes: u64,
    activo: bool,
}

const D0: Desc = Desc { addr: 0, flags: 0, misc: 0, reservado: 0 };

static PCNET: Spinlock<Estado> = Spinlock::new(Estado {
    io: 0,
    mac: [0; 6],
    init: BloqueInit { modo: 0, rlen: 0, tlen: 0, mac: [0; 6], reservado: 0, ladrf: [0; 2], rdra: 0, tdra: 0 },
    rx: [D0; NUM_RX],
    tx: [D0; NUM_TX],
    rx_buf: [[0; BUF]; NUM_RX],
    tx_buf: [[0; BUF]; NUM_TX],
    cur_rx: 0,
    cur_tx: 0,
    rx_paquetes: 0,
    tx_paquetes: 0,
    activo: false,
});

fn bcnt(n: usize) -> u32 {
    // Longitud en complemento a dos (12 bits) más los 4 bits a uno obligatorios.
    ONES | ((0u32.wrapping_sub(n as u32)) & 0x0FFF)
}

unsafe fn csr_w(io: u16, n: u32, v: u32) { outl(io + RAP, n); outl(io + RDP, v); }
unsafe fn csr_r(io: u16, n: u32) -> u32 { outl(io + RAP, n); inl(io + RDP) }
unsafe fn bcr_w(io: u16, n: u32, v: u32) { outl(io + RAP, n); outl(io + BDP, v); }
unsafe fn bcr_r(io: u16, n: u32) -> u32 { outl(io + RAP, n); inl(io + BDP) }

fn fis32(p: usize) -> Option<u32> {
    let f = paging::virt_to_phys(p);
    if f >> 32 != 0 { None } else { Some(f as u32) }
}

pub fn es_pcnet(dev: &PciDevice) -> bool {
    dev.vendor_id == 0x1022 && dev.device_id == 0x2000
}

pub fn init(dev: &PciDevice) -> bool {
    serial::write_str("[NET] Probando AMD PCnet (VirtualBox PCnet-FAST III / qemu pcnet)\n");
    let Some(io) = pio::bar0_io(dev) else {
        serial::write_str("[NET] PCnet: BAR0 no es de E/S\n");
        return false;
    };
    let mut g = PCNET.lock();
    g.io = io;
    unsafe {
        // Reinicio (lectura del registro RESET en 32 y en 16 bits: vale en
        // ambos modos) y paso a DWIO con una escritura de 32 bits en RDP.
        let _ = inl(io + RESET);
        let _ = pio::inw(io + 0x14);
        pio::espera_us(10);
        outl(io + RDP, 0);

        // SWSTYLE = 2: descriptores y bloque de inicialización de 32 bits.
        let csr58 = csr_r(io, 58);
        csr_w(io, 58, (csr58 & !0xFF) | 0x02);
        // BCR2.ASEL: selección automática del medio (enlace).
        let bcr2 = bcr_r(io, 2);
        bcr_w(io, 2, bcr2 | 0x02);

        // MAC de la APROM.
        let a = inl(io + APROM);
        let b = inl(io + APROM + 4);
        g.mac = [a as u8, (a >> 8) as u8, (a >> 16) as u8, (a >> 24) as u8, b as u8, (b >> 8) as u8];
    }

    // Anillos.
    for i in 0..NUM_RX {
        let Some(f) = fis32(g.rx_buf[i].as_ptr() as usize) else { return false; };
        g.rx[i] = Desc { addr: f, flags: OWN | bcnt(BUF), misc: 0, reservado: 0 };
    }
    for i in 0..NUM_TX {
        let Some(f) = fis32(g.tx_buf[i].as_ptr() as usize) else { return false; };
        g.tx[i] = Desc { addr: f, flags: 0, misc: 0, reservado: 0 };
    }
    let (Some(rdra), Some(tdra)) = (fis32(g.rx.as_ptr() as usize), fis32(g.tx.as_ptr() as usize)) else { return false; };
    let mac = g.mac;
    g.init = BloqueInit {
        modo: 0,
        rlen: LOG2_RX << 4,
        tlen: LOG2_TX << 4,
        mac,
        reservado: 0,
        // Filtro lógico abierto: acepta toda la multidifusión (NDP de IPv6).
        ladrf: [u32::MAX; 2],
        rdra,
        tdra,
    };
    let Some(fi) = fis32(core::ptr::addr_of!(g.init) as usize) else { return false; };
    core::sync::atomic::fence(core::sync::atomic::Ordering::SeqCst);

    unsafe {
        csr_w(io, 1, fi & 0xFFFF);
        csr_w(io, 2, fi >> 16);
        // CSR4.APAD_XMT: el chip rellena las tramas cortas hasta 64 bytes.
        let csr4 = csr_r(io, 4);
        csr_w(io, 4, csr4 | (1 << 11));
        // INIT y espera de IDON.
        csr_w(io, 0, 0x0001);
        let mut ok = false;
        for _ in 0..200_000 {
            if csr_r(io, 0) & 0x0100 != 0 { ok = true; break; }
        }
        if !ok {
            serial::write_str("[NET] PCnet: la inicializacion no termino (IDON)\n");
            return false;
        }
        // STRT y limpiar IDON (escribir 1 lo borra). IENA queda a 0.
        csr_w(io, 0, 0x0102);
    }
    g.activo = true;
    serial::write_str("[NET] PCnet inicializada. MAC: ");
    super::escribir_mac(&g.mac);
    serial::write_str("\n");
    true
}

pub fn get_mac() -> [u8; 6] { PCNET.lock().mac }
pub fn is_active() -> bool { PCNET.lock().activo }
pub fn get_stats() -> (u64, u64) { let g = PCNET.lock(); (g.rx_paquetes, g.tx_paquetes) }

pub fn send_packet(p: &[u8]) -> Result<(), &'static str> {
    if p.len() > BUF { return Err("trama demasiado grande"); }
    let mut g = PCNET.lock();
    if !g.activo { return Err(super::nic::ERR_SIN_NIC); }
    let cur = g.cur_tx;
    let flags = unsafe { core::ptr::read_volatile(core::ptr::addr_of!(g.tx[cur].flags)) };
    if flags & OWN != 0 { return Err("cola de transmision llena"); }
    g.tx_buf[cur][..p.len()].copy_from_slice(p);
    g.tx[cur].misc = 0;
    core::sync::atomic::fence(core::sync::atomic::Ordering::SeqCst);
    unsafe {
        core::ptr::write_volatile(core::ptr::addr_of_mut!(g.tx[cur].flags), OWN | STP | ENP | bcnt(p.len()));
        // TDMD: que el chip mire ya el anillo de transmisión.
        csr_w(g.io, 0, 0x0008);
    }
    g.cur_tx = (cur + 1) % NUM_TX;
    g.tx_paquetes += 1;
    Ok(())
}

pub fn poll_packet(buf: &mut [u8]) -> Option<usize> {
    let mut g = PCNET.lock();
    if !g.activo { return None; }
    loop {
        let cur = g.cur_rx;
        let flags = unsafe { core::ptr::read_volatile(core::ptr::addr_of!(g.rx[cur].flags)) };
        if flags & OWN != 0 { return None; }
        let mcnt = unsafe { core::ptr::read_volatile(core::ptr::addr_of!(g.rx[cur].misc)) } & 0x0FFF;
        let valida = flags & ERR == 0 && flags & STP != 0 && flags & ENP != 0 && mcnt > 4;
        let mut n = 0;
        if valida {
            // MCNT incluye los 4 bytes de FCS.
            n = (mcnt as usize - 4).min(buf.len());
            buf[..n].copy_from_slice(&g.rx_buf[cur][..n]);
        }
        g.rx[cur].misc = 0;
        core::sync::atomic::fence(core::sync::atomic::Ordering::SeqCst);
        unsafe { core::ptr::write_volatile(core::ptr::addr_of_mut!(g.rx[cur].flags), OWN | bcnt(BUF)); }
        g.cur_rx = (cur + 1) % NUM_RX;
        if valida {
            g.rx_paquetes += 1;
            return Some(n);
        }
    }
}

const _: () = assert!(core::mem::size_of::<Desc>() == 16);
const _: () = assert!(core::mem::size_of::<BloqueInit>() == 32); // 28 útiles + relleno de alineación
const _: () = assert!(core::mem::offset_of!(BloqueInit, ladrf) == 12);
const _: () = assert!(core::mem::offset_of!(BloqueInit, rdra) == 20);
const _: () = assert!(core::mem::offset_of!(BloqueInit, tdra) == 24);
