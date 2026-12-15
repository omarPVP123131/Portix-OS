"""Pruebas de scripts/verificar_reglas.py (RFC-0024): reglas de código comprobables."""
import shutil
import sys
import tempfile
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import verificar_reglas as v  # noqa: E402

RAIZ = Path(__file__).resolve().parents[1]


class VerificarAvisos(unittest.TestCase):
    def setUp(self):
        self.tmp = Path(tempfile.mkdtemp())
        for src, _ in v.CRATES:
            shutil.copytree(RAIZ / src, self.tmp / src)

    def tearDown(self):
        shutil.rmtree(self.tmp)

    def cambiar(self, rel, viejo, nuevo):
        p = self.tmp / rel
        s = p.read_text(encoding="utf-8")
        self.assertIn(viejo, s)
        p.write_text(s.replace(viejo, nuevo, 1), encoding="utf-8")

    def test_el_arbol_real_cumple(self):
        self.assertEqual(v.comprobar(self.tmp), [])

    def test_sin_deny_warnings_falla(self):
        self.cambiar(v.MAIN, "#![deny(warnings)]\n", "")
        errores = v.comprobar(self.tmp)
        self.assertEqual(len(errores), 1)
        self.assertIn("no lleva #![deny(warnings)]", errores[0])

    def test_deny_comentado_no_cuenta(self):
        self.cambiar(v.MAIN, "#![deny(warnings)]", "// #![deny(warnings)]")
        self.assertTrue(any("no lleva" in e for e in v.comprobar(self.tmp)))

    def test_deny_despues_del_codigo_no_es_de_crate(self):
        self.cambiar(v.MAIN, "#![deny(warnings)]\n", "")
        p = self.tmp / v.MAIN
        p.write_text(p.read_text(encoding="utf-8") + "\n#![deny(warnings)]\n", encoding="utf-8")
        self.assertTrue(any("no lleva" in e for e in v.comprobar(self.tmp)))

    def test_deny_en_lista_cuenta(self):
        self.cambiar(v.MAIN, "#![deny(warnings)]", "#![deny(unsafe_op_in_unsafe_fn, warnings)]")
        self.assertEqual(v.comprobar(self.tmp), [])

    def test_allow_warnings_en_un_modulo_falla(self):
        rel = v.NUCLEO / "drivers" / "storage" / "ab_slot.rs"
        p = self.tmp / rel
        p.write_text("#![allow(warnings)]\n" + p.read_text(encoding="utf-8"), encoding="utf-8")
        errores = v.comprobar(self.tmp)
        self.assertEqual(len(errores), 1)
        self.assertIn("ab_slot.rs:1", errores[0])

    def test_allow_de_un_aviso_concreto_vale(self):
        rel = v.NUCLEO / "drivers" / "storage" / "ab_slot.rs"
        p = self.tmp / rel
        p.write_text("#[allow(unused_variables)]\nfn x() {}\n" + p.read_text(encoding="utf-8"), encoding="utf-8")
        self.assertEqual(v.comprobar(self.tmp), [])

    def test_cargador_sin_deny_warnings_falla(self):
        self.cambiar(v.CARGADOR / "main.rs", "#![deny(warnings)]\n", "")
        errores = v.comprobar(self.tmp)
        self.assertEqual(len(errores), 1)
        self.assertIn("boot/efi/src/main.rs no lleva", errores[0])
        self.assertIn("T-218", errores[0])

    def test_allow_warnings_en_el_cargador_falla(self):
        p = self.tmp / v.CARGADOR / "main.rs"
        p.write_text(p.read_text(encoding="utf-8") + "\n#[allow(warnings)]\nfn x() {}\n", encoding="utf-8")
        errores = v.comprobar(self.tmp)
        self.assertEqual(len(errores), 1)
        self.assertIn("boot/efi/src/main.rs:", errores[0])


if __name__ == "__main__":
    unittest.main()
