#!/usr/bin/env python3
"""Pruebas de scripts/toolchain.py: el nightly fijado (T-219)."""
from __future__ import annotations

import re
import sys
import tempfile
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import toolchain as tc  # noqa: E402

ROOT = Path(__file__).resolve().parents[1]
GOOD = 'channel = "nightly-2026-12-15"\ncomponents = ["rust-src", "clippy", "rustfmt"]\n'


class TempTree(unittest.TestCase):
    def setUp(self):
        self._tmp = tempfile.TemporaryDirectory()
        self.root = Path(self._tmp.name)
        self.write("rust-toolchain.toml", "[toolchain]\n" + GOOD)
        self.write("scripts/build.py", "TOOLCHAIN = tc.mas()\nrun(['cargo', TOOLCHAIN, 'build'])\n")
        self.write(".github/actions/setup/action.yml",
                      'run: |\n  CANAL="$(python3 scripts/toolchain.py)"\n  rustup toolchain install "$CANAL"\n')

    def tearDown(self):
        self._tmp.cleanup()

    def write(self, rel: str, text: str) -> None:
        path = self.root / rel
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_text(text, encoding="utf-8")


class Canal(TempTree):
    def test_reads_channel_and_argument_of_cargo(self):
        self.assertEqual(tc.canal(self.root), "nightly-2026-12-15")
        self.assertEqual(tc.more(self.root), "+nightly-2026-12-15")

    def test_nightly_without_date_no_is_valid(self):
        self.write("rust-toolchain.toml", '[toolchain]\nchannel = "nightly"\n')
        with self.assertRaises(SystemExit) as e:
            tc.canal(self.root)
        self.assertIn("no está fijado", str(e.exception))

    def test_without_file_fails(self):
        (self.root / "rust-toolchain.toml").unlink()
        with self.assertRaises(SystemExit):
            tc.canal(self.root)


class Check(TempTree):
    def test_tree_consistent_passes(self):
        self.assertEqual(tc.problems(self.root), [])

    def test_more_nightly_loose_in_script_fails(self):
        self.write("scripts/clippy_safety.py", 'orden = ["cargo", "+nightly", "clippy"]\n')
        failures = tc.problems(self.root)
        self.assertEqual(len(failures), 1)
        self.assertIn("scripts/clippy_safety.py:1", failures[0])

    def test_ci_installing_nightly_without_date_fails(self):
        self.write(".github/actions/setup/action.yml",
                      "run: rustup toolchain install nightly --profile minimal\n")
        self.assertTrue(any("action.yml:1" in f for f in tc.problems(self.root)))

    def test_toolchain_nightly_and_default_toolchain_fail(self):
        self.write("scripts/environment.sh", "sh rustup.sh -y --default-toolchain nightly\n"
                                            "rustup component add clippy --toolchain nightly\n")
        self.assertEqual(len(tc.problems(self.root)), 2)

    def test_toolchain_nightly_in_list_of_python_fails(self):
        self.write("scripts/clippy_safety.py",
                      'subprocess.run(["rustup", "component", "list", "--toolchain", "nightly", "--installed"])\n')
        self.assertEqual(len(tc.problems(self.root)), 1)

    def test_other_date_fails(self):
        self.write("scripts/x.sh", "cargo +nightly-2026-12-01 build\n")
        failures = tc.problems(self.root)
        self.assertEqual(len(failures), 1)
        self.assertIn("nightly-2026-12-01", failures[0])

    def test_same_date_passes(self):
        self.write("scripts/x.sh", "cargo +nightly-2026-12-15 build\n")
        self.assertEqual(tc.problems(self.root), [])

    def test_second_file_of_toolchain_fails(self):
        # rustup usa el más cercano: el de kernel/ taparía el de la raíz.
        self.write("kernel/rust-toolchain.toml", '[toolchain]\nchannel = "nightly"\n')
        failures = tc.problems(self.root)
        self.assertEqual(len(failures), 1)
        self.assertIn("kernel/rust-toolchain.toml", failures[0])

    def test_of_build_and_target_no_count(self):
        self.write("build/rootfs-ext2/home/user/x/rust-toolchain.toml", 'channel = "nightly"\n')
        self.write("userland/target/rust-toolchain", "nightly\n")
        self.assertEqual(tc.problems(self.root), [])

    def test_missing_component(self):
        self.write("rust-toolchain.toml", '[toolchain]\nchannel = "nightly-2026-12-15"\ncomponents = ["rust-src"]\n')
        failures = tc.problems(self.root)
        self.assertIn("rust-toolchain.toml: falta el componente clippy", failures)
        self.assertIn("rust-toolchain.toml: falta el componente rustfmt", failures)


class Push(unittest.TestCase):
    def commit(self, message, modified=("scripts/build.py",)):
        return {"id": "abcdef1234", "message": message, "added": [], "modified": list(modified), "removed": []}

    def test_without_touch_file_no_asks_nothing(self):
        self.assertEqual(tc.problems_push([self.commit("T-1: algo")], "T-1: algo"), [])

    def test_upload_own_with_suite_full_passes(self):
        c = self.commit("Nightly: 2026-12-15 → 2027-01-10 [suite completa]", ["rust-toolchain.toml"])
        self.assertEqual(tc.problems_push([c], c["message"]), [])

    def test_upload_without_suite_full_fails(self):
        c = self.commit("Nightly: 2027-01-10", ["rust-toolchain.toml"])
        failures = tc.problems_push([c], c["message"])
        self.assertEqual(len(failures), 1)
        self.assertIn("[suite completa]", failures[0])

    def test_upload_mixed_in_other_commit_fails(self):
        c = self.commit("T-300: arreglo de algo [suite completa]", ["rust-toolchain.toml", "kernel/src/x.rs"])
        failures = tc.problems_push([c], c["message"])
        self.assertEqual(len(failures), 1)
        self.assertIn("commit propio", failures[0])

    def test_suite_full_looks_in_last_commit_of_push(self):
        upload = self.commit("Nightly: 2027-01-10 [suite completa]", ["rust-toolchain.toml"])
        behind = self.commit("Docs: una errata")
        self.assertEqual(len(tc.problems_push([upload, behind], behind["message"])), 1)


class FakeRustup:
    """rustup y rustc de mentira: `fallos` instalaciones que salen mal antes de una buena.
    Una instalación mala puede dejar el toolchain sin manifiesto, como en la CI (T-259)."""

    def __init__(self, sysroot: Path, failures: int, leaves_half: bool = True):
        self.sysroot = sysroot
        self.failures = failures
        self.leaves_half = leaves_half
        self.calls: list[list[str]] = []
        self.installed = False

    def __call__(self, command, capture_output=True, text=True):
        self.calls.append(list(command))
        manifest = self.sysroot / tc.MANIFEST
        if command[:3] == ["rustup", "toolchain", "install"]:
            if self.failures > 0:
                self.failures -= 1
                self.installed = self.leaves_half
                return _Result(1, "", "error: component download failed")
            manifest.parent.mkdir(parents=True, exist_ok=True)
            manifest.write_text("", encoding="utf-8")
            self.installed = True
            return _Result(0)
        if command[:3] == ["rustup", "toolchain", "uninstall"]:
            manifest.unlink(missing_ok=True)
            self.installed = False
            return _Result(0)
        if command[:3] == ["rustup", "component", "list"]:
            names = "rust-src clippy-x86_64-unknown-linux-gnu rustfmt-x86_64-unknown-linux-gnu"
            return _Result(0, names if manifest.exists() else "")
        if command[0] == "rustc" and "-V" in command:
            return _Result(0, "rustc 1.94.0-nightly") if self.installed else _Result(1, "", "error: toolchain not installed")
        if command[0] == "rustc" and "sysroot" in command:
            return _Result(0, str(self.sysroot))
        raise AssertionError(f"orden inesperada: {command}")


class _Result:
    def __init__(self, returncode: int, stdout: str = "", stderr: str = ""):
        self.returncode, self.stdout, self.stderr = returncode, stdout, stderr


class Install(TempTree):
    """--install (T-259): reintenta y no da por bueno un toolchain sin manifiesto."""

    def install(self, fake: FakeRustup):
        waits, lines = [], []
        ok = tc.install(self.root, run=fake, sleep=waits.append, log=lines.append)
        return ok, waits, lines

    def test_command_carries_channel_and_components(self):
        self.assertEqual(tc.install_command("nightly-2026-12-15"),
                         ["rustup", "toolchain", "install", "nightly-2026-12-15", "--profile", "minimal",
                          "--component", "rust-src", "--component", "clippy", "--component", "rustfmt"])

    def test_first_try(self):
        ok, waits, lines = self.install(FakeRustup(self.root / "sysroot", failures=0))
        self.assertTrue(ok)
        self.assertEqual(waits, [])
        self.assertIn("intento 1 de 3", lines[-1])

    def test_download_cut_uninstalls_and_retries(self):
        fake = FakeRustup(self.root / "sysroot", failures=2)
        ok, waits, lines = self.install(fake)
        self.assertTrue(ok)
        self.assertEqual(waits, [15, 30])
        self.assertEqual(sum(c[:3] == ["rustup", "toolchain", "uninstall"] for c in fake.calls), 2)
        self.assertIn("intento 3 de 3", lines[-1])

    def test_without_manifest_no_is_valid_although_rustup_exits_ok(self):
        fake = FakeRustup(self.root / "sysroot", failures=0)
        original = fake.__call__

        def half(command, capture_output=True, text=True):
            result = original(command)
            if command[:3] == ["rustup", "toolchain", "install"]:
                (fake.sysroot / tc.MANIFEST).unlink()
            return result

        ok, _, lines = self.install(half)
        self.assertFalse(ok)
        self.assertTrue(any(tc.MANIFEST in l for l in lines))
        self.assertTrue(lines[-1].startswith("[FAIL]"))

    def test_three_failures_is_failure(self):
        ok, waits, lines = self.install(FakeRustup(self.root / "sysroot", failures=5))
        self.assertFalse(ok)
        self.assertEqual(waits, [15, 30])
        self.assertTrue(lines[-1].startswith("[FAIL]"))


class Repository(unittest.TestCase):
    """El repo real: fijado, y la CI y el build lo usan."""

    def test_repo_passes(self):
        self.assertEqual(tc.problems(ROOT), [])

    def test_action_of_ci_installs_pinned(self):
        text = (ROOT / ".github/actions/setup/action.yml").read_text(encoding="utf-8")
        self.assertIn('CANAL="$(python3 scripts/toolchain.py)"', text)
        self.assertIn("python3 scripts/toolchain.py --install", text)

    def test_checks_install_before_of_check_repo(self):
        text = (ROOT / ".github/workflows/build.yml").read_text(encoding="utf-8")
        job = text[text.index("  repositorio:"):text.index("  imagenes:")]
        self.assertLess(job.index("python3 scripts/toolchain.py --install"), job.index("scripts/check_repo.py"))

    def test_build_and_clippy_use_pinned(self):
        build = "".join(p.read_text(encoding="utf-8") for p in sorted((ROOT / "scripts/builder").glob("*.py")))
        self.assertEqual(len(re.findall(r"\bcargo\"?,\s*TOOLCHAIN,", build)), 4)
        self.assertIn('"+" + canal', (ROOT / "scripts/clippy_safety.py").read_text(encoding="utf-8"))

    def test_workflow_checks_each_push(self):
        text = (ROOT / ".github/workflows/build.yml").read_text(encoding="utf-8")
        self.assertIn("python3 scripts/toolchain.py --check-push", text)
        self.assertIn("COMMITS_JSON: ${{ toJSON(github.event.commits) }}", text)

    def test_check_repo_runs(self):
        self.assertIn('"scripts/toolchain.py", "--check"',
                      (ROOT / "scripts/check_repo.py").read_text(encoding="utf-8"))


if __name__ == "__main__":
    unittest.main()
