#!/usr/bin/env python3
"""Controles negativos del verificador de imagen T-029."""
import struct
import tempfile
import unittest
from pathlib import Path

if __package__:
    from .probe_image_t029 import state_inode, fingerprint_in_flow, locate_ext2
    from .image_paths import RUN
else:
    from probe_image_t029 import state_inode, fingerprint_in_flow, locate_ext2
    from image_paths import RUN


def mbr(kind=0x83, start=1, length=4):
    b = bytearray(512)
    b[510:512] = b"\x55\xaa"
    b[0x1BE + 32 + 4] = kind
    struct.pack_into("<II", b, 0x1BE + 32 + 8, start, length)
    return bytes(b)


class ProbeImage(unittest.TestCase):
    def test_partition_valid(self):
        self.assertEqual(locate_ext2(mbr(), 4096), (512, 2048))

    def test_mbr_without_signature_fails(self):
        with self.assertRaises(ValueError): locate_ext2(bytes(512), 4096)

    def test_type_wrong_fails(self):
        with self.assertRaises(ValueError): locate_ext2(mbr(kind=0x0c), 4096)

    def test_outside_of_disk_fails(self):
        with self.assertRaises(ValueError): locate_ext2(mbr(start=6, length=4), 4096)

    def test_inodo_regular(self):
        self.assertEqual(state_inode(0, "Inode: 51   Type: regular    Mode: 0755\n", "/bin/hello"), "regular")

    def test_absence_specific(self):
        self.assertEqual(state_inode(0, "/bin/doom: File not found by ext2_lookup\n", "/bin/doom"), "ausente")

    def test_error_generic_no_confuses_with_absence(self):
        self.assertEqual(state_inode(0, "Bad magic number while opening filesystem", "/bin/doom"), "error")
        self.assertEqual(state_inode(1, "/bin/doom: File not found by ext2_lookup", "/bin/doom"), "error")
        self.assertEqual(state_inode(0, "/bin/otro: File not found by ext2_lookup", "/bin/doom"), "error")

    def test_image_truncated_fails(self):
        RUN.mkdir(parents=True, exist_ok=True)
        with tempfile.TemporaryDirectory(dir=RUN) as d:
            f = Path(d) / "imagen.img"
            f.write_bytes(b"abc")
            with self.assertRaises(ValueError): fingerprint_in_flow(f, 0, 4)


if __name__ == "__main__": unittest.main(verbosity=2)
