# Estándares de código de Portix OS

> **Estado:** vigente · **Depende de:** [RFC-0024](plan/rfc/RFC-0024-reglas-de-ingenieria.md), [RFC-0006](plan/rfc/RFC-0006-sin-paradas.md) · **Revisado:** `c27f1b9`

Las **reglas** que se exigen a cada cambio están en [RFC-0024](plan/rfc/RFC-0024-reglas-de-ingenieria.md),
con la evidencia de si se cumplen. Este documento las resume y añade la **guía de estilo**, que
orienta pero no bloquea un cambio. Si algo de aquí contradice a una RFC, manda la RFC.

## 1. Reglas (RFC-0024)

| Regla | Estado |
|---|---|
| El núcleo no depende de crates externas: `kernel/Cargo.toml` con `[dependencies]` vacío, solo `core` y `alloc` | aprobada |
| El núcleo es `no_std` | aprobada |
| Un cambio está hecho cuando `python3 scripts/build.py --no-run` sale con 0 y pasan las pruebas de su ticket; lo que certifica pasa por la suite completa de la CI | aprobada |
| Todo cambio queda en el `CHANGELOG.md` y, si cambia una decisión, en su RFC, en el mismo commit | aprobada |
| Arranque, `kernel/linker.ld`, `kernel/src/arch/`, `kernel/src/mem/` y el cargador UEFI no se tocan sin preguntar | aprobada |
| Depurar midiendo: [`METODOLOGIA_DEPURACION.md`](METODOLOGIA_DEPURACION.md) | aprobada |
| Sin `unwrap`/`expect`/`panic!` alcanzables | la fija RFC-0006: T-064 (etapa B) y T-143 (etapa D) |
| Todo puntero de usuario pasa por `UserPtr`/`UserSlice` | la fija RFC-0006: T-061 (etapa B) |
| `// SAFETY:` antes de cada `unsafe` | aprobada y aplicada: obligatorio en lo nuevo y en lo que se toque, lo comprueban `scripts/verificar_reglas.py` (la deuda congelada en `scripts/deuda_safety.txt`) y clippy en los módulos sin deuda (T-214); la deuda, por etapas (T-215) |
| Cero avisos del compilador | aprobada y aplicada: el núcleo (T-096) y el cargador UEFI (T-218) compilan con `#![deny(warnings)]`, que `scripts/verificar_reglas.py` comprueba |
| C con `-Werror` y el `-std` que ya compila; reglas de C (`strcpy`, `malloc`/`free`, guardas) medidas con un script | aprobada: `-Werror` aplicado y comprobado por `scripts/c_del_repo.py` (T-216); las reglas de C, medidas por `scripts/reglas_c.py` en `check_repo.py` (T-217) |

La frontera del núcleo tiene dos puertas, `int 0x80` para la ABI nativa y `syscall` para la de
Linux ([RFC-0012](plan/rfc/RFC-0012-modelo-dos-abis.md)).

## 2. Guía de estilo

### Rust

- Variables inmutables salvo que la mutación haga falta.
- `unsafe` lo más pequeño posible y envuelto en una abstracción segura; explicar con
  `// SAFETY:` por qué es correcto (obligatorio en lo nuevo y en lo que se toque, RFC-0024). El
  comentario va en las líneas justo encima del `unsafe` o de la sentencia que lo contiene (pueden
  mediar atributos u otras líneas de comentario, no una línea en blanco). Al documentar un bloque
  de la deuda, `python3 scripts/verificar_reglas.py --actualizar-deuda` lo quita de la lista; un
  módulo que se queda sin deuda pasa a llevar `#![deny(clippy::undocumented_unsafe_blocks)]`.
  `kernel/src/mem/` y `kernel/src/syscall/` ya están enteros sin deuda (T-224).
- Una estructura que cruza la frontera con el usuario como bytes se declara con
  `crate::mem::plain::plain_struct!` y se ve con `mem::plain::{as_bytes, as_bytes_mut,
  slice_as_bytes, read_from}`, no con `slice::from_raw_parts` a mano. La macro comprueba al
  compilar que todos los campos son `Plain` y que no hay relleno implícito (el relleno se declara
  como campo `_padN`, a cero): así no se filtran bytes del núcleo al usuario. `read_from`
  comprueba el tamaño y lee sin exigir alineamiento (T-224).
- Propagar errores con `?` antes que con `match` anidados.
- En el núcleo, `alloc::vec::Vec` y `core::…`, nunca `std::`.

### C (`userland/c_linux`, `scripts/sondas`, `userland/linux-gui`)

- Todo el C que compila el repo lleva `-Wall -Wextra -Werror` (RFC-0024, regla 9), con el `-std` por
  defecto del gcc. Un `.c` nuevo entra en el inventario de `scripts/c_del_repo.py` con las opciones
  de su guion (o en su lista `FUERA`, con el motivo); los guiones de Python toman las opciones de
  `AVISOS` de ese mismo fichero. `userland/linux-gui` es de terceros y no se fuerza.
- Comprobar el resultado de `malloc` y que cada camino libera lo que reserva.
- Cadenas con límite (`snprintf`, `strncpy` con el terminador comprobado), nunca `gets`.
- Guardas de inclusión en los `.h` y tipos de tamaño fijo de `stdint.h`.

### Ensamblador

- Documentar qué registros modifica cada rutina y qué espera recibir.
- Antes de un `call` en 64 bits, `RSP` alineado a 16 bytes (lo exige la ABI de x86_64).

### Para todos

- Nombres que digan qué es o qué hace (`framebuffer_blit_region`, no `fbr`).
- Funciones de una sola responsabilidad; una de más de 50–60 líneas merece mirarse.
- Comentar el **porqué** (una restricción del hardware, una carrera evitada), no lo que el
  código ya dice.
