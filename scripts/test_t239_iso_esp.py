#!/usr/bin/env python3
"""[T-239] La FAT de UEFI de la ISO es FAT16, con la región de datos en un sector de CD.

Con la raíz comprimida (~12 MB) la ESP de la ISO ya no llega a lo que exige FAT32 (65 525
clusters, 32,5 MiB como poco): o la mitad de la imagen eran ceros o el margen de T-235 paraba el
build. Construye la ESP con `build._build_esp_fat32` sobre ficheros del tamaño de los reales y
comprueba, leyendo la imagen:

- que es FAT16 según el número de clusters (como la lee el firmware y el cargador UEFI);
- que la región de datos y ROOTFS.PXR empiezan en un sector de CD (el arranque BIOS la lee así);
- que KERNEL.BIN y ROOTFS.PXR son contiguos y están enteros, y el margen de T-235 se cumple;
- que `iso_rootfs.fat_file_extent` sigue leyendo la FAT32 de `portix.img` (`/kernel.bin` de T-238).
"""
from __future__ import annotations

import hashlib
import sys
import tempfile
import unittest
from contextlib import ExitStack
from pathlib import Path
from unittest import mock

sys.path.insert(0, str(Path(__file__).resolve().parent))
import build  # noqa: E402
import iso_rootfs  # noqa: E402

MIB = 1 << 20


def _sample_file(path: Path, size: int, seed: bytes) -> Path:
    block = hashlib.sha256(seed).digest() * 2048
    path.write_bytes((block * (size // len(block) + 1))[:size])
    return path


class Fat16IsoEspTest(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        if not build._pyfatfs_try_import():
            raise unittest.SkipTest("sin pyfatfs (requirements-dev.txt)")
        cls.tmp = tempfile.TemporaryDirectory(prefix="portix-t239-")
        folder = Path(cls.tmp.name)
        cls.efi = _sample_file(folder / "BOOTX64.EFI", 21504, b"efi")
        cls.kernel = _sample_file(folder / "kernel.bin", 3815865, b"kernel")
        cls.hello = _sample_file(folder / "hello.elf", 22600, b"hello")
        cls.stack = ExitStack()
        for name, value in (("EFIBIN", cls.efi), ("KERNELBIN", cls.kernel), ("HELLO_ELF", cls.hello),
                            ("LOGS", folder / "logs"), ("BUILD_LOG", folder / "logs/build.log")):
            cls.stack.enter_context(mock.patch.object(build, name, value))
        cls.stack.enter_context(mock.patch.object(build, "log", lambda *_a, **_k: None))
        cls.images = {}
        # 12 MB: la raíz comprimida de hoy (ESP < 16 MB, clusters de 1 KiB); 40 MB: clusters de 2 KiB.
        for rootfs_size in (12_312_576, 40 * MIB + 4096):
            rootfs = _sample_file(folder / f"rootfs-{rootfs_size}.pxr", rootfs_size, b"raiz")
            image = folder / f"esp-{rootfs_size}.img"
            build._build_esp_fat32(image, raiz_ram=rootfs)
            cls.images[rootfs_size] = (image, rootfs)

    @classmethod
    def tearDownClass(cls):
        cls.stack.close()
        cls.tmp.cleanup()

    def _geometry(self, image: Path) -> iso_rootfs.FatGeometry:
        with open(image, "rb") as f:
            return iso_rootfs.read_fat_geometry(f.read(512))

    def test_iso_esp_is_fat16_by_cluster_count(self):
        for image, _rootfs in self.images.values():
            geometry = self._geometry(image)
            self.assertEqual(geometry.bits, 16, image.name)
            self.assertGreaterEqual(geometry.cluster_count, iso_rootfs.FAT16_MIN_CLUSTERS)
            self.assertLess(geometry.cluster_count, iso_rootfs.FAT32_MIN_CLUSTERS)

    def test_data_region_and_rootfs_start_on_a_cd_sector(self):
        for image, _rootfs in self.images.values():
            self.assertEqual(self._geometry(image).data_offset % iso_rootfs.CD_SECTOR, 0, image.name)
            with open(image, "rb") as f:
                extent = iso_rootfs.fat_file_extent(f, 0, iso_rootfs.FAT_ROOTFS_DIR, iso_rootfs.FAT_ROOTFS_NAME)
            self.assertEqual(extent.offset % iso_rootfs.CD_SECTOR, 0, image.name)

    def test_files_are_whole_and_contiguous(self):
        for image, rootfs in self.images.values():
            with open(image, "rb") as f:
                for name, source in ((b"ROOTFS  PXR", rootfs), (b"KERNEL  BIN", self.kernel)):
                    extent = iso_rootfs.fat_file_extent(f, 0, b"PORTIX     ", name)
                    self.assertTrue(extent.contiguous, name)
                    self.assertEqual(extent.size, source.stat().st_size)
                    f.seek(extent.offset)
                    self.assertEqual(hashlib.sha256(f.read(extent.size)).digest(),
                                     hashlib.sha256(source.read_bytes()).digest(), name)

    def test_t235_margin_still_holds(self):
        for image, _rootfs in self.images.values():
            cluster_size, _clusters, free = build._fat_usage(image)
            self.assertGreaterEqual(free * cluster_size, build.ESP_ISO_MARGEN, image.name)
            self.assertLessEqual(free * cluster_size, build.ESP_ISO_MARGEN_MAX, image.name)

    def test_disk_esp_stays_fat32(self):
        image = Path(self.tmp.name) / "esp-disk.img"
        build._build_esp_fat32(image)
        self.assertEqual(self._geometry(image).bits, 32)
        with open(image, "rb") as f:
            self.assertTrue(iso_rootfs.fat_file_extent(f, 0, b"PORTIX     ", b"KERNEL  BIN").contiguous)


if __name__ == "__main__":
    unittest.main()
