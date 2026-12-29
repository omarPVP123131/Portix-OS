# RFC-0014 · 2.2.0: sin nada falso, estable y medido

- **Estado:** Aprobada (en curso)
- **Etapa:** 0, A y B (RFC-0003)
- **Depende de:** —
- **Tickets:** T-091 … T-101, T-102 (en espera), T-103 … T-110, T-151, T-154, T-155, T-156, T-158, T-181, T-185, T-206 … T-209, T-220, T-221, T-223, T-233, T-247, T-257, T-258, T-027, T-134, T-135, T-136, T-138
- **Sustituye / absorbe:** §1, §2 y §5 de `PENDIENTES.md`; v2.2.0 del ROADMAP
- **Creada:** 2026-12-06 (commit `a5db771`) · **Última revisión:** 2026-12-07

## Resumen

La 2.2.0 limpia y estabiliza antes de añadir funciones. Retira lo falso que ve el usuario y lo falso de la suite, y añade banco de pruebas, línea base y consumo.

## Problema

Es una decisión anterior al plan maestro. Se incorporó sin cambiar su contenido, para que tenga una
sola fuente y un registro auditable. Origen: §1, §2 y §5 de `PENDIENTES.md`; v2.2.0 del ROADMAP.

## Decisión vigente

Limpiar y estabilizar antes de añadir funciones: retirar lo falso que ve el usuario (etapa 1) y
lo falso de la suite (etapa 2), banco de pruebas y línea base, estabilidad y consumo. Lo hecho está
en el CHANGELOG. Lo abierto son los tickets listados.

## Nota

El trabajo de rendimiento sin cerrojo grande que se hizo dentro de la 2.2.0 no estaba en esta
decisión. Se rige ahora por RFC-0008 (pregunta 1).

## Preguntas para el usuario

Ninguna abierta.

## Decisiones

- **Antes del plan** · aprobada en §1, §2 y §5 de `PENDIENTES.md`; v2.2.0 del ROADMAP.
- **2026-12-07** · incorporada al plan maestro sin cambios (commit `a5db771`).
- **2026-12-07 · T-098 →** `losetup` y los dispositivos loop se retiran; unos loop reales necesitarían
  RFC propia. **T-107 →** fuera la ventana «Cliente externo»; el editor que guarda pasa a T-111.
  **T-110 →** `rescue_console.rs` se borra; la consola de texto se diseña con T-112.
  **T-099/T-100 →** ver RFC-0009: se quedan avisando y se retiran con T-144.
- **2026-12-07 · Alcance de T-105 →** las `PENDIENTE` (1 378) y las `RESUMEN-DE-EPOCA` (219). Las
  867 `SIN-SUSTRATO` se reparten en tickets por subsistema (T-154). La cifra del ticket (1 385) era
  solo las `PENDIENTE` y la de la auditoría (2 478), las tres clases juntas.
- **2026-12-17 · Triaje de T-105 →** se borran los `RESUMEN-DE-EPOCA` y toda `PENDIENTE` vaga, ya
  cubierta por una prueba que cuenta o de algo que Portix no tiene; esta última no pasa a
  `SIN-SUSTRATO`: si el subsistema llega, su ticket trae sus pruebas. Se convierten las que nombran
  un comportamiento concreto sin cubrir. Por lotes, con la tabla `docs/evidencias/t105/destino.md`.
- **2026-12-07 · T-103, stubs nativos →** inventario en `docs/evidencias/t103/inventario.md`.
  **Reloj:** `settimeofday` y `clock_settime` reales, solo root, sin escribir el CMOS (como Linux),
  y traducidas también en la ABI Linux (164 y 227). **Montajes:** `pivot_root` y `move_mount` con
  ENOSYS (necesitan espacios de nombres de montaje, otra RFC); `statmount` y `listmount` leen la tabla
  real. **Capacidades:** `capset` con ENOSYS; `capget` sigue (dice la verdad con «solo root»).
  **Planificador:** SCHED_OTHER real por nice; las políticas de tiempo real, EPERM hasta un
  planificador de tiempo real con RFC propia. **TLS de 32 bits y obsoletas:** `set/get_thread_area`,
  `ustat` y `lookup_dcookie` con ENOSYS; `getdomainname` lee lo mismo que `uname`. **Hallazgo:** el
  nice no pesa en el reparto → T-155 en la etapa B.
- **2026-12-07 · Tras T-103 →** (1) Un puntero nulo en `sched_getparam`, `sched_getattr` y
  `sched_setattr` da EINVAL, como Linux (antes EFAULT; TEST 257, 559 y 563). (2) Los temporizadores
  de hora absoluta sobre el reloj de pared se convertían en relativos al armarse; ahora que la hora
  se puede cambiar, deben seguir el cambio como pide POSIX → T-156 en la etapa A. (3) `/proc/*/mountinfo`
  pasa a los ids reales de la tabla de montajes → T-158 en la etapa 0. (`setpriority` sin
  comprobación de dueño va a RFC-0004, T-157.)
- **2026-12-11 · T-154 →** cada `NO-SUBSTRATE` de `test_posix` lleva su ticket en el mensaje
  (`NO-SUBSTRATE (T-NNN):`) y `scripts/check_no_substrate.py` (en `check_repo`) falla si falta, si
  el ticket no existe o si ya está Hecho. De las 867: 570 con dueño (461 llaman a una syscall sin brazo,
  repartidas por familia entre T-079, T-101, T-139, T-168 y ocho tickets nuevos, T-195 … T-202; 109
  genéricas encajan en un ticket del plan); 276 genéricas (solo un `println`) sin ticket que las recoja
  se retiran (Vulkan, Bluetooth, Wi-Fi, TPM, ML-KEM, impresión, ACPI…); 21 con sustrato pasan a
  `PENDIENTE` (T-105): Wayland de `portix-wl`, `grep`/`wc`/`head`/`tail`, NVMe, edición de línea y las
  seis de `syslog`, real desde TEST 4927. Reparto: [`docs/evidencias/t154/`](../../evidencias/t154/despues.md).
- **2026-12-12 · Retiradas de T-154, revisión →** siete de las 276 sí tenían dueño y vuelven. Las de USB
  (3384, 3693, 3696) van a T-203, nuevo en RFC-0022; las de páginas gigantes (4546, 4547), a T-204, nuevo
  en RFC-0013; la del nice (4609), a T-155; y 4126 a `PENDIENTE`. Quedan 576 `SIN-SUSTRATO` con dueño,
  269 retiradas y 22 que pasaron a `PENDIENTE`.
- **2026-12-12 · T-158 → una sola tabla de montajes.** `/proc` y `/dev`, que el núcleo sirve por
  prefijo, entran en la tabla como montajes de tipo `proc` y `devtmpfs`, con id del mismo contador
  (`SIGUIENTE_ID_MONTAJE`, nunca reutilizado). `/proc/self/mountinfo`, `/proc/mounts`, `statmount` y
  `listmount` salen todos de `vfs::montajes()`: mismos ids y mismos padres (`/dev/shm` cuelga de
  `/dev`). Cambia lo de T-103: `listmount` cuenta también `/proc` y `/dev`, y la TEST 4946 deja de
  descontarlos. Mejor que Linux, cuyo `mountinfo` usa ids de 32 bits que se reutilizan junto a los de
  64 bits de `statmount`. El número de generación de la tabla va a la ABI nueva: T-205 (RFC-0009).
- **2026-12-12 · T-181 → decoraciones de servidor por protocolo.** `real.rs` (el servidor Wayland de
  `portix-wm` y `portix-wl`) anuncia `zxdg_decoration_manager_v1` v1 y, pida el cliente lo que pida
  (`set_mode(client_side)`, `unset_mode`), contesta `configure(server_side)` seguido de un
  `xdg_surface.configure` que lo confirma: el WM dibuja la barra de toda ventana y es el único modo
  sin dos barras. En el primer configure va en la misma secuencia. Qt6 deja de dibujar su barra; los
  clientes que se decoran solos sin negociar (GTK4) son T-182. TEST 4988, un cliente Wayland sin
  libwayland contra `portix-wl --serve --once`.
- **2026-12-12 · T-185 → el dispositivo DRM con pruebas que cuentan.** `/dev/dri/card0` solo lo
  ejercitaba la sonda gráfica semanal. Siete pruebas de `test_posix`: `open` (4052), `DRM_IOCTL_VERSION`
  (4053), `ADDFB2` XRGB8888 (4054), recursos, conector, encoder y CRTC (4989), *dumb buffer* (4990),
  `SETCRTC` (4991) y la cola de eventos por apertura (4992). 4053 y 4054 estaban como `SIN-SUSTRATO` de
  T-125 con el sustrato presente: con la regla de T-154 pasan a contar. Como T-185 no corrige un
  defecto, el «antes» es un núcleo con un fallo deliberado por prueba
  (`docs/evidencias/t185/mutaciones.patch`): las siete fallan, cada una por lo suyo.
- **2026-12-12 · Hallazgo al revisar T-158 → T-206 (P3, etapa 0).** `vfs::list_mounts()` añadía un
  «/ fat32» fijo y la autocomprobación del VFS, su único uso, no podía fallar. Pasará a leer la tabla
  única (`vfs::montajes()`) y a exigir raíz; `list_mounts()` se retira. Hecho el 2026-12-18
  con la TEST 5020, que cruza la línea con `mountinfo`.
- **2026-12-18 · Hallazgo de T-170 → T-257 (P2, etapa 0).** En ramfs, `stat` no sigue los enlaces
  simbólicos (`RamFs::metadatos` da los del enlace): `getxattr` por un enlace de `/tmp` veía los
  atributos del enlace. La TEST 5019 hace esa parte en `/var/tmp` (ext2). Hecho el 2026-12-18:
  `stat_path_internal` sigue el enlace por el VFS (TEST 5025).
- **2026-12-18 · Hallazgo de T-105 → T-258 (P3, etapa 0).** `/api/uptime` de `httpd` responde
  `{"uptime_seconds":4200}` fijo (hecho el 2026-12-18: los segundos de `/proc/uptime`, TEST 5026). Salió al triar la TEST 3920 en el lote 6, que cierra T-105: de las
  1618 `PENDIENTE` y `RESUMEN-DE-EPOCA`, 1554 se borraron, 63 se convirtieron y 1 se queda.
- **2026-12-12 · Hallazgos de T-190 → T-207 (P1) y T-208 (P3), etapa 0.** Un Zombie de Portix
  conserva todo su espacio de direcciones hasta que lo recogen (en Linux se libera al salir). Con los
  huérfanos que nadie recogía, eso era una fuga: el nieto que deja la TEST 4995 retenía las páginas
  COW de `test_posix` y la 4904 fallaba. T-190 recoge ya a los huérfanos (pasan a `ppid` 0; desde
  T-166, al pid 1, que los recoge con `waitpid`); T-207
  deja el Zombie en un registro con la memoria liberada al salir y T-208 añade
  `PR_SET_CHILD_SUBREAPER`. Decisión del usuario, tras hablar de cómo hacerlo mejor que Linux.
- **2026-12-12 · T-207 → el Zombie como ficha.** El usuario eligió tres cosas. (1) No esperar
  si otra CPU o un hilo siguen sobre el CR3 del muerto: una cola de pendientes que se reintenta en
  cada salida, `fork` y `wait4`. (2) Que `process_exit` use la misma cola, en vez de girar 2 s y
  dejar las tablas huérfanas. (3) Que, además de lo que hace Linux (`ptrace` → `ESRCH`, `vsize` y
  `rss` 0), el Zombie conserve su ficha de memoria en `/proc/<pid>/status`: `VmHWM`,
  `VmRSSalMorir` y `Liberado`. El hallazgo de `sys_exit_group` en portix-rt (`int 0x80` con el
  231, que es `SYS_SHMAT`) se arregla en el mismo ticket, también por decisión del usuario.
- **2026-12-12 · Hallazgo de T-193 → T-209 (P2, etapa 0).** El controlador NVMe ya lee y escribe
  bloques, pero no se registra como disco: solo lo usan su telemetría y `/proc/nvme`. T-209 lo hace
  un `BlockDevice` más, que pueda ser raíz como un disco SATA.
- **2026-12-14 · Diseño de T-209 (a criterio, con la regla de buscar lo propio si mejora a Linux).**
  - Nombres de Linux (`nvme0n1`, `nvme0n1p1`, mayor 259), porque los programas de Linux los esperan;
    lo propio son los menores fijos (16·i+p por orden de disco; Linux los reparte según aparecen) y
    los nombres estables que ya da T-090 (`UUID=` y `LABEL=` en el núcleo).
  - Un namespace de bloques de 4096 B sirve también a una ext2 de 1 KiB: el driver traduce a
    sectores de 512 y lee, modifica y escribe las escrituras parciales, y `/proc/nvme` las cuenta.
    En Linux el bloque del sistema de ficheros no puede ser menor que el lógico del disco, y esa
    ext2 no monta.
  - Pruebas: un arranque del runner con `portix.img` solo en un NVMe (sin IDE), y en `test_posix`
    los nodos, `/proc/diskstats`, un namespace de 4 KiB con ext2 de 1 KiB y la TEST 3367.
- **2026-12-14 · T-209 hecho.** Lo anterior, tal cual, con TEST 3367, 5012 y 5013 y el arranque con
  la raíz en NVMe. Hallazgos al hacerlo, arreglados en el mismo ticket: `sync(2)` solo vaciaba el
  dispositivo 0, `mount` con `LABEL=` o `UUID=` no buscaba en NVMe y, con la raíz en un NVMe, la
  FAT de `/boot` se buscaba en el dispositivo 0 (el lector de CD de QEMU): ahora es la del disco de
  la raíz.

## Criterio de aceptación

Se cumple cuando sus tickets (T-091 … T-101, T-102 (en espera), T-103 … T-110, T-151, T-154, T-155, T-156, T-158, T-181, T-185, T-206 … T-209, T-220, T-221, T-223, T-233, T-247, T-257, T-258, T-027, T-134, T-135, T-136, T-138) están en «Hecho», cada uno con su propio
criterio en [`TICKETS.md`](../TICKETS.md).

## Historial

| Commit | Cambio |
|---|---|
| `a5db771` | plan: plan maestro, 22 RFC, 95 tickets, auditoria de la documentacion y scripts/plan_board.py (RFC-0001) |
| `1fafa88` | plantilla v2 (T-141): ficha, resumen, registro de decisiones e historial |
| `30ab9e3` | decisiones del 2026-12-07 (4) |
| `bfb57fd` | T-151: módulos que prometen más de lo que la suite comprueba |
| `7b5b3e4` | limpieza de etapa 0, bloque 2: T-097, T-098, T-099, T-100, T-107 y T-110 hechos; T-134 hecho (CI sin avisos de Node 20) |
| `17fe6bd` | decisiones del 2026-11-28 tras T-056/T-057: T-154 y alcance de T-105 |
| `66ac01a`, `b300ac7` | T-103 hecho: stubs nativos reales o retirados con ENOSYS; T-155 nuevo; certificado 3103/3103/0 en la run 47835378898 |
| `9428e86` | Decisiones tras T-103: T-156 y T-158 nuevos |
| `c6df11c` | T-104 hecho: pruebas que prometían de más convertidas o renombradas, errno exacto de Linux; `bind` y `vmsplice` corregidos; certificado 3103/3103/0 en la run 47934886117 |
| `4c14100` | T-159 y T-160 hechos (RFC-0025): `ptrace`, `pidfd_getfd` y `kcmp` con credenciales; `POKE` en una copia privada; certificado 3106/3106/0 en la run 47959439438 |
| `9e1ad7e` | T-161 hecho (RFC-0025): `mount` y `umount2` solo para root, tipo desconocido `ENODEV`; TEST 2984 pide `ENODEV` para ntfs; certificado 3108/3108/0 en la run 47992214667 |
| `11171d3` | T-162 hecho (RFC-0025): `kill` con la regla de Linux, el pid 1 protegido y `sethostname` solo para root; 329-331 y 2262-2266 pasan a la zona de root; certificado 3112/3112/0 en la run 48003327711 |
| `a1d6d80` | T-163 hecho (RFC-0025): inventario de capabilities(7); `setgid` con euid 0, `setpriority`/`sched_setaffinity`/`ioprio_set` con dueño, `bind` < 1024 y los nodos de control de `/proc` solo root, `write` en `O_RDONLY` `EBADF`; la TEST 26 pasa a la zona de root; certificado 3116/3116/0 en la run 48109571517 (sobre `84d2001`, el mismo árbol) |
| `e627566` | T-164 hecho (RFC-0025): `setuid` de root cambia los tres uid, `seteuid`/`setegid` aceptan el guardado y el fsuid/fsgid siguen al efectivo; la TEST 25 deja a propósito el estado 1001/1001/0; certificado 3118/3118/0 en la run 48128567128 |
| `cda57e0` | T-165 hecho (RFC-0025): `fork` hereda el código (sólo lectura) de la imagen y del intérprete como COW de sólo lectura; `mprotect(PROT_WRITE)` y la escritura copian el marco en vez de escribir en el del otro proceso; certificado 3120/3120/0 en la run 48139823836 |
| `dbea1ef` | T-167 hecho: `get_process_cr3` y `clear_watchpoints` esperan el cerrojo de la tabla de procesos en vez de leer «ocupada» como «no existe»; `PTRACE_PEEK*`/`POKE*` y `PTRACE_CLEARWATCHPOINTS` ya no dan `ESRCH` con el objetivo vivo (TEST 4965, 20000 de cada con dos CPU); hallazgos T-174 y T-175; certificado 3121/3121/0 en la run 48151269200 |
| `d2037ee` | T-106 hecho: las 65 comprobaciones del runner que esperan un rótulo PASS/OK de un programa propio, o una línea de `test_ui`, revisadas en `banners.json` (`rotulos_runner`) y vigiladas por `test_no_false_banners`; `test_ui` imprime cada línea solo si pasaron sus pasos y el runner lo lanza una vez; `prueba_t015.sh` ya no da PASS con un dato distinto; T1b comprueba su bucle; hallazgo T-177; certificado 3124/3124/0 en la run 48199322597 |
| `be53fd9` | T-178 hecho: `read` de un extremo de `socketpair` copia todo lo que hay en cola hasta `count`, como una tubería (antes 128 bytes por llamada; libuv perdía el final de la salida de sus hijos y AutoMoc recibía `moc_predefs.h` cortado); `readv`, `recv`/`recvfrom` y `recvmsg` pasan por la misma lectura; TEST 4968; hallazgos de T-109 registrados: T-178, T-179 y T-180; certificado 3125/3125/0 en la run 48428155949 |
| `f6dfa29` | T-179 hecho: una página de un `mmap` de fichero cuyo relleno no pudo leer ya no se mapea a cero (la validación de punteros de usuario la rellenaba dentro de un intento sin el cerrojo grande, ext2 abortaba con EIO y la página quedaba a cero: la ruta `"/dev/null"` de `libuv.so.1` salía vacía y el hijo de `uv_spawn` de AutoMoc moría con 127); en un intento se aborta y se repite con el cerrojo; `/proc/smp` con `rellenos_aplazados` y `rellenos_fallidos`; `/proc/sys/vm/drop_caches` nuevo; TEST 4969; certificado 3126/3126/0 en la run 48475060917 (sobre `8c2b18e`, que añade la lectura de la línea nueva de `/proc/smp` en T-014b) |
| `a251160` | T-109 hecho: la sonda del ecosistema gráfico (Qt6, GTK4, SDL2, EGL) pasa entera en la CI sobre el `portix-wm` limpio (13/13 en la run 48485960421, `3c33a66`; capturas en el artefacto y en `docs/evidencias/t109/capturas/`); por el camino T-178 y T-179 (hechos) y T-180; faltaban el plugin `wayland` de Qt (`qt6-wayland`) y cerrar `portix-wm` sin condición en la sonda; `test_probe_gui_ci` con 17 pruebas; certificado 3126/3126/0 en la run 48487866163 (`a251160`) |
| `1cc310f` | T-151 hecho: inventario medido de todo `kernel/src`; retirados 13 módulos que se compilaban y no llamaba nadie (3313 líneas: Wi-Fi, ext4, tmpfs, ISO 9660, TLS del núcleo, cortafuegos, audio multicanal…), la orden `cache` y el chequeo de su «Page Cache»; `/dev/dsp` dice que descarta las muestras y TEST 2692, 2693 y 2723 dicen lo que comprueban (la 2723 era una tautología); guardia `scripts/test_live_modules.py`; tickets T-184 y T-185; certificado 3126/3126/0 en la run 48598302053 |
| `53b99d0` | T-172 hecho: `utimensat` y `utimes` fijan las fechas en ramfs y ext2 (operación `fijar_tiempos` del contrato; `stat` da atime y ctime reales); los 16 límites por proceso, heredados, con la regla de `do_prlimit`, y `prlimit64` sobre otro pid con la regla de leer de T-159 (solo NOFILE se aplica); `fchown` con la regla de `chown` en ramfs y ext2; `process_madvise` comprueba el acceso y da EINVAL; `mknod` de bloques EPERM documentado; TEST 4970 a 4976 (+7) y TEST 480 y 949 corregidas; certificado 3133/3133/0 en la run 48611749219 |
| `f015ec0` | T-175 hecho: `ipc::cleanup_process` espera el cerrojo con `lock()` (antes `try_lock` y «lock busy, skipping») y cada buzón lleva su dueño (`send` y `recv` descartan lo de otro pid), así que el buzón de un proceso muerto no pasa al siguiente de su ranura; TEST 4977 (+1), que pasa también antes porque en la CI nada compite por el cerrojo; certificado 3134/3134/0 en la run 48641729971 |
| `6b7fab3` | T-175 reproducido de verdad: TEST 4978 (+1) enruta la IRQ 1 a la sonda y cada víctima inyecta un byte en el i8042 (0xD2) antes de salir, así `notify_irq` tiene el cerrojo de la IPC en la otra CPU; con el núcleo viejo falla (3 de 160 rondas con fuga, 3 «lock busy»), con el nuevo no; `REG_IRQ(irq, 0)` quita la ruta; certificado 3135/3135/0 en la run 48651062445 |
| `e486965` | T-174 hecho: `set_watchpoint`, `get_watchpoints`, `set_bp_condn`, `clear_bp_cond` y `set_bp_cond_ignore` esperan la tabla de procesos con `lock()` (antes `try_lock`: `EAGAIN` en `SETWATCHPOINT` y las de condiciones, y `GETWATCHPOINTS` vacío sin error con la tabla en manos de la otra CPU); las de la trampa conservan `try_lock`; TEST 4979 (+1), 5 s con la carga de la 4965: antes 3 `EAGAIN` y 2 vacíos falsos, después ninguno; certificado 3136/3136/0 en la run 48656459011 (`94e6327`, reintento vacío sobre `e486965` porque apt falló en la run 48654568293) |
| `ad4d433` | T-187 hecho: `access`, `faccessat` y `faccessat2` miran el modo con la regla de Linux (uid real, efectivo con `AT_EACCESS`; root R/W siempre y X con algún bit x; clase dueño/grupo/otros; `EROFS` con `W_OK` en la FAT de `/boot`; `/dev` ya no da `ENODEV`); antes solo comprobaban que la ruta existiera; TEST 4980 (+1): antes `fallos=0x97fa1a`, después 0; certificado 3137/3137/0 en la run 48678705617 |
| `fb34d00` | T-189 hecho: `open`, `execve`, crear, borrar, renombrar, `chdir` y `truncate` miran los permisos con la regla de Linux (fsuid; w+x en el padre; sticky con `EPERM`; x en cada directorio del camino; `execve` pide x también a root; `EXDEV` y `EROFS` antes que `EACCES`); `open`, `creat` y `mkdir` respetan el modo menos la umask en las dos ABI; `/tmp` de ramfs 1777; la TEST 4912 corre con root; TEST 4981 (+1): antes `fallos=0xb3eff`, después 0; certificado 3138/3138/0 en la run 48696444931 |
| `e8f424d` | T-186 hecho: la IPC nativa en contexto de interrupción: la autocomprobación prueba sobre un buzón vacío y repone el del lector; rutas de IRQ atómicas (leídas sin cerrojo); la IRQ solo suma un aviso pendiente y lo entrega el tick (`try_lock`) o el `recv` del proceso, que despierta al receptor; `/proc/ipc` con los avisos, las tomas con espera en el aviso de IRQ y el gancho `irq1_con_cerrojo`; TEST 4982, 4983 y 4984 (+3): antes `0x3`, `0x3` y `0x5`, después 0; certificado 3141/3141/0 en la run 48725407533 |
| `fd8e349` | T-191 hecho: la IRQ 1 sin ruta (driver del teclado del núcleo) y el bombeo del terminal desde el tick despiertan al lector con `try_lock` de la tabla y, si está ocupada, lo deja al tick, que reintenta (`despertares_teclado_aplazados` de `/proc/ipc`); el contador `cerrojos_con_espera_en_aviso_irq` cubre todo el manejador de las IRQ 1 y 12; `read` de stdin y `/dev/tty` ya no devuelve 0 (EOF falso) al bloquearse con otro proceso listo: se rebobina (`SYSCALL_RESTART`) y mira otra vez ya bloqueado; gancho `irq1_con_tabla`; TEST 4985 y 4986 (+2): antes `0x3` y `0x7`, después 0; certificado 3143/3143/0 en la run 48889320144 |
| `913c2ef` | T-154 hecho: las 867 `SIN-SUSTRATO` de `test_posix` repartidas: 570 llevan su ticket en el mensaje (ocho tickets nuevos, T-195…T-202), 276 genéricas sin ticket retiradas y 21 a `PENDIENTE`; `check_no_substrate.py` en `check_repo.py`; certificado 3143/3143/0 en la run 48935966266 |
| `713c94c` | Retiradas de T-154 revisadas: 4609 vuelve a T-155 y 4126 a `PENDIENTE`; T-203 y T-204 nuevos (RFC-0022, RFC-0013); certificado 3144/3144/0 en la run 48956115888 |
| `daee773` | T-158 hecho: una sola tabla de montajes; `mountinfo`, `/proc/mounts`, `statmount` y `listmount` con los mismos ids, `/proc` y `/dev` incluidos; TEST 4946 rehecha y 4987 nueva; certificado 3144/3144/0 en la run 48956115888 |
| `a4836ec` | T-181 hecho: `portix-wm` y `portix-wl` anuncian `zxdg_decoration_manager_v1` y deciden `server_side`; Qt6 sale con una sola barra en la sonda (run 49009894787); TEST 4988 nueva; certificado 3145/3145/0 en la run 49009894737 |
| `4b380b5` | T-185 hecho: `/dev/dri/card0` con siete pruebas de `test_posix` que cuentan (4052…4054, antes `PENDIENTE` y `SIN-SUSTRATO`, y 4989…4992 nuevas), cada una comprobada con un fallo deliberado del núcleo; certificado 3152/3152/0 en la run 49019176603 |
| `ff1180c` | T-207 hecho: el espacio de un proceso se libera al salir y del Zombie queda la ficha (`VmHWM`, `VmRSSalMorir`, `Liberado` en `/proc/<pid>/status`); otra CPU o un hilo sobre el CR3 → cola de pendientes sin espera, también en `process_exit`; `sys_exit_group` de portix-rt por `syscall`; TEST 5000…5002; su CI se colgó en la TEST 4977 por el defecto de T-210; certificado 3163/3163/0 en la run 49225460269 con `bb4f7ea` |
| `fb4d057` | T-220 hecho: la línea base con KVM termina en la CI (px-banco sin permiso de ejecución tras T-189 la colgaba una hora; `--limite`, `::error` y el disco por etiqueta); certificado 3175/3175/0 en la run 49685382526, 2.2.0-alpha.4 |
| `c50204f` | T-233 hecho: TEST 2772 daba EACCES porque `pvi --test`, como root y en el mismo arranque, deja `/tmp/pvi_out.txt` en 0644 y `test_posix` ya es 1001; usa su propio fichero (la «Suite rápida — ring3» fallaba en cada push); certificado 3175/3175/0 en la run 49691443018, 2.2.0-alpha.5 |
| `6087bcf` | T-221 hecho: 4934 con la carga previa + 3 hijos (cerca de 2, una muestra no movía la media de 1 min una centésima); el bench de T-011 compara también la pasada de la caché; las sondas de 4965 y 4979 con vigía y etapa (el cuelgue no se reprodujo en 21 pasadas ni 80 rondas de estrés); certificado 3175/3175/0 en la run 49704154475, 2.2.0-alpha.6 |
| `292427a` | T-223 y T-188 hechos (un solo cambio, decisión del usuario): `bind` de AF_UNIX resuelve la ruta contra el cwd, da `EADDRINUSE` con la ruta ocupada (antes que los permisos), `EACCES` sin escritura ni búsqueda, `EROFS`, aplica la umask al nodo y falla si el nodo no se crea; TCP y UDP dan `EADDRINUSE` con el puerto ocupado salvo SO_REUSEADDR en los dos sin escucha, SO_REUSEADDR se guarda; `vmsplice` sin segmentos da 0; TEST 5014-5016, 1908 y 2186 a 0, y 1076, 1257 y 2076 dejan de leer el 1 falso; certificado 3178/3178/0 en la run 49712933815, 2.2.0-alpha.7 |
| `a1d6628` | T-180 hecho: `chdir` da `ENOENT` sin la ruta y `ENOTDIR` con un fichero en el camino, la ruta vacía da `ENOENT` en las 15 llamadas que buscan una ruta (antes `ENODEV`, `EINVAL` o 0), ramfs da `ENOTDIR` como ext2 y el directorio actual mide 256 bytes (antes 64, cortado en silencio); TEST 5017; certificado 3179/3179/0 en la run 49731216870 |
| `607a02a` | T-166 hecho: `/bin/init` corre como pid 1 y recoge a los huérfanos (`ppid` 1, SIGCHLD, `waitpid` en `rt_sigsuspend`); TEST 4999 y 5018 fallaban antes; hallazgo arreglado: el reinicio de una llamada leía su instrucción en el espacio del proceso entrante (TEST 4924); certificado 3185/3185/0 en la run 49972841889 y, con la 2.2.0-alpha.17, en la 49975020324 (`99f93af`) |

| `3a02bf5` (+`a15f75e`) | T-156 hecho: los plazos abstime sobre `CLOCK_REALTIME` siguen los saltos de la hora (marcas contra la base `EPOCH_NS`, desplazamiento por el barrido del planificador en `timer_settime`, `clock_nanosleep` y `timerfd`; TEST 5040); certificado 3335/3335/0 en la run 52423197424 |
| `6de31c4` | T-091 confirmado: `suite_closing.py` exige `gs_invalid: 0` al cierre de cada suite completa (contador `GS_INVALID` de `arch/percpu`, expuesto en `/proc/smp`); la run 52423197424 certifica 3335/3335/0 con `sysretq` en EPYC sin fallos |
Las fechas las da `git log`; los documentos se identifican por commit (RFC-0001, T-055).
