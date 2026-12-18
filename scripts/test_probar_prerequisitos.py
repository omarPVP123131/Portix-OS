#!/usr/bin/env python3
"""Pruebas de probar_prerequisitos.py (T-192): la guía y la matriz del job dicen lo mismo."""
import importlib.util
import subprocess
import tempfile
import unittest
from pathlib import Path

RUTA = Path(__file__).resolve().parent / "probar_prerequisitos.py"

GUIA = """# Guía

## Dependencias requeridas

nada

## Linux — Uno

> **Probada** (T-192) en `uno:latest`.

```bash
sudo instalar cosas
```

## Linux — Dos

> **Sin probar** (T-192).

```bash
otra cosa
```

## Verificación rápida

```bash
python3 scripts/build.py --no-run
```
"""

FLUJO = """jobs:
  linux:
    strategy:
      matrix:
        include:
          - seccion: "Linux — Uno"
            entorno: "uno:latest"
          - seccion: "Linux — Uno"
            entorno: "uno:viejo"
"""


def cargar(raiz: Path, guia: str, flujo: str):
    (raiz / "PREREQUISITES.md").write_text(guia, encoding="utf-8")
    (raiz / "plataformas.yml").write_text(flujo, encoding="utf-8")
    spec = importlib.util.spec_from_file_location("probar_prerequisitos_prueba", RUTA)
    mod = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(mod)
    mod.GUIA = raiz / "PREREQUISITES.md"
    mod.FLUJO = raiz / "plataformas.yml"
    return mod


class Prerrequisitos(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory()
        self.raiz = Path(self.tmp.name)

    def tearDown(self):
        self.tmp.cleanup()

    def test_coherentes(self):
        mod = cargar(self.raiz, GUIA, FLUJO)
        self.assertEqual(mod.comprobar(), [])
        self.assertEqual(mod.matriz(), {"Linux — Uno": ["uno:latest", "uno:viejo"]})
        self.assertEqual(list(mod.secciones(GUIA)), ["Linux — Uno", "Linux — Dos"])

    def test_probada_sin_job(self):
        mod = cargar(self.raiz, GUIA, "jobs: {}\n")
        self.assertEqual(len(mod.comprobar()), 1)
        self.assertIn("no la prueba", mod.comprobar()[0])

    def test_sin_probar_con_job(self):
        flujo = FLUJO + '          - seccion: "Linux — Dos"\n            entorno: "dos:latest"\n'
        mod = cargar(self.raiz, GUIA, flujo)
        self.assertTrue(any("la guía dice que no" in e for e in mod.comprobar()))

    def test_sin_estado(self):
        mod = cargar(self.raiz, GUIA.replace("> **Sin probar** (T-192).", ""), FLUJO)
        self.assertTrue(any("no dice si está probada" in e for e in mod.comprobar()))

    def test_job_de_una_seccion_que_no_existe(self):
        flujo = FLUJO + '          - seccion: "Linux — Tres"\n            entorno: "tres:latest"\n'
        mod = cargar(self.raiz, GUIA, flujo)
        self.assertTrue(any("«Linux — Tres», que no es una sección" in e for e in mod.comprobar()))

    def test_dos_bloques_no_valen(self):
        guia = GUIA.replace("sudo instalar cosas\n```", "sudo instalar cosas\n```\n\n```bash\nmas\n```")
        mod = cargar(self.raiz, guia, FLUJO)
        self.assertTrue(any("exactamente un bloque" in e for e in mod.comprobar()))

    def test_guion_lleva_el_bloque_tal_cual_y_la_build(self):
        mod = cargar(self.raiz, GUIA, FLUJO)
        g = mod.guion("Linux — Uno")
        self.assertIn("\nsudo instalar cosas\n", g)
        self.assertIn("python3 scripts/build.py --no-run\n", g)
        self.assertIn("export PORTIX_EXIGIR_FIRMA=1", g)
        for a in mod.ARTEFACTOS:
            self.assertIn(f'test -s "{a}"', g)
        r = subprocess.run(["sh", "-n"], input=g, text=True, capture_output=True)
        self.assertEqual(r.returncode, 0, r.stderr)

    def test_guion_de_seccion_inexistente(self):
        mod = cargar(self.raiz, GUIA, FLUJO)
        with self.assertRaises(SystemExit):
            mod.guion("Linux — Nada")

    def test_la_guia_real_cumple(self):
        spec = importlib.util.spec_from_file_location("probar_prerequisitos_real", RUTA)
        mod = importlib.util.module_from_spec(spec)
        spec.loader.exec_module(mod)
        self.assertEqual(mod.comprobar(), [])


if __name__ == "__main__":
    unittest.main()
