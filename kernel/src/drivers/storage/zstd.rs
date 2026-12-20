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

// Submódulos separados de este fichero (T-263); se reexportan enteros.
mod tables;
mod decoder;
pub use decoder::*;
use tables::*;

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

