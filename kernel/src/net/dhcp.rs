// kernel/src/net/dhcp.rs — DHCP Dynamic IP Configuration Client (RFC 2131)
// Sin deuda de `// SAFETY:` (RFC-0024, regla 7; T-214): clippy vigila que siga así.
#![deny(clippy::undocumented_unsafe_blocks)]
#![allow(dead_code)]

use crate::drivers::net::nic;
use crate::drivers::serial;
use core::sync::atomic::{AtomicU8, Ordering};
use super::udp::send_udp;
use super::{set_ip, set_netmask, set_gateway, set_dns};

const DHCP_DISCOVER: u8 = 1;
const DHCP_OFFER:    u8 = 2;
const DHCP_REQUEST:  u8 = 3;
const DHCP_ACK:      u8 = 5;

const MAGIC_COOKIE: [u8; 4] = [99, 130, 83, 99];
const DHCP_XID: u32 = 0x3903F326;

#[derive(Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub enum DhcpState {
    Init,
    Discovering,
    Requesting,
    Bound,
}

/// Estado del cliente (un `DhcpState`). Atómico porque `net::poll` corre en
/// cualquier CPU: dos tramas pueden llegar a la vez y solo una hace cada paso.
static DHCP_STATE: AtomicU8 = AtomicU8::new(DhcpState::Init as u8);

/// Pasa de `from` a `to`; `false` si el estado ya no era `from` (otra trama se adelantó).
fn advance(from: DhcpState, to: DhcpState) -> bool {
    DHCP_STATE.compare_exchange(from as u8, to as u8, Ordering::SeqCst, Ordering::SeqCst).is_ok()
}

pub fn start() {
    DHCP_STATE.store(DhcpState::Discovering as u8, Ordering::SeqCst);
    serial::write_str("[DHCP] Broadcasting DHCP Discover...\n");
    let _ = send_dhcp_discover();
}

pub fn is_bound() -> bool {
    DHCP_STATE.load(Ordering::SeqCst) == DhcpState::Bound as u8
}

fn send_dhcp_discover() -> Result<(), &'static str> {
    let mac = nic::get_mac();
    let mut pkt = [0u8; 300];

    pkt[0] = 1; // Opcode: BootRequest
    pkt[1] = 1; // Hardware: Ethernet
    pkt[2] = 6; // HLEN: 6
    pkt[3] = 0; // Hops

    // Transaction ID
    pkt[4..8].copy_from_slice(&DHCP_XID.to_be_bytes());

    // Flags: Broadcast bit set (0x8000)
    pkt[10] = 0x80;
    pkt[11] = 0x00;

    // Client MAC address
    pkt[28..34].copy_from_slice(&mac);

    // Magic Cookie
    pkt[236..240].copy_from_slice(&MAGIC_COOKIE);

    // Option 53: DHCP Message Type = Discover (1)
    let mut off = 240;
    pkt[off] = 53; pkt[off + 1] = 1; pkt[off + 2] = DHCP_DISCOVER;
    off += 3;

    // Option 55: Parameter Request List (1: Subnet, 3: Router, 6: DNS)
    pkt[off] = 55; pkt[off + 1] = 3;
    pkt[off + 2] = 1; // Subnet Mask
    pkt[off + 3] = 3; // Router
    pkt[off + 4] = 6; // DNS
    off += 5;

    // Option 255: End
    pkt[off] = 255;
    off += 1;

    send_udp([0, 0, 0, 0], [255, 255, 255, 255], 68, 67, &pkt[..off])
}

fn send_dhcp_request(offered_ip: [u8; 4], server_ip: [u8; 4]) -> Result<(), &'static str> {
    let mac = nic::get_mac();
    let mut pkt = [0u8; 300];

    pkt[0] = 1; // BootRequest
    pkt[1] = 1;
    pkt[2] = 6;
    pkt[3] = 0;

    pkt[4..8].copy_from_slice(&DHCP_XID.to_be_bytes());
    pkt[10] = 0x80; pkt[11] = 0x00;
    pkt[28..34].copy_from_slice(&mac);
    pkt[236..240].copy_from_slice(&MAGIC_COOKIE);

    let mut off = 240;
    // Option 53: DHCP Request (3)
    pkt[off] = 53; pkt[off + 1] = 1; pkt[off + 2] = DHCP_REQUEST;
    off += 3;

    // Option 50: Requested IP Address
    pkt[off] = 50; pkt[off + 1] = 4;
    pkt[off + 2..off + 6].copy_from_slice(&offered_ip);
    off += 6;

    // Option 54: Server Identifier
    pkt[off] = 54; pkt[off + 1] = 4;
    pkt[off + 2..off + 6].copy_from_slice(&server_ip);
    off += 6;

    // Option 55: Parameters
    pkt[off] = 55; pkt[off + 1] = 3;
    pkt[off + 2] = 1; pkt[off + 3] = 3; pkt[off + 4] = 6;
    off += 5;

    // End
    pkt[off] = 255;
    off += 1;

    send_udp([0, 0, 0, 0], [255, 255, 255, 255], 68, 67, &pkt[..off])
}

pub fn handle_packet(payload: &[u8]) {
    if payload.len() < 240 { return; }
    if &payload[236..240] != &MAGIC_COOKIE { return; }

    let xid = u32::from_be_bytes([payload[4], payload[5], payload[6], payload[7]]);
    if xid != DHCP_XID { return; }

    let yiaddr = [payload[16], payload[17], payload[18], payload[19]];

    // Parse options
    let mut off = 240;
    let mut msg_type = 0u8;
    let mut netmask = [255, 255, 255, 0];
    let mut router = [10, 0, 2, 2];
    let mut dns = [10, 0, 2, 3];
    let mut server_id = [10, 0, 2, 2];

    while off < payload.len() {
        let opt = payload[off];
        if opt == 255 { break; } // End
        if opt == 0 { off += 1; continue; } // Pad
        if off + 1 >= payload.len() { break; }
        let len = payload[off + 1] as usize;
        let data_start = off + 2;
        let data_end = data_start + len;
        if data_end > payload.len() { break; }

        match opt {
            53 => { if len >= 1 { msg_type = payload[data_start]; } }
            1  => { if len >= 4 { netmask.copy_from_slice(&payload[data_start..data_start + 4]); } }
            3  => { if len >= 4 { router.copy_from_slice(&payload[data_start..data_start + 4]); } }
            6  => { if len >= 4 { dns.copy_from_slice(&payload[data_start..data_start + 4]); } }
            54 => { if len >= 4 { server_id.copy_from_slice(&payload[data_start..data_start + 4]); } }
            _  => {}
        }
        off = data_end;
    }

    match msg_type {
        DHCP_OFFER if advance(DhcpState::Discovering, DhcpState::Requesting) => {
            // Una sola escritura: la suite busca la línea entera (ver serial::linea).
            serial::linea(format_args!("[DHCP] Received Offer: IP {} from server {}. Sending Request...\n",
                Ipv4Text(yiaddr), Ipv4Text(server_id)));
            let _ = send_dhcp_request(yiaddr, server_id);
        }
        DHCP_ACK if advance(DhcpState::Requesting, DhcpState::Bound) => {
            set_ip(yiaddr);
            set_netmask(netmask);
            set_gateway(router);
            set_dns(dns);
            if dns != [0, 0, 0, 0] {
                RESOLV_PENDIENTE.store(true, Ordering::SeqCst);
            }
            // Una sola escritura: la suite busca la línea entera (ver serial::linea).
            serial::linea(format_args!("[DHCP] Lease Bound! Assigned IP: {} Netmask: {} Gateway: {} DNS: {}\n",
                Ipv4Text(yiaddr), Ipv4Text(netmask), Ipv4Text(router), Ipv4Text(dns)));
        }
        _ => {}
    }
}

/// Dirección IPv4 en decimal con puntos, para escribirla dentro de una traza de una línea.
struct Ipv4Text([u8; 4]);

impl core::fmt::Display for Ipv4Text {
    fn fmt(&self, f: &mut core::fmt::Formatter) -> core::fmt::Result {
        write!(f, "{}.{}.{}.{}", self.0[0], self.0[1], self.0[2], self.0[3])
    }
}

// [2.1.1] El DNS que da el DHCP llega a /etc/resolv.conf, donde lo buscan glibc
// y los programas nativos. Antes el fichero decía siempre 10.0.2.3 (el de QEMU
// y el NAT de VirtualBox) y fuera de ese caso no había resolución de nombres.
// Se escribe desde el bucle principal, fuera del procesado de paquetes, en el
// mismo contexto en que se guarda /var/log/dmesg.
static RESOLV_PENDIENTE: core::sync::atomic::AtomicBool = core::sync::atomic::AtomicBool::new(false);

pub fn escribir_resolv_pendiente() {
    if !RESOLV_PENDIENTE.swap(false, core::sync::atomic::Ordering::SeqCst) { return; }
    if !crate::drivers::storage::vfs::es_dir_fs("/etc") { return; }
    let d = super::get_dns();
    let texto = alloc::format!(
        "# Generado por Portix con el DNS que dio el DHCP.\nnameserver {}.{}.{}.{}\n",
        d[0], d[1], d[2], d[3]);
    if crate::drivers::storage::vfs::escribir_fichero_fs("/etc/resolv.conf", texto.as_bytes()) {
        serial::write_str("[DHCP] /etc/resolv.conf actualizado\n");
    }
}
