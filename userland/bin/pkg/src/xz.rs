//! [T-004] Descompresor XZ / LZMA2 en Rust puro (`no_std` + `alloc`), sin
//! dependencias. Lo necesita `pkg` para los `.deb` de Debian (`data.tar.xz`,
//! `control.tar.xz`). Implementa el contenedor `.xz` (cabecera, bloques con
//! filtro LZMA2 único, comprobación CRC32/CRC64/SHA-256 o ninguna, índice y
//! pie) y el decodificador LZMA completo (codificador de rango, estados,
//! literales, coincidencias, repeticiones y ranuras de distancia).
//!
//! Diseñado para flujo: `Xz::new(entrada)` y `leer(&mut buf)` devuelve datos
//! descomprimidos según se van produciendo; la ventana del diccionario es el
//! único búfer grande (tamaño fijado por el propio flujo, ≤ 64 MiB aceptado).

use alloc::vec::Vec;

// ───────────────────────── CRC ─────────────────────────
fn crc32(data: &[u8], ini: u32) -> u32 {
    let mut c = !ini;
    for &b in data {
        c ^= b as u32;
        for _ in 0..8 { c = if c & 1 != 0 { (c >> 1) ^ 0xEDB8_8320 } else { c >> 1 }; }
    }
    !c
}
fn crc64(data: &[u8], ini: u64) -> u64 {
    let mut c = !ini;
    for &b in data {
        c ^= b as u64;
        for _ in 0..8 { c = if c & 1 != 0 { (c >> 1) ^ 0xC96C_5795_D787_0F42 } else { c >> 1 }; }
    }
    !c
}

// ───────────────────────── Codificador de rango ─────────────────────────
const TOP: u32 = 1 << 24;
const MODEL_BITS: u32 = 11;
const MODEL_BIT_TOTAL: u16 = 1 << MODEL_BITS;
const MOVE_BITS: u32 = 5;

struct RangeDecoder<'a> {
    data: &'a [u8],
    pos: usize,
    range: u32,
    code: u32,
}

impl<'a> RangeDecoder<'a> {
    fn new(data: &'a [u8]) -> Result<Self, &'static str> {
        if data.len() < 5 || data[0] != 0 { return Err("xz: cabecera del codificador de rango"); }
        let code = u32::from_be_bytes([data[1], data[2], data[3], data[4]]);
        Ok(RangeDecoder { data, pos: 5, range: 0xFFFF_FFFF, code })
    }
    #[inline] fn byte(&mut self) -> u8 {
        let b = if self.pos < self.data.len() { self.data[self.pos] } else { 0 };
        self.pos += 1; b
    }
    #[inline] fn normalize(&mut self) {
        if self.range < TOP { self.range <<= 8; self.code = (self.code << 8) | self.byte() as u32; }
    }
    #[inline] fn bit(&mut self, p: &mut u16) -> u32 {
        self.normalize();
        let bound = (self.range >> MODEL_BITS) * (*p as u32);
        if self.code < bound {
            self.range = bound;
            *p += (MODEL_BIT_TOTAL - *p) >> MOVE_BITS;
            0
        } else {
            self.range -= bound; self.code -= bound;
            *p -= *p >> MOVE_BITS;
            1
        }
    }
    #[inline] fn direct(&mut self, n: u32) -> u32 {
        let mut r = 0u32;
        for _ in 0..n {
            self.normalize();
            self.range >>= 1;
            self.code = self.code.wrapping_sub(self.range);
            let t = 0u32.wrapping_sub(self.code >> 31); // 0xFFFFFFFF si hubo acarreo
            self.code = self.code.wrapping_add(self.range & t);
            r = (r << 1).wrapping_add(t.wrapping_add(1));
        }
        r
    }
    fn bit_tree(&mut self, probs: &mut [u16], bits: u32) -> u32 {
        let mut m = 1u32;
        for _ in 0..bits { m = (m << 1) | self.bit(&mut probs[m as usize]); }
        m - (1 << bits)
    }
    fn reverse_bit_tree(&mut self, probs: &mut [u16], bits: u32) -> u32 {
        let mut m = 1u32; let mut r = 0u32;
        // índice m-1: el nodo 1 del árbol ocupa la posición 0 del segmento
        for i in 0..bits { let b = self.bit(&mut probs[m as usize - 1]); m = (m << 1) | b; r |= b << i; }
        r
    }
    fn finished(&self) -> bool { self.code == 0 }
}

// ───────────────────────── Decodificador LZMA ─────────────────────────
const STATES: usize = 12;
const POS_BITS_MAX: u32 = 4;
const LEN_LOW_BITS: u32 = 3; const LEN_MID_BITS: u32 = 3; const LEN_HIGH_BITS: u32 = 8;
const LEN_LOW: usize = 1 << LEN_LOW_BITS; const LEN_MID: usize = 1 << LEN_MID_BITS; const LEN_HIGH: usize = 1 << LEN_HIGH_BITS;
const DIST_STATES: usize = 4; const DIST_SLOT_BITS: u32 = 6; const DIST_SLOTS: usize = 1 << DIST_SLOT_BITS;
const DIST_MODEL_START: u32 = 4; const DIST_MODEL_END: u32 = 14; const FULL_DISTANCES: usize = 1 << (DIST_MODEL_END / 2);
const ALIGN_BITS: u32 = 4; const ALIGN_SIZE: usize = 1 << ALIGN_BITS;
const MATCH_LEN_MIN: u32 = 2;

struct LenDecoder { choice: u16, choice2: u16, low: [[u16; LEN_LOW]; 1 << POS_BITS_MAX], mid: [[u16; LEN_MID]; 1 << POS_BITS_MAX], high: [u16; LEN_HIGH] }
impl LenDecoder {
    fn new() -> Self { LenDecoder { choice: 1024, choice2: 1024, low: [[1024; LEN_LOW]; 16], mid: [[1024; LEN_MID]; 16], high: [1024; LEN_HIGH] } }
    fn reset(&mut self) { *self = Self::new(); }
    fn decode(&mut self, rc: &mut RangeDecoder, pos_state: usize) -> u32 {
        if rc.bit(&mut self.choice) == 0 { return MATCH_LEN_MIN + rc.bit_tree(&mut self.low[pos_state], LEN_LOW_BITS); }
        if rc.bit(&mut self.choice2) == 0 { return MATCH_LEN_MIN + LEN_LOW as u32 + rc.bit_tree(&mut self.mid[pos_state], LEN_MID_BITS); }
        MATCH_LEN_MIN + (LEN_LOW + LEN_MID) as u32 + rc.bit_tree(&mut self.high, LEN_HIGH_BITS)
    }
}

pub struct Lzma {
    // propiedades
    lc: u32, lp: u32, pb: u32,
    // estado
    state: usize, rep: [u32; 4],
    is_match: [[u16; 1 << POS_BITS_MAX]; STATES], is_rep: [u16; STATES], is_rep0: [u16; STATES], is_rep1: [u16; STATES], is_rep2: [u16; STATES],
    is_rep0_long: [[u16; 1 << POS_BITS_MAX]; STATES],
    dist_slot: [[u16; DIST_SLOTS]; DIST_STATES], dist_special: [u16; FULL_DISTANCES - DIST_MODEL_END as usize], dist_align: [u16; ALIGN_SIZE],
    len_match: LenDecoder, len_rep: LenDecoder,
    literal: Vec<u16>, // 0x300 << (lc+lp)
    // diccionario circular
    dic: Vec<u8>, dic_pos: usize, dict_full: usize,
    /// bytes producidos en el trozo actual (se entregan al terminar el trozo)
    output: Vec<u8>,
    total: u64,
}

impl Lzma {
    fn new(dic_tam: usize) -> Self {
        let mut l = Lzma {
            lc: 0, lp: 0, pb: 0, state: 0, rep: [0; 4],
            is_match: [[1024; 16]; STATES], is_rep: [1024; STATES], is_rep0: [1024; STATES], is_rep1: [1024; STATES], is_rep2: [1024; STATES],
            is_rep0_long: [[1024; 16]; STATES],
            dist_slot: [[1024; DIST_SLOTS]; DIST_STATES], dist_special: [1024; FULL_DISTANCES - DIST_MODEL_END as usize], dist_align: [1024; ALIGN_SIZE],
            len_match: LenDecoder::new(), len_rep: LenDecoder::new(), literal: Vec::new(),
            dic: Vec::new(), dic_pos: 0, dict_full: 0, output: Vec::new(), total: 0,
        };
        l.dic.resize(dic_tam.max(4096), 0);
        l
    }
    fn set_properties(&mut self, p: u8) -> Result<(), &'static str> {
        if p >= 9 * 5 * 5 { return Err("xz: propiedades LZMA"); }
        let mut p = p as u32;
        self.lc = p % 9; p /= 9; self.lp = p % 5; self.pb = p / 5;
        if self.lc + self.lp > 4 { return Err("xz: lc+lp > 4"); }
        self.literal.clear();
        self.literal.resize(0x300usize << (self.lc + self.lp), 1024);
        Ok(())
    }
    fn reset_state(&mut self) {
        self.state = 0; self.rep = [0; 4];
        self.is_match = [[1024; 16]; STATES]; self.is_rep = [1024; STATES]; self.is_rep0 = [1024; STATES]; self.is_rep1 = [1024; STATES]; self.is_rep2 = [1024; STATES];
        self.is_rep0_long = [[1024; 16]; STATES];
        self.dist_slot = [[1024; DIST_SLOTS]; DIST_STATES]; self.dist_special = [1024; FULL_DISTANCES - DIST_MODEL_END as usize]; self.dist_align = [1024; ALIGN_SIZE];
        self.len_match.reset(); self.len_rep.reset();
        for p in self.literal.iter_mut() { *p = 1024; }
    }
    #[inline] fn dic_byte(&self, dist: usize) -> u8 {
        let mut i = self.dic_pos as isize - dist as isize - 1;
        if i < 0 { i += self.dic.len() as isize; }
        self.dic[i as usize]
    }
    #[inline] fn dic_push(&mut self, b: u8) {
        self.dic[self.dic_pos] = b;
        self.dic_pos += 1;
        if self.dic_pos == self.dic.len() { self.dic_pos = 0; }
        if self.dict_full < self.dic.len() { self.dict_full += 1; }
        self.output.push(b);
        self.total += 1;
    }

    /// Decodifica `sin_comprimir` bytes del trozo actual.
    fn decode(&mut self, rc: &mut RangeDecoder, uncompressed: usize) -> Result<(), &'static str> {
        let end = self.total + uncompressed as u64;
        let pb_mask = (1u32 << self.pb) - 1;
        let lp_mask = (1u32 << self.lp) - 1;
        while self.total < end {
            let pos_state = (self.total as u32 & pb_mask) as usize;
            if rc.bit(&mut self.is_match[self.state][pos_state]) == 0 {
                // literal
                let prev = if self.total > 0 { self.dic_byte(0) } else { 0 };
                let lit_state = (((self.total as u32 & lp_mask) << self.lc) + ((prev as u32) >> (8 - self.lc))) as usize;
                let base = 0x300 * lit_state;
                let match_byte0 = if self.state >= 7 { self.dic_byte(self.rep[0] as usize) as u32 } else { 0 };
                let probs = &mut self.literal[base..base + 0x300];
                let mut sym = 1u32;
                if self.state < 7 {
                    while sym < 0x100 { sym = (sym << 1) | rc.bit(&mut probs[sym as usize]); }
                } else {
                    let mut match_byte = match_byte0;
                    let mut offs = 0x100u32;
                    while sym < 0x100 {
                        match_byte <<= 1;
                        let match_bit = match_byte & offs;
                        let bit = rc.bit(&mut probs[(offs + match_bit + sym) as usize]);
                        sym = (sym << 1) | bit;
                        if bit != 0 { offs &= match_bit; } else { offs &= !match_bit; }
                    }
                }
                self.dic_push(sym as u8);
                self.state = if self.state < 4 { 0 } else if self.state < 10 { self.state - 3 } else { self.state - 6 };
                continue;
            }
            let len;
            if rc.bit(&mut self.is_rep[self.state]) != 0 {
                if self.dict_full == 0 { return Err("xz: repeticion sin historial"); }
                if rc.bit(&mut self.is_rep0[self.state]) == 0 {
                    if rc.bit(&mut self.is_rep0_long[self.state][pos_state]) == 0 {
                        // short rep: un byte a distancia rep0
                        self.state = if self.state < 7 { 9 } else { 11 };
                        let b = self.dic_byte(self.rep[0] as usize);
                        self.dic_push(b);
                        continue;
                    }
                } else {
                    let d;
                    if rc.bit(&mut self.is_rep1[self.state]) == 0 { d = self.rep[1]; }
                    else {
                        if rc.bit(&mut self.is_rep2[self.state]) == 0 { d = self.rep[2]; }
                        else { d = self.rep[3]; self.rep[3] = self.rep[2]; }
                        self.rep[2] = self.rep[1];
                    }
                    self.rep[1] = self.rep[0];
                    self.rep[0] = d;
                }
                len = self.len_rep.decode(rc, pos_state);
                self.state = if self.state < 7 { 8 } else { 11 };
            } else {
                // match nuevo
                self.rep[3] = self.rep[2]; self.rep[2] = self.rep[1]; self.rep[1] = self.rep[0];
                len = self.len_match.decode(rc, pos_state);
                self.state = if self.state < 7 { 7 } else { 10 };
                let len_state = ((len - MATCH_LEN_MIN).min(DIST_STATES as u32 - 1)) as usize;
                let slot = rc.bit_tree(&mut self.dist_slot[len_state], DIST_SLOT_BITS);
                let dist;
                if slot < DIST_MODEL_START { dist = slot; }
                else {
                    let limit = (slot >> 1) - 1;
                    let mut d = (2 | (slot & 1)) << limit;
                    if slot < DIST_MODEL_END {
                        let base = (d - slot) as usize; // nodo 1 del árbol en dist_special[d - slot - 1 + 1]
                        d += rc.reverse_bit_tree(&mut self.dist_special[base..], limit);
                    } else {
                        d += rc.direct(limit - ALIGN_BITS) << ALIGN_BITS;
                        d += rc.reverse_bit_tree(&mut self.dist_align, ALIGN_BITS);
                    }
                    dist = d;
                }
                if dist == 0xFFFF_FFFF { return Err("xz: marcador de fin inesperado"); }
                self.rep[0] = dist;
                if dist as usize >= self.dict_full { return Err("xz: distancia fuera del diccionario"); }
            }
            let dist = self.rep[0] as usize;
            if dist >= self.dict_full { return Err("xz: distancia fuera del diccionario"); }
            for _ in 0..len { let b = self.dic_byte(dist); self.dic_push(b); }
        }
        Ok(())
    }
}

// ───────────────────────── LZMA2 + contenedor XZ ─────────────────────────
pub struct Xz<'a> {
    data: &'a [u8],
    pos: usize,
    lzma: Option<Lzma>,
    end: bool,
    check_kind: u8,
    /// bytes del bloque actual ya decodificados pero aún no entregados
    pending: Vec<u8>,
    pend_pos: usize,
    /// bloque actual: inicio de datos comprimidos para contabilizar el padding
    block_start: usize,
    in_block: bool,
    block_uncompressed: u64,
    crc32_acum: u32, crc64_acum: u64,
    sha: Option<crate::sha256_state::Sha256>,
}

fn tam_dic(byte: u8) -> Result<usize, &'static str> {
    if byte > 40 { return Err("xz: tamaño de diccionario"); }
    if byte == 40 { return Ok(0xFFFF_FFFF); }
    let d = (2 | (byte & 1) as usize) << (byte / 2 + 11);
    Ok(d)
}

fn vli(data: &[u8], pos: &mut usize) -> Result<u64, &'static str> {
    let mut v = 0u64; let mut i = 0;
    loop {
        if *pos >= data.len() || i > 9 { return Err("xz: entero de longitud variable"); }
        let b = data[*pos]; *pos += 1;
        v |= ((b & 0x7F) as u64) << (7 * i);
        i += 1;
        if b & 0x80 == 0 { return Ok(v); }
    }
}

impl<'a> Xz<'a> {
    pub fn new(data: &'a [u8]) -> Result<Self, &'static str> {
        if data.len() < 12 + 12 || &data[0..6] != b"\xFD7zXZ\x00" { return Err("xz: firma de cabecera"); }
        let flags = [data[6], data[7]];
        if flags[0] != 0 || flags[1] & 0xF0 != 0 { return Err("xz: banderas de flujo"); }
        let crc = u32::from_le_bytes([data[8], data[9], data[10], data[11]]);
        if crc32(&flags, 0) != crc { return Err("xz: CRC32 de la cabecera del flujo"); }
        Ok(Xz { data, pos: 12, lzma: None, end: false, check_kind: flags[1] & 0x0F, pending: Vec::new(), pend_pos: 0,
                block_start: 0, in_block: false, block_uncompressed: 0, crc32_acum: 0, crc64_acum: 0, sha: None })
    }

    fn open_block(&mut self) -> Result<bool, &'static str> {
        let d = self.data;
        if self.pos >= d.len() { return Err("xz: fin prematuro"); }
        if d[self.pos] == 0 { // índice: fin de los bloques
            self.end = true;
            return Ok(false);
        }
        let tam_cab = (d[self.pos] as usize + 1) * 4;
        if self.pos + tam_cab > d.len() { return Err("xz: cabecera de bloque truncada"); }
        let cab = &d[self.pos..self.pos + tam_cab];
        let crc = u32::from_le_bytes([cab[tam_cab - 4], cab[tam_cab - 3], cab[tam_cab - 2], cab[tam_cab - 1]]);
        if crc32(&cab[..tam_cab - 4], 0) != crc { return Err("xz: CRC32 de la cabecera de bloque"); }
        let bflags = cab[1];
        let nfiltros = (bflags & 3) as usize + 1;
        if bflags & 0x3C != 0 { return Err("xz: banderas de bloque reservadas"); }
        let mut p = 2usize;
        if bflags & 0x40 != 0 { let _ = vli(cab, &mut p)?; }
        if bflags & 0x80 != 0 { let _ = vli(cab, &mut p)?; }
        if nfiltros != 1 { return Err("xz: solo se admite el filtro LZMA2 unico"); }
        let id = vli(cab, &mut p)?;
        if id != 0x21 { return Err("xz: filtro distinto de LZMA2 (BCJ/delta no soportados)"); }
        let ptam = vli(cab, &mut p)?;
        if ptam != 1 || p >= cab.len() { return Err("xz: propiedades LZMA2"); }
        let dic = tam_dic(cab[p])?;
        if dic > 64 * 1024 * 1024 { return Err("xz: diccionario > 64 MiB"); }
        self.pos += tam_cab;
        self.block_start = self.pos;
        self.lzma = Some(Lzma::new(dic));
        self.in_block = true;
        self.block_uncompressed = 0;
        self.crc32_acum = 0; self.crc64_acum = 0;
        self.sha = if self.check_kind == 0x0A { Some(crate::sha256_state::Sha256::new()) } else { None };
        Ok(true)
    }

    fn close_block(&mut self) -> Result<(), &'static str> {
        // relleno del bloque a múltiplo de 4 + campo de comprobación
        let compressed = self.pos - self.block_start;
        let pad = (4 - (compressed % 4)) % 4;
        for _ in 0..pad { if self.pos >= self.data.len() || self.data[self.pos] != 0 { return Err("xz: relleno de bloque"); } self.pos += 1; }
        let d = self.data;
        match self.check_kind {
            0 => {}
            1 => { if self.pos + 4 > d.len() { return Err("xz: CRC32 truncado"); }
                   let v = u32::from_le_bytes([d[self.pos], d[self.pos+1], d[self.pos+2], d[self.pos+3]]);
                   if v != self.crc32_acum { return Err("xz: CRC32 de los datos no coincide"); } self.pos += 4; }
            4 => { if self.pos + 8 > d.len() { return Err("xz: CRC64 truncado"); }
                   let mut b = [0u8; 8]; b.copy_from_slice(&d[self.pos..self.pos+8]);
                   if u64::from_le_bytes(b) != self.crc64_acum { return Err("xz: CRC64 de los datos no coincide"); } self.pos += 8; }
            0x0A => { if self.pos + 32 > d.len() { return Err("xz: SHA-256 truncado"); }
                   let h = self.sha.take().map(|s| s.finish()).unwrap_or([0u8; 32]);
                   if h[..] != d[self.pos..self.pos+32] { return Err("xz: SHA-256 de los datos no coincide"); } self.pos += 32; }
            _ => return Err("xz: tipo de comprobacion no soportado"),
        }
        self.in_block = false;
        self.lzma = None;
        Ok(())
    }

    /// Decodifica el siguiente trozo LZMA2 del bloque actual a `pendiente`.
    /// Devuelve false si el bloque terminó (0x00).
    fn chunk(&mut self) -> Result<bool, &'static str> {
        let d = self.data;
        if self.pos >= d.len() { return Err("xz: trozo LZMA2 truncado"); }
        let ctrl = d[self.pos]; self.pos += 1;
        if ctrl == 0 { return Ok(false); }
        let lz = self.lzma.as_mut().ok_or("xz: sin bloque")?;
        lz.output.clear();
        if ctrl & 0x80 == 0 {
            // trozo sin comprimir: 1 = reinicio de diccionario, 2 = sin reinicio
            if ctrl > 2 { return Err("xz: control LZMA2"); }
            if self.pos + 2 > d.len() { return Err("xz: trozo truncado"); }
            let n = ((d[self.pos] as usize) << 8 | d[self.pos+1] as usize) + 1; self.pos += 2;
            if ctrl == 1 { lz.dic_pos = 0; lz.dict_full = 0; }
            if self.pos + n > d.len() { return Err("xz: datos sin comprimir truncados"); }
            for i in 0..n { lz.dic_push(d[self.pos + i]); }
            self.pos += n;
        } else {
            if self.pos + 4 > d.len() { return Err("xz: trozo truncado"); }
            let uncomp = (((ctrl & 0x1F) as usize) << 16 | (d[self.pos] as usize) << 8 | d[self.pos+1] as usize) + 1;
            let comp = ((d[self.pos+2] as usize) << 8 | d[self.pos+3] as usize) + 1;
            self.pos += 4;
            let reset_kind = (ctrl >> 5) & 3;
            if reset_kind >= 2 {
                if self.pos >= d.len() { return Err("xz: propiedades truncadas"); }
                lz.set_properties(d[self.pos])?; self.pos += 1;
            }
            if reset_kind == 3 { lz.dic_pos = 0; lz.dict_full = 0; }
            if reset_kind >= 1 { lz.reset_state(); }
            if self.pos + comp > d.len() { return Err("xz: datos comprimidos truncados"); }
            let mut rc = RangeDecoder::new(&d[self.pos..self.pos + comp])?;
            lz.decode(&mut rc, uncomp)?;
            rc.normalize(); // el codificador queda normalizado al cerrar el trozo (como xz-embedded)
            if !rc.finished() || rc.pos != comp { return Err("xz: el codificador de rango no termino limpio"); }
            self.pos += comp;
        }
        // entregar lo producido en este trozo
        let produced = lz.output.len();
        self.pending = core::mem::take(&mut lz.output);
        self.pend_pos = 0;
        self.block_uncompressed += produced as u64;
        match self.check_kind {
            1 => self.crc32_acum = crc32(&self.pending, self.crc32_acum),
            4 => self.crc64_acum = crc64(&self.pending, self.crc64_acum),
            0x0A => { if let Some(s) = self.sha.as_mut() { s.update(&self.pending); } }
            _ => {}
        }
        Ok(true)
    }

    /// Lee hasta `buf.len()` bytes descomprimidos. 0 = fin del flujo.
    pub fn read(&mut self, buf: &mut [u8]) -> Result<usize, &'static str> {
        let mut n = 0usize;
        while n < buf.len() {
            if self.pend_pos < self.pending.len() {
                let k = (self.pending.len() - self.pend_pos).min(buf.len() - n);
                buf[n..n + k].copy_from_slice(&self.pending[self.pend_pos..self.pend_pos + k]);
                self.pend_pos += k; n += k;
                continue;
            }
            if self.end { break; }
            if !self.in_block {
                if !self.open_block()? { break; }
            }
            if !self.chunk()? { self.close_block()?; }
        }
        Ok(n)
    }

    /// Descomprime todo el flujo (para entradas pequeñas: control.tar.xz).
    pub fn decode_all(data: &[u8]) -> Result<Vec<u8>, &'static str> {
        let mut x = Xz::new(data)?;
        let mut output = Vec::new();
        let mut tmp = alloc::vec![0u8; 65536]; // en el montículo: la pila inicial es de 64 KiB
        loop { let n = x.read(&mut tmp)?; if n == 0 { break; } output.extend_from_slice(&tmp[..n]); }
        Ok(output)
    }
}
