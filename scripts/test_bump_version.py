"""Pruebas de scripts/bump_version.py (sellos de versión del código)."""
import os
import subprocess
import sys
import unittest

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import bump_version as sv  # noqa: E402


class Stamps(unittest.TestCase):
    def test_stamps(self):
        for line in ('println!("portix-wm v2.1.0 (gestor de ventanas)");',
                      'version = "2.1.0"',
                      'pub const PORTIX_VERSION: &str = "2.1.0";',
                      "Server: Portix-httpd/2.1.0\\r\\n"):
            self.assertTrue(sv.is_stamp(line, "2.1.0"), line)

    def test_mentions_historical(self):
        for line in ("// [2.1.0] fchmodat2 (Linux 6.6)",
                      "// Hasta 2.1.0 toda la pila llamaba a e1000",
                      "# desde 2.1.0, las herramientas GNU",
                      "Eliminadas en 2.1.0: portix-uefi",
                      "# 2.1.0: sin cp/mv/rm la terminal no servía",
                      "(lo único que había hasta la 2.1.0)"):
            self.assertFalse(sv.is_stamp(line, "2.1.0"), line)

    def test_others_versions(self):
        self.assertFalse(sv.is_stamp('version = "2.1.10"', "2.1.1"))
        self.assertFalse(sv.is_stamp("git version 2.44.0", "2.4.0"))
        self.assertFalse(sv.is_stamp("libc 12.1.0", "2.1.0"))

    def test_tree_without_stamps_old(self):
        r = subprocess.run([sys.executable, os.path.join(os.path.dirname(__file__), "bump_version.py"), "--check"],
                           capture_output=True, text=True)
        self.assertEqual(r.returncode, 0, r.stdout + r.stderr)



def _t(id_, stage, state, rfc="0014"):
    return {"ID": id_, "Etapa": stage, "Estado": state, "RFC": rfc}


RFCS = [{"RFC": "0009", "Estado": "Aprobada (dirección)"}, {"RFC": "0016", "Estado": "Aprobada"},
        {"RFC": "0099", "Estado": "Borrador"}]


class Brake(unittest.TestCase):
    """T-142: la menor no sube con tickets de su etapa abiertos; la mayor exige una RFC aprobada."""

    def test_smaller_with_ticket_open_of_stage(self):
        for stage in ("0", "A"):
            m = sv.brake("2.1.1", "2.2.0", [_t("T-001", stage, "Listo"), _t("T-002", "B", "En espera")], RFCS)
            self.assertEqual(len(m), 1, m)
            self.assertIn("T-001", m[0])
            self.assertNotIn("T-002", m[0])

    def test_smaller_with_stage_done(self):
        self.assertEqual(sv.brake("2.1.1", "2.2.0", [_t("T-001", "0", "Hecho"), _t("T-002", "B", "Listo")], RFCS), [])

    def test_patch_without_brake(self):
        self.assertEqual(sv.brake("2.2.0", "2.2.1", [_t("T-001", "B", "Listo")], RFCS), [])

    def test_larger_requires_rfc_approved(self):
        ts = [_t("T-001", "E", "Hecho")]
        self.assertTrue(any("--breaking" in m for m in sv.brake("2.5.0", "3.0.0", ts, RFCS)))
        self.assertTrue(any("no está aprobada" in m for m in sv.brake("2.5.0", "3.0.0", ts, RFCS, breaks="0099")))
        self.assertEqual(sv.brake("2.5.0", "3.0.0", ts, RFCS, breaks="0009"), [])
        self.assertTrue(any("tickets sin" in m for m in sv.brake("2.5.0", "3.0.0", [_t("T-1", "E", "Listo")], RFCS, breaks="0009")))

    def test_smaller_without_stage_is_line_of_product(self):
        ts = [_t("T-001", "B", "Hecho"), _t("T-114", "producto", "Hecho", "0016")]
        self.assertTrue(any("--product" in m for m in sv.brake("3.0.0", "3.1.0", ts, RFCS)))
        self.assertEqual(sv.brake("3.0.0", "3.1.0", ts, RFCS, product="0016"), [])
        ts.append(_t("T-002", "B", "Listo"))
        self.assertTrue(any("etapa B" in m for m in sv.brake("3.0.0", "3.1.0", ts, RFCS, product="0016")))

    def test_jumps_rare(self):
        self.assertTrue(sv.brake("2.2.0", "2.1.9", [], RFCS))
        self.assertTrue(any("empieza en" in m for m in sv.brake("2.1.1", "2.2.3", [_t("T-1", "0", "Hecho")], RFCS)))

    def test_simulate_2_2_0_with_plan_real(self):
        """El criterio de T-142 con el TICKETS.md real: frena mientras quede abierto un ticket de 0 o A."""
        actual = sv.version_actual()
        if not (actual == "2.1.1" or (sv.base(actual) == (2, 2, 0) and sv.parts(actual)[3])):
            self.skipTest("el código ya no es 2.1.1 ni una preversión de la 2.2.0")
        opened_items = [t for t in sv._board().tickets() if t["Etapa"] in ("0", "A") and t["Estado"] != "Hecho"]
        r = subprocess.run([sys.executable, os.path.join(os.path.dirname(__file__), "bump_version.py"), "2.2.0", "--dry-run"],
                           capture_output=True, text=True)
        self.assertEqual(r.returncode, 1 if opened_items else 0, r.stdout + r.stderr)
        self.assertEqual("[FRENO]" in r.stdout, bool(opened_items))


class Preversiones(unittest.TestCase):
    """T-232: 2.2.0-alpha.N por ticket certificado; el freno de etapa, solo en la final."""

    def test_command_of_semver(self):
        command = ["2.1.1", "2.2.0-alpha.1", "2.2.0-alpha.2", "2.2.0-alpha.10", "2.2.0-rc.1", "2.2.0", "2.2.1"]
        self.assertEqual(sorted(reversed(command), key=sv.key), command)
        for bad in ("2.2", "2.2.0-beta.1", "2.2.0-alpha", "v2.2.0", "2.2.0-alpha.1x"):
            with self.assertRaises(ValueError, msg=bad):
                sv.parts(bad)

    def test_next_alpha(self):
        self.assertEqual(sv.next_alpha("2.1.1", "2.2.0"), "2.2.0-alpha.1")
        self.assertEqual(sv.next_alpha("2.2.0-alpha.1", "2.2.0"), "2.2.0-alpha.2")
        self.assertEqual(sv.next_alpha("2.2.0-alpha.9", "2.2.0"), "2.2.0-alpha.10")
        for actual, dev in (("2.2.0-rc.1", "2.2.0"), ("2.2.0", "2.2.0"), ("2.2.0", "2.1.9"), ("2.1.1", "2.2.0-alpha.1")):
            with self.assertRaises(ValueError, msg=(actual, dev)):
                sv.next_alpha(actual, dev)

    def test_brake_of_prereleases(self):
        opened_items = [_t("T-001", "0", "Listo"), _t("T-002", "A", "Listo")]
        # Entrar en la 2.2.0 como alpha y subir alphas no frena aunque la etapa esté abierta.
        self.assertEqual(sv.brake("2.1.1", "2.2.0-alpha.1", opened_items, RFCS), [])
        self.assertEqual(sv.brake("2.2.0-alpha.1", "2.2.0-alpha.2", opened_items, RFCS), [])
        self.assertEqual(sv.brake("2.2.0-alpha.7", "2.2.0-rc.1", opened_items, RFCS), [])
        # La final sí frena, medida contra la última publicada.
        m = sv.brake("2.2.0-alpha.7", "2.2.0", opened_items, RFCS, published="2.1.1")
        self.assertTrue(any("T-001" in x and "T-002" in x for x in m), m)
        self.assertEqual(sv.brake("2.2.0-rc.1", "2.2.0", [_t("T-001", "0", "Hecho")], RFCS, published="2.1.1"), [])
        self.assertTrue(sv.brake("2.2.0-alpha.7", "2.2.0", [], RFCS))  # sin la publicada no se sabe qué cierra
        # Hacia atrás, repetidas o con mala forma.
        self.assertTrue(sv.brake("2.2.0", "2.2.0-alpha.1", [], RFCS))
        self.assertTrue(sv.brake("2.2.0-alpha.2", "2.2.0-alpha.2", [], RFCS))
        self.assertTrue(sv.brake("2.2.0-rc.1", "2.2.0-alpha.9", [], RFCS))
        self.assertTrue(any("empieza en" in x for x in sv.brake("2.1.1", "2.2.1-alpha.1", [], RFCS)))
        self.assertTrue(any("--breaking" in x for x in sv.brake("2.5.0", "3.0.0-alpha.1", [], RFCS)))
        self.assertEqual(sv.brake("2.5.0", "3.0.0-alpha.1", [_t("T-1", "E", "Listo")], RFCS, breaks="0009"), [])

    def test_stamps_with_prerelease(self):
        self.assertTrue(sv.is_stamp('version = "2.2.0-alpha.1"', "2.2.0-alpha.1"))
        self.assertTrue(sv.is_stamp("PORTIX OS v2.2.0-alpha.1 (64-bit)", "2.2.0-alpha.1"))
        self.assertFalse(sv.is_stamp('version = "2.2.0-alpha.10"', "2.2.0-alpha.1"))
        self.assertFalse(sv.is_stamp('version = "2.2.0-alpha.1"', "2.2.0"))  # la final no es su preversión
        self.assertFalse(sv.is_stamp("// [2.2.0-alpha.1] arreglo", "2.2.0-alpha.1"))

    def test_apply_cycle_full(self):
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
            old = (sv.ROOT, sv.VERSION_RS, sv.files)
            sv.ROOT, sv.VERSION_RS, sv.files = d, vrs, lambda: iter([vrs, prog])
            try:
                import contextlib, io
                with contextlib.redirect_stdout(io.StringIO()):
                    sv.apply("2.1.1", "2.2.0-alpha.1", False)
                    t = vrs.read_text()
                    self.assertIn('PORTIX_VERSION: &str = "2.2.0-alpha.1"', t)
                    self.assertIn("MINOR: u32 = 2;", t)
                    self.assertIn("PATCH: u32 = 0;", t)
                    self.assertIn('PORTIX_VERSION_PRE: &str = "alpha.1";', t)
                    self.assertEqual(prog.read_bytes(),
                                     b'println!("httpd v2.2.0-alpha.1");\r\n// [2.1.1] historia\r\n// la 2.2.0 traer\xc3\xa1 esto\r\n')
                    sv.apply("2.2.0-alpha.1", "2.2.0-alpha.2", False)
                    self.assertIn('PORTIX_VERSION_PRE: &str = "alpha.2";', vrs.read_text())
                    self.assertIn(b"httpd v2.2.0-alpha.2", prog.read_bytes())
                    sv.apply("2.2.0-alpha.2", "2.2.0", False)
                    t = vrs.read_text()
                    self.assertIn('PORTIX_VERSION: &str = "2.2.0"', t)
                    self.assertIn('PORTIX_VERSION_PRE: &str = "";', t)
                    self.assertIn(b'httpd v2.2.0");', prog.read_bytes())
            finally:
                sv.ROOT, sv.VERSION_RS, sv.files = old


if __name__ == "__main__":
    unittest.main()
