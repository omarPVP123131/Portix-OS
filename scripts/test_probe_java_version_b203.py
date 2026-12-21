#!/usr/bin/env python3
"""Control estático: la sonda Java captura MMAP con la traza activa."""
import ast
from pathlib import Path
import unittest

ROOT = Path(__file__).resolve().parents[1]


class TraceJavaVersion(unittest.TestCase):
    def test_trace_encloses_run_of_java(self):
        path = ROOT / "scripts/probe_java_version_b203.py"
        tree = ast.parse(path.read_text(encoding="utf-8"))
        fn = next(
            n for n in tree.body
            if isinstance(n, (ast.FunctionDef, ast.AsyncFunctionDef))
            and n.name == "run_in_vm"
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
        runs = [
            n.lineno for n in calls
            if isinstance(n.func, ast.Name) and n.func.id == "run_java"
        ]
        self.assertEqual(len(activaciones), 1)
        self.assertEqual(len(desactivaciones), 1)
        self.assertEqual(len(runs), 1)
        self.assertLess(activaciones[0], runs[0])
        self.assertLess(runs[0], desactivaciones[0])


if __name__ == "__main__":
    unittest.main(verbosity=2)
