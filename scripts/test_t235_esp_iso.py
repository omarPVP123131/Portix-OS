"""La FAT de UEFI de la ISO (`efi.img`) lleva sus ficheros más un margen fijo (T-235).

Construye la ESP de la ISO con `build._build_esp_fat32` sobre ficheros de prueba del tamaño de
los reales (núcleo de 3,8 MB, raíz de 52 MB) y comprueba, leyendo la FAT:

- que queda entre 1 MiB y 2 MiB libre (antes eran unos 16 MB: ficheros + 16 MB, 64 MB como poco);
- que los ficheros están y son los mismos, con KERNEL.BIN y ROOTFS.PXR contiguos;
- que la ESP sin raíz (la de `portix.img`) no cambia: ESP_SIZE_MB.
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

MIB = 1 << 20


def _file(path: Path, tam: int, seed: bytes) -> Path:
    block = hashlib.sha256(seed).digest() * 2048          # 64 KiB que no se repiten en el tramo
    data = (block * (tam // len(block) + 1))[:tam]
    path.write_bytes(data)
    return path


class EspOfIso(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        try:
            build._pyfatfs_try_import() or (_ for _ in ()).throw(ImportError)
        except ImportError:
            raise unittest.SkipTest("sin pyfatfs (requirements-dev.txt)")
        cls.tmp = tempfile.TemporaryDirectory(prefix="portix-t235-")
        d = Path(cls.tmp.name)
        cls.efi = _file(d / "BOOTX64.EFI", 19968, b"efi")
        cls.kernel = _file(d / "kernel.bin", 3815865, b"kernel")
        cls.hello = _file(d / "hello.elf", 22600, b"hello")
        cls.root = _file(d / "rootfs.pxr", 52 * MIB + 12345, b"raiz")
        cls.stack = ExitStack()
        for name, value in (("EFIBIN", cls.efi), ("KERNELBIN", cls.kernel), ("HELLO_ELF", cls.hello),
                              ("LOGS", d / "logs"), ("BUILD_LOG", d / "logs/build.log")):
            cls.stack.enter_context(mock.patch.object(build, name, value))
        cls.stack.enter_context(mock.patch.object(build, "log", lambda *_a, **_k: None))
        cls.img = d / "esp.img"
        build._build_esp_fat32(cls.img, root_ram=cls.root)

    @classmethod
    def tearDownClass(cls):
        cls.stack.close()
        cls.tmp.cleanup()

    def test_margin_between_1_and_2_mib(self):
        csize, _clusters, free_clusters = build._fat_usage(self.img)
        free = free_clusters * csize
        self.assertGreaterEqual(free, build.ESP_ISO_MARGIN)
        self.assertLessEqual(free, build.ESP_ISO_MARGIN_MAX, f"la FAT de la ISO deja {free} bytes libres")
        self.assertLessEqual(build.ESP_ISO_MARGIN_MAX, 2 * MIB, "el margen máximo de T-235 es 2 MiB")

    def test_measures_that_its_files_more_margin(self):
        files = sum(p.stat().st_size for p in (self.efi, self.kernel, self.root)) + 4 * self.hello.stat().st_size
        tam = self.img.stat().st_size
        self.assertLess(tam - files, 4 * MIB, f"{tam} bytes para {files} de ficheros")
        before = max(build.ESP_SIZE_MB, -(-(files - 4 * self.hello.stat().st_size) // MIB) + 16) * MIB
        self.assertLessEqual(tam, before - 12 * MIB, "no baja lo que pedía T-235 (unos 16 MB de ceros)")

    def test_files_are_and_are_same(self):
        _PyFat, PyFatFS = build._check_pyfatfs()
        fs = PyFatFS(str(self.img), encoding="utf-8")
        try:
            for path, origin in (("/EFI/BOOT/BOOTX64.EFI", self.efi), ("/PORTIX/KERNEL.BIN", self.kernel),
                                 ("/PORTIX/ROOTFS.PXR", self.root), ("/PORTIX/sh", self.hello)):
                with fs.openbin(path, "r") as f:
                    self.assertEqual(hashlib.sha256(f.read()).hexdigest(),
                                     hashlib.sha256(origin.read_bytes()).hexdigest(), path)
        finally:
            fs.close()
        # el cargador UEFI los lee como un tramo: _build_esp_fat32 ya lo comprobó; aquí otra vez
        build._check_contiguous_in_fat(self.img, b"PORTIX     ", b"ROOTFS  PXR")
        build._check_contiguous_in_fat(self.img, b"PORTIX     ", b"KERNEL  BIN")

    def test_esp_without_root_no_changes(self):
        img = Path(self.tmp.name) / "esp-disco.img"
        build._build_esp_fat32(img)
        self.assertEqual(img.stat().st_size, build.ESP_SIZE_MB * MIB)


if __name__ == "__main__":
    unittest.main()
