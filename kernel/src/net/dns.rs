// kernel/src/net/dns.rs — DNS Resolver Client (RFC 1035)
#![allow(dead_code)]

use core::sync::atomic::{AtomicU16, Ordering};

use crate::drivers::serial;
use super::udp::send_udp;
use super::{get_ip, get_dns};

pub const DNS_PORT: u16 = 53;
pub const CLIENT_DNS_PORT: u16 = 53535;

static mut RESOLVED_IP: Option<[u8; 4]> = None;
/// [T-253] Lo que se espera de la respuesta a la consulta en curso: id al
/// azar, servidor y pregunta. Antes el id era secuencial desde 0x1234 y el
/// puerto de origen el fijo 53535, así que una respuesta falsa solo tenía
/// que acertar el puerto y adivinar el siguiente id.
static mut QUERY_ID: u16 = 0;
static mut QUERY_SERVER: [u8; 4] = [0; 4];
static mut QUERY_NAME: [u8; 253] = [0; 253];
static mut QUERY_NAME_LEN: usize = 0;
/// Puerto de origen efímero de la consulta en curso (0 = ninguna).
static QUERY_PORT: AtomicU16 = AtomicU16::new(0);

/// [T-253] Puerto al que el despacho entrega las respuestas DNS: el efímero
/// de la consulta en curso, o el histórico 53535 si no hay ninguna.
pub fn expected_port() -> u16 {
    let p = QUERY_PORT.load(Ordering::SeqCst);
    if p != 0 { p } else { CLIENT_DNS_PORT }
}

pub fn parse_ipv4(s: &str) -> Option<[u8; 4]> {
    let mut octets = [0u8; 4];
    let mut cur = 0u32;
    let mut oct_idx = 0;
    let mut has_digits = false;

    for b in s.bytes() {
        if b >= b'0' && b <= b'9' {
            cur = cur * 10 + (b - b'0') as u32;
            if cur > 255 { return None; }
            has_digits = true;
        } else if b == b'.' {
            if !has_digits || oct_idx >= 3 { return None; }
            octets[oct_idx] = cur as u8;
            oct_idx += 1;
            cur = 0;
            has_digits = false;
        } else {
            return None;
        }
    }
    if !has_digits || oct_idx != 3 { return None; }
    octets[3] = cur as u8;
    Some(octets)
}

pub fn resolve(domain: &str) -> Option<[u8; 4]> {
    if let Some(ip) = parse_ipv4(domain) {
        return Some(ip);
    }

    // SAFETY: estático propio sin referencias vivas; la resolución es síncrona en este hilo.
    unsafe {
        RESOLVED_IP = None;
    }

    // [T-253] Identificador y puerto de origen salen del CSPRNG del núcleo.
    let mut rb = [0u8; 4];
    crate::util::random::fill(&mut rb);
    let id = ((rb[0] as u16) << 8) | rb[1] as u16;
    let src_port = 49152 + (((rb[2] as u16) << 8) | rb[3] as u16) % 16384;

    let mut query = [0u8; 256];
    query[0] = (id >> 8) as u8;
    query[1] = (id & 0xFF) as u8;
    query[2] = 0x01; // Flags: RD (Recursion Desired)
    query[3] = 0x00;
    query[4] = 0x00; query[5] = 0x01; // Questions: 1
    query[6] = 0x00; query[7] = 0x00; // Answers: 0
    query[8] = 0x00; query[9] = 0x00; // Authority: 0
    query[10] = 0x00; query[11] = 0x00; // Additional: 0

    let mut off = 12;
    // Format domain labels (e.g. google.com -> \x06google\x03com\x00)
    for part in domain.split('.') {
        let len = part.len();
        if len == 0 || len > 63 || off + len + 1 >= query.len() {
            return None;
        }
        query[off] = len as u8;
        off += 1;
        query[off..off + len].copy_from_slice(part.as_bytes());
        off += len;
    }
    query[off] = 0; // Terminating zero length
    off += 1;

    // QTYPE = 1 (A record)
    query[off] = 0x00; query[off + 1] = 0x01;
    // QCLASS = 1 (IN)
    query[off + 2] = 0x00; query[off + 3] = 0x01;
    off += 4;

    let src_ip = get_ip();
    let dns_server = get_dns();

    serial::write_str("[DNS] Resolving domain '");
    serial::write_str(domain);
    serial::write_str("' via server ");
    print_ip(&dns_server);
    serial::write_str("...\n");

    // [T-253] Se anota lo que se espera de vuelta (id, servidor y pregunta);
    // `handle_packet` no acepta otra cosa.
    // SAFETY: estáticos propios escritos antes de enviar la consulta; el lector (handle_packet) solo los lee por copia en la misma pasada de red.
    unsafe {
        QUERY_ID = id;
        QUERY_SERVER = dns_server;
        let name = domain.as_bytes();
        let n = name.len().min(QUERY_NAME.len());
        QUERY_NAME[..n].copy_from_slice(&name[..n]);
        QUERY_NAME_LEN = n;
    }
    QUERY_PORT.store(src_port, Ordering::SeqCst);

    let _ = send_udp(src_ip, dns_server, src_port, DNS_PORT, &query[..off]);

    // Poll for response up to ~100 iterations (1 second)
    for _ in 0..100 {
        crate::net::poll();
        if let Some(ip) = unsafe { RESOLVED_IP } {
            serial::write_str("[DNS] '");
            serial::write_str(domain);
            serial::write_str("' resolved to ");
            print_ip(&ip);
            serial::write_str("\n");
            return Some(ip);
        }
        let start = crate::time::pit::ticks();
        while crate::time::pit::ticks() == start {}
    }

    serial::write_str("[DNS] Resolution timed out for '");
    serial::write_str(domain);
    serial::write_str("'\n");
    None
}

pub fn handle_packet(payload: &[u8], src_ip: [u8; 4], src_port: u16) {
    if payload.len() < 12 { return; }
    // [T-253] Solo se acepta la respuesta que viene del servidor y puerto
    // preguntados, con el identificador al azar de la consulta, el bit QR,
    // RCODE 0 y la misma pregunta (nombre, tipo A y clase IN). Una respuesta
    // falsa con otro id, de otro origen o para otra pregunta se descarta.
    // SAFETY: lectura por copia de un estático propio ([u8; 4] es Copy); sin referencias.
    if src_port != DNS_PORT || src_ip != unsafe { QUERY_SERVER } { return; }
    let id = ((payload[0] as u16) << 8) | (payload[1] as u16);
    if id != unsafe { QUERY_ID } { return; }
    if payload[2] & 0x80 == 0 || payload[3] & 0x0F != 0 { return; }
    let qdcount = ((payload[4] as usize) << 8) | payload[5] as usize;
    let ancount = ((payload[6] as usize) << 8) | payload[7] as usize;
    if qdcount < 1 || ancount == 0 { return; }

    // La primera pregunta tiene que ser la que se hizo (sin compresión y
    // con el nombre comparado sin distinguir mayúsculas).
    let mut off = 12usize;
    {
        // SAFETY: copia del nombre esperado a la pila (estático propio); la comparación usa la copia, no el estático.
        let mut expected_buf = [0u8; 253];
        // SAFETY: ídem, el largo; acotado al tamaño del búfer.
        let expected_len = unsafe { QUERY_NAME_LEN.min(QUERY_NAME.len()) };
        // SAFETY: ídem, el contenido, acotado por expected_len.
        expected_buf[..expected_len].copy_from_slice(unsafe { &QUERY_NAME[..expected_len] });
        let expected = &expected_buf[..expected_len];
        let mut eoff = 0usize;
        loop {
            if off >= payload.len() { return; }
            let len = payload[off] as usize;
            if len == 0 { off += 1; break; }
            if len & 0xC0 != 0 { return; }
            off += 1;
            if off + len > payload.len() { return; }
            let mut elen = 0usize;
            while eoff + elen < expected.len() && expected[eoff + elen] != b'.' { elen += 1; }
            if elen != len { return; }
            for i in 0..len {
                if payload[off + i].to_ascii_lowercase()
                    != expected[eoff + i].to_ascii_lowercase() { return; }
            }
            off += len;
            eoff += elen;
            if eoff < expected.len() && expected[eoff] == b'.' { eoff += 1; }
        }
        // Etiquetas esperadas sin consumir (salvo puntos) ⇒ no es la pregunta.
        let mut rem = eoff;
        while rem < expected.len() && expected[rem] == b'.' { rem += 1; }
        if rem != expected.len() { return; }
    }
    if off + 4 > payload.len() { return; }
    let qtype = ((payload[off] as usize) << 8) | payload[off + 1] as usize;
    let qclass = ((payload[off + 2] as usize) << 8) | payload[off + 3] as usize;
    if qtype != 1 || qclass != 1 { return; }
    off += 4;

    // Parse Answers
    for _ in 0..ancount {
        if off >= payload.len() { break; }
        // Skip Name
        if (payload[off] & 0xC0) == 0xC0 {
            off += 2;
        } else {
            while off < payload.len() {
                let len = payload[off] as usize;
                if len == 0 { off += 1; break; }
                off += 1 + len;
            }
        }
        if off + 10 > payload.len() { break; }
        let atype = ((payload[off] as u16) << 8) | (payload[off + 1] as u16);
        let rdlen = ((payload[off + 8] as usize) << 8) | (payload[off + 9] as usize);
        off += 10;
        if atype == 1 && rdlen == 4 && off + 4 <= payload.len() {
            let ip = [payload[off], payload[off + 1], payload[off + 2], payload[off + 3]];
            unsafe {
                RESOLVED_IP = Some(ip);
            }
            return;
        }
        off += rdlen;
    }
}

fn print_ip(ip: &[u8]) {
    for i in 0..4 {
        serial::write_usize(ip[i] as usize);
        if i < 3 { serial::write_byte(b'.'); }
    }
}
