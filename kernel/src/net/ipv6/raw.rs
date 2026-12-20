//! Sockets IPv6 en bruto: abrir, enviar, recibir y repartir paquetes.
//!
//! Separado de `net/ipv6.rs` sin cambios en el código (T-265).

// Sin deuda de `// SAFETY:` (RFC-0024, regla 7; T-214): clippy vigila que siga así.
#![deny(clippy::undocumented_unsafe_blocks)]

use super::*;

/// Abre un socket raw para capturar e inyectar datagramas IPv6 de un protocolo específico
pub fn raw_socket_open(protocol: u8) -> u32 {
    let mut state = IPV6_STATE.lock();
    let id = state.next_raw_socket_id;
    state.next_raw_socket_id += 1;

    state.raw_sockets.push(Ipv6RawSocket {
        id,
        protocol,
        rx_queue: Vec::new(),
        filter_src: None,
        packets_sent: 0,
        packets_recv: 0,
    });

    id
}

/// Envía datos directos a través del socket raw
pub fn raw_socket_send(sock_id: u32, dst: Ipv6Addr, payload: &[u8]) -> Result<usize, &'static str> {
    let mut state = IPV6_STATE.lock();
    let proto = match state.raw_sockets.iter().find(|s| s.id == sock_id) {
        Some(s) => s.protocol,
        None => return Err("Socket raw no encontrado"),
    };

    let src = state.global_addr.unwrap_or(state.link_local);
    state.packets_tx += 1;
    if let Some(s) = state.raw_sockets.iter_mut().find(|s| s.id == sock_id) {
        s.packets_sent += 1;
    }
    drop(state);

    let _ = (src, dst, proto, payload);
    Ok(payload.len())
}

/// Lee un datagrama disponible en la cola del socket raw
pub fn raw_socket_recv(sock_id: u32) -> Option<Vec<u8>> {
    let mut state = IPV6_STATE.lock();
    let sock = state.raw_sockets.iter_mut().find(|s| s.id == sock_id)?;
    if !sock.rx_queue.is_empty() {
        sock.packets_recv += 1;
        Some(sock.rx_queue.remove(0))
    } else {
        None
    }
}

/// Distribuye un paquete entrante hacia los sockets raw registrados para ese protocolo
pub fn raw_socket_dispatch(protocol: u8, src: Ipv6Addr, packet: &[u8]) {
    let mut state = IPV6_STATE.lock();
    for sock in state.raw_sockets.iter_mut() {
        if sock.protocol == NEXT_HEADER_RAW || sock.protocol == protocol {
            if let Some(f_src) = sock.filter_src {
                if f_src != src { continue; }
            }
            if sock.rx_queue.len() < 64 {
                sock.rx_queue.push(packet.to_vec());
                sock.packets_recv += 1;
            }
        }
    }
}
