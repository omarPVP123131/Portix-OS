// kernel/src/drivers/storage/zstd.rs — Descompresor zstd (RFC 8878) para la raíz de la ISO
//
// [T-239] La raíz en RAM de la ISO va en trozos comprimidos con zstd
// (scripts/rootfs_pack.py); `ramdisk.rs` descomprime cada trozo la primera vez que se lee.
// El núcleo no depende de crates (RFC-0024, regla 1), así que el decodificador
// es propio. Cubre lo que produce el compresor del build y nada más:
//
//   - un frame por llamada, sin diccionario; los frames «skippable», fuera;
//   - bloques raw, RLE y comprimidos (literales raw, RLE, Huffman con 1 o 4
//     flujos y «treeless»; secuencias con tablas predefinidas, RLE, FSE y
//     repetidas);
//   - la salida entera en memoria: la ventana es el propio búfer de salida;
//   - la suma XXH64 del frame se salta: cada trozo lleva su CRC-32 aparte.
//
// Todo lo que no cuadra devuelve un error, nunca entra en pánico: los índices
// se comprueban antes de usarlos. Sin `unsafe` y sin dependencias del núcleo:
// scripts/test_t239_zstd.py compila este fichero en el anfitrión y compara su
// salida con la de la biblioteca de referencia.

// Sin deuda de `// SAFETY:` (RFC-0024, regla 7; T-214): clippy vigila que siga así.
#![deny(clippy::undocumented_unsafe_blocks)]

extern crate alloc;

use alloc::boxed::Box;
use alloc::vec::Vec;

const FRAME_MAGIC: u32 = 0xFD2F_B528;
const MAX_BLOCK_SIZE: usize = 128 * 1024;
const MAX_HUFFMAN_BITS: u32 = 11;
const MAX_HUFFMAN_SYMBOLS: usize = 256;
const MAX_FSE_ACCURACY: u32 = 9;
const HUFFMAN_WEIGHTS_ACCURACY: u32 = 6;

const LITERALS_LENGTH_ACCURACY: u32 = 9;
const MATCH_LENGTH_ACCURACY: u32 = 9;
const OFFSET_ACCURACY: u32 = 8;
const LITERALS_LENGTH_MAX_SYMBOL: usize = 35;
const MATCH_LENGTH_MAX_SYMBOL: usize = 52;
const OFFSET_MAX_SYMBOL: usize = 31;

// Distribuciones predefinidas (RFC 8878, 3.1.1.3.2.2).
const LITERALS_LENGTH_DEFAULT: [i16; 36] = [
    4, 3, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 1, 1, 1, 2, 2, 2, 2, 2, 2, 2, 2, 2, 3, 2, 1, 1, 1, 1, 1, -1, -1, -1, -1,
];
const MATCH_LENGTH_DEFAULT: [i16; 53] = [
    1, 4, 3, 2, 2, 2, 2, 2, 2, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1,
    1, 1, 1, 1, 1, 1, 1, 1, 1, 1, -1, -1, -1, -1, -1, -1, -1,
];
const OFFSET_DEFAULT: [i16; 29] = [
    1, 1, 1, 1, 1, 1, 2, 2, 2, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, -1, -1, -1, -1, -1,
];
const LITERALS_LENGTH_DEFAULT_ACCURACY: u32 = 6;
const MATCH_LENGTH_DEFAULT_ACCURACY: u32 = 6;
const OFFSET_DEFAULT_ACCURACY: u32 = 5;

// Códigos de longitud: base y bits extra (RFC 8878, 3.1.1.3.2.1.1).
const LITERALS_LENGTH_BASE: [u32; 36] = [
    0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16, 18, 20, 22, 24, 28, 32, 40, 48, 64, 128, 256, 512,
    1024, 2048, 4096, 8192, 16384, 32768, 65536,
];
const LITERALS_LENGTH_EXTRA_BITS: [u32; 36] = [
    0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 1, 1, 1, 1, 2, 2, 3, 3, 4, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16,
];
const MATCH_LENGTH_BASE: [u32; 53] = [
    3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16, 17, 18, 19, 20, 21, 22, 23, 24, 25, 26, 27, 28, 29, 30, 31, 32,
    33, 34, 35, 37, 39, 41, 43, 47, 51, 59, 67, 83, 99, 131, 259, 515, 1027, 2051, 4099, 8195, 16387, 32771, 65539,
];
const MATCH_LENGTH_EXTRA_BITS: [u32; 53] = [
    0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 1, 1, 1, 1, 2, 2,
    3, 3, 4, 4, 5, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16,
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ZstdError {
    BadMagic,
    Unsupported,
    Truncated,
    Corrupt,
    OutputTooSmall,
    SizeMismatch,
}

impl ZstdError {
    pub fn describe(self) -> &'static str {
        match self {
            ZstdError::BadMagic => "zstd: firma de frame ausente",
            ZstdError::Unsupported => "zstd: frame con diccionario o tipo no soportado",
            ZstdError::Truncated => "zstd: datos truncados",
            ZstdError::Corrupt => "zstd: datos corruptos",
            ZstdError::OutputTooSmall => "zstd: la salida no cabe",
            ZstdError::SizeMismatch => "zstd: tamano descomprimido distinto del esperado",
        }
    }
}

type Result<T> = core::result::Result<T, ZstdError>;

/// Hasta 56 bits que empiezan en el bit `start` (LSB primero); más allá del
/// final se leen ceros.
fn bits_at(data: &[u8], start: usize, count: u32) -> u64 {
    if count == 0 {
        return 0;
    }
    let byte = start / 8;
    let shift = start % 8;
    let mut word = 0u64;
    if byte + 8 <= data.len() {
        let mut bytes = [0u8; 8];
        bytes.copy_from_slice(&data[byte..byte + 8]);
        word = u64::from_le_bytes(bytes);
    } else if byte < data.len() {
        for (index, &value) in data[byte..].iter().enumerate() {
            word |= (value as u64) << (8 * index);
        }
    }
    (word >> shift) & ((1u64 << count) - 1)
}

/// Lector de bits hacia delante (descripciones de tablas FSE).
struct ForwardBits<'a> {
    data: &'a [u8],
    position: usize,
}

impl<'a> ForwardBits<'a> {
    fn new(data: &'a [u8]) -> Self {
        ForwardBits { data, position: 0 }
    }

    fn peek(&self, count: u32) -> Result<u64> {
        if self.position + count as usize > self.data.len() * 8 {
            return Err(ZstdError::Truncated);
        }
        Ok(bits_at(self.data, self.position, count))
    }

    fn consume(&mut self, count: u32) {
        self.position += count as usize;
    }

    fn read(&mut self, count: u32) -> Result<u64> {
        let value = self.peek(count)?;
        self.consume(count);
        Ok(value)
    }

    fn bytes_used(&self) -> usize {
        self.position.div_ceil(8)
    }
}

/// Lector de bits hacia atrás (flujos Huffman, pesos y secuencias): empieza
/// debajo del bit marcador del último byte; por debajo del bit 0 lee ceros y
/// la posición se vuelve negativa (desbordado).
struct BackwardBits<'a> {
    data: &'a [u8],
    position: isize,
}

impl<'a> BackwardBits<'a> {
    fn new(data: &'a [u8]) -> Result<Self> {
        let last = *data.last().ok_or(ZstdError::Corrupt)?;
        if last == 0 {
            return Err(ZstdError::Corrupt);
        }
        let marker = 7 - last.leading_zeros() as isize;
        Ok(BackwardBits { data, position: (data.len() as isize - 1) * 8 + marker })
    }

    fn peek(&self, count: u32) -> u64 {
        let start = self.position - count as isize;
        if start >= 0 {
            bits_at(self.data, start as usize, count)
        } else if self.position <= 0 {
            0
        } else {
            let available = self.position as u32;
            bits_at(self.data, 0, available) << (count - available)
        }
    }

    fn consume(&mut self, count: u32) {
        self.position -= count as isize;
    }

    fn read(&mut self, count: u32) -> u64 {
        let value = self.peek(count);
        self.consume(count);
        value
    }

    fn overflowed(&self) -> bool {
        self.position < 0
    }

    fn finished(&self) -> bool {
        self.position == 0
    }
}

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
struct FseTable {
    accuracy: u32,
    entries: [FseEntry; 1 << MAX_FSE_ACCURACY],
}

impl FseTable {
    /// [T-244] Tabla vacía en el montón. Las tablas miden 2 KiB y antes se devolvían por
    /// valor: cada `Result` y cada `Option` era otra copia en la pila, y la descompresión
    /// de un trozo llegaba a pedir más de 28 KiB de pila en una del núcleo, que mide 16 KiB.
    /// Ahora cada tabla se crea una vez con el decodificador y se rellena en su sitio.
    fn new_boxed() -> Box<FseTable> {
        Box::new(FseTable { accuracy: 0, entries: [FseEntry::default(); 1 << MAX_FSE_ACCURACY] })
    }

    /// Rellena la tabla de decodificación a partir de las probabilidades normalizadas
    /// (−1 = «menos que 1»), como `FSE_buildDTable`. Con error, la tabla queda a medias:
    /// quien la usa la marca como no válida antes de llamar.
    fn build(&mut self, probabilities: &[i16], accuracy: u32) -> Result<()> {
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
    fn read(&mut self, reader: &mut ForwardBits, max_accuracy: u32, max_symbol: usize) -> Result<()> {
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

struct FseState {
    state: usize,
}

impl FseState {
    fn new(table: &FseTable, reader: &mut BackwardBits) -> FseState {
        FseState { state: reader.read(table.accuracy) as usize }
    }

    fn symbol(&self, table: &FseTable) -> u8 {
        table.entries[self.state].symbol
    }

    fn update(&mut self, table: &FseTable, reader: &mut BackwardBits) {
        let entry = table.entries[self.state];
        self.state = entry.base as usize + reader.read(entry.bits as u32) as usize;
    }
}

#[derive(Clone)]
struct HuffmanTable {
    max_bits: u32,
    symbols: [u8; 1 << MAX_HUFFMAN_BITS],
    lengths: [u8; 1 << MAX_HUFFMAN_BITS],
}

impl HuffmanTable {
    /// [T-244] Tabla vacía en el montón (4 KiB): se rellena en su sitio, como `FseTable`.
    fn new_boxed() -> Box<HuffmanTable> {
        Box::new(HuffmanTable { max_bits: 0, symbols: [0; 1 << MAX_HUFFMAN_BITS], lengths: [0; 1 << MAX_HUFFMAN_BITS] })
    }

    /// Lee la descripción del árbol (RFC 8878, 4.2.1) y construye la tabla en su sitio;
    /// devuelve los bytes usados. `weights_table` es la tabla FSE de los pesos comprimidos.
    fn read(&mut self, data: &[u8], weights_table: &mut FseTable) -> Result<usize> {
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
    fn decode_stream(&self, stream: &[u8], output: &mut [u8]) -> Result<()> {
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
struct SequenceKind {
    default: &'static [i16],
    default_accuracy: u32,
    max_accuracy: u32,
    max_symbol: usize,
}

const LITERALS_LENGTH_KIND: SequenceKind = SequenceKind {
    default: &LITERALS_LENGTH_DEFAULT,
    default_accuracy: LITERALS_LENGTH_DEFAULT_ACCURACY,
    max_accuracy: LITERALS_LENGTH_ACCURACY,
    max_symbol: LITERALS_LENGTH_MAX_SYMBOL,
};
const OFFSET_KIND: SequenceKind = SequenceKind {
    default: &OFFSET_DEFAULT,
    default_accuracy: OFFSET_DEFAULT_ACCURACY,
    max_accuracy: OFFSET_ACCURACY,
    max_symbol: OFFSET_MAX_SYMBOL,
};
const MATCH_LENGTH_KIND: SequenceKind = SequenceKind {
    default: &MATCH_LENGTH_DEFAULT,
    default_accuracy: MATCH_LENGTH_DEFAULT_ACCURACY,
    max_accuracy: MATCH_LENGTH_ACCURACY,
    max_symbol: MATCH_LENGTH_MAX_SYMBOL,
};

/// Una tabla de secuencias en el montón y si vale para el modo «repetir» (3).
struct SequenceTable {
    table: Box<FseTable>,
    ready: bool,
}

impl SequenceTable {
    fn new() -> Self {
        SequenceTable { table: FseTable::new_boxed(), ready: false }
    }

    /// Prepara la tabla del bloque según su modo: predefinida, RLE, leída del flujo o la
    /// del bloque anterior. Con error queda no válida.
    fn prepare(&mut self, mode: u8, reader: &mut ForwardBits, kind: &SequenceKind) -> Result<()> {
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

/// Estado de un frame: tablas que los bloques siguientes pueden repetir y offsets repetidos.
/// [T-244] Las tablas viven en el montón y se reutilizan: la pila del núcleo solo ve
/// variables pequeñas (la de un proceso mide 16 KiB; ver `scripts/stack_frames.py`).
pub struct ZstdDecoder {
    literals: Vec<u8>,
    huffman: Box<HuffmanTable>,
    huffman_ready: bool,
    huffman_weights: Box<FseTable>,
    literals_length: SequenceTable,
    offset: SequenceTable,
    match_length: SequenceTable,
    repeat_offsets: [usize; 3],
}

impl Default for ZstdDecoder {
    fn default() -> Self {
        Self::new()
    }
}

impl ZstdDecoder {
    pub fn new() -> Self {
        ZstdDecoder {
            literals: Vec::new(),
            huffman: HuffmanTable::new_boxed(),
            huffman_ready: false,
            huffman_weights: FseTable::new_boxed(),
            literals_length: SequenceTable::new(),
            offset: SequenceTable::new(),
            match_length: SequenceTable::new(),
            repeat_offsets: [1, 4, 8],
        }
    }

    /// Descomprime un frame entero en `output`, que tiene que medir exactamente
    /// lo que descomprime. Devuelve los bytes escritos.
    pub fn decompress(&mut self, input: &[u8], output: &mut [u8]) -> Result<usize> {
        self.huffman_ready = false;
        self.literals_length.ready = false;
        self.offset.ready = false;
        self.match_length.ready = false;
        self.repeat_offsets = [1, 4, 8];
        if self.literals.len() < MAX_BLOCK_SIZE {
            self.literals.resize(MAX_BLOCK_SIZE, 0);
        }
        let magic = input.get(0..4).ok_or(ZstdError::Truncated)?;
        if u32::from_le_bytes([magic[0], magic[1], magic[2], magic[3]]) != FRAME_MAGIC {
            return Err(ZstdError::BadMagic);
        }
        let descriptor = *input.get(4).ok_or(ZstdError::Truncated)?;
        let size_flag = descriptor >> 6;
        let single_segment = descriptor & 0x20 != 0;
        let has_checksum = descriptor & 0x04 != 0;
        let dictionary_flag = descriptor & 0x03;
        if descriptor & 0x08 != 0 {
            return Err(ZstdError::Corrupt);
        }
        let mut position = 5 + usize::from(!single_segment);
        let dictionary_bytes = [0usize, 1, 2, 4][dictionary_flag as usize];
        let dictionary = input.get(position..position + dictionary_bytes).ok_or(ZstdError::Truncated)?;
        if dictionary.iter().any(|&byte| byte != 0) {
            return Err(ZstdError::Unsupported);
        }
        position += dictionary_bytes;
        let size_bytes = match size_flag {
            0 => usize::from(single_segment),
            1 => 2,
            2 => 4,
            _ => 8,
        };
        let size_field = input.get(position..position + size_bytes).ok_or(ZstdError::Truncated)?;
        let mut content_size: Option<u64> = None;
        if size_bytes > 0 {
            let mut value = 0u64;
            for (index, &byte) in size_field.iter().enumerate() {
                value |= (byte as u64) << (8 * index);
            }
            content_size = Some(if size_bytes == 2 { value + 256 } else { value });
        }
        position += size_bytes;

        let mut written = 0usize;
        loop {
            let header = input.get(position..position + 3).ok_or(ZstdError::Truncated)?;
            let header = header[0] as usize | (header[1] as usize) << 8 | (header[2] as usize) << 16;
            position += 3;
            let last = header & 1 != 0;
            let kind = (header >> 1) & 3;
            let size = header >> 3;
            if size > MAX_BLOCK_SIZE {
                return Err(ZstdError::Corrupt);
            }
            match kind {
                0 => {
                    let data = input.get(position..position + size).ok_or(ZstdError::Truncated)?;
                    let target = output.get_mut(written..written + size).ok_or(ZstdError::OutputTooSmall)?;
                    target.copy_from_slice(data);
                    written += size;
                    position += size;
                }
                1 => {
                    let byte = *input.get(position).ok_or(ZstdError::Truncated)?;
                    let target = output.get_mut(written..written + size).ok_or(ZstdError::OutputTooSmall)?;
                    target.fill(byte);
                    written += size;
                    position += 1;
                }
                2 => {
                    let block = input.get(position..position + size).ok_or(ZstdError::Truncated)?;
                    written = self.decompress_block(block, output, written)?;
                    position += size;
                }
                _ => return Err(ZstdError::Corrupt),
            }
            if last {
                break;
            }
        }
        if has_checksum {
            position += 4;
        }
        if position != input.len() {
            return Err(if position > input.len() { ZstdError::Truncated } else { ZstdError::Corrupt });
        }
        if written != output.len() || content_size.is_some_and(|size| size != written as u64) {
            return Err(ZstdError::SizeMismatch);
        }
        Ok(written)
    }

    fn decompress_block(&mut self, block: &[u8], output: &mut [u8], written: usize) -> Result<usize> {
        let (literal_count, used) = self.decode_literals(block)?;
        let sequences = block.get(used..).ok_or(ZstdError::Corrupt)?;
        self.execute_sequences(sequences, literal_count, output, written)
    }

    /// Sección de literales: los deja en `self.literals`; devuelve (cuántos, bytes leídos).
    fn decode_literals(&mut self, block: &[u8]) -> Result<(usize, usize)> {
        let first = *block.first().ok_or(ZstdError::Truncated)?;
        let kind = first & 3;
        let size_format = (first >> 2) & 3;
        let header = |count: usize| -> Result<u64> {
            let bytes = block.get(0..count).ok_or(ZstdError::Truncated)?;
            Ok(bytes.iter().enumerate().fold(0u64, |value, (index, &byte)| value | (byte as u64) << (8 * index)))
        };
        if kind == 0 || kind == 1 {
            let (header_size, count) = match size_format {
                0 | 2 => (1, (first >> 3) as usize),
                1 => (2, ((header(2)? >> 4) & 0xFFF) as usize),
                _ => (3, ((header(3)? >> 4) & 0xF_FFFF) as usize),
            };
            if count > MAX_BLOCK_SIZE {
                return Err(ZstdError::Corrupt);
            }
            if kind == 0 {
                let data = block.get(header_size..header_size + count).ok_or(ZstdError::Truncated)?;
                self.literals[..count].copy_from_slice(data);
                return Ok((count, header_size + count));
            }
            let byte = *block.get(header_size).ok_or(ZstdError::Truncated)?;
            self.literals[..count].fill(byte);
            return Ok((count, header_size + 1));
        }
        let (header_size, streams, field_bits) = match size_format {
            0 => (3, 1, 10),
            1 => (3, 4, 10),
            2 => (4, 4, 14),
            _ => (5, 4, 18),
        };
        let value = header(header_size)?;
        let mask = (1u64 << field_bits) - 1;
        let count = ((value >> 4) & mask) as usize;
        let compressed = ((value >> (4 + field_bits)) & mask) as usize;
        if count > MAX_BLOCK_SIZE {
            return Err(ZstdError::Corrupt);
        }
        let mut data = block.get(header_size..header_size + compressed).ok_or(ZstdError::Truncated)?;
        if kind == 2 {
            self.huffman_ready = false;
            let used = self.huffman.read(data, &mut self.huffman_weights)?;
            self.huffman_ready = true;
            data = data.get(used..).ok_or(ZstdError::Corrupt)?;
        }
        if !self.huffman_ready {
            return Err(ZstdError::Corrupt);
        }
        let table = &*self.huffman;
        let literals = &mut self.literals[..count];
        if streams == 1 {
            table.decode_stream(data, literals)?;
        } else {
            let jump = data.get(0..6).ok_or(ZstdError::Truncated)?;
            let sizes = [
                u16::from_le_bytes([jump[0], jump[1]]) as usize,
                u16::from_le_bytes([jump[2], jump[3]]) as usize,
                u16::from_le_bytes([jump[4], jump[5]]) as usize,
            ];
            let segment = count.div_ceil(4);
            if 3 * segment > count {
                return Err(ZstdError::Corrupt);
            }
            let mut start = 6usize;
            for index in 0..4 {
                let end = if index < 3 { start + sizes[index] } else { data.len() };
                let stream = data.get(start..end).ok_or(ZstdError::Corrupt)?;
                let from = index * segment;
                let to = if index < 3 { from + segment } else { count };
                table.decode_stream(stream, &mut literals[from..to])?;
                start = end;
            }
        }
        Ok((count, header_size + compressed))
    }

    /// Sección de secuencias: copia literales y coincidencias en `output` desde `written`.
    fn execute_sequences(&mut self, data: &[u8], literal_count: usize, output: &mut [u8], mut written: usize) -> Result<usize> {
        let first = *data.first().ok_or(ZstdError::Truncated)? as usize;
        let (count, mut position) = if first == 0 {
            (0, 1)
        } else if first < 128 {
            (first, 1)
        } else if first < 255 {
            (((first - 128) << 8) + *data.get(1).ok_or(ZstdError::Truncated)? as usize, 2)
        } else {
            let bytes = data.get(1..3).ok_or(ZstdError::Truncated)?;
            (bytes[0] as usize + ((bytes[1] as usize) << 8) + 0x7F00, 3)
        };
        let mut literal_position = 0usize;
        if count > 0 {
            let modes = *data.get(position).ok_or(ZstdError::Truncated)?;
            position += 1;
            if modes & 3 != 0 {
                return Err(ZstdError::Corrupt);
            }
            let mut reader = ForwardBits::new(data.get(position..).ok_or(ZstdError::Truncated)?);
            self.literals_length.prepare(modes >> 6, &mut reader, &LITERALS_LENGTH_KIND)?;
            self.offset.prepare((modes >> 4) & 3, &mut reader, &OFFSET_KIND)?;
            self.match_length.prepare((modes >> 2) & 3, &mut reader, &MATCH_LENGTH_KIND)?;
            position += reader.bytes_used();
            let stream = data.get(position..).ok_or(ZstdError::Truncated)?;
            let literals_length = &*self.literals_length.table;
            let offset = &*self.offset.table;
            let match_length = &*self.match_length.table;
            let mut reader = BackwardBits::new(stream)?;
            let mut literals_length_state = FseState::new(literals_length, &mut reader);
            let mut offset_state = FseState::new(offset, &mut reader);
            let mut match_length_state = FseState::new(match_length, &mut reader);
            for index in 0..count {
                let offset_code = offset_state.symbol(offset) as u32;
                let match_code = match_length_state.symbol(match_length) as usize;
                let literal_code = literals_length_state.symbol(literals_length) as usize;
                if offset_code > 31 || match_code > MATCH_LENGTH_MAX_SYMBOL || literal_code > LITERALS_LENGTH_MAX_SYMBOL {
                    return Err(ZstdError::Corrupt);
                }
                let offset_value = (1u64 << offset_code) + reader.read(offset_code);
                let match_size = (MATCH_LENGTH_BASE[match_code] as u64 + reader.read(MATCH_LENGTH_EXTRA_BITS[match_code])) as usize;
                let literal_size = (LITERALS_LENGTH_BASE[literal_code] as u64
                    + reader.read(LITERALS_LENGTH_EXTRA_BITS[literal_code])) as usize;
                if index + 1 < count {
                    literals_length_state.update(literals_length, &mut reader);
                    match_length_state.update(match_length, &mut reader);
                    offset_state.update(offset, &mut reader);
                }
                let distance = resolve_offset(&mut self.repeat_offsets, offset_value as usize, literal_size)?;
                let literals = self.literals.get(literal_position..literal_position + literal_size)
                    .filter(|_| literal_position + literal_size <= literal_count)
                    .ok_or(ZstdError::Corrupt)?;
                output.get_mut(written..written + literal_size).ok_or(ZstdError::OutputTooSmall)?.copy_from_slice(literals);
                literal_position += literal_size;
                written += literal_size;
                if distance == 0 || distance > written {
                    return Err(ZstdError::Corrupt);
                }
                if written + match_size > output.len() {
                    return Err(ZstdError::OutputTooSmall);
                }
                if distance >= match_size {
                    output.copy_within(written - distance..written - distance + match_size, written);
                } else {
                    for at in written..written + match_size {
                        output[at] = output[at - distance];
                    }
                }
                written += match_size;
            }
            if !reader.finished() {
                return Err(ZstdError::Corrupt);
            }
        } else if position != data.len() {
            return Err(ZstdError::Corrupt);
        }
        let rest = self.literals.get(literal_position..literal_count).ok_or(ZstdError::Corrupt)?;
        output.get_mut(written..written + rest.len()).ok_or(ZstdError::OutputTooSmall)?.copy_from_slice(rest);
        Ok(written + rest.len())
    }
}

/// Offset real a partir del código decodificado y los tres offsets repetidos (RFC 8878, 3.1.1.5).
fn resolve_offset(repeats: &mut [usize; 3], value: usize, literal_size: usize) -> Result<usize> {
    if value > 3 {
        let offset = value - 3;
        *repeats = [offset, repeats[0], repeats[1]];
        return Ok(offset);
    }
    let index = if literal_size == 0 { value + 1 } else { value };
    let offset = match index {
        1 => repeats[0],
        2 => {
            let offset = repeats[1];
            *repeats = [offset, repeats[0], repeats[2]];
            offset
        }
        3 => {
            let offset = repeats[2];
            *repeats = [offset, repeats[0], repeats[1]];
            offset
        }
        _ => {
            let offset = repeats[0].checked_sub(1).ok_or(ZstdError::Corrupt)?;
            *repeats = [offset, repeats[0], repeats[1]];
            offset
        }
    };
    Ok(offset)
}

/// Comprueba que las distribuciones predefinidas forman tablas válidas (lo usa la prueba del anfitrión).
pub fn predefined_tables_are_valid() -> bool {
    let mut table = FseTable::new_boxed();
    [LITERALS_LENGTH_KIND, MATCH_LENGTH_KIND, OFFSET_KIND]
        .iter()
        .all(|kind| table.build(kind.default, kind.default_accuracy).is_ok())
}
