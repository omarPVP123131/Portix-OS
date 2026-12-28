use crate::syscall;

pub const AF_INET: i32 = 2;
pub const AF_INET6: i32 = 10;

/// sockaddr_in6 (28 bytes, disposición Linux).
#[repr(C)]
#[derive(Clone, Copy)]
pub struct SockAddrIn6 {
    pub sin6_family: u16,
    pub sin6_port: u16,
    pub sin6_flowinfo: u32,
    pub sin6_addr: [u8; 16],
    pub sin6_scope_id: u32,
}

impl SockAddrIn6 {
    pub fn new(ip: [u8; 16], port: u16) -> Self {
        Self { sin6_family: AF_INET6 as u16, sin6_port: port.to_be(), sin6_flowinfo: 0, sin6_addr: ip, sin6_scope_id: 0 }
    }
}

/// Analiza texto IPv6 (grupos hexadecimales con `::`).
pub fn parse_ipv6(s: &str) -> Option<[u8; 16]> {
    let s = s.trim(); if s.is_empty() { return None; }
    let (head, tail) = match s.find("::") { Some(i) => (&s[..i], Some(&s[i + 2..])), None => (s, None) };
    let mut words: alloc::vec::Vec<u16> = alloc::vec::Vec::new();
    let mut tailw: alloc::vec::Vec<u16> = alloc::vec::Vec::new();
    for (part, out) in [(head, &mut words), (tail.unwrap_or(""), &mut tailw)] {
        if part.is_empty() { continue; }
        for g in part.split(':') { if g.is_empty() || g.len() > 4 { return None; } out.push(u16::from_str_radix(g, 16).ok()?); }
    }
    let total = words.len() + tailw.len();
    if (tail.is_none() && total != 8) || total > 8 { return None; }
    let mut out = [0u8; 16];
    for (i, w) in words.iter().enumerate() { out[i * 2] = (w >> 8) as u8; out[i * 2 + 1] = *w as u8; }
    let base = 8 - tailw.len();
    for (i, w) in tailw.iter().enumerate() { out[(base + i) * 2] = (w >> 8) as u8; out[(base + i) * 2 + 1] = *w as u8; }
    Some(out)
}

/// Formato RFC 5952 de una dirección IPv6.
pub fn fmt_ipv6(a: &[u8; 16]) -> alloc::string::String {
    let mut words = [0u16; 8];
    for i in 0..8 { words[i] = u16::from_be_bytes([a[i * 2], a[i * 2 + 1]]); }
    let (mut best_i, mut best_n, mut cur_i, mut cur_n) = (usize::MAX, 0usize, 0usize, 0usize);
    for i in 0..8 { if words[i] == 0 { if cur_n == 0 { cur_i = i; } cur_n += 1; if cur_n > best_n { best_n = cur_n; best_i = cur_i; } } else { cur_n = 0; } }
    if best_n < 2 { best_i = usize::MAX; }
    let mut s = alloc::string::String::new(); let mut i = 0;
    while i < 8 {
        if i == best_i { s.push_str("::"); i += best_n; continue; }
        if i > 0 && !(best_i != usize::MAX && i == best_i + best_n) { s.push(':'); }
        s.push_str(&alloc::format!("{:x}", words[i])); i += 1;
    }
    s
}
pub const SOCK_STREAM: i32 = 1;
pub const SOCK_DGRAM: i32 = 2;

#[repr(C)]
#[derive(Clone, Copy)]
pub struct InAddr {
    pub s_addr: u32,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct SockAddrIn {
    pub sin_family: u16,
    pub sin_port: u16,
    pub sin_addr: InAddr,
    pub sin_zero: [u8; 8],
}

impl SockAddrIn {
    pub fn new(ip: [u8; 4], port: u16) -> Self {
        let s_addr = u32::from_le_bytes(ip);
        Self {
            sin_family: AF_INET as u16,
            sin_port: port.to_be(),
            sin_addr: InAddr { s_addr },
            sin_zero: [0; 8],
        }
    }
}

pub struct UdpSocket {
    pub fd: i32,
}

impl UdpSocket {
    pub fn bind(ip: [u8; 4], port: u16) -> Result<Self, i64> {
        let fd = syscall::sys_socket(AF_INET, SOCK_DGRAM, 0);
        if fd < 0 {
            return Err(fd);
        }
        let addr = SockAddrIn::new(ip, port);
        let ret = syscall::sys_bind(
            fd as i32,
            &addr as *const SockAddrIn as *const u8,
            core::mem::size_of::<SockAddrIn>() as u32,
        );
        if ret < 0 {
            syscall::sys_close(fd as i32);
            return Err(ret);
        }
        Ok(Self { fd: fd as i32 })
    }

    pub fn send_to(&self, buf: &[u8], dest_ip: [u8; 4], dest_port: u16) -> Result<usize, i64> {
        let addr = SockAddrIn::new(dest_ip, dest_port);
        let ret = syscall::sys_sendto(
            self.fd,
            buf.as_ptr(),
            buf.len(),
            0,
            &addr as *const SockAddrIn as *const u8,
            core::mem::size_of::<SockAddrIn>() as u32,
        );
        if ret < 0 {
            Err(ret)
        } else {
            Ok(ret as usize)
        }
    }

    /// [IPv6] Envío con sockaddr_in6 (el kernel elige la pila por la familia del destino).
    pub fn send_to6(&self, buf: &[u8], dest_ip: [u8; 16], dest_port: u16) -> Result<usize, i64> {
        let addr = SockAddrIn6::new(dest_ip, dest_port);
        let ret = syscall::sys_sendto(self.fd, buf.as_ptr(), buf.len(), 0, &addr as *const SockAddrIn6 as *const u8, core::mem::size_of::<SockAddrIn6>() as u32);
        if ret < 0 { Err(ret) } else { Ok(ret as usize) }
    }

    /// [IPv6] Recepción con sockaddr_in6 (28 bytes); devuelve la dirección de origen IPv6.
    pub fn recv_from6(&self, buf: &mut [u8]) -> Result<(usize, [u8; 16], u16), i64> {
        let mut addr = SockAddrIn6::new([0; 16], 0);
        let mut addr_len = core::mem::size_of::<SockAddrIn6>() as u32;
        let ret = syscall::sys_recvfrom(self.fd, buf.as_mut_ptr(), buf.len(), 0, &mut addr as *mut SockAddrIn6 as *mut u8, &mut addr_len as *mut u32);
        if ret < 0 { Err(ret) } else { Ok((ret as usize, addr.sin6_addr, u16::from_be(addr.sin6_port))) }
    }

    pub fn recv_from(&self, buf: &mut [u8]) -> Result<(usize, [u8; 4], u16), i64> {
        let mut addr = SockAddrIn::new([0, 0, 0, 0], 0);
        let mut addr_len = core::mem::size_of::<SockAddrIn>() as u32;
        let ret = syscall::sys_recvfrom(
            self.fd,
            buf.as_mut_ptr(),
            buf.len(),
            0,
            &mut addr as *mut SockAddrIn as *mut u8,
            &mut addr_len as *mut u32,
        );
        if ret < 0 {
            Err(ret)
        } else {
            let ip = addr.sin_addr.s_addr.to_le_bytes();
            let port = u16::from_be(addr.sin_port);
            Ok((ret as usize, ip, port))
        }
    }
}

impl Drop for UdpSocket {
    fn drop(&mut self) {
        if self.fd >= 0 {
            syscall::sys_close(self.fd);
        }
    }
}

pub fn setsockopt(fd: i32, level: i32, optname: i32, optval: &[u8]) -> Result<(), i64> {
    let ret = syscall::sys_setsockopt(fd, level, optname, optval.as_ptr(), optval.len() as u32);
    if ret == 0 {
        Ok(())
    } else {
        Err(ret)
    }
}

pub fn getsockopt_i32(fd: i32, level: i32, optname: i32) -> Result<i32, i64> {
    let mut val: i32 = 0;
    let mut optlen: u32 = 4;
    let ret = syscall::sys_getsockopt(fd, level, optname, &mut val as *mut i32 as *mut u8, &mut optlen);
    if ret == 0 {
        Ok(val)
    } else {
        Err(ret)
    }
}

// ── Resolutor de Nombres DNS (RFC 1035 UDP 53) ────────────────────────────────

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

/// [2.1.1] Primer `nameserver` IPv4 de /etc/resolv.conf (el núcleo lo escribe
/// con el DNS del DHCP); 10.0.2.3 (QEMU y NAT de VirtualBox) si no hay.
pub fn dns_server() -> [u8; 4] {
    let mut buf = [0u8; 1024];
    if let Ok(f) = crate::fs::File::open("/etc/resolv.conf", 0) {
        let n = f.read(&mut buf).unwrap_or(0);
        if let Ok(text) = core::str::from_utf8(&buf[..n]) {
            for line in text.lines() {
                let mut p = line.split_whitespace();
                if p.next() == Some("nameserver") {
                    if let Some(ip) = p.next().and_then(parse_ipv4) {
                        return ip;
                    }
                }
            }
        }
    }
    [10, 0, 2, 3]
}

/// [2.1.1] Texto para el usuario según el error de `sendto`/`connect`.
pub fn explain_net_error(e: i64) -> &'static str {
    match e {
        -101 => "no hay red: Portix no encontro ninguna tarjeta de red compatible (reconoce Intel PRO/1000, AMD PCnet y virtio-net; en VirtualBox: Configuracion > Red > Avanzado > Tipo de adaptador)",
        -113 => "destino inalcanzable",
        -111 => "conexion rechazada",
        -110 => "se agoto el tiempo de espera",
        _ => "error de red",
    }
}

/// Busca `host` en `/etc/hosts` (sólo entradas IPv4). Devuelve la primera
/// dirección cuya línea nombra al host (nombre canónico o alias).
pub fn lookup_hosts(host: &str) -> Option<[u8; 4]> {
    let mut buf = [0u8; 2048];
    let f = crate::fs::File::open("/etc/hosts", 0).ok()?;
    let n = f.read(&mut buf).unwrap_or(0);
    let text = core::str::from_utf8(&buf[..n]).ok()?;
    for line in text.lines() {
        let line = line.split('#').next().unwrap_or("");
        let mut p = line.split_whitespace();
        let ip = match p.next().and_then(parse_ipv4) { Some(ip) => ip, None => continue };
        if p.any(|name| name.eq_ignore_ascii_case(host)) {
            return Some(ip);
        }
    }
    None
}

/// Salta un nombre DNS (etiquetas o puntero de compresión) desde `off`.
fn dns_skip_name(r: &[u8], mut off: usize) -> Option<usize> {
    loop {
        let len = *r.get(off)? as usize;
        if len == 0 { return Some(off + 1); }
        if len & 0xC0 == 0xC0 { r.get(off + 1)?; return Some(off + 2); }
        if len & 0xC0 != 0 { return None; }
        off += 1 + len;
    }
}

/// Consulta DNS real (RFC 1035, registro A, UDP) a `server:server_port`.
///
/// [2.2.0, limpieza 2c] Antes `gethostbyname` enviaba la consulta, no leía
/// la respuesta y devolvía 10.0.2.2 para cualquier nombre. Ahora sólo se
/// acepta una respuesta que:
///   * venga del servidor y puerto preguntados;
///   * lleve el mismo ID (al azar del CSPRNG, T-253), el bit QR, RCODE 0 y
///     la misma pregunta (nombre, tipo A, clase IN);
///   * contenga un registro A de clase IN con 4 bytes de datos.
/// Sin respuesta (el núcleo corta un recv bloqueante a los 5 s), NXDOMAIN o
/// respuesta mal formada: `None`.
pub fn dns_query_port(host: &str, server: [u8; 4], server_port: u16) -> Option<[u8; 4]> {
    if host.is_empty() || host.len() > 253 { return None; }
    // [T-253] Puerto de origen efímero al azar del CSPRNG (el `bind(…, 0)`
    // del núcleo asigna secuencial desde 49152: predecible) con reintentos
    // si el elegido está ocupado. Sin azar no se resuelve: un id o un puerto
    // adivinables firmarían la consulta para cualquiera.
    let mut sock = None;
    for _ in 0..8 {
        let mut pb = [0u8; 2];
        if crate::process::getrandom(&mut pb, 0).ok() != Some(2) { return None; }
        let port = 49152 + (u16::from_be_bytes(pb) % 16384);
        if let Ok(s) = UdpSocket::bind([0, 0, 0, 0], port) { sock = Some(s); break; }
    }
    let sock = sock?;
    let mut id = [0u8; 2];
    if crate::process::getrandom(&mut id, 0).ok() != Some(2) {
        return None;
    }
    let mut q = [0u8; 300];
    q[0] = id[0]; q[1] = id[1];
    q[2] = 0x01; // RD
    q[5] = 0x01; // QDCOUNT = 1
    let mut off = 12;
    for label in host.trim_end_matches('.').split('.') {
        let len = label.len();
        if len == 0 || len > 63 || off + len + 6 >= q.len() { return None; }
        q[off] = len as u8;
        q[off + 1..off + 1 + len].copy_from_slice(label.as_bytes());
        off += 1 + len;
    }
    q[off] = 0;
    q[off + 1] = 0; q[off + 2] = 1; // QTYPE A
    q[off + 3] = 0; q[off + 4] = 1; // QCLASS IN
    off += 5;
    sock.send_to(&q[..off], server, server_port).ok()?;

    let mut r = [0u8; 512];
    let (len, ip, port) = sock.recv_from(&mut r).ok()?;
    let r = &r[..len];
    if len < 12 || ip != server || port != server_port { return None; }
    if r[0] != id[0] || r[1] != id[1] { return None; }
    if r[2] & 0x80 == 0 || r[3] & 0x0F != 0 { return None; } // QR y RCODE
    let qd = u16::from_be_bytes([r[4], r[5]]) as usize;
    let an = u16::from_be_bytes([r[6], r[7]]) as usize;
    if qd < 1 { return None; }
    let mut p = 12;
    // [T-253] La primera pregunta es la que se hizo: mismo nombre (sin
    // compresión, caso libre), tipo A y clase IN.
    {
        let mut labels = host.trim_end_matches('.').split('.');
        loop {
            let len = *r.get(p)? as usize;
            if len == 0 { p += 1; break; }
            if len & 0xC0 != 0 { return None; }
            p += 1;
            let want = labels.next()?;
            let lab = r.get(p..p + len)?;
            if want.len() != len { return None; }
            for i in 0..len {
                if lab[i].to_ascii_lowercase() != want.as_bytes()[i].to_ascii_lowercase() { return None; }
            }
            p += len;
        }
        if labels.next().is_some() { return None; }
    }
    let cab = r.get(p..p + 4)?;
    if u16::from_be_bytes([cab[0], cab[1]]) != 1 || u16::from_be_bytes([cab[2], cab[3]]) != 1 { return None; }
    p += 4;
    for _ in 1..qd {
        p = dns_skip_name(r, p)? + 4;
    }
    for _ in 0..an {
        p = dns_skip_name(r, p)?;
        let cab = r.get(p..p + 10)?;
        let rtype = u16::from_be_bytes([cab[0], cab[1]]);
        let rclass = u16::from_be_bytes([cab[2], cab[3]]);
        let rdlen = u16::from_be_bytes([cab[8], cab[9]]) as usize;
        p += 10;
        let rdata = r.get(p..p + rdlen)?;
        if rtype == 1 && rclass == 1 && rdlen == 4 {
            return Some([rdata[0], rdata[1], rdata[2], rdata[3]]);
        }
        p += rdlen; // CNAME u otros: seguir con la siguiente respuesta
    }
    None
}

/// Resuelve un nombre como lo haría `nsswitch` con «files dns»: dirección
/// literal, `/etc/hosts` y, si no está, el servidor de `/etc/resolv.conf`.
/// `None` si nadie lo resuelve (antes devolvía 10.0.2.2 para todo).
pub fn gethostbyname(host: &str) -> Option<[u8; 4]> {
    if let Some(ip) = parse_ipv4(host) {
        return Some(ip);
    }
    if let Some(ip) = lookup_hosts(host) {
        return Some(ip);
    }
    dns_query_port(host, dns_server(), 53)
}

// ── Sincronización Horaria RFC 5905 (Cliente NTP UDP 123) ───────────────────

pub const NTP_EPOCH_DELTA: u64 = 2_208_988_800;

/// Consulta NTP (RFC 5905, modo cliente) al puerto estándar 123.
pub fn ntp_query(server: [u8; 4]) -> Option<u64> {
    ntp_query_port(server, 123)
}

/// Consulta NTP a `server:server_port`. Devuelve los segundos UNIX del servidor, o
/// `None` si nadie contesta o la respuesta no es válida. [2.1.1] Antes
/// devolvía una marca de tiempo fija cuando no había respuesta; ahora sólo se
/// acepta una respuesta real:
///   * del mismo servidor y puerto a los que se preguntó;
///   * en modo 4 (servidor), con stratum 1..=15 (0 es un «kiss-o'-death»);
///   * que copia en «originate» (bytes 24..32) el «transmit» del cliente
///     (bytes 40..48), que lleva un nonce aleatorio: no vale una respuesta vieja
///     ni ajena.
pub fn ntp_query_port(server: [u8; 4], server_port: u16) -> Option<u64> {
    let sock = UdpSocket::bind([0, 0, 0, 0], 0).ok()?;
    let mut pkt = [0u8; 48];
    pkt[0] = 0x23; // LI=0, VN=4, Mode=3 (cliente)
    let mut nonce = [0u8; 8];
    if crate::process::getrandom(&mut nonce, 0).ok() != Some(8) {
        // Sin getrandom: tiempo de arranque y dirección de la pila, distintos en cada consulta.
        let a = crate::process::uptime() ^ ((&nonce as *const _ as u64) << 17);
        nonce = a.to_be_bytes();
    }
    pkt[40..48].copy_from_slice(&nonce);
    sock.send_to(&pkt, server, server_port).ok()?;

    let mut resp = [0u8; 48];
    // El núcleo corta la espera de un recv bloqueante (5 s): sin servidor, None.
    let (len, ip, port) = sock.recv_from(&mut resp).ok()?;
    if len < 48 || ip != server || port != server_port {
        return None;
    }
    let mode = resp[0] & 0x07;
    let stratum = resp[1];
    if mode != 4 || stratum == 0 || stratum > 15 || resp[24..32] != nonce {
        return None;
    }
    let tx_sec = ((resp[40] as u64) << 24)
        | ((resp[41] as u64) << 16)
        | ((resp[42] as u64) << 8)
        | (resp[43] as u64);
    if tx_sec > NTP_EPOCH_DELTA { Some(tx_sec - NTP_EPOCH_DELTA) } else { None }
}
