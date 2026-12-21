"""Pruebas de scripts/verificar_sin_sustrato.py (T-154): cada SIN-SUSTRATO con un ticket abierto."""
import shutil
import sys
import tempfile
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import verificar_sin_sustrato as v  # noqa: E402

RAIZ = Path(__file__).resolve().parents[1]
COPIAR = [v.TICKETS, v.DOC]


class VerificarSinSustrato(unittest.TestCase):
    def setUp(self):
        self.tmp = Path(tempfile.mkdtemp())
        for rel in COPIAR:
            (self.tmp / rel).parent.mkdir(parents=True, exist_ok=True)
            shutil.copy(RAIZ / rel, self.tmp / rel)
        # [T-270] test_posix está partido en módulos: se copian todas sus fuentes.
        shutil.copytree(RAIZ / v.SRC, self.tmp / v.SRC)

    def tearDown(self):
        shutil.rmtree(self.tmp)

    def fuente(self, texto, veces=1):
        """El fichero de test_posix (relativo a la raíz) en el que `texto` aparece al menos `veces` veces."""
        for p in v.posix_suite_sources.files(self.tmp):
            if p.read_bytes().decode("utf-8").count(texto) >= veces:
                return p.relative_to(self.tmp)
        self.fail(f"{texto!r} no está en las fuentes de test_posix")

    def cambiar(self, rel, viejo, nuevo, veces=1):
        p = self.tmp / rel
        s = p.read_bytes().decode("utf-8")
        self.assertIn(viejo, s)
        p.write_bytes(s.replace(viejo, nuevo, veces).encode("utf-8"))

    def test_repo_actual_pasa(self):
        self.assertEqual(v.comprobar(self.tmp), [])

    def test_hay_sin_sustrato_con_ticket(self):
        por_test, errores = v.duenos(self.tmp)
        self.assertEqual(errores, [])
        self.assertGreater(len(por_test), 0)

    def test_sin_ticket_falla(self):
        # La forma de antes de T-154: «SIN-SUSTRATO:» a secas.
        self.cambiar(self.fuente("] SIN-SUSTRATO (T-201): "), "] SIN-SUSTRATO (T-201): ", "] SIN-SUSTRATO: ")
        self.assertTrue(any("sin ticket" in e for e in v.comprobar(self.tmp)))

    def test_ticket_inexistente_falla(self):
        self.cambiar(self.fuente("] SIN-SUSTRATO (T-201): "), "] SIN-SUSTRATO (T-201): ", "] SIN-SUSTRATO (T-999): ")
        self.assertTrue(any("T-999 no existe" in e for e in v.comprobar(self.tmp)))

    def test_ticket_hecho_falla(self):
        s = (self.tmp / v.TICKETS).read_text(encoding="utf-8")
        fila = next(l for l in s.splitlines() if l.startswith("| T-201 |"))
        celdas = [c.strip() for c in fila.strip().strip("|").split(" | ")]
        celdas[4] = "Hecho"
        self.cambiar(v.TICKETS, fila, "| " + " | ".join(celdas) + " |")
        self.assertTrue(any("T-201 ya está Hecho" in e for e in v.comprobar(self.tmp)))

    def test_tickets_distintos_en_la_misma_prueba_falla(self):
        # La segunda línea de una prueba (la de «[valores: {}]») con otro ticket.
        import re
        todo = v.posix_suite_sources.text(self.tmp)
        n = next(n for n in re.findall(r"\[TEST (\d+)\] SIN-SUSTRATO \(T-201\)", todo)
                 if todo.count(f"[TEST {n}] SIN-SUSTRATO (T-201)") == 2)
        viejo = f"[TEST {n}] SIN-SUSTRATO (T-201)"
        rel = self.fuente(viejo, veces=2)
        s = (self.tmp / rel).read_bytes().decode("utf-8")
        j = s.index(viejo, s.index(viejo) + 1)
        s = s[:j] + f"[TEST {n}] SIN-SUSTRATO (T-202)" + s[j + len(viejo):]
        (self.tmp / rel).write_bytes(s.encode("utf-8"))
        self.assertTrue(any(f"TEST {n}: sus líneas citan tickets distintos" in e for e in v.comprobar(self.tmp)))

    def test_recuento_del_doc_desfasado_falla(self):
        n = v.recuento_doc(self.tmp)
        self.cambiar(v.DOC, f"| `SIN-SUSTRATO` | {n} |", f"| `SIN-SUSTRATO` | {n + 1} |")
        self.assertTrue(any("la tabla dice" in e for e in v.comprobar(self.tmp)))


if __name__ == "__main__":
    unittest.main()
