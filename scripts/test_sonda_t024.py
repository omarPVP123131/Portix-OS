#!/usr/bin/env python3
"""Controles del veredicto de la sonda T-024 (sin sustituir QEMU)."""
import signal
import unittest
from unittest import mock

if __package__:
    from .sonda_t024_accept4 import Sonda, clasificar_error, ultimo_epoch
else:
    from sonda_t024_accept4 import Sonda, clasificar_error, ultimo_epoch


class ConsolaFalsa:
    def __init__(self):
        self.log = "x" * 4096

    def orden(self, _comando):
        return 0


class VeredictoT024(unittest.TestCase):
    def _sonda(self, respuestas):
        sonda = Sonda(ConsolaFalsa(), 60.0, 65.0)
        iterador = iter(respuestas)
        sonda._esperar = lambda *_args: next(iterador)
        return sonda

    def test_accept_dentro_del_plazo_permite_pasar(self):
        sonda = self._sonda([
            (True, 10, 1.0), (True, 20, 1.0),
            (True, 30, 1.0), (True, 40, 0.1),
        ])
        item = sonda.iteracion(0)
        self.assertTrue(item["accept_dentro_plazo"])
        self.assertFalse(item["accept_tardio"])
        self.assertTrue(item["ok"])

    def test_accept_tardio_se_mide_pero_falla(self):
        sonda = self._sonda([
            (False, -1, 60.0), (True, 10, 2.0),
            (True, 20, 1.0), (True, 30, 1.0), (True, 40, 0.1),
        ])
        item = sonda.iteracion(0)
        self.assertFalse(item["accept_dentro_plazo"])
        self.assertTrue(item["accept_tardio"])
        self.assertEqual(item["accept_s"], 62.0)
        self.assertTrue(item["http_ok"])
        self.assertIn("diagnostico_timeout", item)
        self.assertFalse(item["ok"])

    def test_patrones_concurrentes_se_buscan_en_toda_la_orden(self):
        sonda = Sonda(ConsolaFalsa(), 60.0, 65.0)
        respuestas = iter([
            (True, 10, 1.0), (True, 20, 1.0),
            (True, 5, 0.0), (True, 40, 0.1),
        ])
        inicios = []
        def esperar(_patron, inicio, _timeout):
            inicios.append(inicio)
            return next(respuestas)
        sonda._esperar = esperar
        item = sonda.iteracion(0)
        self.assertTrue(item["ok"])
        self.assertEqual(inicios[:3], [0, 0, 0])

    def test_pausa_inducida_envia_stop_y_cont_y_mide_el_anfitrion(self):
        class Proceso:
            pid = 4321
            def poll(self):
                return None

        sonda = Sonda(ConsolaFalsa(), 60.0, 65.0, pausa_iter=1, pausa_s=5.0)
        sonda.c.p = Proceso()
        sonda._esperar = lambda *_args: (True, 10, 1.0)
        with mock.patch("os.kill") as kill, mock.patch("time.sleep") as dormir, \
                mock.patch("time.monotonic", side_effect=[20.0, 25.0]):
            diag = sonda._pausar_qemu(0)
        self.assertTrue(diag["ok"])
        self.assertEqual(diag["real_s"], 5.0)
        dormir.assert_called_once_with(5.0)
        self.assertEqual(kill.call_args_list, [
            mock.call(4321, signal.SIGSTOP), mock.call(4321, signal.SIGCONT),
        ])

    def test_pausa_consumo_el_plazo_y_se_incluye_en_accept(self):
        sonda = Sonda(ConsolaFalsa(), 60.0, 65.0, pausa_iter=1, pausa_s=5.0)
        sonda._pausar_qemu = lambda _inicio: {"ok": True, "real_s": 5.0}
        respuestas = iter([
            (True, 10, 1.5), (True, 20, 0.1),
            (True, 30, 0.1), (True, 40, 0.1),
        ])
        plazos = []
        def esperar(_patron, _inicio, timeout):
            plazos.append(timeout)
            return next(respuestas)
        sonda._esperar = esperar
        with mock.patch("time.monotonic", side_effect=[100.0, 105.0, 106.5]):
            item = sonda.iteracion(0)
        self.assertEqual(plazos[0], 55.0)
        self.assertEqual(item["accept_s"], 6.5)
        self.assertTrue(item["ok"])

    def test_epoch_del_invitado_se_extrae_sin_inventarlo(self):
        self.assertEqual(ultimo_epoch("[RTC] epoch=100)\n[CURL] TLS epoch=102)"), 102)
        self.assertIsNone(ultimo_epoch("sin reloj del invitado"))

    def test_arranque_degradado_es_fallo_funcional_no_del_arnes(self):
        self.assertEqual(clasificar_error("[MODO DEGRADADO] sin PID 1"), ("guest_boot_failed", 2))
        self.assertEqual(clasificar_error("arranque normal"), ("harness_error", 1))


if __name__ == "__main__":
    unittest.main(verbosity=2)
