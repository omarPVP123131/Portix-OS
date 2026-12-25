"""Regresión estructural: los marcos no vuelven al asignador antes del TLB shootdown."""
from pathlib import Path
import sys

sys.path.insert(0, str(Path(__file__).resolve().parent))
import rust_source  # noqa: E402
import unittest

ROOT = Path(__file__).resolve().parents[1]
# T-262: `mem/paging.rs`, `arch/smp.rs` y `arch/isr_handlers.rs` también están partidos.
PAGING = rust_source.read_module(ROOT / "kernel/src/mem/paging.rs")
# T-076: `syscall/mod.rs` está partido en submódulos; se lee el módulo entero.
SYSCALL = rust_source.read_module(ROOT / "kernel/src/syscall/mod.rs")


def function_body(text: str, signature: str) -> str:
    start = text.index(signature)
    brace = text.index("{", start)
    depth = 0
    for i in range(brace, len(text)):
        if text[i] == "{":
            depth += 1
        elif text[i] == "}":
            depth -= 1
            if depth == 0:
                return text[brace + 1:i]
    raise AssertionError(f"bloque sin cerrar: {signature}")


class TlbReclamation(unittest.TestCase):
    def test_shootdown_immediate_fails_closed(self):
        body = function_body(PAGING, "pub fn flush_tlb_page(")
        self.assertIn("if !crate::arch::smp::tlb_shootdown()", body)
        self.assertIn("panic!(\"TLB shootdown de página sin acuse", body)
        full = function_body(PAGING, "pub fn flush_tlb()")
        self.assertIn("if needed && !crate::arch::smp::tlb_shootdown()", full)
        self.assertIn("panic!(\"TLB shootdown sin acuse", full)

    def test_shootdown_of_batch_fails_closed(self):
        body = function_body(PAGING, "pub fn end_tlb_batch(")
        self.assertIn("!crate::arch::smp::tlb_shootdown()", body)
        self.assertIn("panic!(\"TLB shootdown por lote sin acuse", body)

    def test_madvise_unmaps_before_of_release_in_both_cases(self):
        body = function_body(SYSCALL, "fn sys_madvise(")
        # Página presente dinámica y página protegida con marco.
        occurrences = []
        cursor = 0
        while True:
            pos = body.find("paging::unmap_page(cr3, vaddr)", cursor)
            if pos < 0:
                break
            occurrences.append(pos)
            cursor = pos + 1
        self.assertEqual(len(occurrences), 2)
        frees = []
        cursor = 0
        while True:
            pos = body.find("paging::free_user_frame(", cursor)
            if pos < 0:
                break
            frees.append(pos)
            cursor = pos + 1
        self.assertEqual(len(frees), 2)
        self.assertTrue(all(u < f for u, f in zip(occurrences, frees)))

    def test_mmap_fixed_retains_frames_until_close_batch(self):
        body = function_body(SYSCALL, "fn sys_mmap(")
        self.assertIn("let mut retired_frames = [0usize; 128]", body)
        self.assertIn("paging::unmap_page(cr3, vaddr).is_ok() && paging::is_dynamic_addr(p)", body)
        # En la rama principal del lote, el cierre con acuse precede a la liberación.
        closing = body.index("paging::end_tlb_batch();\n    for k in 0..n_retired")
        release = body.index("paging::free_user_frame(retired_frames[k]);", closing)
        self.assertLess(closing, release)

    def test_mremap_no_releases_before_of_unmap(self):
        body = function_body(SYSCALL, "fn sys_mremap(")
        self.assertEqual(body.count("paging::unmap_page(cr3, vaddr).is_ok()"), 2)
        self.assertEqual(body.count("paging::free_user_frame(paddr);"), 2)
        self.assertLess(body.index("paging::unmap_page(cr3, vaddr).is_ok()"), body.index("paging::free_user_frame(paddr);"))
        self.assertLess(body.rindex("paging::unmap_page(cr3, vaddr).is_ok()"), body.rindex("paging::free_user_frame(paddr);"))

    def test_cleanup_of_space_no_releases_before_of_unmap(self):
        sparse = function_body(PAGING, "pub fn free_user_pages_scattered(")
        heap = function_body(PAGING, "pub fn free_user_heap_pages(")
        self.assertLess(sparse.index("unmap_page(cr3, v).is_ok()"), sparse.index("free_user_frame(p)"))
        self.assertLess(heap.index("unmap_page(cr3, v).is_ok()"), heap.index("free_user_frame(paddr)"))


class TlbLifecycle(unittest.TestCase):
    process = rust_source.read_module(ROOT / "kernel/src/process/mod.rs")

    def test_exec_leader_removes_siblings_and_wait_cr3(self):
        body = function_body(self.process, "pub fn execve_from_thread(")
        leader = body[body.index("if unsafe { !(*cur).is_thread }"):body.index("let (tid, tgid)")]
        self.assertIn("terminate_group_thread(t, 0)", leader)
        self.assertIn("group_threads(pid, pid) == 0", leader)
        self.assertIn("!crate::arch::percpu::cr3_on_other_cpu(cr3)", leader)
        self.assertLess(leader.index("wait_without_bkl"), leader.index("return Ok(false)"))

    def test_exec_stack_only_after_quiescence(self):
        body = function_body(SYSCALL, "fn sys_execve(")
        self.assertNotIn("if was_thread && old_cr3_pending", body)
        self.assertNotIn("old_cr3 != paging::read_cr3()", body)
        guard = body.index("if old_cr3_pending != 0 && old_cr3_pending != new_cr3")
        free = body.index("paging::free_user_frames_contiguous(old_us_phys")
        self.assertGreater(free, guard)
        self.assertLess(body.index("paging::write_cr3(new_cr3)"), free)
        self.assertLess(body.index("old_cr3_pending = 0"), guard)

    def test_exit_timeout_keeps_stack(self):
        # [T-207] La pila de usuario se libera con el resto del espacio, sólo en
        # `release_mm`, y sólo cuando nadie usa el CR3: `hand_over_mm` lo manda a
        # la cola si otra CPU o una ranura viva lo tiene, y el camino de cola
        # llena vuelve a mirarlo antes de liberar.
        body = function_body(self.process, "pub fn process_exit(")
        guard = body.index("if cr3_liberable {\n")
        self.assertLess(body.index("cr3_liberable = false;"), guard)
        self.assertGreater(body.index("hand_over_mm(m, 0)"), guard)
        self.assertNotIn("free_user_frames_contiguous", body)
        full = body[body.index("if let Err(m) = hand_over_mm"):]
        self.assertLess(full.index("if mm_in_use(cr3, 0)"), full.index("release_mm(&m)"))
        lib = function_body(self.process, "fn release_mm(")
        self.assertIn("paging::free_user_frames_contiguous(m.us_phys", lib)
        ent = function_body(self.process, "pub fn hand_over_mm(")
        self.assertLess(ent.index("if !mm_in_use(m.cr3, except)"), ent.index("release_mm(&m)"))
        use = function_body(self.process, "fn mm_in_use(")
        self.assertIn("cr3_on_other_cpu(cr3)", use)

    def test_reclaim_rejects_root_active_and_batches(self):
        body = function_body(PAGING, "pub fn free_address_space(")
        self.assertLess(body.index("assert!(cr3 != read_cr3()"), body.index("crate::mem::vmas::forget"))
        self.assertIn("!crate::arch::percpu::cr3_on_other_cpu(cr3)", body)
        for sig in ["pub fn free_user_pages_scattered(", "pub fn free_user_heap_pages("]:
            body = function_body(PAGING, sig)
            self.assertLess(body.index("assert!(TLB_BATCH[cpu]"), body.index("for_each_user_page"))


class SecondaryExecRetirement(unittest.TestCase):
    def test_active_leader_parks_without_reaping_mm(self):
        proc = rust_source.read_module(ROOT / "kernel/src/process/mod.rs")
        sched = rust_source.read_module(ROOT / "kernel/src/process/scheduler.rs")
        body = function_body(proc, "pub fn execve_from_thread(")
        self.assertNotIn("terminate_group_thread(tgid, 0)", body)
        self.assertLess(body.index("let alone = wait_without_bkl"), body.index("exec_request_leader_retire(tgid, token)?"))
        after_ack = body[body.index("exec_request_leader_retire(tgid, token)?") + len("exec_request_leader_retire(tgid, token)?"):]
        self.assertNotIn("return Err(", after_ack)
        self.assertIn("lp.exec_parked = true", after_ack)
        self.assertNotIn("lp.exec_parked = false", after_ack)
        trampoline = function_body(sched, 'pub extern "C" fn process_exit_trampoline(')
        branch = function_body(trampoline, "if (*cur).exec_retiring")
        self.assertIn("ProcessState::Blocked", branch)
        self.assertIn("set_current_pid(0)", branch)
        self.assertNotIn("process_exit(", branch)
        self.assertIn("ret_addr = 0", branch)
        self.assertIn("let _table = PROCESS_TABLE.lock()", branch)
        self.assertIn("exec_parked = true", branch)
        self.assertIn("!(*ptr).exec_parked", sched)
        self.assertLess(trampoline.index("paging::write_cr3(kcr3)"), trampoline.index("if (*cur).exec_retiring"))
        self.assertLess(trampoline.index("defer_own_stack(pid)"), trampoline.index("if (*cur).exec_retiring"))

    def test_timeout_hook_only_in_test_cfg(self):
        self.assertIn("#[cfg(portix_tlb_fault_test)]\n        498 =>", SYSCALL)
        self.assertIn("#[cfg(not(portix_tlb_fault_test))]\n    let forced_retire = false", SYSCALL)
        body = function_body(SYSCALL, "fn sys_execve(")
        self.assertIn("if forced_retire || crate::arch::percpu::cr3_on_other_cpu", body)
        self.assertLess(body.index("old_cr3_pending = 0"), body.index("paging::free_user_frames_contiguous(old_us_phys"))


class ExecFrameValidation(unittest.TestCase):
    def test_frame_rejected_before_preparation_and_commit(self):
        body = function_body(SYSCALL, "fn sys_execve(")
        check = body.index("if !is_exec_frame_valid(")
        for marker in ["paging::new_address_space()", "process::execve_from_thread(",
                       "process::fd_close(proc, i)", "proc.cr3 = new_cr3;"]:
            self.assertLess(check, body.index(marker))
        self.assertNotIn("return SyscallResult(-14i64 as u64, 0)", body[body.index("proc.cr3 = new_cr3;"):])

    def test_frame_bounds_use_checked_full_extent(self):
        body = function_body(SYSCALL, "fn is_exec_frame_valid(")
        self.assertIn("rsp.checked_sub(bottom)", body)
        self.assertIn("rsp.checked_add(process::signals::KERNEL_FRAME_SIZE)", body)
        self.assertIn("end <= top", body)


class ExecCandidateRollback(unittest.TestCase):
    def test_guard_created_before_loading_and_committed_at_publication(self):
        body = function_body(SYSCALL, "fn sys_execve(")
        self.assertLess(body.index("let mut candidate = ExecCandidate"), body.index("crate::elf::load_segments_source"))
        self.assertIn("candidate.cr3 = 0; // transfer ownership immediately before publication\n    proc.cr3 = new_cr3;", body)
        self.assertNotIn("paging::free_address_space(new_cr3)", body)
        self.assertNotIn("paging::free_user_frames_contiguous(us_base", body)
        self.assertLess(body.index("candidate.stack = us_base"), body.index("// Map user stack"))

    def test_stack_removed_then_released_once_before_sparse_walk_and_tables(self):
        body = function_body(SYSCALL, "impl Drop for ExecCandidate")
        self.assertLess(body.index("paging::unmap_page(self.cr3"), body.index("paging::free_user_frames_contiguous(self.stack"))
        self.assertEqual(body.count("paging::free_user_frames_contiguous(self.stack"), 1)
        self.assertLess(body.index("paging::free_user_pages_scattered"), body.index("paging::free_address_space(self.cr3)"))
        self.assertIn("if self.cr3 == 0 { return; }", body)

    def test_uninstalled_argument_frame_released(self):
        body = function_body(SYSCALL, "fn sys_execve(")
        self.assertIn("paging::free_user_frame(m); // not installed", body)
        elf = (ROOT / "kernel/src/elf.rs").read_text()
        self.assertIn("paging::free_page(hva); // allocation not yet owned by the mm", elf)


class ExecCancellation(unittest.TestCase):
    def test_cancel_rechecked_under_bkl_before_park(self):
        signals = rust_source.read_module(ROOT / "kernel/src/process/signals.rs")
        body = function_body(signals, "pub fn deliver_pending(")
        guard = body.index("let _retire = crate::arch::bkl::Guard::acquire()")
        check = body.index("if unsafe { (*cur).exec_retiring } &&", guard)
        self.assertLess(guard, check)
        self.assertLess(check, body.index("super::scheduler::process_exit_trampoline()", check))

    def test_request_does_not_inject_user_signal_and_clears_on_timeout(self):
        proc = rust_source.read_module(ROOT / "kernel/src/process/mod.rs")
        body = function_body(proc, "fn exec_request_leader_retire(")
        self.assertNotIn("sig_pending", body)
        self.assertNotIn("terminate_group_thread", body)
        cancel = function_body(body, "if !ok")
        self.assertIn("(*l).exec_retiring = false", cancel)
        self.assertIn("assert!(!(*l).exec_parked", cancel)
        self.assertIn("PROCESS_TABLE.lock()", cancel)


class ExecTransactionOwnership(unittest.TestCase):
    def test_claim_precedes_candidate_and_release_precedes_noreturn(self):
        body = function_body(SYSCALL, "fn sys_execve(")
        self.assertLess(body.index("process::start_exec()"), body.index("paging::new_address_space()"))
        self.assertLess(body.index("drop(exec_transaction)"), body.index("if proc.ptrace_traced"))
        self.assertLess(body.index("drop(exec_transaction)"), body.index("crate::arch::smp::ap_go_idle()"))

    def test_token_guard_has_no_process_pointer_and_moves_with_identity(self):
        proc = rust_source.read_module(ROOT / "kernel/src/process/mod.rs")
        self.assertIn("pub struct ExecTransaction { token: u64 }", proc)
        drop = function_body(proc, "impl Drop for ExecTransaction")
        self.assertIn("(*p).exec_transaction == self.token", drop)
        body = function_body(proc, "pub fn execve_from_thread(")
        self.assertIn("cp.exec_transaction = lp.exec_transaction", body)
        self.assertIn("lp.exec_transaction = 0", body)
        self.assertIn("drop(identity_table)", body)

    def test_ack_revalidated_with_owner_after_wait(self):
        proc = rust_source.read_module(ROOT / "kernel/src/process/mod.rs")
        body = function_body(proc, "fn exec_request_leader_retire(")
        self.assertIn("let ok = observed && exec_leader_acked(tgid, token)", body)
        ack = function_body(proc, "fn exec_leader_acked(")
        self.assertIn("if (*p).exec_transaction != token { return false; }", ack)
        self.assertIn("exec cancellation by non-owner", body)


class CloneDuringExec(unittest.TestCase):
    def test_thread_rejected_before_any_candidate_allocation(self):
        proc = rust_source.read_module(ROOT / "kernel/src/process/mod.rs")
        body = function_body(proc, "pub fn process_clone_thread(")
        check = body.index("if leader.exec_transaction != 0")
        self.assertLess(body.index("assert!(crate::arch::bkl::is_owner()"), check)
        self.assertLess(body.index("let _exec_table = PROCESS_TABLE.lock()"), check)
        self.assertLess(check, body.index("alloc_slot_and_pid()"))
        self.assertLess(check, body.index("kernel_stack::allocate()"))  # [T-251] antes alloc_zeroed
        self.assertNotIn("release_all()", body)

    def test_clone_and_clone3_propagate_eagain(self):
        body = function_body(SYSCALL, "fn sys_clone(")
        self.assertIn("process::process_clone_thread(", body)
        self.assertIn("None => return -11", body)
        clone3 = function_body(SYSCALL, "fn sys_clone3(")
        self.assertIn("sys_clone(", clone3)


class ExecRetirementInterruptState(unittest.TestCase):
    def test_timeout_if_measurement_is_test_only_and_runner_requires_it(self):
        body = function_body(SYSCALL, "fn sys_execve(")
        wait = function_body(body, "if old_cr3_pending != 0 && (forced_retire")
        self.assertIn('#[cfg(portix_tlb_fault_test)]\n        if forced_retire {\n            let after: u64;', wait)
        self.assertIn('assert_eq!(rf & 0x200, after & 0x200', wait)
        self.assertIn('assert!(crate::arch::bkl::is_owner()', wait)
        self.assertLess(wait.index('reacquire(d_cgn)'), wait.index('let after: u64'))
        runner = (ROOT / 'scripts/probe_t033_exec_lifecycle.py').read_text()
        self.assertIn('T033-RETIRE-IF', runner)
        self.assertIn('after=\\1 bkl=1', runner)

    def test_postcommit_wait_preserves_if_before_bkl_reacquire(self):
        body = function_body(SYSCALL, "fn sys_execve(")
        wait = function_body(body, "if old_cr3_pending != 0 && (forced_retire")
        save = wait.index('out(reg) rf')
        release = wait.index('crate::arch::bkl::release_all()')
        enable = wait.index('asm!("sti"')
        restore = wait.index('if rf & (1 << 9) == 0')
        disable = wait.index('asm!("cli"', restore)
        reacquire = wait.index('crate::arch::bkl::reacquire(d_cgn)')
        recheck = wait.index('if forced_retire || crate::arch::percpu::cr3_on_other_cpu')
        self.assertTrue(save < release < enable < restore < disable < reacquire < recheck)
        # Both normal completion and timeout must cross the restoration.
        loop = function_body(wait, 'while (forced_retire')
        self.assertNotIn('return', loop)
        self.assertNotIn('break', loop)
        self.assertNotIn('continue', loop)

    def test_bkl_acquisition_does_not_replace_caller_if_contract(self):
        bkl = (ROOT / "kernel/src/arch/bkl.rs").read_text()
        acquire = function_body(bkl, "pub fn acquire()")
        # [2.2.0] RFLAGS se lee sólo al tener que esperar, pero ANTES del `sti`,
        # y sólo se vuelve a cerrar IF si estaba cerrado al llegar.
        self.assertIn('if_cleared = rflags & 0x200 == 0', acquire)
        lee = acquire.index('out(reg) rflags')
        opens = acquire.index('asm!("sti"')
        self.assertLess(lee, opens)
        self.assertIn('if if_cleared { unsafe { core::arch::asm!("cli"', acquire)
        retake = function_body(bkl, "pub fn reacquire(")
        self.assertIn('acquire();', retake)
        self.assertNotIn('asm!("cli"', retake)


class DispatchRetirement(unittest.TestCase):
    def test_claim_and_owner_decision_share_table_lock(self):
        proc = rust_source.read_module(ROOT / 'kernel/src/process/mod.rs')
        body = function_body(proc, 'pub fn terminate_group_thread(')
        self.assertIn('assert!(crate::arch::bkl::is_owner()', body)
        decision = function_body(body, 'let cpu =')
        self.assertIn('let guard = PROCESS_TABLE.lock()', decision)
        self.assertIn('if p.en_cpu != types::NO_CPU', decision)
        self.assertIn('p.retire_claiming = true', decision)
        self.assertIn('p.exit_alone = true', decision)
        self.assertNotIn('process_exit(', decision)
        self.assertLess(body.index('let cpu ='), body.index('process_exit(t, code)'))

    def test_scheduler_and_manual_entry_exclude_retirement_claim(self):
        scheduler = rust_source.read_module(ROOT / 'kernel/src/process/scheduler.rs')
        body = function_body(scheduler, 'pub unsafe fn pick_next_ready(')
        self.assertEqual(body.count('!(*ptr).retire_claiming'), 2)
        proc = rust_source.read_module(ROOT / 'kernel/src/process/mod.rs')
        enter = function_body(proc, 'pub fn set_current(')
        self.assertLess(enter.index('(*target).retire_claiming'), enter.index('(*target).state = ProcessState::Running'))
        # [T-075] El cuerpo de la reserva vive en el helper que el envoltorio
        # de espera de gracia (synchronize_rcu en línea) reintenta.
        alloc = function_body(proc, 'fn try_alloc_slot_and_pid(')
        self.assertIn('(*pp).retire_claiming = false', alloc)

    def test_zombie_requires_stack_handoff_not_state_alone(self):
        proc = rust_source.read_module(ROOT / 'kernel/src/process/mod.rs')
        body = function_body(proc, 'pub fn terminate_group_thread(')
        self.assertIn('p.en_cpu == types::NO_CPU && p.kernel_stack_base == 0', body)
        scheduler = rust_source.read_module(ROOT / 'kernel/src/process/scheduler.rs')
        exit = function_body(scheduler, 'pub extern "C" fn process_exit_trampoline(')
        self.assertLess(exit.index('crate::process::defer_own_stack(pid)'), exit.index('(*cur).state = ProcessState::Zombie'))
        self.assertLess(exit.index('paging::write_cr3(kcr3)'), exit.index('(*cur).state = ProcessState::Zombie'))


class DispatchWindowProbe(unittest.TestCase):
    def test_pause_is_test_only_between_real_selection_and_publication(self):
        smp = rust_source.read_module(ROOT / 'kernel/src/arch/smp.rs')
        tick = function_body(smp, 'pub extern "C" fn ap_tick_rust(')
        self.assertLess(tick.index('pick_next_ready()'), tick.index('exec_test_dispatch_pause(next)'))
        self.assertLess(tick.index('exec_test_dispatch_pause(next)'), tick.index('prepare_cpu_for(next)'))
        self.assertIn('#[cfg(portix_tlb_fault_test)]\n        crate::process::exec_test_dispatch_pause(next)', tick)
        proc = rust_source.read_module(ROOT / 'kernel/src/process/mod.rs')
        hook = function_body(proc, 'pub unsafe fn exec_test_dispatch_pause(')
        self.assertIn('assert_eq!(crate::arch::percpu::pid_actual(), 0)', hook)
        self.assertNotIn('PROCESS_TABLE.lock()', hook)
        retire = function_body(proc, 'pub fn terminate_group_thread(')
        self.assertIn('stack_owned=1 signal=1', retire)
        self.assertIn('DISPATCH_TEST_RELEASE.store(true', retire)
        self.assertNotIn('DISPATCH_TEST_RELEASE', function_body(retire, 'let cpu ='))


class LeaderClosure(unittest.TestCase):
    def test_request_by_identity_never_reaps_or_publishes_zombie(self):
        proc = rust_source.read_module(ROOT / 'kernel/src/process/mod.rs')
        body = function_body(proc, 'pub fn request_leader_close(')
        self.assertIn('assert!(crate::arch::bkl::is_owner()', body)
        decision = function_body(body, 'let cpu =')
        self.assertIn('PROCESS_TABLE.lock()', decision)
        self.assertIn('(*p).en_cpu != types::NO_CPU', decision)
        self.assertIn('(*p).leader_exited = true', decision)
        self.assertIn('(*p).term_signal = term_signal', decision)
        self.assertIn('(*p).exit_alone = true', decision)
        self.assertNotIn('state = ProcessState::Zombie', body)
        self.assertNotIn('process_exit(', body)
        self.assertNotIn('fd_close(', body)
        self.assertNotIn('write_cr3(', body)

    def test_all_three_callers_use_request_not_snapshot_close(self):
        proc = rust_source.read_module(ROOT / 'kernel/src/process/mod.rs')
        # T-261: el módulo entero incluye un comentario del planificador que la nombra; lo que
        # no puede volver es la función ni una llamada.
        self.assertNotIn('close_leader_sleeping(', proc)
        self.assertNotIn('close_leader_sleeping', SYSCALL)
        for signature in ['fn sys_exit_thread(', 'fn sys_exit_group(']:
            body = function_body(SYSCALL, signature)
            self.assertIn('request_leader_close(', body)
            self.assertNotIn('pid_on_other_cpu(tgid)', body)
        fatal = function_body(proc, 'pub fn kill_group_by_signal(')
        self.assertIn('request_leader_close(tgid, code, term_signal)', fatal)

    def test_fd_cleanup_is_local_and_preserves_exec_candidate_handoff(self):
        scheduler = rust_source.read_module(ROOT / 'kernel/src/process/scheduler.rs')
        body = function_body(scheduler, 'pub extern "C" fn process_exit_trampoline(')
        self.assertIn('if !(*cur).exec_retiring && !(*cur).is_thread', body)
        self.assertLess(body.index('defer_own_stack(pid)'), body.index('super::fd_close('))
        self.assertLess(body.index('super::fd_close('), body.index('(*cur).state = ProcessState::Zombie'))


class LeaderDispatchProbe(unittest.TestCase):
    def test_pause_selects_leader_and_release_requires_owned_non_zombie(self):
        proc = rust_source.read_module(ROOT / 'kernel/src/process/mod.rs')
        pause = function_body(proc, 'pub unsafe fn exec_test_dispatch_pause(')
        self.assertIn('!(*next).is_thread && (*next).pid == group', pause)
        request = function_body(proc, 'pub fn request_leader_close(')
        self.assertIn('#[cfg(portix_tlb_fault_test)]', request)
        self.assertIn('p.state != ProcessState::Zombie', request)
        self.assertIn('p.kernel_stack_base != 0 && !p.retire_claiming', request)
        self.assertIn('p.ppid != 0', request)
        self.assertIn('DISPATCH_TEST_RELEASE.store(true', request)
        self.assertNotIn('DISPATCH_TEST_RELEASE', function_body(request, 'let cpu ='))
        runner = (ROOT / 'scripts/probe_t033_exec_lifecycle.py').read_text()
        self.assertIn('zombie=0 stack_owned=1 signal=1', runner)
        self.assertIn('T033-LEADER-DISPATCH-PASS', runner)


class FatalExceptionExit(unittest.TestCase):
    def test_user_fatal_uses_bkl_signal_and_common_trampoline(self):
        isr = rust_source.read_module(ROOT / 'kernel/src/arch/isr_handlers.rs')
        body = function_body(isr, 'fn try_recover_ring3(')
        kernel = function_body(body, 'if !is_from_ring3()')
        self.assertIn('return 0;', kernel)
        self.assertNotIn('prepare_signal_termination', kernel)
        self.assertLess(body.index('crate::arch::bkl::acquire()'), body.index('prepare_signal_termination(sig, pid)'))
        self.assertLess(body.index('prepare_signal_termination(sig, pid)'), body.index('process_exit_trampoline()'))
        self.assertNotIn('process_exit(', isr)
        self.assertNotIn('pick_next_ready()', body)
        self.assertNotIn('write_cr3(', body)
        self.assertNotIn('kill_current_process', isr)

    def test_exception_signals_are_explicit_at_call_sites(self):
        isr = rust_source.read_module(ROOT / 'kernel/src/arch/isr_handlers.rs')
        for reason, sig in [('invalid_opcode', 'SIGILL'), ('divide_by_zero', 'SIGFPE'),
                            ('page_fault', 'SIGSEGV'), ('general_protection', 'SIGSEGV')]:
            import re
            self.assertRegex(isr, r'try_recover_ring3\("' + reason + r'", [^,]+, crate::process::signals::' + sig + r'\)')
        self.assertIn('try_recover_ring3(reason, dr6, crate::process::signals::SIGTRAP)', isr)

    def test_probe_requires_real_cpu_entry_and_successor_checks(self):
        fixture = (ROOT / 'scripts/guest_probes/t033_exec_lifecycle.rs').read_text()
        self.assertEqual(fixture.count('asm!("ud2", options(noreturn))'), 2)
        runner = (ROOT / 'scripts/probe_t033_exec_lifecycle.py').read_text()
        self.assertIn('text.count("[R3-EXC] invalid_opcode") == 2', runner)
        self.assertIn('T033-CPU-FAULT-SUCCESSOR', runner)


class ExitHandoffContract(unittest.TestCase):
    def test_fail_closed_checks_precede_identity_and_resource_changes(self):
        proc = rust_source.read_module(ROOT / 'kernel/src/process/mod.rs')
        body = function_body(proc, 'pub fn process_exit(')
        self.assertLess(body.index('assert!(crate::arch::bkl::is_owner()'), body.index('PROCESS_TABLE.lock()'))
        check = body.index('assert!(exit_has_handoff(')
        stack = body.index('process_exit would release its active kernel stack')
        self.assertLess(check, stack)
        self.assertLess(stack, body.index('(*ptr).state = ProcessState::Dead'))
        self.assertLess(stack, body.index('kernel_stack::release('))  # [T-251] antes dealloc
        self.assertLess(stack, body.index('forget_process(pid)'))
        self.assertIn('.map_or(true, |end| rsp >= base && rsp < end)', body)

    def test_predicate_never_allows_a_claim_to_override_cpu_ownership(self):
        proc = rust_source.read_module(ROOT / 'kernel/src/process/mod.rs')
        body = function_body(proc, 'fn exit_has_handoff(')
        self.assertIn('en_cpu == types::NO_CPU && (retire || stack == 0)', body)


class ExitContractNegativeProbe(unittest.TestCase):
    def test_probe_is_cfg_only_and_invokes_process_exit_on_current_context(self):
        body = function_body(SYSCALL, 'fn linux_syscall_match(')
        start = body.index('500 => {')
        probe = body[start:body.index('_ => {', start)]
        self.assertIn('#[cfg(portix_tlb_fault_test)]', body[start-120:start])
        self.assertIn('crate::arch::percpu::pid_actual()', probe)
        self.assertIn('process::process_exit(pid, 0)', probe)
        self.assertIn('[T033-EXIT-CONTRACT-TRIGGER]', probe)
        self.assertIn('[T033-EXIT-CONTRACT-FAIL]', probe)
        self.assertLess(probe.index('[T033-EXIT-CONTRACT-TRIGGER]'), probe.index('process::process_exit(pid, 0)'))

    def test_runner_requires_contract_panic_before_process_exit_teardown(self):
        runner = (ROOT / 'scripts/probe_t033_exit_contract_negative.py').read_text()
        self.assertIn('process_exit without exclusive retirement or stack handoff', runner)
        self.assertIn('[T033-EXIT-CONTRACT-TRIGGER]', runner)
        self.assertIn('exit-contract-negative-serial.log', runner)
        fixture = (ROOT / 'scripts/guest_probes/t033_exec_lifecycle.rs').read_text()
        self.assertIn('if mode == "exit-contract"', fixture)
        self.assertIn('syscall(500)', fixture)



if __name__ == "__main__":
    unittest.main(verbosity=2)
