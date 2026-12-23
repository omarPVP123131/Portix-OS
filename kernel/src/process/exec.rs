//! exec desde un hilo y la transacción que lo protege.
//!
//! Separado de `process/mod.rs` en T-261, sin cambiar lo que hace.

use super::*;

static EXEC_TOKEN: core::sync::atomic::AtomicU64 = core::sync::atomic::AtomicU64::new(1);

// This guard stores a unique value, never a pointer to a reusable Process slot.
pub struct ExecTransaction { token: u64 }
impl ExecTransaction { pub fn token(&self) -> u64 { self.token } }
impl Drop for ExecTransaction {
    fn drop(&mut self) {
        let guard = PROCESS_TABLE.lock();
        for slot in &guard.processes {
            let p = slot.as_ptr() as *mut Process;
            unsafe { if (*p).exec_transaction == self.token { (*p).exec_transaction = 0; } }
        }
    }
}

pub fn start_exec() -> Result<ExecTransaction, i64> {
    let guard = PROCESS_TABLE.lock();
    let pid = crate::arch::percpu::pid_actual();
    let mut group = 0;
    for slot in &guard.processes {
        let p = unsafe { &*slot.as_ptr() };
        if p.pid == pid && p.state != ProcessState::Dead {
            group = if p.is_thread { p.tgid } else { p.pid }; break;
        }
    }
    if group == 0 { return Err(-3); }
    for slot in &guard.processes {
        let p = slot.as_ptr() as *mut Process;
        unsafe { if (*p).pid == group && !(*p).is_thread && (*p).state != ProcessState::Dead {
            if (*p).exec_transaction != 0 {
                #[cfg(portix_tlb_fault_test)]
                EXEC_TEST_REJECTED.store(true, core::sync::atomic::Ordering::SeqCst);
                return Err(-11);
            }
            let token = EXEC_TOKEN.fetch_add(1, core::sync::atomic::Ordering::SeqCst);
            assert!(token != 0, "exec transaction token exhausted");
            (*p).exec_transaction = token;
            return Ok(ExecTransaction { token });
        } }
    }
    Err(-3)
}

#[cfg(portix_tlb_fault_test)]
pub(super) static EXEC_TEST_REJECTED: core::sync::atomic::AtomicBool = core::sync::atomic::AtomicBool::new(false);
#[cfg(portix_tlb_fault_test)]
pub fn exec_test_hold_ownership() -> i64 {
    let _owner = match start_exec() { Ok(g) => g, Err(e) => return e };
    EXEC_TEST_REJECTED.store(false, core::sync::atomic::Ordering::SeqCst);
    if wait_without_bkl(200, || EXEC_TEST_REJECTED.load(core::sync::atomic::Ordering::SeqCst)) { 0 } else { -11 }
}
#[cfg(portix_tlb_fault_test)]
pub fn exec_test_ownership_busy() -> bool {
    let cur = unsafe { current_raw() };
    let l = leader_raw(cur);
    if l.is_null() { return false; }
    let _guard = PROCESS_TABLE.lock();
    unsafe { (*l).exec_transaction != 0 }
}

#[cfg(portix_tlb_fault_test)]
static EXEC_TEST_NO_ACK: core::sync::atomic::AtomicBool = core::sync::atomic::AtomicBool::new(false);
#[cfg(portix_tlb_fault_test)]
pub fn exec_test_no_ack() { EXEC_TEST_NO_ACK.store(true, core::sync::atomic::Ordering::SeqCst); }

pub fn exec_retire_allowed() -> bool {
    #[cfg(portix_tlb_fault_test)]
    if EXEC_TEST_NO_ACK.load(core::sync::atomic::Ordering::SeqCst) { return false; }
    true
}

// PROCESS_TABLE excludes scheduler selection while observing/parking an
// inactive leader. An active one acknowledges in the exit trampoline.
fn exec_leader_acked(tgid: u64, token: u64) -> bool {
    let guard = PROCESS_TABLE.lock();
    for slot in &guard.processes {
        let p = slot.as_ptr() as *mut Process;
        unsafe {
            if (*p).pid != tgid { continue; }
            if (*p).exec_transaction != token { return false; }
            if !(*p).exec_parked && (*p).exec_retiring
                && (*p).en_cpu == types::NO_CPU
                && !crate::arch::percpu::pid_on_other_cpu(tgid)
                && exec_retire_allowed() {
                (*p).exec_parked = true;
                (*p).interruptible_wait = crate::process::WAIT_NONE; // [T-190] espera interna: ninguna señal la toca
                (*p).state = ProcessState::Blocked;
                (*p).sleep_until = 0;
            }
            return (*p).exec_parked && !crate::arch::percpu::pid_on_other_cpu(tgid);
        }
    }
    false
}

fn exec_request_leader_retire(tgid: u64, token: u64) -> Result<(), i64> {
    // Caller holds BKL. No SIGKILL, exit status, fds or user context changed.
    {
        let guard = PROCESS_TABLE.lock();
        let mut found = false;
        for slot in &guard.processes {
            let l = slot.as_ptr() as *mut Process;
            unsafe { if (*l).pid == tgid {
                if (*l).exec_transaction != token { return Err(-11); }
                (*l).exec_retiring = true;
                found = true;
                break;
            } }
        }
        if !found { return Err(-3); }
    }
    if let Some(cpu) = running_cpu(tgid) {
        let apic = crate::arch::smp::apic_id_of(cpu);
        if apic != u32::MAX { let _ = crate::arch::smp::send_ipi(apic as u8, crate::arch::smp::IPI_VECTOR_RESCHEDULE); }
    }
    let observed = wait_without_bkl(200, || exec_leader_acked(tgid, token));
    // Do not rely on the wait helper's cached success: verify token and ack
    // again after reacquiring BKL, before the identity is adopted.
    let ok = observed && exec_leader_acked(tgid, token);
    // BKL has been reacquired: deliver_pending rechecks the request under BKL
    // before entering the irreversible trampoline. A cancelled request cannot
    // produce a late acknowledgement/park after returning EAGAIN.
    if !ok {
        let guard = PROCESS_TABLE.lock();
        for slot in &guard.processes {
            let l = slot.as_ptr() as *mut Process;
            unsafe { if (*l).pid == tgid {
                assert!((*l).exec_transaction == token, "exec cancellation by non-owner");
                assert!(!(*l).exec_parked, "exec cancellation after acknowledgement");
                (*l).exec_retiring = false;
                break;
            } }
        }
    }
    #[cfg(portix_tlb_fault_test)]
    EXEC_TEST_NO_ACK.store(false, core::sync::atomic::Ordering::SeqCst);
    if ok { Ok(()) } else {
        serial::write_str("[EXEC] leader retirement cancelled before acknowledgement\n");
        Err(-11)
    }
}

/// Retire siblings before exec. A secondary caller requests cancellable,
/// cooperative leader retirement only after all fallible sibling waits.
/// Before acknowledgement timeout returns EAGAIN without parking the leader;
/// after acknowledgement identity transfer completes without another errno.
/// Returns whether the caller adopted the leader identity.
pub fn execve_from_thread(token: u64) -> Result<bool, i64> {
    let cur = unsafe { current_raw() };
    if cur.is_null() { return Err(-3); }
    if unsafe { !(*cur).is_thread } {
        // El líder también debe retirar a sus hermanos antes de publicar el
        // nuevo mm. Los Ready se desmontan bajo BKL; los Running reciben
        // SIGKILL y se espera su salida, no sólo una instantánea de CR3.
        let (pid, cr3) = unsafe { ((*cur).pid, (*cur).cr3) };
        let mut tids = [0u64; 64];
        let n = group_tids(pid, pid, &mut tids);
        for &t in tids.iter().take(n) { terminate_group_thread(t, 0); }
        if !wait_without_bkl(200, || group_threads(pid, pid) == 0
            && !crate::arch::percpu::cr3_on_other_cpu(cr3)) {
            return Err(-11);
        }
        return Ok(false);
    }
    let (tid, tgid) = unsafe { ((*cur).pid, (*cur).tgid) };
    // 1. Los demás hilos secundarios.
    let mut tids = [0u64; 64];
    let n = group_tids(tgid, tid, &mut tids);
    for &t in tids.iter().take(n) {
        if let Some(h) = process_by_pid(t) { h.exit_alone = true; }
        terminate_group_thread(t, 0);
    }
    let alone = wait_without_bkl(200, || group_threads(tgid, tid) == 0);
    if !alone {
        serial::write_str("[T-017] execve desde hilo: quedan hilos vivos tras 2 s (EAGAIN)\n");
        return Err(-11);
    }
    // No fallible sibling waits remain after this cancellable request. Once
    // acknowledged, complete identity transfer; any lingering old CR3 from
    // exited siblings is handled by sys_execve's post-switch retention barrier.
    exec_request_leader_retire(tgid, token)?;
    // 2. Intercambio de identidad con el líder.
    crate::syscall::futex::withdraw(tgid); // el líder dormía en un futex bajo su pid
    let l = leader_raw(cur);
    let identity_table = PROCESS_TABLE.lock();
    // SAFETY: `l` (el líder) y `cur` son ranuras estáticas de la tabla de
    // procesos; se tocan con su cerrojo tomado (`identity_table`), solo si no
    // son nulas ni la misma, y la transacción de exec impide que el líder cambie.
    unsafe {
        if l != cur && !l.is_null() {
            assert!((*l).pid == tgid && (*l).exec_transaction == token, "exec identity owner changed");
            let lp = &mut *l;
            let cp = &mut *cur;
            cp.exec_transaction = lp.exec_transaction;
            lp.exec_transaction = 0;
            cp.ppid = lp.ppid; lp.ppid = 0;
            cp.pgid = lp.pgid; cp.sid = lp.sid; cp.ctty = lp.ctty;
            cp.uid = lp.uid; cp.gid = lp.gid; cp.euid = lp.euid; cp.egid = lp.egid;
            cp.suid = lp.suid; cp.sgid = lp.sgid; cp.umask = lp.umask;
            cp.fsuid_override = lp.fsuid_override; cp.fsgid_override = lp.fsgid_override;
            cp.groups = lp.groups; cp.ngroups = lp.ngroups;
            cp.cwd = lp.cwd; cp.cwd_len = lp.cwd_len;
            cp.root = lp.root; cp.root_len = lp.root_len;
            cp.rlimit_nofile = lp.rlimit_nofile; cp.rlimit_nofile_max = lp.rlimit_nofile_max;
            cp.rlim = lp.rlim; cp.rlim_set = lp.rlim_set;
            cp.niceness = lp.niceness;
            cp.fds = lp.fds;
            const NONE: Option<FdEntry> = None;
            lp.fds = [NONE; MAX_FDS];
            cp.user_stack_phys = lp.user_stack_phys; lp.user_stack_phys = 0;
            cp.program_break = lp.program_break; cp.program_break_end = lp.program_break_end;
            cp.mmap_base = lp.mmap_base; cp.image_end = lp.image_end;
            cp.ring3_ret_addr = lp.ring3_ret_addr; cp.ring3_ret_rsp = lp.ring3_ret_rsp;
            lp.ring3_ret_addr = 0; lp.ring3_ret_rsp = 0;
            cp.utime += lp.utime; cp.stime += lp.stime; cp.cutime = lp.cutime; cp.cstime = lp.cstime;
            // [2.2.0] La CPU del líder viejo ya pasó al nuevo: a cero, o al salir
            // como hilo se sumaría otra vez a `threads_utime` del grupo.
            lp.utime = 0; lp.stime = 0;
            cp.threads_utime += lp.threads_utime; cp.threads_stime += lp.threads_stime;
            lp.threads_utime = 0; lp.threads_stime = 0;
            cp.maxrss_pag = cp.maxrss_pag.max(lp.maxrss_pag); cp.cmaxrss_pag = lp.cmaxrss_pag;
            let leader_ev = lp.ev.plus(&lp.threads_ev);
            cp.ev.add(&leader_ev); cp.cev = lp.cev;
            lp.ev = Default::default(); lp.threads_ev = Default::default();
            cp.alarm_ticks = lp.alarm_ticks;
            cp.itimer_real_interval = lp.itimer_real_interval;
            cp.itimer_virt = lp.itimer_virt;
            cp.itimer_prof = lp.itimer_prof;
            // execve borra los temporizadores POSIX; el líder viejo sigue vivo como
            // hilo estacionado con otro tid y no debe disparar contra la imagen nueva.
            timers::clear_all(lp);
            cp.ptrace_traced = lp.ptrace_traced; cp.ptrace_tracer = lp.ptrace_tracer;
            cp.ptracer_authorized = lp.ptracer_authorized;
            cp.child_subreaper = lp.child_subreaper;
            cp.registered_ports = lp.registered_ports; cp.registered_port_count = lp.registered_port_count;
            // [T-139] La concesión es del proceso, no de su imagen: sobrevive al
            // execve (el hijo de init se concede la pantalla antes del execve).
            cp.dev_grants = lp.dev_grants; cp.dev_grant_n = lp.dev_grant_n;
            // El líder antiguo pasa a ser un hilo cualquiera con el tid viejo.
            lp.exec_retiring = false;
            // Keep the old slot ineligible until process_exit removes its PID;
            // an alarm/signal wake must not revive its abandoned user frame.
            lp.exec_parked = true;
            lp.pid = tid; lp.is_thread = true; lp.tgid = tgid; lp.leader_exited = false;
            lp.clear_child_tid = 0; lp.sig_pending = 0;
            if lp.state == ProcessState::Running { lp.state = ProcessState::Ready; }
        }
        (*cur).pid = tgid;
        (*cur).tgid = tgid;
        (*cur).is_thread = false;
        (*cur).exec_retiring = false;
        (*cur).exec_parked = false;
        (*cur).leader_exited = false;
        (*cur).clear_child_tid = 0;
        crate::arch::percpu::rename_current_pid(tgid);
    }
    drop(identity_table);
    crate::syscall::futex::withdraw(tid);
    // 3. La ranura del líder antiguo (ahora hilo `tid`) se termina.
    if l != cur && !l.is_null() {
        terminate_group_thread(tid, 0);
        let _ = wait_without_bkl(200, || group_threads(tgid, 0) == 0);
    }
    serial::write_str("[T-017] execve desde el hilo tid=");
    serial::write_usize(tid as usize);
    serial::write_str(": pasa a ser el lider pid=");
    serial::write_usize(tgid as usize);
    serial::write_str(" (");
    serial::write_usize(n);
    serial::write_str(" hilos terminados)\n");
    Ok(true)
}
