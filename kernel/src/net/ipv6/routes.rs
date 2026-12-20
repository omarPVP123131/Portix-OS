//! Caché de vecinos y tabla de rutas IPv6 con búsqueda del prefijo más largo.
//!
//! Separado de `net/ipv6.rs` sin cambios en el código (T-265).

// Sin deuda de `// SAFETY:` (RFC-0024, regla 7; T-214): clippy vigila que siga así.
#![deny(clippy::undocumented_unsafe_blocks)]

use super::*;

pub fn ndp_insert(ip: Ipv6Addr, mac: [u8; 6]) {
    let mut state = IPV6_STATE.lock();
    if let Some(entry) = state.ndp_cache.iter_mut().find(|e| e.ip == ip) {
        entry.mac = mac;
        entry.state = NdpState::Reachable;
        entry.updated_ticks += 1;
    } else {
        state.ndp_cache.push(NdpEntry {
            ip,
            mac,
            state: NdpState::Reachable,
            updated_ticks: 1,
        });
    }
}

pub fn ndp_lookup(ip: &Ipv6Addr) -> Option<[u8; 6]> {
    let state = IPV6_STATE.lock();
    state.ndp_cache.iter().find(|e| e.ip == *ip).map(|e| e.mac)
}

/// Añade una ruta estática a la tabla de enrutamiento
pub fn add_route(prefix: Ipv6Addr, prefix_len: u8, gateway: Option<Ipv6Addr>, metric: u32) {
    let mut state = IPV6_STATE.lock();
    state.routing_table.push(Ipv6Route {
        prefix,
        prefix_len,
        gateway,
        metric,
        is_dynamic: false,
        lifetime_secs: 0,
    });
}

/// Añade o actualiza una ruta dinámica (ej. recibida por Router Advertisements RA)
pub fn add_dynamic_route(prefix: Ipv6Addr, prefix_len: u8, gateway: Option<Ipv6Addr>, metric: u32, lifetime: u32) {
    let mut state = IPV6_STATE.lock();
    if let Some(r) = state.routing_table.iter_mut().find(|r| r.prefix == prefix && r.prefix_len == prefix_len) {
        r.gateway = gateway;
        r.metric = metric;
        r.is_dynamic = true;
        r.lifetime_secs = lifetime;
    } else {
        state.routing_table.push(Ipv6Route {
            prefix,
            prefix_len,
            gateway,
            metric,
            is_dynamic: true,
            lifetime_secs: lifetime,
        });
    }
}

/// Búsqueda de ruta por coincidencia de prefijo más largo (Longest Prefix Match - LPM)
pub fn lookup_route_lpm(dst: &Ipv6Addr) -> Option<Ipv6Route> {
    let state = IPV6_STATE.lock();
    let mut best_match: Option<Ipv6Route> = None;

    for route in &state.routing_table {
        if dst.matches_prefix(&route.prefix, route.prefix_len) {
            match &best_match {
                None => {
                    best_match = Some(route.clone());
                },
                Some(best) => {
                    if route.prefix_len > best.prefix_len ||
                       (route.prefix_len == best.prefix_len && route.metric < best.metric) {
                        best_match = Some(route.clone());
                    }
                }
            }
        }
    }
    best_match
}
