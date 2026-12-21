#!/usr/bin/env python3
"""Pruebas de ci_build_phases.py."""
import importlib.util
import unittest
from pathlib import Path

spec = importlib.util.spec_from_file_location("ci_build_phases", Path(__file__).resolve().parent / "ci_build_phases.py")
mod = importlib.util.module_from_spec(spec)
spec.loader.exec_module(mod)


class Fases(unittest.TestCase):
    def test_duracion_entre_marcas(self):
        texto = ("[1] === A  (0.0s) ===\nx\n[2] === B (STAGE2 X=1)  (2.5s) ===\n"
                 "[3] === SIN TIEMPO ===\n[4] === C  (10.0s) ===\n")
        self.assertEqual(mod.fases(texto), [("A", 2.5), ("B (STAGE2 X=1)", 7.5)])

    def test_cargo_con_y_sin_color(self):
        texto = ("\x1b[1m\x1b[32m   Compiling\x1b[0m kernel v2.2.0-alpha.19 (/k)\n"
                 "   Compiling core v0.0.0 (/s)\n[05:45] Compiling Kernel Module (Rust): demo_mod\n"
                 "  Downloaded cc v1.0.83\n")
        self.assertEqual(mod.cargo(texto), (["kernel", "core"], ["cc"]))

    def test_sin_marcas(self):
        self.assertEqual(mod.fases("nada"), [])


if __name__ == "__main__":
    unittest.main()
