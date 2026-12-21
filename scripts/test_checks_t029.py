#!/usr/bin/env python3
"""Controles positivos y negativos de las pruebas de binario Linux T-029."""

import gzip
import io
import threading
import unittest
from contextlib import redirect_stdout
from pathlib import Path

if __package__:
    from .checks_t029 import (run_busybox, package_verified_busybox,
                                      register_package_busybox, output_busybox)
else:
    from checks_t029 import (run_busybox, package_verified_busybox,
                                     register_package_busybox, output_busybox)

ROOT = Path(__file__).resolve().parents[1]
SHA = "ab" * 32
DOWNLOAD = "[+] Descargando https://10.0.2.2:8443/busybox-static.pkg -> /usr/local/pkg/cache/busybox-static.pkg\n"
FULL = "[+] Descarga completada: 1026000 bytes\n"
VERIFIED = "[+] SHA-256 verificado: " + SHA + "\n"
INSTALLED = "[OK] Paquete 'busybox-static' (1.36.1-r31 (Alpine v3.20)) instalado exitosamente.\n"


def process(pid="33", output="100", code="0", pid_output=None):
    return ("root@portix:$ run /bin/busybox expr 45 + 55\r\n"
            f"[R3] enter PID={pid} name='/bin/busybox' entry=0x400000\r\n"
            f"{output}\n"
            f"PROC: exit PID={pid_output or pid} name='/bin/busybox' code={code} marcos_libres=3\r\n"
            "root@portix:$ ")


class Package(unittest.TestCase):
    def test_full(self):
        self.assertTrue(package_verified_busybox(DOWNLOAD + FULL + VERIFIED + INSTALLED)[0])

    def test_without_red_no_suffices_name_in_url(self):
        self.assertFalse(package_verified_busybox(VERIFIED + INSTALLED)[0])

    def test_download_no_confirmed_no_suffices(self):
        self.assertFalse(package_verified_busybox(DOWNLOAD + VERIFIED + INSTALLED)[0])

    def test_download_empty_no_suffices(self):
        self.assertFalse(package_verified_busybox(DOWNLOAD + FULL.replace("1026000", "0") + VERIFIED + INSTALLED)[0])

    def test_hash_incomplete_no_suffices(self):
        self.assertFalse(package_verified_busybox(DOWNLOAD + FULL + VERIFIED[:-10] + "\n" + INSTALLED)[0])

    def test_install_previous_no_suffices(self):
        self.assertFalse(package_verified_busybox(INSTALLED + DOWNLOAD + FULL + VERIFIED)[0])

    def test_without_install_no_suffices(self):
        self.assertFalse(package_verified_busybox(DOWNLOAD + FULL + VERIFIED)[0])


class ExternalProcess(unittest.TestCase):
    def test_line_and_zero(self):
        self.assertTrue(output_busybox(process(), "100")[0])

    def test_subcadena_1000_no_es_100(self):
        self.assertFalse(output_busybox(process(output="1000"), "100")[0])

    def test_code_of_error_no_is_success(self):
        self.assertFalse(output_busybox(process(code="2"), "100")[0])

    def test_other_pid_no_is_same_run(self):
        self.assertFalse(output_busybox(process(pid_output="34"), "100")[0])

    def test_eco_no_is_output(self):
        self.assertFalse(output_busybox(process(output="run /bin/busybox echo HOLA"), "HOLA")[0])

    def test_name_of_other_binary_no_is_valid(self):
        self.assertFalse(output_busybox(process().replace("'/bin/busybox'", "'/bin/echo'"), "100")[0])

    def test_without_entry_ring3_no_is_valid(self):
        self.assertFalse(output_busybox(process().replace("[R3] enter", "[R3] otra"), "100")[0])

    def test_line_empty_no_is_test(self):
        self.assertFalse(output_busybox(process(), "")[0])

    def test_series_real_previous(self):
        for letter in "bcde":
            p = ROOT / "docs" / "evidencias" / "b203" / f"serie_suite113{letter}.log.gz"
            if not p.is_file():
                continue  # evidencia retirada a petición del usuario
            with gzip.open(p, "rt", encoding="utf8", errors="replace") as f:
                text = f.read()
            with self.subTest(serial=letter):
                self.assertTrue(package_verified_busybox(text)[0])
                self.assertTrue(output_busybox(text, "x86_64")[0])


class Integration(unittest.TestCase):
    class Proc:
        def poll(self): return None
    class Runner:
        def __init__(self):
            self.log_lock = threading.Lock()
            self.log = ""
            self.results = {}
            self.proc = Integration.Proc()
            self._spans = []
            self.omitidas = 0
            self.active = True
        def _section_active(self): return self.active
        def wait_for_pattern(self, *args, **kwargs): return True, "root@portix:"

    def test_runner_records_success_real(self):
        r = self.Runner()
        def send(_): r.log += process()
        with redirect_stdout(io.StringIO()):
            ok = run_busybox(r, send, "orden", "100", "prueba", timeout=0.2)
        self.assertTrue(ok)
        self.assertIs(r.results["prueba"], True)

    def test_runner_fails_with_output_different(self):
        r = self.Runner()
        def send(_): r.log += process(output="101")
        with redirect_stdout(io.StringIO()):
            ok = run_busybox(r, send, "orden", "100", "prueba", timeout=0.1)
        self.assertFalse(ok)
        self.assertIs(r.results["prueba"], False)

    def test_section_skipped_no_records_pass(self):
        r = self.Runner()
        r.active = False
        with redirect_stdout(io.StringIO()):
            run_busybox(r, lambda _: self.fail("no debe enviar"), "orden", "100", "prueba")
            register_package_busybox(r, 0, "paquete")
        self.assertEqual(r.results, {})
        self.assertEqual(r.omitidas, 2)


if __name__ == "__main__":
    unittest.main(verbosity=2)
