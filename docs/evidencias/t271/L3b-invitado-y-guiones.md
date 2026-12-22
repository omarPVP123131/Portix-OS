# T-271 · Parte 3b: los identificadores del invitado y de los guiones de la CI en inglés

RFC-0026 §1 y §4. Es la segunda entrega de la parte 3 de T-271, la de los nombres de dentro. Se ocupa de
lo que la parte 3a dejó fuera de `scripts/`:

- las sondas del invitado de `guest_probes/`, en C, C++, Rust, NASM y Java;
- los programas de `guest_tests/`, en C y shell;
- los guiones de la CI (`ci_suite.sh`, `ci_gui_probe.sh` y `ci_doom_probe.sh`);
- el Python incrustado en `.github/workflows/build.yml`.

Lo que hacen no cambia. Queda la **3c**: los pocos nombres del núcleo y de userland que siguen en la
deuda.

## Antes

- `scripts/names_debt.txt` tenía 308 entradas en 24 ficheros, con 257 nombres distintos. Tres eran las
  claves del núcleo de `test_baseline.py`, siete del núcleo y de userland, y el resto de las sondas y de
  los programas del invitado.
- Los guiones de la CI tenían variables en español fuera de la deuda (`limite`, `limpio`, `salida`,
  `resumen`…), porque estaban congeladas en otro fichero.
- `code_order.py` no miraba los `.cpp` ni los `.java`. Por eso `t006_cpp.cpp` y `T010Java.java` tenían 20
  nombres en español sin estar en la deuda (`fallos`, `resultado`, `Rastro`, `largo`…).

## Cambio

### Qué se renombra y qué no

- **Se renombra** todo identificador del código: funciones, tipos, campos, variables, constantes,
  etiquetas de NASM (también las locales: `.fin` → `.done`), símbolos de `global_asm!`
  (`t033_smp_cargar` → `t033_smp_load`, `t035_instruccion_escritura` → `t035_write_instruction`) y
  variables de shell. Cambian también las menciones con forma de identificador de los comentarios.
- **No se toca:**
  - el texto que imprimen las sondas. En Rust cambian solo las capturas de `format!` (`{codigo}` →
    `{exit_code}`), no el texto que las rodea (`codigo=`, `modo=`): son las trazas que la suite busca;
  - los nombres de los ficheros, la clase `T010Java` ni el `uso: t034_exit_group` que comprueba la suite;
  - los comentarios en prosa.
- Ejemplos:
  - `hilo_mata_grupo` → `thread_kills_group`;
  - `Lectura { valor, codigo, faltas }` → `Read { value, code, faults }`;
  - `tid_hilo` → `thread_tid` y `pila_fin` → `stack_end` en `t008_nasm.asm`;
  - `ceros`, `cortos`, `cortos_kernel` → `zeros`, `short_sleeps`, `short_sleeps_kernel`;
  - en los guiones, `limite` → `limit`, `salida` → `out_dir`, `limpio` → `clean`, `resumen` →
    `summary` y `fallos_cap` → `capture_failures`;
  - en `build.yml`, `marca_i`/`marca_f` → `marker_start`/`marker_end`, `cuerpo` → `body`,
    `seccion` → `section`.

### Cómo

Con guiones fuera del repo (`notas/t271/l3/`):

1. `mapa_b.py` tiene un mapa por fichero para 14 ficheros, con 287 nombres (241 distintos).
   `renombrar_b.py` lo aplica sobre un lexer de C, Rust y NASM que separa código, comentarios, cadenas y
   caracteres. Son 1 394 sustituciones.
2. `mapa_c.py` y `renombrar_c.py` hacen lo mismo con los 20 nombres de `t006_cpp.cpp` y `T010Java.java`
   (71 sustituciones).
3. A mano: los guiones de shell, el Python de `build.yml` y los símbolos de `global_asm!`. Estos van en
   cadenas, que el lexer no toca, y por eso la primera compilación no enlazaba.

El renombrador avisa cuando el nombre nuevo ya existe en el fichero. Hubo 7 avisos y se revisaron uno a
uno:

- `suma` → `sum` en `t007_rust.rs`: el `sum` que había es el método `Iterator::sum`;
- `banderas` → `flags` en `t033_smp.rs` y `t035_memory.rs`: es un campo de la estructura de `sigaction`,
  y `flags` es el parámetro de la declaración de `mmap`;
- `codigo` → `code` en `t033_smp.rs` y `t035_memory.rs`, y `estado` → `status` en `t034_exit_group.rs`:
  el nombre existente es solo el parámetro de una declaración `extern` (`_exit`, `waitpid`);
- en `t034_exit_group.rs`, `codigo` sí convivía con un parámetro `code` en el mismo ámbito
  (`let codigo = code as usize`). Allí pasa a `exit_code`.

### Arreglos que acompañan

- `scripts/audit/banners.json`: ocho guardas citan el código de las sondas y cambian con él
  (`if (failures == 0)` en `t005`, `t006`, `T010Java`, `t017` y `t018`; las de `t015_sleep.rs`,
  `t028_clock.rs` y `test_t015.sh`).
- `test_probe_doom.py` busca `--evidence "$out_dir"` y `out_dir=build/sonda-doom` en `ci_doom_probe.sh`.
- `test_t015.sh` sigue imprimiendo `fallos=` en la traza `[T015-FIFO-STATS]`; solo cambia la variable.
- `code_order.py` mira también los `.cpp` y los `.java`, con el mismo lexer que el C. Una prueba nueva de
  `test_code_order.py` lo comprueba. Los dos `.cpp` de `userland/linux-gui/` ya estaban en inglés.
- El glosario añade `repe`, el prefijo de instrucción de x86 de `repe cmpsb`, a «Identificadores
  permitidos».

## Prueba

- **Rust.** Cada una de las 6 sondas se compila antes y después con las opciones de la suite
  (`-O`, `+crt-static`). En `t028_clock` el binario es idéntico. En `t007_rust`, `t015_sleep` y
  `t035_memory` el desensamblado tiene las mismas instrucciones, sin contar las direcciones. En `t033_smp`
  y `t034_exit_group` solo cambia el signo de un desplazamiento de `lea`: un dato cambió de sitio.
- **C, C++ y NASM.** La sección `.text` es idéntica antes y después en las 7 sondas y programas de C, en
  `t006_cpp.cpp` y en `t008_nasm.asm`. `t006_cpp` además se ejecuta en el anfitrión y da `[T006-PASS]`.
- **Java.** Con `javac --release 11 -g:none`, la clase crece 6 bytes: los nombres del método
  `length_of` (antes `largo`) y del campo `failures` (antes `fallos`), que van en la tabla de constantes.
- **Cadenas.** Las cadenas de todos los ficheros cambiados son las mismas, en el mismo orden, salvo las
  capturas de `format!` y los símbolos de `global_asm!`. En los guiones de shell lo mismo, salvo las
  variables.
- El Python de `build.yml`, sacado del fichero y ejecutado antes y después sobre las mismas notas, deja el
  mismo `notas.md`.
- `bash -n` acepta los cuatro guiones.
- **Pruebas del anfitrión.** Corren 914 (las 913 de antes más la nueva de `code_order`); 6 se saltan, como
  antes, y todas pasan. `check_repo.py` pasa entero.
- **Suite completa en la CI:** **3305/3305/0**, run 50932839334, `e71825e`, con todos los jobs al primer intento.

## Resultado

- **Deuda de nombres:** baja de 308 entradas a 10, en 6 ficheros. Quedan:
  - las 3 claves que escribe el núcleo en `test_baseline.py` (`ext2_ciclos_escritura`,
    `ext2_ciclos_volcado` y `ext2_volcados`), que no son nombres de Python sino salida del núcleo;
  - los 7 nombres del núcleo y de userland de la parte 3c (`cola` y `palabras` de `mem_intrinsics.rs`,
    `direccion_fisica`, `zona_de_parcheo`, `quemar_fnv` y `quemar_collatz`).
- **Deuda de tamaño y de nombres de fichero:** siguen a 0.
- **Las órdenes documentadas no cambian.** Ni los guiones ni sus argumentos.
- **Pendiente fuera de T-271:** `code_order.py` no mira los flujos de `.github/workflows/`, y `build.yml`
  tiene variables de shell en español (`CANDIDATO`, `ETIQUETA`, `ACCION`, `EXISTE`…). Queda abierto
  como T-285.
