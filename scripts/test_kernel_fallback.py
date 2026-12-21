#!/usr/bin/env python3
"""Controles del ELF mínimo embebido por la build del kernel.

No compila ni arranca Portix: las comparaciones de binario y QEMU son aparte.
"""
from contextlib import ExitStack
import hashlib
import os
from pathlib import Path
import subprocess
import tempfile
import unittest
from unittest import mock

import build


class FallbackKernel(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory(prefix="portix-fallback-test-")
        self.addCleanup(self.tmp.cleanup)
        self.dir = Path(self.tmp.name)
        self.fallback = self.dir / "hello-kernel-fallback.elf"
        self.userland = self.dir / "hello.elf"
        self.stack = ExitStack()
        self.addCleanup(self.stack.close)
        self.stack.enter_context(mock.patch.object(build, "BUILD", self.dir))
        self.stack.enter_context(mock.patch.object(build, "HELLO_KERNEL_ELF", self.fallback))
        self.stack.enter_context(mock.patch.object(build, "log"))
        self.run = self.stack.enter_context(mock.patch.object(
            build, "run", side_effect=lambda cmd: subprocess.run(cmd, check=True, capture_output=True)))

    def assert_sin_temporales(self):
        self.assertEqual(list(self.dir.glob(".hello-kernel-*.tmp")), [])

    def test_elf_minimo_no_depende_del_hello_de_userland(self):
        self.userland.write_bytes(b"hello de userland, reemplazado despues del kernel")
        build.preparar_hello_kernel()
        primera = self.fallback.read_bytes()
        self.assertEqual(len(primera), 336)  # [T-058] con PT_NOTE y la nota Portix
        self.assertEqual(hashlib.sha256(primera).hexdigest(),
                         "ba1eb2fe5caf48df9fc76d5d3887392850105cd6c6deaa832ce5d69f62971c14")
        self.assertEqual(self.userland.read_bytes(), b"hello de userland, reemplazado despues del kernel")
        # Cambiar el hello posterior no debe alterar el fallback ni su mtime.
        self.userland.write_bytes(b"otro hello de userland")
        marca = 1_600_000_000_000_000_000
        os.utime(self.fallback, ns=(marca, marca))
        build.preparar_hello_kernel()
        self.assertEqual(self.fallback.read_bytes(), primera)
        self.assertEqual(self.fallback.stat().st_mtime_ns, marca)
        self.assertEqual(self.userland.read_bytes(), b"otro hello de userland")
        self.assert_sin_temporales()

    def test_repara_fallback_corrupto(self):
        self.fallback.write_bytes(b"corrupto")
        build.preparar_hello_kernel()
        self.assertEqual(hashlib.sha256(self.fallback.read_bytes()).hexdigest(),
                         "ba1eb2fe5caf48df9fc76d5d3887392850105cd6c6deaa832ce5d69f62971c14")
        self.assert_sin_temporales()

    def test_fallo_del_generador_conserva_el_anterior_y_limpia_temporal(self):
        self.fallback.write_bytes(b"fallback anterior")
        def falla(cmd):
            Path(cmd[-1]).write_bytes(b"salida incompleta")
            raise SystemExit(7)
        self.run.side_effect = falla
        with self.assertRaises(SystemExit):
            build.preparar_hello_kernel()
        self.assertEqual(self.fallback.read_bytes(), b"fallback anterior")
        self.assert_sin_temporales()

    def test_rechaza_cabecera_invalida_sin_reemplazar_anterior(self):
        self.fallback.write_bytes(b"fallback anterior")
        self.run.side_effect = lambda cmd: Path(cmd[-1]).write_bytes(b"no es ELF")
        with self.assertRaises(RuntimeError):
            build.preparar_hello_kernel()
        self.assertEqual(self.fallback.read_bytes(), b"fallback anterior")
        self.assert_sin_temporales()

    def test_build_kernel_prepara_fallback_antes_de_invocar_cargo(self):
        target = self.dir / "target.json"
        target.write_text("{}")
        eventos = []
        def interrumpe_cargo(cmd, **kwargs):
            eventos.append(cmd[0])
            raise RuntimeError("cargo simulado")
        self.run.side_effect = interrumpe_cargo
        with mock.patch.object(build, "TARGET_JSON_PATH", target), \
             mock.patch.object(build, "enlazar_si_cambia_lo_que_cargo_no_ve"), \
             mock.patch.object(build, "step"), \
             mock.patch.object(build, "preparar_hello_kernel", side_effect=lambda: eventos.append("fallback")):
            with self.assertRaisesRegex(RuntimeError, "cargo simulado"):
                build.build_kernel()
        self.assertEqual(eventos, ["fallback", "cargo"])


class FechasDeLoGenerado(unittest.TestCase):
    """[2.2.0] Lo generado no invalida el núcleo; isr.o/linker.ld sí lo reenlazan."""

    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory(prefix="portix-fechas-test-")
        self.addCleanup(self.tmp.cleanup)
        d = Path(self.tmp.name)
        (d / "src").mkdir()
        self.main = d / "src" / "main.rs"
        self.elf = d / "kernel"
        self.isr = d / "isr.o"
        for f in (self.main, self.elf, self.isr, d / "linker.ld", d / "t.json"):
            f.write_text("x")
            os.utime(f, (1_000_000_000, 1_000_000_000))
        os.utime(self.elf, (1_500_000_000, 1_500_000_000))
        self.stack = ExitStack()
        self.addCleanup(self.stack.close)
        for nombre, valor in (("KERNEL_DIR", d), ("ISROBJ", self.isr), ("TARGET_JSON_PATH", d / "t.json")):
            self.stack.enter_context(mock.patch.object(build, nombre, valor))
        self.stack.enter_context(mock.patch.object(build, "log"))

    def test_fecha_de_la_fuente(self):
        fuente = Path(self.tmp.name) / "fuente.asm"
        fuente.write_text("y")
        os.utime(fuente, (946_684_800, 946_684_800))
        build.fecha_de_la_fuente(self.isr, fuente)
        self.assertEqual(self.isr.stat().st_mtime, 946_684_800)

    def test_sin_cambios_no_toca_main(self):
        build.enlazar_si_cambia_lo_que_cargo_no_ve(self.elf)
        self.assertEqual(self.main.stat().st_mtime, 1_000_000_000)

    def test_isr_mas_nuevo_reenlaza(self):
        os.utime(self.isr, (1_600_000_000, 1_600_000_000))
        build.enlazar_si_cambia_lo_que_cargo_no_ve(self.elf)
        self.assertGreater(self.main.stat().st_mtime, 1_600_000_000)

    def test_sin_nucleo_enlazado_no_hace_nada(self):
        self.elf.unlink()
        build.enlazar_si_cambia_lo_que_cargo_no_ve(self.elf)
        self.assertEqual(self.main.stat().st_mtime, 1_000_000_000)


if __name__ == "__main__":
    unittest.main()
