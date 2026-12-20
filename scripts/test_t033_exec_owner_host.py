#!/usr/bin/env python3
"""Host tests of actual exec claim/guard code with a mock process table."""
from pathlib import Path
import sys
import unittest

sys.path.insert(0, str(Path(__file__).resolve().parent))
import rust_source  # noqa: E402
import rust_anfitrion  # noqa: E402

ROOT = Path(__file__).resolve().parents[1]

def arnes() -> str:
    """El arnés de Rust: el código real del núcleo con sus dobles y las pruebas."""
    source = rust_source.read_module(ROOT / 'kernel/src/process/mod.rs')
    start = source.index('static EXEC_TOKEN:')
    end = source.index('#[cfg(portix_tlb_fault_test)]\nstatic EXEC_TEST_RECHAZADO', start)
    actual = source[start:end]
    mock = '''
use std::cell::UnsafeCell;
use std::sync::{Mutex, MutexGuard, atomic::{AtomicU64, Ordering}};
#[derive(PartialEq)] enum ProcessState { Live, Dead }
struct Process { pid: u64, tgid: u64, es_hilo: bool, state: ProcessState, exec_transaccion: u64 }
struct Slot(UnsafeCell<Process>);
impl Slot { fn as_ptr(&self) -> *mut Process { self.0.get() } }
struct Table { processes: Vec<Slot> }
struct TableLock(Mutex<Table>);
impl TableLock { fn lock(&self) -> MutexGuard<'_, Table> { self.0.lock().unwrap() } }
static PROCESS_TABLE: TableLock = TableLock(Mutex::new(Table { processes: Vec::new() }));
static PID: AtomicU64 = AtomicU64::new(10);
mod arch { pub mod percpu { pub fn pid_actual() -> u64 { super::super::PID.load(super::super::Ordering::SeqCst) } } }
fn reset() {
    let mut table = PROCESS_TABLE.lock();
    table.processes.clear();
    for (pid, tgid, es_hilo) in [(10,10,false), (11,10,true), (12,12,false)] {
        table.processes.push(Slot(UnsafeCell::new(Process {pid,tgid,es_hilo,state:ProcessState::Live,exec_transaccion:0})));
    }
    PID.store(10, Ordering::SeqCst);
}
'''
    tests = '''
#[test] fn same_group_rejected_until_release() {
    reset(); let owner = iniciar_exec().unwrap(); assert_ne!(owner.token(), 0);
    PID.store(11, Ordering::SeqCst); assert!(matches!(iniciar_exec(), Err(-11)));
    drop(owner); assert!(iniciar_exec().is_ok());
}
#[test] fn different_group_not_blocked() {
    reset(); let owner = iniciar_exec().unwrap();
    PID.store(12, Ordering::SeqCst); let other = iniciar_exec().unwrap();
    assert_ne!(owner.token(), other.token()); drop(other); drop(owner);
}
#[test] fn guard_follows_identity_transfer_by_token() {
    reset(); let owner = iniciar_exec().unwrap();
    { let table = PROCESS_TABLE.lock(); unsafe {
        (*table.processes[1].as_ptr()).exec_transaccion = owner.token();
        (*table.processes[0].as_ptr()).exec_transaccion = 0;
    } }
    drop(owner);
    let table = PROCESS_TABLE.lock(); assert_eq!(unsafe {(*table.processes[1].as_ptr()).exec_transaccion}, 0);
}
#[test] fn stale_guard_does_not_clear_reused_slot() {
    reset(); let owner = iniciar_exec().unwrap();
    { let table = PROCESS_TABLE.lock(); unsafe { (*table.processes[0].as_ptr()).exec_transaccion = owner.token()+100; } }
    let other = owner.token()+100; drop(owner);
    let table = PROCESS_TABLE.lock(); assert_eq!(unsafe {(*table.processes[0].as_ptr()).exec_transaccion}, other);
}
'''
    return mock + actual + tests


class PropietarioDelExec(unittest.TestCase):
    def test_reclamo_y_guarda_del_exec(self):
        rust_anfitrion.correr(self, "t033_exec_owner_host", arnes(), args=("--test-threads=1",))


if __name__ == '__main__':
    unittest.main()
