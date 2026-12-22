#!/usr/bin/env python3
"""T-283: pruebas en el anfitrión de `scripts/abi_crossings.py` (cruces de la frontera fuera de la sonda)."""
from __future__ import annotations

import sys
import tempfile
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import abi_crossings  # noqa: E402


def warning(pid: int, name: str, abi: str, gate: str, nr: int, result: str = "permitida", mode: str = "watch") -> str:
    return (f"[ABI] aviso: pid={pid} ({name}) personalidad {abi} uso la puerta {gate} (nr {nr}): "
            f"{result} (modo {mode})")


PROBE = "\n".join([
    warning(40, "abi-portix", "portix", "syscall", 39),
    warning(41, "/tmp/frontera-li", "linux", "int 0x80", 1),
    warning(42, "abi-portix", "portix", "syscall", 39, "ENOSYS", "strict"),
    warning(43, "/tmp/frontera-li", "linux", "int 0x80", 1, "ENOSYS", "strict"),
    "[T058] pids a=40 b=41 c=42 d=43 e=44",
])


class CrossingsTest(unittest.TestCase):
    def test_probe_alone_is_clean(self):
        self.assertEqual(abi_crossings.crossings(PROBE), [])

    def test_other_programs_are_listed_and_grouped(self):
        text = "\n".join([warning(7, "test_posix", "portix", "syscall", 4), PROBE,
                          warning(9, "test_posix", "portix", "syscall", 56),
                          warning(12, "busybox", "linux", "int 0x80", 20, "ENOSYS", "strict")])
        found = abi_crossings.crossings(text)
        self.assertEqual([c["pid"] for c in found], ["7", "9", "12"])
        lines = abi_crossings.summary_lines(found)
        self.assertEqual(len(lines), 2)
        self.assertIn("test_posix: personalidad portix por la puerta syscall, 2 proceso(s), nr 4,56 (permitida)", lines[0])
        self.assertIn("busybox: personalidad linux por la puerta int 0x80, 1 proceso(s), nr 20 (ENOSYS)", lines[1])

    def test_probe_pids_only_count_in_their_pass(self):
        # La misma numeración de pids en otra pasada (otro arranque) sí es un cruce.
        text = PROBE + "\n===== pasada pid=1 img=x =====\n" + warning(40, "vdso-check", "portix", "syscall", 228)
        found = abi_crossings.crossings(text)
        self.assertEqual([(c["pid"], c["name"]) for c in found], [("40", "vdso-check")])

    def test_cli_strict_exit_code(self):
        with tempfile.TemporaryDirectory() as tmp:
            clean = Path(tmp) / "clean.log"
            clean.write_text(PROBE, encoding="utf-8")
            dirty = Path(tmp) / "dirty.log"
            dirty.write_text(PROBE + "\n" + warning(3, "portix-bench", "portix", "syscall", 110), encoding="utf-8")
            self.assertEqual(abi_crossings.main([str(clean), "--strict"]), 0)
            self.assertEqual(abi_crossings.main([str(dirty), "--strict"]), 1)
            self.assertEqual(abi_crossings.main([str(dirty)]), 0)
            self.assertEqual(abi_crossings.main([str(Path(tmp) / "missing.log"), "--strict"]), 0)


if __name__ == "__main__":
    unittest.main()
