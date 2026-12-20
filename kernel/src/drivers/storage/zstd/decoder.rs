//! Decodificador de tramas zstd y validación de las tablas predefinidas.
//!
//! Separado de `drivers/storage/zstd.rs` sin cambios en el código (T-263).

use super::*;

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
