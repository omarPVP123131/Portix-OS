# T-268 · Parte 1: `portix-wm/src/main.rs` y `portix-wl/src/real.rs` partidos en módulos

RFC-0026 §2, §3 y §5. Primera parte de T-268: se parten los dos ficheros de la zona
(`userland/bin/portix-wm`, `portix-wl`, `init` y `recuperacion`) que pasaban de 800 líneas. No se
renombra nada ni cambia lo que hace el código. Los nombres pasan al inglés en la parte 2, con el mismo
método que T-261 … T-267; las órdenes que teclea el usuario no cambian de nombre.

## Antes

| Fichero | Líneas |
|---|---|
| `portix-wl/src/real.rs` | 2 612 |
| `portix-wm/src/main.rs` | 2 127 |
| `portix-wm/src/ventanas.rs` | 573 |
| `portix-wm/src/sesion.rs` | 302 |
| `portix-wm/src/font.rs` | 239 |
| `recuperacion/src/main.rs` | 229 |
| `portix-wm/src/store.rs` | 211 |
| `init/src/main.rs` | 165 |
| `portix-wl/src/main.rs` | 97 |

Los dos primeros estaban congelados en `scripts/deuda_tamano.txt` (T-260):
- **`portix-wm/src/main.rs`** juntaba la calculadora, las sesiones en pty, la Ayuda, DOOM, la ventana
  y sus datos de `/proc`, el pintado del escritorio, los argumentos y `main()`. Solo `main()` tenía
  unas 900 líneas: el arranque, el bucle de eventos entero y el cierre.
- **`portix-wl/src/real.rs`** juntaba el protocolo Wayland: los tipos, el cliente (un `impl Client`
  de 1 340 líneas, con `request` de 555), el `WaylandServer` que usa portix-wm y el servidor
  autónomo de `portix-wl --serve`.

## Cambio

### portix-wm: un fichero por responsabilidad

Es un crate binario: los submódulos se declaran en `main.rs` y viven junto a él en `src/`. Cada uno
se declara con `mod y;` y se importa con `use y::*;`, así que el resto del código los nombra igual
que antes.

| Fichero | Líneas | Qué tiene |
|---|---|---|
| `main.rs` | 749 | módulos, índices de las ventanas, menú de inicio y `main()` (arranque, bucle y cierre) |
| `main_loop.rs` | 349 | los pasos del bucle sacados de `main()` (abajo) y `Accion`, `z_order`, `top_window_at` |
| `window.rs` | 414 | `Window`: estado, pintado y los datos reales que muestra (`/proc`, VFS) |
| `draw.rs` | 324 | fondo, iconos, menú de inicio, mosaico, barra de tareas y cursor |
| `calculator.rs` | 133 | la calculadora de la ventana 3 |
| `sessions.rs` | 86 | `Sesiones` (Terminal, Editor y recuperación en su pty) y su rejilla |
| `doom.rs` | 82 | DOOM de Debian (T-226): binario, IWAD, configuración y argumentos |
| `help.rs` | 61 | la Ayuda del primer arranque y la vuelta de la consola (SIGCONT) |
| `args.rs` | 59 | `argument_present`, `argument_exec_slice` y `argument_exec_multi` |

`ventanas.rs`, `sesion.rs`, `font.rs` y `store.rs` no cambian.

**`main()` solo ya pasaba de 800 líneas.** Mover ítems enteros no bastaba, así que se sacan seis
tramos de `main()` a funciones nuevas de `main_loop.rs`:

| Función | Tramo de `main()` | Devuelve |
|---|---|---|
| `launch_wayland_clients` | lanzar los clientes de `--wayland-exec`, `--wayland-client`, `--wayland-terminal` y `--wayland-gtk4` | el pid del cliente principal (`wayland_child`) |
| `update_wayland_slots` | ajustar el marco, el título y la visibilidad de cada ranura Wayland | `slot_frames` y si hay que repintar |
| `pump_sessions` | leer lo que escriben bash, nano y `recuperacion`, y ajustar su rejilla | si hay que repintar |
| `click_client_area` | clic en el área de cliente: pestañas del Monitor, calculadora, Archivos y Store | si hay que repintar y la ruta para el Editor |
| `apply_window_action` | cerrar, minimizar o maximizar tras recorrer las ventanas | si hay que recalcular el mosaico |
| `repaint` | repintar el escritorio entero | — |

Cada tramo se copia tal cual, con menos sangría. Lo que asignaba a una variable de `main()` que solo
podía pasar a `true` o a `Some` (`needs_redraw`, `need_tiling_recalc`, `abrir_en_editor`) es una
variable local de la función que se devuelve, y el llamador hace la misma asignación. Lo mismo pasa
con `wayland_child` y `slot_frames`, que el tramo solo asignaba. Así el cuerpo no cambia.

Las únicas ediciones dentro de los cuerpos son 6. La función recibe `wins` y `z_counter` ya
prestados (`&mut [Window]`, `&mut usize`), así que no se vuelven a prestar:
- `ventanas::abrir(&mut wins, wi, &mut z_counter)` → `ventanas::abrir(wins, wi, z_counter)`;
- lo mismo en `cerrar_ventana` (2 veces), `minimizar_ventana` y `clic_ventana`;
- `for grupo in &exec_grupos` → `for grupo in exec_grupos`, porque `exec_grupos` ya es un `&[Vec<…>]`.

El orden de lo que se hace en cada vuelta del bucle no cambia: cada llamada está donde estaba su tramo.

### portix-wl: `real.rs` y la carpeta `real/`

| Fichero | Líneas | Qué tiene |
|---|---|---|
| `real.rs` | 442 | constantes, tipos del protocolo, `Args`, cola de salida, teclado y `struct Client` |
| `real/client.rs` | 706 | `impl Client`: objetos, globales, `bind`, configure, render, foco, teclado y puntero |
| `real/requests.rs` | 646 | `impl Client`: `request` (todas las peticiones del protocolo), `parse` y `receive` |
| `real/server.rs` | 594 | socket, lanzamiento de clientes, copia de buffers y `WaylandServer` |
| `real/standalone.rs` | 259 | `serve`, `stop_child`, `run*` y `run_wm_sim` (el `portix-wl --serve` autónomo) |

**`real.rs` se compila en dos crates.** Es el módulo `real` de portix-wl y, vía
`#[path = "../../portix-wl/src/real.rs"]`, el módulo `wayland` de portix-wm. Un `mod x;` sin ruta
se buscaría en un sitio distinto en cada crate. Por eso cada submódulo lleva
`#[path = "real/x.rs"]`, que se resuelve desde la carpeta de `real.rs` en los dos. `server` y
`standalone` se reexportan con `pub use`, porque portix-wm usa `wayland::WaylandServer` y
`wayland::stop_child`. `client` y `requests` solo tienen métodos de `Client`, así que no necesitan
`use`.

### Lo único que cambia en el texto del código Rust

- **Visibilidad:** 85 definiciones pasan a `pub(super)`. Son las que usa otro fichero: campos y métodos
  de `Window`, `Sesiones` y `Calculator`, las funciones de pintado y de DOOM, y los métodos de `Client`
  que se llaman entre `client.rs`, `requests.rs` y `server.rs`. Las 54 de portix-wm y las 31 de
  portix-wl no salen de su crate. Las 6 funciones nuevas de `main_loop.rs` también son `pub(super)`. En un crate binario, `pub(super)` desde un hijo de la raíz equivale
  a `pub(crate)`.
- **Las 6 ediciones de los cuerpos de `main_loop.rs`** que se listan arriba.
- Ningún trozo usaba `super::`. Ni portix-wm ni portix-wl están en la deuda de `// SAFETY:`, así que
  no hay huellas que mover.

### Herramientas y documentos

- **`scripts/test_sonda_doom.py`** leía `portix-wm/src/main.rs` y `portix-wl/src/real.rs` como
  texto. Ahora lee el módulo y sus submódulos (`wm()` y `wl()`), con las mismas comprobaciones.
- Ningún documento vigente cita estos ficheros con `fichero:línea`.
- **Deudas:**
  - **`deuda_tamano.txt`:** baja de 15 a 13 ficheros. Salen los dos.
  - **`deuda_nombres.txt`:** cada nombre congelado sigue en la línea de cada fichero donde aparece.
    Al partir, los 125 de `main.rs` y los 34 de `real.rs` se reparten entre los trozos, y algunos
    aparecen en varios. Por eso las entradas pasan de 7 638 a 7 722, sin ningún nombre nuevo: los
    nombres congelados distintos siguen siendo 4 193. Cada nombre de un trozo estaba ya en la deuda
    del fichero original (lo comprueba `notas/t268/deuda.py`). La parte 2 los traduce.

## Prueba

- **El texto del código Rust es el mismo.** Se compararon las líneas con contenido de HEAD con las del
  módulo y sus submódulos, sin sangría, sin contar lo que añade el corte:
  - las cabeceras, `use super::*;`, los `mod`, los `#[path]` y los globs;
  - `pub(super)`;
  - las envolturas `impl Client {` … `}`;
  - en `main_loop.rs`, las firmas, las variables que se devuelven y las llamadas que sustituyen a cada
    tramo, con las 6 ediciones deshechas.

  No falta ni sobra ninguna línea: las 1 966 de `main.rs` y las 2 513 de `real.rs` están todas
  después.
- **Las trazas no pueden cambiar:** los literales de cadena de la zona son los mismos 653 de antes. Se
  añaden solo las 4 rutas de los `#[path = "real/…"]`, que no son trazas.
- **Compilación:**
  - `cargo check` de portix-wm y portix-wl con los mismos 2 avisos de antes en cada uno
    (`static mut CLIP` de `real.rs`);
  - `scripts/build.py`.
- **Herramientas:** `test_sonda_doom.py`, `test_code_order.py`, `code_order.py`, `test_modulos_vivos`,
  `verificar_reglas.py` y `check_repo.py`.
- **Suite en QEMU:** `--trozo base` en local, que incluye el escritorio, la Terminal y los clientes
  Wayland. La suite completa la certifica la CI del commit (`[suite completa]`).

## Resultado

- Ningún fichero de la zona pasa de 800 líneas. El mayor de los partidos es `portix-wm/src/main.rs`,
  con 749, y `main()` baja de 902 a 665.
- En local pasan `cargo check`, `build.py`, `test_modulos_vivos`, `code_order.py`,
  `verificar_reglas.py` y `check_repo.py`.
- `--trozo base` en local: 187/187/0.
- Suite completa en la CI: **3293/3293/0**, run 50664213553, `7acfd79`. En la misma run, la suite rápida de la ISO
  dio 2885/2886: la TEST 4058 (DR6 por `PTRACE_GETTRAPINFO`, del núcleo) no recibió la trampa de la
  ranura 0; se abre T-277.
- Los nombres en español de la zona pasan al inglés en la parte 2, sin tocar las órdenes que teclea el
  usuario.
