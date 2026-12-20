//! Cliente TLS 1.3: identidad, ClientHello, verificación del servidor, tickets y KeyUpdate.
//!
//! Separado de `tls13/mod.rs` sin cambios en el código (T-267).

use super::*;

// ───────────────────────── Cliente ─────────────────────────

/// Identidad X.509 (cadena DER + clave P-256) para autenticarse ante el par
/// (certificado de cliente en mTLS, o certificado de servidor).
pub struct Identity { pub chain_der: Vec<Vec<u8>>, pub key: SigningKey }

/// Clave privada de la identidad TLS: cada variante produce su propio SignatureScheme.
pub enum SigningKey { P256(P256PrivateKey), Rsa(crypto::RsaPrivateKey), Ed25519(ed25519::Ed25519PrivateKey) }

impl SigningKey {
    /// Firma el contenido de CertificateVerify (RFC 8446 §4.4.3) y devuelve (esquema, firma).
    pub fn sign_cert_verify(&self, payload: &[u8]) -> (u16, Vec<u8>) {
        match self {
            SigningKey::P256(k) => (SIG_ECDSA_SECP256R1_SHA256, k.sign_der(&sha256(payload))),
            SigningKey::Rsa(k) => (SIG_RSA_PSS_RSAE_SHA256, k.sign_pss(Hash::Sha256, payload)),
            SigningKey::Ed25519(k) => (SIG_ED25519, k.sign(payload)),
        }
    }
    pub fn scheme_name(&self) -> &'static str {
        match self { SigningKey::P256(_) => "ecdsa_secp256r1_sha256", SigningKey::Rsa(_) => "rsa_pss_rsae_sha256", SigningKey::Ed25519(_) => "ed25519" }
    }
    pub fn describe(&self) -> String {
        match self { SigningKey::P256(_) => String::from("clave P-256"), SigningKey::Rsa(k) => alloc::format!("clave RSA {} bits (CRT)", k.bits()), SigningKey::Ed25519(_) => String::from("clave Ed25519") }
    }
    pub fn scheme(&self) -> u16 { self.sign_cert_verify(b"").0 }
}

impl Identity {
    /// Carga PEM de certificado(s) y clave (EC P-256, RSA o Ed25519) desde texto.
    pub fn from_pem(cert_pem: &str, key_pem: &str) -> Result<Identity, String> {
        let chain = x509::pem_blocks(cert_pem, "CERTIFICATE");
        if chain.is_empty() { return Err(String::from("el PEM no contiene certificados")); }
        let key = if let Some(k) = x509::parse_ec_private_key_pem(key_pem) { SigningKey::P256(k) }
            else if let Some(k) = x509::parse_rsa_private_key_pem(key_pem) {
                if !k.self_check() { return Err(String::from("la clave RSA no supera la autocomprobacion firma/verificacion")); }
                SigningKey::Rsa(k)
            }
            else if let Some(k) = x509::parse_ed25519_private_key_pem(key_pem) {
                if !k.self_check() { return Err(String::from("la clave Ed25519 no supera la autocomprobacion firma/verificacion")); }
                SigningKey::Ed25519(k)
            }
            else { return Err(String::from("la clave no es EC P-256, RSA ni Ed25519 valida (SEC1/PKCS#1/PKCS#8)")); };
        // La clave debe corresponder a la hoja: se comprueba contra la publica del certificado.
        if let Some(c) = x509::parse_certificate(&chain[0]) {
            let ok = match (&key, &c.public_key) {
                (SigningKey::P256(k), PublicKey::EcP256(pk)) => k.public_sec1() == pk.sec1_bytes(),
                (SigningKey::Rsa(k), PublicKey::Rsa(pk)) => k.n.to_be_bytes((k.n.bits() + 7) / 8) == pk.n.to_be_bytes((pk.n.bits() + 7) / 8),
                (SigningKey::Ed25519(k), PublicKey::Ed25519(pk)) => k.public_bytes() == pk.bytes(),
                _ => false,
            };
            if !ok { return Err(String::from("la clave privada no corresponde a la clave publica del certificado de cliente")); }
        }
        Ok(Identity { chain_der: chain, key })
    }
    pub fn leaf_cn(&self) -> String { x509::parse_certificate(&self.chain_der[0]).map(|c| c.subject_cn).unwrap_or_default() }
}

/// Mensaje Certificate (contexto + lista de DER con extensiones vacías).
pub(super) fn build_certificate_msg(ctx: &[u8], chain_der: &[Vec<u8>]) -> Vec<u8> {
    let mut cb = Vec::new(); cb.push(ctx.len() as u8); cb.extend_from_slice(ctx);
    let mut list = Vec::new();
    for der in chain_der.iter() { put_u24(&mut list, der.len()); list.extend_from_slice(der); put_u16(&mut list, 0); }
    put_u24(&mut cb, list.len()); cb.extend_from_slice(&list);
    hs_msg(HS_CERTIFICATE, &cb)
}

/// Analiza un mensaje Certificate: (contexto, cadena).
pub(super) fn parse_certificate_msg(mb: &[u8]) -> Result<(Vec<u8>, Vec<Certificate>), String> {
    if mb.is_empty() { return Err(String::from("Certificate vacio")); }
    let ctx_len = mb[0] as usize; let mut p = 1 + ctx_len;
    if mb.len() < p { return Err(String::from("Certificate truncado")); }
    let ctx = mb[1..p].to_vec();
    if mb.len() < p + 3 { return Err(String::from("Certificate truncado")); }
    let list_len = rd_u24(&mb[p..]); p += 3;
    let end = (p + list_len).min(mb.len());
    let mut chain = Vec::new();
    while p + 3 <= end {
        let clen = rd_u24(&mb[p..]); p += 3;
        if p + clen > end { return Err(String::from("entrada de certificado truncada")); }
        let der = &mb[p..p + clen]; p += clen;
        if p + 2 > end { return Err(String::from("extensiones de certificado truncadas")); }
        let elen = rd_u16(&mb[p..]) as usize; p += 2 + elen;
        let c = x509::parse_certificate(der).ok_or_else(|| String::from("[TLS-X509-FAIL] certificado DER no analizable"))?;
        chain.push(c);
    }
    Ok((ctx, chain))
}

/// Verifica un CertificateVerify (`mb` = cuerpo) con la clave de la hoja.
/// Devuelve el nombre del algoritmo.
pub(super) fn verify_cert_verify(leaf: &Certificate, mb: &[u8], th: &[u8; 32], server: bool) -> Result<&'static str, String> {
    if mb.len() < 4 { return Err(String::from("CertificateVerify truncado")); }
    let alg = rd_u16(mb); let slen = rd_u16(&mb[2..]) as usize;
    if mb.len() < 4 + slen { return Err(String::from("firma truncada")); }
    let sig = &mb[4..4 + slen];
    let signed = cert_verify_payload(th, server);
    let (name, ok) = match (&leaf.public_key, alg) {
        (PublicKey::Rsa(k), SIG_RSA_PSS_RSAE_SHA256) => ("rsa_pss_rsae_sha256", k.verify_pss(Hash::Sha256, &signed, sig)),
        (PublicKey::Rsa(k), SIG_RSA_PSS_RSAE_SHA384) => ("rsa_pss_rsae_sha384", k.verify_pss(Hash::Sha384, &signed, sig)),
        (PublicKey::Rsa(k), SIG_RSA_PKCS1_SHA256) => ("rsa_pkcs1_sha256", k.verify_pkcs1(Hash::Sha256, &signed, sig)),
        (PublicKey::EcP256(k), SIG_ECDSA_SECP256R1_SHA256) => ("ecdsa_secp256r1_sha256", k.verify_der(&sha256(&signed), sig)),
        (PublicKey::EcP384(k), SIG_ECDSA_SECP384R1_SHA384) => ("ecdsa_secp384r1_sha384", k.verify_der(&crypto::sha384(&signed), sig)),
        (PublicKey::Ed25519(k), SIG_ED25519) => ("ed25519", k.verify(&signed, sig)),
        (PublicKey::EcP256(_), _) => return Err(alloc::format!("[TLS-SIG-ALG-NO-SOPORTADO] clave P-256 con algoritmo 0x{:04x}", alg)),
        (PublicKey::EcP384(_), _) => return Err(alloc::format!("[TLS-SIG-ALG-NO-SOPORTADO] clave P-384 con algoritmo 0x{:04x}", alg)),
        (PublicKey::Ed25519(_), _) => return Err(alloc::format!("[TLS-SIG-ALG-NO-SOPORTADO] clave Ed25519 con algoritmo 0x{:04x}", alg)),
        (PublicKey::EcOther, _) => return Err(String::from("[TLS-SIG-ALG-NO-SOPORTADO] curva EC distinta de P-256/P-384")),
        _ => return Err(alloc::format!("[TLS-SIG-ALG-NO-SOPORTADO] algoritmo de firma 0x{:04x}", alg)),
    };
    if !ok { return Err(String::from("[TLS-CERT-VERIFY-FAIL] la firma sobre el transcript NO verifica")); }
    Ok(name)
}

pub struct TlsClient {
    rec: Record,
    pub hostname: String,
    pub cipher: &'static str,
    pub server_sig: &'static str,
    pub trust_anchor: String,
    pub leaf_cn: String,
    /// `true` si el servidor aceptó la PSK ofrecida (no hubo Certificate).
    pub resumed: bool,
    /// Último ticket recibido vía NewSessionTicket (si lo hubo).
    pub ticket: Option<SessionTicket>,
    /// `true` si el servidor pidió certificado y enviamos el nuestro (mTLS).
    pub client_authenticated: bool,
    /// Esquema con el que firmamos nuestro CertificateVerify (mTLS), o "".
    pub client_sig: &'static str,
    res_master: [u8; 32],
    transcript_hash_final: [u8; 32],
}

/// `true` si `host` está vacío o es una dirección IPv4 o IPv6 literal (con o sin
/// corchetes): nada de eso puede ir en el SNI (RFC 6066, sección 3).
fn is_ip_literal(host: &str) -> bool {
    let bare = host.trim_start_matches('[').trim_end_matches(']');
    bare.is_empty() || crate::net::parse_ipv4(bare).is_some() || crate::net::parse_ipv6(bare).is_some()
}

/// ClientHello. Si `psk` está presente, se añade `psk_key_exchange_modes` y
/// `pre_shared_key` (última extensión) con un binder calculado sobre el
/// transcript truncado.
fn build_client_hello(hostname: &str, pubkey: &[u8; 32], random: &[u8; 32], session_id: &[u8; 32], psk: Option<&SessionTicket>, now: i64) -> Vec<u8> {
    let mut body = Vec::new();
    put_u16(&mut body, 0x0303);
    body.extend_from_slice(random);
    body.push(32); body.extend_from_slice(session_id);
    put_u16(&mut body, 2); put_u16(&mut body, SUITE_CHACHA20_POLY1305_SHA256);
    body.push(1); body.push(0);
    let mut ext = Vec::new();
    // server_name: solo con un nombre DNS; la RFC 6066 (sección 3) no admite una IP literal.
    if !is_ip_literal(hostname) {
      let mut e = Vec::new(); let h = hostname.as_bytes();
      put_u16(&mut e, (h.len() + 3) as u16); e.push(0); put_u16(&mut e, h.len() as u16); e.extend_from_slice(h);
      put_u16(&mut ext, EXT_SNI); put_u16(&mut ext, e.len() as u16); ext.extend_from_slice(&e); }
    // supported_versions
    { put_u16(&mut ext, EXT_VERSIONS); put_u16(&mut ext, 3); ext.push(2); put_u16(&mut ext, 0x0304); }
    // supported_groups: x25519
    { put_u16(&mut ext, EXT_GROUPS); put_u16(&mut ext, 4); put_u16(&mut ext, 2); put_u16(&mut ext, 0x001d); }
    // signature_algorithms
    { let algs = [SIG_RSA_PSS_RSAE_SHA256, SIG_RSA_PKCS1_SHA256, SIG_RSA_PSS_RSAE_SHA384, SIG_RSA_PKCS1_SHA384,
                  SIG_ECDSA_SECP256R1_SHA256, SIG_ECDSA_SECP384R1_SHA384, SIG_ED25519];
      put_u16(&mut ext, EXT_SIGALGS); put_u16(&mut ext, (algs.len() * 2 + 2) as u16); put_u16(&mut ext, (algs.len() * 2) as u16);
      for a in algs { put_u16(&mut ext, a); } }
    // key_share
    { put_u16(&mut ext, EXT_KEY_SHARE); put_u16(&mut ext, 2 + 4 + 32); put_u16(&mut ext, 4 + 32); put_u16(&mut ext, 0x001d); put_u16(&mut ext, 32); ext.extend_from_slice(pubkey); }
    if let Some(t) = psk {
        // psk_key_exchange_modes: psk_dhe_ke
        { put_u16(&mut ext, EXT_PSK_MODES); put_u16(&mut ext, 2); ext.push(1); ext.push(1); }
        // pre_shared_key (debe ser la última)
        let age_ms = ((now - t.issued_epoch).max(0) as u64 * 1000) as u32;
        let obf = age_ms.wrapping_add(t.age_add);
        let mut e = Vec::new();
        put_u16(&mut e, (2 + t.ticket.len() + 4) as u16); put_u16(&mut e, t.ticket.len() as u16); e.extend_from_slice(&t.ticket); put_u32(&mut e, obf);
        put_u16(&mut e, 33); e.push(32); e.extend_from_slice(&[0u8; 32]); // binder provisional
        put_u16(&mut ext, EXT_PSK); put_u16(&mut ext, e.len() as u16); ext.extend_from_slice(&e);
    }
    put_u16(&mut body, ext.len() as u16); body.extend_from_slice(&ext);
    let mut hs = hs_msg(HS_CLIENT_HELLO, &body);
    if let Some(t) = psk {
        // Binder = HMAC(finished_key(binder_key), H(ClientHello sin binders))
        let (_, bk) = binder_key_from_psk(&t.psk, false);
        let cut = hs.len() - 35; // 2 (len binders) + 1 (len binder) + 32
        let th = sha256(&hs[..cut]);
        let mac = finished_mac(&bk, &th);
        let n = hs.len();
        hs[n - 32..].copy_from_slice(&mac);
    }
    hs
}

struct ServerHello { server_pub: [u8; 32], psk_selected: bool }

fn parse_server_hello(msg: &[u8]) -> Result<ServerHello, String> {
    if msg.len() < 4 || msg[0] != HS_SERVER_HELLO { return Err(String::from("se esperaba ServerHello")); }
    let b = &msg[4..];
    if b.len() < 38 { return Err(String::from("ServerHello truncado")); }
    if b[2..34] == HRR_RANDOM { return Err(String::from("el servidor pidio HelloRetryRequest (grupo no aceptado)")); }
    let sid_len = b[34] as usize;
    let mut p = 35 + sid_len;
    if b.len() < p + 3 { return Err(String::from("ServerHello truncado")); }
    let suite = rd_u16(&b[p..]); p += 2;
    if suite != SUITE_CHACHA20_POLY1305_SHA256 { return Err(alloc::format!("suite no soportada 0x{:04x}", suite)); }
    p += 1; // compression
    if b.len() < p + 2 { return Err(String::from("ServerHello sin extensiones")); }
    let ext_len = rd_u16(&b[p..]) as usize; p += 2;
    let exts = &b[p..(p + ext_len).min(b.len())];
    let mut q = 0; let mut server_pub = None; let mut v13 = false; let mut psk_selected = false;
    while q + 4 <= exts.len() {
        let t = rd_u16(&exts[q..]); let l = rd_u16(&exts[q + 2..]) as usize; q += 4;
        if q + l > exts.len() { break; }
        let d = &exts[q..q + l]; q += l;
        match t {
            EXT_VERSIONS => { if l == 2 && rd_u16(d) == 0x0304 { v13 = true; } }
            EXT_KEY_SHARE => { if l >= 4 && rd_u16(d) == 0x001d && rd_u16(&d[2..]) == 32 && l >= 36 { let mut k = [0u8; 32]; k.copy_from_slice(&d[4..36]); server_pub = Some(k); } }
            EXT_PSK => { if l == 2 && rd_u16(d) == 0 { psk_selected = true; } }
            _ => {}
        }
    }
    if !v13 { return Err(String::from("el servidor no negocio TLS 1.3")); }
    let server_pub = server_pub.ok_or_else(|| String::from("ServerHello sin key_share X25519"))?;
    Ok(ServerHello { server_pub, psk_selected })
}

/// Analiza el cuerpo de NewSessionTicket y deriva la PSK de reanudación.
fn parse_new_session_ticket(mb: &[u8], res_master: &[u8; 32], hostname: &str, now: i64) -> Option<SessionTicket> {
    if mb.len() < 9 { return None; }
    let lifetime = rd_u32(mb); let age_add = rd_u32(&mb[4..]);
    let nlen = mb[8] as usize; let mut p = 9;
    if mb.len() < p + nlen + 2 { return None; }
    let nonce = &mb[p..p + nlen]; p += nlen;
    let tlen = rd_u16(&mb[p..]) as usize; p += 2;
    if mb.len() < p + tlen { return None; }
    let ticket = mb[p..p + tlen].to_vec();
    let psk_v = hkdf_expand_label(res_master, "resumption", nonce, 32);
    let mut psk = [0u8; 32]; psk.copy_from_slice(&psk_v);
    Some(SessionTicket { hostname: String::from(hostname), ticket, psk, age_add, lifetime, issued_epoch: now })
}

impl TlsClient {
    /// Handshake TLS 1.3 completo sobre un socket TCP ya conectado.
    pub fn handshake(fd: i32, hostname: &str, roots: &[Certificate], now: i64, log: &mut dyn FnMut(&str)) -> Result<TlsClient, String> {
        Self::handshake_with(fd, hostname, roots, now, None, log)
    }

    /// Como `handshake`, ofreciendo además la PSK de `ticket` para reanudar.
    pub fn handshake_with(fd: i32, hostname: &str, roots: &[Certificate], now: i64, ticket: Option<&SessionTicket>, log: &mut dyn FnMut(&str)) -> Result<TlsClient, String> {
        Self::handshake_full(fd, hostname, roots, now, ticket, None, log)
    }

    /// Handshake completo con PSK opcional e identidad de cliente opcional (mTLS):
    /// si el servidor envía CertificateRequest se responde con Certificate +
    /// CertificateVerify (ECDSA P-256 real); sin identidad se envía Certificate vacío.
    pub fn handshake_full(fd: i32, hostname: &str, roots: &[Certificate], now: i64, ticket: Option<&SessionTicket>, identity: Option<&Identity>, log: &mut dyn FnMut(&str)) -> Result<TlsClient, String> {
        let ticket = ticket.filter(|t| t.hostname == hostname && (now - t.issued_epoch) >= 0 && ((now - t.issued_epoch) as u64) < t.lifetime as u64);
        // 1. ClientHello
        let mut priv_key = [0u8; 32]; random_bytes(&mut priv_key);
        let pubkey = x25519_base(&priv_key);
        let mut random = [0u8; 32]; random_bytes(&mut random);
        let mut sid = [0u8; 32]; random_bytes(&mut sid);
        let ch = build_client_hello(hostname, &pubkey, &random, &sid, ticket, now);
        write_plain_record(fd, REC_HANDSHAKE, &ch)?;
        let mut transcript: Vec<u8> = ch.clone();
        log(&alloc::format!("[TLS] ClientHello enviado ({} bytes): X25519 + TLS_CHACHA20_POLY1305_SHA256{}", ch.len(),
            if let Some(t) = ticket { alloc::format!(" + pre_shared_key (ticket de {} bytes, psk_dhe_ke)", t.ticket.len()) } else { String::new() }));

        // 2. ServerHello
        let mut hr = HsReader::new();
        let sh = hr.next_plain(fd).map_err(|e| if e.contains("alerta") { alloc::format!("{} tras ClientHello", e) } else { e })?;
        let shello = parse_server_hello(&sh)?;
        transcript.extend_from_slice(&sh);
        let resumed = shello.psk_selected && ticket.is_some();
        if shello.psk_selected && ticket.is_none() { return Err(String::from("el servidor selecciono una PSK que no ofrecimos")); }
        log(if resumed { "[TLS] ServerHello: TLS 1.3 negociado, PSK aceptada (reanudacion) + key_share X25519 del servidor" }
            else { "[TLS] ServerHello: TLS 1.3 negociado, key_share X25519 del servidor recibido" });

        // 3. Secretos de handshake
        let shared = x25519(&priv_key, &shello.server_pub);
        if shared.iter().all(|&b| b == 0) { return Err(String::from("secreto X25519 nulo (punto de orden baja)")); }
        let early = match (resumed, ticket) { (true, Some(t)) => hkdf_extract(&[0u8; 32], &t.psk), _ => hkdf_extract(&[0u8; 32], &[0u8; 32]) };
        let derived = derive_secret(&early, "derived", &sha256(&[]));
        let hs_secret = hkdf_extract(&derived, &shared);
        let th_sh = sha256(&transcript);
        let c_hs = derive_secret(&hs_secret, "c hs traffic", &th_sh);
        let s_hs = derive_secret(&hs_secret, "s hs traffic", &th_sh);
        let mut client = TlsClient {
            rec: Record::new(fd, &c_hs, &s_hs), hostname: String::from(hostname), cipher: "TLS_CHACHA20_POLY1305_SHA256",
            server_sig: if resumed { "psk (reanudacion)" } else { "?" }, trust_anchor: if resumed { String::from("reanudacion PSK") } else { String::new() },
            leaf_cn: String::new(), resumed, ticket: None, client_authenticated: false, client_sig: "", res_master: [0u8; 32], transcript_hash_final: [0u8; 32],
        };
        let mut cert_request_ctx: Option<Vec<u8>> = None;
        let mut cert_request_sigalgs: Option<Vec<u16>> = None;
        log("[TLS] Secreto compartido X25519 calculado; claves de handshake derivadas (HKDF-SHA256)");

        // 4. Mensajes cifrados del servidor hasta Finished
        let mut chain: Vec<Certificate> = Vec::new();
        let mut th_before_cv = [0u8; 32];
        let mut th_before_finished = sha256(&transcript);
        let mut server_finished_ok = false;
        let mut cert_verified = resumed;
        while !server_finished_ok {
            let msg = hr.next_encrypted(&mut client.rec)?;
            let mtype = msg[0]; let mb = &msg[4..];
            match mtype {
                HS_ENCRYPTED_EXT => { transcript.extend_from_slice(&msg); th_before_finished = sha256(&transcript); log("[TLS] EncryptedExtensions recibidas"); }
                HS_CERT_REQUEST => {
                    if resumed { return Err(String::from("CertificateRequest inesperado en una reanudacion PSK")); }
                    transcript.extend_from_slice(&msg);
                    let ctx_len = mb.first().copied().unwrap_or(0) as usize;
                    cert_request_ctx = Some(mb.get(1..1 + ctx_len).unwrap_or(&[]).to_vec());
                    // Extensiones: signature_algorithms (13) del servidor para elegir/validar nuestro esquema
                    {
                        let mut q = 1 + ctx_len;
                        if mb.len() >= q + 2 { let elen = rd_u16(&mb[q..]) as usize; q += 2; let end = (q + elen).min(mb.len());
                            while q + 4 <= end { let et = rd_u16(&mb[q..]); let el = rd_u16(&mb[q + 2..]) as usize; q += 4;
                                if et == 13 && q + 2 <= end { let ll = rd_u16(&mb[q..]) as usize; let mut algs = Vec::new(); let mut r = q + 2; while r + 2 <= (q + 2 + ll).min(end) { algs.push(rd_u16(&mb[r..])); r += 2; } cert_request_sigalgs = Some(algs); }
                                q += el; } }
                    }
                    log(&alloc::format!("[TLS] CertificateRequest recibido (mTLS): el servidor exige certificado de cliente{}", if identity.is_some() { "; se enviara el nuestro" } else { "; NO tenemos identidad" }));
                }
                HS_CERTIFICATE => {
                    if resumed { return Err(String::from("Certificate inesperado en una reanudacion PSK")); }
                    transcript.extend_from_slice(&msg);
                    let (_ctx, ch_) = parse_certificate_msg(mb)?;
                    chain = ch_;
                    if chain.is_empty() { return Err(String::from("el servidor no envio certificados")); }
                    log(&alloc::format!("[TLS] Certificate: {} certificado(s); hoja CN='{}' SAN={:?}", chain.len(), chain[0].subject_cn, chain[0].dns_names));
                    th_before_cv = sha256(&transcript);
                }
                HS_CERT_VERIFY => {
                    if chain.is_empty() { return Err(String::from("CertificateVerify antes de Certificate")); }
                    if mb.len() < 4 { return Err(String::from("CertificateVerify truncado")); }
                    let alg = rd_u16(mb); let slen = rd_u16(&mb[2..]) as usize;
                    if mb.len() < 4 + slen { return Err(String::from("firma truncada")); }
                    let sig = &mb[4..4 + slen];
                    let signed = cert_verify_payload(&th_before_cv, true);
                    let ok = match (&chain[0].public_key, alg) {
                        (PublicKey::Rsa(k), SIG_RSA_PSS_RSAE_SHA256) => { client.server_sig = "rsa_pss_rsae_sha256"; k.verify_pss(Hash::Sha256, &signed, sig) }
                        (PublicKey::Rsa(k), SIG_RSA_PSS_RSAE_SHA384) => { client.server_sig = "rsa_pss_rsae_sha384"; k.verify_pss(Hash::Sha384, &signed, sig) }
                        (PublicKey::Rsa(k), SIG_RSA_PKCS1_SHA256) => { client.server_sig = "rsa_pkcs1_sha256"; k.verify_pkcs1(Hash::Sha256, &signed, sig) }
                        (PublicKey::EcP256(k), SIG_ECDSA_SECP256R1_SHA256) => { client.server_sig = "ecdsa_secp256r1_sha256"; k.verify_der(&sha256(&signed), sig) }
                        (PublicKey::EcP384(k), SIG_ECDSA_SECP384R1_SHA384) => { client.server_sig = "ecdsa_secp384r1_sha384"; k.verify_der(&crypto::sha384(&signed), sig) }
                        (PublicKey::Ed25519(k), SIG_ED25519) => { client.server_sig = "ed25519"; k.verify(&signed, sig) }
                        (PublicKey::EcP256(_), _) => return Err(alloc::format!("[TLS-SIG-ALG-NO-SOPORTADO] clave P-256 con algoritmo 0x{:04x}", alg)),
                        (PublicKey::EcP384(_), _) => return Err(alloc::format!("[TLS-SIG-ALG-NO-SOPORTADO] clave P-384 con algoritmo 0x{:04x}", alg)),
                        (PublicKey::Ed25519(_), _) => return Err(alloc::format!("[TLS-SIG-ALG-NO-SOPORTADO] clave Ed25519 con algoritmo 0x{:04x}", alg)),
                        (PublicKey::EcOther, _) => return Err(String::from("[TLS-SIG-ALG-NO-SOPORTADO] curva EC distinta de P-256/P-384")),
                        _ => return Err(alloc::format!("[TLS-SIG-ALG-NO-SOPORTADO] algoritmo de firma 0x{:04x}", alg)),
                    };
                    if !ok { return Err(String::from("[TLS-CERT-VERIFY-FAIL] la firma del servidor sobre el transcript NO verifica")); }
                    log(&alloc::format!("[TLS] CertificateVerify: firma {} del servidor verificada sobre el transcript", client.server_sig));
                    let anchor = x509::validate_chain(&chain, roots, hostname, now).map_err(|e| alloc::format!("[TLS-X509-FAIL] {}", e))?;
                    client.trust_anchor = anchor.clone();
                    client.leaf_cn = chain[0].subject_cn.clone();
                    cert_verified = true;
                    log(&alloc::format!("[TLS] Cadena X.509 valida: '{}' -> raiz de confianza '{}' (host y vigencia comprobados)", chain[0].subject_cn, anchor));
                    transcript.extend_from_slice(&msg);
                    th_before_finished = sha256(&transcript);
                }
                HS_FINISHED => {
                    if !cert_verified { return Err(String::from("Finished sin certificado verificado")); }
                    let expected = finished_mac(&s_hs, &th_before_finished);
                    if !ct_eq(&expected, mb) { return Err(String::from("[TLS-FINISHED-FAIL] el Finished del servidor no coincide")); }
                    transcript.extend_from_slice(&msg);
                    server_finished_ok = true;
                    log("[TLS] Finished del servidor verificado (HMAC-SHA256 del transcript)");
                }
                _ => return Err(alloc::format!("mensaje de handshake inesperado tipo {}", mtype)),
            }
        }

        // 5. Secretos de aplicación
        let th_finished = sha256(&transcript);
        let derived2 = derive_secret(&hs_secret, "derived", &sha256(&[]));
        let master = hkdf_extract(&derived2, &[0u8; 32]);
        let c_ap = derive_secret(&master, "c ap traffic", &th_finished);
        let s_ap = derive_secret(&master, "s ap traffic", &th_finished);

        // 6. (mTLS) Certificate + CertificateVerify del cliente, aún con claves de handshake
        write_all(fd, &[REC_CCS, 3, 3, 0, 1, 1])?;
        if let Some(ctx) = cert_request_ctx.as_ref() {
            match identity {
                Some(id) => {
                    let cm = build_certificate_msg(ctx, &id.chain_der);
                    client.rec.send_hs(&cm)?; transcript.extend_from_slice(&cm);
                    let th = sha256(&transcript);
                    let (scheme, sig) = id.key.sign_cert_verify(&cert_verify_payload(&th, false));
                    if let Some(algs) = cert_request_sigalgs.as_ref() { if !algs.contains(&scheme) { return Err(alloc::format!("el servidor no admite nuestro esquema de firma de cliente {} en su CertificateRequest", id.key.scheme_name())); } }
                    let mut cvb = Vec::new(); put_u16(&mut cvb, scheme); put_u16(&mut cvb, sig.len() as u16); cvb.extend_from_slice(&sig);
                    let cv = hs_msg(HS_CERT_VERIFY, &cvb);
                    client.rec.send_hs(&cv)?; transcript.extend_from_slice(&cv);
                    client.client_authenticated = true;
                    client.client_sig = id.key.scheme_name();
                    log(&alloc::format!("[TLS] Certificate de cliente ('{}', {} cert) + CertificateVerify {} ({} bytes de firma) enviados", id.leaf_cn(), id.chain_der.len(), id.key.scheme_name(), sig.len()));
                }
                None => {
                    let cm = build_certificate_msg(ctx, &[]);
                    client.rec.send_hs(&cm)?; transcript.extend_from_slice(&cm);
                    log("[TLS] Certificate de cliente VACIO enviado (sin identidad): el servidor decidira");
                }
            }
        }
        // 7. Finished del cliente
        let th_client_finished = sha256(&transcript);
        let verify = finished_mac(&c_hs, &th_client_finished);
        let finished = hs_msg(HS_FINISHED, &verify);
        client.rec.send_hs(&finished)?;
        transcript.extend_from_slice(&finished);
        client.res_master = derive_secret(&master, "res master", &sha256(&transcript));
        client.transcript_hash_final = sha256(&transcript);
        client.rec.set_write(&c_ap);
        client.rec.set_read(&s_ap);
        log(if resumed { "[TLS] Finished del cliente enviado; sesion REANUDADA con PSK, canal de aplicacion activo" }
            else { "[TLS] Finished del cliente enviado; canal de aplicacion activo (claves c/s ap traffic)" });
        Ok(client)
    }

    /// Envía datos de aplicación cifrados.
    pub fn write(&mut self, data: &[u8]) -> Result<(), String> { self.rec.write(data) }

    /// Lee datos de aplicación descifrados; `Ok(vacío)` al cerrar el servidor.
    /// Procesa NewSessionTicket (guarda el ticket) y KeyUpdate por el camino.
    pub fn read(&mut self) -> Result<Vec<u8>, String> {
        loop {
            if !self.rec.pending.is_empty() { return Ok(core::mem::take(&mut self.rec.pending)); }
            match self.rec.next()? {
                RecordEvent::Data(d) => return Ok(d),
                RecordEvent::Closed => return Ok(Vec::new()),
                RecordEvent::Handshake(m) => {
                    if m[0] == HS_NEW_SESSION_TICKET {
                        if let Some(t) = parse_new_session_ticket(&m[4..], &self.res_master, &self.hostname, now_epoch()) { self.ticket = Some(t); }
                    }
                }
            }
        }
    }

    /// Solicita rotación de claves: envía KeyUpdate(update_requested) y rota
    /// la clave de escritura. El par debe responder con su propio KeyUpdate.
    pub fn key_update(&mut self, request_peer: bool) -> Result<(), String> { self.rec.send_key_update(request_peer) }
    pub fn key_updates(&self) -> (u32, u32) { (self.rec.key_updates_tx, self.rec.key_updates_rx) }
    pub fn is_closed(&self) -> bool { self.rec.closed }

    /// Envía close_notify.
    pub fn close(&mut self) { self.rec.close(); }
}

pub(super) fn cert_verify_payload(th: &[u8; 32], server: bool) -> Vec<u8> {
    let mut signed = alloc::vec![0x20u8; 64];
    signed.extend_from_slice(if server { b"TLS 1.3, server CertificateVerify" } else { b"TLS 1.3, client CertificateVerify" }); signed.push(0);
    signed.extend_from_slice(th);
    signed
}

/// Hora actual (epoch) según el núcleo (RTC real).
pub fn now_epoch() -> i64 {
    let mut t: i64 = 0;
    let r = syscall::sys_time(&mut t as *mut i64);
    if t != 0 { t } else { r }
}
