# T-272 · Parte 2: los nombres de `scripts/headless/` en inglés

RFC-0026 §2 y §4. Segunda y última parte de T-272. Los nombres del código de `scripts/headless/` y de
`scripts/headless_runner.py` pasan al inglés según el [glosario](../../GLOSARIO_CODIGO.md). Lo que imprime
la suite no cambia: ni las trazas, ni los nombres de las comprobaciones, ni el orden de las secciones.
La parte 1 ([L1-particion.md](L1-particion.md)) partió el fichero en 24 módulos sin renombrar nada. El
método es el de T-264 … T-271, con la diferencia de que esto es Python: las posiciones las da
`tokenize` y la prueba se hace sobre el AST.

## Antes

- Después de la parte 1, los 25 ficheros (el paquete y el *shim*) tenían 320 nombres en español en la
  deuda de nombres (`scripts/names_debt.txt`).
- 21 de esos nombres no son del paquete: los importa de otros guiones de `scripts/`
  (`copia_privada`, `crear_disco_patron`, `DISCOS_SILICIO` y `dentro_de_dist` de `image_paths.py`;
  `verificar_libstdcpp` y `verificar_delta` de `checks_b203.py`; `ejecutar_busybox` de `checks_t029.py`;
  `consultar_qmp` de `safe_qmp.py`; `AVISOS` de `repo_c.py`; `iniciar`, `consultas` y `PUERTO` de los
  servidores NTP y DNS; `resultados` y `por_titulo` de las comprobaciones de T-111 y T-112…).
- La deuda de nombres tenía 4 042 entradas en 240 ficheros, con 2 628 nombres distintos.

## Cambio

**Qué se renombra.** 301 nombres, en tres grupos:

| Grupo | Nombres | Dónde se cambian |
|---|---|---|
| Miembros de `PortixHeadlessRunner` (métodos, atributos, constantes de clase) | 82 | el paquete y quien los usa fuera: sondas, comprobaciones y pruebas |
| Nombres de módulo del paquete (constantes, funciones, clases) | 14 | el paquete, el *shim* y quien los importa |
| Locales y parámetros | 205 | solo en el paquete |
| Se quedan (son de otro guion) | 21 | T-271 parte 3 |

Muestra de la tabla (la completa está en `notas/t272/mapa_l2.py`, fuera del repositorio):

| Antes | Después |
|---|---|
| `ROOT_PROYECTO`, `DIST_IMAGENES`, `RUN_IMAGENES`, `ejecutar_con_limpieza`, `imagen_dentro_de_dist` | `PROJECT_ROOT`, `DIST_IMAGES`, `RUN_IMAGES`, `run_with_cleanup`, `image_inside_dist` |
| `SECCIONES_RAPIDAS`, `SECCIONES_RING3`, `TROZOS`, `RAPIDA_TROZOS` | `QUICK_SECTIONS`, `RING3_SECTIONS`, `CHUNKS`, `QUICK_CHUNKS` |
| `_seccion_activa`, `_tramos`, `traza_serie`, `seccion_actual`, `omitir_dependientes` | `_section_active`, `_spans`, `serial_trace`, `current_section`, `skip_dependents` |
| `conservar` (argumento del constructor), `_img_copia`, `_disco_iso`, `SILICIO_DISCOS` | `keep`, `_img_copy`, `_iso_disk`, `SILICON_DISKS` |
| `_teclear`, `_raton_clic`, `_pantalla_wm`, `_terminal_del_wm`, `_esperar_shell_tras` | `_type_keys`, `_mouse_click`, `_wm_screen`, `_wm_terminal`, `_wait_shell_after` |
| `verificar_ventanas_anfitrion`, `check_instalar_desde_escritorio`, `_probar_raiz_nvme` | `check_windows_on_host`, `check_install_from_desktop`, `_try_nvme_root` |
| `etiqueta`, `motivo`, `ignorar_eco`, `pausa`, `tramo`, `trozo`, `plazo`, `veredicto` | `label`, `reason`, `ignore_echo`, `pause`, `span`, `chunk`, `deadline`, `verdict` |

**Lo que no cambia:**

- Los literales: trazas, nombres de comprobaciones, la tabla de `test_posix`, las claves de
  `build/resultados.json` (`modo`, `trozo`, `pendientes`, `comprobaciones`…). `merge_chunks.py` las lee,
  y cambiarlas sería cambiar un formato.
- Las opciones de la orden (`--chunk`, `--quick`… ya estaban en inglés desde T-284).
- Los nombres que vienen de otros guiones. `AVISOS_C` (el alias de `repo_c.AVISOS`) también se queda:
  `repo_c.py` lo busca por su nombre en las listas de `gcc`. Se cambiará con su dueño en la T-271 parte 3.

**Decisiones de traducción:**

- Siguen el glosario: `tramo` → `span`, `trozo` → `chunk`, `marca` → `mark`, `etiqueta` → `label`,
  `motivo` → `reason`, `serie` → `serial`, `plazo` → `deadline`.
- Choques resueltos: `bien` → `passed` (no `ok`, porque `_rafaga_teclas_otra_cpu` ya tiene un `ok`);
  `pendiente` → `pending_item` (el atributo `pendientes` pasa a `pending`); `lista` → `items`;
  `vistas` → `seen_lines`; `esperados` → `expected_values`.
- Los métodos con prefijo de ticket lo conservan (`t022_lineas_largas` →
  `t022_long_lines`, `t023_control_trazas` → `t023_trace_control`).

**Cómo se renombra** (`notas/t272/renombrar.py`):

- Dentro del paquete y del *shim*: cada ficha `NAME` del mapa. Con Python 3.13, `tokenize` también da las
  fichas de dentro de las llaves de una f-string, así que se renombran las expresiones y no el texto. No
  hay ninguna f-string que imprima el nombre de la variable (`{x=}`).
- Además, las cadenas que nombran un atributo: el segundo argumento de `getattr`/`hasattr`/`setattr` y los
  elementos de `__all__`. En comentarios y docstrings, solo los nombres con `_` (los que se leen como
  identificador).
- Antes de renombrar se buscaron choques. Para cada función, un nombre nuevo que ya existiera en ella: solo
  salió `bien` → `ok`, y por eso es `passed`. Y para los atributos de objetos ajenos con un nombre del
  mapa: ninguno.
- Fuera del paquete solo se tocan los 96 nombres de la interfaz, como ficha `NAME`, y los argumentos con
  nombre de las llamadas a métodos del paquete (`ignorar_eco=`, `motivo=`, `conservar=`). En total, con los retoques de abajo, cambian
  48 ficheros: 30 sondas con `conservar=`, las comprobaciones de teclado, fuente, CSPRNG, frontera y T-029,
  y las pruebas del anfitrión. Quedan fuera cinco guiones con variables propias que se llaman igual:
  `base_packages`, `check_rules`, `live_code`, `plan_board` y `builder/preflight`.
- Retoques a mano en cadenas que citan un nombre: la ayuda de `--quick`/`--chunk`; las cuatro tablas que
  `merge_chunks.py` busca por su nombre en `headless/common.py`; el `mock.patch(… ".DIST_IMAGES")` de
  `test_headless_paths_b203.py`; las líneas de código que buscan `test_probe_t022.py`
  (`self._type_keys(…, pause=pause)`), `test_probe_t023.py` y `test_probe_java_version_b203.py`
  (`serial_trace`). También dos comentarios de `build.yml`, uno de `baseline.py` y los docstrings de
  `font_check.py` y `test_t048_nonblocking_reader.py`.

## Prueba

- **AST** (`notas/t272/verificar_l2.py`). Para cada uno de los 67 ficheros `.py` cambiados, se toma el
  AST de `5af2b32` y se le aplica el mapa: a todos los nombres en el paquete; fuera de él, solo a la
  interfaz y a los argumentos con nombre. También se aplican las cadenas retocadas a mano. El resultado es
  igual al AST de ahora, sin contar los docstrings. **0 ficheros distintos.** Ninguna otra cadena cambia,
  así que tampoco las trazas ni los nombres de las comprobaciones.
- pyflakes da en el paquete los mismos avisos que antes: `_re` sin definir en `_clock_mark` (ya estaba
  en el original), `t0`, `_t007_src` y `_t031_src` sin usar, y las f-strings sin campos.
- `merge_chunks.py --coverage`: 36 secciones en 6 trozos; la rápida, 14 secciones en 2 trozos.
- `headless_runner.py --help` da las mismas opciones y la misma lista de trozos.
- `check_repo.py`: 913 pruebas del anfitrión, todas bien (6 omitidas), y todas las comprobaciones en
  verde.
- `code_order.py`: la deuda de nombres baja de 4 042 a 3 595 entradas, y de 2 628 a 2 413 nombres
  distintos. En el paquete solo quedan los 21 nombres ajenos. Ningún fichero pasa de 800 líneas
  (el mayor tiene 767). La deuda de tamaño sigue vacía.
- **Suite completa en la CI:** **3305/3305/0**, run 50914589245, `539e34f`, con todos los jobs al primer intento. Con las partes 1 y 2,
  T-272 queda hecho.
