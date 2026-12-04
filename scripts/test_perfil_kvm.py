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
        h = perfil_kvm.analizar_histogramas(t)
        self.assertEqual(h["kvm_exit"], {"IO": 1234, "DR": 12, "motivo_99": 1})
        self.assertEqual(h["kvm_msr"], {"TSC_DEADLINE w": 99, "FS_BASE r": 4, "0x4b564d00 w": 2})

    def test_sin_datos(self):
        self.assertEqual(perfil_kvm.analizar_histogramas("sudo: a password is required\n"), {})


if __name__ == "__main__":
    unittest.main()
