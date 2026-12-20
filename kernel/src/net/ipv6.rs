// kernel/src/net/ipv6.rs — Pila de Red IPv6 Avanzada: Enrutamiento Dinámico LPM, Fragmentación/Reensamblaje y Raw Sockets (100% Rust no_std)
#![allow(dead_code)]

use alloc::string::String;
use alloc::vec::Vec;
use alloc::vec;
use crate::arch::Spinlock;

// Submódulos separados de este fichero (T-265); se reexportan enteros.
mod routes;
mod fragments;
mod raw;
mod ndp;
mod input;
pub use routes::*;
pub use fragments::*;
pub use raw::*;
pub use ndp::*;
pub use input::*;

pub const ETHERTYPE_IPV6: u16 = 0x86DD;
pub const IPV6_HEADER_LEN: usize = 40;
pub const IPV6_MIN_MTU: usize = 1280;

pub const NEXT_HEADER_HOP_BY_HOP: u8 = 0;
pub const NEXT_HEADER_TCP: u8        = 6;
pub const NEXT_HEADER_UDP: u8        = 17;
pub const NEXT_HEADER_ROUTING: u8    = 43;
pub const NEXT_HEADER_FRAGMENT: u8   = 44;
pub const NEXT_HEADER_ICMPV6: u8     = 58;
pub const NEXT_HEADER_NO_NEXT: u8    = 59;
pub const NEXT_HEADER_DEST_OPTS: u8  = 60;
pub const NEXT_HEADER_RAW: u8        = 255;

// Tipos ICMPv6
pub const ICMPV6_DEST_UNREACHABLE: u8    = 1;
pub const ICMPV6_PACKET_TOO_BIG: u8      = 2;
pub const ICMPV6_TIME_EXCEEDED: u8       = 3;
pub const ICMPV6_PARAMETER_PROBLEM: u8   = 4;
pub const ICMPV6_ECHO_REQUEST: u8        = 128;
pub const ICMPV6_ECHO_REPLY: u8          = 129;
pub const ICMPV6_ROUTER_SOLICIT: u8      = 133;
pub const ICMPV6_ROUTER_ADVERT: u8       = 134;
pub const ICMPV6_NEIGHBOR_SOLICIT: u8    = 135;
pub const ICMPV6_NEIGHBOR_ADVERT: u8     = 136;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Ipv6Addr(pub [u8; 16]);

impl Ipv6Addr {
    pub const UNSPECIFIED: Self = Ipv6Addr([0; 16]);
    pub const LOOPBACK: Self = Ipv6Addr([0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 1]);

    pub fn is_loopback(&self) -> bool {
        *self == Self::LOOPBACK
    }

    pub fn is_multicast(&self) -> bool {
        self.0[0] == 0xFF
    }

    pub fn is_link_local(&self) -> bool {
        self.0[0] == 0xFE && (self.0[1] & 0xC0) == 0x80
    }

    /// Comprueba si la dirección coincide con una subred de prefijo de longitud arbitraria (0..128)
    pub fn matches_prefix(&self, prefix: &Ipv6Addr, prefix_len: u8) -> bool {
        if prefix_len == 0 {
            return true;
        }
        if prefix_len > 128 {
            return false;
        }

        let full_bytes = (prefix_len / 8) as usize;
        let rem_bits = prefix_len % 8;

        if self.0[..full_bytes] != prefix.0[..full_bytes] {
            return false;
        }

        if rem_bits > 0 {
            let mask = !((1u8 << (8 - rem_bits)) - 1);
            if (self.0[full_bytes] & mask) != (prefix.0[full_bytes] & mask) {
                return false;
            }
        }

        true
    }

    /// Construye una dirección de enlace local EUI-64 a partir de una dirección MAC de 48 bits
    pub fn from_mac_link_local(mac: &[u8; 6]) -> Self {
        let mut ip = [0u8; 16];
        ip[0] = 0xFE;
        ip[1] = 0x80;
        ip[8] = mac[0] ^ 0x02; // Invert universal/local bit
        ip[9] = mac[1];
        ip[10] = mac[2];
        ip[11] = 0xFF;
        ip[12] = 0xFE;
        ip[13] = mac[3];
        ip[14] = mac[4];
        ip[15] = mac[5];
        Ipv6Addr(ip)
    }

    /// Devuelve la dirección de multidifusión de nodo solicitado (Solicited-Node Multicast Address)
    pub fn to_solicited_node_multicast(&self) -> Self {
        let mut mcast = [0u8; 16];
        mcast[0] = 0xFF;
        mcast[1] = 0x02;
        mcast[11] = 0x01;
        mcast[12] = 0xFF;
        mcast[13] = self.0[13];
        mcast[14] = self.0[14];
        mcast[15] = self.0[15];
        Ipv6Addr(mcast)
    }

    /// Formatea la dirección IPv6 en representación estándar en cadena
    pub fn to_string(&self) -> String {
        let mut s = String::new();
        let words: [u16; 8] = [
            u16::from_be_bytes([self.0[0], self.0[1]]),
            u16::from_be_bytes([self.0[2], self.0[3]]),
            u16::from_be_bytes([self.0[4], self.0[5]]),
            u16::from_be_bytes([self.0[6], self.0[7]]),
            u16::from_be_bytes([self.0[8], self.0[9]]),
            u16::from_be_bytes([self.0[10], self.0[11]]),
            u16::from_be_bytes([self.0[12], self.0[13]]),
            u16::from_be_bytes([self.0[14], self.0[15]]),
        ];

        // RFC 5952: se comprime con "::" la racha más larga de ceros (≥2 grupos)
        let (mut best_i, mut best_n, mut cur_i, mut cur_n) = (usize::MAX, 0usize, 0usize, 0usize);
        for i in 0..8 {
            if words[i] == 0 { if cur_n == 0 { cur_i = i; } cur_n += 1; if cur_n > best_n { best_n = cur_n; best_i = cur_i; } } else { cur_n = 0; }
        }
        if best_n < 2 { best_i = usize::MAX; }
        let hex_chars = b"0123456789abcdef";
        let mut i = 0;
        while i < 8 {
            if i == best_i { s.push_str("::"); i += best_n; continue; }
            if i > 0 && !(i == best_i + best_n && best_i != usize::MAX) { s.push(':'); }
            let val = words[i];
            if val == 0 { s.push('0'); } else {
                let mut started = false;
                for shift in (0..4).rev() {
                    let nibble = ((val >> (shift * 4)) & 0xF) as usize;
                    if nibble != 0 || started { started = true; s.push(hex_chars[nibble] as char); }
                }
            }
            i += 1;
        }
        s
    }
}

// Cabecera Fija IPv6 (40 bytes)
#[repr(C, packed)]
#[derive(Clone, Copy, Debug)]
pub struct Ipv6Header {
    pub ver_tc_fl: u32,     // Version (4b), Traffic Class (8b), Flow Label (20b)
    pub payload_len: u16,
    pub next_header: u8,
    pub hop_limit: u8,
    pub src_addr: [u8; 16],
    pub dst_addr: [u8; 16],
}

impl Ipv6Header {
    pub fn new(src: Ipv6Addr, dst: Ipv6Addr, next_hdr: u8, payload_len: u16) -> Self {
        Ipv6Header {
            ver_tc_fl: (6u32 << 28).to_be(), // Version 6
            payload_len: payload_len.to_be(),
            next_header: next_hdr,
            hop_limit: 64,
            src_addr: src.0,
            dst_addr: dst.0,
        }
    }

    pub fn version(&self) -> u8 {
        ((u32::from_be(self.ver_tc_fl) >> 28) & 0xF) as u8
    }
}

// Cabecera de Fragmentación IPv6 (RFC 8200 - 8 bytes)
#[repr(C, packed)]
#[derive(Clone, Copy, Debug)]
pub struct Ipv6FragmentHeader {
    pub next_header: u8,
    pub reserved: u8,
    pub offset_and_flags: u16, // Bits 15:3 Offset en unidades de 8B, Bit 0 = More Fragments
    pub identification: u32,
}

impl Ipv6FragmentHeader {
    pub fn new(next_hdr: u8, offset_bytes: usize, more: bool, id: u32) -> Self {
        let units = ((offset_bytes / 8) & 0x1FFF) as u16;
        let mut flags = units << 3;
        if more {
            flags |= 0x0001;
        }
        Self {
            next_header: next_hdr,
            reserved: 0,
            offset_and_flags: flags.to_be(),
            identification: id.to_be(),
        }
    }

    pub fn offset_bytes(&self) -> usize {
        let flags = u16::from_be(self.offset_and_flags);
        ((flags >> 3) as usize) * 8
    }

    pub fn has_more_fragments(&self) -> bool {
        (u16::from_be(self.offset_and_flags) & 0x0001) != 0
    }

    pub fn id(&self) -> u32 {
        u32::from_be(self.identification)
    }
}

// ── Neighbor Discovery Protocol (NDP) & ICMPv6 ──────────────────────────────

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum NdpState {
    Incomplete,
    Reachable,
    Stale,
    Delay,
    Probe,
}

#[derive(Clone, Debug)]
pub struct NdpEntry {
    pub ip: Ipv6Addr,
    pub mac: [u8; 6],
    pub state: NdpState,
    pub updated_ticks: u64,
}

#[derive(Clone, Debug)]
pub struct Ipv6Route {
    pub prefix: Ipv6Addr,
    pub prefix_len: u8,
    pub gateway: Option<Ipv6Addr>,
    pub metric: u32,
    pub is_dynamic: bool,
    pub lifetime_secs: u32,
}

#[derive(Clone, Debug)]
pub struct FragmentChunk {
    pub offset: usize,
    pub data: Vec<u8>,
}

#[derive(Clone, Debug)]
pub struct PendingReassembly {
    pub src: Ipv6Addr,
    pub dst: Ipv6Addr,
    pub ident: u32,
    pub next_header: u8,
    pub chunks: Vec<FragmentChunk>,
    pub total_len: Option<usize>,
    pub ticks: u64,
}

#[derive(Clone, Debug)]
pub struct Ipv6RawSocket {
    pub id: u32,
    pub protocol: u8,
    pub rx_queue: Vec<Vec<u8>>,
    pub filter_src: Option<Ipv6Addr>,
    pub packets_sent: u64,
    pub packets_recv: u64,
}

pub struct Ipv6State {
    pub enabled: bool,
    pub link_local: Ipv6Addr,
    pub global_addr: Option<Ipv6Addr>,
    pub ndp_cache: Vec<NdpEntry>,
    pub routing_table: Vec<Ipv6Route>,
    pub pending_reassemblies: Vec<PendingReassembly>,
    pub raw_sockets: Vec<Ipv6RawSocket>,
    pub next_raw_socket_id: u32,
    pub next_frag_ident: u32,
    pub packets_rx: u64,
    pub packets_tx: u64,
    pub fragments_rx: u64,
    pub packets_reassembled: u64,
    // ── [IPv6 REAL] Aprendido por Router Advertisement (RFC 4861/4862) ──
    /// Encaminador por defecto (dirección de enlace del emisor del RA).
    pub router: Option<Ipv6Addr>,
    /// Longitud del prefijo global anunciado (SLAAC).
    pub prefix_len: u8,
    /// Servidor DNS recursivo anunciado (opción RDNSS, RFC 8106).
    pub dns: Option<Ipv6Addr>,
    /// Router Solicitations enviadas y RAs recibidos.
    pub rs_sent: u32,
    pub ra_rx: u32,
    pub ns_rx: u32,
    pub na_tx: u32,
    pub echo_rx: u32,
    // ── [DAD] Detección de direcciones duplicadas (RFC 4862 §5.4) ──
    /// Dirección global tentativa: no se usa hasta que pase la DAD.
    pub tentative: Option<Ipv6Addr>,
    pub dad_started: u64,
    /// 0 = sin DAD, 1 = en curso, 2 = verificada, 3 = duplicada
    pub dad_status: u8,
    pub dad_ns_tx: u32,
    pub dad_dup: u32,
    pub dad_elapsed_ms: u64,
    /// DAD de la dirección de enlace (RFC 4862 §5.4: también obligatoria para fe80::/64).
    /// 0 = no realizada, 1 = tentativa (en curso), 2 = verificada, 3 = DUPLICADA (IPv6 deshabilitado).
    pub ll_dad_status: u8,
    pub ll_dad_started: u64,
    pub ll_dad_elapsed_ms: u64,
    /// La RS se pospone hasta que la de enlace sea preferida (no se emite con origen tentativo).
    pub rs_pending: bool,
}

/// Plazo de la DAD: 1 NS y 1000 ms de escucha (RetransTimer por defecto, RFC 4861 §10).
pub const DAD_TICKS: u64 = 100;

impl Ipv6State {
    pub const fn new() -> Self {
        Ipv6State {
            enabled: true,
            link_local: Ipv6Addr([
                0xFE, 0x80, 0, 0, 0, 0, 0, 0,
                0x02, 0x1A, 0x4A, 0xFF, 0xFE, 0x16, 0x01, 0x64
            ]),
            global_addr: None,
            ndp_cache: Vec::new(),
            routing_table: Vec::new(),
            pending_reassemblies: Vec::new(),
            raw_sockets: Vec::new(),
            next_raw_socket_id: 1,
            next_frag_ident: 0x1000,
            packets_rx: 0,
            packets_tx: 0,
            fragments_rx: 0,
            packets_reassembled: 0,
            router: None,
            prefix_len: 0,
            dns: None,
            rs_sent: 0,
            ra_rx: 0,
            ns_rx: 0,
            na_tx: 0,
            echo_rx: 0,
            tentative: None, dad_started: 0, dad_status: 0, dad_ns_tx: 0, dad_dup: 0, dad_elapsed_ms: 0, ll_dad_status: 0, ll_dad_started: 0, ll_dad_elapsed_ms: 0, rs_pending: false,
        }
    }
}

pub static IPV6_STATE: Spinlock<Ipv6State> = Spinlock::new(Ipv6State::new());

/// [IPv6 REAL] Arranque: dirección de enlace EUI-64 derivada de la MAC REAL
/// del e1000; nada de direcciones globales, rutas ni vecinos inventados. La
/// dirección global, el encaminador y el DNS se aprenden del Router
/// Advertisement que responde a nuestra Router Solicitation (RFC 4861 §6.3.7).
pub fn ipv6_init() {
    if !crate::drivers::net::nic::is_active() { return; }
    let mac = crate::drivers::net::nic::get_mac();
    let ll = Ipv6Addr::from_mac_link_local(&mac);
    {
        let mut state = IPV6_STATE.lock();
        state.link_local = ll;
        state.global_addr = None;
        state.ndp_cache.clear();
        state.routing_table.clear();
        // Ruta de enlace fe80::/64 (siempre presente en un nodo IPv6)
        state.routing_table.push(Ipv6Route { prefix: Ipv6Addr([0xFE, 0x80, 0,0,0,0,0,0, 0,0,0,0,0,0,0,0]), prefix_len: 64, gateway: None, metric: 256, is_dynamic: false, lifetime_secs: 0 });
    }
    let _ = raw_socket_open(NEXT_HEADER_ICMPV6);
    // DAD de la dirección de enlace antes de usarla como origen (RFC 4862 §5.4):
    // mientras sea tentativa no responde a NS normales ni emite la RS.
    { let mut st = IPV6_STATE.lock(); st.ll_dad_status = 1; st.ll_dad_started = crate::time::pit::ticks(); st.rs_pending = true; }
    if send_dad_solicitation(&ll).is_err() {
        // Sin poder emitir el NS no hay DAD posible: se usa la dirección sin verificar (y se dice).
        let mut st = IPV6_STATE.lock(); st.ll_dad_status = 0; st.rs_pending = false; drop(st);
        let _ = send_router_solicitation();
    }
}

/// ¿La dirección de enlace sigue tentativa (o quedó duplicada)?
pub fn link_local_tentative() -> bool { let st = IPV6_STATE.lock(); st.ll_dad_status == 1 || st.ll_dad_status == 3 }

/// Analiza texto IPv6 (con `::`); sin soporte de sufijo IPv4 embebido.
pub fn parse_ipv6(s: &str) -> Option<Ipv6Addr> {
    let s = s.trim(); if s.is_empty() { return None; }
    let (head, tail) = match s.find("::") { Some(i) => (&s[..i], Some(&s[i + 2..])), None => (s, None) };
    let mut words: Vec<u16> = Vec::new(); let mut tailw: Vec<u16> = Vec::new();
    for (part, out) in [(head, &mut words), (tail.unwrap_or(""), &mut tailw)] {
        if part.is_empty() { continue; }
        for g in part.split(':') { if g.is_empty() || g.len() > 4 { return None; } out.push(u16::from_str_radix(g, 16).ok()?); }
    }
    let total = words.len() + tailw.len();
    if (tail.is_none() && total != 8) || total > 8 { return None; }
    let mut out = [0u8; 16]; let mut idx = 0;
    for w in &words { out[idx * 2] = (w >> 8) as u8; out[idx * 2 + 1] = *w as u8; idx += 1; }
    idx = 8 - tailw.len();
    for w in &tailw { out[idx * 2] = (w >> 8) as u8; out[idx * 2 + 1] = *w as u8; idx += 1; }
    Some(Ipv6Addr(out))
}

pub fn build_icmpv6_echo_request(id: u16, seq: u16, payload: &[u8]) -> Vec<u8> {
    let mut pkt = Vec::with_capacity(8 + payload.len());
    pkt.push(ICMPV6_ECHO_REQUEST);
    pkt.push(0); // Code
    pkt.push(0); // Checksum high (calc later)
    pkt.push(0); // Checksum low
    pkt.extend_from_slice(&id.to_be_bytes());
    pkt.extend_from_slice(&seq.to_be_bytes());
    pkt.extend_from_slice(payload);
    pkt
}
