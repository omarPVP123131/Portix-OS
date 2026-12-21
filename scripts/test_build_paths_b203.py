#!/usr/bin/env python3
"""Pruebas de rutas y limpieza del constructor; sin QEMU ni imágenes reales."""

import struct
import io
import os
import tempfile
import unittest
from pathlib import Path
from unittest import mock

if __package__:
    from . import build, image_paths
else:
    import build, image_paths


class PathsBuild(unittest.TestCase):
    def setUp(self):
        image_paths.RUN.mkdir(parents=True, exist_ok=True)
        self.tmp = tempfile.TemporaryDirectory(prefix="test-build-", dir=image_paths.RUN)
        self.addCleanup(self.tmp.cleanup)
        self.base = Path(self.tmp.name)

    def test_image_base_and_distribution_are_different_and_are_in_dist(self):
        paths = (build.DISK_IMG, build.RAW_COPY, build.PERSISTENT_DISK,
                 build.DATA_PART_IMG, build.BOOT_PART_IMG, build.EXT2_PART_IMG,
                 build.ISO_IMG, build.VDI_IMG, build.VMDK_IMG, build.KERNEL_ELF)
        self.assertNotEqual(build.DISK_IMG, build.RAW_COPY)
        for path in paths:
            with self.subTest(path=path):
                self.assertTrue(image_paths.inside_dist(path))

    def test_create_raw_copy_base_to_distribution_without_samefile(self):
        w = self.base / "trabajo"
        w.mkdir()
        def create(name, data):
            p = w / name
            p.write_bytes(data)
            return p
        boot = create("boot.bin", b"boot")
        stage = create("stage2.bin", b"stage2")
        kernel = create("kernel.bin", b"kernel")
        boot_part = create("boot-part.img", b"particion")
        base = w / "base.img"
        dist = self.base / "distribucion.img"
        ext2 = w / "ext2.img"
        root = w / "raiz"
        values = dict(DISK_IMG=base, RAW_COPY=dist, BOOTBIN=boot, STAGE2BIN=stage,
                       KERNELBIN=kernel, BOOT_PART_IMG=boot_part,
                       DATA_PART_MB=0, DISK_MIN_MB=1, EXT2_PART_MB=1,
                       EXT2_PART_IMG=ext2, EXT2_STAGING=root)
        zones = []                                   # [T-238] la escribe boot_zone (test_t238)
        def create_ext2():
            # El área de arranque ya está en la raíz cuando se crea la ext2.
            self.assertEqual(len(zones), 1)
            ext2.write_bytes(b"E" * 1048576)
            return 2048
        with mock.patch.multiple(build, **values), mock.patch.object(build, "step"), \
             mock.patch.object(build, "log"), mock.patch.object(build, "_build_data_part"), \
             mock.patch.object(build, "_build_boot_part", return_value=1), \
             mock.patch.object(build, "_build_ext2_part", side_effect=create_ext2), \
             mock.patch.object(build, "_inject_pt"), \
             mock.patch.object(build, "_write_boot_zone_for_install", side_effect=lambda z, _o: zones.append(z)):
            build.create_raw(1)
        boot_area = zones[0]
        self.assertEqual(boot_area[:4], b"boot")
        self.assertEqual(base.read_bytes()[:len(boot_area)], boot_area)
        self.assertTrue(base.exists())
        self.assertTrue(dist.exists())
        self.assertFalse(os.path.samefile(base, dist))
        self.assertEqual(base.read_bytes(), dist.read_bytes())

    def test_clean_keeps_disk_large_in_its_place_without_read_it_in_ram(self):
        b = self.base / "build"
        d = b / "dist"
        d.mkdir(parents=True)
        disk = d / "persistente.img"
        with disk.open("wb") as f:
            f.write(b"INICIO")
            f.truncate(8 * 1024 ** 3)  # disperso: no reserva 8 GiB físicos
            f.seek(8 * 1024 ** 3 - 3)
            f.write(b"FIN")
        inode = disk.stat().st_ino
        (d / "otro.img").write_bytes(b"borrar")
        (b / "intermedio.bin").write_bytes(b"borrar")
        values = dict(BUILD=b, DIST=d, PERSISTENT_DISK=disk)
        with mock.patch.multiple(build, **values), mock.patch.object(build, "step"), \
             mock.patch.object(build, "log"), mock.patch.object(build, "arg_val", return_value="8192"), \
             mock.patch.object(Path, "read_bytes", side_effect=AssertionError("no leer imágenes enteras")):
            build.clean()
        self.assertEqual(disk.stat().st_ino, inode)
        self.assertEqual(disk.stat().st_size, 8 * 1024 ** 3)
        with disk.open("rb") as f:
            self.assertEqual(f.read(6), b"INICIO")
            f.seek(-3, os.SEEK_END)
            self.assertEqual(f.read(), b"FIN")
        self.assertFalse((d / "otro.img").exists())
        self.assertFalse((b / "intermedio.bin").exists())

    def test_clean_rejects_dist_as_link(self):
        b = self.base / "build"
        b.mkdir()
        d = b / "dist"
        d.symlink_to("/tmp", target_is_directory=True)
        with mock.patch.multiple(build, BUILD=b, DIST=d, PERSISTENT_DISK=d / "p.img"), \
             mock.patch.object(build, "step"), mock.patch.object(build, "log"):
            with self.assertRaisesRegex(RuntimeError, "enlaces simbólicos"):
                build.clean()
        self.assertTrue(d.is_symlink())

    def test_iso_temp_dual_in_dist_and_cleanup(self):
        w = self.base / "trabajo"
        w.mkdir()
        efi = w / "BOOTX64.EFI"
        efi.write_bytes(b"EFI")
        iso = self.base / "dual.iso"
        def esp(path, root_ram=None):
            self.assertTrue(image_paths.inside_dist(path))
            path.write_bytes(b"ESP")
        def run(cmd):
            tree = Path(cmd[-1])
            self.assertTrue(image_paths.inside_dist(tree))
            self.assertEqual((tree / "boot" / "boot_cd.img").read_bytes(), b"BOOT")
            self.assertEqual((tree / "efi.img").read_bytes(), b"ESP")
            iso.write_bytes(b"ISO")
            return True
        # [T-236] sin raíz empaquetada: la ISO sin ROOTFS.PXR no parchea stage2 (eso lo prueba test_t236)
        with mock.patch.multiple(build, IMAGES_JOB=w, EFIBIN=efi, ISO_IMG=iso, ROOTFS_PXR=w / "sin-raiz.pxr"), \
             mock.patch.object(build, "_xorriso_path", return_value="xorriso-falso"), \
             mock.patch.object(build, "_make_boot_cd_img", return_value=(b"BOOT", 1)), \
             mock.patch.object(build, "_build_esp_fat32", side_effect=esp), \
             mock.patch.object(build, "run_safe", side_effect=run), mock.patch.object(build, "log"), \
             mock.patch.object(build, "_parchear_bit") as bit:
            self.assertTrue(build._try_xorriso_dual())
        bit.assert_called_once_with(iso, 4)
        self.assertEqual(iso.read_bytes(), b"ISO")
        self.assertFalse((w / "_isotree_dual").exists())
        self.assertFalse((w / "portix-iso-dual-esp.img").exists())

    def test_patch_bit_writes_el_torito_table(self):
        # ISO mínima: descriptor El Torito (sector 17) -> catálogo (sector 20)
        # -> boot image de 3 sectores en el LBA 21.
        iso = self.base / "bit.iso"
        data = bytearray(2048 * 24)
        brvd = 17 * 2048
        data[brvd:brvd + 6] = b"\x00CD001"
        data[brvd + 7:brvd + 30] = b"EL TORITO SPECIFICATION"
        struct.pack_into("<I", data, brvd + 0x47, 20)
        cat = 20 * 2048
        data[cat] = 1
        data[cat + 30:cat + 32] = b"\x55\xAA"
        data[cat + 32] = 0x88
        struct.pack_into("<I", data, cat + 40, 21)
        long = 3 * 2048
        image = bytes((i * 7) & 0xFF for i in range(long))
        data[21 * 2048:21 * 2048 + long] = image
        iso.write_bytes(bytes(data))
        with mock.patch.object(build, "log"):
            build._parchear_bit(iso, long)
        table = struct.unpack_from("<IIII", iso.read_bytes(), 21 * 2048 + 8)
        total = sum(struct.unpack_from(f"<{(long - 64) // 4}I", image, 64)) & 0xFFFFFFFF
        self.assertEqual(table, (16, 21, long, total))
        # sin El Torito no se inventa nada
        other = self.base / "sin.iso"
        other.write_bytes(bytes(2048 * 24))
        with self.assertRaises(RuntimeError):
            build._parchear_bit(other, long)

    def test_disk_silicon_no_overwrites_file_unknown(self):
        path = self.base / "periferico.img"
        path.write_bytes(b"DATOS DE OTRO")
        with self.assertRaises(FileExistsError):
            image_paths.create_disk_pattern(path, 1, b"FIRMA")
        self.assertEqual(path.read_bytes(), b"DATOS DE OTRO")

    def test_disk_silicon_valid_reuses_and_keeps_pattern(self):
        path = self.base / "periferico.img"
        self.assertTrue(image_paths.create_disk_pattern(path, 1, b"FIRMA"))
        self.assertFalse(image_paths.create_disk_pattern(path, 1, b"FIRMA"))
        self.assertEqual(path.stat().st_size, 1024 * 1024)
        with path.open("rb") as f:
            self.assertEqual(f.read(5), b"FIRMA")


if __name__ == "__main__":
    unittest.main(verbosity=2)
