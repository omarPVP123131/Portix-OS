# T-266 · Parte 2: los nombres de `console/`, `ui/`, `graphics/`, `system/`, `time/`, `util/` y `main.rs` en inglés

RFC-0026 §2 y §4. Segunda y última parte de T-266: los nombres del código de la zona pasan al inglés
según el [glosario](../../GLOSARIO_CODIGO.md). Los comentarios, las trazas, las órdenes que escribe el
usuario y los textos de pantalla siguen en español. La parte 1 ([L1-particion.md](L1-particion.md))
partió los cinco ficheros grandes en módulos sin renombrar nada. El método es el de T-264 y T-265
([L2-nombres.md](../t265/L2-nombres.md)).

## Antes

- La zona tenía 464 nombres en `scripts/deuda_nombres.txt`, en 26 ficheros. El comprobador encontró
  340 nombres distintos: 205 ítems (tipos, variantes, constantes, estáticos, funciones y campos) y
  135 locales y parámetros. 44 se usaban también fuera de la zona.
- Seis ficheros de la zona tenían nombre en español: `console/terminal/commands/consola.rs`,
  `system/autocomprobacion.rs`, `system/nombres_linux.rs`, `system/recuperacion.rs`,
  `ui/escritorio.rs` y `ui/pantalla_vt.rs`.
- `kernel/src/ui/vt.rs` se compila también en `userland/bin/portix-wm` (`#[path]`) y en las pruebas del
  anfitrión `test_t111_vt_host.py` y `test_t112_consola_host.py`. T-268 dejó sus nombres para aquí.
- La deuda de nombres tenía 7 228 nombres en 282 ficheros, y la de nombres de fichero, 201.

## Cambio

**Qué se renombra.**

| Grupo | Nombres | Dónde |
|---|---|---|
| Ítems y locales solo de la zona | 296 | 1 723 fichas en 33 ficheros de la zona |
| Ítems usados fuera | 44 | además, 77 fichas en 23 ficheros de fuera (`syscall/`, `process/`, `procfs`, `elf.rs`, `mem/paging`) |
| API de `Vt` en `portix-wm` | — | 23 fichas en `main_loop.rs`, `pty_session.rs` y `window.rs` |
| Ficheros | 6 | `git mv` y su línea `mod` |

Muestra de la tabla (la completa está en `notas/t266/l2/traducciones.py`, fuera del repositorio):

| Antes | Después |
|---|---|
| `Consola`, `Pantalla`, `Op::Celda`, `Op::Subir`, `NoHay::Sesion` | `TextConsole`, `Screen`, `Op::Cell`, `Op::ScrollUp`, `Missing::Session` |
| `Vt::nuevo`, `alimentar`, `tomar_lineas`, `tomar_respuesta`, `texto_fila`, `en_alterna`, `filas`, `celda` | `Vt::new`, `feed`, `take_lines`, `take_reply`, `row_text`, `in_alternate`, `rows`, `cell` |
| `vt::tecla`, `vt::teclas::*`, `cursor_aplicacion` | `vt::key`, `vt::keys::*`, `app_cursor` |
| `terminal_r3::ceder_pantalla`, `soltar_pantalla`, `sesion` | `hand_over_screen`, `release_screen`, `session` |
| `VentanaIf0`, `abrir_si_if0`, `escribir_si_libre` | `If0Window`, `open_if_if0`, `write_if_free` |
| `IRQ0_HUECO_*`, `IRQ0_PERDIDOS`, `IRQ0_SITIO*`, `VENTANA_PEOR_*` | `IRQ0_GAP_*`, `IRQ0_LOST`, `IRQ0_SITE*`, `WORST_WINDOW_*` |
| `NS_POR_TICK`, `TSC_ULTIMO_TICK`, `tick_objetivo`, `ticks_relativos` | `NS_PER_TICK`, `TSC_LAST_TICK`, `target_tick`, `relative_ticks` |
| `register_for_pid_con_huella`, `huella_imagen` | `register_for_pid_with_fingerprint`, `image_fingerprint` |
| `nombres_linux::NOMBRES`, `PASOS_CONSOLA`, `verificar_mitad_superior` | `linux_names::NAMES`, `CONSOLE_STEPS`, `verify_upper_half` |

| Fichero antes | Fichero después |
|---|---|
| `console/terminal/commands/consola.rs` | `console/terminal/commands/console_test.rs` |
| `system/autocomprobacion.rs` | `system/self_check.rs` |
| `system/nombres_linux.rs` | `system/linux_names.rs` |
| `system/recuperacion.rs` | `system/recovery.rs` |
| `ui/escritorio.rs` | `ui/desktop.rs` |
| `ui/pantalla_vt.rs` | `ui/vt_screen.rs` |

`Consola` no pasa a `Console` porque ya existe el `Console` del framebuffer: pasa a `TextConsole`. Tres
locales (`nombre` en `cmd_ls` y `get_profiler_report`, `linea` en `dispatch`) chocaban con un local
inglés de la misma función y pasan a `entry_name`, `sym_name` y `text_line`. El programa `recuperacion`
y la orden `escritorio` no cambian: son nombres que escribe el usuario.

**Glosario.** Gana `alimentar`, `aplicación`, `autocomprobación`, `medida` y `subir`; `tomar` anota que
sacar lo acumulado es `take`.

**Cómo se renombra:**

- Solo fichas de código: las posiciones las da `code_order.strip_rust`, que deja en blanco comentarios y
  literales. `renombrar.py --comprobar` solo avisó de las fusiones esperadas `nueva`/`nuevo` → `new`.
- Un rango `..hasta` se tomaba por acceso a campo y no se renombraba; se arregló el guion.
- El código Rust de las dos pruebas del anfitrión se renombra igual, ficha a ficha, y cargan
  `vt_screen.rs`.
- `scripts/generar_nombres_linux.py` escribe `linux_names.rs` con `NAMES`; `--comprobar` pasa.
- Las 10 huellas de `scripts/deuda_safety.txt` de los bloques que cambiaron de nombre o de fichero se
  trasladan emparejando los bloques en orden: siguen 649.
- Los documentos vigentes que citaban los nombres o los ficheros viejos (`UI.md`, `BASH_Y_TERMINAL.md`,
  `ESCRITORIO.md`, `STORAGE.md`, `ARCHITECTURE.md`, `VERSIONADO.md`, RFC-0015) y las 13 entradas de
  `scripts/auditoria/banners.json` apuntan a los nuevos.

## Prueba

- Los 7 410 literales de cadena del núcleo son los mismos antes y después, así que las trazas y las
  órdenes tampoco cambian.
- Compilan el núcleo (también la variante desechable de la TLB), `portix-wm` y la build completa
  (`build.py --no-run`), sin avisos.
- Pasan `test_t111_vt_host` y `test_t112_consola_host` (compilan `vt.rs` y `vt_screen.rs` con `rustc`),
  `test_code_order`, `test_modulos_vivos`, `test_sonda_t023`, `clippy_safety`, `verificar_reglas`,
  `verificar_semantica`, `code_order`, `generar_nombres_linux.py --comprobar` y `check_repo.py`.
- `headless_runner.py --trozo base` en local (TCG): 187/187/0.

## Resultado

- En la zona no queda ninguna entrada de la deuda de nombres ni ningún nombre de fichero en español.
- La deuda de nombres baja de 7 228 a 6 757 y la de nombres de fichero, de 201 a 195. La de
  `// SAFETY:` sigue en 649 y la de tamaño en 8.
- La parte 1 quedó certificada con la suite completa en la CI: **3305/3305/0**, run 50719948357, `4ddda97`.
- Suite completa en la CI: **3305/3305/0**, run 50722325989, `b63a58d`, con todos los jobs al primer intento. T-266 queda hecho.
