//! Una conexión TCP: alta, opciones, envío, retransmisión, SACK y estimación del RTO.
//!
//! Separado de `net/tcp.rs` sin cambios en el código (T-265).

// Sin deuda de `// SAFETY:` (RFC-0024, regla 7; T-214): clippy vigila que siga así.
#![deny(clippy::undocumented_unsafe_blocks)]

use super::*;

impl TcpConnection {
    pub const fn new() -> Self {
        Self {
            local_ip: IpAddr::UNSPECIFIED4,
            local_port: 0,
            remote_ip: IpAddr::UNSPECIFIED4,
            remote_port: 0,
            state: TcpState::Closed,
            seq_num: 1000,
            ack_num: 0,
            remote_window: 65535,
            rx_buffer: VecDeque::new(),
            in_use: false,
            listener: None,
            accepted: false,
            syn_sent_ticks: 0,
            syn_retries: 0,
            snd_una: 1000,
            retx: VecDeque::new(),
            cwnd: 10 * TCP_MSS,   // IW10 (RFC 6928)
            ssthresh: u32::MAX,
            rto_ticks: RTO_INIT,
            srtt: 0,
            rttvar: 0,
            dup_acks: 0,
            retx_rto: 0,
            retx_fast: 0,
            rtt_samples: 0,
            sack_ok: false,
            ooo: Vec::new(),
            sack_recover: 0,
            close_ticks: 0,
            ws_ok: false, snd_wscale: 0, ts_ok: false, ts_recent: 0, ts_recent_set: false, ts_rtt_samples: 0, ts_sampled_now: false,
        }
    }

    /// Opciones de un segmento ya establecido: marca de tiempo (si se negoció) + `extra`.
    pub(super) fn seg_options(&self, extra: &[u8]) -> Vec<u8> {
        let mut v = Vec::with_capacity(12 + extra.len());
        if self.ts_ok {
            v.extend_from_slice(&[1, 1, 8, 10]);
            v.extend_from_slice(&ts_now().to_be_bytes());
            v.extend_from_slice(&self.ts_recent.to_be_bytes());
        }
        v.extend_from_slice(extra);
        v
    }

    /// [PRUEBA DE FALLOS] Duplicado del segmento con una marca de tiempo antigua.
    pub(super) fn xmit_stale_ts(&self, seq: u32, payload: &[u8]) {
        if !self.ts_ok { return; }
        let stale = ts_now().wrapping_sub(120_000);
        let mut v = Vec::with_capacity(12);
        v.extend_from_slice(&[1, 1, 8, 10]);
        v.extend_from_slice(&stale.to_be_bytes());
        v.extend_from_slice(&self.ts_recent.to_be_bytes());
        let _ = send_tcp_segment_full(self.local_ip, self.remote_ip, self.local_port, self.remote_port, seq, self.ack_num, TCP_FLAG_ACK | TCP_FLAG_PSH, payload, self.adv_window(), &v);
        { let _linea = crate::drivers::serial::block(); // [2.2.0] una sola linea en la serie
            crate::drivers::serial::write_str("[TCP-PRUEBA] duplicado con marca de tiempo antigua emitido adrede (seq=");
            crate::drivers::serial::write_usize(seq as usize);
            crate::drivers::serial::write_str(", TSval=");
            crate::drivers::serial::write_usize(stale as usize);
            crate::drivers::serial::write_str("): el receptor debe descartarlo por PAWS\n");
        }
    }

    /// Emite un segmento de esta conexión con la ventana real anunciada y las opciones negociadas.
    pub(super) fn xmit(&self, seq: u32, ack: u32, flags: u8, payload: &[u8], window: Option<u16>, extra: &[u8]) {
        let opts = self.seg_options(extra);
        let w = window.unwrap_or_else(|| self.adv_window());
        let _ = send_tcp_segment_full(self.local_ip, self.remote_ip, self.local_port, self.remote_port, seq, ack, flags, payload, w, &opts);
    }

    /// Opción SACK (RFC 2018 §3) con los bloques contiguos de la cola fuera de orden
    /// (hasta 4; el primero, el más reciente, como recomienda la RFC).
    pub(super) fn sack_option(&self, recent: Option<u32>) -> Vec<u8> {
        if !self.sack_ok || self.ooo.is_empty() { return Vec::new(); }
        let mut runs: Vec<(u32, u32)> = Vec::new();
        for (seq, d) in self.ooo.iter() {
            let end = seq.wrapping_add(d.len() as u32);
            match runs.last_mut() { Some(r) if r.1 == *seq => { r.1 = end; } _ => runs.push((*seq, end)) }
        }
        if let Some(rs) = recent { if let Some(pos) = runs.iter().position(|r| (rs.wrapping_sub(r.0) as i32) >= 0 && (r.1.wrapping_sub(rs) as i32) > 0) { let r = runs.remove(pos); runs.insert(0, r); } }
        runs.truncate(4);
        let mut o = Vec::with_capacity(4 + 8 * runs.len());
        o.push(1); o.push(1); o.push(5); o.push((2 + 8 * runs.len()) as u8);
        for (l, r) in runs { o.extend_from_slice(&l.to_be_bytes()); o.extend_from_slice(&r.to_be_bytes()); }
        o
    }

    /// Inserta un segmento futuro en la cola fuera de orden (sin solapes, ordenada).
    pub(super) fn ooo_insert(&mut self, seq: u32, data: &[u8]) -> bool {
        if data.is_empty() { return false; }
        if self.ooo.len() >= OOO_MAX_SEGS { return false; }
        let total: usize = self.ooo.iter().map(|(_, d)| d.len()).sum();
        if total + data.len() > RX_BUF_LIMIT.saturating_sub(self.rx_buffer.len()) { return false; }
        // recorte contra segmentos ya guardados (solapes parciales)
        let mut seq = seq; let mut data = data.to_vec();
        for (s, d) in self.ooo.iter() {
            let s_end = s.wrapping_add(d.len() as u32);
            let end = seq.wrapping_add(data.len() as u32);
            if (seq.wrapping_sub(*s) as i32) >= 0 && (s_end.wrapping_sub(end) as i32) >= 0 { return false; } // ya contenido
            if (seq.wrapping_sub(*s) as i32) >= 0 && (s_end.wrapping_sub(seq) as i32) > 0 { let k = s_end.wrapping_sub(seq) as usize; data.drain(..k.min(data.len())); seq = s_end; }
            else if (s.wrapping_sub(seq) as i32) > 0 && (end.wrapping_sub(*s) as i32) > 0 { let k = s.wrapping_sub(seq) as usize; data.truncate(k); }
        }
        if data.is_empty() { return false; }
        let pos = self.ooo.iter().position(|(s, _)| (s.wrapping_sub(seq) as i32) > 0).unwrap_or(self.ooo.len());
        self.ooo.insert(pos, (seq, data));
        true
    }

    /// Pasa a `rx_buffer` todo lo que la cola fuera de orden tenga contiguo a RCV.NXT.
    pub(super) fn ooo_merge(&mut self) -> usize {
        let mut merged = 0usize;
        while let Some((s, _)) = self.ooo.first() {
            let s = *s;
            if (s.wrapping_sub(self.ack_num) as i32) > 0 { break; }
            let (_, d) = self.ooo.remove(0);
            let skip = (self.ack_num.wrapping_sub(s) as usize).min(d.len());
            for &b in &d[skip..] { self.rx_buffer.push_back(b); }
            self.ack_num = self.ack_num.wrapping_add((d.len() - skip) as u32);
            merged += d.len() - skip;
        }
        merged
    }

    /// Marca como confirmados selectivamente los segmentos cubiertos por bloques SACK.
    pub(super) fn apply_sack(&mut self, blocks: &[(u32, u32)]) -> u32 {
        let mut n = 0;
        for seg in self.retx.iter_mut() {
            if seg.sacked { continue; }
            let end = seg.seq.wrapping_add(seg.data.len() as u32);
            if blocks.iter().any(|(l, r)| (seg.seq.wrapping_sub(*l) as i32) >= 0 && (r.wrapping_sub(end) as i32) >= 0) { seg.sacked = true; n += 1; }
        }
        n
    }

    /// MSS efectivo según la familia IP del par (RFC 8200: 1500 - 40 - 20).
    pub fn mss(&self) -> u32 {
        let base = match self.remote_ip { IpAddr::V6(_) => 1440, _ => TCP_MSS };
        // Las marcas de tiempo (RFC 7323 §3.1) ocupan 12 bytes de opciones en cada segmento.
        if self.ts_ok { base - 12 } else { base }
    }

    /// Bytes enviados y aún no confirmados.
    pub fn in_flight(&self) -> u32 { self.seq_num.wrapping_sub(self.snd_una) }
    /// Ventana efectiva de envío: min(cwnd, ventana anunciada por el par).
    pub fn send_window(&self) -> u32 { self.cwnd.min(self.remote_window) }

    /// Procesa el campo ACK de un segmento entrante (RFC 5681 §3.1/§3.2 y RFC 6298 §5).
    pub(super) fn process_ack(&mut self, ack: u32, seg_has_data: bool, now: u64) {
        let advanced = ack.wrapping_sub(self.snd_una) as i32;
        if advanced > 0 && (self.seq_num.wrapping_sub(ack) as i32) >= 0 {
            let acked = advanced as u32;
            // Muestra RTT (Karn: solo segmentos nunca retransmitidos)
            while let Some(f) = self.retx.front() {
                if (ack.wrapping_sub(f.seq.wrapping_add(f.data.len() as u32)) as i32) >= 0 {
                    if f.retries == 0 && !self.ts_sampled_now { let r = now.wrapping_sub(f.sent_ticks); self.update_rtt(r); }
                    self.retx.pop_front();
                } else { break; }
            }
            self.snd_una = ack;
            self.dup_acks = 0;
            if (ack.wrapping_sub(self.sack_recover) as i32) >= 0 { self.sack_recover = ack; }
            if self.cwnd < self.ssthresh { self.cwnd = self.cwnd.saturating_add(acked.min(TCP_MSS)); }      // arranque lento
            else { self.cwnd = self.cwnd.saturating_add(((TCP_MSS as u64 * TCP_MSS as u64) / self.cwnd.max(1) as u64) as u32).max(self.cwnd + 1); } // evitación
            if self.retx.is_empty() { self.rto_ticks = self.rto_from_estimators(); }
        } else if advanced == 0 && !seg_has_data && !self.retx.is_empty() {
            self.dup_acks = self.dup_acks.saturating_add(1);
            if self.dup_acks == 3 {
                // Retransmisión rápida (RFC 5681 §3.2)
                let flight = self.in_flight();
                self.ssthresh = (flight / 2).max(2 * TCP_MSS);
                self.cwnd = self.ssthresh + 3 * TCP_MSS;
                let hueco_ya_reenviado = self.retx.iter().find(|s| !s.sacked).map(|s| (self.sack_recover.wrapping_sub(s.seq) as i32) > 0).unwrap_or(false);
                if hueco_ya_reenviado {
                    crate::drivers::serial::write_str("[TCP] 3 ACK duplicados: el hueco ya fue retransmitido por SACK; no se reenvia\n");
                } else if let Some(f) = self.retx.iter_mut().find(|s| !s.sacked) {
                    f.retries = f.retries.saturating_add(1); f.sent_ticks = now;
                    let (lip, rip, lp, rp, seq, ack_n, d) = (self.local_ip, self.remote_ip, self.local_port, self.remote_port, f.seq, self.ack_num, f.data.clone());
                    self.sack_recover = seq.wrapping_add(d.len() as u32);
                    self.retx_fast += 1;
                    let _ = (lip, rip, lp, rp, ack_n); self.xmit(seq, self.ack_num, TCP_FLAG_ACK | TCP_FLAG_PSH, &d, None, &[]);
                    { let _linea = crate::drivers::serial::block(); // [2.2.0] una sola linea en la serie
                        crate::drivers::serial::write_str("[TCP] retransmision rapida tras 3 ACK duplicados (seq=");
                        crate::drivers::serial::write_usize(seq as usize);
                        crate::drivers::serial::write_str(", cwnd=");
                        crate::drivers::serial::write_usize(self.cwnd as usize);
                        crate::drivers::serial::write_str(")\n");
                    }
                }
            }
        }
    }

    /// Recuperación guiada por SACK (RFC 6675 simplificada): si hay ≥ 3
    /// segmentos confirmados selectivamente por delante del primer hueco, el
    /// hueco se da por perdido y se retransmite SOLO ese segmento (una vez
    /// hasta que avance SND.UNA o venza el RTO).
    pub(super) fn sack_retransmit(&mut self, now: u64) {
        let hole = match self.retx.iter().position(|s| !s.sacked) { Some(i) => i, None => return };
        let beyond = self.retx.iter().skip(hole + 1).filter(|s| s.sacked).count();
        if beyond < 3 { return; }
        let seq = self.retx[hole].seq;
        if (self.sack_recover.wrapping_sub(seq) as i32) > 0 { return; } // ya retransmitido en esta recuperación
        let f = &mut self.retx[hole];
        f.retries = f.retries.saturating_add(1); f.sent_ticks = now;
        let (lip, rip, lp, rp, ack_n, d) = (self.local_ip, self.remote_ip, self.local_port, self.remote_port, self.ack_num, f.data.clone());
        self.sack_recover = seq.wrapping_add(d.len() as u32);
        if self.cwnd > 2 * TCP_MSS { self.ssthresh = (self.in_flight() / 2).max(2 * TCP_MSS); self.cwnd = self.ssthresh; }
        sack_stat(4);
        let _ = (lip, rip, lp, rp, ack_n); self.xmit(seq, self.ack_num, TCP_FLAG_ACK | TCP_FLAG_PSH, &d, None, &[]);
        { let _linea = crate::drivers::serial::block(); // [2.2.0] una sola linea en la serie
            crate::drivers::serial::write_str("[TCP-SACK] retransmision selectiva del hueco (seq=");
            crate::drivers::serial::write_usize(seq as usize);
            crate::drivers::serial::write_str(", ");
            crate::drivers::serial::write_usize(d.len());
            crate::drivers::serial::write_str(" bytes) con ");
            crate::drivers::serial::write_usize(beyond);
            crate::drivers::serial::write_str(" segmentos posteriores ya confirmados por SACK; no se reenvian\n");
        }
    }

    pub(super) fn update_rtt(&mut self, r: u64) {
        if self.srtt == 0 { self.srtt = r.max(1); self.rttvar = (r / 2).max(1); }
        else {
            let diff = if self.srtt > r { self.srtt - r } else { r - self.srtt };
            self.rttvar = (3 * self.rttvar + diff) / 4;
            self.srtt = (7 * self.srtt + r) / 8;
        }
        self.rtt_samples += 1;
        self.rto_ticks = self.rto_from_estimators();
    }
    fn rto_from_estimators(&self) -> u64 {
        if self.srtt == 0 { return RTO_INIT; }
        (self.srtt + (4 * self.rttvar).max(1)).clamp(RTO_MIN, RTO_MAX)
    }
}
