#!/usr/bin/env python3
"""Pruebas de check_prerequisites.py (T-192): la guía y la matriz del job dicen lo mismo."""
import importlib.util
import subprocess
import tempfile
import unittest
from pathlib import Path

PATH = Path(__file__).resolve().parent / "check_prerequisites.py"

GUIDE = """# Guía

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

FLOW = """jobs:
  linux:
    strategy:
      matrix:
        include:
          - section: "Linux — Uno"
            environment: "uno:latest"
          - section: "Linux — Uno"
            environment: "uno:viejo"
"""


def load(root: Path, guide: str, flow: str):
    (root / "PREREQUISITES.md").write_text(guide, encoding="utf-8")
    (root / "platforms.yml").write_text(flow, encoding="utf-8")
    spec = importlib.util.spec_from_file_location("probar_prerequisitos_prueba", PATH)
    mod = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(mod)
    mod.GUIDE = root / "PREREQUISITES.md"
    mod.FLOW = root / "platforms.yml"
    return mod


class Prerequisites(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory()
        self.root = Path(self.tmp.name)

    def tearDown(self):
        self.tmp.cleanup()

    def test_consistent(self):
        mod = load(self.root, GUIDE, FLOW)
        self.assertEqual(mod.check(), [])
        self.assertEqual(mod.matrix(), {"Linux — Uno": ["uno:latest", "uno:viejo"]})
        self.assertEqual(list(mod.sections(GUIDE)), ["Linux — Uno", "Linux — Dos"])

    def test_tested_without_job(self):
        mod = load(self.root, GUIDE, "jobs: {}\n")
        self.assertEqual(len(mod.check()), 1)
        self.assertIn("no la prueba", mod.check()[0])

    def test_without_try_with_job(self):
        flow = FLOW + '          - section: "Linux — Dos"\n            environment: "dos:latest"\n'
        mod = load(self.root, GUIDE, flow)
        self.assertTrue(any("la guía dice que no" in e for e in mod.check()))

    def test_without_state(self):
        mod = load(self.root, GUIDE.replace("> **Sin probar** (T-192).", ""), FLOW)
        self.assertTrue(any("no dice si está probada" in e for e in mod.check()))

    def test_job_of_section_that_no_exists(self):
        flow = FLOW + '          - section: "Linux — Tres"\n            environment: "tres:latest"\n'
        mod = load(self.root, GUIDE, flow)
        self.assertTrue(any("«Linux — Tres», que no es una sección" in e for e in mod.check()))

    def test_two_blocks_no_are_valid(self):
        guide = GUIDE.replace("sudo instalar cosas\n```", "sudo instalar cosas\n```\n\n```bash\nmas\n```")
        mod = load(self.root, guide, FLOW)
        self.assertTrue(any("exactamente un bloque" in e for e in mod.check()))

    def test_script_carries_block_as_is_which_and_build(self):
        mod = load(self.root, GUIDE, FLOW)
        g = mod.script("Linux — Uno")
        self.assertIn("\nsudo instalar cosas\n", g)
        self.assertIn("python3 scripts/build.py --no-run\n", g)
        self.assertIn("export PORTIX_REQUIRE_SIGNATURE=1", g)
        for a in mod.ARTIFACTS:
            self.assertIn(f'test -s "{a}"', g)
        r = subprocess.run(["sh", "-n"], input=g, text=True, capture_output=True)
        self.assertEqual(r.returncode, 0, r.stderr)

    def test_script_of_section_nonexistent(self):
        mod = load(self.root, GUIDE, FLOW)
        with self.assertRaises(SystemExit):
            mod.script("Linux — Nada")

    def test_guide_real_meets(self):
        spec = importlib.util.spec_from_file_location("probar_prerequisitos_real", PATH)
        mod = importlib.util.module_from_spec(spec)
        spec.loader.exec_module(mod)
        self.assertEqual(mod.check(), [])


if __name__ == "__main__":
    unittest.main()
