# T-218 · salida ANTES del cambio

Cargador UEFI de `8acdb39` con la regla ya puesta y sin corregir el aviso: `#![deny(warnings)]` en `boot/efi/src/main.rs` y nada más. Compilado como lo hace `scripts/build.py` (`cargo +nightly build --release -Z build-std=core --target x86_64-unknown-uefi`), nightly 2026-12-14, 2026-12-14.

Resultado: el build falla. Sin la regla era el único aviso del cargador, el que T-096 dejó fuera ([`../t096/despues.md`](../t096/despues.md)).

```
error: constant `MEM_FRAMEBUFFER` is never used
   --> src/main.rs:353:7
    |
353 | const MEM_FRAMEBUFFER: u32 = 7;
    |       ^^^^^^^^^^^^^^^
    |
note: the lint level is defined here
   --> src/main.rs:5:9
    |
  5 | #![deny(warnings)]
    |         ^^^^^^^^
    = note: `#[deny(dead_code)]` implied by `#[deny(warnings)]`

error: could not compile `portix-efi-loader` (bin "portix-efi-loader") due to 1 previous error
```

(La línea 353 es la 350 de `8acdb39` más las tres de la regla.)

## Por qué no se usa

`MEM_FRAMEBUFFER = 7` es un tipo del mapa de memoria del contrato de BootInfo, el mismo que `kernel/src/bootinfo.rs` (`pub const MEM_FRAMEBUFFER: u32 = 7`), y no un tipo de la especificación UEFI. El cargador traduce el mapa de UEFI a esos tipos, pero nunca emite un rango de tipo 7. El framebuffer de GOP llega al núcleo por sus propios campos de BootInfo: `boot/efi/src/main.rs` escribe la base, el tamaño, la geometría y el formato desde el desplazamiento `0x50` cuando GOP respondió (`fb_ok`). Por eso la constante sobra en el código y no falta en el comportamiento.
