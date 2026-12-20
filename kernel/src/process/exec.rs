//! exec desde un hilo y la transacción que lo protege.
//!
//! Separado de `process/mod.rs` en T-261, sin cambiar lo que hace.

use super::*;

static EXEC_TOKEN: core::sync::atomic::AtomicU64 = core::sync::atomic::AtomicU64::new(1);

// This guard stores a unique value, never a pointer to a reusable Process slot.
pub struct ExecTransaccion { token: u64 }
impl ExecTransaccion { pub fn token(&self) -> u64 { self.token } }
impl Drop for ExecTransaccion {
    fn drop(&mut self) {
        let guard = PROCESS_TABLE.lock();
        for slot in &guard.processes {
            let p = slot.as_ptr() as *mut Process;
            unsafe { if (*p).exec_transaccion == self.token { (*p).exec_transaccion = 0; } }
        }
    }
}

pub fn iniciar_exec() -> Result<ExecTransaccion, i64> {
    let guard = PROCESS_TABLE.lock();
    let pid = crate::arch::percpu::pid_actual();
    let mut grupo = 0;
    for slot in &guard.processes {
        let p = unsafe { &*slot.as_ptr() };
        if p.pid == pid && p.state != ProcessState::Dead {
            grupo = if p.es_hilo { p.tgid } else { p.pid }; break;
        }
    }
    if grupo == 0 { return Err(-3); }
    for slot in &guard.processes {
        let p = slot.as_ptr() as *mut Process;
        unsafe { if (*p).pid == grupo && !(*p).es_hilo && (*p).state != ProcessState::Dead {
            if (*p).exec_transaccion != 0 {
                #[cfg(portix_tlb_fault_test)]
                EXEC_TEST_RECHAZADO.store(true, core::sync::atomic::Ordering::SeqCst);
                return Err(-11);
            }
            let token = EXEC_TOKEN.fetch_add(1, core::sync::atomic::Ordering::SeqCst);
            assert!(token != 0, "exec transaction token exhausted");
            (*p).exec_transaccion = token;
            return Ok(ExecTransaccion { token });
        } }
    }
    Err(-3)
}

#[cfg(portix_tlb_fault_test)]
static EXEC_TEST_RECHAZADO: core::sync::atomic::AtomicBool = core::sync::atomic::AtomicBool::new(false);
#[cfg(portix_tlb_fault_test)]
pub fn exec_test_retener_propiedad() -> i64 {
    let _owner = match iniciar_exec() { Ok(g) => g, Err(e) => return e };
    EXEC_TEST_RECHAZADO.store(false, core::sync::atomic::Ordering::SeqCst);
    if esperar_sin_cgn(200, || EXEC_TEST_RECHAZADO.load(core::sync::atomic::Ordering::SeqCst)) { 0 } else { -11 }
}
#[cfg(portix_tlb_fault_test)]
pub fn exec_test_propiedad_ocupada() -> bool {
    let cur = unsafe { current_raw() };
    let l = lider_raw(cur);
    if l.is_null() { return false; }
    let _guard = PROCESS_TABLE.lock();
    unsafe { (*l).exec_transaccion != 0 }
}

#[cfg(portix_tlb_fault_test)]
static EXEC_TEST_SIN_ACUSE: core::sync::atomic::AtomicBool = core::sync::atomic::AtomicBool::new(false);
#[cfg(portix_tlb_fault_test)]
pub fn exec_test_sin_acuse() { EXEC_TEST_SIN_ACUSE.store(true, core::sync::atomic::Ordering::SeqCst); }

pub fn exec_retiro_permitido() -> bool {
    #[cfg(portix_tlb_fault_test)]
    if EXEC_TEST_SIN_ACUSE.load(core::sync::atomic::Ordering::SeqCst) { return false; }
    true
}

// PROCESS_TABLE excludes scheduler selection while observing/parking an
// inactive leader. An active one acknowledges in the exit trampoline.
fn exec_lider_acusado(tgid: u64, token: u64) -> bool {
    let guard = PROCESS_TABLE.lock();
    for slot in &guard.processes {
        let p = slot.as_ptr() as *mut Process;
        unsafe {
            if (*p).pid != tgid { continue; }
            if (*p).exec_transaccion != token { return false; }
            if !(*p).exec_estacionado && (*p).exec_retirando
                && (*p).en_cpu == types::SIN_CPU
                && !crate::arch::percpu::pid_en_otra_cpu(tgid)
                && exec_retiro_permitido() {
                (*p).exec_estacionado = true;
                (*p).espera_interrumpible = crate::process::ESPERA_NO; // [T-190] espera interna: ninguna señal la toca
                (*p).state = ProcessState::Blocked;
                (*p).sleep_until = 0;
            }
            return (*p).exec_estacionado && !crate::arch::percpu::pid_en_otra_cpu(tgid);
        }
    }
    false
}

fn exec_solicitar_retiro_lider(tgid: u64, token: u64) -> Result<(), i64> {
    // Caller holds BKL. No SIGKILL, exit status, fds or user context changed.
    {
        let guard = PROCESS_TABLE.lock();
        let mut found = false;
        for slot in &guard.processes {
            let l = slot.as_ptr() as *mut Process;
            unsafe { if (*l).pid == tgid {
                if (*l).exec_transaccion != token { return Err(-11); }
                (*l).exec_retirando = true;
                found = true;
                break;
            } }
        }
        if !found { return Err(-3); }
    }
    if let Some(cpu) = cpu_que_ejecuta(tgid) {
        let apic = crate::arch::smp::apic_id_de(cpu);
        if apic != u32::MAX { let _ = crate::arch::smp::send_ipi(apic as u8, crate::arch::smp::IPI_VECTOR_RESCHEDULE); }
    }
    let observado = esperar_sin_cgn(200, || exec_lider_acusado(tgid, token));
    // Do not rely on the wait helper's cached success: verify token and ack
    // again after reacquiring BKL, before the identity is adopted.
    let ok = observado && exec_lider_acusado(tgid, token);
    // BKL has been reacquired: deliver_pending rechecks the request under BKL
    // before entering the irreversible trampoline. A cancelled request cannot
    // produce a late acknowledgement/park after returning EAGAIN.
    if !ok {
        let guard = PROCESS_TABLE.lock();
        for slot in &guard.processes {
            let l = slot.as_ptr() as *mut Process;
            unsafe { if (*l).pid == tgid {
                assert!((*l).exec_transaccion == token, "exec cancellation by non-owner");
                assert!(!(*l).exec_estacionado, "exec cancellation after acknowledgement");
                (*l).exec_retirando = false;
                break;
            } }
        }
    }
    #[cfg(portix_tlb_fault_test)]
    EXEC_TEST_SIN_ACUSE.store(false, core::sync::atomic::Ordering::SeqCst);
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
pub fn execve_desde_hilo(token: u64) -> Result<bool, i64> {
    let cur = unsafe { current_raw() };
    if cur.is_null() { return Err(-3); }
    if unsafe { !(*cur).es_hilo } {
        // El líder también debe retirar a sus hermanos antes de publicar el
        // nuevo mm. Los Ready se desmontan bajo BKL; los Running reciben
        // SIGKILL y se espera su salida, no sólo una instantánea de CR3.
        let (pid, cr3) = unsafe { ((*cur).pid, (*cur).cr3) };
        let mut tids = [0u64; 64];
        let n = tids_del_grupo(pid, pid, &mut tids);
        for &t in tids.iter().take(n) { terminar_hilo_del_grupo(t, 0); }
        if !esperar_sin_cgn(200, || hilos_del_grupo(pid, pid) == 0
            && !crate::arch::percpu::cr3_en_otra_cpu(cr3)) {
            return Err(-11);
        }
        return Ok(false);
    }
    let (tid, tgid) = unsafe { ((*cur).pid, (*cur).tgid) };
    // 1. Los demás hilos secundarios.
    let mut tids = [0u64; 64];
    let n = tids_del_grupo(tgid, tid, &mut tids);
    for &t in tids.iter().take(n) {
        if let Some(h) = process_by_pid(t) { h.salir_solo = true; }
        terminar_hilo_del_grupo(t, 0);
    }
    let solos = esperar_sin_cgn(200, || hilos_del_grupo(tgid, tid) == 0);
    if !solos {
        serial::write_str("[T-017] execve desde hilo: quedan hilos vivos tras 2 s (EAGAIN)\n");
        return Err(-11);
    }
    // No fallible sibling waits remain after this cancellable request. Once
    // acknowledged, complete identity transfer; any lingering old CR3 from
    // exited siblings is handled by sys_execve's post-switch retention barrier.
    exec_solicitar_retiro_lider(tgid, token)?;
    // 2. Intercambio de identidad con el líder.
    crate::syscall::futex::retirar(tgid); // el líder dormía en un futex bajo su pid
    let l = lider_raw(cur);
    let tabla_identidad = PROCESS_TABLE.lock();
    // SAFETY: `l` (el líder) y `cur` son ranuras estáticas de la tabla de
    // procesos; se tocan con su cerrojo tomado (`tabla_identidad`), solo si no
    // son nulas ni la misma, y la transacción de exec impide que el líder cambie.
    unsafe {
        if l != cur && !l.is_null() {
            assert!((*l).pid == tgid && (*l).exec_transaccion == token, "exec identity owner changed");
            let lp = &mut *l;
            let cp = &mut *cur;
            cp.exec_transaccion = lp.exec_transaccion;
            lp.exec_transaccion = 0;
            cp.ppid = lp.ppid; lp.ppid = 0;
            cp.pgid = lp.pgid; cp.sid = lp.sid; cp.ctty = lp.ctty;
            cp.uid = lp.uid; cp.gid = lp.gid; cp.euid = lp.euid; cp.egid = lp.egid;
            cp.suid = lp.suid; cp.sgid = lp.sgid; cp.umask = lp.umask;
            cp.fsuid_desvio = lp.fsuid_desvio; cp.fsgid_desvio = lp.fsgid_desvio;
            cp.groups = lp.groups; cp.ngroups = lp.ngroups;
            cp.cwd = lp.cwd; cp.cwd_len = lp.cwd_len;
            cp.raiz = lp.raiz; cp.raiz_len = lp.raiz_len;
            cp.rlimit_nofile = lp.rlimit_nofile; cp.rlimit_nofile_max = lp.rlimit_nofile_max;
            cp.rlim = lp.rlim; cp.rlim_fijados = lp.rlim_fijados;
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
            // como hilo se sumaría otra vez a `hilos_utime` del grupo.
            lp.utime = 0; lp.stime = 0;
            cp.hilos_utime += lp.hilos_utime; cp.hilos_stime += lp.hilos_stime;
            lp.hilos_utime = 0; lp.hilos_stime = 0;
            cp.maxrss_pag = cp.maxrss_pag.max(lp.maxrss_pag); cp.cmaxrss_pag = lp.cmaxrss_pag;
            let ev_lider = lp.ev.mas(&lp.hilos_ev);
            cp.ev.sumar(&ev_lider); cp.cev = lp.cev;
            lp.ev = Default::default(); lp.hilos_ev = Default::default();
            cp.alarm_ticks = lp.alarm_ticks;
            cp.itimer_real_intervalo = lp.itimer_real_intervalo;
            cp.itimer_virt = lp.itimer_virt;
            cp.itimer_prof = lp.itimer_prof;
            // execve borra los temporizadores POSIX; el líder viejo sigue vivo como
            // hilo estacionado con otro tid y no debe disparar contra la imagen nueva.
            temporizadores::borrar_todos(lp);
            cp.ptrace_traced = lp.ptrace_traced; cp.ptrace_tracer = lp.ptrace_tracer;
            cp.ptracer_autorizado = lp.ptracer_autorizado;
            cp.child_subreaper = lp.child_subreaper;
            cp.registered_ports = lp.registered_ports; cp.registered_port_count = lp.registered_port_count;
            // El líder antiguo pasa a ser un hilo cualquiera con el tid viejo.
            lp.exec_retirando = false;
            // Keep the old slot ineligible until process_exit removes its PID;
            // an alarm/signal wake must not revive its abandoned user frame.
            lp.exec_estacionado = true;
            lp.pid = tid; lp.es_hilo = true; lp.tgid = tgid; lp.lider_salio = false;
            lp.clear_child_tid = 0; lp.sig_pending = 0;
            if lp.state == ProcessState::Running { lp.state = ProcessState::Ready; }
        }
        (*cur).pid = tgid;
        (*cur).tgid = tgid;
        (*cur).es_hilo = false;
        (*cur).exec_retirando = false;
        (*cur).exec_estacionado = false;
        (*cur).lider_salio = false;
        (*cur).clear_child_tid = 0;
        crate::arch::percpu::renombrar_pid_actual(tgid);
    }
    drop(tabla_identidad);
    crate::syscall::futex::retirar(tid);
    // 3. La ranura del líder antiguo (ahora hilo `tid`) se termina.
    if l != cur && !l.is_null() {
        terminar_hilo_del_grupo(tid, 0);
        let _ = esperar_sin_cgn(200, || hilos_del_grupo(tgid, 0) == 0);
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
