//! Tuberías entre CPU, hilos y escalado con dos CPU.
//!
//! Separado de `main.rs` sin cambios en el código (T-269).

use super::*;

/// [2.2.0] `portix-bench tuberia N [cruzada]`: N idas y vueltas de 1 byte
/// entre dos procesos por dos tuberías (como `tuberia_ida_vuelta` de
/// px-bench). Para el perfil con KVM (`scripts/perfil_kvm.py`), que reparte las
/// salidas de la VM entre las N vueltas; imprime ciclos TSC, no tiempo.
/// `cruzada`: el padre fijado a la CPU 0 y el hijo a la 1, el caso en que cada
/// espera era un `hlt` despertado por IPI (lo que px-bench acababa haciendo en
/// la línea base). El hijo contesta con su número de CPU para comprobarlo.
pub(super) fn pipe_round_trips(n: u64, cross: bool) -> i32 {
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

pub(super) fn smp_number(desde: &str, clave: &str) -> u64 {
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
pub(super) fn linux_syscall6(nr: u64, a1: u64, a2: u64, a3: u64, a4: u64, a5: u64, a6: u64) -> i64 {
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
pub(super) fn fases_fallos() -> [u64; 3] {
    let f = |i: usize| FASES_FALLOS[i].swap(0, core::sync::atomic::Ordering::Relaxed);
    [f(0), f(1), f(2)]
}

/// [2.2.0] Una ronda de la operación `op` de `escala` (n repeticiones).
pub(super) fn scale_op(op: &str, n: u64) {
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
pub(super) fn scalability(n: u64) -> i32 {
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
