#!/usr/bin/env python3
import gzip
import tempfile
import unittest
from pathlib import Path

from scripts import analyze_t032_srst as s


def write(port, value, state="0xaaa", bus="0x10"):
    return f"ide_ioport_write IDE PIO wr @ {port} (X); val {value}; bus {bus} IDEState {state}\n"


def ctrl(value, bus="0x10"):
    return f"ide_ctrl_write IDE PIO wr @ 0x3f6 (Device Control); val {value}; bus {bus}\n"


def alt(value, state, bus="0x10"):
    return f"ide_status_read IDE PIO rd @ 0x3f6 (Alt Status); val {value}; bus {bus}; IDEState {state}\n"


def ejec(state="0xaaa", bus="0x10"):
    return f"ide_bus_exec_cmd IDE exec cmd: bus {bus}; state {state}; cmd 0xec\n"


def sample(reset_before=True, master_works=True, reset_until_final=True):
    m, sl = "0xaaa", "0xbbb"
    pre = [ctrl("0x04"), ctrl("0x00"), write("0x1f6", "0xa0", m),
           write("0x1f7", "0xec", m), ejec(m), ctrl("0x04"), ctrl("0x00"), ctrl("0x06")]
    if reset_before and reset_until_final: pre += ["ide_reset IDEstate 0xaaa\n"]
    real = m if master_works else sl
    pre += [ctrl("0x02"), write("0x1f6", "0xa0", sl), alt("0x50" if master_works else "0x00", real),
            write("0x1f1", "0x00", real), write("0x1f7", "0xec", real), ejec(real),
            write("0x1f6", "0xb0", real), write("0x1f1", "0x00", sl)]
    if not reset_before and reset_until_final: pre += ["ide_reset IDEstate 0xaaa\n"]
    return pre


class TestAnalyzeSRST(unittest.TestCase):
    def test_control_reset_before_and_master_real(self):
        d = s.analyze(sample())
        self.assertTrue(d["cobertura"])
        self.assertTrue(d["reset_master_antes_de_seleccion"])
        self.assertTrue(d["identify_apunta_al_primer_master"])
        self.assertTrue(d["coincide_con_primer_master"])
        self.assertEqual(d["estado_alternativo_tras_seleccion"], "0x50")

    def test_failure_reset_late_and_master_no_selected(self):
        d = s.analyze(sample(reset_before=False, master_works=False))
        self.assertTrue(d["cobertura"])
        self.assertFalse(d["reset_master_antes_de_seleccion"])
        self.assertFalse(d["reset_master_antes_de_identify"])
        self.assertFalse(d["coincide_con_primer_master"])
        self.assertFalse(d["identify_apunta_al_primer_master"])
        self.assertEqual(d["state_despues_seleccion_master"], d["state_tras_seleccion_slave"])
        self.assertEqual(d["estado_alternativo_tras_seleccion"], "0x00")

    def test_without_reset_observed_no_invents_command(self):
        d = s.analyze(sample(reset_until_final=False))
        self.assertTrue(d["cobertura"])
        self.assertIsNone(d["reset_master_antes_de_seleccion"])
        self.assertIsNone(d["reset_master_antes_de_identify"])

    def test_events_of_others_buses_no_mix(self):
        lines = sample()
        lines.insert(1, ctrl("0x06", "0x20"))
        lines.insert(4, ejec("0xfff", "0x20"))
        d = s.analyze(lines)
        self.assertEqual(d["primer_master_state"], "0xaaa")
        self.assertEqual(d["bus_primario"], "0x10")
        self.assertTrue(d["cobertura"])

    def test_no_reclaim_coverage_if_missing_identify(self):
        lines = [x for x in sample() if not x.startswith("ide_bus_exec_cmd")]
        d = s.analyze(lines)
        self.assertFalse(d["cobertura"])
        self.assertIsNone(d["coincide_con_primer_master"])

    def test_gzip_crc_and_truncation_check_until_final(self):
        with tempfile.TemporaryDirectory() as d:
            p = Path(d) / "trace.gz"
            with gzip.open(p, "wt") as f: f.writelines(sample())
            self.assertTrue(s.analyze_file(p)["cobertura"])
            raw = bytearray(p.read_bytes()); raw[-5] ^= 0x40; p.write_bytes(raw)
            with self.assertRaises((OSError, EOFError)): s.analyze_file(p)

    def test_traces_real_of_failure_and_control_if_are_available(self):
        base = Path(__file__).resolve().parents[1] / "docs/evidencias/b203"
        bad = base / "t032-v52r2-busqueda-c-03-ide.log.gz"
        good = base / "t032-v52r2-busqueda-c-02-ide.log.gz"
        if not bad.exists() or not good.exists():
            self.skipTest("trazas reales no presentes")
        a, b = s.analyze_file(bad), s.analyze_file(good)
        self.assertTrue(a["cobertura"] and b["cobertura"])
        self.assertFalse(a["coincide_con_primer_master"])
        self.assertFalse(a["reset_master_antes_de_identify"])
        self.assertTrue(b["coincide_con_primer_master"])
        self.assertTrue(b["reset_master_antes_de_identify"])


if __name__ == "__main__":
    unittest.main(verbosity=2)
