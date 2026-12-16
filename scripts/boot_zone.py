"""[T-238] Zona de arranque de `install` sin copias del núcleo.

La zona de arranque es el principio de `portix.img` hasta la raíz ext2: MBR con la
tabla de particiones, stage2, el núcleo en bruto y la FAT de arranque (`/boot`), que
lleva el núcleo otras dos veces (`/kernel.bin` y `/PORTIX/KERNEL.BIN`, el que lee el
cargador UEFI). Hasta T-238 la raíz guardaba la zona entera en
`/usr/lib/portix/arranque.img`: tres copias del núcleo.

Ahora la raíz guarda:

- `arranque.img` con ceros donde va el núcleo (huecos: en la ext2 no ocupan bloques);
- el núcleo una vez, en `/usr/lib/portix/kernel.bin`;
- `arranque.piezas`: en qué bytes de la zona escribe `install` cada fichero.

`install` (kernel/src/drivers/storage/instalador.rs) escribe la zona y encima las
piezas. El build comprueba que la zona así compuesta es, byte a byte, la de
`portix.img` (`split_boot_zone`), y `scripts/ci_arranque.py` instala desde la ISO
en un disco vacío y lo arranca en BIOS y en UEFI.
"""
from __future__ import annotations

import io
from dataclasses import dataclass

import iso_rootfs

DISK_SECTOR = 512
BOOT_ZONE_IN_ROOT = "/usr/lib/portix/arranque.img"
KERNEL_IN_ROOT = "/usr/lib/portix/kernel.bin"
BOOT_PIECES_IN_ROOT = "/usr/lib/portix/arranque.piezas"
# Ficheros de la FAT de arranque que son el núcleo: (directorio 8.3 o None para la raíz, nombre 8.3).
KERNEL_FILES_IN_BOOT_FAT = ((None, b"KERNEL  BIN"), (b"PORTIX     ", b"KERNEL  BIN"))
MANIFEST_HEADER = (
    "# T-238: lo que `install` escribe encima de arranque.img.\n"
    "# Cada línea: byte de la zona de arranque (múltiplo de 512) y fichero de la raíz.\n"
)


@dataclass(frozen=True)
class BootPiece:
    """Un fichero de la raíz que `install` escribe en el byte `offset` de la zona de arranque."""
    offset: int
    source: str


def kernel_offsets(zone: bytes, kernel_size: int, kernel_lba: int, boot_fat_offset: int) -> list[int]:
    """Bytes de la zona donde está el núcleo: en bruto (para stage2) y sus ficheros en la FAT."""
    offsets = [kernel_lba * DISK_SECTOR]
    image = io.BytesIO(zone)
    for directory83, name83 in KERNEL_FILES_IN_BOOT_FAT:
        try:
            extent = iso_rootfs.fat32_file_extent(image, boot_fat_offset, directory83, name83)
        except RuntimeError:
            if directory83 is None:
                raise
            continue                       # sin BOOTX64.EFI no hay \PORTIX\KERNEL.BIN
        if extent.size != kernel_size:
            raise RuntimeError(f"{name83!r} de la FAT de arranque mide {extent.size} B y el núcleo {kernel_size}")
        if not extent.contiguous:
            raise RuntimeError(f"{name83!r} no está contiguo en la FAT de arranque")
        offsets.append(boot_fat_offset + extent.offset)
    return offsets


def strip_piece(zone: bytes, offsets: list[int], piece: bytes) -> bytes:
    """Devuelve la zona con ceros donde está `piece`; falla si no está exactamente ahí."""
    template = bytearray(zone)
    previous_end = DISK_SECTOR             # el sector 0 (MBR) no puede ser una pieza
    for offset in sorted(offsets):
        if offset % DISK_SECTOR or offset < previous_end or offset + len(piece) > len(zone):
            raise RuntimeError(f"pieza en el byte {offset}: desalineada, solapada o fuera de la zona")
        if zone[offset:offset + len(piece)] != piece:
            raise RuntimeError(f"en el byte {offset} de la zona de arranque no está la pieza")
        template[offset:offset + len(piece)] = bytes(len(piece))
        previous_end = offset + len(piece)
    return bytes(template)


def compose_boot_zone(template: bytes, pieces: list[BootPiece], files: dict[str, bytes]) -> bytes:
    """Lo que hace `install`: la zona y, encima, cada pieza en su byte."""
    zone = bytearray(template)
    for piece in pieces:
        data = files[piece.source]
        zone[piece.offset:piece.offset + len(data)] = data
    return bytes(zone)


def render_manifest(pieces: list[BootPiece]) -> str:
    return MANIFEST_HEADER + "".join(f"{p.offset} {p.source}\n" for p in pieces)


def parse_manifest(text: str) -> list[BootPiece]:
    """Mismo formato que lee `instalador.rs`: líneas «byte fichero»; vacías y con # se saltan."""
    pieces = []
    for number, line in enumerate(text.splitlines(), 1):
        line = line.strip()
        if not line or line.startswith("#"):
            continue
        fields = line.split()
        if len(fields) != 2 or not fields[0].isdigit() or not fields[1].startswith("/"):
            raise ValueError(f"línea {number} de arranque.piezas: «{line}»")
        pieces.append(BootPiece(int(fields[0]), fields[1]))
    return pieces


def split_boot_zone(zone: bytes, kernel: bytes, kernel_lba: int, boot_fat_offset: int) -> tuple[bytes, list[BootPiece]]:
    """Separa la zona en la plantilla sin núcleo y las piezas; comprueba que se recompone igual."""
    offsets = kernel_offsets(zone, len(kernel), kernel_lba, boot_fat_offset)
    template = strip_piece(zone, offsets, kernel)
    pieces = [BootPiece(offset, KERNEL_IN_ROOT) for offset in offsets]
    if compose_boot_zone(template, pieces, {KERNEL_IN_ROOT: kernel}) != zone:
        raise RuntimeError("la zona de arranque compuesta con las piezas no es la de portix.img")
    if parse_manifest(render_manifest(pieces)) != pieces:
        raise RuntimeError("arranque.piezas no se lee como se escribió")
    return template, pieces
