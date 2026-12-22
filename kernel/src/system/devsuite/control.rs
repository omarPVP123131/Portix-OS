//! Escrituras de control de la suite de depuración y el informe de mapas de un proceso.
//!
//! Separado de `system/devsuite.rs` sin cambios en el código (T-266).

use super::*;

// ─────────────────────────────────────────────────────────────────────────────
//  Control de la suite desde espacio de usuario (escritura a /proc/*)
// ─────────────────────────────────────────────────────────────────────────────
/// Aplica un comando de control escrito en `/proc/syscalls`, `/proc/profiler`,
/// `/proc/dbg` o `/proc/sys/portix/serial_trace`. Devuelve bytes o un error negativo.
pub fn control_write(file_name: &str, data: &[u8]) -> i64 {
    let cmd = match core::str::from_utf8(data) {
        Ok(s) => s.trim(),
        Err(_) => return -22, // -EINVAL
    };
    match (file_name, cmd) {
        ("syscalls", "on") | ("syscalls", "1") => { set_tracing(true); data.len() as i64 }
        ("syscalls", "off") | ("syscalls", "0") => { set_tracing(false); data.len() as i64 }
        ("serial_trace", "on") | ("serial_trace", "1") => {
            crate::drivers::serial::set_trace(true); data.len() as i64
        }
        ("serial_trace", "off") | ("serial_trace", "0") => {
            crate::drivers::serial::set_trace(false); data.len() as i64
        }
        // [2.2.0] Trazas del ciclo de vida de los procesos: serie+dmesg o sólo dmesg.
        ("process_traces", "on") | ("process_traces", "1") => {
            crate::drivers::serial::set_process_traces(true); data.len() as i64
        }
        ("process_traces", "off") | ("process_traces", "0") => {
            crate::drivers::serial::set_process_traces(false); data.len() as i64
        }
        // [2.2.0] Plazo del volcado diferido de ext2, en centisegundos (como Linux).
        ("dirty_expire_centisecs", c) => match c.parse::<u64>() {
            Ok(v) if v <= 8_640_000 => {
                crate::fs::ext2::FLUSH_DEADLINE.store(v, Ordering::Relaxed);
                data.len() as i64
            }
            _ => -22,
        },
        // [T-179] Como Linux: 1 caché de páginas, 2 dentries/inodos, 3 ambas.
        // Aquí las tres vacían la caché de bloques y la de rutas de cada sistema.
        ("drop_caches", "1" | "2" | "3") => {
            crate::drivers::storage::vfs::drop_caches();
            data.len() as i64
        }
        ("drop_caches", _) => -22,
        // [2.2.0] Tope del sondeo de una tubería vacía antes de dormir (µs, 0 = no).
        ("pipe_poll_us", c) => match c.parse::<u64>() {
            Ok(v) if v <= 10_000 => {
                crate::process::PIPE_POLL_WINDOW_US.store(v, Ordering::Relaxed);
                data.len() as i64
            }
            _ => -22,
        },
        // [2.2.0] Syscalls sin el cerrojo grande (1) o todas con él (0).
        ("bkl_free", "0") => { crate::syscall::BKL_FREE.store(false, Ordering::Relaxed); data.len() as i64 }
        ("bkl_free", "1") => { crate::syscall::BKL_FREE.store(true, Ordering::Relaxed); data.len() as i64 }
        ("bkl_free", _) => -22,
        // [T-186] Prueba de la IPC en contexto de interrupción (TEST 4983).
        ("ipc", "irq1_with_lock") => match crate::ipc::irq1_test_with_lock() {
            0 => data.len() as i64,
            e => e,
        },
        // [T-191] La IRQ 1 sin ruta con la tabla de procesos ocupada (TEST 4986).
        ("ipc", "irq1_with_table") => match crate::ipc::irq1_test_with_table() {
            0 => data.len() as i64,
            e => e,
        },
        ("ipc", _) => -22,
        // [2.2.0] Ventana de agrupación de avisos de la consola virtio (µs, 0 = por línea).
        ("console_batch_us", c) => match c.parse::<u64>() {
            Ok(v) if v <= 1_000_000 => {
                crate::drivers::virtio_console::BATCH_US.store(v, Ordering::Relaxed);
                data.len() as i64
            }
            _ => -22,
        },
        // [2.2.0] Reparto por syscall de la "vida" en /proc/exec_profile (0/1).
        ("life_profile", c @ ("0" | "1")) => {
            crate::syscall::exec_profile::LIFE_ACTIVE.store(c == "1", Ordering::Relaxed);
            data.len() as i64
        }
        ("life_profile", _) => -22,
        ("syscalls", c) if c.starts_with("pid ") => {
            match c[4..].trim().parse::<u64>() {
                Ok(pid) => { TRACE_FILTER_PID.store(pid, Ordering::Relaxed); data.len() as i64 }
                Err(_) => -22,
            }
        }
        ("syscalls", "clear") => {
            if let Some(mut g) = TRACER.try_lock() {
                g.head = 0;
                g.produced = 0;
                g.dropped = 0;
                g.max_cycles = 0;
                g.total_cycles = 0;
            }
            data.len() as i64
        }
        ("profiler", "on") | ("profiler", "1") => { set_profiling(true); data.len() as i64 }
        ("profiler", "off") | ("profiler", "0") => { set_profiling(false); data.len() as i64 }
        ("profiler", "clear") => {
            if let Some(mut g) = PROFILER.try_lock() {
                for i in 0..MAX_PROFILES {
                    g.profiles[i] = ProcessProfile::empty();
                }
                g.total_samples = 0;
            }
            data.len() as i64
        }
        // [T-251] Desborda a propósito la pila de núcleo de quien escribe (no vuelve si la
        // guarda funciona). Solo root abre `/proc/dbg` para escribir (T-163).
        ("dbg", "overflow_stack") => crate::process::kernel_stack::exhaust_for_test(),
        ("dbg", "trace on") => { set_tracing(true); data.len() as i64 }
        ("dbg", "trace off") => { set_tracing(false); data.len() as i64 }
        _ => -22,
    }
}

// ─────────────────────────────────────────────────────────────────────────────
//  Mapa de memoria de un proceso (/proc/<pid>/maps) — recorrido real de tablas
// ─────────────────────────────────────────────────────────────────────────────
/// Regiones canónicas del espacio de usuario de Portix OS.
pub fn get_maps_report(pid: u64) -> String {
    let mut out = String::new();
    out.push_str("==============================================================\n");
    out.push_str("  MAPA DE MEMORIA DEL PROCESO (/proc/<pid>/maps)\n");
    out.push_str("==============================================================\n\n");

    let info = crate::process::with_process(pid, |p| {
        (
            p.name_len, p.name, p.ppid, p.cr3, p.user_rip, p.user_rsp,
            p.program_break, p.program_break_end, p.mmap_base, p.user_stack_phys,
        )
    });
    let (name_len, name, ppid, cr3, entry, user_rsp, brk, brk_end, mmap_base, stack_phys) = match info {
        Some(v) => v,
        None => {
            out.push_str("  [ERROR] El proceso indicado no existe o ha terminado.\n");
            return out;
        }
    };
    let name = unsafe { core::str::from_utf8(core::slice::from_raw_parts(name.as_ptr(), name_len.min(31))) }
        .unwrap_or("?");
    // [T-207] Un Zombie ya no tiene espacio (se liberó al salir): nada que
    // recorrer, y su CR3 a 0 no es una tabla.
    if cr3 == 0 {
        out.push_str(&format!("  Proceso PID {} (padre {}) '{}': sin espacio de direcciones (Zombie, liberado al salir).\n", pid, ppid, name));
        return out;
    }

    out.push_str(&format!("  Proceso                   : PID {} (padre {}) nombre '{}'\n", pid, ppid, name));
    out.push_str(&format!("  CR3 (directorio de pagina): 0x{:016x}\n", cr3));
    out.push_str(&format!("  Punto de entrada (RIP)    : 0x{:016x}\n", entry));
    out.push_str(&format!("  Pila de usuario (RSP)     : 0x{:016x}\n", user_rsp));
    out.push_str(&format!("  Segmento de pila (fisico) : 0x{:016x}\n", stack_phys));

    // Recorrido REAL de la tabla de páginas (PML4 -> PDPT -> PD -> PT) con el
    // CR3 del proceso. Cada region se sondea con un paso acotado para no
    // recorrer decenas de GB de espacio virtual vacio.
    let image_base: u64 = crate::elf::PIE_LOAD_BASE;
    let image_end = image_base + 4 * 1024 * 1024;
    let vdso = crate::time::vdso::VDSO_DATA_ADDR as u64;
    let regions: [(&str, u64, u64); 6] = [
        ("image  (codigo+datos)", image_base, image_end),
        ("heap   (brk)",          brk as u64, core::cmp::max(brk_end as u64, brk as u64 + 4096)),
        ("mmap   (mapeos)",       mmap_base as u64, mmap_base as u64 + 4 * 1024 * 1024),
        ("stack  (pila)",         crate::process::USER_STACK_TOP as u64 - 65536, crate::process::USER_STACK_TOP as u64),
        ("sigreturn (trampolin)", 0x0000_0000_7FF0_0000, 0x0000_0000_7FF0_1000),
        ("vdso   (datos+ELF)",    vdso, vdso + 0x2000),
    ];

    out.push_str("\n  >> REGIONES DEL ESPACIO DE DIRECCIONES\n");
    out.push_str("    region                   inicio               fin                  paginas  sondeo\n");
    let mut total_pages = 0usize;
    for (label, start, end) in regions.iter() {
        let span = end.saturating_sub(*start);
        let steps = ((span / 4096).max(1)) as usize;
        let stride = if steps > 1024 { (steps / 1024).max(1) } else { 1 };
        let mut pages = 0usize;
        let mut probes = 0usize;
        let mut off = 0u64;
        while off < span {
            probes += 1;
            if crate::mem::paging::translate(cr3, (*start + off) as usize).is_some() {
                pages += 1;
            }
            off += 4096 * stride as u64;
        }
        let resident = pages * stride;
        total_pages += resident;
        out.push_str(&format!(
            "    {:<24} 0x{:016x} 0x{:016x} {:>8}  cada {} pagina(s)\n",
            label, start, end, resident, stride
        ));
        let _ = probes;
    }
    out.push_str(&format!("\n    Paginas residentes (estimadas por sondeo): {} ({} KiB)\n", total_pages, total_pages * 4));
    out.push_str(&format!("    Limite de la pila de usuario             : 0x{:016x} ({} KiB)\n",
        crate::process::USER_STACK_TOP as u64, crate::process::USER_STACK_SIZE / 1024));
    out.push_str(&format!("    Base de la pila de usuario               : 0x{:016x}\n",
        crate::process::USER_STACK_TOP as u64 - crate::process::USER_STACK_SIZE as u64));
    out.push_str(&format!("    Heap: program_break = 0x{:016x} ... 0x{:016x} ({} KiB)\n",
        brk, brk_end, (brk_end.saturating_sub(brk) as u64) / 1024));

    out.push_str("\n  >> SIMBOLOS DE DEPURACION\n");
    out.push_str("    El binario se carga como ELF PIE en 0x0000555555554000 + load_bias;\n");
    out.push_str("    el mapa se obtiene recorriendo PML4 -> PDPT -> PD -> PT con el CR3 real.\n");

    out.push_str("\n[DEVSUITE-OPERATIONAL] Mapa de memoria del proceso generado por recorrido real de tablas.\n");
    out
}
