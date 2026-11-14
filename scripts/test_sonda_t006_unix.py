#!/usr/bin/env python3
"""Los marcadores no sustituyen la salida real del líder de la sonda UNIX."""
import unittest

from sonda_t006_unix import MARCA, evaluar_resultado


class ResultadoUnix(unittest.TestCase):
    creacion = "PROC: create PID=3 name='/usr/local/t006unix'\n"
    hijo_ok = "PROC: exit PID=4 name='/usr/local/t006unix' code=0\n"
    lider_ok = "PROC: exit PID=3 name='/usr/local/t006unix' code=0\n"

    def test_marca_y_lider_cero_con_fin(self):
        self.assertEqual(evaluar_resultado(self.creacion + self.hijo_ok + MARCA + "\n" + self.lider_ok, True),
                         (True, True, True))

    def test_el_hijo_cero_no_sustituye_al_lider(self):
        self.assertEqual(evaluar_resultado(self.creacion + self.hijo_ok + MARCA, True),
                         (False, False, True))

    def test_lider_con_fallo_no_pasa(self):
        text = self.creacion + MARCA + "\nPROC: exit PID=3 name='/usr/local/t006unix' code=137\n" + self.hijo_ok
        self.assertFalse(evaluar_resultado(text, True)[0])

    def test_sin_fin_no_pasa_aunque_la_marca_y_lider_sean_correctos(self):
        self.assertFalse(evaluar_resultado(self.creacion + MARCA + self.lider_ok, False)[0])

    def test_marca_fail_o_sin_marca_no_pasa(self):
        self.assertFalse(evaluar_resultado(self.creacion + self.lider_ok, True)[0])
        self.assertFalse(evaluar_resultado(self.creacion + MARCA + "\n[T006-UNIX-FAIL]\n" + self.lider_ok, True)[0])

    def test_no_acepta_cero_como_prefijo_de_otro_codigo(self):
        text = self.creacion + MARCA + "\nPROC: exit PID=3 name='/usr/local/t006unix' code=01\n"
        self.assertFalse(evaluar_resultado(text, True)[0])


if __name__ == "__main__":
    unittest.main()
