#!/usr/bin/env python3
"""Controles negativos para que la sonda Java no acepte ecos ni procesos ajenos."""
import gzip
import re
import unittest
from pathlib import Path

if __package__:
    from .checks_java_b203 import NAME, MARKER, result_java
    from .probe_java_reuse_b203 import commands_java, summary_progress_java, cpu_qemu_seconds
else:
    from checks_java_b203 import NAME, MARKER, result_java
    from probe_java_reuse_b203 import commands_java, summary_progress_java, cpu_qemu_seconds


def entry(pid="7"):
    return f"[R3] enter PID={pid} name='{NAME}' entry=0x1\n"


def output(pid="7", code="0"):
    return f"PROC: exit PID={pid} name='{NAME}' code={code} marcos_libres=1\n"


def version():
    return ('openjdk version "21.0.12.1" 2026-08-18\n'
            'OpenJDK Runtime Environment (build 21.0.12.1)\n'
            'OpenJDK 64-Bit Server VM (build 21.0.12.1, mixed mode)\n')


def klass():
    return "".join(f"T010-{i}: ok detalle\n" for i in range(1, 9)) + MARKER + "\n"


class Java(unittest.TestCase):
    def test_progress_count_activity_without_infer_success(self):
        text = ("[R3] enter PID=1\r\n[T-005] hilo tid=2\n[SYS] MMAP perezoso x\n"
                 "SCHED[0]: cambio\nSCHED: wake PID 2\n[RAMFS] OPEN -> fd=4\n")
        summary = summary_progress_java(text)
        for expected in ("lineas=6", "hilos=1", "mmap=1", "cambios_sched=2", "ultima=[RAMFS] OPEN"):
            self.assertIn(expected, summary)
        self.assertNotIn("PASS", summary)

    def test_progress_without_activity(self):
        self.assertIn("sin actividad registrada", summary_progress_java("eco\n"))

    def test_cpu_of_pid_nonexistent_no_invents_zero(self):
        self.assertIsNone(cpu_qemu_seconds(-1))

    def test_commands_keep_both_tests_and_limits(self):
        normal = commands_java()
        first = commands_java(True)
        self.assertEqual([(x[1], x[2]) for x in normal], [("version", 120), ("clase", 180)])
        self.assertEqual(first, tuple(reversed(normal)))

    def test_version_real(self):
        self.assertTrue(result_java(entry() + version() + output(), "version")[0])

    def test_class_full(self):
        self.assertTrue(result_java(entry() + klass() + output(), "clase")[0])

    def test_only_eco_no_count(self):
        self.assertFalse(result_java("run java -version\n" + version(), "version")[0])

    def test_output_of_other_pid_no_count(self):
        self.assertFalse(result_java(entry() + version() + output(pid="8"), "version")[0])

    def test_code_no_zero_fails(self):
        self.assertFalse(result_java(entry() + klass() + output(code="1"), "clase")[0])

    def test_missing_subtest(self):
        self.assertFalse(result_java(entry() + klass().replace("T010-7: ok detalle\n", "") + output(), "clase")[0])

    def test_missing_marker(self):
        self.assertFalse(result_java(entry() + klass().replace(MARKER, "otra línea") + output(), "clase")[0])

    def test_marker_before_of_tests_fails(self):
        self.assertFalse(result_java(entry() + MARKER + "\n" + klass().replace(MARKER, "") + output(), "clase")[0])

    def test_error_explicit_fails(self):
        self.assertFalse(result_java(entry() + klass() + "[T010-FAIL] 1\n" + output(), "clase")[0])

    def test_line_outside_of_process_fails(self):
        self.assertFalse(result_java(version() + entry() + output(), "version")[0])

    def test_duplicate_ambiguous_fails(self):
        self.assertFalse(result_java(entry() + klass() + klass() + output(), "clase")[0])

    def test_mode_invalid_fails(self):
        with self.assertRaises(ValueError):
            result_java("", "otro")

    def test_serial_real_suite_113e(self):
        path = Path(__file__).resolve().parents[1] / "docs/evidencias/b203/serie_suite113e.log.gz"
        if not path.is_file():
            self.skipTest(f"evidencia retirada: {path.name}")
        with gzip.open(path, "rt", encoding="utf8", errors="replace") as f:
            serial = f.read().replace("\r", "")
        for pid, mode in (("937", "version"), ("950", "clase")):
            beginning = serial.index(f"[R3] enter PID={pid} name='{NAME}'")
            end = re.search(rf"(?m)^PROC: exit PID={pid} name='{re.escape(NAME)}' code=0[^\n]*$", serial[beginning:])
            self.assertIsNotNone(end)
            window = serial[beginning:beginning + end.end()]
            self.assertTrue(result_java(window, mode)[0], mode)


if __name__ == "__main__":
    unittest.main(verbosity=2)
