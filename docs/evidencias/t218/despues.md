# T-218 · salida DESPUÉS del cambio

Mismo árbol que [`antes.md`](antes.md) con el aviso corregido. Compilado con `scripts/build.py`, arrancado con `scripts/ci_arranque.py` (el mismo guion que la CI, sin KVM) y probado con `headless_runner.py --trozo base`, dos CPU, 2026-11-28.

Resumen: el cargador compila sin avisos y con `#![deny(warnings)]`. Los cuatro arranques reales (img e iso, BIOS y UEFI) llegan a la raíz ext2 y a PID 1, y el trozo `base` da 179/179. CI: **3175/3175/0** en la run 49457628389 (`86f038d`), con los cuatro arranques reales en verde.

## El cambio

- `boot/efi/src/main.rs`: `#![deny(warnings)]` entre los atributos del crate, como en el núcleo (T-096).
- `MEM_FRAMEBUFFER` se conserva con `#[allow(dead_code)]` y un comentario: es el tipo 7 del contrato de BootInfo (`kernel/src/bootinfo.rs`), el cargador no emite rangos de ese tipo y el framebuffer de GOP va por sus propios campos de BootInfo. Borrarla dejaría un hueco en la tabla de tipos que comparten el cargador y el núcleo; el `allow` nombra el aviso concreto, así que la regla lo admite. El código que se genera es el mismo.
- `scripts/verificar_reglas.py` comprueba los dos crates (`kernel/src` y `boot/efi/src`): falla si un `main.rs` pierde el `#![deny(warnings)]` o si un fichero lo anula con `allow(warnings)`. Hay dos pruebas nuevas en `scripts/test_verificar_reglas.py` (9 en total).

## Salida

Cargador, compilado solo:

```
    Finished `release` profile [optimized] target(s) in 1.04s
warning: the following packages contain code that will be rejected by a future version of Rust: core v0.0.0 (/opt/rustup/toolchains/nightly-x86_64-unknown-linux-gnu/lib/rustlib/src/rust/library/core)
```

El único aviso que queda es del `core` del nightly que compila `-Z build-std`, no de Portix. Es el mismo que sale en el build completo, donde no queda ningún otro:

```
[OK]    BOOTX64.EFI — 19 KB
```

Arranque real (`scripts/ci_arranque.py`):

```
| Caso | Resultado | Tiempo | Detalle |
|---|---|---|---|
| img-bios | ✅ | 2 s | raíz ext2 montada y PID 1 registrado |
| img-uefi | ✅ | 8 s | raíz ext2 montada y PID 1 registrado |
| iso-bios | ✅ | 4 s | raíz ext2 montada y PID 1 registrado |
| iso-uefi | ✅ | 4 s | raíz ext2 montada y PID 1 registrado |
```

El comprobador:

```
$ python3 scripts/verificar_reglas.py
[PASS] Reglas de RFC-0024: el núcleo y el cargador UEFI compilan con #![deny(warnings)] y nada lo anula
```

Trozo `base`: `TOTAL: 179 | PASSED: 179 | FAILED: 0`.
