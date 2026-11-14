#!/usr/bin/env python3
import gzip
import tempfile
import unittest
from pathlib import Path
from scripts import analizar_t032_reintentos as a


def port(evento, puerto, valor, estado="0x100", bus="0x10"):
    return f"{evento} IDE PIO xx @ {puerto} (reg); val {valor}; bus {bus} IDEState {estado}\n"


def cmd(state="0x100", bus="0x10"):
    return f"ide_bus_exec_cmd IDE exec cmd: bus {bus}; state {state}; cmd 0xec\n"


def inicio():
    return [port("ide_ctrl_write", "0x3f6", "0x04"),
            port("ide_ctrl_write", "0x3f6", "0x00"),
            port("ide_ioport_write", "0x1f6", "0xa0"),
            port("ide_ioport_write", "0x1f7", "0xec"), cmd(),
            port("ide_ctrl_write", "0x3f6", "0x06")]


def intento(head, antes, despues, estado):
    return [port("ide_ioport_write", "0x1f6", head, antes),
            port("ide_status_read", "0x3f6", estado, despues)]


class Reintentos(unittest.TestCase):
    def test_identify_antes_del_reset_no_implica_handler(self):
        lineas = inicio() + intento("0xa0", "0x200", "0x200", "0x00") + [
            port("ide_ioport_write", "0x1f7", "0xec", "0x200"), cmd("0x200"),
            "ide_reset IDEstate 0x100\n"]
        r = a.analizar(lineas)
        self.assertTrue(r["cobertura"])
        self.assertFalse(r["reset_antes_identify"])
        self.assertFalse(r["identify_apunta_a_master_inicial"])
        self.assertEqual(r["muestra_intentos"][0]["estado_alt_despues"], "0x00")

    def test_reintentos_con_slave_antes_de_identify_no_rompen_cobertura(self):
        lineas = inicio() + intento("0xa0", "0x200", "0x200", "0x00")
        lineas += intento("0xb0", "0x200", "0x200", "0x00")
        lineas += ["ide_reset IDEstate 0x100\n"]
        lineas += intento("0xa0", "0x200", "0x100", "0x50")
        lineas += [port("ide_ioport_write", "0x1f7", "0xec"), cmd()]
        r = a.analizar(lineas)
        self.assertTrue(r["cobertura"])
        self.assertTrue(r["reset_antes_identify"])
        self.assertTrue(r["identify_apunta_a_master_inicial"])
        self.assertEqual((r["intentos_antes_identify"], r["intentos_a0"], r["intentos_b0"]), (3, 2, 1))
        self.assertEqual(r["intentos_antes_reset_master"], 2)

    def test_sin_identify_no_se_infiere_exito(self):
        r = a.analizar(inicio() + ["ide_reset IDEstate 0x100\n"])
        self.assertFalse(r["cobertura"])
        self.assertIsNone(r["identify_apunta_a_master_inicial"])
        self.assertIsNone(r["reset_antes_identify"])

    def test_otro_bus_y_reset_ajeno_no_cuentan(self):
        lineas = inicio() + ["ide_reset IDEstate 0x999\n", cmd("0x999", "0x999")]
        lineas += intento("0xa0", "0x200", "0x100", "0x50")
        lineas += ["ide_reset IDEstate 0x100\n", port("ide_ioport_write", "0x1f7", "0xec"), cmd()]
        r = a.analizar(lineas)
        self.assertEqual(len(r["reset_master_lineas"]), 1)
        self.assertTrue(r["identify_apunta_a_master_inicial"])

    def test_muestra_acotada_sin_perder_conteos(self):
        lineas = inicio()
        for _ in range(20): lineas += intento("0xa0", "0x200", "0x200", "0x00")
        r = a.analizar(lineas)
        self.assertEqual(r["intentos_antes_identify"], 20)
        self.assertEqual(len(r["muestra_intentos"]), 16)

    def test_gzip_truncado_no_se_acepta(self):
        with tempfile.TemporaryDirectory() as d:
            p = Path(d) / "t.gz"
            p.write_bytes(gzip.compress("".join(inicio()).encode())[:-5])
            with self.assertRaises((EOFError, OSError)):
                a.analizar_archivo(p)


if __name__ == "__main__":
    unittest.main(verbosity=2)
