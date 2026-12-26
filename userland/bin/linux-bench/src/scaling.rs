//! [2.2.0] Escalado con dos CPU (`linux-bench scale N`): la misma operación en un proceso
//! fijado a la CPU 0 y luego en dos a la vez (uno por CPU, o dos hilos del mismo proceso en
//! `failures_threads`).

use core::sync::atomic::{AtomicU32, AtomicU64, Ordering};

use linux_rt::println;
use linux_rt::sys::{self, call, call0, call6, pin_to_cpu};

use crate::read_tsc;
use crate::smp::smp_number;

/// Búfer de `scale` (op open_read; estático: cada proceso de `scale` es un fork).
static mut READ_BUF: [u8; 4096] = [0; 4096];

/// Hilo de `failures_threads`: comparte el espacio de direcciones con el proceso de la CPU 0 y
/// hace lo mismo (mmap, tocar, munmap) en la CPU 1.
#[repr(C, align(16))]
struct ThreadStack([u8; 64 * 1024]);
static mut THREAD_STACK: ThreadStack = ThreadStack([0; 64 * 1024]);
static THREAD_K: AtomicU64 = AtomicU64::new(0);
static THREAD_READY: AtomicU32 = AtomicU32::new(0);
static THREAD_EXIT: AtomicU32 = AtomicU32::new(0);
/// CLONE_CHILD_SETTID/CLEARTID: el núcleo la pone a 0 cuando el hilo ya salió.
static THREAD_TID: AtomicU32 = AtomicU32::new(0);

extern "C" fn thread_body() -> ! {
    pin_to_cpu(1);
    THREAD_READY.store(1, Ordering::SeqCst);
    while THREAD_EXIT.load(Ordering::SeqCst) == 0 {
        core::hint::spin_loop();
    }
    scale_op("fallos", THREAD_K.load(Ordering::SeqCst));
    sys::exit(0) // exit: sólo este hilo
}

/// Crea el hilo con `clone`: en el hijo, la pila nueva y `thread_body`, que nunca vuelve.
/// Devuelve el tid o un error negativo.
fn spawn_thread() -> i64 {
    // VM|FS|FILES|SIGHAND|THREAD|SYSVSEM|CHILD_CLEARTID|CHILD_SETTID
    const FLAGS: u64 = 0x100 | 0x200 | 0x400 | 0x800 | 0x10000 | 0x40000 | 0x200000 | 0x1000000;
    // SAFETY: sólo se calcula la dirección final de la pila, sin crear referencias.
    let top = unsafe { (core::ptr::addr_of_mut!(THREAD_STACK) as *mut u8).add(64 * 1024) } as u64;
    let ctid = THREAD_TID.as_ptr() as u64;
    let r: i64;
    // SAFETY: clone(2) con una pila nueva alineada a 16 que sólo usa el hilo: el hijo vuelve
    // con rax=0 en esa pila y salta a `thread_body`, que nunca vuelve; el padre sigue con el
    // tid en rax. `syscall` destruye rcx y r11.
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
            inout("rax") sys::CLONE as i64 => r, in("rdi") FLAGS, in("rsi") top, in("rdx") 0u64,
            in("r10") ctid, in("r8") 0u64,
            lateout("rcx") _, lateout("r11") _, options(nostack));
    }
    r
}

/// Ciclos de `fallos` en este proceso: mmap, tocar las páginas, munmap.
static FAULT_PHASES: [AtomicU64; 3] = [AtomicU64::new(0), AtomicU64::new(0), AtomicU64::new(0)];

pub(crate) fn fault_phases() -> [u64; 3] {
    let f = |i: usize| FAULT_PHASES[i].swap(0, Ordering::Relaxed);
    [f(0), f(1), f(2)]
}

/// Trabajo de CPU sin llamadas (op `cpu`): el FNV-1a de portix-bench.
#[inline(never)]
fn burn_fnv(iterations: u64, seed: u64) -> u64 {
    let mut h = 0xcbf29ce484222325u64 ^ seed;
    let mut i = 0u64;
    while i < iterations {
        h ^= i & 0xFF;
        h = h.wrapping_mul(0x100000001b3);
        i += 1;
    }
    core::hint::black_box(h)
}

/// Una ronda de la operación `op` de `scale` (n repeticiones).
pub(crate) fn scale_op(op: &str, n: u64) {
    const PATH: &[u8] = b"/bin/sh\0";
    match op {
        "cpu" => {
            core::hint::black_box(burn_fnv(n * 64, 7));
        }
        "getppid" | "getppid_with_lock" => {
            for _ in 0..n {
                core::hint::black_box(call0(sys::GETPPID));
            }
        }
        "stat" | "stat_with_lock" => {
            let mut st = [0u8; 256];
            for _ in 0..n {
                // SAFETY: `PATH` termina en 0 y `st` es mayor que un `struct stat` de Linux.
                core::hint::black_box(unsafe { call(sys::STAT, PATH.as_ptr() as u64, st.as_mut_ptr() as u64, 0) });
            }
        }
        // open + read de 4 KiB + close (tres syscalls por operación).
        "open_read" | "open_read_with_lock" => {
            // SAFETY: un solo hilo por proceso usa el búfer (los procesos de `scale` son fork).
            let buf = unsafe { &mut *core::ptr::addr_of_mut!(READ_BUF) };
            for _ in 0..n {
                let fd = sys::open(PATH, 0);
                if fd >= 0 {
                    core::hint::black_box(sys::read(fd as u64, buf));
                    sys::close(fd as u64);
                }
            }
        }
        "fallos" | "failures_with_lock" | "failures_threads" | "failures_threads_with_lock" => {
            // n páginas anónimas nuevas: mmap, tocar cada una (un fallo de página) y munmap.
            const BATCH: u64 = 256;
            let mut done_count = 0;
            while done_count < n {
                let k = BATCH.min(n - done_count);
                let t0 = read_tsc();
                // SAFETY: mmap anónimo sin dirección fija: no toca memoria del proceso.
                let p = unsafe { call6(sys::MMAP, 0, k * 4096, 3, 0x22, u64::MAX, 0) };
                if p < 0 {
                    return;
                }
                let t1 = read_tsc();
                for i in 0..k {
                    // SAFETY: la página `i` es del mapeo de lectura y escritura de arriba.
                    unsafe { core::ptr::write_volatile((p as u64 + i * 4096) as *mut u8, 1) };
                }
                let t2 = read_tsc();
                // SAFETY: deshace el mapeo de arriba, que nadie más usa.
                unsafe { call(sys::MUNMAP, p as u64, k * 4096, 0) };
                let t3 = read_tsc();
                FAULT_PHASES[0].fetch_add(t1 - t0, Ordering::Relaxed);
                FAULT_PHASES[1].fetch_add(t2 - t1, Ordering::Relaxed);
                FAULT_PHASES[2].fetch_add(t3 - t2, Ordering::Relaxed);
                done_count += k;
            }
        }
        _ => {}
    }
}

/// Activa o quita el camino sin el cerrojo grande (`/proc/sys/portix/bkl_free`).
pub(crate) fn set_bkl_free(on: bool) {
    let fd = sys::open(b"/proc/sys/portix/bkl_free\0", 1);
    if fd >= 0 {
        sys::write(fd as u64, if on { b"1" } else { b"0" });
        sys::close(fd as u64);
    }
}

fn close_all(fds: [i32; 4]) {
    for fd in fds {
        sys::close(fd as u64);
    }
}

/// [2.2.0] Escalado con dos CPU: la misma operación en un proceso fijado a la CPU 0 y luego en
/// dos procesos a la vez (uno por CPU). `escala` = cuántas veces más operaciones por segundo
/// hacen dos que uno (2,0 ideal; 1,0 = todo en serie, p. ej. por el cerrojo grande del
/// núcleo). `esperas` = veces que una CPU esperó el cerrojo grande durante la medida doble.
pub(crate) fn scalability(n: u64) -> i32 {
    // `failures_threads` al final: tras crear un hilo, el proceso cuenta como proceso con hilos
    // para el resto de su vida (el COW sin cerrojo grande ya no le vale).
    let ops: [(&str, u64); 11] = [("cpu", n), ("getppid", n), ("getppid_with_lock", n), ("stat", n / 4),
                                 ("stat_with_lock", n / 4), ("open_read", n / 16), ("open_read_with_lock", n / 16),
                                 ("fallos", n / 20), ("failures_with_lock", n / 20),
                                 ("failures_threads", n / 20), ("failures_threads_with_lock", n / 20)];
    pin_to_cpu(0);
    for (op, k) in ops {
        set_bkl_free(!op.ends_with("_con_cerrojo"));
        let k = k.max(1);
        scale_op(op, k / 10 + 1); // calentar
        // Uno solo (mejor de 3).
        let mut one = u64::MAX;
        let mut phases_one = [0u64; 3];
        let fast0 = smp_number("failures_without_big_lock:", " ");
        let sd_one0 = smp_number("tlb_shootdowns:", " ");
        let (waits_one0, takes_one0) = (smp_number("lock_big:", " esperas "), smp_number("lock_big:", " tomas "));
        for _ in 0..3 {
            let _ = fault_phases();
            let t0 = read_tsc();
            scale_op(op, k);
            let t = read_tsc().saturating_sub(t0);
            let f = fault_phases();
            if t < one {
                one = t;
                phases_one = f;
            }
        }
        let fast_one = smp_number("failures_without_big_lock:", " ").saturating_sub(fast0);
        let sd_one = smp_number("tlb_shootdowns:", " ").saturating_sub(sd_one0) / 3;
        let waits_one = smp_number("lock_big:", " esperas ").saturating_sub(waits_one0) / 3;
        let takes_one = smp_number("lock_big:", " tomas ").saturating_sub(takes_one0) / 3;
        // Dos a la vez (mejor de 3): el hijo en la CPU 1 espera la señal de salida.
        let mut two = u64::MAX;
        let mut waits = 0u64;
        let mut phases_two = [0u64; 3];
        let mut stat_two = (0u64, 0u64);
        let mut fast_two = 0u64;
        let mut busy_two = [0u64; 4];
        let busy = || [smp_number("failures_without_big_lock:", " vma_occupied "), smp_number("failures_without_big_lock:", " pte_occupied "),
                       smp_number("failures_without_big_lock:", " reintentos "), smp_number("tlb_shootdowns:", " ")];
        for _ in 0..3 {
            if op.starts_with("failures_threads") {
                // Dos hilos del MISMO proceso, uno por CPU.
                THREAD_K.store(k, Ordering::SeqCst);
                THREAD_READY.store(0, Ordering::SeqCst);
                THREAD_EXIT.store(0, Ordering::SeqCst);
                if spawn_thread() <= 0 {
                    println!("[SCALE-FAILURE] clone");
                    return 1;
                }
                while THREAD_READY.load(Ordering::SeqCst) == 0 {
                    sys::sched_yield();
                }
                let e0 = smp_number("lock_big:", " esperas ");
                let r0 = smp_number("failures_without_big_lock:", " ");
                let o0 = busy();
                let _ = fault_phases();
                let t0 = read_tsc();
                THREAD_EXIT.store(1, Ordering::SeqCst);
                scale_op(op, k);
                // CLONE_CHILD_CLEARTID: 0 cuando el hilo ya no usa su pila.
                while THREAD_TID.load(Ordering::SeqCst) != 0 {
                    core::hint::spin_loop();
                }
                let t = read_tsc().saturating_sub(t0);
                let f = fault_phases();
                let e1 = smp_number("lock_big:", " esperas ");
                let r1 = smp_number("failures_without_big_lock:", " ");
                let o1 = busy();
                if t < two {
                    two = t;
                    waits = e1.saturating_sub(e0);
                    phases_two = f;
                    fast_two = r1.saturating_sub(r0);
                    for i in 0..4 {
                        busy_two[i] = o1[i].saturating_sub(o0[i]);
                    }
                }
                continue;
            }
            let (mut go, mut ready) = ([0i32; 2], [0i32; 2]);
            if sys::pipe(&mut go) != 0 || sys::pipe(&mut ready) != 0 {
                println!("[SCALE-FAILURE] pipe");
                return 1;
            }
            let child = sys::fork();
            if child == 0 {
                pin_to_cpu(1);
                let mut c = [0u8; 1];
                sys::write(ready[1] as u64, &c);
                sys::read(go[0] as u64, &mut c);
                scale_op(op, k);
                sys::exit_group(0);
            }
            if child < 0 {
                println!("[SCALE-FAILURE] fork");
                return 1;
            }
            let mut c = [0u8; 1];
            sys::read(ready[0] as u64, &mut c);
            let e0 = smp_number("lock_big:", " esperas ");
            let (sr0, sa0) = (smp_number("attempts_without_big_lock:", " "), smp_number("attempts_without_big_lock:", " abortados "));
            let _ = fault_phases();
            let t0 = read_tsc();
            sys::write(go[1] as u64, &c);
            scale_op(op, k);
            let mut st = 0i32;
            sys::wait4(child, &mut st, 0, None);
            let t = read_tsc().saturating_sub(t0);
            let f = fault_phases();
            let e1 = smp_number("lock_big:", " esperas ");
            let (sr1, sa1) = (smp_number("attempts_without_big_lock:", " "), smp_number("attempts_without_big_lock:", " abortados "));
            close_all([go[0], go[1], ready[0], ready[1]]);
            if t < two {
                two = t;
                waits = e1.saturating_sub(e0);
                phases_two = f;
                stat_two = (sr1.saturating_sub(sr0), sa1.saturating_sub(sa0));
            }
        }
        // Uno solo otra vez, después de los fork de la medida doble.
        let sd0 = smp_number("tlb_shootdowns:", " ");
        let tables = |c: &str| smp_number("tablas:", c);
        // [T-074] El renombre a ingles dejo `starts_with("fallos")` sin matchear
        // `failures_*`: la linea con vma_occupied/pte_ocupado/reintentos (la
        // evidencia del criterio de T-074) dejaba de imprimirse.
        if op.starts_with("fallos") || op.starts_with("failures") {
            println!("[SCALE] {} tablas: marcos {} memfd {} shared_mmaps {} vmas {}", op,
                     tables(" frames_traced "), tables(" pages_memfd "), tables(" shared_mmaps "), tables(" vmas "));
        }
        let (es0, to0) = (smp_number("lock_big:", " esperas "), smp_number("lock_big:", " tomas "));
        let phases_after = if op.starts_with("fallos") || op.starts_with("failures") {
            let _ = fault_phases();
            scale_op(op, k);
            fault_phases()
        } else {
            [0; 3]
        };
        let sd_after = smp_number("tlb_shootdowns:", " ").saturating_sub(sd0);
        let waits_after = smp_number("lock_big:", " esperas ").saturating_sub(es0);
        let takes_after = smp_number("lock_big:", " tomas ").saturating_sub(to0);
        let scale_x100 = 2 * one * 100 / two.max(1);
        println!("[SCALE] {}: uno={} ciclos/op dos={} ciclos/op escala={}.{:02} waits_lock={}",
                 op, one / k, two / k, scale_x100 / 100, scale_x100 % 100, waits);
        if op.starts_with("stat") || op.starts_with("open_read") {
            // Llamadas de la medida doble (2·k operaciones; open_read son 3 llamadas cada una)
            // resueltas sin el cerrojo grande y las que lo intentaron y acabaron con él.
            let calls = if op.starts_with("open_read") { 6 * k } else { 2 * k };
            println!("[SCALE] {} dos: without_lock {} abortados {} de {}", op, stat_two.0, stat_two.1, calls);
        }
        if op.starts_with("fallos") || op.starts_with("failures") {
            // Ciclos por página de cada fase (en el proceso de la CPU 0) y fallos resueltos sin
            // el cerrojo grande en las 3 rondas de «uno» (3·k páginas).
            println!("[SCALE] {} por fase: mmap {}/{} tocar {}/{} munmap {}/{} (uno/dos); without_lock {} de {}",
                     op, phases_one[0] / k, phases_two[0] / k, phases_one[1] / k, phases_two[1] / k,
                     phases_one[2] / k, phases_two[2] / k, fast_one, 3 * k);
            if op.starts_with("failures_threads") {
                println!("[SCALE] {} dos: without_lock {} de {} vma_occupied {} pte_occupied {} reintentos {} shootdowns {}",
                         op, fast_two, 2 * k, busy_two[0], busy_two[1], busy_two[2], busy_two[3]);
            }
            println!("[SCALE] {} uno tras los fork: mmap {} tocar {} munmap {} shootdowns {} (antes {}) esperas {} ({}) tomas {} ({})",
                     op, phases_after[0] / k, phases_after[1] / k, phases_after[2] / k, sd_after, sd_one,
                     waits_after, waits_one, takes_after, takes_one);
        }
    }
    set_bkl_free(true);
    println!("[SCALE] fin");
    0
}
