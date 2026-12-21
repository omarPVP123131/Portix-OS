//! fork, copia al escribir, perfil de exec y estrés de fork/exec/wait.
//!
//! Separado de `main.rs` sin cambios en el código (T-269).

use super::*;

// ─────────────────────────────────────────────────────────────────────────────
//  [FRENTE C-4] Estrés real de fork/exec/wait desde Ring 3: N ciclos
//  fork() -> execve("/bin/true") -> waitpid(). Cada ciclo crea y destruye un
//  espacio de direcciones completo (COW en fork, sustitución en exec,
//  liberación en exit). Lo que se mide es lo que ocurre; los marcos los
//  verifica después /proc/frames (marcos rastreados debe volver al valor
//  inicial: ninguna fuga).
// ─────────────────────────────────────────────────────────────────────────────

/// [2.2.0] Diagnóstico: ¿un fork + exit encarece el munmap del padre?
/// `fallos` (mmap, tocar, munmap) antes y después de 3 hijos que salen ya.
pub(super) fn munmap_after_fork(n: u64) -> i32 {
    let round = |label: &str, k: u64| {
        let _ = fault_phases();
        scale_op("fallos", k);
        let f = fault_phases();
        println!("[ESCALA] munmap {}: mmap {} tocar {} munmap {} ciclos/pagina", label, f[0] / k, f[1] / k, f[2] / k);
    };
    // fork + _exit + waitpid (mejor de 3): crece con lo que el padre recorre.
    let bifurcar = || {
        let mut best = u64::MAX;
        for _ in 0..3 {
            let t0 = read_tsc();
            let child = sys_fork();
            if child == 0 { sys_exit(0); }
            let mut st = 0i32;
            let _ = sys_waitpid(child as i32, &mut st, 0);
            best = best.min(read_tsc().saturating_sub(t0));
        }
        best
    };
    let k = (n / 20).max(256);
    let f0 = bifurcar();
    round("antes", k);
    round("antes otra vez", k);
    let f1 = bifurcar();
    round("tras 3 fork", k);
    round("larga", k * 10);
    let f2 = bifurcar();
    println!("[ESCALA] munmap fork+exit: {} ciclos al empezar, {} tras {} paginas, {} tras {}",
             f0, f1, 2 * k, f2, 13 * k);
    println!("[ESCALA] fin");
    0
}

/// [2.2.0] fork de un proceso con memoria anónima ya tocada (mmap privado y
/// brk): fork + _exit + waitpid, lo que cuesta escribir cada página con el
/// hijo vivo (copia diferida: el padre copia) y tras salir el hijo (el padre
/// vuelve a ser el único dueño), y si cada uno ve SOLO lo suyo.
pub(super) fn fork_cow(n: u64) -> i32 {
    use portix_rt::syscall::{sys_pipe, sys_read, sys_write, sys_close};
    let mut failures = 0u32;
    for &mib in &[1u64, 16, 64] {
        let pages = mib * 256;
        if pages * 4096 > n * 4096 * 4 && mib > 1 { continue; }
        let pm = pages * 3 / 4; // 3/4 en mmap, 1/4 en brk
        let pb = pages - pm;
        let m = linux_syscall6(9, 0, pm * 4096, 3, 0x22, u64::MAX, 0);
        if m < 0 { println!("[ESCALA-FALLO] bifurcar mmap {} MiB", mib); return 1; }
        let b0 = linux_syscall3(12, 0, 0, 0) as u64;
        let b0 = (b0 + 4095) & !4095;
        let b1 = linux_syscall3(12, b0 + pb * 4096, 0, 0) as u64;
        if b1 < b0 + pb * 4096 { println!("[ESCALA-FALLO] bifurcar brk {} MiB", mib); let _ = linux_syscall3(11, m as u64, pm * 4096, 0); return 1; }
        let page = |i: u64| -> *mut u64 {
            if i < pm { (m as u64 + i * 4096) as *mut u64 } else { (b0 + (i - pm) * 4096) as *mut u64 }
        };
        let write = |mark: u64| { for i in 0..pages { unsafe { core::ptr::write_volatile(page(i), mark ^ i); } } };
        let check = |mark: u64| -> u64 {
            let mut bad = 0;
            for i in 0..pages { if unsafe { core::ptr::read_volatile(page(i)) } != mark ^ i { bad += 1; } }
            bad
        };
        write(0xA000);
        // fork + _exit + waitpid (mejor de 3).
        let mut fork_exit = u64::MAX;
        for _ in 0..3 {
            let t0 = read_tsc();
            let child = sys_fork();
            if child == 0 { sys_exit(0); }
            let mut st = 0i32;
            let _ = sys_waitpid(child as i32, &mut st, 0);
            fork_exit = fork_exit.min(read_tsc().saturating_sub(t0));
        }
        // Con el hijo vivo: el padre escribe (copia), el hijo comprueba que ve lo
        // de antes del fork, escribe lo suyo y sale; el padre no debe verlo.
        let mut ida = [0i32; 2];
        let mut back_pipe = [0i32; 2];
        if sys_pipe(ida.as_mut_ptr()) != 0 || sys_pipe(back_pipe.as_mut_ptr()) != 0 { println!("[ESCALA-FALLO] pipe"); return 1; }
        let fast0 = smp_number("cow_sin_cerrojo_grande:", " ");
        let t0 = read_tsc();
        let child = sys_fork();
        if child == 0 {
            let mut c = 0u8;
            let _ = sys_read(ida[0], &mut c, 1);
            let bad = check(0xA000);
            write(0xC000);
            let r = if bad == 0 && check(0xC000) == 0 { 1u8 } else { 2u8 };
            let _ = sys_write(back_pipe[1], &r, 1);
            sys_exit(0);
        }
        if child < 0 { println!("[ESCALA-FALLO] fork"); return 1; }
        let t1 = read_tsc();
        write(0xB000);
        let t2 = read_tsc();
        let fast = smp_number("cow_sin_cerrojo_grande:", " ").saturating_sub(fast0);
        let mut c = 0u8;
        let _ = sys_write(ida[1], &c, 1);
        let _ = sys_read(back_pipe[0], &mut c, 1);
        let mut st = 0i32;
        let _ = sys_waitpid(child as i32, &mut st, 0);
        let bad_parent = check(0xB000);
        for fd in [ida[0], ida[1], back_pipe[0], back_pipe[1]] { let _ = sys_close(fd); }
        // Tras salir el hijo: el padre vuelve a ser el único dueño.
        let child = sys_fork();
        if child == 0 { sys_exit(0); }
        let mut st = 0i32;
        let _ = sys_waitpid(child as i32, &mut st, 0);
        let t3 = read_tsc();
        write(0xD000);
        let t4 = read_tsc();
        let bad_final = check(0xD000);
        let correct = c == 1 && bad_parent == 0 && bad_final == 0;
        if !correct { failures += 1; }
        println!("[ESCALA] bifurcar {} MiB: fork+exit {} ciclos; fork con hijo vivo {} ciclos; escribir con hijo vivo {} ciclos/pagina ({} de {} sin cerrojo grande); escribir tras salir {} ciclos/pagina; {}",
                 mib, fork_exit, t1 - t0, (t2 - t1) / pages, fast, pages, (t4 - t3) / pages,
                 if correct { "cada uno ve lo suyo" } else { "MEZCLA DE DATOS" });
        if mib == 16 {
            // [2.2.0] Los dos escriben A LA VEZ, cada uno en su CPU, con el fallo
            // COW sin cerrojo grande y con él (`bkl_free`): con el cerrojo, los
            // fallos de los dos procesos se turnan.
            use portix_rt::syscall::sys_sched_setaffinity;
            let pin = |cpu: u32| { let mask = 1u64 << cpu; let _ = sys_sched_setaffinity(0, 8, &mask); let _ = sys_sched_yield(); };
            let set_bkl_free = |si: bool| {
                use portix_rt::syscall::sys_open;
                let fd = sys_open(b"/proc/sys/portix/bkl_free\0".as_ptr(), 1) as i32;
                if fd >= 0 { let _ = sys_write(fd, if si { b"1".as_ptr() } else { b"0".as_ptr() }, 1); let _ = sys_close(fd); }
            };
            for lockless in [true, false] {
                set_bkl_free(lockless);
                pin(0);
                write(0xE000);
                let mut ready = [0i32; 2];
                let mut ya = [0i32; 2];
                if sys_pipe(ready.as_mut_ptr()) != 0 || sys_pipe(ya.as_mut_ptr()) != 0 { println!("[ESCALA-FALLO] pipe"); return 1; }
                let child = sys_fork();
                if child == 0 {
                    pin(1);
                    let mut c = 1u8;
                    let _ = sys_write(ready[1], &c, 1);
                    let _ = sys_read(ya[0], &mut c, 1);
                    let t = read_tsc();
                    write(0xF000);
                    let t_end = read_tsc();
                    let ok = check(0xF000) == 0;
                    // Inicio y fin del hijo (TSC común a las CPU) para medir
                    // cuánto se solapó con el del padre.
                    let mut b = [0u8; 16];
                    b[..8].copy_from_slice(&(if ok { t } else { u64::MAX }).to_ne_bytes());
                    b[8..].copy_from_slice(&t_end.to_ne_bytes());
                    let _ = sys_write(ready[1], b.as_ptr(), 16);
                    sys_exit(0);
                }
                if child < 0 { println!("[ESCALA-FALLO] fork"); return 1; }
                let mut c = 0u8;
                let _ = sys_read(ready[0], &mut c, 1);
                let _ = sys_write(ya[1], &c, 1);
                let t = read_tsc();
                write(0xE100);
                let t_end_parent = read_tsc();
                let dt_parent = (t_end_parent - t) / pages;
                let mut b = [0u8; 16];
                let mut nread = 0usize;
                while nread < 16 {
                    let r = sys_read(ready[0], b[nread..].as_mut_ptr(), 16 - nread);
                    if r <= 0 { break; }
                    nread += r as usize;
                }
                let mut st = 0i32;
                let _ = sys_waitpid(child as i32, &mut st, 0);
                for fd in [ready[0], ready[1], ya[0], ya[1]] { let _ = sys_close(fd); }
                let mut w = [0u8; 8];
                w.copy_from_slice(&b[..8]);
                let t_child = u64::from_ne_bytes(w);
                w.copy_from_slice(&b[8..]);
                let t_end_child = u64::from_ne_bytes(w);
                let ok = nread == 16 && t_child != u64::MAX && check(0xE100) == 0;
                if !ok { failures += 1; }
                let dt_child = if ok { t_end_child.saturating_sub(t_child) / pages } else { 0 };
                // Solape: tramo común de los dos intervalos frente al más corto.
                let common = t_end_parent.min(t_end_child).saturating_sub(t.max(t_child));
                let shortest = (t_end_parent - t).min(t_end_child.saturating_sub(t_child)).max(1);
                let solape = if ok { common * 100 / shortest } else { 0 };
                println!("[ESCALA] bifurcar a la vez {} MiB {}: padre {} hijo {} ciclos/pagina, solapados {}%; {}",
                         mib, if lockless { "sin cerrojo grande" } else { "con cerrojo grande" },
                         dt_parent, dt_child, solape,
                         if ok { "cada uno ve lo suyo" } else { "MEZCLA DE DATOS" });
            }
            set_bkl_free(true);
        }
        if mib == 1 {
            // Semántica de las páginas compartidas con COW, en el hijo: MADV_DONTNEED
            // lee ceros, mprotect(PROT_READ) y vuelta a escribir copia, y lo que
            // escribe el núcleo (read de una tubería) también copia. El padre no
            // debe ver nada de eso.
            let child = sys_fork();
            if child == 0 {
                let mut ok = 0u8;
                let _ = linux_syscall3(28, page(0) as u64, 4096, 4);
                if unsafe { core::ptr::read_volatile(page(0)) } == 0 { ok |= 1; }
                let _ = linux_syscall3(10, page(1) as u64, 4096, 1);
                let _ = linux_syscall3(10, page(1) as u64, 4096, 3);
                unsafe { core::ptr::write_volatile(page(1), 0x77); }
                if unsafe { core::ptr::read_volatile(page(1)) } == 0x77 { ok |= 2; }
                let mut t = [0i32; 2];
                if sys_pipe(t.as_mut_ptr()) == 0 {
                    let v = 0x5555u64.to_ne_bytes();
                    let _ = sys_write(t[1], v.as_ptr(), 8);
                    if sys_read(t[0], page(2) as *mut u8, 8) == 8
                        && unsafe { core::ptr::read_volatile(page(2)) } == 0x5555 { ok |= 4; }
                    let _ = sys_close(t[0]); let _ = sys_close(t[1]);
                }
                sys_exit(if ok == 7 { 0 } else { 10 + ok as i32 });
            }
            let mut st = 0i32;
            let _ = sys_waitpid(child as i32, &mut st, 0);
            let parent_ok = (0..3).all(|i| unsafe { core::ptr::read_volatile(page(i)) } == 0xD000 ^ i);
            let child_ok = (st >> 8) & 0xff == 0 && st & 0x7f == 0;
            println!("[ESCALA] bifurcar semantica: madvise, mprotect y escritura del nucleo {}",
                     if parent_ok && child_ok { "correctos" } else { "INCORRECTOS" });
            if !(parent_ok && child_ok) {
                println!("[ESCALA-FALLO] bifurcar semantica: estado hijo {:#x} padre {}", st, parent_ok);
                failures += 1;
            }
        }
        let _ = linux_syscall3(11, m as u64, pm * 4096, 0);
        let _ = linux_syscall3(12, b0, 0, 0);
    }
    if failures > 0 { println!("[ESCALA-FALLO] bifurcar: {} tamaños con datos mezclados", failures); }
    println!("[ESCALA] fin");
    if failures > 0 { 1 } else { 0 }
}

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
