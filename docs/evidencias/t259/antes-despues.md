# T-259 · La CI instala el nightly fijado antes de usarlo, con reintentos

- **Ticket:** T-259 (RFC-0024, etapa 0, P1). Hallazgo de la CI del 2026-12-19.
- **Código:** `scripts/toolchain.py` (`--instalar`), `.github/workflows/build.yml` (job «Comprobaciones del
  repositorio»), `.github/actions/preparar/action.yml` (los demás jobs).
- **Pruebas:** `scripts/test_toolchain.py`, clase `Instalar` (5 pruebas nuevas) y
  `test_las_comprobaciones_instalan_antes_de_check_repo`.

## El fallo

«Comprobaciones del repositorio» falló en 3 de las 10 runs de `build.yml` entre el 18 y el 19 de diciembre:
el push de `30dbcde`, el nightly de `00911ed` (run 50498029774) y el push de `4981cf7` (run 50535422004).
Las tres con lo mismo: las 4 pruebas `test_t033_*_host.py` «no compila», y como causa
`error: missing manifest in toolchain 'nightly-2026-12-15-x86_64-unknown-linux-gnu'`.

Ese job no instalaba Rust. Los demás jobs instalan el nightly fijado en la acción `preparar`, pero este
solo crea un venv y ejecuta `check_repo.py`. La primera prueba que compila, `test_t033_exec_frame_host.py`,
llama a `rustc +nightly-2026-12-15`, y rustup lo bajaba en ese momento. Si esa descarga no terminaba, el
directorio del toolchain quedaba a medias, sin `lib/rustlib/multirust-channel-manifest.toml`, y cada
`rustc +canal` posterior fallaba con ese mensaje. Nadie lo reintentaba.

Los registros completos de la CI no se pueden leer sin credenciales (403), así que el error de descarga
concreto no se ve. El estado roto sí se reproduce en local.

## Reproducción

Con rustup 1.29.4, en la sandbox, con otro nightly (2026-12-14) para no tocar el fijado:

1. `rustup toolchain install nightly-2026-12-14 --profile minimal --component rust-src --component clippy
   --component rustfmt`, cortado a los 6 s con `kill -9` en mitad de «downloading 6 components».
2. Queda `lib/rustlib/` con `components`, `src` y los `manifest-*`, pero sin `multirust-channel-manifest.toml`.
3. `rustc +nightly-2026-12-14 -V` y `rustc +nightly-2026-12-14 x.rs` dan:
   `error: missing manifest in toolchain 'nightly-2026-12-14-x86_64-unknown-linux-gnu'`, el mismo de la CI.
4. `toolchain.install()` sobre ese estado: `[PASS] nightly-2026-12-14 instalado y entero (intento 1 de 3)`,
   en 16 s, y `x.rs` compila y corre.

Quitar solo el manifiesto de un toolchain completo no lo reproduce: `rustup toolchain install` lo repara sin
avisar. El estado de la CI es el de una descarga a medias.

## El cambio

- **`scripts/toolchain.py --instalar`.** Instala el canal de `rust-toolchain.toml` con sus componentes y
  comprueba que quedó entero: `rustc +canal -V` funciona, el sysroot tiene el manifiesto, y
  `rustup component list --installed` trae `rust-src`, `clippy` y `rustfmt`. Si no, desinstala lo que quedó
  y lo reintenta, con 15 s y 30 s de espera, hasta 3 veces. Si falla las tres, sale con 1 y, en la CI, con un
  `::error` que lo dice.
- **El job «Comprobaciones del repositorio»** lo ejecuta antes de `check_repo.py`.
- **La acción `preparar`**, que usan los demás jobs, cambia su `rustup toolchain install` por la misma orden.
  Así ningún job compila con un toolchain a medias.

## Antes y después

| | Antes | Después |
|---|---|---|
| Quién instala el nightly en «Comprobaciones» | rustup, solo, en la primera prueba | `toolchain.py --instalar`, antes de `check_repo.py` |
| Descarga cortada | las 4 pruebas `t033` fallan con «missing manifest» | se desinstala y se reintenta, hasta 3 veces |
| Toolchain sin manifiesto pero con `rustup` en 0 | no se miraba | no vale: se reintenta |
| Fallos de «Comprobaciones» por esto | 3 de las últimas 10 runs | ver abajo |

## Pruebas

- `scripts/test_toolchain.py`: 29 pruebas, todas pasan. Las 5 de `Instalar` usan un rustup de mentira que
  falla las veces que se le pide y puede dejar el toolchain sin manifiesto: a la primera, dos fallos y bien
  al tercero (esperas de 15 y 30 s y dos desinstalaciones), sin manifiesto aunque rustup salga con 0 (falla),
  tres fallos (falla) y la orden exacta de rustup.
- `test_las_comprobaciones_instalan_antes_de_check_repo` comprueba que el job instala antes de `check_repo.py`.
- La prueba real de arriba, con el toolchain roto.

## Cierre

El criterio del ticket pide tres runs seguidas de «Comprobaciones del repositorio» en verde y sin
reintentos a mano. Se cumplió con los tres pushes siguientes al arreglo, todos al primer intento:

| Commit | Run | «Comprobaciones del repositorio» | Intento | Duración del job |
|---|---|---|---|---|
| `a14989d` (este arreglo) | 50554105332 | verde | 1 | 51 s |
| `ad90eab` (T-260) | 50555361621 | verde | 1 | 1 min 15 s |
| `b30a25a` (T-261, parte 1) | 50564311834 | verde | 1 | 1 min 12 s |

Ningún «missing manifest» desde el arreglo. **T-259 hecho** (2026-12-20).
