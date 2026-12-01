#!/usr/bin/env python3
"""Pruebas de ci_cache_fuentes.py: fecha fija sólo a lo que no cambió."""
import importlib.util
import os
import subprocess
import tempfile
import unittest
from pathlib import Path

RUTA = Path(__file__).resolve().parent / "ci_cache_fuentes.py"


def cargar(raiz: Path):
    spec = importlib.util.spec_from_file_location("ci_cache_fuentes_prueba", RUTA)
    mod = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(mod)
    mod.RAIZ = raiz
    mod.MANIFIESTO = raiz / "kernel" / "target" / ".portix-fuentes.json"
    return mod


class CacheFuentes(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory()
        self.raiz = Path(self.tmp.name)
        subprocess.run(["git", "init", "-q"], cwd=self.raiz, check=True)
        for nombre, texto in (("a.rs", "uno"), ("b.rs", "dos")):
            (self.raiz / nombre).write_text(texto)
        subprocess.run(["git", "add", "."], cwd=self.raiz, check=True)
        self.mod = cargar(self.raiz)

    def tearDown(self):
        self.tmp.cleanup()

    def test_sin_manifiesto_no_toca_nada(self):
        antes = os.stat(self.raiz / "a.rs").st_mtime
        self.mod.restaurar()
        self.assertEqual(os.stat(self.raiz / "a.rs").st_mtime, antes)

    def test_solo_lo_cambiado_conserva_la_fecha_nueva(self):
        self.mod.guardar()
        (self.raiz / "b.rs").write_text("dos cambiado")
        self.mod.restaurar()
        self.assertEqual(os.stat(self.raiz / "a.rs").st_mtime, self.mod.FECHA_FIJA)
        self.assertGreater(os.stat(self.raiz / "b.rs").st_mtime, self.mod.FECHA_FIJA + 10**8)

    def test_manifiesto_ilegible_no_toca_nada(self):
        self.mod.MANIFIESTO.parent.mkdir(parents=True)
        self.mod.MANIFIESTO.write_text("{roto")
        antes = os.stat(self.raiz / "a.rs").st_mtime
        self.mod.restaurar()
        self.assertEqual(os.stat(self.raiz / "a.rs").st_mtime, antes)


if __name__ == "__main__":
    unittest.main()
