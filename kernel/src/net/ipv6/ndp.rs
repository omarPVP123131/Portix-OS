//! Transmisión IPv6 sobre el e1000: suma de comprobación, NDP, DAD y Router Solicitation.
//!
//! Separado de `net/ipv6.rs` sin cambios en el código (T-265).

use super::*;

// ─────────────────────────────────────────────────────────────────────────
// [IPv6 REAL] Transmisión, NDP, ICMPv6 y SLAAC sobre el e1000
// ─────────────────────────────────────────────────────────────────────────

pub const ALL_NODES: Ipv6Addr = Ipv6Addr([0xFF, 0x02, 0,0,0,0,0,0, 0,0,0,0,0,0,0,1]);
pub const ALL_ROUTERS: Ipv6Addr = Ipv6Addr([0xFF, 0x02, 0,0,0,0,0,0, 0,0,0,0,0,0,0,2]);

/// Suma de comprobación ICMPv6/UDP/TCP con pseudo-cabecera IPv6 (RFC 8200 §8.1).
pub fn checksum_v6(src: &Ipv6Addr, dst: &Ipv6Addr, next_hdr: u8, payload: &[u8]) -> u16 {
    let mut sum: u32 = 0;
    let mut add = |b: &[u8]| { let mut i = 0; while i + 1 < b.len() { sum += ((b[i] as u32) << 8) | b[i + 1] as u32; i += 2; } if i < b.len() { sum += (b[i] as u32) << 8; } };
    add(&src.0); add(&dst.0);
    add(&(payload.len() as u32).to_be_bytes());
    add(&[0, 0, 0, next_hdr]);
    add(payload);
    while (sum >> 16) != 0 { sum = (sum & 0xFFFF) + (sum >> 16); }
    !(sum as u16)
}

/// MAC de multidifusión IPv6: 33:33 + 32 bits bajos (RFC 2464 §7).
pub(super) fn multicast_mac(dst: &Ipv6Addr) -> [u8; 6] { [0x33, 0x33, dst.0[12], dst.0[13], dst.0[14], dst.0[15]] }

/// Dirección de origen adecuada: global si el destino no es de enlace/multicast local y la tenemos.
pub fn pick_source(dst: &Ipv6Addr) -> Ipv6Addr {
    if dst.is_loopback() { return Ipv6Addr::LOOPBACK; }
    let st = IPV6_STATE.lock();
    if dst.is_link_local() || (dst.is_multicast() && dst.0[1] & 0x0F <= 2) { return st.link_local; }
    st.global_addr.unwrap_or(st.link_local)
}

/// Garantiza la autoconfiguración (RA procesado) antes de usar IPv6: si aún no
/// hay encaminador, reenvía la Router Solicitation y procesa la red hasta
/// `timeout_ticks`. Devuelve true si hay dirección global/encaminador.
pub fn ensure_configured(timeout_ticks: u64) -> bool {
    if !crate::drivers::net::nic::is_active() { return false; }
    let t0 = crate::time::pit::ticks();
    let mut solicitado = false;
    loop {
        super::super::poll();
        { let st = IPV6_STATE.lock(); if st.router.is_some() && st.tentative.is_none() { return true; } }
        if !solicitado && !link_local_tentative() { let _ = send_router_solicitation(); solicitado = true; }
        // la DAD añade hasta 1 s tras el RA: se concede ese margen
        if crate::time::pit::ticks().wrapping_sub(t0) > timeout_ticks + 2 * DAD_TICKS + 10 { return false; }
        crate::process::scheduler::wait_hlt_preemptible();
    }
}

/// Siguiente salto: vecino directo si es de enlace, multicast o está en nuestro prefijo; si no, el encaminador.
fn next_hop_v6(dst: &Ipv6Addr) -> Option<Ipv6Addr> {
    if dst.is_multicast() || dst.is_link_local() { return Some(*dst); }
    let st = IPV6_STATE.lock();
    if let Some(g) = st.global_addr { if st.prefix_len > 0 && dst.matches_prefix(&g, st.prefix_len) { return Some(*dst); } }
    st.router
}

/// Envía una trama IPv6 ya resuelta (MAC destino conocida).
/// ¿Destino local (::1 o una de nuestras direcciones unicast)?
pub fn is_local_v6(a: &Ipv6Addr) -> bool {
    if a.is_loopback() { return true; }
    let st = IPV6_STATE.lock();
    *a == st.link_local || st.global_addr == Some(*a)
}

pub(super) fn emit_ipv6(dst_mac: [u8; 6], src: &Ipv6Addr, dst: &Ipv6Addr, next_hdr: u8, hop_limit: u8, payload: &[u8]) -> Result<(), &'static str> {
    if 14 + IPV6_HEADER_LEN + payload.len() > 1514 { return Err("paquete IPv6 demasiado grande"); }
    if !dst.is_loopback() {
        let st = IPV6_STATE.lock();
        if st.ll_dad_status == 3 { return Err("IPv6 deshabilitado: direccion de enlace duplicada"); }
        if st.ll_dad_status == 1 && *src == st.link_local { return Err("direccion de enlace tentativa: aun no puede usarse como origen"); }
    }
    let my_mac = crate::drivers::net::nic::get_mac();
    if is_local_v6(dst) {
        // [LOOPBACK] la trama no sale por el e1000: se encola para `poll()`
        let mut f = Vec::with_capacity(14 + IPV6_HEADER_LEN + payload.len());
        f.extend_from_slice(&my_mac); f.extend_from_slice(&my_mac); f.extend_from_slice(&ETHERTYPE_IPV6.to_be_bytes());
        f.extend_from_slice(&[0x60, 0, 0, 0]); f.extend_from_slice(&(payload.len() as u16).to_be_bytes());
        f.push(next_hdr); f.push(hop_limit); f.extend_from_slice(&src.0); f.extend_from_slice(&dst.0); f.extend_from_slice(payload);
        return super::super::loopback_enqueue(&f);
    }
    let mut f = Vec::with_capacity(14 + IPV6_HEADER_LEN + payload.len());
    f.extend_from_slice(&dst_mac); f.extend_from_slice(&my_mac); f.extend_from_slice(&ETHERTYPE_IPV6.to_be_bytes());
    f.extend_from_slice(&[0x60, 0, 0, 0]);
    f.extend_from_slice(&(payload.len() as u16).to_be_bytes());
    f.push(next_hdr); f.push(hop_limit);
    f.extend_from_slice(&src.0); f.extend_from_slice(&dst.0);
    f.extend_from_slice(payload);
    crate::drivers::net::nic::send_packet(&f)?;
    IPV6_STATE.lock().packets_tx += 1;
    Ok(())
}

/// Neighbor Solicitation (RFC 4861 §4.3) hacia la multidifusión de nodo solicitado.
fn send_neighbor_solicitation(target: &Ipv6Addr) -> Result<(), &'static str> {
    let my_mac = crate::drivers::net::nic::get_mac();
    let src = pick_source(target);
    let dst = target.to_solicited_node_multicast();
    let mut p = Vec::with_capacity(32);
    p.extend_from_slice(&[ICMPV6_NEIGHBOR_SOLICIT, 0, 0, 0, 0, 0, 0, 0]);
    p.extend_from_slice(&target.0);
    p.push(1); p.push(1); p.extend_from_slice(&my_mac); // opción Source Link-Layer Address
    let ck = checksum_v6(&src, &dst, NEXT_HEADER_ICMPV6, &p); p[2] = (ck >> 8) as u8; p[3] = ck as u8;
    emit_ipv6(multicast_mac(&dst), &src, &dst, NEXT_HEADER_ICMPV6, 255, &p)
}

/// NS de DAD (RFC 4862 §5.4.2): origen :: (no especificado), destino el
/// multicast de nodo solicitado de la dirección tentativa, SIN opción SLLA.
pub(super) fn send_dad_solicitation(target: &Ipv6Addr) -> Result<(), &'static str> {
    let dst = target.to_solicited_node_multicast();
    let mut p = Vec::with_capacity(24);
    p.extend_from_slice(&[ICMPV6_NEIGHBOR_SOLICIT, 0, 0, 0, 0, 0, 0, 0]);
    p.extend_from_slice(&target.0);
    let ck = checksum_v6(&Ipv6Addr::UNSPECIFIED, &dst, NEXT_HEADER_ICMPV6, &p); p[2] = (ck >> 8) as u8; p[3] = ck as u8;
    let r = emit_ipv6(multicast_mac(&dst), &Ipv6Addr::UNSPECIFIED, &dst, NEXT_HEADER_ICMPV6, 255, &p);
    if r.is_ok() {
        IPV6_STATE.lock().dad_ns_tx += 1;
        { let _linea = crate::drivers::serial::block(); // [2.2.0] una sola linea en la serie
            crate::drivers::serial::write_str("[IPV6-DAD] Neighbor Solicitation (origen ::) por "); crate::drivers::serial::write_str(&target.to_string());
            crate::drivers::serial::write_str(" -> "); crate::drivers::serial::write_str(&dst.to_string()); crate::drivers::serial::write_str("; escuchando 1000 ms\n");
        }
    }
    r
}

pub(super) fn dad_duplicate(target: &Ipv6Addr, motivo: &str) {
    let mut st = IPV6_STATE.lock();
    if st.ll_dad_status == 1 && *target == st.link_local {
        // RFC 4862 §5.4.5: dirección de enlace duplicada → IPv6 deshabilitado en la interfaz.
        st.ll_dad_status = 3; st.dad_dup += 1; st.rs_pending = false;
        st.ll_dad_elapsed_ms = crate::time::pit::ticks().wrapping_sub(st.ll_dad_started) * 10;
        drop(st);
        { let _linea = crate::drivers::serial::block(); // [2.2.0] una sola linea en la serie
            crate::drivers::serial::write_str("[IPV6-DAD] direccion de ENLACE DUPLICADA "); crate::drivers::serial::write_str(&target.to_string());
            crate::drivers::serial::write_str(" ("); crate::drivers::serial::write_str(motivo); crate::drivers::serial::write_str("): IPv6 deshabilitado en la interfaz (RFC 4862 5.4.5)\n");
        }
        return;
    }
    st.tentative = None; st.dad_status = 3; st.dad_dup += 1;
    st.dad_elapsed_ms = crate::time::pit::ticks().wrapping_sub(st.dad_started) * 10;
    drop(st);
    { let _linea = crate::drivers::serial::block(); // [2.2.0] una sola linea en la serie
        crate::drivers::serial::write_str("[IPV6-DAD] direccion DUPLICADA "); crate::drivers::serial::write_str(&target.to_string());
        crate::drivers::serial::write_str(" ("); crate::drivers::serial::write_str(motivo); crate::drivers::serial::write_str("): descartada, no se configura\n");
    }
}

/// Avance de la DAD: la llama `net::poll()`. Si pasó el plazo sin NA/NS
/// conflictivos, la tentativa pasa a ser la dirección global preferida.
pub fn dad_tick() {
    // 1) DAD de la dirección de enlace
    let ll_done = {
        let mut st = IPV6_STATE.lock();
        if st.ll_dad_status == 1 && crate::time::pit::ticks().wrapping_sub(st.ll_dad_started) >= DAD_TICKS {
            st.ll_dad_status = 2; st.ll_dad_elapsed_ms = crate::time::pit::ticks().wrapping_sub(st.ll_dad_started) * 10;
            let rs = st.rs_pending; st.rs_pending = false;
            Some((st.link_local, st.ll_dad_elapsed_ms, rs))
        } else { None }
    };
    if let Some((ll, ms, rs)) = ll_done {
        crate::drivers::serial::line(format_args!("[IPV6-DAD] enlace {} verificada: sin respuesta al NS en {} ms; pasa a preferida y se emite la Router Solicitation\n",
            ll.to_string(), ms as usize));
        if rs { let _ = send_router_solicitation(); }
    }
    // 2) DAD de la dirección global (SLAAC)
    let done = {
        let mut st = IPV6_STATE.lock();
        match st.tentative {
            Some(g) if crate::time::pit::ticks().wrapping_sub(st.dad_started) >= DAD_TICKS => {
                st.tentative = None; st.global_addr = Some(g); st.dad_status = 2;
                st.dad_elapsed_ms = crate::time::pit::ticks().wrapping_sub(st.dad_started) * 10;
                Some((g, st.dad_elapsed_ms))
            }
            _ => None,
        }
    };
    if let Some((g, ms)) = done {
        crate::drivers::serial::line(format_args!("[IPV6-DAD] {} verificada: sin respuesta al NS en {} ms (sin duplicados); pasa a preferida\n",
            g.to_string(), ms as usize));
    }
}

/// ¿DAD en curso?
pub fn dad_in_progress() -> bool { let st = IPV6_STATE.lock(); st.tentative.is_some() || st.ll_dad_status == 1 }

/// Router Solicitation (RFC 4861 §4.1) a ff02::2.
pub fn send_router_solicitation() -> Result<(), &'static str> {
    let my_mac = crate::drivers::net::nic::get_mac();
    let src = IPV6_STATE.lock().link_local;
    let mut p = Vec::with_capacity(16);
    p.extend_from_slice(&[ICMPV6_ROUTER_SOLICIT, 0, 0, 0, 0, 0, 0, 0]);
    p.push(1); p.push(1); p.extend_from_slice(&my_mac);
    let ck = checksum_v6(&src, &ALL_ROUTERS, NEXT_HEADER_ICMPV6, &p); p[2] = (ck >> 8) as u8; p[3] = ck as u8;
    let r = emit_ipv6(multicast_mac(&ALL_ROUTERS), &src, &ALL_ROUTERS, NEXT_HEADER_ICMPV6, 255, &p);
    if r.is_ok() { IPV6_STATE.lock().rs_sent += 1; crate::drivers::serial::write_str("[IPV6] Router Solicitation enviada a ff02::2\n"); }
    r
}

/// Resuelve la MAC de un vecino por NDP (hasta 3 solicitudes, `timeout_ticks` cada una).
pub fn ndp_resolve(ip: &Ipv6Addr, timeout_ticks: u64) -> Option<[u8; 6]> {
    if ip.is_multicast() { return Some(multicast_mac(ip)); }
    if let Some(m) = ndp_lookup(ip) { return Some(m); }
    for _ in 0..3 {
        if send_neighbor_solicitation(ip).is_err() { return None; }
        let t0 = crate::time::pit::ticks();
        while crate::time::pit::ticks().wrapping_sub(t0) < timeout_ticks {
            // Sólo ARP/NDP: `send_tcp_segment` nos llama con TCP_TABLE tomado
            super::super::poll_arp_only();
            if let Some(m) = ndp_lookup(ip) { return Some(m); }
            unsafe { core::arch::asm!("sti; hlt; cli", options(nomem, nostack)); }
        }
    }
    None
}

/// Envía un datagrama IPv6 resolviendo el siguiente salto por NDP.
pub fn send_ipv6(dst: &Ipv6Addr, next_hdr: u8, payload: &[u8]) -> Result<(), &'static str> {
    if !crate::drivers::net::nic::is_active() { return Err(crate::drivers::net::nic::ERR_NO_NIC); }
    let src = pick_source(dst);
    if is_local_v6(dst) { return emit_ipv6([0; 6], &src, dst, next_hdr, 64, payload); }
    let hop = next_hop_v6(dst).ok_or("sin encaminador IPv6 (no se recibio Router Advertisement)")?;
    let mac = ndp_resolve(&hop, 50).ok_or("NDP sin resolver: el vecino no responde")?;
    emit_ipv6(mac, &src, dst, next_hdr, 64, payload)
}
