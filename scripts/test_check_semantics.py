"""Pruebas de scripts/check_semantics.py (T-148): cada incoherencia tiene que fallar."""
import shutil
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import check_semantics as v  # noqa: E402

ROOT = Path(__file__).resolve().parents[1]


class VerifySemantics(unittest.TestCase):
    def setUp(self):
        self.tmp = Path(tempfile.mkdtemp())
        shutil.copytree(ROOT / "docs" / "plan", self.tmp / "docs" / "plan")
        (self.tmp / "docs" / "historico").mkdir(parents=True)
        shutil.copy(ROOT / "docs/historico/TICKETS.md", self.tmp / "docs/historico/TICKETS.md")
        (self.tmp / "docs/historico/VIEJO.md").write_text("# viejo\n", encoding="utf-8")
        self.doc = self.tmp / "docs" / "PRUEBA.md"
        self.state = {t: e for t, e in v.load_plan(self.tmp)[0].items()}

    def tearDown(self):
        shutil.rmtree(self.tmp)

    HEADER = "# Prueba\n\n> **Estado:** vigente · **Depende de:** — · **Revisado:** `abc1234`\n\n"

    def errors_with(self, text, header=HEADER):
        self.doc.write_text(header + text + "\n", encoding="utf-8")
        return [e for e in v.check(self.tmp) if e.startswith("docs/PRUEBA.md")]

    def header(self, reviewed, depends="[RFC-0011](plan/rfc/RFC-0011-documentacion.md)", state="vigente"):
        return f"# Prueba\n\n> **Estado:** {state} · **Depende de:** {depends} · **Revisado:** {reviewed}\n\n"

    def one(self, state):
        return next(t for t, e in self.state.items() if e == state)

    def test_plan_current_passes(self):
        self.assertEqual(self.errors_with("Nada que ver aquí."), [])

    def test_ticket_and_rfc_nonexistent(self):
        self.assertTrue(self.errors_with("Lo arregla T-999."))
        self.assertTrue(self.errors_with("Según RFC-9999."))
        self.assertEqual(self.errors_with("Según RFC-0001 y T-050."), [])

    def test_done_that_no_this(self):
        ready = self.one("Listo")
        self.assertTrue(self.errors_with(f"Ya están hechos T-050 y {ready}."))
        self.assertEqual(self.errors_with("Ya están hechos T-050…T-051."), [])

    def test_pending_that_already_this_done(self):
        self.assertTrue(self.errors_with("Faltan T-050 y otros."))
        self.assertTrue(self.errors_with("El texto se absorberá con T-050."))
        self.assertEqual(self.errors_with(f"Falta {self.one('Listo')}."), [])

    def test_state_between_parentheses(self):
        self.assertTrue(self.errors_with("T-050 (Listo) sigue abierto."))
        self.assertEqual(self.errors_with("T-050 (Hecho)."), [])

    def test_document_archived_cited_as_current(self):
        self.assertTrue(self.errors_with("La regla está en `VIEJO.md`."))
        self.assertEqual(self.errors_with("Origen: `VIEJO.md`, archivado."), [])

    def test_document_that_no_exists(self):
        self.assertTrue(self.errors_with("Ver `NO_EXISTE.md`."))
        self.assertEqual(self.errors_with("Ver `NO_EXISTE.md`, ya retirado."), [])

    def test_header_mandatory(self):
        self.assertTrue(self.errors_with("Texto.", header="# Prueba\n\n"))
        self.assertTrue(self.errors_with("Texto.", header=self.header("`abc1234`", state="quizá")))
        self.assertTrue(self.errors_with("Texto.", header=self.header("`abc1234`", depends="nada")))
        self.assertTrue(self.errors_with("Texto.", header=self.header("ayer")))
        self.assertEqual(self.errors_with("Texto.", header=self.header("`abc1234`")), [])

    def test_pending_of_ticket(self):
        ready, done = self.one("Listo"), self.one("Hecho")
        self.assertEqual(self.errors_with("Texto.", header=self.header(f"pendiente ({ready})")), [])
        self.assertTrue(self.errors_with("Texto.", header=self.header(f"pendiente ({done})")))
        self.assertTrue(self.errors_with("Texto.", header=self.header("pendiente (T-999)")))

    def test_commit_reviewed_exists_in_clone_full(self):
        git = ["git", "-C", str(self.tmp), "-c", "user.name=p", "-c", "user.email=p@p"]
        subprocess.run(git[:3] + ["init", "-q"], check=True)
        subprocess.run(git + ["commit", "-q", "--allow-empty", "-m", "base"], check=True)
        sha = subprocess.run(git[:3] + ["rev-parse", "--short", "HEAD"], capture_output=True, text=True).stdout.strip()
        self.assertEqual(self.errors_with("Texto.", header=self.header(f"`{sha}`")), [])
        self.assertTrue(self.errors_with("Texto.", header=self.header("`0123abc`")))

    def test_cites_file_line(self):
        # [T-193] Una cita `fichero:línea` tiene que apuntar a un fichero y a líneas que existan.
        source = self.tmp / "kernel" / "src" / "fs" / "modulo.rs"
        source.parent.mkdir(parents=True)
        source.write_text("".join(f"// línea {i}\n" for i in range(1, 11)), encoding="utf-8")
        self.assertEqual(self.errors_with("El contrato está en `fs/modulo.rs:3-10` y `kernel/src/fs/modulo.rs:1`."), [])
        e = self.errors_with("Ver `fs/modulo.rs:11`.")
        self.assertEqual(len(e), 1); self.assertIn("tiene 10 líneas", e[0])
        e = self.errors_with("Ver `fs/modulo.rs:8-12`.")
        self.assertEqual(len(e), 1); self.assertIn("tiene 10 líneas", e[0])
        e = self.errors_with("Ver `fs/otro.rs:2`.")
        self.assertEqual(len(e), 1); self.assertIn("no existe", e[0])

    def test_blocks_of_code_skip(self):
        self.assertEqual(self.errors_with("```\nT-999 en un ejemplo\n```"), [])


if __name__ == "__main__":
    unittest.main()
