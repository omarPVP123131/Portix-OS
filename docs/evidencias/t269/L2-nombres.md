# T-269 · Parte 2: los nombres de `userland/bin/` en inglés

RFC-0026 §2 y §4. Segunda y última parte de T-269: los nombres del código de `userland/bin/` (sin
`test_posix`, que es T-270) pasan al inglés según el [glosario](../../GLOSARIO_CODIGO.md). Los
comentarios, las trazas, las órdenes que escribe el usuario, los textos de pantalla y **los nombres de
los programas** siguen igual. La parte 1 ([L1-particion.md](L1-particion.md)) partió los cuatro
ficheros grandes en módulos sin renombrar nada. El método es el de T-264 … T-268
([L2-nombres.md](../t266/L2-nombres.md)).

## Antes

- La zona tenía 951 nombres en `scripts/deuda_nombres.txt`, en 49 ficheros de 36 programas (después
  de la parte 1, repartidos entre los submódulos). El comprobador encontró 662 nombres distintos.
- Lo que más tenía: `pkg` (330 apariciones de nombres en 11 ficheros), `dbg` (303), `portix-bench`
  (168) y `sh` (67).
- Tres ficheros de `pkg` tenían nombre en español: `espacio.rs`, `presupuesto.rs` y
  `sha256_estado.rs`. Dos programas también (`paralelo` y `recuperacion`), pero son nombres que el
  usuario escribe.
- La deuda de nombres tenía 6 742 nombres en 269 ficheros, y la de nombres de fichero, 195.

## Cambio

**Qué se renombra.** Cada programa es un *crate* propio y ningún nombre de la zona se usa fuera de ella
(`portix-rt` y los demás *crates* ya están en inglés desde T-267). Así que todos los nombres se cambian
en todas las fichas de código de la zona, sin distinguir ítems de locales.

| Grupo | Nombres |
|---|---|
| Ítems, campos y variantes (tipos, funciones, constantes, estáticos, módulos) | 306 |
| Locales y parámetros | 353 |
| Se quedan (los busca por su nombre el núcleo o la suite) | 3 |
| Ficheros | 3 (`git mv` y su línea `mod`) |

En total, 4 808 fichas en 66 ficheros de 36 programas. Muestra de la tabla (la completa está en
`notas/t269/l2/traducciones.py`, fuera del repositorio):

| Antes | Después |
|---|---|
| `Simbolo`, `Instruccion`, `decodificar`, `VENTANA`, `simbolizar`, `leer_simbolos` | `Symbol`, `Instruction`, `decode`, `WINDOW`, `symbolize`, `read_symbols` |
| `lanzar_trazado`, `esperar_parada`, `paso_instruccion`, `paso_sobre_llamada` | `spawn_traced`, `wait_stop`, `step_instruction`, `step_over_call` |
| `poner_condicion_n`, `leer_condicion`, `describir_condicion`, `armar_watch_rango` | `set_condition_n`, `read_condition`, `describe_condition`, `arm_watch_range` |
| `Paquete`, `Indice`, `Firma`, `Clave`, `Necesidad`, `Estimacion`, `TarFlujo`, `Manejador` | `Package`, `Index`, `Signature`, `Key`, `Need`, `Estimate`, `TarStream`, `Handler` |
| `cargar_indice`, `verificar_firma`, `verificar_en_claro`, `gunzip_miembro`, `esta_instalado` | `load_index`, `verify_signature`, `verify_cleartext`, `gunzip_member`, `is_installed` |
| `Sha256::nuevo`, `actualizar`, `terminar` | `Sha256::new`, `update`, `finish` |
| `Rango`, `Longitud`, `arbol`, `arbol_inverso` (LZMA de `xz.rs`) | `RangeDecoder`, `LenDecoder`, `bit_tree`, `reverse_bit_tree` |
| `EstadoTrabajo::{Ejecutando, Detenido, Hecho}`, `Trabajo`, `TRABAJOS`, `ENTORNO` | `JobState::{Running, Stopped, Done}`, `Job`, `JOBS`, `ENV` |
| `entorno_get`, `expandir_variables`, `esperar_primer_plano`, `codigo_de_estado` | `env_get`, `expand_variables`, `wait_foreground`, `exit_code_of` |
| `carga_cpu`, `estres_forkexec`, `medir_desalojo`, `rafaga_teclas`, `PilaHilo` | `cpu_load`, `forkexec_stress`, `measure_preemption`, `key_burst`, `ThreadStack` |

| Fichero antes | Fichero después |
|---|---|
| `pkg/src/espacio.rs` | `pkg/src/space.rs` |
| `pkg/src/presupuesto.rs` | `pkg/src/budget.rs` |
| `pkg/src/sha256_estado.rs` | `pkg/src/sha256_state.rs` |

**Lo que no cambia:**

- `quemar_fnv` y `quemar_collatz` (`portix-bench`) y `zona_de_parcheo` (`wp-demo`) son símbolos
  `#[no_mangle]`. El profiler de la suite los busca en `/proc/profiler` y `kernel/src/process/scheduler.rs`
  parchea `zona_de_parcheo` en caliente. Cambiarlos cambiaría las trazas. Siguen en la deuda.
- `paralelo` y `recuperacion` son nombres de programa y el glosario no los traduce. Siguen en
  `scripts/file_name_debt.txt`.
- Las subórdenes (`portix-bench escala`, `vdso-check ajuste`…), las claves de `/proc` (`vida_sc`) y
  las cadenas.

**Decisiones de traducción:**

- Siguen el glosario. Cuando el glosario da un término para otro sentido, gana el sentido del código, y
  queda apuntado aquí:
  - `espacio` → `space` (espacio en disco; el glosario da `namespace`);
  - `trabajo` → `work` en `paralelo` (cálculo; `job` es el trabajo del shell);
  - `archivo` → `file` (fichero de `/proc`; el glosario da `archive`);
  - `fichero` → `file_name` (es el nombre);
  - `vencido` → `timed_out`;
  - `destino` → `dest`, como en las zonas anteriores.
  - En el LZMA se usan los nombres del formato: `RangeDecoder`, `LenDecoder`, `bit_tree`.
- Choques resueltos a mano:
  - `vuelta` es la tubería de vuelta en `portix-bench` (`back_pipe`) y un contador de vueltas en
    `vdso-check` (`round`);
  - en `curl_main`, `puerto` pasa a `port_arg`, porque la función ya tiene un `port`;
  - en `env::execute`, `ruta` pasa a `full_path`, por el `path` de `$PATH`;
  - en `paralelo`, la función `esperado` pasa a `expected_of`, por la tabla `expected`;
  - `sin_tam` pasa a `no_size`, porque `unsized` es palabra reservada;
  - `terminó` y `dueño`, con tilde y eñe, se renombran a mano (`exited`, `owner`).

**Cómo se renombra:**

- Solo fichas de código: las posiciones las da `code_order.strip_rust`, que deja en blanco comentarios y
  literales. `renombrar.py --comprobar` avisa de los choques dentro de una función. Quedan cuatro
  avisos, y son campos de un literal de estructura (`value: valor` → `value: value`, válido).
- Las 12 citas entre comillas invertidas de los comentarios que nombran un ítem renombrado (`TarFlujo`,
  `gunzip_miembro`, `actualizar`…) apuntan al nombre nuevo. Las que son órdenes, formatos o sintaxis
  de C se quedan.
- Un documento vigente citaba nombres viejos: `docs/COMPILACION_GUI_LINUX.md` (`p.provee`, `p.nombre`, `buscados` de `pkg/src/deb.rs`), que pasa a `p.provides`, `p.name` y `wanted`. Ningún guion cita los nombres o los ficheros viejos de la zona; de paso, un comentario de `scripts/agregar_trozos.py` cita ya `vt_screen.rs` (T-266).

## Prueba

- Ficha a ficha, el código de los 66 ficheros (sin comentarios ni literales) es el mismo que en `HEAD`.
  Hay el mismo número de fichas, y cada ficha distinta es uno de los 663 pares (viejo, nuevo) de la
  tabla: ningún otro cambio.
- Los 5 214 literales de cadena de `userland/bin/` (sin `test_posix`) son los mismos, así que las
  trazas y las órdenes tampoco cambian.
- `cargo check` del *workspace* de userland sin errores y con los mismos avisos que antes. Compila la
  build completa. Pasan `code_order`, `verificar_reglas` y `check_repo.py`.
- Pasan las pruebas del anfitrión que leen fuentes de la zona: `test_serie_sin_binarios`, `test_t058_border_host`,
  `test_t225_fuzz`, `test_t111_ventanas_host`, `test_t227_fuente_host` y `test_repo_structure`, y las tres
  pruebas `#[cfg(test)]` de `pkg/src/budget.rs` compiladas para el anfitrión.
- Suite local `--trozo base` con la imagen nueva: **187/187/0**.
- Ningún fichero de la zona pasa de 800 líneas.

## Resultado

- En la zona solo quedan en la deuda los tres símbolos de arriba. Ningún nombre de fichero en español
  salvo los dos programas.
- La deuda de nombres baja de 6 742 a 5 810, y la de nombres de fichero, de 195 a 192.
- La parte 1 quedó certificada con la suite completa en la CI: **3305/3305/0**, run 50738290257, `2a138d0`.
- Suite completa en la CI: **3305/3305/0**, run 50740752130, `d458014`, con todos los jobs al primer intento. T-269 queda hecho.
