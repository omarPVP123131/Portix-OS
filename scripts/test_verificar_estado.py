"""Pruebas de scripts/verificar_estado.py (T-054): cada desvío respecto a docs/estado.json falla."""
import json
import shutil
import sys
import tempfile
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import verificar_estado as v  # noqa: E402

RAIZ = Path(__file__).resolve().parents[1]
COPIAR = ["readme.md", "ROADMAP.md", "CHANGELOG.md", "docs/index.mdx", "docs/estado.json",
          "docs/plan/PLAN_MAESTRO.md", "kernel/src/version.rs", "docs/BUILD.md"]


class VerificarEstado(unittest.TestCase):
    def setUp(self):
        self.tmp = Path(tempfile.mkdtemp())
        for rel in COPIAR:
            (self.tmp / rel).parent.mkdir(parents=True, exist_ok=True)
            shutil.copy(RAIZ / rel, self.tmp / rel)

    def tearDown(self):
        shutil.rmtree(self.tmp)

    def cambiar(self, rel, viejo, nuevo):
        p = self.tmp / rel
        s = p.read_text(encoding="utf-8")
        self.assertIn(viejo, s)
        p.write_text(s.replace(viejo, nuevo, 1), encoding="utf-8")

    def estado(self):
        return json.loads((self.tmp / "docs/estado.json").read_text(encoding="utf-8"))

    def test_repo_actual_pasa(self):
        self.assertEqual(v.comprobar(self.tmp), [])

    def test_version_del_readme(self):
        pub = self.estado()["version_publicada"]
        self.cambiar("readme.md", f"badge/versión-v{pub}-", "badge/versión-v9.9.9-")
        self.assertTrue(any("insignia" in e for e in v.comprobar(self.tmp)))

    def test_total_del_readme(self):
        e = self.estado()["certificacion"]
        t = e["total"]
        self.cambiar("readme.md", f"**{t}/{t}/{e['fallos']}**", "**1/1/0**")
        self.assertTrue(any("readme.md" in x and "Estado ahora" in x for x in v.comprobar(self.tmp)))

    def test_etapa_del_roadmap(self):
        etapa = self.estado()["etapa_en_curso"]
        self.cambiar("ROADMAP.md", f"**etapa en curso:** {etapa} ", "**etapa en curso:** Z ")
        self.assertTrue(any("ROADMAP.md" in e for e in v.comprobar(self.tmp)))

    def test_total_en_estado_distinto_del_changelog(self):
        e = self.estado()
        # Un total que la cabecera no puede citar: con «+ 1» la prueba dependía de
        # que ese número no fuera el de una certificación anterior (3112 + 1 = 3113 lo es).
        e["certificacion"]["total"] = 999_999
        (self.tmp / "docs/estado.json").write_text(json.dumps(e), encoding="utf-8")
        self.assertTrue(any("CHANGELOG.md" in x for x in v.comprobar(self.tmp)))

    def test_total_viejo_en_un_documento_vigente(self):
        p = self.tmp / "docs/BUILD.md"
        p.write_text(p.read_text(encoding="utf-8") + "\nCertificado 3860/3860.\n", encoding="utf-8")
        self.assertTrue(any("docs/BUILD.md" in e and "3860/3860" in e for e in v.comprobar(self.tmp)))

    def test_historial_de_rfc_admite_totales_viejos(self):
        rfc = self.tmp / "docs/plan/rfc/RFC-9999-prueba.md"
        rfc.parent.mkdir(parents=True, exist_ok=True)
        rfc.write_text("# RFC\n\n## Historial\n\n| Commit | Qué |\n|---|---|\n"
                       "| `abc1234` | certificado 1234/1234/0 |\n", encoding="utf-8")
        self.assertEqual(v.comprobar(self.tmp), [])
        rfc.write_text("# RFC\n\n## Decisión\n\n| a | 1234/1234/0 |\n\n## Historial\n\n"
                       "| `abc1234` | certificado 1234/1234/0 |\n", encoding="utf-8")
        errores = v.comprobar(self.tmp)
        self.assertEqual(len(errores), 1)
        self.assertIn("RFC-9999-prueba.md:5", errores[0])

    def test_total_with_its_run_does_not_age(self):
        p = self.tmp / "docs/BUILD.md"
        p.write_text(p.read_text(encoding="utf-8") + "\nParte 1 certificada con 1234/1234/0 en la run 99.\n",
                     encoding="utf-8")
        self.assertEqual(v.comprobar(self.tmp), [])
        p.write_text(p.read_text(encoding="utf-8") + "\nHoy pasan 1234/1234/0.\n", encoding="utf-8")
        errores = v.comprobar(self.tmp)
        self.assertEqual(len(errores), 1)
        self.assertIn("1234/1234", errores[0])

    def poner_version(self, version):
        import re
        p = self.tmp / "kernel/src/version.rs"
        s, n = re.subn(r'PORTIX_VERSION: &str = "[^"]*"', f'PORTIX_VERSION: &str = "{version}"', p.read_text(encoding="utf-8"))
        self.assertEqual(n, 1)
        p.write_text(s, encoding="utf-8")

    def test_version_del_codigo(self):
        self.poner_version("7.0.0")
        self.assertTrue(any("version.rs" in e for e in v.comprobar(self.tmp)))

    def test_preversiones_del_codigo(self):
        """T-232: el código puede llevar la publicada, la de desarrollo o una preversión de ésta."""
        e = self.estado()
        pub, dev = e["version_publicada"], e["version_en_desarrollo"]
        for buena in (pub, dev, f"{dev}-alpha.1", f"{dev}-alpha.12", f"{dev}-rc.2"):
            self.poner_version(buena)
            self.assertFalse([x for x in v.comprobar(self.tmp) if "version.rs" in x], buena)
        for mala in (f"{pub}-alpha.1", f"{dev}-beta.1", f"{dev}-alpha", "7.0.0-alpha.1"):
            self.poner_version(mala)
            self.assertTrue(any("version.rs" in x for x in v.comprobar(self.tmp)), mala)

    def test_etapa_del_plan(self):
        # Una etapa futura marcada «en curso» (la primera «aprobado, en espera», B).
        self.cambiar("docs/plan/PLAN_MAESTRO.md", "| aprobado, en espera |", "| en curso |")
        self.assertTrue(any("PLAN_MAESTRO" in e for e in v.comprobar(self.tmp)))


if __name__ == "__main__":
    unittest.main()
