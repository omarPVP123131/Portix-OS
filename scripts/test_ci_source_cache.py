#!/usr/bin/env python3
"""Pruebas de ci_source_cache.py: fecha fija sólo a lo que no cambió."""
import importlib.util
import os
import subprocess
import tempfile
import unittest
from pathlib import Path

PATH = Path(__file__).resolve().parent / "ci_source_cache.py"


def load(root: Path):
    spec = importlib.util.spec_from_file_location("ci_cache_fuentes_prueba", PATH)
    mod = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(mod)
    mod.ROOT = root
    mod.MANIFEST = root / "kernel" / "target" / ".portix-fuentes.json"
    return mod


class CacheSources(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory()
        self.root = Path(self.tmp.name)
        subprocess.run(["git", "init", "-q"], cwd=self.root, check=True)
        for name, text in (("a.rs", "uno"), ("b.rs", "dos")):
            (self.root / name).write_text(text)
        subprocess.run(["git", "add", "."], cwd=self.root, check=True)
        self.mod = load(self.root)

    def tearDown(self):
        self.tmp.cleanup()

    def test_without_manifest_no_touches_nothing(self):
        before = os.stat(self.root / "a.rs").st_mtime
        self.mod.restore()
        self.assertEqual(os.stat(self.root / "a.rs").st_mtime, before)

    def test_only_changed_keeps_date_new(self):
        self.mod.save()
        (self.root / "b.rs").write_text("dos cambiado")
        self.mod.restore()
        self.assertEqual(os.stat(self.root / "a.rs").st_mtime, self.mod.FIXED_DATE)
        self.assertGreater(os.stat(self.root / "b.rs").st_mtime, self.mod.FIXED_DATE + 10**8)

    def test_manifest_unreadable_no_touches_nothing(self):
        self.mod.MANIFEST.parent.mkdir(parents=True)
        self.mod.MANIFEST.write_text("{roto")
        before = os.stat(self.root / "a.rs").st_mtime
        self.mod.restore()
        self.assertEqual(os.stat(self.root / "a.rs").st_mtime, before)


if __name__ == "__main__":
    unittest.main()
