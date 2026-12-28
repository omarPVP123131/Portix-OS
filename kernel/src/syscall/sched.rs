//! Planificación: ceder la CPU, dormir, políticas, prioridades, afinidad y prioridad de E/S.
//!
//! Separado de `syscall/mod.rs` sin cambios en el código (T-076).

use super::*;

// ── Scheduler helpers ────────────────────────────────────────────────────

pub(super) fn saved_r9_from_rsp(current_rsp: u64) -> u64 {
    if current_rsp < 0x1000 { return 0; }
    // SAFETY: `current_rsp` es el marco guardado del proceso en curso en su pila del núcleo (lo
    // pasa el despachador de syscalls o `isr.asm`): KERNEL_FRAME_SIZE bytes vivos mientras dura
    // la llamada, y `FRAME_R9` cae dentro. `read_unaligned`: el stub no promete alineamiento.
    unsafe { core::ptr::read_unaligned((current_rsp as usize + crate::process::signals::FRAME_R9) as *const u64) }
}

/// CS guardado en el marco de la syscall (256 B de XMM + 15 GPR + RIP = +384).
/// [T-224] Sin marco (`current_rsp` < 0x1000, llamadas internas) da 0, un CS de
/// ring 0: antes leía de la dirección `current_rsp + 384` igualmente.
pub(super) fn saved_cs_from_rsp(current_rsp: u64) -> u64 {
    if current_rsp < 0x1000 { return 0; }
    // SAFETY: `current_rsp` es el marco guardado del proceso en curso en su pila del núcleo (lo
    // pasa el despachador de syscalls o `isr.asm`): KERNEL_FRAME_SIZE bytes vivos mientras dura
    // la llamada, y `FRAME_CS` cae dentro. `read_unaligned`: el stub no promete alineamiento.
    unsafe { core::ptr::read_unaligned((current_rsp as usize + crate::process::signals::FRAME_CS) as *const u64) }
}

pub(super) fn sys_yield_switch(current_rsp: u64) -> u64 {
    exhaust_current_slice();
    let cs = saved_cs_from_rsp(current_rsp);
    process::schedule_from_syscall(current_rsp, cs)
}

// [B / T-015] Contabilidad de los sueños, para poder afirmar o desmentir
// «el proceso se despertó antes de tiempo» sin depender de la consola.
// `cortos` = el bucle terminó con el plazo aún sin vencer y sin señal que lo
// justifique: eso es un retorno temprano de verdad, y es la forma que tendría
// un `nanosleep` que no duerme lo pedido.
pub static SLEEPS: core::sync::atomic::AtomicU64 = core::sync::atomic::AtomicU64::new(0);
pub static SHORT_SLEEPS: core::sync::atomic::AtomicU64 = core::sync::atomic::AtomicU64::new(0);
pub static SLEEPS_WITH_SIGNAL: core::sync::atomic::AtomicU64 = core::sync::atomic::AtomicU64::new(0);
pub static SLEEPS_WITH_SWITCH: core::sync::atomic::AtomicU64 = core::sync::atomic::AtomicU64::new(0);
pub static SLEEP_WORST_DEFICIT: core::sync::atomic::AtomicU64 = core::sync::atomic::AtomicU64::new(0);
static SLEEP_NOTICE: core::sync::atomic::AtomicU32 = core::sync::atomic::AtomicU32::new(0);

pub(super) fn sys_sleep_switch(ticks: u64, current_rsp: u64) -> u64 {
    {
        use core::sync::atomic::Ordering as O;
        SLEEPS.fetch_add(1, O::Relaxed);
    }
    serial::write_str("[R3] SYS_SLEEP ");
    serial::write_usize(ticks as usize);
    serial::write_str(" ticks\n");
    let now = crate::time::pit::ticks();
    let mut target = now.wrapping_add(ticks); // [T-156] mutable: el barrido de pared puede desplazarlo
    if let Some(proc) = process::current_process() {
        proc.sleep_until = target;
        proc.state = process::ProcessState::Blocked;
    }
    exhaust_current_slice();
    let cs = saved_cs_from_rsp(current_rsp);
    let new_rsp = process::schedule_from_syscall(current_rsp, cs);
    if new_rsp == 0 {
        // [2.2.0] Nadie más puede correr: el proceso espera aquí con `hlt` en vez
        // de ceder la CPU. Para `ctxt` de /proc/stat es lo mismo que en Linux
        // pasar a la tarea ociosa y volver: dos cambios de contexto.
        let mut expected_value = false;
        while crate::time::pit::ticks() < target {
            expected_value = true;
            // [CONTROL DE TRABAJOS] señal pendiente (^C/^Z/kill) → el sueño termina ya.
            // SAFETY: `current_raw` da null (comprobado) o la ranura del proceso en curso de esta CPU,
            // que nadie más mueve ni libera mientras corre (ver `current_raw`). Solo se leen campos.
            unsafe {
                let cur = process::current_raw();
                // [T-156] El barrido de pared pudo desplazar el plazo dormido
                // (salto de la hora): se resincroniza el objetivo local, o el
                // bucle dormiría el plazo monotónico viejo.
                if !cur.is_null() && (*cur).sleep_until != 0 && (*cur).sleep_until != target {
                    target = (*cur).sleep_until;
                }
                // Sólo una señal NO bloqueada corta el sueño (POSIX): antes cualquier
                // pendiente lo cortaba, p. ej. la de un temporizador con la señal bloqueada.
                if !cur.is_null() && (((*cur).sig_pending & !(*cur).sig_blocked) != 0 || (*cur).sleep_until == 0) { break; }
            }
            // [RED EN REPOSO] Si nadie más corre, la pila de red sigue viva: se
            // acusan datos, corren los RTO y la ventana anunciada refleja el búfer
            // real aunque el único proceso esté dormido (antes los paquetes se
            // quedaban en el anillo del e1000 hasta la siguiente llamada de red).
            crate::net::poll();
            // [T-025 E3d] Soltar el cerrojo grande mientras se duerme: antes un
            // hilo dormido en un AP retenía el CGN 200 ms y su lider, en el BSP,
            // no podia ni hacer `exit` (T-005 "pthread_exit en main" con SMP).
            process::wait_hlt_preemptible();
        }
        if expected_value {
            process::cpu_stats::context_switch();
            process::cpu_stats::context_switch();
            process::count_cpu_leave(true); // y uno voluntario del que duerme
        }
        // [B / T-015] ¿Salió antes de tiempo? Se mira el reloj, no la intención.
        let end = crate::time::pit::ticks();
        // SAFETY: `current_raw` da null (comprobado) o la ranura del proceso en curso de esta CPU,
        // que nadie más mueve ni libera mientras corre (ver `current_raw`). Solo se leen campos.
        let with_signal = unsafe {
            let cur = process::current_raw();
            !cur.is_null() && ((*cur).sig_pending & !(*cur).sig_blocked) != 0
        };
        if end < target && !with_signal {
            use core::sync::atomic::Ordering as O;
            let deficit = target - end;
            SHORT_SLEEPS.fetch_add(1, O::Relaxed);
            if deficit > SLEEP_WORST_DEFICIT.load(O::Relaxed) { SLEEP_WORST_DEFICIT.store(deficit, O::Relaxed); }
            if SLEEP_NOTICE.fetch_add(1, O::Relaxed) < 20 {
                serial::write_str("[SHORT-SLEEP] pid=");
                serial::write_usize(process::current_pid() as usize);
                serial::write_str(" pedido=");
                serial::write_usize(ticks as usize);
                serial::write_str(" faltaron=");
                serial::write_usize(deficit as usize);
                serial::write_str(" ticks\n");
            }
        } else if with_signal {
            use core::sync::atomic::Ordering as O;
            SLEEPS_WITH_SIGNAL.fetch_add(1, O::Relaxed);
        }
        // SAFETY: `current_raw` da null (comprobado) o la ranura del proceso en curso de esta CPU,
        // que nadie más mueve ni libera mientras corre (ver `current_raw`).
        unsafe {
            let cur = process::current_raw();
            if !cur.is_null() {
                (*cur).state = process::ProcessState::Running;
                (*cur).sleep_until = 0;
            }
        }
        return 0;
    }
    {
        use core::sync::atomic::Ordering as O;
        SLEEPS_WITH_SWITCH.fetch_add(1, O::Relaxed);
    }
    new_rsp
}

pub(super) fn sys_sched_yield(current_rsp: u64) -> u64 {
    // [2.2.0] Como Linux: cede la CPU si hay otro proceso listo. Antes sólo
    // cedía cuando la rodaja ya estaba agotada (una de cada ~10 llamadas).
    exhaust_current_slice();
    let cs = saved_cs_from_rsp(current_rsp);
    process::schedule_from_syscall(current_rsp, cs)
}

// [T-103] Planificación honesta. Portix tiene una sola política, SCHED_OTHER
// (reparto por turnos con nice; que el nice pese en el reparto es T-155). Las
// políticas de Linux que aquí no existen (FIFO, RR, BATCH, IDLE, DEADLINE) dan
// -EPERM, como un Linux sin tiempo real asignado; un número desconocido,
// -EINVAL. Antes se aceptaban y no pasaba nada.
const SCHED_OTHER: i32 = 0;
fn is_unsupported_policy(p: i32) -> bool { matches!(p, 1 | 2 | 3 | 5 | 6) }

/// Proceso objetivo de las sched_*: pid 0 = el actual. Devuelve (pid, uid, euid).
fn sched_target(pid: i64) -> Result<(u64, u32, u32), i64> {
    if pid < 0 { return Err(-22); } // -EINVAL
    let pid = if pid == 0 {
        match process::current_process() { Some(p) => p.pid, None => return Err(-3) }
    } else { pid as u64 };
    match process::process_by_pid(pid) {
        Some(p) => Ok((p.pid, p.uid as u32, p.euid as u32)),
        None => Err(-3), // -ESRCH
    }
}

/// Regla de Linux para cambiar la planificación de otro proceso: root o el
/// mismo usuario (euid propio = uid o euid del objetivo). Cerrada sin proceso.
fn can_schedule(uid: u32, euid: u32) -> bool {
    process::current_process()
        .map(|p| p.euid == 0 || p.euid as u32 == uid || p.euid as u32 == euid)
        .unwrap_or(false)
}

pub(super) fn sys_sched_getparam(pid: u64, param_ptr: usize) -> i64 {
    if (pid as i64) < 0 || param_ptr == 0 {
        return -22; // -EINVAL
    }
    if let Err(e) = sched_target(pid as i64) { return e; }
    if !verify_user_buffer(param_ptr, 4) {
        return -14; // -EFAULT
    }
    // SCHED_OTHER no tiene prioridad estática: siempre 0 (verdad, no relleno).
    if paging::copy_to_user(param_ptr, &0i32.to_ne_bytes()).is_err() {
        return -14;
    }
    0
}

/// [T-103] Con SCHED_OTHER la única prioridad estática válida es 0 (Linux).
pub(super) fn sys_sched_setparam(pid: u64, param_ptr: usize) -> i64 {
    sched_set(pid as i64, SCHED_OTHER, param_ptr)
}

fn sched_set(pid: i64, policy: i32, param_ptr: usize) -> i64 {
    if pid < 0 || param_ptr == 0 {
        return -22; // -EINVAL
    }
    if !verify_user_buffer(param_ptr, 4) {
        return -14; // -EFAULT
    }
    let mut pbuf = [0u8; 4];
    if paging::copy_from_user(&mut pbuf, param_ptr, 4).is_err() {
        return -14;
    }
    let prio = i32::from_ne_bytes(pbuf);
    let (_, uid, euid) = match sched_target(pid) { Ok(t) => t, Err(e) => return e };
    if policy == SCHED_OTHER {
        if prio != 0 { return -22; } // -EINVAL
    } else if is_unsupported_policy(policy) {
        return -1; // -EPERM
    } else {
        return -22; // -EINVAL
    }
    if !can_schedule(uid, euid) {
        return -1; // -EPERM
    }
    // SCHED_OTHER ya es la política de todo proceso: no hay nada que cambiar.
    0
}

pub(super) fn sys_sched_getscheduler(pid: u64) -> i64 {
    match sched_target(pid as i64) {
        Ok(_) => SCHED_OTHER as i64, // la única política que existe
        Err(e) => e,
    }
}

pub(super) fn sys_sched_setscheduler(pid: u64, policy: i32, param_ptr: usize) -> i64 {
    sched_set(pid as i64, policy, param_ptr)
}

pub(super) fn sys_sched_get_priority_max(policy: i32) -> i64 {
    // Constantes por definición (Linux da lo mismo, haya o no permiso).
    match policy {
        0 | 3 | 5 | 6 => 0, // OTHER, BATCH, IDLE, DEADLINE
        1 | 2 => 99,        // FIFO, RR
        _ => -22,           // -EINVAL
    }
}

pub(super) fn sys_sched_get_priority_min(policy: i32) -> i64 {
    match policy {
        0 | 3 | 5 | 6 => 0,
        1 | 2 => 1,
        _ => -22,
    }
}

pub(super) fn sys_getcpu(cpu_ptr: usize, node_ptr: usize, tcache_ptr: usize) -> i64 {
    let _ = tcache_ptr;
    if cpu_ptr != 0 {
        if !verify_user_buffer(cpu_ptr, 4) { return -14; }
        // [T-025 E3c] índice lógico real de la CPU que ejecuta esta syscall.
        let cpu = crate::arch::percpu::current_index() as u32;
        if paging::copy_to_user(cpu_ptr, &cpu.to_ne_bytes()).is_err() { return -14; }
    }
    if node_ptr != 0 {
        if !verify_user_buffer(node_ptr, 4) { return -14; }
        if paging::copy_to_user(node_ptr, &0u32.to_ne_bytes()).is_err() { return -14; }
    }
    0
}

pub(super) fn sys_sched_setaffinity(pid: i64, cpusetsize: usize, mask_ptr: usize) -> i32 {
    if cpusetsize < 8 { return -22; }
    if !verify_user_buffer(mask_ptr, cpusetsize) { return -14; }
    if pid < 0 { return -22; }
    let mut mask_bytes = [0u8; 8];
    if paging::copy_from_user(&mut mask_bytes, mask_ptr, 8).is_err() {
        return -14;
    }
    let mask = u64::from_ne_bytes(mask_bytes);
    if mask == 0 { return -22; } // Al menos un núcleo debe estar asignado
    // [CICLO 47-b] POSIX/Linux: EINVAL si la mascara no intersecta con las CPUs
    // en linea (antes se aceptaba cualquier bit, incluso de CPUs inexistentes).
    let ncpu = crate::arch::smp::cpu_count().clamp(1, 64);
    let online: u64 = if ncpu >= 64 { u64::MAX } else { (1u64 << ncpu) - 1 };
    if mask & online == 0 { return -22; }
    let target_value = if pid == 0 { process::current_pid() } else { pid as u64 };
    // [T-163, RFC-0025] Como Linux (check_same_owner): root o el mismo usuario.
    if pid != 0 {
        match sched_target(pid) {
            Ok((_, uid, euid)) => if !can_schedule(uid, euid) { return -1; }, // -EPERM
            Err(e) => return e as i32,
        }
    }
    if let Err(e) = process::set_affinity(pid as u64, mask & online) { return e; }
    // [2.2.0] Como Linux, al volver la tarea ya no corre en una CPU que la
    // máscara excluye. La propia se va en el punto seguro del final de esta
    // syscall; otra que corre en una CPU excluida cede la CPU en su próximo
    // tick o al acabar su syscall: se la espera (hasta 50 ms).
    if target_value != process::current_pid() {
        let end = crate::time::pit::ticks() + 5;
        loop {
            match crate::arch::percpu::cpu_of_pid(target_value) {
                Some(c) if (mask & online) & (1u64 << (c as u64 & 63)) == 0 => {}
                _ => break,
            }
            if crate::time::pit::ticks() >= end { break; }
            process::wait_hlt_preemptible();
        }
    }
    0
}

pub(super) fn sys_sched_getaffinity(pid: i64, cpusetsize: usize, mask_ptr: usize) -> i32 {
    if cpusetsize < 8 { return -22; }
    if !verify_user_buffer(mask_ptr, cpusetsize) { return -14; }
    if pid < 0 { return -22; }
    let mask = match process::get_affinity(pid as u64) {
        // [T-025 E3c] 0 = "cualquier CPU": se presenta como la máscara de las
        // CPUs planificables reales (1 bit por núcleo de `cpu_count()`).
        Some(0) => { let n = crate::arch::smp::cpu_count().min(63); (1u64 << n) - 1 }
        Some(m) => m,
        None => return -3, // -ESRCH
    };
    if paging::copy_to_user(mask_ptr, &mask.to_ne_bytes()).is_err() {
        return -14;
    }
    8
}

/// [T-103] Datos reales: SCHED_OTHER y el nice del proceso (antes, ceros).
pub(super) fn sys_sched_getattr(pid: i32, attr_ptr: usize, size: u32, flags: u32) -> i32 {
    let tam = core::mem::size_of::<SchedAttr>() as u32;
    if attr_ptr == 0 || pid < 0 || flags != 0 || size < tam || size as usize > PAGE_SIZE {
        return -22; // -EINVAL
    }
    let (target_value, _, _) = match sched_target(pid as i64) { Ok(t) => t, Err(e) => return e as i32 };
    let nice = match process::getpriority(0, target_value) { Ok(n) => n, Err(e) => return e };
    if !verify_user_buffer(attr_ptr, tam as usize) {
        return -14; // -EFAULT
    }
    let attr = SchedAttr {
        size: tam,
        sched_policy: SCHED_OTHER as u32,
        sched_flags: 0,
        sched_nice: nice,
        sched_priority: 0,
        sched_runtime: 0,
        sched_deadline: 0,
        sched_period: 0,
    };
    if paging::copy_to_user(attr_ptr, crate::mem::plain::as_bytes(&attr)).is_err() {
        return -14;
    }
    0
}

/// [T-103] SCHED_OTHER con su nice se aplica de verdad (vía `setpriority`);
/// SCHED_FLAG_KEEP_POLICY (0x08) y SCHED_FLAG_KEEP_PARAMS (0x10) se respetan; el
/// resto de banderas (reset-on-fork, reclaim, util-clamp) no existen: -EINVAL.
pub(super) fn sys_sched_setattr(pid: i32, attr_ptr: usize, flags: u32) -> i32 {
    const KEEP_POLICY: u64 = 0x08;
    const KEEP_PARAMS: u64 = 0x10;
    if attr_ptr == 0 || pid < 0 || flags != 0 {
        return -22; // -EINVAL
    }
    let tam = core::mem::size_of::<SchedAttr>();
    if !verify_user_buffer(attr_ptr, tam) {
        return -14; // -EFAULT
    }
    let mut attr_bytes = [0u8; core::mem::size_of::<SchedAttr>()];
    if paging::copy_from_user(&mut attr_bytes, attr_ptr, tam).is_err() {
        return -14;
    }
    let Some(attr) = crate::mem::plain::read_from::<SchedAttr>(&attr_bytes) else { return -14 };
    if attr.size != 0 && (attr.size as usize) < tam {
        return -7; // -E2BIG, como Linux con un tamaño menor que la versión 0
    }
    let (target_value, uid, euid) = match sched_target(pid as i64) { Ok(t) => t, Err(e) => return e as i32 };
    if attr.sched_flags & !(KEEP_POLICY | KEEP_PARAMS) != 0 {
        return -22;
    }
    if attr.sched_flags & KEEP_POLICY == 0 {
        let policy = attr.sched_policy as i32;
        if is_unsupported_policy(policy) { return -1; } // -EPERM
        if policy != SCHED_OTHER { return -22; }
    }
    if attr.sched_priority != 0 {
        return -22;
    }
    let changes_nice = attr.sched_flags & KEEP_PARAMS == 0;
    if changes_nice && !(-20..=19).contains(&attr.sched_nice) {
        return -22;
    }
    if !can_schedule(uid, euid) {
        return -1; // -EPERM
    }
    if changes_nice {
        if let Err(e) = process::setpriority(0, target_value, attr.sched_nice) {
            return e;
        }
    }
    0
}

/// [2.2.0] ioprio efectivo: el fijado o, sin fijar, IOPRIO_DEFAULT de Linux
/// (clase BE, nivel 4 = 16388).
fn effective_ioprio(p: &process::Process) -> i32 {
    if p.ioprio != 0 { p.ioprio as i32 } else { (2 << 13) | 4 }
}

/// Aplica `f` a los procesos que designan (which, who) de ioprio_*; devuelve
/// cuántos. which: 1 = proceso/hilo, 2 = grupo de procesos, 3 = usuario.
fn ioprio_for_each(which: i32, who: i32, mut f: impl FnMut(&mut process::Process)) -> Result<usize, i32> {
    if !(1..=3).contains(&which) { return Err(-22); }
    if who < 0 { return Err(-3); } // -ESRCH
    let (yo, pgid, uid) = match process::current_process() { Some(p) => (p.pid, p.pgid, p.uid), None => return Err(-3) };
    let target_value = if who == 0 { match which { 1 => yo, 2 => pgid, _ => uid as u64 } } else { who as u64 };
    let guard = process::PROCESS_TABLE.lock();
    let mut n = 0;
    for q in guard.processes.iter() {
        let qp = q.as_ptr() as *mut process::Process;
        // SAFETY: `qp` es una ranura de la tabla estática, recorrida con su cerrojo tomado; ningún
        // proceso se crea ni se libera mientras tanto. Los llamadores leen `ioprio`, `niceness` y `uid`
        // y solo escriben `ioprio`; quien cambia esos campos (setuid, setpriority, ioprio_set) es otra
        // syscall, que también lleva el cerrojo grande que esta tiene: no se pisan.
        unsafe {
            if (*qp).state == process::ProcessState::Dead || (*qp).pid == 0 { continue; }
            let ok = match which { 1 => (*qp).pid == target_value, 2 => (*qp).pgid == target_value, _ => (*qp).uid as u64 == target_value };
            if ok { f(&mut *qp); n += 1; }
        }
    }
    if n == 0 { Err(-3) } else { Ok(n) }
}

pub(super) fn sys_ioprio_get(which: i32, who: i32) -> i32 {
    // [2.2.0] Real (antes, 16388 fijo): con varios procesos, el de más prioridad
    // (clase menor, salvo NONE; y nivel menor).
    let mut best: Option<i32> = None;
    let key = |v: i32| { let c = v >> 13; ((if c == 0 { 2 } else { c }), v & 0x1fff) };
    match ioprio_for_each(which, who, |p| {
        let v = effective_ioprio(p);
        if best.map_or(true, |m| key(v) < key(m)) { best = Some(v); }
    }) {
        Ok(_) => best.unwrap_or(2 << 13 | 4),
        Err(e) => e,
    }
}

pub(super) fn sys_ioprio_set(which: i32, who: i32, ioprio: i32) -> i32 {
    // [2.2.0] Se guarda por proceso (antes devolvía 0 sin guardar nada).
    if !(0..=0x7fff).contains(&ioprio) { return -22; }
    let (class, level) = (ioprio >> 13, ioprio & 0x1fff);
    match class {
        0 => if level != 0 { return -22; },               // NONE: sin nivel
        1 | 2 => if level >= 8 { return -22; },           // RT / BE: niveles 0-7
        3 => {}                                           // IDLE
        _ => return -22,
    }
    if class == 1 {
        // RT exige privilegios (CAP_SYS_ADMIN / CAP_SYS_NICE): root.
        let euid = process::current_process().map(|p| p.euid).unwrap_or(1);
        if euid != 0 { return -1; } // -EPERM
    }
    // [T-163, RFC-0025] Como Linux (set_task_ioprio): sin root, cada objetivo
    // debe tener por uid el uid o el euid propio; si alguno no, EPERM y no se
    // cambia ninguno.
    let (mi_uid, mi_euid) = process::current_process()
        .map(|p| (p.uid as u32, p.euid as u32))
        .unwrap_or((u32::MAX, u32::MAX));
    if mi_euid != 0 {
        let mut foreign = false;
        if let Err(e) = ioprio_for_each(which, who, |p| {
            let u = p.uid as u32;
            if u != mi_uid && u != mi_euid { foreign = true; }
        }) { return e; }
        if foreign { return -1; } // -EPERM
    }
    match ioprio_for_each(which, who, |p| p.ioprio = ioprio as u16) {
        Ok(_) => 0,
        Err(e) => e,
    }
}

/// [T-103] El cuanto real del planificador (TIME_SLICE ticks = 100 ms; antes
/// decía 10 ms). Linux también informa el turno para SCHED_OTHER.
pub(super) fn sys_sched_rr_get_interval(pid: i32, interval_ptr: usize) -> i32 {
    if let Err(e) = sched_target(pid as i64) {
        return e as i32;
    }
    if interval_ptr == 0 || !verify_user_buffer(interval_ptr, 16) {
        return -14; // -EFAULT
    }
    let ns = process::TIME_SLICE * crate::time::pit::NS_PER_TICK;
    let ts = [(ns / 1_000_000_000) as i64, (ns % 1_000_000_000) as i64];
    let bytes = crate::mem::plain::as_bytes(&ts);
    if paging::copy_to_user(interval_ptr, bytes).is_err() {
        return -14;
    }
    0
}
