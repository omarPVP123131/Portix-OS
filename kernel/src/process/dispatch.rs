//! Proceso en ejecución por CPU, pilas de núcleo diferidas y fin de un hilo del grupo.
//!
//! Separado de `process/mod.rs` en T-261, sin cambiar lo que hace.

use super::*;

pub fn set_current(pid: u64) -> Option<()> {
    let guard = PROCESS_TABLE.lock();
    let target = {
        let mut t: *mut Process = core::ptr::null_mut();
        for p in &guard.processes {
            unsafe {
                let pp = p.as_ptr() as *mut Process;
                if (*pp).pid == pid && (*pp).state != ProcessState::Dead {
                    t = pp;
                    break;
                }
            }
        }
        t
    };
    if target.is_null() || unsafe { (*target).retiro_reclamando } {
        drop(guard);
        return None;
    }
    // [E3d] Sólo se degrada el proceso que ESTA CPU tenía como actual: antes se
    // ponían en Ready TODOS los Running, incluido el que otro núcleo ejecuta.
    let mio = crate::arch::percpu::pid_actual();
    for p in &guard.processes {
        unsafe {
            let pp = p.as_ptr() as *mut Process;
            if (*pp).state == ProcessState::Running && (*pp).pid == mio {
                if mio != pid { crate::arch::fpu::salir(pp); }
                (*pp).state = ProcessState::Ready;
                (*pp).en_cpu = crate::process::types::SIN_CPU;
            }
        }
    }
    unsafe {
        if mio != pid { crate::arch::fpu::entrar(target); }
        (*target).state = ProcessState::Running;
        (*target).en_cpu = crate::arch::percpu::indice_actual() as u8;
        set_tss_rsp0((*target).kernel_stack_top as u64);
    }
    crate::arch::percpu::fijar_pid_actual(pid);
    drop(guard);
    serial::write_str("PROC: set_current PID=");
    serial::write_usize(pid as usize);
    serial::write_str("\n");
    Some(())
}

/// [T-005 / T-025 E3d] Kernel stack del último contexto muerto EN ESTA CPU,
/// pendiente de liberar. Es por CPU: la CPU que sale de un proceso sigue
/// ejecutando sobre su kernel stack (trampolín de salida, bucle de espera,
/// `ap_ir_a_ocioso`) hasta conmutar; sólo ella sabe cuándo la ha abandonado
/// (la próxima vez que pase por aquí ya está sobre otra pila). Con una ranura
/// global, un hilo que moría en el AP veía su pila liberada por el siguiente
/// exit en el BSP mientras aún la usaba (montículo corrupto tras `run java`).
const PILA_HUERFANA_INIT: core::sync::atomic::AtomicUsize = core::sync::atomic::AtomicUsize::new(0);
static PILA_HUERFANA: [core::sync::atomic::AtomicUsize; crate::arch::percpu::MAX_CPUS] =
    [PILA_HUERFANA_INIT; crate::arch::percpu::MAX_CPUS];

fn ranura_pila_huerfana() -> &'static core::sync::atomic::AtomicUsize {
    &PILA_HUERFANA[crate::arch::percpu::indice_actual().min(crate::arch::percpu::MAX_CPUS - 1)]
}

pub(super) fn liberar_pila_huerfana_pendiente() {
    let ks = ranura_pila_huerfana().swap(0, core::sync::atomic::Ordering::SeqCst);
    if ks != 0 {
        // [T-018, defecto 25] NUNCA la pila sobre la que se está ejecutando: el
        // trampolín de salida la deja en la ranura (`diferir_pila_propia`) y
        // acto seguido `process_exit`, aún sobre ella, llamaba aquí y la
        // devolvía al montículo. Si otra CPU creaba un hilo en ese instante
        // (una pila nueva = este mismo bloque) copiaba su frame
        // encima y la CPU saliente retornaba a basura (#UD RIP=3 en `exit`
        // de un hilo mientras main creaba el siguiente). Se queda en la
        // ranura y la libera la siguiente salida en esta CPU.
        let rsp: usize;
        unsafe { core::arch::asm!("mov {}, rsp", out(reg) rsp, options(nomem, nostack)); }
        if rsp >= ks && rsp < ks + KERNEL_STACK_SIZE {
            ranura_pila_huerfana().store(ks, core::sync::atomic::Ordering::SeqCst);
            return;
        }
        kernel_stack::release(ks);
    }
}

/// [T-018, defecto 25] Deja `ks` en la ranura diferida de esta CPU. Si la
/// ranura retiene la pila sobre la que se ejecuta ahora mismo (ver arriba),
/// `ks` no puede ser esa misma pila: se libera directamente.
pub(super) fn diferir_pila(ks: usize) {
    if ks == 0 { return; }
    liberar_pila_huerfana_pendiente();
    if ranura_pila_huerfana().load(core::sync::atomic::Ordering::SeqCst) != 0 {
        let rsp: usize;
        unsafe { core::arch::asm!("mov {}, rsp", out(reg) rsp, options(nomem, nostack)); }
        if !(rsp >= ks && rsp < ks + KERNEL_STACK_SIZE) {
            kernel_stack::release(ks);
        }
        return;
    }
    ranura_pila_huerfana().store(ks, core::sync::atomic::Ordering::SeqCst);
}

/// [T-025 E3d] La CPU que va a abandonar el contexto del proceso `pid` (que
/// muere) se queda con la propiedad de su kernel stack: la retira del
/// `Process` (para que `process_exit`, lo ejecute quien lo ejecute —esta CPU o
/// el padre que recoge al zombi desde otra—, no la libere) y la deja en la
/// ranura diferida de esta CPU. Debe llamarse ANTES de marcar Zombie.
pub fn diferir_pila_propia(pid: u64) {
    let ks = {
        let guard = PROCESS_TABLE.lock();
        let mut ks = 0usize;
        for p in &guard.processes {
            let pp = p.as_ptr() as *mut Process;
            unsafe {
                if (*pp).pid == pid && (*pp).state != ProcessState::Dead {
                    ks = (*pp).kernel_stack_base;
                    (*pp).kernel_stack_base = 0;
                    break;
                }
            }
        }
        ks
    };
    diferir_pila(ks);
}

/// [T-025 E3d] Índice de OTRA CPU que esté ejecutando ahora mismo el proceso
/// `pid` (su `pid_actual`), o `None`.
pub fn cpu_que_ejecuta(pid: u64) -> Option<usize> {
    if pid == 0 { return None; }
    let yo = crate::arch::percpu::indice_actual();
    let n = crate::arch::smp::nucleos_en_linea().min(crate::arch::percpu::MAX_CPUS);
    for i in 0..n {
        if i == yo { continue; }
        if crate::arch::percpu::por_indice(i).pid_actual.load(core::sync::atomic::Ordering::SeqCst) == pid {
            return Some(i);
        }
    }
    None
}

// Disposable-image handshake at the real idle-AP dispatch boundary.
#[cfg(portix_tlb_fault_test)]
static DISPATCH_TEST_GROUP: core::sync::atomic::AtomicU64 = core::sync::atomic::AtomicU64::new(0);
#[cfg(portix_tlb_fault_test)]
static DISPATCH_TEST_HELD: core::sync::atomic::AtomicU64 = core::sync::atomic::AtomicU64::new(0);
#[cfg(portix_tlb_fault_test)]
static DISPATCH_TEST_RELEASE: core::sync::atomic::AtomicBool = core::sync::atomic::AtomicBool::new(false);
#[cfg(portix_tlb_fault_test)]
static DISPATCH_TEST_LEADER: core::sync::atomic::AtomicBool = core::sync::atomic::AtomicBool::new(false);
#[cfg(portix_tlb_fault_test)]
pub fn exec_test_dispatch_arm(leader: bool) -> i64 {
    let cur = unsafe { current_raw() };
    if cur.is_null() { return -3; }
    DISPATCH_TEST_HELD.store(0, core::sync::atomic::Ordering::SeqCst);
    DISPATCH_TEST_RELEASE.store(false, core::sync::atomic::Ordering::SeqCst);
    let group = unsafe { if (*cur).es_hilo { (*cur).tgid } else { (*cur).pid } };
    DISPATCH_TEST_LEADER.store(leader, core::sync::atomic::Ordering::SeqCst);
    DISPATCH_TEST_GROUP.store(group, core::sync::atomic::Ordering::SeqCst);
    0
}
#[cfg(portix_tlb_fault_test)]
pub fn exec_test_dispatch_held() -> u64 {
    DISPATCH_TEST_HELD.load(core::sync::atomic::Ordering::SeqCst)
}
#[cfg(portix_tlb_fault_test)]
pub unsafe fn exec_test_dispatch_pause(next: *mut Process) {
    use core::sync::atomic::Ordering::SeqCst;
    let group = DISPATCH_TEST_GROUP.load(SeqCst);
    let eligible = if DISPATCH_TEST_LEADER.load(SeqCst) {
        !(*next).es_hilo && (*next).pid == group
    } else { (*next).es_hilo && (*next).tgid == group };
    if group == 0 || !eligible { return; }
    if DISPATCH_TEST_GROUP.compare_exchange(group, 0, SeqCst, SeqCst).is_err() { return; }
    assert!(!crate::arch::bkl::soy_dueno(), "dispatch hook must not hold BKL");
    assert_eq!(crate::arch::percpu::pid_actual(), 0);
    assert_eq!((*next).en_cpu as usize, crate::arch::percpu::indice_actual());
    DISPATCH_TEST_HELD.store((*next).pid, SeqCst);
    let t0 = crate::time::pit::ticks();
    while !DISPATCH_TEST_RELEASE.load(SeqCst) {
        assert!(crate::time::pit::ticks().wrapping_sub(t0) < 500, "dispatch test handshake timed out");
        core::hint::spin_loop();
    }
}

/// [T-025 E3d] Termina el hilo `t` del grupo que muere. Si `t` está ejecutándose
/// en otra CPU no se puede desmontar desde aquí (su kernel stack y su contexto
/// están en uso allí): se le deja SIGKILL pendiente y se le avisa con una IPI;
/// su propia CPU lo matará en el siguiente tick/retorno a Ring 3 por el camino
/// normal de señales. Si no corre en ninguna CPU, su contexto está guardado y
/// se desmonta aquí mismo. Devuelve `true` si se desmontó ya.
pub fn terminar_hilo_del_grupo(t: u64, code: i32) -> bool {
    // BKL pins identity until process_exit consumes the retirement claim.
    // PROCESS_TABLE makes the claim atomic against pick_next_ready.
    assert!(crate::arch::bkl::soy_dueno(), "thread retirement requires BKL");
    crate::syscall::futex::retirar(t);
    let cpu = {
        let guard = PROCESS_TABLE.lock();
        let mut target: *mut Process = core::ptr::null_mut();
        for slot in &guard.processes {
            let p = slot.as_ptr() as *mut Process;
            unsafe { if (*p).pid == t && (*p).state != ProcessState::Dead {
                target = p;
                break;
            } }
        }
        if target.is_null() { return true; }
        unsafe {
            let p = &mut *target;
            // Zombie acknowledgement follows CR3 switch + stack deferral in
            // process_exit_trampoline. A lingering published PID is harmless
            // only after that handoff; do not infer this from Zombie alone.
            let zombi_quieto = p.state == ProcessState::Zombie
                && p.en_cpu == types::SIN_CPU && p.kernel_stack_base == 0;
            let owner = if p.en_cpu != types::SIN_CPU {
                Some(p.en_cpu as usize)
            } else if zombi_quieto { None } else { cpu_que_ejecuta(t) };
            if owner.is_some() {
                p.sig_pending |= 1u64 << (signals::SIGKILL as u64);
                p.exit_code = code;
                p.salir_solo = true;
            } else {
                // Signals/wakeups may change state; the independent exclusion
                // remains set until alloc_slot_and_pid resets a dead slot.
                p.retiro_reclamando = true;
            }
            owner
        }
    };
    if let Some(cpu) = cpu {
        #[cfg(portix_tlb_fault_test)]
        if DISPATCH_TEST_HELD.load(core::sync::atomic::Ordering::SeqCst) == t {
            assert_ne!(crate::arch::percpu::por_indice(cpu).pid_actual.load(core::sync::atomic::Ordering::SeqCst), t);
            {
                let guard = PROCESS_TABLE.lock();
                let p = guard.processes.iter().find_map(|slot| {
                    let p = unsafe { &*slot.as_ptr() };
                    if p.pid == t { Some(p) } else { None }
                }).expect("reserved thread was detached");
                assert_eq!(p.en_cpu as usize, cpu);
                assert!(p.kernel_stack_base != 0 && !p.retiro_reclamando);
                assert!(p.salir_solo && p.sig_pending & (1u64 << signals::SIGKILL) != 0);
            }
            serial::write_str("[T033-DISPATCH-RETIRE] reserved=1 pid_unpublished=1 stack_owned=1 signal=1\n");
            DISPATCH_TEST_RELEASE.store(true, core::sync::atomic::Ordering::SeqCst);
        }
        let apic = crate::arch::smp::apic_id_de(cpu);
        if apic != u32::MAX { let _ = crate::arch::smp::send_ipi(apic as u8, crate::arch::smp::IPI_VECTOR_RESCHEDULE); }
        { let _linea = crate::drivers::serial::process_line_block(); // [2.2.0] una sola linea; process_traces
            serial::write_str("[T-005] hilo tid=");
            serial::write_usize(t as usize);
            serial::write_str(" reservado/en ejecucion en cpu ");
            serial::write_usize(cpu);
            serial::write_str(": SIGKILL pendiente, lo termina su CPU\n");
        }
        false
    } else {
        // Never clean resources while holding the table spinlock.
        process_exit(t, code);
        true
    }
}

// A retirement claim excludes future dispatch; a zero stack base records
// transfer to the owning CPU's deferred-stack slot. Neither overrides a CPU.
pub(super) fn salida_tiene_handoff(en_cpu: u8, pila: usize, retiro: bool) -> bool {
    en_cpu == types::SIN_CPU && (retiro || pila == 0)
}
