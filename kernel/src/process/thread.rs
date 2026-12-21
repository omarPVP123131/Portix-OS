//! Grupos de hilos: líder, uso de memoria, clone de hilos y señal a todo el grupo.
//!
//! Separado de `process/mod.rs` en T-261, sin cambiar lo que hace.

use super::*;

/// [T-005] Ranura del líder del grupo de hilos de `p` (el propio `p` si no
/// es un hilo o si el líder ya no existe).
pub fn leader_raw(p: *mut Process) -> *mut Process {
    unsafe {
        if p.is_null() || !(*p).is_thread { return p; }
        let tgid = (*p).tgid;
        let Some(guard) = PROCESS_TABLE.try_lock() else {
            // Sin el cerrojo (reentrada desde una IRQ) se recorre igual: la
            // tabla es estática y sólo se lee `pid`/`state`.
            return find_leader_unlocked(p, tgid);
        };
        for q in &guard.processes {
            let qp = q.as_ptr() as *mut Process;
            if (*qp).pid == tgid && (*qp).state != ProcessState::Dead && !(*qp).is_thread {
                return qp;
            }
        }
        p
    }
}

unsafe fn find_leader_unlocked(p: *mut Process, tgid: u64) -> *mut Process {
    let table = &*PROCESS_TABLE.as_mut_ptr();
    for q in &table.processes {
        let qp = q.as_ptr() as *mut Process;
        if (*qp).pid == tgid && (*qp).state != ProcessState::Dead && !(*qp).is_thread {
            return qp;
        }
    }
    p
}

/// [T-005] Proceso que posee el espacio de direcciones del hilo en curso
/// (brk, mmap, imagen): el líder si el actual es un hilo.
pub fn process_memory() -> Option<&'static mut Process> {
    let cur = unsafe { current_raw() };
    if cur.is_null() { return None; }
    Some(unsafe { &mut *leader_raw(cur) })
}

/// [T-005] Tabla de descriptores efectiva: los hilos comparten la del líder
/// (`CLONE_FILES`), así un `open` en un hilo es visible en todos y un `close`
/// cierra para todos, como en Linux.
pub fn fd_table(proc: &Process) -> &'static mut [Option<FdEntry>; MAX_FDS] {
    let p = proc as *const Process as *mut Process;
    unsafe { &mut (*leader_raw(p)).fds }
}

/// [T-005] `true` si `pid` es el líder de un grupo con otros hilos vivos.
pub fn has_live_threads(tgid: u64) -> bool {
    group_threads(tgid, 0) > 0
}

/// [T-005] Número de hilos secundarios vivos del grupo `tgid`, sin contar
/// `excepto`.
/// [2.2.0] Páginas de usuario residentes (presentes de verdad) en el espacio
/// `cr3`. Sólo con el BKL: munmap/execve/exit liberan tablas bajo él, y sin él
/// el recorrido podría leer una tabla ya devuelta. Sin BKL devuelve 0 (no se
/// inventa un valor). Se llama sin la tabla de procesos tomada.
pub fn resident_pages(cr3: u64) -> u64 {
    if cr3 == 0 || !crate::arch::bkl::is_owner() { return 0; }
    paging::count_present_user_pages(cr3)
}

/// [2.2.0] Contabilidad de un grupo de hilos (ticks de 10 ms y páginas).
#[derive(Clone, Copy, Default)]
pub struct GroupUsage {
    /// Líder + hilos vivos + hilos ya terminados.
    pub utime: u64,
    pub stime: u64,
    /// Hijos recogidos (con sus grupos y sus propios hijos).
    pub cutime: u64,
    pub cstime: u64,
    pub maxrss_pag: u64,
    pub cmaxrss_pag: u64,
    pub cr3: u64,
    /// Cambios de contexto y fallos del grupo (como `utime`) y de los hijos.
    pub ev: Events,
    pub cev: Events,
}

/// [2.2.0] Uso del grupo `tgid`; `None` si su líder no existe.
pub fn group_usage(tgid: u64) -> Option<GroupUsage> {
    let guard = PROCESS_TABLE.lock();
    let mut r = GroupUsage::default();
    let mut found = false;
    for q in &guard.processes {
        let qp = q.as_ptr() as *const Process;
        unsafe {
            if (*qp).pid == 0 || (*qp).state == ProcessState::Dead { continue; }
            if (*qp).pid == tgid && !(*qp).is_thread {
                found = true;
                r.utime += (*qp).utime + (*qp).threads_utime;
                r.stime += (*qp).stime + (*qp).threads_stime;
                r.cutime = (*qp).cutime;
                r.cstime = (*qp).cstime;
                r.maxrss_pag = (*qp).maxrss_pag;
                r.cmaxrss_pag = (*qp).cmaxrss_pag;
                r.cr3 = (*qp).cr3;
                r.ev.add(&(*qp).ev);
                r.ev.add(&(*qp).threads_ev);
                r.cev = (*qp).cev;
            } else if (*qp).is_thread && (*qp).tgid == tgid {
                r.utime += (*qp).utime;
                r.stime += (*qp).stime;
                r.ev.add(&(*qp).ev);
            }
        }
    }
    if found { Some(r) } else { None }
}

/// [2.2.0] Grupo de hilos (tgid) de la tarea actual.
pub fn tgid_actual() -> u64 {
    let guard = PROCESS_TABLE.lock();
    guard.current_process_ref().map(|p| if p.is_thread { p.tgid } else { p.pid }).unwrap_or(0)
}

/// [2.2.0] Sube la marca de agua de RSS del líder `tgid` con `paginas` (un
/// muestreo recién hecho) y devuelve la marca resultante.
pub fn record_rss(tgid: u64, pages: u64) -> u64 {
    with_process_mut(tgid, |p| {
        if pages > p.maxrss_pag { p.maxrss_pag = pages; }
        p.maxrss_pag
    }).unwrap_or(pages)
}

/// [2.2.0] Muestreo del RSS del grupo actual sobre el espacio `cr3` antes de
/// que baje (munmap grande, execve): la marca de agua no pierde el pico.
pub fn muestrear_rss_actual(cr3: u64) {
    let tg = tgid_actual();
    if tg == 0 { return; }
    let n = resident_pages(cr3);
    let _ = record_rss(tg, n);
}

pub fn group_threads(tgid: u64, except: u64) -> usize {
    // [E3d] cerrojo real: con `try_lock`, la contención de otra CPU devolvía "0 hilos"
    // y el líder cerraba el proceso con hilos vivos (T-005 pthread_exit en main).
    let guard = PROCESS_TABLE.lock();
    let mut n = 0;
    for q in &guard.processes {
        let qp = q.as_ptr() as *const Process;
        unsafe {
            if (*qp).is_thread && (*qp).tgid == tgid && (*qp).pid != except
                && (*qp).pid != 0 && (*qp).state != ProcessState::Dead { n += 1; }
        }
    }
    n
}

/// [T-005] PIDs (tids) de los hilos secundarios vivos del grupo, hasta 64.
pub fn group_tids(tgid: u64, except: u64, out: &mut [u64; 64]) -> usize {
    // [E3d] cerrojo real: con `try_lock`, la contención de otra CPU devolvía "0 hilos"
    // y el líder cerraba el proceso con hilos vivos (T-005 pthread_exit en main).
    let guard = PROCESS_TABLE.lock();
    let mut n = 0;
    for q in &guard.processes {
        let qp = q.as_ptr() as *const Process;
        unsafe {
            if (*qp).is_thread && (*qp).tgid == tgid && (*qp).pid != except
                && (*qp).pid != 0 && (*qp).state != ProcessState::Dead {
                if n < 64 { out[n] = (*qp).pid; n += 1; }
            }
        }
    }
    n
}

/// [T-005] Crea un hilo del proceso actual: misma CR3 (sin copiar nada),
/// misma tabla de descriptores, pila de usuario `child_stack` provista por
/// la libc, TLS propio (`FS_BASE = tls`), kernel stack propio. Devuelve el
/// tid. El hilo arranca en la instrucción siguiente al `syscall` con RAX=0.
pub fn process_clone_thread(parent_rsp: u64, child_stack: usize, tls: u64,
                            set_child_tid: usize, clear_child_tid: usize) -> Option<u64> {
    // BKL spans this check through publication: an exec claim cannot enter
    // between checking the group token and making the new thread Ready.
    assert!(crate::arch::bkl::is_owner(), "clone thread requires BKL");
    let parent_ptr = unsafe { current_raw() };
    if parent_ptr.is_null() || child_stack == 0 { return None; }
    let parent = unsafe { &*parent_ptr };
    let leader = unsafe { &*leader_raw(parent_ptr) };

    {
        let _exec_table = PROCESS_TABLE.lock();
        if leader.exec_transaction != 0 {
            #[cfg(portix_tlb_fault_test)]
            EXEC_TEST_REJECTED.store(true, core::sync::atomic::Ordering::SeqCst);
            return None; // sys_clone/clone3 translate this to EAGAIN
        }
    }
    // [2.2.0] Desde aquí el espacio puede tener dos hilos: sus fallos de página
    // dejan el camino sin el cerrojo grande (ver `shared_cr3`).
    unsafe { (*leader_raw(parent_ptr)).shared_cr3 = parent.cr3; }

    let (slot, tid) = alloc_slot_and_pid()?;

    // [T-251] Pila de núcleo con página de guarda (process/kernel_stack.rs).
    let kernel_stack = kernel_stack::allocate()?;
    let ks_base = kernel_stack.base;
    let ks_top = kernel_stack.top;

    let child_kernel_rsp = unsafe {
        let frame_size = if parent.kernel_stack_top > (parent_rsp as usize)
            && parent.kernel_stack_top - (parent_rsp as usize) <= KERNEL_STACK_SIZE
            && parent.kernel_stack_top - (parent_rsp as usize) >= 416
        {
            parent.kernel_stack_top - (parent_rsp as usize)
        } else {
            416
        };
        let child_rsp_ptr = (ks_top - frame_size) as *mut u8;
        core::ptr::copy_nonoverlapping(parent_rsp as *const u8, child_rsp_ptr, frame_size);
        *((child_rsp_ptr as usize + 256) as *mut u64) = 0;                 // RAX = 0 en el hijo
        *((child_rsp_ptr as usize + 400) as *mut u64) = child_stack as u64; // RSP = pila del hilo
        child_rsp_ptr as u64
    };

    // También para hilos compartidos: el nuevo hilo no debe ejecutar ni salir
    // antes de que CHILD_SETTID/CLEARTID se hayan establecido.
    if set_child_tid != 0 {
        let _ = paging::write_remote_user(parent.cr3, set_child_tid, &(tid as i32).to_le_bytes());
    }
    let mut guard = PROCESS_TABLE.lock();
    let child = unsafe { &mut *guard.processes[slot].as_mut_ptr() };

    child.pid = tid;
    unsafe { crate::arch::fpu::inherit(child); }
    child.ppid = 0;                 // no es hijo de nadie: no se espera con waitpid ni manda SIGCHLD
    child.tgid = leader.pid;
    child.is_thread = true;
    child.clear_child_tid = clear_child_tid as u64;
    child.leader_exited = false;
    child.en_cpu = crate::process::types::NO_CPU;
    child.state = ProcessState::Ready;
    child.name = parent.name;
    child.name_len = parent.name_len;
    child.exe_path = parent.exe_path;
    child.exe_len = parent.exe_len;
    child.cr3 = parent.cr3;         // MISMO espacio de direcciones
    child.kernel_stack_base = ks_base;
    child.kernel_stack_top = ks_top;
    child.kernel_rsp = child_kernel_rsp;
    child.user_stack_phys = 0;      // la pila la puso la libc con mmap: no es del núcleo
    child.user_rsp = child_stack as u64;
    child.user_rip = parent.user_rip;
    child.exit_code = 0;
    child.term_signal = 0;
    child.ticks_used = 0;
    child.sleep_until = 0;
    child.ring3_ret_rsp = 0;
    child.ring3_ret_addr = 0;
    const NONE: Option<FdEntry> = None;
    child.fds = [NONE; MAX_FDS];    // nunca se usa: `fd_table` redirige al líder
    child.program_break = leader.program_break;
    child.program_break_end = leader.program_break_end;
    child.mmap_base = leader.mmap_base;
    child.image_end = leader.image_end;
    crate::system::devsuite::reset_process(child.pid);
    child.cwd = leader.cwd;
    child.cwd_len = leader.cwd_len;
    child.root = leader.root;
    child.root_len = leader.root_len;
    child.uid = parent.uid;
    child.gid = parent.gid;
    child.euid = parent.euid;
    child.egid = parent.egid;
    child.pgid = parent.pgid;
    child.sid = parent.sid;
    child.ctty = parent.ctty;
    child.umask = parent.umask;
    child.abi = parent.abi; // [T-058] la personalidad se hereda; el aviso, no
    child.abi_warned = false;
    child.abi_crossings = 0;
    child.sig_actions = parent.sig_actions;   // CLONE_SIGHAND: misma disposición
    child.sig_flags = parent.sig_flags;
    child.sig_masks = parent.sig_masks;
    child.sig_restorers = parent.sig_restorers;
    child.sig_src = parent.sig_src;
    child.sig_rt_n = 0;
    child.sig_blocked = parent.sig_blocked;
    child.sig_suspend_active = false;
    child.interruptible_wait = crate::process::WAIT_NONE;
    child.sig_suspend_prev = 0;
    child.sig_pending = 0;
    child.niceness = parent.niceness;
    child.rlimit_nofile = parent.rlimit_nofile;
    child.rlimit_nofile_max = parent.rlimit_nofile_max;
    child.rlim = parent.rlim; // [T-172] se heredan, como en Linux
    child.rlim_set = parent.rlim_set;
    child.utime = 0;
    child.stime = 0;
    child.cutime = 0;
    child.cstime = 0;
    child.threads_utime = 0;
    child.threads_stime = 0;
    child.maxrss_pag = 0;
    child.cmaxrss_pag = 0;
    child.rss_at_death = 0;
    child.freed_on_exit = 0;
    child.ev = Default::default();
    child.threads_ev = Default::default();
    child.cev = Default::default();
    child.groups = parent.groups;
    child.ngroups = parent.ngroups;
    child.suid = parent.suid;
    child.sgid = parent.sgid;
    child.fsuid_override = parent.fsuid_override;
    child.fsgid_override = parent.fsgid_override;
    child.alarm_ticks = 0;
    timers::clear_all(child);
    child.robust_list_head = 0;
    child.robust_list_len = 0;
    child.personality = parent.personality;
    child.ioprio = parent.ioprio;
    child.mempol_mode = parent.mempol_mode;
    child.mempol_nodes = parent.mempol_nodes;
    child.sleep_end = 0;
    child.sleep_rem = 0;
    child.sleep_req = 0;
    child.sleep_nr = 0;
    child.sleep_restart = false;
    child.sys_rebobinada = false;
    child.eintr_restart_rip = 0;
    child.itimer_real_interval = 0;
    child.itimer_virt = [0; 2];
    child.itimer_prof = [0; 2];
    child.affinity_mask = parent.affinity_mask;
    child.last_cpu = parent.last_cpu;
    child.fs_base = tls;
    child.gs_base = parent.gs_base;
    child.ptrace_traced = false;
    child.ptrace_tracer = 0;
    child.ptracer_authorized = 0;
    child.child_subreaper = false;
    child.ptrace_singlestep = false;
    child.ptrace_engaged = false;
    child.stop_signal = 0;
    child.stop_reported = false;
    child.stop_addr = 0;
    child.stop_dr6 = 0;
    child.watch_count = 0;
    child.bp_cond_count = 0;
    child.bp_cond_rearm = 0xFF;
    child.bp_cond_ignore = [0u32; 4];
    child.watch_addr = [0u64; 4];
    child.watch_len = [0u8; 4];
    child.watch_rw = [0u8; 4];
    child.regs = parent.regs;
    child.regs.rax = 0;
    drop(guard);

    { let _line = crate::drivers::serial::process_line_block(); // [2.2.0] una sola linea; process_traces
        serial::write_str("[T-005] hilo tid=");
        serial::write_usize(tid as usize);
        serial::write_str(" del proceso ");
        serial::write_usize(leader.pid as usize);
        serial::write_str(" pila=0x");
        serial::write_hex(child_stack);
        serial::write_str(" tls=0x");
        serial::write_hex(tls as usize);
        serial::write_str("\n");
    }
    Some(tid)
}

/// Request leader closure by identity. Never publish a remote Zombie: only
/// the leader's own trampoline may hand off its stack/CR3 and notify parent.
pub fn request_leader_close(pid: u64, code: i32, term_signal: u8) {
    assert!(crate::arch::bkl::is_owner(), "leader closure requires BKL");
    let cpu = {
        let guard = PROCESS_TABLE.lock();
        let mut owner = None;
        let mut found = false;
        for slot in &guard.processes {
            let p = slot.as_ptr() as *mut Process;
            unsafe {
                if (*p).pid != pid || (*p).state == ProcessState::Dead { continue; }
                if (*p).is_thread || (*p).state == ProcessState::Zombie || (*p).retire_claiming { return; }
                (*p).leader_exited = true;
                (*p).exit_code = code;
                (*p).term_signal = term_signal;
                (*p).exit_alone = true;
                (*p).sig_pending |= 1u64 << (signals::SIGKILL as u64);
                if matches!((*p).state, ProcessState::Blocked | ProcessState::Stopped) {
                    (*p).state = ProcessState::Ready;
                    (*p).sleep_until = 0;
                }
                owner = if (*p).en_cpu != types::NO_CPU {
                    Some((*p).en_cpu as usize)
                } else { running_cpu(pid) };
                found = true;
                break;
            }
        }
        if !found { return; }
        owner
    };
    crate::syscall::futex::withdraw(pid);
    if let Some(cpu) = cpu {
        #[cfg(portix_tlb_fault_test)]
        if DISPATCH_TEST_LEADER.load(core::sync::atomic::Ordering::SeqCst)
            && DISPATCH_TEST_HELD.load(core::sync::atomic::Ordering::SeqCst) == pid {
            assert_ne!(crate::arch::percpu::by_index(cpu).pid_actual.load(core::sync::atomic::Ordering::SeqCst), pid);
            {
                let guard = PROCESS_TABLE.lock();
                let p = guard.processes.iter().find_map(|slot| {
                    let p = unsafe { &*slot.as_ptr() };
                    if p.pid == pid { Some(p) } else { None }
                }).expect("leader detached before own handoff");
                assert!(!p.is_thread && p.ppid != 0 && p.state != ProcessState::Zombie);
                assert_eq!(p.en_cpu as usize, cpu);
                assert!(p.kernel_stack_base != 0 && !p.retire_claiming);
                assert!(p.exit_alone && p.leader_exited && p.term_signal == term_signal);
                assert!(p.sig_pending & (1u64 << signals::SIGKILL) != 0);
            }
            serial::write_str("[T033-LEADER-DISPATCH] reserved=1 pid_unpublished=1 zombie=0 stack_owned=1 signal=1\n");
            DISPATCH_TEST_RELEASE.store(true, core::sync::atomic::Ordering::SeqCst);
        }
        let apic = crate::arch::smp::apic_id_of(cpu);
        if apic != u32::MAX { let _ = crate::arch::smp::send_ipi(apic as u8, crate::arch::smp::IPI_VECTOR_RESCHEDULE); }
    }
    // Unowned leaders remain schedulable. Console eligibility already confines
    // their continuation to BSP; children can resume on an eligible CPU.
}

/// [T-017] Espera, con el cerrojo grande suelto e IF=1, a que `cond` sea
/// cierta o pasen `max_ticks` del PIT. Devuelve `true` si se cumplió.
pub(super) fn wait_without_bkl(max_ticks: u64, mut cond: impl FnMut() -> bool) -> bool {
    if cond() { return true; }
    let d_cgn = crate::arch::bkl::release_all();
    let rf: u64; unsafe { core::arch::asm!("pushfq; pop {}", out(reg) rf, options(nomem)); }
    let t0 = crate::time::pit::ticks();
    unsafe { core::arch::asm!("sti", options(nomem, nostack)); }
    let mut ok = false;
    while crate::time::pit::ticks().wrapping_sub(t0) < max_ticks {
        if cond() { ok = true; break; }
        core::hint::spin_loop();
    }
    if rf & (1 << 9) == 0 { unsafe { core::arch::asm!("cli", options(nomem, nostack)); } }
    crate::arch::bkl::reacquire(d_cgn);
    ok || cond()
}

/// [T-005] Una señal fatal (o una excepción) en cualquier hilo termina el
/// grupo entero, como en Linux. Mata a los demás hilos de `pid`; si `pid` es
/// un hilo secundario cierra además al líder con `code`/`term_signal`.
/// Devuelve cuántos hilos adicionales murieron.
pub fn kill_group_by_signal(pid: u64, code: i32, term_signal: u8) -> usize {
    let Some(p) = process_by_pid(pid) else { return 0 };
    let (is_thread, tgid) = (p.is_thread, p.tgid);
    let group = if is_thread { tgid } else { pid };
    let mut tids = [0u64; 64];
    let n = group_tids(group, pid, &mut tids);
    for &t in tids.iter().take(n) {
        terminate_group_thread(t, code); // [E3d] los que corren en otra CPU mueren allí
    }
    if is_thread {
        request_leader_close(tgid, code, term_signal);
    }
    if n > 0 || is_thread {
        { let _line = crate::drivers::serial::block(); // [2.2.0] una sola linea en la serie
            serial::write_str("[T-005] senal fatal en el grupo ");
            serial::write_usize(group as usize);
            serial::write_str(": ");
            serial::write_usize(n);
            serial::write_str(" hilos mas terminados\n");
        }
    }
    n
}
