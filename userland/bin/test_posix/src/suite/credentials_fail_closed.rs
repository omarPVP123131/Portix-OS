//! [T-153/T-157, RFC-0004 etapa A] TEST 5037: credenciales que fallan
//! cerrado y permisos de `setpriority`/`getpriority` por pid, pgid y uid.
//!
//! - **T-153:** la puerta de carga de módulos (`can_load_modules`, euid 0)
//!   debe denegar a quien no es root *antes* de mirar la imagen: un hijo con
//!   uid 1001 recibe -EPERM de `init_module` con una imagen diminuta,
//!   mientras que root llega hasta -ENOEXEC (imagen menor que la cabecera
//!   ELF). En el núcleo, el defecto de identidad sin proceso ya no es root
//!   (u32::MAX en uid/gid/euid/egid y grupos), así que ningún contexto sin
//!   proceso pasa una comprobación de privilegios; desde userland la
//!   evidencia alcanzable es esta puerta, que consume `current_euid`.
//! - **T-157:** con dos usuarios (root y 1001) el hijo de 1001 no puede
//!   bajar el nice del proceso de root (-EPERM) ni bajar el de otro proceso
//!   de su mismo usuario (eso sigue siendo de root), pero sí puede subir el
//!   nice de su compañero (-0) y root puede fijar el nice de cualquiera.
//!   Además `getpriority` resuelve `which` de verdad: PRIO_USER casa por
//!   uid real/efectivo y PRIO_PGRP por pgid, devolviendo el menor nice
//!   entre los procesos que casan, con `who == 0` resolviendo al llamador.

use crate::*;

pub(crate) fn run() {
    use portix_rt::syscall as sc;

    const PRIO_PROCESS: i32 = 0;
    const PRIO_PGRP: i32 = 1;
    const PRIO_USER: i32 = 2;

    fn wait_park(fd: i32) -> ! {
        let mut b = [0u8; 1];
        loop {
            if sc::sys_read(fd, b.as_mut_ptr(), 1) == 0 {
                sc::sys_exit(0);
            }
        }
    }

    fn read_exact(fd: i32, buf: &mut [u8]) -> bool {
        let mut got = 0usize;
        while got < buf.len() {
            let n = sc::sys_read(fd, buf[got..].as_mut_ptr(), buf.len() - got);
            if n <= 0 {
                return false;
            }
            got += n as usize;
        }
        true
    }

    let mut f: u32 = 0;
    let self_pid = sc::sys_getpid();
    let img = [0u8; 16];

    // Root sí pasa la puerta de módulos y la imagen diminuta muere en
    // -ENOEXEC (-8), no en -EPERM (-1): la denegación va antes de mirar.
    if sc::sys_init_module(img.as_ptr(), img.len(), b"x\0".as_ptr()) != -8 {
        f |= 1;
    }
    let nice_before = sc::sys_getpriority(PRIO_PROCESS, 0);

    // Tubos: blockp (aparcar A/C/B hasta el kill final), gop (orden de
    // salida para B), ready (un byte por hijo), resp (resultados de B).
    let mut blockp = [-1i32; 2];
    let mut gop = [-1i32; 2];
    let mut ready = [-1i32; 2];
    let mut resp = [-1i32; 2];
    let _ = sc::sys_pipe(blockp.as_mut_ptr());
    let _ = sc::sys_pipe(gop.as_mut_ptr());
    let _ = sc::sys_pipe(ready.as_mut_ptr());
    let _ = sc::sys_pipe(resp.as_mut_ptr());

    // Hijo A: uid 1001, nice 12, grupo propio (pgid = su pid); aparca.
    let pid_a = sc::sys_fork();
    if pid_a == 0 {
        let _ = sc::sys_close(blockp[1]);
        let _ = sc::sys_close(gop[0]);
        let _ = sc::sys_close(gop[1]);
        let _ = sc::sys_close(ready[0]);
        let _ = sc::sys_close(resp[0]);
        let _ = sc::sys_close(resp[1]);
        let _ = portix_rt::setresuid(1001, 1001, 1001);
        let _ = sc::sys_setpgid(0, 0);
        let _ = sc::sys_setpriority(PRIO_PROCESS, 0, 12);
        let _ = sc::sys_write(ready[1], b"R".as_ptr(), 1);
        let _ = sc::sys_close(ready[1]);
        wait_park(blockp[0]);
    }

    // Hijo B: uid 1001, nice 6; espera la orden, se une al grupo de A y
    // ejecuta su matriz de permisos; aparca tras entregar los resultados.
    let pid_b = if pid_a > 0 { sc::sys_fork() } else { -1 };
    if pid_b == 0 {
        let _ = sc::sys_close(blockp[1]);
        let _ = sc::sys_close(gop[1]);
        let _ = sc::sys_close(ready[0]);
        let _ = sc::sys_close(resp[0]);
        let _ = portix_rt::setresuid(1001, 1001, 1001);
        let _ = sc::sys_setpriority(PRIO_PROCESS, 0, 6);
        let _ = sc::sys_write(ready[1], b"R".as_ptr(), 1);
        let _ = sc::sys_close(ready[1]);
        let mut go = [0u8; 1];
        if !read_exact(gop[0], &mut go) {
            sc::sys_exit(251);
        }
        let _ = sc::sys_setpgid(0, pid_a as u64);
        let user0 = sc::sys_getpriority(PRIO_USER, 0);
        let pgrp0 = sc::sys_getpriority(PRIO_PGRP, 0);
        let pgrp_explicit = sc::sys_getpriority(PRIO_PGRP, pid_a as u64);
        let cross = sc::sys_setpriority(PRIO_PROCESS, self_pid, 7);
        let raise = sc::sys_setpriority(PRIO_PROCESS, pid_a as u64, 15);
        let lower = sc::sys_setpriority(PRIO_PROCESS, pid_a as u64, 4);
        let module = sc::sys_init_module(img.as_ptr(), img.len(), b"x\0".as_ptr());
        let mut out = [0u8; 28];
        for (i, v) in [user0, pgrp0, pgrp_explicit, cross, raise, lower, module as i32].iter().enumerate() {
            out[i * 4..i * 4 + 4].copy_from_slice(&v.to_le_bytes());
        }
        let _ = sc::sys_write(resp[1], out.as_ptr(), out.len());
        let _ = sc::sys_close(resp[1]);
        wait_park(blockp[0]);
    }

    // Hijo C: sigue siendo root, nice 10; aparca.
    let pid_c = if pid_b > 0 { sc::sys_fork() } else { -1 };
    if pid_c == 0 {
        let _ = sc::sys_close(blockp[1]);
        let _ = sc::sys_close(gop[0]);
        let _ = sc::sys_close(gop[1]);
        let _ = sc::sys_close(ready[0]);
        let _ = sc::sys_close(resp[0]);
        let _ = sc::sys_close(resp[1]);
        let _ = sc::sys_setpriority(PRIO_PROCESS, 0, 10);
        let _ = sc::sys_write(ready[1], b"R".as_ptr(), 1);
        let _ = sc::sys_close(ready[1]);
        wait_park(blockp[0]);
    }

    if pid_a <= 0 || pid_b <= 0 || pid_c <= 0 {
        f |= 2;
    } else {
        // El padre no escribe en ready/resp: sin su copia del extremo de
        // escritura, la lectura ve EOF si un hijo muere sin avisar.
        let _ = sc::sys_close(ready[1]);
        let _ = sc::sys_close(resp[1]);
        let mut rbuf = [0u8; 3];
        if !read_exact(ready[0], &mut rbuf) {
            f |= 2;
        }

        // PRIO_USER con uid explícito: casa A(12) y B(6); manda el menor.
        if sc::sys_getpriority(PRIO_USER, 1001) != 6 {
            f |= 8;
        }
        // Root fija el nice de C y lo restaura.
        if sc::sys_setpriority(PRIO_PROCESS, pid_c as u64, 3) != 0
            || sc::sys_getpriority(PRIO_PROCESS, pid_c as u64) != 3
            || sc::sys_setpriority(PRIO_PROCESS, pid_c as u64, 10) != 0 {
            f |= 32;
        }
        // -ESRCH y -EINVAL se conservan con la semántica nueva.
        if sc::sys_getpriority(PRIO_PROCESS, 999_999) != -3
            || sc::sys_setpriority(PRIO_PROCESS, 999_999, 5) != -3
            || sc::sys_getpriority(3, 0) != -22
            || sc::sys_setpriority(-1, 0, 5) != -22 {
            f |= 64;
        }

        // Orden de salida para B: ya puede unirse al grupo de A.
        let _ = sc::sys_write(gop[1], b"G".as_ptr(), 1);
        let mut rres = [0u8; 28];
        if !read_exact(resp[0], &mut rres) {
            f |= 128;
        } else {
            let val = |i: usize| {
                let mut a = [0u8; 4];
                a.copy_from_slice(&rres[i * 4..i * 4 + 4]);
                i32::from_le_bytes(a)
            };
            if val(0) != 6 {
                f |= 256; // PRIO_USER who=0 = euid del llamador
            }
            if val(1) != 6 {
                f |= 512; // PRIO_PGRP who=0 = pgid del llamador
            }
            if val(2) != 6 {
                f |= 1024; // PRIO_PGRP con pgid explícito
            }
            if val(3) != -1 {
                f |= 2048; // otro usuario (root): -EPERM
            }
            if val(4) != 0 {
                f |= 4096; // mismo usuario, subir el nice: permitido
            }
            if val(5) != -1 {
                f |= 8192; // bajar el nice sin root: -EPERM
            }
            if val(6) != -1 {
                f |= 16384; // sin root no hay módulos: -EPERM
            }
        }

        // B ya está en el grupo de A, y el intento contra el padre no lo tocó.
        if sc::sys_getpgid(pid_a as u64) != pid_a || sc::sys_getpgid(pid_b as u64) != pid_a {
            f |= 4;
        }
        if sc::sys_getpriority(PRIO_PROCESS, 0) != nice_before {
            f |= 32768;
        }
        if sc::sys_getpriority(PRIO_PROCESS, pid_a as u64) != 15 {
            f |= 65536;
        }
    }

    // Limpieza: los tres hijos aparcan en blockp; mueren por SIGKILL.
    let mut status: i32 = 0;
    for pid in [pid_a, pid_b, pid_c] {
        if pid > 0 {
            let _ = sc::sys_kill(pid as i32, 9);
            if sc::sys_waitpid(pid as i32, &mut status, 0) != pid {
                f |= 131072;
            }
        }
    }

    if f == 0 {
        println!("[TEST 5037] credenciales que fallan cerrado y permisos de prioridad por pid/pgid/uid: init_module sin root da EPERM antes de mirar la imagen y con root llega a ENOEXEC; el hijo de uid 1001 no toca al proceso de root ni baja el nice del suyo pero si lo sube, root si puede con cualquiera, y getpriority resuelve PRIO_USER/PRIO_PGRP con el menor nice entre los que casan (who=0 es el llamador)");
    } else {
        println!("[TEST 5037] FAIL: f={:#x} (1 root no dio ENOEXEC, 2 fork/ready, 4 pgid incorrecto, 8 PRIO_USER padre != 6, 16 reservado, 32 root sobre C, 64 ESRCH/EINVAL, 128 sin resultados de B, 256 B PRIO_USER(0) != 6, 512 B PRIO_PGRP(0) != 6, 1024 B PRIO_PGRP(pgid) != 6, 2048 B contra root != EPERM, 4096 B subir nice != 0, 8192 B bajar nice != EPERM, 16384 B modulo != EPERM, 32768 el padre cambio de nice, 65536 A no quedo en 15, 131072 waitpid)", f);
    }
}
