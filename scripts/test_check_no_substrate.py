"""Pruebas de scripts/check_no_substrate.py (T-154): cada SIN-SUSTRATO con un ticket abierto."""
import shutil
import sys
import tempfile
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import check_no_substrate as v  # noqa: E402

ROOT = Path(__file__).resolve().parents[1]
COPY = [v.TICKETS, v.DOC]


class VerifyWithoutSubstrate(unittest.TestCase):
    def setUp(self):
        self.tmp = Path(tempfile.mkdtemp())
        for rel in COPY:
            (self.tmp / rel).parent.mkdir(parents=True, exist_ok=True)
            shutil.copy(ROOT / rel, self.tmp / rel)
        # [T-270] test_posix está partido en módulos: se copian todas sus fuentes.
        shutil.copytree(ROOT / v.SRC, self.tmp / v.SRC)

    def tearDown(self):
        shutil.rmtree(self.tmp)

    def source(self, text, times=1):
        """El fichero de test_posix (relativo a la raíz) en el que `texto` aparece al menos `veces` veces."""
        for p in v.posix_suite_sources.files(self.tmp):
            if p.read_bytes().decode("utf-8").count(text) >= times:
                return p.relative_to(self.tmp)
        self.fail(f"{text!r} no está en las fuentes de test_posix")

    def change(self, rel, old, new, times=1):
        p = self.tmp / rel
        s = p.read_bytes().decode("utf-8")
        self.assertIn(old, s)
        p.write_bytes(s.replace(old, new, times).encode("utf-8"))

    def test_repo_current_passes(self):
        self.assertEqual(v.check(self.tmp), [])

    def test_there_is_without_substrate_with_ticket(self):
        by_test, errors = v.owners(self.tmp)
        self.assertEqual(errors, [])
        self.assertGreater(len(by_test), 0)

    def test_without_ticket_fails(self):
        # La forma de antes de T-154: «SIN-SUSTRATO:» a secas.
        self.change(self.source("] SIN-SUSTRATO (T-201): "), "] SIN-SUSTRATO (T-201): ", "] SIN-SUSTRATO: ")
        self.assertTrue(any("sin ticket" in e for e in v.check(self.tmp)))

    def test_ticket_nonexistent_fails(self):
        self.change(self.source("] SIN-SUSTRATO (T-201): "), "] SIN-SUSTRATO (T-201): ", "] SIN-SUSTRATO (T-999): ")
        self.assertTrue(any("T-999 no existe" in e for e in v.check(self.tmp)))

    def test_ticket_done_fails(self):
        s = (self.tmp / v.TICKETS).read_text(encoding="utf-8")
        row = next(l for l in s.splitlines() if l.startswith("| T-201 |"))
        cells = [c.strip() for c in row.strip().strip("|").split(" | ")]
        cells[4] = "Hecho"
        self.change(v.TICKETS, row, "| " + " | ".join(cells) + " |")
        self.assertTrue(any("T-201 ya está Hecho" in e for e in v.check(self.tmp)))

    def test_tickets_different_in_same_test_fails(self):
        # La segunda línea de una prueba (la de «[valores: {}]») con otro ticket.
        import re
        everything = v.posix_suite_sources.text(self.tmp)
        n = next(n for n in re.findall(r"\[TEST (\d+)\] SIN-SUSTRATO \(T-201\)", everything)
                 if everything.count(f"[TEST {n}] SIN-SUSTRATO (T-201)") == 2)
        old = f"[TEST {n}] SIN-SUSTRATO (T-201)"
        rel = self.source(old, times=2)
        s = (self.tmp / rel).read_bytes().decode("utf-8")
        j = s.index(old, s.index(old) + 1)
        s = s[:j] + f"[TEST {n}] SIN-SUSTRATO (T-202)" + s[j + len(old):]
        (self.tmp / rel).write_bytes(s.encode("utf-8"))
        self.assertTrue(any(f"TEST {n}: sus líneas citan tickets distintos" in e for e in v.check(self.tmp)))

    def test_tally_of_doc_stale_fails(self):
        n = v.tally_doc(self.tmp)
        self.change(v.DOC, f"| `SIN-SUSTRATO` | {n} |", f"| `SIN-SUSTRATO` | {n + 1} |")
        self.assertTrue(any("la tabla dice" in e for e in v.check(self.tmp)))


if __name__ == "__main__":
    unittest.main()
