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

    def assert_without_temporary(self):
        self.assertEqual(list(self.dir.glob(".hello-kernel-*.tmp")), [])

    def test_elf_minimum_no_depends_of_hello_of_userland(self):
        self.userland.write_bytes(b"hello de userland, reemplazado despues del kernel")
        build.prepare_hello_kernel()
        first = self.fallback.read_bytes()
        self.assertEqual(len(first), 336)  # [T-058] con PT_NOTE y la nota Portix
        self.assertEqual(hashlib.sha256(first).hexdigest(),
                         "ba1eb2fe5caf48df9fc76d5d3887392850105cd6c6deaa832ce5d69f62971c14")
        self.assertEqual(self.userland.read_bytes(), b"hello de userland, reemplazado despues del kernel")
        # Cambiar el hello posterior no debe alterar el fallback ni su mtime.
        self.userland.write_bytes(b"otro hello de userland")
        mark = 1_600_000_000_000_000_000
        os.utime(self.fallback, ns=(mark, mark))
        build.prepare_hello_kernel()
        self.assertEqual(self.fallback.read_bytes(), first)
        self.assertEqual(self.fallback.stat().st_mtime_ns, mark)
        self.assertEqual(self.userland.read_bytes(), b"otro hello de userland")
        self.assert_without_temporary()

    def test_repairs_fallback_corrupt(self):
        self.fallback.write_bytes(b"corrupto")
        build.prepare_hello_kernel()
        self.assertEqual(hashlib.sha256(self.fallback.read_bytes()).hexdigest(),
                         "ba1eb2fe5caf48df9fc76d5d3887392850105cd6c6deaa832ce5d69f62971c14")
        self.assert_without_temporary()

    def test_failure_of_generator_keeps_previous_and_clean_temp(self):
        self.fallback.write_bytes(b"fallback anterior")
        def fails(cmd):
            Path(cmd[-1]).write_bytes(b"salida incompleta")
            raise SystemExit(7)
        self.run.side_effect = fails
        with self.assertRaises(SystemExit):
            build.prepare_hello_kernel()
        self.assertEqual(self.fallback.read_bytes(), b"fallback anterior")
        self.assert_without_temporary()

    def test_rejects_header_invalid_without_replace_previous(self):
        self.fallback.write_bytes(b"fallback anterior")
        self.run.side_effect = lambda cmd: Path(cmd[-1]).write_bytes(b"no es ELF")
        with self.assertRaises(RuntimeError):
            build.prepare_hello_kernel()
        self.assertEqual(self.fallback.read_bytes(), b"fallback anterior")
        self.assert_without_temporary()

    def test_build_kernel_prepares_fallback_before_of_invoke_cargo(self):
        target = self.dir / "target.json"
        target.write_text("{}")
        events = []
        def interrupts_cargo(cmd, **kwargs):
            events.append(cmd[0])
            raise RuntimeError("cargo simulado")
        self.run.side_effect = interrupts_cargo
        with mock.patch.object(build, "TARGET_JSON_PATH", target), \
             mock.patch.object(build, "link_if_changed_behind_cargo"), \
             mock.patch.object(build, "step"), \
             mock.patch.object(build, "prepare_hello_kernel", side_effect=lambda: events.append("fallback")):
            with self.assertRaisesRegex(RuntimeError, "cargo simulado"):
                build.build_kernel()
        self.assertEqual(events, ["fallback", "cargo"])


class DatesOfGenerated(unittest.TestCase):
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
        for name, value in (("KERNEL_DIR", d), ("ISROBJ", self.isr), ("TARGET_JSON_PATH", d / "t.json")):
            self.stack.enter_context(mock.patch.object(build, name, value))
        self.stack.enter_context(mock.patch.object(build, "log"))

    def test_date_of_source(self):
        source = Path(self.tmp.name) / "fuente.asm"
        source.write_text("y")
        os.utime(source, (946_684_800, 946_684_800))
        build.source_date(self.isr, source)
        self.assertEqual(self.isr.stat().st_mtime, 946_684_800)

    def test_without_changes_no_touches_main(self):
        build.link_if_changed_behind_cargo(self.elf)
        self.assertEqual(self.main.stat().st_mtime, 1_000_000_000)

    def test_isr_more_new_relinks(self):
        os.utime(self.isr, (1_600_000_000, 1_600_000_000))
        build.link_if_changed_behind_cargo(self.elf)
        self.assertGreater(self.main.stat().st_mtime, 1_600_000_000)

    def test_without_kernel_linked_no_does_nothing(self):
        self.elf.unlink()
        build.link_if_changed_behind_cargo(self.elf)
        self.assertEqual(self.main.stat().st_mtime, 1_000_000_000)


if __name__ == "__main__":
    unittest.main()
