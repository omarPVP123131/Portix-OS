#!/usr/bin/env python3
"""Controles sintéticos del analizador de trazas IDE para T-032."""
import gzip
import io
import tempfile
import unittest
from pathlib import Path
from unittest.mock import patch
import contextlib

if __package__:
    from . import analyze_t032_trace as a
else:
    import analyze_t032_trace as a


def ctrl(v, port=0x3f6, bus=0x1):
    return f"ide_ctrl_write IDE PIO wr @ 0x{port:x} (Device Control); val 0x{v:02x}; bus 0x{bus:x}\n"


def write(port, v, bus=0x1, state=0x2):
    return f"ide_ioport_write IDE PIO wr @ 0x{port:x} (registro); val 0x{v:02x}; bus 0x{bus:x} IDEState 0x{state:x}\n"


def read(port, v, bus=0x1):
    return f"ide_ioport_read IDE PIO rd @ 0x{port:x} (registro); val 0x{v:02x}; bus 0x{bus:x} IDEState 0x2\n"


def alt(v, port=0x3f6, bus=0x1):
    return f"ide_status_read IDE PIO rd @ 0x{port:x} (Alt Status); val 0x{v:02x}; bus 0x{bus:x}\n"


def runs(v=0xec, bus=0x1):
    return f"ide_bus_exec_cmd IDE exec cmd: bus 0x{bus:x}; state 0x2; cmd 0x{v:02x}\n"


def example(value_final=0x58):
    return [
        ctrl(0x0e), ctrl(0x0a),  # BIOS, no los confundir con los resets de v52
        ctrl(0x04), ctrl(0), write(0x1f6, 0xa0),
        read(0x1f7, 0xd0), read(0x1f7, 0x50),
        write(0x1f7, 0xec), runs(), read(0x1f7, 0x58),
        ctrl(0x04), ctrl(0), ctrl(0x06, 0x376, 0x3),
        ctrl(0x06), alt(0), alt(0), ctrl(0x02), alt(0),
        write(0x1f6, 0xa0), alt(0x50), write(0x1f1, 0),
        write(0x1f7, 0xec), runs(), alt(value_final),
        write(0x1f6, 0xb0), write(0x1f1, 0, state=0x3),
    ]


class AnalyzeTrace(unittest.TestCase):
    def test_two_polls_and_transitions(self):
        r = a.analyze(example())
        self.assertTrue(r["cobertura_del_patron"])
        self.assertEqual(r["primer_sondeo"]["identify_ejecutado_qemu"], 1)
        self.assertEqual(r["segundo_sondeo"]["identify_ejecutado_qemu"], 1)
        self.assertEqual(r["lecturas"]["primero_status_antes_identify"]["transiciones"], ["0xd0", "0x50"])
        self.assertEqual(r["lecturas"]["segundo_alt_durante_reset"]["por_valor"], {"0x00": 2})
        self.assertEqual(r["lecturas"]["segundo_alt_tras_seleccion"]["primera"], "0x50")
        self.assertEqual(r["lecturas"]["segundo_alt_tras_identify"]["primera"], "0x58")
        self.assertFalse(r["segundo_sondeo"]["qemu_mismo_state_tras_seleccionar_slave"])
        self.assertEqual(r["segundo_sondeo"]["qemu_state_master"], "0x2")
        self.assertEqual(r["segundo_sondeo"]["qemu_state_tras_seleccionar_slave"], "0x3")

    def test_same_instance_qemu_after_select_slave(self):
        s = example(); s[-1] = write(0x1f1, 0, state=0x2)
        r = a.analyze(s)
        self.assertTrue(r["cobertura_del_patron"])
        self.assertTrue(r["segundo_sondeo"]["qemu_mismo_state_tras_seleccionar_slave"])

    def test_state_zero_observed_no_transforms_in_success(self):
        r = a.analyze(example(0))
        self.assertTrue(r["cobertura_del_patron"])
        self.assertEqual(r["lecturas"]["segundo_alt_tras_identify"]["primera"], "0x00")
        self.assertNotIn("arranque_ok", r)  # cobertura no equivale a PASS

    def test_identify_no_sent_is_datum_no_success(self):
        trace = example()
        i = trace.index(write(0x1f7, 0xec), 12)
        trace[i:i + 3] = []  # no emite IDENTIFY y pasa al slave
        r = a.analyze(trace)
        self.assertTrue(r["cobertura_del_patron"])
        self.assertFalse(r["segundo_sondeo"]["identify_escrito"])
        self.assertEqual(r["segundo_sondeo"]["identify_ejecutado_qemu"], 0)

    def test_truncated_and_state_missing_are_incomplete(self):
        self.assertFalse(a.analyze(example()[:-2])["cobertura_del_patron"])
        s = [l for l in example() if l != alt(0x58)]
        self.assertFalse(a.analyze(s)["cobertura_del_patron"])
        s = [l for l in example() if l != alt(0x50)]
        self.assertFalse(a.analyze(s)["cobertura_del_patron"])

    def test_command_without_event_of_run_no_is_coverage(self):
        s = example(); i = len(s) - 1 - s[::-1].index(runs()); s.pop(i)
        self.assertFalse(a.analyze(s)["cobertura_del_patron"])

    def test_others_ports_and_bus_no_mix(self):
        s = example(); pos = s.index(alt(0x50))
        s[pos:pos] = [alt(0x7f, 0x376, 0x1), alt(0xff, 0x3f6, 0x9),
                      read(0x1f7, 0xee, 0x9), runs(bus=0x9)]
        r = a.analyze(s)
        self.assertTrue(r["cobertura_del_patron"])
        self.assertEqual(r["lecturas"]["segundo_alt_tras_seleccion"]["por_valor"], {"0x50": 1})
        self.assertEqual(r["segundo_sondeo"]["identify_ejecutado_qemu"], 1)

    def test_histogram_bounded(self):
        l = a.Reads()
        for i in range(10000):
            l.aggregate(i % 2)
        r = l.result()
        self.assertEqual(r["cantidad"], 10000)
        self.assertEqual(r["por_valor"], {"0x00": 5000, "0x01": 5000})
        self.assertEqual(len(r["transiciones"]), 32)
        self.assertEqual(r["transiciones_omitidas"], 9968)
        self.assertEqual(r["ultima"], "0x01")

    def test_gzip_and_file_flat(self):
        with tempfile.TemporaryDirectory() as d:
            text = "".join(example())
            p, z = Path(d) / "traza.log", Path(d) / "traza.log.gz"
            p.write_text(text, encoding="ascii")
            with gzip.open(z, "wt", encoding="ascii") as f: f.write(text)
            with a.open_it(p) as f: flat = a.analyze(f)
            with a.open_it(z) as f: compressed = a.analyze(f)
            self.assertEqual(flat, compressed)

    def test_cli_no_accepts_file_absent(self):
        out = io.StringIO()
        with patch("sys.argv", ["analizador", "/no/existe/traza.gz"]), contextlib.redirect_stdout(out):
            self.assertEqual(a.main(), 1)
        self.assertIn('"cobertura_del_patron": false', out.getvalue())

    def test_cli_no_accepts_gzip_truncated_although_has_window(self):
        with tempfile.TemporaryDirectory() as d:
            z = Path(d) / "truncada.log.gz"
            with gzip.open(z, "wt", encoding="ascii") as f:
                f.write("".join(example()) + "ruido al final\n" * 10)
            z.write_bytes(z.read_bytes()[:-4])
            out = io.StringIO()
            with patch("sys.argv", ["analizador", str(z)]), contextlib.redirect_stdout(out):
                self.assertEqual(a.main(), 1)
            self.assertIn('"cobertura_del_patron": false', out.getvalue())
            self.assertIn('"error":', out.getvalue())


if __name__ == "__main__":
    unittest.main(verbosity=2)
