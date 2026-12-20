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
    if !is_bsp() && !SMP_PLANIFICAR.load(Ordering::SeqCst) { return 0; }
    if crate::arch::percpu::pid_actual() == 0 { return 0; }
    if !crate::arch::percpu::actual().preempt_ok.load(Ordering::SeqCst) {
        // El proceso de esta CPU no está en el `hlt`: entre dos `hlt` de su espera (mirando sus
        // descriptores) o corriendo. Queda apuntado y la espera lo atiende antes de su `hlt`.
        let idx = crate::arch::percpu::indice_actual();
        if idx < MAX_CORES { RESCHEDULE_PENDING[idx].store(true, Ordering::SeqCst); }
        return 0;
    }
    crate::process::schedule_tick(frame_rsp, saved_cs)
}

/// [T-112] IPI de replanificar que llegó a una CPU sin su proceso en el `hlt` (ver arriba).
static RESCHEDULE_PENDING: [AtomicBool; MAX_CORES] = [const { AtomicBool::new(false) }; MAX_CORES];

/// [T-112] Lo llama `wait_hlt_preemptible` con `preempt_ok` ya puesto, justo antes de su `hlt`:
/// si una IPI de replanificar llegó a destiempo, esta CPU se la reenvía a sí misma y la atiende en
/// cuanto se abren las interrupciones, ya con `preempt_ok`.
pub fn resend_pending_reschedule() {
    let idx = crate::arch::percpu::indice_actual();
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
    for (idx, n) in NUCLEOS.iter().enumerate() {
        if n.apic_id.load(Ordering::Relaxed) == yo {
            n.ipi_recibidas.fetch_add(1, Ordering::SeqCst);
            match vector as u8 {
                IPI_VECTOR_PRUEBA => {
                    n.ipi_prueba.fetch_add(1, Ordering::SeqCst);
                    // [FIX EXIT-DEADLOCK-3] Patada del watchdog del BSP: este
                    // IPI ya despertó al AP del `hlt`; aquí se rearma además su
                    // temporizador LAPIC por si quedó parado (INIT=0) o en un
                    // estado que ya no dispara.
                    let p = n.lapic_periodo.load(Ordering::SeqCst);
                    if p > 0 {
                        lapic_escribir(
                            LAPIC_LVT_TIMER,
                            (1 << 17) | crate::arch::idt::VECTOR_TEMPORIZADOR_LAPIC as u32,
                        );
                        lapic_escribir(LAPIC_TIMER_INIT, p as u32);
                    }
                }
                IPI_VECTOR_TLB_FLUSH => {
                    n.ipi_tlb.fetch_add(1, Ordering::SeqCst);
                    unsafe { core::arch::asm!("mov {0}, cr3; mov cr3, {0}", out(reg) _, options(nostack)); }
                    TLB_ACUSES.fetch_add(1, Ordering::SeqCst);
                    TLB_ACUSES_CPU[idx].fetch_add(1, Ordering::SeqCst); // [FIX DEFECTO-24]
                }
                IPI_VECTOR_RESCHEDULE => {
                    n.ipi_replanificar.fetch_add(1, Ordering::SeqCst);
                    // [E3d] Si este AP está ejecutando un proceso, su bucle ocioso no
                    // corre y la tarea del BSP (`tr_en_ap`, `/proc/smp`, estrés) no
                    // se atendería nunca: se ejecuta aquí, dentro de la IPI (las
                    // tareas son cortas y seguras en IRQ: leen registros/contadores
                    // o toman cerrojos irqsave).
                    if crate::arch::percpu::pid_actual() != 0
                        && n.tarea_estado.compare_exchange(1, 2, Ordering::SeqCst, Ordering::SeqCst).is_ok() {
                        let f = n.tarea_fn.load(Ordering::SeqCst);
                        let arg = n.tarea_arg.load(Ordering::SeqCst);
                        let r = if f != 0 {
                            let f: fn(usize) -> u64 = unsafe { core::mem::transmute(f) };
                            f(arg)
                        } else { 0 };
                        n.tarea_resultado.store(r, Ordering::SeqCst);
                        n.tareas_ejecutadas.fetch_add(1, Ordering::SeqCst);
                        n.tarea_estado.store(3, Ordering::SeqCst);
                    }
                }
                crate::arch::idt::VECTOR_TEMPORIZADOR_LAPIC => {
                    // [E3b] Tick del temporizador LAPIC de este AP (no cuenta como IPI).
                    // [T-027] El temporal ya había incrementado `ipi_recibidas` al
                    // entrar por el manejador común; aquí se deshace. `fetch_sub`
                    // DESBORDA a u64::MAX si el contador está a 0 (el AP lleva
                    // ticks de sobra sin IPIs), y entonces `/proc/smp` publica un
                    // `FALLO` que no es del temporizador ni de la IPI: la prueba
                    // `T-025: ninguna IPI sin respuesta` fallaba por esto. Se
                    // satura en 0, que es lo que el contador significa.
                    let mut v = n.ipi_recibidas.load(Ordering::SeqCst);
                    while v != 0 {
                        match n.ipi_recibidas.compare_exchange_weak(v, v - 1, Ordering::SeqCst, Ordering::SeqCst) {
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
    lapic_escribir(LAPIC_EOI, 0);
}

// ── Envío de IPI por el ICR ─────────────────────────────────────────────────
fn icr_esperar_libre() -> bool {
    for _ in 0..200_000 {
        if lapic_leer(LAPIC_ICR_LOW) & ICR_DELIVERY_PENDING == 0 { return true; }
        core::hint::spin_loop();
    }
    false
}

pub(super) fn icr_enviar(apic_dest: u32, low: u32) -> bool {
    if !icr_esperar_libre() { return false; }
    lapic_escribir(LAPIC_ICR_HIGH, apic_dest << 24);
    lapic_escribir(LAPIC_ICR_LOW, low);
    icr_esperar_libre()
}

/// Envía una IPI de vector fijo al APIC ID destino. Devuelve `false` si la
/// LAPIC no aceptó la orden (no hay LAPIC programada o el ICR sigue ocupado).
pub fn send_ipi(dest_apic_id: u8, vector: u8) -> bool {
    if !INICIALIZADO.load(Ordering::SeqCst) { return false; }
    let _g = ICR_LOCK.lock();
    // [2.2.0] Sin esperar DESPUÉS a que se entregue (como el xAPIC de Linux:
    // sólo antes de escribir): con KVM cada lectura del ICR es una salida de
    // la VM, y la siguiente IPI ya espera a que esté libre. INIT/SIPI, al
    // arrancar los AP, siguen esperando en `icr_enviar`.
    if !icr_esperar_libre() { return false; }
    lapic_escribir(LAPIC_ICR_HIGH, (dest_apic_id as u32) << 24);
    lapic_escribir(LAPIC_ICR_LOW, ICR_FIXED | vector as u32);
    true
}

/// Envía una IPI a todos los núcleos salvo el actual. Devuelve cuántos AP en
/// línea había como destinatarios (0 si sólo hay un núcleo).
pub fn broadcast_ipi(vector: u8) -> usize {
    let aps = nucleos_en_linea().saturating_sub(1);
    if aps == 0 || !INICIALIZADO.load(Ordering::SeqCst) { return 0; }
    let _g = ICR_LOCK.lock();
    if !icr_esperar_libre() { return 0; }
    lapic_escribir(LAPIC_ICR_HIGH, 0);
    lapic_escribir(LAPIC_ICR_LOW, ICR_DEST_ALL_EXCLUDING_SELF | ICR_FIXED | vector as u32);
    aps
}

/// Prueba de ida y vuelta: envía 0xF0 al AP `idx`, espera a que SU contador
/// avance. Devuelve `(contador_antes, contador_despues, ok)`.
pub fn probar_ipi(idx: usize) -> (u64, u64, bool) {
    if idx >= MAX_CORES || !NUCLEOS[idx].en_linea.load(Ordering::SeqCst)
        || NUCLEOS[idx].es_bsp.load(Ordering::SeqCst) {
        return (0, 0, false);
    }
    let apic = NUCLEOS[idx].apic_id.load(Ordering::SeqCst);
    let antes = NUCLEOS[idx].ipi_prueba.load(Ordering::SeqCst);
    if !send_ipi(apic as u8, IPI_VECTOR_PRUEBA) { return (antes, antes, false); }
    for _ in 0..1000 {               // hasta 10 ms
        if NUCLEOS[idx].ipi_prueba.load(Ordering::SeqCst) > antes {
            return (antes, NUCLEOS[idx].ipi_prueba.load(Ordering::SeqCst), true);
        }
        esperar_us(10);
    }
    (antes, NUCLEOS[idx].ipi_prueba.load(Ordering::SeqCst), false)
}
