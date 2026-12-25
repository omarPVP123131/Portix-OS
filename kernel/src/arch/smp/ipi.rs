//! Interrupciones entre procesadores (IPI).
//!
//! Separado de `arch/smp.rs` sin cambios en el código (T-262).

use super::*;

/// [T-112] IPI de replanificar (stub `ipi_stub_f2`). Además de lo común, si esta CPU tiene un
/// proceso esperando en el `hlt` de una llamada al sistema (`wait_hlt_preemptible`, con
/// `preempt_ok`), lo expropia como haría el tick: el que se despertó para esta CPU corre ya.
/// Antes esperaba al siguiente tick: con el bash de la Terminal del escritorio dormido en un AP,
/// un proceso fijado a ese AP tardaba 10 ms en cada despertar (TEST 4937: 1 s en vez de 15 ms).
/// En el BSP es lo que hace `irq0_handler` sin contar el tick del PIT.
#[no_mangle]
pub extern "C" fn ipi_reschedule_rust(frame_rsp: u64, saved_cs: u64) -> u64 {
    ipi_handler_rust(IPI_VECTOR_RESCHEDULE as u32);
    F2_RECV.fetch_add(1, Ordering::Relaxed);
    let es_bsp = is_bsp();
    if es_bsp { F2_RECV_BSP.fetch_add(1, Ordering::Relaxed); }
    if !es_bsp && !SMP_SCHEDULE.load(Ordering::SeqCst) { return 0; }
    if crate::arch::percpu::pid_actual() == 0 {
        // [T-287] CPU ociosa: la IPI de replanificar ES el timbre del bucle
        // ocioso. En el BSP —el único que puede tomar procesos con continuación
        // de consola (`ring3_ret_addr != 0`, p. ej. el `run` en primer plano)—
        // elegir YA un proceso Ready; antes la IPI se ignoraba aquí y el
        // despertado esperaba al próximo tick del PIT (10 ms). Es el mismo
        // esquema de la rama BSP_IDLE de `schedule_tick`.
        if is_bsp() && BSP_IDLE.load(Ordering::SeqCst) {
            // SAFETY: las dos llamadas inseguras toman/reclaman un proceso Ready
            // bajo el cerrojo de la tabla y preparan su contexto, igual que la
            // rama BSP_IDLE de `schedule_tick`; el RSP devuelto se entrega al
            // stub asm para la conmutación (RELEASE_OUTGOING incluido).
            let next = unsafe {
                let n = crate::process::scheduler::pick_next_ready();
                if !n.is_null() {
                    BSP_IDLE.store(false, Ordering::SeqCst);
                    crate::process::scheduler::prepare_cpu_for(n);
                }
                n
            };
            if !next.is_null() {
                F2_IDLE_PICK.fetch_add(1, Ordering::Relaxed);
                if crate::drivers::serial::trace_enabled() {
                    crate::drivers::serial::write_str("SCHED[0]: IPI ocioso -> PID ");
                    // SAFETY: `next` no es null (comprobado arriba) y su ranura sigue
                    // válida: sólo se lee el pid para el rótulo de la serie.
                    crate::drivers::serial::write_usize(unsafe { (*next).pid } as usize);
                    crate::drivers::serial::write_str("\n");
                }
                // SAFETY: `next` no es null y sigue reclamado por esta CPU (Running,
                // en_cpu nuestro, sin nadie que lo libere mientras la IPI corre);
                // se devuelve el RSP que el stub asm usará para conmutar.
                return unsafe { (*next).kernel_rsp };
            }
        }
        return 0;
    }
    if !crate::arch::percpu::actual().preempt_ok.load(Ordering::SeqCst) {
        // [T-287] Frame de Ring 3 en el BSP: es un frame de usuario, abandonable
        // en esta misma interrupción. Agotando la rodaja, `schedule_tick` rota ya
        // hacia el despertado —el waker no puede tomar a un proceso de consola y
        // dejarlo para el próximo tick costaba 10 ms por despertar (pthread_join
        // medía 9990 µs)—. Es la misma arquitectura del tick del LAPIC: el stub
        // asm conmuta al RSP que devuelva `schedule_tick`.
        if is_bsp() && (saved_cs & 3) == 3 {
            // SAFETY: `current_strict`/`ticks_used` son la contabilidad de rodaja
            // del proceso de esta CPU, sin cerrojos (igual que `count_kernel_tick`,
            // que puede interrumpir a quien tiene la tabla); un frame de Ring 3 no
            // tiene cerrojo grande tomado.
            unsafe {
                let cur = crate::process::scheduler::current_strict();
                if !cur.is_null() && (*cur).state == crate::process::ProcessState::Running {
                    (*cur).ticks_used = crate::process::TIME_SLICE;
                }
            }
            let r = crate::process::schedule_tick(frame_rsp, saved_cs);
            if r != 0 { F2_RING3_SW.fetch_add(1, Ordering::Relaxed); }
            return r;
        }
        // El proceso de esta CPU no está en el `hlt`: entre dos `hlt` de su espera (mirando sus
        // descriptores) o corriendo. Queda apuntado y la espera lo atiende antes de su `hlt`.
        let idx = crate::arch::percpu::current_index();
        if idx < MAX_CORES { RESCHEDULE_PENDING[idx].store(true, Ordering::SeqCst); }
        // [T-287] Y si está a medio de una syscall, agotar su rodaja y marcar
        // `replanificar`: su próximo retorno de syscall cede en
        // `yield_if_slice_spent` (que exige rodaja agotada Y la marca) y el
        // despertado corre en µs, no en el próximo tick (10 ms perdidos por
        // despertar; pthread_join medía 9990 µs por esto).
        // SAFETY: `current_strict`/`ticks_used` son la contabilidad de rodaja del
        // proceso de esta CPU, sin cerrojos (igual que `count_kernel_tick`, que
        // puede interrumpir a quien tiene la tabla); `replanificar` es una
        // atómica por CPU.
        unsafe {
            let cur = crate::process::scheduler::current_strict();
            if !cur.is_null() && (*cur).state == crate::process::ProcessState::Running {
                (*cur).ticks_used = crate::process::TIME_SLICE;
            }
        }
        crate::arch::percpu::actual().replanificar.store(true, Ordering::SeqCst);
        return 0;
    }
    let r = crate::process::schedule_tick(frame_rsp, saved_cs);
    if r != 0 { F2_TICK_SW.fetch_add(1, Ordering::Relaxed); }
    r
}

/// [T-112] IPI de replanificar que llegó a una CPU sin su proceso en el `hlt` (ver arriba).
static RESCHEDULE_PENDING: [AtomicBool; MAX_CORES] = [const { AtomicBool::new(false) }; MAX_CORES];

// [T-287] Telemetría de la IPI de replanificar: cuántas llegan, cuántas al
// BSP, y por qué rama conmutaron (Ring 3, bucle ocioso del BSP, tick en `hlt`).
pub static F2_RECV: core::sync::atomic::AtomicU64 = core::sync::atomic::AtomicU64::new(0);
pub static F2_RECV_BSP: core::sync::atomic::AtomicU64 = core::sync::atomic::AtomicU64::new(0);
pub static F2_RING3_SW: core::sync::atomic::AtomicU64 = core::sync::atomic::AtomicU64::new(0);
pub static F2_IDLE_PICK: core::sync::atomic::AtomicU64 = core::sync::atomic::AtomicU64::new(0);
pub static F2_TICK_SW: core::sync::atomic::AtomicU64 = core::sync::atomic::AtomicU64::new(0);

/// [T-112] Lo llama `wait_hlt_preemptible` con `preempt_ok` ya puesto, justo antes de su `hlt`:
/// si una IPI de replanificar llegó a destiempo, esta CPU se la reenvía a sí misma y la atiende en
/// cuanto se abren las interrupciones, ya con `preempt_ok`.
pub fn resend_pending_reschedule() {
    let idx = crate::arch::percpu::current_index();
    if idx >= MAX_CORES || !RESCHEDULE_PENDING[idx].swap(false, Ordering::SeqCst) { return; }
    let _ = send_ipi(current_cpu_id() as u8, IPI_VECTOR_RESCHEDULE);
}

/// Manejador común de IPI (lo invocan los stubs `ipi_stub_f0/f1/f2` de isr.asm
/// en el núcleo que RECIBE la interrupción).
#[no_mangle]
pub extern "C" fn ipi_handler_rust(vector: u32) {
    crate::process::cpu_stats::local_interrupt();
    // [2.2.0] Del bloque por CPU, no de la LAPIC (una salida de la VM menos por IPI).
    let yo = current_cpu_id() as u32;
    for (idx, n) in CORES.iter().enumerate() {
        if n.apic_id.load(Ordering::Relaxed) == yo {
            n.ipi_received.fetch_add(1, Ordering::SeqCst);
            match vector as u8 {
                IPI_TEST_VECTOR => {
                    n.ipi_test.fetch_add(1, Ordering::SeqCst);
                    // [FIX EXIT-DEADLOCK-3] Patada del watchdog del BSP: este
                    // IPI ya despertó al AP del `hlt`; aquí se rearma además su
                    // temporizador LAPIC por si quedó parado (INIT=0) o en un
                    // estado que ya no dispara.
                    let p = n.lapic_period.load(Ordering::SeqCst);
                    if p > 0 {
                        lapic_write(
                            LAPIC_LVT_TIMER,
                            (1 << 17) | crate::arch::idt::VECTOR_LAPIC_TIMER as u32,
                        );
                        lapic_write(LAPIC_TIMER_INIT, p as u32);
                    }
                }
                crate::arch::idt::VECTOR_IPI_NOTIFY => {
                    // [T-075] Aviso del modelo de reclamación: publicar las
                    // reservas de esta CPU ya (en IRQ no se libera memoria: el
                    // intento de liberar lo hace el siguiente tick).
                    n.ipi_notify.fetch_add(1, Ordering::SeqCst);
                    crate::sync::generations::publish_on_notify();
                }
                IPI_VECTOR_TLB_FLUSH => {
                    n.ipi_tlb.fetch_add(1, Ordering::SeqCst);
                    unsafe { core::arch::asm!("mov {0}, cr3; mov cr3, {0}", out(reg) _, options(nostack)); }
                    TLB_ACKS.fetch_add(1, Ordering::SeqCst);
                    TLB_ACKS_CPU[idx].fetch_add(1, Ordering::SeqCst); // [FIX DEFECTO-24]
                }
                IPI_VECTOR_RESCHEDULE => {
                    n.ipi_replanificar.fetch_add(1, Ordering::SeqCst);
                    // [E3d] Si este AP está ejecutando un proceso, su bucle ocioso no
                    // corre y la tarea del BSP (`tr_en_ap`, `/proc/smp`, estrés) no
                    // se atendería nunca: se ejecuta aquí, dentro de la IPI (las
                    // tareas son cortas y seguras en IRQ: leen registros/contadores
                    // o toman cerrojos irqsave).
                    if crate::arch::percpu::pid_actual() != 0
                        && n.task_state.compare_exchange(1, 2, Ordering::SeqCst, Ordering::SeqCst).is_ok() {
                        let f = n.task_fn.load(Ordering::SeqCst);
                        let arg = n.task_arg.load(Ordering::SeqCst);
                        let r = if f != 0 {
                            let f: fn(usize) -> u64 = unsafe { core::mem::transmute(f) };
                            f(arg)
                        } else { 0 };
                        n.task_result.store(r, Ordering::SeqCst);
                        n.tasks_executed.fetch_add(1, Ordering::SeqCst);
                        n.task_state.store(3, Ordering::SeqCst);
                    }
                }
                crate::arch::idt::VECTOR_LAPIC_TIMER => {
                    // [E3b] Tick del temporizador LAPIC de este AP (no cuenta como IPI).
                    // [T-027] El temporal ya había incrementado `ipi_received` al
                    // entrar por el manejador común; aquí se deshace. `fetch_sub`
                    // DESBORDA a u64::MAX si el contador está a 0 (el AP lleva
                    // ticks de sobra sin IPIs), y entonces `/proc/smp` publica un
                    // `FALLO` que no es del temporizador ni de la IPI: la prueba
                    // `T-025: ninguna IPI sin respuesta` fallaba por esto. Se
                    // satura en 0, que es lo que el contador significa.
                    let mut v = n.ipi_received.load(Ordering::SeqCst);
                    while v != 0 {
                        match n.ipi_received.compare_exchange_weak(v, v - 1, Ordering::SeqCst, Ordering::SeqCst) {
                            Ok(_) => break,
                            Err(actual) => v = actual,
                        }
                    }
                    crate::arch::percpu::actual().ticks_lapic.fetch_add(1, Ordering::Relaxed);
                }
                _ => {}
            }
            break;
        }
    }
    lapic_write(LAPIC_EOI, 0);
}

// ── Envío de IPI por el ICR ─────────────────────────────────────────────────
fn icr_wait_idle() -> bool {
    for _ in 0..200_000 {
        if lapic_read(LAPIC_ICR_LOW) & ICR_DELIVERY_PENDING == 0 { return true; }
        core::hint::spin_loop();
    }
    false
}

pub(super) fn icr_send(apic_dest: u32, low: u32) -> bool {
    if !icr_wait_idle() { return false; }
    lapic_write(LAPIC_ICR_HIGH, apic_dest << 24);
    lapic_write(LAPIC_ICR_LOW, low);
    icr_wait_idle()
}

/// Envía una IPI de vector fijo al APIC ID destino. Devuelve `false` si la
/// LAPIC no aceptó la orden (no hay LAPIC programada o el ICR sigue ocupado).
/// [T-286] Toma `ICR_LOCK` con las interrupciones cerradas en esta CPU y las
/// restaura al soltarlo. Con IF=1 (lo deja así `wait_hlt_preemptible` con
/// `preempt_ok` puesto, o cualquier llamador que ya las abrió) una
/// interrupción dentro de la sección —la propia IPI de replanificar que esta
/// CPU se envía en `resend_pending_reschedule`— podía cambiar de proceso con
/// el cerrojo tomado: el siguiente `send_ipi` de cualquier CPU giraba para
/// siempre con el cerrojo grande en la mano, y la otra CPU giraba en
/// `bkl::acquire` (`pipe 5 cross` con `pipe_poll_us` = 0).
fn with_icr_lock<R>(f: impl FnOnce() -> R) -> R {
    let rflags: u64;
    // SAFETY: sólo guarda RFLAGS y cierra IF en esta CPU; se restaura abajo.
    unsafe { core::arch::asm!("pushfq; pop {}; cli", out(reg) rflags, options(nomem)); }
    let r = {
        let _g = ICR_LOCK.lock();
        f()
    };
    if rflags & (1 << 9) != 0 {
        // SAFETY: IF estaba abierto al entrar; el cerrojo ya está suelto.
        unsafe { core::arch::asm!("sti", options(nomem, nostack)); }
    }
    r
}

pub fn send_ipi(dest_apic_id: u8, vector: u8) -> bool {
    if !INICIALIZADO.load(Ordering::SeqCst) { return false; }
    with_icr_lock(|| send_ipi_locked(dest_apic_id, vector))
}

fn send_ipi_locked(dest_apic_id: u8, vector: u8) -> bool {
    // [2.2.0] Sin esperar DESPUÉS a que se entregue (como el xAPIC de Linux:
    // sólo antes de escribir): con KVM cada lectura del ICR es una salida de
    // la VM, y la siguiente IPI ya espera a que esté libre. INIT/SIPI, al
    // arrancar los AP, siguen esperando en `icr_send`.
    if !icr_wait_idle() { return false; }
    lapic_write(LAPIC_ICR_HIGH, (dest_apic_id as u32) << 24);
    lapic_write(LAPIC_ICR_LOW, ICR_FIXED | vector as u32);
    true
}

/// Envía una IPI a todos los núcleos salvo el actual. Devuelve cuántos AP en
/// línea había como destinatarios (0 si sólo hay un núcleo).
pub fn broadcast_ipi(vector: u8) -> usize {
    let aps = cores_online().saturating_sub(1);
    if aps == 0 || !INICIALIZADO.load(Ordering::SeqCst) { return 0; }
    with_icr_lock(|| {
        if !icr_wait_idle() { return 0; }
        lapic_write(LAPIC_ICR_HIGH, 0);
        lapic_write(LAPIC_ICR_LOW, ICR_DEST_ALL_EXCLUDING_SELF | ICR_FIXED | vector as u32);
        aps
    })
}

/// Prueba de ida y vuelta: envía 0xF0 al AP `idx`, espera a que SU contador
/// avance. Devuelve `(contador_antes, contador_despues, ok)`.
pub fn test_ipi(idx: usize) -> (u64, u64, bool) {
    if idx >= MAX_CORES || !CORES[idx].online.load(Ordering::SeqCst)
        || CORES[idx].es_bsp.load(Ordering::SeqCst) {
        return (0, 0, false);
    }
    let apic = CORES[idx].apic_id.load(Ordering::SeqCst);
    let before = CORES[idx].ipi_test.load(Ordering::SeqCst);
    if !send_ipi(apic as u8, IPI_TEST_VECTOR) { return (before, before, false); }
    for _ in 0..1000 {               // hasta 10 ms
        if CORES[idx].ipi_test.load(Ordering::SeqCst) > before {
            return (before, CORES[idx].ipi_test.load(Ordering::SeqCst), true);
        }
        wait_us(10);
    }
    (before, CORES[idx].ipi_test.load(Ordering::SeqCst), false)
}
