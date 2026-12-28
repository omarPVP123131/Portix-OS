//! Afinidad de CPU, prioridad y pila de núcleo en el TSS.
//!
//! Separado de `process/scheduler.rs` en T-261, sin cambiar lo que hace.

use super::*;

pub fn set_tss_rsp0(rsp0: u64) {
    unsafe {
        let tss = crate::arch::idt::get_tss_ptr();
        if !tss.is_null() {
            (*tss).rsp[0] = rsp0;
        }
        // [CICLO v6.x] La puerta `syscall` construye su frame en la pila de
        // kernel del proceso en ejecución; se publica en el mismo punto único
        // en el que se actualiza TSS.RSP0, de modo que ambas vistas de "la pila
        // del proceso actual" nunca se desincronizan.
        extern "C" {
            static mut current_kstack_top: u64;
        }
        current_kstack_top = rsp0;
        // [T-025 E3a] `syscall_entry` ya lee la pila por `gs:8` (por CPU).
        crate::arch::percpu::set_kernel_stack(rsp0);
    }
}

pub fn get_affinity(pid: u64) -> Option<u64> {
    let guard = PROCESS_TABLE.lock();
    let target_pid = if pid == 0 {
        guard.current_process_ref().map(|p| p.pid)?
    } else {
        pid
    };
    for p in &guard.processes {
        unsafe {
            let proc = p.as_ptr() as *const Process;
            if (*proc).pid == target_pid && (*proc).state != ProcessState::Dead {
                return Some((*proc).affinity_mask);
            }
        }
    }
    None
}

/// [2.2.0] ¿La máscara de afinidad de `p` excluye a la CPU actual?
pub unsafe fn outside_its_mask(p: *const Process) -> bool {
    let aff = (*p).affinity_mask;
    aff != 0 && aff & (1u64 << (crate::arch::percpu::current_index() as u64 & 63)) == 0
}

/// [2.2.0] Procesos que sólo puede ejecutar el BSP (`pick_next_ready`): el de
/// primer plano de la consola, cuya vuelta vive en la pila del BSP, y los
/// procesos sin padre que no son hilos.
pub fn bsp_only(p: &Process) -> bool {
    p.ring3_ret_addr != 0 || (p.ppid == 0 && !p.is_thread && !init_for_ap(p))
}

/// [T-112 L2] `/bin/init` (pid 1, sin padre) no tiene continuación de consola: su primer frame es
/// el sintético de `setup_kernel_stack`, reanudable desde cualquier CPU. Con la consola del BSP
/// ociosa (no ejecuta procesos) es un AP quien lo arranca y quien lo despierta con SIGCHLD.
pub(super) fn init_for_ap(p: &Process) -> bool {
    p.pid == crate::process::INIT_PID && crate::process::init_running()
}

/// [T-287] Sólo el BSP puede tomar este proceso: la negación exacta de la
/// regla del AP de `pick_next_ready` (continuación de consola en la pila del
/// BSP, o sin padre y sin identidad arrancable desde un AP). La usa el
/// despertar de futex para saber a quién timbrar con la IPI de replanificar.
pub fn only_bsp_can_run(p: &Process) -> bool {
    p.ring3_ret_addr != 0 || (p.ppid == 0 && !p.is_thread && !init_for_ap(p))
}

/// [2.2.0] La tarea en curso ya no puede correr en esta CPU y nadie más está
/// listo aquí: se aparca su contexto (`kernel_rsp` = el frame interrumpido o
/// el de la syscall, con el resultado ya escrito) y la CPU se va a su bucle
/// ocioso. Otra CPU de su máscara la toma con `pick_next_ready`.
pub(super) unsafe fn leave_cpu_for_affinity(cur: *mut Process, current_rsp: u64) -> ! {
    MIGRATIONS_TO_IDLE.fetch_add(1, core::sync::atomic::Ordering::Relaxed);
    let low: u32;
    let high: u32;
    core::arch::asm!("rdmsr", in("ecx") 0xC0000100u32, out("eax") low, out("edx") high, options(nostack, preserves_flags));
    (*cur).fs_base = ((high as u64) << 32) | (low as u64);
    (*cur).ticks_used = 0;
    (*cur).kernel_rsp = current_rsp;
    (*cur).state = ProcessState::Ready;
    { let _line = crate::drivers::serial::block(); // una sola linea en la serie
        serial::write_str("[AFFINITY] pid=");
        serial::write_usize((*cur).pid as usize);
        serial::write_str(" deja la CPU ");
        serial::write_usize(crate::arch::percpu::current_index());
        serial::write_str(" (fuera de su mascara)\n");
    }
    // `go_idle` difiere la liberación del contexto (FPU incluida) y suelta
    // el cerrojo grande antes de cambiar de pila.
    crate::arch::smp::go_idle()
}

/// [E3c] Ventana del parqueo a ocioso de un AP: como mucho uno por CPU y
/// segundo. Sin esto, el ciclo aparcar→retomar en cada tick inundaba la serie
/// con `SCHED[1]: ocioso -> PID ..` (medido en CI: decenas de chequeos por
/// patrón rotos por el spam) y releía la tabla sin parar.
static AP_IDLE_PARK_LAST: [core::sync::atomic::AtomicU64; crate::arch::percpu::MAX_CPUS] =
    [const { core::sync::atomic::AtomicU64::new(0) }; crate::arch::percpu::MAX_CPUS];

/// [E3c] ¿Le toca a esta CPU aparcar a su proceso en espera y volver a ocioso?
pub(super) fn ap_idle_park_due() -> bool {
    let i = crate::arch::percpu::current_index().min(crate::arch::percpu::MAX_CPUS - 1);
    let now = crate::time::pit::ticks();
    let last = AP_IDLE_PARK_LAST[i].load(core::sync::atomic::Ordering::Relaxed);
    if last != 0 && now.saturating_sub(last) < 100 {
        return false;
    }
    AP_IDLE_PARK_LAST[i].store(now, core::sync::atomic::Ordering::Relaxed);
    true
}

/// [E3c] Un AP expropió una espera `hlt` preemptible (`wait_hlt_preemptible` y
/// puntos gemelos) y no hay nadie más listo para este AP: en vez de reanudar al
/// que espera con una rodaja nueva —quedaría residente para siempre y el AP no
/// volvería jamás a su bucle ocioso (medido: shell+wm residentes relevándose en
/// el AP con `started>=1` y `laps_idle=0` permanentes)—, se aparca su contexto
/// como `Ready` y la CPU se va a ociosa. El tick del AP lo retomará desde el
/// bucle ocioso y su espera re-comprobará la condición al despertar, igual que
/// en un relevo normal hacia otro proceso. Sin línea de serie: puede pasar en
/// cada tick.
pub(super) fn park_to_ap_idle(cur: *mut Process, current_rsp: u64) -> ! {
    let low: u32;
    let high: u32;
    // SAFETY: `cur` es el proceso en curso de esta CPU (lo fija `current_strict`
    // en el planificador, bajo el cerrojo grande) y nadie lo libera mientras
    // corre aquí; el `rdmsr` lee el FS_BASE propio (MSR 0xC0000100) para
    // guardarlo en su ranura, igual que `leave_cpu_for_affinity`. El contexto
    // aparcado es el frame interrumpido de la espera, reanudable tal cual.
    unsafe {
        core::arch::asm!("rdmsr", in("ecx") 0xC0000100u32, out("eax") low, out("edx") high, options(nostack, preserves_flags));
        (*cur).fs_base = ((high as u64) << 32) | (low as u64);
        (*cur).ticks_used = 0;
        (*cur).kernel_rsp = current_rsp;
        (*cur).state = ProcessState::Ready;
    }
    // `ap_go_idle` difiere la liberación (FPU incluida), suelta el cerrojo
    // grande, cuenta la vuelta a ocioso y salta al bucle del AP.
    crate::arch::smp::ap_go_idle()
}
/// [2.2.0] Elecciones que encontraron la tabla ocupada y se reintentaron (tarea
/// fuera de su máscara o llamada voluntaria; ver `schedule_tick`).
pub static PICK_RETRIES: core::sync::atomic::AtomicU64 = core::sync::atomic::AtomicU64::new(0);
/// [2.2.0] Veces que una CPU se fue a ociosa para dejar a una tarea fuera de su máscara.
pub static MIGRATIONS_TO_IDLE: core::sync::atomic::AtomicU64 = core::sync::atomic::AtomicU64::new(0);

/// [2.2.0] Punto seguro al final de cada syscall: si la máscara de afinidad
/// excluye ya a esta CPU (la acaba de cambiar `sched_setaffinity`, propia o de
/// otro), la tarea cede la CPU antes de volver a usuario. `resultado` se deja
/// en el RAX del frame porque, si esta CPU se va a ociosa, no vuelve al stub.
pub fn migrate_if_outside_mask(current_rsp: u64, saved_cs: u64, result: u64) -> u64 {
    unsafe {
        let cur = current_strict();
        if cur.is_null() || (*cur).state != ProcessState::Running || !outside_its_mask(cur) { return 0; }
        core::ptr::write_unaligned((current_rsp as usize + crate::process::signals::FRAME_RAX) as *mut u64, result);
    }
    schedule_from_syscall(current_rsp, saved_cs)
}

pub fn set_affinity(pid: u64, mask: u64) -> Result<(), i32> {
    let guard = PROCESS_TABLE.lock();
    let target_pid = if pid == 0 {
        guard.current_process_ref().map(|p| p.pid).ok_or(-3)?
    } else {
        pid
    };
    for p in &guard.processes {
        unsafe {
            let proc = p.as_ptr() as *mut Process;
            if (*proc).pid == target_pid && (*proc).state != ProcessState::Dead {
                // [2.2.0] Sin la CPU 0 no podría correr en ningún sitio (como una
                // máscara fuera del cpuset en Linux): -EINVAL y no se toca.
                if bsp_only(&*proc) && mask & 1 == 0 { return Err(-22); }
                (*proc).affinity_mask = mask;
                return Ok(());
            }
        }
    }
    Err(-3) // -ESRCH
}

// [T-157, RFC-0004] Seleccion de objetivos de getpriority/setpriority con
// la semantica de Linux segun `which`:
//   PRIO_PROCESS (0): who es un pid (0 = el proceso llamador);
//   PRIO_PGRP (1):    who es un pgid (0 = el del llamador);
//   PRIO_USER (2):    who es un uid (0 = el euid del llamador) y casa con el
//                     uid real o el efectivo del proceso.
// Antes PRIO_PGRP y PRIO_USER ignoraban `which` y caian al camino de un
// solo pid, asi que pedian el nice de un pid numericamente igual al uid/pgid.
fn priority_matches(which: i32, who: u64, cur_pid: u64, cur_pgid: u64, cur_euid: u32,
                    pid: u64, pgid: u64, uid: u32, euid: u32) -> bool {
    match which {
        0 => pid == if who == 0 { cur_pid } else { who },
        1 => pgid == if who == 0 { cur_pgid } else { who },
        _ => {
            let w = if who == 0 { cur_euid as u64 } else { who };
            uid as u64 == w || euid as u64 == w
        }
    }
}

pub fn getpriority(which: i32, who: u64) -> Result<i32, i32> {
    if which < 0 || which > 2 { return Err(-22); }
    let guard = PROCESS_TABLE.lock();
    let cur = guard.current_process_ref().ok_or(-3)?;
    let (cur_pid, cur_pgid, cur_euid) = (cur.pid, cur.pgid, cur.euid);
    // Como en Linux: el nice mas bajo (mayor prioridad) entre los que casan.
    let mut best: Option<i32> = None;
    for p in &guard.processes {
        // SAFETY: con PROCESS_TABLE bloqueado la tabla no cambia y los
        // `Process` almacenados no se mueven (el vec guarda punteros a
        // asignaciones fijas); solo se leen pid/pgid/uid/euid/niceness de
        // procesos no muertos, nunca se escribe.
        unsafe {
            let proc = p.as_ptr() as *const Process;
            if (*proc).state == ProcessState::Dead { continue; }
            if priority_matches(which, who, cur_pid, cur_pgid, cur_euid,
                                (*proc).pid, (*proc).pgid, (*proc).uid, (*proc).euid) {
                best = Some(match best {
                    Some(b) => b.min((*proc).niceness),
                    None => (*proc).niceness,
                });
            }
        }
    }
    best.ok_or(-3) // -ESRCH: ningun proceso casa con el criterio
}

pub fn setpriority(which: i32, who: u64, prio: i32) -> Result<(), i32> {
    if which < 0 || which > 2 { return Err(-22); }
    if prio < -20 || prio > 19 {
        return Err(-22); // -EINVAL
    }
    let guard = PROCESS_TABLE.lock();
    let cur = guard.current_process_ref().ok_or(-3)?;
    let (cur_pid, cur_pgid, cur_uid, cur_euid) = (cur.pid, cur.pgid, cur.uid, cur.euid);
    let mut matched = false;
    let mut denied = false;

    for p in &guard.processes {
        // SAFETY: igual que en getpriority, con la tabla bloqueada y sin
        // mover procesos; aqui solo se escribe `niceness` tras comprobar el
        // permiso contra uid/euid leidos bajo el mismo cerrojo.
        unsafe {
            let proc = p.as_ptr() as *mut Process;
            if (*proc).state == ProcessState::Dead { continue; }
            if !priority_matches(which, who, cur_pid, cur_pgid, cur_euid,
                                 (*proc).pid, (*proc).pgid, (*proc).uid, (*proc).euid) {
                continue;
            }
            matched = true;
            // [T-157] Sin root, solo procesos del mismo usuario: cruce
            // uid/euid completo (real o efectivo del llamador contra real o
            // efectivo del objetivo). Bajar el nice (subir la prioridad)
            // sigue siendo solo de root, como en Linux. Si un proceso se
            // deniega se sigue con los demas y el error se devuelve al
            // final, igual que `set_one_prio` en el nucleo de Linux.
            let is_root = cur_euid == 0;
            let same_user = cur_uid == (*proc).uid || cur_uid == (*proc).euid
                || cur_euid == (*proc).uid || cur_euid == (*proc).euid;
            if !is_root && !same_user { denied = true; continue; }
            if !is_root && prio < (*proc).niceness { denied = true; continue; }
            (*proc).niceness = prio;
        }
    }
    if !matched { return Err(-3); } // -ESRCH
    if denied { return Err(-1); }   // -EPERM
    Ok(())
}
