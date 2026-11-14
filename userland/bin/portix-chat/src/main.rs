// userland/bin/portix-chat/src/main.rs — Chat P2P Cifrado de Malla Zero-Trust para Portix OS v4.0
#![no_std]
#![no_main]

extern crate alloc;

use portix_rt::println;

#[no_mangle]
pub extern "C" fn main(_argc: i32, _argv: *const *const u8, _envp: *const *const u8) -> i32 {
    println!("[PORTIX-CHAT-NO-IMPL] No implementado: mensajeria P2P.");
    println!("  Motivo: no existe pila de red P2P ni transporte E2E en esta build.");
    println!("  Lo que si existe y esta medido: X25519 y ChaCha20-Poly1305 en el nucleo,");
    println!("  pero ninguna ruta de datos los usa (ver docs/AUDITORIA_VERIFICABILIDAD.md).");
    1
}
