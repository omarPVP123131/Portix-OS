#!/usr/bin/env python3
"""Controles del veredicto de la sonda T-024 (sin sustituir QEMU)."""
import signal
import unittest
from unittest import mock

if __package__:
    from .probe_t024_accept4 import Probe, classify_error, last_epoch
else:
    from probe_t024_accept4 import Probe, classify_error, last_epoch


class FakeConsole:
    def __init__(self):
        self.log = "x" * 4096

    def command(self, _command):
        return 0


class VerdictT024(unittest.TestCase):
    def _probe(self, responses):
        probe = Probe(FakeConsole(), 60.0, 65.0)
        iterador = iter(responses)
        probe._wait = lambda *_args: next(iterador)
        return probe

    def test_accept_inside_of_deadline_allows_pass(self):
        probe = self._probe([
            (True, 10, 1.0), (True, 20, 1.0),
            (True, 30, 1.0), (True, 40, 0.1),
        ])
        item = probe.iteration(0)
        self.assertTrue(item["accept_inside_deadline"])
        self.assertFalse(item["accept_late"])
        self.assertTrue(item["ok"])

    def test_accept_late_measures_but_fails(self):
        probe = self._probe([
            (False, -1, 60.0), (True, 10, 2.0),
            (True, 20, 1.0), (True, 30, 1.0), (True, 40, 0.1),
        ])
        item = probe.iteration(0)
        self.assertFalse(item["accept_inside_deadline"])
        self.assertTrue(item["accept_late"])
        self.assertEqual(item["accept_s"], 62.0)
        self.assertTrue(item["http_ok"])
        self.assertIn("diagnostics_timeout", item)
        self.assertFalse(item["ok"])

    def test_patterns_concurrent_search_in_whole_command(self):
        probe = Probe(FakeConsole(), 60.0, 65.0)
        responses = iter([
            (True, 10, 1.0), (True, 20, 1.0),
            (True, 5, 0.0), (True, 40, 0.1),
        ])
        starts = []
        def wait(_patron, start, _timeout):
            starts.append(start)
            return next(responses)
        probe._wait = wait
        item = probe.iteration(0)
        self.assertTrue(item["ok"])
        self.assertEqual(starts[:3], [0, 0, 0])

    def test_pause_induced_sends_stop_and_cont_and_measures_host(self):
        class Process:
            pid = 4321
            def poll(self):
                return None

        probe = Probe(FakeConsole(), 60.0, 65.0, pause_iter=1, pause_s=5.0)
        probe.c.p = Process()
        probe._wait = lambda *_args: (True, 10, 1.0)
        with mock.patch("os.kill") as kill, mock.patch("time.sleep") as sleep, \
                mock.patch("time.monotonic", side_effect=[20.0, 25.0]):
            diag = probe._pause_qemu(0)
        self.assertTrue(diag["ok"])
        self.assertEqual(diag["real_s"], 5.0)
        sleep.assert_called_once_with(5.0)
        self.assertEqual(kill.call_args_list, [
            mock.call(4321, signal.SIGSTOP), mock.call(4321, signal.SIGCONT),
        ])

    def test_pause_consumption_deadline_and_includes_in_accept(self):
        probe = Probe(FakeConsole(), 60.0, 65.0, pause_iter=1, pause_s=5.0)
        probe._pause_qemu = lambda _start: {"ok": True, "real_s": 5.0}
        responses = iter([
            (True, 10, 1.5), (True, 20, 0.1),
            (True, 30, 0.1), (True, 40, 0.1),
        ])
        deadlines = []
        def wait(_patron, _start, timeout):
            deadlines.append(timeout)
            return next(responses)
        probe._wait = wait
        with mock.patch("time.monotonic", side_effect=[100.0, 105.0, 106.5]):
            item = probe.iteration(0)
        self.assertEqual(deadlines[0], 55.0)
        self.assertEqual(item["accept_s"], 6.5)
        self.assertTrue(item["ok"])

    def test_epoch_of_guest_extracts_without_invent_it(self):
        self.assertEqual(last_epoch("[RTC] epoch=100)\n[CURL] TLS epoch=102)"), 102)
        self.assertIsNone(last_epoch("sin reloj del invitado"))

    def test_boot_degraded_is_failure_functional_no_of_harness(self):
        self.assertEqual(classify_error("[DEGRADED MODE] sin PID 1"), ("guest_boot_failed", 2))
        self.assertEqual(classify_error("arranque normal"), ("harness_error", 1))


if __name__ == "__main__":
    unittest.main(verbosity=2)
