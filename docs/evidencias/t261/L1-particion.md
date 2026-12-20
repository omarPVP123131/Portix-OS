# T-261 · Parte 1: `kernel/src/process/` partido en módulos

RFC-0026 §2, §3 y §5. Primera parte de T-261: se parten los ficheros gigantes de `process/` por
responsabilidad, sin renombrar nada y sin cambiar lo que hace. Los nombres pasan al inglés en la parte 2.

## Antes

| Fichero | Líneas |
|---|---|
| `process/mod.rs` | 6 553 |
| `process/signals.rs` | 1 800 |
| `process/scheduler.rs` | 1 231 |
| `process/types.rs` | 805 |

Los cuatro estaban congelados en `scripts/deuda_tamano.txt` (T-260). `mod.rs` mezclaba la tabla de
procesos, las tuberías, epoll, las pseudoterminales, las colas de mensajes, inotify, la depuración,
las credenciales, `fork`, `exec`, la salida y la recogida, y la tabla de descriptores.

## Cambio

**`process/mod.rs` → 18 submódulos.** `mod.rs` se queda con la tabla de procesos, las constantes, los
despertares diferidos, `with_process` e `init` (356 líneas). Cada submódulo se declara con `mod x;` y se
reexporta con `pub use x::*;`, así que todas las rutas `crate::process::…` siguen igual y no cambia
ninguna llamada fuera de `process/`.

| Módulo | Líneas | Qué tiene |
|---|---|---|
| `pipe.rs` | 557 | tuberías anónimas y FIFO con nombre |
| `reaping.rs` | 234 | zombis, `init` como padre de los huérfanos, subreaper |
| `event_fd.rs` | 280 | eventfd, epoll, timerfd y signalfd |
| `pty.rs` | 377 | pseudoterminales, termios y disciplina de línea |
| `mqueue.rs` | 79 | colas de mensajes POSIX |
| `fs_notify.rs` | 296 | fanotify e inotify |
| `access.rs` | 290 | ranura y pid nuevos, proceso actual, instantáneas, registros |
| `debug.rs` | 641 | puntos de vigilancia, trazado, condiciones de breakpoint, trampas |
| `tty.rs` | 239 | anillo de entrada de la terminal serie |
| `job_control.rs` | 347 | detener, continuar, ceder la CPU, hijos esperables |
| `credentials.rs` | 475 | uid y gid, grupos, sesión, límites |
| `create.rs` | 341 | crear un proceso desde un ELF |
| `fork.rs` | 409 | `fork` |
| `dispatch.rs` | 271 | proceso en ejecución por CPU, pilas diferidas, fin de un hilo |
| `exit.rs` | 447 | salida y liberación del espacio de direcciones |
| `fd.rs` | 303 | tabla de descriptores |
| `thread.rs` | 474 | grupos de hilos y `clone` de hilos |
| `exec.rs` | 275 | `exec` desde un hilo y su transacción |

**`signals.rs` → 4 submódulos** en `process/signals/`: `frame.rs` (marco de señal y terminación),
`delivery.rs` (entrega y envío), `sigreturn.rs` (excepciones y `sigreturn`) y `posix_api.rs` (permisos,
`kill`, `sigprocmask`, `sigaction`, `alarm`). `signals.rs` se queda con las constantes, las acciones por
defecto y la telemetría (424 líneas).

**`scheduler.rs` → 3 submódulos** en `process/scheduler/`: `affinity.rs`, `pick.rs` y `wake.rs`.
`scheduler.rs` se queda con el cambio de contexto (`schedule_tick`, el trampolín de salida; 562 líneas).

**`types.rs`: 805 → 674 líneas.** Tenía una segunda copia, vieja y muerta, de 15 constantes y 14
estructuras de tuberías, epoll, pseudoterminales, colas e inotify (por ejemplo, `EpollEvent` sin
`_pad0`). Dentro de `process` mandaba la copia de `mod.rs`, que tapaba al glob `pub use types::*`. Al
mover esas definiciones a submódulos, los dos globs chocaban; se borra la copia muerta.

**Lo único que cambia en el texto del código:**

- 10 funciones privadas que ahora se llaman desde un módulo hermano pasan a `pub(super)`.
- En los submódulos de `signals/` y `scheduler/`, `super::` pasa a `super::super::` para seguir
  nombrando lo mismo.
- Esa reescritura cambia la huella de 5 bloques `unsafe` de `signals/delivery.rs`. Se les escribe su
  `// SAFETY:` en vez de reañadirlos a la deuda: `scripts/deuda_safety.txt` baja de 657 a 652.
- `event_fd.rs`, `fs_notify.rs`, `mqueue.rs` y `scheduler/wake.rs` no tienen deuda de `// SAFETY:` y
  llevan `#![deny(clippy::undocumented_unsafe_blocks)]`.

**Herramientas:**

- `scripts/rust_source.py` lee un módulo con todos sus submódulos. Lo usan las pruebas de anfitrión que
  buscaban código en `process/mod.rs`, `signals.rs` o `scheduler.rs` (`test_sonda_t022`,
  `test_sonda_t023`, `test_t033_exec_owner_host`, `test_t033_exit_contract_host`,
  `test_t033_tlb_reclamation`).
  - Dos pruebas dependían de la posición dentro de un solo fichero. Ahora buscan el final de la
    función por su llave de cierre (`t022`) o la llamada `cerrar_lider_dormido(` en vez del nombre
    suelto, que aparece en un comentario del planificador (`tlb_reclamation`).
- `code_order.py --actualizar-deuda`: un nombre congelado que se va de su fichero a otro sigue al
  código. El conjunto de nombres congelados no cambia (6 057 distintos). Las entradas por fichero bajan de
  11 903 a 11 621 porque un nombre que ya estaba congelado en otro fichero no se repite. Prueba nueva:
  `test_update_moves_a_frozen_name_with_its_code` (21 pruebas).
- `deuda_tamano.txt`: 41 → 37 ficheros.
- Los documentos vigentes que citaban una línea movida apuntan a la nueva: `docs/STORAGE.md` (dos citas)
  y RFC-0025.

## Prueba

- El texto del código es el mismo. Comparando las líneas de `process/` antes y después, solo cambian las
  de arriba: cabeceras, declaraciones `mod`/`pub use`, `pub(super)`, `super::super::`, los
  `// SAFETY:`, los `deny` y las copias muertas de `types.rs`.
- Los literales de cadena de `process/` son los mismos (377 antes y después), así que las trazas no
  pueden cambiar.
- `cargo check` del núcleo, `scripts/build.py`, `clippy_safety.py`, `verificar_reglas.py`,
  `code_order.py` (21 pruebas), las pruebas de anfitrión de arriba y `check_repo.py`.
- Suite en QEMU: `--trozo base` en local; la suite completa la certifica la CI del commit
  (`[suite completa]`).

## Resultado

Ningún fichero de `process/` pasa de 800 líneas; el mayor es `debug.rs`, con 641. Los resultados de la
suite se anotan en la parte 2, junto con los renombres.
