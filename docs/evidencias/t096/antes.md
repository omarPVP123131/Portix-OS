# T-096 · salida ANTES del cambio

Núcleo de `c36ca6a` con la regla ya puesta y sin corregir los avisos: `#![deny(warnings)]` en `kernel/src/main.rs` y nada más. Compilado con `scripts/build.py` (el mismo build que la CI, `-Z build-std=core,alloc`), nightly 2026-12-14, 2026-11-28.

Resultado: el build falla. Sin la regla, los mismos 8 eran avisos y el núcleo compilaba; desde ese momento cada uno es un error.

## La salida

Extracto del build (las líneas de cada error, sin las notas de ayuda):

```
error: unreachable expression
    --> src/arch/isr_handlers.rs:1202:13
1202 |             return crate::process::process_exit_trampoline();
     |             any code following this expression is unreachable
    --> src/main.rs:14:9
  14 | #![deny(warnings)]
error: unnecessary `unsafe` block
  --> src/arch/fpu.rs:77:13
77 |     let r = unsafe { core::arch::x86_64::__cpuid_count(hoja, sub) };
error: unnecessary `unsafe` block
    --> src/arch/isr_handlers.rs:1218:17
1218 |                 unsafe { core::str::from_utf8(&path[..plen]) }.unwrap_or("?"),
error: unnecessary `unsafe` block
    --> src/arch/isr_handlers.rs:1243:25
1243 |                         unsafe { core::str::from_utf8(&path[..plen]) }.unwrap_or("?"),
error: unnecessary `unsafe` block
    --> src/arch/smp.rs:1315:15
1315 |     let top = unsafe { core::ptr::addr_of!(PILA_OCIOSA_BSP) as u64 + 65536 };
error: unused variable: `slot`
   --> src/drivers/storage/ab_slot.rs:316:9
316 |     let slot = if reg.slot_activo == 0 { "A" } else { "B" };
error: variable does not need to be mutable
    --> src/syscall/mod.rs:2804:13
2804 |     let mut eco_byte = |b: u8, eco: &mut [u8; ECO_MAX], neco: &mut usize| {
error: value assigned to `neco` is never read
    --> src/syscall/mod.rs:2899:20
2899 |     let mut neco = 0usize;
2912 |         neco = pend;
error: could not compile `kernel` (bin "kernel") due to 8 previous errors
```

La línea `src/main.rs:14:9` es la nota del compilador que señala de dónde sale el error: el `#![deny(warnings)]`.

## Qué era cada uno

| Aviso | Por qué | Arreglo sin cambiar el comportamiento |
|---|---|---|
| `isr_handlers.rs:1202` | `process_exit_trampoline()` devuelve `!`: el `return` delante no se alcanza nunca | se llama sin `return` |
| `fpu.rs:77` | `__cpuid_count` es segura en el nightly de hoy | se quita el `unsafe` |
| `isr_handlers.rs:1218`, `:1243` | `core::str::from_utf8` es segura | se quita el `unsafe` |
| `smp.rs:1315` | `addr_of!` no lee el `static mut`, solo toma su dirección | se quita el `unsafe` |
| `ab_slot.rs:316` | `slot` no se usa: el mensaje de debajo ya elige «A» o «B» | se borra la línea |
| `syscall/mod.rs:2804` | el cierre `eco_byte` no captura nada mutable | se quita el `mut` |
| `syscall/mod.rs:2899` | `neco` vale 0 y se pisa con `pend` antes de leerlo | se declara sin valor inicial |

Cinco están en `arch/`, zona crítica; los toca la decisión del usuario sobre RFC-0024 (pregunta 2: «se corrigen los 8»).

El cargador UEFI (`boot/efi/src/main.rs:350`, `MEM_FRAMEBUFFER` sin usar) es otro crate y no entra en `#![deny(warnings)]` del núcleo: se pregunta aparte, porque es zona crítica y la decisión habla de los avisos del núcleo.
