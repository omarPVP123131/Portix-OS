#!/usr/bin/env python3
"""Controles sintéticos del analizador de trazas IDE para T-032."""
import gzip
import io
import tempfile
import unittest
from pathlib import Path
from unittest.mock import patch
import contextlib

if __package__:
    from . import analizar_t032_traza as a
else:
    import analizar_t032_traza as a


def ctrl(v, puerto=0x3f6, bus=0x1):
    return f"ide_ctrl_write IDE PIO wr @ 0x{puerto:x} (Device Control); val 0x{v:02x}; bus 0x{bus:x}\n"


def write(puerto, v, bus=0x1, state=0x2):
    return f"ide_ioport_write IDE PIO wr @ 0x{puerto:x} (registro); val 0x{v:02x}; bus 0x{bus:x} IDEState 0x{state:x}\n"


def read(puerto, v, bus=0x1):
    return f"ide_ioport_read IDE PIO rd @ 0x{puerto:x} (registro); val 0x{v:02x}; bus 0x{bus:x} IDEState 0x2\n"


def alt(v, puerto=0x3f6, bus=0x1):
    return f"ide_status_read IDE PIO rd @ 0x{puerto:x} (Alt Status); val 0x{v:02x}; bus 0x{bus:x}\n"


def ejecuta(v=0xec, bus=0x1):
    return f"ide_bus_exec_cmd IDE exec cmd: bus 0x{bus:x}; state 0x2; cmd 0x{v:02x}\n"


def ejemplo(valor_final=0x58):
    return [
        ctrl(0x0e), ctrl(0x0a),  # BIOS, no los confundir con los resets de v52
        ctrl(0x04), ctrl(0), write(0x1f6, 0xa0),
        read(0x1f7, 0xd0), read(0x1f7, 0x50),
        write(0x1f7, 0xec), ejecuta(), read(0x1f7, 0x58),
        ctrl(0x04), ctrl(0), ctrl(0x06, 0x376, 0x3),
        ctrl(0x06), alt(0), alt(0), ctrl(0x02), alt(0),
        write(0x1f6, 0xa0), alt(0x50), write(0x1f1, 0),
        write(0x1f7, 0xec), ejecuta(), alt(valor_final),
        write(0x1f6, 0xb0), write(0x1f1, 0, state=0x3),
    ]


class AnalizarTraza(unittest.TestCase):
    def test_dos_sondeos_y_transiciones(self):
        r = a.analizar(ejemplo())
        self.assertTrue(r["cobertura_del_patron"])
        self.assertEqual(r["primer_sondeo"]["identify_ejecutado_qemu"], 1)
        self.assertEqual(r["segundo_sondeo"]["identify_ejecutado_qemu"], 1)
        self.assertEqual(r["lecturas"]["primero_status_antes_identify"]["transiciones"], ["0xd0", "0x50"])
        self.assertEqual(r["lecturas"]["segundo_alt_durante_reset"]["por_valor"], {"0x00": 2})
        self.assertEqual(r["lecturas"]["segundo_alt_tras_seleccion"]["primera"], "0x50")
        self.assertEqual(r["lecturas"]["segundo_alt_tras_identify"]["primera"], "0x58")
        self.assertFalse(r["segundo_sondeo"]["qemu_mismo_state_tras_seleccionar_slave"])
        self.assertEqual(r["segundo_sondeo"]["qemu_state_master"], "0x2")
        self.assertEqual(r["segundo_sondeo"]["qemu_state_tras_seleccionar_slave"], "0x3")

    def test_misma_instancia_qemu_tras_seleccionar_slave(self):
        s = ejemplo(); s[-1] = write(0x1f1, 0, state=0x2)
        r = a.analizar(s)
        self.assertTrue(r["cobertura_del_patron"])
        self.assertTrue(r["segundo_sondeo"]["qemu_mismo_state_tras_seleccionar_slave"])

    def test_estado_cero_observado_no_se_transforma_en_exito(self):
        r = a.analizar(ejemplo(0))
        self.assertTrue(r["cobertura_del_patron"])
        self.assertEqual(r["lecturas"]["segundo_alt_tras_identify"]["primera"], "0x00")
        self.assertNotIn("arranque_ok", r)  # cobertura no equivale a PASS

    def test_identify_no_enviado_es_dato_no_exito(self):
        traza = ejemplo()
        i = traza.index(write(0x1f7, 0xec), 12)
        traza[i:i + 3] = []  # no emite IDENTIFY y pasa al slave
        r = a.analizar(traza)
        self.assertTrue(r["cobertura_del_patron"])
        self.assertFalse(r["segundo_sondeo"]["identify_escrito"])
        self.assertEqual(r["segundo_sondeo"]["identify_ejecutado_qemu"], 0)

    def test_truncado_y_estado_faltante_son_incompletos(self):
        self.assertFalse(a.analizar(ejemplo()[:-2])["cobertura_del_patron"])
        s = [l for l in ejemplo() if l != alt(0x58)]
        self.assertFalse(a.analizar(s)["cobertura_del_patron"])
        s = [l for l in ejemplo() if l != alt(0x50)]
        self.assertFalse(a.analizar(s)["cobertura_del_patron"])

    def test_comando_sin_evento_de_ejecucion_no_es_cobertura(self):
        s = ejemplo(); i = len(s) - 1 - s[::-1].index(ejecuta()); s.pop(i)
        self.assertFalse(a.analizar(s)["cobertura_del_patron"])

    def test_otros_puertos_y_bus_no_se_mezclan(self):
        s = ejemplo(); pos = s.index(alt(0x50))
        s[pos:pos] = [alt(0x7f, 0x376, 0x1), alt(0xff, 0x3f6, 0x9),
                      read(0x1f7, 0xee, 0x9), ejecuta(bus=0x9)]
        r = a.analizar(s)
        self.assertTrue(r["cobertura_del_patron"])
        self.assertEqual(r["lecturas"]["segundo_alt_tras_seleccion"]["por_valor"], {"0x50": 1})
        self.assertEqual(r["segundo_sondeo"]["identify_ejecutado_qemu"], 1)

    def test_histograma_acotado(self):
        l = a.Lecturas()
        for i in range(10000):
            l.agregar(i % 2)
        r = l.resultado()
        self.assertEqual(r["cantidad"], 10000)
        self.assertEqual(r["por_valor"], {"0x00": 5000, "0x01": 5000})
        self.assertEqual(len(r["transiciones"]), 32)
        self.assertEqual(r["transiciones_omitidas"], 9968)
        self.assertEqual(r["ultima"], "0x01")

    def test_gzip_y_archivo_plano(self):
        with tempfile.TemporaryDirectory() as d:
            texto = "".join(ejemplo())
            p, z = Path(d) / "traza.log", Path(d) / "traza.log.gz"
            p.write_text(texto, encoding="ascii")
            with gzip.open(z, "wt", encoding="ascii") as f: f.write(texto)
            with a.abrir(p) as f: plano = a.analizar(f)
            with a.abrir(z) as f: comprimido = a.analizar(f)
            self.assertEqual(plano, comprimido)

    def test_cli_no_acepta_archivo_ausente(self):
        out = io.StringIO()
        with patch("sys.argv", ["analizador", "/no/existe/traza.gz"]), contextlib.redirect_stdout(out):
            self.assertEqual(a.main(), 1)
        self.assertIn('"cobertura_del_patron": false', out.getvalue())

    def test_cli_no_acepta_gzip_truncado_aunque_tenga_la_ventana(self):
        with tempfile.TemporaryDirectory() as d:
            z = Path(d) / "truncada.log.gz"
            with gzip.open(z, "wt", encoding="ascii") as f:
                f.write("".join(ejemplo()) + "ruido al final\n" * 10)
            z.write_bytes(z.read_bytes()[:-4])
            out = io.StringIO()
            with patch("sys.argv", ["analizador", str(z)]), contextlib.redirect_stdout(out):
                self.assertEqual(a.main(), 1)
            self.assertIn('"cobertura_del_patron": false', out.getvalue())
            self.assertIn('"error":', out.getvalue())


if __name__ == "__main__":
    unittest.main(verbosity=2)
