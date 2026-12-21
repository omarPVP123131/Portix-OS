# T-281 · `userland/c_linux/` y `userland/linux-gui/` en inglés

RFC-0026. Al revisar la deuda para T-280 salieron dos carpetas que no estaban en ningún ticket de zona.
Entre las dos tenían 44 identificadores congelados y 3 nombres de fichero en español.

## Cambio

**Ficheros renombrados**

| Antes | Después |
|---|---|
| `userland/c_linux/px-banco.c` | `userland/c_linux/px-bench.c` |
| `userland/linux-gui/compilar.sh` | `userland/linux-gui/build.sh` |
| `userland/linux-gui/compilar_ecosistema.sh` | `userland/linux-gui/build_ecosystem.sh` |

**Identificadores en inglés según el glosario.** Solo cambia el código: las cadenas y los comentarios no se
tocan. El renombrado se hizo con un guion de la sesión, fuera del repo, que reutiliza los `strip_*` de
`code_order.py` para tocar solo el código.

- `px-bench.c`:
  - funciones: `measure`, `report`, `die`;
  - ventanas: `measure_batch`, `measure_pipe`, `measure_faults`, `measure_file`;
  - operaciones: `op_open_close`, `op_create_delete`, `op_read_zero`, `op_thread`, `op_pipe`;
  - otros: `clock_step`, `to_child` y `from_child`, y así hasta 36 nombres.
- `build_ecosystem.sh`: `FAILURES`.
- `t_spawn_stress.c`: `threads`, `failures`, `done`, `worker`.
- `portix_sdl2_studio.c`: `bar`, `box`.
- `portix_wayland_cairo.c`: `serial`.
- `compositor` entra en las palabras permitidas del glosario: es el `wl_compositor` de Wayland.

**El binario de la línea base se llama ahora `px-bench`.** El cambio llega a:

- `linea_base.py` y `perfil_kvm.py`;
- el inventario de C de `c_del_repo.py` y sus pruebas;
- `docs/LINEA_BASE.md`;
- la clave `px_bench_sha256` del JSON.

**Lo que no cambia:**

- las líneas que lee la línea base (`BANCO-INICIO`, `BANCO …`, `BANCO-FIN`, `BANCO-ERROR`);
- los nombres de las medidas;
- la etiqueta `BANCO` del disco de Alpine y Debian.

**Los guiones de la GUI**

- `build.py` copia `build.sh` y `build_ecosystem.sh` a `/usr/src/linux-gui/`.
- Las dos sondas, el `Makefile` y la documentación usan los nombres nuevos.

## Prueba

- `px-bench.c` compila con `-static -O2 -pthread -Wall -Wextra -Werror` y corre en el anfitrión. Sale
  igual: `BANCO-INICIO`, `BANCO-INFO` y una línea `BANCO` por medida.
- `t_spawn_stress.c` compila con `-Werror`.
- `test_linea_base`, `test_c_del_repo`, `test_perfil_kvm` y `test_code_order` pasan: 73 pruebas.
- `code_order.py --actualizar-deuda`: los nombres pasan de 7 295 a 7 251 y los nombres de fichero de 204 a 201.
- Ya no quedan entradas de las dos carpetas en `scripts/deuda_nombres.txt` ni en
  `scripts/file_name_debt.txt`.

## Certificación

Suite completa en la CI: **3305/3305/0**, run 50717139169, `1d84278`, con todos los jobs en verde.
