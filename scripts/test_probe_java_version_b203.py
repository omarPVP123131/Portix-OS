#!/usr/bin/env python3
"""Control estático: la sonda Java captura MMAP con la traza activa."""
import ast
from pathlib import Path
import unittest

ROOT = Path(__file__).resolve().parents[1]


class TrazaJavaVersion(unittest.TestCase):
    def test_traza_encierra_la_ejecucion_de_java(self):
        ruta = ROOT / "scripts/probe_java_version_b203.py"
        tree = ast.parse(ruta.read_text(encoding="utf-8"))
        fn = next(
            n for n in tree.body
            if isinstance(n, (ast.FunctionDef, ast.AsyncFunctionDef))
            and n.name == "ejecutar_en_vm"
        )
        calls = [n for n in ast.walk(fn) if isinstance(n, ast.Call)]
        activaciones = [
            n.lineno for n in calls
            if isinstance(n.func, ast.Attribute)
            and n.func.attr == "serial_trace"
            and len(n.args) == 1
            and isinstance(n.args[0], ast.Constant)
            and n.args[0].value is True
        ]
        desactivaciones = [
            n.lineno for n in calls
            if isinstance(n.func, ast.Attribute)
            and n.func.attr == "serial_trace"
            and len(n.args) == 1
            and isinstance(n.args[0], ast.Constant)
            and n.args[0].value is False
        ]
        ejecuciones = [
            n.lineno for n in calls
            if isinstance(n.func, ast.Name) and n.func.id == "ejecutar_java"
        ]
        self.assertEqual(len(activaciones), 1)
        self.assertEqual(len(desactivaciones), 1)
        self.assertEqual(len(ejecuciones), 1)
        self.assertLess(activaciones[0], ejecuciones[0])
        self.assertLess(ejecuciones[0], desactivaciones[0])


if __name__ == "__main__":
    unittest.main(verbosity=2)
