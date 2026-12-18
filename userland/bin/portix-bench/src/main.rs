// userland/bin/portix-bench/src/main.rs — Mediciones TSC reales desde Ring 3 (syscall, asignador, yield, carga CPU nombrada, estres fork/exec)
#![no_std]
#![no_main]

extern crate alloc;

use alloc::vec::Vec;
use portix_rt::println;
use portix_rt::syscall::{sys_getpid, sys_sched_yield, sys_fork, sys_execve, sys_waitpid, sys_exit};

#[inline(always)]
fn read_tsc() -> u64 {
    #[cfg(target_arch = "x86_64")]
    unsafe {
        core::arch::x86_64::_rdtsc()
    }
    #[cfg(not(target_arch = "x86_64"))]
    {
        0
    }
}

// ─────────────────────────────────────────────────────────────────────────────
//  [FRENTE C] Carga de CPU en Ring 3 con funciones NOMBRADAS, para que el
//  profiler del kernel (/proc/profiler) tenga algo real que atribuir: dos
//  funciones no inlineables con un reparto de trabajo conocido (3:1).
// ─────────────────────────────────────────────────────────────────────────────
#[inline(never)]
#[no_mangle]
pub extern "C" fn quemar_fnv(iteraciones: u64, semilla: u64) -> u64 {
    let mut h = 0xcbf29ce484222325u64 ^ semilla;
    let mut i = 0u64;
    while i < iteraciones {
        h ^= i & 0xFF;
        h = h.wrapping_mul(0x100000001b3);
        i += 1;
    }
    core::hint::black_box(h)
}

#[inline(never)]
#[no_mangle]
pub extern "C" fn quemar_collatz(iteraciones: u64, semilla: u64) -> u64 {
    let mut n = (semilla | 1).max(3);
    let mut acumulado = 0u64;
    let mut i = 0u64;
    while i < iteraciones {
        n = if n & 1 == 0 { n >> 1 } else { n.wrapping_mul(3).wrapping_add(1) };
        if n <= 1 { n = semilla.wrapping_add(i) | 1; }
        // El resultado depende de la órbita entera: el compilador no puede
        // sustituir el bucle por una fórmula cerrada.
        acumulado = acumulado.wrapping_add(n);
        i += 1;
    }
    core::hint::black_box(acumulado)
}

fn monotonic_ms() -> u64 {
    let mut ts = portix_rt::syscall::Timespec { tv_sec: 0, tv_nsec: 0 };
    let _ = portix_rt::syscall::sys_clock_gettime(1, &mut ts as *mut _);
    (ts.tv_sec as u64) * 1000 + (ts.tv_nsec as u64) / 1_000_000
}

fn carga_cpu(segundos: u64) -> i32 {
    println!("[CPU-BENCH] carga de CPU en Ring 3 durante {} s: quemar_fnv (3 llamadas por ronda) + quemar_collatz (1 llamada por ronda)", segundos);
    let inicio = monotonic_ms();
    let fin = inicio + segundos * 1000;
    let mut rondas = 0u64;
    let mut acc = 0u64;
    let (mut tsc_fnv, mut tsc_collatz) = (0u64, 0u64);
    let t0 = read_tsc();
    loop {
        let a = read_tsc();
        acc ^= quemar_fnv(200_000, rondas);
        acc ^= quemar_fnv(200_000, rondas + 1);
        acc ^= quemar_fnv(200_000, rondas + 2);
        let b = read_tsc();
        acc ^= quemar_collatz(200_000, rondas);
        let c = read_tsc();
        tsc_fnv += b.saturating_sub(a);
        tsc_collatz += c.saturating_sub(b);
        rondas += 1;
        if rondas % 4 == 0 && monotonic_ms() >= fin { break; }
    }
    let ciclos = read_tsc().saturating_sub(t0);
    let total = (tsc_fnv + tsc_collatz).max(1);
    // Reparto REAL medido con el TSC: es contra esto contra lo que se debe
    // comparar el reparto de muestras que publique /proc/profiler.
    println!("[CPU-BENCH-SHARE] quemar_fnv={}% quemar_collatz={}% (medido con TSC por funcion)",
             tsc_fnv * 100 / total, tsc_collatz * 100 / total);
    println!("[CPU-BENCH-DONE] rondas={} ciclos_tsc={} resultado={:#x}", rondas, ciclos, core::hint::black_box(acc));
    0
}

// ─────────────────────────────────────────────────────────────────────────────
//  [FRENTE C-4] Estrés real de fork/exec/wait desde Ring 3: N ciclos
//  fork() -> execve("/bin/true") -> waitpid(). Cada ciclo crea y destruye un
//  espacio de direcciones completo (COW en fork, sustitución en exec,
//  liberación en exit). Lo que se mide es lo que ocurre; los marcos los
//  verifica después /proc/frames (marcos rastreados debe volver al valor
//  inicial: ninguna fuga).
// ─────────────────────────────────────────────────────────────────────────────
/// [2.2.0] `portix-bench tuberia N [cruzada]`: N idas y vueltas de 1 byte
/// entre dos procesos por dos tuberías (como `tuberia_ida_vuelta` de
/// px-banco). Para el perfil con KVM (`scripts/perfil_kvm.py`), que reparte las
/// salidas de la VM entre las N vueltas; imprime ciclos TSC, no tiempo.
/// `cruzada`: el padre fijado a la CPU 0 y el hijo a la 1, el caso en que cada
/// espera era un `hlt` despertado por IPI (lo que px-banco acababa haciendo en
/// la línea base). El hijo contesta con su número de CPU para comprobarlo.
fn pipe_round_trips(n: u64, cross: bool) -> i32 {
    use portix_rt::syscall::{sys_pipe, sys_read, sys_write, sys_close, sys_sched_setaffinity, sys_getcpu};
    let pin = |cpu: u32| {
        let mask = 1u64 << cpu;
        let _ = sys_sched_setaffinity(0, 8, &mask);
        let _ = sys_sched_yield(); // migrar ya, no en el siguiente tick
    };
    let current_cpu = || {
        let mut c = u32::MAX;
        let _ = sys_getcpu(&mut c, core::ptr::null_mut(), core::ptr::null_mut());
        c
    };
    let (mut ida, mut vuelta) = ([0i32; 2], [0i32; 2]);
    if sys_pipe(ida.as_mut_ptr()) != 0 || sys_pipe(vuelta.as_mut_ptr()) != 0 {
        println!("[TUBERIA-FALLO] pipe");
        return 1;
    }
    let hijo = sys_fork();
    if hijo == 0 {
        let _ = sys_close(ida[1]);
        let _ = sys_close(vuelta[0]);
        if cross { pin(1); }
        let mut c = 0u8;
        while sys_read(ida[0], &mut c, 1) == 1 {
            let reply = if cross { current_cpu() as u8 } else { c };
            if sys_write(vuelta[1], &reply, 1) != 1 { break; }
        }
        sys_exit(0);
    }
    if hijo < 0 { println!("[TUBERIA-FALLO] fork"); return 1; }
    let _ = sys_close(ida[0]);
    let _ = sys_close(vuelta[1]);
    if cross { pin(0); }
    let mut fallos = 0u64;
    let mut c = b'x';
    // Calentamiento: que las dos migraciones hayan ocurrido antes de medir.
    let warmup = if cross { 100 } else { 0 };
    for _ in 0..warmup {
        c = b'x';
        if sys_write(ida[1], &c, 1) != 1 || sys_read(vuelta[0], &mut c, 1) != 1 { fallos += 1; break; }
    }
    let t0 = read_tsc();
    for _ in 0..n {
        if fallos != 0 { break; }
        c = b'x';
        if sys_write(ida[1], &c, 1) != 1 || sys_read(vuelta[0], &mut c, 1) != 1 { fallos += 1; break; }
    }
    let total = read_tsc().saturating_sub(t0);
    let parent_cpu = current_cpu();
    let _ = sys_close(ida[1]);
    let mut st = 0i32;
    let _ = sys_waitpid(hijo as i32, &mut st, 0);
    let _ = sys_close(vuelta[0]);
    if fallos == 0 {
        if cross {
            println!("[TUBERIA] {} idas y vueltas (cruzada: padre en CPU {}, hijo en CPU {}): media={} ciclos",
                     n, parent_cpu, c, total / n.max(1));
        } else {
            println!("[TUBERIA] {} idas y vueltas: media={} ciclos", n, total / n.max(1));
        }
        0
    } else {
        println!("[TUBERIA-FALLO] la ida y vuelta fallo");
        1
    }
}

/// [2.2.0] Número que sigue a `clave` en /proc/smp, buscando desde donde
/// aparece `desde` (0 si no está).
/// Búfer de `smp_number`, fuera del montículo: `bifurcar` mueve el `brk` a
/// mano y el asignador de portix-rt, que guarda su propio fin de arena, al
/// crecer lo devolvía dentro de las páginas de la prueba (las pisaba).
static mut BUF_SMP: [u8; 16384] = [0; 16384];
/// [2.2.0] Búfer de `escala abrir_leer` (estático: cada proceso de `escala` es un fork).
static mut BUF_LEER: [u8; 4096] = [0; 4096];

/// [2.2.0] Hilo de `fallos_hilos`: comparte el espacio de direcciones con el
/// proceso de la CPU 0 y hace lo mismo (mmap, tocar, munmap) en la CPU 1.
#[repr(C, align(16))]
struct PilaHilo([u8; 64 * 1024]);
static mut PILA_HILO: PilaHilo = PilaHilo([0; 64 * 1024]);
static HILO_K: core::sync::atomic::AtomicU64 = core::sync::atomic::AtomicU64::new(0);
static HILO_LISTO: core::sync::atomic::AtomicU32 = core::sync::atomic::AtomicU32::new(0);
static HILO_SALIDA: core::sync::atomic::AtomicU32 = core::sync::atomic::AtomicU32::new(0);
/// CLONE_CHILD_SETTID/CLEARTID: el núcleo la pone a 0 cuando el hilo ya salió.
static HILO_TID: core::sync::atomic::AtomicU32 = core::sync::atomic::AtomicU32::new(0);

extern "C" fn cuerpo_hilo() -> ! {
    use core::sync::atomic::Ordering::SeqCst;
    let mask = 1u64 << 1;
    let _ = portix_rt::syscall::sys_sched_setaffinity(0, 8, &mask);
    let _ = sys_sched_yield();
    HILO_LISTO.store(1, SeqCst);
    while HILO_SALIDA.load(SeqCst) == 0 { core::hint::spin_loop(); }
    scale_op("fallos", HILO_K.load(SeqCst));
    linux_syscall3(60, 0, 0, 0); // exit: sólo este hilo
    loop { core::hint::spin_loop(); }
}

/// Crea el hilo con `clone` (sin libc): en el hijo, la pila nueva y
/// `cuerpo_hilo`, que nunca vuelve. Devuelve el tid o un error negativo.
fn lanzar_hilo() -> i64 {
    const FLAGS: u64 = 0x100 | 0x200 | 0x400 | 0x800 | 0x10000 | 0x40000 | 0x200000 | 0x1000000;
    let tope = unsafe { (core::ptr::addr_of_mut!(PILA_HILO) as *mut u8).add(64 * 1024) } as u64;
    let ctid = HILO_TID.as_ptr() as u64;
    let r: i64;
    unsafe {
        core::arch::asm!(
            "syscall",
            "test rax, rax",
            "jnz 2f",
            "xor ebp, ebp",
            "call {f}",
            "ud2",
            "2:",
            f = sym cuerpo_hilo,
            inout("rax") 56i64 => r, in("rdi") FLAGS, in("rsi") tope, in("rdx") 0u64,
            in("r10") ctid, in("r8") 0u64,
            lateout("rcx") _, lateout("r11") _, options(nostack));
    }
    r
}

fn smp_number(desde: &str, clave: &str) -> u64 {
    use portix_rt::syscall::{sys_open, sys_read, sys_close};
    let fd = sys_open(b"/proc/smp\0".as_ptr(), 0) as i32;
    if fd < 0 { return 0; }
    // Un solo hilo por proceso usa el búfer (los procesos de `escala` son fork).
    let buf = unsafe { &mut *core::ptr::addr_of_mut!(BUF_SMP) };
    let mut n = 0usize;
    while n < buf.len() {
        let r = sys_read(fd, buf[n..].as_mut_ptr(), buf.len() - n);
        if r <= 0 { break; }
        n += r as usize;
    }
    let _ = sys_close(fd);
    let texto = core::str::from_utf8(&buf[..n]).unwrap_or("");
    let texto = match texto.find(desde) { Some(i) => &texto[i..], None => return 0 };
    texto.find(clave).and_then(|i| {
        texto[i + clave.len()..].split(|c: char| !c.is_ascii_digit()).next()?.parse().ok()
    }).unwrap_or(0)
}

/// `syscall` (ABI Linux) con seis argumentos.
#[inline(always)]
fn linux_syscall6(nr: u64, a1: u64, a2: u64, a3: u64, a4: u64, a5: u64, a6: u64) -> i64 {
    let r: u64;
    unsafe {
        core::arch::asm!("syscall", inout("rax") nr => r, in("rdi") a1, in("rsi") a2, in("rdx") a3,
                         in("r10") a4, in("r8") a5, in("r9") a6,
                         lateout("rcx") _, lateout("r11") _, options(nostack));
    }
    r as i64
}

/// [2.2.0] Ciclos de `fallos` en este proceso: mmap, tocar las páginas, munmap.
static FASES_FALLOS: [core::sync::atomic::AtomicU64; 3] =
    [core::sync::atomic::AtomicU64::new(0), core::sync::atomic::AtomicU64::new(0), core::sync::atomic::AtomicU64::new(0)];
fn fases_fallos() -> [u64; 3] {
    let f = |i: usize| FASES_FALLOS[i].swap(0, core::sync::atomic::Ordering::Relaxed);
    [f(0), f(1), f(2)]
}

/// [2.2.0] Una ronda de la operación `op` de `escala` (n repeticiones).
fn scale_op(op: &str, n: u64) {
    match op {
        "cpu" => { core::hint::black_box(quemar_fnv(n * 64, 7)); }
        "getppid" | "getppid_con_cerrojo" => { for _ in 0..n { core::hint::black_box(linux_syscall0(110)); } }
        "stat" | "stat_con_cerrojo" => {
            let mut st = [0u8; 256];
            for _ in 0..n { core::hint::black_box(linux_syscall3(4, b"/bin/sh\0".as_ptr() as u64, st.as_mut_ptr() as u64, 0)); }
        }
        // [2.2.0] open + read de 4 KiB + close (tres syscalls por operación).
        "abrir_leer" | "abrir_leer_con_cerrojo" => {
            let buf = unsafe { &mut *core::ptr::addr_of_mut!(BUF_LEER) };
            for _ in 0..n {
                let fd = linux_syscall3(2, b"/bin/sh\0".as_ptr() as u64, 0, 0);
                if fd >= 0 {
                    core::hint::black_box(linux_syscall3(0, fd as u64, buf.as_mut_ptr() as u64, buf.len() as u64));
                    linux_syscall3(3, fd as u64, 0, 0);
                }
            }
        }
        "fallos" | "fallos_con_cerrojo" | "fallos_hilos" | "fallos_hilos_con_cerrojo" => {
            // n páginas anónimas nuevas: mmap, tocar cada una (un fallo de página) y munmap.
            const LOTE: u64 = 256;
            let mut hechas = 0;
            while hechas < n {
                let k = LOTE.min(n - hechas);
                let t0 = read_tsc();
                let p = linux_syscall6(9, 0, k * 4096, 3, 0x22, u64::MAX, 0);
                if p < 0 { return; }
                let t1 = read_tsc();
                for i in 0..k { unsafe { core::ptr::write_volatile((p as u64 + i * 4096) as *mut u8, 1); } }
                let t2 = read_tsc();
                let _ = linux_syscall3(11, p as u64, k * 4096, 0);
                let t3 = read_tsc();
                FASES_FALLOS[0].fetch_add(t1 - t0, core::sync::atomic::Ordering::Relaxed);
                FASES_FALLOS[1].fetch_add(t2 - t1, core::sync::atomic::Ordering::Relaxed);
                FASES_FALLOS[2].fetch_add(t3 - t2, core::sync::atomic::Ordering::Relaxed);
                hechas += k;
            }
        }
        _ => {}
    }
}

/// [2.2.0] Escalado con dos CPU: la misma operación en un proceso fijado a la
/// CPU 0 y luego en dos procesos a la vez (uno por CPU). `escala` = cuántas
/// veces más operaciones por segundo hacen dos que uno (2,0 ideal; 1,0 =
/// todo en serie, p. ej. por el cerrojo grande del núcleo). `esperas` = veces
/// que una CPU esperó el cerrojo grande durante la medida doble.
fn scalability(n: u64) -> i32 {
    use portix_rt::syscall::{sys_pipe, sys_read, sys_write, sys_close, sys_sched_setaffinity};
    let pin = |cpu: u32| {
        let mask = 1u64 << cpu;
        let _ = sys_sched_setaffinity(0, 8, &mask);
        let _ = sys_sched_yield();
    };
    // getppid dos veces: sin y con el cerrojo grande (/proc/sys/portix/bkl_free).
    let set_bkl_free = |si: bool| {
        use portix_rt::syscall::{sys_open, sys_write, sys_close};
        let fd = sys_open(b"/proc/sys/portix/bkl_free\0".as_ptr(), 1) as i32;
        if fd >= 0 { let _ = sys_write(fd, if si { b"1".as_ptr() } else { b"0".as_ptr() }, 1); let _ = sys_close(fd); }
    };
    // `fallos_hilos` al final: tras crear un hilo, el proceso cuenta como
    // proceso con hilos para el resto de su vida (el COW sin cerrojo grande
    // ya no le vale).
    let ops: [(&str, u64); 11] = [("cpu", n), ("getppid", n), ("getppid_con_cerrojo", n), ("stat", n / 4),
                                 ("stat_con_cerrojo", n / 4), ("abrir_leer", n / 16), ("abrir_leer_con_cerrojo", n / 16),
                                 ("fallos", n / 20), ("fallos_con_cerrojo", n / 20),
                                 ("fallos_hilos", n / 20), ("fallos_hilos_con_cerrojo", n / 20)];
    pin(0);
    for (op, k) in ops {
        set_bkl_free(!op.ends_with("_con_cerrojo"));
        let k = k.max(1);
        scale_op(op, k / 10 + 1); // calentar
        // Uno solo (mejor de 3).
        let mut uno = u64::MAX;
        let mut fases_uno = [0u64; 3];
        let rapidos0 = smp_number("fallos_sin_cerrojo_grande:", " ");
        let sd_uno0 = smp_number("tlb_shootdowns:", " ");
        let (es_uno0, to_uno0) = (smp_number("cerrojo_grande:", " esperas "), smp_number("cerrojo_grande:", " tomas "));
        for _ in 0..3 {
            let _ = fases_fallos();
            let t0 = read_tsc();
            scale_op(op, k);
            let t = read_tsc().saturating_sub(t0);
            let f = fases_fallos();
            if t < uno { uno = t; fases_uno = f; }
        }
        let rapidos_uno = smp_number("fallos_sin_cerrojo_grande:", " ").saturating_sub(rapidos0);
        let sd_uno = smp_number("tlb_shootdowns:", " ").saturating_sub(sd_uno0) / 3;
        let es_uno = smp_number("cerrojo_grande:", " esperas ").saturating_sub(es_uno0) / 3;
        let to_uno = smp_number("cerrojo_grande:", " tomas ").saturating_sub(to_uno0) / 3;
        // Dos a la vez (mejor de 3): el hijo en la CPU 1 espera la señal de salida.
        let mut dos = u64::MAX;
        let mut esperas = 0u64;
        let mut fases_dos = [0u64; 3];
        let mut stat_dos = (0u64, 0u64);
        let mut rapidos_dos = 0u64;
        let mut ocupados_dos = [0u64; 4];
        let ocupados = || [smp_number("fallos_sin_cerrojo_grande:", " vma_ocupada "), smp_number("fallos_sin_cerrojo_grande:", " pte_ocupado "),
                           smp_number("fallos_sin_cerrojo_grande:", " reintentos "), smp_number("tlb_shootdowns:", " ")];
        for _ in 0..3 {
            if op.starts_with("fallos_hilos") {
                use core::sync::atomic::Ordering::SeqCst;
                // Dos hilos del MISMO proceso, uno por CPU.
                HILO_K.store(k, SeqCst);
                HILO_LISTO.store(0, SeqCst);
                HILO_SALIDA.store(0, SeqCst);
                if lanzar_hilo() <= 0 { println!("[ESCALA-FALLO] clone"); return 1; }
                while HILO_LISTO.load(SeqCst) == 0 { let _ = sys_sched_yield(); }
                let e0 = smp_number("cerrojo_grande:", " esperas ");
                let r0 = smp_number("fallos_sin_cerrojo_grande:", " ");
                let o0 = ocupados();
                let _ = fases_fallos();
                let t0 = read_tsc();
                HILO_SALIDA.store(1, SeqCst);
                scale_op(op, k);
                // CLONE_CHILD_CLEARTID: 0 cuando el hilo ya no usa su pila.
                while HILO_TID.load(SeqCst) != 0 { core::hint::spin_loop(); }
                let t = read_tsc().saturating_sub(t0);
                let f = fases_fallos();
                let e1 = smp_number("cerrojo_grande:", " esperas ");
                let r1 = smp_number("fallos_sin_cerrojo_grande:", " ");
                let o1 = ocupados();
                if t < dos {
                    dos = t; esperas = e1.saturating_sub(e0); fases_dos = f; rapidos_dos = r1.saturating_sub(r0);
                    for i in 0..4 { ocupados_dos[i] = o1[i].saturating_sub(o0[i]); }
                }
                continue;
            }
            let (mut sal, mut listo) = ([0i32; 2], [0i32; 2]);
            if sys_pipe(sal.as_mut_ptr()) != 0 || sys_pipe(listo.as_mut_ptr()) != 0 { println!("[ESCALA-FALLO] pipe"); return 1; }
            let hijo = sys_fork();
            if hijo == 0 {
                pin(1);
                let mut c = 0u8;
                let _ = sys_write(listo[1], &c, 1);
                let _ = sys_read(sal[0], &mut c, 1);
                scale_op(op, k);
                sys_exit(0);
            }
            if hijo < 0 { println!("[ESCALA-FALLO] fork"); return 1; }
            let mut c = 0u8;
            let _ = sys_read(listo[0], &mut c, 1);
            let e0 = smp_number("cerrojo_grande:", " esperas ");
            let (sr0, sa0) = (smp_number("intentos_sin_cerrojo_grande:", " "), smp_number("intentos_sin_cerrojo_grande:", " abortados "));
            let _ = fases_fallos();
            let t0 = read_tsc();
            let _ = sys_write(sal[1], &c, 1);
            scale_op(op, k);
            let mut st = 0i32;
            let _ = sys_waitpid(hijo as i32, &mut st, 0);
            let t = read_tsc().saturating_sub(t0);
            let f = fases_fallos();
            let e1 = smp_number("cerrojo_grande:", " esperas ");
            let (sr1, sa1) = (smp_number("intentos_sin_cerrojo_grande:", " "), smp_number("intentos_sin_cerrojo_grande:", " abortados "));
            for fd in [sal[0], sal[1], listo[0], listo[1]] { let _ = sys_close(fd); }
            if t < dos { dos = t; esperas = e1.saturating_sub(e0); fases_dos = f; stat_dos = (sr1.saturating_sub(sr0), sa1.saturating_sub(sa0)); }
        }
        // Uno solo otra vez, después de los fork de la medida doble.
        let sd0 = smp_number("tlb_shootdowns:", " ");
        let tablas = |c: &str| smp_number("tablas:", c);
        if op.starts_with("fallos") {
            println!("[ESCALA] {} tablas: marcos {} memfd {} shared_mmaps {} vmas {}", op,
                     tablas(" marcos_rastreados "), tablas(" paginas_memfd "), tablas(" shared_mmaps "), tablas(" vmas "));
        }
        let (es0, to0) = (smp_number("cerrojo_grande:", " esperas "), smp_number("cerrojo_grande:", " tomas "));
        let fases_despues = if op.starts_with("fallos") {
            let _ = fases_fallos();
            scale_op(op, k);
            fases_fallos()
        } else { [0; 3] };
        let sd_despues = smp_number("tlb_shootdowns:", " ").saturating_sub(sd0);
        let es_despues = smp_number("cerrojo_grande:", " esperas ").saturating_sub(es0);
        let to_despues = smp_number("cerrojo_grande:", " tomas ").saturating_sub(to0);
        let escala_x100 = 2 * uno * 100 / dos.max(1);
        println!("[ESCALA] {}: uno={} ciclos/op dos={} ciclos/op escala={}.{:02} esperas_cerrojo={}",
                 op, uno / k, dos / k, escala_x100 / 100, escala_x100 % 100, esperas);
        if op.starts_with("stat") || op.starts_with("abrir_leer") {
            // Llamadas de la medida doble (2·k operaciones; abrir_leer son 3
            // llamadas cada una) resueltas sin el cerrojo grande y las que lo
            // intentaron y acabaron con él.
            let llamadas = if op.starts_with("abrir_leer") { 6 * k } else { 2 * k };
            println!("[ESCALA] {} dos: sin_cerrojo {} abortados {} de {}", op, stat_dos.0, stat_dos.1, llamadas);
        }
        if op.starts_with("fallos") {
            // Ciclos por página de cada fase (en el proceso de la CPU 0) y fallos
            // resueltos sin el cerrojo grande en las 3 rondas de «uno» (3·k páginas).
            println!("[ESCALA] {} por fase: mmap {}/{} tocar {}/{} munmap {}/{} (uno/dos); sin_cerrojo {} de {}",
                     op, fases_uno[0] / k, fases_dos[0] / k, fases_uno[1] / k, fases_dos[1] / k,
                     fases_uno[2] / k, fases_dos[2] / k, rapidos_uno, 3 * k);
            if op.starts_with("fallos_hilos") {
                println!("[ESCALA] {} dos: sin_cerrojo {} de {} vma_ocupada {} pte_ocupado {} reintentos {} shootdowns {}",
                         op, rapidos_dos, 2 * k, ocupados_dos[0], ocupados_dos[1], ocupados_dos[2], ocupados_dos[3]);
            }
            println!("[ESCALA] {} uno tras los fork: mmap {} tocar {} munmap {} shootdowns {} (antes {}) esperas {} ({}) tomas {} ({})",
                     op, fases_despues[0] / k, fases_despues[1] / k, fases_despues[2] / k, sd_despues, sd_uno,
                     es_despues, es_uno, to_despues, to_uno);
        }
    }
    set_bkl_free(true);
    println!("[ESCALA] fin");
    0
}

/// [2.2.0] Diagnóstico: ¿un fork + exit encarece el munmap del padre?
/// `fallos` (mmap, tocar, munmap) antes y después de 3 hijos que salen ya.
fn munmap_after_fork(n: u64) -> i32 {
    let ronda = |etiqueta: &str, k: u64| {
        let _ = fases_fallos();
        scale_op("fallos", k);
        let f = fases_fallos();
        println!("[ESCALA] munmap {}: mmap {} tocar {} munmap {} ciclos/pagina", etiqueta, f[0] / k, f[1] / k, f[2] / k);
    };
    // fork + _exit + waitpid (mejor de 3): crece con lo que el padre recorre.
    let bifurcar = || {
        let mut mejor = u64::MAX;
        for _ in 0..3 {
            let t0 = read_tsc();
            let hijo = sys_fork();
            if hijo == 0 { sys_exit(0); }
            let mut st = 0i32;
            let _ = sys_waitpid(hijo as i32, &mut st, 0);
            mejor = mejor.min(read_tsc().saturating_sub(t0));
        }
        mejor
    };
    let k = (n / 20).max(256);
    let f0 = bifurcar();
    ronda("antes", k);
    ronda("antes otra vez", k);
    let f1 = bifurcar();
    ronda("tras 3 fork", k);
    ronda("larga", k * 10);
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
fn fork_cow(n: u64) -> i32 {
    use portix_rt::syscall::{sys_pipe, sys_read, sys_write, sys_close};
    let mut fallos = 0u32;
    for &mib in &[1u64, 16, 64] {
        let paginas = mib * 256;
        if paginas * 4096 > n * 4096 * 4 && mib > 1 { continue; }
        let pm = paginas * 3 / 4; // 3/4 en mmap, 1/4 en brk
        let pb = paginas - pm;
        let m = linux_syscall6(9, 0, pm * 4096, 3, 0x22, u64::MAX, 0);
        if m < 0 { println!("[ESCALA-FALLO] bifurcar mmap {} MiB", mib); return 1; }
        let b0 = linux_syscall3(12, 0, 0, 0) as u64;
        let b0 = (b0 + 4095) & !4095;
        let b1 = linux_syscall3(12, b0 + pb * 4096, 0, 0) as u64;
        if b1 < b0 + pb * 4096 { println!("[ESCALA-FALLO] bifurcar brk {} MiB", mib); let _ = linux_syscall3(11, m as u64, pm * 4096, 0); return 1; }
        let pagina = |i: u64| -> *mut u64 {
            if i < pm { (m as u64 + i * 4096) as *mut u64 } else { (b0 + (i - pm) * 4096) as *mut u64 }
        };
        let escribir = |marca: u64| { for i in 0..paginas { unsafe { core::ptr::write_volatile(pagina(i), marca ^ i); } } };
        let comprobar = |marca: u64| -> u64 {
            let mut malas = 0;
            for i in 0..paginas { if unsafe { core::ptr::read_volatile(pagina(i)) } != marca ^ i { malas += 1; } }
            malas
        };
        escribir(0xA000);
        // fork + _exit + waitpid (mejor de 3).
        let mut fork_exit = u64::MAX;
        for _ in 0..3 {
            let t0 = read_tsc();
            let hijo = sys_fork();
            if hijo == 0 { sys_exit(0); }
            let mut st = 0i32;
            let _ = sys_waitpid(hijo as i32, &mut st, 0);
            fork_exit = fork_exit.min(read_tsc().saturating_sub(t0));
        }
        // Con el hijo vivo: el padre escribe (copia), el hijo comprueba que ve lo
        // de antes del fork, escribe lo suyo y sale; el padre no debe verlo.
        let mut ida = [0i32; 2];
        let mut vuelta = [0i32; 2];
        if sys_pipe(ida.as_mut_ptr()) != 0 || sys_pipe(vuelta.as_mut_ptr()) != 0 { println!("[ESCALA-FALLO] pipe"); return 1; }
        let rapidos0 = smp_number("cow_sin_cerrojo_grande:", " ");
        let t0 = read_tsc();
        let hijo = sys_fork();
        if hijo == 0 {
            let mut c = 0u8;
            let _ = sys_read(ida[0], &mut c, 1);
            let malas = comprobar(0xA000);
            escribir(0xC000);
            let r = if malas == 0 && comprobar(0xC000) == 0 { 1u8 } else { 2u8 };
            let _ = sys_write(vuelta[1], &r, 1);
            sys_exit(0);
        }
        if hijo < 0 { println!("[ESCALA-FALLO] fork"); return 1; }
        let t1 = read_tsc();
        escribir(0xB000);
        let t2 = read_tsc();
        let rapidos = smp_number("cow_sin_cerrojo_grande:", " ").saturating_sub(rapidos0);
        let mut c = 0u8;
        let _ = sys_write(ida[1], &c, 1);
        let _ = sys_read(vuelta[0], &mut c, 1);
        let mut st = 0i32;
        let _ = sys_waitpid(hijo as i32, &mut st, 0);
        let malas_padre = comprobar(0xB000);
        for fd in [ida[0], ida[1], vuelta[0], vuelta[1]] { let _ = sys_close(fd); }
        // Tras salir el hijo: el padre vuelve a ser el único dueño.
        let hijo = sys_fork();
        if hijo == 0 { sys_exit(0); }
        let mut st = 0i32;
        let _ = sys_waitpid(hijo as i32, &mut st, 0);
        let t3 = read_tsc();
        escribir(0xD000);
        let t4 = read_tsc();
        let malas_final = comprobar(0xD000);
        let correcto = c == 1 && malas_padre == 0 && malas_final == 0;
        if !correcto { fallos += 1; }
        println!("[ESCALA] bifurcar {} MiB: fork+exit {} ciclos; fork con hijo vivo {} ciclos; escribir con hijo vivo {} ciclos/pagina ({} de {} sin cerrojo grande); escribir tras salir {} ciclos/pagina; {}",
                 mib, fork_exit, t1 - t0, (t2 - t1) / paginas, rapidos, paginas, (t4 - t3) / paginas,
                 if correcto { "cada uno ve lo suyo" } else { "MEZCLA DE DATOS" });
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
            for sin_cerrojo in [true, false] {
                set_bkl_free(sin_cerrojo);
                pin(0);
                escribir(0xE000);
                let mut listo = [0i32; 2];
                let mut ya = [0i32; 2];
                if sys_pipe(listo.as_mut_ptr()) != 0 || sys_pipe(ya.as_mut_ptr()) != 0 { println!("[ESCALA-FALLO] pipe"); return 1; }
                let hijo = sys_fork();
                if hijo == 0 {
                    pin(1);
                    let mut c = 1u8;
                    let _ = sys_write(listo[1], &c, 1);
                    let _ = sys_read(ya[0], &mut c, 1);
                    let t = read_tsc();
                    escribir(0xF000);
                    let t_fin = read_tsc();
                    let ok = comprobar(0xF000) == 0;
                    // Inicio y fin del hijo (TSC común a las CPU) para medir
                    // cuánto se solapó con el del padre.
                    let mut b = [0u8; 16];
                    b[..8].copy_from_slice(&(if ok { t } else { u64::MAX }).to_ne_bytes());
                    b[8..].copy_from_slice(&t_fin.to_ne_bytes());
                    let _ = sys_write(listo[1], b.as_ptr(), 16);
                    sys_exit(0);
                }
                if hijo < 0 { println!("[ESCALA-FALLO] fork"); return 1; }
                let mut c = 0u8;
                let _ = sys_read(listo[0], &mut c, 1);
                let _ = sys_write(ya[1], &c, 1);
                let t = read_tsc();
                escribir(0xE100);
                let t_fin_padre = read_tsc();
                let dt_padre = (t_fin_padre - t) / paginas;
                let mut b = [0u8; 16];
                let mut leidos = 0usize;
                while leidos < 16 {
                    let r = sys_read(listo[0], b[leidos..].as_mut_ptr(), 16 - leidos);
                    if r <= 0 { break; }
                    leidos += r as usize;
                }
                let mut st = 0i32;
                let _ = sys_waitpid(hijo as i32, &mut st, 0);
                for fd in [listo[0], listo[1], ya[0], ya[1]] { let _ = sys_close(fd); }
                let mut w = [0u8; 8];
                w.copy_from_slice(&b[..8]);
                let t_hijo = u64::from_ne_bytes(w);
                w.copy_from_slice(&b[8..]);
                let t_fin_hijo = u64::from_ne_bytes(w);
                let ok = leidos == 16 && t_hijo != u64::MAX && comprobar(0xE100) == 0;
                if !ok { fallos += 1; }
                let dt_hijo = if ok { t_fin_hijo.saturating_sub(t_hijo) / paginas } else { 0 };
                // Solape: tramo común de los dos intervalos frente al más corto.
                let comun = t_fin_padre.min(t_fin_hijo).saturating_sub(t.max(t_hijo));
                let corto = (t_fin_padre - t).min(t_fin_hijo.saturating_sub(t_hijo)).max(1);
                let solape = if ok { comun * 100 / corto } else { 0 };
                println!("[ESCALA] bifurcar a la vez {} MiB {}: padre {} hijo {} ciclos/pagina, solapados {}%; {}",
                         mib, if sin_cerrojo { "sin cerrojo grande" } else { "con cerrojo grande" },
                         dt_padre, dt_hijo, solape,
                         if ok { "cada uno ve lo suyo" } else { "MEZCLA DE DATOS" });
            }
            set_bkl_free(true);
        }
        if mib == 1 {
            // Semántica de las páginas compartidas con COW, en el hijo: MADV_DONTNEED
            // lee ceros, mprotect(PROT_READ) y vuelta a escribir copia, y lo que
            // escribe el núcleo (read de una tubería) también copia. El padre no
            // debe ver nada de eso.
            let hijo = sys_fork();
            if hijo == 0 {
                let mut ok = 0u8;
                let _ = linux_syscall3(28, pagina(0) as u64, 4096, 4);
                if unsafe { core::ptr::read_volatile(pagina(0)) } == 0 { ok |= 1; }
                let _ = linux_syscall3(10, pagina(1) as u64, 4096, 1);
                let _ = linux_syscall3(10, pagina(1) as u64, 4096, 3);
                unsafe { core::ptr::write_volatile(pagina(1), 0x77); }
                if unsafe { core::ptr::read_volatile(pagina(1)) } == 0x77 { ok |= 2; }
                let mut t = [0i32; 2];
                if sys_pipe(t.as_mut_ptr()) == 0 {
                    let v = 0x5555u64.to_ne_bytes();
                    let _ = sys_write(t[1], v.as_ptr(), 8);
                    if sys_read(t[0], pagina(2) as *mut u8, 8) == 8
                        && unsafe { core::ptr::read_volatile(pagina(2)) } == 0x5555 { ok |= 4; }
                    let _ = sys_close(t[0]); let _ = sys_close(t[1]);
                }
                sys_exit(if ok == 7 { 0 } else { 10 + ok as i32 });
            }
            let mut st = 0i32;
            let _ = sys_waitpid(hijo as i32, &mut st, 0);
            let padre_ok = (0..3).all(|i| unsafe { core::ptr::read_volatile(pagina(i)) } == 0xD000 ^ i);
            let hijo_ok = (st >> 8) & 0xff == 0 && st & 0x7f == 0;
            println!("[ESCALA] bifurcar semantica: madvise, mprotect y escritura del nucleo {}",
                     if padre_ok && hijo_ok { "correctos" } else { "INCORRECTOS" });
            if !(padre_ok && hijo_ok) {
                println!("[ESCALA-FALLO] bifurcar semantica: estado hijo {:#x} padre {}", st, padre_ok);
                fallos += 1;
            }
        }
        let _ = linux_syscall3(11, m as u64, pm * 4096, 0);
        let _ = linux_syscall3(12, b0, 0, 0);
    }
    if fallos > 0 { println!("[ESCALA-FALLO] bifurcar: {} tamaños con datos mezclados", fallos); }
    println!("[ESCALA] fin");
    if fallos > 0 { 1 } else { 0 }
}

/// [2.2.0] Claves de /proc/perfil_exec, en el orden en que se guardan.
const CLAVES_EXEC: [&str; 42] = [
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

/// [2.2.0] Lee /proc/perfil_exec entero (las líneas `vida_sc` lo alargan).
fn leer_perfil_exec() -> Vec<u8> {
    use portix_rt::syscall::{sys_open, sys_read, sys_close};
    let mut buf = alloc::vec![0u8; 16384];
    let fd = sys_open(b"/proc/perfil_exec\0".as_ptr(), 0) as i32;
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

/// Líneas `vida_sc <num> <n> <ciclos>` de /proc/perfil_exec.
fn vida_sc(texto: &[u8]) -> Vec<(u64, u64, u64)> {
    let mut v = Vec::new();
    for linea in core::str::from_utf8(texto).unwrap_or("").lines() {
        let mut it = linea.split(' ');
        if it.next() != Some("vida_sc") { continue; }
        let num: u64 = it.next().and_then(|x| x.parse().ok()).unwrap_or(0);
        let n: u64 = it.next().and_then(|x| x.parse().ok()).unwrap_or(0);
        let c: u64 = it.next().and_then(|x| x.parse().ok()).unwrap_or(0);
        v.push((num, n, c));
    }
    v
}

/// Lee un fichero `clave valor` de /proc y devuelve los valores de `claves` (0 si falta).
fn leer_claves<const N: usize>(ruta: &[u8], claves: &[&str; N]) -> [u64; N] {
    use portix_rt::syscall::{sys_open, sys_read, sys_close};
    let mut v = [0u64; N];
    let fd = sys_open(ruta.as_ptr(), 0) as i32;
    if fd < 0 { return v; }
    let mut buf = [0u8; 4096];
    let mut n = 0usize;
    while n < buf.len() {
        let r = sys_read(fd, buf[n..].as_mut_ptr(), buf.len() - n);
        if r <= 0 { break; }
        n += r as usize;
    }
    let _ = sys_close(fd);
    for linea in core::str::from_utf8(&buf[..n]).unwrap_or("").lines() {
        let mut it = linea.split(' ');
        if let (Some(k), Some(x)) = (it.next(), it.next()) {
            if let Some(i) = claves.iter().position(|c| *c == k) { v[i] = x.parse().unwrap_or(0); }
        }
    }
    v
}

/// [2.2.0] Enciende o apaga /proc/sys/portix/perfil_vida.
fn perfil_vida(si: bool) {
    use portix_rt::syscall::{sys_open, sys_write, sys_close};
    let fd = sys_open(b"/proc/sys/portix/perfil_vida\0".as_ptr(), 1) as i32; // O_WRONLY
    if fd < 0 { println!("[FORKEXEC] aviso: sin /proc/sys/portix/perfil_vida ({})", fd); return; }
    let _ = sys_write(fd, if si { b"1".as_ptr() } else { b"0".as_ptr() }, 1);
    let _ = sys_close(fd);
}

/// [2.2.0] `forkexec [N] [ruta [args...]]`: por defecto /bin/true; con ruta se
/// ejecuta ese binario (p. ej. `/root/px-banco --nada`, lo que mide la línea
/// base contra Alpine). Al final, el reparto medio de cada fase del núcleo.
fn estres_forkexec(ciclos: u64, argv_prog: *const *const u8, nargs: usize) -> i32 {
    let mut ruta_v: Vec<u8> = Vec::new();
    let mut args_v: Vec<Vec<u8>> = Vec::new();
    if nargs == 0 {
        ruta_v.extend_from_slice(b"/bin/true\0");
        args_v.push(b"true\0".to_vec());
    } else {
        for i in 0..nargs {
            let mut a = arg_str(argv_prog, i).as_bytes().to_vec();
            a.push(0);
            if i == 0 { ruta_v = a.clone(); }
            args_v.push(a);
        }
    }
    let mut argv_v: Vec<*const u8> = args_v.iter().map(|a| a.as_ptr()).collect();
    argv_v.push(core::ptr::null());
    let ruta = &ruta_v[..];
    let argv = &argv_v[..];
    let nombre = core::str::from_utf8(&ruta[..ruta.len() - 1]).unwrap_or("?");
    println!("[FORKEXEC] {} ciclos fork -> execve({}) -> waitpid desde Ring 3", ciclos, nombre);
    // [2.2.0] El reparto de la vida por syscall cuesta en cada syscall: el
    // núcleo sólo lo hace mientras alguien lo lee.
    perfil_vida(true);
    let p0 = leer_claves(b"/proc/perfil_exec\0", &CLAVES_EXEC);
    let sc0 = vida_sc(&leer_perfil_exec());
    let (mut fallos_fork, mut fallos_wait, mut salidas_raras) = (0u64, 0u64, 0u64);
    let (mut tsc_min, mut tsc_max, mut tsc_total) = (u64::MAX, 0u64, 0u64);
    let mut i = 0u64;
    while i < ciclos {
        let t0 = read_tsc();
        let pid = sys_fork();
        if pid == 0 {
            // Hijo: el exec sustituye esta imagen; si falla, salir con 127.
            sys_execve(ruta.as_ptr(), argv.as_ptr() as *const u8, core::ptr::null());
            sys_exit(127);
        } else if pid < 0 {
            fallos_fork += 1;
        } else {
            let mut status: i32 = 0;
            let w = sys_waitpid(pid as i32, &mut status as *mut i32, 0);
            if w != pid {
                fallos_wait += 1;
            } else if (status >> 8) & 0xff != 0 {
                salidas_raras += 1;
            }
        }
        let dt = read_tsc().saturating_sub(t0);
        tsc_min = tsc_min.min(dt); tsc_max = tsc_max.max(dt); tsc_total += dt;
        i += 1;
    }
    let media = tsc_total / ciclos.max(1);
    println!("[FORKEXEC] latencia por ciclo (TSC): min={} media={} max={}", tsc_min, media, tsc_max);
    let p1 = leer_claves(b"/proc/perfil_exec\0", &CLAVES_EXEC);
    let sc1 = vida_sc(&leer_perfil_exec());
    perfil_vida(false);
    let hz = p1[0].max(1);
    let d = |i: usize| p1[i].wrapping_sub(p0[i]);
    let execs = d(1).max(1);
    let us = |c: u64| c.saturating_mul(1_000_000) / hz;
    let ns = |c: u64| c.saturating_mul(1_000_000_000) / hz;
    // Media por exec en ns: el total y cada fase del núcleo.
    let mut fases = alloc::string::String::new();
    for i in 4..16 {
        fases.push_str(&alloc::format!(" {}={}", &CLAVES_EXEC[i][12..], ns(d(i) / execs)));
    }
    println!("[FORKEXEC] media por ciclo: {} us; execve={} ns (n={}, {} KiB abiertos) fork={} ns (n={}) liberar_al_salir={} ns (n={})",
             us(media), ns(d(2) / execs), d(1), d(3) / execs / 1024,
             ns(d(17) / d(16).max(1)), d(16), ns(d(19) / d(18).max(1)), d(18));
    println!("[FORKEXEC] execve por fases (ns):{}; imagen en cache: aciertos={} fallos={}", fases, d(40), d(41));
    let mut seg = alloc::string::String::new();
    for i in 21..27 {
        seg.push_str(&alloc::format!(" {}={}", &CLAVES_EXEC[i][4..], ns(d(i) / execs)));
    }
    println!("[FORKEXEC] segmentos (ns): paginas={}{}", d(20) / execs, seg);
    let tr = |n: usize| ns(d(n + 1) / d(n).max(1));
    println!("[FORKEXEC] tramos (ns): fork->execve={} (n={}) vida={} (n={}) zombi->recogido={} (n={}); fallos de pagina por ciclo={} ({} ns cada uno)",
             tr(27), d(27), tr(29), d(29), tr(31), d(31),
             d(33) / ciclos.max(1), ns(d(34) / d(33).max(1)));
    // Reparto de la vida por ciclo: syscalls (con su BKL), salida y el resto
    // (código de usuario, interrupciones y desalojos).
    let nv = d(29).max(1);
    let (vida, sys, sal) = (d(30) / nv, d(36) / nv, d(39) / nv);
    let mut lista: Vec<(u64, u64, u64)> = Vec::new();
    for &(num, n1, c1) in sc1.iter() {
        let (n0, c0) = sc0.iter().find(|x| x.0 == num).map(|x| (x.1, x.2)).unwrap_or((0, 0));
        if n1 > n0 { lista.push((num, n1 - n0, c1.wrapping_sub(c0))); }
    }
    lista.sort_by(|a, b| b.2.cmp(&a.2));
    let mut txt = alloc::string::String::new();
    for &(num, n, c) in lista.iter().take(10) {
        txt.push_str(&alloc::format!(" {}x{}={}", num, n / nv, ns(c / nv)));
    }
    println!("[FORKEXEC] vida por ciclo (ns): syscalls={} (n={}, bkl={}) salida={} (n={}) resto={}; fallos de pagina={}; por syscall (num x veces = ns):{}",
             ns(sys), d(35) / nv, ns(d(37) / nv), ns(sal), d(38), ns(vida.saturating_sub(sys + sal)), d(33), txt);
    if fallos_fork == 0 && fallos_wait == 0 && salidas_raras == 0 {
        println!("[FORKEXEC-PASS] ciclos={} fallos_fork=0 fallos_wait=0 salidas_anomalas=0", ciclos);
        0
    } else {
        println!("[FORKEXEC-FAIL] ciclos={} fallos_fork={} fallos_wait={} salidas_anomalas={}",
                 ciclos, fallos_fork, fallos_wait, salidas_raras);
        1
    }
}

fn arg_str(argv: *const *const u8, i: usize) -> &'static str {
    unsafe {
        let p = *argv.add(i);
        if p.is_null() { return ""; }
        let mut n = 0usize;
        while *p.add(n) != 0 { n += 1; }
        core::str::from_utf8(core::slice::from_raw_parts(p, n)).unwrap_or("")
    }
}

// ─────────────────────────────────────────────────────────────────────────────
//  [2.2.0] Entrada por la serie desde la OTRA CPU. El WM lee el teclado con
//  `poll_key`, que vacía la UART hacia el anillo de la terminal; a la vez el
//  temporizador del BSP la vacía hacia el mismo anillo. Aquí el lector se fija
//  a la CPU 1 y la suite envía una ráfaga conocida: cada byte tiene que llegar
//  una vez y en su orden. (QEMU sólo entrega un byte cuando la FIFO tiene
//  sitio, así que el transporte no pierde nada: lo perdido es del núcleo.)
// ─────────────────────────────────────────────────────────────────────────────
const PATRON_TECLAS: &[u8] = b"abcdefghijklmnoprstuvwxyz0123456789";

fn mono_ms() -> u64 {
    let mut ts = portix_rt::syscall::Timespec { tv_sec: 0, tv_nsec: 0 };
    let _ = portix_rt::syscall::sys_clock_gettime(1, &mut ts);
    (ts.tv_sec as u64) * 1000 + (ts.tv_nsec as u64) / 1_000_000
}

// ─────────────────────────────────────────────────────────────────────────────
//  [2.2.0] ¿Se desaloja un proceso que vive en syscalls? Dos hijos en la misma
//  CPU (la 1): B mide cuánto tarda en despertar de 100 sueños de 10 ms y A
//  compite durante 3 s con cálculo puro, con un bucle de `clock_gettime`, o no
//  existe. Con desalojo por tiempo, el peor despertar de B no pasa de una
//  rodaja (100 ms) más un tick; sin él, B espera a que A termine.
// ─────────────────────────────────────────────────────────────────────────────
#[inline(never)]
fn cpu_actual() -> u32 {
    let mut cpu: u32 = u32::MAX;
    let _ = portix_rt::syscall::sys_getcpu(&mut cpu, core::ptr::null_mut(), core::ptr::null_mut());
    cpu
}

fn competidor(modo: &str, ini: u64, ms: u64) -> i32 {
    let cpu0 = cpu_actual();
    let fin = ini + ms;
    let mut vueltas = 0u64;
    let mut h = 0x9e3779b97f4a7c15u64;
    // Huecos entre dos lecturas del reloj: tiempo que A pasó fuera de la CPU.
    let (mut prev, mut hueco_max, mut fuera, mut huecos) = (ini, 0u64, 0u64, 0u64);
    // "lectura": read de 256 KB de /dev/zero, casi todo el tiempo dentro del núcleo.
    let fd = if modo == "lectura" { portix_rt::syscall::sys_open(b"/dev/zero\0".as_ptr(), 0) as i32 } else { -1 };
    let mut buf: Vec<u8> = if modo == "lectura" { alloc::vec![1u8; 256 * 1024] } else { Vec::new() };
    loop {
        if modo == "lectura" {
            let _ = portix_rt::syscall::sys_read(fd, buf.as_mut_ptr(), buf.len());
            vueltas += 1;
        } else if modo == "calculo" {
            // Mira el reloj cada 2^14 vueltas: casi todo el tiempo en anillo 3.
            for _ in 0..(1u64 << 14) { h = core::hint::black_box(h.rotate_left(5) ^ vueltas); vueltas += 1; }
        } else {
            vueltas += 1; // casi todo el tiempo dentro del núcleo
        }
        let t = mono_ms();
        let d = t.wrapping_sub(prev);
        prev = t;
        if d >= 30 { huecos += 1; fuera += d; if d > hueco_max { hueco_max = d; } }
        if t >= fin { break; }
    }
    core::hint::black_box(h);
    println!("[DESALOJO] competidor modo={} cpu={}->{} vueltas={} fuera={} ms en {} huecos(>=30 ms), peor hueco={} ms",
             modo, cpu0, cpu_actual(), vueltas, fuera, huecos, hueco_max);
    0
}

fn medidor_despertares(n: usize, ms: u64, t_ini: u64) -> i32 {
    let req = portix_rt::syscall::Timespec { tv_sec: 0, tv_nsec: (ms * 1_000_000) as i64 };
    let mut peor = 0u64;
    let mut total = 0u64;
    let mut tardios = 0usize;
    let mut lista = alloc::string::String::new();
    let ini = t_ini;
    // Primer turno: lo que tardó en correr desde el instante común.
    let primero = mono_ms().wrapping_sub(t_ini);
    for _ in 0..n {
        let t0 = mono_ms();
        let _ = portix_rt::syscall::sys_nanosleep(&req, core::ptr::null_mut());
        let dt = mono_ms().wrapping_sub(t0);
        total += dt;
        if dt > peor { peor = dt; }
        if dt > ms + 120 {
            tardios += 1;
            if tardios <= 8 { lista.push_str(&alloc::format!(" {}ms@{}", dt, t0.wrapping_sub(ini))); }
        }
    }
    let mut cpu: u32 = u32::MAX;
    let _ = portix_rt::syscall::sys_getcpu(&mut cpu, core::ptr::null_mut(), core::ptr::null_mut());
    println!("[DESALOJO] medidor cpu={} suenos={} de {} ms: media={} ms peor={} ms tardios(>{} ms)={}{} primer_turno={} ms",
             cpu, n, ms, total / n as u64, peor, ms + 120, tardios, lista, primero);
    0
}

/// Medidor activo: calcula 3 s y cuenta cuánto tiempo pasa fuera de la CPU
/// (huecos de >= 30 ms entre lecturas del reloj, que avanza de 10 en 10 ms).
fn medidor_activo(ini: u64, ms: u64) -> i32 {
    let cpu0 = cpu_actual();
    let fin = ini + ms;
    let (mut prev, mut peor, mut fuera, mut huecos, mut largos) = (ini, 0u64, 0u64, 0u64, 0u64);
    let mut h = 1u64;
    loop {
        for i in 0..(1u64 << 12) { h = core::hint::black_box(h.rotate_left(7) ^ i); }
        let t = mono_ms();
        let d = t.wrapping_sub(prev);
        prev = t;
        if d >= 30 { huecos += 1; fuera += d; if d > peor { peor = d; } }
        if d > 230 { largos += 1; }
        if t >= fin { break; }
    }
    core::hint::black_box(h);
    println!("[DESALOJO] medidor activo cpu={}->{} {} ms: fuera={} ms en {} huecos(>=30 ms), peor hueco={} ms, largos(>230 ms)={}",
             cpu0, cpu_actual(), ms, fuera, huecos, peor, largos);
    0
}

fn medir_desalojo(modo: &str, medidor: &str) -> i32 {
    let mascara: u64 = 0b10;
    // Instante común: los dos hijos miden desde aquí. Si uno no llega a correr
    // hasta que el otro acaba, su primera lectura del reloj ya marca la espera.
    let t_ini = mono_ms();
    let mut hijos = [0i64; 2];
    let mut k = 0;
    if modo != "nada" {
        let a = sys_fork();
        if a == 0 { sys_exit(competidor(modo, t_ini, 3000)); }
        let _ = portix_rt::syscall::sys_sched_setaffinity(a, 8, &mascara);
        hijos[k] = a; k += 1;
    }
    let b = sys_fork();
    if b == 0 { sys_exit(if medidor == "activo" { medidor_activo(t_ini, 3000) } else { medidor_despertares(100, 10, t_ini) }); }
    let _ = portix_rt::syscall::sys_sched_setaffinity(b, 8, &mascara);
    hijos[k] = b; k += 1;
    for i in 0..k {
        let mut status: i32 = 0;
        let _ = sys_waitpid(hijos[i] as i32, &mut status as *mut i32, 0);
    }
    println!("[DESALOJO-FIN] modo={} medidor={}", modo, medidor);
    0
}

/// El proceso que lanza `run` no sale nunca del BSP (su vuelta a la consola
/// vive en esa pila), así que el lector es un hijo: los AP sí toman hijos. La
/// afinidad la fija el PADRE antes de que el hijo corra: un `sched_setaffinity`
/// del propio hijo no lo movería (ver PENDIENTES: la afinidad no migra a un
/// proceso que ya está en marcha).
fn rafaga_teclas(n: usize) -> i32 {
    let pid = sys_fork();
    if pid == 0 {
        sys_exit(lector_teclas(n));
    }
    if pid < 0 {
        println!("[TECLAS-FALLO] fork rc={}", pid);
        return 1;
    }
    let mascara: u64 = 0b10;
    let rc_af = portix_rt::syscall::sys_sched_setaffinity(pid, 8, &mascara);
    println!("[TECLAS] hijo {} con afinidad CPU 1: rc={}", pid, rc_af);
    let mut status: i32 = 0;
    let inicio = mono_ms();
    loop {
        let w = sys_waitpid(pid as i32, &mut status as *mut i32, 1 /* WNOHANG */);
        if w == pid { break; }
        if w < 0 { println!("[TECLAS-FALLO] waitpid rc={}", w); return 1; }
        if mono_ms().wrapping_sub(inicio) > 40_000 {
            println!("[TECLAS-FALLO] el hijo no termino en 40 s (ninguna CPU lo tomo?)");
            let _ = portix_rt::syscall::sys_kill(pid as i32, 9);
            let _ = sys_waitpid(pid as i32, &mut status as *mut i32, 0);
            return 1;
        }
        let _ = sys_sched_yield();
    }
    if (status >> 8) & 0xff != 0 { 1 } else { 0 }
}

fn lector_teclas(n: usize) -> i32 {
    let mut cpu: u32 = u32::MAX;
    let _ = portix_rt::syscall::sys_getcpu(&mut cpu, core::ptr::null_mut(), core::ptr::null_mut());
    println!("[TECLAS] listo n={} cpu={}", n, cpu);
    let mut recibidos: Vec<u8> = Vec::with_capacity(n);
    let mut ultimo = mono_ms();
    let mut sobrantes = 0usize;
    // Sin ceder la CPU mientras llega la ráfaga (como un WM ocupado), pero con
    // un plazo: 15 s sin nada para el primer byte, 3 s entre bytes.
    loop {
        let b = portix_rt::syscall::sys_poll_key();
        if b == b'\n' as i64 || b == b'\r' as i64 {
            // El CRLF de la orden `run …`: la consola ejecuta con el CR y el LF
            // queda para el programa. El patrón no lleva saltos de línea.
            continue;
        }
        if b >= 0 {
            if recibidos.len() < n { recibidos.push(b as u8); } else { sobrantes += 1; }
            ultimo = mono_ms();
            continue;
        }
        let plazo = if recibidos.is_empty() { 15_000 } else { 3_000 };
        if recibidos.len() >= n && mono_ms().wrapping_sub(ultimo) >= 300 { break; }
        if mono_ms().wrapping_sub(ultimo) >= plazo { break; }
    }
    let primer_desvio = (0..recibidos.len())
        .find(|&i| recibidos[i] != PATRON_TECLAS[i % PATRON_TECLAS.len()]);
    let mut cpu_fin: u32 = u32::MAX;
    let _ = portix_rt::syscall::sys_getcpu(&mut cpu_fin, core::ptr::null_mut(), core::ptr::null_mut());
    match primer_desvio {
        None if recibidos.len() == n && sobrantes == 0 => {
            println!("[TECLAS-OK] {} bytes en orden, ninguno perdido ni repetido (cpu {})", n, cpu_fin);
            0
        }
        _ => {
            let i = primer_desvio.unwrap_or(recibidos.len());
            let ini = i.saturating_sub(8);
            let fin = (i + 8).min(recibidos.len());
            let visto = core::str::from_utf8(&recibidos[ini..fin]).unwrap_or("?");
            println!("[TECLAS-FALLO] recibidos={} esperados={} sobrantes={} primer_desvio={} cerca='{}' (cpu {})",
                     recibidos.len(), n, sobrantes, i, visto, cpu_fin);
            1
        }
    }
}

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
    let texto = core::str::from_utf8(&buf[..n]).unwrap_or("");
    texto.find("gs_invalido: ").and_then(|i| {
        texto[i + 13..].split(|c: char| !c.is_ascii_digit()).next()?.parse().ok()
    }).unwrap_or(0)
}

/// `syscall` (ABI Linux) con el número `nr` y sin argumentos.
#[inline(always)]
fn linux_syscall0(nr: u64) -> u64 {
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
    let texto = core::str::from_utf8(&buf[..n]).unwrap_or("");
    texto.find("heap: reservas ").and_then(|i| {
        texto[i + 15..].split(|c: char| !c.is_ascii_digit()).next()?.parse().ok()
    }).unwrap_or(0)
}

/// `syscall` (ABI Linux) con tres argumentos.
#[inline(always)]
fn linux_syscall3(nr: u64, a1: u64, a2: u64, a3: u64) -> i64 {
    let r: u64;
    unsafe {
        core::arch::asm!("syscall", inout("rax") nr => r, in("rdi") a1, in("rsi") a2, in("rdx") a3,
                         lateout("rcx") _, lateout("r11") _, options(nostack));
    }
    r as i64
}

/// [2.2.0] Operaciones de metadatos de la línea base (las de px-banco), en
/// ciclos TSC por operación, sobre `<dir>/meta.fijo`: stat, open+close y crear
/// y borrar un fichero vacío. Con `perfil_kvm.py --carga meta_muestras` el
/// monitor toma además muestras del RIP: en qué funciones del núcleo se van.
fn metadata_ops(n: u64, dir: &str, solo: &str) -> i32 {
    let ruta = |nombre: &str| -> Vec<u8> {
        let mut v = Vec::from(dir.as_bytes());
        v.extend_from_slice(b"/");
        v.extend_from_slice(nombre.as_bytes());
        v.push(0);
        v
    };
    let fijo = ruta("meta.fijo");
    let tmp = ruta("meta.tmp");
    let fd = linux_syscall3(2, fijo.as_ptr() as u64, 0x241, 0o644); // O_CREAT|O_WRONLY|O_TRUNC
    if fd < 0 { println!("[META] FALLO: no se pudo crear {}/meta.fijo ({})", dir, fd); return 1; }
    linux_syscall3(3, fd as u64, 0, 0);
    let mut st = [0u8; 144];
    let medir = |f: &mut dyn FnMut() -> bool| -> Option<u64> {
        for _ in 0..200 { if !f() { return None; } }
        let mut mejor = u64::MAX;
        for _ in 0..5 {
            let t0 = read_tsc();
            for _ in 0..n / 5 { if !f() { return None; } }
            mejor = mejor.min(read_tsc().saturating_sub(t0) / (n / 5).max(1));
        }
        Some(mejor)
    };
    // `solo` (stat, abrir o crear) mide sólo una: así las muestras del RIP son
    // de esa operación.
    let toca = |o: &str| solo.is_empty() || solo == o;
    // Reservas del montículo del núcleo por operación (100 de cada una).
    let allocs_per_op = |f: &mut dyn FnMut() -> bool| -> u64 {
        let r0 = heap_allocs();
        for _ in 0..100 { f(); }
        heap_allocs().saturating_sub(r0) / 100
    };
    let allocs_stat = allocs_per_op(&mut || linux_syscall3(4, fijo.as_ptr() as u64, st.as_mut_ptr() as u64, 0) == 0);
    let allocs_open = allocs_per_op(&mut || {
        let fd = linux_syscall3(2, fijo.as_ptr() as u64, 0, 0);
        fd >= 0 && linux_syscall3(3, fd as u64, 0, 0) == 0
    });
    let allocs_create = allocs_per_op(&mut || {
        let fd = linux_syscall3(2, tmp.as_ptr() as u64, 0x241, 0o644);
        fd >= 0 && linux_syscall3(3, fd as u64, 0, 0) == 0 && linux_syscall3(87, tmp.as_ptr() as u64, 0, 0) == 0
    });
    println!("[META] reservas del monticulo por op: stat={} open+close={} crear+borrar={}", allocs_stat, allocs_open, allocs_create);
    let stat = if !toca("stat") { Some(0) } else { medir(&mut || linux_syscall3(4, fijo.as_ptr() as u64, st.as_mut_ptr() as u64, 0) == 0) };
    let abrir = if !toca("abrir") { Some(0) } else { medir(&mut || {
        let fd = linux_syscall3(2, fijo.as_ptr() as u64, 0, 0);
        fd >= 0 && linux_syscall3(3, fd as u64, 0, 0) == 0
    }) };
    let crear = if !toca("crear") { Some(0) } else { medir(&mut || {
        let fd = linux_syscall3(2, tmp.as_ptr() as u64, 0x241, 0o644);
        fd >= 0 && linux_syscall3(3, fd as u64, 0, 0) == 0 && linux_syscall3(87, tmp.as_ptr() as u64, 0, 0) == 0
    }) };
    linux_syscall3(87, fijo.as_ptr() as u64, 0, 0);
    match (stat, abrir, crear) {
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
fn syscall_breakdown(n: u64) -> i32 {
    let medir = |nr: u64| -> u64 {
        for _ in 0..1000 { core::hint::black_box(linux_syscall0(nr)); }
        let mut mejor = u64::MAX;
        for _ in 0..5 {
            let t0 = read_tsc();
            for _ in 0..n / 5 { core::hint::black_box(linux_syscall0(nr)); }
            let c = read_tsc().saturating_sub(t0) / (n / 5);
            if c < mejor { mejor = c; }
        }
        mejor
    };
    // Una línea por sonda: si alguna se cuelga, el registro dice cuál.
    let mut medir_y_contar = |nombre: &str, nr: u64| -> u64 {
        println!("[SYSCALL] sonda {} (nr {:#x})...", nombre, nr);
        let c = medir(nr);
        println!("[SYSCALL] sonda {}: {} ciclos, gs_invalido={}", nombre, c, gs_invalid_count());
        c
    };
    let marco = medir_y_contar("marco", 0x5F0B);
    let marco_iretq = medir_y_contar("marco_iretq", 0x5F0E);
    let rust = medir_y_contar("rust", 0x5F0C);
    let envoltura = medir_y_contar("envoltura", 0x5F0D);
    let getppid = medir_y_contar("getppid", 110);
    let t0 = read_tsc();
    for _ in 0..n / 5 { core::hint::black_box(sys_getpid()); }
    let nativa = read_tsc().saturating_sub(t0) / (n / 5);
    if linux_syscall0(0x5F0B) != 0 || linux_syscall0(0x5F0D) != 0 {
        println!("[SYSCALL] FALLO: el nucleo no tiene las sondas de coste");
        return 1;
    }
    // [2.2.0] Una instrucción CPUID desde Ring 3 (hoja 0): con KVM es una salida
    // de la VM. glibc hace ~43 por proceso al arrancar (la vida de px-banco).
    let cpuid = {
        let mut mejor = u64::MAX;
        for _ in 0..5 {
            let t0 = read_tsc();
            for _ in 0..200 {
                unsafe { core::hint::black_box(core::arch::x86_64::__cpuid(0)); }
            }
            mejor = mejor.min(read_tsc().saturating_sub(t0) / 200);
        }
        mejor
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
    let soportado = (d.edx as u64) << 32 | d.eax as u64;
    // Alternadas y el mínimo de tres de cada (la primera llamada calienta).
    let (mut k_actual, mut k_heredado) = (i64::MAX, i64::MAX);
    for _ in 0..3 {
        k_actual = k_actual.min(linux_syscall3(0x5F0F, 0, 0, 0));
        k_heredado = k_heredado.min(linux_syscall3(0x5F0F, 1, 0, 0));
    }
    println!("[SYSCALL] cpuid en el nucleo: {} ciclos con xcr0={:#x} (soportado {:#x}, area {} B); {} con xcr0={:#x} (x87|SSE|AVX)",
             k_actual, xcr0, soportado, d.ebx, k_heredado, xcr0 & 7);
    println!("[SYSCALL] ciclos/llamada (mejor de 5): marco={} rust={} envoltura={} getppid={} nativa={}",
             marco, rust, envoltura, getppid, nativa);
    println!("[SYSCALL] salida: marco con sysretq={} con iretq={}", marco, marco_iretq);
    println!("[SYSCALL] reparto: entrada+marco+salida={} llamada_rust={} prologo+epilogo={} cuerpo={}",
             marco, rust.saturating_sub(marco),
             envoltura.saturating_sub(rust), getppid.saturating_sub(envoltura));
    0
}

/// [2.2.0] Claves de /proc/perfil_disco, en el orden en que se guardan.
const CLAVES_DISCO: [&str; 34] = [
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

fn leer_perfil_disco() -> [u64; 34] {
    use portix_rt::syscall::{sys_open, sys_read, sys_close};
    let mut v = [0u64; 34];
    let fd = sys_open(b"/proc/perfil_disco\0".as_ptr(), 0) as i32;
    if fd < 0 { return v; }
    let mut buf = [0u8; 2048];
    let mut n = 0usize;
    while n < buf.len() {
        let r = sys_read(fd, buf[n..].as_mut_ptr(), buf.len() - n);
        if r <= 0 { break; }
        n += r as usize;
    }
    let _ = sys_close(fd);
    for linea in core::str::from_utf8(&buf[..n]).unwrap_or("").lines() {
        let mut it = linea.split(' ');
        if let (Some(k), Some(x)) = (it.next(), it.next()) {
            if let Some(i) = CLAVES_DISCO.iter().position(|c| *c == k) { v[i] = x.parse().unwrap_or(0); }
        }
    }
    v
}

/// [2.2.0] Escribe `mib` MiB en bloques de 64 KiB + fsync (como px-banco en la
/// línea base) y reparte el tiempo: cada fase medida desde Ring 3 y, dentro de
/// ella, los contadores del ext2 y del IDE (/proc/perfil_disco).
fn file_write_breakdown(mib: usize, vueltas: u32) -> i32 {
    use portix_rt::syscall::{sys_open, sys_read, sys_write, sys_close, sys_fsync, sys_unlink};
    const BLOQUE: usize = 64 << 10;
    let ruta = b"/root/portix-bench.fichero\0";
    let mut b: Vec<u8> = alloc::vec![0xa5u8; BLOQUE];
    let total = mib << 20;
    let mut fallo = false;
    for v in 0..vueltas {
        let p0 = leer_perfil_disco();
        let hz = p0[0].max(1);
        let us = |c: u64| c.saturating_mul(1_000_000) / hz;
        let t0 = read_tsc();
        let fd = sys_open(ruta.as_ptr(), 0x241) as i32; // O_WRONLY | O_CREAT | O_TRUNC
        let t1 = read_tsc();
        if fd < 0 { println!("[FICHERO] fin: FALLO, open = {}", fd); return 1; }
        let mut h = 0usize;
        while h < total {
            if sys_write(fd, b.as_ptr(), BLOQUE) != BLOQUE as i64 { fallo = true; break; }
            h += BLOQUE;
        }
        let t2 = read_tsc();
        let p1 = leer_perfil_disco();
        let t2b = read_tsc();
        if sys_fsync(fd) != 0 { fallo = true; }
        let t3 = read_tsc();
        let p2 = leer_perfil_disco();
        let t3b = read_tsc();
        let _ = sys_close(fd);
        let t3c = read_tsc();
        let p3 = leer_perfil_disco();
        let t4 = read_tsc();
        let fd = sys_open(ruta.as_ptr(), 0) as i32;
        let mut leidos = 0usize;
        if fd >= 0 {
            loop {
                let r = sys_read(fd, b.as_mut_ptr(), BLOQUE);
                if r <= 0 { break; }
                leidos += r as usize;
            }
            let _ = sys_close(fd);
        }
        let t5 = read_tsc();
        let p4 = leer_perfil_disco();
        if leidos != total { fallo = true; }
        let escr_fsync = t2.wrapping_sub(t0) + t3.wrapping_sub(t2b);
        println!("[FICHERO] vuelta {}: {} MiB, abrir+truncar={} us escribir={} us fsync={} us cerrar={} us releer={} us; escribir+fsync={} MB/s releer={} MB/s",
                 v, mib, us(t1 - t0), us(t2 - t1), us(t3 - t2b), us(t3c - t3b), us(t5 - t4),
                 (total as u64) * hz / escr_fsync.max(1) / 1_000_000,
                 (total as u64) * hz / t5.wrapping_sub(t4).max(1) / 1_000_000);
        let d = |a: &[u64; 34], z: &[u64; 34], i: usize| z[i].wrapping_sub(a[i]);
        for (nombre, a, z) in [("write", &p0, &p1), ("fsync", &p1, &p2)] {
            println!("[FICHERO]   {}: ext2_write={} us (llamadas {}) asignar={} us truncar={} us volcado={} us | lote: veces={} bloques={} tramos={} {} us (disco {} us) | superbloques={} {} us | ata: escr={} ({} sect) lect={} ({} sect) orden={} us espera={} us sondeos={} vaciados={} {} us",
                     nombre, us(d(a, z, 2)), d(a, z, 1), us(d(a, z, 3)), us(d(a, z, 4)), us(d(a, z, 13)),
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
    let _ = sys_unlink(ruta.as_ptr());
    if fallo { println!("[FICHERO] fin: FALLO en escritura, fsync o relectura"); return 1; }
    println!("[FICHERO] fin");
    0
}

/// [T-247] Un lector de stdin bloqueado mientras `portix-wm` tiene el teclado.
/// Antes los dos sacaban scancodes del mismo anillo del 8042, cada uno con su
/// propio `KeyboardState`: el WM perdía letras, Mayúsculas se quedaba pegada y
/// lo robado acababa en la consola. Aquí un hijo se queda en `read(0)` y
/// reenvía por una tubería todo lo que reciba; el padre lanza el WM, espera a
/// que cierre (por inactividad, tras las teclas que el runner envía con
/// `sendkey`) y cuenta los bytes que se llevó el lector.
fn wm_keyboard_with_stdin_reader() -> i32 {
    use portix_rt::syscall::{sys_pipe, sys_read, sys_write, sys_close, sys_kill, sys_nanosleep, Timespec};
    let mut stolen_pipe = [0i32; 2];
    if sys_pipe(stolen_pipe.as_mut_ptr()) != 0 {
        println!("[T247-FALLO] pipe");
        return 1;
    }
    let reader = sys_fork();
    if reader == 0 {
        let _ = sys_close(stolen_pipe[0]);
        println!("[T247] lector de stdin bloqueado en read(0)");
        let mut buf = [0u8; 64];
        loop {
            let n = sys_read(0, buf.as_mut_ptr(), buf.len());
            if n <= 0 { break; }
            let _ = sys_write(stolen_pipe[1], buf.as_ptr(), n as usize);
        }
        sys_exit(0);
    }
    if reader < 0 {
        println!("[T247-FALLO] fork del lector rc={}", reader);
        return 1;
    }
    let _ = sys_close(stolen_pipe[1]);
    // Medio segundo para que el lector llegue a dormir en read(0).
    let pause = Timespec { tv_sec: 0, tv_nsec: 500_000_000 };
    let _ = sys_nanosleep(&pause, core::ptr::null_mut());
    let path = b"/bin/portix-wm\0";
    let argv: [*const u8; 2] = [path.as_ptr(), core::ptr::null()];
    let wm = sys_fork();
    if wm == 0 {
        sys_execve(path.as_ptr(), argv.as_ptr() as *const u8, core::ptr::null());
        sys_exit(127);
    }
    let mut status: i32 = 0;
    let wm_rc = if wm > 0 {
        let _ = sys_waitpid(wm as i32, &mut status as *mut i32, 0);
        (status >> 8) & 0xff
    } else { -1 };
    let _ = sys_kill(reader as i32, 9);
    let _ = sys_waitpid(reader as i32, &mut status as *mut i32, 0);
    // El LF de la orden `run …` llega por la serie (la consola ejecuta con el
    // CR) y es del lector, no del teclado del WM: los saltos de línea no cuentan.
    let mut stolen = Vec::new();
    let mut buf = [0u8; 64];
    loop {
        let n = sys_read(stolen_pipe[0], buf.as_mut_ptr(), buf.len());
        if n <= 0 { break; }
        stolen.extend(buf[..n as usize].iter().copied().filter(|&b| b != b'\n' && b != b'\r'));
    }
    let _ = sys_close(stolen_pipe[0]);
    println!("[T247-RESULTADO] wm_rc={} bytes_robados_por_stdin={} '{}'", wm_rc, stolen.len(),
             core::str::from_utf8(&stolen).unwrap_or("?"));
    if wm_rc == 0 && stolen.is_empty() { 0 } else { 1 }
}

#[no_mangle]
pub extern "C" fn main(_argc: i32, _argv: *const *const u8, _envp: *const *const u8) -> i32 {
    if _argc >= 2 && !_argv.is_null() && arg_str(_argv, 1) == "cpu" {
        let segundos = if _argc >= 3 { arg_str(_argv, 2).parse::<u64>().unwrap_or(2) } else { 2 };
        return carga_cpu(segundos.clamp(1, 30));
    }
    if _argc >= 2 && !_argv.is_null() && arg_str(_argv, 1) == "desalojo" {
        let modo = if _argc >= 3 { arg_str(_argv, 2) } else { "syscall" };
        let medidor = if _argc >= 4 { arg_str(_argv, 3) } else { "dormido" };
        return medir_desalojo(modo, medidor);
    }
    if _argc >= 2 && !_argv.is_null() && arg_str(_argv, 1) == "teclas" {
        let n = if _argc >= 3 { arg_str(_argv, 2).parse::<usize>().unwrap_or(512) } else { 512 };
        return rafaga_teclas(n.clamp(1, 8192));
    }
    if _argc >= 2 && !_argv.is_null() && arg_str(_argv, 1) == "wm-teclado" {
        return wm_keyboard_with_stdin_reader();
    }
    if _argc >= 2 && !_argv.is_null() && arg_str(_argv, 1) == "tuberia" {
        let n = if _argc >= 3 { arg_str(_argv, 2).parse::<u64>().unwrap_or(2000) } else { 2000 };
        let cross = _argc >= 4 && arg_str(_argv, 3) == "cruzada";
        return pipe_round_trips(n.clamp(1, 1_000_000), cross);
    }
    if _argc >= 2 && !_argv.is_null() && arg_str(_argv, 1) == "syscall" {
        let n = if _argc >= 3 { arg_str(_argv, 2).parse::<u64>().unwrap_or(200_000) } else { 200_000 };
        return syscall_breakdown(n.clamp(1000, 10_000_000));
    }
    if _argc >= 2 && !_argv.is_null() && arg_str(_argv, 1) == "meta" {
        let n = if _argc >= 3 { arg_str(_argv, 2).parse::<u64>().unwrap_or(20_000) } else { 20_000 };
        let dir = if _argc >= 4 { arg_str(_argv, 3) } else { "/root" };
        let solo = if _argc >= 5 { arg_str(_argv, 4) } else { "" };
        return metadata_ops(n.clamp(5, 10_000_000), dir, solo);
    }
    if _argc >= 2 && !_argv.is_null() && arg_str(_argv, 1) == "fichero" {
        let mib = if _argc >= 3 { arg_str(_argv, 2).parse::<usize>().unwrap_or(16) } else { 16 };
        let vueltas = if _argc >= 4 { arg_str(_argv, 3).parse::<u32>().unwrap_or(3) } else { 3 };
        return file_write_breakdown(mib.clamp(1, 256), vueltas.clamp(1, 20));
    }
    if _argc >= 2 && !_argv.is_null() && arg_str(_argv, 1) == "escala" {
        let n = if _argc >= 3 { arg_str(_argv, 2).parse::<u64>().unwrap_or(200_000) } else { 200_000 };
        if _argc >= 4 && arg_str(_argv, 3) == "munmap" { return munmap_after_fork(n.clamp(1000, 10_000_000)); }
        if _argc >= 4 && arg_str(_argv, 3) == "bifurcar" { return fork_cow(n.clamp(1000, 10_000_000)); }
        return scalability(n.clamp(1000, 10_000_000));
    }
    if _argc >= 2 && !_argv.is_null() && arg_str(_argv, 1) == "forkexec" {
        let ciclos = if _argc >= 3 { arg_str(_argv, 2).parse::<u64>().unwrap_or(50) } else { 50 };
        let nargs = if _argc >= 4 { (_argc - 3) as usize } else { 0 };
        let resto = if nargs > 0 { unsafe { _argv.add(3) } } else { core::ptr::null() };
        return estres_forkexec(ciclos.clamp(1, 2000), resto, nargs);
    }
    // ─────────────────────────────────────────────────────────────────────
    //  [FRENTE C] Sólo mediciones REALES en ciclos TSC. Se purgaron las
    //  conversiones a nanosegundos "asumiendo 2,5 GHz", los Mops/s y la
    //  matriz comparativa con Linux/Windows: ninguno de esos números se
    //  medía aquí. Para convertir a tiempo, el lector usa su propia
    //  frecuencia de TSC; aquí sólo se publica lo que el contador midió.
    // ─────────────────────────────────────────────────────────────────────
    println!("======================================================================");
    println!("  PORTIX-BENCH — mediciones TSC desde Ring 3 (sin estimaciones)");
    println!("  modos: portix-bench [cpu [s]] [forkexec [N] [ruta [args]]] [teclas [N]] [wm-teclado] [tuberia [N] [cruzada]] [syscall [N]] [meta [N] [dir] [stat|abrir|crear]] [fichero [MiB] [vueltas]] [escala [N]]");
    println!("======================================================================\n");

    // 1. Ida y vuelta de syscall (100 000 getpid)
    let iterations = 100_000u64;
    let t0 = read_tsc();
    for _ in 0..iterations {
        let _ = sys_getpid();
    }
    let syscall_cycles = read_tsc().saturating_sub(t0);
    println!("[BENCH 1/3] syscall getpid x{}: total={} ciclos, media={} ciclos/llamada",
             iterations, syscall_cycles, syscall_cycles / iterations);

    // 2. Asignador de usuario (50 000 Vec::with_capacity + push + drop)
    let alloc_iters = 50_000u64;
    let a0 = read_tsc();
    for i in 0..alloc_iters {
        let size = ((i % 256) + 16) as usize;
        let mut v: Vec<u8> = Vec::with_capacity(size);
        v.push((i & 0xFF) as u8);
        core::hint::black_box(&v);
    }
    let alloc_cycles = read_tsc().saturating_sub(a0);
    println!("[BENCH 2/3] alloc+free x{}: total={} ciclos, media={} ciclos/operacion",
             alloc_iters, alloc_cycles, alloc_cycles / alloc_iters);

    // 3. sched_yield (10 000 cesiones de CPU al planificador)
    let yield_iters = 10_000u64;
    let y0 = read_tsc();
    for _ in 0..yield_iters {
        let _ = sys_sched_yield();
    }
    let yield_cycles = read_tsc().saturating_sub(y0);
    println!("[BENCH 3/3] sched_yield x{}: total={} ciclos, media={} ciclos/cesion",
             yield_iters, yield_cycles, yield_cycles / yield_iters);

    if syscall_cycles > 0 && alloc_cycles > 0 && yield_cycles > 0 {
        println!("\n[PORTIX-BENCH-PASS] tres mediciones TSC reales completadas (syscall={} alloc={} yield={} ciclos/op)",
                 syscall_cycles / iterations, alloc_cycles / alloc_iters, yield_cycles / yield_iters);
        0
    } else {
        println!("\n[PORTIX-BENCH-FAIL] el TSC no avanzo durante alguna medicion");
        1
    }
}
