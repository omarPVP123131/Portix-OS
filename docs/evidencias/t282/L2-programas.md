# T-282 · Parte 2: los programas y sus argumentos en inglés

RFC-0026 §1 (desde el 2026-12-21, petición del usuario: «Pasa las órdenes a inglés»). La parte 1
([`L1-nucleo.md`](L1-nucleo.md)) cambió lo que se escribe al núcleo. Esta cambia lo que se escribe a los
programas de `userland/`: dos nombres de programa, sus subórdenes y opciones, `/dev/recuperacion`, y cinco
órdenes de control del núcleo que la parte 1 no vio. T-282 pasa a tener tres partes: los ficheros del invitado
de `scripts/` (`sondas/`, `prueba_t*.sh`, `pcc_prueba*.c`, `prueba_tcc.c`) cambian de nombre en la parte 3,
porque su nombre va dentro de la imagen y en las órdenes de la suite y conviene un commit aparte.

## Antes

- Dos programas con nombre español: `paralelo` y `recuperacion`, y el dispositivo `/dev/recuperacion`.
- El asistente de `recuperacion` pedía `instalar`, `salir` y `confirmar`.
- Opciones en español: `init --teclado`, `portix-wm --sesion`, `portix-wl --simular-wm`, `portix-bus --busca` y
  `--ruta`, `px-bench --nada` y siete de `curl` (`--reanudar`, `--tls-eco`, `--cert-cliente`,
  `--con-servidor-local`, `--lector-lento`, `--udp-eco-local`, `--pausa-ms`).
- Subórdenes en español: `portix-bench desalojo|teclas|wm-teclado|tuberia|fichero|escala`,
  `abi-linux privilegiadas|hora|azar|azar-hijo|frontera`, `vdso-check ajuste`, `httpd … todas`, `dbg propio`.
- Nodos de control del núcleo: `/proc/sys/portix/traza`, `/proc/sys/portix/perfil_vida`, las órdenes
  `irq1_con_cerrojo` e `irq1_con_tabla` de `/proc/ipc` y `desbordar_pila` de `/proc/dbg`.
- El alias `ayuda` de `/etc/bash.bashrc` y la marca `/var/lib/portix/ayuda-vista` de `portix-wm`.

## Cambio

### Programas

| Antes | Ahora |
|---|---|
| `paralelo` (`userland/bin/paralelo/`) | `parallel` (`userland/bin/parallel/`) |
| `recuperacion` (`userland/bin/recuperacion/`) | `recovery` (`userland/bin/recovery/`) |
| `/dev/recuperacion` | `/dev/recovery` |

El *crate*, la lista del espacio de trabajo (`userland/Cargo.toml`) y la de `scripts/builder/userland.py`
cambian a la vez. Los dos ficheros salen de `scripts/file_name_debt.txt` (29 → 27).

### `recovery`

| Antes | Ahora |
|---|---|
| `recuperacion instalar` / `instalar` en la consola | `recovery install` / `install` (sin disco abre el asistente; con disco va al núcleo, como antes) |
| `salir` | se quita: quedan `exit` y `quit` |
| `confirmar` en el asistente | `confirm` (igual que `install N confirm` del núcleo) |
| prompt `recuperacion> `, errores `recuperacion: …` | `recovery> `, `recovery: …` |

`portix-wm` abre `/bin/recovery install` desde «Instalar en un disco», y su Ayuda dice «si escribes confirm».

### Opciones

| Programa | Antes | Ahora |
|---|---|---|
| `init` | `--teclado` | `--keyboard` |
| `init`, `portix-wm` | `--sesion` | `--session` |
| `portix-wl` | `--simular-wm` | `--simulate-wm` |
| `portix-bus` | `--busca`, `--ruta DIR` | `--check`, `--path DIR` |
| `px-bench` (C) | `--nada` | `--noop` |
| `curl` | `--reanudar`, `--tls-eco`, `--cert-cliente[=rsa\|ed25519]` | `--resume`, `--tls-echo`, `--client-cert[=rsa\|ed25519]` |
| `curl` | `--con-servidor-local=P`, `--lector-lento` | `--with-local-server=P`, `--slow-reader` |
| `curl` | `--udp-eco-local=P`, `--pausa-ms=N` | `--udp-local-echo=P`, `--pause-ms=N` |

### Subórdenes

| Programa | Antes | Ahora |
|---|---|---|
| `portix-bench` | `desalojo [syscall\|lectura\|calculo\|nada] [dormido\|activo]` | `preemption [syscall\|read\|compute\|none] [sleeping\|busy]` |
| `portix-bench` | `teclas`, `wm-teclado` | `keys`, `wm-keyboard` |
| `portix-bench` | `tuberia N [cruzada]`, `fichero`, `escala N [munmap\|bifurcar]` | `pipe N [cross]`, `file`, `scale N [munmap\|fork]` |
| `portix-bench` | `meta N DIR [stat\|abrir\|crear]` | `meta N DIR [stat\|open\|create]` |
| `abi-linux` | `privilegiadas`, `hora`, `azar`, `azar-hijo`, `frontera` | `privileged`, `clock`, `random`, `random-child`, `border` |
| `vdso-check` | `ajuste` | `adjust` |
| `httpd` | identidad `todas` | `all` |
| `dbg` | `propio` o `self` | solo `self` |

La línea de ayuda de `portix-bench` lista los nombres nuevos (y ahora también `preemption` y los modos de
`scale`). `pkg del` se queda: es el nombre de `apk`. Los nombres de operación que imprime `portix-bench scale`
(`abrir_leer`, `fallos_hilos`…) y las líneas `vida_sc` de `/proc/exec_profile` son salida, no se escriben: no
cambian.

### Núcleo

| Antes | Ahora | Por qué ese nombre |
|---|---|---|
| `/proc/sys/portix/traza` | `/proc/sys/portix/serial_trace` | `/proc/trace` ya es otro nombre de `/proc/syscalls`; el tipo era `SerialTrace`. |
| `/proc/sys/portix/perfil_vida` | `/proc/sys/portix/life_profile` | El tipo era `LifeProfile`. |
| `irq1_con_cerrojo`, `irq1_con_tabla` en `/proc/ipc` | `irq1_with_lock`, `irq1_with_table` | Las funciones eran `irq1_test_with_lock` e `irq1_test_with_table`. |
| `desbordar_pila` en `/proc/dbg` | `overflow_stack` | |

La consola del núcleo también: la suite escribía `smp estado`, que funcionaba porque `smp` con cualquier
argumento que no sea `on` u `off` da el estado. Ahora escribe `smp`, que es la forma documentada.

### Bash y escritorio

- `/etc/bash.bashrc`: la función `portix_ayuda` y el alias `ayuda` pasan a `portix_help` y `portix-help`. No se
  usa `help`, que taparía la orden de bash.
- `portix-wm`: la marca que evita abrir la Ayuda otra vez pasa de `/var/lib/portix/ayuda-vista` a
  `/var/lib/portix/help-seen`. En un disco ya instalado la Ayuda se abre una vez más tras actualizar.

### Textos y etiquetas

Como en la parte 1, solo cambian donde citan una orden o un nombre renombrado: las trazas de TEST 5030 y 5031
(`/dev/recovery …`), las etiquetas «Escritorio: init lo abre al arrancar (portix-wm --session)», «WM: cerrar la
Ayuda crea la marca help-seen (T-112)», «T-023: /proc/sys/portix/serial_trace inicia apagado», las dos de la
consola de recuperación del menú (`/bin/recovery`, `/dev/recovery`), las de `parallel` (T-025 E3c) y la de
`portix-wl --simulate-wm`; y las descripciones de `scripts/audit/banners.json` que citan `abi-linux clock`,
`abi-linux random`, `abi-linux border` y `vdso-check adjust`. Los rótulos (`[PARALELO]`, `[WM-RECUPERACION]`,
`[VDSO-AJUSTE-PASS]`, `[T058-FRONTERA-PASS]`…) no cambian. El número de comprobaciones no cambia.

### Lo que no se toca

- Las entradas antiguas del CHANGELOG, `docs/historico/`, las evidencias y las filas de tickets cerrados, y las
  decisiones de las RFC (RFC-0004, RFC-0015, RFC-0025) conservan los nombres de entonces.
- Los ficheros del invitado de `scripts/` y el argumento `dormido` de la sonda `t034_exit_group`: parte 3.
- Los identificadores de Python de la suite (`_recuperacion_del_wm`…) son de T-271 parte 3 y T-272.
- Las opciones de los guiones del anfitrión (`--trozo`, `--carga`, `--comprobar`…) y las cargas de
  `kvm_profile.py` (`tuberia`, `escala`…) también las escribe el usuario, pero son del anfitrión, no de Portix:
  se abre **T-284** para ellas.

### Cómo

Dos guiones de `notas/t282/l2/` (fuera del repo), cada uno ejecutado una vez. `programas.py` mueve los dos
directorios con `git mv`, cambia en todo el árbol vigente los literales que no se confunden con otra cosa
(`/dev/recuperacion`, las opciones con `--`, `abi-linux hora`, `portix-bench tuberia`…) y después hace las
sustituciones de cada fichero comprobando cuántas veces aparecen. `docs_parte2.py` escribe esta evidencia, el
CHANGELOG y la fila de RFC-0026. `code_order.py --actualizar-deuda` baja la deuda de nombres de fichero.

## Prueba

- La imagen se construye (`build.py --no-run`, rc 0): copia `/bin/parallel` y `/bin/recovery`, y en `kernel.bin` están
  `serial_trace`, `life_profile`, `irq1_with_lock`, `irq1_with_table`, `overflow_stack` y `recovery`, y ya no
  `perfil_vida`, `irq1_con`, `desbordar_pila` ni `recuperacion`. En los binarios de `curl`, `portix-bench`, `abi-linux` y
  `recovery` están `--with-local-server=`, `preemption`, `wm-keyboard`, `random-child` y `recovery> `.
- `check_repo` pasa: 913 pruebas del anfitrión, entre ellas `test_probe_t023` (el nodo `serial_trace`),
  `test_t058_border_host`, `test_t229_keyboard_host`, `test_t251_kernel_stack_guard` y `test_no_false_banners`; la
  deuda de nombres de fichero baja de 29 a 27.
- Suite completa en la CI, run 50882089317 (`cef2f63`): cinco trozos en verde y el trozo ecosistema con 2771 de 2772. La
  única caída es T-025 E3c («el AP 1 arrancó ≥ 1 proceso y volvió a su bucle ocioso ≥ 1 vez»: `nucleo1: arrancados=1 vueltas_ocioso=0`),
  la comprobación inestable que sigue T-275 y que no depende de ningún nombre. Todo lo que la parte 2 cambió pasó en
  esa run: `run parallel 2 40`, `smp`, la consola de `/bin/recovery` desde el menú (`persistence` y `exit`) y su
  asistente (`confirm`), `portix-wm --session`, `rm /var/lib/portix/help-seen`, `init --keyboard`, las opciones nuevas
  de `curl`, `portix-bench keys` y `wm-keyboard`, `abi-linux privileged|clock|random|border`, `vdso-check adjust`,
  `httpd … all`, `echo overflow_stack > /proc/dbg` y `/proc/sys/portix/serial_trace`; `test_posix` abre `/dev/recovery`
  (TEST 5030 y 5031), escribe `irq1_with_lock` e `irq1_with_table` en `/proc/ipc` y lanza `portix-wl --simulate-wm`.
- Sin permiso para relanzar un job de la CI, la parte 2 no se certifica con su propia run: la certifica la run de la
  parte 3, que contiene su código ([`L3-invitado.md`](L3-invitado.md)).

## Resultado

- Los programas de `userland/`, sus subórdenes y opciones, `/dev/recovery` y los nodos de control del núcleo solo
  aceptan nombres en inglés.
- Mismo número de comprobaciones (ESPERADAS 3305). La run de la parte 2 dio 3304/3305 por T-275; la certificación
  es la de la parte 3: **3305/3305/0** en la run 50889197422 (`c754fe7`).
