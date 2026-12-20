//! Recogida de hijos: zombis, `init` como padre de los huérfanos y subreaper.
//!
//! Separado de `process/mod.rs` en T-261, sin cambiar lo que hace.

use super::*;

pub fn find_zombie_child(parent_pid: u64, target_pid: i64, caller_pgid: u64) -> (bool, Option<(u64, i32)>) {
    let guard = PROCESS_TABLE.lock();
    let mut has_children = false;
    for p in &guard.processes {
        unsafe {
            let proc = p.as_ptr();
            if (*proc).ppid == parent_pid && (*proc).state != ProcessState::Dead {
                let matches = if target_pid == -1 {
                    true
                } else if target_pid == 0 {
                    (*proc).pgid == caller_pgid
                } else if target_pid < -1 {
                    (*proc).pgid == (-target_pid) as u64
                } else {
                    target_pid as u64 == (*proc).pid
                };

                if matches {
                    has_children = true;
                    if (*proc).state == ProcessState::Zombie {
                        return (true, Some(((*proc).pid, (*proc).wait_status())));
                    }
                }
            }
        }
    }
    (has_children, None)
}

/// [T-166] Pid del proceso que adopta a los huérfanos (como en Linux).
pub const INIT_PID: u64 = 1;

/// [T-166] `/bin/init` corre como pid 1 de verdad y recoge a los huérfanos que
/// se le reasignan. Lo marca `rust_main` al dejarlo listo; sin él (modo
/// degradado, o `/bin/sh` de respaldo como pid 1, que sigue sin ejecutarse)
/// los huérfanos pasan a `ppid` 0 y se recogen solos, como desde T-190.
static INIT_ADOPTS_ORPHANS: core::sync::atomic::AtomicBool = core::sync::atomic::AtomicBool::new(false);

/// [T-112 L2] ¿`/bin/init` corre como pid 1 de verdad? Entonces también lo puede tomar un AP
/// (`scheduler::pick_next_ready`): abre el escritorio al arrancar y lo vuelve a abrir si muere, y
/// la consola ociosa del BSP no ejecuta procesos (antes init sólo corría cuando el BSP ejecutaba
/// alguna orden `run`).
pub fn init_corre() -> bool {
    INIT_ADOPTS_ORPHANS.load(core::sync::atomic::Ordering::SeqCst)
}

/// [T-166] Llamada una vez al arrancar, con el pid 1 ya creado y `Ready`.
pub fn mark_init_adopts_orphans() {
    INIT_ADOPTS_ORPHANS.store(true, core::sync::atomic::Ordering::SeqCst);
}

/// [T-190, T-166, RFC-0025] Los hijos de `pid`, que muere, pasan a otro padre.
/// Antes de T-190 nadie los adoptaba: el `ppid` seguía apuntando al muerto y el
/// hijo que terminaba después se quedaba Zombie para siempre. Desde T-166 los
/// adopta el pid 1 (`/bin/init`), como en Linux: `getppid` devuelve 1 (los
/// demonios que vigilan `getppid() == 1` para saber que su padre murió
/// funcionan), los vivos que salen después quedan Zombie con su SIGCHLD para
/// init, y los que ya eran Zombie se le pasan con un SIGCHLD; init los recoge
/// con `waitpid` (`userland/bin/init`). Si init no corre (ver
/// `INIT_ADOPTS_ORPHANS`) o el que muere es el propio pid 1, se sigue como en
/// T-190: los vivos pasan a `ppid` 0 y el trampolín de salida los recoge solos,
/// y los Zombie se recogen aquí mismo. Los DETENIDOS reciben SIGHUP y SIGCONT
/// (POSIX, grupo huérfano con miembros parados) para no quedarse congelados.
/// [T-208] Si un antepasado pidió `PR_SET_CHILD_SUBREAPER`, el más cercano
/// vivo los adopta en lugar del pid 1 (ver `orphan_reaper`), aunque init no corra.
/// Requiere el BKL, que serializa esto con los trampolines de los hijos: o el
/// hijo ya publicó su Zombie y se trata aquí, o leerá el `ppid` nuevo.
pub fn recoger_huerfanos(pid: u64) {
    if pid == 0 { return; }
    assert!(crate::arch::bkl::soy_dueno(), "recoger_huerfanos requires BKL");
    loop {
        let mut zombies = [(0u64, 0i32); 16];
        let mut stopped = [0u64; 8];
        let (mut zombie_count, mut stopped_count, mut more_left) = (0usize, 0usize, false);
        {
            let guard = PROCESS_TABLE.lock();
            let reaper = orphan_reaper(&guard, pid);
            let mut adopted_zombies = 0usize;
            for slot in &guard.processes {
                let child = slot.as_ptr() as *mut Process;
                // SAFETY: ranura estática de la tabla, con el cerrojo tomado.
                unsafe {
                    if (*child).ppid != pid || (*child).pid == 0 || (*child).pid == pid
                        || (*child).state == ProcessState::Dead || (*child).exec_estacionado { continue; }
                    if (*child).state == ProcessState::Zombie {
                        // Un trazador vivo distinto todavía puede recogerlo él.
                        let other_tracer = (*child).ptrace_traced && (*child).ptrace_tracer != pid
                            && (*child).ptrace_tracer != 0;
                        if !reaper.is_null() {
                            adopted_zombies += 1;
                        } else if !other_tracer {
                            if zombie_count == zombies.len() { more_left = true; continue; }
                            zombies[zombie_count] = ((*child).pid, (*child).wait_status());
                            zombie_count += 1;
                        }
                    } else if (*child).state == ProcessState::Stopped && stopped_count < stopped.len() {
                        stopped[stopped_count] = (*child).pid;
                        stopped_count += 1;
                    }
                    (*child).ppid = if reaper.is_null() { 0 } else { (*reaper).pid };
                }
            }
            // SAFETY: `reaper` apunta a una ranura estática de la tabla, que sigue tomada.
            if adopted_zombies > 0 { unsafe { notify_parent_of_zombie(reaper); } }
        }
        for &(zombie_pid, status) in &zombies[..zombie_count] {
            { let _line = crate::drivers::serial::process_line_block();
                serial::write_str("[T-190] huerfano Zombie PID ");
                serial::write_usize(zombie_pid as usize);
                serial::write_str(" recogido al morir su padre\n");
            }
            process_exit(zombie_pid, status);
        }
        for &stopped_pid in &stopped[..stopped_count] {
            { let _line = crate::drivers::serial::bloque(); // [2.2.0] una sola linea en la serie
                crate::drivers::serial::write_str("[JOB] proceso detenido huerfano PID ");
                crate::drivers::serial::write_usize(stopped_pid as usize);
                crate::drivers::serial::write_str(" -> SIGHUP + SIGCONT\n");
            }
            signals::raise_for_pid(stopped_pid, signals::SIGHUP);
            signals::raise_for_pid(stopped_pid, signals::SIGCONT);
        }
        if !more_left { break; }
    }
}

/// [T-166, T-208] Ranura del proceso que adopta a los huérfanos de `dying`:
/// el subreaper vivo más cercano entre sus antepasados (`find_new_reaper` de
/// Linux) o, si no hay, el pid 1; nula si tampoco (init no corre, ya no vive,
/// o el que muere es él).
fn orphan_reaper(table: &ProcessTable, dying: u64) -> *mut Process {
    let subreaper = nearest_subreaper(table, dying);
    if !subreaper.is_null() {
        return subreaper;
    }
    if dying == INIT_PID || !INIT_ADOPTS_ORPHANS.load(core::sync::atomic::Ordering::SeqCst) {
        return core::ptr::null_mut();
    }
    for slot in &table.processes {
        let p = slot.as_ptr() as *mut Process;
        // SAFETY: ranura estática de la tabla, leída con el cerrojo tomado por el llamador.
        let alive = unsafe {
            (*p).pid == INIT_PID && !matches!((*p).state, ProcessState::Zombie | ProcessState::Dead)
        };
        if alive { return p; }
    }
    core::ptr::null_mut()
}

/// [T-208] Ranura de `pid` en la tabla (nula si no está).
fn slot_of_pid(table: &ProcessTable, pid: u64) -> *mut Process {
    for slot in &table.processes {
        let p = slot.as_ptr() as *mut Process;
        // SAFETY: ranura estática de la tabla, leída con el cerrojo tomado por el llamador.
        if unsafe { (*p).pid == pid && (*p).state != ProcessState::Dead } {
            return p;
        }
    }
    core::ptr::null_mut()
}

/// [T-208] El antepasado vivo más cercano de `dying` cuyo grupo pidió
/// `PR_SET_CHILD_SUBREAPER`; nula si ninguno lo hizo antes de llegar al pid 1.
fn nearest_subreaper(table: &ProcessTable, dying: u64) -> *mut Process {
    let dying_slot = slot_of_pid(table, dying);
    if dying_slot.is_null() {
        return core::ptr::null_mut();
    }
    // SAFETY: ranura estática de la tabla, con el cerrojo tomado por el llamador.
    let mut ancestor = unsafe { (*dying_slot).ppid };
    // El tope corta un ciclo de `ppid` que no debería existir.
    for _ in 0..table.processes.len() {
        if ancestor == 0 || ancestor == INIT_PID || ancestor == dying {
            break;
        }
        let p = slot_of_pid(table, ancestor);
        if p.is_null() {
            break;
        }
        // SAFETY: `p` y el líder de su grupo son ranuras estáticas de la tabla,
        // con el cerrojo tomado por el llamador.
        unsafe {
            let leader = slot_of_pid(table, (*p).tgid);
            let marked = (*p).child_subreaper || (!leader.is_null() && (*leader).child_subreaper);
            if marked && (*p).state != ProcessState::Zombie {
                return p;
            }
            ancestor = (*p).ppid;
        }
    }
    core::ptr::null_mut()
}

/// [T-208] `prctl(PR_SET_CHILD_SUBREAPER)`: marca (o desmarca) el grupo del
/// proceso actual.
pub fn set_child_subreaper(enabled: bool) -> bool {
    let Some(p) = current_process() else { return false };
    let tgid = p.tgid;
    match process_by_pid(tgid) {
        Some(leader) if leader.state != ProcessState::Dead => leader.child_subreaper = enabled,
        _ => p.child_subreaper = enabled,
    }
    true
}

/// [T-208] `prctl(PR_GET_CHILD_SUBREAPER)`: ¿está marcado el grupo actual?
pub fn is_child_subreaper() -> bool {
    let Some(p) = current_process() else { return false };
    let tgid = p.tgid;
    match process_by_pid(tgid) {
        Some(leader) if leader.state != ProcessState::Dead => leader.child_subreaper,
        _ => p.child_subreaper,
    }
}

/// [T-166] SIGCHLD al padre de un Zombie que acaba de recibir y, si dormía,
/// despertarlo: lo mismo que hace el trampolín de salida al publicar un Zombie.
///
/// # Safety
/// `parent` es una ranura de `PROCESS_TABLE` y el llamador tiene la tabla tomada.
unsafe fn notify_parent_of_zombie(parent: *mut Process) {
    (*parent).sig_pending |= 1u64 << signals::SIGCHLD;
    signals::note_sigchld();
    if (*parent).state == ProcessState::Blocked
        || ((*parent).state == ProcessState::Running && (*parent).en_cpu == types::SIN_CPU) {
        (*parent).state = ProcessState::Ready;
    }
}
