#!/usr/bin/env python3
import importlib.util
from pathlib import Path
import tempfile
import unittest
from unittest.mock import patch

MODULE = Path(__file__).parent / "t032_hgdb" / "qemu-system-x86_64"
loader = importlib.machinery.SourceFileLoader("t032_hgdb_wrapper", str(MODULE))
spec = importlib.util.spec_from_loader("t032_hgdb_wrapper", loader)
h = importlib.util.module_from_spec(spec)
loader.exec_module(h)


class Harness(unittest.TestCase):
    def test_binary_sha_is_exact(self):
        with tempfile.TemporaryDirectory() as d:
            p = Path(d) / "bin"
            p.write_bytes(b"pinned QEMU test")
            self.assertEqual(h.sha256(p), "c10a5667d9f662045f063acf3aee77d6025648665e2abd9b5d38f3027beff05a")

    def test_missing_qemu_fails_closed_without_starting_gdb(self):
        import contextlib
        import io
        with tempfile.TemporaryDirectory() as d:
            missing = Path(d) / "not-installed-qemu"
            with patch.object(h, "QEMU", missing), patch("shutil.which") as which, contextlib.redirect_stderr(io.StringIO()):
                self.assertEqual(h.main(["-version"]), 126)
            which.assert_not_called()

    def test_sha_pin_has_expected_format_and_value(self):
        self.assertEqual(h.EXPECTED_QEMU_SHA256, "d3c1a558ad220e77a4412048c8d96b44f8c2b41c7ad2a4ecfe522a4b122fe067")
        self.assertEqual(len(h.EXPECTED_QEMU_SHA256), 64)

    def test_gdb_files_exist_and_have_expected_injection_markers(self):
        normal = (h.SCRIPTS / "injection.gdb").read_text()
        stale = (h.SCRIPTS / "injection_atapi_signature.gdb").read_text()
        self.assertIn("ide_ctrl_write+0x98", normal)
        self.assertIn("replay_bh_schedule_oneshot_event", normal)
        self.assertIn("force_absent_slave_with_stale_atapi", stale)
        self.assertIn("release_at_early_identify", normal)

    def test_unknown_gdb_script_refused_before_launch(self):
        with patch.object(h, "QEMU", Path(__file__)), patch.object(h, "sha256", return_value=h.EXPECTED_QEMU_SHA256), patch.object(h, "ROOT", Path(tempfile.gettempdir())), patch("shutil.which", return_value="/bin/true"), patch("subprocess.call") as call:
            with patch.dict("os.environ", {"T032_HGDB_SCRIPT": "arbitrary.gdb"}):
                self.assertEqual(h.main(["-machine", "q35"]), 2)
            call.assert_not_called()

    def test_log_path_and_arguments_are_passed(self):
        with tempfile.TemporaryDirectory(prefix="t032-gdb-") as d:
            bios = Path(d) / "bios.bin"
            bios.write_bytes(b"test bios")
            with patch.object(h, "QEMU", Path(__file__)), patch.object(h, "sha256", return_value=h.EXPECTED_QEMU_SHA256), patch.object(h, "ROOT", Path(d)), patch("shutil.which", return_value="/usr/bin/gdb"), patch("subprocess.call", return_value=0) as call, patch.dict("os.environ", {"T032_HGDB_SCRIPT": "injection.gdb", "T032_HGDB_LOG": str(Path(d) / "host-trace.log"), "T032_QEMU_DATA_DIR": str(Path(d) / "qemu-data"), "T032_QEMU_BIOS": str(bios)}):
                self.assertEqual(h.main(["-machine", "pc", "-m", "512"]), 0)
                argv = call.call_args.args[0]
                self.assertEqual(argv[0:3], ["/usr/bin/gdb", "-q", "-nx"])
                self.assertEqual(argv[-9:], [str(h.QEMU), "-L", str((Path(d)/"qemu-data").resolve()), "-bios", str(bios.resolve()), "-machine", "pc", "-m", "512"])
                generated = Path(argv[argv.index("-x") + 1])
                self.assertFalse(generated.exists())


if __name__ == "__main__":
    unittest.main(verbosity=2)
