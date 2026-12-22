# T-271 · Parte 3c: los últimos nombres en español, y la deuda de nombres a 0

RFC-0026 §1 y §4. Es la última entrega de la parte 3 de T-271. Después de la 3b, en la deuda de nombres
quedaban 10 entradas: 7 nombres del núcleo y de userland y 3 claves del núcleo escritas como argumentos
con nombre en una prueba del anfitrión. Esta parte los quita todos. Lo que hace el código no cambia.

## Antes

`scripts/names_debt.txt` tenía 10 entradas en 6 ficheros:

| Fichero | Nombres |
|---|---|
| `kernel/src/arch/isr_handlers/mem_intrinsics.rs` | `cola`, `palabras` |
| `kernel/src/bootinfo.rs` | `direccion_fisica` |
| `userland/bin/wp-demo/src/main.rs` | `zona_de_parcheo` |
| `userland/bin/portix-bench/src/cpu_load.rs` | `quemar_fnv`, `quemar_collatz` |
| `userland/bin/portix-bench/src/scaling.rs` | `quemar_fnv` |
| `scripts/test_baseline.py` | `ext2_ciclos_escritura`, `ext2_ciclos_volcado`, `ext2_volcados` |

## Cambio

- **`mem_intrinsics.rs`:** los operandos de `asm!` `cola` y `palabras` pasan a `tail` y `words`, también
  en las plantillas (`{tail}`, `{words}`). Los comentarios siguen en prosa.
- **`bootinfo.rs`:** `direccion_fisica()` pasa a `physical_address()`. Ningún sitio la llama.
- **`wp-demo`:** `zona_de_parcheo` pasa a `patch_zone`. Es la función que el programa parchea para
  probar la escritura de código. Nada la busca por su nombre.
- **`portix-bench`:** `quemar_fnv` y `quemar_collatz` pasan a `burn_fnv` y `burn_collatz`. Son las dos
  funciones con nombre que el profiler del núcleo atribuye en `/proc/profiler`. Por eso cambian con
  ellas:
  - el texto de la línea `[CPU-BENCH]`, que las nombra;
  - las claves que busca `_check_top_symbols` de `scripts/headless/serial_io.py` en la salida de
    `/proc/profiler` (`hot.get("burn_fnv")`, `hot.get("burn_collatz")`);
  - la cita de un comentario de `kernel/src/process/scheduler.rs`.

  No cambian ni la traza `[CPU-BENCH-SHARE] quemar_fnv=…% quemar_collatz=…%`, que la comprobación lee
  con su regex, ni el nombre de la comprobación («Profiler: top de simbolos reales
  (quemar_fnv/quemar_collatz) coincide con TSC»). Un comentario en `cpu_load.rs` lo explica.
- **`test_baseline.py`:** las tres claves de `/proc/disk_profile` se pasaban a `dict.update` como
  argumentos con nombre, así que contaban como identificadores. Ahora van en un diccionario literal, como
  cadenas. Son las claves que escribe el núcleo (`procfs/reports.rs`) y no cambian.

## Prueba

- **`kernel.bin` sale idéntico byte a byte** al de la parte 3b.
- `wp-demo`: las secciones `.text` y `.rodata` son idénticas. Solo cambia el nombre del símbolo.
- `portix-bench`: el desensamblado tiene las mismas instrucciones, sin contar las direcciones ni el
  orden. El enlazador coloca las funciones de otra manera porque cambia su nombre. En `.rodata` solo
  cambia el texto de la línea `[CPU-BENCH]`. `nm` muestra `burn_fnv` y `burn_collatz`, que son los nombres
  que leerá el profiler.
- `build.py --no-run` construye todas las imágenes. Pasan las pruebas del anfitrión y `check_repo.py`.
- **Suite completa en la CI:** **3305/3305/0**, run 50936476937, `386b467`, con todos los jobs al primer intento. También pasa
  `_check_top_symbols`, que ya busca `burn_fnv` y `burn_collatz` en `/proc/profiler`. Con esto, T-271 queda hecho.

## Resultado

- **Deuda de nombres: 0.** `code_order.py` no deja entrar ningún identificador en español en
  `kernel/`, `boot/`, `userland/`, `modules/` ni `scripts/`.
- La deuda de tamaño y la de nombres de fichero siguen a 0.
- Con las partes 1, 2, 3a, 3b y 3c, `scripts/` queda en inglés y ordenado en paquetes. Fuera de T-271
  queda T-285: los flujos de `.github/workflows/`, que el comprobador todavía no mira.
