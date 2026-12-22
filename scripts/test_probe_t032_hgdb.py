#!/usr/bin/env python3
import tempfile
import unittest
from pathlib import Path
from scripts import probe_t032_hgdb as s


class Evidence(unittest.TestCase):
    def test_injection_requires_gdb_markers_and_ide_reset_trace(self):
        with tempfile.TemporaryDirectory() as d:
            d = Path(d)
            gdb, trace = d / "gdb.log", d / "ide.log"
            gdb.write_text("INJECT force_absent_slave_selected\nINJECT skip_callback\nINJECT release_scheduled\n")
            trace.write_text("ide_ctrl_write IDE PIO wr @ 0x3f6 (Device Control); val 0x06; bus 0x10\n"
                             "ide_status_read IDE PIO rd @ 0x3f6 (Device Control); val 0x00; bus 0x10\n")
            self.assertEqual(s.validate_evidence_injection(gdb, trace, "race"), (True, "inyección y traza verificadas"))
            gdb.write_text("INJECT force_absent_slave_selected\nINJECT skip_callback\n")
            self.assertFalse(s.validate_evidence_injection(gdb, trace, "race")[0])

    def test_stale_signature_uses_separate_marker(self):
        with tempfile.TemporaryDirectory() as d:
            d=Path(d); gdb=d/"gdb"; trace=d/"trace"
            gdb.write_text("INJECT force_absent_slave_with_stale_atapi\nINJECT skip_callback\nINJECT release_scheduled\n")
            trace.write_text("ide_ctrl_write IDE x @ 0x3f6 (x); val 0x06; bus 0x10\n"
                             "ide_status_read IDE x @ 0x3f6 (x); val 0x00; bus 0x10\n")
            self.assertTrue(s.validate_evidence_injection(gdb,trace,"signature_atapi")[0])
            self.assertFalse(s.validate_evidence_injection(gdb,trace,"race")[0])


if __name__ == "__main__":
    unittest.main(verbosity=2)
