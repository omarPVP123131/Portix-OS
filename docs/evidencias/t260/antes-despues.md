# T-260 · Comprobador de nombres en español y de tamaño de fichero, glosario y deudas congeladas

RFC-0026 §2 y §4. Es el primer ticket de código de la etapa R. Pone el freno antes de renombrar: desde
aquí, ningún cambio puede añadir un nombre en español ni hacer crecer un fichero gigante, y cada zona
que se reordena (T-261 … T-272) baja la deuda.

## Antes

- La regla 12 de RFC-0024 (nombres del código en inglés) solo se aplicaba al código nuevo, y nadie lo
  comprobaba.
- No había tope de tamaño. `test_posix/src/main.rs` tiene 50 823 líneas, `syscall/mod.rs` 17 476 y
  `headless_runner.py` 8 311.
- No había un glosario. Cada zona habría traducido «proceso», «marco» o «vaciar» a su manera.

## Cambio

- **`scripts/code_order.py`**, en `check_repo.py`. Mira el código propio: `kernel/`, `boot/`,
  `userland/`, `modules/` y `scripts/`, en ficheros `.rs`, `.py`, `.asm`, `.S`, `.c`, `.h` y `.sh`
  seguidos por git, 541 en total. `legacy/` y las evidencias de `docs/` quedan fuera porque son
  históricas.
  - **Nombres.** Se quitan los comentarios, las cadenas y las vidas de Rust, sin mover las líneas. En
    Python se usa `tokenize`. En shell solo cuentan los nombres que el guion define (funciones,
    asignaciones, `local`, `export`, `for` y `read`). Cada identificador se parte en palabras
    (`snake_case` y `CamelCase`). Es español si una palabra está en el léxico o en el glosario, o si
    lleva tilde o eñe.
  - **Tamaño.** Ningún fichero pasa de 800 líneas.
  - **Deudas congeladas.** `scripts/deuda_nombres.txt` guarda 11 903 identificadores en 392 ficheros.
    `scripts/deuda_tamano.txt` guarda 41 ficheros con su tamaño.
  - **Cuándo falla:**
    - con un identificador en español que no esté congelado en ningún fichero;
    - con un fichero nuevo de más de 800 líneas;
    - con un fichero congelado que crece.
  - **Qué se permite.** Usar un nombre congelado desde otro fichero vale: una línea nueva puede llamar
    a una función de una zona que aún no se ha renombrado.
  - **Las deudas solo bajan.** `--actualizar-deuda` quita lo arreglado y nunca añade. `--congelar`
    solo se usó aquí. `--fichero RUTA` lista lo que queda por renombrar en un fichero.
  - Tarda unos 3 s en todo el árbol.
- **`scripts/spanish_words.txt`**: 20 090 palabras sin tildes. Se generó una vez con `wordfreq`,
  que no es dependencia de la CI. Entran dos grupos:
  - las palabras frecuentes del español que lo son al menos diez veces más que en inglés;
  - las palabras de los identificadores del árbol que son claramente más españolas que inglesas
    (detalle en la cabecera del fichero).
  - Se revisaron a mano las ambiguas: `sal`, `popa`, `seg`, `sol`, `cargo`, `temporal`… quedan
    permitidas en el glosario.
- **[`docs/GLOSARIO_CODIGO.md`](../../GLOSARIO_CODIGO.md)** reúne:
  - qué no se traduce: trazas, etiquetas de la suite, textos de pantalla, programas, ABI y opciones
    de los guiones;
  - las reglas de estilo;
  - 171 términos con su inglés y, cuando hay dos traducciones, cuándo va cada una. Ejemplos: `marco` →
    `frame`; `liberar` → `release` o `free`; `núcleo` → `kernel` o `core`;
  - las palabras y los identificadores permitidos.
  - Los términos salen de las palabras más usadas en los 11 903 identificadores congelados, así que
    cubren todas las zonas.
- **Documentación:** CONTRIBUTING («Reglas de código») y RFC-0026 §4 («Cómo quedó»).

## Prueba

- `scripts/test_code_order.py` tiene 20 pruebas:
  - partir identificadores;
  - tildes y eñes sin léxico;
  - términos y permitidas del glosario;
  - el léxico real con nombres españoles e ingleses;
  - quitar comentarios y cadenas en Rust (anidados, crudas, vidas), Python, C, NASM y shell;
  - que un nombre nuevo falla con fichero y línea, y también en un fichero nuevo;
  - que llamar a un nombre congelado desde otro fichero pasa;
  - que los comentarios en español pasan;
  - el tope de 800 y que un fichero congelado no crece;
  - que `--actualizar-deuda` quita y no añade;
  - que `legacy/` y `target/` no cuentan;
  - el árbol real en orden, `check_repo` lo ejecuta y el glosario trae los términos de RFC-0026.
- **En el árbol real**, añadiendo a `kernel/src/time/mod.rs` una función `segundos_desde_arranque`
  junto a un comentario en español y a una función `uptime_seconds`, y una línea más a
  `headless_runner.py`:

```
[FAIL] kernel/src/time/mod.rs:3: identificador en español `segundos_desde_arranque`; usa el inglés del glosario (docs/GLOSARIO_CODIGO.md)
[FAIL] scripts/headless_runner.py: 8312 líneas; estaba congelado en 8311 (scripts/deuda_tamano.txt) y no puede crecer
rc=1
```

  El comentario en español y `uptime_seconds` no fallan. Con los dos ficheros devueltos a su estado:

```
[PASS] Orden del código: ningún nombre nuevo en español ni fichero de más de 800 líneas fuera de la deuda (nombres: 11903 en 392 ficheros; tamaño: 41 ficheros)
```

## Resultado

### Lo que queda por renombrar, por zona

Identificadores congelados y ficheros que los tienen:

| Zona | Identificadores | Ficheros | Ticket |
|---|---:|---:|---|
| `scripts/` (sin el runner ni build.py) | 4 581 | 200 | T-271 |
| `userland/` (sin test_posix) | 1 417 | 76 | T-267 … T-269 |
| `kernel/src/drivers/` | 1 056 | 31 | T-263 |
| `kernel/src/syscall/` | 943 | 14 | T-076 |
| resto del núcleo: console, ui, system, time, graphics, net y la raíz de `kernel/src` | 784 | 36 | T-266 y T-265 |
| `test_posix` | 777 | 1 | T-270 |
| `kernel/src/arch/`, `mem/` y `boot/` | 731 | 19 | T-262 |
| `kernel/src/process/` | 655 | 8 | T-261 |
| `kernel/src/fs/` y `lkm/` | 493 | 5 | T-264 |
| `headless_runner.py` y `build.py` | 466 | 2 | T-272 y T-271 |
| **Total** | **11 903** | **392** | |

### Los 12 ficheros más grandes de la deuda de tamaño

| Líneas | Fichero |
|---:|---|
| 50 823 | `userland/bin/test_posix/src/main.rs` |
| 17 476 | `kernel/src/syscall/mod.rs` |
| 8 311 | `scripts/headless_runner.py` |
| 6 553 | `kernel/src/process/mod.rs` |
| 3 143 | `scripts/build.py` |
| 3 031 | `kernel/src/mem/paging.rs` |
| 2 867 | `userland/crates/portix-rt/src/syscall.rs` |
| 2 749 | `userland/bin/dbg/src/main.rs` |
| 2 612 | `userland/bin/portix-wl/src/real.rs` |
| 2 507 | `kernel/src/fs/ext2.rs` |
| 2 137 | `kernel/src/arch/isr_handlers.rs` |
| 2 136 | `userland/bin/portix-wm/src/main.rs` |

`test_code_order.py` da 20/20, y `check_repo.py` pasa con la comprobación nueva.

Límite: el léxico es una lista de palabras, no un analizador del idioma.
- Una palabra española que no esté en el léxico ni lleve tilde pasa. Se añade al glosario cuando
  aparezca.
- Una palabra inglesa que coincida con una española se permite en el glosario. Con las 7 863 palabras
  del árbol no apareció ninguna más que las ya permitidas.
