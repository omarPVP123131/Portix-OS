//! Pila de núcleo inicial, proceso actual y elección del siguiente listo.
//!
//! Separado de `process/scheduler.rs` en T-261, sin cambiar lo que hace.

use super::*;

/// Pre-arma el kernel stack con un frame PUSH_REGS + IRET sintético,
/// para que el scheduler pueda saltar directamente al proceso vía
/// POP_REGS + IRETQ.
pub fn setup_kernel_stack(proc: &mut Process) {
    unsafe {
        let top = proc.kernel_stack_top as *mut u64;
        let mut sp = top;

        // IRET frame (pushed first = highest addresses, CPU pops in reverse)
        sp = sp.sub(1); *sp = 0x1Bu64;              // SS = USER_DS | 3
        sp = sp.sub(1); *sp = proc.user_rsp;         // RSP (user)
        sp = sp.sub(1); *sp = 0x202u64;              // RFLAGS (IF=1)
        sp = sp.sub(1); *sp = 0x23u64;               // CS = USER_CS | 3
        sp = sp.sub(1); *sp = proc.user_rip;         // RIP

        // PUSH_REGS (15 registers, r15 first = highest, rax last = lowest)
        sp = sp.sub(1); *sp = 0; // r15
        sp = sp.sub(1); *sp = 0; // r14
        sp = sp.sub(1); *sp = 0; // r13
        sp = sp.sub(1); *sp = 0; // r12
        sp = sp.sub(1); *sp = 0; // rbp
        sp = sp.sub(1); *sp = 0; // rbx
        sp = sp.sub(1); *sp = 0; // r11
        sp = sp.sub(1); *sp = 0; // r10
        sp = sp.sub(1); *sp = 0; // r9
        sp = sp.sub(1); *sp = 0; // r8
        sp = sp.sub(1); *sp = 0; // rdi
        sp = sp.sub(1); *sp = 0; // rsi
        sp = sp.sub(1); *sp = 0; // rdx
        sp = sp.sub(1); *sp = 0; // rcx
        sp = sp.sub(1); *sp = 0; // rax

        // Space for 16 XMM registers (256 bytes = 32 u64s)
        sp = sp.sub(32);
        for i in 0..32 {
            *sp.add(i) = 0;
        }

        proc.kernel_rsp = sp as u64;

        if serial::trace_enabled() {
            serial::write_str("SCHED: setup_kernel_stack PID=");
            serial::write_usize(proc.pid as usize);
            serial::write_str(" rsp=");
            serial::write_hex(sp as usize);
            serial::write_str("\n");
        }
    }
}

/// [2.2.0] Ranura del proceso `pid` (vivo) para esta CPU: primero la pista de
/// `PerCpu::process_cache`, con la misma condición que el recorrido (pid y no
/// `Dead`; los pid vivos son únicos), y si falla el recorrido, que la renueva.
/// Antes cada syscall recorría la tabla de 64 ranuras varias veces.
#[inline]
pub(crate) unsafe fn find_by_current_pid(pid: u64) -> *mut Process {
    let pc = crate::arch::percpu::actual();
    let c = pc.process_cache.load(core::sync::atomic::Ordering::Relaxed) as *mut Process;
    if !c.is_null() && (*c).pid == pid && (*c).state != ProcessState::Dead {
        return c;
    }
    let table = &*PROCESS_TABLE.as_mut_ptr();
    for p in &table.processes {
        let ptr = p.as_ptr() as *mut Process;
        if (*ptr).pid == pid && (*ptr).state != ProcessState::Dead {
            pc.process_cache.store(ptr as u64, core::sync::atomic::Ordering::Relaxed);
            return ptr;
        }
    }
    core::ptr::null_mut()
}

pub unsafe fn current_raw() -> *mut Process {
    let pid = crate::arch::percpu::pid_actual();
    // [T-025 E3c] El PID de ESTA CPU se busca SIN el cerrojo: las ranuras son
    // estáticas y el proceso actual de un núcleo no lo mueve nadie más. Con
    // `try_lock` un AP cuyo proceso salía mientras el BSP tenía la tabla
    // (padre reintentando `waitpid`) obtenía null, no marcaba Zombie al que
    // moría y `pick_next_ready` lo "reanudaba" con un frame ya consumido (#GP
    // en Ring 3 con RIP en el retorno de `exit`, hijo con código -1).
    if pid != 0 {
        let ptr = find_by_current_pid(pid);
        if !ptr.is_null() { return ptr; }
    }
    if let Some(guard) = PROCESS_TABLE.try_lock() {
        for p in &guard.processes {
            let ptr = p.as_ptr() as *mut Process;
            if (*ptr).state == ProcessState::Running {
                return ptr;
            }
        }
    }
    core::ptr::null_mut()
}

/// [T-015/28 huérfanos] Identidad actual ESTRICTA: sólo el lookup por `pid`,
/// sin el fallback "primer proceso Running" de `current_raw`. Ese fallback está
/// pensado para la ventana de publicación, pero en el planificador hace daño:
/// cuando el lookup falla (CPU ociosa con `pid==0`, o pid reciclado) devuelve
/// un proceso AJENO y `schedule_tick` le guarda un `kernel_rsp` foráneo (se vio
/// como texto de argv en la pila de ninja(92)), lo des-promueve a `Ready` sin
/// liberar su `en_cpu`, y `release_outgoing_context` saltaba la liberación
/// (`p == current_raw()`): proceso `Ready` reclamado por una CPU que no lo
/// ejecuta — huérfano permanente. Sólo se usa en los puntos de daño
/// (`schedule_tick`, `switch_away`, `release_outgoing_context`); el resto de
/// llamadores conservan `current_raw` con su fallback de publicación.
pub unsafe fn current_strict() -> *mut Process {
    let pid = crate::arch::percpu::pid_actual();
    if pid != 0 {
        return find_by_current_pid(pid);
    }
    core::ptr::null_mut()
}

pub unsafe fn pick_next_ready() -> *mut Process {
    let guard = match PROCESS_TABLE.try_lock() {
        Some(g) => g,
        None => { pick_without_lock().store(true, core::sync::atomic::Ordering::Relaxed); return core::ptr::null_mut(); }
    };
    let current_pid = crate::arch::percpu::pid_actual();
    let cpu_id = crate::arch::smp::current_cpu_id();
    // [2.2.0] Los bits de la máscara son CPUs lógicas (las de `getcpu` y
    // `sched_getaffinity`), no APIC ID.
    let cpu_mask = 1u64 << (crate::arch::percpu::current_index() as u64 & 63);

    let mut start = 0;
    for (i, p) in guard.processes.iter().enumerate() {
        if (*p.as_ptr()).pid == current_pid {
            start = (i + 1) % MAX_PROCS;
            break;
        }
    }
    // [T-025 E3c] En un AP sólo se toman procesos sin continuación de consola
    // (`ring3_ret_addr == 0`: hijos de fork/clone, no el proceso de primer plano
    // que lanzó `run`, cuya vuelta a la consola vive en la pila del BSP; y
    // además con padre o hilo: un proceso recién creado por `run` está `Ready`
    // ANTES de que `enter_ring3` le fije la continuación, y su primer frame no
    // es un contexto reanudable: se vio un #GP al tomarlo un AP), y en
    // ninguna CPU se toma un proceso que otra CPU siga teniendo como actual
    // (está a medio bloquear/expropiar allí: sería doble ejecución).
    let is_bsp = crate::arch::smp::is_bsp();
    // [T-287] Entrega directa: si el pick de salida marcó un recién despertado,
    // intentarlo primero (con TODAS las condiciones de elegibilidad; si no pasa,
    // se cae al barrido normal por ranura). Un consumo por pick (swap a 0).
    let prefer = crate::syscall::futex::PICK_PREFER_PID.swap(0, core::sync::atomic::Ordering::Relaxed);
    if prefer != 0 && prefer != current_pid {
        let mi_idx = crate::arch::percpu::current_index() as u8;
        for p in guard.processes.iter() {
            let ptr = p.as_ptr() as *mut Process;
            if (*ptr).pid != prefer { continue; }
            if (*ptr).state == ProcessState::Ready {
                let aff = (*ptr).affinity_mask;
                let is_eligible = aff == 0 || (aff & cpu_mask) != 0;
                if !(*ptr).retire_claiming && !(*ptr).exec_parked && !(*ptr).exec_retiring && is_eligible
                    && (is_bsp || ((*ptr).ring3_ret_addr == 0 && ((*ptr).ppid != 0 || (*ptr).is_thread || init_for_ap(&*ptr))))
                    && !crate::arch::percpu::pid_on_other_cpu((*ptr).pid)
                    && ((*ptr).en_cpu == crate::process::types::NO_CPU || (*ptr).en_cpu == mi_idx) {
                    (*ptr).last_cpu = cpu_id;
                    (*ptr).en_cpu = mi_idx;
                    (*ptr).state = ProcessState::Running;
                    (*ptr).interruptible_wait = crate::process::WAIT_NONE;
                    crate::syscall::futex::HANDOFF_TAKEN.fetch_add(1, core::sync::atomic::Ordering::Relaxed);
                    return ptr;
                }
            }
            break;
        }
    }
    for _ in 0..MAX_PROCS {
        let ptr = guard.processes[start].as_ptr() as *mut Process;
        let aff = (*ptr).affinity_mask;
        let is_eligible = aff == 0 || (aff & cpu_mask) != 0;
        let mi_idx = crate::arch::percpu::current_index() as u8;
        // [T-287] Sonda: durante el pick del exit, si hay un Ready que no se
        // toma, registrar el primero y la condicion que lo excluyo.
        // Codigo: 1 retire_claiming, 2 exec_parked, 3 exec_retiring,
        // 4 en otra cpu, 5 en_cpu ajeno, 6 afinidad, 7 regla del AP / otra.
        if (*ptr).state == ProcessState::Ready && (*ptr).pid != current_pid
            && crate::syscall::futex::PICK_RECORD_SKIP.load(core::sync::atomic::Ordering::Relaxed) {
            let mut por_que: u64 = 7;
            if !((*ptr).en_cpu == crate::process::types::NO_CPU || (*ptr).en_cpu == mi_idx) { por_que = 5; }
            else if !is_eligible { por_que = 6; }
            else if crate::arch::percpu::pid_on_other_cpu((*ptr).pid) { por_que = 4; }
            else if (*ptr).retire_claiming { por_que = 1; }
            else if (*ptr).exec_parked { por_que = 2; }
            else if (*ptr).exec_retiring { por_que = 3; }
            if por_que != 7 || !is_bsp {
                let prev = crate::syscall::futex::EXIT_SKIP_N.fetch_add(1, core::sync::atomic::Ordering::Relaxed);
                if prev == 0 {
                    crate::syscall::futex::EXIT_SKIP_PID.store((*ptr).pid, core::sync::atomic::Ordering::Relaxed);
                    crate::syscall::futex::EXIT_SKIP_WHY.store(por_que, core::sync::atomic::Ordering::Relaxed);
                }
            }
        }
        if (*ptr).state == ProcessState::Ready && !(*ptr).retire_claiming && !(*ptr).exec_parked && !(*ptr).exec_retiring && (*ptr).pid != current_pid && is_eligible
            && (is_bsp || ((*ptr).ring3_ret_addr == 0 && ((*ptr).ppid != 0 || (*ptr).is_thread || init_for_ap(&*ptr))))
            && !crate::arch::percpu::pid_on_other_cpu((*ptr).pid)
            && ((*ptr).en_cpu == crate::process::types::NO_CPU || (*ptr).en_cpu == mi_idx) {
            (*ptr).last_cpu = cpu_id;
            (*ptr).en_cpu = mi_idx; // [E3d] esta CPU se sube a su contexto
            // [E3d] Reclamado AQUÍ, bajo el cerrojo de la tabla: hasta ahora el
            // estado pasaba a Running en `prepare_cpu_for`, fuera del cerrojo,
            // y dos CPUs que elegían a la vez (salida de un hijo en el AP y bucle
            // de espera del BSP) tomaban el MISMO proceso y reanudaban dos veces
            // el mismo frame (#GP de núcleo al terminar gcc → as).
            (*ptr).state = ProcessState::Running;
            (*ptr).interruptible_wait = crate::process::WAIT_NONE; // [T-190] la espera terminó
            return ptr;
        }
        start = (start + 1) % MAX_PROCS;
    }
    // Fallback: return current process if still running
    for _ in 0..MAX_PROCS {
        let ptr = guard.processes[start].as_ptr() as *mut Process;
        let aff = (*ptr).affinity_mask;
        let is_eligible = aff == 0 || (aff & cpu_mask) != 0;
        if (*ptr).pid == current_pid && (*ptr).state == ProcessState::Running && !(*ptr).retire_claiming && is_eligible {
            (*ptr).last_cpu = cpu_id;
            return ptr;
        }
        start = (start + 1) % MAX_PROCS;
    }
    core::ptr::null_mut()
}

/// [T-025 E3c] Deja ESTA CPU lista para reanudar `next` (común a IRQ0 del BSP,
/// tick LAPIC de un AP, salida de proceso y muerte por excepción): estado,
/// TSS.RSP0, PID por CPU, registros de depuración, CR3 y FS_BASE del entrante.
/// [E3d] Detector de doble ejecución: `pid` va a reanudarse en esta CPU; si otra
/// CPU lo tiene como actual, algo eligió mal. Se deja constancia en el serie.
pub fn warn_if_double(pid: u64, where_cpu: &str) {
    if let Some(c) = crate::process::running_cpu(pid) {
        serial::write_str("[DOUBLE] cpu ");
        serial::write_usize(crate::arch::percpu::current_index());
        serial::write_str(" reanuda PID ");
        serial::write_usize(pid as usize);
        serial::write_str(" que ejecuta la cpu ");
        serial::write_usize(c);
        serial::write_str(" en ");
        serial::write_str(where_cpu);
        serial::write_str("\n");
    }
}

/// [2.2.0] Tick del temporizador que cayó con la CPU dentro del núcleo por
/// cuenta del proceso actual (syscall o excepción en curso, sin `preempt_ok`):
/// es tiempo de sistema y cuenta para la rodaja. Si la agota, se marca
/// `replanificar` para que el retorno de la syscall ceda la CPU. Sin cerrojos:
/// el tick puede haber interrumpido a quien tiene la tabla de procesos.
pub(super) unsafe fn count_kernel_tick() {
    let cur = current_strict();
    if cur.is_null() || (*cur).state != ProcessState::Running { return; }
    (*cur).ticks_used += 1;
    (*cur).stime += 1;
    super::super::cpu_stats::tick_system();
    TICKS_CPU_BUSY.fetch_add(1, core::sync::atomic::Ordering::Relaxed);
    count_itimer(&mut (*cur).itimer_prof, cur, 27); // SIGPROF
    if (*cur).ticks_used >= TIME_SLICE {
        crate::arch::percpu::actual().replanificar.store(true, core::sync::atomic::Ordering::SeqCst);
        TICKS_SLICE_IN_KERNEL.fetch_add(1, core::sync::atomic::Ordering::Relaxed);
    }
}
/// Rodajas agotadas por ticks caídos dentro del núcleo (las cede el retorno de la syscall).
pub static TICKS_SLICE_IN_KERNEL: core::sync::atomic::AtomicU64 = core::sync::atomic::AtomicU64::new(0);
/// Veces que el retorno de una syscall cedió la CPU por `replanificar`.
pub static YIELDS_ON_RETURN: core::sync::atomic::AtomicU64 = core::sync::atomic::AtomicU64::new(0);

/// [2.2.0] Punto seguro al final de una syscall que vuelve a anillo 3 en el
/// mismo frame: si un tick dentro del núcleo agotó la rodaja, se cede la CPU
/// como haría `sched_yield`. Devuelve el RSP del entrante o 0.
pub fn yield_if_slice_spent(current_rsp: u64, saved_cs: u64) -> u64 {
    // [2.2.0] Primero una lectura: el `swap` (xchg, barrera completa) sólo
    // cuando de verdad está marcada; antes lo pagaba cada syscall.
    let pc = crate::arch::percpu::actual();
    if !pc.replanificar.load(core::sync::atomic::Ordering::Relaxed) { return 0; }
    if !pc.replanificar.swap(false, core::sync::atomic::Ordering::SeqCst) { return 0; }
    unsafe {
        let cur = current_strict();
        if cur.is_null() || (*cur).state != ProcessState::Running || (*cur).ticks_used < TIME_SLICE { return 0; }
    }
    let r = schedule_from_syscall(current_rsp, saved_cs);
    if r != 0 { YIELDS_ON_RETURN.fetch_add(1, core::sync::atomic::Ordering::Relaxed); }
    r
}

/// [2.2.0] Un tick de CPU para ITIMER_VIRTUAL/ITIMER_PROF: al llegar a cero se
/// marca la señal (el proceso está corriendo; se entrega al volver a usuario)
/// y se rearma con el intervalo.
#[inline]
pub(super) unsafe fn count_itimer(t: *mut [u64; 2], p: *mut Process, sig: u32) {
    if (*t)[0] == 0 { return; }
    (*t)[0] -= 1;
    if (*t)[0] == 0 {
        (*t)[0] = (*t)[1];
        (*p).sig_pending |= 1u64 << sig;
    }
}

pub unsafe fn prepare_cpu_for(next: *mut Process) {
    warn_if_double((*next).pid, "prepare_cpu_for");
    (*next).state = ProcessState::Running;
    (*next).interruptible_wait = crate::process::WAIT_NONE; // [T-190]
    (*next).en_cpu = crate::arch::percpu::current_index() as u8;
    (*next).ticks_used = 0;
    set_tss_rsp0((*next).kernel_stack_top as u64);
    crate::arch::percpu::set_current_pid((*next).pid);
    crate::arch::debug_regs::apply_for(&*next);
    crate::arch::fpu::enter(next);
    let current_cr3 = paging::read_cr3();
    if (*next).cr3 != current_cr3 {
        paging::write_cr3((*next).cr3);
    }
    let n_low = (*next).fs_base as u32;
    let n_high = ((*next).fs_base >> 32) as u32;
    core::arch::asm!("wrmsr", in("ecx") 0xC0000100u32, in("eax") n_low, in("edx") n_high, options(nostack, preserves_flags));
}
