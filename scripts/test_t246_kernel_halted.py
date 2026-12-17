#!/usr/bin/env python3
"""[T-246] El runner reconoce un núcleo parado y corta la pasada en vez de colgarse.

Las muestras imitan `info registers -a` de QEMU: el bucle de #PF de T-244 (IF=0, RIP en
`isr_14`, sin `hlt`), `cli; hlt` tras un #GP del núcleo, y un núcleo vivo con una CPU en
`hlt` con IF=1. La prueba con QEMU es la ISO de la alpha.14 con `--iso --rapida`, que ahora
acaba en minutos con rc 1 (ver docs/evidencias/informe-iso/hallazgo.md).
"""
from __future__ import annotations

import sys
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import headless_runner as hr  # noqa: E402


def registers(*cpus: tuple[int, str, str, int]) -> str:
    """Texto de `info registers -a` con (cpu, rip, rflags, hlt) por CPU."""
    blocks = []
    for cpu, rip, rflags, halted in cpus:
        blocks.append(
            f"CPU#{cpu}\n"
            "RAX=0000000000000000 RBX=0000000000000000 RCX=0000000000000000 RDX=0000000000000000\n"
            f"RIP={rip} RFL={rflags} [---Z-P-] CPL=0 II=0 A20=1 SMM=0 HLT={halted}\n"
            "CR0=80010013 CR2=ffffffff803e3c69 CR3=0000000004d33000 CR4=00000620\n"
        )
    return "".join(blocks)


PAGE_FAULT_LOOP = registers((0, "ffffffff803e3c69", "00000046", 0), (1, "ffffffff803e3c69", "00000002", 0))
HALTED_AFTER_GP = registers((0, "ffffffff802dc4a0", "00000002", 1), (1, "ffffffff802dc4a0", "00000002", 1))
# Lo que se vio con la ISO de la alpha.14: cpu0 en `halt_loop` tras el #GP, cpu1 girando en
# `bkl::tomar` con IF=1 porque cpu0 tenía el cerrojo grande.
GP_WITH_SPINNING_PEER = registers((0, "ffffffff803abcc2", "00000082", 1), (1, "ffffffff80277d32", "00000297", 0))
ALIVE = registers((0, "ffffffff80301234", "00000046", 0), (1, "ffffffff802dc4a0", "00000246", 1))


class ParseCpuStatesTest(unittest.TestCase):
    def test_reads_rip_interrupt_flag_and_halt_per_cpu(self) -> None:
        self.assertEqual(hr.parse_cpu_states(ALIVE), [
            (0, 0xffffffff80301234, False, False),
            (1, 0xffffffff802dc4a0, True, True),
        ])

    def test_empty_or_garbage_gives_no_states(self) -> None:
        self.assertEqual(hr.parse_cpu_states(""), [])
        self.assertEqual(hr.parse_cpu_states("ERR ConnectionRefusedError()"), [])


class KernelHaltedFromSamplesTest(unittest.TestCase):
    def test_page_fault_loop_is_halted(self) -> None:
        samples = [hr.parse_cpu_states(PAGE_FAULT_LOOP)] * 5
        self.assertTrue(hr.kernel_halted_from_samples(samples, serial_grew=False))

    def test_cli_hlt_after_a_kernel_fault_is_halted(self) -> None:
        samples = [hr.parse_cpu_states(HALTED_AFTER_GP)] * 5
        self.assertTrue(hr.kernel_halted_from_samples(samples, serial_grew=False))

    def test_one_cpu_in_cli_hlt_while_the_other_spins_is_halted(self) -> None:
        samples = [hr.parse_cpu_states(GP_WITH_SPINNING_PEER)] * 5
        self.assertTrue(hr.kernel_halted_from_samples(samples, serial_grew=False))

    def test_idle_cpus_in_hlt_with_interrupts_enabled_are_alive(self) -> None:
        idle = registers((0, "ffffffff8029fd24", "00000206", 1), (1, "ffffffff802970e2", "00000202", 1))
        samples = [hr.parse_cpu_states(idle)] * 5
        self.assertFalse(hr.kernel_halted_from_samples(samples, serial_grew=False))

    def test_a_cpu_with_interrupts_enabled_means_alive(self) -> None:
        samples = [hr.parse_cpu_states(PAGE_FAULT_LOOP)] * 4 + [hr.parse_cpu_states(ALIVE)]
        self.assertFalse(hr.kernel_halted_from_samples(samples, serial_grew=False))

    def test_serial_output_during_sampling_means_alive(self) -> None:
        samples = [hr.parse_cpu_states(HALTED_AFTER_GP)] * 5
        self.assertFalse(hr.kernel_halted_from_samples(samples, serial_grew=True))

    def test_without_readable_registers_nothing_is_claimed(self) -> None:
        self.assertFalse(hr.kernel_halted_from_samples([], serial_grew=False))
        self.assertFalse(hr.kernel_halted_from_samples([[]] * 5, serial_grew=False))


if __name__ == "__main__":
    unittest.main()
