"""Pruebas de scripts/verificar_semantica.py (T-148): cada incoherencia tiene que fallar."""
import shutil
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import verificar_semantica as v  # noqa: E402

RAIZ = Path(__file__).resolve().parents[1]


class VerificarSemantica(unittest.TestCase):
    def setUp(self):
        self.tmp = Path(tempfile.mkdtemp())
        shutil.copytree(RAIZ / "docs" / "plan", self.tmp / "docs" / "plan")
        (self.tmp / "docs" / "historico").mkdir(parents=True)
        shutil.copy(RAIZ / "docs/historico/TICKETS.md", self.tmp / "docs/historico/TICKETS.md")
        (self.tmp / "docs/historico/VIEJO.md").write_text("# viejo\n", encoding="utf-8")
        self.doc = self.tmp / "docs" / "PRUEBA.md"
        self.estado = {t: e for t, e in v.cargar_plan(self.tmp)[0].items()}

    def tearDown(self):
        shutil.rmtree(self.tmp)

    CABECERA = "# Prueba\n\n> **Estado:** vigente · **Depende de:** — · **Revisado:** `abc1234`\n\n"

    def errores_con(self, texto, cabecera=CABECERA):
        self.doc.write_text(cabecera + texto + "\n", encoding="utf-8")
        return [e for e in v.comprobar(self.tmp) if e.startswith("docs/PRUEBA.md")]

    def cabecera(self, revisado, depende="[RFC-0011](plan/rfc/RFC-0011-documentacion.md)", estado="vigente"):
        return f"# Prueba\n\n> **Estado:** {estado} · **Depende de:** {depende} · **Revisado:** {revisado}\n\n"

    def uno(self, estado):
        return next(t for t, e in self.estado.items() if e == estado)

    def test_plan_actual_pasa(self):
        self.assertEqual(self.errores_con("Nada que ver aquí."), [])

    def test_ticket_y_rfc_inexistentes(self):
        self.assertTrue(self.errores_con("Lo arregla T-999."))
        self.assertTrue(self.errores_con("Según RFC-9999."))
        self.assertEqual(self.errores_con("Según RFC-0001 y T-050."), [])

    def test_hecho_que_no_lo_esta(self):
        listo = self.uno("Listo")
        self.assertTrue(self.errores_con(f"Ya están hechos T-050 y {listo}."))
        self.assertEqual(self.errores_con("Ya están hechos T-050…T-051."), [])

    def test_pendiente_que_ya_esta_hecho(self):
        self.assertTrue(self.errores_con("Faltan T-050 y otros."))
        self.assertTrue(self.errores_con("El texto se absorberá con T-050."))
        self.assertEqual(self.errores_con(f"Falta {self.uno('Listo')}."), [])

    def test_estado_entre_parentesis(self):
        self.assertTrue(self.errores_con("T-050 (Listo) sigue abierto."))
        self.assertEqual(self.errores_con("T-050 (Hecho)."), [])

    def test_documento_archivado_citado_como_vigente(self):
        self.assertTrue(self.errores_con("La regla está en `VIEJO.md`."))
        self.assertEqual(self.errores_con("Origen: `VIEJO.md`, archivado."), [])

    def test_documento_que_no_existe(self):
        self.assertTrue(self.errores_con("Ver `NO_EXISTE.md`."))
        self.assertEqual(self.errores_con("Ver `NO_EXISTE.md`, ya retirado."), [])

    def test_cabecera_obligatoria(self):
        self.assertTrue(self.errores_con("Texto.", cabecera="# Prueba\n\n"))
        self.assertTrue(self.errores_con("Texto.", cabecera=self.cabecera("`abc1234`", estado="quizá")))
        self.assertTrue(self.errores_con("Texto.", cabecera=self.cabecera("`abc1234`", depende="nada")))
        self.assertTrue(self.errores_con("Texto.", cabecera=self.cabecera("ayer")))
        self.assertEqual(self.errores_con("Texto.", cabecera=self.cabecera("`abc1234`")), [])

    def test_pendiente_de_un_ticket(self):
        listo, hecho = self.uno("Listo"), self.uno("Hecho")
        self.assertEqual(self.errores_con("Texto.", cabecera=self.cabecera(f"pendiente ({listo})")), [])
        self.assertTrue(self.errores_con("Texto.", cabecera=self.cabecera(f"pendiente ({hecho})")))
        self.assertTrue(self.errores_con("Texto.", cabecera=self.cabecera("pendiente (T-999)")))

    def test_commit_revisado_existe_en_un_clon_completo(self):
        git = ["git", "-C", str(self.tmp), "-c", "user.name=p", "-c", "user.email=p@p"]
        subprocess.run(git[:3] + ["init", "-q"], check=True)
        subprocess.run(git + ["commit", "-q", "--allow-empty", "-m", "base"], check=True)
        sha = subprocess.run(git[:3] + ["rev-parse", "--short", "HEAD"], capture_output=True, text=True).stdout.strip()
        self.assertEqual(self.errores_con("Texto.", cabecera=self.cabecera(f"`{sha}`")), [])
        self.assertTrue(self.errores_con("Texto.", cabecera=self.cabecera("`0123abc`")))

    def test_cita_fichero_linea(self):
        # [T-193] Una cita `fichero:línea` tiene que apuntar a un fichero y a líneas que existan.
        fuente = self.tmp / "kernel" / "src" / "fs" / "modulo.rs"
        fuente.parent.mkdir(parents=True)
        fuente.write_text("".join(f"// línea {i}\n" for i in range(1, 11)), encoding="utf-8")
        self.assertEqual(self.errores_con("El contrato está en `fs/modulo.rs:3-10` y `kernel/src/fs/modulo.rs:1`."), [])
        e = self.errores_con("Ver `fs/modulo.rs:11`.")
        self.assertEqual(len(e), 1); self.assertIn("tiene 10 líneas", e[0])
        e = self.errores_con("Ver `fs/modulo.rs:8-12`.")
        self.assertEqual(len(e), 1); self.assertIn("tiene 10 líneas", e[0])
        e = self.errores_con("Ver `fs/otro.rs:2`.")
        self.assertEqual(len(e), 1); self.assertIn("no existe", e[0])

    def test_bloques_de_codigo_se_saltan(self):
        self.assertEqual(self.errores_con("```\nT-999 en un ejemplo\n```"), [])


if __name__ == "__main__":
    unittest.main()
