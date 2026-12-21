#!/usr/bin/env python3
import errno
import hashlib
import struct
import tempfile
import unittest
from pathlib import Path
from unittest.mock import patch

from scripts import create_t032_test_image as s


class ImageT032(unittest.TestCase):
    def test_mbr_keeps_code_and_has_three_partitions_no_overlapping(self):
        boot = bytearray((i * 13) & 255 for i in range(512))
        boot[510:] = b"\x55\xaa"
        mbr = s.create_mbr(boot)
        self.assertEqual(mbr[:446], boot[:446])
        self.assertEqual(mbr[510:], boot[510:])
        parts = []
        for i in range(4):
            p = mbr[446 + 16*i:462 + 16*i]
            parts.append((p[4], *struct.unpack_from("<II", p, 8)))
        self.assertEqual(parts, [(0x83, 1, s.P2_LBA - 1),
                                  (0x0C, s.P2_LBA, s.P2_SECTORS),
                                  (0x83, s.P3_LBA, s.P3_SECTORS), (0, 0, 0)])
        self.assertEqual(parts[0][1] + parts[0][2], parts[1][1])
        self.assertEqual(parts[1][1] + parts[1][2], parts[2][1])
        self.assertGreater(s.P2_LBA, s.KERNEL_LBA + 6636)

    def test_mbr_geometry_large_no_reproduce_content_historical(self):
        boot = bytes(510) + b"\x55\xaa"
        mbr = s.create_mbr(boot, 2048 * 2048)
        self.assertEqual(struct.unpack_from("<II", mbr, 446 + 2*16 + 8), (s.P3_LBA, 2048 * 2048))
        self.assertEqual((s.P3_LBA + 2048 * 2048) // 2048, 2085)
        with self.assertRaises(ValueError): s.create_mbr(boot, 1)

    def test_dump_preserves_gaps_and_values_in_destination_new(self):
        with tempfile.TemporaryDirectory() as d:
            origin = Path(d) / "origen"; destination = Path(d) / "destino"
            with origin.open("wb") as f:
                f.truncate(256 * 1024)
                f.seek(4097); f.write(b"trozo1")
                f.seek(250_000); f.write(b"trozo2")
            with destination.open("wb") as f: f.truncate(300 * 1024)
            s.dump(destination, origin, 8)
            self.assertEqual(s.sha256_region(destination, 8*512, origin.stat().st_size), s.sha256(origin))
            self.assertEqual(destination.read_bytes()[:8*512], bytes(8*512))
            with self.assertRaises(ValueError): s.sha256_region(destination, 300*1024-1, 2)

    def test_dump_works_if_seek_hole_no_this_available(self):
        with tempfile.TemporaryDirectory() as d:
            origin = Path(d) / "origen"; destination = Path(d) / "destino"
            origin.write_bytes(b"a" + bytes(4096) + b"z")
            destination.write_bytes(bytes(8192))
            with patch.object(s.os, "lseek", side_effect=OSError(errno.EINVAL, "no soportado")):
                s.dump(destination, origin, 1)
            self.assertEqual(s.sha256_region(destination, 512, origin.stat().st_size), s.sha256(origin))

    def test_mbr_rejects_length_and_signature(self):
        for b in (b"", bytes(512), bytes(511) + b"\xaa", bytes(510) + b"\x55\xaa\x00"):
            with self.assertRaises(ValueError):
                s.create_mbr(b)

    def test_integrity_rejects_sha_and_changes(self):
        with tempfile.TemporaryDirectory() as d:
            p = Path(d) / "f"
            p.write_bytes(b"contenido")
            sha = hashlib.sha256(b"contenido").hexdigest()
            self.assertEqual(s.check_file(p, sha), sha)
            for wrong in ("no-es-sha", "0" * 64):
                with self.assertRaises(ValueError): s.check_file(p, wrong)
            p.write_bytes(b"alterado")
            with self.assertRaises(ValueError): s.check_file(p, sha)

    def test_destination_existing_or_external_no_touches(self):
        with tempfile.TemporaryDirectory() as d:
            p = Path(d) / "intocable"
            p.write_bytes(b"conservar")
            with patch.object(s, "inside_dist", return_value=True):
                with self.assertRaises(ValueError):
                    s.create(".", ".", "", ".", "", p)
            self.assertEqual(p.read_bytes(), b"conservar")
            with patch.object(s, "inside_dist", return_value=False):
                with self.assertRaises(ValueError):
                    s.create(".", ".", "", ".", "", Path(d) / "externo")
            self.assertFalse((Path(d) / "externo").exists())


if __name__ == "__main__":
    unittest.main(verbosity=2)
