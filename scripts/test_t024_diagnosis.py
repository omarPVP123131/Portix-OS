#!/usr/bin/env python3
"""Controles del diagnóstico de transporte T-024, sin lanzar QEMU."""
import contextlib
import io
import os
import threading
import time
from types import SimpleNamespace
import unittest
from unittest import mock

if __package__:
    from .headless_runner import PortixHeadlessRunner
else:
    from headless_runner import PortixHeadlessRunner


class DiagnosisTransportT024(unittest.TestCase):
    def test_stack_present_and_pipe_no_consumed(self):
        reader, writer = os.pipe()
        try:
            os.write(writer, b"X")
            runner = PortixHeadlessRunner.__new__(PortixHeadlessRunner)
            runner.log_lock = threading.Lock()
            runner._reader_reads = 7
            runner._reader_bytes = 123
            runner._reader_last = time.monotonic()
            runner.reader_thread = threading.current_thread()
            runner.proc = SimpleNamespace(stdout=SimpleNamespace(fileno=lambda: reader))
            output = io.StringIO()
            with contextlib.redirect_stdout(output):
                runner._transport_diagnosis()
            text = output.getvalue()
            self.assertIn("pipe_con_datos=si", text)
            self.assertIn("[DEBUG LECTOR PILA]:", text)
            self.assertNotIn("no disponible", text)
            self.assertEqual(os.read(reader, 1), b"X")
        finally:
            os.close(reader)
            os.close(writer)

    def test_telemetry_pass_measures_wall_and_deltas_of_reader(self):
        runner = PortixHeadlessRunner.__new__(PortixHeadlessRunner)
        runner.log_lock = threading.Lock()
        runner._reader_reads = 15
        runner._reader_bytes = 150
        runner._reader_last = 94.5
        output = io.StringIO()
        with mock.patch("time.monotonic", return_value=95.0), contextlib.redirect_stdout(output):
            wall = runner._telemetria_t024_accept(0, 90.0, "abc", (10, 100))
        self.assertEqual(wall, 5.0)
        text = output.getvalue()
        self.assertIn("pared=5.000s", text)
        self.assertIn("bytes_orden=3", text)
        self.assertIn("lector_lecturas=+5", text)
        self.assertIn("lector_bytes=+50", text)
        self.assertIn("lector_edad=0.500s", text)

    def test_telemetry_epoch_uses_last_value_of_this_command(self):
        runner = PortixHeadlessRunner.__new__(PortixHeadlessRunner)
        runner.log_lock = threading.Lock()
        runner.log = "epoch=100)\n[CURL] epoch=102)\n"
        output = io.StringIO()
        with contextlib.redirect_stdout(output):
            runner._telemetria_t024_epoch(0, 1.25)
        self.assertIn("epoch=102", output.getvalue())
        self.assertIn("accept_pared=1.250s", output.getvalue())


if __name__ == "__main__":
    unittest.main(verbosity=2)
