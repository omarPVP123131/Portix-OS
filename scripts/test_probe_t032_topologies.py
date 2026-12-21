#!/usr/bin/env python3
import unittest
from pathlib import Path
from scripts import probe_t032_topologies as s


class TopologiasT032(unittest.TestCase):
    def test_inventory_exact_and_crlf(self):
        text = ("ruido\r\nATA [pri/master] ATA   LBA48  2085 MiB  QEMU HARDDISK\r\n"
                 "ATA [sec/slave ] ATAPI LBA28  0 MiB  QEMU DVD-ROM\r\n")
        self.assertEqual(s.inventory(text), {"pri/master": "ATA", "sec/slave": "ATAPI"})

    def test_no_confuses_ata_with_atapi(self):
        self.assertEqual(s.inventory("ATA [sec/master] ATAPI LBA28\n"), {"sec/master": "ATAPI"})

    def test_rejects_inventory_duplicate(self):
        with self.assertRaises(ValueError):
            s.inventory("ATA [pri/master] ATA LBA48\nATA [pri/master] ATA LBA28\n")

    def test_discards_log_that_no_is_line_exact(self):
        self.assertEqual(s.inventory("x ATA [pri/master] ATA LBA48\n"), {})

    def test_arguments_snapshot_without_file_for_atapi(self):
        a = s.arguments(3, "ata", Path("/tmp/prueba"))
        self.assertEqual(a[0], "-drive")
        self.assertIn("index=3", a[1])
        self.assertIn("snapshot=on", a[1])
        self.assertNotIn("readonly=on", a[1])
        self.assertEqual(s.arguments(2, "atapi"), ["-drive", "if=ide,index=2,media=cdrom"])
        self.assertEqual(s.arguments(None, None), [])
        for args in [(0, "ata"), (4, "ata"), (None, "ata"), (1, "otro")]:
            with self.assertRaises(ValueError):
                s.arguments(*args)

    def test_all_cases_keep_master_boot_and_without_pairs_fake(self):
        for name, (index, kind, expected) in s.CASES.items():
            self.assertEqual(expected.get("pri/master"), "ATA", name)
            self.assertEqual(len(expected), 1 if index is None else 2, name)


if __name__ == "__main__":
    unittest.main(verbosity=2)
