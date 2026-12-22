#!/usr/bin/env python3
"""Pruebas cortas del ejecutor; los controles sintéticos no certifican QEMU."""

import contextlib
import gzip
import io
import threading
import unittest
from pathlib import Path

if __package__:
    from .testing_evidence import with_evidence
    from .headless_runner import PortixHeadlessRunner
    from .checks_b203 import (pages_from_file, verify_delta, verify_irq_java,
                                     verify_libstdcpp, verify_mappings_java)
else:
    from testing_evidence import with_evidence
    from headless_runner import PortixHeadlessRunner
    from checks_b203 import (pages_from_file, verify_delta, verify_irq_java,
                                    verify_libstdcpp, verify_mappings_java)

VERIFICATION = "[DEB] libstdc++6_14.2.0-19_amd64.deb: Size OK, SHA256 ab1fa05837aa7a92 OK, control: libstdc++6 14.2.0-19"
INSTALL = "[DEB] libstdc++6 14.2.0-19 instalado (8 entradas)"
PLAN = "[DEB-OK] instalados: other_1 libstdc++6_14.2.0-19 rustc_1"
GOOD_SERIAL = VERIFICATION + "\n" + INSTALL + "\n" + PLAN + "\n"
COUNTER = "mmap_lazy_file: spans_alive 0 registered 971 pages_from_file 47268 bytes 193413058"
SLOW_MMAP = "[SYS] MMAP perezoso addr=0x300000000000 pages=34389 prot=1 fd=4"
EAGER_MMAP = "[SYS] MMAP addr=0x300000000000 pages=30000 fd=4"


class PackageDebian(unittest.TestCase):
    def check_failure(self, text):
        ok, _ = verify_libstdcpp(text)
        self.assertFalse(ok)

    def test_confirmation_full(self):
        ok, detail = verify_libstdcpp(GOOD_SERIAL.replace("\n", "\r\n"))
        self.assertTrue(ok)
        self.assertIn("ab1fa05837aa7a92", detail)

    def test_name_in_url_no_suffices(self):
        self.check_failure("[CURL] https://repo/libstdc++6_14.2.0-19_amd64.deb\n" + INSTALL + "\n" + PLAN)

    def test_missing_confirmation_individual(self):
        self.check_failure(VERIFICATION + "\n" + PLAN)

    def test_missing_plan_full(self):
        self.check_failure(VERIFICATION + "\n" + INSTALL)

    def test_plan_previous_no_is_valid(self):
        self.check_failure(PLAN + "\n" + VERIFICATION + "\n" + INSTALL)

    def test_install_previous_no_is_valid(self):
        self.check_failure(INSTALL + "\n" + VERIFICATION + "\n" + PLAN)

    def test_install_empty_no_is_valid(self):
        self.check_failure(GOOD_SERIAL.replace("(8 entradas)", "(0 entradas)"))

    def test_other_package_or_version_no_are_valid(self):
        self.check_failure(GOOD_SERIAL.replace("libstdc++6_14.2.0-19 rustc_1", "libstdc++6_14.2.0-19-extra rustc_1"))
        self.check_failure(GOOD_SERIAL.replace("control: libstdc++6 14.2.0-19", "control: libstdc++6 14.2.0-20"))

    def test_signature_of_report_malformed(self):
        self.check_failure(GOOD_SERIAL.replace("SHA256 ab1fa05837aa7a92 OK", "SHA256 incorrecto OK"))
        self.check_failure(GOOD_SERIAL.replace("Size OK", "Size FAIL"))

    def test_second_attempt_can_complete(self):
        ok, _ = verify_libstdcpp(VERIFICATION + "\nfallo de instalación\n" + GOOD_SERIAL)
        self.assertTrue(ok)


class CountersMmap(unittest.TestCase):
    def test_counter_full_and_zero_real(self):
        self.assertEqual(pages_from_file(COUNTER + "\r\n"), 47268)
        self.assertEqual(pages_from_file(COUNTER.replace("47268", "0")), 0)

    def test_counter_with_padding_of_t179(self):
        # Línea de /proc/smp desde f6dfa29 (T-179): sigue con dos contadores.
        line = COUNTER + " fills_failed 0 fills_deferred 3"
        self.assertEqual(pages_from_file(line + "\r\n"), 47268)
        self.assertIsNone(pages_from_file(COUNTER + " fills_failed 0"))

    def test_absent_incomplete_and_ambiguous(self):
        self.assertIsNone(pages_from_file("mmap_lazy_file:"))
        self.assertIsNone(pages_from_file(COUNTER.replace("bytes 193413058", "bytes")))
        self.assertIsNone(pages_from_file(COUNTER + "\n" + COUNTER))

    def test_delta_never_invents_zero(self):
        self.assertEqual(verify_delta(None, 13000), (False, None))
        self.assertEqual(verify_delta(47268, None), (False, None))
        self.assertEqual(verify_delta(0, 1000), (True, 1000))
        self.assertEqual(verify_delta(47268, 47267), (False, -1))

    def test_limits_exact(self):
        for delta, valid in ((999, False), (1000, True), (34388, True), (34389, False)):
            with self.subTest(delta=delta):
                self.assertEqual(verify_delta(47268, 47268 + delta), (valid, delta))

    def test_mapping_large_of_java_and_eager(self):
        self.assertEqual(verify_mappings_java(SLOW_MMAP), (True, 34389, 0))
        self.assertEqual(verify_mappings_java(SLOW_MMAP + "\n" + EAGER_MMAP), (False, 34389, 30000))
        self.assertEqual(verify_mappings_java("sin mapeos de Java"), (False, 0, 0))

    def test_mapping_of_other_section_no_is_valid(self):
        whole_serial = SLOW_MMAP + "\nJAVA-START\nsin mapeos de Java"
        window = whole_serial.split("JAVA-START", 1)[1]
        self.assertTrue(verify_mappings_java(whole_serial)[0])
        self.assertFalse(verify_mappings_java(window)[0])


class LimitsIRQ(unittest.TestCase):
    @staticmethod
    def line(lost, gap):
        return f"irq0_lost: {lost} irq0_worst_gap_us: {gap} irq0_spot: pid 9 syscall 11 rip 0xff\n"

    def test_two_limits_strict(self):
        self.assertEqual(verify_irq_java(self.line(599, 299999)), (True, 599, 299999))
        self.assertEqual(verify_irq_java(self.line(600, 299999)), (False, 600, 299999))
        self.assertEqual(verify_irq_java(self.line(599, 300000)), (False, 599, 300000))

    def test_absent_ambiguous_or_incomplete_fails(self):
        for text in ("", self.line(1, 2) * 2, "irq0_lost: 1 irq0_worst_gap_us: 2\n"):
            self.assertEqual(verify_irq_java(text), (False, None, None))

    @with_evidence(Path(__file__).resolve().parents[1] / "docs/evidencias/b203/t033-version-aislada118.log")
    def test_line_of_run_real_isolated(self):
        path = Path(__file__).resolve().parents[1] / "docs/evidencias/b203/t033-version-aislada118.log"
        text = path.read_text(encoding="utf8", errors="replace")
        span = text[text.rfind("cat /proc/smp"):]
        self.assertEqual(verify_irq_java(span), (True, 171, 219296))


class IntegrationRunner(unittest.TestCase):
    @staticmethod
    def runner(log, only=None, section="Java"):
        r = PortixHeadlessRunner.__new__(PortixHeadlessRunner)
        r.log, r.log_lock, r.results = log, threading.Lock(), {}
        r.only, r.current_section = only, section
        r.omitidas, r._spans = 0, []
        return r

    def test_records_success_and_failure_real_of_predicate(self):
        for log, expected in ((GOOD_SERIAL, True), ("https://repo/libstdc++6_14.2.0-19.deb", False)):
            with self.subTest(expected=expected), contextlib.redirect_stdout(io.StringIO()):
                r = self.runner(log)
                self.assertEqual(r.check_libstdcpp_java(), expected)
                self.assertEqual(list(r.results.values()), [expected])
                self.assertEqual(len(r._spans), 1)

    def test_only_skips_java_without_false_verdict(self):
        with contextlib.redirect_stdout(io.StringIO()):
            r = self.runner("", only=["T-005b"])
            self.assertTrue(r.check_libstdcpp_java())
            self.assertEqual(r.results, {})
            self.assertEqual(r.omitidas, 1)


class RealRecords(unittest.TestCase):
    def test_four_passes_saved(self):
        directory = Path(__file__).resolve().parent.parent / "docs/evidencias/b203"
        for letter in "bcde":
            with self.subTest(pass_no=letter):
                path = directory / f"serie_suite113{letter}.log.gz"
                if not path.is_file():
                    # Evidencia retirada a petición del usuario (2026-11-07):
                    # sin el registro real no se puede verificar ni suspender
                    # la comprobación: se omite explícitamente, no se aprueba.
                    self.skipTest(f"evidencia retirada: {path.name}")
                with gzip.open(path, "rt", encoding="utf-8", errors="replace") as f:
                    serial = f.read()
                # La evidencia guardada (T-289) usa los nombres en español de su época;
                # se traducen aquí a los de hoy para verificarla con los predicados vivos.
                for old, new in (("mmap_fichero_perezoso", "mmap_lazy_file"),
                                 ("tramos_vivos", "spans_alive"),
                                 ("registrados", "registered"),
                                 ("paginas_desde_fichero", "pages_from_file"),
                                 ("rellenos_fallidos", "fills_failed"),
                                 ("irq0_peor_hueco_us", "irq0_worst_gap_us"),
                                 ("irq0_sitio", "irq0_spot")):
                    serial = serial.replace(old, new)
                self.assertTrue(verify_libstdcpp(serial)[0])
                deb = serial.index("run pkg deb-add openjdk-21-jre-headless")
                before = serial.rfind("cat /proc/smp", 0, deb)
                java = serial.index("run /usr/lib/jvm/java-21-openjdk-amd64/bin/java -version", deb)
                klass = serial.index("run /usr/lib/jvm/java-21-openjdk-amd64/bin/java -cp /usr/local T010Java", java)
                after = serial.index("cat /proc/smp", klass)
                end = serial.index("run test_posix", after)
                self.assertGreaterEqual(before, 0)
                previous = pages_from_file(serial[before:deb])
                later = pages_from_file(serial[after:end])
                self.assertTrue(verify_delta(previous, later)[0])
                self.assertEqual(verify_mappings_java(serial[java:after])[1], 34389)
                self.assertTrue(verify_mappings_java(serial[java:after])[0])


if __name__ == "__main__":
    unittest.main(verbosity=2)
