"""Pruebas de scripts/repo_c.py (RFC-0024, regla 9; T-216): el C del repo con -Werror."""
import shutil
import sys
import tempfile
import unittest
from pathlib import Path
from unittest import mock

sys.path.insert(0, str(Path(__file__).resolve().parent))
import repo_c as c  # noqa: E402

ROOT = Path(__file__).resolve().parents[1]
GCC = shutil.which("gcc")
SCRIPT_SH = "scripts/guion_prueba.sh"


class Inventory(unittest.TestCase):
    """Árbol temporal con los ficheros que el inventario y los guiones necesitan."""

    def setUp(self):
        self.tmp = Path(tempfile.mkdtemp())
        rels = {v.file for v in c.INVENTORY} | set(c.SCRIPTS_SHELL) | set(c.SCRIPTS_PY)
        for rel in rels:
            (self.tmp / rel).parent.mkdir(parents=True, exist_ok=True)
            shutil.copy(ROOT / rel, self.tmp / rel)
        # Desde T-222 ningún guion de shell compila C: las pruebas usan uno sintético con las dos
        # formas que se comprueban (el array `raw=(…)` y una orden partida con «\\»).
        self.write(SCRIPT_SH, "#!/bin/bash\nCC=${CC:-gcc}\n"
                      "raw=(-O2 -static -nostdlib -Wall -Wextra -Werror)\n"
                      'compile_raw() { "$CC" "${raw[@]}" -o "build/$1" "scripts/guest_probes/$1.c"; }\n'
                      '"$CC" -O2 -Wall -Wextra -Werror -o build/a scripts/guest_probes/a.c\n')
        self.scripts = mock.patch.object(c, "SCRIPTS_SHELL", (SCRIPT_SH,))
        self.scripts.start()

    def tearDown(self):
        self.scripts.stop()
        shutil.rmtree(self.tmp)

    def write(self, rel, text):
        p = self.tmp / rel
        p.parent.mkdir(parents=True, exist_ok=True)
        p.write_text(text, encoding="utf-8")

    def change(self, rel, old, new):
        p = self.tmp / rel
        s = p.read_text(encoding="utf-8")
        self.assertIn(old, s)
        p.write_text(s.replace(old, new, 1), encoding="utf-8")

    def test_warnings_are_of_rule(self):
        self.assertEqual(c.WARNINGS, ("-Wall", "-Wextra", "-Werror"))

    def test_tree_copied_meets_without_compile(self):
        self.assertEqual(c.check_inventory(self.tmp), [])
        self.assertEqual(c.check_scripts(self.tmp), [])
        self.assertEqual(c.check_scripts_py(self.tmp), [])

    def test_c_new_outside_of_inventory_fails(self):
        self.write("scripts/guest_probes/t999_nueva.c", "int main(void){return 0;}\n")
        e = c.check_inventory(self.tmp)
        self.assertEqual(len(e), 1, e)
        self.assertIn("scripts/guest_probes/t999_nueva.c: C que no está en el inventario", e[0])

    def test_of_outside_no_count(self):
        self.write("userland/linux-gui/terceros.c", "int x\n")        # ni compila: da igual
        self.write("legacy/c_archive/viejo.c", "int x\n")
        self.write("scripts/guest_tests/test_pcc.c", "int x\n")
        self.write("build/generado.c", "int x\n")
        self.assertEqual(c.check_inventory(self.tmp), [])

    def test_file_of_inventory_deleted_fails(self):
        (self.tmp / "scripts/guest_probes/t018_futex_pi.c").unlink()
        e = c.check_inventory(self.tmp)
        self.assertTrue(any("t018_futex_pi.c: está en el inventario" in x for x in e), e)

    def test_script_shell_without_werror_in_raw_fails(self):
        self.assertEqual(c.check_scripts(self.tmp), [])
        self.change(SCRIPT_SH, "-Wall -Wextra -Werror)", ")")
        e = c.check_scripts(self.tmp)
        self.assertEqual(len(e), 1, e)
        self.assertIn("guion_prueba.sh:4:", e[0])

    def test_script_shell_command_new_without_werror_fails(self):
        p = self.tmp / SCRIPT_SH
        p.write_text(p.read_text(encoding="utf-8") + 'gcc -O2 \\\n    -o build/p_x scripts/guest_probes/p_x.c\n',
                     encoding="utf-8")
        e = c.check_scripts(self.tmp)
        self.assertEqual(len(e), 1, e)
        self.assertIn("compila C sin -Werror", e[0])

    def test_script_shell_continuation_with_werror_is_valid(self):
        p = self.tmp / SCRIPT_SH
        p.write_text(p.read_text(encoding="utf-8") + 'gcc -O2 \\\n    -Wall -Wextra -Werror \\\n    -o build/x scripts/guest_probes/p_x.c\n',
                     encoding="utf-8")
        self.assertEqual(c.check_scripts(self.tmp), [])

    def test_script_py_without_warnings_fails(self):
        self.change("scripts/baseline.py", '"-O2", *WARNINGS_C, "-o"', '"-O2", "-o"')
        e = c.check_scripts_py(self.tmp)
        self.assertEqual(len(e), 1, e)
        self.assertIn("scripts/baseline.py:", e[0])

    def test_script_py_runner_without_warnings_fails(self):
        self.change("scripts/headless/suite_threads.py", '"-pthread", *WARNINGS_C, "-o", _t017_bin', '"-pthread", "-o", _t017_bin')
        e = c.check_scripts_py(self.tmp)
        self.assertEqual(len(e), 1, e)
        self.assertIn("suite_threads.py:", e[0])

    def test_script_py_without_compile_no_count(self):
        self.assertEqual(c._lists_gcc('x = [gcc, "--version"]\n')[0][1], '[gcc, "--version"]')
        self.assertEqual(c.check_scripts_py(self.tmp), [])

    @unittest.skipUnless(GCC, "sin gcc")
    def test_warning_new_in_probe_of_suite_fails(self):
        self.change("scripts/guest_probes/t005_threads.c", "int main", "static int sin_usar;\nint main")
        e = c.check_compilation(self.tmp)
        self.assertEqual(len(e), 1, e)
        self.assertIn("scripts/guest_probes/t005_threads.c", e[0])
        self.assertIn("unused-variable", e[0])

    @unittest.skipUnless(GCC, "sin gcc")
    def test_write_without_look_fails_although_gcc_no_fortifies(self):
        # Lo que pilló la CI (gcc de Ubuntu): `write` con warn_unused_result solo con _FORTIFY_SOURCE.
        rel = "userland/c_linux/px-bench.c"
        p = self.tmp / rel
        p.write_text(p.read_text(encoding="utf-8") + '\nvoid px_prueba_write(int fd) { write(fd, "x", 1); }\n',
                     encoding="utf-8")
        e = c.check_compilation(self.tmp)
        self.assertEqual(len(e), 1, e)           # un error por variante, con o sin FORTIFY del gcc
        self.assertIn("userland/c_linux/px-bench.c", e[0])
        self.assertIn("unused-result", e[0])
        # La pasada con FORTIFY lo ve sea cual sea el gcc (el de Debian no fortifica por defecto).
        v = next(x for x in c.INVENTORY if x.file == "userland/c_linux/px-bench.c")
        rc, err = c.compile_it(v, c.FORTIFY + c.WARNINGS, GCC, self.tmp)
        self.assertNotEqual(rc, 0)
        self.assertIn("unused-result", err)

    def test_fortify_only_in_glibc_optimized(self):
        self.assertTrue(c.with_optimized_glibc(c.Variant("a.c", ("-O2",), "")))
        self.assertFalse(c.with_optimized_glibc(c.Variant("a.c", ("-O2", "-nostdlib", "-static"), "")))
        self.assertFalse(c.with_optimized_glibc(c.Variant("a.c", ("-static",), "")))


class Real(unittest.TestCase):
    @unittest.skipUnless(GCC, "sin gcc")
    def test_c_of_repo_meets(self):
        self.assertEqual(c.check(ROOT), [])

    def test_scripts_use_warnings(self):
        for g in ("scripts/headless/common.py", "scripts/baseline.py"):
            self.assertIn("from repo_c import WARNINGS as WARNINGS_C", (ROOT / g).read_text(encoding="utf-8"), g)

    def test_inventory_no_repeats_variants(self):
        keys = [(v.file, v.options) for v in c.INVENTORY]
        self.assertEqual(len(keys), len(set(keys)))


if __name__ == "__main__":
    unittest.main()
