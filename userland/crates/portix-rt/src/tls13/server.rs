//! Servidor TLS 1.3: configuración, ClientHello, tickets cifrados y aceptación de PSK.
//!
//! Separado de `tls13/mod.rs` sin cambios en el código (T-267).

use super::*;

// ───────────────────────── Servidor ─────────────────────────

/// Configuración del servidor: cadena DER (hoja primero), clave P-256 y
/// clave de cifrado de tickets (aleatoria por proceso).
pub struct TlsServerConfig {
    pub chain_der: Vec<Vec<u8>>,
    pub key: SigningKey,
    /// Identidades adicionales (RSA, Ed25519…): se elige por `signature_algorithms` del cliente.
    pub extra: Vec<Identity>,
    ticket_key: [u8; 32],
    /// mTLS: raíces que deben firmar el certificado del cliente (vacío = no se exige).
    pub client_ca: Vec<Certificate>,
}

impl TlsServerConfig {
    pub fn new(chain_der: Vec<Vec<u8>>, key: SigningKey) -> TlsServerConfig {
        let mut tk = [0u8; 32]; random_bytes(&mut tk);
        TlsServerConfig { chain_der, key, extra: Vec::new(), ticket_key: tk, client_ca: Vec::new() }
    }
    /// Añade otra identidad (certificado + clave) seleccionable por el esquema que anuncie el cliente.
    pub fn add_identity(&mut self, id: Identity) { self.extra.push(id); }
    /// Elige la identidad cuyo esquema de firma aparezca en los `signature_algorithms` del cliente
    /// (RFC 8446 §4.4.2.2): la principal tiene prioridad; si el cliente no anuncia ninguno de los
    /// nuestros se usa la principal (y el cliente decidirá con una alerta).
    pub fn select_identity(&self, sigalgs: &[u16]) -> (&Vec<Vec<u8>>, &SigningKey, usize) {
        if sigalgs.contains(&self.key.scheme()) || sigalgs.is_empty() { return (&self.chain_der, &self.key, 0); }
        for (i, id) in self.extra.iter().enumerate() { if sigalgs.contains(&id.key.scheme()) { return (&id.chain_der, &id.key, i + 1); } }
        (&self.chain_der, &self.key, 0)
    }
    /// Exige certificado de cliente firmado por alguna de `roots`.
    pub fn require_client_cert(&mut self, roots: Vec<Certificate>) { self.client_ca = roots; }
    /// Ticket stateless: nonce(12) || AEAD(ticket_key, nonce, aad, PSK(32) || emitido(8)).
    fn seal_ticket(&self, psk: &[u8; 32], issued: i64) -> Vec<u8> {
        let mut nonce = [0u8; 12]; random_bytes(&mut nonce);
        let mut pt = Vec::with_capacity(40); pt.extend_from_slice(psk); pt.extend_from_slice(&issued.to_be_bytes());
        let mut out = nonce.to_vec(); out.extend_from_slice(&aead_seal(&self.ticket_key, &nonce, TICKET_AAD, &pt));
        out
    }
    fn open_ticket(&self, ticket: &[u8], now: i64) -> Option<[u8; 32]> {
        if ticket.len() != 12 + 40 + 16 { return None; }
        let mut nonce = [0u8; 12]; nonce.copy_from_slice(&ticket[..12]);
        let pt = aead_open(&self.ticket_key, &nonce, TICKET_AAD, &ticket[12..])?;
        if pt.len() != 40 { return None; }
        let mut issued = [0u8; 8]; issued.copy_from_slice(&pt[32..40]);
        let issued = i64::from_be_bytes(issued);
        if now < issued || now - issued > TICKET_LIFETIME as i64 { return None; }
        let mut psk = [0u8; 32]; psk.copy_from_slice(&pt[..32]);
        Some(psk)
    }
}

struct ClientHelloInfo {
    session_id: Vec<u8>,
    /// key_share X25519 (32 bytes) y/o secp256r1 (65 bytes SEC1) ofrecidos.
    share_x25519: Option<[u8; 32]>,
    share_p256: Option<Vec<u8>>,
    /// Grupos que el cliente soporta (para HelloRetryRequest).
    groups: Vec<u16>,
    sni: String,
    /// (identidad del ticket, binder, desplazamiento donde empiezan los binders en el mensaje)
    psk: Option<(Vec<u8>, Vec<u8>, usize)>,
    psk_dhe: bool,
    /// signature_algorithms completos del cliente (para elegir identidad de servidor).
    sigalgs: Vec<u16>,
}

fn parse_client_hello(msg: &[u8]) -> Result<ClientHelloInfo, String> {
    if msg.len() < 4 || msg[0] != HS_CLIENT_HELLO { return Err(String::from("se esperaba ClientHello")); }
    let b = &msg[4..];
    if b.len() < 35 { return Err(String::from("ClientHello truncado")); }
    let sid_len = b[34] as usize; let mut p = 35;
    if b.len() < p + sid_len + 2 { return Err(String::from("ClientHello truncado (session_id)")); }
    let session_id = b[p..p + sid_len].to_vec(); p += sid_len;
    let cs_len = rd_u16(&b[p..]) as usize; p += 2;
    if b.len() < p + cs_len { return Err(String::from("ClientHello truncado (suites)")); }
    let mut has_suite = false;
    let mut i = p; while i + 2 <= p + cs_len { if rd_u16(&b[i..]) == SUITE_CHACHA20_POLY1305_SHA256 { has_suite = true; } i += 2; }
    p += cs_len;
    if !has_suite { return Err(String::from("[TLS-SRV] el cliente no ofrece TLS_CHACHA20_POLY1305_SHA256")); }
    if b.len() < p + 1 { return Err(String::from("ClientHello truncado (compresion)")); }
    let comp_len = b[p] as usize; p += 1 + comp_len;
    if b.len() < p + 2 { return Err(String::from("ClientHello sin extensiones")); }
    let ext_len = rd_u16(&b[p..]) as usize; p += 2;
    let exts_start = p;
    let exts = &b[p..(p + ext_len).min(b.len())];
    let mut q = 0; let mut v13 = false; let mut share_x25519 = None; let mut share_p256 = None; let mut groups = Vec::new(); let mut sni = String::new(); let mut psk = None; let mut psk_dhe = false; let mut sigalgs: Vec<u16> = Vec::new();
    while q + 4 <= exts.len() {
        let t = rd_u16(&exts[q..]); let l = rd_u16(&exts[q + 2..]) as usize; let ext_off = q; q += 4;
        if q + l > exts.len() { break; }
        let d = &exts[q..q + l]; q += l;
        match t {
            EXT_VERSIONS => { if l >= 1 { let n = d[0] as usize; let mut j = 1; while j + 2 <= 1 + n && j + 2 <= l { if rd_u16(&d[j..]) == 0x0304 { v13 = true; } j += 2; } } }
            EXT_GROUPS => { if l >= 2 { let n = rd_u16(d) as usize; let mut j = 2; while j + 2 <= 2 + n && j + 2 <= l { groups.push(rd_u16(&d[j..])); j += 2; } } }
            EXT_SIGALGS => { if l >= 2 { let n = rd_u16(d) as usize; let mut j = 2; while j + 2 <= 2 + n && j + 2 <= l { sigalgs.push(rd_u16(&d[j..])); j += 2; } } }
            EXT_SNI => { if l >= 5 { let nl = rd_u16(&d[3..]) as usize; if 5 + nl <= l { sni = String::from_utf8_lossy(&d[5..5 + nl]).into_owned(); } } }
            EXT_KEY_SHARE => {
                if l >= 2 { let n = rd_u16(d) as usize; let mut j = 2;
                    while j + 4 <= 2 + n && j + 4 <= l { let g = rd_u16(&d[j..]); let kl = rd_u16(&d[j + 2..]) as usize; j += 4;
                        if g == GROUP_X25519 && kl == 32 && j + 32 <= l { let mut k = [0u8; 32]; k.copy_from_slice(&d[j..j + 32]); share_x25519 = Some(k); }
                        if g == GROUP_SECP256R1 && kl == 65 && j + 65 <= l { share_p256 = Some(d[j..j + 65].to_vec()); }
                        j += kl; } }
            }
            EXT_PSK_MODES => { if l >= 1 { let n = d[0] as usize; for j in 1..(1 + n).min(l) { if d[j] == 1 { psk_dhe = true; } } } }
            EXT_PSK => {
                if l >= 2 { let il = rd_u16(d) as usize;
                    if 2 + il + 2 <= l && il >= 6 {
                        let tl = rd_u16(&d[2..]) as usize;
                        if 4 + tl + 4 <= 2 + il {
                            let ident = d[4..4 + tl].to_vec();
                            let bl_off = 2 + il; let bl = rd_u16(&d[bl_off..]) as usize;
                            if bl_off + 2 + bl <= l && bl >= 1 {
                                let b0 = d[bl_off + 2] as usize;
                                if bl_off + 3 + b0 <= l {
                                    let binder = d[bl_off + 3..bl_off + 3 + b0].to_vec();
                                    // desplazamiento absoluto en `msg` del campo binders (u16 len)
                                    let abs = 4 + exts_start + ext_off + 4 + bl_off;
                                    psk = Some((ident, binder, abs));
                                } } } } }
            }
            _ => {}
        }
    }
    if !v13 { return Err(String::from("[TLS-SRV] el cliente no ofrece TLS 1.3 (supported_versions)")); }
    if !groups.iter().any(|&g| g == GROUP_X25519 || g == GROUP_SECP256R1) { return Err(String::from("[TLS-SRV] el cliente no ofrece ni X25519 ni secp256r1")); }
    Ok(ClientHelloInfo { session_id, share_x25519, share_p256, groups, sni, psk, psk_dhe, sigalgs })
}

pub struct TlsServer {
    rec: Record,
    pub cipher: &'static str,
    pub sni: String,
    pub resumed: bool,
    pub ticket_issued: bool,
    /// Grupo (EC)DHE negociado: "x25519" o "secp256r1".
    pub group: &'static str,
    /// `true` si hubo HelloRetryRequest.
    pub hrr: bool,
    /// Esquema con el que firmamos nuestro CertificateVerify ("" si reanudación PSK).
    pub server_sig: &'static str,
    /// CN del certificado de cliente verificado (mTLS).
    pub client_cn: Option<String>,
}

/// Clave efímera del servidor para el grupo elegido.
enum ServerShare { X25519([u8; 32]), P256(P256PrivateKey) }
impl ServerShare {
    fn public(&self) -> Vec<u8> { match self { ServerShare::X25519(k) => x25519_base(k).to_vec(), ServerShare::P256(k) => k.public_sec1() } }
    fn group(&self) -> u16 { match self { ServerShare::X25519(_) => GROUP_X25519, ServerShare::P256(_) => GROUP_SECP256R1 } }
}

fn build_server_hello(random: &[u8; 32], session_id: &[u8], group: u16, share: Option<&[u8]>, psk_selected: bool) -> Vec<u8> {
    let mut body = Vec::new();
    put_u16(&mut body, 0x0303); body.extend_from_slice(random);
    body.push(session_id.len() as u8); body.extend_from_slice(session_id);
    put_u16(&mut body, SUITE_CHACHA20_POLY1305_SHA256); body.push(0);
    let mut ext = Vec::new();
    { put_u16(&mut ext, EXT_VERSIONS); put_u16(&mut ext, 2); put_u16(&mut ext, 0x0304); }
    match share {
        Some(pk) => { put_u16(&mut ext, EXT_KEY_SHARE); put_u16(&mut ext, (4 + pk.len()) as u16); put_u16(&mut ext, group); put_u16(&mut ext, pk.len() as u16); ext.extend_from_slice(pk); }
        None => { put_u16(&mut ext, EXT_KEY_SHARE); put_u16(&mut ext, 2); put_u16(&mut ext, group); } // HelloRetryRequest
    }
    if psk_selected { put_u16(&mut ext, EXT_PSK); put_u16(&mut ext, 2); put_u16(&mut ext, 0); }
    put_u16(&mut body, ext.len() as u16); body.extend_from_slice(&ext);
    hs_msg(HS_SERVER_HELLO, &body)
}

impl TlsServer {
    /// Acepta una conexión TLS 1.3 sobre `fd` (socket ya aceptado por TCP).
    pub fn accept(fd: i32, cfg: &TlsServerConfig, now: i64, log: &mut dyn FnMut(&str)) -> Result<TlsServer, String> {
        let mut hr = HsReader::new();
        let mut ch = hr.next_plain(fd)?;
        let mut info = parse_client_hello(&ch)?;
        let mut transcript: Vec<u8> = Vec::new();
        let mut hrr = false;

        // ── Selección de grupo; HelloRetryRequest si no hay key_share utilizable ──
        if info.share_x25519.is_none() && info.share_p256.is_none() {
            let want = if info.groups.contains(&GROUP_X25519) { GROUP_X25519 } else { GROUP_SECP256R1 };
            let mut random = [0u8; 32]; random_bytes(&mut random);
            let hrr_msg = build_server_hello(&HRR_RANDOM, &info.session_id, want, None, false);
            write_plain_record(fd, REC_HANDSHAKE, &hrr_msg)?;
            write_all(fd, &[REC_CCS, 3, 3, 0, 1, 1])?;
            // Transcript: message_hash(CH1) || HRR || CH2 (RFC 8446 §4.4.1)
            let mh = hs_msg(HS_MESSAGE_HASH, &sha256(&ch));
            transcript.extend_from_slice(&mh); transcript.extend_from_slice(&hrr_msg);
            log(&alloc::format!("[TLS-SRV] HelloRetryRequest enviado: el cliente ofrecio key_share de otros grupos; se pide {}", if want == GROUP_X25519 { "x25519" } else { "secp256r1" }));
            ch = hr.next_plain(fd)?;
            info = parse_client_hello(&ch)?;
            let ok = (want == GROUP_X25519 && info.share_x25519.is_some()) || (want == GROUP_SECP256R1 && info.share_p256.is_some());
            if !ok { let _ = write_plain_record(fd, REC_ALERT, &[2, ALERT_ILLEGAL_PARAMETER]); return Err(String::from("[TLS-SRV] el segundo ClientHello no trae el key_share pedido")); }
            hrr = true;
        }
        let share = if info.share_x25519.is_some() { let mut k = [0u8; 32]; random_bytes(&mut k); ServerShare::X25519(k) }
                    else { ServerShare::P256(P256PrivateKey::generate().ok_or_else(|| String::from("[TLS-SRV] no se pudo generar clave efimera P-256"))?) };
        let group_name = if share.group() == GROUP_X25519 { "x25519" } else { "secp256r1" };

        // ¿Reanudación? Validar ticket y binder.
        let mut psk: Option<[u8; 32]> = None;
        if let (Some((ident, binder, boff)), true) = (&info.psk, info.psk_dhe) {
            match cfg.open_ticket(ident, now) {
                Some(k) => {
                    let (_, bk) = binder_key_from_psk(&k, false);
                    let mut pre = transcript.clone(); pre.extend_from_slice(&ch[..*boff]);
                    let th = sha256(&pre);
                    let expected = finished_mac(&bk, &th);
                    if ct_eq(&expected, binder) { psk = Some(k); log("[TLS-SRV] reanudacion PSK aceptada: ticket descifrado y binder verificado"); }
                    else { let _ = write_plain_record(fd, REC_ALERT, &[2, ALERT_ILLEGAL_PARAMETER]); return Err(String::from("[TLS-SRV] binder PSK invalido (illegal_parameter)")); }
                }
                None => log("[TLS-SRV] ticket PSK no valido o caducado: se hace handshake completo"),
            }
        }
        let resumed = psk.is_some();
        if !resumed {
            // RFC 8446 §4.4.2.2: hace falta alguna identidad cuyo esquema anuncie el cliente.
            let any_supported = info.sigalgs.contains(&cfg.key.scheme()) || cfg.extra.iter().any(|id| info.sigalgs.contains(&id.key.scheme()));
            if !any_supported {
                let _ = write_plain_record(fd, REC_ALERT, &[2, ALERT_HANDSHAKE_FAILURE]);
                return Err(alloc::format!("[TLS-SRV] el cliente no acepta ninguno de nuestros esquemas de firma ({} identidad(es): {}{})", cfg.extra.len() + 1, cfg.key.scheme_name(), if cfg.extra.is_empty() { String::new() } else { alloc::format!(" + {} mas", cfg.extra.len()) }));
            }
        }
        transcript.extend_from_slice(&ch);
        log(&alloc::format!("[TLS-SRV] ClientHello ({} bytes) SNI='{}' grupo {}{}{}", ch.len(), info.sni, group_name, if hrr { " (tras HRR)" } else { "" }, if info.psk.is_some() { " + pre_shared_key" } else { "" }));

        // ServerHello
        let mut random = [0u8; 32]; random_bytes(&mut random);
        let pubkey = share.public();
        let sh = build_server_hello(&random, &info.session_id, share.group(), Some(&pubkey), resumed);
        write_plain_record(fd, REC_HANDSHAKE, &sh)?;
        transcript.extend_from_slice(&sh);

        // Secretos de handshake ((EC)DHE real)
        let shared: [u8; 32] = match &share {
            ServerShare::X25519(k) => { let p = info.share_x25519.ok_or_else(|| String::from("sin share"))?; x25519(k, &p) }
            ServerShare::P256(k) => { let p = info.share_p256.as_ref().ok_or_else(|| String::from("sin share"))?; k.ecdh(p).ok_or_else(|| { let _ = write_plain_record(fd, REC_ALERT, &[2, ALERT_ILLEGAL_PARAMETER]); String::from("[TLS-SRV] key_share secp256r1 del cliente no esta en la curva") })? }
        };
        if shared.iter().all(|&b| b == 0) { return Err(String::from("[TLS-SRV] secreto X25519 nulo")); }
        let early = match psk { Some(k) => hkdf_extract(&[0u8; 32], &k), None => hkdf_extract(&[0u8; 32], &[0u8; 32]) };
        let derived = derive_secret(&early, "derived", &sha256(&[]));
        let hs_secret = hkdf_extract(&derived, &shared);
        let th_sh = sha256(&transcript);
        let c_hs = derive_secret(&hs_secret, "c hs traffic", &th_sh);
        let s_hs = derive_secret(&hs_secret, "s hs traffic", &th_sh);
        let mut rec = Record::new(fd, &s_hs, &c_hs);
        write_all(fd, &[REC_CCS, 3, 3, 0, 1, 1])?;

        // EncryptedExtensions
        let ee = hs_msg(HS_ENCRYPTED_EXT, &[0, 0]);
        rec.send_hs(&ee)?; transcript.extend_from_slice(&ee);

        let mtls = !resumed && !cfg.client_ca.is_empty();
        if mtls {
            // CertificateRequest (RFC 8446 §4.3.2): contexto vacío + signature_algorithms
            let algs = [SIG_ECDSA_SECP256R1_SHA256, SIG_ECDSA_SECP384R1_SHA384, SIG_ED25519, SIG_RSA_PSS_RSAE_SHA256, SIG_RSA_PKCS1_SHA256];
            let mut crb = Vec::new(); crb.push(0);
            let mut ext = Vec::new();
            put_u16(&mut ext, EXT_SIGALGS); put_u16(&mut ext, (algs.len() * 2 + 2) as u16); put_u16(&mut ext, (algs.len() * 2) as u16);
            for a in algs { put_u16(&mut ext, a); }
            put_u16(&mut crb, ext.len() as u16); crb.extend_from_slice(&ext);
            let cr = hs_msg(HS_CERT_REQUEST, &crb);
            rec.send_hs(&cr)?; transcript.extend_from_slice(&cr);
            log("[TLS-SRV] CertificateRequest enviado (mTLS)");
        }
        let mut server_sig: &'static str = "";
        if !resumed {
            // Certificate
            let (chain, key, idx) = cfg.select_identity(&info.sigalgs);
            if !cfg.extra.is_empty() {
                let cn = x509::parse_certificate(&chain[0]).map(|c| c.subject_cn).unwrap_or_default();
                log(&alloc::format!("[TLS-SRV] identidad elegida por signature_algorithms del cliente: '{}' ({}, identidad #{} de {})", cn, key.scheme_name(), idx + 1, cfg.extra.len() + 1));
            }
            let cert = build_certificate_msg(&[], chain);
            rec.send_hs(&cert)?; transcript.extend_from_slice(&cert);
            // CertificateVerify con la clave de la identidad (P-256, RSA-PSS o Ed25519)
            let th = sha256(&transcript);
            let payload = cert_verify_payload(&th, true);
            let (scheme, sig) = key.sign_cert_verify(&payload);
            let mut cvb = Vec::new(); put_u16(&mut cvb, scheme); put_u16(&mut cvb, sig.len() as u16); cvb.extend_from_slice(&sig);
            let cv = hs_msg(HS_CERT_VERIFY, &cvb);
            rec.send_hs(&cv)?; transcript.extend_from_slice(&cv);
            server_sig = key.scheme_name();
            log(&alloc::format!("[TLS-SRV] Certificate ({} cert) + CertificateVerify {} ({} bytes de firma) enviados", chain.len(), key.scheme_name(), sig.len()));
        }
        // Finished del servidor
        let th = sha256(&transcript);
        let finished = hs_msg(HS_FINISHED, &finished_mac(&s_hs, &th));
        rec.send_hs(&finished)?; transcript.extend_from_slice(&finished);

        // Secretos de aplicación
        let th_finished = sha256(&transcript);
        let derived2 = derive_secret(&hs_secret, "derived", &sha256(&[]));
        let master = hkdf_extract(&derived2, &[0u8; 32]);
        let c_ap = derive_secret(&master, "c ap traffic", &th_finished);
        let s_ap = derive_secret(&master, "s ap traffic", &th_finished);
        rec.set_write(&s_ap);

        // (mTLS) Certificate + CertificateVerify del cliente
        let mut client_cn: Option<String> = None;
        if mtls {
            let cm = hr.next_encrypted(&mut rec)?;
            if cm[0] != HS_CERTIFICATE { let _ = rec.send(REC_ALERT, &[2, ALERT_CERT_REQUIRED]); return Err(alloc::format!("[TLS-SRV] se esperaba Certificate del cliente, llego tipo {}", cm[0])); }
            transcript.extend_from_slice(&cm);
            let (_ctx, chain) = parse_certificate_msg(&cm[4..])?;
            if chain.is_empty() {
                let _ = rec.send(REC_ALERT, &[2, ALERT_CERT_REQUIRED]);
                return Err(String::from("[TLS-SRV-MTLS-RECHAZADO] el cliente no presento certificado (alerta certificate_required)"));
            }
            let th_cert = sha256(&transcript);
            let cv = hr.next_encrypted(&mut rec)?;
            if cv[0] != HS_CERT_VERIFY { let _ = rec.send(REC_ALERT, &[2, ALERT_BAD_CERT]); return Err(String::from("[TLS-SRV] falta CertificateVerify del cliente")); }
            let alg = match verify_cert_verify(&chain[0], &cv[4..], &th_cert, false) { Ok(a) => a, Err(e) => { let _ = rec.send(REC_ALERT, &[2, ALERT_BAD_CERT]); return Err(alloc::format!("[TLS-SRV-MTLS-RECHAZADO] {}", e)); } };
            transcript.extend_from_slice(&cv);
            let anchor = match x509::validate_chain_opt(&chain, &cfg.client_ca, None, now) { Ok(a) => a, Err(e) => { let _ = rec.send(REC_ALERT, &[2, ALERT_BAD_CERT]); return Err(alloc::format!("[TLS-SRV-MTLS-RECHAZADO] cadena del cliente: {}", e)); } };
            log(&alloc::format!("[TLS-SRV] cliente autenticado (mTLS): CN='{}' firma {} verificada, cadena -> raiz '{}'", chain[0].subject_cn, alg, anchor));
            client_cn = Some(chain[0].subject_cn.clone());
        }
        // Finished del cliente (con claves de handshake del cliente)
        let th_client_finished = sha256(&transcript);
        let cfin = hr.next_encrypted(&mut rec)?;
        if cfin[0] != HS_FINISHED { return Err(alloc::format!("[TLS-SRV] se esperaba Finished del cliente, llego tipo {}", cfin[0])); }
        let expected = finished_mac(&c_hs, &th_client_finished);
        if !ct_eq(&expected, &cfin[4..]) { let _ = rec.send(REC_ALERT, &[2, 51]); return Err(String::from("[TLS-SRV] Finished del cliente invalido (decrypt_error)")); }
        transcript.extend_from_slice(&cfin);
        rec.set_read(&c_ap);
        log(if resumed { "[TLS-SRV] Finished del cliente verificado; sesion reanudada activa" } else { "[TLS-SRV] Finished del cliente verificado; canal de aplicacion activo" });

        // NewSessionTicket (stateless)
        let res_master = derive_secret(&master, "res master", &sha256(&transcript));
        let nonce = [0u8];
        let psk_v = hkdf_expand_label(&res_master, "resumption", &nonce, 32);
        let mut new_psk = [0u8; 32]; new_psk.copy_from_slice(&psk_v);
        let ticket = cfg.seal_ticket(&new_psk, now);
        let mut age_add = [0u8; 4]; random_bytes(&mut age_add);
        let mut nb = Vec::new(); put_u32(&mut nb, TICKET_LIFETIME); nb.extend_from_slice(&age_add); nb.push(1); nb.push(0);
        put_u16(&mut nb, ticket.len() as u16); nb.extend_from_slice(&ticket); put_u16(&mut nb, 0);
        let nst = hs_msg(HS_NEW_SESSION_TICKET, &nb);
        let ticket_issued = rec.send_hs(&nst).is_ok();
        if ticket_issued { log(&alloc::format!("[TLS-SRV] NewSessionTicket emitido ({} bytes, {} s)", ticket.len(), TICKET_LIFETIME)); }

        Ok(TlsServer { rec, cipher: "TLS_CHACHA20_POLY1305_SHA256", sni: info.sni, resumed, ticket_issued, group: group_name, hrr, client_cn, server_sig })
    }

    pub fn write(&mut self, data: &[u8]) -> Result<(), String> { self.rec.write(data) }
    /// Lee datos de aplicación; `Ok(vacío)` al cierre. KeyUpdate se procesa internamente.
    pub fn read(&mut self) -> Result<Vec<u8>, String> {
        loop {
            match self.rec.next()? {
                RecordEvent::Data(d) => return Ok(d),
                RecordEvent::Closed => return Ok(Vec::new()),
                RecordEvent::Handshake(_) => {}
            }
        }
    }
    pub fn key_update(&mut self, request_peer: bool) -> Result<(), String> { self.rec.send_key_update(request_peer) }
    pub fn key_updates(&self) -> (u32, u32) { (self.rec.key_updates_tx, self.rec.key_updates_rx) }
    pub fn is_closed(&self) -> bool { self.rec.closed }
    pub fn close(&mut self) { self.rec.close(); }
}
