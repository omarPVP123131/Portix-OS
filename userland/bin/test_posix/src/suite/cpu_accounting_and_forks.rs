//! /proc/stat, getrusage, afinidad y CLOCK_MONOTONIC (TEST 4934 a 4938); varios hijos a la vez y la validación de kill (TEST 16 a 21).
//!
//! Separado de `main.rs` sin cambios en el código (T-270).

use crate::*;

pub(crate) fn run(my_pid: u64, mut cwd_buf: [u8; 128]) {
    // 4934. [2.2.0] /proc/stat, /proc/loadavg, /proc/uptime y sysinfo con contadores reales.
    // Antes se inventaban: loadavg «0.02 0.01 0.00 1/N 10» fijo, stat con user = ticks/10,
    // system = 50, ctxt = ticks*2, btime 1700000000, processes = procesos vivos y
    // procs_running 1, uptime con el tiempo ocioso igual al encendido y sysinfo con carga 1.00.
    // (A) 300 ms de calculo suben el user de /proc/stat y cada CPU suma su tiempo; (B) 20 suenos
    // de 20 ms suman al menos 30 cambios de contexto (el ping-pong de sched_yield entre dos hijos
    // solo se informa: si caen en CPU distintas no hay cambios) y `processes` cuenta los fork; (C) con dos hijos calculando, procs_running y loadavg los ven y la carga de
    // 1 min cambia en la siguiente muestra, igual que la de sysinfo; (D) btime = reloj - uptime;
    // (E) el ocioso de /proc/uptime es el de /proc/stat.
    {
        use portix_rt::syscall as sc;
        use core::sync::atomic::AtomicU64 as A64;
        fn ahora_ms() -> i64 {
            let mut t = sc::Timespec { tv_sec: 0, tv_nsec: 0 };
            let _ = sc::sys_clock_gettime(1, &mut t);
            t.tv_sec * 1000 + t.tv_nsec / 1_000_000
        }
        fn leer(ruta: &[u8], buf: &mut [u8]) -> usize {
            let fd = sc::sys_open(ruta.as_ptr(), 0) as i32;
            if fd < 0 { return 0; }
            let n = sc::sys_read(fd, buf.as_mut_ptr(), buf.len());
            let _ = sc::sys_close(fd);
            if n > 0 { n as usize } else { 0 }
        }
        // Enteros de una linea; "a/b" da dos numeros y "x.yy" da centesimas.
        fn numeros(l: &[u8]) -> Vec<i64> {
            let mut v = Vec::new();
            for tok in l.split(|c| *c == b' ' || *c == b'/') {
                if tok.is_empty() || !tok[0].is_ascii_digit() { continue; }
                let (mut ent, mut cen, mut dec, mut nd) = (0i64, 0i64, false, 0);
                for &c in tok {
                    if c == b'.' { dec = true; } else if c.is_ascii_digit() {
                        if dec { if nd < 2 { cen = cen * 10 + (c - b'0') as i64; nd += 1; } } else { ent = ent * 10 + (c - b'0') as i64; }
                    }
                }
                v.push(if dec { ent * 100 + if nd == 1 { cen * 10 } else { cen } } else { ent });
            }
            v
        }
        #[derive(Default, Clone, Copy, Debug)]
        struct St { u: i64, s: i64, i: i64, ncpu: i64, su: i64, ss: i64, si: i64, ctxt: i64, btime: i64, procesos: i64, ejecutables: i64 }
        fn stat() -> St {
            let mut buf = [0u8; 4096];
            let n = leer(b"/proc/stat\0", &mut buf);
            let mut r = St::default();
            for l in buf[..n].split(|c| *c == b'\n') {
                let v = numeros(l);
                if l.starts_with(b"cpu ") && v.len() >= 4 { r.u = v[0]; r.s = v[2]; r.i = v[3]; }
                else if l.starts_with(b"cpu") && v.len() >= 4 { r.ncpu += 1; r.su += v[0]; r.ss += v[2]; r.si += v[3]; }
                else if l.starts_with(b"ctxt ") && !v.is_empty() { r.ctxt = v[0]; }
                else if l.starts_with(b"btime ") && !v.is_empty() { r.btime = v[0]; }
                else if l.starts_with(b"processes ") && !v.is_empty() { r.procesos = v[0]; }
                else if l.starts_with(b"procs_running ") && !v.is_empty() { r.ejecutables = v[0]; }
            }
            r
        }
        // (carga de 1 min en centesimas, ejecutables, tareas, ultimo pid)
        fn carga() -> (i64, i64, i64, i64) {
            let mut buf = [0u8; 256];
            let n = leer(b"/proc/loadavg\0", &mut buf);
            let v = numeros(&buf[..n]);
            if v.len() >= 6 { (v[0], v[3], v[4], v[5]) } else { (-1, -1, -1, -1) }
        }
        fn calcular_hasta(fin: i64) { let mut h = 5u64; while ahora_ms() < fin { for i in 0..20000u64 { h = core::hint::black_box(h.rotate_left(9) ^ i); } } core::hint::black_box(h); }
        // (A)
        let s0 = stat();
        let w0 = ahora_ms();
        calcular_hasta(w0 + 300);
        let s1 = stat();
        let pared = ahora_ms() - w0;
        let user_ms = (s1.u - s0.u) * 10;
        let total_ms = ((s1.u + s1.s + s1.i) - (s0.u + s0.s + s0.i)) * 10;
        let esperado = s1.ncpu * pared;
        let ctxt_calculo = s1.ctxt - s0.ctxt;
        let ok_a = s1.ncpu >= 1 && s1.u == s1.su && s1.s == s1.ss && s1.i == s1.si
            && user_ms >= pared / 2 && (total_ms - esperado).abs() <= esperado / 5 + 40;
        // (B) ping-pong de 50 turnos por hijo en la misma CPU.
        let pag = sc::sys_mmap(0, 4096, 3, 0x21); // MAP_SHARED | MAP_ANONYMOUS
        let celda = |i: usize| -> &'static A64 { unsafe { &*((pag as usize + 8 * i) as *const A64) } };
        let (mut ctxt_pingpong, mut forks) = (-1i64, -1i64);
        if pag > 0 {
            let b0 = stat();
            let mut hijos = [0i64; 2];
            for yo in 0..2u64 {
                let h = sc::sys_fork();
                if h == 0 {
                    let limite = ahora_ms() + 8000;
                    for _ in 0..50 {
                        while celda(0).load(Ordering::SeqCst) % 2 != yo {
                            let _ = sc::sys_sched_yield();
                            if ahora_ms() > limite { sc::sys_exit(1); }
                        }
                        celda(0).fetch_add(1, Ordering::SeqCst);
                    }
                    sc::sys_exit(0);
                }
                hijos[yo as usize] = h;
            }
            let mut bien = 0;
            for h in hijos.iter() { let mut st = 0i32; if *h > 0 && sc::sys_waitpid(*h as i32, &mut st, 0) == *h && (st >> 8) & 0xff == 0 { bien += 1; } }
            let b1 = stat();
            if bien == 2 { ctxt_pingpong = b1.ctxt - b0.ctxt; forks = b1.procesos - b0.procesos; }
        }
        // Cada sueno saca al padre de la CPU y lo vuelve a poner: dos cambios (margen para alguno que no llegue a dormir).
        let d0 = stat().ctxt;
        let veinte = sc::Timespec { tv_sec: 0, tv_nsec: 20_000_000 };
        for _ in 0..20 { let _ = sc::sys_nanosleep(&veinte, core::ptr::null_mut()); }
        let ctxt_dormir = stat().ctxt - d0;
        let ok_b = ctxt_dormir >= 30 && ctxt_pingpong >= 0 && forks >= 2;
        // (C) hijos calculando hasta que el padre levanta la celda 1. [T-221] Eran dos: con la carga
        // ya cerca de 2 (de las pruebas anteriores), una muestra mueve la media de 1 min menos de una
        // centesima y en 6 s (una muestra) no se veia el cambio (fallo con 2,02 y 2,08). Con la carga
        // previa + 3 hijos, cada muestra la mueve varias centesimas (notas/t221/simular_carga.py).
        let (mut ejec_stat, mut ejec_carga, mut tareas, mut ultimo, mut c_antes, mut c_despues, mut si_carga, mut hijo_max) = (-1i64, -1i64, -1i64, -1i64, -1i64, -1i64, -1i64, 0i64);
        if pag > 0 {
            celda(1).store(0, Ordering::SeqCst);
            let (c_previa, _, _, _) = carga();
            let n_hijos = ((c_previa.max(0) / 100) + 3).min(12) as usize;
            let mut hijos = [0i64; 12];
            for k in 0..n_hijos {
                let h = sc::sys_fork();
                if h == 0 {
                    let limite = ahora_ms() + 10000;
                    let mut x = 7u64;
                    while celda(1).load(Ordering::SeqCst) == 0 && ahora_ms() < limite {
                        for i in 0..20000u64 { x = core::hint::black_box(x.rotate_left(3) ^ i); }
                    }
                    core::hint::black_box(x);
                    sc::sys_exit(0);
                }
                hijos[k] = h;
                if h > hijo_max { hijo_max = h; }
            }
            let medio = sc::Timespec { tv_sec: 0, tv_nsec: 50_000_000 };
            let _ = sc::sys_nanosleep(&medio, core::ptr::null_mut());
            ejec_stat = stat().ejecutables;
            let (c0, e0, t0, u0) = carga();
            c_antes = c0; ejec_carga = e0; tareas = t0; ultimo = u0;
            let cien = sc::Timespec { tv_sec: 0, tv_nsec: 100_000_000 };
            let fin = ahora_ms() + 6000;
            while ahora_ms() < fin {
                let _ = sc::sys_nanosleep(&cien, core::ptr::null_mut());
                let (c, _, _, _) = carga();
                if c != c_antes {
                    c_despues = c;
                    let mut info = sc::SysInfo::default();
                    if sc::sys_sysinfo(&mut info) == 0 { si_carga = ((info.loads[0] as i64) * 100 + 32768) / 65536; }
                    break;
                }
            }
            celda(1).store(1, Ordering::SeqCst);
            for h in hijos.iter() { let mut st = 0i32; if *h > 0 { let _ = sc::sys_waitpid(*h as i32, &mut st, 0); } }
        }
        let ok_c = ejec_stat >= 2 && ejec_carga >= 2 && tareas >= ejec_carga && ultimo >= hijo_max && hijo_max > 0
            && c_despues >= 0 && c_despues != c_antes && (si_carga - c_despues).abs() <= 2;
        // (D) btime coherente con los relojes.
        let mut real = sc::Timespec { tv_sec: 0, tv_nsec: 0 };
        let mut mono = sc::Timespec { tv_sec: 0, tv_nsec: 0 };
        let _ = sc::sys_clock_gettime(0, &mut real);
        let _ = sc::sys_clock_gettime(1, &mut mono);
        let s2 = stat();
        let desfase = s2.btime - (real.tv_sec - mono.tv_sec);
        let ok_d = desfase.abs() <= 2;
        // (E) ocioso de /proc/uptime frente al de /proc/stat (centesimas = ticks).
        let mut ubuf = [0u8; 128];
        let un = leer(b"/proc/uptime\0", &mut ubuf);
        let s3 = stat();
        let up = numeros(&ubuf[..un]);
        let (encendido, ocioso) = if up.len() >= 2 { (up[0], up[1]) } else { (-1, -1) };
        let ok_e = encendido > 0 && ocioso >= 0 && (ocioso - s3.i).abs() <= 5 * s3.ncpu.max(1) && ocioso <= encendido * s3.ncpu;
        if pag > 0 { let _ = sc::sys_munmap(pag as usize, 4096); }
        if ok_a && ok_b && ok_c && ok_d && ok_e {
            println!("[TEST 4934] /proc/stat, loadavg y uptime reales: {} ms de calculo suben user {} ms ({} CPU, {} ms sumados, {} cambios de contexto), 20 suenos suman {} cambios y el ping-pong {} con {} procesos nuevos, con la carga previa + 3 hijos calculando procs_running {} y loadavg {}/{} (ultimo pid {}), la carga pasa de {} a {} centesimas (sysinfo {}) y btime cuadra ({} s)",
                pared, user_ms, s1.ncpu, total_ms, ctxt_calculo, ctxt_dormir, ctxt_pingpong, forks, ejec_stat, ejec_carga, tareas, ultimo, c_antes, c_despues, si_carga, desfase);
        } else {
            println!("[TEST 4934] contabilidad del sistema fallida: A(pared={} user_ms={} total_ms={} esperado={} ctxt={} st={:?}) B(dormir={} pingpong={} forks={}) C(ejec={} carga={}/{} ultimo={} hijo={} antes={} despues={} sysinfo={}) D(desfase={}) E(up={} ocioso={} stat_ocioso={})",
                pared, user_ms, total_ms, esperado, ctxt_calculo, s1, ctxt_dormir, ctxt_pingpong, forks, ejec_stat, ejec_carga, tareas, ultimo, hijo_max, c_antes, c_despues, si_carga, desfase, encendido, ocioso, s3.i);
        }
    }
    // 4935. [2.2.0] getrusage cuenta los cambios de contexto y los fallos de pagina. Antes
    // ru_nvcsw, ru_nivcsw, ru_minflt y ru_majflt valian siempre 0, los campos 10-13 de
    // /proc/<pid>/stat tambien y /proc/<pid>/status no tenia voluntary_ctxt_switches.
    // (A) 10 suenos suman 10 cambios voluntarios; (B) tres hijos calculando en dos CPU suman
    // cambios involuntarios por fin de rodaja; (C) tocar 64 paginas anonimas da 64 fallos
    // menores; (D) leer 4 paginas de un mmap privado de /bin/sh da 4 fallos mayores; (E) wait4
    // y RUSAGE_CHILDREN traen los fallos del hijo; (F) /proc/self/stat y status los publican.
    {
        use portix_rt::syscall as sc;
        fn uso(who: i32) -> sc::RUsage {
            let mut r = sc::RUsage::default();
            if sc::sys_getrusage(who, &mut r) != 0 { r.ru_minflt = -1000; }
            r
        }
        fn leer(ruta: &[u8], buf: &mut [u8]) -> usize {
            let fd = sc::sys_open(ruta.as_ptr(), 0) as i32;
            if fd < 0 { return 0; }
            let n = sc::sys_read(fd, buf.as_mut_ptr(), buf.len());
            let _ = sc::sys_close(fd);
            if n > 0 { n as usize } else { 0 }
        }
        fn campo(texto: &[u8], clave: &[u8]) -> i64 {
            for l in texto.split(|c| *c == b'\n') {
                if l.starts_with(clave) {
                    let mut v = 0i64; let mut hay = false;
                    for &c in &l[clave.len()..] { if c.is_ascii_digit() { v = v * 10 + (c - b'0') as i64; hay = true; } else if hay { break; } }
                    return if hay { v } else { -1 };
                }
            }
            -1
        }
        // (A)
        let a0 = uso(0);
        let veinte = sc::Timespec { tv_sec: 0, tv_nsec: 20_000_000 };
        for _ in 0..10 { let _ = sc::sys_nanosleep(&veinte, core::ptr::null_mut()); }
        let a1 = uso(0);
        let t1 = uso(1); // RUSAGE_THREAD
        let voluntarios = a1.ru_nvcsw - a0.ru_nvcsw;
        let ok_a = voluntarios >= 10 && t1.ru_nvcsw >= voluntarios;
        // (B) tres hijos calculando 400 ms en dos CPU: alguna CPU tiene a dos y el fin de rodaja
        // les quita la CPU estando listos. wait4 suma sus cambios involuntarios en RUSAGE_CHILDREN.
        let b0 = uso(-1);
        let mut hijos = [0i64; 3];
        for k in 0..3 {
            let h = sc::sys_fork();
            if h == 0 {
                let mut t = sc::Timespec { tv_sec: 0, tv_nsec: 0 };
                let _ = sc::sys_clock_gettime(1, &mut t);
                let fin = t.tv_sec * 1000 + t.tv_nsec / 1_000_000 + 400;
                let mut x = 3u64;
                loop {
                    for i in 0..20000u64 { x = core::hint::black_box(x.rotate_left(5) ^ i); }
                    let _ = sc::sys_clock_gettime(1, &mut t);
                    if t.tv_sec * 1000 + t.tv_nsec / 1_000_000 >= fin { break; }
                }
                core::hint::black_box(x);
                sc::sys_exit(0);
            }
            hijos[k] = h;
        }
        let mut recogidos = 0;
        for h in hijos.iter() { let mut st = 0i32; if *h > 0 && sc::sys_waitpid(*h as i32, &mut st, 0) == *h { recogidos += 1; } }
        let b1 = uso(-1);
        let involuntarios = if recogidos == 3 { b1.ru_nivcsw - b0.ru_nivcsw } else { -1 };
        let ok_b = involuntarios >= 2;
        // (C) 64 paginas anonimas sin tocar.
        let c0 = uso(0);
        let zona = sc::sys_mmap(0, 64 * 4096, 3, 0x22); // MAP_PRIVATE | MAP_ANONYMOUS
        if zona > 0 {
            for i in 0..64usize { unsafe { core::ptr::write_volatile((zona as usize + i * 4096) as *mut u8, 1); } }
        }
        let c1 = uso(0);
        let menores = c1.ru_minflt - c0.ru_minflt;
        let mayores_c = c1.ru_majflt - c0.ru_majflt;
        if zona > 0 { let _ = sc::sys_munmap(zona as usize, 64 * 4096); }
        let ok_c = zona > 0 && menores >= 64 && menores <= 64 + 16 && mayores_c == 0;
        // (D) mmap privado de un fichero del disco: cada pagina se lee del fichero al tocarla.
        let mut mayores = -1i64;
        let fd = sc::sys_open(b"/bin/sh\0".as_ptr(), 0) as i32;
        if fd >= 0 {
            let m = sc::sys_mmap_file(0, 4 * 4096, 1, 0x02, fd); // PROT_READ, MAP_PRIVATE
            if m > 0 {
                let d0 = uso(0);
                let mut suma = 0u32;
                for i in 0..4usize { suma = suma.wrapping_add(unsafe { core::ptr::read_volatile((m as usize + i * 4096) as *const u8) } as u32); }
                core::hint::black_box(suma);
                let d1 = uso(0);
                mayores = d1.ru_majflt - d0.ru_majflt;
                let _ = sc::sys_munmap(m as usize, 4 * 4096);
            }
            let _ = sc::sys_close(fd);
        }
        let ok_d = mayores == 4;
        // (E) hijo que toca 32 paginas y duerme 3 veces.
        let e0 = uso(-1); // RUSAGE_CHILDREN
        let mut hijo_flt = -1i64; let mut hijo_vol = -1i64; let mut suben = -1i64;
        let h = sc::sys_fork();
        if h == 0 {
            let z = sc::sys_mmap(0, 32 * 4096, 3, 0x22);
            if z > 0 { for i in 0..32usize { unsafe { core::ptr::write_volatile((z as usize + i * 4096) as *mut u8, 7); } } }
            for _ in 0..3 { let _ = sc::sys_nanosleep(&veinte, core::ptr::null_mut()); }
            sc::sys_exit(if z > 0 { 0 } else { 1 });
        }
        if h > 0 {
            let mut st = 0i32;
            let mut r = sc::RUsage::default();
            let w: i64;
            unsafe {
                core::arch::asm!("syscall", inout("rax") 61i64 => w, in("rdi") h, in("rsi") &mut st as *mut i32 as u64,
                    in("rdx") 0u64, in("r10") &mut r as *mut sc::RUsage as u64, lateout("rcx") _, lateout("r11") _, options(nostack));
            }
            if w == h && (st >> 8) & 0xff == 0 {
                hijo_flt = r.ru_minflt; hijo_vol = r.ru_nvcsw;
                suben = uso(-1).ru_minflt - e0.ru_minflt;
            }
        }
        let ok_e = hijo_flt >= 32 && hijo_vol >= 3 && suben == hijo_flt;
        // (F) /proc/self/stat (campos 10 y 12) y /proc/self/status.
        let f0 = uso(0);
        let mut sbuf = [0u8; 1024];
        let sn = leer(b"/proc/self/stat\0", &mut sbuf);
        let mut campos: Vec<i64> = Vec::new();
        if let Some(cierre) = sbuf[..sn].iter().rposition(|c| *c == b')') {
            for tok in sbuf[cierre + 1..sn].split(|c| *c == b' ' || *c == b'\n') {
                if tok.is_empty() { continue; }
                let mut v = 0i64; let mut num = true;
                for &c in tok { if c.is_ascii_digit() { v = v * 10 + (c - b'0') as i64; } else { num = false; } }
                campos.push(if num { v } else { -1 });
            }
        }
        // campos[0] es el 3 (estado): el 10 es campos[7], el 11 campos[8] y el 12 campos[9].
        let (st_min, st_cmin, st_maj) = if campos.len() >= 10 { (campos[7], campos[8], campos[9]) } else { (-1, -1, -1) };
        let mut ubuf = [0u8; 1024];
        let un = leer(b"/proc/self/status\0", &mut ubuf);
        let vol = campo(&ubuf[..un], b"voluntary_ctxt_switches:");
        let invol = campo(&ubuf[..un], b"nonvoluntary_ctxt_switches:");
        let f1 = uso(0);
        let ok_f = st_min >= f0.ru_minflt && st_min <= f1.ru_minflt && st_cmin >= hijo_flt && st_maj >= mayores
            && vol >= t1.ru_nvcsw && invol >= 0;
        if ok_a && ok_b && ok_c && ok_d && ok_e && ok_f {
            println!("[TEST 4935] getrusage cuenta cambios de contexto y fallos de pagina: 10 suenos suman {} voluntarios, tres hijos calculando en dos CPU {} involuntarios, 64 paginas tocadas {} fallos menores, 4 paginas de /bin/sh {} mayores, wait4 trae {} fallos y {} voluntarios del hijo (RUSAGE_CHILDREN +{}), /proc/self/stat da minflt {} y status voluntary_ctxt_switches {}",
                voluntarios, involuntarios, menores, mayores, hijo_flt, hijo_vol, suben, st_min, vol);
        } else {
            println!("[TEST 4935] contadores de getrusage fallidos: A(vol={} hilo={}) B(invol={}) C(zona={} menores={} mayores={}) D(mayores={}) E(flt={} vol={} suben={}) F(stat={},{},{} rusage={}..{} status={},{})",
                voluntarios, t1.ru_nvcsw, involuntarios, zona > 0, menores, mayores_c, mayores, hijo_flt, hijo_vol, suben, st_min, st_cmin, st_maj, f0.ru_minflt, f1.ru_minflt, vol, invol);
        }
    }
    // 4936. [2.2.0] sched_setaffinity mueve de CPU a la tarea que esta corriendo. Antes solo
    // guardaba la mascara: el planificador la miraba al elegir el siguiente proceso, pero quien
    // ya corria seguia en su CPU aunque la mascara la excluyera. (A) un hijo se fija a la CPU 1,
    // a la 0 y otra vez a la 1, y getcpu justo despues de cada llamada (y durante 30 ms de
    // calculo) da siempre la CPU pedida; (B) el padre fija a un hijo que calcula sin parar a una
    // CPU y luego a la otra, y el hijo informa de la nueva en cuanto vuelve la llamada; (C) el
    // proceso de primer plano de la consola no puede dejar la CPU 0 (su vuelta a la consola vive
    // en la pila del BSP): una mascara sin la CPU 0 da -EINVAL y no cambia la suya.
    {
        use portix_rt::syscall as sc;
        use core::sync::atomic::AtomicI64 as AI64;
        fn ahora_ms() -> i64 {
            let mut t = sc::Timespec { tv_sec: 0, tv_nsec: 0 };
            let _ = sc::sys_clock_gettime(1, &mut t);
            t.tv_sec * 1000 + t.tv_nsec / 1_000_000
        }
        fn cpu() -> i64 { let mut c: u32 = 99; let _ = sc::sys_getcpu(&mut c, core::ptr::null_mut(), core::ptr::null_mut()); c as i64 }
        fn fijar(pid: i64, m: u64) -> i32 { sc::sys_sched_setaffinity(pid, 8, &m) }
        let cinco = sc::Timespec { tv_sec: 0, tv_nsec: 5_000_000 };
        // CPUs en linea: pedir todas y leer lo que queda.
        let mut previa: u64 = 0;
        let _ = sc::sys_sched_getaffinity(0, 8, &mut previa);
        let _ = fijar(0, u64::MAX);
        let mut en_linea: u64 = 0;
        let _ = sc::sys_sched_getaffinity(0, 8, &mut en_linea);
        let dos_cpu = en_linea & 3 == 3;
        let pag = sc::sys_mmap(0, 4096, 3, 0x21); // MAP_SHARED | MAP_ANONYMOUS
        let celda = |i: usize| -> &'static AI64 { unsafe { &*((pag as usize + 8 * i) as *const AI64) } };
        // (A) [0..3] CPU tras cada llamada, [3..6] resultado de cada llamada, [6] muestras fuera de sitio.
        let mut tras = [-1i64; 3];
        let mut rets = [-1i64; 3];
        let mut fuera_a = -1i64;
        let mut codigo_a = -1;
        if pag > 0 && dos_cpu {
            for i in 0..8 { celda(i).store(-1, Ordering::SeqCst); }
            celda(6).store(0, Ordering::SeqCst);
            let h = sc::sys_fork();
            if h == 0 {
                for (k, destino) in [1i64, 0, 1].iter().enumerate() {
                    let r = fijar(0, 1u64 << destino);
                    celda(k).store(cpu(), Ordering::SeqCst);
                    celda(3 + k).store(r as i64, Ordering::SeqCst);
                    let fin = ahora_ms() + 30;
                    let mut x = 1u64;
                    while ahora_ms() < fin {
                        for i in 0..2000u64 { x = core::hint::black_box(x.rotate_left(7) ^ i); }
                        if cpu() != *destino { celda(6).fetch_add(1, Ordering::SeqCst); }
                    }
                    core::hint::black_box(x);
                }
                sc::sys_exit(0);
            }
            if h > 0 {
                let mut st = 0i32;
                if sc::sys_waitpid(h as i32, &mut st, 0) == h { codigo_a = (st >> 8) & 0xff; }
                for k in 0..3 { tras[k] = celda(k).load(Ordering::SeqCst); rets[k] = celda(3 + k).load(Ordering::SeqCst); }
                fuera_a = celda(6).load(Ordering::SeqCst);
            }
        }
        let ok_a = codigo_a == 0 && tras == [1, 0, 1] && rets == [0, 0, 0] && fuera_a == 0;
        // (B) [0] ultima CPU del hijo, [1] vueltas, [2] parar.
        let mut ret_b = [-1i32; 2];
        let mut muestras_b = [[-1i64; 6]; 2];
        let mut codigo_b = -1;
        if pag > 0 && dos_cpu {
            celda(0).store(-1, Ordering::SeqCst); celda(1).store(0, Ordering::SeqCst); celda(2).store(0, Ordering::SeqCst);
            let h = sc::sys_fork();
            if h == 0 {
                let _ = fijar(0, 3);
                let limite = ahora_ms() + 10000;
                let mut x = 5u64;
                while celda(2).load(Ordering::SeqCst) == 0 && ahora_ms() < limite {
                    for i in 0..2000u64 { x = core::hint::black_box(x.rotate_left(3) ^ i); }
                    celda(0).store(cpu(), Ordering::SeqCst);
                    celda(1).fetch_add(1, Ordering::SeqCst);
                }
                core::hint::black_box(x);
                sc::sys_exit(0);
            }
            if h > 0 {
                let mut espera = 0;
                while celda(1).load(Ordering::SeqCst) == 0 && espera < 200 { let _ = sc::sys_nanosleep(&cinco, core::ptr::null_mut()); espera += 1; }
                for (k, destino) in [1i64, 0].iter().enumerate() {
                    ret_b[k] = fijar(h, 1u64 << destino);
                    // Tras volver la llamada el hijo ya no puede estar en la otra CPU: la
                    // siguiente vuelta que complete informa de la nueva.
                    let v0 = celda(1).load(Ordering::SeqCst);
                    let mut espera = 0;
                    while celda(1).load(Ordering::SeqCst) < v0 + 2 && espera < 100 { let _ = sc::sys_nanosleep(&cinco, core::ptr::null_mut()); espera += 1; }
                    for m in 0..6 {
                        muestras_b[k][m] = celda(0).load(Ordering::SeqCst);
                        let _ = sc::sys_nanosleep(&cinco, core::ptr::null_mut());
                    }
                }
                celda(2).store(1, Ordering::SeqCst);
                let mut st = 0i32;
                if sc::sys_waitpid(h as i32, &mut st, 0) == h { codigo_b = (st >> 8) & 0xff; }
            }
        }
        let ok_b = codigo_b == 0 && ret_b == [0, 0] && muestras_b[0].iter().all(|c| *c == 1) && muestras_b[1].iter().all(|c| *c == 0);
        // (C) primer plano: sin la CPU 0 no puede correr en ningun sitio.
        let _ = fijar(0, 1);
        let ret_c = fijar(0, 2);
        let mut tras_c: u64 = 0;
        let _ = sc::sys_sched_getaffinity(0, 8, &mut tras_c);
        let cpu_c = cpu();
        let ok_c = !dos_cpu || (ret_c == -22 && tras_c == 1 && cpu_c == 0);
        if previa != 0 { let _ = fijar(0, previa); }
        if pag > 0 { let _ = sc::sys_munmap(pag as usize, 4096); }
        if ok_a && ok_b && ok_c && dos_cpu {
            println!("[TEST 4936] sched_setaffinity mueve a la tarea que corre: el hijo pasa a las CPU {:?} justo al volver cada llamada (0 muestras fuera en 90 ms), el padre lleva a un hijo que calcula a la CPU 1 {:?} y a la 0 {:?}, y el primer plano no deja la CPU 0 ({})",
                tras, muestras_b[0], muestras_b[1], ret_c);
        } else {
            println!("[TEST 4936] migracion por afinidad fallida: en_linea={:#x} A(cod={} tras={:?} rets={:?} fuera={}) B(cod={} rets={:?} cpu1={:?} cpu0={:?}) C(ret={} mascara={:#x} cpu={})",
                en_linea, codigo_a, tras, rets, fuera_a, codigo_b, ret_b, muestras_b[0], muestras_b[1], ret_c, tras_c, cpu_c);
        }
    }
    // 4937. [2.2.0] El write despierta al read bloqueado en una tuberia vacia. Antes el lector
    // daba vueltas dentro del nucleo y solo volvia a mirar en el siguiente tick: cada ida y
    // vuelta de un byte entre dos procesos costaba 10 ms (linea base, igual con TCG que con KVM).
    // (A) padre e hijo en la CPU 0 se pasan un byte 100 veces por dos tuberias (el lector cede la
    // CPU y el escritor lo pone listo); (B) lo mismo con el hijo fijado a la CPU 1 (el despertar
    // cruza de CPU con una IPI); (C) en los dos casos el hijo, bloqueado en el read, recibe 0
    // (EOF) en cuanto el padre cierra el ultimo escritor, y nunca -EINTR. Con 100 idas y vueltas
    // el nucleo anterior tarda al menos 1000 ms; el limite es 500 ms.
    {
        use portix_rt::syscall as sc;
        fn ahora_ms() -> i64 {
            let mut t = sc::Timespec { tv_sec: 0, tv_nsec: 0 };
            let _ = sc::sys_clock_gettime(1, &mut t);
            t.tv_sec * 1000 + t.tv_nsec / 1_000_000
        }
        fn fijar(pid: i64, m: u64) -> i32 { sc::sys_sched_setaffinity(pid, 8, &m) }
        const VUELTAS: i64 = 100;
        // (milisegundos de las VUELTAS idas y vueltas, datos correctos, codigo del hijo)
        fn ping_pong(cpu_hijo: u64) -> (i64, bool, i32) {
            let mut ida = [-1i32; 2];
            let mut vuelta = [-1i32; 2];
            if sc::sys_pipe(ida.as_mut_ptr()) != 0 { return (-1, false, -1); }
            if sc::sys_pipe(vuelta.as_mut_ptr()) != 0 {
                let _ = sc::sys_close(ida[0]); let _ = sc::sys_close(ida[1]);
                return (-1, false, -1);
            }
            let h = sc::sys_fork();
            if h == 0 {
                let _ = fijar(0, 1u64 << cpu_hijo);
                let _ = sc::sys_close(ida[1]);
                let _ = sc::sys_close(vuelta[0]);
                let mut b = [0u8; 1];
                let mut n = 0i64;
                loop {
                    let r = sc::sys_read(ida[0], b.as_mut_ptr(), 1);
                    if r == 0 { break; }
                    if r != 1 { sc::sys_exit(5); }
                    b[0] = b[0].wrapping_add(1);
                    if sc::sys_write(vuelta[1], b.as_ptr(), 1) != 1 { sc::sys_exit(3); }
                    n += 1;
                }
                sc::sys_exit(if n == VUELTAS + 1 { 0 } else { 4 });
            }
            let _ = sc::sys_close(ida[0]);
            let _ = sc::sys_close(vuelta[1]);
            if h < 0 {
                let _ = sc::sys_close(ida[1]); let _ = sc::sys_close(vuelta[0]);
                return (-1, false, -1);
            }
            let mut ok = true;
            let mut t0 = 0i64;
            // La primera vuelta no se mide: el hijo aun se esta colocando en su CPU.
            for i in 0..=VUELTAS {
                if i == 1 { t0 = ahora_ms(); }
                let b = [(i % 200) as u8; 1];
                if sc::sys_write(ida[1], b.as_ptr(), 1) != 1 { ok = false; break; }
                let mut r = [0u8; 1];
                if sc::sys_read(vuelta[0], r.as_mut_ptr(), 1) != 1 || r[0] != b[0].wrapping_add(1) { ok = false; break; }
            }
            let ms = ahora_ms() - t0;
            let _ = sc::sys_close(ida[1]);
            let mut st = 0i32;
            let codigo = if sc::sys_waitpid(h as i32, &mut st, 0) == h { (st >> 8) & 0xff } else { -1 };
            let _ = sc::sys_close(vuelta[0]);
            (ms, ok, codigo)
        }
        let mut previa: u64 = 0;
        let _ = sc::sys_sched_getaffinity(0, 8, &mut previa);
        let _ = fijar(0, u64::MAX);
        let mut en_linea: u64 = 0;
        let _ = sc::sys_sched_getaffinity(0, 8, &mut en_linea);
        let dos_cpu = en_linea & 3 == 3;
        let _ = fijar(0, 1);
        let (ms_a, datos_a, cod_a) = ping_pong(0);
        let (ms_b, datos_b, cod_b) = if dos_cpu { ping_pong(1) } else { (0, true, 0) };
        if previa != 0 { let _ = fijar(0, previa); }
        let ok_a = datos_a && cod_a == 0 && ms_a >= 0 && ms_a < 500;
        let ok_b = datos_b && cod_b == 0 && ms_b >= 0 && ms_b < 500;
        if ok_a && ok_b && dos_cpu {
            println!("[TEST 4937] el write despierta al read bloqueado en la tuberia: 100 idas y vueltas de un byte en {} ms en la misma CPU y {} ms entre la CPU 0 y la 1 (antes, de 10 a 20 ms cada una), y el lector bloqueado recibe EOF al cerrarse el escritor",
                ms_a, ms_b);
        } else {
            println!("[TEST 4937] tuberia lenta o rota: en_linea={:#x} A(ms={} datos={} cod={}) B(ms={} datos={} cod={})",
                en_linea, ms_a, datos_a, cod_a, ms_b, datos_b, cod_b);
        }
    }
    // 4938. [2.2.0] CLOCK_MONOTONIC y CLOCK_REALTIME con resolucion de nanosegundos. Antes eran
    // los ticks del PIT: el tiempo se quedaba quieto 10 ms y luego saltaba, mientras el
    // clock_getres de la ABI de Linux decia 1 ns (y 0, exito, para relojes que no existen).
    // (A) entre lecturas seguidas el reloj avanza menos de 1 ms y nunca retrocede; (B) tampoco
    // retrocede al pasar de la CPU 1 a la 0; (C) dormir 15 ms con nanosleep o poll nunca dura
    // menos de 15 ms medidos con el propio reloj; (D) gettimeofday da microsegundos de verdad y
    // REALTIME avanza como MONOTONIC; (E) clock_getres por la ABI de Linux: 1 ns para
    // MONOTONIC, 10 ms para la CPU del proceso (va por ticks) y -EINVAL para un reloj que no existe.
    {
        use portix_rt::syscall as sc;
        use core::sync::atomic::AtomicI64 as AI64;
        fn mono_ns() -> i64 {
            let mut t = sc::Timespec { tv_sec: 0, tv_nsec: 0 };
            let _ = sc::sys_clock_gettime(1, &mut t);
            t.tv_sec * 1_000_000_000 + t.tv_nsec
        }
        fn real_ns() -> i64 {
            let mut t = sc::Timespec { tv_sec: 0, tv_nsec: 0 };
            let _ = sc::sys_clock_gettime(0, &mut t);
            t.tv_sec * 1_000_000_000 + t.tv_nsec
        }
        fn fijar(pid: i64, m: u64) -> i32 { sc::sys_sched_setaffinity(pid, 8, &m) }
        fn getres_linux(id: i64) -> (i64, i64) {
            let mut ts = [-1i64; 2];
            let r: i64;
            unsafe {
                core::arch::asm!("syscall", inlateout("rax") 229i64 => r, in("rdi") id,
                    in("rsi") ts.as_mut_ptr() as u64, lateout("rcx") _, lateout("r11") _, options(nostack));
            }
            (r, ts[1])
        }
        // (A) 20000 lecturas seguidas.
        let mut paso_min = i64::MAX;
        let mut distintos = 0i64;
        let mut atras_a = 0i64;
        let mut previo = mono_ns();
        for _ in 0..20000 {
            let t = mono_ns();
            if t < previo { atras_a += 1; }
            if t > previo { distintos += 1; if t - previo < paso_min { paso_min = t - previo; } }
            previo = t;
        }
        let ok_a = atras_a == 0 && distintos >= 20 && paso_min < 1_000_000;
        // (B) hijo en la CPU 1 publica su lectura; el padre, en la 0, lee despues y no puede ser menor.
        let mut previa: u64 = 0;
        let _ = sc::sys_sched_getaffinity(0, 8, &mut previa);
        let _ = fijar(0, u64::MAX);
        let mut en_linea: u64 = 0;
        let _ = sc::sys_sched_getaffinity(0, 8, &mut en_linea);
        let dos_cpu = en_linea & 3 == 3;
        let _ = fijar(0, 1);
        let pag = sc::sys_mmap(0, 4096, 3, 0x21); // MAP_SHARED | MAP_ANONYMOUS
        let celda = |i: usize| -> &'static AI64 { unsafe { &*((pag as usize + 8 * i) as *const AI64) } };
        let mut atras_b = -1i64;
        let mut rondas_b = 0i64;
        if pag > 0 && dos_cpu {
            celda(0).store(0, Ordering::SeqCst); celda(1).store(0, Ordering::SeqCst);
            let h = sc::sys_fork();
            if h == 0 {
                let _ = fijar(0, 2);
                let limite = mono_ns() + 10_000_000_000;
                // Turnos: el hijo espera 2k-2, publica y pone 2k-1; el padre espera 2k-1, compara y pone 2k.
                for k in 1..=50i64 {
                    while celda(1).load(Ordering::SeqCst) != 2 * k - 2 && mono_ns() < limite { core::hint::spin_loop(); }
                    celda(0).store(mono_ns(), Ordering::SeqCst);
                    celda(1).store(2 * k - 1, Ordering::SeqCst);
                }
                sc::sys_exit(0);
            }
            if h > 0 {
                atras_b = 0;
                let cinco = sc::Timespec { tv_sec: 0, tv_nsec: 1_000_000 };
                for k in 1..=50i64 {
                    let mut espera = 0;
                    while celda(1).load(Ordering::SeqCst) != 2 * k - 1 && espera < 2000 { let _ = sc::sys_nanosleep(&cinco, core::ptr::null_mut()); espera += 1; }
                    if celda(1).load(Ordering::SeqCst) != 2 * k - 1 { break; }
                    let suyo = celda(0).load(Ordering::SeqCst);
                    if mono_ns() < suyo { atras_b += 1; }
                    rondas_b += 1;
                    celda(1).store(2 * k, Ordering::SeqCst);
                }
                let mut st = 0i32;
                let _ = sc::sys_waitpid(h as i32, &mut st, 0);
            }
        }
        if pag > 0 { let _ = sc::sys_munmap(pag as usize, 4096); }
        if previa != 0 { let _ = fijar(0, previa); }
        let ok_b = !dos_cpu || (atras_b == 0 && rondas_b == 50);
        // (C) 5 nanosleep y 5 poll de 15 ms, medidos con el reloj.
        let quince = sc::Timespec { tv_sec: 0, tv_nsec: 15_000_000 };
        let mut corto_c = i64::MAX;
        for i in 0..10 {
            let t0 = mono_ns();
            if i % 2 == 0 { let _ = sc::sys_nanosleep(&quince, core::ptr::null_mut()); }
            else { let _ = sc::sys_poll(core::ptr::null_mut(), 0, 15); }
            let d = mono_ns() - t0;
            if d < corto_c { corto_c = d; }
        }
        let ok_c = corto_c >= 15_000_000;
        // (D) microsegundos que no son multiplos de 10 ms; REALTIME y MONOTONIC a la par en 50 ms.
        let mut no_multiplo = 0;
        for _ in 0..2000 {
            let mut tv = [0i64; 2];
            let _ = sc::sys_gettimeofday(tv.as_mut_ptr() as *mut _, core::ptr::null_mut());
            if tv[1] % 10_000 != 0 { no_multiplo += 1; }
        }
        let (r0, m0) = (real_ns(), mono_ns());
        let cincuenta = sc::Timespec { tv_sec: 0, tv_nsec: 50_000_000 };
        let _ = sc::sys_nanosleep(&cincuenta, core::ptr::null_mut());
        let (r1, m1) = (real_ns(), mono_ns());
        let deriva = ((r1 - r0) - (m1 - m0)).abs();
        let ok_d = no_multiplo > 0 && deriva < 1_000_000;
        // (E) clock_getres por la ABI de Linux.
        let e_mono = getres_linux(1);
        let e_cpu = getres_linux(2);
        let e_nada = getres_linux(999);
        let ok_e = e_mono == (0, 1) && e_cpu == (0, 10_000_000) && e_nada.0 == -22;
        if ok_a && ok_b && ok_c && ok_d && ok_e && dos_cpu {
            println!("[TEST 4938] CLOCK_MONOTONIC con resolucion de nanosegundos: paso minimo {} ns en {} avances sin retroceder (tampoco de la CPU 1 a la 0), dormir 15 ms dura al menos {} us, gettimeofday da microsegundos y clock_getres dice la verdad (1 ns, 10 ms para la CPU, -EINVAL)",
                paso_min, distintos, corto_c / 1000);
        } else {
            println!("[TEST 4938] reloj a saltos o incoherente: A(paso={} distintos={} atras={}) B(cpu2={} atras={} rondas={}) C(minimo={} ns) D(no_multiplo={} deriva={} ns) E(mono={:?} cpu={:?} nada={:?})",
                paso_min, distintos, atras_a, dos_cpu, atras_b, rondas_b, corto_c, no_multiplo, deriva, e_mono, e_cpu, e_nada);
        }
    }
    // 12. Test Multiple Concurrent Children Fork & Reaping
    println!("[TEST 16] Testing multiple child forks (concurrency)...");
    let mut child_pids = [0i64; 3];
    let expected_codes = [11i32, 22i32, 33i32];
    for i in 0..3 {
        let p = fork();
        if p == 0 {
            exit(expected_codes[i]);
        } else if p > 0 {
            child_pids[i] = p;
        }
    }
    let mut reaped_all = true;
    for i in 0..3 {
        let mut st: i32 = 0;
        let r = waitpid(child_pids[i] as i32, &mut st, 0);
        if r != child_pids[i] || portix_rt::wexitstatus(st) != expected_codes[i] {
            println!("  [FAIL] child {} reap failed: pid={} status={}", i, r, st);
            reaped_all = false;
        }
    }
    if reaped_all {
        println!("[TEST 16] Multiple child forks reaped successfully with verified status");
    }

    // 13. Dynamic Heap Stress Test (alloc::vec::Vec and sys_brk expansion)
    {
        // [CICLO 47] Prueba REAL que sustituye a la tautologica retirada en el ciclo 46.
        let brk0 = portix_rt::syscall::sys_brk(0);
        let mut v: Vec<u64> = Vec::new();
        for i in 0..200_000u64 { v.push(i * 3); }
        let suma: u64 = v.iter().sum();
        let brk1 = portix_rt::syscall::sys_brk(0);
        drop(v);
        if suma == 3 * (199_999u64 * 200_000 / 2) && brk1 > brk0 && (brk1 - brk0) >= 1_600_000 {
            println!("[TEST 17] heap dinamico real: 200000 u64 via Vec, brk crecio {} B ({:#x} -> {:#x}) verified", brk1 - brk0, brk0, brk1);
        } else {
            println!("[TEST 17] heap stress failed: suma={} brk0={:#x} brk1={:#x}", suma, brk0, brk1);
        }
    }

    // 14. File Descriptor Boundary Conditions
    let bad_close = portix_rt::syscall::sys_close(-1);
    let bad_read = portix_rt::syscall::sys_read(999, cwd_buf.as_mut_ptr(), 10);
    let mut dummy_st = [0u8; 128];
    let bad_fstat = portix_rt::syscall::sys_fstat(999, dummy_st.as_mut_ptr());
    if bad_close == -9 && bad_read == -9 && bad_fstat == -9 { // -EBADF exacto en las tres
        println!("[TEST 18] EBADF bounds check: invalid FDs correctly rejected");
    } else {
        println!("[TEST 18] EBADF bounds check failed: close={} read={} fstat={}", bad_close, bad_read, bad_fstat);
    }

    // 15. Pipe Multi-chunk Streaming (> 128 bytes)
    match pipe() {
        Ok((rfd, wfd)) => {
            let mut pattern = [0u8; 256];
            for i in 0..256 {
                pattern[i] = (i & 0xFF) as u8;
            }
            let _written = portix_rt::syscall::sys_write(wfd, pattern.as_ptr(), pattern.len());
            let mut recv = [0u8; 256];
            let mut total_read = 0usize;
            while total_read < pattern.len() {
                let n = portix_rt::syscall::sys_read(rfd, recv[total_read..].as_mut_ptr(), pattern.len() - total_read);
                if n <= 0 { break; }
                total_read += n as usize;
            }
            portix_rt::syscall::sys_close(rfd);
            portix_rt::syscall::sys_close(wfd);

            let mut match_ok = total_read == pattern.len();
            if match_ok {
                for i in 0..256 {
                    if recv[i] != pattern[i] {
                        match_ok = false;
                        break;
                    }
                }
            }
            if match_ok {
                println!("[TEST 19] Multi-chunk pipe stream passed: 256 bytes transferred and verified");
            } else {
                println!("[TEST 19] Multi-chunk pipe stream failed: total_read={}", total_read);
            }
        }
        Err(_) => println!("[TEST 19] Pipe creation failed"),
    }

    // 16. Chdir Validation (Reject non-existent dirs and regular files)
    let bad_chdir1 = chdir("/nonexistent_directory_foobar");
    let bad_chdir2 = chdir("/bin/hello");
    if bad_chdir1 < 0 && bad_chdir2 < 0 {
        println!("[TEST 20] chdir() validation passed: non-directory targets safely rejected");
    } else {
        println!("[TEST 20] chdir() validation failed: {} {}", bad_chdir1, bad_chdir2);
    }

    // 17. Kill POSIX Signal Semantics
    let kill_self = portix_rt::kill(my_pid as i32, 0);
    let kill_bad_pid = portix_rt::kill(99999, 0);
    let kill_bad_sig = portix_rt::kill(my_pid as i32, -1);
    if kill_self == 0 && kill_bad_pid == -3 && kill_bad_sig == -22 {
        println!("[TEST 21] kill() signal validation passed: ESRCH and EINVAL handled");
    } else {
        println!("[TEST 21] kill() signal validation failed: {} {} {}", kill_self, kill_bad_pid, kill_bad_sig);
    }
}
