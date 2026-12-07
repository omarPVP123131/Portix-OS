"""Pruebas de scripts/verificar_semantica.py (T-148): cada incoherencia tiene que fallar."""
import shutil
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

    def errores_con(self, texto):
        self.doc.write_text(texto + "\n", encoding="utf-8")
        return [e for e in v.comprobar(self.tmp) if e.startswith("docs/PRUEBA.md")]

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

    def test_bloques_de_codigo_se_saltan(self):
        self.assertEqual(self.errores_con("```\nT-999 en un ejemplo\n```"), [])


if __name__ == "__main__":
    unittest.main()
