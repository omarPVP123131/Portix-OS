# Pendientes de Portix OS

> **Archivado el 2026-12-07 (T-052). No vigente.** Plan vigente: [`plan/PLAN_MAESTRO.md`](../plan/PLAN_MAESTRO.md). Destino de lo vivo: todo lo abierto está en [`plan/TICKETS.md`](../plan/TICKETS.md) (T-073, T-080…T-117, T-134, T-136…T-138); lo hecho, en el CHANGELOG. El contenido se conserva tal cual; los enlaces se corrigieron para la nueva ruta. Ver [`README.md`](README.md).

Lista de trabajo viva: todo lo que está decidido y falta por hacer, en el orden
acordado. Se marca `[x]` al terminar (con el commit) y se borra al publicar la
versión que lo incluye; lo que se publica pasa al `CHANGELOG.md`.

**Última actualización: 2026-12-01.** Versión en curso: **2.2.0**, «sin nada
falso, estable y medido» (ver [`ROADMAP.md`](../../ROADMAP.md)).

Reglas que se aplican a todo:

- Un commit por tema; los que cambian el total certificado llevan
  `[suite completa]` y fijan `ESPERADAS` en `scripts/agregar_trozos.py`.
- Lo que se retira queda apuntado en
  [`ESTADO_Y_DISTANCIA_OS_COMPLETO.md`](ESTADO_Y_DISTANCIA_OS_COMPLETO.md) §2 bis
  para cuando se pueda hacer de verdad.
- La release sólo se publica con la suite completa entera en verde en la CI.
- [2.2.0] El rendimiento ya no se busca quitando el cerrojo grande syscall por
  syscall: manda [`DISENO_NUCLEO.md`](DISENO_NUCLEO.md) (auditoría, principios y
  fases 0–3; primero que ningún programa pueda detener el núcleo).

---

## 1. Limpieza de lo falso

### Etapa 1a: programas de demostración (hecha)

- [x] 23 programas borrados, catálogo de `pkg` honesto; total 3860 → **3816**
  (`759b684`, certificado en la CI: run 46699716680).

### Etapa 1b: órdenes y módulos inventados del núcleo

- [x] **Órdenes inventadas de las dos consolas** (`terminal_exec.rs` y
  `commands/mod.rs`): fuera ~100 (`vulkan`, `wasm`, `pbox`, `ebpf`, `kvm`,
  `epic31`…`epic42`, `epic60`, `singularity`, `cosmos`, `chronos`…), más
  `ifconfig`/`ping`/`netstat` fijos del escritorio. `monitor` y `files`
  abren las ventanas reales. Total 3816 → **3658** (commit «limpieza 1b»).
- [x] **`test_ui`** (`verification.rs` y la lista de «OK»): sólo el
  escritorio real; fuera 71 comprobaciones del runner y 87 de órdenes.
- [x] **Órdenes dudosas de la consola del núcleo:** `nvme`, `pipes`,
  `signals`, `trace`, `profiler`, `dbginfo`, `maps` y `abicoverage` leen datos
  reales; `devreport`, `abi` y `certify` sin sus comprobaciones de adorno;
  `certskip` fuera.
- [ ] **`/proc` inventados:** `/proc/ebpf`, `/proc/portix_dfs`,
  `/proc/release`, `/proc/certification`… (los que no lean datos reales).
- [x] **Herramientas viejas de la suite:** retirados `interactive_runner.py`,
  `recertify.py` y `consagracion_probe.py` (no estaban en la CI).
- [x] **Módulos del núcleo que sólo alimentaban esas órdenes:** fuera 101
  ficheros (~14 600 líneas), sus inicializaciones en `main.rs`, XDP del
  camino de cada trama y 8 `/proc` (commit «limpieza 1b: módulos»). Se
  queda `drivers::gpu::drm_device` (DRM real, para DOOM).
- [x] **`system::consagracion` → `system::autocomprobacion`:** fuera «v6.0
  Chronos», «4000 fases», la ABI «multi-arquitectura», la comprobación que
  pasaba siempre, `certskip` y `/proc/release`; `certify` y `/proc/abi` sólo
  con datos medidos.
- [x] **`system::devsuite`:** las mediciones eran reales (trazador TSC,
  profiler por muestreo, cobertura del ABI Linux); fuera «v6.0 Chronos»,
  «Épica 59», «profiler de silicio» y cuatro comprobaciones de su informe que
  pasaban siempre. Arregladas las sondas que buscaban `[EPIC-59-PASS]`.
- [x] **`graphics::driver::vga`:** no lo usaba nadie (decía ser el respaldo
  si faltaba VESA); borrado.
- [x] **`/proc` inventados:** `/proc/version` (un «Linux 6.6.0» con rustc y
  fecha inventados) y `/proc/modules` (`demo_mod` fijo) dan datos reales;
  `Cached` de `/proc/meminfo` ya no es 4096 fijo. `loadavg` y `stat`, reales
  desde la TEST 4934 (punto 3).
- [x] **`ping` del terminal del escritorio:** inventaba las respuestas; ahora
  envía ICMP de verdad, como la consola del núcleo.
- [x] **`/dev/fb0` falso** (`syscall/mod.rs`, ~l. 1749, 3136, 5730, 5806):
  `write` sólo registra bytes. Fuera hasta que sea real (punto 4).
- [x] **`ab_update`**: la «v2.5.0-titan» y `simulate_slot_corruption_and_rollback` (borrado con los módulos).
- [x] **`/bin/sh` propio**: órdenes `formal_verify`, `vulkan_rt`,
  `video_engine`, `jit_transpiler`, `driver_sandbox`, `hyperion` que leen
  ficheros `/proc` inventados.
- [x] Nuevo total certificado, documentación (§2 bis, ROADMAP, CHANGELOG):
  3658/3658 en la CI (run 46722229955, `7b690b5`).

### Etapa 1c: identidades falsas

- [x] **Programas con identidad o salida inventada** (ver CHANGELOG, etapa
  1c): `strace`, `netstat`, `lscpu`, `uname`, `mount`, `fdisk`, `fsck`, `top`
  y `vmstat` leen datos reales (`/proc/syscalls`, `/proc/net/{tcp,dev}` nuevos,
  `/proc/cpuinfo`, `sys_uname`, `/proc/mounts`, la MBR, el superbloque);
  `git`, `ar`, `ln`, `mount`, `losetup`, `mkfs.*`, `telnetd`, `dbg`,
  `cargo-portix` y `python` con identidad de Portix. Fuera el autotest de
  maqueta de `portix-wl`, `portix-monitor`, `portix-calc`, `legacy_v6_demo.rs`
  y el «Test 6» de `httpd`.
- [x] Ficción multi-arquitectura: fuera `riscv64_runner.py`, `arm64_runner.py`,
  `build_aarch64.py` y `boot/efi/BOOTAA64.EFI`; `ARM64_PORT_GUIDE.md` queda
  como diseño, sin órdenes que ejecutar.
- [x] Rótulos «Épica 58/59» del núcleo, `portix-rt` y las sondas → «[Señales]»
  y «[Trazador]». (Quedan en comentarios de `test_posix`, etapa 2.)
- [x] Nuevo total certificado: **3661/3661** en la CI (run 46766828961,
  `9bfc7de`).
- [ ] **`losetup` y los dispositivos loop:** las `ioctl` `LOOP_SET_FD`/`CLR_FD`
  del núcleo devuelven 0 sin hacer nada y `losetup` sólo apunta la asociación
  en un fichero; `-f` responde siempre `/dev/loop0`. Hacerlos reales (bloques
  sobre un fichero) o retirarlos.
- [ ] **`mkfs.ext2` y `mkfs.fat`** sólo escriben el superbloque / sector de
  arranque (ahora lo dicen). Formateadores completos o retirarlos en favor de
  los de Debian (`e2fsprogs`, `dosfstools` con `pkg deb-add`).
- [ ] **`fdisk`** no lee GPT (lo avisa) y **`git`** propio es un subconjunto
  (lo dice): valorar retirarlos cuando los de Debian funcionen en Portix.
- [ ] **`/proc/meminfo` sospechoso:** con 428,8 MiB da 428,6 libres (0,3 MiB
  usados) nada más arrancar; no parece contar el montón del núcleo ni las
  cachés. Revisar con el banco de pruebas (§3).

- [ ] Documentos que presentan como hechas las «4.000 fases» o las épicas
  (`ROADMAP_WAYLAND_HYBRID_300.md`, `ESTADO_Y_DISTANCIA_OS_COMPLETO.md`,
  `AUDITORIA_EXTERNA.md`…): marcarlos como históricos o corregirlos, junto
  con la auditoría de la documentación.

### Etapa 2: lo falso de la suite

- [x] **Etapa 2a:** 104 `[TEST N] … verified` de `test_posix` que no
  comprobaban nada (sólo `File::open(...).is_ok()`, `let ok = true;` o
  resúmenes «Grand Master» con `getpid`) pasan a `PENDIENTE` /
  `RESUMEN-DE-EPOCA`; 36 resúmenes reales con mensaje honesto; el detector de
  `build.py` ignora comentarios y rechaza la «sólo existencia». Total
  3661 → **3557**, certificado en la CI (run 46774074932, `554052f`).
- [x] **Etapa 2c, núcleo:** 45 syscalls nativas que fingían éxito (seccomp,
  landlock, chroot, unshare, io_uring, bpf, perf, userfaultfd,
  open_by_handle_at, ioperm/iopl, pkey, kexec…) devuelven -ENOSYS; sus 412
  pruebas pasan a `SIN-SUSTRATO` y TEST 4914 fija el contrato. Total
  3557 → **3146**, certificado en la CI (run 46784772249, `9419354`).
- [x] **Etapa 2c, IPC System V:** era una maqueta (shmat sin memoria, semop sin
  bloqueo, msgrcv sin tipos); las 12 llamadas dan -ENOSYS, 99 pruebas a
  `SIN-SUSTRATO`, TEST 4915. Total 3146 → **3048**.
- [ ] IPC System V de verdad (la usan PostgreSQL, Xorg MIT-SHM y algunos
  `make -j`): segmentos con marcos compartidos y recuento que sobreviven a
  `fork` y se liberan con IPC_RMID + nattch 0; `semop` atómico y bloqueante
  con IPC_NOWAIT/SEM_UNDO; colas con `msgtyp`, límites y bloqueo; IPC_CREAT/
  IPC_EXCL y permisos. Traducirla también en la ABI Linux (29-31, 64-71, 220).
- [x] **`futex_waitv` real** (antes devolvía 0 sin comparar ni dormir y
  suponía entradas de 32 B): semántica de Linux 5.16+ sobre la tabla de futex
  (varias entradas por proceso con su índice). Probado -EAGAIN, -EINVAL y el
  bloqueo real hasta -ETIMEDOUT; el despertar con índice sólo se puede probar
  con hilos: queda traducir la 449 en la ABI Linux y probarlo con glibc.
- [x] **Robust futex al morir** (TEST 4922): la salida de un hilo recorre su
  lista, marca FUTEX_OWNER_DIED y despierta a un esperador del mismo proceso.
- [x] **Futex compartidos entre procesos:** clave física en páginas compartidas
  sin FUTEX_PRIVATE_FLAG (TEST 4924). Queda el `MAP_SHARED` de fichero regular,
  que aún no comparte marco (siguiente ítem).
- [x] Posición de fichero compartida por la descripción abierta (`dup`, `fork`,
  `exec`, SCM_RIGHTS, `pidfd_getfd`; TEST 4926). Queda: `ProcFile` y los
  dispositivos siguen con posición por fd, y `pidfd_getfd` no comprueba
  permisos de ptrace (Linux: -EPERM sobre procesos ajenos).
- [x] Pruebas débiles reforzadas: 366/367, 693, 698, 1006, 1094, 1348, 2704, 2758.
  Quedan por mirar 536 (cubierta ya por 4926), 2926/3959 (duplicadas, pero reales)
  y los resúmenes de época 1000/1050/1100/1150 (ya rotulados SIN-SUSTRATO).
- [x] `MAP_SHARED` sobre fichero tras `fork`, en `exit`/`execve`, con offset y
  con `munmap` parcial (TEST 4925).
- [ ] Caché de páginas de verdad: dos `mmap` independientes del mismo fichero
  (o `mmap` frente a `read`/`write`) no se ven hasta `msync`/`munmap`. Haría
  falta compartir marcos por (fichero, página) como memfd, con escritura de
  vuelta al soltar el último.
- [x] **`gethostbyname` real** (literal, `/etc/hosts`, DNS con validación) y
  DNS de la suite en el anfitrión (`scripts/dns_suite.py`, 10.0.2.2:10053).
- [x] Implementar de verdad las que tienen sustrato cercano: `chroot` ya es
  real (raíz por proceso, TEST 4930; los enlaces que cruzan de un montaje a
  otro siguen sin resolverse, como antes de la jaula). `ioperm` (mapa de E/S
  en la TSS) sigue en -ENOSYS, ver abajo. Cada una sale de la lista de
  TEST 4914 con su propia prueba. `syslog` ya es real (TEST 4927); su
  nivel de consola se guarda pero no filtra la serie. `pkey_*` siguen la
  semántica de Linux en una CPU sin PKU (TEST 4929); las claves de verdad
  (CR4.PKE, PKRU en el contexto y bits 59-62 de las PTE) quedan para cuando
  haga falta.
  Los resúmenes de época 1000/1050/1100/1150 ya no llaman a
  `chroot("/etc")` (habría enjaulado la suite si corriera como root).
- [x] Módulos: `finit_module` real (antes siempre -ENOEXEC) y CAP_SYS_MODULE en
  `init_module`/`finit_module`/`delete_module` (antes cualquier proceso cargaba
  código en el Ring 0), errno de Linux en vez de -1 (TEST 4928). Sólo ABI nativa:
  los `.ko` de Linux no son cargables (otro formato y otros símbolos).
- [x] `ioperm`/`iopl` se quedan en -ENOSYS: es lo que da Linux compilado sin
  `CONFIG_X86_IOPL_IOPERM`. Hacerlas reales pide el mapa de E/S en la TSS por CPU
  y cambiarlo en cada conmutación; nada de lo que se quiere portar lo usa.
- [ ] Quedan stubs nativos que devuelven 0 sin efecto y que el ABI Linux sí
  usa o son inocuos (lista en `/var/tmp/e2/stubs.py`, rehacer si se pierde).
  Revisar una a una: algunas son correctas como «no-op» (Linux también ignora
  `fadvise` sin caché).
- [x] Temporizadores POSIX reales y por proceso (`timer_*`, TEST 4916).
- [x] `fadvise64`/`readahead` con la semántica de Linux y precarga real de la
  caché de bloques (TEST 4923).
- [x] `personality`, `ioprio_*`, `sync_file_range` y `mlock*` reales (TEST 4918;
  catorce pruebas viejas que afirmaban lo contrario que Linux, corregidas).
- [x] `nanosleep`/`clock_nanosleep` interrumpidos: -EINTR con lo que faltaba en
  `rem` y reinicio transparente tras SIGSTOP/SIGCONT o despertares espurios (TEST 4919).
- [x] `setitimer`/`getitimer` reales: intervalo de ITIMER_REAL, ITIMER_VIRTUAL y
  ITIMER_PROF por tiempo de CPU (TEST 4920).
- [x] `restart_syscall` reanuda el bloque de reinicio y, sin él, -EINTR (antes 0);
  ABI Linux 219.
- [x] Políticas NUMA reales por proceso (`set/get_mempolicy`, `home_node`,
  `migrate_pages`, `move_pages`; TEST 4921). Pendiente: traducirlas en la ABI
  Linux (237-239, 256, 279, 450) junto con `mbind`, que no existe.
- [x] **Cerrojos de ficheros reales (TEST 4917).** Quedan fuera los cerrojos OFD
  (`F_OFD_SETLK`, 36-38), que hoy dan -EINVAL. Antes: `FILE_LOCKS` (32 entradas,
  `syscall/mod.rs`) usa como clave el NÚMERO de fd, no el fichero: dos procesos
  con el fd 3 sobre ficheros distintos chocan y dos fds del mismo fichero no se
  ven. `fcntl` F_SETLK/F_GETLK ignora `l_start`/`l_len`, F_SETLKW no espera, y
  nada se libera al cerrar el fd ni al salir. `flock` valida y devuelve 0 sin
  bloquear. Hacer: clave = (dispositivo, inodo); cerrojos POSIX por rango y por
  proceso (se sueltan al cerrar cualquier fd del fichero y al salir); `flock`
  por descripción abierta; F_SETLKW con espera y -EDEADLK; pruebas con dos
  procesos reales.
- [ ] **Etapa 2c, nombres:** revisar a mano las ~2 450 pruebas de `test_posix` que sí
  llaman al sistema: hay nombres que prometen más de lo que comprueban (p. ej.
  TEST 2672 «math crate persistence» sólo escribe un fichero; TEST 2924 «100+
  cycles» hace 10). Renombrar o convertir.
- [ ] Las 1 385 `PENDIENTE` de `test_posix`: convertirlas en pruebas que puedan
  fallar o borrarlas (lista en `docs/PRUEBAS_PENDIENTES_TEST_POSIX.md`).
- [ ] Comprobaciones del runner fuera de `test_posix` que buscan sólo un
  rótulo (`[...-PASS]` de programas propios): revisarlas con `banners.json`.
- [x] **Etapa 2b, `portix-wm`:** fuera Navegador, Vulkan y Centro de Control
  inventados, la auto-interacción y la bandeja falsa; monitor, Archivos y
  visor con datos reales (validado con capturas).
- [ ] `portix-wm`: el Visor es de solo lectura; un editor real (guardar con
  `write`) queda pendiente. La ventana «Cliente externo» sólo cuenta clics:
  conectarla al protocolo de `winclient` o retirarla.
- [ ] `scripts/interactive_runner.py`: suite antigua con cadenas obsoletas
  (la usan `recertify.py` y `test_rutas_build_b203.py`); decidir si se retira.

- [ ] Repetir `scripts/sonda_ecosistema_gui_linux.py` (Qt6, GTK4, SDL2, EGL)
  sobre el `portix-wm` limpio y cambiar las capturas de
  `docs/evidencias/ecosistema-gui-linux/` (son de la v2.0.0). Necesita KVM:
  compila Qt6 dentro del invitado. Opción: job manual en la CI que suba las
  capturas como artefacto.
- [ ] `kernel/src/console/rescue_console.rs`: consola «VT1/VT2» con
  `Ctrl+Alt+F1` que no está conectada a nada (`#![allow(dead_code)]`). Sirve
  de base para la consola del punto 1 bis o se borra.
- [x] Capturas del escritorio de la v1.0.0 (Navegador, DOOM 3D, P2P, «MIC
  DUPLEX») retiradas del readme; capturas nuevas en `docs/evidencias/escritorio/`.

---

## 1 bis. Escritorio único (decidido el 2026-12-02: modelo Linux, en la 2.3.0)

Hoy hay dos escritorios con aplicaciones repetidas (Terminal, Archivos,
Calculadora y Monitor en los dos), y eso confunde:

| | Escritorio del núcleo | `portix-wm` |
|---|---|---|
| Dónde corre | Ring 0, dentro del núcleo (`kernel/src/ui`, ~3 500 líneas) | Ring 3, programa normal |
| Sólo él tiene | bash/nano a pantalla completa (xterm), Editor que guarda, Consola de recuperación, `install`, funciona sin raíz ext2 | Wayland: Qt6, GTK4, SDL2 y EGL; 4 escritorios; Store |
| Si falla | cae el sistema entero | cae sólo el programa; se vuelve al núcleo |

Decisión (modelo Linux: consola del núcleo + sesiones gráficas fuera de él;
las otras dos rutas, todo en el núcleo «como Windows» o núcleo sin consola
«como Redox», se descartaron porque la primera impide portar GNOME/KDE/Xfce,
que son su propio compositor, y la segunda deja sin consola si falla el
primer programa):

- [x] Un solo escritorio, `portix-wm`, lanzado por `init` al arrancar (T-112 L2, 2026-12-19).
- [x] El núcleo deja de tener ventanas e iconos y conserva sólo una consola de
  texto a pantalla completa: mensajes de arranque, recuperación e `install`.
  Se cambia con `Ctrl+Alt+F1`/`F2` como las VT de Linux, y es lo que aparece
  solo si `portix-wm` muere o la raíz no monta (T-112 L1 y L2, 2026-12-19;
  F1 es el escritorio y F2 la consola, decisión del usuario).
- [x] (T-111, 2026-12-19) Antes de quitar nada, que `portix-wm` iguale lo que sólo tiene el núcleo:
  terminal interactiva de verdad con pty (bash y nano dentro de una ventana),
  editor que guarda y acceso a recuperación/`install` desde el menú. El pty y
  la entrada de teclado en crudo también los necesita DOOM.
- [x] (T-112 L1, 2026-12-19: `test_consola`) Mover las comprobaciones de la suite que miran la interfaz del núcleo
  (`verification.rs`, épicas `test_ui`). La suite habla por la serie, así que
  el resto no cambia.

No se cambia en caliente entre dos escritorios propios: duplica el
mantenimiento y la confusión. Sí entre escritorio y consola y, más adelante,
entre sesiones (Portix, Xfce, KDE, GNOME) elegidas al entrar, como en Linux.

Escritorios de Linux (2.6.0, ver `ROADMAP.md`):

- [ ] DRM/KMS completo, evdev (`/dev/input/event*`), ioctls de VT y `/sys`
  para udev. evdev y el teclado en crudo se adelantan a la 2.2.0 por DOOM.
- [ ] seatd/libseat, udev mínimo, D-Bus de sistema, gestor de inicio de sesión.
- [ ] Xfce sobre labwc → KDE Plasma 6.8 (elogind) → GNOME (necesita systemd
  como PID 1 desde GNOME 49).

---

## 2. Estabilidad del núcleo

- [x] Watchpoints perdidos al reanudar en un AP sin cambio de contexto
  (`4ff62e5`). Pendiente: confirmar en la CI con KVM que el fallo intermitente
  del trozo ring3 (`dbg --buftest`) no vuelve.
- [x] Trazas de la serie partidas por otra escritura. Las de varias llamadas
  (`write_str` + `write_hex` + …) que busca la suite, y las `SCHED[…]`, se
  escriben dentro de `serial::bloque()`: turno de la serie y, en esa CPU, sin
  interrupciones hasta el salto de línea (el cerrojo es reentrante, así que el
  `SCHED[` del temporizador también se colaba). El eco del teclado de la consola
  toma el turno. La guarda está en el cierre de cada trozo: ninguna línea
  `SCHED[` incompleta ni traza de esas etiquetas con otra dentro. Quedan sin
  turno, a propósito, el volcado de la GDT y `star=` de `idt.rs` (sólo el BSP,
  antes de instalar GS), el manejador de pánico y `[GS!]`.
- [ ] `posix_spawn: Bad address` intermitente al compilar con gcc (familia TLB
  rancio; `scripts/sonda_spawn_cierre.py`).
- [x] TLB shootdowns sin acuse entre CPUs. Los shootdowns ya llevaban acuse
  por CPU (familia de deadlocks de salida, 16-11-2026), y `flush_tlb` falla
  cerrado si no llega. El hueco que quedaba: las funciones de `paging` con un
  CR3 ajeno no invalidaban nada aunque ese espacio estuviera cargado en la otra
  CPU (romper COW desde `process_vm_writev`, `swap_page_out`). Ahora lo hace
  `flush_tlb_page_en`, con la guarda de TEST 4931 y el contador `tlb_ajenas`
  en `/proc/smp`.
- [ ] **T-026 intermitente:** en el run 46772074373 (`cfdeef3`, núcleo idéntico
  al certificado en 46766828961) el BSP tuvo un hueco de **216 ms con IF=0
  dentro de una syscall** (`dentro_if0=1`; umbral 200 ms, lo normal 49-65 ms)
  en la sección «T1 y T-001», antes de `test_posix` y del WM. Puede ser el
  anfitrión quitando la CPU al vCPU en mitad de un tramo `cli`, o un camino
  largo del núcleo sin respiro. El motivo del FAIL nombra ya la syscall y la
  peor ventana IF=0: con el siguiente fallo, acortar ese camino. No subir el
  umbral.
- [ ] ATA en TCG que a veces da TIMEOUT.
- [ ] **Entrada por la serie que no llega a `portix-wm`** (run 47016717290,
  `d7ac6d2`, 3104/3107, trozo lenguajes). En las anotaciones, entre
  «Servidor de ventanas listo» y el cierre por inactividad (8 s) no hay nada:
  no hay `[FORK]` ni `[WM-SH]`. El WM no recibió `uname -a`, y no es que
  fallara el exec. Justo después, T-028 leyó `/proc/smp` desfasado (`medidos
  -1`), lo que encaja con que esos bytes los consumiera la consola del núcleo
  y la orden corriera al salir el WM. Hipótesis: dos lectores de la serie (la
  consola durante `run` y el `poll_key` del WM) compiten con los tiempos de KVM.
  En local (TCG) el trozo pasa 125/125 con el mismo código. No viene de
  `chroot`: no interviene la resolución de rutas. Próximo paso: que el runner
  vuelque, al fallar, el tramo de registro desde `run portix-wm`, y revisar
  quién lee `tty_read_byte` mientras corre un programa. No se repitió en el run
  siguiente (47020454083, 3108/3108/0), pero sí en el 47030408068 (`2ee77e0`,
  3107/3109: las dos comprobaciones de `[WM-SH]`; esta vez el WM cerró bien y
  T-028 pasó).

  *Lo hecho:* el anillo de la terminal tenía dos productores en CPUs distintas
  sin cerrojo común (el temporizador del BSP y `tty_read_byte` desde la CPU del
  lector). Con `portix-bench teclas` (un hijo fijado a la CPU 1 leyendo con
  `poll_key`) fallaban 7 de 9 ráfagas de 2000 bytes en TCG: bytes perdidos y
  cientos releídos de vueltas anteriores. Con `TTY_CERROJO`, 15 de 15; la
  ráfaga queda como guarda en el trozo lenguajes. *Lo que falta saber:* el WM
  lo lanza `run` y no sale del BSP, así que esta carrera sólo explica el fallo
  si otro lector estaba en el AP. Para la próxima vez, el WM imprime al salir
  `[WM-ENTRADA]` (teclas recibidas, cuántas fueron a la terminal, cuántas sin
  destino, foco y línea a medias) y la suite pone en el motivo del fallo eso,
  si «listo» llegó a tiempo y cuántos `[FORK]` hubo; T-028 dice qué mostró la
  consola cuando lee `-1`. El run siguiente certificó 3110/3110/0
  (47032964854), con la terminal del WM en verde.
- [x] **`sched_setaffinity` no movía un proceso en marcha (arreglado, TEST
  4936).** Con una máscara que excluía su CPU devolvía 0, pero el proceso
  seguía donde estaba. Ahora la tarea propia cede la CPU al final de la
  syscall (si no queda nadie, la CPU se va a ociosa; el BSP tiene ahora bucle
  ocioso propio) y otra tarea en una CPU excluida la deja en su próximo tick,
  con `sched_setaffinity` esperando hasta 50 ms. El proceso que lanza `run` no
  puede salir del BSP: una máscara sin la CPU 0 da -EINVAL. Certificado
  3115/3115/0 (run 47206791586).
- [x] **Un bucle de syscalls no se desaloja (confirmado y arreglado, TEST 4932).**
  Medido con `portix-bench desalojo <competidor> <medidor>` y
  `scripts/sonda_desalojo.py` (dos hijos fijados a la CPU 1). Eran tres fallos
  en `schedule_tick`:
  1. Los ticks que caían dentro de una syscall no contaban para la rodaja: un
     bucle de `clock_gettime` o de `read` de `/dev/zero` dejaba al otro
     proceso de la CPU sin turno hasta que terminaba (2 s en TEST 4932; las
     primeras medidas no lo veían porque cada hijo medía desde que empezaba
     a correr, no desde un instante común). Ahora cuentan como tiempo de sistema y, agotada la rodaja,
     el retorno de la syscall cede la CPU (`percpu.replanificar`).
  2. Al agotarse la rodaja, `ticks_used` se ponía a cero antes de elegir; si
     `pick_next_ready` no lograba el cerrojo de la tabla (4 a 8 de cada ~20
     fines de rodaja), el proceso se llevaba otra rodaja entera (huecos de 400
     a 770 ms con un competidor de cálculo puro).
  3. Las llamadas voluntarias (dormir, futex, waitpid, `sched_yield`) y los
     ticks que interrumpen el `hlt` de una espera sumaban CPU (40 sueños de
     1 ms = 80 ticks), y `sched_yield` sólo cedía una de cada ~10 llamadas.
  Con el arreglo, el otro proceso espera como mucho 110-140 ms frente a
  cualquier competidor y se reparten la CPU a medias. Certificado 3111/3111/0
  (run 47042521114), con la terminal del WM también en verde.
  Contadores nuevos en `/proc/smp`: `rodaja: fin sin_cerrojo sin_otro
  agotada_en_nucleo cedida_al_volver`.
- [x] **`getrusage` inventado (arreglado, TEST 4933).** Daba `utime = uptime`,
  `stime = uptime/2` y `maxrss = 4096` para cualquier proceso. Ahora:
  RUSAGE_SELF suma el grupo de hilos, incluidos los que ya terminaron (su CPU
  se perdía al salir); RUSAGE_THREAD da el hilo; RUSAGE_CHILDREN da
  `cutime`/`cstime`. `wait4` rellena la rusage del hijo. `ru_maxrss` es la
  marca de agua de las páginas residentes reales, y VmRSS y el RSS de
  `/proc/<pid>/stat` son reales (antes `vmsize/4`).
- [x] **`CLOCK_PROCESS_CPUTIME_ID`/`CLOCK_THREAD_CPUTIME_ID` falsos (arreglado,
  TEST 4933).** Devolvían `ticks_used`, la rodaja, que vuelve a 0 cada 100 ms.
  Ahora dan `utime + stime` del grupo o del hilo y no retroceden. Certificado
  3112/3112/0 (run 47051752209).
- [x] **`ru_nvcsw`/`ru_nivcsw` y `ru_minflt`/`ru_majflt` a 0 (arreglado, TEST
  4935).** Ahora se cuentan por tarea, pasan al líder cuando un hilo termina y
  al padre al recogerlo; también en los campos 10-13 de `/proc/<pid>/stat` y
  en `voluntary_ctxt_switches` de `/proc/<pid>/status`. Certificado
  3114/3114/0 (run 47155431353).
- [ ] `ru_maxrss` se muestrea en `munmap` sólo si se desmapea 1 MiB o más: con
  muchos desmapeos pequeños se puede perder parte del pico. Un fallo «mayor» es
  el que lee la página de un fichero o del swap, aunque el bloque estuviera en
  la caché del disco (Linux lo contaría como menor).
- [ ] Avisos de compilación (`unused variable: slot`, `pipe_id`).

## 3. Rendimiento y medición

- [x] **`/proc/loadavg` y `/proc/stat` reales (arreglado, TEST 4934).**
  `loadavg` daba siempre «0.02 0.01 0.00 … 10» y `stat` inventaba los
  contextos (`ticks*2`), el arranque (`btime 1700000000`) y el reparto
  user/system/idle. Ahora (`process::carga`): carga media exponencial cada 5 s
  como `kernel/sched/loadavg.c`, tiempos user/system/idle por CPU, cambios de
  contexto e interrupciones contados, `btime` del reloj de pared, el ocioso de
  `/proc/uptime` sumado por CPU y la carga de `sysinfo`. Certificado
  3113/3113/0 (run 47143205135).
- [ ] La carga media no cuenta tareas en espera ininterrumpible (Portix no
  tiene ese estado) y `/proc/stat` deja a 0 `nice`, `iowait`, `irq`,
  `softirq` y `steal`.
- [x] **Banco de pruebas con línea base** frente a Debian y Alpine en la misma
  VM (`scripts/linea_base.py`, tabla en [`LINEA_BASE.md`](../LINEA_BASE.md)):
  arranque, memoria en reposo, latencia de syscalls, `fork`+`exec`, tuberías,
  hilos, fallos de página y E/S de fichero, con el mismo binario estático en
  los tres sistemas. La CI lo ejecuta con KVM en cada suite completa (sólo
  informa). Faltan la compilación con gcc y el servidor HTTP: ninguna de las
  dos imágenes de Linux trae gcc sin red.
- [ ] Optimizar sólo lo que la línea base señale, con la cifra antes y después.
  Por orden de peso (TCG, Portix frente al mejor Linux):
  - [x] **Tubería: un tick entero para despertar al lector (×102; arreglado,
    TEST 4937).** `read` sobre una tubería vacía daba vueltas con
    `wait_hlt_preemptible()` y el `write` no lo despertaba: cada ida y vuelta
    costaba 10,0 ms. Ahora el lector se inscribe en la tubería y cede la CPU
    (o espera en `hlt` con IPI), y el `write` y el cierre del último escritor
    lo despiertan. Con TCG, 10,0 ms → 25,1 µs (Linux: 83,2 µs); con KVM,
    10,0 ms → 83,7 µs (Linux: 17,5 µs). Las copias van en bloque. Certificado
    3116/3116/0 (run 47232773662).
  - [x] **Por qué KVM va más lento que TCG (medido con `linea_base.py
    --accesos`).** Cada acceso a un dispositivo emulado es una salida de la VM
    y cuesta ~20 µs en la CI (KVM anidado). `fork` escribe ~280 bytes de trazas
    por la serie, un hilo ~400 y `fork`+`execve` ~470: eso son sus 6,5, 10 y
    9,6 ms. Crear y borrar un fichero son ~255 accesos al IDE (los bloques se
    vuelcan al acabar cada operación): sus 4,9 ms. Detalle en `LINEA_BASE.md`.
  - [x] **Trazas de procesos conmutables (TEST 4939).** El usuario decidió que se
    puedan apagar en tiempo de ejecución, encendidas por defecto:
    `/proc/sys/portix/process_traces` a 0 las deja sólo en `dmesg`. Con TCG,
    0 bytes de serie por `fork` (antes 247) y por hilo (antes 374), `fork` de
    1,1 ms a 727 µs y un hilo de 711 a 205 µs. Con KVM (run 47253454655):
    `fork` de 4,6 ms a 138 µs, `fork`+`execve` de 6,7 ms a 928 µs y un hilo de
    6,7 ms a 165 µs. Eran las trazas. COM1 a 115200. Certificado 3118/3118/0.
  - [x] **Consola por virtio-console (TEST 4940).** Con las trazas encendidas
    `fork` seguía en 4,6 ms con KVM. `drivers/virtio_console.rs` saca la
    consola por virtio (una notificación por línea) con vuelta al UART si no
    hay dispositivo; el runner, la línea base y `perfil_kvm.py` usan el UART y
    un `virtserialport` en el mismo chardev `mux` (`scripts/qemu_console.py`).
    No una `virtconsole`: QEMU descarta su salida si el anfitrión no lee a
    tiempo (se perdió una línea de la suite en el run 47265710143). Con el
    lector del anfitrión parado 6 s, 100 000 de 100 000 líneas por virtio y
    por el UART, que ahora espera por tiempo en vez de descartar cada byte.
    Búferes de recepción de un byte por un desbordamiento del mux de QEMU, y
    el UART se lee una vez por tick si está vacío. Con TCG, accesos a
    dispositivos por `fork` de 287 a 0,3 y por hilo de 402 a 0,1.
  - [x] Cifras de KVM con virtio-console (run 47270310073, con trazas):
    `fork` de 4,6 ms a 240 µs, `fork`+`execve` de 6,7 a 1,3 ms y un hilo de
    6,7 ms a 273 µs (sin trazas: 140 µs, 1,0 ms y 89 µs). Certificado
    3119/3119/0.
  - [x] Las líneas raras `[T-005] … SIGKILL pendiente` y `PROC: exit unknown
    PID` ya respetan `process_traces` (con 0, sólo a `dmesg`).
  - [x] **Fallos intermitentes de TEST 4936 y 4932: elegir con la tabla
    ocupada.** Si el cerrojo de la tabla estaba tomado por otra CPU,
    `schedule_tick` no elegía y la tarea seguía: una fijada fuera de su CPU
    volvía a usuario en la CPU prohibida (4936, run 47254694579: `getcpu` = 1
    tras pedir la 0) y `sched_yield` volvía sin ceder (4932: 243 cesiones en
    60 turnos, límite 240). Ahora se reintenta (10 ms fuera de la máscara,
    1 ms en una llamada voluntaria). En local, 59 y 60 cesiones (antes 134/123
    y 243/92). `/proc/smp` cuenta `reintentos` y `migraciones_a_ocioso`.
  - [x] **Volcado diferido de ext2 (TEST 4941).** Los bloques sucios esperan
    en memoria hasta 5 s (`/proc/sys/vm/dirty_expire_centisecs`) o hasta
    `fsync`/`sync`/`syncfs`, desmontar, apagar o una lectura cruda del disco.
    `Dirty:` en `/proc/meminfo` y `/proc/diskstats` para medirlo. Con TCG,
    crear y borrar de 653 a 104 µs y escribir 16 MiB con `fsync` de 91 a
    138 MB/s. Con KVM (run 47279841145), crear y borrar de 2,7 ms a 11,3 µs
    (Alpine 4,3 µs) y `fsync` de 16 MiB de 42,3 a 63,1 MB/s. Certificado
    3120/3120/0.
  - [x] **Salidas de la VM en la tubería (medido con `perfil_kvm.py`, que
    ahora cuenta por motivo, MSR y puerto).** No eran los registros de
    depuración (1 salida en toda la suite tras guardar el último DR7 por CPU):
    era `CPUID`, que `smp::current_cpu_id()`/`is_bsp()` ejecutaban en el
    planificador, el tick y la espera ociosa (252 141 de 291 670 salidas de
    `test_posix`; 10,6 por ida y vuelta). Ahora salen del bloque por CPU, y las
    IPI no releen el ICR ni el ID de la LAPIC. Run 47438716734 (AMD EPYC,
    3120/3120/0): de 17,7 salidas por vuelta a 2,8; tubería 70,6 µs (Alpine
    16,7, ×4,2; antes ×4,7); `fork`+`waitpid` sin trazas 59,6 µs (Alpine
    79,6); hilo sin trazas 18,7 µs (Alpine 27,4); `test_posix` de 291 670 a
    42 050 salidas. En Intel (run 47441870416, Xeon 6975P-C, 3120/3120/0):
    **tubería de 89,5 a 26,1 µs con trazas y 23,9 sin ellas (Alpine 23,3,
    ×1,1)**; `test_posix` 37 347 salidas.
  - [ ] Las 2,4 salidas de E/S que quedan por vuelta de la tubería son el aviso
    a la cola de virtio-console (puerto 0xc050, 2,03 por vuelta): una por cada
    línea de traza. Se podrían ahorrar sin perder salida respetando
    `VRING_USED_F_NO_NOTIFY` (QEMU lo pone mientras vacía la cola).
  - [x] En reposo, la consola leía el LSR de la serie (0x3fd) y el estado del
    8042 (0x64) una vez por tick: sondeo adaptativo, de 236 a 9 accesos a QEMU
    por segundo con KVM (run 47448422964, 3120/3120/0). Quedan los EOI del
    tick (PIC y LAPIC): un núcleo sin tick en reposo.
  - [x] Avisos de virtio-console con las trazas activas: virtio-serial de QEMU
    nunca pone `VRING_USED_F_NO_NOTIFY`, así que se agrupan en el invitado
    (ver la tubería en una sola CPU, más abajo).
  - [x] **`stat`/`open` y la relectura (run 47452380016, AMD EPYC):** caché
    ruta -> inodo para todas las resoluciones, `leer_inodo` sin copiar el
    bloque y caché de bloques de RAM/16 en marcos físicos para la raíz.
    `open`+`close` 1,2 µs (Alpine 1,6), `stat` 697 ns (Alpine 928), relectura
    de 16 MiB de 166 a 8452 MB/s (Alpine 22 374).
  - [ ] Escribir 16 MiB + `fsync`: 70 MB/s frente a 240 (×3,4). El IDE
    emulado se atiende sondeando; virtio-blk sería lo propio con KVM.
  - [ ] La tubería en AMD sigue en ×3,9 (67,7 µs frente a 17,2) cuando en
    Intel ya está en ×1,1. **Causa:** `px-banco` acaba con un proceso en cada
    CPU (tras 368 de 4608 vueltas en la línea base local) y cada espera es un
    `hlt` despertado por IPI; el perfil no lo veía porque `portix-bench` se
    quedaba en una CPU. **Hecho:** sondeo de hasta 100 µs antes de dormir
    (`/proc/sys/portix/pipe_poll_us`) y carga `tuberia_cruzada` en el perfil,
    sin y con sondeo. Con TCG la vuelta cruzada baja de 130 214 a 82 150
    ciclos. Con KVM en Intel (run 47465202260, 3120/3120/0): tubería de
    `px-banco` 4,3 µs (Alpine 21,4; antes 26,1) y vuelta cruzada de 48 646 a
    11 877 ciclos, sin IPI. Falta la cifra con KVM en AMD.
  - [ ] Tubería en una sola CPU: 76 197 ciclos por vuelta con KVM, 2,03 avisos
    a virtio-console por vuelta (las líneas `SCHED[` de las trazas de procesos).
    **Hecho:** los avisos se agrupan (`/proc/sys/portix/console_batch_us`,
    1 ms por defecto; lo pendiente lo envía el tick, y el apagado lo vacía).
    Con KVM en AMD (run 47468269066): 0,11 avisos por vuelta (1,69 sin
    agrupar), `pthread` 31,6 µs con trazas y 17,0 sin ellas (antes 83 y 18),
    `fork`+`wait` 58,6 y 48,1 (antes 129 y 62). Falta la cifra en Intel.
  - [ ] **`sysret` con KVM en AMD deja la CPU con el GS del usuario.** La
    sonda `0x5F0A` (`syscall` + `sysret`, sin tocar nada más) lo provocaba en
    la CI (EPYC 9V45, runs 47468269066 y 47472383305): `[GS!]` en el núcleo,
    unos 1000 CPUID por segundo (la ruta de GS inválido de `percpu::actual()`)
    y #GP del proceso en una RIP fuera de su binario. Con TCG no pasa. Se ha
    quitado la sonda; falta entender por qué ocurre antes de usar `sysret` en
    la salida de las syscalls. **Causa probable, corregida:** STAR[63:48]
    valía 0x10 (sin RPL 3). Intel fuerza SS.DPL = 3 en SYSRET, pero AMD toma
    SS.DPL del RPL de ese valor, y KVM en AMD deduce el CPL de SS.DPL al fijar
    los segmentos del vCPU: el proceso quedaba con CPL 0 en modo usuario. Ahora
    STAR lleva 0x13, como Linux (0x23), y la salida de las syscalls usa
    `sysretq` en las dos marcas con las comprobaciones de Linux (RCX = RIP,
    R11 = RFLAGS, CS/SS de usuario, RIP canónica, sin TF/RF). TCG: marco 388
    ciclos frente a 649 con `iretq`. Con KVM en Intel (run 47575036281,
    Xeon 6975P-C): 132 frente a 250, `getppid` 105,7 ns frente a 69,2 de
    Alpine (×1,5), `gs_invalido` 0. Falta confirmarlo con KVM en AMD.
  - [ ] Syscall vacía en Intel: `getppid` 244 ns frente a 69 de Alpine (en AMD
    Portix gana, 170 frente a 239: Linux paga allí sus mitigaciones). Hay que
    bajar la ruta base de Portix (~950 ciclos). `portix-bench syscall` y la
    carga `syscall` del perfil la desglosan con sondas privadas (hardware,
    marco e `iretq`, llamada a Rust, prólogo y epílogo, cuerpo). Con TCG pesa
    sobre todo el prólogo y epílogo (4676 de 6415 ciclos). Candidatos: la
    ventana IF=0 en cada syscall (dos `rdtsc`), los recorridos lineales de la
    tabla de procesos (`current_process` con cerrojo, `current_raw`,
    `with_process`), el cerrojo grande y `iretq` en vez de `sysret` (ver la
    entrada de `sysret` en AMD, arriba). **Hecho:**
    caché por CPU del proceso actual, señales sin cerrojo en el caso normal
    (TCG: `getppid` −24 %). En AMD Portix ya va a la par: 142,6 ns frente a
    136 de Alpine (run 47468269066). Falta la cifra en Intel. Desglose con KVM
    en AMD (run 47474263733): 219 ciclos de entrada, marco e `iretq`, 227 de
    prólogo y epílogo, 10 de cuerpo. **Hecho después:** contadores por CPU,
    menos barreras en el cerrojo grande y en `replanificar`, señales sin
    cerrojo; `percpu::actual()` inline (antes una llamada con 5 push/pop,
    una docena de veces por syscall); estado por CPU en líneas propias.
    KVM, mismo EPYC 7763 (run 47480901641): envoltura 227 → 148 ciclos,
    `getppid` ×0,90 de Alpine. Falta la cifra en Intel (la CI no ha vuelto
    a caer en uno). Queda: las dos lecturas del TSC de la ventana IF=0, el `lock cmpxchg`
    del cerrojo grande y `iretq`.
  - [x] `read` de 4 KiB de /dev/zero a ×3,5 de Linux: 32 validaciones del
    destino (CR3 y tabla de páginas) por cada 4 KiB. Ahora una por página
    (`paging::zero_user`). TCG: de 9,4 a 4,2 µs. KVM (run 47478024900,
    EPYC 9V74): ×0,59 de Alpine. Envoltura: 227 → 210 ciclos.
  - [ ] `stat`, `open`+`close` y crear y borrar a ×3,3, ×3,4 y ×2,5 de Alpine
    con KVM en Intel (run 47575036281). **Hecho:** mapa de bloques libres en
    el asignador, rutas normalizadas sin recomponer, `Inodo` sin copia cruda,
    `buscar` en sitio sobre la caché, `current_process` sin cerrojo. Reservas
    por operación (`portix-bench meta`): de 7, 8 y 63 a 0, 4 y 33; ciclos con TCG de
    15 279, 32 391 y 600 974 a 6721, 22 567 y 381 529. KVM en AMD
    (run 47581580012, EPYC 9V74): 767, 1993 y 12 830 ciclos; falta Intel. **Hecho después:** `open` sin
    reservas (ruta tal cual, un solo `metadatos`), `close` sin recorrer la
    tabla de cerrojos (`ANY_LOCKS`), ext2 en sitio (inodos, mapas de inodos,
    entradas de directorio, `leer_inodo`), `resolver_con` sin reservar y crear
    sin vaciar la caché de rutas: reservas 0, 0 y 3; crear y borrar con TCG
    de 381 529 a ~100 000 ciclos. KVM en Intel (run 47590367619, Xeon 8370C):
    ×1,1, ×1,1 y ×0,53 de Alpine. **Hecho después:** `recorrer_dir` y
    `fijar_padre` en sitio; borrar sólo quita las rutas de ese inodo.
  - [ ] **Cerrojo grande del núcleo (BKL): con dos CPU, todo en serie.**
    Toda syscall, fallo de página y salida de proceso toma un solo cerrojo
    (`arch/bkl.rs`, modelo Linux 2.0). `portix-bench escala` (carga `escala`
    del perfil) mide cuántas veces más rinden dos procesos (uno por CPU) que
    uno: con TCG, cómputo ×1,48 (techo de esta máquina), `getppid` ×0,81,
    `stat` ×0,83 y fallos de página ×0,77, peor que en serie por los
    relevos del cerrojo (383 050 esperas en la medida de `getppid`).
    **Hecho:** camino sin cerrojo (`is_bkl_free`, conmutable en
    /proc/sys/portix/bkl_free) para las syscalls que sólo leen el
    propio proceso o el reloj monotónico (getpid, getppid, gettid,
    get[e]uid/get[e]gid, getcpu, clock_gettime/getres monotónicos): si al
    volver hay trabajo (señal, rodaja, afinidad, volcado, exec) toma el
    cerrojo y hace el epílogo normal. TCG: `getppid` ×0,81 → ×1,35, de
    3344 a 2077 ciclos solo y 4 esperas. KVM (run 47605387319, Xeon 8573C):
    cómputo ×1,98, `getppid` ×1,97 sin cerrojo frente a ×1,22 con él,
    `stat` ×0,56 y fallos de página ×0,91.
    **Hecho:** fallos de página anónimos de un proceso sin hilos, desde
    Ring 3, sin el BKL (`materializar_anonima_rapida`, cerrojos de PTE y
    VMA con try-lock porque el #PF corre con IF=0). TCG: fallos ×0,77 →
    ×1,04, 250 esperas. KVM (run 47609657703, Xeon 6975P-C): 3801 ciclos
    por página frente a 5562 con cerrojo, pero sólo ×1,10 con dos procesos.
    No era un cerrojo: munmap no liberaba las tablas vacías y cada munmap
    grande recorría todas las usadas alguna vez para contar el RSS (munmap
    de ~5 000 a ~32 000 ciclos por página en segundos; fork + exit ×9 tras
    130 000 páginas). Arreglado; TCG: fallos ×1,43 = techo del cómputo.
    KVM (run 47618253647, EPYC 9V74): munmap y fork + exit planos; fallos
    ×1,27 (×1,05 con cerrojo), pero tocar la página sube de 1275 a 2026
    ciclos con dos procesos: queda en serie el propio fallo (reparto de
    marcos `ESTADO` sin caché por CPU y con `rdtsc` de perfil, `CERROJO_PTE`
    global, contadores atómicos compartidos). Hecho: caché de marcos por CPU,
    cerrojo de PTE por `cr3`, lectura de la tabla de VMA sin cerrojo y
    contadores por CPU. KVM (run 47623885799, mismo EPYC 9V74): fallos
    ×1,27 → ×1,47, tocar con dos 2026 → 1677 ciclos (uno 1292); con cerrojo
    grande ×1,05 → ×1,44; fallo de página ×0,50 de Alpine.
    **Hecho:** fork comparte brk y mmap anónimo con COW (cuentas de marco
    atómicas por marco, CR0.WP a 1): TCG, fork + exit con 64 MiB ×13,8 y con
    el hijo vivo ×33. **Hecho:** el fallo COW de un proceso sin hilos, sin el
    cerrojo grande: TCG, dos procesos escribiendo a la vez tras un fork de
    61 169 a 43 842 ciclos por página (×1,40). **Hecho:** `stat`, `lstat`,
    `newfstatat` y `statx` de un proceso sin hilos se intentan sin el cerrojo
    grande (lo que tendría que esperar aborta y se repite con él): TCG, `stat`
    con dos CPU ×0,91 → ×1,49; KVM ×0,62 → ×0,86 (run 47708090262), aún por
    debajo de ×1 porque el cerrojo del VFS cubre todo el `stat`.
    **Hecho:** cerrojo de lectores y escritor en el VFS (los `stat` de ext2
    ya no se excluyen entre sí): TCG, `stat` ×1,49 → ×1,73. **Hecho:**
    `open`/`read`/`close` de ficheros del VFS se intentan sin el cerrojo
    grande (la tabla de descriptores se marca mientras se cambia; quien la
    lee desde otro proceso espera la marca): TCG, `abrir_leer` ×0,90 → ×1,48.
    **Hecho:** el fallo anónimo de procesos con hilos sin el cerrojo grande
    (toda escritura de hoja de usuario toma el cerrojo de PTE del espacio):
    TCG, `fallos_hilos` ×0,08 → ×0,38, limitado por los shootdowns de munmap.
    KVM (run 47718075236, EPYC 7763): `stat` ×0,97 → ×1,67, `abrir_leer`
    ×0,93 → ×1,60, `fallos_hilos` ×0,04 → ×0,52. **Hecho:** sin shootdown
    cuando la entrada vieja no era presente (mmap perezoso, munmap de
    reservas sin tocar, fallo del camino lento) y el fallo sin cerrojo grande
    que encuentra ocupado el cerrojo de PTE repite la instrucción en vez de
    esperar el munmap entero del otro hilo: TCG, `fallos_hilos` ×0,38 → ×1,20
    (con cerrojo grande ×0,08 → ×0,94); KVM (run 47727709984, EPYC 7763)
    ×0,52 → ×0,88 (con cerrojo grande ×0,04 → ×0,87). Queda el munmap con
    otro hilo vivo: ~2,7 shootdowns por munmap de 256 páginas (uno por tanda
    de 128 más el de las tablas vacías). **Hecho:** un solo shootdown por
    munmap (marcos y tablas vacías en el mismo lote, sin el `flush_tlb` final
    ni la recarga de CR3 al crear una tabla): TCG, de 377 a 81 shootdowns en
    la medida doble y `fallos_hilos` ×1,20 → ×1,41; KVM (run 47740408572,
    EPYC 9V45) 78 shootdowns y ×1,09. Queda el cerrojo de PTE, uno por
    espacio: con dos hilos en mmap/munmap y fallos a la vez se reintenta
    mucho (7044 reintentos en 20 000 fallos).
    **Siguiente:** el COW de procesos con hilos (pide shootdown con IF=0 o
    soltar el fallo a IF=1), los intentos de procesos con hilos (el búfer de
    usuario puede desmapearse; hace falta el cerrojo de PTE o un contador de
    usuarios del espacio), `write`, procfs/devfs y el reparto de marcos
    (`ESTADO` se toma con IF=0 al rellenar la caché por CPU).
  - [ ] **CPUID desde Ring 3, cara con KVM en Intel.** En la run 47590367619
    (Xeon 8370C), cada CPUID cuesta 62 884 ciclos, y el arranque de glibc en
    px-banco ejecuta unas 72 por `execve` (`intel_check_word`): fork + execve
    tarda 2,0 ms frente a 535 µs de Alpine, que ejecuta el mismo binario. En el
    EPYC 9V74 (19 282 ciclos) van a la par. Hipótesis en prueba: el XCR0 del
    invitado (0x7) no era el del anfitrión y KVM ejecuta XSETBV en cada
    entrada y salida, que con KVM anidado sale otra vez. Ahora XCR0 lleva
    todos los componentes de usuario que anuncia la CPU; la sonda 0x5F0F
    (`[SYSCALL] cpuid en el nucleo`) compara en la misma máquina el XCR0
    nuevo con el antiguo. En AMD (run 47595577690, EPYC 9V45) baja un 22 %
    (18 012 → 13 992 ciclos) y fork + execve queda en ×0,89 frente a Alpine
    (en el EPYC 9V74, misma CPU que antes, de 504 a 416 µs: ×0,84);
    en Intel (run 47605387319, Xeon 8573C) baja un 30 % (14 420 → 10 079) y
    fork + execve queda en ×1,2 frente a Alpine. Queda ver si el 8370C (Ice
    Lake) sigue siendo un caso aparte cuando la CI vuelva a caer en uno.
    Para separar la salida a la VM de lo que pone cada núcleo, px-banco mide
    ahora `cpuid` desde Ring 3 en Portix, Alpine y Debian sobre la misma VM:
    si cuesta lo mismo en los tres, la diferencia de fork + execve en Intel no
    viene del CPUID. En AMD (run 47718075236, EPYC 7763) cuesta lo mismo:
    6,6 µs frente a 6,8 de Alpine y 6,7 de Debian, y fork + execve ×0,84.
    Falta la misma medida en un Xeon cuando la CI vuelva a caer en uno.
  - [x] **Ficheros abiertos por identidad, no por ruta (T-073).** El descriptor
    guarda la identidad (montaje + inodo) resuelta una vez al `open`; `read`,
    `write`, `lseek` y `fstat` no vuelven a resolver la ruta y `O_APPEND`/
    `O_NONBLOCK` viven en la descripción (compartidos por `dup`/`fork`, POSIX).
    La lectura y la escritura van directas por `read_ino`/`write_ino` (ext2 y
    ramfs), sin búfer intermedio; si la ruta deja de resolver (unlink/rename),
    el camino por ruta recalcula (TEST 5033).
  - [ ] Lo que la tubería todavía deja al tick: el escritor que encuentra la
    tubería llena, `poll`/`select`/`epoll` sobre tuberías, los extremos de
    `socketpair` y quien escribe por `splice`/`tee`/`vmsplice` (no despiertan
    al lector inscrito; él mira de nuevo en el siguiente tick, como antes).
  - [x] **Reloj a saltos de 10 ms que declaraba 1 ns (arreglado, TEST 4938).**
    `CLOCK_MONOTONIC`/`REALTIME` son el tick del PIT más el TSC transcurrido
    desde él (seqlock en `pit_tick`, nunca retrocede); `clock_getres` dice 1 ns,
    10 ms o -EINVAL; las esperas cuentan el plazo desde ahora. Paso real con
    TCG: 10 ms → 1,4 µs (Linux: 68 ns, por el vDSO); con KVM, 10 ms → 260 ns
    (Linux: 23 ns). Certificado 3117/3117/0 (run 47241759999).
  - [x] **vDSO (hecho, `kernel/src/time/vdso.rs`).** `AT_SYSINFO_EHDR` en el
    auxv; `__vdso_clock_gettime`/`gettimeofday`/`time` leen la página del reloj
    en Ring 3 y sólo hacen el syscall sin TSC calibrado o para otros relojes.
    Con TCG, 165 ciclos por llamada frente a 2779 por syscall. `/bin/vdso-check`
    (+2, 3123). Con KVM, paso real de 130 a 30 ns (Alpine 20; run 47568932157);
    después, sin divisiones (multiplicador 32.32 y segundos del tick ya
    separados): 53 ciclos por llamada en el anfitrión.
  - [ ] Los temporizadores siguen venciendo en el borde del tick (hasta 10 ms
    tarde): sin temporizador de alta resolución (LAPIC en modo *one-shot*).
  - [x] **Releer un fichero en caché (arreglado, ×1,0 con KVM).** Inodo en
    caché por descriptor, copias por lotes desde la caché de bloques y
    geometría por desplazamientos: de ×1,7 a ×1,0–1,2 frente a Alpine (runs
    47503062604, 47504799271, 47507606923). `open`+`close`, `stat` y
    crear/borrar ya están por debajo de Alpine con KVM (×0,6–0,8).
  - [x] **`fork`+`execve` (arreglado, ×0,95 con KVM).** Medido por fases
    (`/proc/perfil_exec`): `execve` bajó con los símbolos reutilizados por
    huella y los marcos de imagen sin limpiar (367 → 226 µs), pero el grueso era
    la vida del programa (759 µs de un px-banco que no hace nada): el AP corría
    sin caché porque el trampolín no limpiaba CR0.CD/NW tras INIT-SIPI. Con la
    caché activa, 598 µs frente a 627 µs de Alpine (run 47501080765, EPYC 7763,
    3121/3121/0); `/proc/smp` da el CR0 de cada CPU y T-025 lo comprueba.
  - [x] **Ciclo de px-banco por dentro (medido).** `execve` 113 µs con la
    caché de imágenes (`simbolos` 45 → 4 µs; `abrir` es ya la primera lectura
    repartida entre los 200 ciclos) y la vida 360 µs: el muestreo del RIP con
    KVM da el 95 % del tiempo de usuario en el sondeo de la CPU de glibc,
    ~43 `cpuid` por proceso a ~19 000 ciclos cada uno desde Ring 3 en el runner
    (virtualización anidada). Un invitado Linux paga lo mismo: ×1,0 frente a
    Alpine (502 frente a 499 µs, run 47507606923).
  - [x] **Escribir 16 MiB + `fsync` (medido y mejorado).** La línea base da
    ahora el disco por ciclo (anotación `linea base disco`). Lo que manda es
    el vaciado de la caché del disco en el anfitrión, que va de 8 a 60 ms
    según el runner y cuesta lo mismo a Portix que a Alpine; lo de Portix eran
    las órdenes al disco (~400 µs cada una con KVM anidado): de 25 a 15 por
    ciclo y una copia de 16 MiB menos. ×1,0 frente a Alpine (686 frente a
    699 MB/s, run 47544525824, EPYC 7763) y ×0,97 frente a Debian (run
    47541975367, Xeon 6975P-C).
  - [ ] Syscall vacía (×3,1), `open`/`stat` (×3,7) y `read` de /dev/zero
    (×2,2) en Intel (run 47540055477); en AMD, por debajo de Alpine. Hilos,
    ×1,1–1,4 en los dos.
  - [x] Los runners de vaciado lento (≈50–60 ms: Xeon Platinum 8573C, run
    47543153994; EPYC 9V74, runs 47547029363 y 47555215628) daban ×1,6–1,7
    en escribir + `fsync`. No era el disco: un `fsync` cada 70 ms, como
    Alpine, pero el reloj de Portix adelantaba ~50 ms en cada vaciado (ticks
    compensados y, además, reinyectados por el PIT de KVM). Con la corrección
    de `pit_tick`, en el mismo EPYC 9V74 (run 47559870879): 235,6 frente a
    239,8 MB/s de Alpine (×1,0), 25 ciclos en vez de 15, y el reloj avanzó
    20,798 s frente a 20,792 s del TSC con 131 ticks compensados y 131
    reinyectados descontados.
- [ ] `mount(2)` no mira el dispositivo: monta la raíz ext2 otra vez en el
  directorio pedido, así que no se puede montar un segundo disco (por eso la
  línea base le pasa `px-banco` a Portix por HTTP).
- [ ] `/proc/meminfo` y `free` cuentan sólo la reserva de marcos de usuario
  (MemTotal 439 128 kB, «used» 924 kB con el escritorio abierto): la memoria
  del núcleo (imagen, montículo, tablas) no aparece. Publicarla aparte para
  poder medir la memoria en reposo de verdad.
- [ ] Consumo mínimo: memoria en reposo y tamaño de la imagen (la 1b ya
  reduce el núcleo).

## 4. DOOM real

- [ ] `/dev/fb0` real: `mmap` del framebuffer e `ioctl`
  `FBIOGET_VSCREENINFO`/`FBIOGET_FSCREENINFO`.
- [ ] Teclado en crudo para programas de Linux (pulsar/soltar, sin eco).
- [ ] doomgeneric + Freedoom compilado con el gcc de Debian dentro de Portix.
- [ ] Prueba en la suite (fotogramas dibujados, entrada, temporización).
- [ ] Sonido, después (sin pila de audio comprobada).

## 5. CI

- [x] Caché de los paquetes de apt: un runner tardó 414 s en `apt` (lo normal
  ~15 s) y alargó el run a 10,7 min; el run 46722229955 tardó ~9 min en
  preparar `ring3`. Ahora los `.deb` y las listas van en la caché.
- [ ] Acciones en Node.js 20 obsoleto (`actions/cache`, `checkout`,
  `upload-artifact`, `download-artifact` v4): subir de versión.

## 6. Versiones siguientes (ver `ROADMAP.md`)

- 2.3.0: dos ABI, un solo sistema ([`MODELO_DOS_ABIS.md`](MODELO_DOS_ABIS.md)).
- 2.4.0: rendimiento y perfiles «como en Linux» (desarrollo, servidor mínimo).
- 2.5.0: armonía entre el software propio (`/portix/bin`) y el de Linux.
- 2.6.0: escritorios de Linux como sesiones (Xfce, KDE Plasma, GNOME).
- Lenguaje propio: se definirá después.

## 7. Pendiente del usuario

- [ ] Probar `portix.vdi` en VirtualBox.
- [ ] Borrar las deploy keys antiguas de GitHub (y `portix-deploy-20261202` al
  terminar la sesión).
- [ ] Publicar el borrador de la release v2.0.0.
