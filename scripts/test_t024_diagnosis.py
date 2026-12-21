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


class DiagnosticoTransporteT024(unittest.TestCase):
    def test_pila_presente_y_pipe_no_consumido(self):
        lector, escritor = os.pipe()
        try:
            os.write(escritor, b"X")
            runner = PortixHeadlessRunner.__new__(PortixHeadlessRunner)
            runner.log_lock = threading.Lock()
            runner._reader_lecturas = 7
            runner._reader_bytes = 123
            runner._reader_ultima = time.monotonic()
            runner.reader_thread = threading.current_thread()
            runner.proc = SimpleNamespace(stdout=SimpleNamespace(fileno=lambda: lector))
            salida = io.StringIO()
            with contextlib.redirect_stdout(salida):
                runner._diagnostico_transporte()
            texto = salida.getvalue()
            self.assertIn("pipe_con_datos=si", texto)
            self.assertIn("[DEBUG LECTOR PILA]:", texto)
            self.assertNotIn("no disponible", texto)
            self.assertEqual(os.read(lector, 1), b"X")
        finally:
            os.close(lector)
            os.close(escritor)

    def test_telemetria_pass_mide_pared_y_deltas_del_lector(self):
        runner = PortixHeadlessRunner.__new__(PortixHeadlessRunner)
        runner.log_lock = threading.Lock()
        runner._reader_lecturas = 15
        runner._reader_bytes = 150
        runner._reader_ultima = 94.5
        salida = io.StringIO()
        with mock.patch("time.monotonic", return_value=95.0), contextlib.redirect_stdout(salida):
            pared = runner._telemetria_t024_accept(0, 90.0, "abc", (10, 100))
        self.assertEqual(pared, 5.0)
        texto = salida.getvalue()
        self.assertIn("pared=5.000s", texto)
        self.assertIn("bytes_orden=3", texto)
        self.assertIn("lector_lecturas=+5", texto)
        self.assertIn("lector_bytes=+50", texto)
        self.assertIn("lector_edad=0.500s", texto)

    def test_telemetria_epoch_usa_el_ultimo_valor_de_esta_orden(self):
        runner = PortixHeadlessRunner.__new__(PortixHeadlessRunner)
        runner.log_lock = threading.Lock()
        runner.log = "epoch=100)\n[CURL] epoch=102)\n"
        salida = io.StringIO()
        with contextlib.redirect_stdout(salida):
            runner._telemetria_t024_epoch(0, 1.25)
        self.assertIn("epoch=102", salida.getvalue())
        self.assertIn("accept_pared=1.250s", salida.getvalue())


if __name__ == "__main__":
    unittest.main(verbosity=2)
