#!/usr/bin/env python3
"""Pruebas cortas de rutas/aislamiento; no sustituyen un arranque QEMU."""

import contextlib
import io
import os
import sys
import tempfile
import unittest
from pathlib import Path
from unittest import mock

if __package__:
    from .headless_runner import (DIST_IMAGES, PROJECT_ROOT, RUN_IMAGES,
                                  PortixHeadlessRunner, run_with_cleanup, image_inside_dist)
else:
    from headless_runner import (DIST_IMAGES, PROJECT_ROOT, RUN_IMAGES,
                                 PortixHeadlessRunner, run_with_cleanup, image_inside_dist)


class PathsHeadless(unittest.TestCase):
    def setUp(self):
        Path(RUN_IMAGES).mkdir(parents=True, exist_ok=True)
        self.temporal = tempfile.TemporaryDirectory(prefix="test-rutas-", dir=RUN_IMAGES)
        self.addCleanup(self.temporal.cleanup)
        self.dir = Path(self.temporal.name)
        self.origin = self.dir / (self.dir.name + "-original.img")
        self.origin.write_bytes(b"PORTIX-TEST-ORIGINAL")

    def create_runner(self):
        with contextlib.redirect_stdout(io.StringIO()):
            return PortixHeadlessRunner(str(self.origin), silicon=False)

    def test_copy_isolated_and_cleanup(self):
        r = self.create_runner()
        copy = Path(r.img_path)
        self.assertNotEqual(copy, self.origin)
        self.assertTrue(image_inside_dist(str(copy)))
        self.assertEqual(copy.read_bytes(), self.origin.read_bytes())
        copy.write_bytes(b"MODIFICADA")
        self.assertEqual(self.origin.read_bytes(), b"PORTIX-TEST-ORIGINAL")
        with mock.patch.dict(os.environ, {}, clear=False), contextlib.redirect_stdout(io.StringIO()):
            os.environ.pop("PORTIX_KEEP_IMG", None)
            r.close()
        self.assertFalse(copy.exists())
        self.assertTrue(self.origin.exists())

    def test_failure_to_copy_no_uses_original(self):
        # [2.1.1] copia_privada copia con copiar_dispersa (sin escribir ceros)
        hr = sys.modules[PortixHeadlessRunner.__module__]
        module = sys.modules[hr.private_copy.__module__]
        with mock.patch.object(module, "copy_sparse", side_effect=OSError("sin espacio")):
            with self.assertRaisesRegex(RuntimeError, "no se pudo copiar"):
                self.create_runner()
        self.assertEqual(self.origin.read_bytes(), b"PORTIX-TEST-ORIGINAL")

    def test_two_copies_of_same_origin_no_collide(self):
        a = self.create_runner()
        b = self.create_runner()
        self.assertNotEqual(a.img_path, b.img_path)
        with mock.patch.dict(os.environ, {}, clear=False), contextlib.redirect_stdout(io.StringIO()):
            os.environ.pop("PORTIX_KEEP_IMG", None)
            a.close()
            self.assertTrue(Path(b.img_path).exists())
            b.close()

    def test_only_paths_inside_of_dist_and_without_escape(self):
        self.assertTrue(image_inside_dist(str(self.dir / "imagen.img")))
        self.assertFalse(image_inside_dist(str(Path(PROJECT_ROOT) / "build" / "fuera.img")))
        self.assertFalse(image_inside_dist(str(Path(DIST_IMAGES) / ".." / "fuera.img")))
        link = self.dir / "enlace-externo"
        link.symlink_to("/tmp", target_is_directory=True)
        self.assertFalse(image_inside_dist(str(link / "imagen.img")))

    def test_keep_outside_rejects_and_no_creates(self):
        outside = Path(PROJECT_ROOT) / "build" / (self.dir.name + "-no-crear.img")
        self.assertFalse(outside.exists())
        r = self.create_runner()
        copy = Path(r.img_path)
        with mock.patch.dict(os.environ, {"PORTIX_KEEP_IMG": str(outside)}), contextlib.redirect_stdout(io.StringIO()):
            r.close()
        self.assertFalse(outside.exists())
        self.assertTrue(copy.exists())  # conservada para recuperación tras el error
        self.assertIn(False, r.results.values())
        copy.unlink()

    def test_keep_inside_of_dist(self):
        destination = self.dir / "conservada.img"
        r = self.create_runner()
        with mock.patch.dict(os.environ, {"PORTIX_KEEP_IMG": str(destination)}), contextlib.redirect_stdout(io.StringIO()):
            r.close()
        self.assertEqual(destination.read_bytes(), b"PORTIX-TEST-ORIGINAL")
        self.assertNotIn(False, r.results.values())

    def test_keep_no_overwrites_file_existing(self):
        destination = self.dir / "existente.img"
        destination.write_bytes(b"DATOS AJENOS")
        r = self.create_runner()
        copy = Path(r.img_path)
        with mock.patch.dict(os.environ, {"PORTIX_KEEP_IMG": str(destination)}), contextlib.redirect_stdout(io.StringIO()):
            r.close()
        self.assertEqual(destination.read_bytes(), b"DATOS AJENOS")
        self.assertTrue(copy.exists())
        self.assertIn(False, r.results.values())
        copy.unlink()

    def test_iso_uses_copy_private_as_disk_writable(self):
        # Ambos archivos de prueba permanecen bajo dist; no se arranca QEMU.
        iso = self.dir / "prueba.iso"
        base = self.dir / "portix.img"
        iso.write_bytes(b"ISO")
        base.write_bytes(b"DISCO ORIGINAL")
        module = PortixHeadlessRunner.__module__
        with mock.patch(module + ".DIST_IMAGES", str(self.dir)), contextlib.redirect_stdout(io.StringIO()):
            r = PortixHeadlessRunner(str(iso), is_iso=True, silicon=False)
        copy = Path(r._iso_disk)
        self.assertEqual(r.img_path, str(iso))
        self.assertNotEqual(copy, base)
        self.assertEqual(copy.read_bytes(), b"DISCO ORIGINAL")
        with mock.patch.dict(os.environ, {}, clear=False), contextlib.redirect_stdout(io.StringIO()):
            os.environ.pop("PORTIX_KEEP_IMG", None)
            r.close()
        self.assertFalse(copy.exists())
        self.assertEqual(base.read_bytes(), b"DISCO ORIGINAL")

    def test_closing_stops_process_before_of_remove_image(self):
        r = self.create_runner()
        copy = Path(r.img_path)
        actions = []
        class Process:
            def poll(self): return None
            def terminate(self): actions.append("terminate")
            def wait(self, timeout):
                self_exists = copy.exists()
                if not self_exists:
                    raise AssertionError("se borró la imagen antes de esperar a QEMU")
                actions.append("wait")
        r.proc = Process()
        with mock.patch.dict(os.environ, {}, clear=False), contextlib.redirect_stdout(io.StringIO()):
            os.environ.pop("PORTIX_KEEP_IMG", None)
            r.close()
        self.assertEqual(actions, ["terminate", "wait"])
        self.assertFalse(copy.exists())

    def test_closing_is_idempotent(self):
        r = self.create_runner()
        with mock.patch.dict(os.environ, {}, clear=False), contextlib.redirect_stdout(io.StringIO()):
            os.environ.pop("PORTIX_KEEP_IMG", None)
            r.close()
            r.close()
        self.assertNotIn(False, r.results.values())

    def test_interrupt_closes_and_no_converts_in_pass(self):
        r = self.create_runner()
        copy = Path(r.img_path)
        with mock.patch.object(r, "run_tests", side_effect=KeyboardInterrupt), \
             mock.patch.dict(os.environ, {}, clear=False), contextlib.redirect_stdout(io.StringIO()):
            os.environ.pop("PORTIX_KEEP_IMG", None)
            with self.assertRaises(KeyboardInterrupt):
                run_with_cleanup(r)
        self.assertFalse(copy.exists())
        self.assertTrue(self.origin.exists())

    def test_exception_closes_and_propagates(self):
        r = self.create_runner()
        copy = Path(r.img_path)
        with mock.patch.object(r, "run_tests", side_effect=RuntimeError("fallo de prueba")), \
             mock.patch.dict(os.environ, {}, clear=False), contextlib.redirect_stdout(io.StringIO()):
            os.environ.pop("PORTIX_KEEP_IMG", None)
            with self.assertRaisesRegex(RuntimeError, "fallo de prueba"):
                run_with_cleanup(r)
        self.assertFalse(copy.exists())

    def test_interrupt_keeps_only_if_asks(self):
        r = self.create_runner()
        destination = self.dir / "interrumpida.img"
        with mock.patch.object(r, "run_tests", side_effect=KeyboardInterrupt), \
             mock.patch.dict(os.environ, {"PORTIX_KEEP_IMG": str(destination)}), contextlib.redirect_stdout(io.StringIO()):
            with self.assertRaises(KeyboardInterrupt):
                run_with_cleanup(r)
        self.assertEqual(destination.read_bytes(), b"PORTIX-TEST-ORIGINAL")

    def test_disks_of_hardware_in_dist_and_without_hardware_no_invent(self):
        for _, path, _, _ in PortixHeadlessRunner.SILICON_DISKS:
            self.assertTrue(image_inside_dist(str(Path(PROJECT_ROOT) / path)))
        r = self.create_runner()
        self.assertEqual(r._silicon_args(), [])
        with mock.patch.dict(os.environ, {}, clear=False), contextlib.redirect_stdout(io.StringIO()):
            os.environ.pop("PORTIX_KEEP_IMG", None)
            r.close()


if __name__ == "__main__":
    unittest.main(verbosity=2)
