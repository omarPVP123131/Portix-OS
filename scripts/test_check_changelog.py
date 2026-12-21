#!/usr/bin/env python3
"""Controles negativos y una comparación Git real para el changelog."""
import re
import subprocess
import tempfile
import unittest
from pathlib import Path

from scripts import check_changelog as v


class Structure(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.data = (v.ROOT / "CHANGELOG.md").read_bytes()

    def test_changelog_real_passes(self):
        self.assertEqual(v.check_format(v.ROOT, self.data), [])

    def test_skip_without_publish_fails(self):
        data = self.data.replace(b"## [Sin publicar]", b"## [Sin publicar omitido]", 1)
        self.assertTrue(any("[Sin publicar]" in e for e in v.check_format(v.ROOT, data)))

    def test_date_invalid_fails(self):
        patron = "Última actualización:".encode() + rb"\s*\d{4}-\d{2}-\d{2}"
        data = re.sub(patron, "Última actualización: 2026-02-31".encode(), self.data, count=1)
        self.assertNotEqual(data, self.data)
        self.assertIn("fecha de última actualización inválida", v.check_format(v.ROOT, data))

    def test_without_date_fails(self):
        data = self.data.replace("Última actualización:".encode(), b"Fecha:", 1)
        self.assertIn("falta la fecha ISO de última actualización", v.check_format(v.ROOT, data))

    def test_change_historical_fails(self):
        data = self.data.replace(b"## [v0.1.0]", b"## [v0.1.1]", 1)
        self.assertTrue(any("tramo v1.0.0" in e for e in v.check_format(v.ROOT, data)))

    def test_v1_absent_fails(self):
        data = self.data.replace(v.MARK, b"## [v1.0.1]", 1)
        self.assertTrue(any("exactamente una entrada" in e for e in v.check_format(v.ROOT, data)))

    def test_link_broken_fails(self):
        data = self.data.replace(b"](docs/historico/TICKETS.md)", b"](archivo-que-no-existe.md)", 1)
        self.assertTrue(any("enlace local inexistente" in e for e in v.check_format(v.ROOT, data)))

    def test_link_outside_of_project_fails(self):
        data = self.data.replace(b"](docs/historico/TICKETS.md)", b"](../../fuera.md)", 1)
        self.assertTrue(any("fuera del proyecto" in e for e in v.check_format(v.ROOT, data)))

    def test_invalid_without_certification_fails(self):
        actual, legacy = self.data.split(v.MARK, 1)
        actual = actual.replace(b"no certific", b"desconocido")
        self.assertTrue(any("certificación" in e for e in v.check_format(v.ROOT, actual + v.MARK + legacy)))


class GitReal(unittest.TestCase):
    def git(self, *args):
        return subprocess.run(["git", *args], cwd=self.root, capture_output=True, check=True, text=True).stdout.strip()

    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory(prefix="portix-test-changelog-")
        self.root = Path(self.tmp.name)
        self.git("init", "--quiet")
        self.git("config", "user.name", "Prueba local")
        self.git("config", "user.email", "prueba@example.invalid")
        (self.root / "kernel").mkdir()
        (self.root / "kernel/a.rs").write_text("// base\n")
        (self.root / "CHANGELOG.md").write_bytes((v.ROOT / "CHANGELOG.md").read_bytes())
        self.git("add", ".")
        self.git("commit", "-qm", "base")
        self.base = self.git("rev-parse", "HEAD")

    def tearDown(self):
        self.tmp.cleanup()

    def test_code_without_changelog_rejected_and_updated_accepted(self):
        (self.root / "kernel/a.rs").write_text("// cambio real\n")
        self.git("add", ".")
        self.git("commit", "-qm", "sin changelog")
        self.assertTrue(any("sin actualizar CHANGELOG" in e for e in v.check_changes_git(self.root, self.base)))
        p = self.root / "CHANGELOG.md"
        p.write_bytes(p.read_bytes().replace(b"## [Sin publicar]", b"## [Sin publicar]\n\n- Cambio documentado.", 1))
        self.git("add", ".")
        self.git("commit", "-qm", "documentar")
        self.assertEqual(v.check_changes_git(self.root, self.base), [])

    def test_file_irrelevant_no_requires_entry(self):
        (self.root / "archivo-local.txt").write_text("nota\n")
        self.git("add", ".")
        self.git("commit", "-qm", "nota")
        self.assertEqual(v.check_changes_git(self.root, self.base), [])

    def test_base_invalid_rejected(self):
        self.assertTrue(v.check_changes_git(self.root, "HEAD;echo-mal"))


if __name__ == "__main__":
    unittest.main()
