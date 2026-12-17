# T-096 · salida DESPUÉS del cambio

Mismo árbol que [`antes.md`](antes.md) con los 8 avisos corregidos. Compilado con `scripts/build.py` y probado con `headless_runner.py --solo posix`, dos CPU, 2026-12-14.

Resumen: el núcleo compila sin avisos y con `#![deny(warnings)]`. TOTAL: 2494 | PASSED: 2492 | FAILED: 2, lo mismo que antes de T-096 (T-209 dio 2492/2494): solo fallan T-001 y L2b, los de siempre con `--solo`. El trozo `base` (silicio, con el arranque desde NVMe) da 179/179. CI: **3175/3175/0** en la run 49448108872 (`1e64684`).

## El cambio

- `kernel/src/main.rs`: `#![deny(warnings)]` entre los atributos del crate. Va en el código y no en `RUSTFLAGS`: el build pasa `CARGO_ENCODED_RUSTFLAGS` también a `core` y `alloc` de `-Z build-std`, que no son nuestros.
- Los 8 avisos, corregidos como dice la tabla de [`antes.md`](antes.md). Ninguno cambia lo que hace el código: se quitan un `return` inalcanzable, cuatro `unsafe` y un `mut` sobrantes, una variable que no se usaba y un valor inicial que se pisaba antes de leerlo.
- `scripts/verificar_reglas.py`, en `check_repo.py`: falla si `main.rs` pierde el `#![deny(warnings)]` (o lo deja comentado, o fuera de los atributos del crate) o si un fichero de `kernel/src` lo anula con `allow(warnings)`. Un `allow` de un aviso concreto sigue valiendo. Pruebas en `scripts/test_verificar_reglas.py`. T-214 le añadirá la comprobación de `// SAFETY:`.

## Salida

Build del núcleo, sin ninguna línea `warning` ni `error`:

```
   Compiling kernel v2.1.1 (/home/user/Portix-OS/kernel)
    Finished `release` profile [optimized + partial debuginfo] target(s) in 21.54s
```

Los únicos avisos que quedan en el build no son del núcleo:

```
warning: constant `MEM_FRAMEBUFFER` is never used
   --> src/main.rs:350:7
warning: `portix-efi-loader` (bin "portix-efi-loader") generated 1 warning
warning: the following packages contain code that will be rejected by a future version of Rust: core v0.0.0 (/opt/rustup/toolchains/nightly-x86_64-unknown-linux-gnu/lib/rustlib/src/rust/library/core)
```

- El primero es del cargador UEFI, zona crítica y fuera de la decisión (que habla del núcleo): se pregunta aparte.
- El segundo es del `core` del nightly que compila `-Z build-std`, no de Portix.

El comprobador:

```
$ python3 scripts/verificar_reglas.py
[PASS] Reglas de RFC-0024: el núcleo compila con #![deny(warnings)] y nada lo anula
```

Resultado de `--solo posix`:

```
  TOTAL: 2494 | PASSED: 2492 | FAILED: 2
  ✗ T-001: debugfs del anfitrion ve TIND, uid/gid y la FIFO escritos por Portix [FAIL]
  ✗ L2b: almacen ext2 /usr/local/pkg/cache: todos los .pkg del indice con SHA-256 exacto (debugfs del anfitrion) [FAIL]
```

## Riesgo

La CI instala el nightly sin fijar la versión (`.github/actions/preparar/action.yml`). Si un nightly nuevo añade un lint que salta en el núcleo, el build se rompe. Es lo que pide la regla: el aviso se corrige en vez de acumularse. El lint `unexpected_cfgs` de `kernel/Cargo.toml` también pasa a ser error.
