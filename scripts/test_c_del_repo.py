"""Pruebas de scripts/c_del_repo.py (RFC-0024, regla 9; T-216): el C del repo con -Werror."""
import shutil
import sys
import tempfile
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import c_del_repo as c  # noqa: E402

RAIZ = Path(__file__).resolve().parents[1]
GCC = shutil.which("gcc")


class Inventario(unittest.TestCase):
    """Árbol temporal con los ficheros que el inventario y los guiones necesitan."""

    def setUp(self):
        self.tmp = Path(tempfile.mkdtemp())
        rels = {v.fichero for v in c.INVENTARIO} | set(c.GUIONES_SHELL) | set(c.GUIONES_PY)
        for rel in rels:
            (self.tmp / rel).parent.mkdir(parents=True, exist_ok=True)
            shutil.copy(RAIZ / rel, self.tmp / rel)
        shutil.copytree(RAIZ / "userland/libc/include", self.tmp / "userland/libc/include")
        shutil.copy(RAIZ / "userland/libc/src/syscall.h", self.tmp / "userland/libc/src/syscall.h")

    def tearDown(self):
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
        self.escribir("scripts/sondas/t999_nueva.c", "int main(void){return 0;}\n")
        e = c.comprobar_inventario(self.tmp)
        self.assertEqual(len(e), 1, e)
        self.assertIn("scripts/sondas/t999_nueva.c: C que no está en el inventario", e[0])

    def test_lo_de_fuera_no_cuenta(self):
        self.escribir("userland/linux-gui/terceros.c", "int x\n")        # ni compila: da igual
        self.escribir("legacy/c_archive/viejo.c", "int x\n")
        self.escribir("scripts/pcc_prueba.c", "int x\n")
        self.escribir("build/generado.c", "int x\n")
        self.assertEqual(c.comprobar_inventario(self.tmp), [])

    def test_fichero_del_inventario_borrado_falla(self):
        (self.tmp / "scripts/diag/p_oom.c").unlink()
        e = c.comprobar_inventario(self.tmp)
        self.assertTrue(any("p_oom.c: está en el inventario" in x for x in e), e)

    def test_guion_shell_sin_werror_en_raw_falla(self):
        self.cambiar("scripts/preparar_t006_sondas.sh", "-Wall -Wextra -Werror)", ")")
        e = c.comprobar_guiones(self.tmp)
        self.assertEqual(len(e), 1, e)
        self.assertIn("preparar_t006_sondas.sh:", e[0])

    def test_guion_shell_orden_nueva_sin_werror_falla(self):
        p = self.tmp / "scripts/diag/preparar_imagen.sh"
        p.write_text(p.read_text(encoding="utf-8") + 'gcc -O2 \\\n    -o build/diag-bin/p_x scripts/diag/p_x.c\n',
                     encoding="utf-8")
        e = c.comprobar_guiones(self.tmp)
        self.assertEqual(len(e), 1, e)
        self.assertIn("compila C sin -Werror", e[0])

    def test_guion_shell_continuacion_con_werror_vale(self):
        p = self.tmp / "scripts/diag/preparar_imagen.sh"
        p.write_text(p.read_text(encoding="utf-8") + 'gcc -O2 \\\n    -Wall -Wextra -Werror \\\n    -o build/x scripts/diag/p_x.c\n',
                     encoding="utf-8")
        self.assertEqual(c.comprobar_guiones(self.tmp), [])

    def test_guion_py_sin_avisos_falla(self):
        self.cambiar("scripts/linea_base.py", '"-O2", *AVISOS_C, "-o"', '"-O2", "-o"')
        e = c.comprobar_guiones_py(self.tmp)
        self.assertEqual(len(e), 1, e)
        self.assertIn("scripts/linea_base.py:", e[0])

    def test_guion_py_runner_sin_avisos_falla(self):
        self.cambiar("scripts/headless_runner.py", '"-pthread", *AVISOS_C, "-o", _t017_bin', '"-pthread", "-o", _t017_bin')
        e = c.comprobar_guiones_py(self.tmp)
        self.assertEqual(len(e), 1, e)
        self.assertIn("headless_runner.py:", e[0])

    def test_guion_py_sin_compilar_no_cuenta(self):
        self.assertEqual(c._listas_gcc('x = [gcc, "--version"]\n')[0][1], '[gcc, "--version"]')
        self.assertEqual(c.comprobar_guiones_py(self.tmp), [])

    @unittest.skipUnless(GCC, "sin gcc")
    def test_aviso_nuevo_en_una_sonda_de_la_suite_falla(self):
        self.cambiar("scripts/sondas/t005_hilos.c", "int main", "static int sin_usar;\nint main")
        e = c.comprobar_compilacion(self.tmp)
        self.assertEqual(len(e), 1, e)
        self.assertIn("scripts/sondas/t005_hilos.c", e[0])
        self.assertIn("unused-variable", e[0])

    @unittest.skipUnless(GCC, "sin gcc")
    def test_aviso_en_libc_falla(self):
        p = self.tmp / "userland/libc/src/libc.c"
        p.write_text(p.read_text(encoding="utf-8") + "\nstatic int sin_usar;\n", encoding="utf-8")
        e = c.comprobar_compilacion(self.tmp)
        self.assertEqual(len(e), 1, e)
        self.assertIn("userland/libc/src/libc.c", e[0])

    @unittest.skipUnless(GCC, "sin gcc")
    def test_write_sin_mirar_falla_aunque_el_gcc_no_fortifique(self):
        # Lo que pilló la CI (gcc de Ubuntu): `write` con warn_unused_result solo con _FORTIFY_SOURCE.
        self.cambiar("scripts/diag/p_pty.c", 'if (write(m, "hola\\n", 5) != 5) { printf("[PTY-FAIL] write\\n"); return 1; }',
                     'write(m, "hola\\n", 5);')
        e = c.comprobar_compilacion(self.tmp)
        self.assertEqual(len(e), 1, e)           # un error por variante, con o sin FORTIFY del gcc
        self.assertIn("scripts/diag/p_pty.c", e[0])
        self.assertIn("unused-result", e[0])
        # La pasada con FORTIFY lo ve sea cual sea el gcc (el de Debian no fortifica por defecto).
        v = next(x for x in c.INVENTARIO if x.fichero == "scripts/diag/p_pty.c")
        rc, err = c.compilar(v, c.FORTIFY + c.AVISOS, GCC, self.tmp)
        self.assertNotEqual(rc, 0)
        self.assertIn("unused-result", err)

    def test_fortify_solo_en_glibc_optimizada(self):
        self.assertTrue(c.con_glibc_optimizada(c.Variante("a.c", ("-O2",), "")))
        self.assertFalse(c.con_glibc_optimizada(c.Variante("a.c", c.CRUDO_T006, "")))
        self.assertFalse(c.con_glibc_optimizada(c.Variante("a.c", ("-static",), "")))

    @unittest.skipUnless(GCC, "sin gcc")
    def test_aviso_solo_en_la_variante_portix_falla(self):
        rel = "scripts/sondas/t006_sigwait_eintr.c"
        p = self.tmp / rel
        p.write_text(p.read_text(encoding="utf-8") + "\n#ifdef PORTIX_NATIVE_ACTION\nstatic int sin_usar;\n#endif\n",
                     encoding="utf-8")
        e = c.comprobar_compilacion(self.tmp)
        self.assertEqual(len(e), 1, e)
        self.assertIn("-DPORTIX_NATIVE_ACTION", e[0])


class Real(unittest.TestCase):
    @unittest.skipUnless(GCC, "sin gcc")
    def test_el_c_del_repo_cumple(self):
        self.assertEqual(c.comprobar(RAIZ), [])

    def test_los_guiones_usan_avisos(self):
        for g in ("scripts/headless_runner.py", "scripts/linea_base.py", "scripts/build.py"):
            self.assertIn("from c_del_repo import AVISOS as AVISOS_C", (RAIZ / g).read_text(encoding="utf-8"), g)

    def test_el_inventario_no_repite_variantes(self):
        claves = [(v.fichero, v.opciones) for v in c.INVENTARIO]
        self.assertEqual(len(claves), len(set(claves)))


if __name__ == "__main__":
    unittest.main()
