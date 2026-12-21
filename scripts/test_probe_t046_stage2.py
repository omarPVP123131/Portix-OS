#!/usr/bin/env python3
"""Controles de la observación BIOS del disco secundario T-046."""
import hashlib
import tempfile
import unittest
from pathlib import Path
from unittest.mock import patch

if __package__:
    from . import probe_t046_stage2 as s
else:
    import probe_t046_stage2 as s

RECORDS = """CPU#0
EAX=00000400 EBX=fd000000 ECX=0000156c EDX=002901f7
EIP=00008541 EFL=00000046 [---Z-P-] CPL=0
CS =0018 00000000 ffffffff 00cf9a00 DPL=0 CS32 [-R-]
CR0=00000011 CR2=00000000 CR3=00000000 CR4=00000000
"""
MEMORY = "0000000000008540: 0xec 0xa8 0x40 0x74 0xfb\r\n"


class Stage2(unittest.TestCase):
    def test_only_disk_and_no_other_device(self):
        cmd = ["qemu-system-x86_64", "-drive", "file=privado,format=raw,if=ide,index=0,media=disk",
               "-drive", "file=patron,format=raw,if=none,id=drive-sata0"]
        new = s.change_slot(cmd)
        self.assertEqual(new[2], "file=privado,format=raw,if=ide,index=2,media=disk")
        self.assertEqual(new[4], cmd[4]); self.assertIn("index=0", cmd[2])
        with self.assertRaises(ValueError): s.change_slot(["echo", *cmd[1:]])
        with self.assertRaises(ValueError): s.change_slot(cmd + cmd[1:3])
        with self.assertRaises(ValueError): s.change_slot(["qemu-system-x86_64"])

    def test_stage2_full_has_that_match(self):
        with tempfile.TemporaryDirectory() as d:
            p = Path(d) / "img"
            stage = b"v52 simulado" * 4
            p.write_bytes(bytes(512) + stage)
            with patch.object(s, "STAGE2_BYTES", len(stage)), \
                 patch.object(s, "STAGE2_SHA256", hashlib.sha256(stage).hexdigest()):
                s.check_stage2(p)
                p.write_bytes(bytes(512) + stage[:-1] + b"X")
                with self.assertRaises(ValueError): s.check_stage2(p)
                p.write_bytes(bytes(512) + stage[:-1])
                with self.assertRaises(ValueError): s.check_stage2(p)

    def test_records_and_bytes(self):
        reg = s.extract_records(RECORDS)
        self.assertEqual(reg, {"eax": 0x400, "edx": 0x2901f7, "eip": 0x8541, "cs": 0x18, "cr0": 0x11})
        self.assertEqual(s.extract_bytes(MEMORY), s.BYTES_LOOP)
        with self.assertRaises(ValueError): s.extract_records(RECORDS.replace("EIP=", "NINGUNO="))

    def test_loop_requires_code_device_and_pc(self):
        with tempfile.TemporaryDirectory() as d:
            p = Path(d) / "img"; b = bytearray(512 + 0x8000)
            off = 512 + s.LOOP - 0x8000; b[off:off + 5] = s.BYTES_LOOP; p.write_bytes(b)
            reg = s.extract_records(RECORDS)
            self.assertTrue(s.check_loop(reg, s.BYTES_LOOP, p, "", ["ide1-hd0"])[0])
            for key, bad in (("eip", 0x8545), ("edx", 0x170), ("eax", 0x40), ("cs", 0xf000), ("cr0", 0)):
                r = dict(reg); r[key] = bad
                self.assertFalse(s.check_loop(r, s.BYTES_LOOP, p, "", ["ide1-hd0"])[0])
            self.assertFalse(s.check_loop(reg, b"00000", p, "", ["ide1-hd0"])[0])
            self.assertFalse(s.check_loop(reg, s.BYTES_LOOP, p, "", ["ide0-hd0", "ide1-hd0"])[0])
            self.assertFalse(s.check_loop(reg, s.BYTES_LOOP, p, "[  OK ] SERIAL", ["ide1-hd0"])[0])
            b[off] ^= 1; p.write_bytes(b)
            self.assertFalse(s.check_loop(reg, s.BYTES_LOOP, p, "", ["ide1-hd0"])[0])


if __name__ == "__main__":
    unittest.main(verbosity=2)
