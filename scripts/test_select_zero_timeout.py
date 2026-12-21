#!/usr/bin/env python3
"""Regresión: los tests 2044/2046 no deben bloquear con nfds=0."""
from pathlib import Path
import sys
import unittest

ROOT = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(ROOT / "scripts"))
import posix_suite_sources  # noqa: E402  [T-270] test_posix partido en módulos


class SelectZeroTimeout(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        source = posix_suite_sources.text(ROOT).encode("utf-8")
        cls.source = source
        cls.select_test = source.split(b"// 2044.", 1)[1].split(b"// 2045.", 1)[0]
        cls.pselect_test = source.split(b"// 2046.", 1)[1].split(b"// 2047.", 1)[0]

    def test_select_cero_nfds_pasa_timeout_cero(self):
        self.assertIn(b"let tv = [0i64, 0i64];", self.select_test)
        self.assertIn(
            b"sys_select(0, 0, 0, 0, tv.as_ptr() as usize)", self.select_test
        )
        self.assertIn(b"[TEST 2044] sys_select zero nfds verified", self.select_test)
        self.assertNotIn(b"sys_select(0, 0, 0, 0, 0);", self.select_test)

    def test_2601_select_timeout_nulo_no_cuelga_la_suite(self):
        """[T-047b] TEST 2601 llamaba a sys_select(0,0,0,0,0): timeout NULL con
        nfds=0 es espera INFINITA por contrato (igual que select(2) en Linux),
        asi que el invitado se bloqueaba y los 2308 tests siguientes nunca se
        ejecutaban. Ahora el test verifica el bloqueo con un hijo + senal."""
        bloque = self.source.split(b"// 2601.", 1)[1].split(b"// 2602.", 1)[0]
        # La llamada con NULL es aqui DELIBERADA (verifica el bloqueo); lo que
        # no puede faltar es el despertador: un hijo que la ejecuta y un padre
        # que le manda SIGTERM. Sin ese par, la suite se colgaria.
        self.assertIn(
            b"let r = portix_rt::syscall::sys_select(0, 0, 0, 0, 0);", bloque,
            "TEST 2601 debe seguir llamando a select con timeout NULL",
        )
        self.assertIn(b"sys_fork()", bloque)
        self.assertIn(b"sys_kill(", bloque)
        self.assertIn(
            b"[TEST 2601] select(0, null) blocks until a signal and returns EINTR verified",
            bloque,
        )

    def test_ningun_test_cuelga_con_timeout_nulo_sin_senal(self):
        """[T-047b] Barrido general: un sys_select/sys_pselect6 con nfds 0 y
        timeout NULL es espera infinita. Es legitimo SOLO si el propio test lo
        desbloquea con una senal (patron del 2601). Cualquier otra llamada
        atascaria la suite entera como paso con el 2044/2046 y el 2601."""
        import re
        patrones = [
            rb"sys_select\(\s*0\s*,\s*0\s*,\s*0\s*,\s*0\s*,\s*0\s*\)",
            rb"sys_pselect6\(\s*0\s*,\s*0\s*,\s*0\s*,\s*0\s*,\s*0\s*,",
        ]
        for pat in patrones:
            for m in re.finditer(pat, self.source):
                # Numero de test que contiene la llamada (la ultima marca "// NNNN.").
                antes = self.source[: m.start()]
                marcas = re.findall(rb"//\s*(\d{3,4})\.", antes)
                num = marcas[-1].decode() if marcas else "?"
                linea = antes.count(b"\n") + 1
                if num == "2601":
                    continue  # cubierto con su propio caso: hijo + SIGTERM
                self.fail(
                    f"timeout NULL con nfds=0 en TEST {num} (linea {linea}): "
                    f"bloquearia la suite sin una senal que lo despierte"
                )

    def test_pselect_cero_nfds_pasa_timeout_cero(self):
        self.assertIn(b"let ts = [0i64, 0i64];", self.pselect_test)
        self.assertIn(
            b"sys_pselect6(0, 0, 0, 0, ts.as_ptr() as usize, 0)", self.pselect_test
        )
        self.assertIn(b"[TEST 2046] sys_pselect6 zero nfds verified", self.pselect_test)
        self.assertNotIn(b"sys_pselect6(0, 0, 0, 0, 0, 0)", self.pselect_test)


if __name__ == "__main__":
    unittest.main(verbosity=2)
