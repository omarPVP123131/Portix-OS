#!/usr/bin/env python3
"""Controles positivos y negativos del clasificador de arranque T-032."""
import contextlib
import io
import tempfile
import threading
import unittest
from pathlib import Path
from unittest.mock import patch

if __package__:
    from . import probe_ata_b203 as probe
    from .testing_evidence import with_evidence
    from .probe_ata_b203 import arguments_trace, classify_boot, switch_alternative_state, trace_includes_primary_reset
else:
    import probe_ata_b203 as probe
    from testing_evidence import with_evidence
    from probe_ata_b203 import arguments_trace, classify_boot, switch_alternative_state, trace_includes_primary_reset

EVIDENCE = Path(__file__).resolve().parents[1] / "docs/evidencias/b203"
GOOD = ("ATA [pri/master] ATA   LBA48  2085 MiB  QEMU HARDDISK\n"
         "[FS] dev0_kind=1\n"
         "[EXT2] montado en / (raiz): lba=75776 bloque=4096\n"
         "[R3] init process PID=1 registered\n")


class Tests(unittest.TestCase):
    def test_trace_only_includes_events_bounded(self):
        a = arguments_trace(Path("/home/user/portix/docs/evidencias/b203/traza.log"))
        self.assertIn("enable=ide_ctrl_write", a)
        self.assertIn("enable=ide_bus_exec_cmd", a)
        self.assertIn("enable=ide_ioport_read", a)
        self.assertNotIn("enable=ide_data_readw", a)
        self.assertNotIn("enable=ide_status_read", a)
        self.assertEqual(a[-1], "file=/home/user/portix/docs/evidencias/b203/traza.log")

    def test_qmp_no_accepts_error_nor_json_invalid(self):
        class FalseCase:
            def __init__(self, datum): self.datum = datum
            def qmp(self, *_): return self.datum
        self.assertTrue(switch_alternative_state(FalseCase(b'{"return": {}}'), True))
        self.assertFalse(switch_alternative_state(FalseCase(b'{"error": {}}'), True))
        self.assertFalse(switch_alternative_state(FalseCase(b'ERR'), True))

    def test_trace_requires_read_during_reset_primary(self):
        start = 'ide_ctrl_write IDE PIO wr @ 0x3f6 (Device Control); val 0x06; bus 0x1\n'
        read = 'ide_status_read IDE PIO rd @ 0x3f6 (Alt Status); val 0x00; bus 0x1\n'
        finish = 'ide_ctrl_write IDE PIO wr @ 0x3f6 (Device Control); val 0x02; bus 0x1\n'
        with tempfile.TemporaryDirectory() as d:
            p = Path(d) / 'ide.log'
            for content, expected in ((start + read + finish, True),
                                        (read + start + finish, False),
                                        (start + finish + read, False),
                                        (start + read.replace('0x3f6', '0x376') + finish, False)):
                p.write_text(content)
                self.assertEqual(trace_includes_primary_reset(p), expected)

    def test_error_to_close_keeps_failure_and_log(self):
        class Process:
            args = ["qemu"]
            def poll(self): return None
        class Runner:
            def __init__(self, *args, **kw):
                self.log, self.log_lock, self.results = "[MODO DEGRADADO]", threading.Lock(), {}
                self.proc = Process()
            def start_qemu(self, **kw): pass
            def close(self): raise OSError("cierre ficticio")
        with tempfile.TemporaryDirectory() as d, patch.object(probe, "PortixHeadlessRunner", Runner):
            output = Path(d) / "serie.log"
            ok, detail, _ = probe.pass_no(Path(d) / "entrada.dat", output, 5)
            self.assertFalse(ok)
            self.assertIn("excepción al cerrar", detail)
            self.assertIn("resultado=FAIL", output.read_text())

    def test_integrity_failed_no_changes_number_of_boots(self):
        with tempfile.TemporaryDirectory() as d:
            p = Path(d) / "entrada.dat"
            p.touch()
            args = ["sonda", "--img", str(p), "--sha256", "a" * 64, "--label", "test", "--repetitions", "2"]
            flow = io.StringIO()
            with patch.object(probe, "EVIDENCE", Path(d)), patch.object(probe, "inside_dist", return_value=True), \
                 patch.object(probe, "sha256", side_effect=["a" * 64, "b" * 64]), \
                 patch.object(probe, "pass_no", return_value=(True, "ok", 0.0)), \
                 patch("sys.argv", args), contextlib.redirect_stdout(flow):
                self.assertEqual(probe.main(), 1)
            self.assertIn("2/2 arranques; integridad=FAIL", flow.getvalue())

    def test_boot_full(self):
        self.assertEqual(classify_boot(GOOD)[:2], (True, True))

    def test_mode_degraded_no_is_approved(self):
        self.assertEqual(classify_boot(GOOD + "[MODO DEGRADADO] sin raiz\n")[:2], (False, True))

    def test_without_init_no_is_conclusive(self):
        self.assertEqual(classify_boot(GOOD.replace("[R3] init process PID=1 registered\n", ""))[:2], (False, False))

    def test_disk_secondary_no_replaces_to_primary(self):
        self.assertFalse(classify_boot(GOOD.replace("pri/master", "sec/master"))[0])

    def test_atapi_no_is_disk_ata(self):
        self.assertFalse(classify_boot(GOOD.replace(" ATA   LBA48", " ATAPI LBA48"))[0])

    def test_capacity_zero_no_count(self):
        self.assertFalse(classify_boot(GOOD.replace("2085 MiB", "0 MiB"))[0])

    def test_root_absent_fails(self):
        self.assertFalse(classify_boot(GOOD.replace("montado en / (raiz)", "montado en /tmp"))[0])

    def test_init_as_substring_no_count(self):
        self.assertFalse(classify_boot(GOOD.replace("[R3] init", "FALSO [R3] init"))[0])

    def test_device_0_wrong_fails(self):
        self.assertFalse(classify_boot(GOOD.replace("dev0_kind=1", "dev0_kind=0"))[0])

    @with_evidence(EVIDENCE / "sonda-java-reuso118b.log")
    def test_serial_real_with_root(self):
        text = (EVIDENCE / "sonda-java-reuso118b.log").read_text(encoding="utf8", errors="replace")
        self.assertTrue(classify_boot(text)[0])

    @with_evidence(EVIDENCE / "sonda-java-reuso118.log")
    def test_serial_real_failed(self):
        text = (EVIDENCE / "sonda-java-reuso118.log").read_text(encoding="utf8", errors="replace")
        self.assertEqual(classify_boot(text)[:2], (False, True))


if __name__ == "__main__":
    unittest.main(verbosity=2)
