//! Despertar de procesos bloqueados y espera interrumpible.
//!
//! Separado de `process/scheduler.rs` en T-261, sin cambiar lo que hace.

// Sin deuda de `// SAFETY:` (RFC-0024, regla 7; T-214): clippy vigila que siga así.
#![deny(clippy::undocumented_unsafe_blocks)]

use super::*;

// [B / T-028] Contadores del despertador por tiempo. Si una espera con plazo
// no despierta, estos tres números dicen cuál de los modos de fallo fue: no se
// llamó (el tick vuelve antes de tiempo), el cerrojo estaba ocupado y se
// saltó el barrido, o el barrido corrió y despertó a alguien.
pub static WAKE_LLAMADAS: core::sync::atomic::AtomicU64 = core::sync::atomic::AtomicU64::new(0);
pub static WAKE_SIN_CERROJO: core::sync::atomic::AtomicU64 = core::sync::atomic::AtomicU64::new(0);
/// [2.2.0] Fin de rodaja: veces que se agotó, veces que la tabla estaba ocupada
/// (`pick_next_ready` sin cerrojo) y veces que no había nadie más listo.
pub static RODAJA_FIN: core::sync::atomic::AtomicU64 = core::sync::atomic::AtomicU64::new(0);
pub static RODAJA_SIN_CERROJO: core::sync::atomic::AtomicU64 = core::sync::atomic::AtomicU64::new(0);
pub static RODAJA_SIN_OTRO: core::sync::atomic::AtomicU64 = core::sync::atomic::AtomicU64::new(0);
/// Lo marca `pick_next_ready` (por CPU) cuando vuelve sin elegir porque la tabla estaba ocupada.
static PICK_SIN_CERROJO: [core::sync::atomic::AtomicBool; crate::arch::percpu::MAX_CPUS] =
    [const { core::sync::atomic::AtomicBool::new(false) }; crate::arch::percpu::MAX_CPUS];
pub(super) fn pick_sin_cerrojo() -> &'static core::sync::atomic::AtomicBool {
    &PICK_SIN_CERROJO[crate::arch::percpu::indice_actual().min(crate::arch::percpu::MAX_CPUS - 1)]
}
pub static WAKE_DESPERTADOS: core::sync::atomic::AtomicU64 = core::sync::atomic::AtomicU64::new(0);
/// Barridos en los que un plazo YA vencido seguía sin despertar (una vez por
/// episodio; mientras dure, cada barrido lo cuenta).
pub static ESPERA_ATASCADA: core::sync::atomic::AtomicU64 = core::sync::atomic::AtomicU64::new(0);
/// Tick del último barrido COMPLETO del despertador (0 = ninguno todavía).
pub static WAKE_ULTIMO_OK: core::sync::atomic::AtomicU64 = core::sync::atomic::AtomicU64::new(0);
/// Procesos vistos Blocked con plazo en ese último barrido.
pub static BLOQUEADOS_CON_PLAZO: core::sync::atomic::AtomicU64 = core::sync::atomic::AtomicU64::new(0);
/// Barridos seguidos sin poder tomar el cerrojo (el despertador está ciego).
pub static WAKE_SEGUIDOS_SIN_CERROJO: core::sync::atomic::AtomicU64 = core::sync::atomic::AtomicU64::new(0);
static AVISO_ESPERA: core::sync::atomic::AtomicU64 = core::sync::atomic::AtomicU64::new(0); // bandera 0/1
/// Peor racha de barridos seguidos sin cerrojo y peor hueco (en ticks) entre
/// dos barridos completos. Es el número que decide si un plazo puede quedarse
/// colgado: un barrido que se salta de vez en cuando no hace daño; uno que se
/// salta durante 100 ticks sí.
pub static WAKE_PEOR_SEGUIDOS: core::sync::atomic::AtomicU64 = core::sync::atomic::AtomicU64::new(0);
pub static WAKE_PEOR_HUECO_TICKS: core::sync::atomic::AtomicU64 = core::sync::atomic::AtomicU64::new(0);
/// Contadores ADITIVOS de huecos largos entre barridos. El máximo acumulado no
/// sirve para juzgar una ventana concreta (arrastra lo peor de toda la sesión,
/// incluida la carga de la JVM); estos sí se pueden restar.
pub static WAKE_HUECOS_20: core::sync::atomic::AtomicU64 = core::sync::atomic::AtomicU64::new(0);
pub static WAKE_HUECOS_100: core::sync::atomic::AtomicU64 = core::sync::atomic::AtomicU64::new(0);

pub unsafe fn wake_blocked() {
    use core::sync::atomic::Ordering as O;
    WAKE_LLAMADAS.fetch_add(1, O::Relaxed);
    let Some(guard) = PROCESS_TABLE.try_lock() else {
        // Antes esto era un `if let` que no dejaba rastro: el barrido se
        // saltaba en silencio y nadie sabía que el despertador había quedado
        // ciego justo cuando el cerrojo estaba ocupado.
        let seguidos = WAKE_SEGUIDOS_SIN_CERROJO.fetch_add(1, O::Relaxed) + 1;
        WAKE_SIN_CERROJO.fetch_add(1, O::Relaxed);
        if seguidos > WAKE_PEOR_SEGUIDOS.load(O::Relaxed) { WAKE_PEOR_SEGUIDOS.store(seguidos, O::Relaxed); }
        // [T-028] Si el barrido lleva 50 ticks seguidos sin poder tomar el
        // cerrojo, alguien lo retiene mientras espera: las esperas con plazo
        // se quedan colgadas y hay que decirlo, no dejarlo en silencio.
        if seguidos == 50 {
            serial::write_str("[ESPERA-ATASCADA] 50 barridos sin cerrojo de procesos (el despertador por tiempo esta ciego)\n");
            ESPERA_ATASCADA.fetch_add(1, O::Relaxed);
        }
        return;
    };
    // La hora debe tomarse con la tabla ya adquirida. Si se lee antes, otra
    // CPU puede completar un barrido más reciente y este hilo calcularía
    // `now - WAKE_ULTIMO_OK` con un `now` antiguo: wrapping_sub convertía ese
    // -1 en u64::MAX y el máximo quedaba contaminado para toda la sesión.
    let now = crate::time::pit::ticks();
    let mut con_plazo = 0u64;
    // [2.2.0] Señales de temporizadores POSIX dirigidas a otro hilo (segunda pasada).
    let mut tmr_fuera = [(0u64, 0u8, super::super::types::SigOrigen::default()); super::super::temporizadores::MAX_ENTREGAS];
    let mut tmr_n = 0usize;
    {
        for p in &guard.processes {
            let ptr = p.as_ptr() as *mut Process;
            if (*ptr).state != ProcessState::Dead {
                super::super::temporizadores::vencer(ptr, now, &mut tmr_fuera, &mut tmr_n);
            }
            if (*ptr).state == ProcessState::Blocked && (*ptr).sleep_until > 0 { con_plazo += 1; }
            if (*ptr).state != ProcessState::Dead {
                if (*ptr).state == ProcessState::Blocked && (*ptr).sleep_until > 0 {
                    // [E3d] Vencimiento con aritmética circular: antes "objetivo a más de
                    // 10 s" se trataba como desbordado y se despertaba al instante, así
                    // que `nanosleep(100 s)` volvía 0 enseguida (el `infinite_sleep` de la
                    // JVM tras un error fatal giraba a 29 MB de serie por minuto).
                    if (now.wrapping_sub((*ptr).sleep_until) as i64) >= 0 {
                        (*ptr).state = ProcessState::Ready;
                        (*ptr).sleep_until = 0;
                        WAKE_DESPERTADOS.fetch_add(1, O::Relaxed);
                        if serial::trace_enabled() {
                            serial::write_str("SCHED: wake PID ");
                            serial::write_usize((*ptr).pid as usize);
                            serial::write_str("\n");
                        }
                    }
                }
                if (*ptr).alarm_ticks > 0 && now >= (*ptr).alarm_ticks {
                    // [2.2.0] setitimer con intervalo: se rearma al siguiente
                    // múltiplo futuro (los periodos perdidos no se acumulan, Linux).
                    let iv = (*ptr).itimer_real_intervalo;
                    (*ptr).alarm_ticks = if iv > 0 {
                        (*ptr).alarm_ticks + ((now - (*ptr).alarm_ticks) / iv + 1) * iv
                    } else { 0 };
                    (*ptr).sig_pending |= 1 << 14; // SIGALRM (14)
                    // [T-001/FIFO] una señal despierta a quien espera en pause/sigsuspend/wait
                    if (*ptr).state == ProcessState::Blocked && (*ptr).sig_blocked & (1 << 14) == 0 {
                        (*ptr).state = ProcessState::Ready;
                    }
                }
            }
        }
    }
    // [HITO2] Antes de seguir se resuelven las esperas de futex SIN plazo: si el
    // que debía despertarlas murió, nadie lo va a hacer y el sistema entero se
    // queda en `hlt` (AUTOMOC de CMake). Se llama fuera del cerrojo de procesos
    // porque el vigilante toma el de la tabla de futex y, al despertar a alguien,
    // vuelve a entrar aquí.
    for &(destino, sig, origen) in tmr_fuera.iter().take(tmr_n) {
        for p in &guard.processes {
            let ptr = p.as_ptr() as *mut Process;
            if (*ptr).pid == destino && (*ptr).state != ProcessState::Dead {
                super::super::temporizadores::entregar(ptr, sig as u32, origen);
                break;
            }
        }
    }
    core::mem::drop(guard);
    crate::syscall::futex::destrabar_sin_plazo(now);
    let previo = WAKE_ULTIMO_OK.load(O::Relaxed);
    if previo != 0 {
        // No convertir una anomalía de orden en un hueco gigante: las
        // métricas deben descartarla, no afirmar una espera de 2^64 ticks.
        if let Some(hueco) = now.checked_sub(previo) {
            if hueco > WAKE_PEOR_HUECO_TICKS.load(O::Relaxed) { WAKE_PEOR_HUECO_TICKS.store(hueco, O::Relaxed); }
            if hueco > 20 { WAKE_HUECOS_20.fetch_add(1, O::Relaxed); }
            if hueco > 100 { WAKE_HUECOS_100.fetch_add(1, O::Relaxed); }
        }
    }
    WAKE_ULTIMO_OK.fetch_max(now, O::Relaxed);
    BLOQUEADOS_CON_PLAZO.store(con_plazo, O::Relaxed);
    WAKE_SEGUIDOS_SIN_CERROJO.store(0, O::Relaxed);
    AVISO_ESPERA.store(0, O::Relaxed);
}

/// [T-028] Vigilante del reloj de las esperas. En T-028 el `curl` quedó
/// `Blocked cpu 0 sleep_until 1799` más de 144 s y, a la vez, `tcp_wait_accept`
/// (tope de 1000 ticks) tampoco volvió: dos relojes distintos que no vencen es
/// la firma de que NO CORREN LOS TICKS o de que el barrido de vencimientos no
/// se ejecuta. Esto último puede pasar sin que nada avise: `schedule_tick`
/// vuelve antes de `wake_blocked` cuando la CPU no venía de modo usuario.
/// Se llama en cada tick ANTES de ese retorno, así que también vigila el ocio.
pub fn vigilar_reloj_de_esperas() {
    let now = crate::time::pit::ticks();
    if now < 300 { return; }
    let ultimo = WAKE_ULTIMO_OK.load(core::sync::atomic::Ordering::Relaxed);
    let rancio = if ultimo == 0 { now } else { now.wrapping_sub(ultimo) };
    if rancio < 300 { return; }
    if BLOQUEADOS_CON_PLAZO.load(core::sync::atomic::Ordering::Relaxed) == 0 { return; }
    // Un aviso por episodio: se vuelve a armar cuando el barrido vuelve a correr.
    if AVISO_ESPERA.swap(1, core::sync::atomic::Ordering::Relaxed) != 0 { return; }
    ESPERA_ATASCADA.fetch_add(1, core::sync::atomic::Ordering::Relaxed);
    let (l, sc, d) = (WAKE_LLAMADAS.load(core::sync::atomic::Ordering::Relaxed),
                      WAKE_SIN_CERROJO.load(core::sync::atomic::Ordering::Relaxed),
                      WAKE_DESPERTADOS.load(core::sync::atomic::Ordering::Relaxed));
    serial::write_str("[ESPERA-ATASCADA] el barrido no corre: ticks=");
    serial::write_usize(now as usize);
    serial::write_str(" ultimo_barrido=");
    serial::write_usize(ultimo as usize);
    serial::write_str(" bloqueados_con_plazo=");
    serial::write_usize(con_plazo_ultimo() as usize);
    serial::write_str(" llamadas=");
    serial::write_usize(l as usize);
    serial::write_str(" sin_cerrojo=");
    serial::write_usize(sc as usize);
    serial::write_str(" despertados=");
    serial::write_usize(d as usize);
    serial::write_str("\n");
}

fn con_plazo_ultimo() -> u64 {
    BLOQUEADOS_CON_PLAZO.load(core::sync::atomic::Ordering::Relaxed)
}

/// [PREEMPCIÓN EN KERNEL] Indica que el proceso actual está parado en un
/// punto de espera del kernel sin cerrojos tomados (`wait_hlt_preemptible`),
/// de modo que IRQ0 puede cambiar de proceso aunque CS sea de Ring 0. Se
/// limpia en cada cambio de contexto para que nunca "herede" otro proceso.
// [T-025 E3a] por CPU: `percpu::actual().preempt_ok`.

/// Espera un tick cediendo la CPU a otros procesos listos. Es la alternativa
/// a `sti; hlt; cli` en los bucles de espera de red/poll: antes, un `accept()`
/// o `recv()` bloqueante monopolizaba la CPU (el planificador sólo
/// expropiaba frames de Ring 3) y dos procesos no podían hablar entre sí por
/// el bucle local. Debe llamarse SIN cerrojos tomados.
pub fn wait_hlt_preemptible() {
    // SAFETY: `current_raw()` es el proceso de esta CPU (o nulo, que se comprueba) y no se libera
    // mientras corre; `sti; hlt; cli` sólo espera una interrupción, sin cerrojos tomados (lo exige
    // el contrato de arriba); el cerrojo grande se suelta y se retoma alrededor.
    unsafe {
        let cur = current_raw();
        if !cur.is_null() { (*cur).ticks_used = TIME_SLICE; }
        // [T-025 E3d] Punto de espera: se suelta el cerrojo grande para que
        // otra CPU pueda entrar al núcleo (el escritor de la tubería que este
        // lector espera, por ejemplo) y se retoma al despertar.
        let d_cgn = crate::arch::bkl::soltar_todo();
        crate::arch::percpu::actual().preempt_ok.store(true, core::sync::atomic::Ordering::SeqCst);
        // [T-112] Una IPI de replanificar que llegó entre dos `hlt` se atiende ahora.
        crate::arch::smp::resend_pending_reschedule();
        core::arch::asm!("sti; hlt; cli", options(nomem, nostack));
        crate::arch::percpu::actual().preempt_ok.store(false, core::sync::atomic::Ordering::SeqCst);
        crate::arch::bkl::retomar(d_cgn);
        // [T-112] Lo que el proceso escribió antes de esperar se ve ya en la consola.
        crate::ui::terminal_r3::pintar_pendiente();
        // [2.2.0] Volcado diferido de ext2 vencido: con todo el sistema esperando
        // (un shell en `read`) no hay finales de syscall que lo hagan. Sólo si
        // esta espera tenía el cerrojo grande y nadie tiene el VFS.
        crate::drivers::storage::vfs::volcar_si_vencido();
        // [T-026/b203] Cierre diferido del líder de consola. Cuando un hilo del
        // grupo muere en un AP, `cerrar_lider_dormido` deja al líder con
        // `salir_solo` + SIGKILL interno y estado Ready para que lo termine el
        // BSP. Si el líder está durmiendo en un bucle de espera que NO mira
        // señales (futex, nanosleep, poll, tcp…), ese aviso se perdía: el líder
        // volvía a dormirse y su `run` de consola esperaba para siempre (la
        // consola quedó sorda tras la JVM en la suite de T-042). Éste es el
        // punto único por el que pasa toda espera del núcleo, así que aquí se
        // completa el cierre, venga del bucle que venga; el RIP dice cuál era.
        let cur = crate::process::current_raw();
        if !cur.is_null() && (*cur).lider_salio && (*cur).salir_solo
            && !(*cur).es_hilo && (*cur).ppid == 0
            && ((*cur).sig_pending & (1u64 << crate::process::signals::SIGKILL as u64)) != 0 {
            { let _linea = crate::drivers::serial::bloque(); // [2.2.0] una sola linea en la serie
                crate::drivers::serial::write_str("[T-005] cierre diferido del lider completado en su espera: pid=");
                crate::drivers::serial::write_usize((*cur).pid as usize);
                crate::drivers::serial::write_str(" rip=");
                crate::drivers::serial::write_hex(crate::time::pit::rip_actual() as usize);
                crate::drivers::serial::write_str("\n");
            }
            let pid = (*cur).pid;
            crate::process::signals::preparar_terminacion_por_senal(crate::process::signals::SIGKILL, pid);
            process_exit_trampoline();
        }
    }
}
