"""Pruebas de scripts/c_rules.py (RFC-0024, regla 10; T-217).

Cada regla con un caso que falla y otro que pasa, sobre un árbol git temporal, y el repo real
sin fallos fuera de lo admitido.
"""
from __future__ import annotations

import shutil
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import c_rules as rc  # noqa: E402


class Rules(unittest.TestCase):
    def setUp(self):
        self.tmp = Path(tempfile.mkdtemp())
        subprocess.run(["git", "init", "-q", str(self.tmp)], check=True)

    def tearDown(self):
        shutil.rmtree(self.tmp, ignore_errors=True)

    def measure(self, rel: str, text: str) -> list[tuple[int, str]]:
        p = self.tmp / rel
        p.parent.mkdir(parents=True, exist_ok=True)
        p.write_text(text, encoding="utf-8")
        subprocess.run(["git", "add", rel], cwd=self.tmp, check=True)
        return [(f.line, f.rule) for f in rc.measure(self.tmp)[1] if f.file == rel]

    def test_gets_and_strcpy_fail_with_its_line(self):
        r = self.measure("userland/a.c", "#include <stdio.h>\nvoid f(char *d) {\n  gets(d);\n  strcpy(d, \"x\");\n}\n")
        self.assertEqual(r, [(3, "cadena-sin-limite"), (4, "cadena-sin-limite")])

    def test_snprintf_and_strncpy_with_terminator_pass(self):
        r = self.measure("userland/a.c", "void f(char *d, const char *s) {\n  char b[8];\n"
                       "  snprintf(b, sizeof b, \"%s\", s);\n  strncpy(d, s, 7);\n  d[7] = '\\0';\n}\n")
        self.assertEqual(r, [])

    def test_strncpy_without_terminator_fails(self):
        r = self.measure("userland/a.c", "void f(char *d, const char *s) {\n  strncpy(d, s, 7);\n}\n")
        self.assertEqual(r, [(2, "cadena-sin-limite")])

    def test_scanf_with_s_without_width_fails_and_with_width_passes(self):
        r = self.measure("userland/a.c", "void f(char *b) {\n  scanf(\"%s\", b);\n  scanf(\"%15s\", b);\n}\n")
        self.assertEqual(r, [(2, "cadena-sin-limite")])

    def test_of_comments_and_strings_no_count(self):
        r = self.measure("userland/a.c", "/* strcpy(a, b); long long x; */\n// gets(b);\n"
                       "const char *m = \"usa strcpy( y short\";\n")
        self.assertEqual(r, [])

    def test_malloc_without_check_nor_free_fails(self):
        r = self.measure("userland/a.c", "#include <stdlib.h>\nvoid f(void) {\n  char *p = malloc(8);\n  p[0] = 1;\n}\n")
        self.assertEqual(r, [(3, "malloc-sin-comprobar"), (3, "malloc-sin-free")])

    def test_malloc_checked_and_released_passes(self):
        r = self.measure("userland/a.c", "#include <stdlib.h>\nint f(void) {\n  char *p = malloc(8);\n"
                       "  if (!p) return -1;\n  p[0] = 1;\n  free(p);\n  return 0;\n}\n"
                       "char *g(void) {\n  char *q;\n  if (!(q = calloc(1, 4))) return 0;\n  return q;\n}\n")
        self.assertEqual(r, [])

    def test_free_of_other_function_no_is_valid_for_local(self):
        r = self.measure("userland/a.c", "#include <stdlib.h>\nvoid f(void) {\n  char *p = malloc(8);\n"
                       "  if (p == NULL) return;\n}\nvoid g(char *p) { free(p); }\n")
        self.assertEqual(r, [(3, "malloc-sin-free")])

    def test_global_searches_in_file(self):
        r = self.measure("userland/a.c", "#include <stdlib.h>\nstatic char *b;\nvoid f(void) { b = malloc(8); }\n"
                       "int main(void) { f(); if (b) free(b); return 0; }\n")
        self.assertEqual(r, [])

    def test_header_without_guard_fails_and_with_guard_passes(self):
        self.assertEqual(self.measure("userland/a.h", "int f(void);\n"), [(1, "cabecera-sin-guarda")])
        self.assertEqual(self.measure("userland/b.h", "/* x */\n#ifndef B_H\n#define B_H\nint g(void);\n#endif\n"), [])
        self.assertEqual(self.measure("userland/c.h", "#pragma once\nint h(void);\n"), [])

    def test_types_of_width_variable_fail_and_conversions_no(self):
        r = self.measure("userland/a.c", "#include <stdint.h>\nstatic unsigned long n;\nlong long f(short s) {\n"
                       "  int64_t x = (long long)s + sizeof(unsigned long);\n  long r = 0;\n  return x + r;\n}\n")
        self.assertEqual(r, [(2, "tipo-de-ancho-variable"), (3, "tipo-de-ancho-variable"),
                             (3, "tipo-de-ancho-variable")])

    def test_outside_no_measures_and_third_party_no_does_fail(self):
        self.assertEqual(self.measure("legacy/x.c", "void f(char *d) { gets(d); }\n"), [])
        self.assertEqual(self.measure("userland/linux-gui/x.c", "void f(char *d) { gets(d); }\n"),
                         [(1, "cadena-sin-limite")])
        failures = rc.measure(self.tmp)[1]
        self.assertTrue(all(rc.allowed(f) for f in failures if f.file.startswith("userland/linux-gui/")))

    def test_exception_that_already_no_does_missing_fails(self):
        self.measure("userland/a.c", "int x;\n")
        self.assertTrue(rc.check_exceptions(self.tmp))


class RepoReal(unittest.TestCase):
    def test_repo_no_has_failures_outside_of_allowed(self):
        fs, failures = rc.measure()
        self.assertTrue(fs, "no hay ficheros C que medir")
        bad = [str(f) for f in failures if not rc.allowed(f)]
        self.assertEqual(bad, [])
        self.assertEqual(rc.check_exceptions(failures=failures), [])


if __name__ == "__main__":
    unittest.main()
