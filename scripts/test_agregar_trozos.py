"""Pruebas de scripts/agregar_trozos.py (la certificación de la suite en trozos)."""
import io
import json
import os
import sys
import tempfile
import unittest
from contextlib import redirect_stdout

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import agregar_trozos as ag  # noqa: E402


class AgregarTrozos(unittest.TestCase):
    def setUp(self):
        self.trozos = ag.cargar_trozos()
        self.dir = tempfile.TemporaryDirectory()

    def tearDown(self):
        self.dir.cleanup()

    def _json(self, trozo, comprobaciones, modo="trozo"):
        ruta = os.path.join(self.dir.name, f"{trozo}.json")
        with open(ruta, "w", encoding="utf-8") as f:
            json.dump({"modo": modo, "trozo": trozo, "total": len(comprobaciones),
                       "pasan": sum(ok for _, ok in comprobaciones), "omitidas": 0,
                       "comprobaciones": [{"nombre": n, "ok": ok, "seccion": ""} for n, ok in comprobaciones]}, f)
        return ruta

    def _todos(self, extra=None):
        """Un JSON por trozo: cada uno con su comprobación propia y el cierre común."""
        rutas = []
        for t in sorted(self.trozos):
            comp = [(f"propia de {t}", True), ("cierre común", True)]
            comp += (extra or {}).get(t, [])
            rutas.append(self._json(t, comp))
        return rutas

    def _agregar(self, rutas, esperadas):
        with redirect_stdout(io.StringIO()) as salida:
            ok = ag.agregar(rutas, esperadas, self.trozos)
        return ok, salida.getvalue()

    def test_rapida_del_runner(self):
        with redirect_stdout(io.StringIO()):
            self.assertTrue(ag.comprobar_rapida())

    def test_reparto_del_runner(self):
        with redirect_stdout(io.StringIO()):
            self.assertTrue(ag.comprobar_reparto(self.trozos))

    def test_certifica_con_todos_y_el_total_exacto(self):
        ok, out = self._agregar(self._todos(), len(self.trozos) + 1)
        self.assertTrue(ok, out)
        self.assertIn("CERTIFICA", out)

    def test_total_distinto_no_certifica(self):
        ok, out = self._agregar(self._todos(), len(self.trozos) + 2)
        self.assertFalse(ok)
        self.assertIn("NO CERTIFICA", out)

    def test_falta_un_trozo(self):
        rutas = self._todos()[1:]
        ok, out = self._agregar(rutas, len(self.trozos))
        self.assertFalse(ok)
        self.assertIn("faltan trozos", out)

    def test_comun_que_falla_en_un_solo_trozo(self):
        uno = sorted(self.trozos)[0]
        rutas = self._todos()
        rutas[0] = self._json(uno, [(f"propia de {uno}", True), ("cierre común", False)])
        ok, out = self._agregar(rutas, len(self.trozos) + 1)
        self.assertFalse(ok)
        self.assertIn("cierre común", out)

    def test_trozo_repetido_o_de_otro_modo(self):
        rutas = self._todos()
        rutas.append(rutas[0])
        ok, out = self._agregar(rutas, len(self.trozos) + 1)
        self.assertFalse(ok)
        self.assertIn("ya venía", out)
        rutas = self._todos()
        rutas[0] = self._json(sorted(self.trozos)[0], [("x", True)], modo="completa")
        ok, out = self._agregar(rutas, len(self.trozos) + 1)
        self.assertFalse(ok)
        self.assertIn("no es un trozo válido", out)


if __name__ == "__main__":
    unittest.main()
