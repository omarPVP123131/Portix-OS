// userland/bin/abi-portix — pruebas de la ABI nativa que tocan la frontera con la de Linux.
//
// [T-283, RFC-0005] Binario nativo (lleva la nota «Portix» del linker.ld común). Lo que antes
// hacía `abi-linux` como nativo se separa por personalidad: `abi-linux` es ahora un binario de
// Linux (sin nota, sobre `linux-rt`) y aquí quedan las pruebas nativas:
//
// - `abi-portix border`: la sonda de la frontera (T-058). Es el único programa que cruza a
//   propósito: usa `syscall` desde un nativo y lanza un ELF de Linux que usa `int 0x80`.
// - `abi-portix privileged`: sin root, las llamadas nativas de hardware dan EPERM (T-056).
//
// 100% Rust no_std, sin libc.

#![no_std]
#![no_main]

use portix_rt::println;

mod border;
mod privileged;

/// El argumento 1 de argv como bytes (vacío si no está).
fn first_arg(argc: i32, argv: *const *const u8) -> &'static [u8] {
    if argc < 2 || argv.is_null() {
        return &[];
    }
    // SAFETY: el núcleo deja en argv `argc` punteros a cadenas terminadas en 0, en la pila
    // inicial del proceso (viven hasta que termina).
    unsafe {
        let p = *argv.add(1);
        if p.is_null() {
            return &[];
        }
        let mut n = 0usize;
        while *p.add(n) != 0 {
            n += 1;
        }
        core::slice::from_raw_parts(p, n)
    }
}

#[no_mangle]
pub extern "C" fn main(argc: i32, argv: *const *const u8, envp: *const *const u8) -> i32 {
    match first_arg(argc, argv) {
        b"border" => border::check(envp),
        b"privileged" => privileged::check(),
        _ => {
            println!("uso: abi-portix border | privileged");
            2
        }
    }
}
