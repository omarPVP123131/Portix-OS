# RFC-0024 · Reglas de ingeniería: qué se exige a cada cambio

- **Estado:** Aprobada (2026-12-07, regla de T-140; las preguntas 1 a 5 las decidió el usuario el 2026-12-14 y la 6, el 2026-12-19)
- **Etapa:** continua
- **Depende de:** RFC-0001, RFC-0006, RFC-0011, RFC-0012
- **Tickets:** T-140, T-096, T-214 … T-219, T-222, T-224, T-245, T-246
- **Sustituye / absorbe:** las reglas de `docs/CODING_STANDARDS.md`, las secciones «Reglas de código» y «Reglas de arquitectura» de `CONTRIBUTING.md` y las reglas de `docs/METODOLOGIA_DEPURACION.md`
- **Creada:** 2026-12-07 (commit `bfb57fd`) · **Última revisión:** 2026-12-19

## Resumen

Junta en un sitio las reglas de código que estaban repartidas en tres documentos. Seis ya se cumplían y quedan aprobadas.
Cuatro no se cumplían (`// SAFETY:` en cada `unsafe`, cero avisos, C estricto, revisión de C): el usuario las aprobó el 2026-12-14 y cada una tiene su ticket. Las que contradecían al plan se retiran.

## Problema

`CODING_STANDARDS.md` y `CONTRIBUTING.md` dictaban reglas que nadie comprobaba y que en parte no se
cumplen. Un lector no podía saber cuáles eran de verdad. Medido sobre el código de `c27f1b9`:

| Regla suelta | Dónde estaba | ¿Se cumple? | Evidencia |
|---|---|---|---|
| Núcleo sin crates externas: solo `core` y `alloc` | `CODING_STANDARDS.md` §1.1, `ARCHITECTURE.md` §1 | **sí** | `kernel/Cargo.toml`: `[dependencies]` vacío |
| Núcleo `no_std` | `CONTRIBUTING.md` | **sí** | `scripts/builder/kernel.py:111`: `-Z build-std=core,alloc` |
| Un cambio está hecho cuando compila y pasa la suite | `CODING_STANDARDS.md` §4.1–4.2 | **sí** | criterio de los tickets (RFC-0001); job `certificacion` de la CI con `ESPERADAS` de `scripts/agregar_trozos.py` |
| Todo cambio queda en el `CHANGELOG.md`, y en su RFC si cambia una decisión | `CODING_STANDARDS.md` §4.3 | **sí** | `CHANGELOG.md` [Sin publicar]; regla 5 de `rfc/README.md` |
| Arranque, `linker.ld`, `arch/`, `mem/` y el cargador UEFI no se tocan sin preguntar | `CONTRIBUTING.md`, «qué NO tocar» | **sí** | RFC-0001 lo amplía: toda decisión de diseño se pregunta |
| Depurar midiendo: `forensia.py` primero, dos intentos sin mover la métrica y se para, anclas que no se reescriben | `METODOLOGIA_DEPURACION.md` | **sí** | `scripts/forensia.py`; método usado en T-024 y T-033 |
| Cero `unwrap()`/`expect()` en el núcleo | `CODING_STANDARDS.md` §1.2, `CONTRIBUTING.md` | **no**: 15 llamadas | `grep` en `kernel/src`; el calendario ya lo fija RFC-0006 (T-064 en B, T-143 en D) |
| Todo puntero de usuario se valida antes de usarlo | `CODING_STANDARDS.md` §1.3 | **en parte** | 77 `from_raw_parts` de usuario; lo cierra T-061 (RFC-0006, etapa B) |
| La frontera es solo `int $0x80` | `CODING_STANDARDS.md` §1.3 | **no**, y contradice al plan | RFC-0012: dos puertas, `int 0x80` nativa y `syscall` de Linux |
| `// SAFETY:` antes de cada `unsafe` | `CODING_STANDARDS.md` §2.1, `CONTRIBUTING.md` | **no**: 12 de 993 bloques | `grep -c "unsafe {"` y `"// SAFETY"` en `kernel/src` |
| Cero avisos del compilador (`deny(warnings)`) | `CODING_STANDARDS.md` §2.1 | **sí** en el núcleo desde T-096 y en el cargador UEFI desde T-218: `#![deny(warnings)]` en los dos `main.rs`, que `scripts/verificar_reglas.py` comprueba; antes, 8 avisos y nada lo imponía | build de `c27f1b9` (`unreachable expression` en la línea 1202 de entonces de `arch/isr_handlers.rs`, `unsafe` innecesarios en `arch/fpu.rs:77` y en la línea 1315 de entonces de `arch/smp.rs`, …); el cargador UEFI (`boot/efi/src/main.rs`), también desde T-218 |
| C con `-Wall -Wextra -Werror -pedantic -std=c99` | `CODING_STANDARDS.md` §2.2 | **en parte**: `-Wall -Wextra`, sin `-Werror` ni `-pedantic`; desde T-216, `-Werror` en todo el C del repo menos `linux-gui`, comprobado por `scripts/c_del_repo.py` (`-pedantic` y C99 no se fuerzan: pregunta 3) | `scripts/c_del_repo.py:32` |
| C sin `gets`/`strcpy` sin límite, `malloc` con su `free`, guardas en los `.h`, tipos de `stdint.h` | `CODING_STANDARDS.md` §2.2 | **no medido** hasta T-217; desde T-217, **sí**: `scripts/reglas_c.py` (en `check_repo.py`) midió 8 fallos en 14 ficheros, se arreglaron y ahora falla con cualquiera nuevo | 9 ficheros `.c` en `userland/` al crear la RFC; la medida de T-217 en `docs/evidencias/t217/medida.md` |
| «Añadir órdenes a la consola del núcleo» como área de contribución | `CONTRIBUTING.md` | **contradice al plan** | RFC-0014 retira las órdenes propias; RFC-0015 deja en el núcleo solo una consola de texto |

## Decisión vigente

**Aprobado antes del plan (se cumplía y no contradice nada):**

1. **El núcleo no depende de crates externas.** `kernel/Cargo.toml` mantiene `[dependencies]` vacío;
   solo `core` y `alloc`. Añadir una dependencia es una decisión de diseño y se pregunta (RFC-0001).
2. **El núcleo es `no_std`.**
3. **Un cambio está hecho** cuando `scripts/build.py --no-run` sale con 0 y pasan las pruebas que pide
   su ticket; lo que certifica pasa por la suite completa de la CI (`[suite completa]`).
4. **Todo cambio queda en el `CHANGELOG.md`**; si cambia una decisión, también en su RFC, en el mismo
   commit (regla 5 de `rfc/README.md`).
5. **Las zonas críticas no se tocan sin preguntar:** arranque (`boot/`), `kernel/linker.ld`,
   `kernel/src/arch/`, `kernel/src/mem/` y el cargador UEFI. RFC-0001 ya pide preguntar antes de
   cualquier decisión de diseño; esta regla nombra dónde un error no da aviso.
6. **Depurar midiendo** (`METODOLOGIA_DEPURACION.md`): la sesión empieza con `scripts/forensia.py`,
   se para tras dos intentos que no mueven la métrica y se compara siempre contra anclas que no se
   reescriben.

**Lo que ya decide otra RFC (la regla suelta se retira y manda la RFC):**

- Sin `unwrap`/`expect`/`panic!` alcanzables: el calendario es el de RFC-0006, primero lo alcanzable
  desde usuario (T-064, etapa B) y después el resto del núcleo (T-143, etapa D).
- Validar todo puntero de usuario: `UserPtr`/`UserSlice` (T-061, RFC-0006).
- La frontera del núcleo son dos puertas, nativa y Linux (RFC-0012), no solo `int $0x80`.
- La consola del núcleo no gana órdenes: se queda en consola de texto (RFC-0014, RFC-0015).

**Aprobado por el usuario (2026-12-14, preguntas 1 a 4), con ticket:**

7. **`// SAFETY:` en cada `unsafe`** del código nuevo y del que se toque, comprobado (T-214); la
   deuda se paga por etapas (T-215: B, y el resto con T-143 en D). Cómo se comprueba (T-214):
   `scripts/verificar_reglas.py` falla si un bloque `unsafe` o un `unsafe impl` de `kernel/src` sin
   `// SAFETY:` encima no está en `scripts/deuda_safety.txt` (la deuda congelada, por huella del
   texto del bloque: modificarlo cuenta como nuevo, moverlo no) y si la lista guarda entradas que ya
   no son deuda; la lista solo baja. Cada módulo sin deuda, y solo esos, lleva
   `#![deny(clippy::undocumented_unsafe_blocks)]`, y la CI pasa `scripts/clippy_safety.py`.
   `kernel/src/syscall/` y `kernel/src/mem/` ya están enteros así (T-224: la deuda baja de 988 a
   673); las estructuras que se ven como bytes pasan por `mem::plain`, que impide al compilar el
   relleno implícito.
8. **Cero avisos del compilador:** se corrigen los de hoy y el núcleo compila con `-D warnings` (T-096,
   hecho: `#![deny(warnings)]` en el crate, comprobado por `scripts/verificar_reglas.py`); el cargador
   UEFI, igual (T-218).
9. **C con `-Werror`**, con el `-std` que ya compila; el código de terceros de `userland/linux-gui`
   no se fuerza (T-216). Cómo se comprueba (T-216): `scripts/c_del_repo.py` (en `check_repo.py`)
   guarda el inventario de cada `.c` del repo con las opciones de su guion y lo que queda fuera con
   su motivo; falla si un `.c` no está en ninguna de las dos listas, si una variante no compila con
   `-Wall -Wextra -Werror` o si una orden de compilar C de los guiones no lleva `-Werror`.
10. **Reglas de C** (`gets`/`strcpy` sin límite, `malloc` con su `free`, guardas en los `.h`, tipos de
    `stdint.h`): se miden con un script y lo que falle va a un ticket (T-217). Cómo se comprueba
    (T-217): `scripts/reglas_c.py` (en `check_repo.py`) mide cada `.c` y `.h` del repo (sin
    `legacy/`, `docs/` ni las cabeceras copiadas de Linux) y da cada fallo con `fichero:línea`. La
    primera medida dio 8 fallos, pocos y pequeños, y se arreglaron en el mismo cambio en vez de
    abrir otro ticket; desde entonces falla con cualquiera. `userland/linux-gui/` (de terceros) se
    mide pero no hace fallar, y una excepción lleva su motivo en el script (hoy una: el `strcpy` de
    la prueba de PCC, cuyo runtime no trae otra función de cadenas).
11. **Lo que no corre en la CI se borra.** Código, guiones y fuentes que ningún job ejecuta ni
    compila se borran o pasan a la CI; `legacy/` se conserva como archivo, con un README y fuera
    de las comprobaciones (T-222). Lo comprueba `scripts/codigo_vivo.py` en `check_repo.py`: falla
    con un `.rs` que ningún `mod` declara o con un guion que nada alcanza desde los workflows y no
    está en `scripts/codigo_vivo_excepciones.txt` con su motivo. El nightly de Rust va fijado, para que un lint nuevo no rompa
    el build sin cambiar el código (T-219).
12. **El código, en inglés; la documentación y los comentarios, en español** (decisión del usuario,
    «regla de oro»). Los nombres que se escriben (funciones, tipos, variables, constantes, módulos,
    ficheros de código nuevos) van en inglés y siguen prácticas de código limpio: nombres que dicen
    lo que son, funciones cortas con una sola tarea, sin tuplas anónimas donde un tipo con nombre
    se entiende mejor. Comentarios, docstrings, documentos, mensajes del CHANGELOG y textos que lee
    el usuario siguen en español. Se aplica al código nuevo desde T-237; el código que ya existe
    con nombres en español no se renombra de golpe (ver «Preguntas para el usuario»).

**Guía de estilo, no regla:** nombres descriptivos, funciones cortas, comentar el porqué, documentar
los registros que toca una rutina de ensamblador. Siguen en `CODING_STANDARDS.md` como guía; no
se comprueban y no bloquean un cambio.

## Preguntas para el usuario

Las cinco de T-140 las decidió el usuario el 2026-12-14 y la sexta el 2026-12-19 (abajo, en «Decisiones»).
Ninguna abierta.

6. **Regla 12 en el código que ya existe** (decidida: (b) y (c), con RFC-0026). Opciones que había: (a) solo el
   código nuevo y lo que un cambio reescribe; (b) un ticket por zona que renombre con la suite completa detrás;
   (c) un script que falle con nombres en español en las líneas nuevas de un diff.

## Decisiones

- **2026-12-07 · Regla de T-140** (decisión del usuario en RFC-0011): una decisión suelta que ya se
  aplica y no contradice al plan se registra como «aprobada antes del plan»; si contradice al plan,
  queda como pregunta abierta y no se aplica. Aplicada aquí: seis reglas aprobadas antes del plan,
  cuatro retiradas porque otra RFC aprobada ya decide lo contrario o lo programa (pregunta 5) y
  cuatro preguntas abiertas.

- **2026-12-14 · Preguntas 1 a 5 (decisión del usuario, la recomendada en las cinco).**
  1. `// SAFETY:` obligatorio en el código nuevo y en lo que se toque, con lint
     `clippy::undocumented_unsafe_blocks` por módulo; la deuda, por etapas (T-214, T-215).
  2. Se corrigen los 8 avisos y la CI compila el núcleo con `-D warnings` (T-096, que pasa a la etapa 0).
  3. `-Werror` sí y `-std` el que ya compila, sin forzar C99 en `linux-gui` (T-216).
  4. Las reglas de C se miden con un script y lo que falle va a un ticket (T-217).
  5. Se confirman las retiradas: la regla suelta desaparece y manda la RFC.

- **2026-12-14 · El aviso del cargador UEFI (decisión del usuario).** T-096 dejó fuera el aviso de
  `boot/efi/src/main.rs` (`MEM_FRAMEBUFFER` sin usar): es zona crítica y otro crate, y la pregunta 2
  hablaba del núcleo. Se corrige y la regla 8 se extiende al cargador (T-218).

- **2026-12-15 · Regla 11 y preocupaciones (decisión del usuario).** Tras T-216 el usuario pidió
  cerrar, y bien, todo lo que preocupaba del estado del proyecto. Entra la regla 11 (lo que no
  corre en la CI se borra; `legacy/` se queda como archivo con README) con T-222, el nightly fijado
  (T-219) y `// SAFETY:` en `syscall/` y `mem/` antes que el resto de la deuda (T-224).

- **2026-12-16 · Regla 12 (decisión del usuario).** «La convención principal es escribir el código
  en inglés usando prácticas de clean code, solo documentación y comentarios en español; es una
  regla de oro.» Aplicada desde T-237 (`prune_gconv` en `scripts/paquetes_base.py`,
  `scripts/sondas/t237_iconv.c`, `scripts/test_t237_gconv.py`). Queda abierta la pregunta 6.

- **2026-12-19 · Pregunta 6 (decisión del usuario): (b) y (c).** Todo el proyecto pasa a la regla 12 por zonas, un
  ticket P1 por zona con la suite completa, sin cambiar lo que hace, y `check_repo` falla con nombres en español en
  las líneas nuevas. Al inglés van solo los nombres del código; comentarios, documentación y textos de pantalla
  siguen en español. Lo programa RFC-0026 (etapa R, T-259 … T-273 y T-076).

## Criterio de aceptación

`CODING_STANDARDS.md` y `CONTRIBUTING.md` no dictan ninguna regla que no esté aquí; cada regla
aprobada tiene una comprobación o un criterio de ticket que falla si no se cumple.

## Historial

| Commit | Cambio |
|---|---|
| `bfb57fd` | creada con T-140: reglas sueltas de `CODING_STANDARDS.md`, `CONTRIBUTING.md` y `METODOLOGIA_DEPURACION.md` |
| `c36ca6a` | decisiones del usuario sobre las preguntas 1 a 5: reglas 7 a 10 aprobadas, con T-096 y T-214 … T-217 |
| `1e64684` | regla 8 aplicada (T-096): el núcleo sin avisos y con `#![deny(warnings)]`, comprobado por `scripts/verificar_reglas.py`; certificado 3175/3175/0 en la run 49448108872 |
| `86f038d` | regla 8 en el cargador UEFI (T-218, decisión del usuario): sin avisos y con `#![deny(warnings)]`; certificado 3175/3175/0 en la run 49457628389 |
| `18ce2b5` | regla 7 comprobada (T-214): `scripts/verificar_reglas.py` con la deuda congelada en `scripts/deuda_safety.txt` y clippy en `deny` en los módulos sin deuda; certificado 3175/3175/0 en la run 49505215377 (`2082e5a`) |
| `4da3542` | nightly fijado (T-219): `rust-toolchain.toml` en la raíz con `nightly-2026-12-15`, leído por `scripts/toolchain.py` en el build, clippy, las pruebas y la CI; `--comprobar` en `check_repo.py` y subida como commit propio con la suite completa; certificado 3175/3175/0 en la run 49675492342 |
| `8d71845` | regla 11 aplicada (T-222): `scripts/codigo_vivo.py` en `check_repo.py` (un `.rs` sin `mod` o un guion que nada alcanza desde los workflows, salvo excepción con motivo); 162 ficheros borrados, `legacy/` con su README; certificado 3178/3178/0 en la run 49720848833 |
| `ece7ace` | regla 10 medida (T-217): `scripts/reglas_c.py` en `check_repo.py` da cada fallo de las reglas de C con `fichero:línea`; los 8 de la primera medida, arreglados; `codigo_vivo.py` exige una clase de `unittest` en cada `scripts/test_*.py` (las tres de T-033 que no corrían); certificado 3178/3178/0 en la run 49727256002 |
| `cd89b4d` | regla 9 aplicada (T-216): todo el C del repo con `-Wall -Wextra -Werror` menos `linux-gui`, comprobado por `scripts/c_del_repo.py`; certificado 3175/3175/0 en la run 49521756768 (`958d2d4`) |
| `a74c6dd` | regla 12 (decisión del usuario, «regla de oro»): el código en inglés y con prácticas de código limpio, documentación y comentarios en español; aplicada desde T-237; pregunta 6 abierta (el código que ya existe); certificado 3183/3183/0 en la run 49738089116 |
| `85d27e2` | regla 7 en `syscall/` y `mem/` (T-224): cada `unsafe` con `// SAFETY:` y clippy en `deny` en los dos; la deuda baja de 988 a 673; `mem::plain` para ver estructuras como bytes sin relleno; su hallazgo T-243 (`mremap`), arreglado; certificado 3183/3183/0 en la run 49923784701 |
| `8f23d37`, `78f51b0` | lo que se publica se prueba (T-245, T-246, hallazgos de T-244): la CI pasa `headless_runner.py --iso --rapida` en el trabajo `iso`, que la release necesita, y el runner corta la pasada con la última `[EXCEPTION]` y rc 1 si el núcleo está parado (QMP), sin reintento; la ISO de la alpha.16 falla en 23 s en vez de colgarse; certificado 3183/3183/0 y la ISO 2812/2812/0 en la run 49946958935 |
| — | pregunta 6 decidida por el usuario el 2026-12-19: (b) y (c); la programa RFC-0026 (etapa R) |

Las fechas las da `git log`; los documentos se identifican por commit (RFC-0001, T-055).
