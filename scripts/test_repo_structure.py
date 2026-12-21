#!/usr/bin/env python3
"""Comprobaciones de higiene del repositorio, sin toolchain ni artefactos."""
from __future__ import annotations

import re
import shutil
import subprocess
import sys
import unittest
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]


class Structure(unittest.TestCase):
    def test_members_of_userland_exist(self):
        manifest = (ROOT / "userland/Cargo.toml").read_text(encoding="utf-8")
        members = re.findall(r'^\s*"((?:bin|crates)/[^"]+)",?\s*$', manifest, re.M)
        self.assertGreater(len(members), 50)
        absent = [m for m in members if not (ROOT / "userland" / m / "Cargo.toml").is_file()]
        self.assertEqual(absent, [])

    def test_build_help_no_builds(self):
        result = subprocess.run(
            [sys.executable, "scripts/build.py", "--help"],
            cwd=ROOT,
            capture_output=True,
            text=True,
            timeout=10,
            check=False,
        )
        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertIn("Uso: python3 scripts/build.py", result.stdout)
        self.assertIn("--no-run", result.stdout)
        self.assertNotIn("COMPILANDO KERNEL", result.stdout)
        self.assertNotIn("ENSAMBLANDO BOOT", result.stdout)

    @unittest.skipUnless(shutil.which("git") and (ROOT / ".git").exists(), "requiere un clon Git")
    def test_sources_and_ci_no_are_ignored(self):
        result = subprocess.run(
            ["git", "check-ignore", "--", "userland/bin/env/src/main.rs", ".github/workflows/ci.yml"],
            cwd=ROOT,
            capture_output=True,
            text=True,
            check=False,
        )
        self.assertEqual(result.returncode, 1, result.stdout + result.stderr)
        self.assertEqual(result.stdout, "")


if __name__ == "__main__":
    unittest.main()
