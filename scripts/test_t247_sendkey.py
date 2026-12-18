#!/usr/bin/env python3
"""[T-247] Nombres de `sendkey` con los que el runner teclea por el 8042 emulado.

La comprobación de T-247 escribe en `portix-wm` con el teclado PS/2 (IRQ1), no por la
serie: un nombre mal traducido daría un texto distinto en el WM y un fallo que no es del
núcleo. Ver docs/evidencias/informe-iso/hallazgo.md, §4.
"""
from __future__ import annotations

import sys
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import headless_runner as hr  # noqa: E402

Runner = hr.PortixHeadlessRunner


class SendkeyNamesTest(unittest.TestCase):
    def test_lowercase_digits_space_and_minus(self) -> None:
        self.assertEqual(Runner.sendkey_names("pkg deb-add 7"),
                         ["p", "k", "g", "spc", "d", "e", "b", "minus", "a", "d", "d", "spc", "7"])

    def test_uppercase_uses_shift(self) -> None:
        self.assertEqual(Runner.sendkey_names("Doom"), ["shift-d", "o", "o", "m"])

    def test_suite_text_is_fully_typable(self) -> None:
        names = Runner.sendkey_names(Runner.WM_TYPED_TEXT)
        self.assertEqual(len(names), len(Runner.WM_TYPED_TEXT))
        self.assertTrue(any(name.startswith("shift-") for name in names))

    def test_unknown_character_is_rejected(self) -> None:
        with self.assertRaises(ValueError):
            Runner.sendkey_names("a;b")


if __name__ == "__main__":
    unittest.main()
