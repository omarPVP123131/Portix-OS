//! Tablas FSE, Huffman y de secuencias.
//!
//! Separado de `drivers/storage/zstd.rs` sin cambios en el código (T-263).

use super::*;

fn highest_bit(value: u32) -> u32 {
    31 - value.leading_zeros()
}

#[derive(Clone, Copy, Default)]
struct FseEntry {
    symbol: u8,
    bits: u8,
    base: u16,
}

#[derive(Clone)]
pub(super) struct FseTable {
    accuracy: u32,
    entries: [FseEntry; 1 << MAX_FSE_ACCURACY],
}

impl FseTable {
    /// [T-244] Tabla vacía en el montón. Las tablas miden 2 KiB y antes se devolvían por
    /// valor: cada `Result` y cada `Option` era otra copia en la pila, y la descompresión
    /// de un trozo llegaba a pedir más de 28 KiB de pila en una del núcleo, que mide 16 KiB.
    /// Ahora cada tabla se crea una vez con el decodificador y se rellena en su sitio.
    pub(super) fn new_boxed() -> Box<FseTable> {
        Box::new(FseTable { accuracy: 0, entries: [FseEntry::default(); 1 << MAX_FSE_ACCURACY] })
    }

    /// Rellena la tabla de decodificación a partir de las probabilidades normalizadas
    /// (−1 = «menos que 1»), como `FSE_buildDTable`. Con error, la tabla queda a medias:
    /// quien la usa la marca como no válida antes de llamar.
    pub(super) fn build(&mut self, probabilities: &[i16], accuracy: u32) -> Result<()> {
        if accuracy > MAX_FSE_ACCURACY || probabilities.is_empty() || probabilities.len() > 256 {
            return Err(ZstdError::Corrupt);
        }
        let size = 1usize << accuracy;
        self.accuracy = accuracy;
        self.entries[..size].fill(FseEntry::default());
        let table = self;
        let mut next_state = [0u16; 256];
        let mut high = size;
        for (symbol, &probability) in probabilities.iter().enumerate() {
            if probability == -1 {
                high = high.checked_sub(1).ok_or(ZstdError::Corrupt)?;
                table.entries[high].symbol = symbol as u8;
                next_state[symbol] = 1;
            }
        }
        let step = (size >> 1) + (size >> 3) + 3;
        let mask = size - 1;
        let mut position = 0usize;
        for (symbol, &probability) in probabilities.iter().enumerate() {
            if probability <= 0 {
                continue;
            }
            next_state[symbol] = probability as u16;
            for _ in 0..probability {
                table.entries[position].symbol = symbol as u8;
                loop {
                    position = (position + step) & mask;
                    if position < high {
                        break;
                    }
                }
            }
        }
        if position != 0 {
            return Err(ZstdError::Corrupt);
        }
        for entry in table.entries.iter_mut().take(size) {
            let state = next_state[entry.symbol as usize] as u32;
            next_state[entry.symbol as usize] += 1;
            if state == 0 {
                return Err(ZstdError::Corrupt);
            }
            let bits = accuracy - highest_bit(state);
            entry.bits = bits as u8;
            entry.base = ((state << bits) as usize - size) as u16;
        }
        Ok(())
    }

    /// Tabla de un solo símbolo (modo RLE de las secuencias): con precisión 0 el estado
    /// es siempre 0 y no consume bits.
    fn set_single(&mut self, symbol: u8) {
        self.accuracy = 0;
        self.entries[0] = FseEntry { symbol, bits: 0, base: 0 };
    }

    /// Lee una descripción de tabla FSE (RFC 8878, 4.1.1) y la construye en su sitio.
    pub(super) fn read(&mut self, reader: &mut ForwardBits, max_accuracy: u32, max_symbol: usize) -> Result<()> {
        let accuracy = reader.read(4)? as u32 + 5;
        if accuracy > max_accuracy {
            return Err(ZstdError::Corrupt);
        }
        let mut probabilities = [0i16; 256];
        let mut remaining: i32 = 1 << accuracy;
        let mut symbol = 0usize;
        while remaining > 0 {
            if symbol > max_symbol {
                return Err(ZstdError::Corrupt);
            }
            let bits = highest_bit((remaining + 1) as u32) + 1;
            let raw = reader.peek(bits)? as i32;
            let lower_mask = (1i32 << (bits - 1)) - 1;
            let threshold = (1i32 << bits) - 1 - (remaining + 1);
            let value = if raw & lower_mask < threshold {
                reader.consume(bits - 1);
                raw & lower_mask
            } else {
                reader.consume(bits);
                if raw > lower_mask { raw - threshold } else { raw }
            };
            let probability = value - 1;
            remaining -= probability.abs();
            probabilities[symbol] = probability as i16;
            symbol += 1;
            if probability == 0 {
                loop {
                    let repeat = reader.read(2)? as usize;
                    symbol += repeat;
                    if repeat != 3 {
                        break;
                    }
                }
            }
        }
        if remaining != 0 || symbol > max_symbol + 1 {
            return Err(ZstdError::Corrupt);
        }
        self.build(&probabilities[..symbol], accuracy)
    }

    fn set_predefined(&mut self, probabilities: &[i16], accuracy: u32) {
        // Las distribuciones predefinidas son válidas: la prueba del anfitrión lo comprueba.
        if self.build(probabilities, accuracy).is_err() {
            self.set_single(0);
        }
    }
}

pub(super) struct FseState {
    state: usize,
}

impl FseState {
    pub(super) fn new(table: &FseTable, reader: &mut BackwardBits) -> FseState {
        FseState { state: reader.read(table.accuracy) as usize }
    }

    pub(super) fn symbol(&self, table: &FseTable) -> u8 {
        table.entries[self.state].symbol
    }

    pub(super) fn update(&mut self, table: &FseTable, reader: &mut BackwardBits) {
        let entry = table.entries[self.state];
        self.state = entry.base as usize + reader.read(entry.bits as u32) as usize;
    }
}

#[derive(Clone)]
pub(super) struct HuffmanTable {
    max_bits: u32,
    symbols: [u8; 1 << MAX_HUFFMAN_BITS],
    lengths: [u8; 1 << MAX_HUFFMAN_BITS],
}

impl HuffmanTable {
    /// [T-244] Tabla vacía en el montón (4 KiB): se rellena en su sitio, como `FseTable`.
    pub(super) fn new_boxed() -> Box<HuffmanTable> {
        Box::new(HuffmanTable { max_bits: 0, symbols: [0; 1 << MAX_HUFFMAN_BITS], lengths: [0; 1 << MAX_HUFFMAN_BITS] })
    }

    /// Lee la descripción del árbol (RFC 8878, 4.2.1) y construye la tabla en su sitio;
    /// devuelve los bytes usados. `weights_table` es la tabla FSE de los pesos comprimidos.
    pub(super) fn read(&mut self, data: &[u8], weights_table: &mut FseTable) -> Result<usize> {
        let header = *data.first().ok_or(ZstdError::Truncated)? as usize;
        let mut weights = [0u8; MAX_HUFFMAN_SYMBOLS];
        let (count, used) = if header < 128 {
            let description = data.get(1..1 + header).ok_or(ZstdError::Truncated)?;
            let mut reader = ForwardBits::new(description);
            weights_table.read(&mut reader, HUFFMAN_WEIGHTS_ACCURACY, 255)?;
            let stream = description.get(reader.bytes_used()..).ok_or(ZstdError::Corrupt)?;
            (decode_weights(weights_table, stream, &mut weights)?, 1 + header)
        } else {
            let count = header - 127;
            let bytes = data.get(1..1 + count.div_ceil(2)).ok_or(ZstdError::Truncated)?;
            for (index, weight) in weights.iter_mut().take(count).enumerate() {
                let byte = bytes[index / 2];
                *weight = if index % 2 == 0 { byte >> 4 } else { byte & 0x0F };
            }
            (count, 1 + count.div_ceil(2))
        };
        self.build_from_weights(&mut weights, count)?;
        Ok(used)
    }

    fn build_from_weights(&mut self, weights: &mut [u8; MAX_HUFFMAN_SYMBOLS], count: usize) -> Result<()> {
        if count == 0 || count >= MAX_HUFFMAN_SYMBOLS {
            return Err(ZstdError::Corrupt);
        }
        let mut sum = 0u32;
        for &weight in &weights[..count] {
            if weight as u32 > MAX_HUFFMAN_BITS {
                return Err(ZstdError::Corrupt);
            }
            if weight > 0 {
                sum += 1 << (weight - 1);
            }
        }
        if sum == 0 {
            return Err(ZstdError::Corrupt);
        }
        let max_bits = highest_bit(sum) + 1;
        let rest = (1u32 << max_bits) - sum;
        if max_bits > MAX_HUFFMAN_BITS || !rest.is_power_of_two() {
            return Err(ZstdError::Corrupt);
        }
        weights[count] = (highest_bit(rest) + 1) as u8;
        let symbols = count + 1;
        let mut lengths_of = [0u8; MAX_HUFFMAN_SYMBOLS];
        let mut per_length = [0usize; MAX_HUFFMAN_BITS as usize + 2];
        for symbol in 0..symbols {
            let weight = weights[symbol] as u32;
            if weight > 0 {
                let length = max_bits + 1 - weight;
                lengths_of[symbol] = length as u8;
                per_length[length as usize] += 1;
            }
        }
        self.max_bits = max_bits;
        let table = self;
        // Los códigos más largos van primero en la tabla (como el decodificador didáctico de zstd).
        let mut start = [0usize; MAX_HUFFMAN_BITS as usize + 2];
        for length in (1..=max_bits as usize).rev() {
            start[length - 1] = start[length] + per_length[length] * (1 << (max_bits as usize - length));
            if start[length - 1] > 1 << max_bits {
                return Err(ZstdError::Corrupt);
            }
            table.lengths[start[length]..start[length - 1]].fill(length as u8);
        }
        if start[0] != 1 << max_bits {
            return Err(ZstdError::Corrupt);
        }
        for symbol in 0..symbols {
            let length = lengths_of[symbol] as usize;
            if length == 0 {
                continue;
            }
            let span = 1 << (max_bits as usize - length);
            table.symbols[start[length]..start[length] + span].fill(symbol as u8);
            start[length] += span;
        }
        Ok(())
    }

    /// Decodifica un flujo hacia atrás hasta llenar `output`; el flujo tiene que acabar justo.
    pub(super) fn decode_stream(&self, stream: &[u8], output: &mut [u8]) -> Result<()> {
        let mut reader = BackwardBits::new(stream)?;
        for byte in output.iter_mut() {
            let index = reader.peek(self.max_bits) as usize;
            *byte = self.symbols[index];
            reader.consume(self.lengths[index] as u32);
        }
        if !reader.finished() {
            return Err(ZstdError::Corrupt);
        }
        Ok(())
    }
}

/// Pesos de Huffman comprimidos con FSE: dos estados alternos hasta desbordar el flujo.
fn decode_weights(table: &FseTable, stream: &[u8], weights: &mut [u8; MAX_HUFFMAN_SYMBOLS]) -> Result<usize> {
    let mut reader = BackwardBits::new(stream)?;
    let mut first = FseState::new(table, &mut reader);
    let mut second = FseState::new(table, &mut reader);
    let mut count = 0usize;
    loop {
        if count + 2 > MAX_HUFFMAN_SYMBOLS {
            return Err(ZstdError::Corrupt);
        }
        weights[count] = first.symbol(table);
        count += 1;
        first.update(table, &mut reader);
        if reader.overflowed() {
            weights[count] = second.symbol(table);
            count += 1;
            break;
        }
        weights[count] = second.symbol(table);
        count += 1;
        second.update(table, &mut reader);
        if reader.overflowed() {
            weights[count] = first.symbol(table);
            count += 1;
            break;
        }
    }
    Ok(count)
}

/// Parámetros de una de las tres tablas de secuencias (RFC 8878, 3.1.1.3.2.2).
pub(super) struct SequenceKind {
    pub(super) default: &'static [i16],
    pub(super) default_accuracy: u32,
    max_accuracy: u32,
    max_symbol: usize,
}

pub(super) const LITERALS_LENGTH_KIND: SequenceKind = SequenceKind {
    default: &LITERALS_LENGTH_DEFAULT,
    default_accuracy: LITERALS_LENGTH_DEFAULT_ACCURACY,
    max_accuracy: LITERALS_LENGTH_ACCURACY,
    max_symbol: LITERALS_LENGTH_MAX_SYMBOL,
};
pub(super) const OFFSET_KIND: SequenceKind = SequenceKind {
    default: &OFFSET_DEFAULT,
    default_accuracy: OFFSET_DEFAULT_ACCURACY,
    max_accuracy: OFFSET_ACCURACY,
    max_symbol: OFFSET_MAX_SYMBOL,
};
pub(super) const MATCH_LENGTH_KIND: SequenceKind = SequenceKind {
    default: &MATCH_LENGTH_DEFAULT,
    default_accuracy: MATCH_LENGTH_DEFAULT_ACCURACY,
    max_accuracy: MATCH_LENGTH_ACCURACY,
    max_symbol: MATCH_LENGTH_MAX_SYMBOL,
};

/// Una tabla de secuencias en el montón y si vale para el modo «repetir» (3).
pub(super) struct SequenceTable {
    pub(super) table: Box<FseTable>,
    pub(super) ready: bool,
}

impl SequenceTable {
    pub(super) fn new() -> Self {
        SequenceTable { table: FseTable::new_boxed(), ready: false }
    }

    /// Prepara la tabla del bloque según su modo: predefinida, RLE, leída del flujo o la
    /// del bloque anterior. Con error queda no válida.
    pub(super) fn prepare(&mut self, mode: u8, reader: &mut ForwardBits, kind: &SequenceKind) -> Result<()> {
        if mode == 3 {
            return if self.ready { Ok(()) } else { Err(ZstdError::Corrupt) };
        }
        self.ready = false;
        match mode {
            0 => self.table.set_predefined(kind.default, kind.default_accuracy),
            1 => {
                let symbol = reader.read(8)? as usize;
                if symbol > kind.max_symbol {
                    return Err(ZstdError::Corrupt);
                }
                self.table.set_single(symbol as u8);
            }
            _ => {
                self.table.read(reader, kind.max_accuracy, kind.max_symbol)?;
                // La descripción termina en un byte entero.
                reader.position = reader.bytes_used() * 8;
            }
        }
        self.ready = true;
        Ok(())
    }
}
