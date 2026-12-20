//! TLS 1.3 real (RFC 8446) para Portix OS — Rust `no_std`, sin crates.
//!
//! * **Cliente** (`TlsClient`): X25519 + TLS_CHACHA20_POLY1305_SHA256; firmas
//!   del servidor RSA-PSS/PKCS#1, ECDSA P-256, ECDSA P-384 y Ed25519; cadena
//!   X.509 contra el almacén de raíces, nombre de host y vigencia (RTC real);
//!   reanudación por ticket PSK (`psk_dhe_ke`) y `KeyUpdate` en ambos sentidos.
//! * **Servidor** (`TlsServer`): mismo conjunto de primitivas, autenticación
//!   ECDSA P-256 con clave privada real, emisión de tickets *stateless*
//!   cifrados (ChaCha20-Poly1305 con clave del proceso) y aceptación de PSK.
//!
//! Todo lo no soportado se rechaza con un motivo explícito; nunca se "da por
//! bueno" un paso que no se verificó.

pub mod crypto;
pub mod p256;
pub mod ecgen;
pub mod ed25519;
pub mod x509;

use alloc::string::String;
use alloc::vec::Vec;
use crate::syscall;
use crate::tls::{sha256, hkdf_extract, hkdf_expand_label};
use crypto::{aead_seal, aead_open, x25519, x25519_base, random_bytes, hmac, ct_eq, Hash};
use x509::{Certificate, PublicKey};
use p256::P256PrivateKey;

// Submódulos separados de este fichero (T-267); se reexportan enteros.
mod client;
mod server;
pub use client::*;
pub use server::*;

const REC_CCS: u8 = 20; const REC_ALERT: u8 = 21; const REC_HANDSHAKE: u8 = 22; const REC_APPDATA: u8 = 23;
const HS_CLIENT_HELLO: u8 = 1; const HS_SERVER_HELLO: u8 = 2; const HS_NEW_SESSION_TICKET: u8 = 4;
const HS_ENCRYPTED_EXT: u8 = 8; const HS_CERTIFICATE: u8 = 11; const HS_CERT_VERIFY: u8 = 15; const HS_FINISHED: u8 = 20;
const HS_KEY_UPDATE: u8 = 24; const HS_CERT_REQUEST: u8 = 13; const HS_MESSAGE_HASH: u8 = 254;
const GROUP_X25519: u16 = 0x001d; const GROUP_SECP256R1: u16 = 0x0017;
const ALERT_HANDSHAKE_FAILURE: u8 = 40; const ALERT_ILLEGAL_PARAMETER: u8 = 47; const ALERT_CERT_REQUIRED: u8 = 116; const ALERT_BAD_CERT: u8 = 42;
const SUITE_CHACHA20_POLY1305_SHA256: u16 = 0x1303;
const SIG_RSA_PKCS1_SHA256: u16 = 0x0401; const SIG_RSA_PSS_RSAE_SHA256: u16 = 0x0804;
const SIG_ECDSA_SECP256R1_SHA256: u16 = 0x0403; const SIG_RSA_PSS_RSAE_SHA384: u16 = 0x0805; const SIG_RSA_PKCS1_SHA384: u16 = 0x0501;
const SIG_ECDSA_SECP384R1_SHA384: u16 = 0x0503; const SIG_ED25519: u16 = 0x0807;
const EXT_SNI: u16 = 0; const EXT_GROUPS: u16 = 10; const EXT_SIGALGS: u16 = 13; const EXT_PSK: u16 = 41;
const EXT_VERSIONS: u16 = 43; const EXT_PSK_MODES: u16 = 45; const EXT_KEY_SHARE: u16 = 51;
const HRR_RANDOM: [u8; 32] = [0xCF,0x21,0xAD,0x74,0xE5,0x9A,0x61,0x11,0xBE,0x1D,0x8C,0x02,0x1E,0x65,0xB8,0x91,0xC2,0xA2,0x11,0x16,0x7A,0xBB,0x8C,0x5E,0x07,0x9E,0x09,0xE2,0xC8,0xA8,0x33,0x9C];
const TICKET_AAD: &[u8] = b"portix-tls13-ticket-v1";
const TICKET_LIFETIME: u32 = 7200;

/// Claves de tráfico de una dirección.
struct Keys { key: [u8; 32], iv: [u8; 12], seq: u64 }

impl Keys {
    fn from_secret(secret: &[u8; 32]) -> Keys {
        let k = hkdf_expand_label(secret, "key", &[], 32);
        let iv = hkdf_expand_label(secret, "iv", &[], 12);
        let mut key = [0u8; 32]; key.copy_from_slice(&k);
        let mut ivb = [0u8; 12]; ivb.copy_from_slice(&iv);
        Keys { key, iv: ivb, seq: 0 }
    }
    fn nonce(&mut self) -> [u8; 12] {
        let mut n = self.iv;
        let s = self.seq.to_be_bytes();
        for i in 0..8 { n[4 + i] ^= s[i]; }
        self.seq += 1;
        n
    }
}

fn derive_secret(secret: &[u8; 32], label: &str, transcript_hash: &[u8]) -> [u8; 32] {
    let v = hkdf_expand_label(secret, label, transcript_hash, 32);
    let mut o = [0u8; 32]; o.copy_from_slice(&v); o
}

fn put_u16(v: &mut Vec<u8>, x: u16) { v.extend_from_slice(&x.to_be_bytes()); }
fn put_u24(v: &mut Vec<u8>, x: usize) { v.push((x >> 16) as u8); v.push((x >> 8) as u8); v.push(x as u8); }
fn put_u32(v: &mut Vec<u8>, x: u32) { v.extend_from_slice(&x.to_be_bytes()); }
fn rd_u16(b: &[u8]) -> u16 { u16::from_be_bytes([b[0], b[1]]) }
fn rd_u24(b: &[u8]) -> usize { ((b[0] as usize) << 16) | ((b[1] as usize) << 8) | b[2] as usize }
fn rd_u32(b: &[u8]) -> u32 { u32::from_be_bytes([b[0], b[1], b[2], b[3]]) }
fn hs_msg(t: u8, body: &[u8]) -> Vec<u8> { let mut m = Vec::with_capacity(body.len() + 4); m.push(t); put_u24(&mut m, body.len()); m.extend_from_slice(body); m }

/// Lee exactamente `n` bytes del socket (bloqueante, con reintentos ante EAGAIN).
fn read_exact(fd: i32, n: usize) -> Result<Vec<u8>, String> {
    let mut out = Vec::with_capacity(n);
    let mut buf = [0u8; 4096];
    let mut eagain = 0;
    while out.len() < n {
        let want = (n - out.len()).min(buf.len());
        let r = syscall::sys_read(fd, buf.as_mut_ptr(), want);
        if r > 0 { out.extend_from_slice(&buf[..r as usize]); eagain = 0; continue; }
        if r == 0 { return Err(String::from("conexion cerrada por el servidor (FIN)")); }
        if r == -11 { eagain += 1; if eagain >= 6 { return Err(String::from("tiempo de espera agotado leyendo del socket")); } continue; }
        return Err(alloc::format!("read() fallo (err={})", r));
    }
    Ok(out)
}

fn write_all(fd: i32, data: &[u8]) -> Result<(), String> {
    let mut off = 0;
    while off < data.len() {
        let r = syscall::sys_write(fd, data[off..].as_ptr(), data.len() - off);
        if r <= 0 { return Err(alloc::format!("write() fallo (err={})", r)); }
        off += r as usize;
    }
    Ok(())
}

/// Lee un registro TLS en claro: (tipo, contenido).
fn read_record(fd: i32) -> Result<(u8, Vec<u8>), String> {
    let hdr = read_exact(fd, 5)?;
    let len = rd_u16(&hdr[3..5]) as usize;
    if len > 16384 + 256 { return Err(alloc::format!("registro demasiado grande ({} bytes)", len)); }
    let body = read_exact(fd, len)?;
    Ok((hdr[0], body))
}

fn write_plain_record(fd: i32, ctype: u8, data: &[u8]) -> Result<(), String> {
    let mut rec = Vec::with_capacity(data.len() + 5);
    rec.push(ctype); put_u16(&mut rec, 0x0303); put_u16(&mut rec, data.len() as u16); rec.extend_from_slice(data);
    write_all(fd, &rec)
}

// ───────────────────────── Capa de registro común ─────────────────────────

/// Estado de registro compartido por cliente y servidor: claves de tráfico
/// por dirección, los secretos de los que derivan (para `KeyUpdate`), datos
/// pendientes y buffer de mensajes de handshake post-apretón.
struct Record {
    fd: i32,
    write_keys: Keys,
    read_keys: Keys,
    write_secret: [u8; 32],
    read_secret: [u8; 32],
    pending: Vec<u8>,
    hs_buf: Vec<u8>,
    closed: bool,
    /// KeyUpdate recibidos del par (y aplicados a la clave de lectura).
    pub key_updates_rx: u32,
    /// KeyUpdate enviados (y aplicados a la clave de escritura).
    pub key_updates_tx: u32,
}

/// Evento devuelto por la capa de registro al leer.
enum RecordEvent { Data(Vec<u8>), Handshake(Vec<u8>), Closed }

impl Record {
    fn new(fd: i32, write_secret: &[u8; 32], read_secret: &[u8; 32]) -> Record {
        Record { fd, write_keys: Keys::from_secret(write_secret), read_keys: Keys::from_secret(read_secret),
                 write_secret: *write_secret, read_secret: *read_secret, pending: Vec::new(), hs_buf: Vec::new(), closed: false,
                 key_updates_rx: 0, key_updates_tx: 0 }
    }
    fn set_write(&mut self, s: &[u8; 32]) { self.write_secret = *s; self.write_keys = Keys::from_secret(s); }
    fn set_read(&mut self, s: &[u8; 32]) { self.read_secret = *s; self.read_keys = Keys::from_secret(s); }

    fn send(&mut self, ctype: u8, data: &[u8]) -> Result<(), String> {
        let mut pt = data.to_vec(); pt.push(ctype);
        let total = pt.len() + 16;
        let mut aad = Vec::with_capacity(5); aad.push(REC_APPDATA); put_u16(&mut aad, 0x0303); put_u16(&mut aad, total as u16);
        let nonce = self.write_keys.nonce();
        let ct = aead_seal(&self.write_keys.key, &nonce, &aad, &pt);
        let mut rec = aad; rec.extend_from_slice(&ct);
        write_all(self.fd, &rec)
    }

    fn send_hs(&mut self, msg: &[u8]) -> Result<(), String> { self.send(REC_HANDSHAKE, msg) }

    /// Descifra un registro de datos de aplicación: (tipo interno, texto claro).
    fn open(&mut self, body: &[u8]) -> Result<(u8, Vec<u8>), String> {
        let mut aad = Vec::with_capacity(5); aad.push(REC_APPDATA); put_u16(&mut aad, 0x0303); put_u16(&mut aad, body.len() as u16);
        let nonce = self.read_keys.nonce();
        let mut pt = aead_open(&self.read_keys.key, &nonce, &aad, body).ok_or_else(|| String::from("[TLS-AEAD-FAIL] etiqueta Poly1305 invalida"))?;
        while let Some(&0) = pt.last() { pt.pop(); }
        let ctype = pt.pop().unwrap_or(0);
        Ok((ctype, pt))
    }

    /// Lee el siguiente registro cifrado y lo clasifica. Los `KeyUpdate` se
    /// procesan aquí mismo (clave de lectura rotada y, si el par lo pide,
    /// respuesta con nuestro propio KeyUpdate).
    fn next(&mut self) -> Result<RecordEvent, String> {
        loop {
            if self.closed { return Ok(RecordEvent::Closed); }
            // Mensajes de handshake ya completos en el buffer
            if self.hs_buf.len() >= 4 {
                let mlen = rd_u24(&self.hs_buf[1..4]);
                if self.hs_buf.len() >= 4 + mlen {
                    let msg: Vec<u8> = self.hs_buf.drain(..4 + mlen).collect();
                    if msg[0] == HS_KEY_UPDATE {
                        let requested = msg.get(4).copied().unwrap_or(0) == 1;
                        self.apply_peer_key_update(requested)?;
                        continue;
                    }
                    return Ok(RecordEvent::Handshake(msg));
                }
            }
            let (t, body) = match read_record(self.fd) {
                Ok(v) => v,
                Err(e) => { if e.contains("FIN") { self.closed = true; return Ok(RecordEvent::Closed); } return Err(e); }
            };
            if t == REC_CCS { continue; }
            if t == REC_ALERT { self.closed = true; return alert_event(&body); }
            if t != REC_APPDATA { return Err(alloc::format!("registro inesperado tipo {}", t)); }
            let (ctype, pt) = self.open(&body)?;
            match ctype {
                REC_APPDATA => { if !pt.is_empty() { return Ok(RecordEvent::Data(pt)); } }
                REC_HANDSHAKE => { self.hs_buf.extend_from_slice(&pt); }
                REC_ALERT => { self.closed = true; return alert_event(&pt); }
                _ => {}
            }
        }
    }

    fn apply_peer_key_update(&mut self, requested: bool) -> Result<(), String> {
        let ns = derive_secret(&self.read_secret, "traffic upd", &[]);
        self.set_read(&ns);
        self.key_updates_rx += 1;
        if requested { self.send_key_update(false)?; }
        Ok(())
    }

    /// Envía KeyUpdate y rota la clave de escritura (RFC 8446 §4.6.3).
    fn send_key_update(&mut self, request_peer: bool) -> Result<(), String> {
        let m = hs_msg(HS_KEY_UPDATE, &[if request_peer { 1 } else { 0 }]);
        self.send_hs(&m)?;
        let ns = derive_secret(&self.write_secret, "traffic upd", &[]);
        self.set_write(&ns);
        self.key_updates_tx += 1;
        Ok(())
    }

    fn write(&mut self, data: &[u8]) -> Result<(), String> {
        for chunk in data.chunks(16000) { self.send(REC_APPDATA, chunk)?; }
        Ok(())
    }

    fn close(&mut self) { let _ = self.send(REC_ALERT, &[1, 0]); self.closed = true; }
}

/// Nombre RFC 8446 §6 de una alerta.
fn alert_name(d: u8) -> &'static str {
    match d { 0 => "close_notify", 10 => "unexpected_message", 20 => "bad_record_mac", 40 => "handshake_failure", 42 => "bad_certificate",
        43 => "unsupported_certificate", 44 => "certificate_revoked", 45 => "certificate_expired", 46 => "certificate_unknown", 47 => "illegal_parameter",
        48 => "unknown_ca", 49 => "access_denied", 50 => "decode_error", 51 => "decrypt_error", 70 => "protocol_version", 80 => "internal_error",
        109 => "missing_extension", 110 => "unsupported_extension", 112 => "unrecognized_name", 116 => "certificate_required", _ => "?" }
}

/// close_notify → cierre limpio; cualquier alerta fatal → error con su nombre.
fn alert_event(body: &[u8]) -> Result<RecordEvent, String> {
    let level = body.first().copied().unwrap_or(0); let desc = body.get(1).copied().unwrap_or(0);
    if desc == 0 { return Ok(RecordEvent::Closed); }
    if level == 2 { return Err(alloc::format!("[TLS-ALERT] alerta fatal del par: {} ({})", alert_name(desc), desc)); }
    Ok(RecordEvent::Closed)
}

/// Lector de mensajes de handshake durante el apretón (registros cifrados con
/// claves de handshake o en claro antes de ellas).
struct HsReader { buf: Vec<u8> }
impl HsReader {
    fn new() -> HsReader { HsReader { buf: Vec::new() } }
    fn pop(&mut self) -> Option<Vec<u8>> {
        if self.buf.len() < 4 { return None; }
        let mlen = rd_u24(&self.buf[1..4]);
        if self.buf.len() < 4 + mlen { return None; }
        Some(self.buf.drain(..4 + mlen).collect())
    }
    /// Siguiente mensaje de handshake cifrado con `rec.read_keys`.
    fn next_encrypted(&mut self, rec: &mut Record) -> Result<Vec<u8>, String> {
        loop {
            if let Some(m) = self.pop() { return Ok(m); }
            let (t, body) = read_record(rec.fd)?;
            if t == REC_CCS { continue; }
            if t == REC_ALERT { return Err(alloc::format!("alerta del par durante el handshake: desc={}", body.get(1).copied().unwrap_or(0))); }
            if t != REC_APPDATA { return Err(alloc::format!("registro inesperado tipo {} durante el handshake", t)); }
            let (ctype, pt) = rec.open(&body).map_err(|_| String::from("[TLS-AEAD-FAIL] etiqueta Poly1305 invalida en registro de handshake"))?;
            if ctype == REC_ALERT { return Err(alloc::format!("alerta cifrada del par: desc={}", pt.get(1).copied().unwrap_or(0))); }
            if ctype != REC_HANDSHAKE { return Err(alloc::format!("contenido inesperado {} durante el handshake", ctype)); }
            self.buf.extend_from_slice(&pt);
        }
    }
    /// Siguiente mensaje de handshake en claro.
    fn next_plain(&mut self, fd: i32) -> Result<Vec<u8>, String> {
        loop {
            if let Some(m) = self.pop() { return Ok(m); }
            let (t, body) = read_record(fd)?;
            if t == REC_CCS { continue; }
            if t == REC_ALERT { return Err(alloc::format!("alerta del par: nivel={} desc={}", body.first().copied().unwrap_or(0), body.get(1).copied().unwrap_or(0))); }
            if t != REC_HANDSHAKE { return Err(alloc::format!("se esperaba handshake en claro, llego tipo {}", t)); }
            self.buf.extend_from_slice(&body);
        }
    }
}

// ───────────────────────── Tickets / PSK ─────────────────────────

/// Ticket de sesión recibido de un servidor, con la PSK derivada del
/// `resumption_master_secret` (RFC 8446 §4.6.1). Vive en memoria del proceso.
#[derive(Clone)]
pub struct SessionTicket {
    pub hostname: String,
    pub ticket: Vec<u8>,
    psk: [u8; 32],
    age_add: u32,
    pub lifetime: u32,
    issued_epoch: i64,
}

impl SessionTicket {
    pub fn ticket_len(&self) -> usize { self.ticket.len() }
}

fn binder_key_from_psk(psk: &[u8; 32], external: bool) -> ([u8; 32], [u8; 32]) {
    let early = hkdf_extract(&[0u8; 32], psk);
    let bk = derive_secret(&early, if external { "ext binder" } else { "res binder" }, &sha256(&[]));
    (early, bk)
}

fn finished_mac(secret: &[u8; 32], th: &[u8; 32]) -> [u8; 32] {
    let fk = hkdf_expand_label(secret, "finished", &[], 32);
    hmac(&fk, th)
}

