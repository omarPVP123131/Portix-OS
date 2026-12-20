// kernel/src/net/tcp.rs — Implementación de la Pila y Máquina de Estados TCP en Rust Puro
#![allow(dead_code)]

// Sin deuda de `// SAFETY:` (RFC-0024, regla 7; T-214): clippy vigila que siga así.
#![deny(clippy::undocumented_unsafe_blocks)]
use alloc::collections::VecDeque;
use alloc::vec::Vec;
use super::IpAddr;
use crate::arch::Spinlock;
use super::{checksum, get_ip, IP_PROTO_TCP};

// Submódulos separados de este fichero (T-265); se reexportan enteros.
mod connection;
mod input;
mod api;
pub use input::*;
pub use api::*;

// Flags de cabecera TCP (RFC 793)
pub const TCP_FLAG_FIN: u8 = 0x01;
pub const TCP_FLAG_SYN: u8 = 0x02;
pub const TCP_FLAG_RST: u8 = 0x04;
pub const TCP_FLAG_PSH: u8 = 0x08;
pub const TCP_FLAG_ACK: u8 = 0x10;
pub const TCP_FLAG_URG: u8 = 0x20;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum TcpState {
    Closed,
    Listen,
    SynSent,
    SynReceived,
    Established,
    FinWait1,
    FinWait2,
    CloseWait,
    Closing,
    LastAck,
    TimeWait,
}

#[derive(Clone, Debug)]
pub struct TcpHeader {
    pub src_port: u16,
    pub dst_port: u16,
    pub seq_num: u32,
    pub ack_num: u32,
    pub data_offset: u8, // en dwords (4 bytes)
    pub flags: u8,
    pub window_size: u16,
    pub checksum: u16,
    pub urgent_ptr: u16,
}

pub struct TcpConnection {
    pub local_ip: IpAddr,
    pub local_port: u16,
    pub remote_ip: IpAddr,
    pub remote_port: u16,
    pub state: TcpState,
    pub seq_num: u32,
    pub ack_num: u32,
    pub remote_window: u32,
    pub rx_buffer: VecDeque<u8>,
    pub in_use: bool,
    /// [CIERRE RED] Conexión aceptada desde un socket en escucha: índice del
    /// `Listen` padre; `accepted` indica que `accept()` ya la entregó.
    pub listener: Option<usize>,
    pub accepted: bool,
    /// Retransmisión del SYN (RFC 6298 con RTO inicial de 0,5 s y backoff ×2).
    pub syn_sent_ticks: u64,
    pub syn_retries: u8,
    // ── [CIERRE TCP] Fiabilidad y control de congestión (RFC 6298 / RFC 5681) ──
    /// Primer byte aún no confirmado por el par (SND.UNA).
    pub snd_una: u32,
    /// Segmentos enviados y pendientes de ACK (cola de retransmisión).
    pub retx: VecDeque<RetxSeg>,
    /// Ventana de congestión y umbral de arranque lento, en bytes.
    pub cwnd: u32,
    pub ssthresh: u32,
    /// RTO actual y estimadores SRTT/RTTVAR en ticks (10 ms); 0 = sin muestra.
    pub rto_ticks: u64,
    pub srtt: u64,
    pub rttvar: u64,
    pub dup_acks: u8,
    /// Estadísticas: retransmisiones por RTO, rápidas y muestras RTT.
    pub retx_rto: u32,
    pub retx_fast: u32,
    pub rtt_samples: u32,
    // ── [SACK] RFC 2018 ──
    /// El par aceptó SACK-Permitted en el apretón de manos.
    pub sack_ok: bool,
    /// Cola de recepción fuera de orden: (seq, datos), ordenada por seq y sin solapes.
    pub ooo: Vec<(u32, Vec<u8>)>,
    /// Secuencia hasta la que ya se hizo una retransmisión guiada por SACK (evita repetirla hasta el RTO).
    pub sack_recover: u32,
    /// Tick en que la conexión entró en un estado de cierre (para expirar TIME-WAIT y huérfanas).
    pub close_ticks: u64,
    // ── RFC 7323: escalado de ventana y marcas de tiempo ──
    /// Ambos extremos negociaron WS; `snd_wscale` es el desplazamiento del par.
    pub ws_ok: bool,
    pub snd_wscale: u8,
    /// Ambos extremos negociaron TS; `ts_recent` = último TSval válido del par (PAWS/RTTM).
    pub ts_ok: bool,
    pub ts_recent: u32,
    pub ts_recent_set: bool,
    /// Muestras RTT obtenidas de TSecr (una por ACK, sin la restricción de Karn).
    pub ts_rtt_samples: u32,
    pub ts_sampled_now: bool,
}

/// Desplazamiento de escala que anunciamos: búfer de 128 KiB → ventana de 16 bits ×2.
pub const RCV_WSCALE: u8 = 1;
/// Contadores RFC 7323: [conexiones con WS, conexiones con TS, muestras RTT por TS, descartes PAWS].
static RFC7323_STATS: crate::arch::Spinlock<[u32; 4]> = crate::arch::Spinlock::new([0; 4]);
fn ts_stat(i: usize) { let mut g = RFC7323_STATS.lock(); g[i] = g[i].saturating_add(1); }
pub fn tcp_rfc7323_stats() -> [u32; 4] { *RFC7323_STATS.lock() }
/// Marca de tiempo local (ticks de 10 ms; RFC 7323 §5.4 admite de 1 ms a 1 s).
fn ts_now() -> u32 { crate::time::pit::ticks() as u32 }

/// TIME-WAIT: 2·MSL. Con RTT de milisegundos en QEMU/bucle local, 2 s bastan y
/// no bloquean las 16 ranuras; las huérfanas en FIN-WAIT-2/LAST-ACK/CLOSING
/// caducan a los 60 s (como `tcp_fin_timeout` de Linux).
const TIME_WAIT_TICKS: u64 = 200;
const ORPHAN_TICKS: u64 = 6000;

/// Segmento de datos pendiente de confirmación. `sacked`: el receptor lo
/// confirmó selectivamente (bloque SACK) y no debe retransmitirse.
pub struct RetxSeg { pub seq: u32, pub data: Vec<u8>, pub sent_ticks: u64, pub retries: u8, pub sacked: bool }

/// Límites de la cola fuera de orden: segmentos y bytes.
const OOO_MAX_SEGS: usize = 32;
/// Contadores globales SACK: (fuera de orden guardados, fusionados, ACK con SACK enviados, ACK con SACK recibidos, retransmisiones guiadas por SACK, segmentos marcados SACKed)
static SACK_STATS: crate::arch::Spinlock<[u32; 6]> = crate::arch::Spinlock::new([0; 6]);
pub fn tcp_sack_stats() -> [u32; 6] { *SACK_STATS.lock() }
fn sack_stat(i: usize) { let mut st = SACK_STATS.lock(); st[i] = st[i].saturating_add(1); }

/// [PRUEBA DE FALLOS] Descarte deliberado de un segmento de datos para
/// ejercitar la recuperación real (SACK, cola fuera de orden, retransmisión
/// selectiva). `perder-rx N` descarta el N-ésimo segmento de datos entrante en
/// orden; `perder-tx N` omite el envío del N-ésimo segmento de datos saliente
/// (queda en la cola de retransmisión). Son contadores de un solo uso.
pub static DROP_RX: core::sync::atomic::AtomicU32 = core::sync::atomic::AtomicU32::new(0);
pub static DROP_TX: core::sync::atomic::AtomicU32 = core::sync::atomic::AtomicU32::new(0);
/// `tcp ts-vieja N`: antes del N-ésimo segmento de datos saliente se emite un
/// duplicado con TSval antiguo (como un segmento rezagado de otra encarnación)
/// para ejercitar el descarte PAWS real del receptor (RFC 7323 §5.3).
pub static STALE_TS: core::sync::atomic::AtomicU32 = core::sync::atomic::AtomicU32::new(0);
fn drop_hit(c: &core::sync::atomic::AtomicU32) -> bool {
    use core::sync::atomic::Ordering;
    let v = c.load(Ordering::Relaxed);
    if v == 0 { return false; }
    c.store(v - 1, Ordering::Relaxed);
    v == 1
}

/// Opciones TCP analizadas de un segmento entrante.
struct TcpOpts { sack_perm: bool, blocks: Vec<(u32, u32)>, wscale: Option<u8>, ts: Option<(u32, u32)> }

/// Analiza las opciones TCP: SACK-Permitted (4), SACK (5), escala de ventana (3) y marcas de tiempo (8).
fn parse_options(opts: &[u8]) -> TcpOpts {
    let mut perm = false; let mut blocks = Vec::new(); let mut i = 0;
    let mut wscale = None; let mut ts = None;
    while i < opts.len() {
        match opts[i] {
            0 => break,
            1 => { i += 1; }
            kind => {
                if i + 1 >= opts.len() { break; }
                let len = opts[i + 1] as usize;
                if len < 2 || i + len > opts.len() { break; }
                if kind == 4 && len == 2 { perm = true; }
                if kind == 3 && len == 3 { wscale = Some(opts[i + 2].min(14)); }
                if kind == 8 && len == 10 {
                    let v = u32::from_be_bytes([opts[i+2], opts[i+3], opts[i+4], opts[i+5]]);
                    let e = u32::from_be_bytes([opts[i+6], opts[i+7], opts[i+8], opts[i+9]]);
                    ts = Some((v, e));
                }
                if kind == 5 {
                    let mut j = i + 2;
                    while j + 8 <= i + len && blocks.len() < 4 {
                        let l = u32::from_be_bytes([opts[j], opts[j+1], opts[j+2], opts[j+3]]);
                        let r = u32::from_be_bytes([opts[j+4], opts[j+5], opts[j+6], opts[j+7]]);
                        blocks.push((l, r)); j += 8;
                    }
                }
                i += len;
            }
        }
    }
    TcpOpts { sack_perm: perm, blocks, wscale, ts }
}

/// Opción SACK-Permitted alineada a 4 bytes (NOP NOP 4 2).
const OPT_SACK_PERMITTED: [u8; 4] = [1, 1, 4, 2];

/// Opciones del SYN / SYN-ACK: SACK-Permitted, escala de ventana y marcas de tiempo
/// (cada una sólo si se ofrece / el par la ofreció). Siempre múltiplo de 4 bytes.
fn syn_options(sack: bool, ws: bool, ts: Option<u32>) -> Vec<u8> {
    let mut v = Vec::with_capacity(20);
    if sack { v.extend_from_slice(&[4, 2]); }
    if ws { v.extend_from_slice(&[3, 3, RCV_WSCALE]); }
    if let Some(ecr) = ts {
        v.extend_from_slice(&[8, 10]);
        v.extend_from_slice(&ts_now().to_be_bytes());
        v.extend_from_slice(&ecr.to_be_bytes());
    }
    while v.len() % 4 != 0 { v.push(1); }
    v
}

pub const TCP_MSS: u32 = 1460;
const RTO_MIN: u64 = 20;    // 200 ms
const RTO_INIT: u64 = 100;  // 1 s (RFC 6298 §2.1)
const RTO_MAX: u64 = 6000;  // 60 s
const MAX_DATA_RETRIES: u8 = 8;

pub const MAX_TCP_CONNS: usize = 16;
pub struct TcpTable {
    pub conns: [TcpConnection; MAX_TCP_CONNS],
}

impl TcpTable {
    pub const fn new() -> Self {
        const INIT: TcpConnection = TcpConnection::new();
        Self { conns: [INIT; MAX_TCP_CONNS] }
    }
}

pub static TCP_TABLE: Spinlock<TcpTable> = Spinlock::new(TcpTable::new());

/// Calcula el checksum TCP con pseudo-cabecera IPv4
pub fn tcp_checksum(src_ip: [u8; 4], dst_ip: [u8; 4], tcp_segment: &[u8]) -> u16 {
    let mut pseudo = Vec::with_capacity(12 + tcp_segment.len());
    pseudo.extend_from_slice(&src_ip);
    pseudo.extend_from_slice(&dst_ip);
    pseudo.push(0);
    pseudo.push(IP_PROTO_TCP);
    let len = tcp_segment.len() as u16;
    pseudo.push((len >> 8) as u8);
    pseudo.push((len & 0xFF) as u8);
    pseudo.extend_from_slice(tcp_segment);
    if pseudo.len() % 2 != 0 {
        pseudo.push(0);
    }
    checksum(&pseudo)
}

/// Envía un segmento TCP básico
pub fn send_tcp_segment(src_ip: IpAddr, dst_ip: IpAddr, src_port: u16, dst_port: u16, seq: u32, ack: u32, flags: u8, payload: &[u8]) -> Result<(), &'static str> {
    send_tcp_segment_win(src_ip, dst_ip, src_port, dst_port, seq, ack, flags, payload, RX_WINDOW_MAX)
}

/// Límite del búfer de recepción por conexión. La ventana anunciada es el
/// espacio libre real (acotado a 16 bits sin escalado): si la aplicación no
/// lee, la ventana se cierra y el emisor se detiene en vez de que el núcleo
/// tire bytes a escondidas (antes se descartaban y aun así se acusaban).
pub const RX_BUF_LIMIT: usize = 128 * 1024;
pub const RX_WINDOW_MAX: u16 = 65535;
/// Contadores: (ventanas cero anunciadas, actualizaciones de ventana enviadas al leer, bytes recortados por falta de espacio)
static RX_WND_STATS: crate::arch::Spinlock<(u32, u32, u64)> = crate::arch::Spinlock::new((0, 0, 0));
pub fn tcp_window_stats() -> (u32, u32, u64) { let s = RX_WND_STATS.lock(); (s.0, s.1, s.2) }

impl TcpConnection {
    /// Ventana de recepción anunciada: espacio libre real del búfer.
    /// Ventana anunciada tal como viaja en la cabecera: bytes libres >> RCV_WSCALE si se negoció WS.
    pub fn adv_window(&self) -> u16 {
        let libre = RX_BUF_LIMIT.saturating_sub(self.rx_buffer.len());
        let v = if self.ws_ok { libre >> RCV_WSCALE } else { libre };
        v.min(RX_WINDOW_MAX as usize) as u16
    }
    /// Lo mismo, en bytes (para estadísticas y umbrales).
    pub fn adv_bytes(&self) -> usize { let libre = RX_BUF_LIMIT.saturating_sub(self.rx_buffer.len()); if self.ws_ok { (libre >> RCV_WSCALE << RCV_WSCALE).min((RX_WINDOW_MAX as usize) << RCV_WSCALE) } else { libre.min(RX_WINDOW_MAX as usize) } }
}

pub fn send_tcp_segment_win(src_ip: IpAddr, dst_ip: IpAddr, src_port: u16, dst_port: u16, seq: u32, ack: u32, flags: u8, payload: &[u8], window: u16) -> Result<(), &'static str> {
    send_tcp_segment_full(src_ip, dst_ip, src_port, dst_port, seq, ack, flags, payload, window, &[])
}

/// Segmento con opciones TCP (`options` ya alineadas a 4 bytes, ≤ 40).
pub fn send_tcp_segment_full(
    src_ip: IpAddr,
    dst_ip: IpAddr,
    src_port: u16,
    dst_port: u16,
    seq: u32,
    ack: u32,
    flags: u8,
    payload: &[u8],
    window: u16,
    options: &[u8],
) -> Result<(), &'static str> {
    let options = if options.len() % 4 != 0 || options.len() > 40 { &[][..] } else { options };
    let mut seg = Vec::with_capacity(20 + options.len() + payload.len());
    seg.push((src_port >> 8) as u8);
    seg.push((src_port & 0xFF) as u8);
    seg.push((dst_port >> 8) as u8);
    seg.push((dst_port & 0xFF) as u8);

    seg.extend_from_slice(&seq.to_be_bytes());
    seg.extend_from_slice(&ack.to_be_bytes());

    let data_offset_val = ((20 + options.len()) / 4) as u8; // dwords
    seg.push(data_offset_val << 4);
    seg.push(flags);

    seg.push((window >> 8) as u8);
    seg.push((window & 0xFF) as u8);

    seg.push(0); seg.push(0); // Checksum provisional 0
    seg.push(0); seg.push(0); // Urgent pointer

    seg.extend_from_slice(options);
    seg.extend_from_slice(payload);

    // [IPv6 REAL] doble pila: suma con la pseudo-cabecera que corresponda
    match (src_ip, dst_ip) {
        (IpAddr::V4(s4), IpAddr::V4(d4)) => {
            let csum = tcp_checksum(s4, d4, &seg);
            seg[16] = (csum >> 8) as u8; seg[17] = (csum & 0xFF) as u8;
            crate::net::send_ipv4(d4, IP_PROTO_TCP, &seg)
        }
        (IpAddr::V6(s6), IpAddr::V6(d6)) => {
            let csum = crate::net::ipv6::checksum_v6(&s6, &d6, crate::net::ipv6::NEXT_HEADER_TCP, &seg);
            seg[16] = (csum >> 8) as u8; seg[17] = (csum & 0xFF) as u8;
            crate::net::ipv6::send_ipv6(&d6, crate::net::ipv6::NEXT_HEADER_TCP, &seg)
        }
        _ => Err("familias IP mezcladas en el segmento TCP"),
    }
}

