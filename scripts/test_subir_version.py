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



def _t(id_, etapa, estado, rfc="0014"):
    return {"ID": id_, "Etapa": etapa, "Estado": estado, "RFC": rfc}


RFCS = [{"RFC": "0009", "Estado": "Aprobada (dirección)"}, {"RFC": "0016", "Estado": "Aprobada"},
        {"RFC": "0099", "Estado": "Borrador"}]


class Freno(unittest.TestCase):
    """T-142: la menor no sube con tickets de su etapa abiertos; la mayor exige una RFC aprobada."""

    def test_menor_con_ticket_abierto_de_la_etapa(self):
        for etapa in ("0", "A"):
            m = sv.freno("2.1.1", "2.2.0", [_t("T-001", etapa, "Listo"), _t("T-002", "B", "En espera")], RFCS)
            self.assertEqual(len(m), 1, m)
            self.assertIn("T-001", m[0])
            self.assertNotIn("T-002", m[0])

    def test_menor_con_la_etapa_hecha(self):
        self.assertEqual(sv.freno("2.1.1", "2.2.0", [_t("T-001", "0", "Hecho"), _t("T-002", "B", "Listo")], RFCS), [])

    def test_parche_sin_freno(self):
        self.assertEqual(sv.freno("2.2.0", "2.2.1", [_t("T-001", "B", "Listo")], RFCS), [])

    def test_mayor_exige_rfc_aprobada(self):
        ts = [_t("T-001", "E", "Hecho")]
        self.assertTrue(any("--rompe" in m for m in sv.freno("2.5.0", "3.0.0", ts, RFCS)))
        self.assertTrue(any("no está aprobada" in m for m in sv.freno("2.5.0", "3.0.0", ts, RFCS, rompe="0099")))
        self.assertEqual(sv.freno("2.5.0", "3.0.0", ts, RFCS, rompe="0009"), [])
        self.assertTrue(any("tickets sin" in m for m in sv.freno("2.5.0", "3.0.0", [_t("T-1", "E", "Listo")], RFCS, rompe="0009")))

    def test_menor_sin_etapa_es_linea_de_producto(self):
        ts = [_t("T-001", "B", "Hecho"), _t("T-114", "producto", "Hecho", "0016")]
        self.assertTrue(any("--producto" in m for m in sv.freno("3.0.0", "3.1.0", ts, RFCS)))
        self.assertEqual(sv.freno("3.0.0", "3.1.0", ts, RFCS, producto="0016"), [])
        ts.append(_t("T-002", "B", "Listo"))
        self.assertTrue(any("etapa B" in m for m in sv.freno("3.0.0", "3.1.0", ts, RFCS, producto="0016")))

    def test_saltos_raros(self):
        self.assertTrue(sv.freno("2.2.0", "2.1.9", [], RFCS))
        self.assertTrue(any("empieza en" in m for m in sv.freno("2.1.1", "2.2.3", [_t("T-1", "0", "Hecho")], RFCS)))

    def test_simular_2_2_0_con_el_plan_real(self):
        """El criterio de T-142 con el TICKETS.md real: frena mientras quede abierto un ticket de 0 o A."""
        actual = sv.version_actual()
        if not (actual == "2.1.1" or (sv.base(actual) == (2, 2, 0) and sv.partes(actual)[3])):
            self.skipTest("el código ya no es 2.1.1 ni una preversión de la 2.2.0")
        abiertos = [t for t in sv._tablero().tickets() if t["Etapa"] in ("0", "A") and t["Estado"] != "Hecho"]
        r = subprocess.run([sys.executable, os.path.join(os.path.dirname(__file__), "subir_version.py"), "2.2.0", "--simular"],
                           capture_output=True, text=True)
        self.assertEqual(r.returncode, 1 if abiertos else 0, r.stdout + r.stderr)
        self.assertEqual("[FRENO]" in r.stdout, bool(abiertos))


class Preversiones(unittest.TestCase):
    """T-232: 2.2.0-alpha.N por ticket certificado; el freno de etapa, solo en la final."""

    def test_orden_de_semver(self):
        orden = ["2.1.1", "2.2.0-alpha.1", "2.2.0-alpha.2", "2.2.0-alpha.10", "2.2.0-rc.1", "2.2.0", "2.2.1"]
        self.assertEqual(sorted(reversed(orden), key=sv.clave), orden)
        for malo in ("2.2", "2.2.0-beta.1", "2.2.0-alpha", "v2.2.0", "2.2.0-alpha.1x"):
            with self.assertRaises(ValueError, msg=malo):
                sv.partes(malo)

    def test_siguiente_alpha(self):
        self.assertEqual(sv.siguiente_alpha("2.1.1", "2.2.0"), "2.2.0-alpha.1")
        self.assertEqual(sv.siguiente_alpha("2.2.0-alpha.1", "2.2.0"), "2.2.0-alpha.2")
        self.assertEqual(sv.siguiente_alpha("2.2.0-alpha.9", "2.2.0"), "2.2.0-alpha.10")
        for actual, dev in (("2.2.0-rc.1", "2.2.0"), ("2.2.0", "2.2.0"), ("2.2.0", "2.1.9"), ("2.1.1", "2.2.0-alpha.1")):
            with self.assertRaises(ValueError, msg=(actual, dev)):
                sv.siguiente_alpha(actual, dev)

    def test_freno_de_preversiones(self):
        abiertos = [_t("T-001", "0", "Listo"), _t("T-002", "A", "Listo")]
        # Entrar en la 2.2.0 como alpha y subir alphas no frena aunque la etapa esté abierta.
        self.assertEqual(sv.freno("2.1.1", "2.2.0-alpha.1", abiertos, RFCS), [])
        self.assertEqual(sv.freno("2.2.0-alpha.1", "2.2.0-alpha.2", abiertos, RFCS), [])
        self.assertEqual(sv.freno("2.2.0-alpha.7", "2.2.0-rc.1", abiertos, RFCS), [])
        # La final sí frena, medida contra la última publicada.
        m = sv.freno("2.2.0-alpha.7", "2.2.0", abiertos, RFCS, publicada="2.1.1")
        self.assertTrue(any("T-001" in x and "T-002" in x for x in m), m)
        self.assertEqual(sv.freno("2.2.0-rc.1", "2.2.0", [_t("T-001", "0", "Hecho")], RFCS, publicada="2.1.1"), [])
        self.assertTrue(sv.freno("2.2.0-alpha.7", "2.2.0", [], RFCS))  # sin la publicada no se sabe qué cierra
        # Hacia atrás, repetidas o con mala forma.
        self.assertTrue(sv.freno("2.2.0", "2.2.0-alpha.1", [], RFCS))
        self.assertTrue(sv.freno("2.2.0-alpha.2", "2.2.0-alpha.2", [], RFCS))
        self.assertTrue(sv.freno("2.2.0-rc.1", "2.2.0-alpha.9", [], RFCS))
        self.assertTrue(any("empieza en" in x for x in sv.freno("2.1.1", "2.2.1-alpha.1", [], RFCS)))
        self.assertTrue(any("--rompe" in x for x in sv.freno("2.5.0", "3.0.0-alpha.1", [], RFCS)))
        self.assertEqual(sv.freno("2.5.0", "3.0.0-alpha.1", [_t("T-1", "E", "Listo")], RFCS, rompe="0009"), [])

    def test_sellos_con_preversion(self):
        self.assertTrue(sv.es_sello('version = "2.2.0-alpha.1"', "2.2.0-alpha.1"))
        self.assertTrue(sv.es_sello("PORTIX OS v2.2.0-alpha.1 (64-bit)", "2.2.0-alpha.1"))
        self.assertFalse(sv.es_sello('version = "2.2.0-alpha.10"', "2.2.0-alpha.1"))
        self.assertFalse(sv.es_sello('version = "2.2.0-alpha.1"', "2.2.0"))  # la final no es su preversión
        self.assertFalse(sv.es_sello("// [2.2.0-alpha.1] arreglo", "2.2.0-alpha.1"))

    def test_aplicar_ciclo_completo(self):
        """2.1.1 -> 2.2.0-alpha.1 -> alpha.2 -> 2.2.0 sobre ficheros de prueba, con version.rs incluido."""
        import tempfile
        from pathlib import Path
        with tempfile.TemporaryDirectory() as d:
            d = Path(d)
            vrs, prog = d / "version.rs", d / "main.rs"
            vrs.write_text('pub const PORTIX_VERSION_MAJOR: u32 = 2;\npub const PORTIX_VERSION_MINOR: u32 = 1;\n'
                           'pub const PORTIX_VERSION_PATCH: u32 = 1;\npub const PORTIX_VERSION_PRE: &str = "";\n'
                           'pub const PORTIX_VERSION: &str = "2.1.1";\n')
            prog.write_text('println!("httpd v2.1.1");\r\n// [2.1.1] historia\r\n// la 2.2.0 traerá esto\r\n')
            viejo = (sv.RAIZ, sv.VERSION_RS, sv.ficheros)
            sv.RAIZ, sv.VERSION_RS, sv.ficheros = d, vrs, lambda: iter([vrs, prog])
            try:
                import contextlib, io
                with contextlib.redirect_stdout(io.StringIO()):
                    sv.aplicar("2.1.1", "2.2.0-alpha.1", False)
                    t = vrs.read_text()
                    self.assertIn('PORTIX_VERSION: &str = "2.2.0-alpha.1"', t)
                    self.assertIn("MINOR: u32 = 2;", t)
                    self.assertIn("PATCH: u32 = 0;", t)
                    self.assertIn('PORTIX_VERSION_PRE: &str = "alpha.1";', t)
                    self.assertEqual(prog.read_bytes(),
                                     b'println!("httpd v2.2.0-alpha.1");\r\n// [2.1.1] historia\r\n// la 2.2.0 traer\xc3\xa1 esto\r\n')
                    sv.aplicar("2.2.0-alpha.1", "2.2.0-alpha.2", False)
                    self.assertIn('PORTIX_VERSION_PRE: &str = "alpha.2";', vrs.read_text())
                    self.assertIn(b"httpd v2.2.0-alpha.2", prog.read_bytes())
                    sv.aplicar("2.2.0-alpha.2", "2.2.0", False)
                    t = vrs.read_text()
                    self.assertIn('PORTIX_VERSION: &str = "2.2.0"', t)
                    self.assertIn('PORTIX_VERSION_PRE: &str = "";', t)
                    self.assertIn(b'httpd v2.2.0");', prog.read_bytes())
            finally:
                sv.RAIZ, sv.VERSION_RS, sv.ficheros = viejo


if __name__ == "__main__":
    unittest.main()
