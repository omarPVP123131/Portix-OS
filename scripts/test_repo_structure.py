#!/usr/bin/env python3
"""Comprobaciones de higiene del repositorio, sin toolchain ni artefactos."""
from __future__ import annotations

import re
import shutil
import subprocess
import sys
import unittest
from pathlib import Path

RAIZ = Path(__file__).resolve().parents[1]


class Estructura(unittest.TestCase):
    def test_miembros_de_userland_existen(self):
        manifiesto = (RAIZ / "userland/Cargo.toml").read_text(encoding="utf-8")
        miembros = re.findall(r'^\s*"((?:bin|crates)/[^"]+)",?\s*$', manifiesto, re.M)
        self.assertGreater(len(miembros), 50)
        ausentes = [m for m in miembros if not (RAIZ / "userland" / m / "Cargo.toml").is_file()]
        self.assertEqual(ausentes, [])

    def test_build_help_no_construye(self):
        resultado = subprocess.run(
            [sys.executable, "scripts/build.py", "--help"],
            cwd=RAIZ,
            capture_output=True,
            text=True,
            timeout=10,
            check=False,
        )
        self.assertEqual(resultado.returncode, 0, resultado.stderr)
        self.assertIn("Uso: python3 scripts/build.py", resultado.stdout)
        self.assertIn("--no-run", resultado.stdout)
        self.assertNotIn("COMPILANDO KERNEL", resultado.stdout)
        self.assertNotIn("ENSAMBLANDO BOOT", resultado.stdout)

    @unittest.skipUnless(shutil.which("git") and (RAIZ / ".git").exists(), "requiere un clon Git")
    def test_fuentes_e_ci_no_estan_ignorados(self):
        resultado = subprocess.run(
            ["git", "check-ignore", "--", "userland/bin/env/src/main.rs", ".github/workflows/ci.yml"],
            cwd=RAIZ,
            capture_output=True,
            text=True,
            check=False,
        )
        self.assertEqual(resultado.returncode, 1, resultado.stdout + resultado.stderr)
        self.assertEqual(resultado.stdout, "")


if __name__ == "__main__":
    unittest.main()
