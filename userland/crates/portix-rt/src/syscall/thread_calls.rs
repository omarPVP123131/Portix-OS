//! [T-283, RFC-0005] `clone`, `wait4` y la salida de un hilo por la puerta nativa.
//!
//! Hasta T-283 los programas nativos que creaban hilos o pedían el `struct rusage` de un hijo
//! usaban las llamadas de Linux (56, 61, 60) por `syscall`, y cruzaban la frontera. El núcleo
//! las da en la tabla nativa con los números 355, 356 y 357 y la misma semántica.

use super::*;

/// `clone` sin pila nueva (como `fork`, con las banderas `CLONE_*` de Linux): el hijo vuelve
/// de aquí con 0 sobre una copia de esta pila. Para un hilo con pila propia, [`clone_thread`].
pub fn sys_clone(flags: u64, ptid: *mut i32, ctid: *mut i32, tls: u64) -> i64 {
    // SAFETY: sin pila nueva el hijo sigue en una copia de la pila del padre, así que volver
    // de esta función en los dos es seguro; `ptid`/`ctid` los escribe el núcleo si las banderas
    // lo piden (el llamador da punteros válidos o null).
    unsafe { syscall!(SYS_CLONE, flags, 0u64, ptid as u64, ctid as u64, tls) as i64 }
}

/// Crea un hilo (o un proceso con pila propia) que empieza en `entry` sobre `stack_top`;
/// devuelve el tid (o `-errno`) en el llamador. `entry` no puede volver: termina con
/// [`sys_exit_thread`] o [`sys_exit_group`].
///
/// # Safety
/// `stack_top` es el final, alineado a 16, de una pila que nadie más usa mientras viva el
/// hilo; `ctid` es válido mientras viva si las banderas piden `CLONE_CHILD_*TID`; con
/// `CLONE_SETTLS`, `tls` es una base de FS válida.
pub unsafe fn clone_thread(flags: u64, stack_top: u64, ctid: *mut i32, tls: u64, entry: extern "C" fn() -> !) -> i64 {
    let tid: i64;
    // El hijo vuelve de `int 0x80` con rax = 0, los mismos registros (r9 = `entry`) y RSP =
    // `stack_top`, y salta a `entry`; el padre sigue en `2:` con el tid.
    asm!(
        "int $0x80",
        "test rax, rax",
        "jnz 2f",
        "call r9",
        "ud2",
        "2:",
        in("r9") entry as usize as u64,
        inout("rax") SYS_CLONE as i64 => tid,
        in("rdi") flags, in("rsi") stack_top, in("rdx") 0u64,
        in("r10") ctid as u64, in("r8") tls,
        lateout("rcx") _, lateout("r11") _,
    );
    tid
}

/// `wait4(pid, status, options, rusage)`; `rusage` puede ser null.
pub fn sys_wait4(pid: i64, status: *mut i32, options: u32, rusage: *mut RUsage) -> i64 {
    // SAFETY: el núcleo comprueba los punteros (null o memoria del proceso) antes de escribir.
    unsafe { syscall!(SYS_WAIT4, pid as u64, status as u64, options as u64, rusage as u64) as i64 }
}

/// Termina sólo el hilo llamador (en un proceso sin hilos equivale a `exit_group`).
pub fn sys_exit_thread(code: i32) -> ! {
    // SAFETY: no vuelve; no toca memoria del proceso.
    unsafe { syscall!(SYS_EXIT_THREAD, code as i64 as u64); }
    loop { unsafe { asm!("hlt", options(nostack)); } }
}
