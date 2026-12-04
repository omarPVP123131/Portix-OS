#!/usr/bin/env python3
"""Pruebas de scripts/qemu_console.py (argumentos de la consola de QEMU)."""
import os
import unittest
from unittest import mock

import qemu_console


class ConsoleArgsTest(unittest.TestCase):
    def test_default_is_virtio_on_one_mux_chardev(self):
        with mock.patch.dict(os.environ, {}, clear=True):
            args = qemu_console.console_args()
        self.assertEqual(qemu_console.console_mode(), "virtio")
        # UART y virtserialport en el MISMO chardev stdio con mux: una sola corriente.
        self.assertIn("stdio,id=console0,mux=on", args)
        self.assertEqual(args[args.index("-serial") + 1], "chardev:console0")
        # Un virtserialport (frena al invitado), no una virtconsole (descarta datos).
        self.assertIn("virtserialport,chardev=console0,nr=1,name=org.portix.console", args)
        self.assertFalse(any("virtconsole" in a for a in args))
        self.assertIn("virtio-serial-pci,max_ports=2", args)
        # Sin Ctrl-A como escape: «Ctrl-A x» cerraría QEMU.
        self.assertEqual(args[args.index("-echr") + 1], "255")
        self.assertNotIn("stdio", [a for a in args if a.startswith("-")])

    def test_uart_mode_is_the_old_serial_stdio(self):
        self.assertEqual(qemu_console.console_args("uart"), ["-serial", "stdio"])
        with mock.patch.dict(os.environ, {qemu_console.CONSOLE_ENV: "UART"}):
            self.assertEqual(qemu_console.console_args(), ["-serial", "stdio"])

    def test_unknown_mode_is_rejected(self):
        with self.assertRaises(ValueError):
            qemu_console.console_args("hvc")


if __name__ == "__main__":
    unittest.main()
