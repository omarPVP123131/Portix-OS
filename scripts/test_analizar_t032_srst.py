#!/usr/bin/env python3
import gzip
import tempfile
import unittest
from pathlib import Path

from scripts import analizar_t032_srst as s


def escritura(puerto, valor, estado="0xaaa", bus="0x10"):
    return f"ide_ioport_write IDE PIO wr @ {puerto} (X); val {valor}; bus {bus} IDEState {estado}\n"


def ctrl(valor, bus="0x10"):
    return f"ide_ctrl_write IDE PIO wr @ 0x3f6 (Device Control); val {valor}; bus {bus}\n"


def alt(valor, estado, bus="0x10"):
    return f"ide_status_read IDE PIO rd @ 0x3f6 (Alt Status); val {valor}; bus {bus}; IDEState {estado}\n"


def ejec(estado="0xaaa", bus="0x10"):
    return f"ide_bus_exec_cmd IDE exec cmd: bus {bus}; state {estado}; cmd 0xec\n"


def muestra(reset_antes=True, master_funciona=True, reset_hasta_final=True):
    m, sl = "0xaaa", "0xbbb"
    pre = [ctrl("0x04"), ctrl("0x00"), escritura("0x1f6", "0xa0", m),
           escritura("0x1f7", "0xec", m), ejec(m), ctrl("0x04"), ctrl("0x00"), ctrl("0x06")]
    if reset_antes and reset_hasta_final: pre += ["ide_reset IDEstate 0xaaa\n"]
    real = m if master_funciona else sl
    pre += [ctrl("0x02"), escritura("0x1f6", "0xa0", sl), alt("0x50" if master_funciona else "0x00", real),
            escritura("0x1f1", "0x00", real), escritura("0x1f7", "0xec", real), ejec(real),
            escritura("0x1f6", "0xb0", real), escritura("0x1f1", "0x00", sl)]
    if not reset_antes and reset_hasta_final: pre += ["ide_reset IDEstate 0xaaa\n"]
    return pre


class TestAnalizarSRST(unittest.TestCase):
    def test_control_reset_antes_y_master_real(self):
        d = s.analizar(muestra())
        self.assertTrue(d["cobertura"])
        self.assertTrue(d["reset_master_antes_de_seleccion"])
        self.assertTrue(d["identify_apunta_al_primer_master"])
        self.assertTrue(d["coincide_con_primer_master"])
        self.assertEqual(d["estado_alternativo_tras_seleccion"], "0x50")

    def test_fallo_reset_tardio_y_master_no_seleccionado(self):
        d = s.analizar(muestra(reset_antes=False, master_funciona=False))
        self.assertTrue(d["cobertura"])
        self.assertFalse(d["reset_master_antes_de_seleccion"])
        self.assertFalse(d["reset_master_antes_de_identify"])
        self.assertFalse(d["coincide_con_primer_master"])
        self.assertFalse(d["identify_apunta_al_primer_master"])
        self.assertEqual(d["state_despues_seleccion_master"], d["state_tras_seleccion_slave"])
        self.assertEqual(d["estado_alternativo_tras_seleccion"], "0x00")

    def test_sin_reset_observado_no_inventa_orden(self):
        d = s.analizar(muestra(reset_hasta_final=False))
        self.assertTrue(d["cobertura"])
        self.assertIsNone(d["reset_master_antes_de_seleccion"])
        self.assertIsNone(d["reset_master_antes_de_identify"])

    def test_eventos_de_otros_buses_no_se_mezclan(self):
        lines = muestra()
        lines.insert(1, ctrl("0x06", "0x20"))
        lines.insert(4, ejec("0xfff", "0x20"))
        d = s.analizar(lines)
        self.assertEqual(d["primer_master_state"], "0xaaa")
        self.assertEqual(d["bus_primario"], "0x10")
        self.assertTrue(d["cobertura"])

    def test_no_reclamar_cobertura_si_falta_identify(self):
        lines = [x for x in muestra() if not x.startswith("ide_bus_exec_cmd")]
        d = s.analizar(lines)
        self.assertFalse(d["cobertura"])
        self.assertIsNone(d["coincide_con_primer_master"])

    def test_gzip_crc_y_truncamiento_se_comprueban_hasta_final(self):
        with tempfile.TemporaryDirectory() as d:
            p = Path(d) / "trace.gz"
            with gzip.open(p, "wt") as f: f.writelines(muestra())
            self.assertTrue(s.analizar_archivo(p)["cobertura"])
            raw = bytearray(p.read_bytes()); raw[-5] ^= 0x40; p.write_bytes(raw)
            with self.assertRaises((OSError, EOFError)): s.analizar_archivo(p)

    def test_trazas_reales_de_fallo_y_control_si_estan_disponibles(self):
        base = Path(__file__).resolve().parents[1] / "docs/evidencias/b203"
        malo = base / "t032-v52r2-busqueda-c-03-ide.log.gz"
        bueno = base / "t032-v52r2-busqueda-c-02-ide.log.gz"
        if not malo.exists() or not bueno.exists():
            self.skipTest("trazas reales no presentes")
        a, b = s.analizar_archivo(malo), s.analizar_archivo(bueno)
        self.assertTrue(a["cobertura"] and b["cobertura"])
        self.assertFalse(a["coincide_con_primer_master"])
        self.assertFalse(a["reset_master_antes_de_identify"])
        self.assertTrue(b["coincide_con_primer_master"])
        self.assertTrue(b["reset_master_antes_de_identify"])


if __name__ == "__main__":
    unittest.main(verbosity=2)
