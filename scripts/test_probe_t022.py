#!/usr/bin/env python3
"""Regresiones estáticas del transporte serie ejercitado por T-022."""
import unittest
from pathlib import Path
import sys

sys.path.insert(0, str(Path(__file__).resolve().parent))
import rust_source  # noqa: E402
from headless.source import suite_source  # noqa: E402  [T-272] el runner es un paquete

ROOT = Path(__file__).resolve().parents[1]


class TransportSerialT022(unittest.TestCase):
    def test_ring_full_no_extracts_nor_loses_byte(self):
        source = rust_source.read_module(ROOT / "kernel/src/process/mod.rs")
        # [2.2.0] El drenado de la UART vive en una sola función, bajo el
        # cerrojo del anillo; las dos entradas (temporizador y lector) la usan.
        start = source.index("fn tty_drain_uart()")
        end = source.index("\nfn ", start + 1)
        block = source[start:end]
        quota = block.index("if next == TTY_TAIL.load(Ordering::Relaxed) { break; }")
        reading = block.index("let Some(b) = crate::drivers::serial::read_byte()")
        self.assertLess(quota, reading, "tty_drain_uart extrae de la UART antes de comprobar el cupo")
        for name in ("tty_pump_from_irq", "tty_read_byte"):
            with self.subTest(function=name):
                start = source.index(f"pub fn {name}()")
                # Hasta la llave que cierra la función (T-261: el módulo ya no es un solo fichero).
                end = source.index("\n}", start + 1)
                block = source[start:end]
                self.assertNotIn("serial::read_byte()", block,
                                 f"{name} vuelve a leer la UART por su cuenta, fuera del cerrojo")
                take = block.index("tty_take(")
                drain = block.index("tty_drain_uart()")
                release = block.index("tty_release()")
                self.assertLess(take, drain, f"{name} drena sin tomar el cerrojo del anillo")
                self.assertLess(drain, release, f"{name} suelta el cerrojo antes de drenar")

    def test_suite_paces_entry_interactive_long(self):
        source = suite_source()
        self.assertIn('self.send_command_paced("x" * 4100)', source)
        start = source.index("def send_command_paced(")
        end = source.index("\n    def ", start + 1)
        self.assertIn('self._type_keys(f"{cmd_str}\\r\\n", pause=pause)', source[start:end])


if __name__ == "__main__":
    unittest.main(verbosity=2)
