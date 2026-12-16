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


def _fichero(ruta: Path, tam: int, semilla: bytes) -> Path:
    bloque = hashlib.sha256(semilla).digest() * 2048          # 64 KiB que no se repiten en el tramo
    datos = (bloque * (tam // len(bloque) + 1))[:tam]
    ruta.write_bytes(datos)
    return ruta


class EspDeLaIso(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        try:
            build._pyfatfs_try_import() or (_ for _ in ()).throw(ImportError)
        except ImportError:
            raise unittest.SkipTest("sin pyfatfs (requirements-dev.txt)")
        cls.tmp = tempfile.TemporaryDirectory(prefix="portix-t235-")
        d = Path(cls.tmp.name)
        cls.efi = _fichero(d / "BOOTX64.EFI", 19968, b"efi")
        cls.kernel = _fichero(d / "kernel.bin", 3815865, b"kernel")
        cls.hello = _fichero(d / "hello.elf", 22600, b"hello")
        cls.raiz = _fichero(d / "rootfs.pxr", 52 * MIB + 12345, b"raiz")
        cls.stack = ExitStack()
        for nombre, valor in (("EFIBIN", cls.efi), ("KERNELBIN", cls.kernel), ("HELLO_ELF", cls.hello),
                              ("LOGS", d / "logs"), ("BUILD_LOG", d / "logs/build.log")):
            cls.stack.enter_context(mock.patch.object(build, nombre, valor))
        cls.stack.enter_context(mock.patch.object(build, "log", lambda *_a, **_k: None))
        cls.img = d / "esp.img"
        build._build_esp_fat32(cls.img, raiz_ram=cls.raiz)

    @classmethod
    def tearDownClass(cls):
        cls.stack.close()
        cls.tmp.cleanup()

    def test_margen_entre_1_y_2_mib(self):
        csize, _clusters, libres = build._fat32_geometria(self.img)
        libre = libres * csize
        self.assertGreaterEqual(libre, build.ESP_ISO_MARGEN)
        self.assertLessEqual(libre, build.ESP_ISO_MARGEN_MAX, f"la FAT de la ISO deja {libre} bytes libres")
        self.assertLessEqual(build.ESP_ISO_MARGEN_MAX, 2 * MIB, "el margen máximo de T-235 es 2 MiB")

    def test_mide_lo_que_sus_ficheros_mas_el_margen(self):
        ficheros = sum(p.stat().st_size for p in (self.efi, self.kernel, self.raiz)) + 4 * self.hello.stat().st_size
        tam = self.img.stat().st_size
        self.assertLess(tam - ficheros, 4 * MIB, f"{tam} bytes para {ficheros} de ficheros")
        antes = max(build.ESP_SIZE_MB, -(-(ficheros - 4 * self.hello.stat().st_size) // MIB) + 16) * MIB
        self.assertLessEqual(tam, antes - 12 * MIB, "no baja lo que pedía T-235 (unos 16 MB de ceros)")

    def test_los_ficheros_estan_y_son_los_mismos(self):
        _PyFat, PyFatFS = build._check_pyfatfs()
        fs = PyFatFS(str(self.img), encoding="utf-8")
        try:
            for ruta, origen in (("/EFI/BOOT/BOOTX64.EFI", self.efi), ("/PORTIX/KERNEL.BIN", self.kernel),
                                 ("/PORTIX/ROOTFS.PXR", self.raiz), ("/PORTIX/sh", self.hello)):
                with fs.openbin(ruta, "r") as f:
                    self.assertEqual(hashlib.sha256(f.read()).hexdigest(),
                                     hashlib.sha256(origen.read_bytes()).hexdigest(), ruta)
        finally:
            fs.close()
        # el cargador UEFI los lee como un tramo: _build_esp_fat32 ya lo comprobó; aquí otra vez
        build._comprobar_contiguo_fat32(self.img, b"PORTIX     ", b"ROOTFS  PXR")
        build._comprobar_contiguo_fat32(self.img, b"PORTIX     ", b"KERNEL  BIN")

    def test_la_esp_sin_raiz_no_cambia(self):
        img = Path(self.tmp.name) / "esp-disco.img"
        build._build_esp_fat32(img)
        self.assertEqual(img.stat().st_size, build.ESP_SIZE_MB * MIB)


if __name__ == "__main__":
    unittest.main()
