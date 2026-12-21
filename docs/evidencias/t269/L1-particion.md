# T-269 · Parte 1: los cuatro programas grandes de `userland/bin/` partidos en módulos

RFC-0026 §2, §3 y §5. Primera parte de T-269. La zona es `userland/bin/` (sin `test_posix`, que es
T-270, ni `portix-wm`/`portix-wl`/`init`/`recuperacion`, que ya ordenó T-268). En esta parte se parten
sus cuatro ficheros de más de 800 líneas. No se renombra nada ni cambia lo que hace el código. Los
nombres pasan al inglés en la parte 2, con el mismo método que en T-261 … T-268. Los nombres de los
programas no cambian.

## Antes

| Fichero | Líneas |
|---|---|
| `userland/bin/dbg/src/main.rs` | 2 749 |
| `userland/bin/portix-bench/src/main.rs` | 1 611 |
| `userland/bin/python/src/main.rs` | 1 211 |
| `userland/bin/sh/src/main.rs` | 935 |

Los cuatro estaban congelados en `scripts/deuda_tamano.txt` (T-260).

- `dbg` juntaba en un fichero la tabla de símbolos, los puntos de parada y de vigilancia, la
  inspección por `/proc`, la sesión con `ptrace`, las condiciones evaluadas por el núcleo y sus seis
  ensayos.
- `portix-bench` juntaba todas las mediciones: carga de CPU nombrada, tuberías, escalado, fork y
  COW, estrés de fork/exec, planificación, metadatos, reparto de llamadas y escritura a disco.
- `python` juntaba valores, evaluador, intérprete, separadores léxicos y autodiagnóstico.
- `sh` juntaba el entorno, el control de trabajos y la ejecución de órdenes.

## Cambio

### Un fichero por responsabilidad

Cada programa pasa a tener `main.rs` más submódulos hermanos (`src/<nombre>.rs`). Los ficheros nuevos
se declaran con `mod y;` y se reexportan con `use y::*;`, así que todo sigue viéndose igual que antes
y no cambia ninguna llamada. Cada submódulo empieza con `use super::*;`.

| Fichero | Líneas | Qué tiene |
|---|---|---|
| `dbg/src/main.rs` | 424 | cabecera, utilidades de línea de órdenes, trazador del núcleo, ayuda y `main` |
| `dbg/src/target.rs` | 126 | tabla de símbolos de `/proc/<pid>/symbols` y memoria del objetivo |
| `dbg/src/breakpoints.rs` | 197 | puntos de parada persistentes (`/tmp/dbg-<imagen>.bps`) |
| `dbg/src/watchpoints.rs` | 280 | vigilancia por hardware (DR0-DR3) y `--buftest` |
| `dbg/src/inspect.rs` | 206 | símbolos, volcado, desensamblado e inspección por `/proc` |
| `dbg/src/stepping.rs` | 393 | sesión `ptrace`, paso a paso, paso sobre llamada y pila |
| `dbg/src/conditions.rs` | 336 | `break … if` y vigilancia con expresión (`--wcondtest`) |
| `dbg/src/ranges.rs` | 256 | dos cláusulas y rango (`--rangetest`) |
| `dbg/src/condition_language.rs` | 589 | cuatro cláusulas en dos grupos (`--ortest`, `--condtest`, `--session`) |
| `portix-bench/src/main.rs` | 148 | TSC, `arg_str` y `main` |
| `portix-bench/src/cpu_load.rs` | 77 | carga de CPU nombrada para el profiler |
| `portix-bench/src/scaling.rs` | 380 | tuberías entre CPU, hilo y escalado con dos CPU |
| `portix-bench/src/fork.rs` | 435 | munmap tras fork, COW, perfil de exec y estrés de fork/exec/wait |
| `portix-bench/src/scheduling.rs` | 284 | teclado desde la otra CPU, desalojo y lector de stdin frente al WM |
| `portix-bench/src/profiles.rs` | 325 | contadores del núcleo, metadatos, reparto de llamadas y escritura a disco |
| `python/src/main.rs` | 209 | autodiagnóstico, lectura de ficheros y del REPL, `main` |
| `python/src/value.rs` | 151 | `PyValue` y `PyEnv` |
| `python/src/evaluator.rs` | 527 | `PyEvaluator` |
| `python/src/interpreter.rs` | 221 | `PyInterpreter` |
| `python/src/parsing.rs` | 133 | separadores que respetan los paréntesis |
| `sh/src/main.rs` | 177 | estado global, `main` y bucle del REPL |
| `sh/src/environment.rs` | 83 | entorno (`export`, `unset`) y expansión de `$VAR` |
| `sh/src/jobs.rs` | 191 | control de trabajos POSIX |
| `sh/src/execute.rs` | 507 | orden simple, redirecciones, tuberías y `&&`/`||` |

**Los cuatro ficheros los parte un guion** (el de T-268, con otra configuración). Recibe una lista de
líneas del original, cada una con su destino. Los cortes caen en los separadores de sección que ya
tenía cada fichero; en `portix-bench`, el comentario de cabecera del estrés de fork/exec, que estaba
suelto delante de las tuberías, va con `fork.rs`.

**Lo único que cambia en el texto del código Rust:**

- las cabeceras `//!` y los `use super::*;`;
- los `mod` y `use` de los submódulos;
- `pub(super)` en los 109 ítems y campos que usa otro submódulo (dbg 52, portix-bench 18, python 5,
  sh 34). Los pone un guion a partir de los errores de `cargo check`, y a mano los tres que estaban
  en una línea con varias constantes o campos (`SIGSTOP`, `SIGTSTP` y tres campos de `Trabajo`).

No hace falta adelantar ningún nombre de la parte 2: `code_order.py --actualizar-deuda` reparte la
deuda de nombres de cada `main.rs` entre sus submódulos.

## Prueba

- Las líneas de Rust son las mismas que en `HEAD`, salvo lo de arriba. Lo comprueba un guion que
  compara, línea a línea y sin sangría, cada `main.rs` de `HEAD` con el `main.rs` y los submódulos
  de ahora: no falta ninguna línea y solo sobran las de la lista.
- Los 1 575 literales de cadena de los cuatro programas no cambian, así que las trazas tampoco.
- `cargo check` de los cuatro programas sin errores y con los mismos cuatro avisos de `portix-bench`
  que antes (tres `unsafe` innecesarios alrededor de `__cpuid` y un `mut` de más); compila la build
  completa.
- Pasan `code_order`, `verificar_reglas`, `test_sin_banners_falsos` (el banner de Python sigue en
  `python/src/main.rs`) y `check_repo.py`.
- Ningún fichero de la zona pasa de 800 líneas. El mayor de los partidos es
  `dbg/src/condition_language.rs`, con 589.
- La deuda de tamaño baja de 8 a 4 ficheros. La de nombres pasa de 6 757 nombres en 252 ficheros a
  6 742 en 269: cada submódulo hereda los nombres de su `main.rs` que usa, y los nombres que ya están
  congelados en otro fichero se quitan de la lista de la zona. Ninguno se añade.
- Suite completa en la CI: **3305/3305/0**, run 50738290257, `2a138d0`, con todos los jobs al primer intento.
