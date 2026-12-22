#!/usr/bin/env python3
"""[T-225] Pruebas del fuzzer de llamadas al sistema sin arrancar Portix.

* El plan de portix-fuzz (userland/bin/portix-fuzz/src/plan.rs) se compila en
  el anfitrión con `rustc --test`. Sus pruebas exigen que ningún argumento
  apunte a memoria propia, que la lista negra se respete y que el desmapeador
  no salga de su región.
* El driver (scripts/fuzz_syscalls.py) extrae bien las paradas, las semillas y
  las firmas de un serie de ejemplo.
* Rust y Python no se desincronizan: el mismo SplitMix64, los mismos
  marcadores, las opciones de la orden y las esperas del hijo.
"""
from __future__ import annotations

import re
import sys
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import fuzz_syscalls  # noqa: E402
import host_rust  # noqa: E402

ROOT = Path(__file__).resolve().parents[1]
FUZZ_SRC = ROOT / "userland" / "bin" / "portix-fuzz" / "src"
PLAN = FUZZ_SRC / "plan.rs"
STRESS = FUZZ_SRC / "stress.rs"
MAIN = FUZZ_SRC / "main.rs"

SAMPLE_SERIAL = """\
[PORTIX-FUZZ-ESTRES] semilla=0x0000000000001234 segundos=60 hilos=4 ronda=3s rondas=0
[PORTIX-FUZZ-RONDA] n=0 semilla=0x0000000000001234 t=0s llamadas=0
[PORTIX-FUZZ-RONDA] n=1 semilla=0x1a2b3c4d5e6f7081 t=3s llamadas=81234
[PORTIX-FUZZ-PARADA] tipo=senal-11 ronda=1 semilla=0x1a2b3c4d5e6f7081 reproducir: portix-fuzz --seed 0x1a2b3c4d5e6f7081 --rounds 1 --round-secs 3 --threads 4
[PORTIX-FUZZ-RONDA] n=2 semilla=0x00000000deadbeef t=7s llamadas=160000
"""

PANIC_TAIL = """
=== KERNEL PANIC ===
  at kernel/src/mem/paging.rs:812:9
  msg: PTE inesperada 0xffff800012345000
  syscall: linux 11 pid=42 cpu=1 (dentro)
=====================
PANIC RIP=0xffffffff80123456
"""

# Pánico real de la primera prueba local (reserva de tamaño elegido por el usuario).
ALLOC_PANIC = """
=== KERNEL PANIC ===
  at /opt/rustup/toolchains/nightly-2026-12-15-x86_64-unknown-linux-gnu/lib/rustlib/src/rust/library/alloc/src/alloc.rs:698:9
  msg: memory allocation of 34359738368 bytes (aligned to 1 byte) failed
  syscall: nativa 124 pid=42 cpu=0 (dentro)
=====================
"""


class PlanOnHostTest(unittest.TestCase):
    def test_plan_guarantees_hold(self):
        output = host_rust.run(self, "t225_plan", file=PLAN)
        for name in ("generated_values_never_point_into_own_memory", "random_calls_are_never_denied",
                     "deadly_calls_are_denied_in_both_tables", "region_ops_stay_inside_the_region",
                     "splitmix64_matches_reference_vector"):
            self.assertIn(f"tests::{name} ... ok", output)


class SerialParsingTest(unittest.TestCase):
    def test_userland_stops_keep_kind_round_and_seed(self):
        stops = fuzz_syscalls.userland_stops(SAMPLE_SERIAL, "build/logs/fuzz-0.log", 0)
        self.assertEqual(len(stops), 1)
        self.assertEqual((stops[0].kind, stops[0].round, stops[0].seed), ("senal-11", 1, "0x1a2b3c4d5e6f7081"))
        self.assertEqual(stops[0].signature, "portix-fuzz: senal-11")

    def test_last_round_is_the_one_in_progress(self):
        self.assertEqual(fuzz_syscalls.last_round(SAMPLE_SERIAL), (2, "0x00000000deadbeef"))
        self.assertIsNone(fuzz_syscalls.last_round("sin rondas"))

    def test_kernel_panic_is_a_stop_with_the_running_round_seed(self):
        result = fuzz_syscalls.BootResult(boot=1, seed="0x1", log="build/logs/fuzz-1.log", outcome="panico")
        fuzz_syscalls.record_stops(result, SAMPLE_SERIAL + PANIC_TAIL)
        kernel = [s for s in result.stops if s.kind == "panico"]
        self.assertEqual(len(kernel), 1)
        self.assertEqual((kernel[0].seed, kernel[0].round), ("0x00000000deadbeef", 2))
        self.assertEqual(kernel[0].signature, "=== KERNEL PANIC === at kernel/src/mem/paging.rs:812:9 | "
                                              "msg: PTE inesperada 0x? | syscall linux 11")
        self.assertEqual((result.rounds, result.calls), (3, 160000))

    def test_same_panic_at_other_addresses_groups_together(self):
        other = PANIC_TAIL.replace("0xffff800012345000", "0xffff8000abcde000")
        first = fuzz_syscalls.failure_signature(PANIC_TAIL, "=== KERNEL PANIC ===")
        second = fuzz_syscalls.failure_signature(other, "=== KERNEL PANIC ===")
        self.assertEqual(first, second)
        stops = [fuzz_syscalls.Stop("panico", first, "0x1", 0, "a.log", 0),
                 fuzz_syscalls.Stop("panico", second, "0x2", 3, "b.log", 1),
                 fuzz_syscalls.Stop("senal-11", "portix-fuzz: senal-11", "0x3", 1, "a.log", 0)]
        groups = fuzz_syscalls.group_by_signature(stops)
        self.assertEqual([(g["veces"], g["semilla"]) for g in groups], [(2, "0x1"), (1, "0x3")])

    def test_allocation_panics_group_by_syscall_not_by_size_or_toolchain(self):
        marker = "=== KERNEL PANIC ==="
        first = fuzz_syscalls.failure_signature(ALLOC_PANIC, marker)
        self.assertEqual(first, f"{marker} at rust/library/alloc/src/alloc.rs:698:9 | "
                                "msg: memory allocation of N bytes (aligned to N byte) failed | syscall nativa 124")
        other_size_and_ci = ALLOC_PANIC.replace("34359738368", "21206401085").replace(
            "/opt/rustup/toolchains/nightly-2026-12-15-x86_64-unknown-linux-gnu", "/home/runner/.rustup/toolchains/x")
        self.assertEqual(fuzz_syscalls.failure_signature(other_size_and_ci, marker), first)
        other_call = ALLOC_PANIC.replace("nativa 124", "linux 318")
        self.assertNotEqual(fuzz_syscalls.failure_signature(other_call, marker), first)

    def test_kernel_exception_signature_keeps_reason_and_rip_only(self):
        text = "[EXCEPTION-K] page_fault cpu=1 pid=42 RIP=0xFFFFFFFF8012ABCD RSP=0x1 EC=0x2 CR3=0x3\n"
        self.assertEqual(fuzz_syscalls.kernel_failure(text), "[EXCEPTION-K]")
        self.assertEqual(fuzz_syscalls.failure_signature(text, "[EXCEPTION-K]"),
                         "[EXCEPTION-K] page_fault RIP=0xffffffff8012abcd")

    def test_hang_without_kernel_marker_uses_outcome_as_signature(self):
        result = fuzz_syscalls.BootResult(boot=0, seed="0x1", log="l", outcome="colgado")
        fuzz_syscalls.record_stops(result, SAMPLE_SERIAL)
        self.assertEqual([(s.kind, s.signature) for s in result.stops][-1], ("colgado", "colgado"))

    def test_totals_come_from_the_final_line(self):
        result = fuzz_syscalls.BootResult(boot=0, seed="0x1", log="l", outcome="fin")
        done = SAMPLE_SERIAL + "[PORTIX-FUZZ-ESTRES-FAIL] 1 paradas en 20 rondas, 999 llamadas en 60 s (semilla 0x1)\n"
        fuzz_syscalls.record_stops(result, done)
        self.assertEqual((result.rounds, result.calls, len(result.stops)), (20, 999, 1))


class RustPythonAgreementTest(unittest.TestCase):
    def test_splitmix64_matches_reference_and_rust(self):
        _, first = fuzz_syscalls.splitmix64(0)
        self.assertEqual(first, 0xE220A8397B1DCDAF)
        self.assertIn("0xE220_A839_7B1D_CDAF", PLAN.read_text(encoding="utf-8"))

    def test_boot_seeds_do_not_replay_previous_rounds(self):
        master = 0x1234
        self.assertEqual(fuzz_syscalls.boot_seed(master, 0), master)
        chain, state = set(), master
        for _ in range(100):  # las 100 primeras rondas del arranque 0
            state, out = fuzz_syscalls.splitmix64(state)
            chain.add(out)
        seeds = {fuzz_syscalls.boot_seed(master, b) for b in range(1, 50)}
        self.assertEqual(len(seeds), 49)
        self.assertFalse(seeds & chain)

    def test_markers_exist_in_portix_fuzz(self):
        stress = STRESS.read_text(encoding="utf-8")
        for marker in (fuzz_syscalls.START_MARKER, fuzz_syscalls.ROUND_MARKER, fuzz_syscalls.STOP_MARKER,
                       fuzz_syscalls.PASS_MARKER, fuzz_syscalls.FAIL_MARKER):
            self.assertIn(marker, stress)

    def test_command_options_are_parsed_by_portix_fuzz(self):
        main = MAIN.read_text(encoding="utf-8")
        command = fuzz_syscalls.fuzz_command(0x10, 60, 4, 3)
        self.assertTrue(command.startswith("run portix-fuzz "))
        for option in re.findall(r"--[a-z-]+", command):
            self.assertIn(f'b"{option}"', main)

    def test_abi_watch_command_uses_the_kernel_switch(self):
        """[T-283] La orden que deja la frontera en `watch` antes del estrés escribe un modo que
        el núcleo acepta en el fichero que el núcleo expone."""
        gate = (ROOT / "kernel" / "src" / "syscall" / "abi_gate.rs").read_text(encoding="utf-8")
        procfs = (ROOT / "kernel" / "src" / "drivers" / "storage" / "procfs.rs").read_text(encoding="utf-8")
        command = fuzz_syscalls.ABI_WATCH_COMMAND
        self.assertIn("/proc/sys/portix/abi", command)
        self.assertIn('"sys/portix/abi"', procfs)
        self.assertIn('"watch" => MODE_WATCH', gate)
        self.assertRegex(command, r"echo watch > /proc/sys/portix/abi")

    def test_child_grace_matches_stress_constants(self):
        stress = STRESS.read_text(encoding="utf-8")
        seconds = [int(n) for n in re.findall(r"const (?:EXIT|KILL)_GRACE_TICKS: u64 = (\d+) \* TICKS_PER_SECOND", stress)]
        self.assertEqual(len(seconds), 2)
        self.assertEqual(sum(seconds), fuzz_syscalls.CHILD_GRACE_SECONDS)

    def test_qemu_command_uses_snapshot_serial_and_cpus(self):
        command = fuzz_syscalls.qemu_command(Path("/x/portix.img"), "1G", 4)
        self.assertEqual(command[command.index("-smp") + 1], "4")
        self.assertIn("-snapshot", command)
        self.assertEqual(command[command.index("-serial") + 1], "stdio")


if __name__ == "__main__":
    unittest.main()
