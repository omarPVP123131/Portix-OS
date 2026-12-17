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


if __name__ == "__main__":
    unittest.main()
