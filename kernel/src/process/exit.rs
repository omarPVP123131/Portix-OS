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
// tiempos, rusage, `rss_al_morir`, `liberados_al_salir`).
//
// Si en ese momento otra CPU sigue sobre ese CR3 (un hilo matado por
// `exit_group` que aún no ha muerto en su CPU) o queda otra ranura viva que
// lo usa, NO se espera: el espacio entra en `MM_PENDIENTES` y se reintenta
// en cada salida, recogida y fork hasta que nadie lo tiene. `process_exit`
// usa la misma cola: se acabó la espera activa de 2 s y la fuga «tablas
// huérfanas». Sólo con la cola llena se cae al camino antiguo.

/// Lo que hace falta para liberar un espacio de direcciones ya sin dueño.
#[derive(Clone, Copy)]
pub struct MmSuelto {
    /// Pid del Zombie que recibe la cuenta de marcos (0: nadie).
    pub pid: u64,
    pub cr3: u64,
    pub us_phys: usize,
    pub end_break: usize,
    pub mmap_end: usize,
    pub image_end: usize,
}

const MM_PENDIENTES_MAX: usize = 32;
static MM_PENDIENTES: Spinlock<[Option<MmSuelto>; MM_PENDIENTES_MAX]> = Spinlock::new([None; MM_PENDIENTES_MAX]);
/// Espacios que esperaron en la cola (para la traza y las pruebas).
pub static MM_DIFERIDOS: core::sync::atomic::AtomicU64 = core::sync::atomic::AtomicU64::new(0);

/// ¿Alguien sigue usando `cr3`? Otra CPU lo tiene cargado, esta CPU también,
/// o una ranura viva distinta de `excepto` lo lleva (hilos del grupo, un
/// líder estacionado por exec).
fn mm_en_uso(cr3: u64, excepto: u64) -> bool {
    if cr3 == 0 { return false; }
    if crate::arch::percpu::cr3_en_otra_cpu(cr3) || paging::read_cr3() == cr3 { return true; }
    let guard = PROCESS_TABLE.lock();
    guard.processes.iter().any(|p| unsafe {
        let q = p.as_ptr() as *const Process;
        (*q).state != ProcessState::Dead && (*q).pid != excepto && (*q).cr3 == cr3
    })
}

fn hueco_en_cola() -> bool {
    MM_PENDIENTES.lock().iter().any(|e| e.is_none())
}

/// Libera de verdad. BKL y nadie sobre `m.cr3`. Devuelve los marcos que volvieron
/// a la lista libre (los compartidos por COW que aún tienen otro dueño no).
fn liberar_mm(m: &MmSuelto) -> u64 {
    assert!(crate::arch::bkl::soy_dueno(), "liberar_mm requires BKL");
    assert!(paging::read_cr3() != m.cr3, "liberar_mm: espacio cargado en esta CPU");
    // Marcos devueltos por ESTA CPU (con el BKL y sin ceder la CPU): la
    // diferencia del contador global mezclaba lo que asignaban las demás.
    let antes = crate::mem::marcos::LIBERADOS_TOTAL.de_esta_cpu();
    let t_lib = crate::syscall::perfil_exec::tsc(); // [2.2.0] /proc/perfil_exec
    if m.us_phys != 0 {
        paging::liberar_marcos_usuario_contiguos(m.us_phys, USER_STACK_SIZE / PAGE_SIZE);
    }
    if m.end_break > PROGRAM_BREAK_BASE {
        paging::free_user_heap_pages(m.cr3, PROGRAM_BREAK_BASE, m.end_break);
    }
    if m.mmap_end > MMAP_BASE {
        paging::free_user_heap_pages(m.cr3, MMAP_BASE, m.mmap_end);
    }
    { let (lo, hi) = ventana_baja_libre(m.image_end); paging::free_user_pages_dispersos(m.cr3, lo, hi); } // [Fase B.4]
    { let (lo, hi) = pila_extendida(); paging::free_user_pages_dispersos(m.cr3, lo, hi); } // [T-004]
    paging::free_address_space(m.cr3);
    crate::syscall::perfil_exec::sumar(&crate::syscall::perfil_exec::SALIDAS, 1);
    crate::syscall::perfil_exec::sumar(&crate::syscall::perfil_exec::CICLOS_SALIDA_LIBERAR, crate::syscall::perfil_exec::tsc().wrapping_sub(t_lib));
    let n = crate::mem::marcos::LIBERADOS_TOTAL.de_esta_cpu().wrapping_sub(antes);
    if m.pid != 0 {
        anotar_liberados(m.pid, n);
        let (tot, libres, _, _) = crate::mem::marcos::estadisticas();
        let _linea = serial::process_line_block(); // [2.2.0] una sola linea; process_traces
        serial::write_str("PROC: zombie PID=");
        serial::write_usize(m.pid as usize);
        serial::write_str(" liberados=");
        serial::write_usize(n as usize);
        serial::write_str(" marcos_libres=");
        serial::write_usize(libres);
        serial::write_str("/");
        serial::write_usize(tot);
        serial::write_str("\n");
    }
    n
}

/// Suma `n` a la ficha del Zombie `pid`, si sigue ahí.
fn anotar_liberados(pid: u64, n: u64) {
    let guard = PROCESS_TABLE.lock();
    for p in &guard.processes {
        let q = p.as_ptr() as *mut Process;
        unsafe {
            if (*q).pid == pid && (*q).state != ProcessState::Dead {
                (*q).liberados_al_salir += n;
                break;
            }
        }
    }
}

/// Entrega un espacio sin dueño: se libera ya si nadie lo usa; si no, a la
/// cola. `Err(m)` sólo con la cola llena (el llamador decide). Con BKL.
pub fn entregar_mm(m: MmSuelto, excepto: u64) -> Result<(), MmSuelto> {
    if m.cr3 == 0 { return Ok(()); }
    if !mm_en_uso(m.cr3, excepto) {
        liberar_mm(&m);
        return Ok(());
    }
    let mut cola = MM_PENDIENTES.lock();
    match cola.iter_mut().find(|e| e.is_none()) {
        Some(h) => {
            *h = Some(m);
            drop(cola);
            MM_DIFERIDOS.fetch_add(1, core::sync::atomic::Ordering::Relaxed);
            let _linea = serial::process_line_block();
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
pub fn reintentar_mm_pendientes() {
    if !crate::arch::bkl::soy_dueno() { return; }
    let todos = {
        let mut cola = MM_PENDIENTES.lock();
        if cola.iter().all(|e| e.is_none()) { return; }
        core::mem::replace(&mut *cola, [None; MM_PENDIENTES_MAX])
    };
    // `mm_en_uso` toma PROCESS_TABLE: nunca con la cola tomada.
    for m in todos.iter().flatten() {
        if mm_en_uso(m.cr3, m.pid) {
            let mut cola = MM_PENDIENTES.lock();
            if let Some(h) = cola.iter_mut().find(|e| e.is_none()) { *h = Some(*m); }
        } else {
            liberar_mm(m);
        }
    }
}

/// [T-207] Desde el trampolín de salida, antes de publicar el Zombie: el
/// espacio de `pid` (líder con padre, no estacionado por exec) se libera ya o
/// pasa a la cola. Queda en la ranura la ficha: `maxrss_pag` (con el RSS
/// final), `rss_al_morir` y `liberados_al_salir`. Con la cola llena y el
/// espacio en uso no se toca nada: lo libera `process_exit` al recogerlo.
pub fn liberar_mm_al_salir(pid: u64) {
    assert!(crate::arch::bkl::soy_dueno(), "liberar_mm_al_salir requires BKL");
    reintentar_mm_pendientes();
    let datos = with_process(pid, |p| {
        if p.es_hilo || p.exec_retirando || p.exec_estacionado || p.cr3 == 0 { None }
        else { Some(MmSuelto {
            pid,
            cr3: p.cr3,
            us_phys: p.user_stack_phys,
            end_break: p.program_break_end.max(p.program_break),
            mmap_end: p.mmap_base,
            image_end: p.image_end,
        }) }
    }).flatten();
    let Some(m) = datos else { return };
    if mm_en_uso(m.cr3, pid) && !hueco_en_cola() { return; }
    // Último muestreo del RSS y los MAP_SHARED de fichero, con el espacio vivo.
    let rss = paginas_residentes(m.cr3);
    crate::syscall::cerrar_shared_mmaps(pid, m.cr3);
    {
        let guard = PROCESS_TABLE.lock();
        for p in &guard.processes {
            let q = p.as_ptr() as *mut Process;
            unsafe {
                if (*q).pid == pid && (*q).state != ProcessState::Dead {
                    if rss > (*q).maxrss_pag { (*q).maxrss_pag = rss; }
                    (*q).rss_al_morir = rss;
                    (*q).liberados_al_salir = 0;
                    // El Zombie ya no tiene espacio: nadie lo lee (ptrace,
                    // process_vm_readv, /proc) ni lo libera otra vez al recogerlo.
                    (*q).cr3 = 0;
                    (*q).cr3_compartido = 0;
                    (*q).user_stack_phys = 0;
                    break;
                }
            }
        }
    }
    // Sin espera: libre ya o a la cola (se comprobó arriba que hay hueco si
    // estaba en uso; nadie más toca la cola sin el BKL).
    let r = entregar_mm(m, pid);
    debug_assert!(r.is_ok());
    let _ = r;
}

pub fn process_exit(pid: u64, code: i32) {
    assert!(crate::arch::bkl::soy_dueno(), "process_exit requires BKL");
    // [2.2.0] Último muestreo del RSS antes de liberar la memoria (fuera de la
    // tabla: recorrer las tablas de páginas no debe retener su spinlock).
    let rss_final = with_process(pid, |p| if p.es_hilo { 0 } else { p.cr3 })
        .map(paginas_residentes).unwrap_or(0);
    // [T-247] Si tenía el teclado (`poll_key`), lo suelta y vacía el anillo.
    crate::syscall::release_keyboard(pid);
    // [T-112] Si tenía el framebuffer, la pantalla vuelve a la consola de texto.
    crate::ui::terminal_r3::soltar_pantalla(pid);
    // [T-112 L2] Si era la sesión de escritorio de init, la consola queda al frente.
    crate::ui::escritorio::al_terminar(pid);
    let guard = PROCESS_TABLE.lock();
    let (es_hilo, cr3, ks_base, us_phys, end_break, mmap_end, slot, image_end_fin) = {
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
            let _linea = crate::drivers::serial::process_line_block();
            serial::write_str("PROC: exit unknown PID=");
            serial::write_usize(pid as usize);
            serial::write_str("\n");
            return;
        }
        unsafe {
            assert!(salida_tiene_handoff((*ptr).en_cpu, (*ptr).kernel_stack_base, (*ptr).retiro_reclamando),
                "process_exit without exclusive retirement or stack handoff");
            let rsp: usize;
            core::arch::asm!("mov {}, rsp", out(reg) rsp, options(nomem, nostack, preserves_flags));
            let base = (*ptr).kernel_stack_base;
            assert!(base == 0 || !base.checked_add(KERNEL_STACK_SIZE)
                .map_or(true, |end| rsp >= base && rsp < end),
                "process_exit would release its active kernel stack");
        }
        unsafe {
            // [T-003] balance de marcos físicos al salir (detecta fugas); antes de
            // tomar la línea, que corta las interrupciones.
            let (tot, libres, pico, respaldo) = crate::mem::marcos::estadisticas();
            { // la línea se suelta al acabar: lo que sigue puede esperar a otras CPU
            let _linea = serial::process_line_block(); // [2.2.0] una sola linea; process_traces
            serial::write_str("PROC: exit PID=");
            serial::write_usize(pid as usize);
            serial::write_str(" name='");
            serial::write_str((*ptr).name_str());
            serial::write_str("' code=");
            serial::write_usize(code as usize);
            {
                serial::write_str(" marcos_libres="); serial::write_usize(libres);
                serial::write_str("/"); serial::write_usize(tot);
                serial::write_str(" pico="); serial::write_usize(pico);
                serial::write_str(" respaldo_heap="); serial::write_usize(respaldo as usize);
                // [T-041] Liberaciones rechazadas por no ser RAM del firmware.
                serial::write_str(" liberados_ignorados=");
                serial::write_usize(crate::mem::marcos::LIBERADOS_IGNORADOS.load(core::sync::atomic::Ordering::Relaxed) as usize);
            }
            if (*ptr).senales_excepcion > 0 { // [T-020]
                serial::write_str(" senales_por_excepcion="); serial::write_usize((*ptr).senales_excepcion as usize);
            }
            serial::write_str("\n");
            }

            // Capturar el tipo antes de limpiar la ranura: un hilo no posee
            // el CR3, la pila de usuario ni la imagen del líder. Leer es_hilo
            // después de ponerlo a false lo enviaba por la ruta de proceso
            // líder y liberaba esos recursos compartidos una segunda vez.
            let es_hilo_val = (*ptr).es_hilo;
            let cr3_val = (*ptr).cr3;
            let ks_val = (*ptr).kernel_stack_base;
            let us_val = (*ptr).user_stack_phys;
            let end_break = (*ptr).program_break_end.max((*ptr).program_break);
            let mmap_end = (*ptr).mmap_base;
            let image_end_val = (*ptr).image_end; // [Fase B.4]

            let ppid = (*ptr).ppid;
            // [2.2.0] El hijo recogido aporta la CPU de TODO su grupo (sus hilos
            // terminados incluidos) más la de sus propios hijos, como Linux.
            let u_ticks = (*ptr).utime + (*ptr).hilos_utime + (*ptr).cutime;
            let s_ticks = (*ptr).stime + (*ptr).hilos_stime + (*ptr).cstime;
            if !es_hilo_val && rss_final > (*ptr).maxrss_pag { (*ptr).maxrss_pag = rss_final; }
            let rss_hijo = (*ptr).maxrss_pag.max((*ptr).cmaxrss_pag);
            let ev_hijo = (*ptr).ev.mas(&(*ptr).hilos_ev).mas(&(*ptr).cev);
            // [2.2.0] Un hilo que termina deja su CPU en el líder del grupo: si
            // no, desaparecía de RUSAGE_SELF, de times() y del reloj del proceso.
            if es_hilo_val {
                let tg = (*ptr).tgid;
                for q in &guard.processes {
                    let lp = q.as_ptr() as *mut Process;
                    if (*lp).pid == tg && !(*lp).es_hilo && (*lp).state != ProcessState::Dead {
                        (*lp).hilos_utime += (*ptr).utime;
                        (*lp).hilos_stime += (*ptr).stime;
                        (*lp).hilos_ev.sumar(&(*ptr).ev);
                        break;
                    }
                }
            }
            (*ptr).utime = 0; (*ptr).stime = 0;
            (*ptr).hilos_utime = 0; (*ptr).hilos_stime = 0;
            (*ptr).ev = Default::default(); (*ptr).hilos_ev = Default::default();
            if ppid != 0 {
                for p_parent in &guard.processes {
                    let parent_p = p_parent.as_ptr() as *mut Process;
                    if (*parent_p).pid == ppid && (*parent_p).state != ProcessState::Dead {
                        (*parent_p).cutime += u_ticks;
                        (*parent_p).cstime += s_ticks;
                        if rss_hijo > (*parent_p).cmaxrss_pag { (*parent_p).cmaxrss_pag = rss_hijo; }
                        (*parent_p).cev.sumar(&ev_hijo);
                        // Notificación SIGCHLD al progenitor (POSIX)
                        (*parent_p).sig_pending |= 1u64 << 17;
                        signals::note_sigchld();
                        break;
                    }
                }
            }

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
            (*ptr).sig_src = [types::SigOrigen::default(); 65];
            (*ptr).sig_rt_n = 0;
            temporizadores::borrar_todos(&mut *ptr);
            (*ptr).sig_blocked = 0;
            (*ptr).sig_suspend_activo = false;
            (*ptr).espera_interrumpible = crate::process::ESPERA_NO;
            (*ptr).sig_pending = 0;
            (*ptr).niceness = 0;
            (*ptr).rlimit_nofile = MAX_FDS as u64;
            (*ptr).rlimit_nofile_max = MAX_FDS as u64;
            (*ptr).rlim_fijados = 0;
            (*ptr).cr3 = 0;
            (*ptr).cr3_compartido = 0;
            (*ptr).kernel_stack_base = 0;
            (*ptr).kernel_stack_top = 0;
            (*ptr).user_stack_phys = 0;
            (*ptr).es_hilo = false;
            (*ptr).tgid = 0;
            (*ptr).clear_child_tid = 0;
            (*ptr).lider_salio = false;

            (es_hilo_val, cr3_val, ks_val, us_val, end_break, mmap_end, sl, image_end_val)
        }
    };
    drop(guard);
    // Profiling cleanup only after the handoff contract has been validated,
    // and outside PROCESS_TABLE to avoid adding a nested lock order.
    crate::system::devsuite::forget_process(pid);


    // [T-190] Normalmente ya los recogió el trampolín de salida; aquí quedan
    // los de los caminos que no pasan por él (hilos desmontados en remoto).
    recoger_huerfanos(pid);

    if let Some(s) = slot {
        crate::ipc::cleanup_process(s);
    }

    // [T-207] Esta ranura ya está muerta (y su CPU, si salía por el trampolín,
    // ya dejó su CR3): quizá era lo único que retenía un espacio pendiente.
    reintentar_mm_pendientes();

    if es_hilo {
        // [T-005] Un hilo no posee el espacio de direcciones ni la pila de
        // usuario: sólo se libera su kernel stack, y se hace en DIFERIDO porque
        // `exit` de un hilo llega aquí ejecutando sobre esa misma pila (la
        // libera el siguiente hilo/proceso que muera).
        liberar_pila_huerfana_pendiente();
        diferir_pila(ks_base);
        return;
    }
    liberar_pila_huerfana_pendiente();

    kernel_stack::release(ks_base);


    // [2.2.0] Los `MAP_SHARED` de fichero que el proceso no desmapeó se escriben
    // de vuelta (en Linux ya estarían en la caché de páginas) y sus registros se
    // olvidan: antes se perdían esas escrituras y el registro quedaba vivo con
    // un pid que otro proceso podía heredar.
    if cr3 != 0 { crate::syscall::cerrar_shared_mmaps(pid, cr3); }

    // [FRENTE C] Si el espacio de direcciones que muere es el que está cargado
    // en CR3 (proceso sin padre que reaprovechar, p. ej. lanzado con `run`),
    // antes se saltaba la liberación entera: tablas, montículo e imagen
    // quedaban huérfanos para siempre. Ahora se conmuta al espacio maestro del
    // núcleo (que mapea todo lo que el kernel necesita, incluida esta pila) y
    // se libera igual que cuando lo reaprovecha el padre.
    let mut cr3_liberable = cr3 != 0;
    if cr3_liberable && cr3 == paging::read_cr3() {
        let maestro = paging::KERNEL_CR3.load(core::sync::atomic::Ordering::SeqCst);
        if maestro != 0 && maestro != cr3 {
            paging::write_cr3(maestro);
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
        let m = MmSuelto { pid: 0, cr3, us_phys, end_break, mmap_end, image_end: image_end_fin };
        if let Err(m) = entregar_mm(m, 0) {
            let d_cgn = crate::arch::bkl::soltar_todo();
            let rf: u64; unsafe { core::arch::asm!("pushfq; pop {}", out(reg) rf, options(nomem)); }
            let t0 = crate::time::pit::ticks();
            unsafe { core::arch::asm!("sti", options(nomem, nostack)); }
            while crate::arch::percpu::cr3_en_otra_cpu(cr3) && crate::time::pit::ticks().wrapping_sub(t0) < 200 {
                core::hint::spin_loop();
            }
            if rf & (1 << 9) == 0 { unsafe { core::arch::asm!("cli", options(nomem, nostack)); } }
            crate::arch::bkl::retomar(d_cgn);
            if mm_en_uso(cr3, 0) {
                serial::write_str("[E3d] exit PID=");
                serial::write_usize(pid as usize);
                serial::write_str(": cola de pendientes llena y otra CPU sigue sobre su CR3 tras 2 s; tablas huerfanas (no se liberan)\n");
            } else {
                liberar_mm(&m);
            }
        }
    }
}
