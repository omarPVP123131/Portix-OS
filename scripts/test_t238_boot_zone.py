#!/usr/bin/env python3
"""[T-238] La zona de arranque de `install` va en la raíz sin copias del núcleo.

Hasta T-238 la raíz guardaba `/usr/lib/portix/arranque.img` entera: el núcleo en
bruto y dos veces más dentro de la FAT de arranque. Estas pruebas construyen la FAT
de arranque con el mismo código del build (`build._build_boot_part`, pyfatfs de
verdad), arman la zona como `create_raw` y comprueban que:

- la plantilla que va a la raíz no lleva el núcleo ni una vez y, con las piezas de
  `arranque.piezas`, se recompone byte a byte (para varios tamaños de núcleo);
- una pieza que no está donde dice el manifiesto para el build;
- el manifiesto se lee igual que se escribe y rechaza líneas mal formadas;
- `build._write_boot_zone_for_install` deja en la raíz el núcleo una sola vez;
- la CI elige el disco libre de la lista de `install` y compara la zona de arranque;
- las rutas de Python y las de `instalador.rs` son las mismas.

Lo que hace `install` en el núcleo con esas piezas lo prueba `scripts/ci_arranque.py`
(instala desde la ISO en un disco vacío y lo arranca en BIOS y en UEFI).
"""
from __future__ import annotations

import random
import re
import shutil
import struct
import sys
import tempfile
import unittest
from contextlib import ExitStack
from pathlib import Path
from unittest import mock

sys.path.insert(0, str(Path(__file__).resolve().parent))
import boot_zone  # noqa: E402
import build  # noqa: E402
import install_check  # noqa: E402

REPO = Path(__file__).resolve().parent.parent
INSTALLER_RS = REPO / "kernel" / "src" / "drivers" / "storage" / "instalador.rs"
MIB = 1 << 20
KERNEL_PROBE = 64 * 1024          # trozo del núcleo que se busca para contar copias


def _random_bytes(size: int, seed: str) -> bytes:
    return random.Random(seed).randbytes(size)


def _kernel_copies(data: bytes, kernel: bytes) -> int:
    return data.count(kernel[:KERNEL_PROBE])


class BootZoneWithoutKernelCopiesTest(unittest.TestCase):
    def setUp(self):
        self.work = Path(tempfile.mkdtemp(prefix="t238-"))
        self.addCleanup(shutil.rmtree, self.work, ignore_errors=True)

    def _boot_zone(self, kernel_size: int) -> tuple[bytes, bytes, int]:
        """Zona como la de `create_raw`: MBR, stage2, núcleo en bruto y FAT de arranque."""
        kernel = _random_bytes(kernel_size, f"kernel-{kernel_size}")
        files = {
            "BOOTBIN": b"\xEB\x3C" + bytes(508) + b"\x55\xAA",
            "STAGE2BIN": _random_bytes(32 * 1024, "stage2"),
            "KERNELBIN": kernel,
            "EFIBIN": _random_bytes(20 * 1024, "efi"),
        }
        patches = {}
        for name, data in files.items():
            path = self.work / f"{name}.bin"
            path.write_bytes(data)
            patches[name] = path
        patches["BOOT_PART_IMG"] = self.work / "boot-part.img"
        with ExitStack() as stack:
            stack.enter_context(mock.patch.multiple(build, **patches))
            stack.enter_context(mock.patch.object(build, "log"))
            build._build_boot_part()
        boot_fat = patches["BOOT_PART_IMG"].read_bytes()
        patches["BOOT_PART_IMG"].unlink()
        sectors = build.KERNEL_LBA_START + kernel_size // 512 + 1
        kernel_end_lba = (sectors + 2047) // 2048 * 2048
        zone = bytearray(kernel_end_lba * 512 + len(boot_fat))
        zone[:512] = files["BOOTBIN"]
        zone[512:512 + len(files["STAGE2BIN"])] = files["STAGE2BIN"]
        zone[build.KERNEL_LBA_START * 512:build.KERNEL_LBA_START * 512 + kernel_size] = kernel
        zone[kernel_end_lba * 512:] = boot_fat
        return bytes(zone), kernel, kernel_end_lba * 512

    def test_template_has_no_kernel_and_composes_back(self):
        for kernel_size in (1_500_001, 1_572_864):        # sin y con múltiplo de 512
            with self.subTest(kernel_size=kernel_size):
                zone, kernel, fat_offset = self._boot_zone(kernel_size)
                self.assertEqual(_kernel_copies(zone, kernel), 3)       # lo que guardaba la raíz antes
                template, pieces = boot_zone.split_boot_zone(zone, kernel, build.KERNEL_LBA_START, fat_offset)
                self.assertEqual(_kernel_copies(template, kernel), 0)
                self.assertEqual(len(pieces), 3)
                self.assertEqual(pieces[0].offset, build.KERNEL_LBA_START * 512)
                self.assertTrue(all(p.source == boot_zone.KERNEL_IN_ROOT for p in pieces))
                self.assertEqual(boot_zone.compose_boot_zone(template, pieces, {boot_zone.KERNEL_IN_ROOT: kernel}), zone)

    def test_piece_that_is_not_in_place_stops_the_build(self):
        zone, kernel, fat_offset = self._boot_zone(1_500_001)
        offsets = boot_zone.kernel_offsets(zone, len(kernel), build.KERNEL_LBA_START, fat_offset)
        damaged = bytearray(zone)
        damaged[offsets[2] + 1000] ^= 0xFF                 # \PORTIX\KERNEL.BIN distinto del núcleo
        with self.assertRaisesRegex(RuntimeError, "no está la pieza"):
            boot_zone.split_boot_zone(bytes(damaged), kernel, build.KERNEL_LBA_START, fat_offset)
        with self.assertRaisesRegex(RuntimeError, "desalineada"):
            boot_zone.strip_piece(zone, [offsets[0] + 1], kernel)

    def test_manifest_round_trip_and_bad_lines(self):
        pieces = [boot_zone.BootPiece(34816, boot_zone.KERNEL_IN_ROOT), boot_zone.BootPiece(1050112, "/x")]
        text = boot_zone.render_manifest(pieces)
        self.assertTrue(text.startswith("#"))
        self.assertEqual(boot_zone.parse_manifest(text), pieces)
        for line in ("34816", "abc /x", "34816 relative", "1 /a /b"):
            with self.subTest(line=line), self.assertRaises(ValueError):
                boot_zone.parse_manifest(line)

    def test_root_stores_the_kernel_once(self):
        zone, kernel, fat_offset = self._boot_zone(1_500_001)
        root = self.work / "root"
        kernel_file = self.work / "kernel.bin"
        kernel_file.write_bytes(kernel)
        with mock.patch.multiple(build, EXT2_STAGING=root, KERNELBIN=kernel_file), mock.patch.object(build, "log"):
            build._write_boot_zone_for_install(zone, fat_offset)
        stored = {path: (root / path.lstrip("/")).read_bytes()
                  for path in (boot_zone.BOOT_ZONE_IN_ROOT, boot_zone.KERNEL_IN_ROOT, boot_zone.BOOT_PIECES_IN_ROOT)}
        self.assertEqual(sum(_kernel_copies(data, kernel) for data in stored.values()), 1)
        self.assertEqual(stored[boot_zone.KERNEL_IN_ROOT], kernel)
        pieces = boot_zone.parse_manifest(stored[boot_zone.BOOT_PIECES_IN_ROOT].decode())
        self.assertEqual(boot_zone.compose_boot_zone(stored[boot_zone.BOOT_ZONE_IN_ROOT], pieces,
                                                     {boot_zone.KERNEL_IN_ROOT: kernel}), zone)

    def test_ci_picks_the_free_disk_and_compares_the_boot_zone(self):
        listing = ("Uso: install N [confirmar]\nDiscos:\n  0     2100 MiB  QEMU HARDDISK  [raiz]\n"
                   "  1     2100 MiB  QEMU HARDDISK\n")
        self.assertEqual(install_check.pick_target_disk(listing), 1)
        self.assertIsNone(install_check.pick_target_disk("Discos:\n  (no hay discos ATA/SATA; anade uno a la VM)\n"))
        image = self.work / "portix.img"
        mbr = bytearray(512)
        mbr[510:512] = b"\x55\xAA"
        mbr[install_check.EXT2_PARTITION_ENTRY + 4] = 0x83
        struct.pack_into("<II", mbr, install_check.EXT2_PARTITION_ENTRY + 8, 8, 16)
        zone = bytes(mbr) + _random_bytes(7 * 512, "zone")
        ext2 = bytearray(16 * 512)
        ext2[install_check.EXT2_MAGIC_OFFSET:install_check.EXT2_MAGIC_OFFSET + 2] = b"\x53\xEF"
        image.write_bytes(zone + bytes(ext2))
        disk = self.work / "disk.img"
        disk.write_bytes(zone + bytes(ext2))
        self.assertIsNone(install_check.boot_zone_mismatch(disk, image))
        self.assertEqual(install_check.required_disk_bytes(image), 24 * 512 + install_check.DISK_MARGIN_MIB * MIB)
        disk.write_bytes(zone[:-1] + b"X" + bytes(ext2))
        self.assertIn("difiere", install_check.boot_zone_mismatch(disk, image))
        disk.write_bytes(zone + bytes(len(ext2)))
        self.assertIn("firma", install_check.boot_zone_mismatch(disk, image))

    def test_installer_reads_the_same_paths(self):
        source = INSTALLER_RS.read_text(encoding="utf-8")
        for constant, path in (("RUTA_ARRANQUE", boot_zone.BOOT_ZONE_IN_ROOT),
                               ("BOOT_PIECES_PATH", boot_zone.BOOT_PIECES_IN_ROOT)):
            with self.subTest(constant=constant):
                self.assertRegex(source, rf'const {constant}: &str = "{re.escape(path)}";')
        self.assertIn("fn write_boot_pieces", source)


if __name__ == "__main__":
    unittest.main()
