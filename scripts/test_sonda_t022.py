#!/usr/bin/env python3
"""Regresiones estáticas del transporte serie ejercitado por T-022."""
import unittest
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]


class TransporteSerieT022(unittest.TestCase):
    def test_anillo_lleno_no_extrae_ni_pierde_el_byte(self):
        fuente = (ROOT / "kernel/src/process/mod.rs").read_text(encoding="utf-8")
        for nombre in ("tty_pump_from_irq", "tty_read_byte"):
            with self.subTest(funcion=nombre):
                inicio = fuente.index(f"pub fn {nombre}()")
                fin = fuente.index("\npub fn ", inicio + 1)
                bloque = fuente[inicio:fin]
                cupo = bloque.index("if next == TTY_TAIL.load(Ordering::Relaxed) { break; }")
                lectura = bloque.index("let Some(b) = crate::drivers::serial::read_byte()")
                self.assertLess(
                    cupo, lectura,
                    f"{nombre} extrae de la UART antes de comprobar el cupo",
                )

    def test_suite_pauta_la_entrada_interactiva_larga(self):
        fuente = (ROOT / "scripts/headless_runner.py").read_text(encoding="utf-8")
        self.assertIn('self.send_command_paced("x" * 4100)', fuente)
        inicio = fuente.index("def send_command_paced(")
        fin = fuente.index("\n    def ", inicio + 1)
        self.assertIn('self._teclear(f"{cmd_str}\\r\\n", pausa=pausa)', fuente[inicio:fin])


if __name__ == "__main__":
    unittest.main(verbosity=2)
