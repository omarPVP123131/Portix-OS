"""Pruebas de scripts/live_code.py (RFC-0024, regla 11; T-222) y de lo que T-222 llevó a la CI.

- `Comprobador`: árbol git temporal; un `.rs` sin `mod`, un guion que nada alcanza, las excepciones.
- `ExitStatusHost`: compila y corre `scripts/test_exit_status.rs` (las pruebas `#[cfg(test)]` de
  `kernel/src/process/exit_status.rs`), que antes de T-222 no lanzaba nadie.
- `PortixSdk`: la orden que documenta la guía del SDK crea un proyecto que apunta a portix-rt.
"""
from __future__ import annotations

import shutil
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path
from unittest import mock

sys.path.insert(0, str(Path(__file__).resolve().parent))
import live_code as cv  # noqa: E402
import host_rust  # noqa: E402

ROOT = Path(__file__).resolve().parents[1]


class Comprobador(unittest.TestCase):
    def setUp(self):
        self.tmp = Path(tempfile.mkdtemp())
        subprocess.run(["git", "init", "-q", str(self.tmp)], check=True)
        self.write(".github/workflows/ci.yml", "jobs:\n  a:\n    steps:\n      - run: python3 scripts/check_repo.py\n")
        self.write("scripts/check_repo.py",
                      'import subprocess\nsubprocess.run(["python3", "-m", "unittest", "discover", "-s", "scripts", '
                      '"-p", "test_*.py"])\nsubprocess.run(["python3", "scripts/usado.py"])\n')
        self.write("scripts/usado.py", "from scripts import modulo as m\nimport ayuda\n")
        self.write("scripts/modulo.py", "X = 1\n")
        self.write("scripts/ayuda.py", "Y = 2\n")
        self.write("scripts/test_algo.py", "import unittest\n\n\nclass A(unittest.TestCase):\n    def test_a(self):\n        pass\n")
        self.write("k/Cargo.toml", '[package]\nname = "k"\n')
        self.write("k/src/main.rs", "mod a;\n#[cfg(test)]\n#[path = \"otro/b.rs\"]\nmod b;\nfn main() {}\n")
        self.write("k/src/a/mod.rs", "pub mod c; pub(crate) mod d;\n")
        self.write("k/src/a/c.rs", "")
        self.write("k/src/a/d.rs", "include!(\"tabla.rs\");\n")
        self.write("k/src/a/tabla.rs", "")
        self.write("k/src/otro/b.rs", "")
        self.write("legacy/viejo.py", "")
        self.write("docs/evidencias/sonda.py", "")
        self.patches = [mock.patch.object(cv, "ROOT", self.tmp),
                        mock.patch.object(cv, "EXCEPTIONS", self.tmp / "scripts/live_code_exceptions.txt")]
        for p in self.patches:
            p.start()

    def tearDown(self):
        for p in self.patches:
            p.stop()
        shutil.rmtree(self.tmp)

    def write(self, rel, text):
        p = self.tmp / rel
        p.parent.mkdir(parents=True, exist_ok=True)
        p.write_text(text, encoding="utf-8")
        subprocess.run(["git", "-C", str(self.tmp), "add", rel], check=True)

    def test_tree_alive_passes(self):
        self.assertEqual(cv.check(), [])

    def test_rs_without_mod_fails(self):
        self.write("k/src/suelto.rs", "fn x() {}\n")
        e = cv.check()
        self.assertEqual(len(e), 1, e)
        self.assertIn("k/src/suelto.rs: ningún `mod` lo declara en el crate k", e[0])

    def test_test_without_classes_fails(self):
        # [T-217] como las tres de T-033: un main() que unittest discover no llama
        self.write("scripts/test_sin_casos.py", "def main():\n    return 0\n\nif __name__ == '__main__':\n    main()\n")
        e = cv.check()
        self.assertEqual(len(e), 1, e)
        self.assertIn("scripts/test_sin_casos.py: no define ninguna clase de unittest.TestCase", e[0])

    def test_test_with_class_base_of_file_passes(self):
        self.write("scripts/test_base.py", "import unittest\nclass Base(unittest.TestCase):\n    pass\n"
                      "class Hija(Base):\n    def test_x(self):\n        pass\n")
        self.assertEqual(cv.check(), [])

    def test_mod_in_comment_no_declares(self):
        self.write("k/src/a/mod.rs", "pub mod c; pub(crate) mod d;\n// mod e;\n/* mod e; */\n")
        self.write("k/src/a/e.rs", "")
        e = cv.check()
        self.assertEqual(len(e), 1, e)
        self.assertIn("k/src/a/e.rs", e[0])

    def test_script_without_use_fails_and_with_reason_passes(self):
        self.write("scripts/sonda_vieja.py", "print(1)\n")
        e = cv.check()
        self.assertEqual(len(e), 1, e)
        self.assertIn("scripts/sonda_vieja.py: nada de la CI lo ejecuta", e[0])
        self.write("scripts/live_code_exceptions.txt", "# comentario\nscripts/sonda_vieja.py necesita hardware\n")
        self.assertEqual(cv.check(), [])

    def test_document_that_names_no_revives(self):
        self.write("scripts/sonda_vieja.py", "print(1)\n")
        self.write("README.md", "Usa `scripts/sonda_vieja.py`.\n")
        self.assertEqual(len(cv.check()), 1)

    def test_comment_no_reaches(self):
        self.write("scripts/usado.py", "from scripts import modulo as m\nimport ayuda\n# python3 scripts/sonda_vieja.py\n")
        self.write("scripts/sonda_vieja.py", "print(1)\n")
        self.assertEqual(len(cv.check()), 1)

    def test_script_that_launches_reaches(self):
        self.write("scripts/sonda_vieja.py", "print(1)\n")
        self.write("scripts/test_algo.py", 'import unittest\nGUION = "scripts/sonda_vieja.py"\n\n\nclass A(unittest.TestCase):\n    pass\n')
        self.assertEqual(cv.check(), [])

    def test_imports_of_package_scripts(self):
        self.write("scripts/usado.py", "X = 0\n")
        e = cv.check()
        self.assertEqual(sorted(x.split(":")[0] for x in e), ["scripts/ayuda.py", "scripts/modulo.py"])
        self.write("scripts/usado.py", "from scripts import (\n    modulo,\n)\nimport os, scripts.ayuda as a\n")
        self.assertEqual(cv.check(), [])

    def test_exception_without_reason_nonexistent_or_leftover_fails(self):
        self.write("scripts/live_code_exceptions.txt",
                      "scripts/modulo.py sobra\nscripts/no_existe.py motivo\nscripts/ayuda.py\n")
        e = " ".join(cv.check())
        self.assertIn("«scripts/modulo.py» ya lo alcanza la CI", e)
        self.assertIn("«scripts/no_existe.py» no existe", e)
        self.assertIn("«scripts/ayuda.py» sin motivo", e)

    def test_exception_that_no_compiles_fails(self):
        self.write("scripts/manual.py", "def roto(:\n")
        self.write("scripts/live_code_exceptions.txt", "scripts/manual.py herramienta a mano\n")
        e = cv.check()
        self.assertEqual(len(e), 1, e)
        self.assertIn("scripts/manual.py:1: excepción que no compila", e[0])

    def test_directory_exempt(self):
        self.write("scripts/herramientas/a.sh", "echo a\n")
        self.write("scripts/herramientas/b.py", "B = 1\n")
        self.assertEqual(len(cv.check()), 2)
        self.write("scripts/live_code_exceptions.txt", "scripts/herramientas/ a mano\n")
        self.assertEqual(cv.check(), [])


class Packages(unittest.TestCase):
    """T-271: los módulos de un paquete de scripts/ (scripts/builder/) se alcanzan por sus imports."""
    KNOWN = {"scripts/build.py", "scripts/builder/__init__.py", "scripts/builder/cli.py",
                  "scripts/builder/state.py", "scripts/builder/config.py", "scripts/image_paths.py"}

    def test_from_outside_the_package(self):
        for text in ("from builder import cli\n", "from .builder import cli\n", "import builder.cli\n",
                      "from scripts.builder import cli\n"):
            with self.subTest(text=text):
                self.assertEqual(cv._package_files("scripts/build.py", text, self.KNOWN),
                                 {"scripts/builder/__init__.py", "scripts/builder/cli.py"})

    def test_relative_inside_the_package(self):
        text = "from . import state\nfrom .config import ROOT\nfrom ..image_paths import RUN\n"
        self.assertEqual(cv._package_files("scripts/builder/cli.py", text, self.KNOWN),
                         {"scripts/builder/state.py", "scripts/builder/config.py", "scripts/image_paths.py"})

    def test_missing_files_do_not_count(self):
        self.assertEqual(cv._package_files("scripts/build.py", "from builder import nada\nimport os\n",
                                                  self.KNOWN), {"scripts/builder/__init__.py"})


class Real(unittest.TestCase):
    def test_repo_meets(self):
        self.assertEqual(cv.check(), [])

    def test_deleted_in_t222_no_returns(self):
        for rel in ("kernel/src/console/terminal/terminal.rs", "userland/libc", "userland/c_apps",
                    "userland/bin_c", "scripts/build_ring3.py", "scripts/ring3_build.py", "scripts/diag",
                    "scripts/sondas/t006_stdin.c"):
            self.assertFalse((ROOT / rel).exists(), rel)
        for source in [ROOT / "scripts/build.py", *sorted((ROOT / "scripts/builder").glob("*.py"))]:
            self.assertNotIn("_compile_c_userland", source.read_text(encoding="utf-8"))

    def test_check_repo_launches(self):
        self.assertIn('"scripts/live_code.py"', (ROOT / "scripts/check_repo.py").read_text(encoding="utf-8"))


class ExitStatusHost(unittest.TestCase):
    def test_tests_of_exit_status(self):
        host_rust.run(self, "exit_status_test", file=ROOT / "scripts/test_exit_status.rs")


class PortixSdk(unittest.TestCase):
    def test_new_creates_project_that_points_to_portix_rt(self):
        with tempfile.TemporaryDirectory() as tmp:
            r = subprocess.run([sys.executable, str(ROOT / "scripts/portix_sdk.py"), "new", "app_prueba",
                                "--path", tmp], capture_output=True, text=True)
            self.assertEqual(r.returncode, 0, r.stdout[-2000:] + r.stderr[-2000:])
            project = Path(tmp) / "app_prueba"
            for rel in ("Cargo.toml", "src/main.rs", "portix-app.json"):
                self.assertTrue((project / rel).is_file(), rel)
            cargo = (project / "Cargo.toml").read_text(encoding="utf-8")
            path = cargo.split('portix-rt = { path = "', 1)[1].split('"', 1)[0]
            self.assertTrue((Path(path) / "Cargo.toml").is_file(), path)
            self.assertIn("portix_rt", (project / "src/main.rs").read_text(encoding="utf-8"))
            r = subprocess.run([sys.executable, str(ROOT / "scripts/portix_sdk.py"), "list"],
                               capture_output=True, text=True)
            self.assertEqual(r.returncode, 0, r.stderr[-2000:])
            self.assertIn("portix_rt::fs", r.stdout)


if __name__ == "__main__":
    unittest.main()
