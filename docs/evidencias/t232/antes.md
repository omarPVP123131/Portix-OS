# T-232 · salida ANTES del cambio

Árbol de `1a4503e` (plan c), en un `git worktree` aparte, 2026-11-28.

## La versión no se movía

`[Sin publicar]` del `CHANGELOG.md` tenía **58 entradas** (1143 líneas) desde la v2.1.1, y el código
seguía diciendo `2.1.1`: `uname -r`, el banner, `/etc/os-release` y el JSON de `httpd`. No había forma
de dar un número a una imagen intermedia: `subir_version.py` solo aceptaba `X.Y.Z` y su freno no deja
subir la menor con la etapa abierta.

```
$ python3 scripts/subir_version.py --alpha
                        [--rompe NNNN]
                        [nueva]
subir_version.py: error: unrecognized arguments: --alpha
$ python3 scripts/subir_version.py 2.2.0-alpha.1 --simular
                        [--rompe NNNN]
                        [nueva]
subir_version.py: error: indica la versión nueva como X.Y.Z
$ grep PORTIX_VERSION kernel/src/version.rs
12:pub const PORTIX_VERSION: &str = "2.1.1";
```

(El `rc` de las dos órdenes es 2, el de `argparse`; arriba sale cortado por el `tail`.)

## Otras cosas que dependían de que la versión fuera `X.Y.Z`

- `scripts/headless_runner.py` sacaba `VERSION` de `version.rs` con `(\d+\.\d+\.\d+)`.
- `scripts/verificar_estado.py` solo aceptaba en `version.rs` la publicada o la de desarrollo.
- `.github/workflows/build.yml` publicaba todo tag como release normal y «latest».
- `kernel/src/drivers/storage/ramdisk.rs` tenía la revisión de firmware como sello de 8 bytes
  (`*b"2.1.1   "`): una versión más larga no compilaba.
- Las dos pruebas de HTTPS por bucle local esperaban `Content-Length: 175`, la longitud del JSON de
  `/api/status` con «2.1.1» dos veces.
