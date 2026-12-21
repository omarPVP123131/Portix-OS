"""Pruebas de scripts/codigo_vivo.py (RFC-0024, regla 11; T-222) y de lo que T-222 llevó a la CI.

- `Comprobador`: árbol git temporal; un `.rs` sin `mod`, un guion que nada alcanza, las excepciones.
- `ExitStatusAnfitrion`: compila y corre `scripts/test_exit_status.rs` (las pruebas `#[cfg(test)]` de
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
import codigo_vivo as cv  # noqa: E402
import rust_anfitrion  # noqa: E402

RAIZ = Path(__file__).resolve().parents[1]


class Comprobador(unittest.TestCase):
    def setUp(self):
        self.tmp = Path(tempfile.mkdtemp())
        subprocess.run(["git", "init", "-q", str(self.tmp)], check=True)
        self.escribir(".github/workflows/ci.yml", "jobs:\n  a:\n    steps:\n      - run: python3 scripts/check_repo.py\n")
        self.escribir("scripts/check_repo.py",
                      'import subprocess\nsubprocess.run(["python3", "-m", "unittest", "discover", "-s", "scripts", '
                      '"-p", "test_*.py"])\nsubprocess.run(["python3", "scripts/usado.py"])\n')
        self.escribir("scripts/usado.py", "from scripts import modulo as m\nimport ayuda\n")
        self.escribir("scripts/modulo.py", "X = 1\n")
        self.escribir("scripts/ayuda.py", "Y = 2\n")
        self.escribir("scripts/test_algo.py", "import unittest\n\n\nclass A(unittest.TestCase):\n    def test_a(self):\n        pass\n")
        self.escribir("k/Cargo.toml", '[package]\nname = "k"\n')
        self.escribir("k/src/main.rs", "mod a;\n#[cfg(test)]\n#[path = \"otro/b.rs\"]\nmod b;\nfn main() {}\n")
        self.escribir("k/src/a/mod.rs", "pub mod c; pub(crate) mod d;\n")
        self.escribir("k/src/a/c.rs", "")
        self.escribir("k/src/a/d.rs", "include!(\"tabla.rs\");\n")
        self.escribir("k/src/a/tabla.rs", "")
        self.escribir("k/src/otro/b.rs", "")
        self.escribir("legacy/viejo.py", "")
        self.escribir("docs/evidencias/sonda.py", "")
        self.parches = [mock.patch.object(cv, "RAIZ", self.tmp),
                        mock.patch.object(cv, "EXCEPCIONES", self.tmp / "scripts/codigo_vivo_excepciones.txt")]
        for p in self.parches:
            p.start()

    def tearDown(self):
        for p in self.parches:
            p.stop()
        shutil.rmtree(self.tmp)

    def escribir(self, rel, texto):
        p = self.tmp / rel
        p.parent.mkdir(parents=True, exist_ok=True)
        p.write_text(texto, encoding="utf-8")
        subprocess.run(["git", "-C", str(self.tmp), "add", rel], check=True)

    def test_arbol_vivo_pasa(self):
        self.assertEqual(cv.comprobar(), [])

    def test_rs_sin_mod_falla(self):
        self.escribir("k/src/suelto.rs", "fn x() {}\n")
        e = cv.comprobar()
        self.assertEqual(len(e), 1, e)
        self.assertIn("k/src/suelto.rs: ningún `mod` lo declara en el crate k", e[0])

    def test_prueba_sin_clases_falla(self):
        # [T-217] como las tres de T-033: un main() que unittest discover no llama
        self.escribir("scripts/test_sin_casos.py", "def main():\n    return 0\n\nif __name__ == '__main__':\n    main()\n")
        e = cv.comprobar()
        self.assertEqual(len(e), 1, e)
        self.assertIn("scripts/test_sin_casos.py: no define ninguna clase de unittest.TestCase", e[0])

    def test_prueba_con_clase_base_del_fichero_pasa(self):
        self.escribir("scripts/test_base.py", "import unittest\nclass Base(unittest.TestCase):\n    pass\n"
                      "class Hija(Base):\n    def test_x(self):\n        pass\n")
        self.assertEqual(cv.comprobar(), [])

    def test_mod_en_comentario_no_declara(self):
        self.escribir("k/src/a/mod.rs", "pub mod c; pub(crate) mod d;\n// mod e;\n/* mod e; */\n")
        self.escribir("k/src/a/e.rs", "")
        e = cv.comprobar()
        self.assertEqual(len(e), 1, e)
        self.assertIn("k/src/a/e.rs", e[0])

    def test_guion_sin_uso_falla_y_con_motivo_pasa(self):
        self.escribir("scripts/sonda_vieja.py", "print(1)\n")
        e = cv.comprobar()
        self.assertEqual(len(e), 1, e)
        self.assertIn("scripts/sonda_vieja.py: nada de la CI lo ejecuta", e[0])
        self.escribir("scripts/codigo_vivo_excepciones.txt", "# comentario\nscripts/sonda_vieja.py necesita hardware\n")
        self.assertEqual(cv.comprobar(), [])

    def test_un_documento_que_lo_nombra_no_lo_resucita(self):
        self.escribir("scripts/sonda_vieja.py", "print(1)\n")
        self.escribir("README.md", "Usa `scripts/sonda_vieja.py`.\n")
        self.assertEqual(len(cv.comprobar()), 1)

    def test_comentario_no_alcanza(self):
        self.escribir("scripts/usado.py", "from scripts import modulo as m\nimport ayuda\n# python3 scripts/sonda_vieja.py\n")
        self.escribir("scripts/sonda_vieja.py", "print(1)\n")
        self.assertEqual(len(cv.comprobar()), 1)

    def test_guion_que_lo_lanza_lo_alcanza(self):
        self.escribir("scripts/sonda_vieja.py", "print(1)\n")
        self.escribir("scripts/test_algo.py", 'import unittest\nGUION = "scripts/sonda_vieja.py"\n\n\nclass A(unittest.TestCase):\n    pass\n')
        self.assertEqual(cv.comprobar(), [])

    def test_imports_del_paquete_scripts(self):
        self.escribir("scripts/usado.py", "X = 0\n")
        e = cv.comprobar()
        self.assertEqual(sorted(x.split(":")[0] for x in e), ["scripts/ayuda.py", "scripts/modulo.py"])
        self.escribir("scripts/usado.py", "from scripts import (\n    modulo,\n)\nimport os, scripts.ayuda as a\n")
        self.assertEqual(cv.comprobar(), [])

    def test_excepcion_sin_motivo_inexistente_o_sobrante_falla(self):
        self.escribir("scripts/codigo_vivo_excepciones.txt",
                      "scripts/modulo.py sobra\nscripts/no_existe.py motivo\nscripts/ayuda.py\n")
        e = " ".join(cv.comprobar())
        self.assertIn("«scripts/modulo.py» ya lo alcanza la CI", e)
        self.assertIn("«scripts/no_existe.py» no existe", e)
        self.assertIn("«scripts/ayuda.py» sin motivo", e)

    def test_excepcion_que_no_compila_falla(self):
        self.escribir("scripts/manual.py", "def roto(:\n")
        self.escribir("scripts/codigo_vivo_excepciones.txt", "scripts/manual.py herramienta a mano\n")
        e = cv.comprobar()
        self.assertEqual(len(e), 1, e)
        self.assertIn("scripts/manual.py:1: excepción que no compila", e[0])

    def test_directorio_exceptuado(self):
        self.escribir("scripts/herramientas/a.sh", "echo a\n")
        self.escribir("scripts/herramientas/b.py", "B = 1\n")
        self.assertEqual(len(cv.comprobar()), 2)
        self.escribir("scripts/codigo_vivo_excepciones.txt", "scripts/herramientas/ a mano\n")
        self.assertEqual(cv.comprobar(), [])


class Packages(unittest.TestCase):
    """T-271: los módulos de un paquete de scripts/ (scripts/builder/) se alcanzan por sus imports."""
    KNOWN = {"scripts/build.py", "scripts/builder/__init__.py", "scripts/builder/cli.py",
                  "scripts/builder/state.py", "scripts/builder/config.py", "scripts/rutas_imagenes.py"}

    def test_from_outside_the_package(self):
        for text in ("from builder import cli\n", "from .builder import cli\n", "import builder.cli\n",
                      "from scripts.builder import cli\n"):
            with self.subTest(text=text):
                self.assertEqual(cv._package_files("scripts/build.py", text, self.KNOWN),
                                 {"scripts/builder/__init__.py", "scripts/builder/cli.py"})

    def test_relative_inside_the_package(self):
        text = "from . import state\nfrom .config import ROOT\nfrom ..rutas_imagenes import RUN\n"
        self.assertEqual(cv._package_files("scripts/builder/cli.py", text, self.KNOWN),
                         {"scripts/builder/state.py", "scripts/builder/config.py", "scripts/rutas_imagenes.py"})

    def test_missing_files_do_not_count(self):
        self.assertEqual(cv._package_files("scripts/build.py", "from builder import nada\nimport os\n",
                                                  self.KNOWN), {"scripts/builder/__init__.py"})


class Real(unittest.TestCase):
    def test_el_repo_cumple(self):
        self.assertEqual(cv.comprobar(), [])

    def test_lo_borrado_en_t222_no_vuelve(self):
        for rel in ("kernel/src/console/terminal/terminal.rs", "userland/libc", "userland/c_apps",
                    "userland/bin_c", "scripts/build_ring3.py", "scripts/ring3_build.py", "scripts/diag",
                    "scripts/sondas/t006_stdin.c"):
            self.assertFalse((RAIZ / rel).exists(), rel)
        for source in [RAIZ / "scripts/build.py", *sorted((RAIZ / "scripts/builder").glob("*.py"))]:
            self.assertNotIn("_compile_c_userland", source.read_text(encoding="utf-8"))

    def test_check_repo_lo_lanza(self):
        self.assertIn('"scripts/codigo_vivo.py"', (RAIZ / "scripts/check_repo.py").read_text(encoding="utf-8"))


class ExitStatusAnfitrion(unittest.TestCase):
    def test_pruebas_de_exit_status(self):
        rust_anfitrion.correr(self, "exit_status_test", fichero=RAIZ / "scripts/test_exit_status.rs")


class PortixSdk(unittest.TestCase):
    def test_new_crea_un_proyecto_que_apunta_a_portix_rt(self):
        with tempfile.TemporaryDirectory() as tmp:
            r = subprocess.run([sys.executable, str(RAIZ / "scripts/portix_sdk.py"), "new", "app_prueba",
                                "--path", tmp], capture_output=True, text=True)
            self.assertEqual(r.returncode, 0, r.stdout[-2000:] + r.stderr[-2000:])
            proyecto = Path(tmp) / "app_prueba"
            for rel in ("Cargo.toml", "src/main.rs", "portix-app.json"):
                self.assertTrue((proyecto / rel).is_file(), rel)
            cargo = (proyecto / "Cargo.toml").read_text(encoding="utf-8")
            ruta = cargo.split('portix-rt = { path = "', 1)[1].split('"', 1)[0]
            self.assertTrue((Path(ruta) / "Cargo.toml").is_file(), ruta)
            self.assertIn("portix_rt", (proyecto / "src/main.rs").read_text(encoding="utf-8"))
            r = subprocess.run([sys.executable, str(RAIZ / "scripts/portix_sdk.py"), "list"],
                               capture_output=True, text=True)
            self.assertEqual(r.returncode, 0, r.stderr[-2000:])
            self.assertIn("portix_rt::fs", r.stdout)


if __name__ == "__main__":
    unittest.main()
