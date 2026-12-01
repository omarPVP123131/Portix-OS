// kernel/src/drivers/net/mod.rs — Tarjetas de red
pub mod e1000;
pub mod nic;
pub mod pcnet;
pub mod pio;
pub mod virtio_net;
pub mod wifi_80211;

use crate::drivers::bus::pci::PciBus;
use crate::drivers::serial;

fn es_e1000(v: u16, d: u16) -> bool {
    // 82540EM (0x100E: QEMU y VirtualBox «Intel PRO/1000 MT Desktop»),
    // 82545EM (0x100F: VirtualBox «PRO/1000 MT Server»), 82543GC (0x1004),
    // 82574L (0x10D3).
    v == 0x8086 && matches!(d, 0x100E | 0x1004 | 0x100F | 0x10D3)
}

pub(crate) fn escribir_mac(mac: &[u8; 6]) {
    // «AA:BB:CC:DD:EE:FF» de una sola escritura (no se intercala con la otra CPU).
    let h = b"0123456789ABCDEF";
    let mut t = [b':'; 17];
    for (i, b) in mac.iter().enumerate() {
        t[i * 3] = h[(b >> 4) as usize];
        t[i * 3 + 1] = h[(b & 0xF) as usize];
    }
    serial::linea(format_args!("{}", core::str::from_utf8(&t).unwrap_or("??:??:??:??:??:??")));
}

pub fn init() {
    let bus = PciBus::scan();
    // Orden de preferencia: e1000 (la más probada), virtio-net, PCnet.
    for pasada in 0..3 {
        for i in 0..bus.count {
            let dev = &bus.devices[i];
            let (ok, t) = match pasada {
                0 if es_e1000(dev.vendor_id, dev.device_id) => (e1000::init(dev), nic::Tarjeta::E1000),
                1 if virtio_net::es_virtio_net(dev) => (virtio_net::init(dev), nic::Tarjeta::Virtio),
                2 if pcnet::es_pcnet(dev) => (pcnet::init(dev), nic::Tarjeta::Pcnet),
                _ => continue,
            };
            if ok {
                nic::fijar(t);
                return;
            }
        }
    }
    // Ninguna: decir qué hay y qué se reconoce, en vez de dejar que el
    // usuario lo descubra como «sin respuesta DNS».
    serial::write_str("[NET-SIN-TARJETA] ninguna tarjeta de red compatible.");
    for i in 0..bus.count {
        let dev = &bus.devices[i];
        if dev.class_code == 0x02 {
            serial::write_str(" Encontrada PCI ");
            serial::write_hex(dev.vendor_id as usize);
            serial::write_str(":");
            serial::write_hex(dev.device_id as usize);
            serial::write_str(" (no reconocida).");
        }
    }
    serial::write_str(" Portix reconoce: ");
    serial::write_str(nic::RECONOCIDAS);
    serial::write_str("\n");
}
