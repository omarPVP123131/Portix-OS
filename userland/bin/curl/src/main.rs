#![no_std]
#![no_main]

extern crate alloc;

use alloc::string::String;
use alloc::vec::Vec;
use portix_rt::{println, print, UdpSocket};

fn parse_ipv4(s: &str) -> Option<[u8; 4]> {
    let mut octets = [0u8; 4];
    let mut count = 0;
    for part in s.split('.') {
        if count >= 4 { return None; }
        let mut val: u16 = 0;
        if part.is_empty() { return None; }
        for &b in part.as_bytes() {
            if !b.is_ascii_digit() { return None; }
            val = val.checked_mul(10)?.checked_add((b - b'0') as u16)?;
        }
        if val > 255 { return None; }
        octets[count] = val as u8;
        count += 1;
    }
    if count == 4 { Some(octets) } else { None }
}

/// [T-253] Identificador DNS al azar del CSPRNG (getrandom del núcleo); sin
/// azar no hay consulta. Antes era el fijo 0x1337 para todas.
fn dns_id() -> Option<[u8; 2]> {
    let mut id = [0u8; 2];
    if portix_rt::process::getrandom(&mut id, 0).ok() != Some(2) { return None; }
    Some(id)
}

/// [T-253] Socket para la consulta DNS con puerto de origen efímero al azar
/// del CSPRNG (el `bind(…, 0)` del núcleo asigna secuencial desde 49152,
/// predecible). Reintenta si el puerto elegido ya está ocupado.
fn bind_dns_socket() -> Option<UdpSocket> {
    for _ in 0..8 {
        let mut b = [0u8; 2];
        if portix_rt::process::getrandom(&mut b, 0).ok() != Some(2) { return None; }
        let port = 49152 + (u16::from_be_bytes(b) % 16384);
        if let Ok(s) = UdpSocket::bind([0, 0, 0, 0], port) { return Some(s); }
    }
    None
}

/// Consulta DNS (RFC 1035) de tipo `qtype` (1 = A, 28 = AAAA) para `host`.
fn build_dns_query(host: &str, qtype: u16, id: [u8; 2]) -> Vec<u8> {
    let mut query = Vec::with_capacity(64);
    query.push(id[0]); query.push(id[1]); // [T-253] ID al azar de esta consulta
    query.push(0x01); query.push(0x00); // Standard query, RD=1
    query.push(0x00); query.push(0x01); // QDCOUNT = 1
    query.extend_from_slice(&[0, 0, 0, 0, 0, 0]);
    for part in host.split('.') {
        if !part.is_empty() {
            let len = part.len().min(63) as u8;
            query.push(len);
            for &b in part.as_bytes() { query.push(b); }
        }
    }
    query.push(0x00);
    query.extend_from_slice(&qtype.to_be_bytes());
    query.push(0x00); query.push(0x01); // Class IN
    query
}

/// Extrae el primer RDATA de tipo `qtype` y longitud `rdlen` de una respuesta DNS real.
fn parse_dns_answer(rx: &[u8], qtype: u16, expected_rdlen: usize, id: [u8; 2], host: &str) -> Option<Vec<u8>> {
    let n = rx.len();
    // [T-253] Se acepta solo la respuesta a ESTA consulta: mismo id al
    // azar, bit QR, RCODE 0 y la misma pregunta (nombre, tipo y clase IN).
    // El origen (servidor y puerto) lo comprueba quien llama.
    if n < 12 || rx[0] != id[0] || rx[1] != id[1] { return None; }
    if rx[2] & 0x80 == 0 { return None; } // QR
    if (rx[3] & 0x0F) != 0 { return None; } // RCODE != 0 (NXDOMAIN, SERVFAIL...)
    let qd = ((rx[4] as usize) << 8) | rx[5] as usize;
    let an = ((rx[6] as usize) << 8) | rx[7] as usize;
    if qd < 1 { return None; }
    let mut off = 12usize;
    {
        let mut labels = host.split('.').filter(|p| !p.is_empty());
        loop {
            if off >= n { return None; }
            let len = rx[off] as usize;
            if len == 0 { off += 1; break; }
            if len & 0xC0 != 0 { return None; } // sin compresión en la pregunta
            off += 1;
            if off + len > n { return None; }
            let want = labels.next()?;
            if want.len() != len { return None; }
            for i in 0..len {
                if rx[off + i].to_ascii_lowercase() != want.as_bytes()[i].to_ascii_lowercase() { return None; }
            }
            off += len;
        }
        if labels.next().is_some() { return None; }
    }
    if off + 4 > n { return None; }
    let qt = ((rx[off] as usize) << 8) | rx[off + 1] as usize;
    let qc = ((rx[off + 2] as usize) << 8) | rx[off + 3] as usize;
    if qt != qtype as usize || qc != 1 { return None; }
    off += 4;
    for _ in 1..qd {
        while off < n && rx[off] != 0 {
            if rx[off] & 0xC0 == 0xC0 { off += 1; break; }
            off += 1 + rx[off] as usize;
        }
        off += 1 + 4;
    }
    for _ in 0..an {
        if off >= n { break; }
        if rx[off] & 0xC0 == 0xC0 { off += 2; } else {
            while off < n && rx[off] != 0 { off += 1 + rx[off] as usize; }
            off += 1;
        }
        if off + 10 > n { break; }
        let rtype = ((rx[off] as u16) << 8) | rx[off + 1] as u16;
        let rdlen = ((rx[off + 8] as usize) << 8) | rx[off + 9] as usize;
        off += 10;
        if rtype == qtype && rdlen == expected_rdlen && off + rdlen <= n {
            return Some(rx[off..off + rdlen].to_vec());
        }
        off += rdlen;
    }
    None
}

fn resolve_dns(sock: &UdpSocket, host: &str, dns_server: [u8; 4]) -> Option<[u8; 4]> {
    let id = dns_id()?;
    let query = build_dns_query(host, 1, id);
    if let Err(e) = sock.send_to(&query, dns_server, 53) {
        // [2.1.1] Decir la causa real: sin tarjeta no es «sin respuesta DNS».
        println!("[CURL-NO-NETWORK] {}", portix_rt::net::explain_net_error(e));
        return None;
    }
    // [FRENTE B] Respuesta DNS REAL: se espera (recvfrom bloqueante, 5 s) y se
    // extrae el primer registro A; si no hay, None.
    let mut rx = [0u8; 512];
    let (n, ip, port) = match sock.recv_from(&mut rx) { Ok(v) => v, Err(_) => return None };
    if ip != dns_server || port != 53 { return None; } // [T-253] el servidor preguntado
    let r = parse_dns_answer(&rx[..n], 1, 4, id, host)?;
    Some([r[0], r[1], r[2], r[3]])
}

/// [IPv6] Registro AAAA pedido por UDP/IPv6 al resolutor `dns6` (p. ej. fec0::3).
fn resolve_dns_aaaa(sock: &UdpSocket, host: &str, dns6: [u8; 16]) -> Option<[u8; 16]> {
    let id = dns_id()?;
    let query = build_dns_query(host, 28, id);
    if sock.send_to6(&query, dns6, 53).is_err() { return None; }
    let mut rx = [0u8; 512];
    let (n, src6, src_port) = match sock.recv_from6(&mut rx) {
        Ok(v) => v,
        Err(e) => { println!("[CURL] recvfrom UDP/IPv6 fallo (err={}): {}", e, if e == -113 { "destino inalcanzable (ICMPv6)" } else if e == -111 { "puerto inalcanzable (ICMPv6)" } else { "sin respuesta" }); return None; }
    };
    println!("[CURL] respuesta DNS de [{}] ({} bytes por UDP/IPv6)", portix_rt::net::fmt_ipv6(&src6), n);
    if src6 != dns6 || src_port != 53 { return None; } // [T-253] el servidor preguntado
    let r = parse_dns_answer(&rx[..n], 28, 16, id, host)?;
    let mut a = [0u8; 16]; a.copy_from_slice(&r); Some(a)
}

/// ¿Cabeceras recibidas y cuerpo completo segun Content-Length?
fn response_complete(r: &[u8]) -> bool {
    let sep = match r.windows(4).position(|w| w == b"\r\n\r\n") { Some(p) => p, None => return false };
    let cab = core::str::from_utf8(&r[..sep]).unwrap_or("");
    let cl = cab.lines().find_map(|l| { let (k, v) = l.split_once(':')?; if k.eq_ignore_ascii_case("content-length") { v.trim().parse::<usize>().ok() } else { None } });
    match cl { Some(n) => r.len() >= sep + 4 + n, None => false }
}

/// `--udp-local-echo=PUERTO`: un datagrama a 127.0.0.1:PUERTO y otro a [::1]:PUERTO desde el
/// mismo socket ligado a PUERTO; ambos deben volver por el bucle local del nucleo con su origen real.
fn udp_eco_local(port: u16) -> i32 {
    use portix_rt::net::UdpSocket;
    let s = match UdpSocket::bind([0, 0, 0, 0], port) { Ok(s) => s, Err(e) => { println!("[CURL-UDP-FAIL] bind: {}", e); return 1; } };
    let mut buf = [0u8; 64];
    if let Err(e) = s.send_to(b"PORTIX-UDP-LOOP-V4", [127, 0, 0, 1], port) { println!("[CURL-UDP-FAIL] sendto 127.0.0.1: {}", e); return 1; }
    match s.recv_from(&mut buf) {
        Ok((n, ip, p)) => println!("[CURL-UDP-LOOP] recibido '{}' de {}.{}.{}.{}:{}", core::str::from_utf8(&buf[..n]).unwrap_or("?"), ip[0], ip[1], ip[2], ip[3], p),
        Err(e) => { println!("[CURL-UDP-FAIL] recvfrom v4: {}", e); return 1; }
    }
    let mut v6 = [0u8; 16]; v6[15] = 1;
    if let Err(e) = s.send_to6(b"PORTIX-UDP-LOOP-V6", v6, port) { println!("[CURL-UDP-FAIL] sendto ::1: {}", e); return 1; }
    match s.recv_from6(&mut buf) {
        Ok((n, ip, p)) => println!("[CURL-UDP-LOOP] recibido '{}' de [{}]:{}", core::str::from_utf8(&buf[..n]).unwrap_or("?"), portix_rt::net::fmt_ipv6(&ip), p),
        Err(e) => { println!("[CURL-UDP-FAIL] recvfrom v6: {}", e); return 1; }
    }
    0
}

static HTTPD_CHILD: core::sync::atomic::AtomicI64 = core::sync::atomic::AtomicI64::new(0);

#[no_mangle]
pub extern "C" fn main(argc: i32, argv: *const *const u8, envp: *const *const u8) -> i32 {
    let rc = curl_main(argc, argv, envp);
    let pid = HTTPD_CHILD.load(core::sync::atomic::Ordering::Relaxed);
    if pid > 0 {
        let mut status: i32 = 0;
        let w = portix_rt::syscall::sys_waitpid(pid as i32, &mut status as *mut i32, 0);
        println!("[CURL] servidor local (PID {}) terminado: waitpid={} estado={}", pid, w, status);
    }
    rc
}

fn curl_main(argc: i32, argv: *const *const u8, _envp: *const *const u8) -> i32 {
    let mut raw_url = "http://10.0.2.2/";
    let mut out_file: Option<String> = None;
    // [TLS-RESUMED] `--resume`: tras la descarga, segunda conexion con el
    // ticket PSK recibido. `--tls-echo`: prueba de KeyUpdate contra un servidor
    // TLS 1.3 de eco (sin HTTP).
    let mut resume = false;
    let mut tls_eco = false;
    // mTLS: `--client-cert` presenta /etc/ssl/certs/client.crt + /etc/ssl/private/client.key
    let mut client_cert = false;
    let mut local_server_ident: &str = "p256";
    // `--client-cert=rsa|ed25519` elige otra identidad (/etc/ssl/certs/client-rsa.crt, client-ed25519.crt)
    let mut cert_kind: &str = "p256";
    // `--pause-ms N`: tras conectar, espera N ms antes de enviar (permite al
    // banco de pruebas retener la red y observar la retransmision TCP real).
    let mut pause_ms: u64 = 0;
    // `-6`: resolver por AAAA (UDP/IPv6 a fec0::3) y conectar por TCP/IPv6
    let mut v6_only = false;
    // `--with-local-server=PUERTO`: lanza (fork+execve) `/bin/httpd --https PUERTO 1 20`
    // como hijo y, tras 1,5 s, hace la peticion de la URL contra el; al final waitpid.
    let mut local_server: u16 = 0;
    let mut slow_reader = false;

    let mut i = 1;
    while i < argc as usize {
        if !argv.is_null() {
            unsafe {
                let arg_ptr = *argv.add(i);
                if !arg_ptr.is_null() {
                    let mut len = 0;
                    while *arg_ptr.add(len) != 0 { len += 1; }
                    if let Ok(s) = core::str::from_utf8(core::slice::from_raw_parts(arg_ptr, len)) {
                        let trimmed = s.trim();
                        if trimmed == "-o" || trimmed == "--output" {
                            i += 1;
                            if i < argc as usize {
                                let o_ptr = *argv.add(i);
                                if !o_ptr.is_null() {
                                    let mut olen = 0;
                                    while *o_ptr.add(olen) != 0 { olen += 1; }
                                    if let Ok(os) = core::str::from_utf8(core::slice::from_raw_parts(o_ptr, olen)) {
                                        out_file = Some(String::from(os.trim()));
                                    }
                                }
                            }
                        } else if trimmed == "--resume" { resume = true;
                        } else if trimmed == "--tls-echo" { tls_eco = true;
                        } else if trimmed == "--client-cert" { client_cert = true;
                        } else if let Some(t) = trimmed.strip_prefix("--client-cert=") { client_cert = true; cert_kind = if t == "rsa" { "rsa" } else if t == "ed25519" { "ed25519" } else { "p256" };
                        } else if trimmed == "-6" { v6_only = true;
                        } else if let Some(v) = trimmed.strip_prefix("--with-local-server=") {
                            // PUERTO[:p256|rsa|ed25519] — identidad TLS del servidor local
                            let (pv, iv) = match v.find(':') { Some(i) => (&v[..i], &v[i + 1..]), None => (v, "p256") };
                            local_server = pv.parse().unwrap_or(0); local_server_ident = if iv == "rsa" { "rsa" } else if iv == "ed25519" { "ed25519" } else { "p256" };
                        } else if trimmed == "--slow-reader" { slow_reader = true;
                        } else if let Some(v) = trimmed.strip_prefix("--udp-local-echo=") { return udp_eco_local(v.parse().unwrap_or(0));
                        } else if let Some(v) = trimmed.strip_prefix("--pause-ms=") { pause_ms = v.parse().unwrap_or(0);
                        } else if !trimmed.starts_with('-') {
                            raw_url = trimmed;
                        }
                    }
                }
            }
        }
        i += 1;
    }

    let is_https = raw_url.starts_with("https://") || tls_eco;
    let default_port = if is_https { 443 } else { 80 };

    // Strip http:// or https://
    let without_scheme = if let Some(stripped) = raw_url.strip_prefix("http://") {
        stripped
    } else if let Some(stripped) = raw_url.strip_prefix("https://") {
        stripped
    } else {
        raw_url
    };

    let (host_port, path) = if let Some(idx) = without_scheme.find('/') {
        (&without_scheme[..idx], &without_scheme[idx..])
    } else {
        (without_scheme, "/")
    };

    // [IPv6] literal entre corchetes: http://[fec0::2]:8000/ (RFC 3986 §3.2.2)
    let (host, port) = if host_port.starts_with('[') {
        match host_port.find(']') {
            Some(end) => {
                let h = &host_port[1..end];
                let rest = &host_port[end + 1..];
                let p = rest.strip_prefix(':').and_then(|x| x.parse::<u16>().ok()).unwrap_or(default_port);
                (h, p)
            }
            None => { println!("curl: URL IPv6 mal formada (falta ']')"); return 1; }
        }
    } else if let Some(colon) = host_port.find(':') {
        let h = &host_port[..colon];
        let p = host_port[colon + 1..].parse::<u16>().unwrap_or(default_port);
        (h, p)
    } else {
        (host_port, default_port)
    };

    if local_server != 0 {
        use portix_rt::syscall::{sys_fork, sys_execve, sys_exit};
        let port_arg = alloc::format!("{}\0", local_server);
        let ident = alloc::format!("{}\0", local_server_ident);
        let pid = sys_fork();
        if pid == 0 {
            let argv: [*const u8; 8] = [b"/bin/httpd\0".as_ptr(), b"--https\0".as_ptr(), port_arg.as_ptr(), b"1\0".as_ptr(), b"20\0".as_ptr(), b"-\0".as_ptr(), ident.as_ptr(), core::ptr::null()];
            let envp: [*const u8; 1] = [core::ptr::null()];
            sys_execve(b"/bin/httpd\0".as_ptr(), argv.as_ptr() as *const u8, envp.as_ptr() as *const u8);
            sys_exit(127);
        }
        HTTPD_CHILD.store(pid, core::sync::atomic::Ordering::Relaxed);
        println!("[CURL] servidor local lanzado: /bin/httpd --https {} 1 20 - {} (PID {}); esperando 1500 ms", local_server, local_server_ident, pid);
        let ts = portix_rt::syscall::Timespec { tv_sec: 1, tv_nsec: 500_000_000 };
        let _ = portix_rt::syscall::sys_nanosleep(&ts as *const _, core::ptr::null_mut());
    }
    println!("[CURL] Iniciando cliente HTTP/HTTPS de Ring 3 en Rust...");
    if host.contains(':') { println!("[CURL] Destino: [{}]:{} (ruta '{}')", host, port, path); } else { println!("[CURL] Destino: {}:{} (ruta '{}')", host, port, path); }

    // [T-253] Puerto de origen efímero al azar para la consulta DNS.
    let sock = match bind_dns_socket() {
        Some(s) => s,
        None => {
            println!("curl: fallo al crear socket DNS (sin puerto efimero libre o sin azar)");
            return 1;
        }
    };

    let mut dest_ip6 = portix_rt::net::parse_ipv6(host);
    if v6_only && dest_ip6.is_none() && parse_ipv4(host).is_none() {
        println!("[CURL] Resolviendo AAAA para host '{}' via UDP/IPv6 [fec0::3]:53...", host);
        let dns6 = portix_rt::net::parse_ipv6("fec0::3").unwrap_or([0; 16]);
        match resolve_dns_aaaa(&sock, host, dns6) {
            Some(a) => { println!("[CURL] DNS: '{}' -> [{}] (registro AAAA recibido)", host, portix_rt::net::fmt_ipv6(&a)); dest_ip6 = Some(a); }
            None => { println!("[CURL-DNS-FAIL] sin registro AAAA para '{}'", host); return 1; }
        }
    }
    let dest_ip = if let Some(ip) = parse_ipv4(host) {
        ip
    } else if dest_ip6.is_some() {
        [0, 0, 0, 0]
    } else {
        let dns = portix_rt::net::dns_server();
        println!("[CURL] Resolviendo DNS para host '{}' via UDP {}.{}.{}.{}:53...", host, dns[0], dns[1], dns[2], dns[3]);
        match resolve_dns(&sock, host, dns) {
            Some(ip) => { println!("[CURL] DNS: '{}' -> {}.{}.{}.{} (registro A recibido)", host, ip[0], ip[1], ip[2], ip[3]); ip }
            None => { println!("[CURL-DNS-FAIL] sin respuesta A para '{}' (servidor {}.{}.{}.{}, de /etc/resolv.conf)", host, dns[0], dns[1], dns[2], dns[3]); return 1; }
        }
    };

    let mut req = String::from("GET ");
    req.push_str(path);
    req.push_str(" HTTP/1.1\r\nHost: ");
    req.push_str(host);
    req.push_str("\r\nUser-Agent: Portix-cURL/1.0 (x86_64; Rust)\r\nConnection: close\r\n\r\n");

    // ─────────────────────────────────────────────────────────────────────
    //  [FRENTE B] HTTP/1.1 REAL sobre TCP del kernel: connect (handshake
    //  esperado), GET, lectura hasta FIN, cabeceras parseadas y cuerpo
    //  guardado tal cual llego por la red. Se elimino la "descarga" que leia
    //  /var/pkg/repo/<archivo> tras mandar un datagrama UDP.
    // ─────────────────────────────────────────────────────────────────────
    drop(sock);
    let (fd, rc) = if let Some(ip6) = dest_ip6 {
        // [IPv6 REAL] socket AF_INET6 + sockaddr_in6: TCP sobre IPv6 del kernel
        println!("[CURL] Conectando por TCP/IPv6 a [{}]:{}...", portix_rt::net::fmt_ipv6(&ip6), port);
        let fd = portix_rt::syscall::sys_socket(portix_rt::net::AF_INET6, portix_rt::net::SOCK_STREAM, 0) as i32;
        if fd < 0 { println!("curl: fallo al crear socket TCP IPv6 (err={})", fd); return 1; }
        let addr = portix_rt::net::SockAddrIn6::new(ip6, port);
        (fd, portix_rt::syscall::sys_connect(fd, &addr as *const _ as *const u8, core::mem::size_of::<portix_rt::net::SockAddrIn6>() as u32))
    } else {
        println!("[CURL] Conectando por TCP a {}.{}.{}.{}:{}...", dest_ip[0], dest_ip[1], dest_ip[2], dest_ip[3], port);
        let fd = portix_rt::syscall::sys_socket(portix_rt::net::AF_INET, portix_rt::net::SOCK_STREAM, 0) as i32;
        if fd < 0 { println!("curl: fallo al crear socket TCP (err={})", fd); return 1; }
        let addr = portix_rt::net::SockAddrIn::new(dest_ip, port);
        (fd, portix_rt::syscall::sys_connect(fd, &addr as *const _ as *const u8, core::mem::size_of::<portix_rt::net::SockAddrIn>() as u32))
    };
    if rc < 0 {
        // [2.1.1] La causa según el errno (antes, siempre «sin SYN-ACK»).
        let cause = if rc == -110 || rc == -1 { "sin SYN-ACK del servidor" } else { portix_rt::net::explain_net_error(rc as i64) };
        println!("[CURL-FAIL] connect() fallo (err={}): {}", rc, cause);
        portix_rt::syscall::sys_close(fd);
        return 1;
    }
    println!("[CURL] Conexion TCP establecida (handshake completado)");
    if pause_ms > 0 {
        println!("[CURL-PAUSE] esperando {} ms antes de enviar la peticion", pause_ms);
        let ts = portix_rt::syscall::Timespec { tv_sec: (pause_ms / 1000) as i64, tv_nsec: ((pause_ms % 1000) * 1_000_000) as i64 };
        let _ = portix_rt::syscall::sys_nanosleep(&ts as *const _, core::ptr::null_mut());
    }

    let mut response: alloc::vec::Vec<u8> = alloc::vec::Vec::new();
    let mut reads = 0u32;
    if tls_eco {
        return keyupdate_test(fd, host);
    }
    if is_https {
        // [FRENTE B-2] TLS 1.3 REAL (portix_rt::tls13): X25519, HKDF-SHA256,
        // ChaCha20-Poly1305, CertificateVerify RSA y cadena X.509 validada
        // contra /etc/ssl/certs con el reloj real. Si algo no verifica, se
        // aborta con el motivo; no hay "canal cifrado" fingido.
        let roots = portix_rt::tls13::x509::load_system_roots();
        let now = portix_rt::tls13::now_epoch();
        println!("[CURL] Iniciando TLS 1.3 con '{}' ({} raices de confianza, epoch={})", host, roots.len(), now);
        let mut log = |m: &str| println!("{}", m);
        let identity = if client_cert {
            let (cp, kp) = match cert_kind { "rsa" => ("/etc/ssl/certs/client-rsa.crt", "/etc/ssl/private/client-rsa.key"), "ed25519" => ("/etc/ssl/certs/client-ed25519.crt", "/etc/ssl/private/client-ed25519.key"), _ => ("/etc/ssl/certs/client.crt", "/etc/ssl/private/client.key") };
            let c = portix_rt::fs::read_to_string(cp).unwrap_or_default();
            let k = portix_rt::fs::read_to_string(kp).unwrap_or_default();
            match portix_rt::tls13::Identity::from_pem(&c, &k) {
                Ok(id) => { println!("[CURL] Identidad de cliente cargada: CN='{}' ({} cert, {}; autocomprobacion firma/verificacion y correspondencia con el certificado OK)", id.leaf_cn(), id.chain_der.len(), id.key.describe()); Some(id) }
                Err(e) => { println!("[CURL-TLS-FAIL] certificado de cliente: {}", e); portix_rt::syscall::sys_close(fd); return 1; }
            }
        } else { None };
        let mut tls = match portix_rt::tls13::TlsClient::handshake_full(fd, host, &roots, now, None, identity.as_ref(), &mut log) {
            Ok(t) => t,
            Err(e) => { println!("[CURL-TLS-FAIL] {}", e); portix_rt::syscall::sys_close(fd); return 1; }
        };
        println!("[CURL-TLS-OK] canal TLS 1.3 verificado: {} / {} / raiz '{}'{}", tls.cipher, tls.server_sig, tls.trust_anchor,
            if tls.client_authenticated { alloc::format!(" / cliente autenticado (mTLS, {})", tls.client_sig) } else { String::new() });
        if let Err(e) = tls.write(req.as_bytes()) { println!("[CURL-TLS-FAIL] envio: {}", e); portix_rt::syscall::sys_close(fd); return 1; }
        println!("[CURL] Peticion HTTP enviada cifrada ({} bytes)", req.len());
        loop {
            // HTTP/1.1 keep-alive: si ya tenemos cabeceras + Content-Length completo, no hay que
            // esperar al cierre del servidor (antes se agotaban 6 EAGAIN y se avisaba de un fallo falso).
            if response_complete(&response) { break; }
            match tls.read() {
                Ok(d) if d.is_empty() => break,
                Ok(d) => { response.extend_from_slice(&d); reads += 1; }
                Err(e) => { println!("[CURL-TLS-FAIL] lectura: {}", e); break; }
            }
        }
        tls.close();
        if resume {
            portix_rt::syscall::sys_close(fd);
            return resume_session(dest_ip, port, host, &roots, tls.ticket.clone(), req.as_bytes());
        }
    } else {
        let sent = portix_rt::syscall::sys_write(fd, req.as_ptr(), req.len());
        if sent < 0 { println!("[CURL-FAIL] write() fallo (err={})", sent); portix_rt::syscall::sys_close(fd); return 1; }
        println!("[CURL] Peticion HTTP enviada ({} bytes)", sent);
        if slow_reader {
            // Prueba de control de flujo: no leer durante 1,5 s para que el bufer de
            // recepcion del nucleo se llene y la ventana anunciada llegue a cero.
            println!("[CURL] lector lento: sin leer del socket durante 1500 ms (la ventana de recepcion debe cerrarse)");
            let ts = portix_rt::syscall::Timespec { tv_sec: 1, tv_nsec: 500_000_000 };
            let _ = portix_rt::syscall::sys_nanosleep(&ts as *const _, core::ptr::null_mut());
        }
        let mut chunk = [0u8; 4096];
        loop {
            let n = portix_rt::syscall::sys_read(fd, chunk.as_mut_ptr(), chunk.len());
            if n > 0 { response.extend_from_slice(&chunk[..n as usize]); reads += 1; continue; }
            if n == 0 { break; }                 // FIN del servidor: fin de la respuesta
            if n == -11 && reads == 0 { continue; } // aun sin datos: reintentar
            break;                               // -EAGAIN tras datos o error: dar por terminada
        }
    }
    portix_rt::syscall::sys_close(fd);
    println!("[CURL] Respuesta recibida: {} bytes en {} lecturas", response.len(), reads);

    // Cabeceras HTTP
    let sep = match response.windows(4).position(|w| w == b"\r\n\r\n") {
        Some(p) => p,
        None => { println!("[CURL-FAIL] respuesta sin cabeceras HTTP"); return 1; }
    };
    let cab = core::str::from_utf8(&response[..sep]).unwrap_or("");
    let line = cab.lines().next().unwrap_or("");
    let state = line.split_whitespace().nth(1).and_then(|c| c.parse::<u16>().ok()).unwrap_or(0);
    let content_length = cab.lines().find_map(|l| {
        let (k, v) = l.split_once(':')?;
        if k.eq_ignore_ascii_case("content-length") { v.trim().parse::<usize>().ok() } else { None }
    });
    println!("[CURL] {} (Content-Length: {})", line, content_length.map(|v| alloc::format!("{}", v)).unwrap_or_else(|| String::from("-")));
    if state != 200 {
        println!("[CURL-FAIL] HTTP {}: no se guarda nada", state);
        return 1;
    }
    let body = &response[sep + 4..];
    if let Some(cl) = content_length {
        if body.len() != cl {
            println!("[CURL-FAIL] cuerpo incompleto: {} de {} bytes", body.len(), cl);
            return 1;
        }
        println!("[CURL] cuerpo completo: {}/{} bytes", body.len(), cl);
    }
    if let Some(ref out) = out_file {
        if let Err(e) = portix_rt::fs::write(out, body) {
            // [Defecto 2] el diagnóstico debe nombrar la causa real: ENOENT casi
            // siempre es que el directorio padre no existe, no un fallo de escritura.
            if -e == 2 {
                println!("[CURL-FAIL] no se pudo guardar '{}': el directorio destino no existe (ENOENT); creelo antes con mkdir -p", out);
            } else {
                println!("[CURL-FAIL] no se pudo escribir '{}' (errno {})", out, -e);
            }
            return 1;
        }
        println!("[CURL] Archivo descargado guardado exitosamente en '{}' ({} bytes)", out, body.len());
    } else {
        if let Ok(t) = core::str::from_utf8(body) { print!("{}", t); } else { println!("[CURL] cuerpo binario de {} bytes (use -o)", body.len()); }
    }
    0
}


fn connect_tcp(dest_ip: [u8; 4], port: u16) -> Result<i32, i64> {
    let fd = portix_rt::syscall::sys_socket(portix_rt::net::AF_INET, portix_rt::net::SOCK_STREAM, 0) as i32;
    if fd < 0 { return Err(fd as i64); }
    let addr = portix_rt::net::SockAddrIn::new(dest_ip, port);
    let rc = portix_rt::syscall::sys_connect(fd, &addr as *const _ as *const u8, core::mem::size_of::<portix_rt::net::SockAddrIn>() as u32);
    if rc < 0 { portix_rt::syscall::sys_close(fd); return Err(rc as i64); }
    Ok(fd)
}

/// Segunda conexion TLS 1.3 ofreciendo el ticket PSK de la primera (RFC 8446 §4.6.1 / §2.2).
fn resume_session(dest_ip: [u8; 4], port: u16, host: &str, roots: &[portix_rt::tls13::x509::Certificate],
                   ticket: Option<portix_rt::tls13::SessionTicket>, req: &[u8]) -> i32 {
    let t = match ticket { Some(t) => t, None => { println!("[TLS-RESUMED-FAIL] el servidor no emitio NewSessionTicket en la primera conexion"); return 1; } };
    println!("[CURL] Ticket PSK recibido ({} bytes, vigencia {} s); abriendo segunda conexion para reanudar...", t.ticket_len(), t.lifetime);
    let fd = match connect_tcp(dest_ip, port) { Ok(f) => f, Err(e) => { println!("[TLS-RESUMED-FAIL] connect() fallo (err={})", e); return 1; } };
    let now = portix_rt::tls13::now_epoch();
    let mut log = |m: &str| println!("{}", m);
    let mut tls = match portix_rt::tls13::TlsClient::handshake_with(fd, host, roots, now, Some(&t), &mut log) {
        Ok(t) => t, Err(e) => { println!("[TLS-RESUMED-FAIL] {}", e); portix_rt::syscall::sys_close(fd); return 1; }
    };
    if !tls.resumed { println!("[TLS-RESUMED-FAIL] el servidor rechazo la PSK e hizo handshake completo"); tls.close(); portix_rt::syscall::sys_close(fd); return 1; }
    let _ = tls.write(req);
    let mut total = 0usize;
    loop { match tls.read() { Ok(d) if d.is_empty() => break, Ok(d) => total += d.len(), Err(_) => break } }
    tls.close(); portix_rt::syscall::sys_close(fd);
    if total == 0 { println!("[TLS-RESUMED-FAIL] sesion reanudada pero sin respuesta HTTP"); return 1; }
    println!("[TLS-RESUMED] segunda conexion reanudada con PSK (ticket de {} bytes): {} bytes de respuesta cifrados con claves derivadas de la PSK", t.ticket_len(), total);
    0
}

/// Prueba de KeyUpdate (RFC 8446 §4.6.3) contra un servidor TLS 1.3 de eco
/// (p. ej. `openssl s_server -tls1_3`): se pide rotacion al par, se escribe con
/// la clave nueva y se exige una respuesta descifrable con la clave rotada del par.
fn keyupdate_test(fd: i32, host: &str) -> i32 {
    let roots = portix_rt::tls13::x509::load_system_roots();
    let now = portix_rt::tls13::now_epoch();
    let mut log = |m: &str| println!("{}", m);
    let mut tls = match portix_rt::tls13::TlsClient::handshake(fd, host, &roots, now, &mut log) {
        Ok(t) => t, Err(e) => { println!("[TLS-KEYUPDATE-FAIL] handshake: {}", e); portix_rt::syscall::sys_close(fd); return 1; }
    };
    println!("[CURL-TLS-OK] canal TLS 1.3 verificado: {} / {} / raiz '{}'", tls.cipher, tls.server_sig, tls.trust_anchor);
    if let Err(e) = tls.write(b"antes-del-keyupdate\n") { println!("[TLS-KEYUPDATE-FAIL] escritura inicial: {}", e); return 1; }
    if let Err(e) = tls.key_update(true) { println!("[TLS-KEYUPDATE-FAIL] envio de KeyUpdate: {}", e); return 1; }
    println!("[TLS] KeyUpdate(update_requested) enviado; clave de escritura rotada (traffic upd)");
    if let Err(e) = tls.write(b"despues-del-keyupdate\n") { println!("[TLS-KEYUPDATE-FAIL] escritura tras rotar: {}", e); return 1; }
    let mut received = alloc::vec::Vec::new();
    loop {
        match tls.read() {
            Ok(d) if d.is_empty() => break,
            Ok(d) => { received.extend_from_slice(&d); if received.windows(3).any(|w| w == b"fin") { break; } }
            Err(e) => { println!("[TLS-KEYUPDATE-FAIL] lectura: {}", e); portix_rt::syscall::sys_close(fd); return 1; }
        }
    }
    let (tx, rx) = tls.key_updates();
    tls.close(); portix_rt::syscall::sys_close(fd);
    if rx == 0 { println!("[TLS-KEYUPDATE-FAIL] el par no respondio con su KeyUpdate (tx={}, rx={})", tx, rx); return 1; }
    println!("[TLS-KEYUPDATE-OK] rotacion de claves verificada en ambos sentidos: KeyUpdate tx={} rx={}; {} bytes descifrados con la clave rotada del servidor: {:?}",
        tx, rx, received.len(), core::str::from_utf8(&received).unwrap_or("?").trim());
    0
}
