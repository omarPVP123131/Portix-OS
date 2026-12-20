//! Recepción de segmentos TCP: la máquina de estados de RFC 793 con SACK, ventanas y marcas de tiempo.
//!
//! Separado de `net/tcp.rs` sin cambios en el código (T-265).

// Sin deuda de `// SAFETY:` (RFC-0024, regla 7; T-214): clippy vigila que siga así.
#![deny(clippy::undocumented_unsafe_blocks)]

use super::*;

/// Manejador de paquetes TCP entrantes
pub fn handle_tcp_packet(src_ip: IpAddr, dst_ip: IpAddr, payload: &[u8]) {
    if payload.len() < 20 {
        return;
    }

    let src_port = ((payload[0] as u16) << 8) | (payload[1] as u16);
    let dst_port = ((payload[2] as u16) << 8) | (payload[3] as u16);
    let seq_num = u32::from_be_bytes([payload[4], payload[5], payload[6], payload[7]]);
    let seg_ack = u32::from_be_bytes([payload[8], payload[9], payload[10], payload[11]]);
    let data_offset = ((payload[12] >> 4) as usize) * 4;
    let flags = payload[13];
    let seg_window = ((payload[14] as u16) << 8) | (payload[15] as u16);

    if data_offset > payload.len() || data_offset < 20 {
        return;
    }
    let data = &payload[data_offset..];
    let opts = parse_options(&payload[20..data_offset]);
    let (sack_perm, sack_blocks) = (opts.sack_perm, opts.blocks);

    let mut table = TCP_TABLE.lock();
    for i in 0..MAX_TCP_CONNS {
        let conn = &mut table.conns[i];
        if !conn.in_use {
            continue;
        }

        // Caso 1: Servidor escuchando (Listen) — se atiende tras el bucle
        // para poder crear una conexión HIJA sin dejar de escuchar.
        if conn.state == TcpState::Listen { continue; }

        // Caso 2: Conexión saliente activa o establecida
        if conn.local_port == dst_port && conn.remote_port == src_port && conn.remote_ip == src_ip {
            // [CIERRE TCP] ACK acumulativo, ventana anunciada y congestión
            // para cualquier estado con datos en vuelo.
            if (flags & TCP_FLAG_ACK) != 0 && matches!(conn.state, TcpState::Established | TcpState::FinWait1 | TcpState::FinWait2 | TcpState::CloseWait | TcpState::Closing | TcpState::LastAck) {
                conn.remote_window = (seg_window as u32) << conn.snd_wscale;
                let now = crate::time::pit::ticks();
                // RTTM (RFC 7323 §4): una muestra por ACK a partir de TSecr.
                conn.ts_sampled_now = false;
                if conn.ts_ok {
                    if let Some((_, ecr)) = opts.ts {
                        if ecr != 0 && (seg_ack.wrapping_sub(conn.snd_una) as i32) > 0 {
                            let r = ts_now().wrapping_sub(ecr) as u64;
                            if r < 60_000 { conn.update_rtt(r); conn.ts_rtt_samples += 1; conn.ts_sampled_now = true; ts_stat(2); }
                        }
                    }
                }
                if !sack_blocks.is_empty() && conn.sack_ok {
                    sack_stat(3);
                    let n = conn.apply_sack(&sack_blocks);
                    for _ in 0..n { sack_stat(5); }
                }
                // RFC 6675: con SACK, la deteccion de perdida guiada por los bloques
                // tiene prioridad sobre el conteo de ACK duplicados (RFC 5681), que
                // queda como respaldo para pares sin SACK.
                if !sack_blocks.is_empty() && conn.sack_ok { conn.sack_retransmit(now); }
                conn.process_ack(seg_ack, !data.is_empty(), now);
            }
            match conn.state {
                TcpState::SynSent => {
                    if (flags & TCP_FLAG_RST) != 0 {
                        conn.state = TcpState::Closed;
                        crate::drivers::serial::write_str("[TCP] RST en SYN-SENT: conexion rechazada\n");
                        return;
                    }
                    if (flags & (TCP_FLAG_SYN | TCP_FLAG_ACK)) == (TCP_FLAG_SYN | TCP_FLAG_ACK) {
                        conn.ack_num = seq_num.wrapping_add(1);
                        conn.state = TcpState::Established;
                        conn.sack_ok = sack_perm;
                        if sack_perm { crate::drivers::serial::write_str("[TCP-SACK] el par acepta SACK (SACK-Permitted en el SYN-ACK)\n"); }
                        conn.snd_una = conn.seq_num;
                        conn.remote_window = seg_window as u32; // el SYN-ACK nunca va escalado
                        if let Some(w) = opts.wscale { conn.ws_ok = true; conn.snd_wscale = w; ts_stat(0); }
                        if let Some((v, _)) = opts.ts { conn.ts_ok = true; conn.ts_recent = v; conn.ts_recent_set = true; ts_stat(1); }
                        if conn.ws_ok || conn.ts_ok {
                            // Una sola escritura: la suite busca la línea entera (falló con KVM).
                            let ts = if conn.ts_ok { " marcas de tiempo (RTTM+PAWS)" } else { "" };
                            if conn.ws_ok {
                                crate::drivers::serial::line(format_args!("[TCP-7323] el par acepta escalado de ventana (factor del par 2^{}, local 2^1){}\n", conn.snd_wscale, ts));
                            } else {
                                crate::drivers::serial::line(format_args!("[TCP-7323] el par acepta{}\n", ts));
                            }
                        }
                        if conn.syn_retries == 0 { let r = crate::time::pit::ticks().wrapping_sub(conn.syn_sent_ticks); conn.update_rtt(r); }

                        // Responder con ACK final del 3-way handshake
                        conn.xmit(conn.seq_num, conn.ack_num, TCP_FLAG_ACK, &[], None, &[]);
                    }
                }
                TcpState::SynReceived => {
                    if (flags & TCP_FLAG_ACK) != 0 {
                        conn.state = TcpState::Established;
                        conn.snd_una = conn.seq_num;
                        conn.remote_window = (seg_window as u32) << conn.snd_wscale;
                        if let Some((v, _)) = opts.ts { if conn.ts_ok { conn.ts_recent = v; conn.ts_recent_set = true; } }
                        if conn.listener.is_some() { crate::drivers::serial::write_str("[TCP] conexion hija ESTABLISHED (3-way handshake completo)\n"); }
                        if !data.is_empty() && seq_num == conn.ack_num {
                            for &b in data { conn.rx_buffer.push_back(b); }
                            conn.ack_num = conn.ack_num.wrapping_add(data.len() as u32);
                            conn.xmit(conn.seq_num, conn.ack_num, TCP_FLAG_ACK, &[], None, &[]);
                        }
                    } else if (flags & TCP_FLAG_SYN) != 0 {
                        // SYN duplicado: repetir SYN-ACK
                        let opt = syn_options(conn.sack_ok, conn.ws_ok, if conn.ts_ok { Some(conn.ts_recent) } else { None });
                        let _ = send_tcp_segment_full(dst_ip, src_ip, conn.local_port, src_port, conn.seq_num.wrapping_sub(1), conn.ack_num, TCP_FLAG_SYN | TCP_FLAG_ACK, &[], RX_WINDOW_MAX, &opt);
                    }
                }
                TcpState::Established => {
                    // [FRENTE B] Control de secuencia RFC 793 §3.9: solo se
                    // aceptan los bytes a partir de RCV.NXT (conn.ack_num).
                    // Las retransmisiones duplicadas se recortan y los
                    // segmentos futuros (fuera de orden) se descartan
                    // re-enviando el ACK acumulativo; antes se concatenaba
                    // todo y las retransmisiones corrompian el flujo.
                    let mut data = data;
                    let mut seg_seq = seq_num;
                    // PAWS (RFC 7323 §5.3): un TSval anterior al último visto delata un
                    // segmento viejo de otra encarnación; se descarta y se repite el ACK.
                    if conn.ts_ok && conn.ts_recent_set && (flags & TCP_FLAG_RST) == 0 {
                        if let Some((v, _)) = opts.ts {
                            if (v.wrapping_sub(conn.ts_recent) as i32) < 0 {
                                ts_stat(3);
                                crate::drivers::serial::line(format_args!("[TCP-7323] PAWS: segmento con marca de tiempo antigua descartado (seq={})\n", seg_seq as usize));
                                conn.xmit(conn.seq_num, conn.ack_num, TCP_FLAG_ACK, &[], None, &[]);
                                return;
                            }
                            // Actualizar TS.Recent si el segmento no es futuro (§4.3 simplificado)
                            if (conn.ack_num.wrapping_sub(seg_seq) as i32) >= 0 { conn.ts_recent = v; }
                        }
                    }
                    if !data.is_empty() {
                        let delta = conn.ack_num.wrapping_sub(seg_seq) as i32;
                        if delta > 0 {
                            // Solape con bytes ya recibidos: recortar.
                            let skip = (delta as usize).min(data.len());
                            data = &data[skip..];
                            seg_seq = seg_seq.wrapping_add(skip as u32);
                        } else if delta < 0 {
                            // Hueco: segmento futuro. Con SACK se guarda en la cola
                            // fuera de orden y se anuncia en el ACK; sin SACK se
                            // descarta y se repite el ACK acumulativo.
                            if conn.ooo_insert(seg_seq, data) {
                                sack_stat(0);
                                { let _line = crate::drivers::serial::block(); // [2.2.0] una sola linea en la serie
                                    crate::drivers::serial::write_str(if conn.sack_ok { "[TCP-SACK] hueco de " } else { "[TCP-OOO] hueco de " });
                                    crate::drivers::serial::write_usize((-delta) as usize);
                                    crate::drivers::serial::write_str(" bytes: segmento fuera de orden guardado (seq=");
                                    crate::drivers::serial::write_usize(seg_seq as usize);
                                    crate::drivers::serial::write_str(", ");
                                    crate::drivers::serial::write_usize(data.len());
                                    crate::drivers::serial::write_str(if conn.sack_ok { " bytes); se acusa con bloque SACK\n" } else { " bytes); el par no acepta SACK: se repite el ACK acumulativo\n" });
                                }
                            } else {
                                crate::drivers::serial::write_str("[TCP] segmento fuera de orden descartado; se repite ACK\n");
                            }
                            data = &[];
                        } else if drop_hit(&DROP_RX) {
                            { let _line = crate::drivers::serial::block(); // [2.2.0] una sola linea en la serie
                                crate::drivers::serial::write_str("[TCP-PRUEBA] segmento de datos entrante descartado adrede (seq=");
                                crate::drivers::serial::write_usize(seg_seq as usize);
                                crate::drivers::serial::write_str(", ");
                                crate::drivers::serial::write_usize(data.len());
                                crate::drivers::serial::write_str(" bytes): se simula una perdida en la red\n");
                            }
                            return;
                        }
                    }
                    let mut sack_recent: Option<u32> = if !data.is_empty() { None } else { Some(seg_seq) };
                    if !data.is_empty() {
                        let free = RX_BUF_LIMIT.saturating_sub(conn.rx_buffer.len());
                        let accepted_bytes = data.len().min(free);
                        if accepted_bytes < data.len() { let mut st = RX_WND_STATS.lock(); st.2 += (data.len() - accepted_bytes) as u64; }
                        for &b in &data[..accepted_bytes] { conn.rx_buffer.push_back(b); }
                        conn.ack_num = conn.ack_num.wrapping_add(accepted_bytes as u32);
                        if !conn.ooo.is_empty() {
                            let m = conn.ooo_merge();
                            if m > 0 {
                                sack_stat(1);
                                { let _line = crate::drivers::serial::block(); // [2.2.0] una sola linea en la serie
                                    crate::drivers::serial::write_str("[TCP-SACK] hueco cerrado: ");
                                    crate::drivers::serial::write_usize(m);
                                    crate::drivers::serial::write_str(" bytes fusionados desde la cola fuera de orden (RCV.NXT=");
                                    crate::drivers::serial::write_usize(conn.ack_num as usize);
                                    crate::drivers::serial::write_str(")\n");
                                }
                            }
                        }
                        sack_recent = None;
                    }
                    if !data.is_empty() || (payload.len() > data_offset && (flags & TCP_FLAG_FIN) == 0) {
                        // Enviar ACK (acumulativo) por los datos recibidos o
                        // repetirlo ante duplicados/fuera de orden, anunciando
                        // la ventana de recepción real (espacio libre del búfer).
                        let w = conn.adv_window();
                        if w == 0 { let mut st = RX_WND_STATS.lock(); st.0 += 1; }
                        let opt = conn.sack_option(sack_recent);
                        if !opt.is_empty() { sack_stat(2); }
                        conn.xmit(conn.seq_num, conn.ack_num, TCP_FLAG_ACK, &[], Some(w), &opt);
                    }

                    let seg_end_in_order = seg_seq.wrapping_add(data.len() as u32) == conn.ack_num;
                    if (flags & TCP_FLAG_FIN) != 0 && seg_end_in_order {
                        conn.ack_num = conn.ack_num.wrapping_add(1);
                        conn.state = TcpState::CloseWait;
                        conn.xmit(conn.seq_num, conn.ack_num, TCP_FLAG_ACK, &[], None, &[]);
                    }
                }
                TcpState::FinWait1 => {
                    if (flags & TCP_FLAG_ACK) != 0 {
                        conn.state = TcpState::FinWait2;
                    }
                    if (flags & TCP_FLAG_FIN) != 0 {
                        conn.ack_num = conn.ack_num.wrapping_add(1);
                        conn.state = TcpState::TimeWait; conn.close_ticks = crate::time::pit::ticks();
                        conn.xmit(conn.seq_num, conn.ack_num, TCP_FLAG_ACK, &[], None, &[]);
                    }
                }
                TcpState::FinWait2 => {
                    if (flags & TCP_FLAG_FIN) != 0 {
                        conn.ack_num = conn.ack_num.wrapping_add(1);
                        conn.state = TcpState::TimeWait; conn.close_ticks = crate::time::pit::ticks();
                        conn.xmit(conn.seq_num, conn.ack_num, TCP_FLAG_ACK, &[], None, &[]);
                    }
                }
                TcpState::LastAck => {
                    if (flags & TCP_FLAG_ACK) != 0 {
                        conn.state = TcpState::Closed;
                        conn.in_use = false;
                    }
                }
                _ => {}
            }
            return;
        }
    }

    // [CIERRE RED] SYN hacia un puerto en escucha: nueva conexión hija en
    // SYN-RECEIVED (el `Listen` permanece), SYN-ACK real y, al llegar el ACK,
    // queda ESTABLISHED a la espera de `accept()`.
    if (flags & TCP_FLAG_SYN) != 0 && (flags & TCP_FLAG_ACK) == 0 {
        let mut listener = None;
        for i in 0..MAX_TCP_CONNS {
            if table.conns[i].in_use && table.conns[i].state == TcpState::Listen && table.conns[i].local_port == dst_port { listener = Some(i); break; }
        }
        if let Some(l) = listener {
            let pending = table.conns.iter().filter(|c| c.in_use && c.listener == Some(l) && !c.accepted).count();
            if pending >= 8 { return; } // backlog lleno: se descarta (el cliente retransmitirá)
            for i in 0..MAX_TCP_CONNS {
                if !table.conns[i].in_use {
                    let isn = 1000 + (i as u32 * 500) + (crate::time::pit::ticks() as u32).wrapping_mul(64);
                    let conn = &mut table.conns[i];
                    *conn = TcpConnection::new();
                    conn.in_use = true;
                    conn.local_ip = dst_ip; conn.local_port = dst_port;
                    conn.remote_ip = src_ip; conn.remote_port = src_port;
                    conn.listener = Some(l);
                    conn.seq_num = isn;
                    conn.ack_num = seq_num.wrapping_add(1);
                    conn.state = TcpState::SynReceived;
                    conn.sack_ok = sack_perm;
                    if let Some(w) = opts.wscale { conn.ws_ok = true; conn.snd_wscale = w; ts_stat(0); }
                    if let Some((v, _)) = opts.ts { conn.ts_ok = true; conn.ts_recent = v; conn.ts_recent_set = true; ts_stat(1); }
                    let opt = syn_options(sack_perm, conn.ws_ok, if conn.ts_ok { Some(conn.ts_recent) } else { None });
                    let _ = send_tcp_segment_full(dst_ip, src_ip, dst_port, src_port, conn.seq_num, conn.ack_num, TCP_FLAG_SYN | TCP_FLAG_ACK, &[], RX_WINDOW_MAX, &opt);
                    conn.seq_num = conn.seq_num.wrapping_add(1);
                    crate::drivers::serial::write_str("[TCP] SYN en puerto en escucha: SYN-ACK enviado (conexion hija)\n");
                    return;
                }
            }
        }
    }
}
