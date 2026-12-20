"""Host tests of the exact scalar retirement predicate; not kernel quiescence proof."""
from pathlib import Path
import re
import sys
import unittest

sys.path.insert(0, str(Path(__file__).resolve().parent))
import rust_source  # noqa: E402
import rust_anfitrion  # noqa: E402

ROOT = Path(__file__).resolve().parents[1]
source = rust_source.read_module(ROOT / "kernel/src/process/mod.rs")
match = re.search(r"fn salida_tiene_handoff\(.*?\n\}", source, re.S)
assert match
constant = re.search(r"pub const SIN_CPU: u8 = ([^;]+);", (ROOT / "kernel/src/process/types.rs").read_text())
assert constant
harness = "mod types { pub const SIN_CPU: u8 = " + constant[1] + "; }\n" + match[0] + r'''
#[test]
fn reserved_cpu_rejected_even_with_claim_or_stack_transfer() {
    for cpu in [0u8, 1, 254] {
        for stack in [0usize, 0x1000] {
            for claim in [false, true] {
                assert!(!salida_tiene_handoff(cpu, stack, claim));
            }
        }
    }
}
#[test]
fn unowned_live_stack_without_claim_rejected() {
    assert!(!salida_tiene_handoff(types::SIN_CPU, 0x1000, false));
}
#[test]
fn unowned_retirement_claim_accepts_owned_stack_for_cleanup() {
    assert!(salida_tiene_handoff(types::SIN_CPU, 0x1000, true));
}
#[test]
fn deferred_stack_accepts_unowned_context() {
    for claim in [false, true] {
        assert!(salida_tiene_handoff(types::SIN_CPU, 0, claim));
    }
}
'''


class ContratoDeSalida(unittest.TestCase):
    def test_predicado_salida_tiene_handoff(self):
        rust_anfitrion.correr(self, "t033_exit_contract_host", harness, args=("--nocapture",))


if __name__ == "__main__":
    unittest.main()
