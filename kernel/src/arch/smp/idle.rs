//! Vigilancia de las CPU secundarias, tic local y bucles ociosos.
//!
//! Separado de `arch/smp.rs` sin cambios en el código (T-262).

use super::*;

// ── Consultas ───────────────────────────────────────────────────────────────
// ── [T-025 E3c] Planificación de procesos en los AP ───────────────────────────
/// Interruptor global (`smp on|off` en la consola). **Encendido por defecto
/// desde la 85ª parte (b199)**: la suite completa pasó dos veces seguidas con
/// `smp on` (87a/87b, b198), así que el segundo núcleo planifica desde el
/// arranque sin que nadie lo pida. `smp off` sigue siendo el control negativo.
/// [T-027] Ticks del LAPIC de los AP que no se entregaron y hubo que compensar
/// con el TSC (se publica en `/proc/smp` como `lapic_lost`).
pub static LAPIC_TICKS_LOST: AtomicU64 = AtomicU64::new(0);

// [FIX EXIT-DEADLOCK-3] Watchdog del BSP sobre el latido de los AP. Si un AP
// deja de entregar ticks de su LAPIC (T-027 llevado al extremo bajo carga del
// anfitrión: el temporizador deja de disparar y la CPU se queda en `hlt`), los
// contextos que allí aparcan (p. ej. un padre en `epoll_wait`) no re-chequean
// jamás y todo el sistema se congela con la CPU ociosa. El PIT del BSP es
// fiable (360k ticks/h sin pérdidas): cada tick vigila y, ante el silencio,
// manda un IPI de prueba —los IPIs se entregan por mensaje, no por el
// temporizador muerto— que despierta al AP y rearma su LAPIC.
static AP_HEARTBEAT: [AtomicU64; MAX_CORES] = [const { AtomicU64::new(0) }; MAX_CORES];
static AP_SILENCE: [AtomicU32; MAX_CORES] = [const { AtomicU32::new(0) }; MAX_CORES];
pub static AP_KICKS: AtomicU64 = AtomicU64::new(0);

/// Llamada desde `pit_tick` (sólo el BSP). `ticks_lapic` es el latido real de
/// cada AP (lo incrementa `ap_tick_rust`); si un AP online deja de avanzar en
/// 50 ticks (0,5 s) se le espabila, y después cada 500 (5 s) mientras siga mudo.
pub fn watch_idle_aps() {
    for i in 0..MAX_CORES {
        let n = &CORES[i];
        if !n.online.load(Ordering::SeqCst) || n.es_bsp.load(Ordering::SeqCst) {
            continue;
        }
        let t = crate::arch::percpu::by_index(i).ticks_lapic.load(Ordering::SeqCst);
        if t != AP_HEARTBEAT[i].load(Ordering::SeqCst) {
            AP_HEARTBEAT[i].store(t, Ordering::SeqCst);
            AP_SILENCE[i].store(0, Ordering::SeqCst);
            continue;
        }
        let s = AP_SILENCE[i].fetch_add(1, Ordering::SeqCst) + 1;
        if s == 50 || s % 500 == 0 {
            let apic = n.apic_id.load(Ordering::SeqCst) as u8;
            if apic != 0 && send_ipi(apic, IPI_TEST_VECTOR) {
                AP_KICKS.fetch_add(1, Ordering::SeqCst);
            }
        }
    }
}

pub(super) static SMP_SCHEDULE: AtomicBool = AtomicBool::new(true);
/// [2.2.0] CR0 de cada CPU al terminar su arranque (0 = no arrancó).
pub static CORES_CR0: [AtomicU64; MAX_CORES] = [const { AtomicU64::new(0) }; MAX_CORES];

pub fn read_cr0() -> u64 {
    let cr0: u64;
    unsafe { core::arch::asm!("mov {}, cr0", out(reg) cr0, options(nomem, nostack, preserves_flags)); }
    cr0
}

pub fn smp_scheduling_active() -> bool { SMP_SCHEDULE.load(Ordering::SeqCst) }
pub fn set_smp_scheduling(on: bool) { SMP_SCHEDULE.store(on, Ordering::SeqCst); }

/// Tick del temporizador LAPIC de un AP (vector 0xF3, desde `ap_timer_handler`).
/// Devuelve 0 (seguir donde estaba) o el RSP de núcleo de otro proceso.
#[no_mangle]
pub extern "C" fn ap_tick_rust(frame_rsp: u64, saved_cs: u64) -> u64 {
    lapic_write(LAPIC_EOI, 0);
    crate::process::cpu_stats::local_interrupt();
    // [T-027] Compensación de ticks perdidos, igual que `pit_tick` en el BSP.
    // Medido en QEMU TCG: `ticks_lapic` del AP 16 % por debajo del PIT/TSC del
    // BSP, y el desvío CRECE con el tiempo (0,8 % -> 4,3 % -> 16 %), que es la
    // firma de perder interrupciones, no de medir mal. Sin esto, el reloj del AP
    // se queda corto y lo hereda CLOCK_MONOTONIC de lo que corre allí.
    {
        let now = unsafe { core::arch::x86_64::_rdtsc() };
        let before = crate::arch::percpu::actual().tsc_last_tick.swap(now, Ordering::Relaxed);
        let hz = crate::time::pit::tsc_hz_estimate();
        let mut inc = 1u64;
        if before != 0 && hz > 0 {
            // Ticks del LAPIC que deberían haber pasado en `ahora - antes`.
            let per_tick = (hz / crate::time::pit::PIT_HZ as u64).max(1);
            let gap = now.wrapping_sub(before);
            if gap * 2 >= per_tick * 3 {
                let lost = (gap / per_tick).saturating_sub(1).min(1_000_000);
                if lost > 0 {
                    LAPIC_TICKS_LOST.fetch_add(lost, Ordering::Relaxed);
                    inc += lost;
                }
            }
        }
        crate::arch::percpu::actual().ticks_lapic.fetch_add(inc, Ordering::Relaxed);
    }
    // [2.2.0] Salida agrupada de la consola virtio: si el tick del BSP no la
    // envía (colgado con IF=0), la envía un AP.
    crate::drivers::virtio_console::flush_if_stale();
    if !SMP_SCHEDULE.load(Ordering::SeqCst) { return 0; }
    let pid = crate::arch::percpu::pid_actual();
    if pid != 0 {
        // Un proceso corre en este AP: mismo planificador que IRQ0 en el BSP.
        return crate::process::schedule_tick(frame_rsp, saved_cs);
    }
    // Bucle ocioso: ¿hay algo listo para este núcleo? (Nunca mientras ejecuta
    // una tarea de núcleo encargada por el BSP: se abandonaría a medias.)
    let idx = crate::arch::percpu::current_index();
    if CORES[idx.min(MAX_CORES - 1)].task_state.load(Ordering::SeqCst) != 0
        && CORES[idx.min(MAX_CORES - 1)].task_state.load(Ordering::SeqCst) != 3 { return 0; }
    unsafe {
        let next = crate::process::pick_next_ready();
        if next.is_null() { return 0; }
        #[cfg(portix_tlb_fault_test)]
        crate::process::exec_test_dispatch_pause(next);
        CORES[idx.min(MAX_CORES - 1)].processes_started.fetch_add(1, Ordering::SeqCst);
        crate::process::prepare_cpu_for(next);
        { let _line = crate::drivers::serial::process_line_block(); // [2.2.0] una sola linea; process_traces
            crate::drivers::serial::write_str("SCHED[");
            crate::drivers::serial::write_usize(idx);
            crate::drivers::serial::write_str("]: ocioso -> PID ");
            crate::drivers::serial::write_usize((*next).pid as usize);
            crate::drivers::serial::write_str("\n");
        }
        (*next).kernel_rsp
    }
}

/// [2.2.0] Pila del bucle ocioso del BSP. El BSP no tenía contexto ocioso: con
/// un proceso cargado sólo podía dejarlo por otro proceso listo. Ahora, si una
/// máscara de afinidad lo echa de la CPU 0 y no hay nadie más, el BSP espera
/// aquí y su IRQ0 elige al siguiente (`schedule_tick`, `BSP_IDLE`).
#[repr(C, align(16))]
struct IdleStack([u8; 65536]);
static mut BSP_IDLE_STACK: IdleStack = IdleStack([0; 65536]);
/// El BSP está en su bucle ocioso (sin proceso): su IRQ0 puede tomar uno listo.
pub static BSP_IDLE: AtomicBool = AtomicBool::new(false);

#[no_mangle]
pub extern "C" fn bsp_idle_loop() -> ! {
    crate::process::scheduler::release_outgoing_context();
    BSP_IDLE.store(true, Ordering::SeqCst);
    loop {
        // [T-075] Punto de reposo antes de dormir: publica reservas y libera.
        crate::sync::generations::rest_point();
        unsafe { core::arch::asm!("sti; hlt; cli", options(nomem, nostack)); }
        // Como el bucle de espera del BSP en `schedule_tick`: la red sigue viva.
        { let _g = crate::arch::bkl::Guard::acquire(); crate::net::poll(); }
    }
}

/// [2.2.0] Esta CPU deja el contexto actual (ya aparcado por quien llama) y se
/// va a su bucle ocioso: el del AP o, en el BSP, `bsp_idle_loop`.
pub fn go_idle() -> ! {
    if !is_bsp() { ap_go_idle(); }
    unsafe { core::arch::asm!("cli", options(nomem, nostack)); }
    crate::arch::bkl::release_all();
    unsafe { let c = crate::process::current_raw(); if !c.is_null() { crate::process::scheduler::defer_release(c); } }
    crate::arch::debug_regs::disable_all();
    let kcr3 = paging::KERNEL_CR3.load(Ordering::Relaxed);
    if kcr3 != 0 && paging::read_cr3() != kcr3 { paging::write_cr3(kcr3); }
    crate::arch::percpu::set_current_pid(0);
    let top = core::ptr::addr_of!(BSP_IDLE_STACK) as u64 + 65536;
    // SAFETY: cambio a la pila idle (BSP_IDLE_STACK) con IF=0 ya hecho
    // arriba; and+sub 8 dejan rsp ≡ 8 (mod 16) como tras un `call` (el
    // `jmp` no empuja retorno): sin eso, el contexto idle iría corrido 8
    // y un `movaps` de `publish_reserves` daría #GP. Nunca retorna.
    unsafe {
        core::arch::asm!(
            "mov rsp, {top}",
            "and rsp, -16",
            "sub rsp, 8",
            "jmp {f}",
            top = in(reg) top, f = sym bsp_idle_loop,
            options(noreturn)
        );
    }
}

/// [E3c] Abandona el contexto actual de este AP (proceso que salió o nada que
/// ejecutar) y vuelve al bucle ocioso con la pila original del AP.
pub fn ap_go_idle() -> ! {
    let idx = crate::arch::percpu::current_index().min(MAX_CORES - 1);
    let n = &CORES[idx];
    n.idle_iterations.fetch_add(1, Ordering::SeqCst);
    unsafe { core::arch::asm!("cli", options(nomem, nostack)); }
    crate::arch::bkl::release_all(); // [E3d] nunca irse al bucle ocioso con el cerrojo grande
    unsafe { let c = crate::process::current_raw(); if !c.is_null() { crate::process::scheduler::defer_release(c); } }
    crate::arch::debug_regs::disable_all();
    // Primero fuera de las tablas del proceso, después "ya no lo ejecuto".
    let kcr3 = paging::KERNEL_CR3.load(Ordering::Relaxed);
    if kcr3 != 0 && paging::read_cr3() != kcr3 { paging::write_cr3(kcr3); }
    crate::arch::percpu::set_current_pid(0);
    let top = n.stack_top.load(Ordering::SeqCst);
    // SAFETY: cambio a la pila idle del AP (stack_top) con IF=0 ya hecho
    // arriba; and+sub 8 dejan rsp ≡ 8 (mod 16) como tras un `call` (el
    // `jmp` no empuja retorno): sin eso, el contexto idle iría corrido 8
    // y un `movaps` de `publish_reserves` daría #GP en este núcleo al
    // volver a ocioso tras un proceso (CI #610-#612). Nunca retorna.
    unsafe {
        core::arch::asm!(
            "mov rsp, {top}",
            "and rsp, -16",
            "sub rsp, 8",
            "mov rdi, {idx}",
            "jmp {f}",
            top = in(reg) top, idx = in(reg) idx as u64, f = sym ap_idle_loop,
            options(noreturn)
        );
    }
}
