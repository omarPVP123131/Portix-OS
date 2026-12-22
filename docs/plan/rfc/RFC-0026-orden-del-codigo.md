# RFC-0026 · Orden del código: nombres en inglés, módulos pequeños y después la arquitectura

- **Estado:** Aprobada (2026-12-19: decisiones del usuario; etapa R en curso tras cerrar T-112)
- **Etapa:** R
- **Depende de:** RFC-0024 (regla 12 y pregunta 6), RFC-0003 (orden de trabajo), RFC-0008 (objetos y concurrencia)
- **Tickets:** T-259 … T-273, T-280 … T-282, T-284, T-285, T-076 (orden: T-112, T-259, T-260, T-261, T-076, T-262 … T-268, T-280, T-269, T-270, T-281, T-271, T-282, T-284, T-272, T-285, T-273)
- **Sustituye / absorbe:** la pregunta 6 de RFC-0024 (la regla 12 en el código que ya existe); T-076 (dividir `syscall/mod.rs`), que pasa de la etapa D a la R
- **Creada:** 2026-12-19 · **Última revisión:** 2026-12-21

## Resumen

Todo el proyecto se reordena por zonas, sin cambiar lo que hace: nombres de código en inglés, ficheros grandes
partidos en módulos con una responsabilidad y un comprobador que impide volver atrás. Cada zona es un ticket P1
con la suite completa verde. Después se adelanta la arquitectura (sacar piezas del núcleo, etapas D y E).

## Problema

Medido en `4981cf7` (código propio, sin `target/`):

| Zona | Líneas | Ficheros más grandes |
|---|---|---|
| `kernel/src` | 84 587 | `syscall/mod.rs` 17 468 · `process/mod.rs` 6 553 · `mem/paging.rs` 3 031 · `fs/ext2.rs` 2 507 · `arch/isr_handlers.rs` 2 136 · `console/terminal/commands/disk.rs` 2 048 |
| `userland` | 91 567 | `test_posix/src/main.rs` 50 812 · `portix-rt/src/syscall.rs` 2 867 · `dbg` 2 749 · `portix-wl/src/real.rs` 2 612 · `portix-wm/src/main.rs` 2 122 |
| `scripts` | 43 797 | `headless_runner.py` 8 311 · `build.py` 3 142 |
| `boot` | 3 529 | `stage2.asm` |

- **Ficheros monolíticos.** Un cambio en una llamada al sistema obliga a moverse por un fichero de 17 000 líneas.
  Las pruebas de `test_posix` viven en un único `main.rs` de 50 000. Y el runner que certifica todo está en
  8 300 líneas. Cuesta encontrar las cosas y revisar los cambios, y dos tickets chocan aunque toquen cosas distintas.
- **Nombres mezclados.** La regla 12 de RFC-0024 (código en inglés, documentación y comentarios en español) se
  aplica desde T-237 solo al código nuevo. Casi todo lo anterior tiene nombres en español (`ceder_pantalla`,
  `vaciar_scancodes_consola`, `al_escritorio`) mezclados con inglés (`process_exit`, `raise_for_pid`).
- **Núcleo monolítico.** FS, red, drivers y escritorio de consola corren en el núcleo bajo un cerrojo grande
  (RFC-0002, tabla de la promesa). Sacarlos está aprobado (etapas D y E), pero sobre este código es más caro.

## Propuesta

Decidida por el usuario el 2026-12-19 (ver «Decisiones»).

**1. Qué pasa al inglés: solo los nombres del código.** Funciones, tipos, variables, constantes, módulos,
ficheros de código, *crates* y etiquetas de ensamblador. **No cambian:** los comentarios y la documentación
(español, regla 12), los textos que ve el usuario (consola, menús, ayuda: RFC-0015), las trazas por la serie y
las etiquetas de las comprobaciones (la suite y las sondas las buscan literalmente), los números de llamada y la
ABI. **Las órdenes que escribe el usuario** (nombres de programa, órdenes de la consola, subórdenes, rutas como
`/dev/recuperacion` y valores de configuración) también pasan al inglés desde el 2026-12-21 (T-282), y con ellas
las opciones, los valores y las variables de entorno de los guiones del anfitrión (T-284); los textos que ve siguen
en español.

**2. Organización (código limpio).**

- Un fichero, una responsabilidad. **Tope orientativo de 800 líneas por fichero.** Los ficheros que ya lo pasan
  quedan en una deuda congelada (`scripts/size_debt.txt`, como `safety_debt.txt`): no pueden crecer y
  salen de la lista cuando su zona se reordena.
- Funciones cortas, con un nombre que diga qué hacen; sin abreviaturas opacas.
- Un **glosario** (documento nuevo en `docs/`, de T-260) fija la traducción de cada término (proceso → `process`,
  pantalla → `screen`, escritorio → `desktop`, consola → `console`, recuperación → `recovery`…), para que dos
  zonas no traduzcan lo mismo de dos formas.
- `syscall/` se parte en `linux/`, `portix/` y la parte común (lo que pedía T-076), y dentro de cada una, por
  familia: ficheros, procesos, memoria, señales, tiempo, red, IPC, `ptrace` y dispositivos.

**3. Sin cambiar lo que hace.** Cada ticket solo mueve y renombra. No arregla ni añade nada: un hallazgo se
apunta como ticket aparte. Se exige:

- la suite completa verde con el mismo número de comprobaciones (`ESPERADAS` no cambia);
- `check_repo`, `clippy_safety` y `check_rules` en verde. La deuda de `// SAFETY:` no sube; las entradas se
  mueven con `--update-debt`;
- las trazas y las etiquetas de la suite, byte a byte iguales;
- los documentos vigentes que citan una ruta movida, corregidos (`check_semantics`). Las evidencias de
  tickets cerrados son históricas y no se tocan.

**4. Cómo se protege.** T-260 va primero: un comprobador en `check_repo` que falla si una línea nueva o cambiada
de un diff introduce un identificador en español (lista de palabras y raíces del glosario, más tildes y eñes
en identificadores), y si un fichero de la deuda de tamaño crece.

*Cómo quedó (T-260):* `scripts/code_order.py`, en `check_repo`. En vez de leer el diff, congela por fichero los
identificadores en español que ya había (`scripts/names_debt.txt`, 11 903 en 392 ficheros) y los ficheros de
más de 800 líneas (`scripts/size_debt.txt`, 41), y falla con un identificador en español que no esté
congelado en ningún fichero o con un fichero que pasa del tope o de su tamaño congelado. Así da lo mismo de
dónde venga el cambio (un commit, un PR, una rama larga), y una línea nueva puede llamar a una función en
español de una zona que aún no se ha renombrado. El léxico (`scripts/spanish_words.txt`) y el
[glosario](../../GLOSARIO_CODIGO.md) dicen qué es español. Las deudas solo bajan: `--update-debt` quita lo
arreglado y nunca añade.

**5. Troceado: un ticket P1 por zona, en partes.** Cada parte es un commit con `[full suite]`. El orden va
del núcleo hacia fuera, y el runner al final, para no mover la red de seguridad mientras se mueve lo que vigila:

| Ticket | Zona |
|---|---|
| T-259 | La CI recupera el nightly fijado (`missing manifest`) |
| T-260 | Comprobador de nombres y de tamaño, glosario y deuda de tamaño |
| T-261 | `kernel/src/process/` |
| T-076 | `kernel/src/syscall/` (`linux/`, `portix/`, común; por familia) |
| T-262 | `kernel/src/mem/`, `arch/` y `boot/` |
| T-263 | `kernel/src/drivers/` |
| T-264 | `kernel/src/fs/`, `elf.rs`, `ipc.rs` y `lkm/` |
| T-265 | `kernel/src/net/` |
| T-266 | `kernel/src/console/`, `ui/`, `graphics/`, `system/`, `time/`, `util/` y `main.rs` |
| T-267 | `userland/crates/portix-rt/` |
| T-268 | `portix-wm`, `portix-wl`, `init` y `recuperacion` |
| T-269 | El resto de `userland/bin/` (`pkg`, `dbg`, `portix-cc`, `portix-fuzz`, `portix-bench`, `sh`, `python`, `httpd`, herramientas) |
| T-270 | `test_posix`: en módulos por área, con los mismos números de TEST y la misma salida |
| T-271 | `build.py` y el resto de `scripts/` |
| T-272 | `headless_runner.py`, en un paquete con una sección por módulo |
| T-273 | Adelantar la arquitectura: qué sale primero del núcleo |
| T-280 | Nombres de fichero y de directorio en inglés: el comprobador los mira y congela los que había |
| T-281 | `userland/c_linux/` y `userland/linux-gui/`, que no estaban en ninguna zona |
| T-282 | Las órdenes que escribe el usuario: programas, órdenes de la consola, subórdenes, `/dev/recuperacion` y los valores de `/etc/portix/abi` |
| T-284 | Las opciones de los guiones del anfitrión, sus valores y las variables de entorno que se les dan |
| T-285 | Los flujos de la CI (`.github/workflows/`): el comprobador también los mira, y sus variables y salidas de paso pasan al inglés |

**6. Después, la arquitectura.** Con el código ordenado, T-273 propone el orden para adelantar lo que ya
está aprobado en D y E y que saca piezas del núcleo o quita el cerrojo grande: T-073 … T-075 (objetos y
cerrojos), T-139 (concesión de dispositivos), T-008 y T-145 (drivers en Ring 3 reemplazables en caliente). El
usuario lo decide.

**6a. Medidas para decidirlo (T-273, en `2b59859` y `775e338`; con KVM, la run 50953037910).**

- **El cerrojo grande.**
  - Fuera de él solo corren las syscalls 39, 102, 104, 107, 108, 110, 186 y 309; 228 y 229 con los relojes 1,
    4 y 7; `stat` y `open` de solo lectura relativos al cwd; y los fallos anónimos y COW de procesos sin hilos.
    Se apaga con `/proc/sys/portix/bkl_free`. Todo lo demás lo toma.
  - Estas son las primeras cifras `[SCALE]` con KVM: el perfil de la CI se colgaba antes de llegar a ellas,
    hasta T-286. Escala con dos CPU:

    | Carga | Sin el cerrojo | Con él |
    |---|---|---|
    | `getppid` | ×1,64 | ×1,50 |
    | `stat` | ×1,56 | ×0,99 |
    | `abrir_leer` | ×1,19 | ×0,76 |
    | fallos | ×1,70 | ×1,42 |
    | `fallos_hilos` | ×1,22 | ×1,13 |

    Donde se quitó el cerrojo, se escala, y donde se toma, `stat` y `abrir_leer` no escalan. `fallos_hilos` se
    queda en ×1,22 incluso sin el cerrojo (4 385 reintentos en 20 000 fallos, 4 376 por `pte_ocupado`); el
    criterio de T-074 pide ×1,5. Con TCG sale lo mismo (×1,54 frente a ×0,98 en `stat`, y ×1,06 en
    `fallos_hilos`).
- **Lo que pide T-073.**
  - El descriptor guarda la ruta (`FsFileInfo.path: [u8; 256]`, `process/types.rs:24`).
  - `FsFile(` sale 69 veces en 21 ficheros, y `FdType` tiene 21 variantes.
  - `DIRFD_BASE` (`syscall/path.rs:25`) es un cerrojo global.
  - Hay 51 `static mut` en el núcleo.
  - T-075 y T-074 parten de T-073.
- **Lo que pide T-139.** Root puede desviar las IRQ 1 y 12 de otro proceso, y `portix-wm` necesita root para
  `MMAP_DEVICE`. Toda la decisión pasa por `can_touch_hardware` (`syscall/portix/hardware.rs:17`), que se
  llama en 7 sitios (`hardware.rs` y `input.rs`). Es un cambio acotado, y T-008 lo necesita.
- **Lo que pide T-008 / T-145.** Los drivers tienen 17 980 líneas: almacenamiento 10 746 y red 1 031. La red
  es el primer driver candidato, y el más pequeño.
- **Contra Alpine (KVM, run 50939394230).** Portix está cerca en `getppid` (×1,2), `open`+`close` (×1,2),
  `stat` (×1,1), `fork`+`exit` (×1,3) y la escritura con `fsync`. Gana en la ida y vuelta por tubería
  (×0,42). Queda lejos en `fork`+`exec` (×2,0) y, sobre todo, en `pthread_create`+`join` (10,0 ms frente a
  29,6 µs, ×338). Esto último no lo arregla ninguna de las seis candidatas.

**6b. Propuesta (elegida por el usuario el 2026-12-21, ver «Decisiones»).**
- **Orden mixto:**
  1. T-139 primero: cierra un agujero real con un cambio acotado, y es requisito de T-008.
  2. Después T-073 → T-075 → T-074: lo que más núcleo saca del cerrojo grande, y lo que la medida dice
     que no escala.
  3. Al final T-008 (empezando por la red) → T-145.
- **Las otras dos opciones:**
  - seguridad primero: T-139 → T-008 → T-145 y después T-073 → T-075 → T-074;
  - concurrencia primero: T-073 → T-075 → T-074 y después T-139 → T-008 → T-145.
- Las cifras de KVM de los criterios de T-074 y T-075 las da la CI, que ya puede medirlas.

**7. Qué espera.** Mientras dure la etapa R, el producto (T-248, T-250, T-184…) y las etapas A–F esperan. La
excepción es lo urgente (P0) y lo que rompa la suite.

## Preguntas para el usuario

Ninguna abierta. La del orden de la arquitectura (T-273) se decidió el 2026-12-21.

## Decisiones

- **2026-12-19 · Alcance (decisiones del usuario, por `ask_user`).**
  - «Monolítico» son las dos cosas: primero el orden del código (sin cambiar lo que hace) y después adelantar
    la arquitectura.
  - Al inglés pasan solo los nombres del código. Comentarios, documentación y pantalla siguen en español.
  - Tickets propios P1 por zonas, en todo el proyecto, en varios commits que no rompan nada.
  - Un ticket por zona con la suite completa en cada uno, y un comprobador en `check_repo` que falle con
    nombres en español en las líneas nuevas.
- **2026-12-19 · Consecuencias.** Cierra la pregunta 6 de RFC-0024 con sus opciones (b) y (c). T-076 pasa a esta
  RFC y a la etapa R. La etapa R va antes de A–F y del producto, y empieza al cerrar T-112, cuya parte 2 no
  certificó (3289/3293 en la run 50535422004).
- **2026-12-21 · Orden de la arquitectura (decisión del usuario, por `ask_user`, T-273).**
  - Se elige el orden mixto de §6b: T-139 → T-073 → T-075 → T-074 → T-008 (la red primero) → T-145.
  - Los seis pasan a «Listo» y P1 sin cambiar de etapa: se adelantan desde D y E y no esperan a que
    lleguen A–C.
  - El usuario pide además un ticket P1 para `pthread_create`+`join` (×338 frente a Alpine). Es T-287, y va
    antes de la arquitectura.
  - Orden que queda: T-283 → T-287 → T-139 → T-073 → T-075 → T-074 → T-008 → T-145. Después siguen los demás
    P1 de la etapa A, salvo que salga algo P0.
- **2026-12-22 · Lo que lee una máquina, en inglés (pedido del usuario: «¿por qué todavía hay palabras en
  español como vigilar o estricto? Dijimos que solo inglés»).**
  - El comprobador solo miraba identificadores y nombres de fichero. Se le escaparon los valores que se
    escriben o se leen como datos: cómo nombraban los documentos los modos de la frontera (`watch` y `strict`
    desde T-282), la clave `AbiCruces:` de `/proc/<pid>/status` y 146 rótulos de la serie.
  - T-288 arregla la frontera de ABI; T-289, el resto (rótulos, la marca `[full suite]`, los artefactos
    de la CI y las claves), y amplía el comprobador para que no vuelva.
  - Los textos de pantalla y los documentos siguen en español (decisión del 2026-12-21).
  - Orden que queda: T-288 → T-289 → T-287 → T-139 → T-073 → T-075 → T-074 → T-008 → T-145.

## Criterio de aceptación

- Ningún fichero de código pasa de 800 líneas y `scripts/size_debt.txt` está vacía, o cada excepción está
  justificada en esta RFC.
- El comprobador de nombres no encuentra identificadores en español en todo el árbol (no solo en el diff), ni
  nombres de fichero o de directorio en español (`scripts/file_name_debt.txt` vacía, T-280).
- Desde T-289, el comprobador tampoco encuentra rótulos de la serie, marcadores ni claves
  `snake_case` leídos por una máquina con palabras en español (`scripts/spanish_words.txt`, T-289).
- La suite completa certifica con el mismo total que al empezar la etapa, y cada ticket de zona dejó su evidencia
  en `docs/evidencias/`.
- T-273 decidido por el usuario: los tickets de D y E que se adelantan tienen prioridad y orden nuevos.

## Historial

| Commit | Cambio |
|---|---|
| — | RFC nueva y aprobada con las decisiones del usuario del 2026-12-19; tickets T-259 … T-273 y T-076 |
| — | 2026-12-20, petición del usuario: también los nombres de fichero en inglés; T-280 (comprobador y deuda) y T-281 (`c_linux/` y `linux-gui/`, sin zona) |
| — | 2026-12-21, petición del usuario: también las órdenes que escribe el usuario en inglés (antes quedaban fuera, §1); T-282, después de T-271 |
| — | T-260 hecho: `scripts/code_order.py`, glosario y las dos deudas congeladas (nombres y tamaño) |
| `b30a25a` | T-261, parte 1: `process/` partido en módulos de menos de 800 líneas, sin cambiar lo que hace |
| `ce65c88` | T-259 hecho: «Comprobaciones del repositorio» en verde en tres runs seguidas |
| `6a4b6f3` | T-261 hecho, parte 2: los nombres que define `process/` en inglés, `carga.rs` → `cpu_stats.rs` y `temporizadores.rs` → `timers.rs`; las dos partes certificadas con 3293/3293/0 (runs 50564311834 y 50566416813) |
| `01e509c` | T-076, parte 1: `syscall/mod.rs` partido en `linux/`, `portix/` y 35 ficheros comunes por familia, todos de menos de 800 líneas, sin cambiar lo que hace; certificada con 3293/3293/0 (run 50570553129) |
| `f17f643` | T-076 hecho, parte 2: los nombres que define `syscall/` en inglés y ocho submódulos renombrados (`cerrojos.rs` → `file_locks.rs`, `sueno.rs` → `sleep.rs`…); certificada con 3293/3293/0 (run 50572654860) |
| `a5c427b` | T-262, parte 1: `mem/paging.rs`, `arch/isr_handlers.rs` y `arch/smp.rs` partidos en módulos; `stage2.asm` e `isr.asm` con `%include` (mismos bytes); `efi_main` en `loader.rs`. Ningún fichero de la zona pasa de 800 líneas y no cambia lo que hace; certificada con 3293/3293/0 (run 50577089955) |
| `583ea43` | T-262 hecho, parte 2: los nombres de `mem/`, `arch/` y `boot/` en inglés, y `mem/marcos.rs` → `frame_alloc.rs` y `arch/smp_trampolin.asm` → `smp_trampoline.asm`. Mismos literales; `boot.bin`, `stage2.bin` y el trampolín, mismos bytes; certificada con 3293/3293/0 (run 50584164436) |
| `cc31c1c` | T-263, parte 1: `xhci.rs`, `ata.rs`, `vfs.rs`, `nvme.rs`, `procfs.rs`, `zstd.rs`, `ahci.rs`, `virtio_console.rs` y `fat32.rs` partidos en módulos; los trozos de un `impl` grande en su propio `impl`. Ningún fichero de `drivers/` pasa de 800 líneas y no cambia lo que hace; certificada con 3293/3293/0 (run 50588518386) |
| `653b038` | T-263 hecho, parte 2: los nombres de `drivers/` en inglés, y `storage/bloques.rs`, `instalador.rs` y `persistencia.rs` → `blocks.rs`, `installer.rs` y `persistence.rs`. Mismos literales; en la zona solo queda `x10DE` en la deuda de nombres; certificada con 3293/3293/0 (run 50593479943) |
| `ecff0d9` | T-264, parte 1: `fs/ext2.rs` partido en `cache`, `partition`, `block_io`, `mount`, `inodes`, `dirs`, `ops`, `vfs_impl` y `read`; el `impl Ext2` grande, repartido en cuatro `impl` propios. Ningún fichero de la zona pasa de 800 líneas y no cambia lo que hace; certificada con 3293/3293/0 (run 50602511618) |
| `6d34def` | T-264 hecho, parte 2: los nombres de `fs/`, `elf.rs`, `ipc.rs` y `lkm/` en inglés (el rasgo `SistemaDeFicheros` → `FileSystem`, con métodos de nombre POSIX), y `fs/ramfs_adaptador.rs` y `fat_adaptador.rs` → `ramfs_adapter.rs` y `fat_adapter.rs`. Mismos literales; en la zona solo quedan dos nombres de `system/symbols.rs` y `xC0DE` en la deuda de nombres; certificada con 3293/3293/0 (run 50603545421) |
| `b131051` | T-265, parte 1: `net/tcp.rs` partido en `connection`, `input` y `api`, y `net/ipv6.rs` en `routes`, `fragments`, `raw`, `ndp` e `input`. Ningún fichero de la zona pasa de 800 líneas y no cambia lo que hacen; certificada con 3293/3293/0 (run 50607927094) |
| `fa9122c` | T-265 hecho, parte 2: los nombres de `net/` en inglés (`UNIX_PENDING`, `mark_passcred`, `write_pending_resolv`…); `FinWait1`, `FinWait2`, `TCP_FLAG_FIN`, `snd_una` y `VecDeque`, identificadores permitidos. Mismos literales; en la zona no queda ninguna entrada de la deuda de nombres; certificada con 3293/3293/0 (run 50609278253) |
| `564a8f4` | T-267, parte 1: `portix-rt/src/syscall.rs` partido en `types`, `core_calls`, `posix_calls` y `linux_calls`, `tls13/mod.rs` en `client` y `server`, y `fs.rs` en `extra`. Ningún fichero de la zona pasa de 800 líneas, no cambia lo que hacen y ningún programa se toca; certificada con 3293/3293/0 (run 50658272468) |
| `16972eb` | T-267 hecho, parte 2: los nombres de `portix-rt` en inglés y su API pública cambiada a la vez en `curl`, `dbg`, `portix-cc`, `portix-wm` y `test_posix` (`sys_open_mode`, `split_watch_range`, `dns_server`, `gfx::keys`); los campos de `sockaddr_in`, `ssi_signo` y `EPOLL_CTL_DEL` como identificadores de Linux permitidos; `code_order.py` ya no lee nombres dentro de los números; certificada con 3293/3293/0 (run 50659694947) |
| `7acfd79` | T-268, parte 1: `portix-wm/src/main.rs` partido en `calculator`, `sessions`, `help`, `doom`, `window`, `draw`, `args` y `main_loop` (seis tramos del bucle de `main()` como funciones), y `portix-wl/src/real.rs` en `real/client.rs`, `requests.rs`, `server.rs` y `standalone.rs`. Ningún fichero de la zona pasa de 800 líneas y no cambia lo que hacen; certificada con 3293/3293/0 (run 50664213553) |
| `ebf18af` | T-268 hecho, parte 2: los nombres de `portix-wm`, `portix-wl`, `init` y `recuperacion` en inglés (`window_logic.rs`, `pty_session.rs`, `PtySession`, `MenuClick`, `TX_QUEUE_MAX`, `Watchdog`); las órdenes que teclea el usuario no cambian; los nombres del Vt quedan para T-266; certificada con 3293/3293/0 (run 50666522781) |
| `4ddda97` | T-266, parte 1: `console/terminal/commands/disk.rs` partido en `browse`, `read_write`, `modify`, `devices` y `sectors`; `graphics/driver/framebuffer.rs` en `draw` y `console`; `system/devsuite.rs` en `profiler`, `reports` y `control`; `console/terminal/editor.rs` en `render`; de `rust_main` salen `startup::ps2::start` y `startup::storage::mount_disks`. Ningún fichero de la zona pasa de 800 líneas y no cambia lo que hacen; certificada con 3305/3305/0 (run 50719948357) |
| `b63a58d` | T-266 hecho, parte 2: los nombres de `console/`, `ui/`, `graphics/`, `system/`, `time/`, `util/` y `main.rs` en inglés, con la API de `ui/vt.rs` a la vez en `portix-wm` y en las pruebas del anfitrión (`TextConsole`, `Op::ScrollUp`, `hand_over_screen`, `Vt::feed`, `linux_names::NAMES`); seis ficheros renombrados (`console_test.rs`, `self_check.rs`, `linux_names.rs`, `recovery.rs`, `desktop.rs`, `vt_screen.rs`). Mismos literales; en la zona no queda ninguna entrada de la deuda de nombres; certificada con 3305/3305/0 (run 50722325989) |
| `2a138d0` | T-269, parte 1: `dbg/src/main.rs` partido en `target`, `breakpoints`, `watchpoints`, `inspect`, `stepping`, `conditions`, `ranges` y `condition_language`; `portix-bench` en `cpu_load`, `scaling`, `fork`, `scheduling` y `profiles`; `python` en `value`, `evaluator`, `interpreter` y `parsing`; `sh` en `environment`, `jobs` y `execute`. Ningún fichero de la zona pasa de 800 líneas y no cambia lo que hacen; certificada con 3305/3305/0 (run 50738290257) |
| `d458014` | T-269 hecho, parte 2: los nombres de `userland/bin/` en inglés (sin `test_posix`), 659 nombres en 36 programas (`dbg`: `Symbol`, `spawn_traced`, `set_condition_n`; `pkg`: `Package`, `load_index`, `verify_signature`; `sh`: `JobState`, `expand_variables`), y `pkg/src/espacio.rs`, `presupuesto.rs` y `sha256_estado.rs` → `space.rs`, `budget.rs` y `sha256_state.rs`. Los nombres de los programas y los tres símbolos `#[no_mangle]` que busca la suite no cambian. Mismos literales; certificada con 3305/3305/0 (run 50740752130) |
| `c99eabc` | T-270, parte 1: `test_posix/src/main.rs` (50 823 líneas) partido en 60 ficheros de `src/suite/` con las pruebas en el orden en que corren (`basics`, `privilege_rules`, `linux_permission_rules`, `cpu_accounting_and_forks` y `tests_0022_0058` … `tests_4925_4926`) y nueve de `src/helpers/` con las sondas; los guiones que leían `main.rs` leen todas las fuentes con `scripts/posix_suite_sources.py`. Ningún fichero de la zona pasa de 800 líneas y no cambia lo que hace; certificada con 3305/3305/0 (run 50745729690) |
| `a347e53` | T-270 hecho, parte 2: los nombres de `test_posix` en inglés, 770 nombres en 54 ficheros (`run_sh`, `read_text_file`, `ThreadStack`, `T162Outcome`, `t190_kill_group`); las sondas conservan su prefijo de ticket y los literales, los números de TEST y la salida no cambian; la zona sale de la deuda de nombres (5 824 → 5 039); certificada con 3305/3305/0 (run 50750366976) |
| `075c93f` | T-271, parte 1: `scripts/build.py` (3 143 líneas) partido en 15 módulos de `scripts/builder/` y `linea_base.py` (928, hoy `baseline.py`) en dos, con `scripts/baseline_analysis.py`; `build.py` se queda como punto de entrada. Ningún fichero de la zona pasa de 800 líneas y `kernel.elf` y `portix.img` salen idénticos; certificada con 3305/3305/0 (run 50756044107) |
| `35c980e` | T-271, parte 2: 173 ficheros y directorios de `scripts/` y 3 de `.github/` con nombre en inglés (`plan_board.py`, `check_*`, `probe_*`, `merge_chunks.py`, `environment.sh`, `names_debt.txt`), con todas sus citas; los del invitado pasan con T-282. La deuda de nombres de fichero baja de 192 a 29 y `kernel.bin` sale idéntico; certificada con 3305/3305/0 (run 50863370789) |
| `02ab35f` | T-282, parte 1: las órdenes que se escriben al núcleo en inglés, sin alias en español: 24 nombres españoles fuera de la consola, `test_console`, `desktop` y `debug`; `install N confirm`, `persistence create N`, `tcp drop-rx`/`drop-tx`/`stale-ts`; `/dev/recuperacion` solo con nombres ingleses; `/proc/disk_profile`, `/proc/exec_profile`, `/proc/smp_stress`, `mount_reason`, `/proc/sys/portix/keyboard`, `/etc/portix/keyboard` y `/etc/portix/debug`; los modos de la frontera `watch` y `strict`. Cambian a la vez la suite, las sondas, `test_posix` y los programas que las escriben; certificada con 3305/3305/0 (run 50871996944) |
| `cef2f63` | T-282, parte 2: los programas y sus argumentos en inglés: `parallel`, `recovery` y `/dev/recovery`; `init --keyboard`, `--session`, `portix-wl --simulate-wm`, `portix-bus --check`/`--path`, `px-bench --noop` y siete opciones de `curl`; las subórdenes de `portix-bench`, `abi-linux`, `vdso-check` y `httpd`; `/proc/sys/portix/serial_trace` y `life_profile`, `irq1_with_lock`/`irq1_with_table`, `overflow_stack`; `portix-help` y `/var/lib/portix/help-seen`; su run (50882089317) dio 3304/3305 por la inestable de T-275 (T-025 E3c); certificada con la parte 3 (run 50889197422) |
| `83f710c`, `c754fe7` | T-282 hecho, parte 3: los ficheros del invitado de `scripts/` en inglés: `scripts/guest_probes/` y `scripts/guest_tests/` (`t005_threads.c`, `t028_clock.rs`, `t035_memory.rs`, `test_tN.sh`, `test_pcc*.c`, `test_tcc.c`), `/usr/src/test_*`, y los modos de las sondas (`t034 direct|asleep`, `t028 clock`, `t237 full`, `t035 lazy|guarded-stack`…); la deuda de nombres de fichero queda en 0; certificada con 3305/3305/0 (run 50889197422), con la parte 2 |
| `5438a78`, `6d99e54` | T-284 hecho: las opciones de los guiones del anfitrión en inglés y sin alias (64, de `--comprobar` a `--check`), los trozos `ecosystem`, `rust-threads` y `languages`, las cargas de `kvm_profile.py`, los modos de las sondas, `ci_source_cache.py save\|restore` y seis variables `PORTIX_*`; el glosario ya no exime las opciones; certificada con 3305/3305/0 (run 50898487275) |
| `5af2b32` | T-272, parte 1: `scripts/headless_runner.py` (8 311 líneas) partido en 24 módulos de `scripts/headless/`. Cada sección de la suite es un método y `run_tests` las llama en el mismo orden; la tabla de `test_posix` está en cinco módulos de datos. `headless_runner.py` se queda como orden y reexporta lo que importan las sondas. Ningún fichero pasa de 800 líneas; la deuda de tamaño se queda vacía. Comparado por su AST con el original ([evidencia](../../evidencias/t272/L1-particion.md)).; certificada con 3305/3305/0 (run 50909670505) |
| `539e34f` | T-272 hecho, parte 2: 301 nombres de `scripts/headless/` y de `headless_runner.py` en inglés (82 miembros de `PortixHeadlessRunner`, 14 de módulo, 205 locales). Fuera del paquete cambian solo sus usos, en 48 ficheros. Las trazas, las comprobaciones y las claves de `resultados.json` siguen igual. Los 21 nombres de otros guiones quedan para T-271. Comparado por su AST, con el mapa aplicado, con `5af2b32` ([evidencia](../../evidencias/t272/L2-nombres.md)); certificada con 3305/3305/0 (run 50914589245) |
| `87e37d8` | T-271, parte 3a: los identificadores de Python de `scripts/` en inglés: 2 226 nombres en 214 ficheros (`verificar_mapeos_java` → `verify_mappings_java`, `AVISOS` → `WARNINGS`, `ESPERADAS` → `EXPECTED`…), con sus usos y sus menciones; no cambian trazas, comprobaciones, órdenes del invitado ni claves de JSON. La deuda de nombres baja de 3 595 entradas a 308; certificada con 3305/3305/0 (run 50928932957) |
| `e71825e` | T-271, parte 3b: los identificadores del invitado y de los guiones de la CI en inglés: 307 nombres en 16 sondas y programas de C, C++, Rust, NASM y Java, las variables de `ci_*.sh` y el Python de `build.yml`; `code_order.py` mira también `.cpp` y `.java`, y los flujos de la CI quedan en T-285. La deuda de nombres baja de 308 entradas a 10; certificada con 3305/3305/0 (run 50932839334) |
| `386b467` | T-271 hecho, parte 3c: los últimos 10 nombres en español (`tail`/`words` en `mem_intrinsics.rs`, `physical_address`, `patch_zone`, `burn_fnv`/`burn_collatz` de `portix-bench` con las claves que busca el profiler, y las claves de `/proc/disk_profile` como cadenas en `test_baseline.py`); `kernel.bin` idéntico. La deuda de nombres queda a 0; certificada con 3305/3305/0 (run 50936476937) |
| `8881472` | T-285 hecho: `code_order.py` mira también `.github/workflows/` (ids de trabajos y pasos, claves de `env`/`matrix`/`outputs`/`inputs`, salidas de los pasos, el shell de los `run:` y sus heredocs de Python) y ve las asignaciones de shell con sangría; 24 nombres de los flujos y de `test_t015.sh` en inglés, con los mismos nombres de comprobación en GitHub; certificado con 3305/3305/0 (run 50939394230) |
