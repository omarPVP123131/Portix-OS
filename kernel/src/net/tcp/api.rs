//! Operaciones TCP para los sockets: escuchar, aceptar, conectar, enviar, recibir, cerrar y el temporizador.
//!
//! Separado de `net/tcp.rs` sin cambios en el código (T-265).

// Sin deuda de `// SAFETY:` (RFC-0024, regla 7; T-214): clippy vigila que siga así.
#![deny(clippy::undocumented_unsafe_blocks)]

use super::*;

/// [CIERRE RED] Pone un puerto en escucha (socket pasivo real).
pub fn tcp_listen(local_port: u16) -> Result<usize, i32> {
    let mut table = TCP_TABLE.lock();
    for i in 0..MAX_TCP_CONNS {
        if table.conns[i].in_use && table.conns[i].state == TcpState::Listen && table.conns[i].local_port == local_port { return Err(-98); } // EADDRINUSE
    }
    for i in 0..MAX_TCP_CONNS {
        if !table.conns[i].in_use {
            let conn = &mut table.conns[i];
            *conn = TcpConnection::new();
            conn.in_use = true; conn.local_ip = IpAddr::V4(get_ip()); conn.local_port = local_port; conn.state = TcpState::Listen;
            return Ok(i);
        }
    }
    Err(-24)
}

/// [CIERRE RED] Entrega una conexión hija ya establecida del `Listen` dado.
pub fn tcp_accept(listener: usize) -> Option<(usize, IpAddr, u16)> {
    let mut table = TCP_TABLE.lock();
    for i in 0..MAX_TCP_CONNS {
        let c = &mut table.conns[i];
        if c.in_use && c.listener == Some(listener) && !c.accepted && c.state == TcpState::Established {
            c.accepted = true;
            return Some((i, c.remote_ip, c.remote_port));
        }
    }
    None
}

/// [CIERRE RED] Espera (procesando la red) hasta que haya una conexión que
/// aceptar o venza el plazo (0 = sin plazo).
pub fn tcp_wait_accept(listener: usize, timeout_ticks: u64) -> Option<(usize, IpAddr, u16)> {
    let start = crate::time::pit::ticks();
    loop {
        super::super::poll();
        if let Some(r) = tcp_accept(listener) { return Some(r); }
        if timeout_ticks != 0 && crate::time::pit::ticks().wrapping_sub(start) > timeout_ticks { return None; }
        crate::process::scheduler::wait_hlt_preemptible();
    }
}

/// Abre una conexión TCP activa
pub fn tcp_connect(remote_ip: IpAddr, remote_port: u16, local_port: u16) -> Result<usize, i32> {
    // [IPv6 REAL] antes de elegir la dirección de origen hay que tener el RA
    // procesado (dirección global SLAAC + encaminador); sin él, -ENETUNREACH.
    if let IpAddr::V6(d) = remote_ip {
        if !d.is_link_local() && !crate::net::ipv6::is_local_v6(&d) && !crate::net::ipv6::ensure_configured(100) {
            crate::drivers::serial::write_str("[TCP] IPv6 sin autoconfigurar (sin Router Advertisement): red inalcanzable\n");
            return Err(-101);
        }
    }
    let mut table = TCP_TABLE.lock();
    for i in 0..MAX_TCP_CONNS {
        if !table.conns[i].in_use {
            let conn = &mut table.conns[i];
            // [CIERRE TCP] Estado limpio: una ranura reutilizada arrastraba la
            // cola de retransmision, cwnd y RTO de la conexion anterior y el
            // temporizador la abortaba ("tras 8 retransmisiones") al conectar.
            *conn = TcpConnection::new();
            conn.in_use = true;
            conn.local_ip = match remote_ip { IpAddr::V4(d) => IpAddr::V4(if d[0] == 127 { d } else { get_ip() }), IpAddr::V6(d) => IpAddr::V6(crate::net::ipv6::pick_source(&d)) };
            conn.local_port = local_port;
            conn.remote_ip = remote_ip;
            conn.remote_port = remote_port;
            conn.state = TcpState::SynSent;
            conn.seq_num = 1000 + (i as u32 * 500);
            conn.snd_una = conn.seq_num;
            conn.ack_num = 0;

            // Enviar SYN inicial (ofrece SACK-Permitted, RFC 2018 §2)
            let _ = send_tcp_segment_full(conn.local_ip, remote_ip, local_port, remote_port, conn.seq_num, 0, TCP_FLAG_SYN, &[], RX_WINDOW_MAX, &syn_options(true, true, Some(0)));
            conn.seq_num = conn.seq_num.wrapping_add(1);
            conn.syn_sent_ticks = crate::time::pit::ticks();
            conn.syn_retries = 0;
            // [FRENTE B] Se queda en SYN-SENT: `tcp_wait_established` (llamado
            // por sys_connect) procesa la red hasta recibir el SYN-ACK real.
            // Antes se marcaba Established al instante y los datos salian con
            // ACK=0: el servidor los descartaba y "curl" fingia la descarga
            // leyendo /var/pkg/repo.
            return Ok(i);
        }
    }
    Err(-24) // -EMFILE
}

/// [FRENTE B] Estado actual de una conexión (para esperas en el despachador).
pub fn tcp_state(conn_id: usize) -> Option<TcpState> {
    let table = TCP_TABLE.lock();
    if conn_id >= MAX_TCP_CONNS || !table.conns[conn_id].in_use { return None; }
    Some(table.conns[conn_id].state)
}

/// [FRENTE B] Procesa la red hasta que la conexión queda establecida o vence
/// el plazo (en ticks del PIT). Devuelve Ok(()) o Err(-110 ETIMEDOUT).
pub fn tcp_wait_established(conn_id: usize, timeout_ticks: u64) -> Result<(), i32> {
    let start = crate::time::pit::ticks();
    loop {
        super::super::poll();
        match tcp_state(conn_id) {
            Some(TcpState::Established) => return Ok(()),
            Some(TcpState::SynSent) => { tcp_retransmit_syn_if_due(conn_id); }
            Some(_) | None => return Err(-111), // ECONNREFUSED / cerrada
        }
        if crate::time::pit::ticks().wrapping_sub(start) > timeout_ticks {
            tcp_abort(conn_id);
            return Err(-110);
        }
        crate::process::scheduler::wait_hlt_preemptible();
    }
}

/// [CIERRE RED] Retransmite el SYN si venció el RTO (0,5 s, 1 s, 2 s, …; RFC 6298
/// con backoff exponencial). Devuelve true si se retransmitió.
pub fn tcp_retransmit_syn_if_due(conn_id: usize) -> bool {
    let mut table = TCP_TABLE.lock();
    if conn_id >= MAX_TCP_CONNS || !table.conns[conn_id].in_use { return false; }
    let now = crate::time::pit::ticks();
    let conn = &mut table.conns[conn_id];
    if conn.state != TcpState::SynSent { return false; }
    let rto = 50u64 << conn.syn_retries.min(6); // ticks de 10 ms
    if now.wrapping_sub(conn.syn_sent_ticks) < rto { return false; }
    conn.syn_retries += 1;
    conn.syn_sent_ticks = now;
    let (lip, rip, lp, rp, seq, retries) = (conn.local_ip, conn.remote_ip, conn.local_port, conn.remote_port, conn.seq_num.wrapping_sub(1), conn.syn_retries);
    drop(table); // el envio puede necesitar ARP (poll -> handle_tcp_packet -> TCP_TABLE)
    let _ = send_tcp_segment_full(lip, rip, lp, rp, seq, 0, TCP_FLAG_SYN, &[], RX_WINDOW_MAX, &syn_options(true, true, Some(0)));
    crate::drivers::serial::line(format_args!("[TCP] SYN retransmitido (intento {}, RTO {} ms)\n", retries as usize, (rto * 10) as usize));
    true
}

/// [CIERRE RED] Instantánea de las conexiones para la consola.
pub struct TcpInfo { pub id: usize, pub state: TcpState, pub local_ip: IpAddr, pub local_port: u16, pub remote_ip: IpAddr, pub remote_port: u16,
    pub rx: usize, pub syn_retries: u8, pub cwnd: u32, pub ssthresh: u32, pub rto_ms: u64, pub srtt_ms: u64, pub in_flight: u32, pub retx_rto: u32, pub retx_fast: u32, pub rtt_samples: u32, pub rwnd: u32, pub adv_wnd: u32, pub ws_ok: bool, pub ts_ok: bool }

pub fn tcp_snapshot() -> alloc::vec::Vec<TcpInfo> {
    let table = TCP_TABLE.lock();
    let mut v = alloc::vec::Vec::new();
    for (i, c) in table.conns.iter().enumerate() {
        if c.in_use { v.push(TcpInfo { id: i, state: c.state, local_ip: c.local_ip, local_port: c.local_port, remote_ip: c.remote_ip, remote_port: c.remote_port,
            rx: c.rx_buffer.len(), syn_retries: c.syn_retries, cwnd: c.cwnd, ssthresh: c.ssthresh, rto_ms: c.rto_ticks * 10, srtt_ms: c.srtt * 10, in_flight: c.in_flight(),
            retx_rto: c.retx_rto, retx_fast: c.retx_fast, rtt_samples: c.rtt_samples, rwnd: c.remote_window, adv_wnd: c.adv_bytes() as u32, ws_ok: c.ws_ok, ts_ok: c.ts_ok }); }
    }
    v
}

/// Estadísticas globales acumuladas (incluye conexiones ya cerradas).
pub fn tcp_global_stats() -> (u32, u32) { let s = TCP_STATS.lock(); (s.0, s.1) }
static TCP_STATS: crate::arch::Spinlock<(u32, u32)> = crate::arch::Spinlock::new((0, 0));

/// [FRENTE B] Libera una conexión sin ceremonia (plazo vencido).
pub fn tcp_abort(conn_id: usize) {
    let mut table = TCP_TABLE.lock();
    if conn_id < MAX_TCP_CONNS {
        let c = &mut table.conns[conn_id];
        { let mut g = TCP_STATS.lock(); g.0 += c.retx_rto; g.1 += c.retx_fast; }
        c.state = TcpState::Closed;
        c.in_use = false;
        c.rx_buffer.clear(); c.ooo.clear();
        c.retx.clear();
    }
}

/// Envía datos por una conexión TCP establecida.
///
/// [CIERRE TCP] Segmenta a MSS, respeta min(cwnd, ventana del par), guarda
/// cada segmento en la cola de retransmisión y, si la ventana está llena,
/// procesa la red (ACKs, RTO) hasta que haya hueco (plazo 15 s).
pub fn tcp_send(conn_id: usize, data: &[u8]) -> Result<usize, i32> {
    let mut sent = 0usize;
    let start = crate::time::pit::ticks();
    while sent < data.len() {
        let mut table = TCP_TABLE.lock();
        if conn_id >= MAX_TCP_CONNS || !table.conns[conn_id].in_use { return Err(-9); }
        let conn = &mut table.conns[conn_id];
        // MSS efectivo: la cabecera IPv6 (40 B) deja 1440 B de carga en una trama de
        // 1500 B. Antes se troceaba siempre a 1460 y los segmentos llenos sobre IPv6
        // (1534 B de trama) se descartaban al emitir: toda transferencia grande por
        // IPv6 de salida se atascaba en el RTO.
        let chunk_len = (data.len() - sent).min(conn.mss() as usize);
        if conn.state != TcpState::Established && conn.state != TcpState::CloseWait {
            if sent > 0 { return Ok(sent); }
            return Err(if conn.state == TcpState::Closed { -32 } else { -107 }); // EPIPE / ENOTCONN
        }
        let window = conn.send_window();
        if conn.in_flight().saturating_add(chunk_len as u32) <= window.max(TCP_MSS) || conn.retx.is_empty() {
            let chunk = &data[sent..sent + chunk_len];
            let seq = conn.seq_num;
            let now = crate::time::pit::ticks();
            conn.retx.push_back(RetxSeg { seq, data: chunk.to_vec(), sent_ticks: now, retries: 0, sacked: false });
            conn.seq_num = conn.seq_num.wrapping_add(chunk_len as u32);
            let (lip, rip, lp, rp, ack) = (conn.local_ip, conn.remote_ip, conn.local_port, conn.remote_port, conn.ack_num);
            if drop_hit(&DROP_TX) {
                { let _line = crate::drivers::serial::block(); // [2.2.0] una sola linea en la serie
                    crate::drivers::serial::write_str("[TCP-TEST] segmento de datos saliente NO enviado adrede (seq=");
                    crate::drivers::serial::write_usize(seq as usize);
                    crate::drivers::serial::write_str(", ");
                    crate::drivers::serial::write_usize(chunk_len);
                    crate::drivers::serial::write_str(" bytes): queda en la cola de retransmision\n");
                }
            } else {
                if drop_hit(&STALE_TS) { conn.xmit_stale_ts(seq, chunk); }
                let _ = (lip, rip, lp, rp, ack); conn.xmit(seq, conn.ack_num, TCP_FLAG_ACK | TCP_FLAG_PSH, chunk, None, &[]);
            }
            sent += chunk_len;
            continue;
        }
        drop(table);
        // Ventana llena: esperar ACKs (la red se procesa aquí, incluido el RTO)
        if crate::time::pit::ticks().wrapping_sub(start) > 1500 { return if sent > 0 { Ok(sent) } else { Err(-11) }; }
        super::super::poll();
        crate::process::scheduler::wait_hlt_preemptible();
    }
    Ok(sent)
}

/// [CIERRE TCP] Temporizador de retransmisión (RFC 6298 §5): se invoca desde
/// `net::poll()`. Al vencer el RTO se reenvía el segmento más antiguo, se
/// duplica el RTO (backoff) y se reinicia el arranque lento (RFC 5681 §3.1).
pub fn tcp_timer() {
    let now = crate::time::pit::ticks();
    let mut pending: Vec<(IpAddr, IpAddr, u16, u16, u32, u32, Vec<u8>, u16, Vec<u8>)> = Vec::new();
    {
        let mut table = TCP_TABLE.lock();
        for i in 0..MAX_TCP_CONNS {
            let conn = &mut table.conns[i];
            if !conn.in_use { continue; }
            // Expiración de TIME-WAIT (2·MSL) y de conexiones huérfanas en cierre.
            let age = now.wrapping_sub(conn.close_ticks);
            let expired = match conn.state {
                TcpState::TimeWait => age >= TIME_WAIT_TICKS,
                TcpState::FinWait1 | TcpState::FinWait2 | TcpState::Closing | TcpState::LastAck => age >= ORPHAN_TICKS,
                _ => false,
            };
            if expired {
                conn.in_use = false; conn.state = TcpState::Closed; conn.retx.clear(); conn.rx_buffer.clear(); conn.ooo.clear();
                continue;
            }
            if conn.retx.is_empty() { continue; }
            let rto = conn.rto_ticks;
            let due = match conn.retx.front() { Some(f) => now.wrapping_sub(f.sent_ticks) >= rto, None => false };
            if !due { continue; }
            let flight = conn.in_flight();
            let retries = conn.retx.front().map(|f| f.retries).unwrap_or(0);
            if retries >= MAX_DATA_RETRIES {
                crate::drivers::serial::write_str("[TCP] conexion abortada: datos sin confirmar tras 8 retransmisiones\n");
                conn.state = TcpState::Closed; conn.retx.clear();
                continue;
            }
            conn.ssthresh = (flight / 2).max(2 * TCP_MSS);
            conn.cwnd = TCP_MSS;
            conn.rto_ticks = (rto * 2).min(RTO_MAX);
            conn.retx_rto += 1;
            conn.dup_acks = 0;
            let (lip, rip, lp, rp, ack_n) = (conn.local_ip, conn.remote_ip, conn.local_port, conn.remote_port, conn.ack_num);
            if let Some(f) = conn.retx.front_mut() {
                f.retries += 1; f.sent_ticks = now;
                { let _line = crate::drivers::serial::block(); // [2.2.0] una sola linea en la serie
                    crate::drivers::serial::write_str("[TCP] datos retransmitidos por RTO (seq=");
                    crate::drivers::serial::write_usize(f.seq as usize);
                    crate::drivers::serial::write_str(", ");
                    crate::drivers::serial::write_usize(f.data.len());
                    crate::drivers::serial::write_str(" bytes, intento ");
                    crate::drivers::serial::write_usize(f.retries as usize);
                    crate::drivers::serial::write_str(", RTO ");
                    crate::drivers::serial::write_usize((rto * 10) as usize);
                    crate::drivers::serial::write_str(" ms, cwnd=1 MSS, ssthresh=");
                    crate::drivers::serial::write_usize(conn.ssthresh as usize);
                    crate::drivers::serial::write_str(")\n");
                }
                let (fs, fd) = (f.seq, f.data.clone());
                pending.push((lip, rip, lp, rp, fs, ack_n, fd, conn.adv_window(), conn.seg_options(&[])));
            }
        }
    }
    for (lip, rip, lp, rp, seq, ack, d, w, o) in pending { let _ = send_tcp_segment_full(lip, rip, lp, rp, seq, ack, TCP_FLAG_ACK | TCP_FLAG_PSH, &d, w, &o); }
}

/// Lee datos del buffer de recepción TCP
pub fn tcp_recv(conn_id: usize, buf: &mut [u8]) -> Result<usize, i32> {
    let mut table = TCP_TABLE.lock();
    if conn_id >= MAX_TCP_CONNS || !table.conns[conn_id].in_use {
        return Err(-9); // -EBADF
    }
    let conn = &mut table.conns[conn_id];
    if conn.rx_buffer.is_empty() {
        if conn.state == TcpState::CloseWait || conn.state == TcpState::Closed {
            return Ok(0); // EOF
        }
        return Err(-11); // -EAGAIN
    }

    let before = RX_BUF_LIMIT.saturating_sub(conn.rx_buffer.len()); // libre SIN topar (ver nota en 2)
    let field_before = conn.adv_window();
    let count = buf.len().min(conn.rx_buffer.len());
    for i in 0..count {
        if let Some(b) = conn.rx_buffer.pop_front() {
            buf[i] = b;
        }
    }
    // Actualización de ventana (RFC 9293 §3.8.6.2): se avisa al emisor cuando
    // la lectura reabre la ventana. Tres casos (defecto #7):
    //  1) reabrir una ventana casi cerrada (antes < 1 MSS y ahora ≥ 1 MSS);
    //  2) drenaje de ≥ 1 MSS de golpe aunque la ventana no estuviera cerrada — con el espacio libre sin topar: adv_bytes() topa a 64 KiB (campo de 16 bits) y enmascaraba el drenaje bajo el tope (medido: tras el flush de doorbells el emisor se detiene con ventana <1 MSS pero >0, sin tocar los contadores);
    //  3) el campo de cable era 0 y ahora admite algo: con escalado
    //     (RCV_WSCALE=1), libre=1 ⇒ campo=0, y la regla (1) sola no se
    //     disparaba si la lectura dejaba menos de 1 MSS libre — punto muerto
    //     permanente si además se perdía el único ACK de actualización (no hay
    //     temporizador de persistencia propio; la recuperación dependía de las
    //     sondas del par).
    let after = RX_BUF_LIMIT.saturating_sub(conn.rx_buffer.len());
    let field_after = conn.adv_window();
    let reopens = before < TCP_MSS as usize && after >= TCP_MSS as usize;
    let large_drain = after.saturating_sub(before) >= TCP_MSS as usize;
    let field_was_zero = field_before == 0 && field_after > 0;
    if conn.state == TcpState::Established && (reopens || large_drain || field_was_zero) {
        { let mut st = RX_WND_STATS.lock(); st.1 += 1; }
        conn.xmit(conn.seq_num, conn.ack_num, TCP_FLAG_ACK, &[], None, &[]);
    }
    Ok(count)
}

/// Cierra una conexión TCP
pub fn tcp_close(conn_id: usize) {
    let mut table = TCP_TABLE.lock();
    if conn_id < MAX_TCP_CONNS && table.conns[conn_id].in_use {
        let conn = &mut table.conns[conn_id];
        { let mut g = TCP_STATS.lock(); g.0 += conn.retx_rto; g.1 += conn.retx_fast; conn.retx_rto = 0; conn.retx_fast = 0; }
        if conn.ts_ok && conn.ws_ok && conn.ts_rtt_samples > 0 {
            crate::drivers::serial::line(format_args!("[TCP-7323] cierre con marcas de tiempo verificadas: {} muestras RTT por TSecr, ventana del par escalada (2^{}) = {} bytes\n",
                conn.ts_rtt_samples as usize, conn.snd_wscale as usize, conn.remote_window as usize));
        }
        if conn.state == TcpState::Established || conn.state == TcpState::CloseWait {
            // Cierre activo (FIN-WAIT-1) o pasivo tras el FIN del par (LAST-ACK).
            // Antes, en CLOSE-WAIT se liberaba la ranura SIN enviar FIN: el par se
            // quedaba en FIN-WAIT-2 para siempre (visible en el bucle local, donde
            // el par es esta misma pila, y en el anfitrión como huérfanas).
            conn.state = if conn.state == TcpState::Established { TcpState::FinWait1 } else { TcpState::LastAck };
            conn.close_ticks = crate::time::pit::ticks();
            conn.xmit(conn.seq_num, conn.ack_num, TCP_FLAG_FIN | TCP_FLAG_ACK, &[], None, &[]);
            conn.seq_num = conn.seq_num.wrapping_add(1);
        } else {
            conn.state = TcpState::Closed;
            conn.in_use = false;
            conn.retx.clear();
        }
    }
}
