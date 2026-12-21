//! Tuberías entre CPU, hilos y escalado con dos CPU.
//!
//! Separado de `main.rs` sin cambios en el código (T-269).

use super::*;

/// [2.2.0] `portix-bench tuberia N [cruzada]`: N idas y vueltas de 1 byte
/// entre dos procesos por dos tuberías (como `tuberia_ida_vuelta` de
/// px-bench). Para el perfil con KVM (`scripts/kvm_profile.py`), que reparte las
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
    let (mut ida, mut back_pipe) = ([0i32; 2], [0i32; 2]);
    if sys_pipe(ida.as_mut_ptr()) != 0 || sys_pipe(back_pipe.as_mut_ptr()) != 0 {
        println!("[TUBERIA-FALLO] pipe");
        return 1;
    }
    let child = sys_fork();
    if child == 0 {
        let _ = sys_close(ida[1]);
        let _ = sys_close(back_pipe[0]);
        if cross { pin(1); }
        let mut c = 0u8;
        while sys_read(ida[0], &mut c, 1) == 1 {
            let reply = if cross { current_cpu() as u8 } else { c };
            if sys_write(back_pipe[1], &reply, 1) != 1 { break; }
        }
        sys_exit(0);
    }
    if child < 0 { println!("[TUBERIA-FALLO] fork"); return 1; }
    let _ = sys_close(ida[0]);
    let _ = sys_close(back_pipe[1]);
    if cross { pin(0); }
    let mut failures = 0u64;
    let mut c = b'x';
    // Calentamiento: que las dos migraciones hayan ocurrido antes de medir.
    let warmup = if cross { 100 } else { 0 };
    for _ in 0..warmup {
        c = b'x';
        if sys_write(ida[1], &c, 1) != 1 || sys_read(back_pipe[0], &mut c, 1) != 1 { failures += 1; break; }
    }
    let t0 = read_tsc();
    for _ in 0..n {
        if failures != 0 { break; }
        c = b'x';
        if sys_write(ida[1], &c, 1) != 1 || sys_read(back_pipe[0], &mut c, 1) != 1 { failures += 1; break; }
    }
    let total = read_tsc().saturating_sub(t0);
    let parent_cpu = current_cpu();
    let _ = sys_close(ida[1]);
    let mut st = 0i32;
    let _ = sys_waitpid(child as i32, &mut st, 0);
    let _ = sys_close(back_pipe[0]);
    if failures == 0 {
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
static mut READ_BUF: [u8; 4096] = [0; 4096];

/// [2.2.0] Hilo de `fallos_hilos`: comparte el espacio de direcciones con el
/// proceso de la CPU 0 y hace lo mismo (mmap, tocar, munmap) en la CPU 1.
#[repr(C, align(16))]
struct ThreadStack([u8; 64 * 1024]);
static mut THREAD_STACK: ThreadStack = ThreadStack([0; 64 * 1024]);
static THREAD_K: core::sync::atomic::AtomicU64 = core::sync::atomic::AtomicU64::new(0);
static THREAD_READY: core::sync::atomic::AtomicU32 = core::sync::atomic::AtomicU32::new(0);
static THREAD_EXIT: core::sync::atomic::AtomicU32 = core::sync::atomic::AtomicU32::new(0);
/// CLONE_CHILD_SETTID/CLEARTID: el núcleo la pone a 0 cuando el hilo ya salió.
static THREAD_TID: core::sync::atomic::AtomicU32 = core::sync::atomic::AtomicU32::new(0);

extern "C" fn thread_body() -> ! {
    use core::sync::atomic::Ordering::SeqCst;
    let mask = 1u64 << 1;
    let _ = portix_rt::syscall::sys_sched_setaffinity(0, 8, &mask);
    let _ = sys_sched_yield();
    THREAD_READY.store(1, SeqCst);
    while THREAD_EXIT.load(SeqCst) == 0 { core::hint::spin_loop(); }
    scale_op("fallos", THREAD_K.load(SeqCst));
    linux_syscall3(60, 0, 0, 0); // exit: sólo este hilo
    loop { core::hint::spin_loop(); }
}

/// Crea el hilo con `clone` (sin libc): en el hijo, la pila nueva y
/// `thread_body`, que nunca vuelve. Devuelve el tid o un error negativo.
fn spawn_thread() -> i64 {
    const FLAGS: u64 = 0x100 | 0x200 | 0x400 | 0x800 | 0x10000 | 0x40000 | 0x200000 | 0x1000000;
    let cap = unsafe { (core::ptr::addr_of_mut!(THREAD_STACK) as *mut u8).add(64 * 1024) } as u64;
    let ctid = THREAD_TID.as_ptr() as u64;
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
            f = sym thread_body,
            inout("rax") 56i64 => r, in("rdi") FLAGS, in("rsi") cap, in("rdx") 0u64,
            in("r10") ctid, in("r8") 0u64,
            lateout("rcx") _, lateout("r11") _, options(nostack));
    }
    r
}

pub(super) fn smp_number(from: &str, key: &str) -> u64 {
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
    let text = core::str::from_utf8(&buf[..n]).unwrap_or("");
    let text = match text.find(from) { Some(i) => &text[i..], None => return 0 };
    text.find(key).and_then(|i| {
        text[i + key.len()..].split(|c: char| !c.is_ascii_digit()).next()?.parse().ok()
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
static FAULT_PHASES: [core::sync::atomic::AtomicU64; 3] =
    [core::sync::atomic::AtomicU64::new(0), core::sync::atomic::AtomicU64::new(0), core::sync::atomic::AtomicU64::new(0)];
pub(super) fn fault_phases() -> [u64; 3] {
    let f = |i: usize| FAULT_PHASES[i].swap(0, core::sync::atomic::Ordering::Relaxed);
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
            let buf = unsafe { &mut *core::ptr::addr_of_mut!(READ_BUF) };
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
            const BATCH: u64 = 256;
            let mut done_count = 0;
            while done_count < n {
                let k = BATCH.min(n - done_count);
                let t0 = read_tsc();
                let p = linux_syscall6(9, 0, k * 4096, 3, 0x22, u64::MAX, 0);
                if p < 0 { return; }
                let t1 = read_tsc();
                for i in 0..k { unsafe { core::ptr::write_volatile((p as u64 + i * 4096) as *mut u8, 1); } }
                let t2 = read_tsc();
                let _ = linux_syscall3(11, p as u64, k * 4096, 0);
                let t3 = read_tsc();
                FAULT_PHASES[0].fetch_add(t1 - t0, core::sync::atomic::Ordering::Relaxed);
                FAULT_PHASES[1].fetch_add(t2 - t1, core::sync::atomic::Ordering::Relaxed);
                FAULT_PHASES[2].fetch_add(t3 - t2, core::sync::atomic::Ordering::Relaxed);
                done_count += k;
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
        let mut one = u64::MAX;
        let mut phases_one = [0u64; 3];
        let fast0 = smp_number("fallos_sin_cerrojo_grande:", " ");
        let sd_one0 = smp_number("tlb_shootdowns:", " ");
        let (waits_one0, takes_one0) = (smp_number("cerrojo_grande:", " esperas "), smp_number("cerrojo_grande:", " tomas "));
        for _ in 0..3 {
            let _ = fault_phases();
            let t0 = read_tsc();
            scale_op(op, k);
            let t = read_tsc().saturating_sub(t0);
            let f = fault_phases();
            if t < one { one = t; phases_one = f; }
        }
        let fast_one = smp_number("fallos_sin_cerrojo_grande:", " ").saturating_sub(fast0);
        let sd_one = smp_number("tlb_shootdowns:", " ").saturating_sub(sd_one0) / 3;
        let waits_one = smp_number("cerrojo_grande:", " esperas ").saturating_sub(waits_one0) / 3;
        let takes_one = smp_number("cerrojo_grande:", " tomas ").saturating_sub(takes_one0) / 3;
        // Dos a la vez (mejor de 3): el hijo en la CPU 1 espera la señal de salida.
        let mut two = u64::MAX;
        let mut waits = 0u64;
        let mut phases_two = [0u64; 3];
        let mut stat_two = (0u64, 0u64);
        let mut fast_two = 0u64;
        let mut busy_two = [0u64; 4];
        let busy = || [smp_number("fallos_sin_cerrojo_grande:", " vma_ocupada "), smp_number("fallos_sin_cerrojo_grande:", " pte_ocupado "),
                           smp_number("fallos_sin_cerrojo_grande:", " reintentos "), smp_number("tlb_shootdowns:", " ")];
        for _ in 0..3 {
            if op.starts_with("fallos_hilos") {
                use core::sync::atomic::Ordering::SeqCst;
                // Dos hilos del MISMO proceso, uno por CPU.
                THREAD_K.store(k, SeqCst);
                THREAD_READY.store(0, SeqCst);
                THREAD_EXIT.store(0, SeqCst);
                if spawn_thread() <= 0 { println!("[ESCALA-FALLO] clone"); return 1; }
                while THREAD_READY.load(SeqCst) == 0 { let _ = sys_sched_yield(); }
                let e0 = smp_number("cerrojo_grande:", " esperas ");
                let r0 = smp_number("fallos_sin_cerrojo_grande:", " ");
                let o0 = busy();
                let _ = fault_phases();
                let t0 = read_tsc();
                THREAD_EXIT.store(1, SeqCst);
                scale_op(op, k);
                // CLONE_CHILD_CLEARTID: 0 cuando el hilo ya no usa su pila.
                while THREAD_TID.load(SeqCst) != 0 { core::hint::spin_loop(); }
                let t = read_tsc().saturating_sub(t0);
                let f = fault_phases();
                let e1 = smp_number("cerrojo_grande:", " esperas ");
                let r1 = smp_number("fallos_sin_cerrojo_grande:", " ");
                let o1 = busy();
                if t < two {
                    two = t; waits = e1.saturating_sub(e0); phases_two = f; fast_two = r1.saturating_sub(r0);
                    for i in 0..4 { busy_two[i] = o1[i].saturating_sub(o0[i]); }
                }
                continue;
            }
            let (mut sal, mut ready) = ([0i32; 2], [0i32; 2]);
            if sys_pipe(sal.as_mut_ptr()) != 0 || sys_pipe(ready.as_mut_ptr()) != 0 { println!("[ESCALA-FALLO] pipe"); return 1; }
            let child = sys_fork();
            if child == 0 {
                pin(1);
                let mut c = 0u8;
                let _ = sys_write(ready[1], &c, 1);
                let _ = sys_read(sal[0], &mut c, 1);
                scale_op(op, k);
                sys_exit(0);
            }
            if child < 0 { println!("[ESCALA-FALLO] fork"); return 1; }
            let mut c = 0u8;
            let _ = sys_read(ready[0], &mut c, 1);
            let e0 = smp_number("cerrojo_grande:", " esperas ");
            let (sr0, sa0) = (smp_number("intentos_sin_cerrojo_grande:", " "), smp_number("intentos_sin_cerrojo_grande:", " abortados "));
            let _ = fault_phases();
            let t0 = read_tsc();
            let _ = sys_write(sal[1], &c, 1);
            scale_op(op, k);
            let mut st = 0i32;
            let _ = sys_waitpid(child as i32, &mut st, 0);
            let t = read_tsc().saturating_sub(t0);
            let f = fault_phases();
            let e1 = smp_number("cerrojo_grande:", " esperas ");
            let (sr1, sa1) = (smp_number("intentos_sin_cerrojo_grande:", " "), smp_number("intentos_sin_cerrojo_grande:", " abortados "));
            for fd in [sal[0], sal[1], ready[0], ready[1]] { let _ = sys_close(fd); }
            if t < two { two = t; waits = e1.saturating_sub(e0); phases_two = f; stat_two = (sr1.saturating_sub(sr0), sa1.saturating_sub(sa0)); }
        }
        // Uno solo otra vez, después de los fork de la medida doble.
        let sd0 = smp_number("tlb_shootdowns:", " ");
        let tables = |c: &str| smp_number("tablas:", c);
        if op.starts_with("fallos") {
            println!("[ESCALA] {} tablas: marcos {} memfd {} shared_mmaps {} vmas {}", op,
                     tables(" marcos_rastreados "), tables(" paginas_memfd "), tables(" shared_mmaps "), tables(" vmas "));
        }
        let (es0, to0) = (smp_number("cerrojo_grande:", " esperas "), smp_number("cerrojo_grande:", " tomas "));
        let phases_after = if op.starts_with("fallos") {
            let _ = fault_phases();
            scale_op(op, k);
            fault_phases()
        } else { [0; 3] };
        let sd_after = smp_number("tlb_shootdowns:", " ").saturating_sub(sd0);
        let waits_after = smp_number("cerrojo_grande:", " esperas ").saturating_sub(es0);
        let takes_after = smp_number("cerrojo_grande:", " tomas ").saturating_sub(to0);
        let scale_x100 = 2 * one * 100 / two.max(1);
        println!("[ESCALA] {}: uno={} ciclos/op dos={} ciclos/op escala={}.{:02} esperas_cerrojo={}",
                 op, one / k, two / k, scale_x100 / 100, scale_x100 % 100, waits);
        if op.starts_with("stat") || op.starts_with("abrir_leer") {
            // Llamadas de la medida doble (2·k operaciones; abrir_leer son 3
            // llamadas cada una) resueltas sin el cerrojo grande y las que lo
            // intentaron y acabaron con él.
            let calls = if op.starts_with("abrir_leer") { 6 * k } else { 2 * k };
            println!("[ESCALA] {} dos: sin_cerrojo {} abortados {} de {}", op, stat_two.0, stat_two.1, calls);
        }
        if op.starts_with("fallos") {
            // Ciclos por página de cada fase (en el proceso de la CPU 0) y fallos
            // resueltos sin el cerrojo grande en las 3 rondas de «uno» (3·k páginas).
            println!("[ESCALA] {} por fase: mmap {}/{} tocar {}/{} munmap {}/{} (uno/dos); sin_cerrojo {} de {}",
                     op, phases_one[0] / k, phases_two[0] / k, phases_one[1] / k, phases_two[1] / k,
                     phases_one[2] / k, phases_two[2] / k, fast_one, 3 * k);
            if op.starts_with("fallos_hilos") {
                println!("[ESCALA] {} dos: sin_cerrojo {} de {} vma_ocupada {} pte_ocupado {} reintentos {} shootdowns {}",
                         op, fast_two, 2 * k, busy_two[0], busy_two[1], busy_two[2], busy_two[3]);
            }
            println!("[ESCALA] {} uno tras los fork: mmap {} tocar {} munmap {} shootdowns {} (antes {}) esperas {} ({}) tomas {} ({})",
                     op, phases_after[0] / k, phases_after[1] / k, phases_after[2] / k, sd_after, sd_one,
                     waits_after, waits_one, takes_after, takes_one);
        }
    }
    set_bkl_free(true);
    println!("[ESCALA] fin");
    0
}
