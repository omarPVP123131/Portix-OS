#!/usr/bin/env python3
"""[T-251] Veredicto de la prueba de desbordamiento de la pila de núcleo.

El runner arranca Portix aparte, escribe `overflow_stack` en /proc/dbg y juzga la serie
con `kernel_stack_overflow_verdict`. Las muestras imitan esa serie: la buena (la recursión
acaba en la guarda de su pila por #DF), la de un núcleo sin guarda (sin `[PILA-DESBORDADA]`),
una guarda ajena, un CR2 fuera de la guarda y una excepción anterior a la guarda.
"""
from __future__ import annotations

import sys
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import headless_runner as hr  # noqa: E402

START = "[PILA-PRUEBA] recursion sin fin en la pila de nucleo: pid=9 base=0xffffffff81a40000 tope=0xffffffff81a48000\n"
DOUBLE_FAULT = ("[EXCEPTION] #DF CR2=0xffffffff81a40ff8 RIP=0xffffffff8031a2b0 RSP=0xffffffff81a41000 "
                "cpu=0 pid=9 valid=1\n")


def report(cr2: str = "ffffffff81a40ff8", guard: str = "ffffffff81a40000", guard_end: str = "ffffffff81a41000") -> str:
    return (f"[PILA-DESBORDADA] pila de nucleo desbordada (#DF): pid=9 cpu=0 cr2=0x{cr2} "
            f"guarda=[0x{guard},0x{guard_end}) rsp=0xffffffff81a41000 rip=0xffffffff8031a2b0; "
            "nada pisado: el primer acceso fuera de la pila fue a la guarda\n")


def verdict(text: str) -> tuple[bool, str]:
    return hr.PortixHeadlessRunner.kernel_stack_overflow_verdict(text)


class KernelStackOverflowVerdictTest(unittest.TestCase):
    def test_overflow_caught_by_its_own_guard_passes(self) -> None:
        ok, detail = verdict("run sh -c ...\n" + START + DOUBLE_FAULT + report())
        self.assertTrue(ok, detail)

    def test_kernel_without_guard_fails(self) -> None:
        # Antes de T-251: la recursión escribe debajo de la pila; lo que salga después
        # (aquí un #PF en otra parte) no es la guarda.
        ok, detail = verdict(START + "[EXCEPTION] #PF CR2=0x0 RIP=0xffffffff80200000\n")
        self.assertFalse(ok)
        self.assertIn("sin [PILA-DESBORDADA]", detail)

    def test_missing_trigger_line_fails(self) -> None:
        ok, _ = verdict(report())
        self.assertFalse(ok)

    def test_guard_of_another_stack_fails(self) -> None:
        ok, detail = verdict(START + report(cr2="ffffffff81b40ff8", guard="ffffffff81b40000", guard_end="ffffffff81b41000"))
        self.assertFalse(ok)
        self.assertIn("no es la de esta pila", detail)

    def test_fault_outside_guard_fails(self) -> None:
        ok, detail = verdict(START + report(cr2="ffffffff81a41008"))
        self.assertFalse(ok)
        self.assertIn("fuera de la guarda", detail)

    def test_earlier_exception_means_something_was_trampled(self) -> None:
        text = START + "[EXCEPTION] #GP EC=0x0 RIP=0xffffffff80300000\n" + DOUBLE_FAULT + report()
        ok, detail = verdict(text)
        self.assertFalse(ok)
        self.assertIn("otra excepcion", detail)

    def test_wrong_stack_size_fails(self) -> None:
        old_size = START.replace("tope=0xffffffff81a48000", "tope=0xffffffff81a44000")
        ok, detail = verdict(old_size + report())
        self.assertFalse(ok)
        self.assertIn("32 KiB", detail)


if __name__ == "__main__":
    unittest.main()
