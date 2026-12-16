"""Una sola copia de la raíz en la ISO (T-236).

La ISO dual lleva la raíz (PXRDISK1) solo dentro de `efi.img`, y stage2 la lee de ahí por su
posición en el CD. Aquí, con ISO de prueba hechas a mano y FAT de verdad (`build._build_esp_fat32`):

- `ROOTFS.PXR` empieza en un sector de CD de `efi.img` sea cual sea el tamaño del núcleo (con
  clusters de 512 B puede caer a mitad de sector; el build mete relleno delante);
- `iso_rootfs.point_stage2_to_efi_rootfs` escribe detrás de la marca de stage2 los sectores de CD
  que hay desde la imagen de arranque BIOS hasta la raíz, y en ese LBA está su cabecera;
- `iso_rootfs.rootfs_copies` cuenta una copia, y dos si la raíz va también detrás del núcleo como
  antes: esta es la prueba que falla con la ISO de antes de T-236;
- la cadena `PXRDISK1` dentro del núcleo (a mitad de sector) no cuenta como copia;
- el build parchea stage2 antes de la Boot Information Table y comprueba la copia única después.

La ISO de verdad la comprueba también `scripts/ci_arranque.py` antes de arrancarla.
"""
from __future__ import annotations

import hashlib
import io
import struct
import sys
import tempfile
import unittest
from contextlib import ExitStack
from pathlib import Path
from unittest import mock

sys.path.insert(0, str(Path(__file__).resolve().parent))
import build  # noqa: E402
import iso_rootfs  # noqa: E402

SECTOR = iso_rootfs.CD_SECTOR
MIB = 1 << 20
BIOS_LBA = 34
CATALOG_LBA = 33


def _pseudo_random(size: int, seed: bytes) -> bytes:
    block = hashlib.sha256(seed).digest() * 2048
    return (block * (size // len(block) + 1))[:size]


def _rootfs_blob(size: int) -> bytes:
    header = bytearray(iso_rootfs.ROOTFS_HEADER_SIZE)
    header[:8] = iso_rootfs.ROOTFS_MAGIC
    struct.pack_into("<Q", header, 32, size)
    return bytes(header) + _pseudo_random(size - len(header), b"rootfs")


def _boot_image(kernel_with_magic: bool = True) -> bytes:
    boot_sector = b"\xEB\x3C" + b"\0" * 510
    stage2 = bytearray(iso_rootfs.STAGE2_SIZE)
    stage2[1000:1000 + 8] = iso_rootfs.STAGE2_ROOTFS_MARKER
    kernel = bytearray(_pseudo_random(5 * SECTOR, b"kernel"))
    if kernel_with_magic:
        kernel[777:777 + 8] = iso_rootfs.ROOTFS_MAGIC      # como el driver del ramdisk del núcleo
    return boot_sector + bytes(stage2) + bytes(kernel)


def _iso(boot_image: bytes, efi_image: bytes, efi_lba: int) -> bytes:
    """ISO mínima: descriptor El Torito, catálogo con entrada BIOS y sección EFI."""
    end = efi_lba * SECTOR + len(efi_image)
    data = bytearray(-(-end // SECTOR) * SECTOR)
    descriptor = 17 * SECTOR
    data[descriptor:descriptor + 6] = b"\x00CD001"
    data[descriptor + 7:descriptor + 30] = b"EL TORITO SPECIFICATION"
    struct.pack_into("<I", data, descriptor + 0x47, CATALOG_LBA)
    catalog = CATALOG_LBA * SECTOR
    data[catalog] = 1
    data[catalog + 30:catalog + 32] = b"\x55\xAA"
    data[catalog + 32] = 0x88
    struct.pack_into("<I", data, catalog + 40, BIOS_LBA)
    data[catalog + 64] = 0x91
    data[catalog + 65] = 0xEF
    struct.pack_into("<H", data, catalog + 66, 1)
    data[catalog + 96] = 0x88
    struct.pack_into("<I", data, catalog + 104, efi_lba)
    data[BIOS_LBA * SECTOR:BIOS_LBA * SECTOR + len(boot_image)] = boot_image
    data[efi_lba * SECTOR:end] = efi_image
    return bytes(data)


class SingleRootfsCopyTest(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.tmp = tempfile.TemporaryDirectory(prefix="portix-t236-")
        cls.dir = Path(cls.tmp.name)
        cls.rootfs = cls.dir / "rootfs.pxr"
        cls.rootfs.write_bytes(_rootfs_blob(34 * MIB + 4096))   # por encima del mínimo de FAT32 con el margen de T-235
        cls.efi = cls.dir / "BOOTX64.EFI"
        cls.efi.write_bytes(_pseudo_random(19968, b"efi"))
        cls.hello = cls.dir / "hello.elf"
        cls.hello.write_bytes(_pseudo_random(22600, b"hello"))
        cls.stack = ExitStack()
        for name, value in (("EFIBIN", cls.efi), ("HELLO_ELF", cls.hello), ("LOGS", cls.dir / "logs"),
                            ("BUILD_LOG", cls.dir / "logs/build.log")):
            cls.stack.enter_context(mock.patch.object(build, name, value))
        cls.stack.enter_context(mock.patch.object(build, "log", lambda *_a, **_k: None))
        cls.esp_by_kernel_size = {}
        # Cuatro núcleos que dejan ROOTFS.PXR en cada posición posible dentro del sector de CD.
        for extra_clusters in range(4):
            kernel = cls.dir / f"kernel{extra_clusters}.bin"
            kernel.write_bytes(_pseudo_random(3815865 + 512 * extra_clusters, b"kernel"))
            esp = cls.dir / f"esp{extra_clusters}.img"
            with mock.patch.object(build, "KERNELBIN", kernel):
                build._build_esp_fat32(esp, raiz_ram=cls.rootfs)
            cls.esp_by_kernel_size[extra_clusters] = esp

    @classmethod
    def tearDownClass(cls):
        cls.stack.close()
        cls.tmp.cleanup()

    def test_rootfs_starts_on_a_cd_sector_whatever_the_kernel_size(self):
        for extra_clusters, esp in self.esp_by_kernel_size.items():
            with open(esp, "rb") as f:
                extent = iso_rootfs.fat32_file_extent(f, 0, iso_rootfs.FAT_ROOTFS_DIR, iso_rootfs.FAT_ROOTFS_NAME)
                self.assertTrue(extent.contiguous)
                self.assertEqual(extent.offset % SECTOR, 0, f"núcleo con {extra_clusters} clusters más")
                f.seek(extent.offset)
                self.assertEqual(f.read(extent.size), self.rootfs.read_bytes())

    def _patched_iso(self, esp: Path) -> tuple[Path, iso_rootfs.RootfsPlacement, int]:
        boot = _boot_image()
        iso_path = self.dir / f"{esp.stem}.iso"
        efi_lba = BIOS_LBA + len(boot) // SECTOR + 10
        iso_path.write_bytes(_iso(boot, esp.read_bytes(), efi_lba))
        header = self.rootfs.read_bytes()[:iso_rootfs.ROOTFS_HEADER_SIZE]
        return iso_path, iso_rootfs.point_stage2_to_efi_rootfs(iso_path, len(boot), header), len(boot)

    def test_stage2_gets_the_sectors_up_to_the_rootfs_inside_efi_img(self):
        for esp in self.esp_by_kernel_size.values():
            iso_path, placement, _boot_len = self._patched_iso(esp)
            data = iso_path.read_bytes()
            field = BIOS_LBA * SECTOR + iso_rootfs.STAGE2_OFFSET_IN_BOOT_IMAGE + 1000 + 8
            relative = struct.unpack_from("<I", data, field)[0]
            self.assertEqual(relative, placement.relative_sectors)
            rootfs_lba = BIOS_LBA + relative
            self.assertEqual(rootfs_lba, placement.rootfs_lba)
            self.assertEqual(data[rootfs_lba * SECTOR:rootfs_lba * SECTOR + 8], iso_rootfs.ROOTFS_MAGIC)
            with open(iso_path, "rb") as f:
                self.assertEqual(iso_rootfs.rootfs_copies(f), [rootfs_lba])
            iso_path.unlink()          # /tmp suele ser memoria: una ISO de prueba cada vez

    def test_a_second_copy_behind_the_kernel_is_detected(self):
        # La ISO de antes de T-236: la raíz también detrás del núcleo, en la imagen de arranque.
        esp = self.esp_by_kernel_size[0]
        kernel_end = _boot_image()
        aligned = kernel_end + b"\0" * (-len(kernel_end) % SECTOR)   # como `_make_boot_cd_img`
        boot = aligned + self.rootfs.read_bytes()
        data = _iso(boot, esp.read_bytes(), BIOS_LBA + len(boot) // SECTOR + 10)
        self.assertEqual(len(iso_rootfs.rootfs_copies(io.BytesIO(data))), 2)

    def test_kernel_string_is_not_a_copy(self):
        self.assertEqual(iso_rootfs.rootfs_copies(io.BytesIO(b"\0" * SECTOR * 4 + _boot_image())), [])
        sector = bytearray(SECTOR)
        sector[:8] = iso_rootfs.ROOTFS_MAGIC              # marca al principio pero sin tamaño válido
        self.assertEqual(iso_rootfs.rootfs_copies(io.BytesIO(bytes(sector))), [])

    def test_stage2_without_marker_stops_the_build(self):
        boot = b"\0" * (512 + iso_rootfs.STAGE2_SIZE)
        with self.assertRaises(RuntimeError):
            iso_rootfs.find_stage2_marker(boot)

    def test_build_patches_stage2_before_the_boot_information_table(self):
        calls = []
        work = self.dir / "trabajo"
        work.mkdir(exist_ok=True)
        iso_path = self.dir / "orden.iso"

        def fake_xorriso(cmd):
            iso_path.write_bytes(b"ISO")
            return True

        with mock.patch.multiple(build, IMAGENES_TRABAJO=work, EFIBIN=self.efi, ISO_IMG=iso_path,
                                 ROOTFS_PXR=self.rootfs), \
             mock.patch.object(build, "_xorriso_path", return_value="xorriso-falso"), \
             mock.patch.object(build, "_make_boot_cd_img", return_value=(b"BOOT", 1)) as boot_img, \
             mock.patch.object(build, "_build_esp_fat32", side_effect=lambda p, raiz_ram=None: p.write_bytes(b"ESP")), \
             mock.patch.object(build, "run_safe", side_effect=fake_xorriso), \
             mock.patch.object(build, "_point_stage2_to_efi_rootfs", side_effect=lambda *a: calls.append("stage2")), \
             mock.patch.object(build, "_parchear_bit", side_effect=lambda *a: calls.append("bit")), \
             mock.patch.object(build, "_check_single_rootfs_copy", side_effect=lambda *a: calls.append("una copia")):
            self.assertTrue(build._try_xorriso_dual())
        boot_img.assert_called_once_with(include_rootfs=False)
        self.assertEqual(calls, ["stage2", "bit", "una copia"])


if __name__ == "__main__":
    unittest.main()
