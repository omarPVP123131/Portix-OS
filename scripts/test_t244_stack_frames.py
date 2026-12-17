#!/usr/bin/env python3
"""[T-244] `stack_frames.py`: marcos, llamadas y presupuesto de pila sobre un desensamblado de muestra.

El desensamblado imita a `objdump -d --no-show-raw-insn -C`: nombres con `<` y `>` dentro
(los `impl` de Rust), saltos internos `+0x..` que no son llamadas y un ciclo. La prueba con
el ELF real la hace `build.py` tras enlazar (ver `BUDGETS`).
"""
from __future__ import annotations

import sys
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import stack_frames  # noqa: E402

SAMPLE = """
ffffffff80000000 <<kernel::drivers::storage::ramdisk::RamDisk as kernel::drivers::storage::traits::BlockDevice>::read_sectors>:
ffffffff80000000:\tpush   %rbx
ffffffff80000001:\tsub    $0x10,%rsp
ffffffff80000005:\tcall   ffffffff80000100 <<kernel::drivers::storage::ramdisk::RamDisk>::block_address>
ffffffff8000000a:\tcall   ffffffff80000300 <memcpy>
ffffffff8000000f:\tjmp    ffffffff80000005 <<kernel::drivers::storage::ramdisk::RamDisk as kernel::drivers::storage::traits::BlockDevice>::read_sectors+0x5>
ffffffff80000014:\tcall   ffffffff80000000 <<kernel::drivers::storage::ramdisk::RamDisk as kernel::drivers::storage::traits::BlockDevice>::read_sectors+0x0>
ffffffff80000019:\tret

ffffffff80000100 <<kernel::drivers::storage::ramdisk::RamDisk>::block_address>:
ffffffff80000100:\tpush   %r15
ffffffff80000102:\tpush   %r14
ffffffff80000104:\tsub    $0x3b28,%rsp
ffffffff8000010b:\tcall   ffffffff80000200 <<kernel::drivers::storage::zstd::FseTable>::build>
ffffffff80000110:\tret

ffffffff80000200 <<kernel::drivers::storage::zstd::FseTable>::build>:
ffffffff80000200:\tsub    $0x20,%rsp
ffffffff80000204:\tcall   ffffffff80000100 <<kernel::drivers::storage::ramdisk::RamDisk>::block_address>
ffffffff80000209:\tsub    $0x9999,%rsp
ffffffff80000210:\tret

ffffffff80000300 <memcpy>:
ffffffff80000300:\tret
"""

READ = "<kernel::drivers::storage::ramdisk::RamDisk as kernel::drivers::storage::traits::BlockDevice>::read_sectors"
BLOCK = "<kernel::drivers::storage::ramdisk::RamDisk>::block_address"
BUILD = "<kernel::drivers::storage::zstd::FseTable>::build"


class StackFramesTest(unittest.TestCase):
    def setUp(self) -> None:
        self.functions = stack_frames.parse_disassembly(SAMPLE)

    def test_frame_counts_return_address_pushes_and_sub(self) -> None:
        self.assertEqual(self.functions[READ].frame, 8 + 8 + 0x10)
        self.assertEqual(self.functions[BLOCK].frame, 8 + 16 + 0x3b28)
        # Solo cuenta el primer `sub` del prólogo: el de en medio de la función no.
        self.assertEqual(self.functions[BUILD].frame, 8 + 0x20)
        self.assertEqual(self.functions["memcpy"].frame, 8)

    def test_calls_ignore_internal_jumps_and_offsets(self) -> None:
        self.assertEqual(self.functions[READ].callees, {BLOCK, "memcpy"})

    def test_worst_depth_follows_the_deepest_path_and_cuts_cycles(self) -> None:
        depth, path, cycle = stack_frames.worst_depth(self.functions, READ)
        self.assertEqual(path, [READ, BLOCK, BUILD])
        self.assertEqual(depth, (8 + 8 + 0x10) + (8 + 16 + 0x3b28) + (8 + 0x20))
        self.assertTrue(cycle)

    def test_budget_fails_when_the_path_is_deeper(self) -> None:
        pattern = r"<kernel::drivers::storage::ramdisk::RamDisk as .*>::read_sectors$"
        over = stack_frames.check_budgets(self.functions, {pattern: 4096})
        self.assertEqual(len(over), 1)
        self.assertTrue(over[0].startswith("[ERROR]"), over[0])
        within = stack_frames.check_budgets(self.functions, {pattern: 64 * 1024})
        self.assertTrue(within[0].startswith("[OK]"), within[0])

    def test_missing_root_is_an_error(self) -> None:
        report = stack_frames.check_budgets(self.functions, {r"::no_such_function$": 4096})
        self.assertTrue(report[0].startswith("[ERROR]"), report[0])

    def test_budgets_cover_the_ramdisk_read_path(self) -> None:
        self.assertTrue(any("ramdisk" in pattern and "read_sectors" in pattern
                            for pattern in stack_frames.BUDGETS))


# [T-251] Con `stack-probes`, los marcos de más de 4 KiB se reservan de página en página.
PROBED = """
ffffffff80001000 <unrolled>:
ffffffff80001000:\tpush   %rbx
ffffffff80001001:\tsub    $0x1000,%rsp
ffffffff80001008:\tmovq   $0x0,(%rsp)
ffffffff80001010:\tsub    $0x1000,%rsp
ffffffff80001017:\tmovq   $0x0,(%rsp)
ffffffff8000101f:\tsub    $0xb8,%rsp
ffffffff80001026:\tsub    $0x40,%rsp
ffffffff8000102d:\tret

ffffffff80002000 <looped>:
ffffffff80002000:\tpush   %rbp
ffffffff80002001:\tpush   %r15
ffffffff80002003:\tmov    %rsp,%r11
ffffffff80002006:\tsub    $0x10000,%r11
ffffffff8000200d:\tsub    $0x1000,%rsp
ffffffff80002014:\tmovq   $0x0,(%rsp)
ffffffff8000201c:\tcmp    %r11,%rsp
ffffffff8000201f:\tjne    ffffffff8000200d <looped+0xd>
ffffffff80002021:\tsub    $0x3d8,%rsp
ffffffff80002028:\tret

ffffffff80003000 <exactly_one_page>:
ffffffff80003000:\tsub    $0x1000,%rsp
ffffffff80003007:\tmov    %rdi,%rbx
ffffffff8000300a:\tsub    $0x50,%rsp
ffffffff80003011:\tret
"""


class StackProbeFramesTest(unittest.TestCase):
    def setUp(self) -> None:
        self.functions = stack_frames.parse_disassembly(PROBED)

    def test_unrolled_probes_add_every_page_and_the_rest(self) -> None:
        self.assertEqual(self.functions["unrolled"].frame, 8 + 8 + 2 * 0x1000 + 0xb8)

    def test_probe_loop_counts_the_r11_target_and_the_rest(self) -> None:
        self.assertEqual(self.functions["looped"].frame, 8 + 16 + 0x10000 + 0x3d8)

    def test_a_single_page_without_probe_ends_the_prologue(self) -> None:
        self.assertEqual(self.functions["exactly_one_page"].frame, 8 + 0x1000)


def nesting_sample(syscall_frame: int, fault_frame: int) -> dict[str, stack_frames.Function]:
    return {
        "syscall_entry.stack_ok": stack_frames.Function("syscall_entry.stack_ok", syscall_frame),
        "isr_page_fault": stack_frames.Function("isr_page_fault", fault_frame),
    }


class KernelStackNestingTest(unittest.TestCase):
    def test_syscall_with_a_fault_on_top_must_fit_the_usable_stack(self) -> None:
        fits = stack_frames.check_nesting(nesting_sample(14 * 1024, 12 * 1024))
        self.assertTrue(fits.startswith("[OK]"), fits)
        over = stack_frames.check_nesting(nesting_sample(16 * 1024, 13 * 1024))
        self.assertTrue(over.startswith("[ERROR]"), over)

    def test_missing_roots_are_an_error(self) -> None:
        self.assertTrue(stack_frames.check_nesting({}).startswith("[ERROR]"))

    def test_budgets_cover_syscall_entries_and_faults(self) -> None:
        for root in stack_frames.SYSCALL_ROOTS + stack_frames.FAULT_ROOTS:
            self.assertIn(root, stack_frames.BUDGETS)
        self.assertEqual(stack_frames.KERNEL_STACK_USABLE, 28 * 1024)


if __name__ == "__main__":
    unittest.main()
