#!/usr/bin/env python3
"""Pruebas unitarias del ciclo kernel/stage2; no prueban el instalador ni QEMU."""
from contextlib import ExitStack
import os
from pathlib import Path
import tempfile
import unittest
from unittest import mock

import build


class Stage2Kernel(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory(prefix="portix-stage2-test-")
        self.addCleanup(self.tmp.cleanup)
        self.dir = Path(self.tmp.name)
        self.stage2 = self.dir / "stage2.bin"
        self.kernel = self.dir / "kernel.bin"
        self.stack = ExitStack()
        self.addCleanup(self.stack.close)
        self.stack.enter_context(mock.patch.object(build, "BUILD", self.dir))
        self.stack.enter_context(mock.patch.object(build, "STAGE2BIN", self.stage2))
        self.stack.enter_context(mock.patch.object(build, "KERNELBIN", self.kernel))
        self.stack.enter_context(mock.patch.object(build, "log"))
        self.stack.enter_context(mock.patch.object(build, "step"))

    def assert_no_tmp(self):
        self.assertEqual(list(self.dir.glob(".stage2-*.tmp")), [])

    def test_estable_una_pasada(self):
        self.stage2.write_bytes(b"actual")
        def compilar():
            self.kernel.write_bytes(b"cabecera" + self.stage2.read_bytes() + b"cola")
            return 6628
        with mock.patch.object(build, "build_kernel", side_effect=compilar) as kernel, \
             mock.patch.object(build, "assemble_stage2") as assembler:
            self.assertEqual(build.build_kernel_y_stage2(), 6628)
        kernel.assert_called_once_with()
        assembler.assert_called_once_with(6628)

    def test_stage2_cambiado_recompila_y_usa_ultimo_payload(self):
        self.stage2.write_bytes(b"anterior")
        incrustados = []
        def kernel():
            incrustados.append(self.stage2.read_bytes())
            self.kernel.write_bytes(b"cabecera" + incrustados[-1] + b"cola")
            return 6628
        def assembler(sectores):
            self.assertEqual(sectores, 6628)
            self.stage2.write_bytes(b"actual")
        with mock.patch.object(build, "build_kernel", side_effect=kernel), \
             mock.patch.object(build, "assemble_stage2", side_effect=assembler):
            self.assertEqual(build.build_kernel_y_stage2(), 6628)
        self.assertEqual(incrustados, [b"anterior", b"actual"])
        self.assertEqual(incrustados[-1], self.stage2.read_bytes())

    def test_bytes_estables_pero_payload_obsoleto_no_pasan(self):
        self.stage2.write_bytes(b"nuevo")
        self.kernel.write_bytes(b"cabecera" + b"anterior" + b"cola")
        with mock.patch.object(build, "build_kernel", return_value=1), \
             mock.patch.object(build, "assemble_stage2"):
            with self.assertRaisesRegex(RuntimeError, "no aparece embebido"):
                build.build_kernel_y_stage2()

    def test_no_convergencia_aborta(self):
        self.stage2.write_bytes(b"A")
        def cambiar(_):
            self.stage2.write_bytes(b"B" if self.stage2.read_bytes() == b"A" else b"A")
        with mock.patch.object(build, "build_kernel", return_value=1) as kernel, \
             mock.patch.object(build, "assemble_stage2", side_effect=cambiar):
            with self.assertRaisesRegex(RuntimeError, "no convergieron"):
                build.build_kernel_y_stage2(max_intentos=4)
        self.assertEqual(kernel.call_count, 4)

    def test_sin_stage2_no_compila_y_max_intentos_se_valida(self):
        with mock.patch.object(build, "build_kernel") as kernel:
            with self.assertRaisesRegex(RuntimeError, "Falta stage2"):
                build.build_kernel_y_stage2()
            with self.assertRaises(ValueError):
                build.build_kernel_y_stage2(max_intentos=0)
        kernel.assert_not_called()

    def test_ensamblado_identico_conserva_mtime(self):
        contenido = b"x" * (build.STAGE2_SECTORS * 512)
        self.stage2.write_bytes(contenido)
        marca = 1_600_000_000_000_000_000
        os.utime(self.stage2, ns=(marca, marca))
        def produce(cmd):
            self.assertIn("-DKERNEL_SECTORS=6628", cmd)
            Path(cmd[-1]).write_bytes(contenido)
        with mock.patch.object(build, "run", side_effect=produce):
            build.assemble_stage2(6628)
        self.assertEqual(self.stage2.read_bytes(), contenido)
        self.assertEqual(self.stage2.stat().st_mtime_ns, marca)
        self.assert_no_tmp()

    def test_ensamblado_nuevo_reemplaza(self):
        self.stage2.write_bytes(b"anterior")
        contenido = b"y" * (build.STAGE2_SECTORS * 512)
        with mock.patch.object(build, "run", side_effect=lambda cmd: Path(cmd[-1]).write_bytes(contenido)):
            build.assemble_stage2(12)
        self.assertEqual(self.stage2.read_bytes(), contenido)
        self.assert_no_tmp()

    def test_error_nasm_preserva_anterior_y_limpia_temporal(self):
        self.stage2.write_bytes(b"anterior")
        def falla(cmd):
            Path(cmd[-1]).write_bytes(b"incompleto")
            raise SystemExit(7)
        with mock.patch.object(build, "run", side_effect=falla):
            with self.assertRaises(SystemExit):
                build.assemble_stage2(12)
        self.assertEqual(self.stage2.read_bytes(), b"anterior")
        self.assert_no_tmp()

    def test_tamano_incorrecto_preserva_anterior_y_limpia_temporal(self):
        self.stage2.write_bytes(b"anterior")
        with mock.patch.object(build, "run", side_effect=lambda cmd: Path(cmd[-1]).write_bytes(b"incompleto")):
            with self.assertRaisesRegex(RuntimeError, "esperado"):
                build.assemble_stage2(12)
        self.assertEqual(self.stage2.read_bytes(), b"anterior")
        self.assert_no_tmp()


if __name__ == "__main__":
    unittest.main()
