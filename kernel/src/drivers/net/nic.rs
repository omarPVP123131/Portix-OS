// kernel/src/drivers/net/nic.rs — Tarjeta de red activa.
//
// [2.1.1] Hasta 2.1.0 toda la pila llamaba a `e1000::` directamente: con
// cualquier otra tarjeta (la PCnet que VirtualBox pone por defecto, virtio-net)
// no había red y el error que veía el usuario era «sin respuesta DNS». Ahora
// la pila habla con esta capa, que reenvía al driver que se haya inicializado.
#![allow(dead_code)]

// Sin deuda de `// SAFETY:` (RFC-0024, regla 7; T-214): clippy vigila que siga así.
#![deny(clippy::undocumented_unsafe_blocks)]
use core::sync::atomic::{AtomicU64, AtomicU8, Ordering};

/// Error que devuelve la pila cuando no hay tarjeta; `sendto`/`connect` lo
/// traducen a ENETDOWN para que el programa pueda decirlo con claridad.
pub const ERR_SIN_NIC: &str = "sin tarjeta de red compatible";

/// Lo que Portix reconoce, para los mensajes de error.
pub const RECONOCIDAS: &str = "Intel PRO/1000 (82540EM/82545EM/82574L), AMD PCnet (PCnet-PCI II, PCnet-FAST III) y virtio-net";

#[derive(Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub enum Tarjeta { Ninguna = 0, E1000 = 1, Pcnet = 2, Virtio = 3 }

static ACTIVA: AtomicU8 = AtomicU8::new(0);

// [2.2.0] Bytes y errores de envío, contados aquí para todas las tarjetas
// (los paquetes los cuenta cada driver). Los lee /proc/net/dev.
static RX_BYTES: AtomicU64 = AtomicU64::new(0);
static TX_BYTES: AtomicU64 = AtomicU64::new(0);
static TX_ERRORES: AtomicU64 = AtomicU64::new(0);

/// (bytes recibidos, bytes enviados, envíos fallidos).
pub fn contadores_bytes() -> (u64, u64, u64) {
    (RX_BYTES.load(Ordering::Relaxed), TX_BYTES.load(Ordering::Relaxed), TX_ERRORES.load(Ordering::Relaxed))
}

pub fn fijar(t: Tarjeta) { ACTIVA.store(t as u8, Ordering::SeqCst); }

pub fn tarjeta() -> Tarjeta {
    match ACTIVA.load(Ordering::Relaxed) {
        1 => Tarjeta::E1000,
        2 => Tarjeta::Pcnet,
        3 => Tarjeta::Virtio,
        _ => Tarjeta::Ninguna,
    }
}

/// Nombre para `ifconfig`, el monitor del sistema, etc.
pub fn nombre() -> &'static str {
    match tarjeta() {
        Tarjeta::E1000 => "Intel 82540EM Gigabit Ethernet",
        Tarjeta::Pcnet => "AMD PCnet",
        Tarjeta::Virtio => "virtio-net",
        Tarjeta::Ninguna => "ninguna",
    }
}

pub fn is_active() -> bool {
    match tarjeta() {
        Tarjeta::E1000 => super::e1000::is_active(),
        Tarjeta::Pcnet => super::pcnet::is_active(),
        Tarjeta::Virtio => super::virtio_net::is_active(),
        Tarjeta::Ninguna => false,
    }
}

pub fn get_mac() -> [u8; 6] {
    match tarjeta() {
        Tarjeta::E1000 => super::e1000::get_mac(),
        Tarjeta::Pcnet => super::pcnet::get_mac(),
        Tarjeta::Virtio => super::virtio_net::get_mac(),
        Tarjeta::Ninguna => [0; 6],
    }
}

pub fn get_stats() -> (u64, u64) {
    match tarjeta() {
        Tarjeta::E1000 => super::e1000::get_stats(),
        Tarjeta::Pcnet => super::pcnet::get_stats(),
        Tarjeta::Virtio => super::virtio_net::get_stats(),
        Tarjeta::Ninguna => (0, 0),
    }
}

pub fn send_packet(p: &[u8]) -> Result<(), &'static str> {
    let r = match tarjeta() {
        Tarjeta::E1000 => super::e1000::send_packet(p),
        Tarjeta::Pcnet => super::pcnet::send_packet(p),
        Tarjeta::Virtio => super::virtio_net::send_packet(p),
        Tarjeta::Ninguna => return Err(ERR_SIN_NIC),
    };
    match r {
        Ok(()) => { TX_BYTES.fetch_add(p.len() as u64, Ordering::Relaxed); }
        Err(_) => { TX_ERRORES.fetch_add(1, Ordering::Relaxed); }
    }
    r
}

pub fn poll_packet(buf: &mut [u8]) -> Option<usize> {
    let r = match tarjeta() {
        Tarjeta::E1000 => super::e1000::poll_packet(buf),
        Tarjeta::Pcnet => super::pcnet::poll_packet(buf),
        Tarjeta::Virtio => super::virtio_net::poll_packet(buf),
        Tarjeta::Ninguna => None,
    };
    if let Some(n) = r { RX_BYTES.fetch_add(n as u64, Ordering::Relaxed); }
    r
}
