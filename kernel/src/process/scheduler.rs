// ── Scheduler and Context Switching Subsystem ─────────────────────────────

use crate::drivers::serial;

use crate::mem::paging;
use super::types::*;
use super::{PROCESS_TABLE, process_exit};

// Submódulos separados de este fichero (T-261); se reexportan enteros.
mod affinity;
mod pick;
mod wake;
pub use affinity::*;
pub use pick::*;
pub use wake::*;

/// [2.1.1] Ticks de reloj atendidos por todas las CPU y, de ellos, los que
/// cayeron con un proceso en ejecución. El Monitor del escritorio calcula la
/// carga real con la diferencia entre dos lecturas (no hay otra fuente honesta:
/// `ticks_used` se reinicia en cada rodaja).
pub static TICKS_CPU_TOTALES: core::sync::atomic::AtomicU64 = core::sync::atomic::AtomicU64::new(0);
pub static TICKS_CPU_OCUPADOS: core::sync::atomic::AtomicU64 = core::sync::atomic::AtomicU64::new(0);
pub fn ticks_cpu() -> (u64, u64) {
    (TICKS_CPU_TOTALES.load(core::sync::atomic::Ordering::Relaxed),
     TICKS_CPU_OCUPADOS.load(core::sync::atomic::Ordering::Relaxed))
}

/// Called from IRQ0 handler assembly.
/// [E3d] Anota que esta CPU abandona el contexto de `cur`; `en_cpu` se limpia
/// en `liberar_contexto_saliente`, una vez sobre la pila del entrante.
pub fn diferir_liberacion(cur: *mut Process) {
    unsafe { crate::arch::fpu::salir(cur); }
    crate::arch::percpu::actual().saliente.store(cur as u64, core::sync::atomic::Ordering::SeqCst);
}

/// [E3d] Llamado por los stubs de `isr.asm` justo después de `mov rsp, <entrante>`
/// (y por el bucle ocioso del AP ya en su pila propia): el contexto saliente
/// deja de estar en uso por esta CPU y otra puede reclamarlo.
#[no_mangle]
pub extern "C" fn liberar_contexto_saliente() {
    let pc = crate::arch::percpu::actual();
    let p = pc.saliente.swap(0, core::sync::atomic::Ordering::SeqCst) as *mut Process;
    if p.is_null() { return; }
    unsafe {
        // [T-015/28 huérfanos] "¿Sigo siendo el proceso de esta CPU?" por el
        // REGISTRO de pid, no por `current_raw()`: con el fallback de éste, una
        // CPU ociosa (`pid==0`) creía estar ejecutando a `p` (el primer
        // `Running` de la tabla) y saltaba la liberación: `p` quedaba reclamado
        // (`en_cpu`) sin CPU que lo ejecutara. Sólo se salta la liberación si el
        // pid de esta CPU sigue nombrando a `p` (conmutación abortada, caso
        // legítimo).
        if (*p).en_cpu == crate::arch::percpu::indice_actual() as u8
            && crate::arch::percpu::pid_actual() != (*p).pid
        {
            (*p).en_cpu = crate::process::types::SIN_CPU;
        }
    }
}

#[no_mangle]
pub extern "C" fn schedule_tick(current_rsp: u64, saved_cs: u64) -> u64 {
    // [T-049] Despertares diferidos: un padre al que no se pudo despertar al
    // publicar el Zombie de su hijo (tabla ocupada) se atiende aqui, donde el
    // cerrojo se toma con `lock()` y no puede perderse.
    crate::process::consumir_despertar_pendiente();
    // [T-186] Avisos de IRQ con ruta aplazados por la interrupción (try_lock).
    crate::ipc::entregar_avisos_desde_tick();
    // [T-191] Despertar del lector del teclado que la IRQ 1 no pudo hacer.
    crate::arch::isr_handlers::despertar_stdin_desde_tick();

    let user_cs = (crate::arch::idt::USER_CS as u64) | 3;
    let in_user = saved_cs == user_cs;
    let kernel_preempt = !in_user && crate::arch::percpu::actual().preempt_ok.swap(false, core::sync::atomic::Ordering::SeqCst);

    // [Trazador] Muestreo del contador de programa para el profiler de silicio.
    // El frame capturado por isr_timer tiene el RIP en +376 y el RSP
    // interrumpido en +400, sea cual sea el anillo en el que se tomó la muestra.
    if current_rsp >= 0x1000 {
        let sample_rip = unsafe { core::ptr::read_volatile((current_rsp + 376) as *const u64) };
        let sample_rsp = unsafe { core::ptr::read_volatile((current_rsp + 400) as *const u64) };
        let pid = crate::arch::percpu::pid_actual();
        // [85ª, defecto 20] RIP interrumpido en el peor hueco del PIT (quién tenía IF=0).
        if crate::time::pit::IRQ0_HUECO_NUEVO.swap(0, core::sync::atomic::Ordering::Relaxed) != 0 {
            crate::time::pit::IRQ0_SITIO_RIP.store(sample_rip, core::sync::atomic::Ordering::Relaxed);
        }
        // [T-256] Cada CPU muestrea a su proceso actual. Antes sólo el BSP: un
        // proceso que corría entero en un AP no dejaba ni una muestra (la CI vio
        // `n=0/0` con el TSC midiendo 78 % para quemar_fnv). `sample` y la
        // atribución de símbolos sólo usan `try_lock`: desde el tick de un AP
        // pierden la muestra si el cerrojo está ocupado, nunca esperan.
        if pid != 0 && (in_user || sample_rip >= 0x1000) {
            crate::system::devsuite::sample(pid, sample_rip, sample_rsp, in_user);
        }
    }

    // [CONTROL DE TRABAJOS] ^C/^Z por la serie se atienden en cada tick,
    // lea o no stdin el proceso de primer plano. [E3c] Sólo el BSP (dueño de
    // la serie y de la consola); el tick de un AP no toca la TTY.
    if crate::arch::smp::is_bsp() { crate::process::tty_pump_from_irq(); }

    // [T-028] EL BARRIDO DE VENCIMIENTOS CORRE EN CADA TICK, venga la CPU de
    // modo usuario o esté ociosa en el núcleo. Antes vivía detrás del retorno
    // «si no vengo de modo usuario, no planifico», así que mientras todas las
    // CPUs estaban en el núcleo sin `preempt_ok` —justo el estado de un sistema
    // ocioso— NADIE despertaba a los que dormían con plazo. Medido con
    // la sonda de T-028 (borrada en T-222; la suite usa `sondas/t028_reloj.rs`)
    // sobre la imagen anterior: rachas de hasta
    // **150 ticks (1,5 s) sin un solo barrido**, con procesos `Blocked` con
    // plazo esperando. Es el mecanismo de T-028: dos plazos independientes que
    // no vencen a la vez. Despertar es barato (try_lock + recorrido) y no
    // cambia de contexto: sólo marca `Ready`.
    TICKS_CPU_TOTALES.fetch_add(1, core::sync::atomic::Ordering::Relaxed);
    unsafe { wake_blocked(); }
    // [2.2.0] BSP en su bucle ocioso (se fue allí por afinidad): como el tick de
    // un AP ocioso, toma el siguiente proceso listo.
    if crate::arch::smp::is_bsp() && crate::arch::percpu::pid_actual() == 0
        && crate::arch::smp::BSP_OCIOSO.load(core::sync::atomic::Ordering::SeqCst)
    {
        unsafe {
            let next = pick_next_ready();
            if next.is_null() { return 0; }
            crate::arch::smp::BSP_OCIOSO.store(false, core::sync::atomic::Ordering::SeqCst);
            preparar_cpu_para(next);
            { let _linea = crate::drivers::serial::process_line_block(); // una sola linea; process_traces
                serial::write_str("SCHED[0]: ocioso -> PID ");
                serial::write_usize((*next).pid as usize);
                serial::write_str("\n");
            }
            return (*next).kernel_rsp;
        }
    }
    if !in_user && !kernel_preempt {
        // [2.2.0] Tick dentro del núcleo (una syscall en curso). Antes se volvía
        // sin contarlo, así que un proceso que vive en syscalls (un bucle de
        // `clock_gettime`, `read` de /dev/zero) casi nunca agotaba su rodaja y
        // dejaba sin CPU a los demás de la misma CPU: medido con
        // `portix-bench desalojo` y TEST 4932, el otro proceso no corría hasta
        // que el bucle terminaba (2 s de espera). Ahora cuenta (tiempo de sistema) y, agotada la rodaja,
        // se marca `replanificar`: aquí no se puede cambiar de proceso, pero el
        // retorno de la syscall cede la CPU.
        unsafe { contar_tick_en_nucleo(); }
        vigilar_reloj_de_esperas();
        return 0;
    }
    unsafe {
        // [T-015/28 huérfanos] Identidad estricta: con el fallback de
        // `current_raw`, una CPU sin proceso (pid==0) atribuía este tick al
        // primer `Running` de la tabla: le guardaba un `kernel_rsp` foráneo y lo
        // des-promovía sin liberar su `en_cpu` (huérfano Ready+reclamado).
        let cur = current_estricto();
        if cur.is_null() {
            return 0;
        }
        // NOTE: cur.kernel_rsp is saved further below, only on the switching
        // path. Saving it on every tick left a stale frame pointer whenever
        // the process continued running (that stack region is then reused by
        // later syscalls) and a later claim could "resume" into unrelated
        // data (T-015/28 orphan factory).
        // [2.2.0] Sólo un tick DE VERDAD consume CPU. Una llamada voluntaria
        // (`schedule_desde_syscall`: dormir, futex, waitpid, sched_yield…) no
        // es un tick: antes sumaba 10 ms de `utime` en cada sueño (100 sueños
        // = 1 s de CPU inventado en `times()`), y `sched_yield` sólo cedía una
        // de cada diez llamadas, cuando ese «tick» de más agotaba la rodaja.
        // Tampoco es CPU un tick que interrumpe el `hlt` de una espera del núcleo
        // (`preempt_ok`, `wait_hlt_preemptible`): la CPU estaba parada por un
        // proceso dormido y antes se le apuntaba como tiempo de sistema.
        let voluntario = crate::arch::percpu::actual().en_syscall.load(core::sync::atomic::Ordering::SeqCst);
        if !voluntario {
            (*cur).ticks_used += 1;
            if !kernel_preempt {
                TICKS_CPU_OCUPADOS.fetch_add(1, core::sync::atomic::Ordering::Relaxed);
                if saved_cs == user_cs {
                    (*cur).utime += 1;
                    super::carga::tick_usuario();
                    contar_itimer(&mut (*cur).itimer_virt, cur, 26); // SIGVTALRM
                } else {
                    (*cur).stime += 1;
                    super::carga::tick_sistema();
                }
                contar_itimer(&mut (*cur).itimer_prof, cur, 27); // SIGPROF
            }
        }

        // (el barrido de vencimientos ya se hizo al entrar al tick)

        // [Señales] Entrega de señales pendientes antes de decidir el cambio
        // de contexto: el frame de Ring 3 ya está en el stack del kernel.
        // [T-025 E3a] Sólo desde IRQ0: si `schedule_tick` lo llamó una syscall
        // (sleep, yield, futex, waitpid…) el frame es el de la syscall y su RAX
        // es el NÚMERO de syscall; entregar aquí guardaba ese número como RAX
        // del usuario y, tras `sigreturn`, glibc veía p. ej. 230
        // (clock_nanosleep) como resultado. Antes lo tapaba `current_process_ref`
        // (devolvía None con el proceso en `Blocked`); con el PID por CPU se
        // destapó: "[Errno -230]" en `time.sleep` interrumpido por SIGALRM.
        let desde_syscall = crate::arch::percpu::actual().en_syscall.load(core::sync::atomic::Ordering::SeqCst);
        if in_user && !desde_syscall { let _ = crate::process::signals::deliver_pending(current_rsp, None); }

        // [2.2.0] Fuera de su máscara de afinidad (`sched_setaffinity` la cambió
        // mientras corría): cede la CPU aunque le quede rodaja.
        let fuera = fuera_de_su_mascara(cur);
        if (*cur).state == ProcessState::Running && (*cur).ticks_used < TIME_SLICE && !fuera {
            return 0;
        }

        let es_fin_rodaja = (*cur).state == ProcessState::Running;
        pick_sin_cerrojo().store(false, core::sync::atomic::Ordering::Relaxed);
        let mut next = pick_next_ready();
        // [2.2.0] La tabla estaba ocupada (otra CPU barre o elige) y esta
        // elección no puede esperar al próximo tick: se reintenta un momento.
        // - Fuera de su máscara (hasta 10 ms): antes volvía a usuario en la CPU
        //   que acababa de prohibirse y sólo se iba al final de su siguiente
        //   syscall; TEST 4936 vio `getcpu` = 1 tras fijarse a la CPU 0 (run
        //   47254694579).
        // - Llamada voluntaria desde una syscall (hasta 1 ms): `sched_yield`
        //   volvía sin ceder y el proceso lo repetía en vano mientras durara la
        //   contención; TEST 4932 vio 243 cesiones en 60 turnos (límite 240).
        // El cerrojo grande ya está suelto aquí (`schedule_desde_syscall`).
        if (fuera || voluntario) && next.is_null() && pick_sin_cerrojo().load(core::sync::atomic::Ordering::Relaxed) {
            ELECCION_REINTENTOS.fetch_add(1, core::sync::atomic::Ordering::Relaxed);
            let plazo = crate::time::pit::tsc_deadline_after_ms(if fuera { 10 } else { 1 });
            while crate::time::pit::read_tsc_now() <= plazo {
                core::hint::spin_loop();
                pick_sin_cerrojo().store(false, core::sync::atomic::Ordering::Relaxed);
                next = pick_next_ready();
                if !next.is_null() || !pick_sin_cerrojo().load(core::sync::atomic::Ordering::Relaxed) { break; }
            }
        }
        crate::arch::percpu::actual().replanificar.store(false, core::sync::atomic::Ordering::SeqCst);
        if next.is_null() || next == cur {
            if fuera && (*cur).state == ProcessState::Running && next.is_null()
                && !pick_sin_cerrojo().load(core::sync::atomic::Ordering::Relaxed)
            {
                dejar_cpu_por_afinidad(cur, current_rsp);
            }
            if es_fin_rodaja {
                RODAJA_FIN.fetch_add(1, core::sync::atomic::Ordering::Relaxed);
                if pick_sin_cerrojo().load(core::sync::atomic::Ordering::Relaxed) {
                    // [2.2.0] La tabla estaba ocupada (otra CPU barría o elegía):
                    // la rodaja SIGUE agotada y el próximo tick lo reintenta.
                    // Antes se ponía a cero ANTES de elegir y el proceso se
                    // llevaba otra rodaja entera: 4 a 8 de cada ~20 fines de
                    // rodaja, y huecos de 400 a 770 ms para el otro proceso.
                    RODAJA_SIN_CERROJO.fetch_add(1, core::sync::atomic::Ordering::Relaxed);
                    return 0;
                }
                RODAJA_SIN_OTRO.fetch_add(1, core::sync::atomic::Ordering::Relaxed);
            }
            (*cur).ticks_used = 0; // nadie más listo: rodaja nueva
            return 0;
        }
        if es_fin_rodaja { RODAJA_FIN.fetch_add(1, core::sync::atomic::Ordering::Relaxed); }
        (*cur).ticks_used = 0;

        // Check if current was blocked by SYS_SLEEP
        if (*cur).state == ProcessState::Running {
            (*cur).state = ProcessState::Ready;
        }
        // Save the outgoing context NOW that this CPU really abandons it (the
        // remaining epilogue plus the stub's `mov rsp`): a fresh live frame,
        // deep or at the syscall entry, never a stale snapshot.
        (*cur).kernel_rsp = current_rsp;
        // [E3d] Esta CPU abandona el contexto de `cur` (quedan sólo el epílogo
        // de esta función y el `mov rsp` del stub): otra CPU ya puede tomarlo.
        diferir_liberacion(cur);
        avisar_si_doble((*next).pid, "schedule_tick");
        // [2.2.0] Expropiado en un punto de espera del núcleo: estaba esperando,
        // así que el cambio es voluntario (`ru_nvcsw`) aunque siga `Running`.
        if kernel_preempt { crate::arch::percpu::actual().salida_en_espera.store(true, core::sync::atomic::Ordering::SeqCst); }

        (*next).state = ProcessState::Running;
        (*next).espera_interrumpible = crate::process::ESPERA_NO; // [T-190]
        (*next).en_cpu = crate::arch::percpu::indice_actual() as u8;
        (*next).ticks_used = 0;
        set_tss_rsp0((*next).kernel_stack_top as u64);
        crate::arch::percpu::fijar_pid_actual((*next).pid);

        // [CICLO v6.x] Los registros de depuración son por CPU: se cargan los
        // del proceso entrante (o se desactivan si no tiene watchpoints).
        crate::arch::debug_regs::apply_for(&*next);
        crate::arch::fpu::entrar(next);


        let current_cr3 = paging::read_cr3();
        if (*next).cr3 != current_cr3 {
            paging::write_cr3((*next).cr3);
        }

        // Preserve and restore FS_BASE (MSR 0xC0000100) across processes for thread-local storage (TLS)
        let low: u32;
        let high: u32;
        core::arch::asm!("rdmsr", in("ecx") 0xC0000100u32, out("eax") low, out("edx") high, options(nostack, preserves_flags));
        (*cur).fs_base = ((high as u64) << 32) | (low as u64);

        if (*cur).fs_base != (*next).fs_base {
            let n_low = (*next).fs_base as u32;
            let n_high = ((*next).fs_base >> 32) as u32;
            core::arch::asm!("wrmsr", in("ecx") 0xC0000100u32, in("eax") n_low, in("edx") n_high, options(nostack, preserves_flags));
        }

        { let _linea = crate::drivers::serial::process_line_block(); // [2.2.0] una sola linea; process_traces
            serial::write_str("SCHED[");
            serial::write_usize(crate::arch::percpu::indice_actual());
            serial::write_str("]: PID ");
            serial::write_usize((*cur).pid as usize);
            serial::write_str(" → ");
            serial::write_usize((*next).pid as usize);
            serial::write_str("\n");
        }

        (*next).kernel_rsp
    }
}

/// Called from `enter_ring3_asm` to save the return address for ring-3 exit.
#[no_mangle]
pub extern "C" fn process_save_ring3_ret_addr(ret_addr: u64) {
    unsafe {
        let cur = current_raw();
        if !cur.is_null() {
            (*cur).ring3_ret_addr = ret_addr;
        }
    }
}

/// Called from `ring3_exit_trampoline`.
#[no_mangle]
pub extern "C" fn process_get_ring3_ret_addr() -> u64 {
    unsafe {
        let cur = current_raw();
        if cur.is_null() { 0 } else { (*cur).ring3_ret_addr }
    }
}

extern "C" {
    fn switch_to_process_asm(rsp: u64) -> !;
}

/// Trampoline for ring-3 process exit.
#[no_mangle]
pub extern "C" fn process_exit_trampoline() -> ! {
    // SAFETY: solo se llega desde `ring3_exit_trampoline` (arch/isr.asm), en la pila de núcleo
    // del proceso que sale. `current_raw` da null (comprobado) o su ranura, que nadie más mueve
    // mientras corre aquí; el cerrojo grande, tomado lo primero, serializa la limpieza con las
    // demás CPU, y cada llamada `unsafe` de dentro cumple el contrato que documenta.
    unsafe {
        // [T-025 E3d] La limpieza (fds, tuberías, espacio de direcciones) toca
        // estado global: bajo el cerrojo grande. Se suelta del todo antes de
        // abandonar este contexto (salto a la consola, conmutación o bucle ocioso).
        crate::arch::bkl::tomar();
        if serial::trace_enabled() { serial::write_str("[EXIT-TR] bkl tomado\n"); }
        let mut ret_addr = process_get_ring3_ret_addr();

        // Clean up current process or transition to Zombie
        let cur = current_raw();
        if !cur.is_null() {
            let pid = (*cur).pid;
            let ppid = (*cur).ppid;
            let code = (*cur).exit_code;
            // [2.2.0] Lista robusta de futex (`exit_robust_list` de Linux) con el
            // espacio de direcciones del que muere todavía cargado. Ya vacía si
            // pasó por `limpiar_tid_y_despertar` o `execve`.
            crate::syscall::robusta::al_morir(&mut *cur);
            // [T-025 E3d] Antes de que nadie (el padre, desde otra CPU, en cuanto
            // vea Zombie) pueda desmontar este proceso: (1) esta CPU deja sus
            // tablas (el padre las libera al recoger) y (2) se queda con la
            // propiedad de este kernel stack, sobre el que aún ejecuta.
            {
                let kcr3 = paging::cr3_consola();
                if kcr3 != 0 && paging::read_cr3() != kcr3 { paging::write_cr3(kcr3); }
            }
            crate::process::diferir_pila_propia(pid);
            {
                let _table = PROCESS_TABLE.lock();
                (*cur).en_cpu = crate::process::types::SIN_CPU;
            }
            // Fatal signals and remote group closure now converge here.
            // Only the leader owns fds; cooperative exec must retain them.
            if !(*cur).exec_retirando && !(*cur).es_hilo {
                for fd in 0..MAX_FDS { super::fd_close(&mut *cur, fd); }
                crate::syscall::cerrojos::soltar_dueno((*cur).pid);
            }
            // [T-190, T-166] Sus hijos se quedan sin padre: pasan al pid 1, que los
            // recoge con `waitpid` (sin init, a ppid 0 y se recogen solos).
            if !(*cur).exec_retirando { crate::process::recoger_huerfanos(pid); }
            if (*cur).exec_retirando {
                let _table = PROCESS_TABLE.lock();
                // Secondary exec keeps the leader's identity, fds and mm.
                // Its kernel stack was deferred on THIS CPU above, so the
                // caller can later reap the slot without freeing our stack.
                (*cur).exec_estacionado = true;
                (*cur).espera_interrumpible = crate::process::ESPERA_NO; // [T-190] espera interna
                (*cur).state = ProcessState::Blocked;
                (*cur).sleep_until = 0;
                (*cur).sig_pending = 0;
                ret_addr = 0; // console continuation transfers to exec caller
                crate::arch::percpu::fijar_pid_actual(0);
                serial::write_str("[T033-EXEC] leader quiesced; ownership retained\n");
            } else if ppid != 0 {
                // [T-207] Su espacio (páginas, tablas, pila de usuario) se libera
                // YA, no cuando el padre lo recoja: un padre que no recoge no
                // retiene los marcos de sus hijos muertos. Esta CPU ya dejó el
                // CR3 (arriba); si otra lo tiene o queda un hilo vivo, a la cola.
                crate::process::liberar_mm_al_salir(pid);
                // If it has a parent, mark it as Zombie so parent can reap via waitpid()
                (*cur).state = ProcessState::Zombie;
                // [2.2.0] /proc/perfil_exec: fin del programa (tramo "vida") y
                // marca para el tramo "recoger".
                crate::syscall::perfil_exec::tramo(Some((&crate::syscall::perfil_exec::MARCA_EXEC, 1)), pid,
                                                   Some(&crate::syscall::perfil_exec::MARCA_ZOMBI));
                // Wake up parent if blocked
                let _guard_padre = PROCESS_TABLE.try_lock();
                if _guard_padre.is_none() {
                    serial::write_str("[T-049] tabla ocupada al publicar Zombie: despertar diferido al tick\n");
                    crate::process::apuntar_despertar(ppid);
                }
                if let Some(guard) = _guard_padre {
                    for p in &guard.processes {
                        let pp = p.as_ptr() as *mut Process;
                        if (*pp).pid == ppid {
                            // [T-001/FIFO] POSIX: SIGCHLD se genera al TERMINAR el hijo,
                            // no al recogerlo. `busybox sh` espera en `rt_sigsuspend`
                            // a que su manejador de SIGCHLD corra; con la señal sólo
                            // al reap (process_exit) el `wait` del shell no volvía.
                            (*pp).sig_pending |= 1u64 << 17;
                            crate::process::signals::note_sigchld();
                            // [FIX EXIT-DEADLOCK-3] Además de `Blocked`, se
                            // rescata al padre huérfano (`Running` sin CPU: un
                            // switch que no llegó a completarse lo dejó sin
                            // ejecutar y ningún wake lo tocaba).
                            if (*pp).state == ProcessState::Blocked
                                || ((*pp).state == ProcessState::Running
                                    && (*pp).en_cpu == crate::process::types::SIN_CPU) {
                                (*pp).state = ProcessState::Ready;
                            }
                        }
                    }
                }
            } else {
                process_exit(pid, code);
            }
        }

        // [FRENTE C] El proceso que termina deja los registros DR0-DR3/DR7
        // cargados en el CPU: hay que apagarlos aquí mismo o la siguiente
        // conmutación por `ret_addr` (vuelta al llamador del kernel) o la de
        // abajo heredan ranuras fantasma de un proceso muerto. Se vio en
        // `dbg --watch self 32`: "sólo quedan 2 libres" tras un objetivo que
        // salió con dos ranuras armadas.
        if serial::trace_enabled() { serial::write_str("[EXIT-TR] zombie publicado\n"); }
        crate::arch::debug_regs::disable_all();
        crate::arch::bkl::soltar_todo();
        if serial::trace_enabled() { serial::write_str("[EXIT-TR] bkl liberado\n"); }
        // [T-025 E3d] Esta CPU deja de pertenecer al proceso que sale: vuelve al
        // CR3 del núcleo. Con una sola CPU daba igual seguir sobre las tablas del
        // muerto (nadie reutilizaba sus marcos hasta el siguiente `run`); con dos,
        // el BSP esperaba aquí sobre el CR3 de `as` mientras gcc, en el AP, lo
        // recogía (`waitpid` libera sus tablas) y hacía `fork` (reutiliza esos
        // marcos como tablas nuevas): el PML4 del BSP pasaba a ser basura y la
        // siguiente traducción era un triple fallo (reinicio tras "FORK … 151").
        // No se usa el maestro en sí (ver `paging::cr3_consola`).
        {
            let kcr3 = paging::cr3_consola();
            if kcr3 != 0 && paging::read_cr3() != kcr3 { paging::write_cr3(kcr3); }
        }
        if serial::trace_enabled() { serial::write_str("[EXIT-TR] cr3 consola\n"); }
        if ret_addr != 0 {
            let r3 = crate::arch::percpu::ring3_ret_rsp_actual();
            let saved_rsp = if r3 != 0 { r3 } else { core::ptr::addr_of!(crate::__stack_top) as u64 };
            if serial::trace_enabled() { serial::write_str("[EXIT-TR] salto a la consola\n"); }
            core::arch::asm!("
                mov rsp, {0}
                jmp {1}
            ", in(reg) saved_rsp, in(reg) ret_addr, options(noreturn));
        } else {
            // [CONTROL DE TRABAJOS] Si nadie está listo pero quedan procesos
            // bloqueados (durmiendo, esperando a un hijo) o detenidos, el sistema
            // NO ha terminado: se espera en `hlt` con interrupciones hasta que el
            // temporizador despierte a alguno. Antes se "apagaba" para siempre,
            // p. ej. al morir el último proceso activo mientras un `sleep` dormía
            // y su shell esperaba en `waitpid`.
            let mut next = pick_next_ready();
            if next.is_null() {
                let quedan = || {
                    let Some(guard) = PROCESS_TABLE.try_lock() else { return true };
                    guard.processes.iter().any(|p| {
                        let q = p.as_ptr() as *const Process;
                        (*q).pid != 0 && matches!((*q).state, ProcessState::Blocked | ProcessState::Stopped | ProcessState::Ready)
                    })
                };
                // [T-025 E3c] Un AP no espera aquí: devuelve el núcleo a su bucle
                // ocioso (el BSP es quien vela por los bloqueados y la red).
                if !crate::arch::smp::is_bsp() { crate::arch::smp::ap_ir_a_ocioso(); }
                if quedan() {
                    if serial::trace_enabled() {
                        serial::write_str("SCHED: sin procesos listos; esperando a los bloqueados/detenidos\n");
                    }
                    while next.is_null() {
                        core::arch::asm!("sti; hlt; cli", options(nomem, nostack));
                        { let _g = crate::arch::bkl::Guard::tomar(); crate::net::poll(); }
                        wake_blocked();
                        next = pick_next_ready();
                        if next.is_null() && !quedan() { break; }
                    }
                }
            }
            if !next.is_null() {
                preparar_cpu_para(next);
                // [CICLO 50 / T1b] La conmutación por salida de proceso no
                // restauraba FS_BASE (TLS): el siguiente proceso heredaba el
                // puntero de hilo del que acababa de morir. Con dos binarios de
                // la misma imagen no se notaba (misma disposición virtual); con
                // `ld-musl` ejecutado como programa junto a `busybox-dyn`, el
                // hermano superviviente escribía por un puntero TLS ajeno (#PF
                // con CR2 basura). Aquí el proceso que sale ya no existe: sólo
                // se carga el FS_BASE del entrante.
                { let _linea = crate::drivers::serial::process_line_block(); // [2.2.0] una sola linea; process_traces
                    serial::write_str("SCHED[");
                    serial::write_usize(crate::arch::percpu::indice_actual());
                    serial::write_str("]: exit switch to PID ");
                    serial::write_usize((*next).pid as usize);
                    serial::write_str("\n");
                }
                switch_to_process_asm((*next).kernel_rsp);
            }
            if !crate::arch::smp::is_bsp() { crate::arch::smp::ap_ir_a_ocioso(); }
            if serial::trace_enabled() {
                serial::write_str("SCHED: all processes exited, halting\n");
            }
            loop { core::arch::asm!("hlt"); }
        }
    }
}

/// [T-025 E3a] `schedule_tick` invocado desde una syscall: mismo planificador,
/// pero sin entrega de señales sobre el frame de la syscall (ver comentario en
/// `schedule_tick`); las entrega el retorno de la syscall con `Some(resultado)`.
pub fn schedule_desde_syscall(current_rsp: u64, saved_cs: u64) -> u64 {
    let pc = crate::arch::percpu::actual();
    pc.en_syscall.store(true, core::sync::atomic::Ordering::SeqCst);
    // [T-025 E3d] Si se conmuta a otro proceso, este contexto de syscall se
    // abandona (el frame se reanuda por `iretq` directo a Ring 3): no puede
    // llevarse el cerrojo grande. Si no hay a quién conmutar, se retoma.
    let d_cgn = crate::arch::bkl::soltar_todo();
    let r = schedule_tick(current_rsp, saved_cs);
    if r == 0 { crate::arch::bkl::retomar(d_cgn); }
    // Si no hubo cambio de contexto seguimos en esta CPU y esta syscall; si lo
    // hubo, el frame entrante es otro: en ambos casos el indicador se apaga
    // (el planificador lo consulta sólo dentro de `schedule_tick`).
    crate::arch::percpu::actual().en_syscall.store(false, core::sync::atomic::Ordering::SeqCst);
    r
}

/// SYS_YIELD: give up the remainder of the current quantum.
pub fn yield_cpu() {
    unsafe {
        let cur = current_raw();
        if !cur.is_null() {
            (*cur).ticks_used = TIME_SLICE; // Force reschedule on next IRQ0
        }
    }
    unsafe { core::arch::asm!("sti"); }
}
