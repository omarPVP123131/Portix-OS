// userland/bin/abi-linux — Verificador de la compatibilidad binaria Linux
//
// Ejercita la puerta SYSCALL (MSR IA32_LSTAR) del kernel con el ABI Linux x86_64 y comprueba
// que el traductor las atiende: es la demostración, desde Ring 3, de la compatibilidad binaria
// declarada en la congelación de la ABI (/proc/abi).
//
// [T-283, RFC-0005] Es un binario de Linux: no lleva la nota «Portix» (la build se la quita),
// así que el núcleo le da la personalidad `linux` y todas sus llamadas van por `syscall` con
// los números de Linux (`linux-rt`). Ninguna cruza la frontera. Las pruebas nativas que vivían
// aquí (`border`, `privileged`) están en `abi-portix`.
//
// - `abi-linux`: siete llamadas del ABI Linux (incluida la 999, que tiene que dar ENOSYS).
// - `abi-linux clock`: sin root no cambia la hora (T-103).
// - `abi-linux random` / `random-child`: el CSPRNG del núcleo visto desde Linux (T-059).
// - `abi-linux posix N`: las llamadas de Linux de las pruebas de test_posix (`posix.rs`).
//
// 100% Rust no_std, sin libc.

#![no_std]
#![no_main]

use linux_rt::println;
use linux_rt::sys::{self, call, call0};

mod clock;
mod posix;
mod random;

const MSG: &[u8] = b"[ABI-LINUX] write(1) entregado por la puerta SYSCALL del kernel Portix\n";

fn basic() -> i32 {
    println!("=== Verificador de ABI Linux (puerta SYSCALL / MSR LSTAR) ===");

    let mut ok = 0u32;
    let mut total = 0u32;

    // 1) getpid (39): traducción directa a sys_getpid del ABI nativo
    let pid = call0(sys::GETPID);
    total += 1;
    if pid > 0 {
        ok += 1;
        println!("  [OK] getpid()    [39]  -> {}", pid);
    } else {
        println!("  [FAILURE] getpid() [39]  -> {}", pid);
    }

    // 2) getppid (110)
    let ppid = call0(sys::GETPPID);
    total += 1;
    if ppid >= 0 {
        ok += 1;
        println!("  [OK] getppid()   [110] -> {}", ppid);
    } else {
        println!("  [FAILURE] getppid() [110] -> {}", ppid);
    }

    // 3) getuid (102) / geteuid (107)
    let uid = call0(sys::GETUID);
    let euid = call0(sys::GETEUID);
    total += 2;
    if uid >= 0 { ok += 1; println!("  [OK] getuid()    [102] -> {}", uid); }
    else { println!("  [FAILURE] getuid() [102] -> {}", uid); }
    if euid >= 0 { ok += 1; println!("  [OK] geteuid()   [107] -> {}", euid); }
    else { println!("  [FAILURE] geteuid() [107] -> {}", euid); }

    // 4) write (1) con el mensaje real, por la misma puerta
    let w = sys::write(1, MSG);
    total += 1;
    if w == MSG.len() as i64 {
        ok += 1;
        println!("  [OK] write(1)    [1]   -> {} bytes entregados", w);
    } else {
        println!("  [FAILURE] write(1) [1]   -> {}", w);
    }

    // 5) uname (63) con estructura de 390 bytes del ABI Linux
    let mut buf = [0u8; 512];
    // SAFETY: `buf` tiene sitio para el `struct utsname` de Linux (390 bytes).
    let u = unsafe { call(sys::UNAME, buf.as_mut_ptr() as u64, 0, 0) };
    total += 1;
    if u == 0 {
        ok += 1;
        let sysname = core::str::from_utf8(&buf[0..6]).unwrap_or("?");
        println!("  [OK] uname()     [63]  -> sysname='{}' (struct con relleno del ABI)", sysname.trim_end_matches('\0'));
    } else {
        println!("  [FAILURE] uname()  [63]  -> {}", u);
    }

    // 7) [FRENTE C-5] Numero Linux sin traduccion (999 no existe en ningun kernel Linux
    //    x86_64): el traductor debe devolver -ENOSYS (38) y contabilizarlo, NUNCA ejecutar un
    //    syscall nativo de Portix con ese numero. El resultado queda medido en /proc/abi.
    let e = call0(999);
    total += 1;
    if e == -38 {
        ok += 1;
        println!("  [OK] syscall 999 (inexistente) -> ENOSYS(-38): fallback medido, sin ejecutar nada nativo");
    } else {
        println!("  [FAILURE] syscall 999 (inexistente) -> {} (se esperaba -38 ENOSYS)", e);
    }

    println!("  Resultado: {}/{} llamadas del ABI Linux atendidas por el kernel", ok, total);
    if ok == total {
        println!("[LINUX-ABI-PASS] Compatibilidad binaria Linux ejercida y verificada desde Ring 3");
        0
    } else {
        println!("[LINUX-ABI-FAIL] El traductor no atendio todas las llamadas");
        1
    }
}

#[no_mangle]
pub extern "C" fn main(argc: i32, argv: *const *const u8, envp: *const *const u8) -> i32 {
    match linux_rt::arg(argc, argv, 1) {
        b"clock" => clock::check(),
        b"random" => random::check(envp),
        b"random-child" => random::child(envp),
        b"posix" => posix::run(argc, argv),
        _ => basic(),
    }
}
