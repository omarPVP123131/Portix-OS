"""[T-239] Blob PXRDISK1 versión 2: la raíz ext2 de la ISO con los bloques comprimidos con zstd.

La versión 1 guardaba tal cual los bloques de 4 KiB que no son todo ceros (~40 MiB). La 2 los
agrupa en trozos de `BLOCKS_PER_CHUNK` bloques presentes (256 KiB) y comprime cada trozo como
un frame zstd independiente de nivel `ZSTD_LEVEL`: el núcleo descomprime sólo el trozo que se
lee (`kernel/src/drivers/storage/ramdisk.rs`) con su propio decodificador (`zstd.rs`, sin crates:
RFC-0024, regla 1). Algoritmo, nivel y tamaño de trozo salen de la medida de
`docs/evidencias/t239/medida.md`.

Formato (todo little-endian; lo que no cambia respecto a la versión 1 sigue en su sitio, para que
los cargadores, que sólo miran la firma y el tamaño total, no cambien):

    0x0000  b"PXRDISK1"                 firma
    0x0008  u32 versión (2)
    0x000C  u32 tamaño de bloque (4096)
    0x0010  u64 bloques lógicos
    0x0018  u64 bloques presentes (n)
    0x0020  u64 tamaño total del blob (múltiplo de 4096)
    0x0028  u32 desplazamiento del primer frame (múltiplo de 4096)
    0x002C  u32 suma u32 del índice (identifica la raíz para la persistencia, como en la 1)
    0x0030  u32 bloques presentes por trozo
    0x0034  u32 número de trozos (m = ⌈n / bloques por trozo⌉)
    0x0038  u32 desplazamiento de la tabla de trozos
    0x003C  u32 CRC-32 de [0x1000, primer frame): índice y tabla de trozos
    0x1000  u32[n]  índice: bloque lógico de cada bloque presente, ordenado y sin repetir
    tabla   m × {u32 desplazamiento del frame, u32 bytes del frame,
                 u32 CRC-32 del frame, u32 CRC-32 del trozo descomprimido}
    datos   los m frames seguidos; ceros hasta el múltiplo de 4096

Los frames no llevan la suma XXH64 de zstd: la CRC-32 de la tabla (la de zlib) cubre el frame
y el trozo descomprimido. El núcleo comprueba las CRC de todos los frames al arrancar (un CD
dañado rechaza la raíz con un motivo claro) y la del trozo al descomprimirlo.
"""
from __future__ import annotations

import struct
import zlib

MAGIC = b"PXRDISK1"
VERSION = 2
BLOCK_SIZE = 4096
BLOCKS_PER_CHUNK = 64
ZSTD_LEVEL = 19
# Versión de la biblioteca fijada en requirements-dev.txt: otra puede producir otros bytes.
ZSTANDARD_VERSION = "0.26.0"

HEADER_FORMAT = "<IIQQQIIIIII"          # desde el byte 8
CHUNK_ENTRY = struct.Struct("<IIII")


def _align(value: int, alignment: int) -> int:
    return (value + alignment - 1) // alignment * alignment


def _compressor():
    try:
        import zstandard
    except ImportError as error:
        raise SystemExit("[ERROR] falta el módulo zstandard para comprimir la raíz de la ISO: "
                         "pip install -r requirements-dev.txt") from error
    if zstandard.__version__ != ZSTANDARD_VERSION:
        raise SystemExit(f"[ERROR] zstandard {zstandard.__version__} en vez de {ZSTANDARD_VERSION} "
                         "(requirements-dev.txt): la raíz de la ISO no sería reproducible")
    return zstandard.ZstdCompressor(level=ZSTD_LEVEL, write_checksum=False, write_content_size=True)


def pack(logical_blocks: int, index: list[int], blocks: list[bytes]) -> bytes:
    """El blob versión 2 de los bloques presentes `blocks` (en el orden de `index`)."""
    if len(index) != len(blocks) or any(len(block) != BLOCK_SIZE for block in blocks):
        raise ValueError("índice y bloques no casan")
    if any(b >= a for a, b in zip(index[1:], index)) or (index and index[-1] >= logical_blocks):
        raise ValueError("índice desordenado o fuera del disco lógico")
    compressor = _compressor()
    count = len(index)
    chunk_count = (count + BLOCKS_PER_CHUNK - 1) // BLOCKS_PER_CHUNK
    table_offset = _align(BLOCK_SIZE + 4 * count, 8)
    data_offset = _align(table_offset + CHUNK_ENTRY.size * chunk_count, BLOCK_SIZE)
    frames, table, position = [], bytearray(), data_offset
    for chunk in range(chunk_count):
        raw = b"".join(blocks[chunk * BLOCKS_PER_CHUNK:(chunk + 1) * BLOCKS_PER_CHUNK])
        frame = compressor.compress(raw)
        table += CHUNK_ENTRY.pack(position, len(frame), zlib.crc32(frame), zlib.crc32(raw))
        frames.append(frame)
        position += len(frame)
    total = _align(position, BLOCK_SIZE)
    metadata = bytearray(data_offset - BLOCK_SIZE)
    struct.pack_into(f"<{count}I", metadata, 0, *index)
    metadata[table_offset - BLOCK_SIZE:table_offset - BLOCK_SIZE + len(table)] = table
    header = bytearray(BLOCK_SIZE)
    header[0:8] = MAGIC
    struct.pack_into(HEADER_FORMAT, header, 8, VERSION, BLOCK_SIZE, logical_blocks, count, total, data_offset,
                     sum(index) & 0xFFFFFFFF, BLOCKS_PER_CHUNK, chunk_count, table_offset, zlib.crc32(metadata))
    blob = bytes(header) + bytes(metadata) + b"".join(frames)
    return blob + bytes(total - len(blob))


def unpack(blob: bytes) -> tuple[int, dict[int, bytes]]:
    """Lector de referencia (pruebas y medidas): (bloques lógicos, {bloque lógico: datos})."""
    import zstandard
    if blob[0:8] != MAGIC:
        raise ValueError("firma PXRDISK1 ausente")
    (version, block_size, logical, count, total, data_offset, index_sum, per_chunk, chunk_count, table_offset,
     metadata_crc) = struct.unpack_from(HEADER_FORMAT, blob, 8)
    if version != VERSION or block_size != BLOCK_SIZE or total != len(blob):
        raise ValueError("cabecera no válida")
    if zlib.crc32(blob[BLOCK_SIZE:data_offset]) != metadata_crc:
        raise ValueError("CRC del índice y la tabla incorrecta")
    index = list(struct.unpack_from(f"<{count}I", blob, BLOCK_SIZE))
    if sum(index) & 0xFFFFFFFF != index_sum:
        raise ValueError("suma del índice incorrecta")
    decompressor = zstandard.ZstdDecompressor()
    result = {}
    for chunk in range(chunk_count):
        offset, size, frame_crc, raw_crc = CHUNK_ENTRY.unpack_from(blob, table_offset + chunk * CHUNK_ENTRY.size)
        frame = blob[offset:offset + size]
        if zlib.crc32(frame) != frame_crc:
            raise ValueError(f"trozo {chunk}: CRC del frame incorrecta")
        raw = decompressor.decompress(frame)
        if zlib.crc32(raw) != raw_crc:
            raise ValueError(f"trozo {chunk}: CRC del trozo incorrecta")
        for at, block in enumerate(index[chunk * per_chunk:(chunk + 1) * per_chunk]):
            result[block] = raw[at * BLOCK_SIZE:(at + 1) * BLOCK_SIZE]
    return logical, result
