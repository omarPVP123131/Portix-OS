//! Salida de un proceso y liberación de su espacio de direcciones.
//!
//! Separado de `process/mod.rs` en T-261, sin cambiar lo que hace.

use super::*;

// ── [T-207] Liberación del espacio de direcciones al salir ──────────────────
//
// Un proceso con padre pasaba a Zombie con TODO su espacio (páginas, tablas,
// pila de usuario) hasta que el padre lo recogía: un padre que no recoge N
// hijos muertos retenía sus marcos. Ahora el trampolín de salida entrega el
// espacio aquí y el Zombie se queda sólo con su ficha (pid, estado de espera,
// tiempos, rusage, `rss_at_death`, `freed_on_exit`).
//
// Si en ese momento otra CPU sigue sobre ese CR3 (un hilo matado por
// `exit_group` que aún no ha muerto en su CPU) o queda otra ranura viva que
// lo usa, NO se espera: el espacio entra en `PENDING_MMS` y se reintenta
// en cada salida, recogida y fork hasta que nadie lo tiene. `process_exit`
// usa la misma cola: se acabó la espera activa de 2 s y la fuga «tablas
// huérfanas». Sólo con la cola llena se cae al camino antiguo.

/// Lo que hace falta para liberar un espacio de direcciones ya sin dueño.
#[derive(Clone, Copy)]
pub struct DetachedMm {
    /// Pid del Zombie que recibe la cuenta de marcos (0: nadie).
    pub pid: u64,
    pub cr3: u64,
    pub us_phys: usize,
    pub end_break: usize,
    pub mmap_end: usize,
    pub image_end: usize,
}

const PENDING_MMS_MAX: usize = 32;
static PENDING_MMS: Spinlock<[Option<DetachedMm>; PENDING_MMS_MAX]> = Spinlock::new([None; PENDING_MMS_MAX]);
/// Espacios que esperaron en la cola (para la traza y las pruebas).
pub static DEFERRED_MMS: core::sync::atomic::AtomicU64 = core::sync::atomic::AtomicU64::new(0);

/// ¿Alguien sigue usando `cr3`? Otra CPU lo tiene cargado, esta CPU también,
/// o una ranura viva distinta de `excepto` lo lleva (hilos del grupo, un
/// líder estacionado por exec).
fn mm_in_use(cr3: u64, except: u64) -> bool {
    if cr3 == 0 { return false; }
    if crate::arch::percpu::cr3_on_other_cpu(cr3) || paging::read_cr3() == cr3 { return true; }
    let guard = PROCESS_TABLE.lock();
    guard.processes.iter().any(|p| unsafe {
        let q = p.as_ptr() as *const Process;
        (*q).state != ProcessState::Dead && (*q).pid != except && (*q).cr3 == cr3
    })
}

fn queue_gap() -> bool {
    PENDING_MMS.lock().iter().any(|e| e.is_none())
}

/// Libera de verdad. BKL y nadie sobre `m.cr3`. Devuelve los marcos que volvieron
/// a la lista libre (los compartidos por COW que aún tienen otro dueño no).
fn release_mm(m: &DetachedMm) -> u64 {
    assert!(crate::arch::bkl::is_owner(), "release_mm requires BKL");
    assert!(paging::read_cr3() != m.cr3, "release_mm: espacio cargado en esta CPU");
    // Marcos devueltos por ESTA CPU (con el BKL y sin ceder la CPU): la
    // diferencia del contador global mezclaba lo que asignaban las demás.
    let before = crate::mem::frame_alloc::FREED_TOTAL.of_this_cpu();
    let t_lib = crate::syscall::exec_profile::tsc(); // [2.2.0] /proc/exec_profile
    if m.us_phys != 0 {
        paging::free_user_frames_contiguous(m.us_phys, USER_STACK_SIZE / PAGE_SIZE);
    }
    if m.end_break > PROGRAM_BREAK_BASE {
        paging::free_user_heap_pages(m.cr3, PROGRAM_BREAK_BASE, m.end_break);
    }
    if m.mmap_end > MMAP_BASE {
        paging::free_user_heap_pages(m.cr3, MMAP_BASE, m.mmap_end);
    }
    { let (lo, hi) = low_window_free(m.image_end); paging::free_user_pages_scattered(m.cr3, lo, hi); } // [Fase B.4]
    { let (lo, hi) = extended_stack(); paging::free_user_pages_scattered(m.cr3, lo, hi); } // [T-004]
    paging::free_address_space(m.cr3);
    crate::syscall::exec_profile::add(&crate::syscall::exec_profile::EXITS, 1);
    crate::syscall::exec_profile::add(&crate::syscall::exec_profile::EXIT_RELEASE_CYCLES, crate::syscall::exec_profile::tsc().wrapping_sub(t_lib));
    let n = crate::mem::frame_alloc::FREED_TOTAL.of_this_cpu().wrapping_sub(before);
    if m.pid != 0 {
        record_freed(m.pid, n);
        let (tot, free, _, _) = crate::mem::frame_alloc::stats();
        let _line = serial::process_line_block(); // [2.2.0] una sola linea; process_traces
        serial::write_str("PROC: zombie PID=");
        serial::write_usize(m.pid as usize);
        serial::write_str(" liberados=");
        serial::write_usize(n as usize);
        serial::write_str(" frames_free=");
        serial::write_usize(free);
        serial::write_str("/");
        serial::write_usize(tot);
        serial::write_str("\n");
    }
    n
}

/// Suma `n` a la ficha del Zombie `pid`, si sigue ahí.
fn record_freed(pid: u64, n: u64) {
    let guard = PROCESS_TABLE.lock();
    for p in &guard.processes {
        let q = p.as_ptr() as *mut Process;
        unsafe {
            if (*q).pid == pid && (*q).state != ProcessState::Dead {
                (*q).freed_on_exit += n;
                break;
            }
        }
    }
}

/// Entrega un espacio sin dueño: se libera ya si nadie lo usa; si no, a la
/// cola. `Err(m)` sólo con la cola llena (el llamador decide). Con BKL.
pub fn hand_over_mm(m: DetachedMm, except: u64) -> Result<(), DetachedMm> {
    if m.cr3 == 0 { return Ok(()); }
    if !mm_in_use(m.cr3, except) {
        release_mm(&m);
        return Ok(());
    }
    let mut queue = PENDING_MMS.lock();
    match queue.iter_mut().find(|e| e.is_none()) {
        Some(h) => {
            *h = Some(m);
            drop(queue);
            DEFERRED_MMS.fetch_add(1, core::sync::atomic::Ordering::Relaxed);
            let _line = serial::process_line_block();
            serial::write_str("[T-207] espacio de PID=");
            serial::write_usize(m.pid as usize);
            serial::write_str(" en uso por otra CPU o hilo: a la cola de pendientes\n");
            Ok(())
        }
        None => Err(m),
    }
}

/// Reintenta la cola: libera los espacios que ya nadie usa. Con BKL (todos
/// los que tocan la cola lo tienen); barato si está vacía.
pub fn retry_pending_mms() {
    if !crate::arch::bkl::is_owner() { return; }
    let all = {
        let mut queue = PENDING_MMS.lock();
        if queue.iter().all(|e| e.is_none()) { return; }
        core::mem::replace(&mut *queue, [None; PENDING_MMS_MAX])
    };
    // `mm_in_use` toma PROCESS_TABLE: nunca con la cola tomada.
    for m in all.iter().flatten() {
        if mm_in_use(m.cr3, m.pid) {
            let mut queue = PENDING_MMS.lock();
            if let Some(h) = queue.iter_mut().find(|e| e.is_none()) { *h = Some(*m); }
        } else {
            release_mm(m);
        }
    }
}

/// [T-207] Desde el trampolín de salida, antes de publicar el Zombie: el
/// espacio de `pid` (líder con padre, no estacionado por exec) se libera ya o
/// pasa a la cola. Queda en la ranura la ficha: `maxrss_pag` (con el RSS
/// final), `rss_at_death` y `freed_on_exit`. Con la cola llena y el
/// espacio en uso no se toca nada: lo libera `process_exit` al recogerlo.
pub fn release_mm_on_exit(pid: u64) {
    assert!(crate::arch::bkl::is_owner(), "release_mm_al_exit requires BKL");
    retry_pending_mms();
    let data = with_process(pid, |p| {
        if p.is_thread || p.exec_retiring || p.exec_parked || p.cr3 == 0 { None }
        else { Some(DetachedMm {
            pid,
            cr3: p.cr3,
            us_phys: p.user_stack_phys,
            end_break: p.program_break_end.max(p.program_break),
            mmap_end: p.mmap_base,
            image_end: p.image_end,
        }) }
    }).flatten();
    let Some(m) = data else { return };
    if mm_in_use(m.cr3, pid) && !queue_gap() { return; }
    // Último muestreo del RSS y los MAP_SHARED de fichero, con el espacio vivo.
    let rss = resident_pages(m.cr3);
    crate::syscall::close_shared_mmaps(pid, m.cr3);
    {
        let guard = PROCESS_TABLE.lock();
        for p in &guard.processes {
            let q = p.as_ptr() as *mut Process;
            unsafe {
                if (*q).pid == pid && (*q).state != ProcessState::Dead {
                    if rss > (*q).maxrss_pag { (*q).maxrss_pag = rss; }
                    (*q).rss_at_death = rss;
                    (*q).freed_on_exit = 0;
                    // El Zombie ya no tiene espacio: nadie lo lee (ptrace,
                    // process_vm_readv, /proc) ni lo libera otra vez al recogerlo.
                    (*q).cr3 = 0;
                    (*q).shared_cr3 = 0;
                    (*q).user_stack_phys = 0;
                    break;
                }
            }
        }
    }
    // Sin espera: libre ya o a la cola (se comprobó arriba que hay hueco si
    // estaba en uso; nadie más toca la cola sin el BKL).
    let r = hand_over_mm(m, pid);
    debug_assert!(r.is_ok());
    let _ = r;
}

pub fn process_exit(pid: u64, code: i32) {
    assert!(crate::arch::bkl::is_owner(), "process_exit requires BKL");
    // [2.2.0] Último muestreo del RSS antes de liberar la memoria (fuera de la
    // tabla: recorrer las tablas de páginas no debe retener su spinlock).
    let rss_final = with_process(pid, |p| if p.is_thread { 0 } else { p.cr3 })
        .map(resident_pages).unwrap_or(0);
    // [T-247] Si tenía el teclado (`poll_key`), lo suelta y vacía el anillo.
    crate::syscall::release_keyboard(pid);
    // [T-112] Si tenía el framebuffer, la pantalla vuelve a la consola de texto.
    crate::ui::terminal_r3::release_screen(pid);
    // [T-112 L2] Si era la sesión de escritorio de init, la consola queda al frente.
    crate::ui::desktop::on_exit(pid);
    let guard = PROCESS_TABLE.lock();
    let (is_thread, cr3, ks_base, us_phys, end_break, mmap_end, slot, image_end_limit) = {
        let mut ptr: *mut Process = core::ptr::null_mut();
        let mut sl = None;
        for (i, p) in guard.processes.iter().enumerate() {
            unsafe {
                let pp = p.as_ptr() as *mut Process;
                if (*pp).pid == pid && (*pp).state != ProcessState::Dead {
                    ptr = pp;
                    sl = Some(i);
                    break;
                }
            }
        }
        if ptr.is_null() {
            drop(guard);
            // [2.2.0] Traza del ciclo de vida: con process_traces a 0, sólo a dmesg.
            let _line = crate::drivers::serial::process_line_block();
            serial::write_str("PROC: exit unknown PID=");
            serial::write_usize(pid as usize);
            serial::write_str("\n");
            return;
        }
        unsafe {
            assert!(exit_has_handoff((*ptr).en_cpu, (*ptr).kernel_stack_base, (*ptr).retire_claiming),
                "process_exit without exclusive retirement or stack handoff");
            let rsp: usize;
            core::arch::asm!("mov {}, rsp", out(reg) rsp, options(nomem, nostack, preserves_flags));
            let base = (*ptr).kernel_stack_base;
            assert!(base == 0 || !base.checked_add(KERNEL_STACK_SIZE)
                .map_or(true, |end| rsp >= base && rsp < end),
                "process_exit would release its active kernel stack");
        }
        // SAFETY: `guard` da acceso exclusivo a la entrada (nadie más la toca), el proceso ya no
        // corre en ninguna CPU y aquí sólo se leen contadores del propio proceso y se escribe al
        // puerto serie; no se desreferencia nada colgado ni se suelta el cerrojo grande.
        unsafe {
            // [T-003] balance de marcos físicos al salir (detecta fugas); antes de
            // tomar la línea, que corta las interrupciones.
            let (tot, free, peak, fallback) = crate::mem::frame_alloc::stats();
            { // la línea se suelta al acabar: lo que sigue puede esperar a otras CPU
            let _line = serial::process_line_block(); // [2.2.0] una sola linea; process_traces
            serial::write_str("PROC: exit PID=");
            serial::write_usize(pid as usize);
            serial::write_str(" name='");
            serial::write_str((*ptr).name_str());
            serial::write_str("' code=");
            serial::write_usize(code as usize);
            {
                serial::write_str(" frames_free="); serial::write_usize(free);
                serial::write_str("/"); serial::write_usize(tot);
                serial::write_str(" pico="); serial::write_usize(peak);
                serial::write_str(" backup_heap="); serial::write_usize(fallback as usize);
                // [T-041] Liberaciones rechazadas por no ser RAM del firmware.
                serial::write_str(" released_ignored=");
                serial::write_usize(crate::mem::frame_alloc::FREES_IGNORED.load(core::sync::atomic::Ordering::Relaxed) as usize);
            }
            if (*ptr).exception_signals > 0 { // [T-020]
                serial::write_str(" signals_by_exception="); serial::write_usize((*ptr).exception_signals as usize);
            }
            serial::write_str("\n");
            }

            // Capturar el tipo antes de limpiar la ranura: un hilo no posee
            // el CR3, la pila de usuario ni la imagen del líder. Leer es_hilo
            // después de ponerlo a false lo enviaba por la ruta de proceso
            // líder y liberaba esos recursos compartidos una segunda vez.
            let is_thread_val = (*ptr).is_thread;
            let cr3_val = (*ptr).cr3;
            let ks_val = (*ptr).kernel_stack_base;
            let us_val = (*ptr).user_stack_phys;
            let end_break = (*ptr).program_break_end.max((*ptr).program_break);
            let mmap_end = (*ptr).mmap_base;
            let image_end_val = (*ptr).image_end; // [Fase B.4]

            let ppid = (*ptr).ppid;
            // [2.2.0] El hijo recogido aporta la CPU de TODO su grupo (sus hilos
            // terminados incluidos) más la de sus propios hijos, como Linux.
            let u_ticks = (*ptr).utime + (*ptr).threads_utime + (*ptr).cutime;
            let s_ticks = (*ptr).stime + (*ptr).threads_stime + (*ptr).cstime;
            if !is_thread_val && rss_final > (*ptr).maxrss_pag { (*ptr).maxrss_pag = rss_final; }
            let child_rss = (*ptr).maxrss_pag.max((*ptr).cmaxrss_pag);
            let child_ev = (*ptr).ev.plus(&(*ptr).threads_ev).plus(&(*ptr).cev);
            // [2.2.0] Un hilo que termina deja su CPU en el líder del grupo: si
            // no, desaparecía de RUSAGE_SELF, de times() y del reloj del proceso.
            if is_thread_val {
                let tg = (*ptr).tgid;
                for q in &guard.processes {
                    let lp = q.as_ptr() as *mut Process;
                    if (*lp).pid == tg && !(*lp).is_thread && (*lp).state != ProcessState::Dead {
                        (*lp).threads_utime += (*ptr).utime;
                        (*lp).threads_stime += (*ptr).stime;
                        (*lp).threads_ev.add(&(*ptr).ev);
                        break;
                    }
                }
            }
            (*ptr).utime = 0; (*ptr).stime = 0;
            (*ptr).threads_utime = 0; (*ptr).threads_stime = 0;
            (*ptr).ev = Default::default(); (*ptr).threads_ev = Default::default();
            if ppid != 0 {
                for p_parent in &guard.processes {
                    let parent_p = p_parent.as_ptr() as *mut Process;
                    if (*parent_p).pid == ppid && (*parent_p).state != ProcessState::Dead {
                        (*parent_p).cutime += u_ticks;
                        (*parent_p).cstime += s_ticks;
                        if child_rss > (*parent_p).cmaxrss_pag { (*parent_p).cmaxrss_pag = child_rss; }
                        (*parent_p).cev.add(&child_ev);
                        // Notificación SIGCHLD al progenitor (POSIX)
                        (*parent_p).sig_pending |= 1u64 << 17;
                        signals::note_sigchld();
                        break;
                    }
                }
            }

            // [T-075] El retiro de la ranura lleva generación: `find_slot` no
            // la reutiliza hasta que la gracia pasa (nadie la reservada).
            (*ptr).retire_gen = crate::sync::generations::current_generation();
            (*ptr).state = ProcessState::Dead;
            (*ptr).pid = 0;
            (*ptr).pgid = 0;
            (*ptr).sid = 0;
            (*ptr).ctty = 0;
            (*ptr).umask = 0o022;
            (*ptr).sig_actions = [0usize; 65];
            (*ptr).sig_flags = [0u32; 65];
            (*ptr).sig_masks = [0u64; 65];
            (*ptr).sig_restorers = [0usize; 65];
            (*ptr).sig_src = [types::SigSource::default(); 65];
            (*ptr).sig_rt_n = 0;
            timers::clear_all(&mut *ptr);
            (*ptr).sig_blocked = 0;
            (*ptr).sig_suspend_active = false;
            (*ptr).interruptible_wait = crate::process::WAIT_NONE;
            (*ptr).sig_pending = 0;
            (*ptr).niceness = 0;
            (*ptr).rlimit_nofile = MAX_FDS as u64;
            (*ptr).rlimit_nofile_max = MAX_FDS as u64;
            (*ptr).rlim_set = 0;
            (*ptr).cr3 = 0;
            (*ptr).shared_cr3 = 0;
            (*ptr).kernel_stack_base = 0;
            (*ptr).kernel_stack_top = 0;
            (*ptr).user_stack_phys = 0;
            (*ptr).is_thread = false;
            (*ptr).tgid = 0;
            (*ptr).clear_child_tid = 0;
            (*ptr).leader_exited = false;

            (is_thread_val, cr3_val, ks_val, us_val, end_break, mmap_end, sl, image_end_val)
        }
    };
    drop(guard);
    // Profiling cleanup only after the handoff contract has been validated,
    // and outside PROCESS_TABLE to avoid adding a nested lock order.
    crate::system::devsuite::forget_process(pid);


    // [T-190] Normalmente ya los recogió el trampolín de salida; aquí quedan
    // los de los caminos que no pasan por él (hilos desmontados en remoto).
    reap_orphans(pid);

    if let Some(s) = slot {
        crate::ipc::cleanup_process(s);
    }

    // [T-207] Esta ranura ya está muerta (y su CPU, si salía por el trampolín,
    // ya dejó su CR3): quizá era lo único que retenía un espacio pendiente.
    retry_pending_mms();

    if is_thread {
        // [T-005] Un hilo no posee el espacio de direcciones ni la pila de
        // usuario: sólo se libera su kernel stack, y se hace en DIFERIDO porque
        // `exit` de un hilo llega aquí ejecutando sobre esa misma pila (la
        // libera el siguiente hilo/proceso que muera).
        release_pending_orphan_stack();
        defer_stack(ks_base);
        return;
    }
    release_pending_orphan_stack();

    kernel_stack::release(ks_base);


    // [2.2.0] Los `MAP_SHARED` de fichero que el proceso no desmapeó se escriben
    // de vuelta (en Linux ya estarían en la caché de páginas) y sus registros se
    // olvidan: antes se perdían esas escrituras y el registro quedaba vivo con
    // un pid que otro proceso podía heredar.
    if cr3 != 0 { crate::syscall::close_shared_mmaps(pid, cr3); }

    // [FRENTE C] Si el espacio de direcciones que muere es el que está cargado
    // en CR3 (proceso sin padre que reaprovechar, p. ej. lanzado con `run`),
    // antes se saltaba la liberación entera: tablas, montículo e imagen
    // quedaban huérfanos para siempre. Ahora se conmuta al espacio maestro del
    // núcleo (que mapea todo lo que el kernel necesita, incluida esta pila) y
    // se libera igual que cuando lo reaprovecha el padre.
    let mut cr3_liberable = cr3 != 0;
    if cr3_liberable && cr3 == paging::read_cr3() {
        let master = paging::KERNEL_CR3.load(core::sync::atomic::Ordering::SeqCst);
        if master != 0 && master != cr3 {
            paging::write_cr3(master);
        } else {
            cr3_liberable = false;
        }
    }
    // [T-025 E3d] Nunca liberar unas tablas que otra CPU tiene cargadas: al
    // `exit_group` de la JVM, un hilo con SIGKILL pendiente seguía en el AP
    // sobre este CR3 (lo termina su propia CPU); el BSP liberaba las tablas,
    // se reutilizaban, y el AP fallaba en el núcleo al tocar la LAPIC
    // (#PF CR2=0xFEE000B0 en `ipi_handler_rust`, 17000 veces en cascada).
    // [T-207] Ya no se espera: si otra CPU (o una ranura viva) lo usa, el
    // espacio va a la cola de pendientes y se libera en cuanto lo sueltan.
    // Antes se esperaba hasta 2 s girando y, al vencer, las tablas quedaban
    // huérfanas para siempre. Sólo con la cola llena se vuelve a ese camino.
    if cr3_liberable {
        let m = DetachedMm { pid: 0, cr3, us_phys, end_break, mmap_end, image_end: image_end_limit };
        if let Err(m) = hand_over_mm(m, 0) {
            let d_cgn = crate::arch::bkl::release_all();
            let rf: u64; unsafe { core::arch::asm!("pushfq; pop {}", out(reg) rf, options(nomem)); }
            let t0 = crate::time::pit::ticks();
            unsafe { core::arch::asm!("sti", options(nomem, nostack)); }
            while crate::arch::percpu::cr3_on_other_cpu(cr3) && crate::time::pit::ticks().wrapping_sub(t0) < 200 {
                core::hint::spin_loop();
            }
            if rf & (1 << 9) == 0 { unsafe { core::arch::asm!("cli", options(nomem, nostack)); } }
            crate::arch::bkl::reacquire(d_cgn);
            if mm_in_use(cr3, 0) {
                serial::write_str("[E3d] exit PID=");
                serial::write_usize(pid as usize);
                serial::write_str(": cola de pendientes llena y otra CPU sigue sobre su CR3 tras 2 s; tablas huerfanas (no se liberan)\n");
            } else {
                release_mm(&m);
            }
        }
    }
}
