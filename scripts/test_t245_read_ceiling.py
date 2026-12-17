#!/usr/bin/env python3
"""[T-245] El techo de la lectura fría de [T-011] depende del medio de arranque.

En la ISO la raíz es un ramdisk y la lectura fría es una copia de RAM: con KVM la CI midió
4203737 KiB/s (run 49944977757) y el techo del disco (4 GiB/s, un ATA emulado) la daba por
implausible. El disco conserva su techo.
"""
from __future__ import annotations

import sys
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import headless_runner as hr  # noqa: E402

MEASURED_ISO_KVM_KIB_S = 4203737


def runner(is_iso: bool) -> hr.PortixHeadlessRunner:
    instance = object.__new__(hr.PortixHeadlessRunner)
    instance.is_iso = is_iso
    return instance


class ReadCeilingTest(unittest.TestCase):
    def test_iso_accepts_ram_speed_measured_in_ci(self) -> None:
        self.assertGreaterEqual(runner(True).max_plausible_read_kib_s(), MEASURED_ISO_KVM_KIB_S)

    def test_disk_keeps_ata_ceiling(self) -> None:
        self.assertLess(runner(False).max_plausible_read_kib_s(), MEASURED_ISO_KVM_KIB_S)
        self.assertEqual(runner(False).max_plausible_read_kib_s(), 4 * 1024 * 1024)

    def test_iso_ceiling_still_rejects_absurd_values(self) -> None:
        self.assertLess(runner(True).max_plausible_read_kib_s(), 1024 * 1024 * 1024)


if __name__ == "__main__":
    unittest.main()
