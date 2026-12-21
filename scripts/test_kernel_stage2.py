#!/usr/bin/env python3
"""Pruebas unitarias de kernel/stage2 (una pasada desde 2.1.0); no prueban QEMU."""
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

    def test_pass(self):
        self.stage2.write_bytes(b"actual")
        with mock.patch.object(build, "build_kernel", return_value=6628) as kernel, \
             mock.patch.object(build, "assemble_stage2") as assembler:
            self.assertEqual(build.build_kernel_y_stage2(), 6628)
        kernel.assert_called_once_with()
        assembler.assert_called_once_with(6628)

    def test_without_stage2_no_compiles(self):
        with mock.patch.object(build, "build_kernel") as kernel:
            with self.assertRaisesRegex(RuntimeError, "Falta stage2"):
                build.build_kernel_y_stage2()
        kernel.assert_not_called()

    def test_assembled_identical_keeps_mtime(self):
        content = b"x" * (build.STAGE2_SECTORS * 512)
        self.stage2.write_bytes(content)
        mark = 1_600_000_000_000_000_000
        os.utime(self.stage2, ns=(mark, mark))
        def produce(cmd):
            self.assertIn("-DKERNEL_SECTORS=6628", cmd)
            Path(cmd[-1]).write_bytes(content)
        with mock.patch.object(build, "run", side_effect=produce):
            build.assemble_stage2(6628)
        self.assertEqual(self.stage2.read_bytes(), content)
        self.assertEqual(self.stage2.stat().st_mtime_ns, mark)
        self.assert_no_tmp()

    def test_assembled_new_replaces(self):
        self.stage2.write_bytes(b"anterior")
        content = b"y" * (build.STAGE2_SECTORS * 512)
        with mock.patch.object(build, "run", side_effect=lambda cmd: Path(cmd[-1]).write_bytes(content)):
            build.assemble_stage2(12)
        self.assertEqual(self.stage2.read_bytes(), content)
        self.assert_no_tmp()

    def test_error_nasm_preserves_previous_and_clean_temp(self):
        self.stage2.write_bytes(b"anterior")
        def fails(cmd):
            Path(cmd[-1]).write_bytes(b"incompleto")
            raise SystemExit(7)
        with mock.patch.object(build, "run", side_effect=fails):
            with self.assertRaises(SystemExit):
                build.assemble_stage2(12)
        self.assertEqual(self.stage2.read_bytes(), b"anterior")
        self.assert_no_tmp()

    def test_size_wrong_preserves_previous_and_clean_temp(self):
        self.stage2.write_bytes(b"anterior")
        with mock.patch.object(build, "run", side_effect=lambda cmd: Path(cmd[-1]).write_bytes(b"incompleto")):
            with self.assertRaisesRegex(RuntimeError, "esperado"):
                build.assemble_stage2(12)
        self.assertEqual(self.stage2.read_bytes(), b"anterior")
        self.assert_no_tmp()


if __name__ == "__main__":
    unittest.main()
