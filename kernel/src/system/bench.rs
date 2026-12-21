// kernel/src/system/bench.rs — [T-011] Mediciones REALES del propio sistema.
//
// Sustituye a las cifras afirmadas ("48 ns vs Linux", "170x menos RAM que
// Windows") por medidas tomadas en esta máquina, en este arranque:
//   - arranque hasta escritorio: TSC leído cuando el compositor presenta el
//     escritorio (`present done`), convertido con la frecuencia calibrada
//     contra el PIT; incluye firmware y cargador porque el TSC cuenta desde
//     el reset.
//   - memoria física en uso: del asignador de marcos (`mem::frame_alloc`).
//   - lectura ext2: MB/s leyendo entero un fichero grande de la raíz por el
//     contrato `FileSystem` (VFS -> ext2 -> ATA), medido con el TSC.
// La latencia de syscall se mide desde Ring 3 por `/bin/portix-bench`
// (getpid x N por TSC): el núcleo no puede medirla honestamente desde Ring 0.
//
// No hay comparativas con otros sistemas: no se pueden medir aquí en
// igualdad de condiciones, así que no se afirman.

// Sin deuda de `// SAFETY:` (RFC-0024, regla 7; T-214): clippy vigila que siga así.
#![deny(clippy::undocumented_unsafe_blocks)]
use core::sync::atomic::{AtomicU64, Ordering};
use alloc::string::String;
use alloc::format;
use crate::arch::Spinlock;

static TSC_DESKTOP: AtomicU64 = AtomicU64::new(0);

/// Llamar una sola vez cuando el escritorio queda presentado.
pub fn mark_desktop_ready() {
    if TSC_DESKTOP.load(Ordering::Relaxed) == 0 {
        TSC_DESKTOP.store(crate::system::devsuite::read_tsc(), Ordering::Relaxed);
    }
}

#[derive(Clone, Copy, Default)]
pub struct Measurements {
    pub boot_ms: u64,      // 0 = no disponible (TSC sin calibrar)
    pub ram_used_kib: u64,    // fijo del nucleo + monticulo usado + marcos de usuario
    pub ram_total_kib: u64,    // fijo del nucleo + marcos administrables
    pub ram_peak_kib: u64,     // pico de marcos de usuario
    pub ram_fixed_kib: u64,     // nucleo + monticulo (64 MiB) + back buffer: reservado siempre
    pub heap_live: u64,       // asignaciones vivas del monticulo (allocs - frees)
    pub heap_used_kib: u64,   // bytes entregados por el buddy (contador exacto)
    pub heap_free_kib: u64,   // suma de bloques libres por orden (comprobacion cruzada)
    pub frames_used_kib: u64,
    pub ext2_bytes: u64,
    pub ext2_us: u64,
    pub ext2_kbps: u64,        // KiB/s (0 = no se pudo leer)
    pub ext2_us2: u64,         // segunda pasada (caliente)
    pub ext2_kbps2: u64,
    pub cache_hits: u64,
    pub cache_misses: u64,
    pub cache_bytes: u64,
    pub tsc_hz: u64,
}

static LATEST: Spinlock<Option<Measurements>> = Spinlock::new(None);

/// Última medición realizada en este arranque (para el panel gráfico).
pub fn latest() -> Option<Measurements> { *LATEST.lock() }

/// Fichero grande de la raíz ext2 usado para la medida de lectura.
pub const READ_FILE: &str = "/bin/test_posix";

/// Realiza las mediciones ahora y las deja en `ultimas()`.
pub fn measure() -> Measurements {
    let mut m = Measurements::default();
    m.tsc_hz = crate::time::pit::tsc_hz_estimate();
    let t_esc = TSC_DESKTOP.load(Ordering::Relaxed);
    if m.tsc_hz > 0 && t_esc > 0 {
        m.boot_ms = t_esc / (m.tsc_hz / 1000).max(1);
    }
    // Memoria fisica: (a) zona fija reservada por el nucleo (codigo, monticulo
    // de 64 MiB, back buffer) = todo lo que hay por debajo de MARCOS_BASE;
    // (b) del monticulo, lo realmente ocupado (contando los bloques libres por
    // orden del buddy, sin tocar allocator.rs); (c) marcos de usuario.
    let (total, free_count, peak, _) = crate::mem::frame_alloc::stats();
    m.ram_fixed_kib = (crate::mem::frame_alloc::FRAMES_BASE as u64) / 1024;
    // Monticulo: bytes entregados (contador exacto) y, como comprobacion
    // cruzada, HEAP_SIZE - suma de bloques libres por orden; si no coinciden
    // los contadores del buddy estan rotos y la prueba de la suite lo detecta.
    let st = &crate::mem::allocator::ALLOC_STATS;
    let a = st.total_allocs.load(Ordering::Relaxed) as u64;
    let f = st.total_frees.load(Ordering::Relaxed) as u64;
    m.heap_live = a.saturating_sub(f);
    m.heap_used_kib = (st.bytes_in_use.load(Ordering::Relaxed) as u64) / 1024;
    let mut free: u64 = 0;
    for (i, fb) in st.free_blocks.iter().enumerate() {
        free = free.saturating_add((fb.load(Ordering::Relaxed) as u64) << (crate::mem::MIN_ORDER + i));
    }
    m.heap_free_kib = free / 1024;
    m.frames_used_kib = (total.saturating_sub(free_count) as u64) * 4;
    m.ram_total_kib = m.ram_fixed_kib + (total as u64) * 4;
    m.ram_used_kib = m.ram_fixed_kib + m.frames_used_kib;
    m.ram_peak_kib = (peak as u64) * 4;

    // Lectura secuencial completa por el contrato, en trozos de 64 KiB, DOS
    // veces: la primera suele venir del disco, la segunda de la caché de
    // bloques (T-001). Se publican ambas y los aciertos/fallos de la caché.
    if let Some(tam) = crate::drivers::storage::vfs::tam_fs(READ_FILE) {
        let mut buf = alloc::vec![0u8; 65536];
        let mut pass = |m: &mut Measurements, second: bool| {
            let mut read_pos = 0u64;
            let t0 = crate::system::devsuite::read_tsc();
            while (read_pos as usize) < tam {
                match crate::drivers::storage::vfs::read_fs(READ_FILE, read_pos, &mut buf) {
                    Ok(0) | Err(_) => break,
                    Ok(n) => read_pos += n as u64,
                }
            }
            let t1 = crate::system::devsuite::read_tsc();
            if m.tsc_hz == 0 { return; }
            let us = t1.wrapping_sub(t0) / (m.tsc_hz / 1_000_000).max(1);
            let kbps = if us > 0 { (read_pos * 1_000_000 / 1024) / us } else { 0 };
            if second { m.ext2_us2 = us; m.ext2_kbps2 = kbps; }
            else { m.ext2_bytes = read_pos; m.ext2_us = us; m.ext2_kbps = kbps; }
        };
        // Fria de verdad: se descarta la cache antes (es write-through, no se pierde nada).
        let _ = crate::drivers::storage::vfs::with_fs(READ_FILE, |fs| fs.drop_block_cache());
        pass(&mut m, false);
        pass(&mut m, true);
    }
    if let Some(Some((a, f, bytes))) = crate::drivers::storage::vfs::with_fs(READ_FILE, |fs| fs.block_cache()) {
        m.cache_hits = a; m.cache_misses = f; m.cache_bytes = bytes as u64;
    }
    *LATEST.lock() = Some(m);
    m
}

/// Líneas de texto (sin color) con las medidas, para terminal y panel.
pub fn lines(m: &Measurements) -> [String; 4] {
    let boot = if m.boot_ms > 0 {
        format!("[BENCH-REAL] arranque hasta escritorio: {} ms (TSC desde reset, incluye firmware; TSC {} MHz)", m.boot_ms, m.tsc_hz / 1_000_000)
    } else {
        String::from("[BENCH-REAL] arranque hasta escritorio: no disponible (TSC sin calibrar)")
    };
    let ram = format!("[BENCH-REAL] memoria fisica en uso: {} KiB de {} KiB (reserva fija del nucleo {} KiB, que incluye un monticulo de {} KiB con {} KiB ocupados en {} asignaciones vivas y {} KiB libres; marcos de usuario {} KiB, pico {} KiB)",
        m.ram_used_kib, m.ram_total_kib, m.ram_fixed_kib, (crate::mem::HEAP_SIZE as u64) / 1024, m.heap_used_kib, m.heap_live, m.heap_free_kib, m.frames_used_kib, m.ram_peak_kib);
    let ext2 = if m.ext2_kbps > 0 {
        format!("[BENCH-REAL] lectura ext2 ({}): {} bytes en {} us = {} KiB/s por VFS->ext2->ATA; segunda pasada {} us = {} KiB/s; cache de bloques {} KiB: {} aciertos, {} fallos",
            READ_FILE, m.ext2_bytes, m.ext2_us, m.ext2_kbps, m.ext2_us2, m.ext2_kbps2, m.cache_bytes / 1024, m.cache_hits, m.cache_misses)
    } else {
        format!("[BENCH-REAL] lectura ext2 ({}): no medida (fichero no legible)", READ_FILE)
    };
    let sys = String::from("[BENCH-REAL] latencia de syscall: medir desde Ring 3 con `run portix-bench` (getpid x100000 por TSC)");
    [boot, ram, ext2, sys]
}
