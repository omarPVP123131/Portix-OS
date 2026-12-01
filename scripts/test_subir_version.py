"""Pruebas de scripts/subir_version.py (sellos de versión del código)."""
import os
import subprocess
import sys
import unittest

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import subir_version as sv  # noqa: E402


class Sellos(unittest.TestCase):
    def test_sellos(self):
        for linea in ('println!("portix-wm v2.1.0 (gestor de ventanas)");',
                      'version = "2.1.0"',
                      'pub const PORTIX_VERSION: &str = "2.1.0";',
                      "Server: Portix-httpd/2.1.0\\r\\n"):
            self.assertTrue(sv.es_sello(linea, "2.1.0"), linea)

    def test_menciones_historicas(self):
        for linea in ("// [2.1.0] fchmodat2 (Linux 6.6)",
                      "// Hasta 2.1.0 toda la pila llamaba a e1000",
                      "# desde 2.1.0, las herramientas GNU",
                      "Eliminadas en 2.1.0: portix-uefi",
                      "# 2.1.0: sin cp/mv/rm la terminal no servía",
                      "(lo único que había hasta la 2.1.0)"):
            self.assertFalse(sv.es_sello(linea, "2.1.0"), linea)

    def test_otras_versiones(self):
        self.assertFalse(sv.es_sello('version = "2.1.10"', "2.1.1"))
        self.assertFalse(sv.es_sello("git version 2.44.0", "2.4.0"))
        self.assertFalse(sv.es_sello("libc 12.1.0", "2.1.0"))

    def test_arbol_sin_sellos_viejos(self):
        r = subprocess.run([sys.executable, os.path.join(os.path.dirname(__file__), "subir_version.py"), "--comprobar"],
                           capture_output=True, text=True)
        self.assertEqual(r.returncode, 0, r.stdout + r.stderr)


if __name__ == "__main__":
    unittest.main()
