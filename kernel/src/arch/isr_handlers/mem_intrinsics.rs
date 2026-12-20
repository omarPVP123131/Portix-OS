//! `memset`, `memcpy`, `memmove` y `memcmp` del núcleo.
//!
//! Separado de `arch/isr_handlers.rs` sin cambios en el código (T-262).

// Sin deuda de `// SAFETY:` (RFC-0024, regla 7; T-214): clippy vigila que siga así.
#![deny(clippy::undocumented_unsafe_blocks)]

use super::*;

#[no_mangle]
#[allow(suspicious_runtime_symbol_definitions)]
// [T-026] `rep stosq`/`rep movsq` en vez de un bucle de bytes `volatile`: el
// perfil de `frame_alloc::allocate` (/proc/smp `marcos_perfil_mciclos`) daba ~78 000
// ciclos por poner a cero un marco de 4 KiB (14 009 Mciclos en una pasada de la
// JVM), diez veces más que copiar el mismo marco. Todo el núcleo pasa por aquí
// (`write_bytes`, `copy_nonoverlapping`, `vec![0; n]`). Inline asm: el
// compilador no puede reconocer el bucle y volver a llamar a `memset` (recursión).
// DF=0 por ABI SysV; no se toca.
pub unsafe extern "C" fn memset(s: *mut u8, cv: i32, n: usize) -> *mut u8 {
    let patron = (cv as u8 as u64).wrapping_mul(0x0101_0101_0101_0101);
    core::arch::asm!(
        "rep stosq",
        "mov rcx, {cola}",
        "rep stosb",
        cola = in(reg) n & 7,
        inout("rcx") n >> 3 => _,
        inout("rdi") s => _,
        in("rax") patron,
        options(nostack, preserves_flags)
    );
    s
}
#[no_mangle]
#[allow(suspicious_runtime_symbol_definitions)]
pub unsafe extern "C" fn memcpy(d: *mut u8, s: *const u8, n: usize) -> *mut u8 {
    // [2.2.0] Con ERMS, `rep movsb` de una vez a partir de 256 bytes (lo que
    // usa Linux con ERMS/FSRM): copiar bloques de 4 KiB de la caché del ext2 al
    // usuario iba a ~15 GB/s con `rep movsq` en un EPYC 9V74 (Alpine 23).
    if n >= 256 && ERMS.load(Ordering::Relaxed) {
        core::arch::asm!(
            "rep movsb",
            inout("rcx") n => _,
            inout("rdi") d => _,
            inout("rsi") s => _,
            options(nostack, preserves_flags)
        );
        return d;
    }
    core::arch::asm!(
        "rep movsq",
        "mov rcx, {cola}",
        "rep movsb",
        cola = in(reg) n & 7,
        inout("rcx") n >> 3 => _,
        inout("rdi") d => _,
        inout("rsi") s => _,
        options(nostack, preserves_flags)
    );
    d
}

/// [2.2.0] La CPU anuncia ERMS (fijado una vez al arrancar, `init_cpu_features`).
static ERMS: core::sync::atomic::AtomicBool = core::sync::atomic::AtomicBool::new(false);
pub fn set_erms(si: bool) { ERMS.store(si, Ordering::Relaxed); }
pub fn erms() -> bool { ERMS.load(Ordering::Relaxed) }

#[no_mangle]
#[allow(suspicious_runtime_symbol_definitions)]
// [2.2.0] memmove: hacia delante (o sin solape) es `memcpy`; hacia atrás,
// `rep movsb`/`rep movsq` con DF=1 en vez de un bucle de bytes `volatile`
// (`Vec::insert`, `copy_within` y los búferes de la TTY pasan por aquí).
pub unsafe extern "C" fn memmove(d: *mut u8, s: *const u8, n: usize) -> *mut u8 {
    if (d as usize) <= (s as usize) || (d as usize) >= (s as usize).wrapping_add(n) {
        return memcpy(d, s, n);
    }
    if n == 0 { return d; }
    // Solape con d > s: de la última posición a la primera. Primero la cola de
    // n % 8 bytes (la parte alta) y luego las palabras de 8 bytes.
    core::arch::asm!(
        "std",
        "rep movsb",
        "sub rsi, 7",
        "sub rdi, 7",
        "mov rcx, {palabras}",
        "rep movsq",
        "cld",
        palabras = in(reg) n >> 3,
        inout("rcx") n & 7 => _,
        inout("rsi") s.add(n - 1) => _,
        inout("rdi") d.add(n - 1) => _,
        options(nostack)
    );
    d
}
#[no_mangle]
#[allow(suspicious_runtime_symbol_definitions)]
// [2.2.0] De 8 en 8 bytes hasta la primera palabra distinta (antes, byte a
// byte). `read_unaligned` + comparación explícita: el compilador no lo
// reconoce como `memcmp` y no se llama a sí mismo.
pub unsafe extern "C" fn memcmp(a: *const u8, b: *const u8, n: usize) -> i32 {
    let mut i = 0usize;
    while i + 8 <= n {
        let x = core::ptr::read_unaligned(a.add(i) as *const u64);
        let y = core::ptr::read_unaligned(b.add(i) as *const u64);
        if x != y { break; }
        i += 8;
    }
    while i < n {
        let d = *a.add(i) as i32 - *b.add(i) as i32;
        if d != 0 { return d; }
        i += 1;
    }
    0
}
