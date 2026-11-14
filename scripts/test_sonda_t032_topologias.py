#!/usr/bin/env python3
import unittest
from pathlib import Path
from scripts import sonda_t032_topologias as s


class TopologiasT032(unittest.TestCase):
    def test_inventario_exacta_y_crlf(self):
        texto = ("ruido\r\nATA [pri/master] ATA   LBA48  2085 MiB  QEMU HARDDISK\r\n"
                 "ATA [sec/slave ] ATAPI LBA28  0 MiB  QEMU DVD-ROM\r\n")
        self.assertEqual(s.inventario(texto), {"pri/master": "ATA", "sec/slave": "ATAPI"})

    def test_no_confunde_ata_con_atapi(self):
        self.assertEqual(s.inventario("ATA [sec/master] ATAPI LBA28\n"), {"sec/master": "ATAPI"})

    def test_rechaza_inventario_duplicado(self):
        with self.assertRaises(ValueError):
            s.inventario("ATA [pri/master] ATA LBA48\nATA [pri/master] ATA LBA28\n")

    def test_descarta_log_que_no_es_linea_exacta(self):
        self.assertEqual(s.inventario("x ATA [pri/master] ATA LBA48\n"), {})

    def test_argumentos_snapshot_sin_archivo_para_atapi(self):
        a = s.argumentos(3, "ata", Path("/tmp/prueba"))
        self.assertEqual(a[0], "-drive")
        self.assertIn("index=3", a[1])
        self.assertIn("snapshot=on", a[1])
        self.assertNotIn("readonly=on", a[1])
        self.assertEqual(s.argumentos(2, "atapi"), ["-drive", "if=ide,index=2,media=cdrom"])
        self.assertEqual(s.argumentos(None, None), [])
        for args in [(0, "ata"), (4, "ata"), (None, "ata"), (1, "otro")]:
            with self.assertRaises(ValueError):
                s.argumentos(*args)

    def test_todos_los_casos_conservan_master_arranque_y_sin_pares_ficticios(self):
        for nombre, (indice, tipo, esperado) in s.CASOS.items():
            self.assertEqual(esperado.get("pri/master"), "ATA", nombre)
            self.assertEqual(len(esperado), 1 if indice is None else 2, nombre)


if __name__ == "__main__":
    unittest.main(verbosity=2)
