"""Pruebas de scripts/check_state.py (T-054): cada desvío respecto a docs/estado.json falla."""
import json
import shutil
import sys
import tempfile
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import check_state as v  # noqa: E402

ROOT = Path(__file__).resolve().parents[1]
COPY = ["readme.md", "ROADMAP.md", "CHANGELOG.md", "docs/index.mdx", "docs/estado.json",
          "docs/plan/PLAN_MAESTRO.md", "kernel/src/version.rs", "docs/BUILD.md"]


class VerifyState(unittest.TestCase):
    def setUp(self):
        self.tmp = Path(tempfile.mkdtemp())
        for rel in COPY:
            (self.tmp / rel).parent.mkdir(parents=True, exist_ok=True)
            shutil.copy(ROOT / rel, self.tmp / rel)

    def tearDown(self):
        shutil.rmtree(self.tmp)

    def change(self, rel, old, new):
        p = self.tmp / rel
        s = p.read_text(encoding="utf-8")
        self.assertIn(old, s)
        p.write_text(s.replace(old, new, 1), encoding="utf-8")

    def state(self):
        return json.loads((self.tmp / "docs/estado.json").read_text(encoding="utf-8"))

    def test_repo_current_passes(self):
        self.assertEqual(v.check(self.tmp), [])

    def test_version_of_readme(self):
        pub = self.state()["version_published"]
        self.change("readme.md", f"badge/versión-v{pub}-", "badge/versión-v9.9.9-")
        self.assertTrue(any("insignia" in e for e in v.check(self.tmp)))

    def test_total_of_readme(self):
        e = self.state()["certification"]
        t = e["total"]
        self.change("readme.md", f"**{t}/{t}/{e['failures']}**", "**1/1/0**")
        self.assertTrue(any("readme.md" in x and "Estado ahora" in x for x in v.check(self.tmp)))

    def test_stage_of_roadmap(self):
        stage = self.state()["current_stage"]
        self.change("ROADMAP.md", f"**etapa en curso:** {stage} ", "**etapa en curso:** Z ")
        self.assertTrue(any("ROADMAP.md" in e for e in v.check(self.tmp)))

    def test_total_in_state_different_of_changelog(self):
        e = self.state()
        # Un total que la cabecera no puede citar: con «+ 1» la prueba dependía de
        # que ese número no fuera el de una certificación anterior (3112 + 1 = 3113 lo es).
        e["certification"]["total"] = 999_999
        (self.tmp / "docs/estado.json").write_text(json.dumps(e), encoding="utf-8")
        self.assertTrue(any("CHANGELOG.md" in x for x in v.check(self.tmp)))

    def test_total_old_in_document_current(self):
        p = self.tmp / "docs/BUILD.md"
        p.write_text(p.read_text(encoding="utf-8") + "\nCertificado 3860/3860.\n", encoding="utf-8")
        self.assertTrue(any("docs/BUILD.md" in e and "3860/3860" in e for e in v.check(self.tmp)))

    def test_history_of_rfc_allows_totals_old(self):
        rfc = self.tmp / "docs/plan/rfc/RFC-9999-prueba.md"
        rfc.parent.mkdir(parents=True, exist_ok=True)
        rfc.write_text("# RFC\n\n## Historial\n\n| Commit | Qué |\n|---|---|\n"
                       "| `abc1234` | certificado 1234/1234/0 |\n", encoding="utf-8")
        self.assertEqual(v.check(self.tmp), [])
        rfc.write_text("# RFC\n\n## Decisión\n\n| a | 1234/1234/0 |\n\n## Historial\n\n"
                       "| `abc1234` | certificado 1234/1234/0 |\n", encoding="utf-8")
        errors = v.check(self.tmp)
        self.assertEqual(len(errors), 1)
        self.assertIn("RFC-9999-prueba.md:5", errors[0])

    def test_total_with_its_run_does_not_age(self):
        p = self.tmp / "docs/BUILD.md"
        p.write_text(p.read_text(encoding="utf-8") + "\nParte 1 certificada con 1234/1234/0 en la run 99.\n",
                     encoding="utf-8")
        self.assertEqual(v.check(self.tmp), [])
        p.write_text(p.read_text(encoding="utf-8") + "\nHoy pasan 1234/1234/0.\n", encoding="utf-8")
        errors = v.check(self.tmp)
        self.assertEqual(len(errors), 1)
        self.assertIn("1234/1234", errors[0])

    def put_version(self, version):
        import re
        p = self.tmp / "kernel/src/version.rs"
        s, n = re.subn(r'PORTIX_VERSION: &str = "[^"]*"', f'PORTIX_VERSION: &str = "{version}"', p.read_text(encoding="utf-8"))
        self.assertEqual(n, 1)
        p.write_text(s, encoding="utf-8")

    def test_version_of_code(self):
        self.put_version("7.0.0")
        self.assertTrue(any("version.rs" in e for e in v.check(self.tmp)))

    def test_prereleases_of_code(self):
        """T-232: el código puede llevar la publicada, la de desarrollo o una preversión de ésta."""
        e = self.state()
        pub, dev = e["version_published"], e["version_in_development"]
        for good in (pub, dev, f"{dev}-alpha.1", f"{dev}-alpha.12", f"{dev}-rc.2"):
            self.put_version(good)
            self.assertFalse([x for x in v.check(self.tmp) if "version.rs" in x], good)
        for bad in (f"{pub}-alpha.1", f"{dev}-beta.1", f"{dev}-alpha", "7.0.0-alpha.1"):
            self.put_version(bad)
            self.assertTrue(any("version.rs" in x for x in v.check(self.tmp)), bad)

    def test_stage_of_plan(self):
        # Una etapa futura marcada «en curso» (la primera «aprobado, en espera», B).
        self.change("docs/plan/PLAN_MAESTRO.md", "| aprobado, en espera |", "| en curso |")
        self.assertTrue(any("PLAN_MAESTRO" in e for e in v.check(self.tmp)))


if __name__ == "__main__":
    unittest.main()
