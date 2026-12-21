#!/usr/bin/env python3
"""Controles estáticos y de parsing para T-023 (sin sustituir QEMU)."""
import unittest
from pathlib import Path

if __package__:
    from . import rust_source
    from .headless.source import suite_source
    from .probe_t023_traces import counts, value_node
else:
    import rust_source
    from headless.source import suite_source
    from probe_t023_traces import counts, value_node

ROOT = Path(__file__).resolve().parents[1]


class ProbeT023(unittest.TestCase):
    def test_counts_distinguishes_three_families(self):
        text = "[SYS] A\n[RAMFS] B\nSCHED: C\n[SYS] D\n[PROCFS] no\n"
        self.assertEqual(counts(text), {"[SYS]": 2, "[RAMFS]": 1, "SCHED:": 1})

    def test_value_node_requires_line_independent(self):
        self.assertEqual(value_node("cat /proc/sys/portix/serial_trace\r\n0\r\nT023\r\n"), "0")
        self.assertEqual(value_node("cat nodo\r\r\n0\r\r\n"), "0")
        self.assertEqual(value_node("prompt$ echo 1\r\n1\r\n"), "1")
        self.assertIsNone(value_node("echo 1\r\nno existe\r\n"))
        self.assertIsNone(value_node("10\r\n"))

    def test_all_emitters_have_guard(self):
        files = (
            "kernel/src/syscall/mod.rs",
            "kernel/src/drivers/storage/ramfs.rs",
            "kernel/src/process/scheduler.rs",
        )
        found = 0
        # T-261 y T-076: el planificador y `syscall/` están partidos; se recorren también sus submódulos.
        paths = [f for rel in files for f in rust_source.module_files(ROOT / rel)]
        for path in paths:
            rel = path.relative_to(ROOT).as_posix()
            lines = path.read_text(encoding="utf-8").splitlines()
            for i, line in enumerate(lines):
                # serial::line: trazas de una sola escritura (2.2.0-alpha.19).
                if "serial::write_str" not in line and "serial::line(" not in line:
                    continue
                if not any(p in line for p in ("[SYS]", "[RAMFS]", "SCHED:")):
                    continue
                found += 1
                context = "\n".join(lines[max(0, i - 7):i + 1])
                self.assertIn("trace_enabled", context, f"emisor sin guarda: {rel}:{i + 1}")
        self.assertGreaterEqual(found, 39)

    def test_node_runtime_is_readable_and_writable(self):
        procfs = (ROOT / "kernel/src/drivers/storage/procfs.rs").read_text(encoding="utf-8")
        syscall = rust_source.read_module(ROOT / "kernel/src/syscall/mod.rs")  # T-076: partido en submódulos
        devsuite = rust_source.read_module(ROOT / "kernel/src/system/devsuite.rs")  # T-266: partido en submódulos
        serial = (ROOT / "kernel/src/drivers/serial.rs").read_text(encoding="utf-8")
        self.assertIn('rel == "sys/portix/serial_trace"', procfs)
        self.assertIn("ProcFileType::SerialTrace => \"serial_trace\"", procfs)
        self.assertIn("process::ProcFileType::SerialTrace", syscall)
        self.assertIn('("serial_trace", "on")', devsuite)
        self.assertIn('("serial_trace", "off")', devsuite)
        self.assertIn("TRACE_ENABLED: AtomicBool = AtomicBool::new(false)", serial)

    def test_runner_bounds_all_consumers_of_mmap(self):
        source = suite_source()
        regions = (
            ("idx_t1b = self.get_log_len()", 'print("\\n[*] Validating T1c'),
            ("idx_tcc = self.get_log_len()", 'self.execute_and_verify("run /usr/bin/tcc -run'),
            ("idx_t010v = self.get_log_len()", "idx_t026j = self.get_log_len()"),
        )
        for start, end in regions:
            with self.subTest(region=start):
                i = source.index(start)
                j = source.index(end, i)
                before = source[:i]
                self.assertGreater(
                    before.rfind("self.serial_trace(True)"),
                    before.rfind("self.serial_trace(False)"),
                    f"la traza no esta activa al entrar en {start}",
                )
                self.assertIn(
                    "self.serial_trace(False)", source[i:j],
                    f"la traza no se apaga al salir de {start}",
                )


if __name__ == "__main__":
    unittest.main(verbosity=2)
