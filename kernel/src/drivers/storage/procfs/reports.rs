//! Informes de `/proc`: CPU, red y perfiles de exec y de disco.
//!
//! Separado de `drivers/storage/procfs.rs` sin cambios en el código (T-263).

// Sin deuda de `// SAFETY:` (RFC-0024, regla 7; T-214): clippy vigila que siga así.
#![deny(clippy::undocumented_unsafe_blocks)]
use super::*;

/// [2.1.1] Datos de `/proc/cpuinfo` leídos del CPUID, con los nombres de flags
/// de Linux. `avx`, `avx2`, `fma`, `xsave` y `osxsave` sólo aparecen si Portix
/// los habilitó (XCR0), como hace Linux: un programa que los vea puede usarlos.
pub(super) fn cpuinfo_real() -> (String, String, u32, u32, u32, String) {
    use core::arch::x86_64::{__cpuid, __cpuid_count, CpuidResult};
    let zero = CpuidResult { eax: 0, ebx: 0, ecx: 0, edx: 0 };
    let l0 = __cpuid(0);
    let mut v = [0u8; 12];
    v[0..4].copy_from_slice(&l0.ebx.to_le_bytes());
    v[4..8].copy_from_slice(&l0.edx.to_le_bytes());
    v[8..12].copy_from_slice(&l0.ecx.to_le_bytes());
    let vendor = String::from(core::str::from_utf8(&v).unwrap_or("desconocido"));
    let l1 = __cpuid(1);
    let base_fam = (l1.eax >> 8) & 0xF;
    let family = if base_fam == 0xF { base_fam + ((l1.eax >> 20) & 0xFF) } else { base_fam };
    let mut model = (l1.eax >> 4) & 0xF;
    if base_fam == 0x6 || base_fam == 0xF { model |= ((l1.eax >> 16) & 0xF) << 4; }
    let stepping = l1.eax & 0xF;
    let ext = __cpuid(0x8000_0000).eax;
    let l7 = if l0.eax >= 7 { __cpuid_count(7, 0) } else { zero };
    let e1 = if ext >= 0x8000_0001 { __cpuid(0x8000_0001) } else { zero };
    let brand = {
        let hw = crate::arch::hardware::HardwareInfo::detect_all();
        let b = hw.cpu.brand_str();
        if b.is_empty() { String::from("x86_64") } else { String::from(b) }
    };
    let avx = crate::arch::fpu::avx_enabled();
    let osxsave = l1.ecx & (1 << 27) != 0;
    let bit = |r: u32, n: u32| r & (1 << n) != 0;
    let mut f = String::new();
    let mut add = |name: &str, si: bool| { if si { if !f.is_empty() { f.push(' '); } f.push_str(name); } };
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
    (vendor, brand, family, model, stepping, f)
}

/// `/proc/net/tcp` con el formato de Linux (lo leen `netstat` y `ss`): una
/// fila por conexión TCP viva del núcleo. Direcciones y puertos en hex como
/// en Linux; `tx_queue` = bytes en vuelo, `rx_queue` = bytes por leer y
/// `retrnsmt` = retransmisiones por RTO. Lo que Portix no lleva (temporizador,
/// uid distinto de root, inodo) va a 0. Sólo IPv4, como el fichero de Linux.
pub(super) fn proc_net_tcp() -> String {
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
pub(super) fn proc_net_dev() -> String {
    let mut out = String::from("Inter-|   Receive                                                |  Transmit\n face |bytes    packets errs drop fifo frame compressed multicast|bytes    packets errs drop fifo colls carrier compressed\n");
    if crate::drivers::net::nic::is_active() {
        let (rxp, txp) = crate::drivers::net::nic::get_stats();
        let (rxb, txb, txe) = crate::drivers::net::nic::byte_counters();
        out.push_str(&format!(
            "  eth0: {:>8} {:>7}    0    0    0     0          0         0 {:>8} {:>7} {:>4}    0    0     0       0          0\n",
            rxb, rxp, txb, txp, txe
        ));
    }
    out
}

/// [T-008 cierre] `/proc/net/driver`: quién atiende los doorbells ahora
/// (`state ring3|pending|kernel-polling`, `pid`, `relaunch_attempts`).
/// Sin tarjeta e1000 el supervisor no lanza driver y dice `kernel-polling`.
pub(super) fn proc_net_driver() -> String {
    crate::drivers::net::proxy::status_text()
}

/// [2.2.0] /proc/exec_profile: reparto acumulado de `execve` por fases
/// (`exec_ciclos_<fase>`), más fork y la liberación del espacio al salir.
pub(super) fn exec_profile() -> String {
    use core::sync::atomic::Ordering::Relaxed;
    use crate::syscall::exec_profile as p;
    let mut s = String::new();
    s.push_str(&format!("tsc_hz {}\n", crate::time::pit::tsc_hz_cacheado()));
    s.push_str(&format!("exec_calls {}\n", p::EXECS.load(Relaxed)));
    s.push_str(&format!("exec_cycles {}\n", p::TOTAL_CYCLES.load(Relaxed)));
    s.push_str(&format!("exec_bytes_opened {}\n", p::BYTES_READ.load(Relaxed)));
    for (i, f) in p::PHASES.iter().enumerate() {
        s.push_str(&format!("exec_ciclos_{} {}\n", f, p::CYCLES[i].load(Relaxed)));
    }
    for (i, f) in p::SEG.iter().enumerate() {
        s.push_str(&format!("seg_{} {}\n", f, p::SEG_CYCLES[i].load(Relaxed)));
    }
    for (i, f) in p::BUCKETS.iter().enumerate() {
        s.push_str(&format!("tramo_{}_n {}\ntramo_{}_ciclos {}\n", f, p::BUCKET_N[i].load(Relaxed), f, p::BUCKET_CYCLES[i].load(Relaxed)));
    }
    s.push_str(&format!("failures_page {}\nfailures_page_cycles {}\n", p::PAGE_FAULTS.load(Relaxed), p::PAGE_FAULT_CYCLES.load(Relaxed)));
    s.push_str(&format!("symbols_reused {}\n", crate::system::symbols::REUSED_TOTAL.load(Relaxed)));
    s.push_str(&format!("images_hits {}\nimages_failures {}\n",
        crate::elf::images::HITS.load(Relaxed), crate::elf::images::MISSES.load(Relaxed)));
    s.push_str(&format!("fork_calls {}\n", p::FORKS.load(Relaxed)));
    s.push_str(&format!("fork_cycles {}\n", p::FORK_CYCLES.load(Relaxed)));
    s.push_str(&format!("output_liberaciones {}\n", p::EXITS.load(Relaxed)));
    s.push_str(&format!("output_cycles_release {}\n", p::EXIT_RELEASE_CYCLES.load(Relaxed)));
    s.push_str(&format!("life_sys_n {}\nlife_sys_cycles {}\nlife_bkl_cycles {}\nlife_output_n {}\nlife_output_cycles {}\n",
        p::LIFE_SYS_N.load(Relaxed), p::LIFE_SYS_CYCLES.load(Relaxed), p::LIFE_BKL_CYCLES.load(Relaxed),
        p::LIFE_EXIT_N.load(Relaxed), p::LIFE_EXIT_CYCLES.load(Relaxed)));
    // Syscalls hechas dentro de la "vida" de un programa: `life_sc <num> <n> <ciclos>`.
    for i in 0..p::SC_MAX {
        let n = p::SC_N[i].load(Relaxed);
        if n != 0 { s.push_str(&format!("life_sc {} {} {}\n", i, n, p::SC_CYCLES[i].load(Relaxed))); }
    }
    s
}

/// [2.2.0] /proc/disk_profile: contadores acumulados del ext2 y del IDE
/// (`clave valor`, ciclos TSC). Quien mide resta dos lecturas.
pub(super) fn disk_profile() -> String {
    use core::sync::atomic::Ordering::Relaxed;
    use crate::fs::ext2::profile as e;
    use crate::drivers::storage::ata::profile as a;
    let rows: [(&str, u64); 32] = [
        ("tsc_hz", crate::time::pit::tsc_hz_cacheado()),
        ("ext2_writes", e::WRITES.load(Relaxed)),
        ("ext2_cycles_write", e::WRITE_CYCLES.load(Relaxed)),
        ("ext2_cycles_alloc", e::ALLOC_CYCLES.load(Relaxed)),
        ("ext2_cycles_truncate", e::TRUNCATE_CYCLES.load(Relaxed)),
        ("ext2_flushes_batch", e::BATCH_FLUSHES.load(Relaxed)),
        ("ext2_blocks_flushes", e::BLOCKS_FLUSHED.load(Relaxed)),
        ("ext2_spans", e::SPANS.load(Relaxed)),
        ("ext2_cycles_flush_batch", e::BATCH_FLUSH_CYCLES.load(Relaxed)),
        ("ext2_cycles_spans_disk", e::DISK_SPAN_CYCLES.load(Relaxed)),
        ("ext2_superblocks", e::SUPERBLOQUES.load(Relaxed)),
        ("ext2_cycles_superblocks", e::SUPERBLOCK_CYCLES.load(Relaxed)),
        ("ext2_flushes", e::FLUSHES.load(Relaxed)),
        ("ext2_cycles_flush", e::FLUSH_CYCLES.load(Relaxed)),
        ("read_calls", e::READ_CALLS.load(Relaxed)),
        ("read_cycles", e::READ_CALL_CYCLES.load(Relaxed)),
        ("read_cycles_metadata", e::READ_METADATA_CYCLES.load(Relaxed)),
        ("read_cycles_validate", e::READ_VALIDATE_CYCLES.load(Relaxed)),
        ("ext2_reads", e::READS.load(Relaxed)),
        ("ext2_cycles_read", e::READ_CYCLES.load(Relaxed)),
        ("ext2_cycles_read_resolve", e::READ_RESOLVE_CYCLES.load(Relaxed)),
        ("ext2_cycles_read_map", e::READ_MAP_CYCLES.load(Relaxed)),
        ("ext2_cycles_read_span", e::READ_SPAN_CYCLES.load(Relaxed)),
        ("ext2_cycles_read_blocks", e::READ_BLOCKS_CYCLES.load(Relaxed)),
        ("ata_commands_write", a::WRITE_COMMANDS.load(Relaxed)),
        ("ata_sectors_written", a::SECTORS_WRITTEN.load(Relaxed)),
        ("ata_commands_read", a::READ_COMMANDS.load(Relaxed)),
        ("ata_sectors_read", a::SECTORS_READ.load(Relaxed)),
        ("ata_cycles_command", a::COMMAND_CYCLES.load(Relaxed)),
        ("ata_cycles_wait", a::WAIT_CYCLES.load(Relaxed)),
        ("ata_polls", a::POLLS.load(Relaxed)),
        ("ata_flushes_cache", a::CACHE_FLUSHES.load(Relaxed)),
    ];
    let mut s = String::new();
    for (k, v) in rows.iter() { s.push_str(&format!("{} {}\n", k, v)); }
    s.push_str(&format!("ata_cycles_flush_cache {}\n", a::CACHE_FLUSH_CYCLES.load(Relaxed)));
    s.push_str(&format!("ext2_blocks_direct {}\n", e::READ_DIRECT_BLOCKS.load(Relaxed)));
    // [2.2.0] El reloj frente al TSC: entre dos lecturas, CLOCK_MONOTONIC
    // debe avanzar lo mismo que el TSC (la línea base lo compara alrededor de
    // px-bench), y los ticks compensados y los reinyectados que se descontaron.
    let clock = crate::time::pit::monotonic_ns();
    s.push_str(&format!("clock_ns {}\ntsc_now {}\n", clock, crate::syscall::exec_profile::tsc()));
    s.push_str(&format!("irq0_lost {}\nirq0_reinjected {}\n",
        crate::time::pit::IRQ0_LOST.load(Relaxed), crate::time::pit::IRQ0_REINYECTADOS.load(Relaxed)));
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
