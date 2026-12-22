//! [2.2.0] fork con memoria anónima: `linux-bench scale N munmap` y `linux-bench scale N fork`.

use linux_rt::println;
use linux_rt::sys::{self, call, call6, pin_to_cpu};

use crate::read_tsc;
use crate::scaling::{fault_phases, scale_op, set_bkl_free};
use crate::smp::smp_number;

/// fork + _exit + wait4 (mejor de 3): crece con lo que el padre recorre.
fn fork_exit_best() -> u64 {
    let mut best = u64::MAX;
    for _ in 0..3 {
        let t0 = read_tsc();
        let child = sys::fork();
        if child == 0 {
            sys::exit_group(0);
        }
        let mut st = 0i32;
        sys::wait4(child, &mut st, 0, None);
        best = best.min(read_tsc().saturating_sub(t0));
    }
    best
}

/// Lee exactamente `buf.len()` bytes de `fd` (menos si se cierra antes); devuelve cuántos.
fn read_full(fd: i32, buf: &mut [u8]) -> usize {
    let mut n = 0usize;
    while n < buf.len() {
        let r = sys::read(fd as u64, &mut buf[n..]);
        if r <= 0 {
            break;
        }
        n += r as usize;
    }
    n
}

fn close_all(fds: [i32; 4]) {
    for fd in fds {
        sys::close(fd as u64);
    }
}

/// [2.2.0] Diagnóstico: ¿un fork + exit encarece el munmap del padre? `fallos` (mmap, tocar,
/// munmap) antes y después de 3 hijos que salen ya.
pub(crate) fn munmap_after_fork(n: u64) -> i32 {
    let round = |label: &str, k: u64| {
        let _ = fault_phases();
        scale_op("fallos", k);
        let f = fault_phases();
        println!("[ESCALA] munmap {}: mmap {} tocar {} munmap {} ciclos/pagina", label, f[0] / k, f[1] / k, f[2] / k);
    };
    let k = (n / 20).max(256);
    let f0 = fork_exit_best();
    round("antes", k);
    round("antes otra vez", k);
    let f1 = fork_exit_best();
    round("tras 3 fork", k);
    round("larga", k * 10);
    let f2 = fork_exit_best();
    println!("[ESCALA] munmap fork+exit: {} ciclos al empezar, {} tras {} paginas, {} tras {}",
             f0, f1, 2 * k, f2, 13 * k);
    println!("[ESCALA] fin");
    0
}

/// [2.2.0] fork de un proceso con memoria anónima ya tocada (mmap privado y brk): fork + _exit
/// + wait4, lo que cuesta escribir cada página con el hijo vivo (copia diferida: el padre
/// copia) y tras salir el hijo (el padre vuelve a ser el único dueño), y si cada uno ve SOLO
/// lo suyo.
pub(crate) fn fork_cow(n: u64) -> i32 {
    let mut failures = 0u32;
    for &mib in &[1u64, 16, 64] {
        let pages = mib * 256;
        if pages * 4096 > n * 4096 * 4 && mib > 1 {
            continue;
        }
        let pm = pages * 3 / 4; // 3/4 en mmap, 1/4 en brk
        let pb = pages - pm;
        // SAFETY: mmap anónimo sin dirección fija y brk: no tocan memoria del proceso en uso.
        let m = unsafe { call6(sys::MMAP, 0, pm * 4096, 3, 0x22, u64::MAX, 0) };
        if m < 0 {
            println!("[ESCALA-FALLO] bifurcar mmap {} MiB", mib);
            return 1;
        }
        // SAFETY: la de arriba.
        let b0 = unsafe { call(sys::BRK, 0, 0, 0) } as u64;
        let b0 = (b0 + 4095) & !4095;
        // SAFETY: la de arriba (sólo crece el montículo de `brk`, que nada más usa).
        let b1 = unsafe { call(sys::BRK, b0 + pb * 4096, 0, 0) } as u64;
        if b1 < b0 + pb * 4096 {
            println!("[ESCALA-FALLO] bifurcar brk {} MiB", mib);
            // SAFETY: deshace el mapeo de arriba, que nadie más usa.
            unsafe { call(sys::MUNMAP, m as u64, pm * 4096, 0) };
            return 1;
        }
        let page = |i: u64| -> *mut u64 {
            if i < pm { (m as u64 + i * 4096) as *mut u64 } else { (b0 + (i - pm) * 4096) as *mut u64 }
        };
        // SAFETY (write/check): `page(i)` para i < pages es una página del mapeo o del brk de
        // arriba, de lectura y escritura y de este proceso.
        let write = |mark: u64| {
            for i in 0..pages {
                // SAFETY: ver arriba.
                unsafe { core::ptr::write_volatile(page(i), mark ^ i) };
            }
        };
        let check = |mark: u64| -> u64 {
            // SAFETY: ver arriba.
            (0..pages).filter(|&i| unsafe { core::ptr::read_volatile(page(i)) } != mark ^ i).count() as u64
        };
        write(0xA000);
        let fork_exit = fork_exit_best();
        // Con el hijo vivo: el padre escribe (copia), el hijo comprueba que ve lo de antes del
        // fork, escribe lo suyo y sale; el padre no debe verlo.
        let (mut there, mut back) = ([0i32; 2], [0i32; 2]);
        if sys::pipe(&mut there) != 0 || sys::pipe(&mut back) != 0 {
            println!("[ESCALA-FALLO] pipe");
            return 1;
        }
        let fast0 = smp_number("cow_sin_cerrojo_grande:", " ");
        let t0 = read_tsc();
        let child = sys::fork();
        if child == 0 {
            let mut c = [0u8; 1];
            sys::read(there[0] as u64, &mut c);
            let bad = check(0xA000);
            write(0xC000);
            let r = if bad == 0 && check(0xC000) == 0 { 1u8 } else { 2u8 };
            sys::write(back[1] as u64, &[r]);
            sys::exit_group(0);
        }
        if child < 0 {
            println!("[ESCALA-FALLO] fork");
            return 1;
        }
        let t1 = read_tsc();
        write(0xB000);
        let t2 = read_tsc();
        let fast = smp_number("cow_sin_cerrojo_grande:", " ").saturating_sub(fast0);
        let mut c = [0u8; 1];
        sys::write(there[1] as u64, &c);
        sys::read(back[0] as u64, &mut c);
        let mut st = 0i32;
        sys::wait4(child, &mut st, 0, None);
        let bad_parent = check(0xB000);
        close_all([there[0], there[1], back[0], back[1]]);
        // Tras salir el hijo: el padre vuelve a ser el único dueño.
        let child = sys::fork();
        if child == 0 {
            sys::exit_group(0);
        }
        sys::wait4(child, &mut st, 0, None);
        let t3 = read_tsc();
        write(0xD000);
        let t4 = read_tsc();
        let bad_final = check(0xD000);
        let correct = c[0] == 1 && bad_parent == 0 && bad_final == 0;
        if !correct {
            failures += 1;
        }
        println!("[ESCALA] bifurcar {} MiB: fork+exit {} ciclos; fork con hijo vivo {} ciclos; escribir con hijo vivo {} ciclos/pagina ({} de {} sin cerrojo grande); escribir tras salir {} ciclos/pagina; {}",
                 mib, fork_exit, t1 - t0, (t2 - t1) / pages, fast, pages, (t4 - t3) / pages,
                 if correct { "cada uno ve lo suyo" } else { "MEZCLA DE DATOS" });
        if mib == 16 {
            // [2.2.0] Los dos escriben A LA VEZ, cada uno en su CPU, con el fallo COW sin
            // cerrojo grande y con él (`bkl_free`): con el cerrojo, los fallos de los dos
            // procesos se turnan.
            for lockless in [true, false] {
                set_bkl_free(lockless);
                pin_to_cpu(0);
                write(0xE000);
                let (mut ready, mut go) = ([0i32; 2], [0i32; 2]);
                if sys::pipe(&mut ready) != 0 || sys::pipe(&mut go) != 0 {
                    println!("[ESCALA-FALLO] pipe");
                    return 1;
                }
                let child = sys::fork();
                if child == 0 {
                    pin_to_cpu(1);
                    let mut c = [1u8; 1];
                    sys::write(ready[1] as u64, &c);
                    sys::read(go[0] as u64, &mut c);
                    let t = read_tsc();
                    write(0xF000);
                    let t_end = read_tsc();
                    let ok = check(0xF000) == 0;
                    // Inicio y fin del hijo (TSC común a las CPU) para medir cuánto se solapó
                    // con el del padre.
                    let mut b = [0u8; 16];
                    b[..8].copy_from_slice(&(if ok { t } else { u64::MAX }).to_ne_bytes());
                    b[8..].copy_from_slice(&t_end.to_ne_bytes());
                    sys::write(ready[1] as u64, &b);
                    sys::exit_group(0);
                }
                if child < 0 {
                    println!("[ESCALA-FALLO] fork");
                    return 1;
                }
                let mut c = [0u8; 1];
                sys::read(ready[0] as u64, &mut c);
                sys::write(go[1] as u64, &c);
                let t = read_tsc();
                write(0xE100);
                let t_end_parent = read_tsc();
                let dt_parent = (t_end_parent - t) / pages;
                let mut b = [0u8; 16];
                let nread = read_full(ready[0], &mut b);
                let mut st = 0i32;
                sys::wait4(child, &mut st, 0, None);
                close_all([ready[0], ready[1], go[0], go[1]]);
                let mut w = [0u8; 8];
                w.copy_from_slice(&b[..8]);
                let t_child = u64::from_ne_bytes(w);
                w.copy_from_slice(&b[8..]);
                let t_end_child = u64::from_ne_bytes(w);
                let ok = nread == 16 && t_child != u64::MAX && check(0xE100) == 0;
                if !ok {
                    failures += 1;
                }
                let dt_child = if ok { t_end_child.saturating_sub(t_child) / pages } else { 0 };
                // Solape: tramo común de los dos intervalos frente al más corto.
                let common = t_end_parent.min(t_end_child).saturating_sub(t.max(t_child));
                let shortest = (t_end_parent - t).min(t_end_child.saturating_sub(t_child)).max(1);
                let overlap = if ok { common * 100 / shortest } else { 0 };
                println!("[ESCALA] bifurcar a la vez {} MiB {}: padre {} hijo {} ciclos/pagina, solapados {}%; {}",
                         mib, if lockless { "sin cerrojo grande" } else { "con cerrojo grande" },
                         dt_parent, dt_child, overlap,
                         if ok { "cada uno ve lo suyo" } else { "MEZCLA DE DATOS" });
            }
            set_bkl_free(true);
        }
        if mib == 1 {
            // Semántica de las páginas compartidas con COW, en el hijo: MADV_DONTNEED lee
            // ceros, mprotect(PROT_READ) y vuelta a escribir copia, y lo que escribe el núcleo
            // (read de una tubería) también copia. El padre no debe ver nada de eso.
            let child = sys::fork();
            if child == 0 {
                sys::exit_group(cow_semantics_child(&page));
            }
            let mut st = 0i32;
            sys::wait4(child, &mut st, 0, None);
            // SAFETY: páginas 0..3 del mapeo de arriba (pm >= 192).
            let parent_ok = (0..3).all(|i| unsafe { core::ptr::read_volatile(page(i)) } == 0xD000 ^ i);
            let child_ok = (st >> 8) & 0xff == 0 && st & 0x7f == 0;
            println!("[ESCALA] bifurcar semantica: madvise, mprotect y escritura del nucleo {}",
                     if parent_ok && child_ok { "correctos" } else { "INCORRECTOS" });
            if !(parent_ok && child_ok) {
                println!("[ESCALA-FALLO] bifurcar semantica: estado hijo {:#x} padre {}", st, parent_ok);
                failures += 1;
            }
        }
        // SAFETY: deshace el mapeo y el brk de arriba, que ya nadie usa.
        unsafe {
            call(sys::MUNMAP, m as u64, pm * 4096, 0);
            call(sys::BRK, b0, 0, 0);
        }
    }
    if failures > 0 {
        println!("[ESCALA-FALLO] bifurcar: {} tamaños con datos mezclados", failures);
    }
    println!("[ESCALA] fin");
    if failures > 0 { 1 } else { 0 }
}

/// El hijo de la prueba de semántica COW: 0 si las tres cosas salen bien, 10 + bits si no.
fn cow_semantics_child(page: &dyn Fn(u64) -> *mut u64) -> i32 {
    const MADV_DONTNEED: u64 = 4;
    let mut ok = 0u8;
    // SAFETY: páginas 0..3 del mapeo anónimo privado del padre (copiado en este hijo); madvise
    // y mprotect sólo cambian ese mapeo y el hijo no guarda referencias a él.
    unsafe {
        call(sys::MADVISE, page(0) as u64, 4096, MADV_DONTNEED);
        if core::ptr::read_volatile(page(0)) == 0 {
            ok |= 1;
        }
        call(sys::MPROTECT, page(1) as u64, 4096, 1);
        call(sys::MPROTECT, page(1) as u64, 4096, 3);
        core::ptr::write_volatile(page(1), 0x77);
        if core::ptr::read_volatile(page(1)) == 0x77 {
            ok |= 2;
        }
    }
    let mut t = [0i32; 2];
    if sys::pipe(&mut t) == 0 {
        sys::write(t[1] as u64, &0x5555u64.to_ne_bytes());
        // SAFETY: la página 2 es de lectura y escritura y de este proceso (8 bytes alineados).
        let r = unsafe { call(sys::READ, t[0] as u64, page(2) as u64, 8) };
        // SAFETY: la de arriba.
        if r == 8 && unsafe { core::ptr::read_volatile(page(2)) } == 0x5555 {
            ok |= 4;
        }
        sys::close(t[0] as u64);
        sys::close(t[1] as u64);
    }
    if ok == 7 { 0 } else { 10 + ok as i32 }
}
