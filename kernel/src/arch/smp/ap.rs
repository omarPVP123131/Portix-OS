//! Entrada de las CPU secundarias y tareas en ellas.
//!
//! Separado de `arch/smp.rs` sin cambios en el código (T-262).

use super::*;

// ── Entrada de los AP (llamada desde el trampolín en modo largo) ────────────
#[no_mangle]
pub extern "C" fn ap_entrada_rust(indice: u64) -> ! {
    let idx = (indice as usize).min(MAX_CORES - 1);
    // [E3b] Cima de la pila de este AP (la dejó el BSP en el trampolín y aún no
    // la ha pisado el siguiente arranque: el BSP espera a `en_linea`).
    let pila_top = leer_tramp(D_PILA);
    NUCLEOS[idx].pila_top.store(pila_top, Ordering::SeqCst);
    unsafe { crate::arch::idt::cargar_tablas_ap(idx, pila_top); }
    // [T-025 E3a] GS por CPU del AP antes de cualquier escritura por la serie
    // (cerrojo por índice de CPU) o ISR/IPI que lo consulte.
    crate::arch::percpu::instalar(idx, apic_id_actual());
    // XCR0 es por CPU (el trampolín sólo copia el CR4 del BSP).
    crate::arch::fpu::iniciar_cpu();
    // [2.2.0] CR0 con el que queda el AP (el trampolín limpia CD y NW): sale en
    // /proc/smp para que la CI vea que la caché está activa en todas las CPU.
    NUCLEOS_CR0[idx].store(crate::arch::smp::leer_cr0(), Ordering::SeqCst);
    // LAPIC del AP: habilitar (SVR.bit8) con vector espurio 0xFF, TPR = 0,
    // LINT0/LINT1 enmascarados (el PIC sólo llega al BSP), temporizador parado.
    lapic_escribir(LAPIC_SVR, 0x100 | crate::arch::idt::VECTOR_IPI_ESPURIO as u32);
    lapic_escribir(LAPIC_TPR, 0);
    lapic_escribir(LAPIC_LVT_LINT0, 1 << 16);
    lapic_escribir(LAPIC_LVT_LINT1, 1 << 16);
    lapic_escribir(LAPIC_LVT_TIMER, 1 << 16);
    lapic_escribir(LAPIC_ESR, 0);
    // [E3b] Temporizador LAPIC propio a 100 Hz (como el PIT del BSP), calibrado
    // contra el TSC: divisor 16, cuenta regresiva durante 50 ms (÷5 → 10 ms) y se programa
    // ese valor en modo periódico. Si la calibración da 0 el temporizador se
    // queda parado y `/proc/smp` lo delata (`ticks_lapic` no avanza).
    lapic_escribir(LAPIC_TIMER_DIV, 0x3);
    lapic_escribir(LAPIC_TIMER_INIT, 0xFFFF_FFFF);
    // 50 ms de calibración (no 10): bajo TCG el hilo de la vCPU puede quedar
    // desplanificado por el anfitrión y una muestra corta se desvía un 15 %.
    esperar_us(50_000);
    let transcurrido = 0xFFFF_FFFFu32.wrapping_sub(lapic_leer(LAPIC_TIMER_CURR)) / 5;
    lapic_escribir(LAPIC_TIMER_INIT, 0);
    NUCLEOS[idx].lapic_periodo.store(transcurrido as u64, Ordering::SeqCst);
    if transcurrido > 0 {
        NUCLEOS[idx].pit_al_arrancar.store(crate::time::pit::ticks(), Ordering::SeqCst);
        NUCLEOS[idx].tsc_al_arrancar.store(unsafe { core::arch::x86_64::_rdtsc() }, Ordering::SeqCst);
        lapic_escribir(LAPIC_LVT_TIMER, (1 << 17) | crate::arch::idt::VECTOR_TEMPORIZADOR_LAPIC as u32);
        lapic_escribir(LAPIC_TIMER_INIT, transcurrido);
    }
    let visto = apic_id_actual();
    NUCLEOS[idx].apic_id_visto.store(visto, Ordering::SeqCst);
    NUCLEOS[idx].en_linea.store(true, Ordering::SeqCst);
    N_EN_LINEA.fetch_add(1, Ordering::SeqCst);
    crate::process::cpu_stats::cpu_online(idx); // [2.2.0] su tiempo cuenta desde ahora en /proc/stat
    ap_bucle_ocioso(idx as u64)
}

/// [E3c] Bucle ocioso de un AP: tareas de núcleo encargadas por el BSP (E2) y
/// `hlt`. Con la planificación SMP activa, el tick del LAPIC (`ap_tick_rust`)
/// arranca aquí procesos `Ready`; cuando el proceso sale o no queda nada que
/// ejecutar, `ap_ir_a_ocioso` vuelve a esta función con la pila original.
#[no_mangle]
pub extern "C" fn ap_bucle_ocioso(indice: u64) -> ! {
    let idx = (indice as usize).min(MAX_CORES - 1);
    let n = &NUCLEOS[idx];
    // [E3d] Ya sobre la pila propia del AP: el proceso que se abandonó en
    // `ap_ir_a_ocioso` puede reclamarlo otra CPU.
    crate::process::scheduler::release_outgoing_context();
    loop {
        // [E2] Tarea encargada por el BSP (la IPI 0xF2 solo nos despierta del hlt).
        if n.tarea_estado.compare_exchange(1, 2, Ordering::SeqCst, Ordering::SeqCst).is_ok() {
            let f = n.tarea_fn.load(Ordering::SeqCst);
            let arg = n.tarea_arg.load(Ordering::SeqCst);
            let r = if f != 0 {
                let f: fn(usize) -> u64 = unsafe { core::mem::transmute(f) };
                f(arg)
            } else { 0 };
            n.tarea_resultado.store(r, Ordering::SeqCst);
            n.tareas_ejecutadas.fetch_add(1, Ordering::SeqCst);
            n.tarea_estado.store(3, Ordering::SeqCst);
            continue;
        }
        unsafe { core::arch::asm!("sti; hlt", options(nomem, nostack)); }
    }
}

/// [E3b] `tr` cargado en el AP `idx` (0 si no contesta): se ejecuta EN el AP.
pub fn tr_en_ap(idx: usize) -> u16 {
    fn leer(_a: usize) -> u64 { crate::arch::idt::tr_actual() as u64 }
    if !ejecutar_en_ap(idx, leer, 0) { return 0; }
    esperar_tarea(idx, 200_000).unwrap_or(0) as u16
}

/// [E2] Encarga `f(arg)` al AP `idx` (se ejecuta en su bucle ocioso, con
/// interrupciones activas, no dentro de la ISR). `false` si el AP no está en
/// línea o aún tiene una tarea sin recoger.
pub fn ejecutar_en_ap(idx: usize, f: fn(usize) -> u64, arg: usize) -> bool {
    if idx == 0 || idx >= MAX_CORES || !NUCLEOS[idx].en_linea.load(Ordering::SeqCst) { return false; }
    let n = &NUCLEOS[idx];
    if n.tarea_estado.compare_exchange(0, 1, Ordering::SeqCst, Ordering::SeqCst).is_err() { return false; }
    n.tarea_fn.store(f as usize, Ordering::SeqCst);
    n.tarea_arg.store(arg, Ordering::SeqCst);
    // El estado ya es 1; la IPI despierta al AP si está en hlt.
    send_ipi(n.apic_id.load(Ordering::SeqCst) as u8, IPI_VECTOR_RESCHEDULE)
}

/// [E2] Espera (hasta `timeout_us`) el resultado de la tarea del AP `idx` y
/// libera la ranura. `None` si no terminó a tiempo (la ranura queda ocupada).
pub fn esperar_tarea(idx: usize, timeout_us: u64) -> Option<u64> {
    if idx >= MAX_CORES { return None; }
    let n = &NUCLEOS[idx];
    let pasos = timeout_us / 50 + 1;
    for _ in 0..pasos {
        if n.tarea_estado.load(Ordering::SeqCst) == 3 {
            let r = n.tarea_resultado.load(Ordering::SeqCst);
            n.tarea_estado.store(0, Ordering::SeqCst);
            return Some(r);
        }
        esperar_us(50);
    }
    None
}
