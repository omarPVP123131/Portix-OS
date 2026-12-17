//! [T-166] `/bin/init`: el pid 1 de Portix.
//!
//! El núcleo lo deja listo al arrancar (`kernel/src/main.rs`) y le reasigna los
//! huérfanos: cuando muere un proceso, sus hijos pasan a tener `ppid` 1
//! (`process::recoger_huerfanos`). Cada vez que uno de ellos termina, o llega ya
//! Zombie, el núcleo le manda SIGCHLD; init los recoge con `waitpid` para que
//! no queden Zombie.
//!
//! No escribe nada por la consola: corre en segundo plano mientras la consola
//! del núcleo o un programa están en primer plano, y una línea suya se colaría
//! en medio de su salida. Lo que hace se ve en `/proc/1/status` (SIGCHLD en
//! `SigCgt`), en que los huérfanos desaparecen y en que, mientras espera, no
//! gasta CPU (TEST 4999 y 5018).
#![no_std]
#![no_main]

use portix_rt::process::{install_handler, sigprocmask, waitpid, WNOHANG};
use portix_rt::syscall::{sys_rt_sigsuspend, SIGCHLD, SIG_BLOCK};

/// Bit de SIGCHLD en las máscaras de la ABI nativa (la señal N en el bit N).
const SIGCHLD_MASK: u64 = 1 << SIGCHLD;
/// Tamaño de la máscara que espera `rt_sigsuspend`.
const SIGSET_SIZE: usize = 8;
/// `waitpid(-1, …)`: cualquier hijo.
const ANY_CHILD: i32 = -1;

/// El manejador solo existe para que SIGCHLD interrumpa `rt_sigsuspend`: con la
/// acción por defecto (ignorar) el núcleo la descartaría sin despertar a init.
extern "C" fn on_child_exit(_signal: u64) {}

/// Recoge a todos los hijos que ya terminaron; no espera a los que siguen vivos.
fn reap_finished_children() {
    let mut status = 0i32;
    while waitpid(ANY_CHILD, &mut status, WNOHANG) > 0 {}
}

#[no_mangle]
pub extern "C" fn main(_argc: i32, _argv: *const *const u8, _envp: *const *const u8) -> i32 {
    if install_handler(SIGCHLD, on_child_exit).is_err() {
        return 1;
    }
    // SIGCHLD queda bloqueada fuera de `rt_sigsuspend`: si un hijo termina
    // entre la recogida y la espera, la señal queda pendiente y la espera
    // vuelve en el acto en vez de dormir con un Zombie sin recoger.
    let mut wait_mask = 0u64;
    if sigprocmask(SIG_BLOCK, Some(SIGCHLD_MASK), Some(&mut wait_mask)).is_err() {
        return 1;
    }
    wait_mask &= !SIGCHLD_MASK;
    loop {
        reap_finished_children();
        sys_rt_sigsuspend(&wait_mask as *const u64 as usize, SIGSET_SIZE);
    }
}
