#!/usr/bin/env python3
"""Regresiones estáticas del transporte serie ejercitado por T-022."""
import unittest
from pathlib import Path
import sys

sys.path.insert(0, str(Path(__file__).resolve().parent))
import rust_source  # noqa: E402
from headless.source import suite_source  # noqa: E402  [T-272] el runner es un paquete

ROOT = Path(__file__).resolve().parents[1]


class TransporteSerieT022(unittest.TestCase):
    def test_anillo_lleno_no_extrae_ni_pierde_el_byte(self):
        fuente = rust_source.read_module(ROOT / "kernel/src/process/mod.rs")
        # [2.2.0] El drenado de la UART vive en una sola función, bajo el
        # cerrojo del anillo; las dos entradas (temporizador y lector) la usan.
        inicio = fuente.index("fn tty_drain_uart()")
        fin = fuente.index("\nfn ", inicio + 1)
        bloque = fuente[inicio:fin]
        cupo = bloque.index("if next == TTY_TAIL.load(Ordering::Relaxed) { break; }")
        lectura = bloque.index("let Some(b) = crate::drivers::serial::read_byte()")
        self.assertLess(cupo, lectura, "tty_drain_uart extrae de la UART antes de comprobar el cupo")
        for nombre in ("tty_pump_from_irq", "tty_read_byte"):
            with self.subTest(funcion=nombre):
                inicio = fuente.index(f"pub fn {nombre}()")
                # Hasta la llave que cierra la función (T-261: el módulo ya no es un solo fichero).
                fin = fuente.index("\n}", inicio + 1)
                bloque = fuente[inicio:fin]
                self.assertNotIn("serial::read_byte()", bloque,
                                 f"{nombre} vuelve a leer la UART por su cuenta, fuera del cerrojo")
                tomar = bloque.index("tty_take(")
                drenar = bloque.index("tty_drain_uart()")
                soltar = bloque.index("tty_release()")
                self.assertLess(tomar, drenar, f"{nombre} drena sin tomar el cerrojo del anillo")
                self.assertLess(drenar, soltar, f"{nombre} suelta el cerrojo antes de drenar")

    def test_suite_pauta_la_entrada_interactiva_larga(self):
        fuente = suite_source()
        self.assertIn('self.send_command_paced("x" * 4100)', fuente)
        inicio = fuente.index("def send_command_paced(")
        fin = fuente.index("\n    def ", inicio + 1)
        self.assertIn('self._type_keys(f"{cmd_str}\\r\\n", pause=pause)', fuente[inicio:fin])


if __name__ == "__main__":
    unittest.main(verbosity=2)
