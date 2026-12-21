"""Pruebas de scripts/repo_c.py (RFC-0024, regla 9; T-216): el C del repo con -Werror."""
import shutil
import sys
import tempfile
import unittest
from pathlib import Path
from unittest import mock

sys.path.insert(0, str(Path(__file__).resolve().parent))
import repo_c as c  # noqa: E402

RAIZ = Path(__file__).resolve().parents[1]
GCC = shutil.which("gcc")
GUION_SH = "scripts/guion_prueba.sh"


class Inventario(unittest.TestCase):
    """Árbol temporal con los ficheros que el inventario y los guiones necesitan."""

    def setUp(self):
        self.tmp = Path(tempfile.mkdtemp())
        rels = {v.fichero for v in c.INVENTARIO} | set(c.GUIONES_SHELL) | set(c.GUIONES_PY)
        for rel in rels:
            (self.tmp / rel).parent.mkdir(parents=True, exist_ok=True)
            shutil.copy(RAIZ / rel, self.tmp / rel)
        # Desde T-222 ningún guion de shell compila C: las pruebas usan uno sintético con las dos
        # formas que se comprueban (el array `raw=(…)` y una orden partida con «\\»).
        self.escribir(GUION_SH, "#!/bin/bash\nCC=${CC:-gcc}\n"
                      "raw=(-O2 -static -nostdlib -Wall -Wextra -Werror)\n"
                      'compile_raw() { "$CC" "${raw[@]}" -o "build/$1" "scripts/guest_probes/$1.c"; }\n'
                      '"$CC" -O2 -Wall -Wextra -Werror -o build/a scripts/guest_probes/a.c\n')
        self.guiones = mock.patch.object(c, "GUIONES_SHELL", (GUION_SH,))
        self.guiones.start()

    def tearDown(self):
        self.guiones.stop()
        shutil.rmtree(self.tmp)

    def escribir(self, rel, texto):
        p = self.tmp / rel
        p.parent.mkdir(parents=True, exist_ok=True)
        p.write_text(texto, encoding="utf-8")

    def cambiar(self, rel, viejo, nuevo):
        p = self.tmp / rel
        s = p.read_text(encoding="utf-8")
        self.assertIn(viejo, s)
        p.write_text(s.replace(viejo, nuevo, 1), encoding="utf-8")

    def test_avisos_son_los_de_la_regla(self):
        self.assertEqual(c.AVISOS, ("-Wall", "-Wextra", "-Werror"))

    def test_arbol_copiado_cumple_sin_compilar(self):
        self.assertEqual(c.comprobar_inventario(self.tmp), [])
        self.assertEqual(c.comprobar_guiones(self.tmp), [])
        self.assertEqual(c.comprobar_guiones_py(self.tmp), [])

    def test_c_nuevo_fuera_del_inventario_falla(self):
        self.escribir("scripts/guest_probes/t999_nueva.c", "int main(void){return 0;}\n")
        e = c.comprobar_inventario(self.tmp)
        self.assertEqual(len(e), 1, e)
        self.assertIn("scripts/guest_probes/t999_nueva.c: C que no está en el inventario", e[0])

    def test_lo_de_fuera_no_cuenta(self):
        self.escribir("userland/linux-gui/terceros.c", "int x\n")        # ni compila: da igual
        self.escribir("legacy/c_archive/viejo.c", "int x\n")
        self.escribir("scripts/guest_tests/test_pcc.c", "int x\n")
        self.escribir("build/generado.c", "int x\n")
        self.assertEqual(c.comprobar_inventario(self.tmp), [])

    def test_fichero_del_inventario_borrado_falla(self):
        (self.tmp / "scripts/guest_probes/t018_futex_pi.c").unlink()
        e = c.comprobar_inventario(self.tmp)
        self.assertTrue(any("t018_futex_pi.c: está en el inventario" in x for x in e), e)

    def test_guion_shell_sin_werror_en_raw_falla(self):
        self.assertEqual(c.comprobar_guiones(self.tmp), [])
        self.cambiar(GUION_SH, "-Wall -Wextra -Werror)", ")")
        e = c.comprobar_guiones(self.tmp)
        self.assertEqual(len(e), 1, e)
        self.assertIn("guion_prueba.sh:4:", e[0])

    def test_guion_shell_orden_nueva_sin_werror_falla(self):
        p = self.tmp / GUION_SH
        p.write_text(p.read_text(encoding="utf-8") + 'gcc -O2 \\\n    -o build/p_x scripts/guest_probes/p_x.c\n',
                     encoding="utf-8")
        e = c.comprobar_guiones(self.tmp)
        self.assertEqual(len(e), 1, e)
        self.assertIn("compila C sin -Werror", e[0])

    def test_guion_shell_continuacion_con_werror_vale(self):
        p = self.tmp / GUION_SH
        p.write_text(p.read_text(encoding="utf-8") + 'gcc -O2 \\\n    -Wall -Wextra -Werror \\\n    -o build/x scripts/guest_probes/p_x.c\n',
                     encoding="utf-8")
        self.assertEqual(c.comprobar_guiones(self.tmp), [])

    def test_guion_py_sin_avisos_falla(self):
        self.cambiar("scripts/baseline.py", '"-O2", *AVISOS_C, "-o"', '"-O2", "-o"')
        e = c.comprobar_guiones_py(self.tmp)
        self.assertEqual(len(e), 1, e)
        self.assertIn("scripts/baseline.py:", e[0])

    def test_guion_py_runner_sin_avisos_falla(self):
        self.cambiar("scripts/headless/suite_threads.py", '"-pthread", *AVISOS_C, "-o", _t017_bin', '"-pthread", "-o", _t017_bin')
        e = c.comprobar_guiones_py(self.tmp)
        self.assertEqual(len(e), 1, e)
        self.assertIn("suite_threads.py:", e[0])

    def test_guion_py_sin_compilar_no_cuenta(self):
        self.assertEqual(c._listas_gcc('x = [gcc, "--version"]\n')[0][1], '[gcc, "--version"]')
        self.assertEqual(c.comprobar_guiones_py(self.tmp), [])

    @unittest.skipUnless(GCC, "sin gcc")
    def test_aviso_nuevo_en_una_sonda_de_la_suite_falla(self):
        self.cambiar("scripts/guest_probes/t005_threads.c", "int main", "static int sin_usar;\nint main")
        e = c.comprobar_compilacion(self.tmp)
        self.assertEqual(len(e), 1, e)
        self.assertIn("scripts/guest_probes/t005_threads.c", e[0])
        self.assertIn("unused-variable", e[0])

    @unittest.skipUnless(GCC, "sin gcc")
    def test_write_sin_mirar_falla_aunque_el_gcc_no_fortifique(self):
        # Lo que pilló la CI (gcc de Ubuntu): `write` con warn_unused_result solo con _FORTIFY_SOURCE.
        rel = "userland/c_linux/px-bench.c"
        p = self.tmp / rel
        p.write_text(p.read_text(encoding="utf-8") + '\nvoid px_prueba_write(int fd) { write(fd, "x", 1); }\n',
                     encoding="utf-8")
        e = c.comprobar_compilacion(self.tmp)
        self.assertEqual(len(e), 1, e)           # un error por variante, con o sin FORTIFY del gcc
        self.assertIn("userland/c_linux/px-bench.c", e[0])
        self.assertIn("unused-result", e[0])
        # La pasada con FORTIFY lo ve sea cual sea el gcc (el de Debian no fortifica por defecto).
        v = next(x for x in c.INVENTARIO if x.fichero == "userland/c_linux/px-bench.c")
        rc, err = c.compilar(v, c.FORTIFY + c.AVISOS, GCC, self.tmp)
        self.assertNotEqual(rc, 0)
        self.assertIn("unused-result", err)

    def test_fortify_solo_en_glibc_optimizada(self):
        self.assertTrue(c.con_glibc_optimizada(c.Variante("a.c", ("-O2",), "")))
        self.assertFalse(c.con_glibc_optimizada(c.Variante("a.c", ("-O2", "-nostdlib", "-static"), "")))
        self.assertFalse(c.con_glibc_optimizada(c.Variante("a.c", ("-static",), "")))


class Real(unittest.TestCase):
    @unittest.skipUnless(GCC, "sin gcc")
    def test_el_c_del_repo_cumple(self):
        self.assertEqual(c.comprobar(RAIZ), [])

    def test_los_guiones_usan_avisos(self):
        for g in ("scripts/headless/common.py", "scripts/baseline.py"):
            self.assertIn("from repo_c import AVISOS as AVISOS_C", (RAIZ / g).read_text(encoding="utf-8"), g)

    def test_el_inventario_no_repite_variantes(self):
        claves = [(v.fichero, v.opciones) for v in c.INVENTARIO]
        self.assertEqual(len(claves), len(set(claves)))


if __name__ == "__main__":
    unittest.main()
