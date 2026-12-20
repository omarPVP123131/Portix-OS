//! Fragmentación y reensamblaje de paquetes IPv6 (RFC 8200 §4.5).
//!
//! Separado de `net/ipv6.rs` sin cambios en el código (T-265).

use super::*;

/// Fragmenta un paquete IPv6 grande en datagramas respetando el MTU
pub fn fragment_ipv6_packet(src: Ipv6Addr, dst: Ipv6Addr, next_hdr: u8, payload: &[u8], mtu: usize) -> Vec<Vec<u8>> {
    let mut state = IPV6_STATE.lock();
    let ident = state.next_frag_ident;
    state.next_frag_ident = state.next_frag_ident.wrapping_add(1);
    drop(state);

    let max_frag_payload = ((mtu.saturating_sub(IPV6_HEADER_LEN + 8)) / 8) * 8;
    if max_frag_payload == 0 {
        return Vec::new();
    }

    let mut fragments = Vec::new();
    let mut offset = 0usize;

    while offset < payload.len() {
        let remaining = payload.len() - offset;
        let chunk_size = remaining.min(max_frag_payload);
        let more = (offset + chunk_size) < payload.len();

        let mut pkt = Vec::with_capacity(IPV6_HEADER_LEN + 8 + chunk_size);
        
        // Cabecera IPv6 con NextHeader = Fragment (44)
        let ip_hdr = Ipv6Header::new(src, dst, NEXT_HEADER_FRAGMENT, (8 + chunk_size) as u16);
        let ip_bytes: [u8; IPV6_HEADER_LEN] = unsafe { core::mem::transmute(ip_hdr) };
        pkt.extend_from_slice(&ip_bytes);

        // Cabecera de Fragmento (8 bytes)
        let frag_hdr = Ipv6FragmentHeader::new(next_hdr, offset, more, ident);
        let frag_bytes: [u8; 8] = unsafe { core::mem::transmute(frag_hdr) };
        pkt.extend_from_slice(&frag_bytes);

        // Datos del fragmento
        pkt.extend_from_slice(&payload[offset..offset + chunk_size]);
        fragments.push(pkt);

        offset += chunk_size;
    }

    fragments
}

/// Procesa un fragmento recibido y lo une al reensamblador. Retorna Some(payload) si se completó.
pub fn process_incoming_fragment(src: Ipv6Addr, dst: Ipv6Addr, frag_hdr: &Ipv6FragmentHeader, chunk: &[u8]) -> Option<(u8, Vec<u8>)> {
    let mut state = IPV6_STATE.lock();
    state.fragments_rx += 1;
    let ident = frag_hdr.id();
    let offset = frag_hdr.offset_bytes();
    let more = frag_hdr.has_more_fragments();
    let next_proto = frag_hdr.next_header;

    let pos = state.pending_reassemblies.iter().position(|r| r.src == src && r.dst == dst && r.ident == ident);
    let r_idx = match pos {
        Some(i) => i,
        None => {
            state.pending_reassemblies.push(PendingReassembly {
                src,
                dst,
                ident,
                next_header: next_proto,
                chunks: Vec::new(),
                total_len: None,
                ticks: 0,
            });
            state.pending_reassemblies.len() - 1
        }
    };

    let r = &mut state.pending_reassemblies[r_idx];
    r.chunks.push(FragmentChunk {
        offset,
        data: chunk.to_vec(),
    });

    if !more {
        r.total_len = Some(offset + chunk.len());
    }

    // Comprobar si todos los datos están presentes contiguos desde 0 hasta total_len
    if let Some(total) = r.total_len {
        let mut full_buf = Vec::new();
        full_buf.resize(total, 0u8);
        let mut filled = vec![false; total];

        for c in &r.chunks {
            let end = (c.offset + c.data.len()).min(total);
            full_buf[c.offset..end].copy_from_slice(&c.data[..end - c.offset]);
            for i in c.offset..end {
                filled[i] = true;
            }
        }

        if filled.iter().all(|&f| f) {
            let next_h = r.next_header;
            state.pending_reassemblies.remove(r_idx);
            state.packets_reassembled += 1;
            return Some((next_h, full_buf));
        }
    }

    None
}

// ── Sockets Raw IPv6 (SOCK_RAW) ─────────────────────────────────────────────
