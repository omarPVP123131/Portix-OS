# T-268 · Parte 2: los nombres de `portix-wm`, `portix-wl`, `init` y `recuperacion` en inglés

RFC-0026 §2 y §4. Segunda y última parte de T-268: los nombres del código de `userland/bin/portix-wm`,
`portix-wl`, `init` y `recuperacion` pasan al inglés según el [glosario](../../GLOSARIO_CODIGO.md). Los
comentarios, las trazas y los textos siguen en español. **Las órdenes que teclea el usuario no cambian de
nombre** (`--sesion`, `recuperacion`, `instalar`, `pkg <verbo>`, `/dev/recuperacion`). La parte 1
([L1-particion.md](L1-particion.md)) partió `portix-wm/src/main.rs` y `portix-wl/src/real.rs` en módulos
sin renombrar nada. El método es el de T-265 y T-267 ([L2-nombres.md](../t267/L2-nombres.md)).

## Antes

- La zona tenía 419 entradas en `scripts/deuda_nombres.txt`, en 20 ficheros.
- Dos ficheros tenían nombre en español: `portix-wm/src/ventanas.rs` (la lógica de ventanas sin llamadas
  al sistema, que `scripts/test_t111_ventanas_host.py` compila sola en el anfitrión) y
  `portix-wm/src/sesion.rs` (la Terminal: un programa en un pty).
- `portix-wm` incluye dos ficheros de otras zonas con `#[path]`: `kernel/src/ui/vt.rs` (el emulador de
  terminal, de T-266) y `portix-wl/src/real.rs` (el compositor Wayland, de esta zona).
- La deuda de nombres tenía 7 722 entradas en total, en 309 ficheros.

## Cambio

**Ficheros y módulos.**

| Antes | Después |
|---|---|
| `ventanas.rs`, `mod ventanas` | `window_logic.rs`, `mod window_logic` |
| `sesion.rs`, `mod sesion` | `pty_session.rs`, `mod pty_session` |

**Qué se renombra.** 197 nombres de ítems, campos y variantes y 57 locales; 1 397 fichas de código en los
20 ficheros. Algunos:

| Antes | Después |
|---|---|
| `Sesion`, `Sesiones`, `ventanas::Estado` | `PtySession`, `Sessions`, `window_logic::WindowState` |
| `ClicMenu::{Abrir, Salir, Nada}`, `clic_menu`, `clic_para_ventanas` | `MenuClick::{Open, Exit, Nothing}`, `click_menu`, `click_is_for_windows` |
| `BARRA_TITULO`, `MENU_ANCHO`, `PESTANA_ANCHO`, `UMBRAL_ARRASTRE` | `TITLE_BAR`, `MENU_WIDTH`, `TAB_WIDTH`, `DRAG_THRESHOLD` |
| `marco`, `fijar`, `se_solapa`, `enfocar`, `mosaico`, `pestanas`, `menu_inicio` | `frame`, `set_frame`, `overlaps`, `focus`, `tile_rects`, `tabs`, `start_menu_rect` |
| `Accion` del bucle; `Accion` de Portix-Store | `Action`; `Job` |
| `tecla` (de `Sesion`), `lanzar`, `aviso` | `send_key`, `spawn`, `notice` |
| `DOOM_INSTALAR`, `DOOM_INSTALAR_GL`, `DOOM_ENTORNO`, `doom_argumentos`, `entorno_de` | `DOOM_INSTALL`, `DOOM_INSTALL_GL`, `DOOM_ENV`, `doom_args`, `env_for` |
| `COLA_SALIDA_MAX`, `COLA_LLENA`, `DECORACION_SERVIDOR`, `Pendiente`, `*_sin_corte` (portix-wl) | `TX_QUEUE_MAX`, `QUEUE_FULL`, `DECORATION_SERVER_SIDE`, `PendingWrite`, `*_inner` |
| `Vigilancia`, `ARG_SESION`, `lanzar_escritorio` (init) | `Watchdog`, `ARG_SESSION`, `launch_desktop` |
| `asistente`, `abrir`, `vaciar`, `DISPOSITIVO` (recuperacion) | `install_wizard`, `open_device`, `drain`, `DEVICE` |

Algunas decisiones:

- **Lo que teclea el usuario no cambia.** Los literales `"--sesion"`, `"instalar"`, `"/dev/recuperacion"`
  y el texto de `MENU_INSTALAR` siguen igual; solo cambia el nombre de la constante (`ARG_SESION` →
  `ARG_SESSION`). En los comentarios se dejan en español las citas de órdenes (`--sesion`,
  `recuperacion …`, `pkg <verbo> [nombre]`, `portix-wl <ruta>`).
- **El emulador de terminal no se toca.** `vt.rs` es del núcleo (T-266). Sus métodos y campos
  (`alimentar`, `celda`, `filas`, `cursor_aplicacion`, `en_alterna`, `texto_fila`, `tomar_lineas`,
  `tomar_respuesta` y `nuevo`/`tecla` del Vt) siguen igual también donde `portix-wm` los llama. Por eso
  quedan en la deuda 3 entradas de la zona: `filas` en `main_loop.rs` y `celda` y `filas` en
  `window.rs`. Salen cuando T-266 renombre `vt.rs`.
- **Mismo nombre, sentidos distintos:** `abrir` es `open` en `window_logic` pero `open_device` en
  `recuperacion`; `tecla` es `send_key` en la Terminal y `key_label` en Portix-Store; `vaciar` es `drain`
  (leer lo que queda del pty); `dueno` es `offer_owner` en las peticiones de portapapeles de portix-wl.
- Cinco nombres chocaban con otro ya existente en su función (`renombrar.py` avisa de «ya existe»):
  `nuevo` en `cambiar_escritorio` pasa a `new_ws`, `estado` en `Store::poll` a `state_text`, y los otros
  tres no llegaban a chocar (`orden_z` → `z_order`, `fila` → `row`, el `aviso` local junto al método `notice`).
- `Compositor` (la interfaz `wl_compositor` de Wayland) entra en «Identificadores permitidos» del glosario;
  con ello sale también `wl_compositor` de la deuda de `userland/linux-gui/portix_wayland_cairo.c`.

**Glosario.** Gana 20 filas: `arrastrar`, `asistente`, `barra de tareas`, `barra de título`, `botón`,
`decoración`, `desbordado`, `enfocar, foco`, `entregar`, `lanzar`, `margen`, `maximizar, minimizar`,
`mosaico`, `pantalla alterna`, `pestaña`, `puntero`, `reanudar`, `rejilla`, `umbral` y `vivo, viva`. No
se añade «menú de inicio»: el léxico tomaría `menu`, que también es inglés.

**Cómo se renombra:**

- **Dentro de la zona** se cambia cada ficha de código por su nombre nuevo. Las posiciones las da
  `code_order.strip_rust`, que deja en blanco los comentarios y los literales. Los nombres tras `.` se
  tratan como campos y los tras `::` como rutas; `..` (rangos) no.
- **Ficheros:** `git mv` de `ventanas.rs` y `sesion.rs`; `window_logic.rs` sigue sin depender de nada del
  crate, para que la prueba del anfitrión lo compile solo.
- **Comentarios:** se actualizan las citas de nombres renombrados (`window_logic::click_menu`,
  `window_logic::DRAG_THRESHOLD`, `TX_QUEUE_MAX`…) y de los ficheros nuevos.
- **Fuera de la zona:**
  - `scripts/test_t111_ventanas_host.py` compila `window_logic.rs` con el arnés en los nombres nuevos.
    Para `--antes` traduce los nombres de la API vieja (`OLD_NAMES`) antes de compilar.
  - `scripts/test_sonda_doom.py` lee los nombres nuevos (`DOOM_INSTALL`, `doom_args`…).
  - Comentarios de `headless_runner.py`, `sonda_doom.py` y `sonda_sin_base.py`, y la ruta de
    `docs/BASH_Y_TERMINAL.md`.
  - Las evidencias, el CHANGELOG de tickets cerrados y RFC-0015 no se tocan: cuentan lo que había.
  - `kernel/src/ui/vt.rs:6` cita aún `portix-wm/src/sesion.rs`; es de T-266 y se corrige allí.

**Deudas:**

- `deuda_nombres.txt`: 7 722 → 7 303 entradas (`--actualizar-deuda`), en 291 ficheros.
  - Salen 416 de las 419 de la zona; quedan las 3 del Vt.
  - Salen `VENTANAS` de `test_t111_ventanas_host.py`, `Compositor` de `test_sonda_doom.py` y
    `wl_compositor` de `portix_wayland_cairo.c`.
- `deuda_tamano.txt` sigue con 13 ficheros. Ningún fichero de la zona cambia de número de líneas (898
  líneas cambiadas, 898 quitadas); el mayor sigue siendo `portix-wm/src/main.rs`, con 749.
- `deuda_safety.txt` no cambia (`verificar_reglas.py` en verde).

## Prueba

- **Literales:** los 657 literales de cadena de la zona son iguales que en la parte 1 (los cuenta el
  lexer de Rust, no una expresión regular). Las trazas (`[WM-…]`, `[WL] …`, `[INIT] …`) y los textos no
  cambian.
- **Compilación y comprobaciones:**
  - `cargo check` de `portix-wm`, `portix-wl`, `init` y `recuperacion` con los mismos avisos que antes.
  - `scripts/build.py --no-run` completo.
  - `test_t111_ventanas_host.py` (20 pruebas `#[test]` de la lógica de ventanas en el anfitrión) y
    `test_sonda_doom.py` (15) en verde; `code_order.py`, `test_code_order.py`, `test_modulos_vivos`,
    `verificar_reglas.py` y `check_repo.py` en verde.
  - `test_t111_ventanas_host.py --antes` no compila el arnés contra `ventanas_antes.rs` (la lógica de
    `ebb3427`), porque esa versión no tiene `clic_para_ventanas`. Ya pasaba antes de este cambio: la
    versión de la parte 1 da también «el arnés no corrió».
- **Suite en QEMU:** `--trozo base` en local da 187/187/0. La suite completa la certifica la CI de este
  commit.

## Resultado

- La parte 1 quedó certificada con la suite completa en la CI: **3293/3293/0**, run 50664213553, `7acfd79`.
- La deuda de nombres baja de 7 722 a 7 303 entradas; en la zona solo quedan los 3 nombres del Vt, que son
  de T-266. T-268 queda hecho.
- Suite completa en la CI: **3293/3293/0**, run 50666522781, `ebf18af`, con todos los jobs en verde, también la suite rápida de la ISO.
