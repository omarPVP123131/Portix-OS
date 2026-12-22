//! Tuberías entre CPU.
//!
//! Separado de `main.rs` sin cambios en el código (T-269). El escalado con dos CPU (`scale`)
//! está en `linux-bench` desde T-283.

use super::*;

/// [2.2.0] `portix-bench pipe N [cross]`: N idas y vueltas de 1 byte
/// entre dos procesos por dos tuberías (como `tuberia_ida_vuelta` de
/// px-bench). Para el perfil con KVM (`scripts/kvm_profile.py`), que reparte las
/// salidas de la VM entre las N vueltas; imprime ciclos TSC, no tiempo.
/// `cross`: el padre fijado a la CPU 0 y el hijo a la 1, el caso en que cada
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
