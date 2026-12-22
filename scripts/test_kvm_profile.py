#!/usr/bin/env python3
"""Pruebas de los histogramas de salidas de KVM de scripts/kvm_profile.py."""
import sys
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import kvm_profile  # noqa: E402


class TestHistogramas(unittest.TestCase):
    def test_reasons_and_msr(self):
        t = ("=== kvm_exit\n# event histogram\n#\n"
             "{ exit_reason:         30 } hitcount:       1234\n"
             "{ exit_reason:         29 } hitcount:         12\n"
             "{ exit_reason:         99 } hitcount:          1\n"
             "\nTotals:\n    Hits: 1247\n"
             "=== kvm_msr\n"
             "{ ecx:       1760, write:          1 } hitcount:         99\n"
             "{ ecx:       3221225728, write:          0 } hitcount:          4\n"
             "{ ecx:        0x4b564d00, write:          1 } hitcount:          2\n")
        h = kvm_profile.parse_histograms(t, amd=False)
        self.assertEqual(h["kvm_exit"], {"IO": 1234, "DR": 12, "reason_99": 1})
        self.assertEqual(h["kvm_msr"], {"TSC_DEADLINE w": 99, "FS_BASE r": 4, "0x4b564d00 w": 2})

    def test_svm_and_ports(self):
        t = ("=== kvm_exit\n"
             "{ exit_reason:        114 } hitcount:         15\n"
             "{ exit_reason:        123 } hitcount:       4762\n"
             "{ exit_reason:       1024 } hitcount:        204\n"
             "{ exit_reason:      65535 } hitcount:          1\n"
             "=== kvm_pio\n"
             "{ port:         32, rw:          1 } hitcount:       4000\n"
             "{ port:       1021, rw:          0 } hitcount:        109\n"
             "{ port:      0x510, rw:          1 } hitcount:          3\n")
        h = kvm_profile.parse_histograms(t, amd=True)
        self.assertEqual(h["kvm_exit"], {"CPUID": 15, "IO": 4762, "NPF_MMIO": 204, "reason_65535": 1})
        self.assertEqual(h["kvm_pio"], {"PIC1_CMD w": 4000, "SERIE_LSR r": 109, "0x510 w": 3})

    def test_without_data(self):
        self.assertEqual(kvm_profile.parse_histograms("sudo: a password is required\n"), {})



class TestPartitionRoot(unittest.TestCase):
    """[2.2.0] La carga forkexec copia px-bench en la partición ext2 raíz."""

    def _mbr(self, entries):
        import tempfile
        mbr = bytearray(512)
        for i, (kind, lba, n) in enumerate(entries):
            e = 446 + 16 * i
            mbr[e + 4] = kind
            mbr[e + 8:e + 12] = lba.to_bytes(4, "little")
            mbr[e + 12:e + 16] = n.to_bytes(4, "little")
        f = tempfile.NamedTemporaryFile(delete=False)
        f.write(bytes(mbr))
        f.close()
        self.addCleanup(Path(f.name).unlink)
        return Path(f.name)

    def test_0x83_larger(self):
        # Como portix.img: una 0x83 pequeña, la EFI y la raíz ext2.
        img = self._mbr([(0x83, 1, 8191), (0xEF, 8192, 67584), (0x83, 75776, 4194304)])
        self.assertEqual(kvm_profile.partition_root(img), 75776 * 512)

    def test_without_ext2(self):
        self.assertIsNone(kvm_profile.partition_root(self._mbr([(0xEF, 2048, 1000)])))

if __name__ == "__main__":
    unittest.main()
