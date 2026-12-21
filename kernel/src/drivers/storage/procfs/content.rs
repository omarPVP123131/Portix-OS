//! Contenido de cada fichero de `/proc` (`generate_content`).
//!
//! Separado de `drivers/storage/procfs.rs` sin cambios en el código (T-263).

use super::*;

/// Genera el contenido dinámico del archivo pseudo-proc.
pub fn generate_content(ft: ProcFileType) -> Vec<u8> {
    match ft {
        ProcFileType::Version => {
            // [2.2.0] Antes, un «Linux 6.6.0» con compilador y fecha inventados.
            // Lo mismo que da uname: sistema Portix y su versión.
            alloc::format!("Portix version {} (root@portix) (rustc nightly, no_std) #1 SMP\n", crate::version::PORTIX_VERSION).into_bytes()
        }
        ProcFileType::Uptime => {
            // [2.2.0] El segundo campo es la suma del tiempo ocioso de todas las
            // CPU, como en Linux (antes repetía el tiempo encendido).
            let ticks = crate::time::pit::ticks();
            let idle: u64 = process::cpu_stats::times_per_cpu().iter().map(|(_, t)| t.idle).sum();
            format!("{}.{:02} {}.{:02}\n", ticks / 100, ticks % 100, idle / 100, idle % 100).into_bytes()
        }
        ProcFileType::Frames => {
            let (cow_f, cow_c, dem_f, _, _, _) = crate::mem::paging::get_vm_advanced_stats();
            let mut s = crate::mem::frames::report();
            s.push_str(&format!("[COW] fallos resueltos={} paginas clonadas={} demanda={}\n", cow_f, cow_c, dem_f));
            // [2.2.0] fork: páginas compartidas con COW frente a copiadas.
            let (shared, _) = crate::process::get_cow_metrics();
            s.push_str(&format!("[COW] fork compartidas={} fork copiadas={}\n", shared,
                crate::process::FORK_PAGES_COPIED.load(core::sync::atomic::Ordering::Relaxed)));
            s.into_bytes()
        }
        ProcFileType::Meminfo => {
            // [b191 / T-011] Memoria física real para procesos (marcos de usuario), no el
            // montículo del núcleo: el JVM dimensiona su montículo con MemTotal.
            let (total_m, free_m, _, _) = crate::mem::frame_alloc::stats();
            let total_kb = total_m * 4;
            let free_kb = free_m * 4;
            format!(
                "MemTotal:       {:8} kB\nMemFree:        {:8} kB\nMemAvailable:   {:8} kB\nBuffers:               0 kB\nCached:                0 kB\nSwapTotal:             0 kB\nSwapFree:              0 kB\nDirty:          {:8} kB\nWriteback:             0 kB\n",
                total_kb, free_kb, free_kb,
                // [2.2.0] Bloques de ext2 escritos y aún no volcados (volcado diferido).
                crate::fs::ext2::DIRTY_BYTES.load(core::sync::atomic::Ordering::Relaxed) / 1024
            ).into_bytes()
        }
        ProcFileType::Cpuinfo => {
            // T-025: sólo los núcleos planificables (hoy 1), con el APIC ID
            // real leído de la LAPIC y la frecuencia medida del TSC.
            // [2.1.1] Fabricante, modelo y flags reales del CPUID (antes
            // «GenuinePortix», «Portix x86_64» y una lista fija sin AVX).
            // `flags` tiene que caer en los primeros 256 B (TEST 490 lee eso).
            let count = crate::arch::smp::cpu_count();
            let mhz = crate::time::pit::tsc_hz_cacheado() / 1_000_000;
            let (vendor, brand, family, model, stepping, flags) = cpuinfo_real();
            let mut info = String::new();
            for i in 0..count {
                use core::fmt::Write;
                let apic = crate::arch::smp::get_core(i).map(|c| c.apic_id as u32).unwrap_or(0);
                let _ = write!(
                    info,
                    "processor\t: {}\nvendor_id\t: {}\ncpu family\t: {}\nmodel\t\t: {}\nmodel name\t: {}\nstepping\t: {}\ncpu MHz\t\t: {}.000\nphysical id\t: 0\nsiblings\t: {}\ncore id\t\t: {}\ncpu cores\t: {}\napicid\t\t: {}\nflags\t\t: {}\n\n",
                    i, vendor, family, model, brand, stepping, mhz, count, i, count, apic, flags
                );
            }
            info.into_bytes()
        }
        ProcFileType::Smp => {
            // T-025 E1: estado real del SMP. LEERLO dispara una IPI 0xF0 de
            // ida y vuelta a cada AP en línea: si el AP no la atiende, la
            // línea dice FALLO (prueba que puede fallar).
            use core::fmt::Write;
            use core::sync::atomic::Ordering;
            use crate::arch::smp;
            let mut s = String::new();
            let _ = write!(s, "nucleos_madt: {}\nnucleos_en_linea: {}\nnucleos_planificables: {}\nmadt: 0x{:x}\nlapic_base: 0x{:x}\napic_id_bsp: {}\n",
                smp::madt_cores(), smp::cores_online(), smp::cpu_count(),
                smp::madt_phys(), smp::lapic_phys_base(), smp::apic_id_bsp());
            // [2.2.0] CR0 de cada CPU al arrancar (bit 30 CD / 29 NW = sin caché).
            let _ = write!(s, "cr0:");
            for (i, c) in smp::CORES_CR0.iter().enumerate() {
                let v = c.load(Ordering::Relaxed);
                if v != 0 { let _ = write!(s, " {}={:#x}{}", i, v, if v & 0x6000_0000 != 0 { "(SIN CACHE)" } else { "" }); }
            }
            let _ = write!(s, "\nerms: {}\n", crate::arch::isr_handlers::erms() as u8);
            let reason = smp::single_core_reason();
            if !reason.is_empty() { let _ = write!(s, "un_nucleo: {}\n", reason); }
            let (tlb_env, tlb_ack, tlb_missing) = smp::tlb_stats();
            {
                use core::sync::atomic::Ordering as O;
                let site = crate::time::pit::IRQ0_SITIO.load(O::Relaxed);
                let _ = write!(s, "irq0_perdidos: {} irq0_peor_hueco_us: {} irq0_sitio: pid {} syscall {} rip {:#x}\n",
                    crate::time::pit::IRQ0_PERDIDOS.load(O::Relaxed), crate::time::pit::IRQ0_PEOR_HUECO_US.load(O::Relaxed),
                    site >> 32, site & 0xFFFF_FFFF, crate::time::pit::IRQ0_SITIO_RIP.load(O::Relaxed));
                // [T-026] ¿El peor hueco cayó dentro de un syscall con IF=0
                // (culpa del núcleo) o fuera (el anfitrión no dio CPU al vCPU)?
                let inside = crate::time::pit::IRQ0_HUECO_DENTRO.load(O::Relaxed);
                let _ = write!(s, "irq0_hueco_tick: {}\n", crate::time::pit::IRQ0_HUECO_TICK.load(O::Relaxed));
                let _ = write!(s, "irq0_reinyectados: {}\n", crate::time::pit::IRQ0_REINYECTADOS.load(O::Relaxed));
                let _ = write!(s, "irq0_hueco_dentro: {} irq0_hueco_ventana_us: {}\n",
                    if inside == u64::MAX { "sin_medir" } else if inside == 1 { "1" } else { "0" },
                    crate::time::pit::IRQ0_HUECO_VENTANA_US.load(O::Relaxed));
                let nr_abi = crate::time::pit::VENTANA_PEOR_NR.load(O::Relaxed);
                let _ = write!(s, "ventanas_if0: abiertas {} peor_us {} pid {} abi {} nr {} a1 {:#x} a2 {:#x} a3 {:#x} cpu {} rip_in {:#x} rip_out {:#x}\n",
                    crate::time::pit::VENTANAS_TOTAL.load(O::Relaxed),
                    crate::time::pit::VENTANA_PEOR_US.load(O::Relaxed),
                    crate::time::pit::VENTANA_PEOR_PID.load(O::Relaxed),
                    if (nr_abi >> 32) & 0xF == 1 { "linux" } else { "nativa" },
                    nr_abi & 0xFFFF_FFFF,
                    crate::time::pit::VENTANA_PEOR_A1.load(O::Relaxed),
                    crate::time::pit::VENTANA_PEOR_A2.load(O::Relaxed),
                    crate::time::pit::VENTANA_PEOR_A3.load(O::Relaxed),
                    crate::time::pit::VENTANA_PEOR_CPU.load(O::Relaxed),
                    crate::time::pit::VENTANA_PEOR_RIP_IN.load(O::Relaxed),
                    crate::time::pit::VENTANA_PEOR_RIP_OUT.load(O::Relaxed));
            }
            {
                use core::sync::atomic::Ordering as O;
                let _ = write!(s, "respiros: abiertos {} saltados_irqsave {} peor_tramo_us {} en {}:{} peor_intervalo_us {} shootdowns_ahorrados_en_lote {}\n",
                    crate::mem::paging::BREATHERS_OPENED.load(O::Relaxed), crate::mem::paging::RESPIROS_SALTADOS.load(O::Relaxed),
                    crate::mem::paging::BREATHER_WORST_US.load(O::Relaxed), crate::mem::paging::breather_worst_file(),
                    crate::mem::paging::BREATHER_WORST_LINE.load(O::Relaxed), crate::mem::paging::BREATHER_WORST_INTERVAL_US.load(O::Relaxed), crate::mem::paging::TLB_BATCHES_SAVED.load(O::Relaxed));
            }
            {
                // [T-027] Carreras de PTE detectadas y resueltas: una actualización
                // encontró la entrada cambiada por otra CPU y rehízo la decisión.
                let _ = write!(s, "pte: carreras {}\n",
                    crate::mem::paging::PTE_RACES.load(core::sync::atomic::Ordering::Relaxed));
                let _ = write!(s, "pte: tabla_peor_ciclos {}\n",
                    crate::mem::paging::PTE_TABLE_WORST_CYCLES.load(core::sync::atomic::Ordering::Relaxed));
                let _ = write!(s, "pte: cerrojo rama_peor {}\n",
                    crate::mem::paging::PTE_LOCK_BRANCH.load(core::sync::atomic::Ordering::Relaxed));
                let _ = write!(s, "pte: cerrojo veces {} peor_ciclos {}\n",
                    crate::mem::paging::PTE_LOCK_COUNT.load(core::sync::atomic::Ordering::Relaxed),
                    crate::mem::paging::PTE_LOCK_WORST_CYCLES.load(core::sync::atomic::Ordering::Relaxed));
                let _ = write!(s, "pte: materializadas {} ya_materializadas {}\n",
                    crate::mem::paging::PTE_MATERIALIZADAS.load(core::sync::atomic::Ordering::Relaxed),
                    crate::mem::paging::PTE_ALREADY_MATERIALIZED.load(core::sync::atomic::Ordering::Relaxed));
                // [2.2.0] Invalidaciones de un espacio AJENO cargado en otra CPU
                // (process_vm_writev, ptrace, swap): antes se omitían.
                let _ = write!(s, "tlb_ajenas: {}\n",
                    crate::mem::paging::TLB_FOREIGN.load(core::sync::atomic::Ordering::Relaxed));
            }
            {
                // [T-015] Sueños: cuántos, cuántos volvieron antes de tiempo y por
                // cuánto. Un retorno corto sin señal no tiene excusa POSIX.
                use core::sync::atomic::Ordering as O;
                let _ = write!(s, "suenos: totales {} cortos {} con_senal {} con_switch {} peor_deficit_ticks {}\n",
                    crate::syscall::SLEEPS.load(O::Relaxed),
                    crate::syscall::SHORT_SLEEPS.load(O::Relaxed),
                    crate::syscall::SLEEPS_WITH_SIGNAL.load(O::Relaxed),
                    crate::syscall::SLEEPS_WITH_SWITCH.load(O::Relaxed),
                    crate::syscall::SLEEP_WORST_DEFICIT.load(O::Relaxed));
            }
            {
                // [T-028] Reloj y despertador por tiempo, visibles desde fuera:
                // una prueba puede leer `ticks` dos veces con una espera en medio
                // y comprobar que el reloj avanza lo que debe. Si no avanza, la
                // espera colgada no es de la syscall, es del reloj.
                use core::sync::atomic::Ordering as O;
                let _ = write!(s, "reloj: ticks {} ultimo_barrido {} llamadas {} sin_cerrojo {} seguidos_sin_cerrojo {} despertados {} atascada {} peor_seguidos {} peor_hueco {} huecos_20 {} huecos_100 {}\n",
                    crate::time::pit::ticks(),
                    crate::process::scheduler::WAKE_LAST_OK.load(O::Relaxed),
                    crate::process::scheduler::WAKE_CALLS.load(O::Relaxed),
                    crate::process::scheduler::WAKE_WITHOUT_LOCK.load(O::Relaxed),
                    crate::process::scheduler::WAKE_IN_A_ROW_WITHOUT_LOCK.load(O::Relaxed),
                    crate::process::scheduler::WAKE_WOKEN.load(O::Relaxed),
                    crate::process::scheduler::STUCK_WAIT.load(O::Relaxed),
                    crate::process::scheduler::WAKE_WORST_IN_A_ROW.load(O::Relaxed),
                    crate::process::scheduler::WAKE_WORST_GAP_TICKS.load(O::Relaxed),
                    crate::process::scheduler::WAKE_GAPS_20.load(O::Relaxed),
                    crate::process::scheduler::WAKE_GAPS_100.load(O::Relaxed));
                let _ = write!(s, "rodaja: fin {} sin_cerrojo {} sin_otro {} agotada_en_nucleo {} cedida_al_volver {} reintentos {} migraciones_a_ocioso {}\n",
                    crate::process::scheduler::SLICE_END.load(O::Relaxed),
                    crate::process::scheduler::SLICE_WITHOUT_LOCK.load(O::Relaxed),
                    crate::process::scheduler::SLICE_WITHOUT_OTHER.load(O::Relaxed),
                    crate::process::scheduler::TICKS_SLICE_IN_KERNEL.load(O::Relaxed),
                    crate::process::scheduler::YIELDS_ON_RETURN.load(O::Relaxed),
                    crate::process::scheduler::PICK_RETRIES.load(O::Relaxed),
                    crate::process::scheduler::MIGRATIONS_TO_IDLE.load(O::Relaxed));
            }
            {
                use core::sync::atomic::Ordering as O;
                let p = &crate::syscall::MMAP_PROFILE;
                let _ = write!(s, "mmap_perfil_mciclos: pte_cruda {} mprotect {} cero {} alloc {} map {} sustituidas {} nuevas {}\n",
                    p[0].load(O::Relaxed) / 1_000_000, p[1].load(O::Relaxed) / 1_000_000, p[2].load(O::Relaxed) / 1_000_000,
                    p[3].load(O::Relaxed) / 1_000_000, p[4].load(O::Relaxed) / 1_000_000, p[5].load(O::Relaxed), p[6].load(O::Relaxed));
            }
            {
                use core::sync::atomic::Ordering as O;
                let p = &crate::mem::frame_alloc::PROFILE;
                let _ = write!(s, "marcos_perfil_mciclos: cerrojo {} recorrido {} limpiar {} palabras {}\n",
                    p[0].load(O::Relaxed) / 1_000_000, p[1].load(O::Relaxed) / 1_000_000, p[2].load(O::Relaxed) / 1_000_000, p[3].load(O::Relaxed));
            }
            {
                use core::sync::atomic::Ordering as O;
                let _ = write!(s, "mmap_fichero_perezoso: tramos_vivos {} registrados {} paginas_desde_fichero {} bytes {} rellenos_fallidos {} rellenos_aplazados {}\n",
                    crate::mem::vmas::live_count(), crate::mem::vmas::VMAS_REGISTERED.load(O::Relaxed),
                    crate::mem::vmas::PAGES_FROM_FILE.load(O::Relaxed), crate::mem::vmas::BYTES_FROM_FILE.load(O::Relaxed),
                    crate::mem::vmas::FAILED_FILLS.load(O::Relaxed), crate::mem::vmas::DEFERRED_FILLS.load(O::Relaxed));
            }
            let (tlb_late_count, tlb_worst) = smp::tlb_late();
            let _ = write!(s, "tlb_shootdowns: {} acuses: {} sin_acuse: {} fallos_pf_espurios: {} acuses_tardios: {} peor_acuse_us: {}\n", tlb_env, tlb_ack, tlb_missing,
                crate::mem::paging::SPURIOUS_FAULTS.load(core::sync::atomic::Ordering::Relaxed), tlb_late_count, tlb_worst);
            // [T-025 E3d] Cerrojo grande del núcleo: tomas y veces que una CPU esperó a otra.
            // [2.2.0] Reservas y liberaciones del montículo del núcleo desde el
            // arranque (portix-bench meta las resta: reservas por operación).
            let _ = write!(s, "heap: reservas {} liberaciones {}\n",
                crate::mem::allocator::ALLOC_STATS.total_allocs.load(core::sync::atomic::Ordering::Relaxed),
                crate::mem::allocator::ALLOC_STATS.total_frees.load(core::sync::atomic::Ordering::Relaxed));
            let _ = write!(s, "cerrojo_grande: tomas {} esperas {}\n",
                crate::arch::bkl::ACQUIRES.load(core::sync::atomic::Ordering::Relaxed),
                crate::arch::bkl::WAITS.load(core::sync::atomic::Ordering::Relaxed));
            // [2.2.0] stat/open/read/close intentados sin el cerrojo grande.
            let _ = write!(s, "intentos_sin_cerrojo_grande: {} abortados {}\n",
                crate::arch::bkl::RESOLVED_ATTEMPTS.load(core::sync::atomic::Ordering::Relaxed),
                crate::arch::bkl::ABORTED_ATTEMPTS.load(core::sync::atomic::Ordering::Relaxed));
            {
                let d = |i: usize| crate::mem::paging::FAST_DISCARDS[i].load(core::sync::atomic::Ordering::Relaxed);
                // Tamaño de las tablas que recorren munmap y exit (diagnóstico).
                let _ = write!(s, "tablas: marcos_rastreados {} paginas_memfd {} shared_mmaps {} vmas {} pt_vacias_liberadas {} pt_vacias_retenidas {} pt_nuevas_sin_invalidar {}\n",
                    crate::mem::frames::snapshot().0, crate::mem::shared_pages::snapshot().0,
                    crate::syscall::live_shared_mmaps(), crate::mem::vmas::live_count(),
                    crate::mem::paging::EMPTY_TABLES_FREED.load(core::sync::atomic::Ordering::Relaxed),
                    crate::mem::paging::EMPTY_TABLES_KEPT.load(core::sync::atomic::Ordering::Relaxed),
                    crate::mem::paging::NEW_TABLES_WITHOUT_INVALIDATE.load(core::sync::atomic::Ordering::Relaxed));
                let _ = write!(s, "fallos_sin_cerrojo_grande: {} descartes: otra {} fichero {} vma_ocupada {} sin_marco {} pte_ocupado {} reintentos {} tlb_evitadas {}\n",
                    crate::mem::paging::FAULTS_WITHOUT_BIG_LOCK.load(core::sync::atomic::Ordering::Relaxed),
                    d(0), d(1), d(2), d(3), d(4),
                    crate::mem::paging::RETRIED_FAULTS.load(core::sync::atomic::Ordering::Relaxed),
                    crate::mem::paging::INVALIDATIONS_AVOIDED.load(core::sync::atomic::Ordering::Relaxed));
                // [2.2.0] Fallos COW sin el cerrojo grande y por qué no fueron.
                let c = |i: usize| crate::mem::paging::COW_FAST_DISCARDS[i].load(core::sync::atomic::Ordering::Relaxed);
                let _ = write!(s, "cow_sin_cerrojo_grande: {} descartes: otra {} cuenta_con_cerrojo {} otra_cpu {} sin_marco {} pte_ocupado {} carrera {}\n",
                    crate::mem::paging::COW_WITHOUT_BIG_LOCK.load(core::sync::atomic::Ordering::Relaxed),
                    c(0), c(1), c(2), c(3), c(4), c(5));
            }
            // [T-025 E3a] GS por CPU: lecturas de `percpu::actual()` sin GS válido
            // (debe ser 0 tras el arranque; las del arranque temprano se descuentan en la sonda).
            let _ = write!(s, "gs_invalido: {} cpu_actual: {} ultimo_gs: {:#x} p: {:#x} apic: {} rsp: {:#x}\n",
                crate::arch::percpu::GS_INVALID.load(core::sync::atomic::Ordering::Relaxed),
                crate::arch::percpu::current_index(),
                crate::arch::percpu::GS_INVALID_LAST.load(core::sync::atomic::Ordering::Relaxed),
                crate::arch::percpu::GS_INVALID_P.load(core::sync::atomic::Ordering::Relaxed),
                crate::arch::percpu::GS_INVALID_APIC.load(core::sync::atomic::Ordering::Relaxed),
                crate::arch::percpu::GS_INVALID_RSP.load(core::sync::atomic::Ordering::Relaxed));
            for i in 0..smp::MAX_CORES {
                let n = &smp::CORES[i];
                if !n.present_in_madt.load(Ordering::SeqCst) && !n.es_bsp.load(Ordering::SeqCst) { continue; }
                let _ = write!(s, "nucleo {} apic {} visto {} {} ipi_recibidas {}",
                    i, n.apic_id.load(Ordering::SeqCst),
                    n.apic_id_seen.load(Ordering::SeqCst) as i32,
                    if n.es_bsp.load(Ordering::SeqCst) { "bsp" } else if n.online.load(Ordering::SeqCst) { "en_linea" } else { "apagado" },
                    n.ipi_received.load(Ordering::SeqCst));
                // [E3b] TSS propia por CPU: dirección distinta por núcleo y `tr` = 0x28 cargado.
                let _ = write!(s, " tss {:#x}", crate::arch::idt::tss_address(i));
                if n.es_bsp.load(Ordering::SeqCst) {
                    let _ = write!(s, " tr {:#x}", crate::arch::idt::tr_actual());
                }
                if n.online.load(Ordering::SeqCst) && !n.es_bsp.load(Ordering::SeqCst) {
                    let (a, d, ok) = smp::test_ipi(i);
                    let _ = write!(s, " ipi_prueba {} -> {} {}", a, d, if ok { "OK" } else { "FALLO" });
                    let tr = smp::tr_en_ap(i);
                    let _ = write!(s, " tr {:#x} {}", tr, if tr == crate::arch::idt::TSS_SEL { "OK" } else { "FALLO" });
                    // [E3b] Temporizador LAPIC del AP a 100 Hz frente al PIT del BSP
                    // desde que arrancó: la relación debe quedar en [0,85, 1,15].
                    let lapic = crate::arch::percpu::by_index(i).ticks_lapic.load(Ordering::Relaxed);
                    let pit = crate::time::pit::ticks().saturating_sub(n.pit_at_boot.load(Ordering::SeqCst));
                    // Tolerancia ±15 %: QEMU TCG desplanifica hilos de vCPU; en silicio
                    // real ambos relojes son cristales y la desviación es < 1 %.
                    // [85ª] Tercera referencia: el TSC. `tsc` = ticks de 10 ms que han pasado de
                    // verdad desde que arrancó el temporizador. Si `pit` < `tsc` el BSP perdió
                    // interrupciones del PIT (IF=0 demasiado tiempo), no es culpa del LAPIC: el
                    // veredicto `reloj` compara el LAPIC con el TSC; la pérdida del PIT se
                    // publica aparte (`pit_perdidos`) para cazarla, no para esconderla.
                    let hz = crate::time::pit::tsc_hz_estimate();
                    let tsc_d = unsafe { core::arch::x86_64::_rdtsc() }.wrapping_sub(n.tsc_at_boot.load(Ordering::SeqCst));
                    let tsc = if hz > 0 { tsc_d / (hz / 100).max(1) } else { 0 };
                    let reference = if tsc > 0 { tsc } else { pit };
                    let clock_ok = reference >= 50 && lapic * 100 >= reference * 85 && lapic * 100 <= reference * 115;
                    // [T-027] El veredicto del reloj se publica como `reloj fuera`
                    // en vez de `FALLO`. Motivo medido: la prueba «ninguna IPI sin
                    // respuesta» buscaba la cadena `FALLO` en TODO el bloque de
                    // `/proc/smp`, así que un desvío del temporizador LAPIC la
                    // hacía fallar aunque no hubiera ninguna IPI perdida
                    // (`ipi_received` avanzando 134/136/140 y `ipi_prueba` OK).
                    // Dos defectos distintos no deben compartir una sola palabra:
                    // la prueba de IPIs vuelve a medir sólo IPIs.
                    // [T-027] `lapic_perdidos`: ticks del LAPIC que no se entregaron y
                    // se compensaron con el TSC. Debe ser 0 cuando la tolerancia es OK y
                    // explica el desvío cuando no lo es; sin este número el desvío no
                    // se puede atribuir a pérdida de interrupciones o a mala medida.
                    let _ = write!(s, " ticks_lapic {} pit {} tsc {} pit_perdidos {} lapic_perdidos {} periodo {} reloj {}",
                        lapic, pit, tsc, tsc.saturating_sub(pit),
                        crate::arch::smp::LAPIC_TICKS_LOST.load(Ordering::SeqCst),
                        n.lapic_period.load(Ordering::SeqCst), if clock_ok { "OK" } else { "fuera" });
                }
                s.push('\n');
            }
            s.into_bytes()
        }
        ProcFileType::SmpStress => {
            // T-025 E2: estrés concurrente REAL de los cerrojos del núcleo: todos
            // los núcleos en línea (AP y BSP a la vez) asignan/firman/liberan
            // marcos físicos y bloques del montículo y pelean por un contador
            // bajo Spinlock. Luego un TLB shootdown con acuse. Cualquier
            // invariante rota -> FALLO.
            use core::fmt::Write;
            use crate::arch::smp;
            let r = smp::concurrent_stress(4000);
            let mut s = String::new();
            let _ = write!(s, "nucleos: {} rondas: {} us: {}\n", r.cores, r.rounds, r.us);
            let mut errors = 0u64;
            for i in 0..smp::MAX_CORES {
                if r.ok_per_core[i] == 0 && r.err_per_core[i] == 0 { continue; }
                let _ = write!(s, "nucleo {} ok {} errores {}\n", i, r.ok_per_core[i], r.err_per_core[i]);
                errors += r.err_per_core[i];
            }
            let _ = write!(s, "contador: {} esperado: {}\nmarcos_libres: {} -> {}\nsin_respuesta: {}\ntlb_shootdown: {}\n",
                r.counter, r.expected_counter, r.free_before, r.free_after, r.unresponsive,
                if r.tlb_ok { "acusado" } else { "SIN ACUSE" });
            let ok = errors == 0 && r.counter == r.expected_counter && r.free_before == r.free_after
                && r.unresponsive == 0 && r.tlb_ok && r.cores == smp::cores_online();
            let _ = write!(s, "resultado: {}\n", if ok { "OK" } else { "FALLO" });
            s.into_bytes()
        }
        ProcFileType::NetTcp => proc_net_tcp().into_bytes(),
        ProcFileType::NetDev => proc_net_dev().into_bytes(),
        ProcFileType::Loadavg => {
            // [2.2.0] Carga media real (antes «0.02 0.01 0.00 1/N 10» fijo):
            // media exponencial de las tareas ejecutables cada 5 s, ejecutables
            // ahora / tareas vivas y último PID, como `loadavg_proc_show`.
            let c = process::cpu_stats::load_average(process::cpu_stats::FIXED_1 / 200);
            let (e0, f0) = process::cpu_stats::whole_and_hundredths(c[0]);
            let (e1, f1) = process::cpu_stats::whole_and_hundredths(c[1]);
            let (e2, f2) = process::cpu_stats::whole_and_hundredths(c[2]);
            let (runnable, tasks) = process::runnable_and_tasks();
            format!("{}.{:02} {}.{:02} {}.{:02} {}/{} {}\n", e0, f0, e1, f1, e2, f2,
                runnable, tasks, process::last_pid()).into_bytes()
        }
        ProcFileType::Mounts => {
            crate::drivers::storage::vfs::proc_mounts().into_bytes()
        }
        ProcFileType::MountInfo => {
            crate::drivers::storage::vfs::proc_mountinfo().into_bytes()
        }
        ProcFileType::MountReason(pid) => crate::syscall::mount::reason_of(pid).into_bytes(),
        ProcFileType::Modules => {
            // [2.2.0] Antes escribía siempre «demo_mod 2888 1 - Live 0x0» si
            // había algún módulo cargado, fuera cual fuera.
            crate::lkm::proc_modules_text().into_bytes()
        }
        ProcFileType::Stat => {
            // [2.2.0] Contadores reales (antes `user = ticks/10`, `system = 50`,
            // `ctxt = ticks*2`, `btime 1700000000` y `procs_running 1`). Por CPU:
            // user/system son los ticks que se suman a utime/stime de los
            // procesos; idle, el resto del tiempo que esa CPU lleva en línea.
            // nice/iowait/irq/softirq/steal no se distinguen en Portix: 0.
            let cpus = process::cpu_stats::times_per_cpu();
            let (mut u, mut s, mut i) = (0u64, 0u64, 0u64);
            for (_, t) in &cpus { u += t.user; s += t.system; i += t.idle; }
            let mut out = format!("cpu  {} 0 {} {} 0 0 0 0 0 0\n", u, s, i);
            for (n, t) in &cpus {
                out.push_str(&format!("cpu{} {} 0 {} {} 0 0 0 0 0 0\n", n, t.user, t.system, t.idle));
            }
            let (total, per_cpu) = process::cpu_stats::interrupts();
            out.push_str(&format!("intr {}", total));
            for n in per_cpu.iter() { out.push_str(&format!(" {}", n)); }
            let (runnable, _) = process::runnable_and_tasks();
            let btime = crate::time::rtc::now_epoch() - (crate::time::pit::ticks() / crate::time::pit::PIT_HZ as u64) as i64;
            out.push_str(&format!(
                "\nctxt {}\nbtime {}\nprocesses {}\nprocs_running {}\nprocs_blocked 0\n",
                process::cpu_stats::context_switches(), btime, process::last_pid(), runnable
            ));
            out.into_bytes()
        }
        ProcFileType::NvmeStatus => {
            crate::drivers::storage::nvme::nvme_init();
            crate::drivers::storage::nvme::GLOBAL_NVME.lock().generate_telemetry().into_bytes()
        }
        ProcFileType::PipesStatus => {
            crate::process::get_pipes_report().into_bytes()
        }
        ProcFileType::IpcStatus => {
            crate::ipc::report().into_bytes()
        }
        ProcFileType::SignalsStatus => {
            crate::process::signals::get_signals_report().into_bytes()
        }
        ProcFileType::AbiFreeze => {
            crate::system::autocomprobacion::get_abi_report().into_bytes()
        }
        ProcFileType::Certification => {
            crate::system::autocomprobacion::get_certification_report().into_bytes()
        }
        ProcFileType::SyscallTrace => {
            crate::system::devsuite::get_tracer_report().into_bytes()
        }
        ProcFileType::SerialTrace => {
            if crate::drivers::serial::trace_enabled() { Vec::from(&b"1\n"[..]) } else { Vec::from(&b"0\n"[..]) }
        }
        ProcFileType::VirtioConsole => crate::drivers::virtio_console::proc_report().into_bytes(),
        ProcFileType::Diskstats => crate::drivers::storage::registry::diskstats().into_bytes(),
        ProcFileType::DiskProfile => disk_profile().into_bytes(),
        ProcFileType::ExecProfile => exec_profile().into_bytes(),
        ProcFileType::DropCaches => Vec::from(&b"0\n"[..]),
        ProcFileType::DirtyExpire => format!("{}\n",
            crate::fs::ext2::FLUSH_DEADLINE.load(core::sync::atomic::Ordering::Relaxed)).into_bytes(),
        ProcFileType::Keymap => Vec::from(crate::drivers::input::keymap::proc_text().as_bytes()),
        ProcFileType::AbiMode => crate::syscall::abi_gate::proc_text().into_bytes(),
        ProcFileType::PipePollUs => format!("{}\n",
            crate::process::PIPE_POLL_WINDOW_US.load(core::sync::atomic::Ordering::Relaxed)).into_bytes(),
        ProcFileType::BklFree => format!("{}\n",
            crate::syscall::BKL_FREE.load(core::sync::atomic::Ordering::Relaxed) as u8).into_bytes(),
        ProcFileType::ConsoleBatchUs => format!("{}\n",
            crate::drivers::virtio_console::BATCH_US.load(core::sync::atomic::Ordering::Relaxed)).into_bytes(),
        ProcFileType::LifeProfile => format!("{}\n",
            crate::syscall::exec_profile::LIFE_ACTIVE.load(core::sync::atomic::Ordering::Relaxed) as u8).into_bytes(),
        ProcFileType::ProcessTraces => {
            if crate::drivers::serial::process_traces_enabled() { Vec::from(&b"1\n"[..]) } else { Vec::from(&b"0\n"[..]) }
        }
        ProcFileType::CpuProfiler => {
            crate::system::devsuite::get_profiler_report().into_bytes()
        }
        ProcFileType::DebugChannel => {
            crate::system::devsuite::get_dbg_report().into_bytes()
        }
        ProcFileType::ProcessStat(pid) => {
            if let Some(snap) = process::get_process_snapshot(pid) {
                let name = core::str::from_utf8(&snap.name[..snap.name_len]).unwrap_or("unknown");
                let state_ch = match snap.state {
                    ProcessState::Running => 'R',
                    // 'T' = detenido por su trazador (job control / ptrace), como en Linux.
                    ProcessState::Stopped => 'T',
                    ProcessState::Ready => 'R',
                    ProcessState::Blocked => 'S',
                    ProcessState::Zombie => 'Z',
                    ProcessState::Dead => 'X',
                };
                let vsize = snap.vmsize_kb * 1024;
                // [2.2.0] Campos en su sitio (14-17 utime/stime/cutime/cstime,
                // 20 hilos, 23 vsize, 24 rss en páginas) y con datos reales:
                // antes el 13 llevaba la rodaja `ticks_used` (que se reinicia
                // cada 100 ms), utime/stime eran 0 y el RSS era vmsize/4.
                let tgid = process::with_process(pid, |p| if p.is_thread { p.tgid } else { p.pid }).unwrap_or(pid);
                let threads = 1 + process::group_threads(tgid, 0);
                // [2.2.0] 10-13: minflt, cminflt, majflt, cmajflt (antes 0).
                let (ut, st, cut, cst, ev, cev) = match process::group_usage(pid) {
                    Some(u) if tgid == pid => (u.utime, u.stime, u.cutime, u.cstime, u.ev, u.cev),
                    _ => (snap.utime, snap.stime, 0, 0, snap.ev, process::Events::default()),
                };
                format!(
                    "{} ({}) {} {} 0 0 0 0 0 {} {} {} {} {} {} {} {} 20 0 {} 0 0 {} {} 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0\n",
                    snap.pid, name, state_ch, snap.ppid, ev.minflt, cev.minflt, ev.majflt, cev.majflt,
                    ut, st, cut, cst, threads, vsize, snap.rss_pages
                ).into_bytes()
            } else {
                Vec::new()
            }
        }
        ProcFileType::ProcessStatus(pid) => {
            if let Some(snap) = process::get_process_snapshot(pid) {
                let name = core::str::from_utf8(&snap.name[..snap.name_len]).unwrap_or("unknown");
                let (state_ch, state_str) = match snap.state {
                    ProcessState::Running => ('R', "running"),
                    ProcessState::Stopped => ('T', "stopped (tracer)"),
                    ProcessState::Ready => ('R', "running"),
                    ProcessState::Blocked => ('S', "sleeping"),
                    ProcessState::Zombie => ('Z', "zombie"),
                    ProcessState::Dead => ('X', "dead"),
                };
                // [T-017] Threads: hilos vivos del grupo de verdad (antes siempre 1).
                let tgid = process::with_process(pid, |p| if p.is_thread { p.tgid } else { p.pid }).unwrap_or(pid);
                let threads = 1 + process::group_threads(tgid, 0);
                // [T-162] Máscaras de señales como Linux (bit `sig - 1`): el
                // núcleo guarda el bit `sig`. Portix no separa las pendientes
                // del grupo (ShdPnd) de las del hilo: todas van en SigPnd.
                let (pnd, blk, ign, cgt) = process::with_process(pid, |p| {
                    let (mut ign, mut cgt) = (0u64, 0u64);
                    for sig in 1..p.sig_actions.len() {
                        match p.sig_actions[sig] {
                            process::signals::SIG_DFL => {}
                            process::signals::SIG_IGN => ign |= 1u64 << (sig - 1),
                            _ => cgt |= 1u64 << (sig - 1),
                        }
                    }
                    (p.sig_pending >> 1, p.sig_blocked >> 1, ign, cgt)
                }).unwrap_or((0, 0, 0, 0));
                // [T-058, RFC-0012 §2.5] Personalidad y llamadas por la puerta de la otra ABI.
                let (abi, crossings) = process::with_process(pid, |p| (p.abi, p.abi_crossings)).unwrap_or((0, 0));
                // [T-207] Ficha de muerte: un Zombie conserva cuánto ocupó al
                // morir y cuántos marcos devolvió al salir (Linux los pierde).
                let mm_line = if snap.state == ProcessState::Zombie && snap.without_mm {
                    format!("VmRSSalMorir:\t{:8} kB\nLiberado:\t{} marcos al salir\n", snap.rss_at_death * 4, snap.freed_on_exit)
                } else { String::new() };
                format!(
                    "Name:\t{}\nState:\t{} ({})\nTgid:\t{}\nPid:\t{}\nPPid:\t{}\nUid:\t{} {} {} {}\nGid:\t{} {} {} {}\nVmSize:\t{:8} kB\nVmHWM:\t{:8} kB\nVmRSS:\t{:8} kB\n{}Threads:\t{}\nSigPnd:\t{:016x}\nShdPnd:\t{:016x}\nSigBlk:\t{:016x}\nSigIgn:\t{:016x}\nSigCgt:\t{:016x}\nvoluntary_ctxt_switches:\t{}\nnonvoluntary_ctxt_switches:\t{}\nAbi:\t{}\nAbiCruces:\t{}\n",
                    name, state_ch, state_str, tgid, snap.pid, snap.ppid,
                    snap.uid, snap.uid, snap.uid, snap.uid,
                    snap.gid, snap.gid, snap.gid, snap.gid,
                    snap.vmsize_kb, snap.maxrss_pag.max(snap.rss_pages) * 4, snap.rss_pages * 4, mm_line, threads,
                    pnd, 0u64, blk, ign, cgt,
                    snap.ev.nvcsw, snap.ev.nivcsw,
                    crate::syscall::abi_gate::abi_name(abi), crossings
                ).into_bytes()
            } else {
                Vec::new()
            }
        }
        ProcFileType::ProcessMaps(pid) => {
            crate::system::devsuite::get_maps_report(pid).into_bytes()
        }
        ProcFileType::ProcessSymbols(pid) => {
            crate::system::symbols::get_symbols_report(pid).into_bytes()
        }
        ProcFileType::ProcessCmdline(pid) => {
            if let Some(snap) = process::get_process_snapshot(pid) {
                let name = core::str::from_utf8(&snap.name[..snap.name_len]).unwrap_or("unknown");
                let mut v = Vec::from(name.as_bytes());
                v.push(0);
                v
            } else {
                Vec::new()
            }
        }
        ProcFileType::Directory(_) | ProcFileType::SysDirectory(_) => Vec::new(),
    }
}
