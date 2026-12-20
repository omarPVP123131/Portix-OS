#!/usr/bin/env python3
"""[T-239] El descompresor zstd propio del núcleo, contra la biblioteca de referencia.

`kernel/src/drivers/storage/zstd.rs` y `crc32.rs` se compilan tal cual en el anfitrión
(`rust_anfitrion`, el nightly fijado) dentro de un arnés con `#[test]`. Python genera un
corpus con `zstandard` (libzstd, la versión fijada en requirements-dev.txt) y el arnés
comprueba:

- que cada frame del corpus descomprime byte a byte igual: texto, binario aleatorio
  (bloques raw), ceros (RLE), periodos cortos (offsets repetidos), alfabetos pequeños y
  de 256 símbolos (Huffman), niveles 1 a 19, varios bloques por frame (tablas repetidas
  y literales «treeless»), con y sin suma XXH64 y tamaño en la cabecera, y la entrada vacía;
- que con la salida de un byte de menos o de más devuelve error;
- que miles de frames dañados (bytes cambiados, truncados) devuelven error o datos, pero
  nunca entran en pánico ni desbordan (el arnés se compila sin optimizar: con
  comprobaciones de desbordamiento);
- la CRC-32 de referencia y que las tablas predefinidas son válidas;
- que el corpus recorre todas las ramas del decodificador (`frame_features`);
- y `scripts/rootfs_pack.py`, el blob PXRDISK1 v2 del build: ida y vuelta, mismos bytes en dos
  pasadas, los campos que leen los cargadores en su sitio y los frames con los parámetros del
  build (sin XXH64, con tamaño) dentro del corpus del decodificador del núcleo.

Sin `zstandard` se omite en local y falla en la CI, como sin rustc.
"""
from __future__ import annotations

import os
import random
import struct
import sys
import tempfile
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import rust_anfitrion  # noqa: E402
import rootfs_pack  # noqa: E402

ROOT = Path(__file__).resolve().parents[1]
STORAGE = ROOT / "kernel" / "src" / "drivers" / "storage"
CHUNK = 256 * 1024

try:
    import zstandard
except ImportError:              # pragma: no cover - depende del entorno
    zstandard = None


# Los generadores llevan su propia semilla: las ramas que cubren dependen de las decisiones de
# libzstd, y `test_corpus_covers_every_decoder_branch` avisa si una versión nueva deja de cubrirlas.

def _same_literals() -> bytes:
    """Bloque aleatorio y trozos suyos separados por «Q»: literales todos iguales y longitudes constantes (RLE)."""
    rng = random.Random(0)
    base = rng.randbytes(128 * 1024)
    out = bytearray(base)
    while len(out) < CHUNK:
        start = rng.randrange(0, len(base) - 64)
        out += b"Q" + base[start:start + 64]
    return bytes(out[:CHUNK])


def _constant_sequences() -> bytes:
    """Un literal y 8 bytes a 64 de distancia, repetido: códigos de secuencia constantes (modo RLE)."""
    rng = random.Random(0)
    out = bytearray(rng.randbytes(64))
    while len(out) < 200_000:
        out += rng.randbytes(1)
        out += out[len(out) - 64:len(out) - 56]
    return bytes(out)


def _repeated_statistics() -> bytes:
    """Palabras de un vocabulario fijo: los dos bloques del frame comparten tablas (modo repetido)."""
    rng = random.Random(0)
    words = [rng.randbytes(rng.randrange(3, 12)) for _ in range(200)]
    out = bytearray()
    while len(out) < CHUNK:
        out += rng.choice(words) + bytes([rng.randrange(4)])
    return bytes(out[:CHUNK])


def frame_features(frame: bytes) -> set[str]:
    """Qué ramas del decodificador recorre un frame: tipos de literales, de pesos y modos de secuencias."""
    features = set()
    descriptor = frame[4]
    single_segment = descriptor & 0x20
    position = 5 + (0 if single_segment else 1) + (0, 1, 2, 4)[descriptor & 3]
    position += {0: 1 if single_segment else 0, 1: 2, 2: 4, 3: 8}[descriptor >> 6]
    while True:
        header = int.from_bytes(frame[position:position + 3], "little")
        position += 3
        kind, size = (header >> 1) & 3, header >> 3
        features.add(("bloque-raw", "bloque-rle", "bloque-comprimido", "?")[kind])
        if kind == 2:
            block = frame[position:position + size]
            literal_kind, size_format = block[0] & 3, (block[0] >> 2) & 3
            if literal_kind < 2:
                header_size = {0: 1, 2: 1, 1: 2, 3: 3}[size_format]
                count = block[0] >> 3 if size_format in (0, 2) else int.from_bytes(block[:header_size], "little") >> 4
                count &= (1 << (5, 12, 5, 20)[size_format]) - 1
                features.add(("literales-raw", "literales-rle")[literal_kind])
                used = header_size + (count if literal_kind == 0 else 1)
            else:
                header_size, bits = {0: (3, 10), 1: (3, 10), 2: (4, 14), 3: (5, 18)}[size_format]
                value = int.from_bytes(block[:header_size], "little")
                used = header_size + ((value >> (4 + bits)) & ((1 << bits) - 1))
                features.add("flujos-1" if size_format == 0 else "flujos-4")
                if literal_kind == 2:
                    features.add("pesos-directos" if block[header_size] >= 128 else "pesos-fse")
                else:
                    features.add("treeless")
            sequences = block[used:]
            if sequences and sequences[0]:
                modes = sequences[1 if sequences[0] < 128 else 2 if sequences[0] < 255 else 3]
                for name, shift in (("LL", 6), ("OF", 4), ("ML", 2)):
                    features.add(f"{name}-{('predefinida', 'rle', 'fse', 'repetida')[(modes >> shift) & 3]}")
            else:
                features.add("sin-secuencias")
        position += 1 if kind == 1 else size
        if header & 1:
            return features


REQUIRED_FEATURES = {
    "bloque-raw", "bloque-rle", "bloque-comprimido", "literales-raw", "literales-rle", "flujos-1", "flujos-4",
    "pesos-directos", "pesos-fse", "treeless", "sin-secuencias",
    "LL-predefinida", "LL-rle", "LL-fse", "LL-repetida", "OF-predefinida", "OF-rle", "OF-fse", "OF-repetida",
    "ML-predefinida", "ML-rle", "ML-fse", "ML-repetida",
}


def _corpus() -> list[tuple[str, bytes, bytes]]:
    """(nombre, frame, original) para el arnés."""
    rng = random.Random(239)
    sources = b"".join(path.read_bytes() for path in sorted((ROOT / "kernel" / "src").rglob("*.rs")))[:1024 * 1024]
    samples = {
        "vacio": b"",
        "un-byte": b"x",
        "texto-corto": b"Portix: la raiz de la ISO va comprimida con zstd.\n" * 3,
        "fuentes-256k": sources[:CHUNK],
        "fuentes-1m": sources,
        "aleatorio": rng.randbytes(CHUNK),
        "ceros": bytes(CHUNK),
        "periodo-7": (b"abcdefg" * (CHUNK // 7 + 1))[:CHUNK],
        "alfabeto-4": bytes(rng.choice(b"ACGT") for _ in range(CHUNK)),
        "256-simbolos": bytes(min(255, int(rng.expovariate(0.02))) for _ in range(CHUNK)),
        "mezcla": b"".join(rng.choice([bytes(4096), rng.randbytes(4096), sources[i * 4096:(i + 1) * 4096]])
                           for i in range(64)),
        "literales-iguales": _same_literals(),
        "secuencias-constantes": _constant_sequences(),
        "estadisticas-repetidas": _repeated_statistics(),
        "alfabeto-8": bytes(rng.randrange(8) if rng.random() < 0.5 else 0 for _ in range(100_000)),
    }
    corpus = []
    blocks = _pack_blocks()
    blob = rootfs_pack.pack(1 << 16, list(range(0, 2 * len(blocks), 2)), blocks)
    for chunk, (offset, size, raw) in enumerate(_chunk_frames(blob, blocks)):
        corpus.append((f"rootfs-pack-trozo-{chunk}", blob[offset:offset + size], raw))
    for name, data in samples.items():
        for level in (1, 3, 19):
            if level == 19 and len(data) > CHUNK:
                level = 9           # el nivel 19 de 1 MiB tarda; el 9 ya hace varios bloques
            frame = zstandard.ZstdCompressor(level=level).compress(data)
            corpus.append((f"{name}-n{level}", frame, data))
        variant = zstandard.ZstdCompressor(level=3, write_checksum=True, write_content_size=False).compress(data)
        corpus.append((f"{name}-suma-sin-tamano", variant, data))
    return corpus


def _pack_blocks() -> list[bytes]:
    """150 bloques de 4 KiB variados (fuentes, aleatorios, casi vacíos): tres trozos, el último corto."""
    rng = random.Random(2390)
    sources = b"".join(path.read_bytes() for path in sorted((ROOT / "scripts").glob("*.py")))
    blocks = []
    for number in range(150):
        kind = number % 3
        if kind == 0:
            block = sources[number * 4096:(number + 1) * 4096].ljust(4096, b"\0")
        elif kind == 1:
            block = rng.randbytes(4096)
        else:
            block = bytes(4095) + bytes([number])
        blocks.append(block)
    return blocks


def _chunk_frames(blob: bytes, blocks: list[bytes]) -> list[tuple[int, int, bytes]]:
    """(desplazamiento, bytes, trozo descomprimido esperado) de cada frame del blob."""
    chunk_count, table = struct.unpack_from("<II", blob, 0x34)
    result = []
    for chunk in range(chunk_count):
        offset, size, _, _ = rootfs_pack.CHUNK_ENTRY.unpack_from(blob, table + chunk * rootfs_pack.CHUNK_ENTRY.size)
        per_chunk = rootfs_pack.BLOCKS_PER_CHUNK
        result.append((offset, size, b"".join(blocks[chunk * per_chunk:(chunk + 1) * per_chunk])))
    return result


def _write_corpus(path: Path, corpus: list[tuple[str, bytes, bytes]]) -> None:
    with open(path, "wb") as f:
        for name, frame, data in corpus:
            encoded = name.encode()
            f.write(struct.pack("<I", len(encoded)) + encoded)
            f.write(struct.pack("<I", len(frame)) + frame)
            f.write(struct.pack("<I", len(data)) + data)


HARNESS = r'''
// Un módulo en línea con `#[path]` hace de carpeta: `zstd.rs` encuentra sus submódulos en `zstd/`,
// como en el núcleo (un `#[path]` sobre el fichero los buscaría junto a él).
#[path = "@STORAGE@"] mod storage { pub mod zstd; pub mod crc32; }
use storage::{zstd, crc32};

struct Record { name: String, frame: Vec<u8>, data: Vec<u8> }

fn corpus() -> Vec<Record> {
    let bytes = std::fs::read(std::env::var("PORTIX_ZSTD_CORPUS").expect("PORTIX_ZSTD_CORPUS")).unwrap();
    let mut at = 0usize;
    let take = |at: &mut usize| -> Vec<u8> {
        let size = u32::from_le_bytes(bytes[*at..*at + 4].try_into().unwrap()) as usize;
        let value = bytes[*at + 4..*at + 4 + size].to_vec();
        *at += 4 + size;
        value
    };
    let mut records = Vec::new();
    while at < bytes.len() {
        let name = String::from_utf8(take(&mut at)).unwrap();
        let frame = take(&mut at);
        let data = take(&mut at);
        records.push(Record { name, frame, data });
    }
    records
}

#[test] fn crc32_matches_reference() {
    assert_eq!(crc32::crc32(b"123456789"), 0xCBF4_3926);
    assert_eq!(crc32::crc32(b""), 0);
}

#[test] fn predefined_tables_are_valid() {
    assert!(zstd::predefined_tables_are_valid());
}

#[test] fn corpus_decompresses_exactly() {
    let records = corpus();
    assert!(records.len() >= 40, "corpus corto: {}", records.len());
    let mut decoder = zstd::ZstdDecoder::new();
    for record in &records {
        let mut output = vec![0u8; record.data.len()];
        let written = decoder.decompress(&record.frame, &mut output)
            .unwrap_or_else(|e| panic!("{}: {:?}", record.name, e));
        assert_eq!(written, record.data.len(), "{}", record.name);
        assert!(output == record.data, "{}: bytes distintos", record.name);
        assert_eq!(crc32::crc32(&output), crc32::crc32(&record.data), "{}", record.name);
    }
    println!("CORPUS_OK {}", records.len());
}

#[test] fn wrong_output_size_is_an_error() {
    let mut decoder = zstd::ZstdDecoder::new();
    for record in corpus().iter().filter(|r| !r.data.is_empty()) {
        let mut short = vec![0u8; record.data.len() - 1];
        assert!(decoder.decompress(&record.frame, &mut short).is_err(), "{}: corta", record.name);
        let mut long = vec![0u8; record.data.len() + 1];
        assert!(decoder.decompress(&record.frame, &mut long).is_err(), "{}: larga", record.name);
    }
}

#[test] fn damaged_frames_never_panic() {
    let mut seed = 0x2390_u64;
    let mut next = move || { seed ^= seed << 13; seed ^= seed >> 7; seed ^= seed << 17; seed };
    let mut decoder = zstd::ZstdDecoder::new();
    let mut tried = 0usize;
    for record in corpus().iter().filter(|r| r.frame.len() > 8 && r.data.len() <= 300 * 1024) {
        for round in 0..60 {
            let mut frame = record.frame.clone();
            match round % 3 {
                0 => { let at = (next() as usize) % frame.len(); frame[at] ^= 1 << (next() % 8); }
                1 => { for _ in 0..4 { let at = (next() as usize) % frame.len(); frame[at] = next() as u8; } }
                _ => { let size = (next() as usize) % frame.len(); frame.truncate(size); }
            }
            let mut output = vec![0u8; record.data.len()];
            let _ = decoder.decompress(&frame, &mut output);
            tried += 1;
        }
    }
    assert!(tried > 1000, "pocos frames dañados: {}", tried);
    println!("DANADOS_OK {}", tried);
}
'''


class OwnZstdDecoderTest(unittest.TestCase):
    def setUp(self):
        if zstandard is None:
            if rust_anfitrion.EN_CI:
                self.fail("la CI no tiene zstandard (requirements-dev.txt)")
            self.skipTest("sin zstandard")

    def test_corpus_covers_every_decoder_branch(self):
        covered = set().union(*(frame_features(frame) for _, frame, _ in _corpus()))
        self.assertEqual(REQUIRED_FEATURES - covered, set(), "ramas del decodificador sin ningún frame del corpus")

    def test_kernel_decoder_matches_libzstd(self):
        with tempfile.TemporaryDirectory() as tmp:
            corpus_path = Path(tmp) / "corpus.bin"
            _write_corpus(corpus_path, _corpus())
            os.environ["PORTIX_ZSTD_CORPUS"] = str(corpus_path)
            try:
                output = rust_anfitrion.correr(self, "t239_zstd", HARNESS.replace("@STORAGE@", str(STORAGE)),
                                               args=("--nocapture",))
            finally:
                os.environ.pop("PORTIX_ZSTD_CORPUS", None)
        self.assertRegex(output, r"CORPUS_OK \d+")
        self.assertRegex(output, r"DANADOS_OK \d+")


class RootfsPackTest(unittest.TestCase):
    def setUp(self):
        if zstandard is None:
            if rust_anfitrion.EN_CI:
                self.fail("la CI no tiene zstandard (requirements-dev.txt)")
            self.skipTest("sin zstandard")
        self.blocks = _pack_blocks()
        self.index = [3 * number + 1 for number in range(len(self.blocks))]
        self.blob = rootfs_pack.pack(1 << 20, self.index, self.blocks)

    def test_round_trip(self):
        logical, blocks = rootfs_pack.unpack(self.blob)
        self.assertEqual(logical, 1 << 20)
        self.assertEqual(blocks, dict(zip(self.index, self.blocks)))

    def test_same_bytes_twice(self):
        self.assertEqual(rootfs_pack.pack(1 << 20, self.index, self.blocks), self.blob)

    def test_fields_the_loaders_read(self):
        # stage2 mira la firma y el u64 del byte 32 (< 4 GiB); el cargador UEFI, la firma.
        self.assertEqual(self.blob[:8], b"PXRDISK1")
        version, block_size, logical, present, total = struct.unpack_from("<IIQQQ", self.blob, 8)
        self.assertEqual((version, block_size, logical, present), (2, 4096, 1 << 20, 150))
        self.assertEqual(total, len(self.blob))
        self.assertEqual(total % 4096, 0)

    def test_frames_follow_each_other_from_the_data_offset(self):
        data_offset, index_sum, per_chunk, chunk_count = struct.unpack_from("<IIII", self.blob, 0x28)
        self.assertEqual(data_offset % 4096, 0)
        self.assertEqual(index_sum, sum(self.index) & 0xFFFFFFFF)
        self.assertEqual((per_chunk, chunk_count), (rootfs_pack.BLOCKS_PER_CHUNK, 3))
        expected = data_offset
        for offset, size, raw in _chunk_frames(self.blob, self.blocks):
            self.assertEqual(offset, expected)
            frame = self.blob[offset:offset + size]
            self.assertEqual(frame[:4], b"\x28\xb5\x2f\xfd")
            params = zstandard.get_frame_parameters(frame)
            self.assertFalse(params.has_checksum, "el frame no lleva XXH64: la CRC va en la tabla")
            self.assertEqual(params.content_size, len(raw))
            expected += size
        self.assertLessEqual(expected, len(self.blob))

    def test_damage_is_detected(self):
        damaged = bytearray(self.blob)
        damaged[struct.unpack_from("<I", self.blob, 0x28)[0] + 10] ^= 0x40
        with self.assertRaisesRegex(ValueError, "CRC del frame"):
            rootfs_pack.unpack(bytes(damaged))
        damaged = bytearray(self.blob)
        damaged[4096] ^= 1
        with self.assertRaisesRegex(ValueError, "CRC del índice"):
            rootfs_pack.unpack(bytes(damaged))

    def test_unordered_index_is_refused(self):
        with self.assertRaises(ValueError):
            rootfs_pack.pack(1 << 20, [5, 4], self.blocks[:2])


if __name__ == "__main__":
    unittest.main()
