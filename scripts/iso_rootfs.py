"""Una sola copia de la raíz en la ISO (T-236, RFC-0013).

La ISO lleva la raíz ext2 empaquetada (PXRDISK1) una sola vez: como `\\PORTIX\\ROOTFS.PXR` dentro
de la FAT de UEFI (`efi.img`). El arranque BIOS (stage2, `load_ramdisk_cd`) la lee de ahí por su
posición en el CD: el build busca `efi.img` en el catálogo El Torito, el fichero dentro de la FAT
y escribe en stage2 cuántos sectores de CD hay desde la imagen de arranque BIOS hasta la raíz.

Este módulo hace esa parte sin depender del resto de `build.py`, para poder probarla con ISO de
prueba (`scripts/test_t236_single_rootfs.py`) y comprobar la ISO de verdad en la CI
(`scripts/ci_arranque.py`).
"""
from __future__ import annotations

import struct
from dataclasses import dataclass
from typing import BinaryIO

CD_SECTOR = 2048
ROOTFS_MAGIC = b"PXRDISK1"
ROOTFS_HEADER_SIZE = 4096
ROOTFS_MIN_SIZE = 8192          # lo mismo que exige stage2
# Marca de stage2 (`boot/stage2.asm`, `rootfs_cd_marker`): detrás va el dword que se parchea.
STAGE2_ROOTFS_MARKER = b"PXRCDREL"
STAGE2_OFFSET_IN_BOOT_IMAGE = 512   # boot.bin ocupa el sector 0 de la imagen de arranque
STAGE2_SIZE = 512 * 64

EL_TORITO_DESCRIPTOR_SECTOR = 17
FAT_ROOTFS_DIR = b"PORTIX     "
FAT_ROOTFS_NAME = b"ROOTFS  PXR"


@dataclass(frozen=True)
class ElToritoImages:
    catalog_lba: int
    bios_lba: int
    efi_lba: int | None


@dataclass(frozen=True)
class FatFileExtent:
    """Un fichero de una FAT: byte donde empieza dentro del volumen, tamaño y si es contiguo."""
    offset: int
    size: int
    contiguous: bool


def read_el_torito(iso: BinaryIO) -> ElToritoImages:
    """LBA de la imagen de arranque BIOS y de la de UEFI (si la hay) según el catálogo."""
    iso.seek(EL_TORITO_DESCRIPTOR_SECTOR * CD_SECTOR)
    descriptor = iso.read(CD_SECTOR)
    if descriptor[0] != 0 or descriptor[1:6] != b"CD001" or not descriptor[7:30].startswith(b"EL TORITO"):
        raise RuntimeError("ISO sin descriptor El Torito")
    catalog_lba = struct.unpack_from("<I", descriptor, 0x47)[0]
    iso.seek(catalog_lba * CD_SECTOR)
    catalog = iso.read(CD_SECTOR)
    if catalog[0] != 1 or catalog[30:32] != b"\x55\xAA" or catalog[32] != 0x88:
        raise RuntimeError("catálogo El Torito inválido")
    bios_lba = struct.unpack_from("<I", catalog, 32 + 8)[0]
    return ElToritoImages(catalog_lba, bios_lba, _efi_image_lba(catalog))


def _efi_image_lba(catalog: bytes) -> int | None:
    """Primera entrada arrancable de una sección con plataforma EFI (0xEF)."""
    position = 64
    while position + 32 <= len(catalog):
        header = catalog[position]
        if header not in (0x90, 0x91):
            return None
        platform = catalog[position + 1]
        entries = struct.unpack_from("<H", catalog, position + 2)[0]
        for index in range(entries):
            entry = position + 32 * (index + 1)
            if platform == 0xEF and catalog[entry] == 0x88:
                return struct.unpack_from("<I", catalog, entry + 8)[0]
        if header == 0x91:
            return None
        position += 32 * (entries + 1)
    return None


FAT16_MIN_CLUSTERS = 4085      # por debajo es FAT12 (especificación de Microsoft, «FAT type determination»)
FAT32_MIN_CLUSTERS = 65525
FAT16_END_OF_CHAIN = 0xFFF8
FAT32_END_OF_CHAIN = 0x0FFFFFF8


@dataclass(frozen=True)
class FatGeometry:
    """[T-239] Disposición de una FAT16 o FAT32, leída de su BPB. Los desplazamientos son bytes
    desde el principio del volumen. FAT16 (la ESP de la ISO desde T-239) tiene el directorio raíz
    en una región fija; FAT32 (la ESP de `portix.img`), en una cadena de clusters."""
    bits: int
    bytes_per_sector: int
    cluster_size: int
    cluster_count: int
    fat_offset: int
    fat_size: int
    root_offset: int
    root_size: int
    root_cluster: int
    data_offset: int

    @property
    def end_of_chain(self) -> int:
        return FAT16_END_OF_CHAIN if self.bits == 16 else FAT32_END_OF_CHAIN


def read_fat_geometry(boot_sector: bytes) -> FatGeometry:
    """El tipo sale del número de clusters, como manda la especificación (y como hace el firmware)."""
    bytes_per_sector = struct.unpack_from("<H", boot_sector, 11)[0]
    sectors_per_cluster = boot_sector[13]
    reserved_sectors = struct.unpack_from("<H", boot_sector, 14)[0]
    fat_count = boot_sector[16]
    root_entries = struct.unpack_from("<H", boot_sector, 17)[0]
    total_sectors = struct.unpack_from("<H", boot_sector, 19)[0] or struct.unpack_from("<I", boot_sector, 32)[0]
    sectors_per_fat = struct.unpack_from("<H", boot_sector, 22)[0] or struct.unpack_from("<I", boot_sector, 36)[0]
    if bytes_per_sector == 0 or sectors_per_cluster == 0 or sectors_per_fat == 0 or fat_count == 0:
        raise RuntimeError("la imagen no tiene un BPB de FAT")
    root_sectors = -(-root_entries * 32 // bytes_per_sector)
    data_sector = reserved_sectors + fat_count * sectors_per_fat + root_sectors
    cluster_count = (total_sectors - data_sector) // sectors_per_cluster
    if cluster_count < FAT16_MIN_CLUSTERS:
        raise RuntimeError(f"FAT12 ({cluster_count} clusters): ni el cargador UEFI ni el build la usan")
    bits = 16 if cluster_count < FAT32_MIN_CLUSTERS else 32
    return FatGeometry(
        bits=bits,
        bytes_per_sector=bytes_per_sector,
        cluster_size=sectors_per_cluster * bytes_per_sector,
        cluster_count=cluster_count,
        fat_offset=reserved_sectors * bytes_per_sector,
        fat_size=sectors_per_fat * bytes_per_sector,
        root_offset=(reserved_sectors + fat_count * sectors_per_fat) * bytes_per_sector,
        root_size=root_sectors * bytes_per_sector,
        root_cluster=struct.unpack_from("<I", boot_sector, 44)[0] if bits == 32 else 0,
        data_offset=data_sector * bytes_per_sector,
    )


def fat_entries(geometry: FatGeometry, fat: bytes) -> list[int]:
    """Las entradas de la primera FAT (las de FAT32 sin sus 4 bits altos reservados)."""
    if geometry.bits == 16:
        return list(struct.unpack_from(f"<{len(fat) // 2}H", fat))
    return [entry & 0x0FFFFFFF for entry in struct.unpack_from(f"<{len(fat) // 4}I", fat)]


def fat_file_extent(image: BinaryIO, base: int, directory83: bytes | None, name83: bytes) -> FatFileExtent:
    """Busca `directory83/name83` en la FAT16 o FAT32 que empieza en el byte `base` de `image`.

    Con `directory83` a None busca en el directorio raíz (T-238: `/kernel.bin`)."""
    image.seek(base)
    geometry = read_fat_geometry(image.read(512))
    image.seek(base + geometry.fat_offset)
    entries = fat_entries(geometry, image.read(geometry.fat_size))

    def chain(cluster: int) -> list[int]:
        clusters = []
        while 2 <= cluster < geometry.end_of_chain and cluster < len(entries) and len(clusters) < 1 << 22:
            clusters.append(cluster)
            cluster = entries[cluster]
        return clusters

    def directory_areas(cluster: int | None) -> list[tuple[int, int]]:
        if cluster is None and geometry.bits == 16:
            return [(geometry.root_offset, geometry.root_size)]
        start = geometry.root_cluster if cluster is None else cluster
        return [(geometry.data_offset + (c - 2) * geometry.cluster_size, geometry.cluster_size) for c in chain(start)]

    def find(directory_cluster: int | None, name: bytes) -> tuple[int, int] | None:
        for offset, size in directory_areas(directory_cluster):
            image.seek(base + offset)
            area = image.read(size)
            for i in range(0, size, 32):
                if area[i] == 0:
                    return None
                if area[i] == 0xE5 or area[i + 11] == 0x0F:
                    continue
                if area[i:i + 11] == name:
                    high = struct.unpack_from("<H", area, i + 20)[0] if geometry.bits == 32 else 0
                    low = struct.unpack_from("<H", area, i + 26)[0]
                    return high << 16 | low, struct.unpack_from("<I", area, i + 28)[0]
        return None

    if directory83 is None:
        found = find(None, name83)
    else:
        directory = find(None, directory83)
        found = find(directory[0], name83) if directory else None
    if not found:
        raise RuntimeError(f"{name83!r} no está en la FAT")
    first_cluster, size = found
    clusters = chain(first_cluster)
    contiguous = (len(clusters) * geometry.cluster_size >= size
                  and all(b == a + 1 for a, b in zip(clusters, clusters[1:])))
    return FatFileExtent(geometry.data_offset + (first_cluster - 2) * geometry.cluster_size, size, contiguous)


def is_rootfs_header(sector: bytes) -> bool:
    """Cabecera PXRDISK1 que stage2 aceptaría: marca y tamaño total entre 8 KiB y 4 GiB."""
    if len(sector) < 40 or sector[:8] != ROOTFS_MAGIC:
        return False
    total = struct.unpack_from("<Q", sector, 32)[0]
    return ROOTFS_MIN_SIZE <= total < 1 << 32


def rootfs_copies(iso: BinaryIO) -> list[int]:
    """LBA de cada sector de CD que empieza por una cabecera PXRDISK1 válida.

    La cadena `PXRDISK1` también está dentro del núcleo (el driver del ramdisk), pero no al
    principio de un sector ni seguida de un tamaño válido: no cuenta."""
    copies = []
    iso.seek(0)
    lba = 0
    while True:
        sector = iso.read(CD_SECTOR)
        if not sector:
            return copies
        if is_rootfs_header(sector):
            copies.append(lba)
        lba += 1


def find_stage2_marker(boot_image: bytes) -> int:
    """Byte de la imagen de arranque donde va el dword de stage2 (justo detrás de la marca)."""
    stage2 = boot_image[STAGE2_OFFSET_IN_BOOT_IMAGE:STAGE2_OFFSET_IN_BOOT_IMAGE + STAGE2_SIZE]
    position = stage2.find(STAGE2_ROOTFS_MARKER)
    if position < 0 or stage2.find(STAGE2_ROOTFS_MARKER, position + 1) >= 0:
        raise RuntimeError("stage2 no lleva una y solo una marca PXRCDREL (¿boot/stage2.asm sin T-236?)")
    return STAGE2_OFFSET_IN_BOOT_IMAGE + position + len(STAGE2_ROOTFS_MARKER)


@dataclass(frozen=True)
class RootfsPlacement:
    rootfs_lba: int
    relative_sectors: int


def point_stage2_to_efi_rootfs(iso_path, boot_image_length: int, expected_header: bytes) -> RootfsPlacement:
    """Escribe en el stage2 de la ISO cuántos sectores de CD hay desde la imagen de arranque BIOS
    hasta `\\PORTIX\\ROOTFS.PXR` de `efi.img`. Se llama antes de la Boot Information Table, que
    suma estos bytes."""
    with open(iso_path, "r+b") as iso:
        images = read_el_torito(iso)
        if images.efi_lba is None:
            raise RuntimeError("la ISO no tiene imagen de arranque UEFI en el catálogo")
        efi_start = images.efi_lba * CD_SECTOR
        extent = fat_file_extent(iso, efi_start, FAT_ROOTFS_DIR, FAT_ROOTFS_NAME)
        if not extent.contiguous:
            raise RuntimeError("ROOTFS.PXR no es contiguo en efi.img: stage2 no podría leerlo de una vez")
        if extent.offset % CD_SECTOR:
            raise RuntimeError(f"ROOTFS.PXR empieza en el byte {extent.offset} de efi.img, que no es "
                               "múltiplo de 2048: stage2 lee sectores de CD enteros")
        rootfs_lba = images.efi_lba + extent.offset // CD_SECTOR
        iso.seek(rootfs_lba * CD_SECTOR)
        if iso.read(len(expected_header)) != expected_header:
            raise RuntimeError(f"en el LBA {rootfs_lba} no está la cabecera de ROOTFS.PXR")
        iso.seek(images.bios_lba * CD_SECTOR)
        boot_image = iso.read(boot_image_length)
        field = find_stage2_marker(boot_image)
        relative = rootfs_lba - images.bios_lba
        if not 0 < relative < 1 << 31:
            raise RuntimeError(f"ROOTFS.PXR (LBA {rootfs_lba}) va antes de la imagen BIOS (LBA {images.bios_lba})")
        iso.seek(images.bios_lba * CD_SECTOR + field)
        iso.write(struct.pack("<I", relative))
    return RootfsPlacement(rootfs_lba, relative)
