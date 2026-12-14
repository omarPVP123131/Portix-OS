// drivers/storage/procfs.rs — PORTIX Virtual Process Filesystem (/proc)
//
// Provee la infraestructura de pseudo-sistema de archivos /proc para inspección
// de métricas globales del sistema (versión, tiempo activo, memoria, cpu, montajes,
// módulos) y estado detallado de procesos (/proc/<pid>/stat, status, cmdline)
// y alias contextual (/proc/self).

#![allow(dead_code)]

use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;
use crate::process::{self, ProcFileType, ProcessState};
use crate::syscall::Stat;

/// Comprueba si la ruta pertenece a la jerarquía de procfs.
pub fn is_procfs_path(path: &str) -> bool {
    path == "/proc" || path == "/proc/" || path.starts_with("/proc/")
}

/// Resuelve una ruta /proc a su tipo correspondiente y si es un directorio.
pub fn resolve_proc_path(path: &str) -> Option<(ProcFileType, bool)> {
    if !is_procfs_path(path) {
        return None;
    }
    let p = path.trim_end_matches('/');
    if p == "/proc" || p.is_empty() {
        return Some((ProcFileType::Directory(0), true));
    }
    let rel = &p[6..]; // Salta "/proc/"
    if rel == "sys" {
        return Some((ProcFileType::SysDirectory(0), true));
    }
    if rel == "sys/portix" {
        return Some((ProcFileType::SysDirectory(1), true));
    }
    if rel == "net" {
        return Some((ProcFileType::SysDirectory(2), true));
    }
    if rel == "sys/vm" {
        return Some((ProcFileType::SysDirectory(3), true));
    }
    if rel == "sys/vm/dirty_expire_centisecs" {
        return Some((ProcFileType::DirtyExpire, false));
    }
    if rel == "sys/vm/drop_caches" {
        return Some((ProcFileType::DropCaches, false));
    }
    if rel == "sys/portix/pipe_poll_us" {
        return Some((ProcFileType::PipePollUs, false));
    }
    if rel == "sys/portix/bkl_free" {
        return Some((ProcFileType::BklFree, false));
    }
    if rel == "sys/portix/console_batch_us" {
        return Some((ProcFileType::ConsoleBatchUs, false));
    }
    if rel == "sys/portix/perfil_vida" {
        return Some((ProcFileType::PerfilVida, false));
    }
    if rel == "net/tcp" {
        return Some((ProcFileType::NetTcp, false));
    }
    if rel == "net/dev" {
        return Some((ProcFileType::NetDev, false));
    }
    if rel == "sys/portix/traza" {
        return Some((ProcFileType::SerialTrace, false));
    }
    if rel == "sys/portix/process_traces" {
        return Some((ProcFileType::ProcessTraces, false));
    }
    if rel == "version" {
        return Some((ProcFileType::Version, false));
    }
    if rel == "uptime" {
        return Some((ProcFileType::Uptime, false));
    }
    if rel == "meminfo" {
        return Some((ProcFileType::Meminfo, false));
    }
    if rel == "cpuinfo" {
        return Some((ProcFileType::Cpuinfo, false));
    }
    if rel == "smp" {
        return Some((ProcFileType::Smp, false));
    }
    if rel == "smp_estres" {
        return Some((ProcFileType::SmpEstres, false));
    }
    if rel == "virtio_console" {
        return Some((ProcFileType::VirtioConsole, false));
    }
    if rel == "perfil_disco" {
        return Some((ProcFileType::PerfilDisco, false));
    }
    if rel == "perfil_exec" {
        return Some((ProcFileType::PerfilExec, false));
    }
    if rel == "diskstats" {
        return Some((ProcFileType::Diskstats, false));
    }
    if rel == "loadavg" {
        return Some((ProcFileType::Loadavg, false));
    }
    if rel == "mounts" {
        return Some((ProcFileType::Mounts, false));
    }
    if rel == "modules" {
        return Some((ProcFileType::Modules, false));
    }
    if rel == "stat" {
        return Some((ProcFileType::Stat, false));
    }
    if rel == "nvme" || rel == "nvme_status" {
        return Some((ProcFileType::NvmeStatus, false));
    }
    if rel == "pipes" || rel == "pipe" {
        return Some((ProcFileType::PipesStatus, false));
    }
    if rel == "ipc" {
        return Some((ProcFileType::IpcStatus, false));
    }
    if rel == "signals" || rel == "sigaction" {
        return Some((ProcFileType::SignalsStatus, false));
    }
    if rel == "syscalls" || rel == "trace" || rel == "syscall_trace" {
        return Some((ProcFileType::SyscallTrace, false));
    }
    if rel == "profiler" || rel == "profile" {
        return Some((ProcFileType::CpuProfiler, false));
    }
    if rel == "frames" || rel == "cow" {
        return Some((ProcFileType::Frames, false));
    }
    if rel == "dbg" || rel == "debug" {
        return Some((ProcFileType::DebugChannel, false));
    }
    if rel == "abi" || rel == "abi_freeze" {
        return Some((ProcFileType::AbiFreeze, false));
    }
    if rel == "certification" || rel == "certify" {
        return Some((ProcFileType::Certification, false));
    }
    if rel == "self" {
        let cur = process::current_pid();
        return Some((ProcFileType::Directory(cur), true));
    }
    if rel == "self/stat" {
        let cur = process::current_pid();
        return Some((ProcFileType::ProcessStat(cur), false));
    }
    if rel == "self/status" {
        let cur = process::current_pid();
        return Some((ProcFileType::ProcessStatus(cur), false));
    }
    if rel == "self/mounts" {
        return Some((ProcFileType::Mounts, false));
    }
    if rel == "self/mountinfo" {
        return Some((ProcFileType::MountInfo, false));
    }
    if rel == "self/motivo_montaje" {
        return Some((ProcFileType::MotivoMontaje(process::current_pid()), false));
    }
    if rel == "self/cmdline" {
        let cur = process::current_pid();
        return Some((ProcFileType::ProcessCmdline(cur), false));
    }

    // Comprobar <pid> o <pid>/<archivo>
    if let Some(slash_pos) = rel.find('/') {
        let pid_str = &rel[..slash_pos];
        let sub = &rel[slash_pos + 1..];
        let pid = pid_str.parse::<u64>().ok()?;
        if process::get_process_snapshot(pid).is_none() {
            return None;
        }
        match sub {
            "stat" => Some((ProcFileType::ProcessStat(pid), false)),
            "status" => Some((ProcFileType::ProcessStatus(pid), false)),
            "cmdline" => Some((ProcFileType::ProcessCmdline(pid), false)),
            "maps" => Some((ProcFileType::ProcessMaps(pid), false)),
            "mounts" => Some((ProcFileType::Mounts, false)),
            "mountinfo" => Some((ProcFileType::MountInfo, false)),
            "motivo_montaje" => Some((ProcFileType::MotivoMontaje(pid), false)),
            "symbols" | "symtab" => Some((ProcFileType::ProcessSymbols(pid), false)),
            _ => None,
        }
    } else {
        let pid = rel.parse::<u64>().ok()?;
        if process::get_process_snapshot(pid).is_some() {
            Some((ProcFileType::Directory(pid), true))
        } else {
            None
        }
    }
}

/// Nombre canónico de un nodo de la suite de desarrollo (para escritura).
pub fn node_name(ft: ProcFileType) -> &'static str {
    match ft {
        ProcFileType::SyscallTrace => "syscalls",
        ProcFileType::SerialTrace => "traza",
        ProcFileType::ProcessTraces => "process_traces",
        ProcFileType::DirtyExpire => "dirty_expire_centisecs",
        ProcFileType::DropCaches => "drop_caches",
        ProcFileType::PipePollUs => "pipe_poll_us",
        ProcFileType::BklFree => "bkl_free",
        ProcFileType::ConsoleBatchUs => "console_batch_us",
        ProcFileType::PerfilVida => "perfil_vida",
        ProcFileType::CpuProfiler => "profiler",
        ProcFileType::Frames => "frames",
        ProcFileType::DebugChannel => "dbg",
        ProcFileType::IpcStatus => "ipc",
        _ => "",
    }
}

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
            let ocioso: u64 = process::carga::tiempos_por_cpu().iter().map(|(_, t)| t.ocioso).sum();
            format!("{}.{:02} {}.{:02}\n", ticks / 100, ticks % 100, ocioso / 100, ocioso % 100).into_bytes()
        }
        ProcFileType::Frames => {
            let (cow_f, cow_c, dem_f, _, _, _) = crate::mem::paging::get_vm_advanced_stats();
            let mut s = crate::mem::frames::informe();
            s.push_str(&format!("[COW] fallos resueltos={} paginas clonadas={} demanda={}\n", cow_f, cow_c, dem_f));
            // [2.2.0] fork: páginas compartidas con COW frente a copiadas.
            let (compartidas, _) = crate::process::get_cow_metrics();
            s.push_str(&format!("[COW] fork compartidas={} fork copiadas={}\n", compartidas,
                crate::process::FORK_PAGES_COPIED.load(core::sync::atomic::Ordering::Relaxed)));
            s.into_bytes()
        }
        ProcFileType::Meminfo => {
            // [b191 / T-011] Memoria física real para procesos (marcos de usuario), no el
            // montículo del núcleo: el JVM dimensiona su montículo con MemTotal.
            let (total_m, libres_m, _, _) = crate::mem::marcos::estadisticas();
            let total_kb = total_m * 4;
            let free_kb = libres_m * 4;
            format!(
                "MemTotal:       {:8} kB\nMemFree:        {:8} kB\nMemAvailable:   {:8} kB\nBuffers:               0 kB\nCached:                0 kB\nSwapTotal:             0 kB\nSwapFree:              0 kB\nDirty:          {:8} kB\nWriteback:             0 kB\n",
                total_kb, free_kb, free_kb,
                // [2.2.0] Bloques de ext2 escritos y aún no volcados (volcado diferido).
                crate::fs::ext2::BYTES_SUCIOS.load(core::sync::atomic::Ordering::Relaxed) / 1024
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
            let (vendor, marca, familia, modelo, paso, flags) = cpuinfo_real();
            let mut info = String::new();
            for i in 0..count {
                use core::fmt::Write;
                let apic = crate::arch::smp::get_core(i).map(|c| c.apic_id as u32).unwrap_or(0);
                let _ = write!(
                    info,
                    "processor\t: {}\nvendor_id\t: {}\ncpu family\t: {}\nmodel\t\t: {}\nmodel name\t: {}\nstepping\t: {}\ncpu MHz\t\t: {}.000\nphysical id\t: 0\nsiblings\t: {}\ncore id\t\t: {}\ncpu cores\t: {}\napicid\t\t: {}\nflags\t\t: {}\n\n",
                    i, vendor, familia, modelo, marca, paso, mhz, count, i, count, apic, flags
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
                smp::nucleos_madt(), smp::nucleos_en_linea(), smp::cpu_count(),
                smp::madt_phys(), smp::lapic_base_fisica(), smp::apic_id_bsp());
            // [2.2.0] CR0 de cada CPU al arrancar (bit 30 CD / 29 NW = sin caché).
            let _ = write!(s, "cr0:");
            for (i, c) in smp::NUCLEOS_CR0.iter().enumerate() {
                let v = c.load(Ordering::Relaxed);
                if v != 0 { let _ = write!(s, " {}={:#x}{}", i, v, if v & 0x6000_0000 != 0 { "(SIN CACHE)" } else { "" }); }
            }
            let _ = write!(s, "\nerms: {}\n", crate::arch::isr_handlers::erms() as u8);
            let motivo = smp::motivo_un_nucleo();
            if !motivo.is_empty() { let _ = write!(s, "un_nucleo: {}\n", motivo); }
            let (tlb_env, tlb_ack, tlb_sin) = smp::tlb_estadisticas();
            {
                use core::sync::atomic::Ordering as O;
                let sitio = crate::time::pit::IRQ0_SITIO.load(O::Relaxed);
                let _ = write!(s, "irq0_perdidos: {} irq0_peor_hueco_us: {} irq0_sitio: pid {} syscall {} rip {:#x}\n",
                    crate::time::pit::IRQ0_PERDIDOS.load(O::Relaxed), crate::time::pit::IRQ0_PEOR_HUECO_US.load(O::Relaxed),
                    sitio >> 32, sitio & 0xFFFF_FFFF, crate::time::pit::IRQ0_SITIO_RIP.load(O::Relaxed));
                // [T-026] ¿El peor hueco cayó dentro de un syscall con IF=0
                // (culpa del núcleo) o fuera (el anfitrión no dio CPU al vCPU)?
                let dentro = crate::time::pit::IRQ0_HUECO_DENTRO.load(O::Relaxed);
                let _ = write!(s, "irq0_hueco_tick: {}\n", crate::time::pit::IRQ0_HUECO_TICK.load(O::Relaxed));
                let _ = write!(s, "irq0_reinyectados: {}\n", crate::time::pit::IRQ0_REINYECTADOS.load(O::Relaxed));
                let _ = write!(s, "irq0_hueco_dentro: {} irq0_hueco_ventana_us: {}\n",
                    if dentro == u64::MAX { "sin_medir" } else if dentro == 1 { "1" } else { "0" },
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
                    crate::mem::paging::RESPIROS_ABIERTOS.load(O::Relaxed), crate::mem::paging::RESPIROS_SALTADOS.load(O::Relaxed),
                    crate::mem::paging::RESPIRO_PEOR_US.load(O::Relaxed), crate::mem::paging::respiro_peor_fichero(),
                    crate::mem::paging::RESPIRO_PEOR_LINEA.load(O::Relaxed), crate::mem::paging::RESPIRO_PEOR_INTERVALO_US.load(O::Relaxed), crate::mem::paging::LOTES_TLB_AHORRADOS.load(O::Relaxed));
            }
            {
                // [T-027] Carreras de PTE detectadas y resueltas: una actualización
                // encontró la entrada cambiada por otra CPU y rehízo la decisión.
                let _ = write!(s, "pte: carreras {}\n",
                    crate::mem::paging::PTE_CARRERAS.load(core::sync::atomic::Ordering::Relaxed));
                let _ = write!(s, "pte: tabla_peor_ciclos {}\n",
                    crate::mem::paging::PTE_TABLA_PEOR_CICLOS.load(core::sync::atomic::Ordering::Relaxed));
                let _ = write!(s, "pte: cerrojo rama_peor {}\n",
                    crate::mem::paging::PTE_CERROJO_RAMA.load(core::sync::atomic::Ordering::Relaxed));
                let _ = write!(s, "pte: cerrojo veces {} peor_ciclos {}\n",
                    crate::mem::paging::PTE_CERROJO_VECES.load(core::sync::atomic::Ordering::Relaxed),
                    crate::mem::paging::PTE_CERROJO_PEOR_CICLOS.load(core::sync::atomic::Ordering::Relaxed));
                let _ = write!(s, "pte: materializadas {} ya_materializadas {}\n",
                    crate::mem::paging::PTE_MATERIALIZADAS.load(core::sync::atomic::Ordering::Relaxed),
                    crate::mem::paging::PTE_YA_MATERIALIZADA.load(core::sync::atomic::Ordering::Relaxed));
                // [2.2.0] Invalidaciones de un espacio AJENO cargado en otra CPU
                // (process_vm_writev, ptrace, swap): antes se omitían.
                let _ = write!(s, "tlb_ajenas: {}\n",
                    crate::mem::paging::TLB_AJENAS.load(core::sync::atomic::Ordering::Relaxed));
            }
            {
                // [T-015] Sueños: cuántos, cuántos volvieron antes de tiempo y por
                // cuánto. Un retorno corto sin señal no tiene excusa POSIX.
                use core::sync::atomic::Ordering as O;
                let _ = write!(s, "suenos: totales {} cortos {} con_senal {} con_switch {} peor_deficit_ticks {}\n",
                    crate::syscall::SUENOS.load(O::Relaxed),
                    crate::syscall::SUENOS_CORTOS.load(O::Relaxed),
                    crate::syscall::SUENOS_CON_SENAL.load(O::Relaxed),
                    crate::syscall::SUENOS_CON_CAMBIO.load(O::Relaxed),
                    crate::syscall::SUENO_PEOR_DEFICIT.load(O::Relaxed));
            }
            {
                // [T-028] Reloj y despertador por tiempo, visibles desde fuera:
                // una prueba puede leer `ticks` dos veces con una espera en medio
                // y comprobar que el reloj avanza lo que debe. Si no avanza, la
                // espera colgada no es de la syscall, es del reloj.
                use core::sync::atomic::Ordering as O;
                let _ = write!(s, "reloj: ticks {} ultimo_barrido {} llamadas {} sin_cerrojo {} seguidos_sin_cerrojo {} despertados {} atascada {} peor_seguidos {} peor_hueco {} huecos_20 {} huecos_100 {}\n",
                    crate::time::pit::ticks(),
                    crate::process::scheduler::WAKE_ULTIMO_OK.load(O::Relaxed),
                    crate::process::scheduler::WAKE_LLAMADAS.load(O::Relaxed),
                    crate::process::scheduler::WAKE_SIN_CERROJO.load(O::Relaxed),
                    crate::process::scheduler::WAKE_SEGUIDOS_SIN_CERROJO.load(O::Relaxed),
                    crate::process::scheduler::WAKE_DESPERTADOS.load(O::Relaxed),
                    crate::process::scheduler::ESPERA_ATASCADA.load(O::Relaxed),
                    crate::process::scheduler::WAKE_PEOR_SEGUIDOS.load(O::Relaxed),
                    crate::process::scheduler::WAKE_PEOR_HUECO_TICKS.load(O::Relaxed),
                    crate::process::scheduler::WAKE_HUECOS_20.load(O::Relaxed),
                    crate::process::scheduler::WAKE_HUECOS_100.load(O::Relaxed));
                let _ = write!(s, "rodaja: fin {} sin_cerrojo {} sin_otro {} agotada_en_nucleo {} cedida_al_volver {} reintentos {} migraciones_a_ocioso {}\n",
                    crate::process::scheduler::RODAJA_FIN.load(O::Relaxed),
                    crate::process::scheduler::RODAJA_SIN_CERROJO.load(O::Relaxed),
                    crate::process::scheduler::RODAJA_SIN_OTRO.load(O::Relaxed),
                    crate::process::scheduler::TICKS_RODAJA_EN_NUCLEO.load(O::Relaxed),
                    crate::process::scheduler::CESIONES_AL_VOLVER.load(O::Relaxed),
                    crate::process::scheduler::ELECCION_REINTENTOS.load(O::Relaxed),
                    crate::process::scheduler::MIGRACIONES_A_OCIOSO.load(O::Relaxed));
            }
            {
                use core::sync::atomic::Ordering as O;
                let p = &crate::syscall::MMAP_PERFIL;
                let _ = write!(s, "mmap_perfil_mciclos: pte_cruda {} mprotect {} cero {} alloc {} map {} sustituidas {} nuevas {}\n",
                    p[0].load(O::Relaxed) / 1_000_000, p[1].load(O::Relaxed) / 1_000_000, p[2].load(O::Relaxed) / 1_000_000,
                    p[3].load(O::Relaxed) / 1_000_000, p[4].load(O::Relaxed) / 1_000_000, p[5].load(O::Relaxed), p[6].load(O::Relaxed));
            }
            {
                use core::sync::atomic::Ordering as O;
                let p = &crate::mem::marcos::PERFIL;
                let _ = write!(s, "marcos_perfil_mciclos: cerrojo {} recorrido {} limpiar {} palabras {}\n",
                    p[0].load(O::Relaxed) / 1_000_000, p[1].load(O::Relaxed) / 1_000_000, p[2].load(O::Relaxed) / 1_000_000, p[3].load(O::Relaxed));
            }
            {
                use core::sync::atomic::Ordering as O;
                let _ = write!(s, "mmap_fichero_perezoso: tramos_vivos {} registrados {} paginas_desde_fichero {} bytes {} rellenos_fallidos {} rellenos_aplazados {}\n",
                    crate::mem::vmas::vivas(), crate::mem::vmas::VMAS_REGISTRADAS.load(O::Relaxed),
                    crate::mem::vmas::PAGINAS_DESDE_FICHERO.load(O::Relaxed), crate::mem::vmas::BYTES_DESDE_FICHERO.load(O::Relaxed),
                    crate::mem::vmas::RELLENOS_FALLIDOS.load(O::Relaxed), crate::mem::vmas::RELLENOS_APLAZADOS.load(O::Relaxed));
            }
            let (tlb_tarde, tlb_peor) = smp::tlb_tardios();
            let _ = write!(s, "tlb_shootdowns: {} acuses: {} sin_acuse: {} fallos_pf_espurios: {} acuses_tardios: {} peor_acuse_us: {}\n", tlb_env, tlb_ack, tlb_sin,
                crate::mem::paging::FALLOS_ESPURIOS.load(core::sync::atomic::Ordering::Relaxed), tlb_tarde, tlb_peor);
            // [T-025 E3d] Cerrojo grande del núcleo: tomas y veces que una CPU esperó a otra.
            // [2.2.0] Reservas y liberaciones del montículo del núcleo desde el
            // arranque (portix-bench meta las resta: reservas por operación).
            let _ = write!(s, "heap: reservas {} liberaciones {}\n",
                crate::mem::allocator::ALLOC_STATS.total_allocs.load(core::sync::atomic::Ordering::Relaxed),
                crate::mem::allocator::ALLOC_STATS.total_frees.load(core::sync::atomic::Ordering::Relaxed));
            let _ = write!(s, "cerrojo_grande: tomas {} esperas {}\n",
                crate::arch::bkl::TOMAS.load(core::sync::atomic::Ordering::Relaxed),
                crate::arch::bkl::ESPERAS.load(core::sync::atomic::Ordering::Relaxed));
            // [2.2.0] stat/open/read/close intentados sin el cerrojo grande.
            let _ = write!(s, "intentos_sin_cerrojo_grande: {} abortados {}\n",
                crate::arch::bkl::INTENTOS_RESUELTOS.load(core::sync::atomic::Ordering::Relaxed),
                crate::arch::bkl::INTENTOS_ABORTADOS.load(core::sync::atomic::Ordering::Relaxed));
            {
                let d = |i: usize| crate::mem::paging::RAPIDA_DESCARTES[i].load(core::sync::atomic::Ordering::Relaxed);
                // Tamaño de las tablas que recorren munmap y exit (diagnóstico).
                let _ = write!(s, "tablas: marcos_rastreados {} paginas_memfd {} shared_mmaps {} vmas {} pt_vacias_liberadas {} pt_vacias_retenidas {} pt_nuevas_sin_invalidar {}\n",
                    crate::mem::frames::snapshot().0, crate::mem::shared_pages::snapshot().0,
                    crate::syscall::shared_mmaps_vivas(), crate::mem::vmas::vivas(),
                    crate::mem::paging::TABLAS_VACIAS_LIBERADAS.load(core::sync::atomic::Ordering::Relaxed),
                    crate::mem::paging::TABLAS_VACIAS_RETENIDAS.load(core::sync::atomic::Ordering::Relaxed),
                    crate::mem::paging::TABLAS_NUEVAS_SIN_INVALIDAR.load(core::sync::atomic::Ordering::Relaxed));
                let _ = write!(s, "fallos_sin_cerrojo_grande: {} descartes: otra {} fichero {} vma_ocupada {} sin_marco {} pte_ocupado {} reintentos {} tlb_evitadas {}\n",
                    crate::mem::paging::FALLOS_SIN_CERROJO_GRANDE.load(core::sync::atomic::Ordering::Relaxed),
                    d(0), d(1), d(2), d(3), d(4),
                    crate::mem::paging::FALLOS_REINTENTADOS.load(core::sync::atomic::Ordering::Relaxed),
                    crate::mem::paging::INVALIDACIONES_EVITADAS.load(core::sync::atomic::Ordering::Relaxed));
                // [2.2.0] Fallos COW sin el cerrojo grande y por qué no fueron.
                let c = |i: usize| crate::mem::paging::COW_RAPIDA_DESCARTES[i].load(core::sync::atomic::Ordering::Relaxed);
                let _ = write!(s, "cow_sin_cerrojo_grande: {} descartes: otra {} cuenta_con_cerrojo {} otra_cpu {} sin_marco {} pte_ocupado {} carrera {}\n",
                    crate::mem::paging::COW_SIN_CERROJO_GRANDE.load(core::sync::atomic::Ordering::Relaxed),
                    c(0), c(1), c(2), c(3), c(4), c(5));
            }
            // [T-025 E3a] GS por CPU: lecturas de `percpu::actual()` sin GS válido
            // (debe ser 0 tras el arranque; las del arranque temprano se descuentan en la sonda).
            let _ = write!(s, "gs_invalido: {} cpu_actual: {} ultimo_gs: {:#x} p: {:#x} apic: {} rsp: {:#x}\n",
                crate::arch::percpu::GS_INVALIDO.load(core::sync::atomic::Ordering::Relaxed),
                crate::arch::percpu::indice_actual(),
                crate::arch::percpu::GS_INVALIDO_ULTIMO.load(core::sync::atomic::Ordering::Relaxed),
                crate::arch::percpu::GS_INVALIDO_P.load(core::sync::atomic::Ordering::Relaxed),
                crate::arch::percpu::GS_INVALIDO_APIC.load(core::sync::atomic::Ordering::Relaxed),
                crate::arch::percpu::GS_INVALIDO_RSP.load(core::sync::atomic::Ordering::Relaxed));
            for i in 0..smp::MAX_CORES {
                let n = &smp::NUCLEOS[i];
                if !n.presente_madt.load(Ordering::SeqCst) && !n.es_bsp.load(Ordering::SeqCst) { continue; }
                let _ = write!(s, "nucleo {} apic {} visto {} {} ipi_recibidas {}",
                    i, n.apic_id.load(Ordering::SeqCst),
                    n.apic_id_visto.load(Ordering::SeqCst) as i32,
                    if n.es_bsp.load(Ordering::SeqCst) { "bsp" } else if n.en_linea.load(Ordering::SeqCst) { "en_linea" } else { "apagado" },
                    n.ipi_recibidas.load(Ordering::SeqCst));
                // [E3b] TSS propia por CPU: dirección distinta por núcleo y `tr` = 0x28 cargado.
                let _ = write!(s, " tss {:#x}", crate::arch::idt::tss_direccion(i));
                if n.es_bsp.load(Ordering::SeqCst) {
                    let _ = write!(s, " tr {:#x}", crate::arch::idt::tr_actual());
                }
                if n.en_linea.load(Ordering::SeqCst) && !n.es_bsp.load(Ordering::SeqCst) {
                    let (a, d, ok) = smp::probar_ipi(i);
                    let _ = write!(s, " ipi_prueba {} -> {} {}", a, d, if ok { "OK" } else { "FALLO" });
                    let tr = smp::tr_en_ap(i);
                    let _ = write!(s, " tr {:#x} {}", tr, if tr == crate::arch::idt::TSS_SEL { "OK" } else { "FALLO" });
                    // [E3b] Temporizador LAPIC del AP a 100 Hz frente al PIT del BSP
                    // desde que arrancó: la relación debe quedar en [0,85, 1,15].
                    let lapic = crate::arch::percpu::por_indice(i).ticks_lapic.load(Ordering::Relaxed);
                    let pit = crate::time::pit::ticks().saturating_sub(n.pit_al_arrancar.load(Ordering::SeqCst));
                    // Tolerancia ±15 %: QEMU TCG desplanifica hilos de vCPU; en silicio
                    // real ambos relojes son cristales y la desviación es < 1 %.
                    // [85ª] Tercera referencia: el TSC. `tsc` = ticks de 10 ms que han pasado de
                    // verdad desde que arrancó el temporizador. Si `pit` < `tsc` el BSP perdió
                    // interrupciones del PIT (IF=0 demasiado tiempo), no es culpa del LAPIC: el
                    // veredicto `reloj` compara el LAPIC con el TSC; la pérdida del PIT se
                    // publica aparte (`pit_perdidos`) para cazarla, no para esconderla.
                    let hz = crate::time::pit::tsc_hz_estimate();
                    let tsc_d = unsafe { core::arch::x86_64::_rdtsc() }.wrapping_sub(n.tsc_al_arrancar.load(Ordering::SeqCst));
                    let tsc = if hz > 0 { tsc_d / (hz / 100).max(1) } else { 0 };
                    let referencia = if tsc > 0 { tsc } else { pit };
                    let ok_reloj = referencia >= 50 && lapic * 100 >= referencia * 85 && lapic * 100 <= referencia * 115;
                    // [T-027] El veredicto del reloj se publica como `reloj fuera`
                    // en vez de `FALLO`. Motivo medido: la prueba «ninguna IPI sin
                    // respuesta» buscaba la cadena `FALLO` en TODO el bloque de
                    // `/proc/smp`, así que un desvío del temporizador LAPIC la
                    // hacía fallar aunque no hubiera ninguna IPI perdida
                    // (`ipi_recibidas` avanzando 134/136/140 y `ipi_prueba` OK).
                    // Dos defectos distintos no deben compartir una sola palabra:
                    // la prueba de IPIs vuelve a medir sólo IPIs.
                    // [T-027] `lapic_perdidos`: ticks del LAPIC que no se entregaron y
                    // se compensaron con el TSC. Debe ser 0 cuando la tolerancia es OK y
                    // explica el desvío cuando no lo es; sin este número el desvío no
                    // se puede atribuir a pérdida de interrupciones o a mala medida.
                    let _ = write!(s, " ticks_lapic {} pit {} tsc {} pit_perdidos {} lapic_perdidos {} periodo {} reloj {}",
                        lapic, pit, tsc, tsc.saturating_sub(pit),
                        crate::arch::smp::LAPIC_TICKS_PERDIDOS.load(Ordering::SeqCst),
                        n.lapic_periodo.load(Ordering::SeqCst), if ok_reloj { "OK" } else { "fuera" });
                }
                s.push('\n');
            }
            s.into_bytes()
        }
        ProcFileType::SmpEstres => {
            // T-025 E2: estrés concurrente REAL de los cerrojos del núcleo: todos
            // los núcleos en línea (AP y BSP a la vez) asignan/firman/liberan
            // marcos físicos y bloques del montículo y pelean por un contador
            // bajo Spinlock. Luego un TLB shootdown con acuse. Cualquier
            // invariante rota -> FALLO.
            use core::fmt::Write;
            use crate::arch::smp;
            let r = smp::estres_concurrente(4000);
            let mut s = String::new();
            let _ = write!(s, "nucleos: {} rondas: {} us: {}\n", r.nucleos, r.rondas, r.us);
            let mut errores = 0u64;
            for i in 0..smp::MAX_CORES {
                if r.ok_por_nucleo[i] == 0 && r.err_por_nucleo[i] == 0 { continue; }
                let _ = write!(s, "nucleo {} ok {} errores {}\n", i, r.ok_por_nucleo[i], r.err_por_nucleo[i]);
                errores += r.err_por_nucleo[i];
            }
            let _ = write!(s, "contador: {} esperado: {}\nmarcos_libres: {} -> {}\nsin_respuesta: {}\ntlb_shootdown: {}\n",
                r.contador, r.contador_esperado, r.libres_antes, r.libres_despues, r.sin_respuesta,
                if r.tlb_ok { "acusado" } else { "SIN ACUSE" });
            let ok = errores == 0 && r.contador == r.contador_esperado && r.libres_antes == r.libres_despues
                && r.sin_respuesta == 0 && r.tlb_ok && r.nucleos == smp::nucleos_en_linea();
            let _ = write!(s, "resultado: {}\n", if ok { "OK" } else { "FALLO" });
            s.into_bytes()
        }
        ProcFileType::NetTcp => proc_net_tcp().into_bytes(),
        ProcFileType::NetDev => proc_net_dev().into_bytes(),
        ProcFileType::Loadavg => {
            // [2.2.0] Carga media real (antes «0.02 0.01 0.00 1/N 10» fijo):
            // media exponencial de las tareas ejecutables cada 5 s, ejecutables
            // ahora / tareas vivas y último PID, como `loadavg_proc_show`.
            let c = process::carga::carga(process::carga::FIXED_1 / 200);
            let (e0, f0) = process::carga::entero_y_centesimas(c[0]);
            let (e1, f1) = process::carga::entero_y_centesimas(c[1]);
            let (e2, f2) = process::carga::entero_y_centesimas(c[2]);
            let (listos, tareas) = process::ejecutables_y_tareas();
            format!("{}.{:02} {}.{:02} {}.{:02} {}/{} {}\n", e0, f0, e1, f1, e2, f2,
                listos, tareas, process::ultimo_pid()).into_bytes()
        }
        ProcFileType::Mounts => {
            crate::drivers::storage::vfs::proc_mounts().into_bytes()
        }
        ProcFileType::MountInfo => {
            crate::drivers::storage::vfs::proc_mountinfo().into_bytes()
        }
        ProcFileType::MotivoMontaje(pid) => crate::syscall::montaje::motivo_de(pid).into_bytes(),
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
            let cpus = process::carga::tiempos_por_cpu();
            let (mut u, mut s, mut i) = (0u64, 0u64, 0u64);
            for (_, t) in &cpus { u += t.usuario; s += t.sistema; i += t.ocioso; }
            let mut out = format!("cpu  {} 0 {} {} 0 0 0 0 0 0\n", u, s, i);
            for (n, t) in &cpus {
                out.push_str(&format!("cpu{} {} 0 {} {} 0 0 0 0 0 0\n", n, t.usuario, t.sistema, t.ocioso));
            }
            let (total, por) = process::carga::interrupciones();
            out.push_str(&format!("intr {}", total));
            for n in por.iter() { out.push_str(&format!(" {}", n)); }
            let (listos, _) = process::ejecutables_y_tareas();
            let btime = crate::time::rtc::now_epoch() - (crate::time::pit::ticks() / crate::time::pit::PIT_HZ as u64) as i64;
            out.push_str(&format!(
                "\nctxt {}\nbtime {}\nprocesses {}\nprocs_running {}\nprocs_blocked 0\n",
                process::carga::cambios_de_contexto(), btime, process::ultimo_pid(), listos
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
            crate::ipc::informe().into_bytes()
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
        ProcFileType::PerfilDisco => perfil_disco().into_bytes(),
        ProcFileType::PerfilExec => perfil_exec().into_bytes(),
        ProcFileType::DropCaches => Vec::from(&b"0\n"[..]),
        ProcFileType::DirtyExpire => format!("{}\n",
            crate::fs::ext2::VOLCADO_PLAZO.load(core::sync::atomic::Ordering::Relaxed)).into_bytes(),
        ProcFileType::PipePollUs => format!("{}\n",
            crate::process::PIPE_POLL_WINDOW_US.load(core::sync::atomic::Ordering::Relaxed)).into_bytes(),
        ProcFileType::BklFree => format!("{}\n",
            crate::syscall::BKL_FREE.load(core::sync::atomic::Ordering::Relaxed) as u8).into_bytes(),
        ProcFileType::ConsoleBatchUs => format!("{}\n",
            crate::drivers::virtio_console::BATCH_US.load(core::sync::atomic::Ordering::Relaxed)).into_bytes(),
        ProcFileType::PerfilVida => format!("{}\n",
            crate::syscall::perfil_exec::VIDA_ACTIVA.load(core::sync::atomic::Ordering::Relaxed) as u8).into_bytes(),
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
                let tgid = process::with_process(pid, |p| if p.es_hilo { p.tgid } else { p.pid }).unwrap_or(pid);
                let hilos = 1 + process::hilos_del_grupo(tgid, 0);
                // [2.2.0] 10-13: minflt, cminflt, majflt, cmajflt (antes 0).
                let (ut, st, cut, cst, ev, cev) = match process::uso_grupo(pid) {
                    Some(u) if tgid == pid => (u.utime, u.stime, u.cutime, u.cstime, u.ev, u.cev),
                    _ => (snap.utime, snap.stime, 0, 0, snap.ev, process::Eventos::default()),
                };
                format!(
                    "{} ({}) {} {} 0 0 0 0 0 {} {} {} {} {} {} {} {} 20 0 {} 0 0 {} {} 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0\n",
                    snap.pid, name, state_ch, snap.ppid, ev.minflt, cev.minflt, ev.majflt, cev.majflt,
                    ut, st, cut, cst, hilos, vsize, snap.rss_paginas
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
                let tgid = process::with_process(pid, |p| if p.es_hilo { p.tgid } else { p.pid }).unwrap_or(pid);
                let hilos = 1 + process::hilos_del_grupo(tgid, 0);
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
                // [T-207] Ficha de muerte: un Zombie conserva cuánto ocupó al
                // morir y cuántos marcos devolvió al salir (Linux los pierde).
                let ficha = if snap.state == ProcessState::Zombie && snap.sin_mm {
                    format!("VmRSSalMorir:\t{:8} kB\nLiberado:\t{} marcos al salir\n", snap.rss_al_morir * 4, snap.liberados_al_salir)
                } else { String::new() };
                format!(
                    "Name:\t{}\nState:\t{} ({})\nTgid:\t{}\nPid:\t{}\nPPid:\t{}\nUid:\t{} {} {} {}\nGid:\t{} {} {} {}\nVmSize:\t{:8} kB\nVmHWM:\t{:8} kB\nVmRSS:\t{:8} kB\n{}Threads:\t{}\nSigPnd:\t{:016x}\nShdPnd:\t{:016x}\nSigBlk:\t{:016x}\nSigIgn:\t{:016x}\nSigCgt:\t{:016x}\nvoluntary_ctxt_switches:\t{}\nnonvoluntary_ctxt_switches:\t{}\n",
                    name, state_ch, state_str, tgid, snap.pid, snap.ppid,
                    snap.uid, snap.uid, snap.uid, snap.uid,
                    snap.gid, snap.gid, snap.gid, snap.gid,
                    snap.vmsize_kb, snap.maxrss_pag.max(snap.rss_paginas) * 4, snap.rss_paginas * 4, ficha, hilos,
                    pnd, 0u64, blk, ign, cgt,
                    snap.ev.nvcsw, snap.ev.nivcsw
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

/// Lista el contenido de un directorio en /proc para getdents.
pub fn list_proc_dir(path: &str) -> Vec<(String, bool)> {
    let mut entries = Vec::new();
    let p = path.trim_end_matches('/');
    if p == "/proc" || p.is_empty() {
        entries.push((String::from("."), true));
        entries.push((String::from(".."), true));
        entries.push((String::from("version"), false));
        entries.push((String::from("uptime"), false));
        entries.push((String::from("meminfo"), false));
        entries.push((String::from("cpuinfo"), false));
        entries.push((String::from("smp"), false));
        entries.push((String::from("smp_estres"), false));
        entries.push((String::from("loadavg"), false));
        entries.push((String::from("virtio_console"), false));
        entries.push((String::from("diskstats"), false));
        entries.push((String::from("perfil_disco"), false));
        entries.push((String::from("perfil_exec"), false));
        entries.push((String::from("mounts"), false));
        entries.push((String::from("modules"), false));
        entries.push((String::from("stat"), false));
        entries.push((String::from("sys"), true));
        entries.push((String::from("net"), true));
        entries.push((String::from("nvme"), false));
        entries.push((String::from("pipes"), false));
        entries.push((String::from("ipc"), false));
        entries.push((String::from("signals"), false));
        entries.push((String::from("syscalls"), false));
        entries.push((String::from("profiler"), false));
        entries.push((String::from("frames"), false));
        entries.push((String::from("dbg"), false));
        entries.push((String::from("abi"), false));
        entries.push((String::from("certification"), false));
        entries.push((String::from("self"), true));
        for pid in process::get_all_active_pids() {
            entries.push((format!("{}", pid), true));
        }
    } else if p == "/proc/sys" {
        entries.push((String::from("."), true));
        entries.push((String::from(".."), true));
        entries.push((String::from("portix"), true));
        entries.push((String::from("vm"), true));
    } else if p == "/proc/net" {
        entries.push((String::from("."), true));
        entries.push((String::from(".."), true));
        entries.push((String::from("tcp"), false));
        entries.push((String::from("dev"), false));
    } else if p == "/proc/sys/portix" {
        entries.push((String::from("."), true));
        entries.push((String::from(".."), true));
        entries.push((String::from("traza"), false));
        entries.push((String::from("process_traces"), false));
        entries.push((String::from("pipe_poll_us"), false));
        entries.push((String::from("bkl_free"), false));
        entries.push((String::from("console_batch_us"), false));
        entries.push((String::from("perfil_vida"), false));
    } else if p == "/proc/sys/vm" {
        entries.push((String::from("."), true));
        entries.push((String::from(".."), true));
        entries.push((String::from("dirty_expire_centisecs"), false));
        entries.push((String::from("drop_caches"), false));
    } else if p == "/proc/self" || p.starts_with("/proc/") {
        let rel = &p[6..];
        let valid = if rel == "self" {
            true
        } else if let Ok(pid) = rel.parse::<u64>() {
            process::get_process_snapshot(pid).is_some()
        } else {
            false
        };
        if valid {
            entries.push((String::from("."), true));
            entries.push((String::from(".."), true));
            entries.push((String::from("stat"), false));
            entries.push((String::from("status"), false));
            entries.push((String::from("cmdline"), false));
            entries.push((String::from("maps"), false));
            entries.push((String::from("symbols"), false));
            entries.push((String::from("mounts"), false));
            entries.push((String::from("mountinfo"), false));
            entries.push((String::from("motivo_montaje"), false));
        }
    }
    entries
}

/// Obtiene los metadatos Stat de una entrada en /proc.
pub fn stat_proc(path: &str) -> Result<Stat, i32> {
    let mut st = Stat::default();
    let (ft, is_dir) = match resolve_proc_path(path) {
        Some(x) => x,
        None => return Err(-2), // -ENOENT
    };
    if is_dir {
        st.st_mode = 0o040555; // S_IFDIR | 0555
        st.st_nlink = 2;
        st.st_size = 0;
    } else {
        let content = generate_content(ft);
        st.st_mode = if matches!(ft, ProcFileType::SerialTrace | ProcFileType::ProcessTraces | ProcFileType::DirtyExpire | ProcFileType::DropCaches | ProcFileType::PipePollUs | ProcFileType::BklFree | ProcFileType::ConsoleBatchUs | ProcFileType::PerfilVida | ProcFileType::IpcStatus) { 0o100644 } else { 0o100444 };
        st.st_nlink = 1;
        st.st_size = content.len() as i64;
    }
    st.st_blksize = 512;
    st.st_blocks = (st.st_size + 511) / 512;
    Ok(st)
}


/// [2.1.1] Datos de `/proc/cpuinfo` leídos del CPUID, con los nombres de flags
/// de Linux. `avx`, `avx2`, `fma`, `xsave` y `osxsave` sólo aparecen si Portix
/// los habilitó (XCR0), como hace Linux: un programa que los vea puede usarlos.
fn cpuinfo_real() -> (String, String, u32, u32, u32, String) {
    use core::arch::x86_64::{__cpuid, __cpuid_count, CpuidResult};
    let cero = CpuidResult { eax: 0, ebx: 0, ecx: 0, edx: 0 };
    let l0 = __cpuid(0);
    let mut v = [0u8; 12];
    v[0..4].copy_from_slice(&l0.ebx.to_le_bytes());
    v[4..8].copy_from_slice(&l0.edx.to_le_bytes());
    v[8..12].copy_from_slice(&l0.ecx.to_le_bytes());
    let vendor = String::from(core::str::from_utf8(&v).unwrap_or("desconocido"));
    let l1 = __cpuid(1);
    let base_fam = (l1.eax >> 8) & 0xF;
    let familia = if base_fam == 0xF { base_fam + ((l1.eax >> 20) & 0xFF) } else { base_fam };
    let mut modelo = (l1.eax >> 4) & 0xF;
    if base_fam == 0x6 || base_fam == 0xF { modelo |= ((l1.eax >> 16) & 0xF) << 4; }
    let paso = l1.eax & 0xF;
    let ext = __cpuid(0x8000_0000).eax;
    let l7 = if l0.eax >= 7 { __cpuid_count(7, 0) } else { cero };
    let e1 = if ext >= 0x8000_0001 { __cpuid(0x8000_0001) } else { cero };
    let marca = {
        let hw = crate::arch::hardware::HardwareInfo::detect_all();
        let b = hw.cpu.brand_str();
        if b.is_empty() { String::from("x86_64") } else { String::from(b) }
    };
    let avx = crate::arch::fpu::avx_activo();
    let osxsave = l1.ecx & (1 << 27) != 0;
    let bit = |r: u32, n: u32| r & (1 << n) != 0;
    let mut f = String::new();
    let mut add = |nombre: &str, si: bool| { if si { if !f.is_empty() { f.push(' '); } f.push_str(nombre); } };
    // CPUID.1:EDX
    for (n, nom) in [(0, "fpu"), (1, "vme"), (2, "de"), (3, "pse"), (4, "tsc"), (5, "msr"), (6, "pae"), (7, "mce"),
                     (8, "cx8"), (9, "apic"), (11, "sep"), (12, "mtrr"), (13, "pge"), (14, "mca"), (15, "cmov"),
                     (16, "pat"), (17, "pse36"), (19, "clflush"), (23, "mmx"), (24, "fxsr"), (25, "sse"), (26, "sse2"),
                     (27, "ss"), (28, "ht")] {
        add(nom, bit(l1.edx, n));
    }
    add("syscall", bit(e1.edx, 11));
    add("nx", bit(e1.edx, 20));
    add("pdpe1gb", bit(e1.edx, 26));
    add("rdtscp", bit(e1.edx, 27));
    add("lm", bit(e1.edx, 29));
    // CPUID.1:ECX
    for (n, nom) in [(0, "pni"), (1, "pclmulqdq"), (9, "ssse3"), (13, "cx16"), (19, "sse4_1"), (20, "sse4_2"),
                     (22, "movbe"), (23, "popcnt"), (25, "aes"), (29, "f16c"), (30, "rdrand"), (31, "hypervisor")] {
        add(nom, bit(l1.ecx, n));
    }
    add("fma", avx && bit(l1.ecx, 12));
    add("xsave", osxsave && bit(l1.ecx, 26));
    add("avx", avx && bit(l1.ecx, 28));
    add("osxsave", osxsave);
    add("lahf_lm", bit(e1.ecx, 0));
    add("abm", bit(e1.ecx, 5));
    // CPUID.7.0:EBX
    add("fsgsbase", bit(l7.ebx, 0));
    add("bmi1", bit(l7.ebx, 3));
    add("avx2", avx && bit(l7.ebx, 5));
    add("smep", bit(l7.ebx, 7));
    add("bmi2", bit(l7.ebx, 8));
    add("erms", bit(l7.ebx, 9));
    add("rdseed", bit(l7.ebx, 18));
    add("adx", bit(l7.ebx, 19));
    add("smap", bit(l7.ebx, 20));
    add("clflushopt", bit(l7.ebx, 23));
    add("sha_ni", bit(l7.ebx, 29));
    (vendor, marca, familia, modelo, paso, f)
}

/// `/proc/net/tcp` con el formato de Linux (lo leen `netstat` y `ss`): una
/// fila por conexión TCP viva del núcleo. Direcciones y puertos en hex como
/// en Linux; `tx_queue` = bytes en vuelo, `rx_queue` = bytes por leer y
/// `retrnsmt` = retransmisiones por RTO. Lo que Portix no lleva (temporizador,
/// uid distinto de root, inodo) va a 0. Sólo IPv4, como el fichero de Linux.
fn proc_net_tcp() -> String {
    use crate::net::tcp::TcpState;
    let mut out = String::from("  sl  local_address rem_address   st tx_queue rx_queue tr tm->when retrnsmt   uid  timeout inode\n");
    for (i, c) in crate::net::tcp::tcp_snapshot().iter().filter(|c| !c.local_ip.is_v6()).enumerate() {
        let st = match c.state {
            TcpState::Established => 0x01, TcpState::SynSent => 0x02, TcpState::SynReceived => 0x03,
            TcpState::FinWait1 => 0x04, TcpState::FinWait2 => 0x05, TcpState::TimeWait => 0x06,
            TcpState::Closed => 0x07, TcpState::CloseWait => 0x08, TcpState::LastAck => 0x09,
            TcpState::Listen => 0x0A, TcpState::Closing => 0x0B,
        };
        let hex = |ip: [u8; 4]| u32::from_le_bytes(ip);
        out.push_str(&format!(
            "{:4}: {:08X}:{:04X} {:08X}:{:04X} {:02X} {:08X}:{:08X} 00:00000000 {:08X}     0        0 0\n",
            i, hex(c.local_ip.v4()), c.local_port, hex(c.remote_ip.v4()), c.remote_port, st,
            c.in_flight, c.rx, c.retx_rto
        ));
    }
    out
}

/// `/proc/net/dev` con el formato de Linux. Sólo la tarjeta activa (eth0):
/// paquetes (del driver), bytes y errores de envío (de `nic`). Las columnas que
/// Portix no mide (descartes, fifo, trama, colisiones…) van a 0.
fn proc_net_dev() -> String {
    let mut out = String::from("Inter-|   Receive                                                |  Transmit\n face |bytes    packets errs drop fifo frame compressed multicast|bytes    packets errs drop fifo colls carrier compressed\n");
    if crate::drivers::net::nic::is_active() {
        let (rxp, txp) = crate::drivers::net::nic::get_stats();
        let (rxb, txb, txe) = crate::drivers::net::nic::contadores_bytes();
        out.push_str(&format!(
            "  eth0: {:>8} {:>7}    0    0    0     0          0         0 {:>8} {:>7} {:>4}    0    0     0       0          0\n",
            rxb, rxp, txb, txp, txe
        ));
    }
    out
}

/// [2.2.0] /proc/perfil_exec: reparto acumulado de `execve` por fases
/// (`exec_ciclos_<fase>`), más fork y la liberación del espacio al salir.
fn perfil_exec() -> String {
    use core::sync::atomic::Ordering::Relaxed;
    use crate::syscall::perfil_exec as p;
    let mut s = String::new();
    s.push_str(&format!("tsc_hz {}\n", crate::time::pit::tsc_hz_cacheado()));
    s.push_str(&format!("exec_llamadas {}\n", p::EXECS.load(Relaxed)));
    s.push_str(&format!("exec_ciclos {}\n", p::CICLOS_TOTAL.load(Relaxed)));
    s.push_str(&format!("exec_bytes_abiertos {}\n", p::BYTES_LEIDOS.load(Relaxed)));
    for (i, f) in p::FASES.iter().enumerate() {
        s.push_str(&format!("exec_ciclos_{} {}\n", f, p::CICLOS[i].load(Relaxed)));
    }
    for (i, f) in p::SEG.iter().enumerate() {
        s.push_str(&format!("seg_{} {}\n", f, p::SEG_CICLOS[i].load(Relaxed)));
    }
    for (i, f) in p::TRAMOS.iter().enumerate() {
        s.push_str(&format!("tramo_{}_n {}\ntramo_{}_ciclos {}\n", f, p::TRAMO_N[i].load(Relaxed), f, p::TRAMO_CICLOS[i].load(Relaxed)));
    }
    s.push_str(&format!("fallos_pagina {}\nfallos_pagina_ciclos {}\n", p::FALLOS_PAGINA.load(Relaxed), p::CICLOS_FALLOS_PAGINA.load(Relaxed)));
    s.push_str(&format!("simbolos_reutilizados {}\n", crate::system::symbols::REUTILIZADOS_TOTAL.load(Relaxed)));
    s.push_str(&format!("imagenes_aciertos {}\nimagenes_fallos {}\n",
        crate::elf::imagenes::ACIERTOS.load(Relaxed), crate::elf::imagenes::FALLOS.load(Relaxed)));
    s.push_str(&format!("fork_llamadas {}\n", p::FORKS.load(Relaxed)));
    s.push_str(&format!("fork_ciclos {}\n", p::CICLOS_FORK.load(Relaxed)));
    s.push_str(&format!("salida_liberaciones {}\n", p::SALIDAS.load(Relaxed)));
    s.push_str(&format!("salida_ciclos_liberar {}\n", p::CICLOS_SALIDA_LIBERAR.load(Relaxed)));
    s.push_str(&format!("vida_sys_n {}\nvida_sys_ciclos {}\nvida_bkl_ciclos {}\nvida_salida_n {}\nvida_salida_ciclos {}\n",
        p::VIDA_SYS_N.load(Relaxed), p::VIDA_SYS_CICLOS.load(Relaxed), p::VIDA_BKL_CICLOS.load(Relaxed),
        p::VIDA_SALIDA_N.load(Relaxed), p::VIDA_SALIDA_CICLOS.load(Relaxed)));
    // Syscalls hechas dentro de la "vida" de un programa: `vida_sc <num> <n> <ciclos>`.
    for i in 0..p::SC_MAX {
        let n = p::SC_N[i].load(Relaxed);
        if n != 0 { s.push_str(&format!("vida_sc {} {} {}\n", i, n, p::SC_CICLOS[i].load(Relaxed))); }
    }
    s
}

/// [2.2.0] /proc/perfil_disco: contadores acumulados del ext2 y del IDE
/// (`clave valor`, ciclos TSC). Quien mide resta dos lecturas.
fn perfil_disco() -> String {
    use core::sync::atomic::Ordering::Relaxed;
    use crate::fs::ext2::perfil as e;
    use crate::drivers::storage::ata::perfil as a;
    let filas: [(&str, u64); 32] = [
        ("tsc_hz", crate::time::pit::tsc_hz_cacheado()),
        ("ext2_escrituras", e::ESCRITURAS.load(Relaxed)),
        ("ext2_ciclos_escritura", e::CICLOS_ESCRITURA.load(Relaxed)),
        ("ext2_ciclos_asignar", e::CICLOS_ASIGNAR.load(Relaxed)),
        ("ext2_ciclos_truncar", e::CICLOS_TRUNCAR.load(Relaxed)),
        ("ext2_vaciados_lote", e::VACIADOS_LOTE.load(Relaxed)),
        ("ext2_bloques_volcados", e::BLOQUES_VOLCADOS.load(Relaxed)),
        ("ext2_tramos", e::TRAMOS.load(Relaxed)),
        ("ext2_ciclos_vaciar_lote", e::CICLOS_VACIAR_LOTE.load(Relaxed)),
        ("ext2_ciclos_tramos_disco", e::CICLOS_TRAMOS_DISCO.load(Relaxed)),
        ("ext2_superbloques", e::SUPERBLOQUES.load(Relaxed)),
        ("ext2_ciclos_superbloques", e::CICLOS_SUPERBLOQUES.load(Relaxed)),
        ("ext2_volcados", e::VOLCADOS.load(Relaxed)),
        ("ext2_ciclos_volcado", e::CICLOS_VOLCADO.load(Relaxed)),
        ("lect_llamadas", e::LECT_LLAMADAS.load(Relaxed)),
        ("lect_ciclos", e::LECT_CICLOS.load(Relaxed)),
        ("lect_ciclos_metadatos", e::LECT_CICLOS_METADATOS.load(Relaxed)),
        ("lect_ciclos_validar", e::LECT_CICLOS_VALIDAR.load(Relaxed)),
        ("ext2_lecturas", e::LECTURAS.load(Relaxed)),
        ("ext2_ciclos_lectura", e::CICLOS_LECTURA.load(Relaxed)),
        ("ext2_ciclos_leer_resolver", e::CICLOS_LEER_RESOLVER.load(Relaxed)),
        ("ext2_ciclos_leer_mapear", e::CICLOS_LEER_MAPEAR.load(Relaxed)),
        ("ext2_ciclos_leer_tramo", e::CICLOS_LEER_TRAMO.load(Relaxed)),
        ("ext2_ciclos_leer_bloques", e::CICLOS_LEER_BLOQUES.load(Relaxed)),
        ("ata_ordenes_escritura", a::ORDENES_ESCRITURA.load(Relaxed)),
        ("ata_sectores_escritos", a::SECTORES_ESCRITOS.load(Relaxed)),
        ("ata_ordenes_lectura", a::ORDENES_LECTURA.load(Relaxed)),
        ("ata_sectores_leidos", a::SECTORES_LEIDOS.load(Relaxed)),
        ("ata_ciclos_orden", a::CICLOS_ORDEN.load(Relaxed)),
        ("ata_ciclos_espera", a::CICLOS_ESPERA.load(Relaxed)),
        ("ata_sondeos", a::SONDEOS.load(Relaxed)),
        ("ata_vaciados_cache", a::VACIADOS_CACHE.load(Relaxed)),
    ];
    let mut s = String::new();
    for (k, v) in filas.iter() { s.push_str(&format!("{} {}\n", k, v)); }
    s.push_str(&format!("ata_ciclos_vaciado_cache {}\n", a::CICLOS_VACIADO_CACHE.load(Relaxed)));
    s.push_str(&format!("ext2_bloques_directos {}\n", e::LECT_BLOQUES_DIRECTOS.load(Relaxed)));
    // [2.2.0] El reloj frente al TSC: entre dos lecturas, CLOCK_MONOTONIC
    // debe avanzar lo mismo que el TSC (la línea base lo compara alrededor de
    // px-banco), y los ticks compensados y los reinyectados que se descontaron.
    let reloj = crate::time::pit::monotonic_ns();
    s.push_str(&format!("reloj_ns {}\ntsc_ahora {}\n", reloj, crate::syscall::perfil_exec::tsc()));
    s.push_str(&format!("irq0_perdidos {}\nirq0_reinyectados {}\n",
        crate::time::pit::IRQ0_PERDIDOS.load(Relaxed), crate::time::pit::IRQ0_REINYECTADOS.load(Relaxed)));
    {
        // [2.2.0] Los últimos fsync, del más antiguo al más reciente (al final: portix-bench
        // lee sólo los primeros 2 KiB).
        let g = crate::fs::ext2::FSYNCS.lock();
        let n = g.1.min(crate::fs::ext2::FSYNCS_N);
        for k in 0..n {
            let (t0, c, v) = g.0[(g.1 - n + k) % crate::fs::ext2::FSYNCS_N];
            s.push_str(&format!("fsync {} {} {}\n", t0, c, v));
        }
    }
    s
}
