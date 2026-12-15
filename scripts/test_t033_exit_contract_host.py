"""Host tests of the exact scalar retirement predicate; not kernel quiescence proof."""
from pathlib import Path
import re
import os
import subprocess
import tempfile
import unittest

ROOT = Path(__file__).resolve().parents[1]
source = (ROOT / "kernel/src/process/mod.rs").read_text()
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
(ROOT / "docs/evidencias/t033-lifecycle").mkdir(parents=True, exist_ok=True)
(ROOT / "docs/evidencias/t033-lifecycle/exit-contract-host.rs").write_text(harness)
with tempfile.TemporaryDirectory() as tmp:
    rust = Path(tmp) / "test.rs"
    binary = Path(tmp) / "test"
    rust.write_text(harness)
    # El toolchain puede vivir fuera del home (CARGO_HOME apunta a otro sitio
    # cuando /home tiene techo de espacio): se busca por PATH y por CARGO_HOME,
    # no en una ruta fija, y si no esta se omite en vez de fallar al importar.
    import os as _os
    import shutil as _shutil
    compiler = _os.environ.get("PORTIX_RUSTC") or _shutil.which("rustc")
    if not compiler:
        _cand = Path(_os.environ.get("CARGO_HOME", str(Path.home() / ".cargo"))) / "bin/rustc"
        compiler = str(_cand) if _cand.exists() else None
    if not compiler:
        raise unittest.SkipTest("no hay rustc disponible para el contrato de T-033")
    import sys as _sys
    _sys.path.insert(0, str(ROOT / "scripts"))
    import toolchain as _toolchain  # [T-219] el nightly fijado
    _sys.path.pop(0)
    subprocess.run([compiler, _toolchain.mas(ROOT), "--edition=2021", "--test", str(rust), "-o", str(binary)], check=True)
    subprocess.run([str(binary), "--nocapture"], check=True)
