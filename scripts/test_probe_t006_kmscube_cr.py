#!/usr/bin/env python3
"""Controles negativos del criterio de captura y conservación de T-006."""
import contextlib
import hashlib
import io
from pathlib import Path
import struct
import tempfile
import threading
from types import SimpleNamespace
import unittest
from unittest import mock
import zlib

import probe_t006_kmscube_cr as probe
from probe_t006_kmscube_cr import (
    MARKER,
    acceptable_closing,
    failed_retention,
    leader_alive_after_copy,
    verify_capture,
)

CREATE = "[PROC] PROC: create PID=3 name='/usr/bin/kmscube'\n"
COPY = MARKER + "\n"
EXIT = "[PROC] PROC: exit PID=3 name='/usr/bin/kmscube' code=0\n"
CONSOLE = "[RUN] de vuelta en la consola\n"


def png_test(path: Path, varied: bool) -> None:
    """Fixture artificial de 32×32, sólo para probar el detector de variedad."""
    def chunk(kind: bytes, data: bytes) -> bytes:
        return (struct.pack(">I", len(data)) + kind + data +
                struct.pack(">I", zlib.crc32(kind + data) & 0xffffffff))

    pixels = bytearray()
    for _ in range(32):
        pixels.append(0)
        for x in range(32):
            pixels.extend((x * 7 if varied else 42, 0, 0))
    path.write_bytes(b"\x89PNG\r\n\x1a\n" +
                     chunk(b"IHDR", struct.pack(">IIBBBBB", 32, 32, 8, 2, 0, 0, 0)) +
                     chunk(b"IDAT", zlib.compress(pixels)) + chunk(b"IEND", b""))


class CaptureWithAliveProcess(unittest.TestCase):
    def test_accepts_copy_later_to_creation_with_leader_alive(self):
        self.assertEqual(leader_alive_after_copy(CREATE + COPY), "3")

    def test_rejects_copy_without_creation_or_outside_of_command(self):
        for text in (COPY, CREATE, COPY + CREATE):
            with self.subTest(text=text):
                self.assertIsNone(leader_alive_after_copy(text))

    def test_rejects_capture_after_exit_or_return_to_console(self):
        for text in (CREATE + COPY + EXIT, CREATE + COPY + CONSOLE):
            with self.subTest(text=text):
                self.assertIsNone(leader_alive_after_copy(text))

    def test_other_pid_no_confuses_with_leader(self):
        other = "[PROC] PROC: exit PID=30 name='/usr/bin/kmscube' code=137\n"
        self.assertEqual(leader_alive_after_copy(CREATE + COPY + other), "3")

    def test_closing_requires_leader_zero_render_and_console_without_interrupt(self):
        good = CREATE + COPY + "Rendered 1 frames\n" + EXIT + CONSOLE
        self.assertTrue(acceptable_closing(good, "3"))
        for bad in (
            good.replace("Rendered 1 frames", "Rendered 0 frames"),
            good.replace("code=0", "code=1"),
            good.replace("code=0", "code=01"),
            good.replace("PID=3 name='/usr/bin/kmscube' code=0", "PID=30 name='/usr/bin/kmscube' code=0"),
            good.replace(CONSOLE, ""),
            good + "user interrupted!\n",
        ):
            with self.subTest(text=bad):
                self.assertFalse(acceptable_closing(bad, "3"))

    def test_uniformity_no_replaces_test_of_window_temp(self):
        with tempfile.TemporaryDirectory() as temp:
            image = Path(temp) / "fixture.png"
            png_test(image, False)
            with self.assertRaises(AssertionError):
                verify_capture(image)
            png_test(image, True)
            with contextlib.redirect_stdout(io.StringIO()):
                verify_capture(image)
            # Una imagen multicolor de escritorio después del cierre no vale.
            self.assertIsNone(leader_alive_after_copy(CREATE + COPY + EXIT))


class Retention(unittest.TestCase):
    def test_without_file_destination_is_failure(self):
        with tempfile.TemporaryDirectory() as temp:
            self.assertTrue(failed_retention(SimpleNamespace(results={}), Path(temp) / "img"))

    def test_failure_of_copy_no_hidden_although_exists_file_partial(self):
        with tempfile.TemporaryDirectory() as temp:
            image = Path(temp) / "img"
            image.write_bytes(b"parcial")
            runner = SimpleNamespace(results={"T-030: imagen conservada correctamente": False})
            self.assertTrue(failed_retention(runner, image))
            runner.results.clear()
            self.assertFalse(failed_retention(runner, image))


class ProbeFlow(unittest.TestCase):
    """Ejercita main con QMP simulado; no sustituye la prueba real en QEMU."""

    def run_probe(self, late=False, fails_preservation=False):
        class FakeRunner:
            def __init__(self, *_args, **_kwargs):
                self.log = ""
                self.log_lock = threading.Lock()
                self.results = {}
                self.captures = 0

            def start_http_server(self, **_kwargs):
                pass

            def start_qemu(self):
                pass

            def get_log_len(self):
                return 0

            def execute_and_verify(self, *_args, **_kwargs):
                return True

            def wait_for_pattern(self, pattern, **_kwargs):
                if pattern == "[RUN] de vuelta en la consola":
                    self.log += "Rendered 1 frames\n" + EXIT + CONSOLE
                return True, ""

            def send_raw(self, _command):
                self.log += CREATE + COPY

            def qmp(self, action, params=None):
                if action == "stop" and late:
                    self.log += EXIT
                if action == "query-status":
                    return b'{"return":{"status":"paused"}}'
                if action == "screendump":
                    self.captures += 1
                    png_test(Path(params["filename"]), True)
                return b'{"return":{}}'

            def close(self):
                if fails_preservation:
                    self.results["T-030: imagen conservada correctamente"] = False

        with tempfile.TemporaryDirectory() as temp:
            root = Path(temp)
            image = root / "imagen.img"
            client = root / "kmscube"
            image.write_bytes(b"imagen de fixture")
            client.write_bytes(b"cliente de fixture")
            runner = FakeRunner()
            argv = ["sonda", "--img", str(image), "--reuse", "--capture", str(root / "foto.png")]
            if fails_preservation:
                argv += ["--preserve", str(root / "preservada.img")]
            stdout = io.StringIO()
            with mock.patch.object(probe, "CLIENT", client), \
                 mock.patch.object(probe, "CLIENT_SHA", hashlib.sha256(client.read_bytes()).hexdigest()), \
                 mock.patch.object(probe, "inside_dist", return_value=True), \
                 mock.patch.object(probe, "PortixHeadlessRunner", return_value=runner), \
                 mock.patch.object(probe.time, "sleep"), \
                 mock.patch("sys.argv", argv), mock.patch.dict(probe.os.environ), \
                 contextlib.redirect_stdout(stdout):
                rc = probe.main()
            return rc, runner.captures, stdout.getvalue()

    def test_if_leader_exits_before_of_stop_no_there_is_screendump(self):
        rc, captures, _ = self.run_probe(late=True)
        self.assertEqual(rc, 5)
        self.assertEqual(captures, 0)

    def test_if_fails_preservation_main_returns_six(self):
        rc, captures, output = self.run_probe(fails_preservation=True)
        self.assertEqual(captures, 1)
        self.assertEqual(rc, 6)
        self.assertIn("imagen solicitada no se conservó", output)

    def test_flow_successful_simulated_returns_zero(self):
        rc, captures, _ = self.run_probe()
        self.assertEqual((rc, captures), (0, 1))


if __name__ == "__main__":
    unittest.main()
