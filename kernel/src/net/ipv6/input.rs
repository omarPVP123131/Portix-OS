//! Recepción IPv6 e ICMPv6: eco, vecinos, Router Advertisement y SLAAC.
//!
//! Separado de `net/ipv6.rs` sin cambios en el código (T-265).

use super::*;

/// Última respuesta echo ICMPv6: (origen, seq, bytes ICMP).
static LAST_ECHO6: Spinlock<Option<(Ipv6Addr, u16, usize)>> = Spinlock::new(None);
/// [T-026/IPv6] Último ICMPv6 "destino inalcanzable" que responde a un Echo
/// Request nuestro: (origen, seq, motivo). Linux avisa al `ping` en cuanto
/// llega; Portix esperaba el plazo entero (1 s por paquete) y el resumen
/// tardaba tanto que la suite lo daba por fallido aun siendo correcto.
static LAST_UNREACH6: Spinlock<Option<(Ipv6Addr, u16, u8)>> = Spinlock::new(None);

/// ping6: envía Echo Request y ESPERA la respuesta real; RTT por TSC.
pub fn ping6_rtt(dst: &Ipv6Addr, seq: u16, timeout_ticks: u64) -> Result<(usize, u64), &'static str> {
    if !dst.is_link_local() && !dst.is_multicast() { let _ = ensure_configured(100); }
    *LAST_ECHO6.lock() = None;
    *LAST_UNREACH6.lock() = None;
    let mut p = build_icmpv6_echo_request(0x5058, seq, b"PORTIX_PING6_ECHO_2026");
    let src = pick_source(dst);
    let ck = checksum_v6(&src, dst, NEXT_HEADER_ICMPV6, &p); p[2] = (ck >> 8) as u8; p[3] = ck as u8;
    let t0 = crate::time::pit::ticks();
    let tsc0 = unsafe { core::arch::x86_64::_rdtsc() };
    send_ipv6(dst, NEXT_HEADER_ICMPV6, &p)?;
    loop {
        super::super::poll();
        let got = { let mut g = LAST_ECHO6.lock(); match *g { Some((_, s, n)) if s == seq => { *g = None; Some(n) } _ => None } };
        // [T-026/IPv6] Un "destino inalcanzable" que cita NUESTRO seq corta la
        // espera en el acto y se informa con su motivo real (sin inventar RTT).
        let unreach_reason = { let mut u = LAST_UNREACH6.lock(); match *u { Some((_, sq, reason)) if sq == seq => { *u = None; Some(reason) } _ => None } };
        if let Some(reason) = unreach_reason {
            return Err(match reason {
                0 => "sin ruta al destino (ICMPv6)",
                1 => "prohibido administrativamente (ICMPv6)",
                3 => "direccion inalcanzable (ICMPv6)",
                4 => "puerto inalcanzable (ICMPv6)",
                _ => "destino inalcanzable (ICMPv6)",
            });
        }
        if let Some(n) = got {
            let tsc1 = unsafe { core::arch::x86_64::_rdtsc() };
            let hz = crate::time::pit::tsc_hz_estimate();
            let us = if hz > 0 { tsc1.wrapping_sub(tsc0) / (hz / 1_000_000).max(1) } else { crate::time::pit::ticks().wrapping_sub(t0) * 10_000 };
            return Ok((n, us));
        }
        if crate::time::pit::ticks().wrapping_sub(t0) > timeout_ticks { return Err("sin respuesta (tiempo agotado)"); }
        unsafe { core::arch::asm!("sti; hlt; cli", options(nomem, nostack)); }
    }
}

/// ¿Es `a` una de nuestras direcciones (unicast o multicast que escuchamos)?
fn is_mine(a: &Ipv6Addr) -> bool {
    if a.is_loopback() { return true; }
    let st = IPV6_STATE.lock();
    if *a == st.link_local || st.global_addr == Some(*a) || *a == ALL_NODES { return true; }
    if *a == st.link_local.to_solicited_node_multicast() { return true; }
    if let Some(g) = st.global_addr { if *a == g.to_solicited_node_multicast() { return true; } }
    false
}

/// Entrada de tramas 0x86DD desde la capa Ethernet.
pub fn handle_ipv6(pkt: &[u8], src_mac: &[u8]) {
    if pkt.len() < IPV6_HEADER_LEN || pkt[0] >> 4 != 6 { return; }
    let plen = u16::from_be_bytes([pkt[4], pkt[5]]) as usize;
    let next = pkt[6];
    let mut src = [0u8; 16]; src.copy_from_slice(&pkt[8..24]);
    let mut dst = [0u8; 16]; dst.copy_from_slice(&pkt[24..40]);
    let (src, dst) = (Ipv6Addr(src), Ipv6Addr(dst));
    if pkt.len() < IPV6_HEADER_LEN + plen { return; }
    let payload = &pkt[IPV6_HEADER_LEN..IPV6_HEADER_LEN + plen];
    if !is_mine(&dst) { return; }
    IPV6_STATE.lock().packets_rx += 1;
    let mut smac = [0u8; 6]; if src_mac.len() >= 6 { smac.copy_from_slice(&src_mac[..6]); }
    match next {
        NEXT_HEADER_ICMPV6 => handle_icmpv6(&src, &dst, payload, smac),
        NEXT_HEADER_TCP => {
            if checksum_v6(&src, &dst, NEXT_HEADER_TCP, payload) != 0 { return; }
            super::super::tcp::handle_tcp_packet(super::super::IpAddr::V6(src), super::super::IpAddr::V6(dst), payload);
        }
        NEXT_HEADER_UDP => { super::super::udp::handle_udp6(&src, &dst, payload); }
        _ => { raw_socket_dispatch(next, src, payload); }
    }
}

fn handle_icmpv6(src: &Ipv6Addr, dst: &Ipv6Addr, icmp: &[u8], src_mac: [u8; 6]) {
    if icmp.len() < 8 { return; }
    if checksum_v6(src, dst, NEXT_HEADER_ICMPV6, icmp) != 0 { return; } // suma inválida: se descarta
    let my_mac = crate::drivers::net::nic::get_mac();
    match icmp[0] {
        ICMPV6_NEIGHBOR_SOLICIT => {
            if icmp.len() < 24 { return; }
            let mut t = [0u8; 16]; t.copy_from_slice(&icmp[8..24]); let target = Ipv6Addr(t);
            let mine = { let st = IPV6_STATE.lock(); (target == st.link_local && st.ll_dad_status == 2) || st.global_addr == Some(target) };
            if !mine {
                // DAD: otro nodo haciendo DAD por NUESTRA dirección tentativa → duplicado (RFC 4862 §5.4.3)
                let dup = { let st = IPV6_STATE.lock(); (st.tentative == Some(target) || (st.ll_dad_status == 1 && target == st.link_local)) && src.0 == [0u8; 16] };
                if dup { dad_duplicate(&target, "Neighbor Solicitation de otro nodo"); }
                return;
            }
            IPV6_STATE.lock().ns_rx += 1;
            if src.0 != [0u8; 16] { ndp_insert(*src, src_mac); }
            // Neighbor Advertisement (RFC 4861 §4.4): Solicited + Override, opción Target LLA
            let mut p = Vec::with_capacity(32);
            p.extend_from_slice(&[ICMPV6_NEIGHBOR_ADVERT, 0, 0, 0, 0x60, 0, 0, 0]);
            p.extend_from_slice(&target.0);
            p.push(2); p.push(1); p.extend_from_slice(&my_mac);
            let (rdst, rmac) = if src.0 == [0u8; 16] { (ALL_NODES, multicast_mac(&ALL_NODES)) } else { (*src, src_mac) };
            let ck = checksum_v6(&target, &rdst, NEXT_HEADER_ICMPV6, &p); p[2] = (ck >> 8) as u8; p[3] = ck as u8;
            if emit_ipv6(rmac, &target, &rdst, NEXT_HEADER_ICMPV6, 255, &p).is_ok() { IPV6_STATE.lock().na_tx += 1; }
        }
        ICMPV6_NEIGHBOR_ADVERT => {
            if icmp.len() < 24 { return; }
            let mut t = [0u8; 16]; t.copy_from_slice(&icmp[8..24]);
            { let st = IPV6_STATE.lock(); let dup = st.tentative == Some(Ipv6Addr(t)) || (st.ll_dad_status == 1 && st.link_local == Ipv6Addr(t)); drop(st); if dup { dad_duplicate(&Ipv6Addr(t), "Neighbor Advertisement"); return; } }
            let mut mac = src_mac; let mut i = 24;
            while i + 8 <= icmp.len() { let l = icmp[i + 1] as usize * 8; if l == 0 { break; } if icmp[i] == 2 && l >= 8 { mac.copy_from_slice(&icmp[i + 2..i + 8]); } i += l; }
            ndp_insert(Ipv6Addr(t), mac);
            crate::drivers::serial::line(format_args!("[IPV6] NDP resuelto {} -> {:02x}:{:02x}:{:02x}:{:02x}:{:02x}:{:02x}\n",
                Ipv6Addr(t).to_string(), mac[0], mac[1], mac[2], mac[3], mac[4], mac[5]));
        }
        ICMPV6_ROUTER_ADVERT => {
            if icmp.len() < 16 { return; }
            let router_lifetime = u16::from_be_bytes([icmp[6], icmp[7]]);
            let mut i = 16; let mut prefix: Option<(Ipv6Addr, u8, u32)> = None; let mut dns: Option<Ipv6Addr> = None; let mut rmac = src_mac; let mut dad_pending: Option<Ipv6Addr> = None;
            while i + 8 <= icmp.len() {
                let (t, l) = (icmp[i], icmp[i + 1] as usize * 8); if l == 0 || i + l > icmp.len() { break; }
                match t {
                    1 => rmac.copy_from_slice(&icmp[i + 2..i + 8]),
                    3 if l >= 32 => { let plen = icmp[i + 2]; let flags = icmp[i + 3]; let valid = u32::from_be_bytes([icmp[i+4], icmp[i+5], icmp[i+6], icmp[i+7]]);
                        let mut pf = [0u8; 16]; pf.copy_from_slice(&icmp[i + 16..i + 32]);
                        if flags & 0x40 != 0 && plen == 64 { prefix = Some((Ipv6Addr(pf), plen, valid)); } }
                    25 if l >= 24 => { let mut d = [0u8; 16]; d.copy_from_slice(&icmp[i + 8..i + 24]); dns = Some(Ipv6Addr(d)); }
                    _ => {}
                }
                i += l;
            }
            ndp_insert(*src, rmac);
            let mut st = IPV6_STATE.lock();
            st.ra_rx += 1;
            let dns_before = st.dns; let router_before = st.router;
            if router_lifetime > 0 { st.router = Some(*src); st.routing_table.retain(|r| r.prefix_len != 0); st.routing_table.push(Ipv6Route { prefix: Ipv6Addr::UNSPECIFIED, prefix_len: 0, gateway: Some(*src), metric: 1024, is_dynamic: true, lifetime_secs: router_lifetime as u32 }); }
            if let Some((pf, plen, valid)) = prefix {
                // SLAAC (RFC 4862 §5.5.3): prefijo anunciado + identificador EUI-64 de la MAC real
                let mut g = pf.0; g[8..16].copy_from_slice(&st.link_local.0[8..16]);
                let g = Ipv6Addr(g);
                st.prefix_len = plen;
                if st.global_addr != Some(g) && st.tentative != Some(g) && !(st.dad_status == 3 && st.global_addr.is_none()) {
                    // La dirección queda TENTATIVA hasta superar la DAD (RFC 4862 §5.4):
                    // mientras tanto no se usa como origen ni se responde a NS por ella.
                    st.tentative = Some(g); st.dad_started = crate::time::pit::ticks(); st.dad_status = 1;
                    dad_pending = Some(g);
                }
                st.routing_table.retain(|r| !(r.prefix_len == plen && r.prefix == pf));
                st.routing_table.push(Ipv6Route { prefix: pf, prefix_len: plen, gateway: None, metric: 256, is_dynamic: true, lifetime_secs: valid });
            }
            if dns.is_some() { st.dns = dns; }
            let (g, r, d) = (dad_pending.or(st.global_addr).or(st.tentative), st.router, st.dns);
            // [H2] El RA periódico de QEMU llega cada pocos segundos y repetía
            // la misma línea al serial para siempre (saturación del transporte).
            // Sólo se informa cuando el RA CAMBIA el estado: DAD de una
            // dirección nueva, router nuevo o dns nuevo.
            let changed = dad_pending.is_some() || router_before != st.router || dns_before != st.dns;
            drop(st);
            if changed {
                let _line = crate::drivers::serial::block(); // [2.2.0] una sola linea en la serie
                crate::drivers::serial::write_str("[IPV6] Router Advertisement de "); crate::drivers::serial::write_str(&src.to_string());
                if let Some(g) = g { crate::drivers::serial::write_str(": SLAAC "); crate::drivers::serial::write_str(&g.to_string()); crate::drivers::serial::write_str("/64"); }
                if dad_pending.is_some() { crate::drivers::serial::write_str(" (tentativa, DAD en curso)"); }
                if let Some(r) = r { crate::drivers::serial::write_str(" via "); crate::drivers::serial::write_str(&r.to_string()); }
                if let Some(d) = d { crate::drivers::serial::write_str(" dns "); crate::drivers::serial::write_str(&d.to_string()); }
                crate::drivers::serial::write_str("\n");
                drop(_line);
            }
            if let Some(g) = dad_pending { let _ = send_dad_solicitation(&g); }
        }
        ICMPV6_ECHO_REQUEST => {
            IPV6_STATE.lock().echo_rx += 1;
            let mut p = icmp.to_vec(); p[0] = ICMPV6_ECHO_REPLY; p[2] = 0; p[3] = 0;
            let rsrc = if dst.is_multicast() { pick_source(src) } else { *dst };
            let ck = checksum_v6(&rsrc, src, NEXT_HEADER_ICMPV6, &p); p[2] = (ck >> 8) as u8; p[3] = ck as u8;
            let _ = emit_ipv6(src_mac, &rsrc, src, NEXT_HEADER_ICMPV6, 64, &p);
        }
        ICMPV6_DEST_UNREACHABLE => {
            // RFC 4443 §3.1: el cuerpo lleva la cabecera IPv6 original + 8 bytes
            // de transporte. Se informa y se notifica al socket UDP afectado.
            if icmp.len() < 8 + IPV6_HEADER_LEN + 8 { return; }
            let inner = &icmp[8..];
            let nh = inner[6];
            let sport = u16::from_be_bytes([inner[40], inner[41]]);
            let dport = u16::from_be_bytes([inner[42], inner[43]]);
            let reason = match icmp[1] { 0 => "sin ruta al destino", 1 => "prohibido administrativamente", 3 => "direccion inalcanzable", 4 => "puerto inalcanzable", _ => "otro" };
            let _line = crate::drivers::serial::block(); // [2.2.0] una sola linea en la serie
            crate::drivers::serial::write_str("[IPV6] ICMPv6 destino inalcanzable de "); crate::drivers::serial::write_str(&src.to_string());
            crate::drivers::serial::write_str(" ("); crate::drivers::serial::write_str(reason); crate::drivers::serial::write_str(") para ");
            // [T-026/IPv6] El paquete citado puede ser ICMPv6 (un `ping6`), no
            // sólo UDP/TCP: antes se leían sus bytes como puertos y la traza
            // decía "proto 32768->19690", que no significa nada. Ahora se
            // reconoce el Echo Request citado y se avisa a `ping6`.
            if nh == NEXT_HEADER_ICMPV6 && inner.len() >= IPV6_HEADER_LEN + 8 && inner[IPV6_HEADER_LEN] == ICMPV6_ECHO_REQUEST {
                let seq = u16::from_be_bytes([inner[IPV6_HEADER_LEN + 6], inner[IPV6_HEADER_LEN + 7]]);
                crate::drivers::serial::write_str("ICMPv6 echo seq=");
                crate::drivers::serial::write_usize(seq as usize);
                *LAST_UNREACH6.lock() = Some((*src, seq, icmp[1]));
            } else {
                crate::drivers::serial::write_str(if nh == NEXT_HEADER_UDP { "UDP " } else if nh == NEXT_HEADER_TCP { "TCP " } else { "proto " });
                crate::drivers::serial::write_usize(sport as usize); crate::drivers::serial::write_str("->"); crate::drivers::serial::write_usize(dport as usize);
            }
            crate::drivers::serial::write_str("\n");
            drop(_line);
            if nh == NEXT_HEADER_UDP {
                let err = if icmp[1] == 4 { -111 } else { -113 }; // ECONNREFUSED / EHOSTUNREACH
                super::super::socket::socket_set_error_by_port(sport, err);
            }
        }
        ICMPV6_ECHO_REPLY => {
            let seq = u16::from_be_bytes([icmp[6], icmp[7]]);
            *LAST_ECHO6.lock() = Some((*src, seq, icmp.len()));
        }
        _ => { raw_socket_dispatch(NEXT_HEADER_ICMPV6, *src, icmp); }
    }
}
