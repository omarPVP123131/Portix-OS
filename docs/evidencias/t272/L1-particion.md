# T-272 · Parte 1: `headless_runner.py` partido en el paquete `scripts/headless/`

RFC-0026 §2, §3 y §5. Primera de las dos partes de T-272. Aquí se parte el fichero en módulos. No
cambia lo que hace la suite: cada método conserva su código y su nombre, y cada sección se ejecuta en
el mismo orden. La parte 2 pasará al inglés los identificadores, con el método de T-261 … T-271.

## Antes

`scripts/headless_runner.py` tenía 8 311 líneas y era el único fichero que quedaba en la deuda de
tamaño (`scripts/size_debt.txt`, T-260).

- La clase `PortixHeadlessRunner` ocupaba las líneas 209-8139. Tenía 94 métodos.
- `run_tests` ocupaba él solo 5 279 líneas (2861-8139): el arranque, las 36 secciones
  «[*] Validating …», el ensayo de silicio y el cierre. La tabla de `test_posix` eran 3 173 de esas
  líneas, con 3 095 comprobaciones.
- Unas 60 sondas y pruebas lo importan (`from headless_runner import PortixHeadlessRunner`, y algunas
  también `DIST_IMAGENES`, `ROOT_PROYECTO`, `RUN_IMAGENES`, `ejecutar_con_limpieza` e
  `imagen_dentro_de_dist`). Otras usan `hr.parse_cpu_states`, `hr.kernel_halted_from_samples`,
  `hr.copia_privada` o sustituyen `hr.subprocess.Popen`.
- Siete lectores abrían el fichero por su ruta, sin importarlo:
  - `merge_chunks.py`, que lee las tablas de reparto y los títulos de las secciones;
  - `test_no_false_banners.py`, `test_single_line_traces.py`, `test_probe_t022.py` y `test_probe_t023.py`;
  - `repo_c.py` (`GUIONES_PY`) y `test_repo_c.py`.

## Cambio

### `scripts/headless/`: un módulo por parte

Cada método va a un módulo, sin tocarlo y con los comentarios que lo preceden. Dentro de cada módulo
los métodos siguen el orden del original. Cada módulo define una clase de métodos (un *mixin*), y
`PortixHeadlessRunner` hereda de todas. Ningún método está en dos clases y ninguna clase tiene
`__init__`.

| Módulo | Líneas | Qué tiene |
|---|---|---|
| `common.py` | 243 | constantes, colores, rutas, `SECCIONES_RAPIDAS`, `TROZOS`, `RAPIDA_TROZOS`, `KernelHalted`, `parse_cpu_states` y las utilidades sueltas; importa una sola vez las dependencias de `scripts/` |
| `runner.py` | 272 | `PortixHeadlessRunner`: el constructor y `run_tests` (arranque, «Kernel Boot Subsystems», «T-025 85a» y la lista de secciones) |
| `servers.py` | 306 | servidores del anfitrión: HTTP/HTTPS, eco TLS, mTLS y DNS sobre IPv6 |
| `machine.py` | 512 | la máquina: lector de la consola, discos de silicio, QMP, `start_qemu`, vigilante de pausas y sondas Rust |
| `serial_io.py` | 409 | esperar, mandar órdenes, núcleo parado, `execute_and_verify`, `check_pattern` |
| `interactive.py` | 362 | líneas largas, trazas, control de trabajos, banco de pruebas y ráfagas de teclas |
| `desktop.py` | 415 | teclado PS/2 y ratón, Terminal y menú de `portix-wm`, recuperación y sesión de init |
| `host_checks.py` | 448 | raíz degradada, guarda de pila, instalar desde el escritorio, ventanas, consola y ext2 desde el anfitrión |
| `shutdown.py` | 199 | `close` y el arranque con la raíz en NVMe hasta el apagado ACPI S5 |
| `suite_shell.py` | 391 | secciones: órdenes de la terminal y cargador ELF de Ring 3 |
| `suite_packages.py` | 442 | secciones: red real, BusyBox, T1, T1b, T1c, B.1, T-002 y T-003 |
| `suite_glibc.py` | 177 | secciones: T-004 y T-005b |
| `suite_console.py` | 191 | secciones: FAT32, módulos, protocolo de ventanas, Portix-Store, consolas, T-022 y T-023 |
| `suite_threads.py` | 314 | secciones: T-005, T-017, T-015/T-028, T-018 y T-031 |
| `suite_languages.py` | 284 | secciones: C++, Rust, nasm, Python y Java |
| `suite_posix.py` | 141 | sección `test_posix` y ensayo de silicio real |
| `suite_closing.py` | 234 | el cierre: integridad de memoria, silicio ausente y el resumen |
| `posix_checks_1.py` … `posix_checks_5.py` | 767, 766, 767, 767, 137 | la tabla de `test_posix`, en cinco listas |
| `cli.py` | 132 | `main()` y `ejecutar_con_limpieza` |
| `source.py` | 19 | `suite_source()`: el código de la suite para los lectores que no lo importan |

`scripts/headless_runner.py` (42 líneas) sigue siendo la orden (`python3 scripts/headless_runner.py
--chunk …`). Reexporta los nombres que importan las sondas y las pruebas. Funciona con
`headless_runner` y con `scripts.headless_runner`, igual que antes.

### Lo único que cambia en el código

- **Las secciones de `run_tests`.** Cada sección es ahora un método con su cuerpo tal cual
  (`_validate_terminal_commands`, …, `_validate_java`, `_validate_posix_suite`,
  `_validate_real_silicon`, `_close_and_report`). `run_tests` los llama en el orden de siempre y
  devuelve lo que devuelve el cierre. El arranque, con sus dos `return False`, se queda en `run_tests`.
- **Tres valores que una sección dejaba a otra.** `idx_pcc2` (Real HTTP) e `idx_t002` (T-002) los lee
  T-004: pasan por `self.idx_pcc2` y `self.idx_t002`. La sección de Java usaba el `_re` que había
  importado la de Portix-Store: ahora lo importa ella. El resto de las variables que parecían cruzar
  secciones se asignan antes de usarse en la propia sección.
- **La tabla de `test_posix`.** Va a `posix_checks_1.py` … `posix_checks_5.py`. La única entrada que
  depende de la máquina (TEST 4913, distinta con `--iso`) se queda en `_validate_posix_suite`, en su
  sitio dentro de la lista.
- **Las rutas.** `os.path.dirname(os.path.abspath(__file__))` era `scripts/`; ahora es
  `SCRIPTS_DIR`, porque los módulos están un nivel más abajo.
- **`PortixHeadlessRunner` dentro de sus partes.** Cinco métodos arrancan otra máquina
  (`PortixHeadlessRunner(...)`). Lo importan justo antes, porque `runner.py` importa esas partes.
- **`DIST_IMAGENES`** se lee en `runner.py`, el módulo de la clase. `test_headless_paths_b203.py` lo
  sustituye en `PortixHeadlessRunner.__module__`.

### Los lectores y los documentos

- `merge_chunks.py` lee las tablas de reparto de `scripts/headless/common.py` y los títulos de todo el
  paquete (`suite_source()`). Con eso desaparece el `ResourceWarning` de `open()` sin cerrar.
- `test_no_false_banners.py`, `test_single_line_traces.py`, `test_probe_t022.py` y `test_probe_t023.py`
  leen `suite_source()`.
- `repo_c.py`: `GUIONES_PY` incluye todos los módulos del paquete. `test_repo_c.py` quita los avisos
  de `suite_threads.py` y busca la importación de `AVISOS_C` en `common.py`.
- `.github/workflows/build.yml`: la clave de la caché de paquetes de la suite incluye
  `scripts/headless/**`.
- Citas corregidas: `docs/STORAGE.md`, `docs/PRUEBAS_PENDIENTES_TEST_POSIX.md`, `docs/VERSIONADO.md`
  y `docs/ABI_SYSCALLS.md` (con `generate_abi_doc.py`).

## Prueba

- **Mismo código, por su AST.** Un comprobador (fuera del repositorio) compara el original con el
  paquete. Comprueba cuatro cosas:
  - Los 93 métodos de la clase, además de `run_tests`, y las funciones del módulo tienen el mismo AST.
    Para compararlos se normalizan `SCRIPTS_DIR` y las líneas añadidas.
  - También son iguales los atributos de clase y las asignaciones del módulo.
  - Se rehace `run_tests` poniendo en cada llamada `self._validate_…()` el cuerpo de su método. El
    resultado es el `run_tests` original.
  - La tabla de `test_posix`, evaluada con `is_iso` falso y verdadero, es la misma lista de
    3 095 tuplas, en el mismo orden.
- **Ningún nombre sin definir.** `pyflakes` da en el paquete los mismos avisos que en el original.
  Por ejemplo, `_re` en `_marca_relojes` ya faltaba en el original (línea 921): el diagnóstico de
  pausas captura el `NameError` y no anota los RIP. Se deja igual en esta parte, que no cambia
  comportamiento.
- **Los textos que ve el usuario.** Son los mismos: títulos «[*] Validating …», etiquetas,
  `seccion_actual = "cierre"`, `--only`, `--chunk` y `--quick`.
- **`check_repo.py` en verde.**
  - Pasan las 913 pruebas del anfitrión (6 omitidas, como antes).
  - `code_order.py`, `live_code.py` y `check_semantics.py` también pasan.
  - `merge_chunks.py` sigue repartiendo las 36 secciones en los 6 trozos, y las 14 de la rápida en 2.
- **Suite completa en la CI:** **3305/3305/0**, run 50909670505, `5af2b32`, con todos los jobs al primer intento.

## Resultado

- Ningún fichero de la zona pasa de 800 líneas. El mayor es `posix_checks_1.py`, con 767.
- `headless_runner.py` sale de la deuda de tamaño, que se queda vacía (de 1 fichero a 0).
- La deuda de nombres no gana ningún nombre: los 2 628 nombres congelados distintos son los mismos.
  Se cuenta por fichero, así que las entradas suben de 3 624 a 4 042: un método que se llama desde
  varias partes (`self._seccion_activa()`) cuenta una vez en cada módulo que lo usa. La parte 2 los
  renombra.
- Los nombres de los ficheros nuevos están en inglés. La deuda de nombres de fichero sigue en 0.
