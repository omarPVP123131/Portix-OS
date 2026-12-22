//! Perfil de exec y estrés de fork/exec/wait.
//!
//! Separado de `main.rs` sin cambios en el código (T-269). Las medidas de fork con memoria
//! (`scale N munmap` y `scale N fork`) están en `linux-bench` desde T-283.

use super::*;

// ─────────────────────────────────────────────────────────────────────────────
//  [FRENTE C-4] Estrés real de fork/exec/wait desde Ring 3: N ciclos
//  fork() -> execve("/bin/true") -> waitpid(). Cada ciclo crea y destruye un
//  espacio de direcciones completo (COW en fork, sustitución en exec,
//  liberación en exit). Lo que se mide es lo que ocurre; los marcos los
//  verifica después /proc/frames (marcos rastreados debe volver al valor
//  inicial: ninguna fuga).
// ─────────────────────────────────────────────────────────────────────────────

/// [2.2.0] Claves de /proc/exec_profile, en el orden en que se guardan.
const EXEC_KEYS: [&str; 42] = [
    "tsc_hz", "exec_llamadas", "exec_ciclos", "exec_bytes_abiertos",
    "exec_ciclos_ruta", "exec_ciclos_abrir", "exec_ciclos_elf", "exec_ciclos_espacio",
    "exec_ciclos_segmentos", "exec_ciclos_interprete", "exec_ciclos_argumentos", "exec_ciclos_pila",
    "exec_ciclos_publicar", "exec_ciclos_simbolos", "exec_ciclos_cr3", "exec_ciclos_liberar",
    "fork_llamadas", "fork_ciclos", "salida_liberaciones", "salida_ciclos_liberar",
    // 20..: reparto interno de `segmentos`
    "seg_paginas", "seg_traducir", "seg_asignar", "seg_mapear", "seg_retener", "seg_copiar", "seg_ceros",
    // 27..: tramos alrededor de execve y fallos de página
    "tramo_hijo_n", "tramo_hijo_ciclos", "tramo_vida_n", "tramo_vida_ciclos",
    "tramo_recoger_n", "tramo_recoger_ciclos", "fallos_pagina", "fallos_pagina_ciclos",
    // 35..: reparto de la "vida" (syscalls del programa, espera del BKL, salida)
    "vida_sys_n", "vida_sys_ciclos", "vida_bkl_ciclos", "vida_salida_n", "vida_salida_ciclos",
    // 40..: caché de imágenes ELF de execve
    "imagenes_aciertos", "imagenes_fallos",
];

/// [2.2.0] Lee /proc/exec_profile entero (las líneas `vida_sc` lo alargan).
fn read_exec_profile() -> Vec<u8> {
    use portix_rt::syscall::{sys_open, sys_read, sys_close};
    let mut buf = alloc::vec![0u8; 16384];
    let fd = sys_open(b"/proc/exec_profile\0".as_ptr(), 0) as i32;
    if fd < 0 { return Vec::new(); }
    let mut n = 0usize;
    while n < buf.len() {
        let r = sys_read(fd, buf[n..].as_mut_ptr(), buf.len() - n);
        if r <= 0 { break; }
        n += r as usize;
    }
    let _ = sys_close(fd);
    buf.truncate(n);
    buf
}

/// Líneas `vida_sc <num> <n> <ciclos>` de /proc/exec_profile.
fn lifetime_syscalls(text: &[u8]) -> Vec<(u64, u64, u64)> {
    let mut v = Vec::new();
    for line in core::str::from_utf8(text).unwrap_or("").lines() {
        let mut it = line.split(' ');
        if it.next() != Some("vida_sc") { continue; }
        let num: u64 = it.next().and_then(|x| x.parse().ok()).unwrap_or(0);
        let n: u64 = it.next().and_then(|x| x.parse().ok()).unwrap_or(0);
        let c: u64 = it.next().and_then(|x| x.parse().ok()).unwrap_or(0);
        v.push((num, n, c));
    }
    v
}

/// Lee un fichero `clave valor` de /proc y devuelve los valores de `claves` (0 si falta).
fn read_keys<const N: usize>(path: &[u8], keys: &[&str; N]) -> [u64; N] {
    use portix_rt::syscall::{sys_open, sys_read, sys_close};
    let mut v = [0u64; N];
    let fd = sys_open(path.as_ptr(), 0) as i32;
    if fd < 0 { return v; }
    let mut buf = [0u8; 4096];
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
            if let Some(i) = keys.iter().position(|c| *c == k) { v[i] = x.parse().unwrap_or(0); }
        }
    }
    v
}

/// [2.2.0] Enciende o apaga /proc/sys/portix/life_profile.
fn lifetime_profile(si: bool) {
    use portix_rt::syscall::{sys_open, sys_write, sys_close};
    let fd = sys_open(b"/proc/sys/portix/life_profile\0".as_ptr(), 1) as i32; // O_WRONLY
    if fd < 0 { println!("[FORKEXEC] aviso: sin /proc/sys/portix/life_profile ({})", fd); return; }
    let _ = sys_write(fd, if si { b"1".as_ptr() } else { b"0".as_ptr() }, 1);
    let _ = sys_close(fd);
}

/// [2.2.0] `forkexec [N] [ruta [args...]]`: por defecto /bin/true; con ruta se
/// ejecuta ese binario (p. ej. `/root/px-bench --noop`, lo que mide la línea
/// base contra Alpine). Al final, el reparto medio de cada fase del núcleo.
pub(super) fn forkexec_stress(cycles: u64, argv_prog: *const *const u8, nargs: usize) -> i32 {
    let mut path_v: Vec<u8> = Vec::new();
    let mut args_v: Vec<Vec<u8>> = Vec::new();
    if nargs == 0 {
        path_v.extend_from_slice(b"/bin/true\0");
        args_v.push(b"true\0".to_vec());
    } else {
        for i in 0..nargs {
            let mut a = arg_str(argv_prog, i).as_bytes().to_vec();
            a.push(0);
            if i == 0 { path_v = a.clone(); }
            args_v.push(a);
        }
    }
    let mut argv_v: Vec<*const u8> = args_v.iter().map(|a| a.as_ptr()).collect();
    argv_v.push(core::ptr::null());
    let path = &path_v[..];
    let argv = &argv_v[..];
    let name = core::str::from_utf8(&path[..path.len() - 1]).unwrap_or("?");
    println!("[FORKEXEC] {} ciclos fork -> execve({}) -> waitpid desde Ring 3", cycles, name);
    // [2.2.0] El reparto de la vida por syscall cuesta en cada syscall: el
    // núcleo sólo lo hace mientras alguien lo lee.
    lifetime_profile(true);
    let p0 = read_keys(b"/proc/exec_profile\0", &EXEC_KEYS);
    let sc0 = lifetime_syscalls(&read_exec_profile());
    let (mut fork_failures, mut wait_failures, mut odd_exits) = (0u64, 0u64, 0u64);
    let (mut tsc_min, mut tsc_max, mut tsc_total) = (u64::MAX, 0u64, 0u64);
    let mut i = 0u64;
    while i < cycles {
        let t0 = read_tsc();
        let pid = sys_fork();
        if pid == 0 {
            // Hijo: el exec sustituye esta imagen; si falla, salir con 127.
            sys_execve(path.as_ptr(), argv.as_ptr() as *const u8, core::ptr::null());
            sys_exit(127);
        } else if pid < 0 {
            fork_failures += 1;
        } else {
            let mut status: i32 = 0;
            let w = sys_waitpid(pid as i32, &mut status as *mut i32, 0);
            if w != pid {
                wait_failures += 1;
            } else if (status >> 8) & 0xff != 0 {
                odd_exits += 1;
            }
        }
        let dt = read_tsc().saturating_sub(t0);
        tsc_min = tsc_min.min(dt); tsc_max = tsc_max.max(dt); tsc_total += dt;
        i += 1;
    }
    let media = tsc_total / cycles.max(1);
    println!("[FORKEXEC] latencia por ciclo (TSC): min={} media={} max={}", tsc_min, media, tsc_max);
    let p1 = read_keys(b"/proc/exec_profile\0", &EXEC_KEYS);
    let sc1 = lifetime_syscalls(&read_exec_profile());
    lifetime_profile(false);
    let hz = p1[0].max(1);
    let d = |i: usize| p1[i].wrapping_sub(p0[i]);
    let execs = d(1).max(1);
    let us = |c: u64| c.saturating_mul(1_000_000) / hz;
    let ns = |c: u64| c.saturating_mul(1_000_000_000) / hz;
    // Media por exec en ns: el total y cada fase del núcleo.
    let mut phases = alloc::string::String::new();
    for i in 4..16 {
        phases.push_str(&alloc::format!(" {}={}", &EXEC_KEYS[i][12..], ns(d(i) / execs)));
    }
    println!("[FORKEXEC] media por ciclo: {} us; execve={} ns (n={}, {} KiB abiertos) fork={} ns (n={}) liberar_al_salir={} ns (n={})",
             us(media), ns(d(2) / execs), d(1), d(3) / execs / 1024,
             ns(d(17) / d(16).max(1)), d(16), ns(d(19) / d(18).max(1)), d(18));
    println!("[FORKEXEC] execve por fases (ns):{}; imagen en cache: aciertos={} fallos={}", phases, d(40), d(41));
    let mut seg = alloc::string::String::new();
    for i in 21..27 {
        seg.push_str(&alloc::format!(" {}={}", &EXEC_KEYS[i][4..], ns(d(i) / execs)));
    }
    println!("[FORKEXEC] segmentos (ns): paginas={}{}", d(20) / execs, seg);
    let tr = |n: usize| ns(d(n + 1) / d(n).max(1));
    println!("[FORKEXEC] tramos (ns): fork->execve={} (n={}) vida={} (n={}) zombi->recogido={} (n={}); fallos de pagina por ciclo={} ({} ns cada uno)",
             tr(27), d(27), tr(29), d(29), tr(31), d(31),
             d(33) / cycles.max(1), ns(d(34) / d(33).max(1)));
    // Reparto de la vida por ciclo: syscalls (con su BKL), salida y el resto
    // (código de usuario, interrupciones y desalojos).
    let nv = d(29).max(1);
    let (lifetime, sys, sal) = (d(30) / nv, d(36) / nv, d(39) / nv);
    let mut list: Vec<(u64, u64, u64)> = Vec::new();
    for &(num, n1, c1) in sc1.iter() {
        let (n0, c0) = sc0.iter().find(|x| x.0 == num).map(|x| (x.1, x.2)).unwrap_or((0, 0));
        if n1 > n0 { list.push((num, n1 - n0, c1.wrapping_sub(c0))); }
    }
    list.sort_by(|a, b| b.2.cmp(&a.2));
    let mut txt = alloc::string::String::new();
    for &(num, n, c) in list.iter().take(10) {
        txt.push_str(&alloc::format!(" {}x{}={}", num, n / nv, ns(c / nv)));
    }
    println!("[FORKEXEC] vida por ciclo (ns): syscalls={} (n={}, bkl={}) salida={} (n={}) resto={}; fallos de pagina={}; por syscall (num x veces = ns):{}",
             ns(sys), d(35) / nv, ns(d(37) / nv), ns(sal), d(38), ns(lifetime.saturating_sub(sys + sal)), d(33), txt);
    if fork_failures == 0 && wait_failures == 0 && odd_exits == 0 {
        println!("[FORKEXEC-PASS] ciclos={} fallos_fork=0 fallos_wait=0 salidas_anomalas=0", cycles);
        0
    } else {
        println!("[FORKEXEC-FAIL] ciclos={} fallos_fork={} fallos_wait={} salidas_anomalas={}",
                 cycles, fork_failures, wait_failures, odd_exits);
        1
    }
}
