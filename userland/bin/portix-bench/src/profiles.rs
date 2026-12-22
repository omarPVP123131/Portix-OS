//! Reparto de la escritura a disco.
//!
//! Separado de `main.rs` sin cambios en el código (T-269). Los repartos de metadatos (`meta`)
//! y de una llamada vacía (`syscall`) están en `linux-bench` desde T-283.

use super::*;

/// [2.2.0] Claves de /proc/disk_profile, en el orden en que se guardan.
const DISK_KEYS: [&str; 34] = [
    "tsc_hz", "ext2_writes", "ext2_cycles_write", "ext2_cycles_alloc", "ext2_cycles_truncate",
    "ext2_flushes_batch", "ext2_blocks_flushes", "ext2_spans", "ext2_cycles_flush_batch",
    "ext2_cycles_spans_disk", "ext2_superbloques", "ext2_cycles_superbloques", "ext2_flushes",
    "ext2_cycles_flush", "ata_commands_write", "ata_sectors_written", "ata_commands_read",
    "ata_sectors_read", "ata_cycles_command", "ata_cycles_wait", "ata_polls", "ata_flushes_cache",
    "ata_cycles_flush_cache",
    // 23..: lectura (sys_read y ext2)
    "lect_calls", "lect_cycles", "lect_cycles_metadata", "lect_cycles_validate",
    "ext2_reads", "ext2_cycles_read", "ext2_cycles_read_resolve", "ext2_cycles_read_map",
    "ext2_cycles_read_span", "ext2_cycles_read_blocks",
    // 33: bloques copiados de la caché por el camino agrupado
    "ext2_blocks_direct",
];

fn read_disk_profile() -> [u64; 34] {
    use portix_rt::syscall::{sys_open, sys_read, sys_close};
    let mut v = [0u64; 34];
    let fd = sys_open(b"/proc/disk_profile\0".as_ptr(), 0) as i32;
    if fd < 0 { return v; }
    let mut buf = [0u8; 2048];
    let mut n = 0usize;
    while n < buf.len() {
        let r = sys_read(fd, buf[n..].as_mut_ptr(), buf.len() - n);
        if r <= 0 { break; }
        n += r as usize;
    }
    let _ = sys_close(fd);
    for line in core::str::from_utf8(&buf[..n]).unwrap_or("").lines() {
        let mut it = line.split(' ');
        if let (Some(k), Some(x)) = (it.next(), it.next()) {
            if let Some(i) = DISK_KEYS.iter().position(|c| *c == k) { v[i] = x.parse().unwrap_or(0); }
        }
    }
    v
}

/// [2.2.0] Escribe `mib` MiB en bloques de 64 KiB + fsync (como px-bench en la
/// línea base) y reparte el tiempo: cada fase medida desde Ring 3 y, dentro de
/// ella, los contadores del ext2 y del IDE (/proc/disk_profile).
pub(super) fn file_write_breakdown(mib: usize, rounds: u32) -> i32 {
    use portix_rt::syscall::{sys_open, sys_read, sys_write, sys_close, sys_fsync, sys_unlink};
    const BLOCK: usize = 64 << 10;
    let path = b"/root/portix-bench.fichero\0";
    let mut b: Vec<u8> = alloc::vec![0xa5u8; BLOCK];
    let total = mib << 20;
    let mut failed = false;
    for v in 0..rounds {
        let p0 = read_disk_profile();
        let hz = p0[0].max(1);
        let us = |c: u64| c.saturating_mul(1_000_000) / hz;
        let t0 = read_tsc();
        let fd = sys_open(path.as_ptr(), 0x241) as i32; // O_WRONLY | O_CREAT | O_TRUNC
        let t1 = read_tsc();
        if fd < 0 { println!("[FILE] fin: FALLO, open = {}", fd); return 1; }
        let mut h = 0usize;
        while h < total {
            if sys_write(fd, b.as_ptr(), BLOCK) != BLOCK as i64 { failed = true; break; }
            h += BLOCK;
        }
        let t2 = read_tsc();
        let p1 = read_disk_profile();
        let t2b = read_tsc();
        if sys_fsync(fd) != 0 { failed = true; }
        let t3 = read_tsc();
        let p2 = read_disk_profile();
        let t3b = read_tsc();
        let _ = sys_close(fd);
        let t3c = read_tsc();
        let p3 = read_disk_profile();
        let t4 = read_tsc();
        let fd = sys_open(path.as_ptr(), 0) as i32;
        let mut nread = 0usize;
        if fd >= 0 {
            loop {
                let r = sys_read(fd, b.as_mut_ptr(), BLOCK);
                if r <= 0 { break; }
                nread += r as usize;
            }
            let _ = sys_close(fd);
        }
        let t5 = read_tsc();
        let p4 = read_disk_profile();
        if nread != total { failed = true; }
        let write_fsync = t2.wrapping_sub(t0) + t3.wrapping_sub(t2b);
        println!("[FILE] vuelta {}: {} MiB, abrir+truncar={} us escribir={} us fsync={} us cerrar={} us releer={} us; escribir+fsync={} MB/s releer={} MB/s",
                 v, mib, us(t1 - t0), us(t2 - t1), us(t3 - t2b), us(t3c - t3b), us(t5 - t4),
                 (total as u64) * hz / write_fsync.max(1) / 1_000_000,
                 (total as u64) * hz / t5.wrapping_sub(t4).max(1) / 1_000_000);
        let d = |a: &[u64; 34], z: &[u64; 34], i: usize| z[i].wrapping_sub(a[i]);
        for (name, a, z) in [("write", &p0, &p1), ("fsync", &p1, &p2)] {
            println!("[FILE]   {}: ext2_write={} us (llamadas {}) asignar={} us truncar={} us volcado={} us | lote: veces={} bloques={} tramos={} {} us (disco {} us) | superbloques={} {} us | ata: escr={} ({} sect) lect={} ({} sect) orden={} us espera={} us sondeos={} vaciados={} {} us",
                     name, us(d(a, z, 2)), d(a, z, 1), us(d(a, z, 3)), us(d(a, z, 4)), us(d(a, z, 13)),
                     d(a, z, 5), d(a, z, 6), d(a, z, 7), us(d(a, z, 8)), us(d(a, z, 9)),
                     d(a, z, 10), us(d(a, z, 11)),
                     d(a, z, 14), d(a, z, 15), d(a, z, 16), d(a, z, 17), us(d(a, z, 18)), us(d(a, z, 19)),
                     d(a, z, 20), d(a, z, 21), us(d(a, z, 22)));
        }
        let (a, z) = (&p3, &p4);
        println!("[FILE]   releer: sys_read={} us (llamadas {}) metadatos={} us validar={} us | ext2_read={} us (llamadas {}) resolver={} us mapear={} us tramo={} us bloques={} us (agrupados {}) | ata: lect={} ({} sect)",
                 us(d(a, z, 24)), d(a, z, 23), us(d(a, z, 25)), us(d(a, z, 26)),
                 us(d(a, z, 28)), d(a, z, 27), us(d(a, z, 29)), us(d(a, z, 30)), us(d(a, z, 31)), us(d(a, z, 32)), d(a, z, 33),
                 d(a, z, 16), d(a, z, 17));
    }
    let _ = sys_unlink(path.as_ptr());
    if failed { println!("[FILE] fin: FALLO en escritura, fsync o relectura"); return 1; }
    println!("[FILE] fin");
    0
}
