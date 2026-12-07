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
        if sv.version_actual() != "2.1.1":
            self.skipTest("el código ya no es 2.1.1")
        abiertos = [t for t in sv._tablero().tickets() if t["Etapa"] in ("0", "A") and t["Estado"] != "Hecho"]
        r = subprocess.run([sys.executable, os.path.join(os.path.dirname(__file__), "subir_version.py"), "2.2.0", "--simular"],
                           capture_output=True, text=True)
        self.assertEqual(r.returncode, 1 if abiertos else 0, r.stdout + r.stderr)
        self.assertEqual("[FRENO]" in r.stdout, bool(abiertos))


if __name__ == "__main__":
    unittest.main()
