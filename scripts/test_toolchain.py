#!/usr/bin/env python3
"""Pruebas de scripts/toolchain.py: el nightly fijado (T-219)."""
from __future__ import annotations

import re
import sys
import tempfile
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import toolchain as tc  # noqa: E402

RAIZ = Path(__file__).resolve().parents[1]
BUENO = 'channel = "nightly-2026-12-15"\ncomponents = ["rust-src", "clippy", "rustfmt"]\n'


class ArbolTemporal(unittest.TestCase):
    def setUp(self):
        self._tmp = tempfile.TemporaryDirectory()
        self.raiz = Path(self._tmp.name)
        self.escribir("rust-toolchain.toml", "[toolchain]\n" + BUENO)
        self.escribir("scripts/build.py", "TOOLCHAIN = tc.mas()\nrun(['cargo', TOOLCHAIN, 'build'])\n")
        self.escribir(".github/actions/preparar/action.yml",
                      'run: |\n  CANAL="$(python3 scripts/toolchain.py)"\n  rustup toolchain install "$CANAL"\n')

    def tearDown(self):
        self._tmp.cleanup()

    def escribir(self, rel: str, texto: str) -> None:
        ruta = self.raiz / rel
        ruta.parent.mkdir(parents=True, exist_ok=True)
        ruta.write_text(texto, encoding="utf-8")


class Canal(ArbolTemporal):
    def test_lee_el_canal_y_el_argumento_de_cargo(self):
        self.assertEqual(tc.canal(self.raiz), "nightly-2026-12-15")
        self.assertEqual(tc.mas(self.raiz), "+nightly-2026-12-15")

    def test_un_nightly_sin_fecha_no_vale(self):
        self.escribir("rust-toolchain.toml", '[toolchain]\nchannel = "nightly"\n')
        with self.assertRaises(SystemExit) as e:
            tc.canal(self.raiz)
        self.assertIn("no está fijado", str(e.exception))

    def test_sin_fichero_falla(self):
        (self.raiz / "rust-toolchain.toml").unlink()
        with self.assertRaises(SystemExit):
            tc.canal(self.raiz)


class Comprobar(ArbolTemporal):
    def test_un_arbol_coherente_pasa(self):
        self.assertEqual(tc.problemas(self.raiz), [])

    def test_mas_nightly_suelto_en_un_guion_falla(self):
        self.escribir("scripts/clippy_safety.py", 'orden = ["cargo", "+nightly", "clippy"]\n')
        fallos = tc.problemas(self.raiz)
        self.assertEqual(len(fallos), 1)
        self.assertIn("scripts/clippy_safety.py:1", fallos[0])

    def test_la_ci_instalando_nightly_sin_fecha_falla(self):
        self.escribir(".github/actions/preparar/action.yml",
                      "run: rustup toolchain install nightly --profile minimal\n")
        self.assertTrue(any("action.yml:1" in f for f in tc.problemas(self.raiz)))

    def test_toolchain_nightly_y_default_toolchain_fallan(self):
        self.escribir("scripts/entorno.sh", "sh rustup.sh -y --default-toolchain nightly\n"
                                            "rustup component add clippy --toolchain nightly\n")
        self.assertEqual(len(tc.problemas(self.raiz)), 2)

    def test_toolchain_nightly_en_una_lista_de_python_falla(self):
        self.escribir("scripts/clippy_safety.py",
                      'subprocess.run(["rustup", "component", "list", "--toolchain", "nightly", "--installed"])\n')
        self.assertEqual(len(tc.problemas(self.raiz)), 1)

    def test_otra_fecha_falla(self):
        self.escribir("scripts/x.sh", "cargo +nightly-2026-12-01 build\n")
        fallos = tc.problemas(self.raiz)
        self.assertEqual(len(fallos), 1)
        self.assertIn("nightly-2026-12-01", fallos[0])

    def test_la_misma_fecha_pasa(self):
        self.escribir("scripts/x.sh", "cargo +nightly-2026-12-15 build\n")
        self.assertEqual(tc.problemas(self.raiz), [])

    def test_un_segundo_fichero_de_toolchain_falla(self):
        # rustup usa el más cercano: el de kernel/ taparía el de la raíz.
        self.escribir("kernel/rust-toolchain.toml", '[toolchain]\nchannel = "nightly"\n')
        fallos = tc.problemas(self.raiz)
        self.assertEqual(len(fallos), 1)
        self.assertIn("kernel/rust-toolchain.toml", fallos[0])

    def test_los_de_build_y_target_no_cuentan(self):
        self.escribir("build/rootfs-ext2/home/user/x/rust-toolchain.toml", 'channel = "nightly"\n')
        self.escribir("userland/target/rust-toolchain", "nightly\n")
        self.assertEqual(tc.problemas(self.raiz), [])

    def test_falta_un_componente(self):
        self.escribir("rust-toolchain.toml", '[toolchain]\nchannel = "nightly-2026-12-15"\ncomponents = ["rust-src"]\n')
        fallos = tc.problemas(self.raiz)
        self.assertIn("rust-toolchain.toml: falta el componente clippy", fallos)
        self.assertIn("rust-toolchain.toml: falta el componente rustfmt", fallos)


class Push(unittest.TestCase):
    def commit(self, mensaje, modificados=("scripts/build.py",)):
        return {"id": "abcdef1234", "message": mensaje, "added": [], "modified": list(modificados), "removed": []}

    def test_sin_tocar_el_fichero_no_pide_nada(self):
        self.assertEqual(tc.problemas_push([self.commit("T-1: algo")], "T-1: algo"), [])

    def test_subida_propia_con_suite_completa_pasa(self):
        c = self.commit("Nightly: 2026-12-15 → 2027-01-10 [suite completa]", ["rust-toolchain.toml"])
        self.assertEqual(tc.problemas_push([c], c["message"]), [])

    def test_subida_sin_suite_completa_falla(self):
        c = self.commit("Nightly: 2027-01-10", ["rust-toolchain.toml"])
        fallos = tc.problemas_push([c], c["message"])
        self.assertEqual(len(fallos), 1)
        self.assertIn("[suite completa]", fallos[0])

    def test_subida_mezclada_en_otro_commit_falla(self):
        c = self.commit("T-300: arreglo de algo [suite completa]", ["rust-toolchain.toml", "kernel/src/x.rs"])
        fallos = tc.problemas_push([c], c["message"])
        self.assertEqual(len(fallos), 1)
        self.assertIn("commit propio", fallos[0])

    def test_la_suite_completa_se_mira_en_el_ultimo_commit_del_push(self):
        subida = self.commit("Nightly: 2027-01-10 [suite completa]", ["rust-toolchain.toml"])
        detras = self.commit("Docs: una errata")
        self.assertEqual(len(tc.problemas_push([subida, detras], detras["message"])), 1)


class Repositorio(unittest.TestCase):
    """El repo real: fijado, y la CI y el build lo usan."""

    def test_el_repo_pasa(self):
        self.assertEqual(tc.problemas(RAIZ), [])

    def test_la_accion_de_la_ci_instala_el_fijado(self):
        texto = (RAIZ / ".github/actions/preparar/action.yml").read_text(encoding="utf-8")
        self.assertIn('CANAL="$(python3 scripts/toolchain.py)"', texto)
        self.assertIn('rustup toolchain install "$CANAL"', texto)

    def test_build_y_clippy_usan_el_fijado(self):
        build = (RAIZ / "scripts/build.py").read_text(encoding="utf-8")
        self.assertEqual(len(re.findall(r"\bcargo\"?,\s*TOOLCHAIN,", build)), 4)
        self.assertIn('"+" + canal', (RAIZ / "scripts/clippy_safety.py").read_text(encoding="utf-8"))

    def test_el_workflow_comprueba_cada_push(self):
        texto = (RAIZ / ".github/workflows/build.yml").read_text(encoding="utf-8")
        self.assertIn("python3 scripts/toolchain.py --comprobar-push", texto)
        self.assertIn("COMMITS_JSON: ${{ toJSON(github.event.commits) }}", texto)

    def test_check_repo_lo_ejecuta(self):
        self.assertIn('"scripts/toolchain.py", "--comprobar"',
                      (RAIZ / "scripts/check_repo.py").read_text(encoding="utf-8"))


if __name__ == "__main__":
    unittest.main()
