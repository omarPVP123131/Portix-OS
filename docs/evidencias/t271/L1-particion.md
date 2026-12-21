# T-271 · Parte 1: `build.py` y `linea_base.py` partidos en módulos

RFC-0026 §2, §3 y §5. Primera de las tres partes de T-271, cuya zona es `scripts/` (sin
`headless_runner.py`, que es T-272). En esta parte se parten los dos ficheros de la zona que pasaban de
800 líneas. No se renombra nada ni cambia lo que hace el código: cada función es la de antes, con su
nombre. La parte 2 mueve los ficheros de `scripts/` a paquetes con nombres en inglés y la 3 pasa los
identificadores al inglés, con el método de T-261 … T-270.

## Antes

| Fichero | Líneas |
|---|---|
| `scripts/build.py` | 3 143 |
| `scripts/linea_base.py` | 928 |

Los dos estaban congelados en `scripts/deuda_tamano.txt` (T-260).

- `build.py` tenía 180 ítems de primer nivel en un solo espacio de nombres: 91 funciones (con `main()`),
  73 asignaciones (rutas, constantes y 4 globales que se reasignaban con `global`), las importaciones
  y la preparación del entorno. Siete pruebas del anfitrión lo
  importan y sustituyen sus nombres con `mock.patch.object(build, …)`: funciones (`log`, `run`,
  `_build_esp_fat32` …) y rutas (`BUILD`, `KERNELBIN` …).
- `linea_base.py` mezclaba el análisis de la salida de `px-bench` y la tabla Markdown (sin QEMU, lo
  que prueba `test_linea_base.py`) con las máquinas virtuales y la medida.

## Cambio

### `scripts/builder/`: un módulo por responsabilidad

Cada ítem de primer nivel, con los comentarios que lo preceden, va sin tocarlo a uno de 15 módulos.
El orden de los ítems dentro de cada módulo es el del original.

| Módulo | Líneas | Qué tiene |
|---|---|---|
| `config.py` | 123 | rutas, tamaños, constantes, el entorno (PATH, salida UTF-8) y los guiones hermanos que usa |
| `state.py` | 11 | el estado que cambia sobre la marcha (antes 4 globales con `global`) |
| `common.py` | 86 | `log`, `step`, `run`, `run_safe`, `find_tool`, `find_ovmf`, `arg`, `arg_val` … |
| `reproducible.py` | 126 | [T-010] fechas fijas, identificadores estables y openssl |
| `fat.py` | 411 | FAT32 en Python puro (pyfatfs): la ESP, la raíz en RAM y sus comprobaciones |
| `pki.py` | 255 | [T-010] claves de semilla fija y firma RFC 6979 |
| `preflight.py` | 176 | detectores sobre las fuentes, herramientas, registros y `clean` |
| `kernel.py` | 216 | arranque, núcleo, stage2 y cargador UEFI |
| `userland.py` | 355 | programas de usuario y módulos del núcleo en Rust |
| `partitions.py` | 586 | particiones FAT de datos y de arranque |
| `ext2.py` | 206 | la raíz ext2: dueños, modos, fechas y sistema base |
| `raw_image.py` | 146 | `portix.img` y sus conversiones VDI/VMDK |
| `iso.py` | 253 | la ISO dual BIOS+UEFI |
| `qemu.py` | 121 | arrancar la imagen en QEMU |
| `cli.py` | 186 | ayuda, libportix, resumen y `main()` |

Cada módulo importa lo que usa de los demás. Las dependencias no forman ciclos: `config` ← `common` ←
`reproducible` ← `fat`/`pki` ← `preflight` ← `kernel`/`userland` ← `partitions` ← `raw_image` ← `cli`.

Lo único que cambia en el código:

- **El estado.** `_OBJCOPY`, `_ISO_MODE`, `_ISO_METHOD` y `_t0` se reasignaban con `global` en un
  módulo y se leían en otro (por ejemplo, `check_tools` fija `objcopy` y `build_kernel` lo usa). Una
  importación `from x import y` copiaría el valor del principio, así que pasan a `state.OBJCOPY`,
  `state.ISO_MODE`, `state.ISO_METHOD` y `state.T0`, y desaparecen los `global`. `_OPENSSL` se queda
  como estaba: solo lo usa `reproducible.py`.
- **Las rutas relativas a `__file__`** de `config.py` (un nivel más hondo): `ROOT` pasa de `parents[1]`
  a `parents[2]`, y la ruta que se añade a `sys.path` para importar los guiones hermanos, de `parent` a
  `parents[1]`. Con `build` importado como `scripts.build`, `rutas_imagenes` se importa como antes,
  desde el paquete `scripts`.

### `scripts/build.py`: el punto de entrada

`python3 scripts/build.py` sigue siendo la orden documentada (readme, CI, guías), así que el fichero se
queda con su cabecera y 45 líneas más. Importa los 15 módulos y expone todos sus nombres como
`build.NOMBRE`.

Cuando una prueba sustituye `build.log`, la sustitución tiene que llegar a todos los módulos que llaman
a `log`. Por eso `build` es un módulo con `__setattr__`: al asignar `build.NOMBRE`, el valor nuevo
también va a cada módulo de `builder` donde ese nombre era el mismo objeto. Al salir del `patch`, el
original vuelve a todos. Así las siete pruebas que sustituyen nombres pasan sin cambiar una línea.

### `scripts/baseline_analysis.py`

Salen de `linea_base.py`, sin tocarlas, `MEDIDAS`, `CAMPOS_STAT_BLOQUE`, cinco expresiones regulares y las 14
funciones del análisis y de la tabla (de `analizar_banco` a `tabla_markdown`). `linea_base.py` importa las diez que
usa. `test_linea_base.py` prueba esas funciones en el módulo nuevo y el resto, como antes, en
`linea_base`. `compilar_banco`, que `c_del_repo.py` comprueba en `linea_base.py`, se queda allí.

### Lo que leía los ficheros por ruta

- `codigo_vivo.py` sigue ahora también los paquetes de `scripts/`: `from .config import x`,
  `from . import state`, `from ..rutas_imagenes import y` y `from builder import cli`. Antes, todo lo
  que nombraba `build.py` (por ejemplo `boot/boot.asm`) se habría quedado sin alcanzar. Hay tres
  pruebas nuevas en `test_t222_codigo_vivo.py`.
- `toolchain.py --comprobar` mira también `scripts/*/*.py`.
- `test_toolchain.py` (los cuatro `cargo, TOOLCHAIN`) y `test_t222_codigo_vivo.py` (que no vuelve
  `_compile_c_userland`) leen los módulos de `builder/`.
- RFC-0024 citaba `scripts/build.py:1220` y `:1690`. Ahora cita `scripts/builder/kernel.py:111`
  (`-Z build-std=core,alloc`) y `scripts/c_del_repo.py:32`, donde están `-Wall -Wextra -Werror` desde
  T-216. La cita de la línea 1690 ya apuntaba a otro sitio antes de partir el fichero.

## Prueba

- **Ítem a ítem**: los 171 ítems de primer nivel del original (sin las importaciones), comparados por
  su AST, son los mismos en los módulos nuevos. En la comparación, `state.X` se trata como el nombre
  viejo y se quitan los `global` de estado. Las únicas diferencias son las previstas: el `sys.path`, la
  condición de `rutas_imagenes`, `ROOT` y el `if __name__ == "__main__"`, que está en `build.py`.
  Línea a línea, las 31 líneas del original que no están tal cual son esas mismas y las del estado.
  Ninguna línea de comentario se pierde.
- **Nombres**: ningún módulo usa un nombre global que no defina o importe. Ningún nombre tiene dos
  valores distintos entre módulos, así que `build.NOMBRE` no es ambiguo.
- **Imágenes**: se construyó dos veces con el mismo árbol, una con el `build.py` de `2b46449` y otra con
  el nuevo. `kernel.elf` y `portix.img` salen idénticos byte a byte:

  | Fichero | SHA-256 (antes y después) |
  |---|---|
  | `kernel.elf` | `eef0f381b2092bf85511d9bd4dc5920e2e62352e4195bf26e8621459b6b2d900` |
  | `portix.img` | `9073803d725c4735c784a6cc32a38c9b716cf9c93c39d85aa4a139523bf15004` |

  La ISO, el VDI y el VMDK no sirven para comparar: dos construcciones seguidas con el código nuevo ya
  dan hashes distintos.
- **Salida**: el registro de las dos construcciones es el mismo línea a línea. Solo cambian los
  nombres de los temporales, los tiempos, un «Thank you for being patient» de xorriso y el número de
  crates que cargo recompila.
- `check_repo.py` en verde, con las pruebas del anfitrión, `code_order.py`, `codigo_vivo.py`,
  `toolchain.py --comprobar` y `verificar_semantica.py`.
- Suite completa en la CI: **3305/3305/0**, run 50756044107, `075c93f`, con todos los jobs al primer intento.

## Resultado

- Ningún fichero de la zona pasa de 800 líneas. El mayor es `builder/partitions.py`, con 586, porque
  `_build_data_part` tiene 505 líneas por sí sola. `build.py` y `linea_base.py` salen de la deuda de
  tamaño, que baja de 3 ficheros a 1 (`headless_runner.py`, T-272).
- La deuda de nombres no gana ningún nombre: los 2 721 nombres congelados distintos son los mismos.
  Como se cuenta por fichero, las entradas bajan de 5 039 a 4 984: un nombre que ya estaba congelado en
  otro fichero no se vuelve a apuntar en el módulo nuevo. La deuda de nombres de fichero sigue en 192.
