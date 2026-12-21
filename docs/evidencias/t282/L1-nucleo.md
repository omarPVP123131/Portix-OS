# T-282 · Parte 1: las órdenes del núcleo en inglés

RFC-0026 §1 (desde el 2026-12-21, petición del usuario: «Pasa las órdenes a inglés»). Primera de las dos
partes de T-282. Esta parte cambia lo que el usuario escribe **al núcleo**: las órdenes de la consola, sus
subórdenes, las órdenes de `/dev/recuperacion`, los nombres de `/proc` y de los ficheros de `/etc/portix`, y
los valores de la frontera de ABI. Todo lo que los escribe o los cita (la suite, las sondas, `test_posix`,
`recuperacion`, `init`, `portix-wm`, los documentos vigentes) usa el nombre nuevo. La parte 2 hace lo mismo
con los programas de `userland/` y sus subórdenes, `paralelo`/`recuperacion` y los ficheros del invitado.

## Antes

- La consola del núcleo aceptaba 24 órdenes con dos nombres, uno en inglés y otro en español (`help` y
  `ayuda`, `install` e `instalar`, `rm`/`del` y `eliminar`…), y tres solo en español: `test_consola`,
  `escritorio` y `depuracion`.
- Subórdenes en español: `install N confirmar`, `persistencia crear N [confirmar]`, `tcp perder-rx N`,
  `tcp perder-tx N`, `tcp ts-vieja N` y `depuracion si`.
- `/dev/recuperacion` aceptaba `instalar`, `persistencia`, `depuracion` y `ayuda` junto a sus nombres
  ingleses.
- Nombres de fichero que el usuario lee o crea: `/proc/smp_estres`, `/proc/perfil_disco`,
  `/proc/perfil_exec`, `/proc/<pid>/motivo_montaje`, `/proc/sys/portix/teclado`, `/etc/portix/teclado` y
  `/etc/portix/depuracion`.
- La frontera de ABI (`/etc/portix/abi`, `/proc/sys/portix/abi`) tomaba los modos `vigilar` y `estricto`.

## Cambio

### Consola del núcleo (`kernel/src/console/terminal/commands/mod.rs`)

| Se quita (español) | Queda |
|---|---|
| `ayuda` | `help`, `?`, `h` |
| `verificar-fs` | `fsverify` |
| `asistente` | `welcome` |
| `silicio` | `silicon`, `hwprobe` |
| `perfil` | `profiler`, `perf` |
| `cobertura` | `abicoverage` |
| `fecha` | `date` |
| `conexiones` | `tcp` |
| `limpiar` | `clear`, `cls` |
| `historial` | `history` |
| `listar` | `ls`, `dir` |
| `ruta` | `pwd` |
| `arbol` | `tree` |
| `instalar` | `install` |
| `persistencia` | `persistence` |
| `nuevo` | `touch` |
| `escribir` | `write` |
| `eliminar` | `rm`, `del` |
| `renombrar` | `mv`, `ren` |
| `info_archivo` | `stat` |
| `colores` | `colors`, `palette` |
| `apagar` | `poweroff`, `shutdown` |
| `reiniciar` | `reboot`, `restart` |
| `autocomprobacion` | `certify` |

Sin nombre inglés hasta ahora, cambian de nombre:

| Antes | Ahora | Por qué ese nombre |
|---|---|---|
| `test_consola` | `test_console` | La función es `cmd_test_console` y el fichero `console_test.rs`; conserva la forma del nombre. |
| `escritorio` | `desktop` | |
| `depuracion` | `debug` | No había otra orden `debug` en la consola; `/dev/recuperacion` ya la aceptaba. |

Se quedan los nombres de DOS (`del`, `dir`, `ren`, `cls`, `type`, `md`): son inglés y no se escribieron
como traducción.

### Subórdenes

| Antes | Ahora |
|---|---|
| `install N confirmar` | `install N confirm` |
| `persistencia crear N [confirmar]` | `persistence create N [confirm]` |
| `tcp perder-rx N` / `tcp perder-tx N` | `tcp drop-rx N` / `tcp drop-tx N` (las estáticas ya eran `DROP_RX`/`DROP_TX`) |
| `tcp ts-vieja N` | `tcp stale-ts N` (la estática ya era `STALE_TS`) |
| `depuracion on\|si\|1` | `debug on\|1` (se quita `si`; `off\|no\|0` sigue: `no` también es inglés) |

En el glosario, `confirmar` es `commit` para los identificadores. Para una suborden que se escribe para
aceptar que se borra un disco, `confirm` dice mejor lo que pide; se elige así.

### `/dev/recuperacion` (`kernel/src/system/recovery.rs`)

Se quitan `instalar`, `persistencia`, `depuracion` y `ayuda`. Quedan `install`, `persistence`, `dmesg`,
`debug` y `help`, y la ayuda que devuelve los lista así. El nombre del dispositivo, `/dev/recuperacion`,
pasa en la parte 2 con el programa `recuperacion`, que es quien lo abre. El programa ya escribe aquí las
órdenes nuevas (`install N confirm`, `persistence create N confirm`, `help`); sus propias órdenes
(`instalar`, `salir`, el `confirmar` del asistente) son de la parte 2.

### Nombres de fichero

| Antes | Ahora |
|---|---|
| `/proc/smp_estres` | `/proc/smp_stress` |
| `/proc/perfil_disco` | `/proc/disk_profile` |
| `/proc/perfil_exec` | `/proc/exec_profile` |
| `/proc/<pid>/motivo_montaje`, `/proc/self/motivo_montaje` | `/proc/<pid>/mount_reason`, `/proc/self/mount_reason` |
| `/proc/sys/portix/teclado` | `/proc/sys/portix/keyboard` |
| `/etc/portix/teclado` (lo guarda `portix-wm`, lo aplica `init`) | `/etc/portix/keyboard` |
| `/etc/portix/depuracion` | `/etc/portix/debug` |

Quien los lee o los escribe cambia a la vez: `portix-bench` (`fork.rs`, `profiles.rs`), `test_posix`
(T-090), `init`, `portix-wm`, `baseline.py`, `kvm_profile.py`, `keyboard_layout_check.py` y la suite.

### Frontera de ABI (T-058)

`/etc/portix/abi` y `/proc/sys/portix/abi` toman `watch` y `strict` en lugar de `vigilar` y `estricto`.
Lo que se lee de `/proc/sys/portix/abi` es lo que se escribe, así que también cambia lo que devuelve, y con
ello el modo que sale en el aviso de la serie (`(modo watch)`) y en el informe de `/proc/abi`
(`Modo de la frontera : watch`). `abi-linux frontera` escribe los modos nuevos y `scripts/border_check.py`
los lee. El modo por defecto no cambia (`watch`); pasar a `strict` es T-283.

### Textos y etiquetas

Los textos, las trazas y las etiquetas de las comprobaciones no cambian, salvo donde citan una orden o
un nombre renombrado:

- Pantalla: «Escribe 'help' para comandos.», el título de la consola, «Escribe 'desktop' para abrirlo.»,
  los dos avisos de `init`, «Uso: install N [confirm]», «Para continuar: install N confirm»,
  «Uso: persistence create N», «Uso: debug on|off», la ayuda de la consola y la de `/dev/recuperacion`.
- Etiquetas: «Escritorio: la orden desktop lo abre otra vez», «Consola de texto: los 12 pasos de
  test_console (T-112)» (también en `scripts/audit/banners.json`), «WM: … (persistence lista los discos)» y
  la de TEST 5030.
- Las etiquetas de T-058 («frontera de ABI (vigilar deja pasar y cuenta; …)») y el rótulo
  `[T058-FRONTERA-PASS]` describen el comportamiento y no se tocan.

El número de comprobaciones no cambia: ESPERADAS sigue en 3305.

### Lo que no se toca

- Las entradas antiguas del CHANGELOG, `docs/historico/`, las evidencias de tickets cerrados, las filas
  antiguas de TICKETS y PLAN_MAESTRO y las decisiones de las RFC (RFC-0005, RFC-0012, RFC-0015) conservan
  los nombres de entonces.
- Los identificadores de Python que contienen `perfil_disco` (`analizar_perfil_disco`, la clave
  `"perfil_disco"` del informe de la línea base) son de T-271 parte 3; aquí solo cambia la ruta que leen.
- `init --teclado`, el alias `ayuda` de `/etc/bash.bashrc` y las órdenes de los programas son de la parte 2.

### Cómo

Seis guiones de `notas/t282/l1/` (fuera del repo), cada uno ejecutado una vez. Cada sustitución es literal
y comprueba cuántas veces aparece antes de cambiarla, así que un texto que no esté donde se esperaba para
el guion:

- `nucleo.py`: la consola, `dmesg.rs`, la ayuda, los textos de pantalla y los avisos de `init`.
- `subordenes.py`: `installer.rs`, `recovery.rs`, `persistence.rs` y lo que `recuperacion` escribe.
- `rutas.py`: los nombres de `/proc` y `/etc/portix` en todo el árbol vigente y los modos de la frontera.
- `llamadores.py`: la suite, las sondas, `test_posix`, `install_check.py` y `ci_boot.py`.
- `comentarios.py`, `docs.py`: comentarios y documentos vigentes.

## Prueba

- La imagen se construye (`build.py --no-run`, rc 0) y lleva los nombres nuevos: en `kernel.bin` están `test_console`,
  `drop-rx `, `stale-ts `, `/etc/portix/debug`, `disk_profile` y `mount_reason`; se recompilan `recuperacion`, `init`,
  `portix-wm`, `portix-bench`, `abi-linux` y `test_posix`.
- `check_repo` pasa: 913 pruebas del anfitrión (6 saltadas por falta de un registro de la serie en el entorno), entre
  ellas `test_t058_border_host`, `test_t229_keyboard_host`, `test_t238_boot_zone`, `test_no_false_banners`,
  `test_baseline` y `test_t112_console_host`, que leen los nombres nuevos.
- Suite completa en la CI: **3305/3305/0**, run 50871996944, `02ab35f`, con todos los jobs al primer intento. La suite escribe las órdenes nuevas
  (`test_console`, `desktop`, `tcp drop-tx 12`, `tcp stale-ts 10`, `tcp drop-rx 6`, `persistence` en la consola de
  recuperación, `cat /proc/smp_stress`), `test_posix` escribe `persistence`, `help` e `install 99 confirm` en
  `/dev/recuperacion` (TEST 5030) y lee `/proc/self/mount_reason` (TEST 5009), y `abi-linux frontera` pone `watch` y
  `strict` (T-058).

## Resultado

- La consola del núcleo, `/dev/recuperacion`, `/proc` y `/etc/portix` solo aceptan nombres en inglés.
- Mismo número de comprobaciones (ESPERADAS 3305), todas en verde.
- Queda la parte 2: los programas de `userland/` y sus subórdenes, `paralelo` → `parallel`, `recuperacion` →
  `recovery` (con `/dev/recuperacion`), `init --teclado`, el alias `ayuda` y los ficheros del invitado de `scripts/`.
