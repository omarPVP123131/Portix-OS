#!/usr/bin/env python3
import gzip
import tempfile
import unittest
from pathlib import Path
from scripts import analyze_t032_retries as a


def port(event, port, value, state="0x100", bus="0x10"):
    return f"{event} IDE PIO xx @ {port} (reg); val {value}; bus {bus} IDEState {state}\n"


def cmd(state="0x100", bus="0x10"):
    return f"ide_bus_exec_cmd IDE exec cmd: bus {bus}; state {state}; cmd 0xec\n"


def start():
    return [port("ide_ctrl_write", "0x3f6", "0x04"),
            port("ide_ctrl_write", "0x3f6", "0x00"),
            port("ide_ioport_write", "0x1f6", "0xa0"),
            port("ide_ioport_write", "0x1f7", "0xec"), cmd(),
            port("ide_ctrl_write", "0x3f6", "0x06")]


def attempt(head, before, after, state):
    return [port("ide_ioport_write", "0x1f6", head, before),
            port("ide_status_read", "0x3f6", state, after)]


class Reintentos(unittest.TestCase):
    def test_identify_before_of_reset_no_implies_handler(self):
        lines = start() + attempt("0xa0", "0x200", "0x200", "0x00") + [
            port("ide_ioport_write", "0x1f7", "0xec", "0x200"), cmd("0x200"),
            "ide_reset IDEstate 0x100\n"]
        r = a.analyze(lines)
        self.assertTrue(r["cobertura"])
        self.assertFalse(r["reset_before_identify"])
        self.assertFalse(r["identify_points_to_initial_master"])
        self.assertEqual(r["sample_attempts"][0]["state_alt_after"], "0x00")

    def test_retries_with_slave_before_of_identify_no_break_coverage(self):
        lines = start() + attempt("0xa0", "0x200", "0x200", "0x00")
        lines += attempt("0xb0", "0x200", "0x200", "0x00")
        lines += ["ide_reset IDEstate 0x100\n"]
        lines += attempt("0xa0", "0x200", "0x100", "0x50")
        lines += [port("ide_ioport_write", "0x1f7", "0xec"), cmd()]
        r = a.analyze(lines)
        self.assertTrue(r["cobertura"])
        self.assertTrue(r["reset_before_identify"])
        self.assertTrue(r["identify_points_to_initial_master"])
        self.assertEqual((r["attempts_before_identify"], r["attempts_a0"], r["attempts_b0"]), (3, 2, 1))
        self.assertEqual(r["attempts_before_reset_master"], 2)

    def test_without_identify_no_infers_success(self):
        r = a.analyze(start() + ["ide_reset IDEstate 0x100\n"])
        self.assertFalse(r["cobertura"])
        self.assertIsNone(r["identify_points_to_initial_master"])
        self.assertIsNone(r["reset_before_identify"])

    def test_other_bus_and_reset_foreign_no_count(self):
        lines = start() + ["ide_reset IDEstate 0x999\n", cmd("0x999", "0x999")]
        lines += attempt("0xa0", "0x200", "0x100", "0x50")
        lines += ["ide_reset IDEstate 0x100\n", port("ide_ioport_write", "0x1f7", "0xec"), cmd()]
        r = a.analyze(lines)
        self.assertEqual(len(r["reset_master_lines"]), 1)
        self.assertTrue(r["identify_points_to_initial_master"])

    def test_sample_bounded_without_lose_counts(self):
        lines = start()
        for _ in range(20): lines += attempt("0xa0", "0x200", "0x200", "0x00")
        r = a.analyze(lines)
        self.assertEqual(r["attempts_before_identify"], 20)
        self.assertEqual(len(r["sample_attempts"]), 16)

    def test_gzip_truncated_no_accepts(self):
        with tempfile.TemporaryDirectory() as d:
            p = Path(d) / "t.gz"
            p.write_bytes(gzip.compress("".join(start()).encode())[:-5])
            with self.assertRaises((EOFError, OSError)):
                a.analyze_file(p)


if __name__ == "__main__":
    unittest.main(verbosity=2)
