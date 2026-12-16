"""Pruebas de scripts/reglas_c.py (RFC-0024, regla 10; T-217).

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
import reglas_c as rc  # noqa: E402


class Reglas(unittest.TestCase):
    def setUp(self):
        self.tmp = Path(tempfile.mkdtemp())
        subprocess.run(["git", "init", "-q", str(self.tmp)], check=True)

    def tearDown(self):
        shutil.rmtree(self.tmp, ignore_errors=True)

    def medir(self, rel: str, texto: str) -> list[tuple[int, str]]:
        p = self.tmp / rel
        p.parent.mkdir(parents=True, exist_ok=True)
        p.write_text(texto, encoding="utf-8")
        subprocess.run(["git", "add", rel], cwd=self.tmp, check=True)
        return [(f.linea, f.regla) for f in rc.medir(self.tmp)[1] if f.fichero == rel]

    def test_gets_y_strcpy_fallan_con_su_linea(self):
        r = self.medir("userland/a.c", "#include <stdio.h>\nvoid f(char *d) {\n  gets(d);\n  strcpy(d, \"x\");\n}\n")
        self.assertEqual(r, [(3, "cadena-sin-limite"), (4, "cadena-sin-limite")])

    def test_snprintf_y_strncpy_con_terminador_pasan(self):
        r = self.medir("userland/a.c", "void f(char *d, const char *s) {\n  char b[8];\n"
                       "  snprintf(b, sizeof b, \"%s\", s);\n  strncpy(d, s, 7);\n  d[7] = '\\0';\n}\n")
        self.assertEqual(r, [])

    def test_strncpy_sin_terminador_falla(self):
        r = self.medir("userland/a.c", "void f(char *d, const char *s) {\n  strncpy(d, s, 7);\n}\n")
        self.assertEqual(r, [(2, "cadena-sin-limite")])

    def test_scanf_con_s_sin_ancho_falla_y_con_ancho_pasa(self):
        r = self.medir("userland/a.c", "void f(char *b) {\n  scanf(\"%s\", b);\n  scanf(\"%15s\", b);\n}\n")
        self.assertEqual(r, [(2, "cadena-sin-limite")])

    def test_lo_de_comentarios_y_cadenas_no_cuenta(self):
        r = self.medir("userland/a.c", "/* strcpy(a, b); long long x; */\n// gets(b);\n"
                       "const char *m = \"usa strcpy( y short\";\n")
        self.assertEqual(r, [])

    def test_malloc_sin_comprobar_ni_free_falla(self):
        r = self.medir("userland/a.c", "#include <stdlib.h>\nvoid f(void) {\n  char *p = malloc(8);\n  p[0] = 1;\n}\n")
        self.assertEqual(r, [(3, "malloc-sin-comprobar"), (3, "malloc-sin-free")])

    def test_malloc_comprobado_y_liberado_pasa(self):
        r = self.medir("userland/a.c", "#include <stdlib.h>\nint f(void) {\n  char *p = malloc(8);\n"
                       "  if (!p) return -1;\n  p[0] = 1;\n  free(p);\n  return 0;\n}\n"
                       "char *g(void) {\n  char *q;\n  if (!(q = calloc(1, 4))) return 0;\n  return q;\n}\n")
        self.assertEqual(r, [])

    def test_el_free_de_otra_funcion_no_vale_para_una_local(self):
        r = self.medir("userland/a.c", "#include <stdlib.h>\nvoid f(void) {\n  char *p = malloc(8);\n"
                       "  if (p == NULL) return;\n}\nvoid g(char *p) { free(p); }\n")
        self.assertEqual(r, [(3, "malloc-sin-free")])

    def test_global_se_busca_en_el_fichero(self):
        r = self.medir("userland/a.c", "#include <stdlib.h>\nstatic char *b;\nvoid f(void) { b = malloc(8); }\n"
                       "int main(void) { f(); if (b) free(b); return 0; }\n")
        self.assertEqual(r, [])

    def test_cabecera_sin_guarda_falla_y_con_guarda_pasa(self):
        self.assertEqual(self.medir("userland/a.h", "int f(void);\n"), [(1, "cabecera-sin-guarda")])
        self.assertEqual(self.medir("userland/b.h", "/* x */\n#ifndef B_H\n#define B_H\nint g(void);\n#endif\n"), [])
        self.assertEqual(self.medir("userland/c.h", "#pragma once\nint h(void);\n"), [])

    def test_tipos_de_ancho_variable_fallan_y_las_conversiones_no(self):
        r = self.medir("userland/a.c", "#include <stdint.h>\nstatic unsigned long n;\nlong long f(short s) {\n"
                       "  int64_t x = (long long)s + sizeof(unsigned long);\n  long r = 0;\n  return x + r;\n}\n")
        self.assertEqual(r, [(2, "tipo-de-ancho-variable"), (3, "tipo-de-ancho-variable"),
                             (3, "tipo-de-ancho-variable")])

    def test_fuera_no_se_mide_y_terceros_no_hace_fallar(self):
        self.assertEqual(self.medir("legacy/x.c", "void f(char *d) { gets(d); }\n"), [])
        self.assertEqual(self.medir("userland/linux-gui/x.c", "void f(char *d) { gets(d); }\n"),
                         [(1, "cadena-sin-limite")])
        fallos = rc.medir(self.tmp)[1]
        self.assertTrue(all(rc.admitido(f) for f in fallos if f.fichero.startswith("userland/linux-gui/")))

    def test_excepcion_que_ya_no_hace_falta_falla(self):
        self.medir("userland/a.c", "int x;\n")
        self.assertTrue(rc.comprobar_excepciones(self.tmp))


class RepoReal(unittest.TestCase):
    def test_el_repo_no_tiene_fallos_fuera_de_lo_admitido(self):
        fs, fallos = rc.medir()
        self.assertTrue(fs, "no hay ficheros C que medir")
        malos = [str(f) for f in fallos if not rc.admitido(f)]
        self.assertEqual(malos, [])
        self.assertEqual(rc.comprobar_excepciones(fallos=fallos), [])


if __name__ == "__main__":
    unittest.main()
