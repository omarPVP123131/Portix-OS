#!/usr/bin/env python3
"""Controles negativos del criterio de captura y conservación de T-006."""
import contextlib
import hashlib
import io
from pathlib import Path
import struct
import tempfile
import threading
from types import SimpleNamespace
import unittest
from unittest import mock
import zlib

import sonda_t006_kmscube_cr as sonda
from sonda_t006_kmscube_cr import (
    MARKER,
    cierre_aceptable,
    conservacion_fallida,
    lider_vivo_tras_copia,
    verificar_captura,
)

CREATE = "[PROC] PROC: create PID=3 name='/usr/bin/kmscube'\n"
COPIA = MARKER + "\n"
EXIT = "[PROC] PROC: exit PID=3 name='/usr/bin/kmscube' code=0\n"
CONSOLA = "[RUN] de vuelta en la consola\n"


def png_prueba(path: Path, variado: bool) -> None:
    """Fixture artificial de 32×32, sólo para probar el detector de variedad."""
    def chunk(kind: bytes, data: bytes) -> bytes:
        return (struct.pack(">I", len(data)) + kind + data +
                struct.pack(">I", zlib.crc32(kind + data) & 0xffffffff))

    pixels = bytearray()
    for _ in range(32):
        pixels.append(0)
        for x in range(32):
            pixels.extend((x * 7 if variado else 42, 0, 0))
    path.write_bytes(b"\x89PNG\r\n\x1a\n" +
                     chunk(b"IHDR", struct.pack(">IIBBBBB", 32, 32, 8, 2, 0, 0, 0)) +
                     chunk(b"IDAT", zlib.compress(pixels)) + chunk(b"IEND", b""))


class CapturaConProcesoVivo(unittest.TestCase):
    def test_acepta_copia_posterior_a_creacion_con_lider_vivo(self):
        self.assertEqual(lider_vivo_tras_copia(CREATE + COPIA), "3")

    def test_rechaza_copia_sin_creacion_o_fuera_de_orden(self):
        for text in (COPIA, CREATE, COPIA + CREATE):
            with self.subTest(text=text):
                self.assertIsNone(lider_vivo_tras_copia(text))

    def test_rechaza_captura_tras_exit_o_regreso_a_consola(self):
        for text in (CREATE + COPIA + EXIT, CREATE + COPIA + CONSOLA):
            with self.subTest(text=text):
                self.assertIsNone(lider_vivo_tras_copia(text))

    def test_otro_pid_no_se_confunde_con_el_lider(self):
        otro = "[PROC] PROC: exit PID=30 name='/usr/bin/kmscube' code=137\n"
        self.assertEqual(lider_vivo_tras_copia(CREATE + COPIA + otro), "3")

    def test_cierre_requiere_lider_cero_render_y_consola_sin_interrupcion(self):
        bueno = CREATE + COPIA + "Rendered 1 frames\n" + EXIT + CONSOLA
        self.assertTrue(cierre_aceptable(bueno, "3"))
        for malo in (
            bueno.replace("Rendered 1 frames", "Rendered 0 frames"),
            bueno.replace("code=0", "code=1"),
            bueno.replace("code=0", "code=01"),
            bueno.replace("PID=3 name='/usr/bin/kmscube' code=0", "PID=30 name='/usr/bin/kmscube' code=0"),
            bueno.replace(CONSOLA, ""),
            bueno + "user interrupted!\n",
        ):
            with self.subTest(text=malo):
                self.assertFalse(cierre_aceptable(malo, "3"))

    def test_uniformidad_no_sustituye_la_prueba_de_ventana_temporal(self):
        with tempfile.TemporaryDirectory() as temp:
            image = Path(temp) / "fixture.png"
            png_prueba(image, False)
            with self.assertRaises(AssertionError):
                verificar_captura(image)
            png_prueba(image, True)
            with contextlib.redirect_stdout(io.StringIO()):
                verificar_captura(image)
            # Una imagen multicolor de escritorio después del cierre no vale.
            self.assertIsNone(lider_vivo_tras_copia(CREATE + COPIA + EXIT))


class Conservacion(unittest.TestCase):
    def test_sin_archivo_destino_es_fallo(self):
        with tempfile.TemporaryDirectory() as temp:
            self.assertTrue(conservacion_fallida(SimpleNamespace(results={}), Path(temp) / "img"))

    def test_fallo_de_copia_no_se_oculta_aunque_exista_archivo_parcial(self):
        with tempfile.TemporaryDirectory() as temp:
            image = Path(temp) / "img"
            image.write_bytes(b"parcial")
            runner = SimpleNamespace(results={"T-030: imagen conservada correctamente": False})
            self.assertTrue(conservacion_fallida(runner, image))
            runner.results.clear()
            self.assertFalse(conservacion_fallida(runner, image))


class FlujoDeLaSonda(unittest.TestCase):
    """Ejercita main con QMP simulado; no sustituye la prueba real en QEMU."""

    def ejecutar(self, tarde=False, falla_preservacion=False):
        class RunnerFalso:
            def __init__(self, *_args, **_kwargs):
                self.log = ""
                self.log_lock = threading.Lock()
                self.results = {}
                self.capturas = 0

            def start_http_server(self, **_kwargs):
                pass

            def start_qemu(self):
                pass

            def get_log_len(self):
                return 0

            def execute_and_verify(self, *_args, **_kwargs):
                return True

            def wait_for_pattern(self, pattern, **_kwargs):
                if pattern == "[RUN] de vuelta en la consola":
                    self.log += "Rendered 1 frames\n" + EXIT + CONSOLA
                return True, ""

            def send_raw(self, _command):
                self.log += CREATE + COPIA

            def qmp(self, action, params=None):
                if action == "stop" and tarde:
                    self.log += EXIT
                if action == "query-status":
                    return b'{"return":{"status":"paused"}}'
                if action == "screendump":
                    self.capturas += 1
                    png_prueba(Path(params["filename"]), True)
                return b'{"return":{}}'

            def close(self):
                if falla_preservacion:
                    self.results["T-030: imagen conservada correctamente"] = False

        with tempfile.TemporaryDirectory() as temp:
            root = Path(temp)
            image = root / "imagen.img"
            client = root / "kmscube"
            image.write_bytes(b"imagen de fixture")
            client.write_bytes(b"cliente de fixture")
            runner = RunnerFalso()
            argv = ["sonda", "--img", str(image), "--reuse", "--capture", str(root / "foto.png")]
            if falla_preservacion:
                argv += ["--preserve", str(root / "preservada.img")]
            stdout = io.StringIO()
            with mock.patch.object(sonda, "CLIENT", client), \
                 mock.patch.object(sonda, "CLIENT_SHA", hashlib.sha256(client.read_bytes()).hexdigest()), \
                 mock.patch.object(sonda, "dentro_de_dist", return_value=True), \
                 mock.patch.object(sonda, "PortixHeadlessRunner", return_value=runner), \
                 mock.patch.object(sonda.time, "sleep"), \
                 mock.patch("sys.argv", argv), mock.patch.dict(sonda.os.environ), \
                 contextlib.redirect_stdout(stdout):
                rc = sonda.main()
            return rc, runner.capturas, stdout.getvalue()

    def test_si_lider_sale_antes_del_stop_no_hay_screendump(self):
        rc, capturas, _ = self.ejecutar(tarde=True)
        self.assertEqual(rc, 5)
        self.assertEqual(capturas, 0)

    def test_si_falla_preservacion_main_devuelve_seis(self):
        rc, capturas, output = self.ejecutar(falla_preservacion=True)
        self.assertEqual(capturas, 1)
        self.assertEqual(rc, 6)
        self.assertIn("imagen solicitada no se conservó", output)

    def test_flujo_exitoso_simulado_devuelve_cero(self):
        rc, capturas, _ = self.ejecutar()
        self.assertEqual((rc, capturas), (0, 1))


if __name__ == "__main__":
    unittest.main()
