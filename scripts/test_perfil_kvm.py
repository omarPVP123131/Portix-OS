#!/usr/bin/env python3
"""Pruebas de los histogramas de salidas de KVM de scripts/perfil_kvm.py."""
import sys
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import perfil_kvm  # noqa: E402


class TestHistogramas(unittest.TestCase):
    def test_motivos_y_msr(self):
        t = ("=== kvm_exit\n# event histogram\n#\n"
             "{ exit_reason:         30 } hitcount:       1234\n"
             "{ exit_reason:         29 } hitcount:         12\n"
             "{ exit_reason:         99 } hitcount:          1\n"
             "\nTotals:\n    Hits: 1247\n"
             "=== kvm_msr\n"
             "{ ecx:       1760, write:          1 } hitcount:         99\n"
             "{ ecx:       3221225728, write:          0 } hitcount:          4\n"
             "{ ecx:        0x4b564d00, write:          1 } hitcount:          2\n")
        h = perfil_kvm.parse_histograms(t, amd=False)
        self.assertEqual(h["kvm_exit"], {"IO": 1234, "DR": 12, "motivo_99": 1})
        self.assertEqual(h["kvm_msr"], {"TSC_DEADLINE w": 99, "FS_BASE r": 4, "0x4b564d00 w": 2})

    def test_svm_y_puertos(self):
        t = ("=== kvm_exit\n"
             "{ exit_reason:        114 } hitcount:         15\n"
             "{ exit_reason:        123 } hitcount:       4762\n"
             "{ exit_reason:       1024 } hitcount:        204\n"
             "{ exit_reason:      65535 } hitcount:          1\n"
             "=== kvm_pio\n"
             "{ port:         32, rw:          1 } hitcount:       4000\n"
             "{ port:       1021, rw:          0 } hitcount:        109\n"
             "{ port:      0x510, rw:          1 } hitcount:          3\n")
        h = perfil_kvm.parse_histograms(t, amd=True)
        self.assertEqual(h["kvm_exit"], {"CPUID": 15, "IO": 4762, "NPF_MMIO": 204, "motivo_65535": 1})
        self.assertEqual(h["kvm_pio"], {"PIC1_CMD w": 4000, "SERIE_LSR r": 109, "0x510 w": 3})

    def test_sin_datos(self):
        self.assertEqual(perfil_kvm.parse_histograms("sudo: a password is required\n"), {})


if __name__ == "__main__":
    unittest.main()
