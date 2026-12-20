//! Derribo de TLB entre CPU y pruebas de estrés.
//!
//! Separado de `arch/smp.rs` sin cambios en el código (T-262).

use super::*;

// ── [E2] TLB shootdown con acuse ───────────────────────────────────────────
static TLB_ENVIADOS: AtomicU64 = AtomicU64::new(0);
static TLB_SIN_ACUSE: AtomicU64 = AtomicU64::new(0);
pub(super) static TLB_ACUSES: AtomicU64 = AtomicU64::new(0);
// [FIX DEFECTO-24] Acuses POR CPU. Con un contador global, los acuses tardíos
// de un disparo anterior se contaban como válidos del siguiente: el disparo
// "devolvía true" con el TLB del AP aún rancio y las lecturas de usuario (p.
// ej. el `fuword` de un FUTEX_WAIT) veían valores obsoletos, reabriendo la
// ventana de lost-wakeup (dos hilos de CMake durmiendo para siempre).
pub(super) static TLB_ACUSES_CPU: [AtomicU64; MAX_CORES] = [const { AtomicU64::new(0) }; MAX_CORES];
/// [85ª] Acuses que llegaron después de los 10 ms pero antes de 500 ms: el IPI
/// no se perdió, el AP tardó (el anfitrión desalojó su vCPU). Se cuentan aparte
/// para distinguir "tarde" de "nunca" (T-011: medir, no suponer).
static TLB_TARDIOS: AtomicU64 = AtomicU64::new(0);
static TLB_PEOR_US: AtomicU64 = AtomicU64::new(0);

// Fault injection compiled only in the disposable TLB test image. The syscall
// 499 arm is likewise cfg-gated and is absent from normal BIOS/UEFI builds.
#[cfg(portix_tlb_fault_test)]
static TLB_TEST_FALLAR_SIGUIENTE: AtomicBool = AtomicBool::new(false);
#[cfg(portix_tlb_fault_test)]
pub fn tlb_test_fallar_siguiente() {
    TLB_TEST_FALLAR_SIGUIENTE.store(true, Ordering::SeqCst);
}
#[cfg(portix_tlb_fault_test)]
pub fn tlb_test_fallo_pendiente() -> bool {
    TLB_TEST_FALLAR_SIGUIENTE.load(Ordering::SeqCst)
}
pub fn tlb_estadisticas() -> (u64, u64, u64) {
    (TLB_ENVIADOS.load(Ordering::SeqCst), TLB_ACUSES.load(Ordering::SeqCst), TLB_SIN_ACUSE.load(Ordering::SeqCst))
}
/// (acuses tardíos, peor espera en µs de un acuse que sí llegó).
pub fn tlb_tardios() -> (u64, u64) { (TLB_TARDIOS.load(Ordering::SeqCst), TLB_PEOR_US.load(Ordering::SeqCst)) }

/// Invalida el TLB de todos los AP en línea (IPI 0xF1) y espera su acuse (cada
/// AP incrementa `TLB_ACUSES` tras recargar CR3). Devuelve `true` si todos
/// acusaron en 10 ms. Con un solo núcleo no hace nada y devuelve `true`.
pub fn tlb_shootdown() -> bool {
    #[cfg(portix_tlb_fault_test)]
    if TLB_TEST_FALLAR_SIGUIENTE.swap(false, Ordering::SeqCst) { return false; }
    let aps = nucleos_en_linea().saturating_sub(1) as u64;
    if aps == 0 || !INICIALIZADO.load(Ordering::SeqCst) { return true; }
    let _g = TLB_LOCK.lock();
    let antes = TLB_ACUSES.load(Ordering::SeqCst);
    // [FIX DEFECTO-24 v4] El conjunto de espera es "todas las CPUs online
    // menos YO", no "menos el BSP": la difusión es ALL_EXCLUDING_SELF, así que
    // cuando el EMISOR es el AP (el mmap/exit corriendo en él durante los
    // builds), el chequeo esperaba el acuse del propio AP —que nunca llega— y
    // el disparo "fallaba" con todos los acuses reales recibidos (el global sí
    // los contaba: eran del BSP). Línea base única + re-difusión por ronda.
    let yo = crate::arch::percpu::indice_actual().min(MAX_CORES - 1);
    let mut antes_cpu = [0u64; MAX_CORES];
    for i in 0..MAX_CORES {
        if i != yo && NUCLEOS[i].en_linea.load(Ordering::SeqCst) {
            antes_cpu[i] = TLB_ACUSES_CPU[i].load(Ordering::SeqCst);
        }
    }
    let todos_acusaron = || {
        for i in 0..MAX_CORES {
            if i != yo && NUCLEOS[i].en_linea.load(Ordering::SeqCst) {
                if TLB_ACUSES_CPU[i].load(Ordering::SeqCst) == antes_cpu[i] { return false; }
            }
        }
        true
    };
    for intento in 0..16u64 {
    if broadcast_ipi(IPI_VECTOR_TLB_FLUSH) == 0 {
        // [HITO2 diag] El fallo de emisión era mudo: se dejaba constancia del
        // estado del ICR y del ESR de LAPIC para saber si la IPI no salió por
        // destino ocupado, por vector inválido o porque el LAPIC no está
        // habilitado (y no por un AP sordo).
        crate::drivers::serial::write_str("[TLB-ICR-FAIL] icr_low=");
        crate::drivers::serial::write_hex(lapic_leer(LAPIC_ICR_LOW) as usize);
        crate::drivers::serial::write_str(" esr=");
        crate::drivers::serial::write_hex(lapic_leer(LAPIC_ESR) as usize);
        crate::drivers::serial::write_str(" aps=");
        crate::drivers::serial::write_usize(aps as usize);
        crate::drivers::serial::write_str("\n");
        return false;
    }
    TLB_ENVIADOS.fetch_add(1, Ordering::SeqCst);
    for i in 0..2000u64 {
        if todos_acusaron() {
            TLB_PEOR_US.fetch_max(i * 5, Ordering::SeqCst);
            return true;
        }
        esperar_us(5);
    }
    // Pasados 10 ms: ¿tarde o nunca? Se espera hasta 500 ms más antes de darlo
    // por perdido (seguir sin el acuse dejaría un TLB rancio en el AP).
    for i in 0..4900u64 {
        if todos_acusaron() {
            TLB_TARDIOS.fetch_add(1, Ordering::SeqCst);
            TLB_PEOR_US.fetch_max(10_000 + i * 100, Ordering::SeqCst);
            return true;
        }
        esperar_us(100);
    }
        // Sin acuse en este intento: re-difundir (miga que distingue lentitud
        // de sordera real del AP).
        crate::drivers::serial::write_str("[TLB-REINTENTO] intento=");
        crate::drivers::serial::write_usize(intento as usize + 1);
        crate::drivers::serial::write_str("\n");
    }
    TLB_SIN_ACUSE.fetch_add(1, Ordering::SeqCst);
    // [HITO2 diag] Sin acuse: se distinguen los dos modos de fallo posibles.
    // (a) la IPI no se entregó (ICR/ESR), (b) se entregó pero el AP no la
    // atendió (contador de IPI de un AP concreto sin avanzar).
    {
        let ahora = TLB_ACUSES.load(Ordering::SeqCst).wrapping_sub(antes);
        let mut primer_ap: Option<usize> = None;
        for i in 0..MAX_CORES {
            if i != yo && NUCLEOS[i].en_linea.load(Ordering::SeqCst) {
                primer_ap = Some(i);
                break;
            }
        }
        crate::drivers::serial::write_str("[TLB-ACK-FAIL] esperados=");
        crate::drivers::serial::write_usize(aps as usize);
        crate::drivers::serial::write_str(" acuses=");
        crate::drivers::serial::write_usize(ahora as usize);
        if let Some(i) = primer_ap {
            crate::drivers::serial::write_str(" ap=");
            crate::drivers::serial::write_usize(i);
            crate::drivers::serial::write_str(" ipi_tlb=");
            crate::drivers::serial::write_usize(NUCLEOS[i].ipi_tlb.load(Ordering::SeqCst) as usize);
        }
        crate::drivers::serial::write_str(" icr_low=");
        crate::drivers::serial::write_hex(lapic_leer(LAPIC_ICR_LOW) as usize);
        crate::drivers::serial::write_str(" esr=");
        crate::drivers::serial::write_hex(lapic_leer(LAPIC_ESR) as usize);
        crate::drivers::serial::write_str("\n");
    }
    false
}
static TLB_LOCK: Spinlock<()> = Spinlock::new(());

// ── [E2] Estrés concurrente de los cerrojos del núcleo ─────────────────────
/// Contador protegido por cerrojo que martillean todos los núcleos a la vez.
static CONTADOR_ESTRES: Spinlock<u64> = Spinlock::new(0);

/// Trabajador de estrés (corre en cada AP y en el BSP). Por ronda: un marco
/// físico del asignador global, firmado y verificado tras competir con los
/// demás núcleos; un bloque del montículo del núcleo firmado y verificado; un
/// incremento bajo `CONTADOR_ESTRES`. Devuelve `errores << 32 | rondas_ok`.
pub fn trabajador_estres(rondas: usize) -> u64 {
    let yo = apic_id_actual() as u64;
    let mut ok = 0u64; let mut err = 0u64;
    for r in 0..rondas as u64 {
        let firma = (yo << 48) ^ (r << 8) ^ 0xA5A5;
        let marco = crate::mem::marcos::asignar();
        let bloque = alloc::boxed::Box::new([0u64; 32]);
        let mut bloque = bloque;
        bloque[0] = firma; bloque[31] = !firma;
        { let mut c = CONTADOR_ESTRES.lock(); *c += 1; }
        if let Some(p) = marco {
            let v = paging::phys_to_virt(p) as *mut u64;
            unsafe {
                core::ptr::write_volatile(v, firma);
                core::ptr::write_volatile(v.add(511), !firma);
            }
            core::hint::spin_loop();
            let a = unsafe { core::ptr::read_volatile(v) };
            let b = unsafe { core::ptr::read_volatile(v.add(511)) };
            if a != firma || b != !firma { err += 1; } else { ok += 1; }
            crate::mem::marcos::liberar(p);
        } else {
            err += 1;
        }
        if bloque[0] != firma || bloque[31] != !firma { err += 1; }
        drop(bloque);
    }
    (err << 32) | ok
}

pub struct ResultadoEstres {
    pub nucleos: usize,
    pub rondas: usize,
    pub ok_por_nucleo: [u64; MAX_CORES],
    pub err_por_nucleo: [u64; MAX_CORES],
    pub sin_respuesta: usize,
    pub contador: u64,
    pub contador_esperado: u64,
    pub libres_antes: usize,
    pub libres_despues: usize,
    pub tlb_ok: bool,
    pub us: u64,
}

/// Lanza `trabajador_estres(rondas)` en todos los AP en línea y en el BSP a la
/// vez, y comprueba las invariantes globales (contador exacto, marcos libres
/// restaurados, ninguna firma pisada, TLB shootdown acusado).
pub fn estres_concurrente(rondas: usize) -> ResultadoEstres {
    let mut r = ResultadoEstres {
        nucleos: 0, rondas, ok_por_nucleo: [0; MAX_CORES], err_por_nucleo: [0; MAX_CORES],
        sin_respuesta: 0, contador: 0, contador_esperado: 0,
        libres_antes: 0, libres_despues: 0, tlb_ok: false, us: 0,
    };
    let _serie = ESTRES_LOCK.lock();
    r.libres_antes = crate::mem::marcos::estadisticas().1;
    *CONTADOR_ESTRES.lock() = 0;
    let hz = tsc_hz();
    let t0 = unsafe { core::arch::x86_64::_rdtsc() };
    let mut lanzados = [false; MAX_CORES];
    for idx in 1..MAX_CORES {
        if NUCLEOS[idx].en_linea.load(Ordering::SeqCst) {
            lanzados[idx] = ejecutar_en_ap(idx, trabajador_estres, rondas);
            if lanzados[idx] { r.nucleos += 1; }
        }
    }
    // El BSP trabaja mientras los AP trabajan (de verdad en paralelo).
    let mio = trabajador_estres(rondas);
    r.ok_por_nucleo[0] = mio & 0xFFFF_FFFF; r.err_por_nucleo[0] = mio >> 32; r.nucleos += 1;
    for idx in 1..MAX_CORES {
        if !lanzados[idx] { continue; }
        match esperar_tarea(idx, 5_000_000) {
            Some(v) => { r.ok_por_nucleo[idx] = v & 0xFFFF_FFFF; r.err_por_nucleo[idx] = v >> 32; }
            None => { r.sin_respuesta += 1; }
        }
    }
    r.tlb_ok = tlb_shootdown();
    let t1 = unsafe { core::arch::x86_64::_rdtsc() };
    r.us = t1.wrapping_sub(t0) / (hz / 1_000_000).max(1);
    r.contador = *CONTADOR_ESTRES.lock();
    r.contador_esperado = (r.nucleos * rondas) as u64;
    r.libres_despues = crate::mem::marcos::estadisticas().1;
    r
}
static ESTRES_LOCK: Spinlock<()> = Spinlock::new(());
