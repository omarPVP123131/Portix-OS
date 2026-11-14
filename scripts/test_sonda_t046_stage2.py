#!/usr/bin/env python3
"""Controles de la observación BIOS del disco secundario T-046."""
import hashlib
import tempfile
import unittest
from pathlib import Path
from unittest.mock import patch

if __package__:
    from . import sonda_t046_stage2 as s
else:
    import sonda_t046_stage2 as s

REGISTROS = """CPU#0
EAX=00000400 EBX=fd000000 ECX=0000156c EDX=002901f7
EIP=00008541 EFL=00000046 [---Z-P-] CPL=0
CS =0018 00000000 ffffffff 00cf9a00 DPL=0 CS32 [-R-]
CR0=00000011 CR2=00000000 CR3=00000000 CR4=00000000
"""
MEMORIA = "0000000000008540: 0xec 0xa8 0x40 0x74 0xfb\r\n"


class Stage2(unittest.TestCase):
    def test_solo_un_disco_y_no_otro_dispositivo(self):
        cmd = ["qemu-system-x86_64", "-drive", "file=privado,format=raw,if=ide,index=0,media=disk",
               "-drive", "file=patron,format=raw,if=none,id=drive-sata0"]
        nuevo = s.cambiar_slot(cmd)
        self.assertEqual(nuevo[2], "file=privado,format=raw,if=ide,index=2,media=disk")
        self.assertEqual(nuevo[4], cmd[4]); self.assertIn("index=0", cmd[2])
        with self.assertRaises(ValueError): s.cambiar_slot(["echo", *cmd[1:]])
        with self.assertRaises(ValueError): s.cambiar_slot(cmd + cmd[1:3])
        with self.assertRaises(ValueError): s.cambiar_slot(["qemu-system-x86_64"])

    def test_stage2_completo_tiene_que_coincidir(self):
        with tempfile.TemporaryDirectory() as d:
            p = Path(d) / "img"
            stage = b"v52 simulado" * 4
            p.write_bytes(bytes(512) + stage)
            with patch.object(s, "STAGE2_BYTES", len(stage)), \
                 patch.object(s, "STAGE2_SHA256", hashlib.sha256(stage).hexdigest()):
                s.comprobar_stage2(p)
                p.write_bytes(bytes(512) + stage[:-1] + b"X")
                with self.assertRaises(ValueError): s.comprobar_stage2(p)
                p.write_bytes(bytes(512) + stage[:-1])
                with self.assertRaises(ValueError): s.comprobar_stage2(p)

    def test_registros_y_bytes(self):
        reg = s.extraer_registros(REGISTROS)
        self.assertEqual(reg, {"eax": 0x400, "edx": 0x2901f7, "eip": 0x8541, "cs": 0x18, "cr0": 0x11})
        self.assertEqual(s.extraer_bytes(MEMORIA), s.BYTES_BUCLE)
        with self.assertRaises(ValueError): s.extraer_registros(REGISTROS.replace("EIP=", "NINGUNO="))

    def test_bucle_exige_codigo_dispositivo_y_pc(self):
        with tempfile.TemporaryDirectory() as d:
            p = Path(d) / "img"; b = bytearray(512 + 0x8000)
            off = 512 + s.BUCLE - 0x8000; b[off:off + 5] = s.BYTES_BUCLE; p.write_bytes(b)
            reg = s.extraer_registros(REGISTROS)
            self.assertTrue(s.comprobar_bucle(reg, s.BYTES_BUCLE, p, "", ["ide1-hd0"])[0])
            for key, bad in (("eip", 0x8545), ("edx", 0x170), ("eax", 0x40), ("cs", 0xf000), ("cr0", 0)):
                r = dict(reg); r[key] = bad
                self.assertFalse(s.comprobar_bucle(r, s.BYTES_BUCLE, p, "", ["ide1-hd0"])[0])
            self.assertFalse(s.comprobar_bucle(reg, b"00000", p, "", ["ide1-hd0"])[0])
            self.assertFalse(s.comprobar_bucle(reg, s.BYTES_BUCLE, p, "", ["ide0-hd0", "ide1-hd0"])[0])
            self.assertFalse(s.comprobar_bucle(reg, s.BYTES_BUCLE, p, "[  OK ] SERIAL", ["ide1-hd0"])[0])
            b[off] ^= 1; p.write_bytes(b)
            self.assertFalse(s.comprobar_bucle(reg, s.BYTES_BUCLE, p, "", ["ide1-hd0"])[0])


if __name__ == "__main__":
    unittest.main(verbosity=2)
