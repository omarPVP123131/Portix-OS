#!/usr/bin/env python3
"""Controles del ejecutor acotado y de la inspección del disco detenido."""
import hashlib
import io
import threading
import tempfile
import unittest
from pathlib import Path
from types import SimpleNamespace
from unittest.mock import patch

if __package__:
    from . import probe_smp_b203 as s
    from .test_checks_t033_smp import serial
else:
    import probe_smp_b203 as s
    from test_checks_t033_smp import serial


class Process:
    def __init__(self, active=True): self.active = active
    def poll(self): return None if self.active else 0


class SimulatorRunner:
    def __init__(self, mode="munmap", active=True):
        self.log = ""
        self.log_lock = threading.Lock()
        self.proc = Process(active)
        self.proc.stdin = io.BytesIO()
        self.httpd = object()
        self.mode = mode
        self.commands = []
    def get_log_len(self): return len(self.log)
    def send_command(self, command):
        self.commands.append(command)
        self.log += serial(self.mode)
    def wait_for_pattern(self, *args, **kwargs): return True, "root@portix:"
    def _stdin_write(self, data): self.proc.stdin.write(data)
    def execute_and_verify(self, *args, **kwargs): return True


class Tests(unittest.TestCase):
    def setUp(self):
        # Estas pruebas validan el ejecutor, no un artefacto de una build
        # anterior. Un fixture propio evita depender de build/packages.
        self._tmp = tempfile.TemporaryDirectory(prefix="portix-test-smp-")
        binary = Path(self._tmp.name) / "t033_smp"
        binary.write_bytes(b"fixture-elf-t033")
        self._binary = patch.object(s, "BINARY", binary)
        self._binary.start()

    def tearDown(self):
        self._binary.stop()
        self._tmp.cleanup()

    def test_mode_positive_exact(self):
        r = SimulatorRunner()
        self.assertEqual(s.try_it(r, "munmap", limit=1), (True, True))
        self.assertEqual(r.commands, ["run /usr/local/t033smp munmap"])

    def test_control_negative_is_expected_and_no_success_generic(self):
        r = SimulatorRunner("control-munmap")
        self.assertEqual(s.try_it(r, "control-munmap", limit=1), (True, True))

    def test_error_of_case_real_no_transforms_in_success(self):
        r = SimulatorRunner("munmap")
        original = r.send_command
        def failure(command):
            original(command)
            r.log = r.log.replace("code=0", "code=1")
        r.send_command = failure
        self.assertEqual(s.try_it(r, "munmap", limit=1), (False, True))

    def test_no_continue_without_return_of_console(self):
        r = SimulatorRunner()
        r.wait_for_pattern = lambda *a, **kw: (False, "")
        self.assertEqual(s.try_it(r, "munmap", limit=1), (False, False))

    def test_without_server_no_boots_tests(self):
        r = SimulatorRunner()
        r.httpd = None
        self.assertEqual(s.run_in_vm(r), ([], False))
        self.assertEqual(r.commands, [])

    def test_if_no_download_no_runs_elf(self):
        r = SimulatorRunner()
        r.execute_and_verify = lambda *a, **kw: False
        with patch.object(s, "classify_boot", return_value=(True, True, "arrancó")):
            self.assertEqual(s.run_in_vm(r), ([], False))
        self.assertEqual(r.commands, [])

    def test_skip_remaining_if_console_busy(self):
        r = SimulatorRunner()
        with patch.object(s, "classify_boot", return_value=(True, True, "arrancó")), \
             patch.object(s, "try_it", return_value=(False, False)) as try_it:
            result, downloaded = s.run_in_vm(r)
        self.assertTrue(downloaded)
        self.assertEqual(result, [(s.MODES[0], False)])
        self.assertEqual(try_it.call_count, 1)

    def test_continue_after_failure_with_console_free(self):
        r = SimulatorRunner()
        with patch.object(s, "classify_boot", return_value=(True, True, "arrancó")), \
             patch.object(s, "try_it", side_effect=[(False, True), (True, True), (True, True), (True, True)]) as try_it:
            result, downloaded = s.run_in_vm(r)
        self.assertTrue(downloaded)
        self.assertEqual(len(result), 4)
        self.assertEqual(try_it.call_count, 4)

    def test_no_read_disk_of_vm_active(self):
        r = SimpleNamespace(proc=Process(True), _img_copy="no-importa")
        with patch.object(s.subprocess, "run") as run:
            self.assertFalse(s.verify_binary_in_stopped_disk(r, "0" * 64))
        run.assert_not_called()

    def verify_ext2_fake(self, data, ret, expected_hash):
        s.RUN.mkdir(parents=True, exist_ok=True)
        with tempfile.TemporaryDirectory(prefix="t033-control-", dir=s.RUN) as tmp:
            folder = Path(tmp)
            image = folder / "disco.img"
            image.write_bytes(b"X" * 512 + b"part")
            binary = folder / "sonda.bin"
            binary.write_bytes(b"sonda-rust-original")
            r = SimpleNamespace(proc=Process(False), _img_copy=str(image))
            fake = SimpleNamespace(returncode=ret, stdout=data)
            with patch.object(s, "BINARY", binary), patch.object(s, "locate_ext2", return_value=(512, 4)), \
                 patch.object(s.shutil, "which", return_value="debugfs"), patch.object(s.subprocess, "run", return_value=fake):
                return s.verify_binary_in_stopped_disk(r, expected_hash)

    def test_elf_compared_byte_to_byte_and_hash(self):
        expected = b"sonda-rust-original"
        self.assertTrue(self.verify_ext2_fake(expected, 0, hashlib.sha256(expected).hexdigest()))

    def test_no_accept_elf_different(self):
        expected = b"sonda-rust-original"
        self.assertFalse(self.verify_ext2_fake(b"sonda-rust-adulterada", 0, hashlib.sha256(expected).hexdigest()))

    def test_no_accept_hash_different(self):
        self.assertFalse(self.verify_ext2_fake(b"sonda-rust-original", 0, "0" * 64))

    def test_no_accept_error_debugfs(self):
        expected = b"sonda-rust-original"
        self.assertFalse(self.verify_ext2_fake(expected, 1, hashlib.sha256(expected).hexdigest()))


if __name__ == "__main__":
    unittest.main(verbosity=2)
