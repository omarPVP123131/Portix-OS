#!/usr/bin/env python3
"""[T-105, lote 5] El disco GPT de prueba del runner (namespace NVMe 3) es una
GPT válida: MBR protectora, cabeceras primaria y de respaldo con sus CRC32 y las
entradas 1 y 5 donde las busca la TEST 3031 de test_posix."""
import struct
import sys
import unittest
import uuid
import zlib
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import rutas_imagenes as images  # noqa: E402

SECTOR = 512


def parse_header(image, lba):
    raw = bytearray(image[lba * SECTOR:lba * SECTOR + 92])
    fields = struct.unpack("<8sIIIIQQQQ16sQIII", raw)
    stored_crc = fields[3]
    raw[16:20] = b"\0\0\0\0"
    return fields, stored_crc == zlib.crc32(raw)


class GptTestDiskTest(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.image = images.build_t105_gpt_image()
        cls.sectors = len(cls.image) // SECTOR

    def test_protective_mbr_covers_the_whole_disk(self):
        entry = self.image[0x1BE:0x1CE]
        self.assertEqual(entry[4], 0xEE)
        self.assertEqual(struct.unpack_from("<II", entry, 8), (1, self.sectors - 1))
        self.assertEqual(self.image[510:512], b"\x55\xaa")
        for other in range(1, 4):
            self.assertEqual(self.image[0x1BE + 16 * other:0x1CE + 16 * other], bytes(16))

    def test_primary_and_backup_headers_have_valid_crcs(self):
        primary, primary_ok = parse_header(self.image, 1)
        backup, backup_ok = parse_header(self.image, self.sectors - 1)
        self.assertTrue(primary_ok and backup_ok)
        self.assertEqual(primary[0], b"EFI PART")
        self.assertEqual((primary[5], primary[6], primary[10]), (1, self.sectors - 1, 2))
        self.assertEqual((backup[5], backup[6]), (self.sectors - 1, 1))
        for header in (primary, backup):
            lba, count, size, crc = header[10], header[11], header[12], header[13]
            entries = self.image[lba * SECTOR:lba * SECTOR + count * size]
            self.assertEqual(zlib.crc32(entries), crc)

    def test_only_entries_one_and_five_are_used(self):
        used = {}
        for i in range(images.T105_GPT_ENTRY_COUNT):
            o = 2 * SECTOR + i * images.T105_GPT_ENTRY_SIZE
            entry = self.image[o:o + images.T105_GPT_ENTRY_SIZE]
            if entry[:16] != bytes(16):
                self.assertEqual(entry[:16], uuid.UUID(images.LINUX_FILESYSTEM_GUID).bytes_le)
                used[i + 1] = struct.unpack_from("<QQ", entry, 32)
        self.assertEqual(used, {1: (2048, 4095), 5: (4096, 4223)})

    def test_signatures_mark_the_first_and_last_sector_of_each_partition(self):
        for _, first, count, signature in images.T105_GPT_PARTITIONS:
            head = self.image[first * SECTOR:]
            tail = self.image[(first + count - 1) * SECTOR:]
            self.assertTrue(head.startswith(signature + b"-INICIO"))
            self.assertTrue(tail.startswith(signature + b"-FIN"))
        self.assertTrue(self.image[4224 * SECTOR:].startswith(images.T105_GPT_OUTSIDE))

    def test_image_is_deterministic(self):
        self.assertEqual(images.build_t105_gpt_image(), self.image)


if __name__ == "__main__":
    unittest.main()
