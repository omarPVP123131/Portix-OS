"""Pruebas de scripts/merge_chunks.py (la certificación de la suite en trozos)."""
import io
import json
import os
import sys
import tempfile
import unittest
from contextlib import redirect_stdout

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import merge_chunks as ag  # noqa: E402


class AggregateChunks(unittest.TestCase):
    def setUp(self):
        self.chunks = ag.load_chunks()
        self.dir = tempfile.TemporaryDirectory()

    def tearDown(self):
        self.dir.cleanup()

    def _json(self, chunk, checks, mode="trozo"):
        path = os.path.join(self.dir.name, f"{chunk}.json")
        with open(path, "w", encoding="utf-8") as f:
            json.dump({"modo": mode, "trozo": chunk, "total": len(checks),
                       "pasan": sum(ok for _, ok in checks), "omitidas": 0,
                       "comprobaciones": [{"nombre": n, "ok": ok, "seccion": ""} for n, ok in checks]}, f)
        return path

    def _all(self, extra=None):
        """Un JSON por trozo: cada uno con su comprobación propia y el cierre común."""
        paths = []
        for t in sorted(self.chunks):
            comp = [(f"propia de {t}", True), ("cierre común", True)]
            comp += (extra or {}).get(t, [])
            paths.append(self._json(t, comp))
        return paths

    def _aggregate(self, paths, expected):
        with redirect_stdout(io.StringIO()) as output:
            ok = ag.aggregate(paths, expected, self.chunks)
        return ok, output.getvalue()

    def test_quick_of_runner(self):
        with redirect_stdout(io.StringIO()):
            self.assertTrue(ag.check_quick())

    def test_split_of_runner(self):
        with redirect_stdout(io.StringIO()):
            self.assertTrue(ag.check_split(self.chunks))

    def test_certifies_with_all_and_total_exact(self):
        ok, out = self._aggregate(self._all(), len(self.chunks) + 1)
        self.assertTrue(ok, out)
        self.assertIn("CERTIFICA", out)

    def test_total_different_no_certifies(self):
        ok, out = self._aggregate(self._all(), len(self.chunks) + 2)
        self.assertFalse(ok)
        self.assertIn("NO CERTIFICA", out)

    def test_missing_chunk(self):
        paths = self._all()[1:]
        ok, out = self._aggregate(paths, len(self.chunks))
        self.assertFalse(ok)
        self.assertIn("faltan trozos", out)

    def test_common_that_fails_in_only_chunk(self):
        one = sorted(self.chunks)[0]
        paths = self._all()
        paths[0] = self._json(one, [(f"propia de {one}", True), ("cierre común", False)])
        ok, out = self._aggregate(paths, len(self.chunks) + 1)
        self.assertFalse(ok)
        self.assertIn("cierre común", out)

    def test_chunk_repeated_or_of_other_mode(self):
        paths = self._all()
        paths.append(paths[0])
        ok, out = self._aggregate(paths, len(self.chunks) + 1)
        self.assertFalse(ok)
        self.assertIn("ya venía", out)
        paths = self._all()
        paths[0] = self._json(sorted(self.chunks)[0], [("x", True)], mode="completa")
        ok, out = self._aggregate(paths, len(self.chunks) + 1)
        self.assertFalse(ok)
        self.assertIn("no es un trozo válido", out)


if __name__ == "__main__":
    unittest.main()
