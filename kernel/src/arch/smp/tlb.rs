//! Derribo de TLB entre CPU y pruebas de estrés.
//!
//! Separado de `arch/smp.rs` sin cambios en el código (T-262).

use super::*;

// ── [E2] TLB shootdown con acuse ───────────────────────────────────────────
static TLB_SENT: AtomicU64 = AtomicU64::new(0);
static TLB_NO_ACK: AtomicU64 = AtomicU64::new(0);
pub(super) static TLB_ACKS: AtomicU64 = AtomicU64::new(0);
// [FIX DEFECTO-24] Acuses POR CPU. Con un contador global, los acuses tardíos
// de un disparo anterior se contaban como válidos del siguiente: el disparo
// "devolvía true" con el TLB del AP aún rancio y las lecturas de usuario (p.
// ej. el `fuword` de un FUTEX_WAIT) veían valores obsoletos, reabriendo la
// ventana de lost-wakeup (dos hilos de CMake durmiendo para siempre).
pub(super) static TLB_ACKS_CPU: [AtomicU64; MAX_CORES] = [const { AtomicU64::new(0) }; MAX_CORES];
/// [85ª] Acuses que llegaron después de los 10 ms pero antes de 500 ms: el IPI
/// no se perdió, el AP tardó (el anfitrión desalojó su vCPU). Se cuentan aparte
/// para distinguir "tarde" de "nunca" (T-011: medir, no suponer).
static TLB_LATE: AtomicU64 = AtomicU64::new(0);
static TLB_WORST_US: AtomicU64 = AtomicU64::new(0);

// Fault injection compiled only in the disposable TLB test image. The syscall
// 499 arm is likewise cfg-gated and is absent from normal BIOS/UEFI builds.
#[cfg(portix_tlb_fault_test)]
static TLB_TEST_FAIL_NEXT: AtomicBool = AtomicBool::new(false);
#[cfg(portix_tlb_fault_test)]
pub fn tlb_test_fail_next() {
    TLB_TEST_FAIL_NEXT.store(true, Ordering::SeqCst);
}
#[cfg(portix_tlb_fault_test)]
pub fn tlb_test_failure_pending() -> bool {
    TLB_TEST_FAIL_NEXT.load(Ordering::SeqCst)
}
pub fn tlb_stats() -> (u64, u64, u64) {
    (TLB_SENT.load(Ordering::SeqCst), TLB_ACKS.load(Ordering::SeqCst), TLB_NO_ACK.load(Ordering::SeqCst))
}
/// (acuses tardíos, peor espera en µs de un acuse que sí llegó).
pub fn tlb_late() -> (u64, u64) { (TLB_LATE.load(Ordering::SeqCst), TLB_WORST_US.load(Ordering::SeqCst)) }

/// Invalida el TLB de todos los AP en línea (IPI 0xF1) y espera su acuse (cada
/// AP incrementa `TLB_ACKS` tras recargar CR3). Devuelve `true` si todos
/// acusaron en 10 ms. Con un solo núcleo no hace nada y devuelve `true`.
pub fn tlb_shootdown() -> bool {
    #[cfg(portix_tlb_fault_test)]
    if TLB_TEST_FAIL_NEXT.swap(false, Ordering::SeqCst) { return false; }
    let aps = cores_online().saturating_sub(1) as u64;
    if aps == 0 || !INICIALIZADO.load(Ordering::SeqCst) { return true; }
    let _g = TLB_LOCK.lock();
    let before = TLB_ACKS.load(Ordering::SeqCst);
    // [FIX DEFECTO-24 v4] El conjunto de espera es "todas las CPUs online
    // menos YO", no "menos el BSP": la difusión es ALL_EXCLUDING_SELF, así que
    // cuando el EMISOR es el AP (el mmap/exit corriendo en él durante los
    // builds), el chequeo esperaba el acuse del propio AP —que nunca llega— y
    // el disparo "fallaba" con todos los acuses reales recibidos (el global sí
    // los contaba: eran del BSP). Línea base única + re-difusión por ronda.
    let yo = crate::arch::percpu::current_index().min(MAX_CORES - 1);
    let mut before_cpu = [0u64; MAX_CORES];
    for i in 0..MAX_CORES {
        if i != yo && CORES[i].online.load(Ordering::SeqCst) {
            before_cpu[i] = TLB_ACKS_CPU[i].load(Ordering::SeqCst);
        }
    }
    let all_acked = || {
        for i in 0..MAX_CORES {
            if i != yo && CORES[i].online.load(Ordering::SeqCst) {
                if TLB_ACKS_CPU[i].load(Ordering::SeqCst) == before_cpu[i] { return false; }
            }
        }
        true
    };
    for attempt in 0..16u64 {
    if broadcast_ipi(IPI_VECTOR_TLB_FLUSH) == 0 {
        // [HITO2 diag] El fallo de emisión era mudo: se dejaba constancia del
        // estado del ICR y del ESR de LAPIC para saber si la IPI no salió por
        // destino ocupado, por vector inválido o porque el LAPIC no está
        // habilitado (y no por un AP sordo).
        crate::drivers::serial::write_str("[TLB-ICR-FAIL] icr_low=");
        crate::drivers::serial::write_hex(lapic_read(LAPIC_ICR_LOW) as usize);
        crate::drivers::serial::write_str(" esr=");
        crate::drivers::serial::write_hex(lapic_read(LAPIC_ESR) as usize);
        crate::drivers::serial::write_str(" aps=");
        crate::drivers::serial::write_usize(aps as usize);
        crate::drivers::serial::write_str("\n");
        return false;
    }
    TLB_SENT.fetch_add(1, Ordering::SeqCst);
    for i in 0..2000u64 {
        if all_acked() {
            TLB_WORST_US.fetch_max(i * 5, Ordering::SeqCst);
            return true;
        }
        wait_us(5);
    }
    // Pasados 10 ms: ¿tarde o nunca? Se espera hasta 500 ms más antes de darlo
    // por perdido (seguir sin el acuse dejaría un TLB rancio en el AP).
    for i in 0..4900u64 {
        if all_acked() {
            TLB_LATE.fetch_add(1, Ordering::SeqCst);
            TLB_WORST_US.fetch_max(10_000 + i * 100, Ordering::SeqCst);
            return true;
        }
        wait_us(100);
    }
        // Sin acuse en este intento: re-difundir (miga que distingue lentitud
        // de sordera real del AP).
        crate::drivers::serial::write_str("[TLB-REINTENTO] intento=");
        crate::drivers::serial::write_usize(attempt as usize + 1);
        crate::drivers::serial::write_str("\n");
    }
    TLB_NO_ACK.fetch_add(1, Ordering::SeqCst);
    // [HITO2 diag] Sin acuse: se distinguen los dos modos de fallo posibles.
    // (a) la IPI no se entregó (ICR/ESR), (b) se entregó pero el AP no la
    // atendió (contador de IPI de un AP concreto sin avanzar).
    {
        let now = TLB_ACKS.load(Ordering::SeqCst).wrapping_sub(before);
        let mut first_ap: Option<usize> = None;
        for i in 0..MAX_CORES {
            if i != yo && CORES[i].online.load(Ordering::SeqCst) {
                first_ap = Some(i);
                break;
            }
        }
        crate::drivers::serial::write_str("[TLB-ACK-FAIL] esperados=");
        crate::drivers::serial::write_usize(aps as usize);
        crate::drivers::serial::write_str(" acuses=");
        crate::drivers::serial::write_usize(now as usize);
        if let Some(i) = first_ap {
            crate::drivers::serial::write_str(" ap=");
            crate::drivers::serial::write_usize(i);
            crate::drivers::serial::write_str(" ipi_tlb=");
            crate::drivers::serial::write_usize(CORES[i].ipi_tlb.load(Ordering::SeqCst) as usize);
        }
        crate::drivers::serial::write_str(" icr_low=");
        crate::drivers::serial::write_hex(lapic_read(LAPIC_ICR_LOW) as usize);
        crate::drivers::serial::write_str(" esr=");
        crate::drivers::serial::write_hex(lapic_read(LAPIC_ESR) as usize);
        crate::drivers::serial::write_str("\n");
    }
    false
}
static TLB_LOCK: Spinlock<()> = Spinlock::new(());

// ── [E2] Estrés concurrente de los cerrojos del núcleo ─────────────────────
/// Contador protegido por cerrojo que martillean todos los núcleos a la vez.
static STRESS_COUNTER: Spinlock<u64> = Spinlock::new(0);

/// Trabajador de estrés (corre en cada AP y en el BSP). Por ronda: un marco
/// físico del asignador global, firmado y verificado tras competir con los
/// demás núcleos; un bloque del montículo del núcleo firmado y verificado; un
/// incremento bajo `STRESS_COUNTER`. Devuelve `errores << 32 | rondas_ok`.
pub fn stress_worker(rounds: usize) -> u64 {
    let yo = apic_id_actual() as u64;
    let mut ok = 0u64; let mut err = 0u64;
    for r in 0..rounds as u64 {
        let signature = (yo << 48) ^ (r << 8) ^ 0xA5A5;
        let frame = crate::mem::frame_alloc::allocate();
        let block = alloc::boxed::Box::new([0u64; 32]);
        let mut block = block;
        block[0] = signature; block[31] = !signature;
        { let mut c = STRESS_COUNTER.lock(); *c += 1; }
        if let Some(p) = frame {
            let v = paging::phys_to_virt(p) as *mut u64;
            unsafe {
                core::ptr::write_volatile(v, signature);
                core::ptr::write_volatile(v.add(511), !signature);
            }
            core::hint::spin_loop();
            let a = unsafe { core::ptr::read_volatile(v) };
            let b = unsafe { core::ptr::read_volatile(v.add(511)) };
            if a != signature || b != !signature { err += 1; } else { ok += 1; }
            crate::mem::frame_alloc::free(p);
        } else {
            err += 1;
        }
        if block[0] != signature || block[31] != !signature { err += 1; }
        drop(block);
    }
    (err << 32) | ok
}

pub struct StressResult {
    pub cores: usize,
    pub rounds: usize,
    pub ok_per_core: [u64; MAX_CORES],
    pub err_per_core: [u64; MAX_CORES],
    pub unresponsive: usize,
    pub counter: u64,
    pub expected_counter: u64,
    pub free_before: usize,
    pub free_after: usize,
    pub tlb_ok: bool,
    pub us: u64,
}

/// Lanza `stress_worker(rounds)` en todos los AP en línea y en el BSP a la
/// vez, y comprueba las invariantes globales (contador exacto, marcos libres
/// restaurados, ninguna firma pisada, TLB shootdown acusado).
pub fn concurrent_stress(rounds: usize) -> StressResult {
    let mut r = StressResult {
        cores: 0, rounds, ok_per_core: [0; MAX_CORES], err_per_core: [0; MAX_CORES],
        unresponsive: 0, counter: 0, expected_counter: 0,
        free_before: 0, free_after: 0, tlb_ok: false, us: 0,
    };
    let _serial = STRESS_LOCK.lock();
    r.free_before = crate::mem::frame_alloc::stats().1;
    *STRESS_COUNTER.lock() = 0;
    let hz = tsc_hz();
    let t0 = unsafe { core::arch::x86_64::_rdtsc() };
    let mut launched = [false; MAX_CORES];
    for idx in 1..MAX_CORES {
        if CORES[idx].online.load(Ordering::SeqCst) {
            launched[idx] = execute_on_ap(idx, stress_worker, rounds);
            if launched[idx] { r.cores += 1; }
        }
    }
    // El BSP trabaja mientras los AP trabajan (de verdad en paralelo).
    let mine = stress_worker(rounds);
    r.ok_per_core[0] = mine & 0xFFFF_FFFF; r.err_per_core[0] = mine >> 32; r.cores += 1;
    for idx in 1..MAX_CORES {
        if !launched[idx] { continue; }
        match wait_task(idx, 5_000_000) {
            Some(v) => { r.ok_per_core[idx] = v & 0xFFFF_FFFF; r.err_per_core[idx] = v >> 32; }
            None => { r.unresponsive += 1; }
        }
    }
    r.tlb_ok = tlb_shootdown();
    let t1 = unsafe { core::arch::x86_64::_rdtsc() };
    r.us = t1.wrapping_sub(t0) / (hz / 1_000_000).max(1);
    r.counter = *STRESS_COUNTER.lock();
    r.expected_counter = (r.cores * rounds) as u64;
    r.free_after = crate::mem::frame_alloc::stats().1;
    r
}
static STRESS_LOCK: Spinlock<()> = Spinlock::new(());
