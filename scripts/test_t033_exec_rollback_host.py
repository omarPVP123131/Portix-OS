#!/usr/bin/env python3
"""Compile actual ExecCandidate Drop with logging paging/allocator stubs, not a VM."""
from pathlib import Path
import sys
import unittest

sys.path.insert(0, str(Path(__file__).resolve().parent))
import rust_anfitrion  # noqa: E402
import rust_source  # noqa: E402

ROOT = Path(__file__).resolve().parents[1]

def arnes() -> str:
    """El arnés de Rust: el código real del núcleo con sus dobles y las pruebas."""
    # T-076: `syscall/mod.rs` está partido en submódulos; se lee el módulo entero.
    text = rust_source.read_module(ROOT / 'kernel/src/syscall/mod.rs')
    start = text.index('struct ExecCandidate {')
    end = text.index('// Validate the whole saved frame', start)
    actual = text[start:end]
    stubs = '''
use std::sync::{Mutex, atomic::{AtomicU64, Ordering}};
static LOG: Mutex<Vec<&'static str>> = Mutex::new(Vec::new());
static ACTIVE: AtomicU64 = AtomicU64::new(0);
const PAGE_SIZE: usize = 4096;
mod process { pub const USER_STACK_SIZE: usize = 4 * 4096; pub const USER_STACK_TOP: usize = 0x100000; }
mod crate_arch_stub { pub fn active(c: u64) -> bool { c == super::ACTIVE.load(super::Ordering::SeqCst) } }
mod arch { pub mod percpu { pub fn cr3_en_otra_cpu(c: u64) -> bool { super::super::crate_arch_stub::active(c) } } }
mod paging {
    pub const PRESENT: u64 = 1;
    pub fn read_cr3() -> u64 { super::ACTIVE.load(super::Ordering::SeqCst) }
    pub fn es_protegida(_: u64) -> bool { false }
    pub fn pte_cruda(_: u64, va: usize) -> Option<u64> {
        let base = super::process::USER_STACK_TOP - super::process::USER_STACK_SIZE;
        if va < base + 2 * super::PAGE_SIZE { Some(PRESENT) } else { None }
    }
    pub fn unmap_page(_: u64, _: usize) -> Result<(), &'static str> { super::LOG.lock().unwrap().push("unmap"); Ok(()) }
    pub fn liberar_marcos_usuario_contiguos(_: usize, _: usize) { super::LOG.lock().unwrap().push("stack_free"); }
    pub fn free_user_pages_dispersos(_: u64, lo: usize, hi: usize) { assert_eq!(lo, 0); assert_eq!(hi, 0x800000000000); super::LOG.lock().unwrap().push("sparse_free"); }
    pub fn free_address_space(_: u64) { super::LOG.lock().unwrap().push("root_free"); }
}
'''
    tests = '''
fn reset() { LOG.lock().unwrap().clear(); ACTIVE.store(0, Ordering::SeqCst); }
#[test] fn committed_no_cleanup() { reset(); drop(ExecCandidate { cr3: 0, stack: 0x2000 }); assert!(LOG.lock().unwrap().is_empty()); }
#[test] fn candidate_without_stack() { reset(); drop(ExecCandidate { cr3: 0x1000, stack: 0 }); assert_eq!(*LOG.lock().unwrap(), vec!["sparse_free", "root_free"]); }
#[test] fn partial_stack_unmapped_before_single_free() { reset(); drop(ExecCandidate { cr3: 0x1000, stack: 0x2000 }); assert_eq!(*LOG.lock().unwrap(), vec!["unmap", "unmap", "stack_free", "sparse_free", "root_free"]); }
#[test] fn active_candidate_fails_before_release() { reset(); ACTIVE.store(0x1000, Ordering::SeqCst); let result = std::panic::catch_unwind(|| drop(ExecCandidate { cr3: 0x1000, stack: 0x2000 })); assert!(result.is_err()); assert!(LOG.lock().unwrap().is_empty()); ACTIVE.store(0, Ordering::SeqCst); }
'''
    return stubs + actual + tests


class RetrocesoDelExec(unittest.TestCase):
    def test_drop_de_execcandidato(self):
        rust_anfitrion.correr(self, "t033_exec_rollback_host", arnes(), args=("--test-threads=1",))


if __name__ == '__main__':
    unittest.main()
