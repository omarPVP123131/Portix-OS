//! Contadores del núcleo y reparto de metadatos, llamadas y escritura a disco.
//!
//! Separado de `main.rs` sin cambios en el código (T-269).

use super::*;

/// `gs_invalido` de /proc/smp: veces que el núcleo se encontró con un GS que no
/// era el suyo (0 si no se puede leer).
fn gs_invalid_count() -> u64 {
    use portix_rt::syscall::{sys_open, sys_read, sys_close};
    let fd = sys_open(b"/proc/smp\0".as_ptr(), 0) as i32;
    if fd < 0 { return 0; }
    let mut buf = [0u8; 4096];
    let mut n = 0usize;
    while n < buf.len() {
        let r = sys_read(fd, buf[n..].as_mut_ptr(), buf.len() - n);
        if r <= 0 { break; }
        n += r as usize;
    }
    let _ = sys_close(fd);
    let text = core::str::from_utf8(&buf[..n]).unwrap_or("");
    text.find("gs_invalido: ").and_then(|i| {
        text[i + 13..].split(|c: char| !c.is_ascii_digit()).next()?.parse().ok()
    }).unwrap_or(0)
}

/// `syscall` (ABI Linux) con el número `nr` y sin argumentos.
#[inline(always)]
pub(super) fn linux_syscall0(nr: u64) -> u64 {
    let r: u64;
    unsafe {
        core::arch::asm!("syscall", inout("rax") nr => r, lateout("rcx") _, lateout("r11") _,
                         options(nostack));
    }
    r
}

/// Reservas del montículo del núcleo desde el arranque (`heap:` de /proc/smp).
/// Leer /proc/smp reserva también: el que mide resta dos lecturas iguales.
fn heap_allocs() -> u64 {
    let fd = portix_rt::syscall::sys_open(b"/proc/smp\0".as_ptr(), 0) as i32;
    if fd < 0 { return 0; }
    let mut buf = alloc::vec![0u8; 16384];
    let mut n = 0usize;
    loop {
        let r = portix_rt::syscall::sys_read(fd, buf[n..].as_mut_ptr(), buf.len() - n);
        if r <= 0 { break; }
        n += r as usize;
        if n == buf.len() { break; }
    }
    let _ = portix_rt::syscall::sys_close(fd);
    let text = core::str::from_utf8(&buf[..n]).unwrap_or("");
    text.find("heap: reservas ").and_then(|i| {
        text[i + 15..].split(|c: char| !c.is_ascii_digit()).next()?.parse().ok()
    }).unwrap_or(0)
}

/// `syscall` (ABI Linux) con tres argumentos.
#[inline(always)]
pub(super) fn linux_syscall3(nr: u64, a1: u64, a2: u64, a3: u64) -> i64 {
    let r: u64;
    unsafe {
        core::arch::asm!("syscall", inout("rax") nr => r, in("rdi") a1, in("rsi") a2, in("rdx") a3,
                         lateout("rcx") _, lateout("r11") _, options(nostack));
    }
    r as i64
}

/// [2.2.0] Operaciones de metadatos de la línea base (las de px-bench), en
/// ciclos TSC por operación, sobre `<dir>/meta.fijo`: stat, open+close y crear
/// y borrar un fichero vacío. Con `kvm_profile.py --carga meta_muestras` el
/// monitor toma además muestras del RIP: en qué funciones del núcleo se van.
pub(super) fn metadata_ops(n: u64, dir: &str, only: &str) -> i32 {
    let path = |name: &str| -> Vec<u8> {
        let mut v = Vec::from(dir.as_bytes());
        v.extend_from_slice(b"/");
        v.extend_from_slice(name.as_bytes());
        v.push(0);
        v
    };
    let fixed = path("meta.fijo");
    let tmp = path("meta.tmp");
    let fd = linux_syscall3(2, fixed.as_ptr() as u64, 0x241, 0o644); // O_CREAT|O_WRONLY|O_TRUNC
    if fd < 0 { println!("[META] FALLO: no se pudo crear {}/meta.fijo ({})", dir, fd); return 1; }
    linux_syscall3(3, fd as u64, 0, 0);
    let mut st = [0u8; 144];
    let measure = |f: &mut dyn FnMut() -> bool| -> Option<u64> {
        for _ in 0..200 { if !f() { return None; } }
        let mut best = u64::MAX;
        for _ in 0..5 {
            let t0 = read_tsc();
            for _ in 0..n / 5 { if !f() { return None; } }
            best = best.min(read_tsc().saturating_sub(t0) / (n / 5).max(1));
        }
        Some(best)
    };
    // `solo` (stat, open o create) mide sólo una: así las muestras del RIP son
    // de esa operación.
    let selected = |o: &str| only.is_empty() || only == o;
    // Reservas del montículo del núcleo por operación (100 de cada una).
    let allocs_per_op = |f: &mut dyn FnMut() -> bool| -> u64 {
        let r0 = heap_allocs();
        for _ in 0..100 { f(); }
        heap_allocs().saturating_sub(r0) / 100
    };
    let allocs_stat = allocs_per_op(&mut || linux_syscall3(4, fixed.as_ptr() as u64, st.as_mut_ptr() as u64, 0) == 0);
    let allocs_open = allocs_per_op(&mut || {
        let fd = linux_syscall3(2, fixed.as_ptr() as u64, 0, 0);
        fd >= 0 && linux_syscall3(3, fd as u64, 0, 0) == 0
    });
    let allocs_create = allocs_per_op(&mut || {
        let fd = linux_syscall3(2, tmp.as_ptr() as u64, 0x241, 0o644);
        fd >= 0 && linux_syscall3(3, fd as u64, 0, 0) == 0 && linux_syscall3(87, tmp.as_ptr() as u64, 0, 0) == 0
    });
    println!("[META] reservas del monticulo por op: stat={} open+close={} crear+borrar={}", allocs_stat, allocs_open, allocs_create);
    let stat = if !selected("stat") { Some(0) } else { measure(&mut || linux_syscall3(4, fixed.as_ptr() as u64, st.as_mut_ptr() as u64, 0) == 0) };
    let open = if !selected("open") { Some(0) } else { measure(&mut || {
        let fd = linux_syscall3(2, fixed.as_ptr() as u64, 0, 0);
        fd >= 0 && linux_syscall3(3, fd as u64, 0, 0) == 0
    }) };
    let create = if !selected("create") { Some(0) } else { measure(&mut || {
        let fd = linux_syscall3(2, tmp.as_ptr() as u64, 0x241, 0o644);
        fd >= 0 && linux_syscall3(3, fd as u64, 0, 0) == 0 && linux_syscall3(87, tmp.as_ptr() as u64, 0, 0) == 0
    }) };
    linux_syscall3(87, fixed.as_ptr() as u64, 0, 0);
    match (stat, open, create) {
        (Some(s), Some(a), Some(c)) => {
            println!("[META] ciclos/op (mejor de 5 x {}): stat={} open+close={} crear+borrar={}", n / 5, s, a, c);
            0
        }
        _ => { println!("[META] FALLO: una operacion devolvio error"); 1 }
    }
}

/// [2.2.0] Desglose del coste de una syscall vacía, en ciclos TSC por llamada.
/// Las sondas son números privados del núcleo (isr.asm y syscall/mod.rs):
///   marco    0x5F0B  syscall, swapgs, pila del núcleo, 20 registros y 16 XMM, sysretq
///   marco_iretq 0x5F0E lo mismo, saliendo siempre con iretq
///   rust     0x5F0C  + llamada a linux_syscall_dispatch (vuelve al entrar)
///   envoltura 0x5F0D + prólogo y epílogo (cerrojos, señales, planificador)
///   getppid  110     + el cuerpo de getppid (ABI Linux)
///   nativa   int 0x80 getpid (ABI propia)
pub(super) fn syscall_breakdown(n: u64) -> i32 {
    let measure = |nr: u64| -> u64 {
        for _ in 0..1000 { core::hint::black_box(linux_syscall0(nr)); }
        let mut best = u64::MAX;
        for _ in 0..5 {
            let t0 = read_tsc();
            for _ in 0..n / 5 { core::hint::black_box(linux_syscall0(nr)); }
            let c = read_tsc().saturating_sub(t0) / (n / 5);
            if c < best { best = c; }
        }
        best
    };
    // Una línea por sonda: si alguna se cuelga, el registro dice cuál.
    let mut measure_and_count = |name: &str, nr: u64| -> u64 {
        println!("[SYSCALL] sonda {} (nr {:#x})...", name, nr);
        let c = measure(nr);
        println!("[SYSCALL] sonda {}: {} ciclos, gs_invalido={}", name, c, gs_invalid_count());
        c
    };
    let frame = measure_and_count("marco", 0x5F0B);
    let iretq_frame = measure_and_count("marco_iretq", 0x5F0E);
    let rust = measure_and_count("rust", 0x5F0C);
    let wrapper = measure_and_count("envoltura", 0x5F0D);
    let getppid = measure_and_count("getppid", 110);
    let t0 = read_tsc();
    for _ in 0..n / 5 { core::hint::black_box(sys_getpid()); }
    let native = read_tsc().saturating_sub(t0) / (n / 5);
    if linux_syscall0(0x5F0B) != 0 || linux_syscall0(0x5F0D) != 0 {
        println!("[SYSCALL] FALLO: el nucleo no tiene las sondas de coste");
        return 1;
    }
    // [2.2.0] Una instrucción CPUID desde Ring 3 (hoja 0): con KVM es una salida
    // de la VM. glibc hace ~43 por proceso al arrancar (la vida de px-bench).
    let cpuid = {
        let mut best = u64::MAX;
        for _ in 0..5 {
            let t0 = read_tsc();
            for _ in 0..200 {
                unsafe { core::hint::black_box(core::arch::x86_64::__cpuid(0)); }
            }
            best = best.min(read_tsc().saturating_sub(t0) / 200);
        }
        best
    };
    println!("[SYSCALL] cpuid desde Ring 3: {} ciclos (mejor de 5 x 200)", cpuid);
    // [2.2.0] El mismo CPUID en el núcleo con el XCR0 actual y con el de antes
    // (x87|SSE|AVX): con KVM, un XCR0 distinto del del anfitrión obliga a KVM a
    // ejecutar XSETBV en cada salida (otra salida más con VMX anidado).
    let osxsave = unsafe { core::arch::x86_64::__cpuid(1) }.ecx & (1 << 27) != 0;
    let xcr0 = if !osxsave { 0 } else {
        let (lo, hi): (u32, u32);
        unsafe { core::arch::asm!("xgetbv", in("ecx") 0u32, out("eax") lo, out("edx") hi, options(nomem, nostack)); }
        (hi as u64) << 32 | lo as u64
    };
    let d = unsafe { core::arch::x86_64::__cpuid_count(0xD, 0) };
    let supported = (d.edx as u64) << 32 | d.eax as u64;
    // Alternadas y el mínimo de tres de cada (la primera llamada calienta).
    let (mut k_actual, mut k_inherited) = (i64::MAX, i64::MAX);
    for _ in 0..3 {
        k_actual = k_actual.min(linux_syscall3(0x5F0F, 0, 0, 0));
        k_inherited = k_inherited.min(linux_syscall3(0x5F0F, 1, 0, 0));
    }
    println!("[SYSCALL] cpuid en el nucleo: {} ciclos con xcr0={:#x} (soportado {:#x}, area {} B); {} con xcr0={:#x} (x87|SSE|AVX)",
             k_actual, xcr0, supported, d.ebx, k_inherited, xcr0 & 7);
    println!("[SYSCALL] ciclos/llamada (mejor de 5): marco={} rust={} envoltura={} getppid={} nativa={}",
             frame, rust, wrapper, getppid, native);
    println!("[SYSCALL] salida: marco con sysretq={} con iretq={}", frame, iretq_frame);
    println!("[SYSCALL] reparto: entrada+marco+salida={} llamada_rust={} prologo+epilogo={} cuerpo={}",
             frame, rust.saturating_sub(frame),
             wrapper.saturating_sub(rust), getppid.saturating_sub(wrapper));
    0
}

/// [2.2.0] Claves de /proc/disk_profile, en el orden en que se guardan.
const DISK_KEYS: [&str; 34] = [
    "tsc_hz", "ext2_escrituras", "ext2_ciclos_escritura", "ext2_ciclos_asignar", "ext2_ciclos_truncar",
    "ext2_vaciados_lote", "ext2_bloques_volcados", "ext2_tramos", "ext2_ciclos_vaciar_lote",
    "ext2_ciclos_tramos_disco", "ext2_superbloques", "ext2_ciclos_superbloques", "ext2_volcados",
    "ext2_ciclos_volcado", "ata_ordenes_escritura", "ata_sectores_escritos", "ata_ordenes_lectura",
    "ata_sectores_leidos", "ata_ciclos_orden", "ata_ciclos_espera", "ata_sondeos", "ata_vaciados_cache",
    "ata_ciclos_vaciado_cache",
    // 23..: lectura (sys_read y ext2)
    "lect_llamadas", "lect_ciclos", "lect_ciclos_metadatos", "lect_ciclos_validar",
    "ext2_lecturas", "ext2_ciclos_lectura", "ext2_ciclos_leer_resolver", "ext2_ciclos_leer_mapear",
    "ext2_ciclos_leer_tramo", "ext2_ciclos_leer_bloques",
    // 33: bloques copiados de la caché por el camino agrupado
    "ext2_bloques_directos",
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
        if fd < 0 { println!("[FICHERO] fin: FALLO, open = {}", fd); return 1; }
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
        println!("[FICHERO] vuelta {}: {} MiB, abrir+truncar={} us escribir={} us fsync={} us cerrar={} us releer={} us; escribir+fsync={} MB/s releer={} MB/s",
                 v, mib, us(t1 - t0), us(t2 - t1), us(t3 - t2b), us(t3c - t3b), us(t5 - t4),
                 (total as u64) * hz / write_fsync.max(1) / 1_000_000,
                 (total as u64) * hz / t5.wrapping_sub(t4).max(1) / 1_000_000);
        let d = |a: &[u64; 34], z: &[u64; 34], i: usize| z[i].wrapping_sub(a[i]);
        for (name, a, z) in [("write", &p0, &p1), ("fsync", &p1, &p2)] {
            println!("[FICHERO]   {}: ext2_write={} us (llamadas {}) asignar={} us truncar={} us volcado={} us | lote: veces={} bloques={} tramos={} {} us (disco {} us) | superbloques={} {} us | ata: escr={} ({} sect) lect={} ({} sect) orden={} us espera={} us sondeos={} vaciados={} {} us",
                     name, us(d(a, z, 2)), d(a, z, 1), us(d(a, z, 3)), us(d(a, z, 4)), us(d(a, z, 13)),
                     d(a, z, 5), d(a, z, 6), d(a, z, 7), us(d(a, z, 8)), us(d(a, z, 9)),
                     d(a, z, 10), us(d(a, z, 11)),
                     d(a, z, 14), d(a, z, 15), d(a, z, 16), d(a, z, 17), us(d(a, z, 18)), us(d(a, z, 19)),
                     d(a, z, 20), d(a, z, 21), us(d(a, z, 22)));
        }
        let (a, z) = (&p3, &p4);
        println!("[FICHERO]   releer: sys_read={} us (llamadas {}) metadatos={} us validar={} us | ext2_leer={} us (llamadas {}) resolver={} us mapear={} us tramo={} us bloques={} us (agrupados {}) | ata: lect={} ({} sect)",
                 us(d(a, z, 24)), d(a, z, 23), us(d(a, z, 25)), us(d(a, z, 26)),
                 us(d(a, z, 28)), d(a, z, 27), us(d(a, z, 29)), us(d(a, z, 30)), us(d(a, z, 31)), us(d(a, z, 32)), d(a, z, 33),
                 d(a, z, 16), d(a, z, 17));
    }
    let _ = sys_unlink(path.as_ptr());
    if failed { println!("[FICHERO] fin: FALLO en escritura, fsync o relectura"); return 1; }
    println!("[FICHERO] fin");
    0
}
