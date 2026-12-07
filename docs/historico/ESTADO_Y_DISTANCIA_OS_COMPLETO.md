# Portix OS — Estado y distancia a un OS completo (actualizado 2026-12-01)

> **Archivado el 2026-11-28 (T-052). No vigente.** Plan vigente: [`plan/PLAN_MAESTRO.md`](../plan/PLAN_MAESTRO.md). Destino de lo vivo: lo falso de §2 bis ya se retiró (PENDIENTES, etapa 1) y lo que quedaba está en T-097, T-104…T-107 y T-114…T-117. El contenido se conserva tal cual; los enlaces se corrigieron para la nueva ruta. Ver [`README.md`](README.md).

Versión **2.1.1** (rama `master`, tag `v2.1.1`). Certificación **3860/3860, 0
fallos** con KVM en la CI (dos CPU reales). El análisis original es del
2026-11-23; las filas que han cambiado desde entonces llevan la fecha.

**Regla de este documento:** sólo cuenta lo que se puede usar y comprobar. Lo
que el código o la suite «afirmaban» sin hacerlo de verdad está en la sección 2
bis («Lo que todavía es falso»), no en las cifras.

---

## 1. Qué tenemos HOY (hechos medidos, no promesas)

### Núcleo (certificado)
- Kernel propio en Rust (x86_64): procesos (fork/exec/señales), VM con COW, demand
  paging, ext2 (lectura por tramos y escritura por lotes desde 2.1.1), red
  (TCP/UDP/IPv6 con SLAAC, sockets) con e1000, PCnet y virtio-net (2.1.1), PTY,
  epoll/timerfd, SMP con dos núcleos reales bajo KVM, XSAVE/AVX y estado FPU por
  proceso (2.1.1), disco IDE por DMA (2.1.1).
- Suite de certificación: 3860/3860/0 en la v2.1.1; en `master` (camino de la
  2.2.0) **3048/3048/0** tras la etapa 2c (45 syscalls falsas e IPC System V →
  -ENOSYS; run 46793128827); **3049/3049/0** con los temporizadores POSIX reales (TEST 4916, run 46799263877); **3050/3050/0** con los cerrojos de ficheros reales (TEST 4917, run 46802332576); **3051/3051/0** con `personality`, `ioprio_*`, `sync_file_range` y `mlock*` reales (TEST 4918, run 46804763237); **3052/3052/0** con `nanosleep` ante señales (TEST 4919, run 46812124535); **3053/3053/0** con `setitimer` real (TEST 4920, run 46813211038); **3054/3054/0** con la política NUMA real (TEST 4921, run 46816213393); **3055/3055/0** con las listas robustas de futex (TEST 4922, run 46826050076); **3056/3056/0** con `fadvise64`/`readahead` como Linux (TEST 4923, run 46831813626); 3057 con los futex compartidos entre procesos (TEST 4924); 3058 con el `MAP_SHARED` de fichero como Linux (TEST 4925); 3059 con la posición compartida de los descriptores (TEST 4926; run 46985516480 dio 3058/3059, sólo T-026 por una ventana IF=0 rancia); **3119/3119/0** con la consola del núcleo por virtio-console (run 47270310073; TEST 4940: con el núcleo anterior no existe `/proc/virtio_console` y cada byte de la consola es una salida de la VM); **3118/3118/0** con las trazas de procesos conmutables (run 47253454655; TEST 4939); **3117/3117/0** con el reloj en nanosegundos (run 47241759999; TEST 4938: con el núcleo anterior el reloj avanzaba a saltos de 10 ms y `clock_getres` decía 1 ns hasta de relojes inexistentes); **3116/3116/0** con el despertar de las tuberías (run 47232773662; TEST 4937: con el núcleo anterior, 100 idas y vueltas de un byte tardaban 2000 ms en una CPU y 1000 ms entre dos); **3115/3115/0** con la migración de `sched_setaffinity` (run 47206791586; TEST 4936: con el núcleo anterior, el proceso seguía en su CPU con una máscara que la excluía, 7006 muestras fuera en 90 ms); **3114/3114/0** con los cambios de contexto y fallos de página de `getrusage` (run 47155431353; TEST 4935: con el núcleo anterior, `ru_nvcsw`, `ru_nivcsw`, `ru_minflt` y `ru_majflt` a 0); **3113/3113/0** con `/proc/stat`, `/proc/loadavg`, `/proc/uptime` y `sysinfo` reales (run 47143205135; TEST 4934: con el núcleo anterior, `/proc/stat` sin líneas por CPU, 30 ms de `user` en 300 ms de cálculo, `ctxt` = ticks×2 y la carga fija en 0.02); **3112/3112/0** con la contabilidad real de CPU y memoria (run 47051752209; TEST 4933: con el núcleo anterior, 450 ms de «CPU» en 300 ms de cálculo, 300 ms durmiendo, `wait4` sin rusage, la CPU de los hilos perdida y `ru_maxrss` fijo en 4096); **3111/3111/0** con el planificador que desaloja los bucles de syscalls (run 47042521114; TEST 4932: con el núcleo anterior, 2 s sin turno, 80 ticks de CPU en 40 sueños y `sched_yield` que no cedía); **3110/3110/0** con el anillo de la terminal a salvo entre CPUs (guarda: ráfaga de 2000 bytes leída desde la CPU 1; run 47032964854); 3109 con las trazas del núcleo de varias escrituras en una sola línea de la serie (guarda en el cierre de cada trozo; run 47030408068: 3107/3109, otra vez la terminal de `portix-wm`); **3108/3108/0** con `process_vm_readv`/`writev` reales (TEST 4931 y 17 pruebas que sólo pasaban contra el falso, reescritas; run 47020454083); 3107 con `chroot` real (TEST 4930 y 12 pruebas de chroot que pasan a contar; run 47016717290: 3104/3107, entrada serie que no llegó a `portix-wm`); 3094 con las claves de protección como Linux sin PKU (TEST 4929 y 25 pruebas de pkey que pasan a contar); 3068 con los módulos como Linux (TEST 4928); **3067/3067/0** con `syslog` real (TEST 4927 y siete pruebas de syslog que pasan a contar; run 46995232220, que certifica también los futex compartidos, el `MAP_SHARED` de fichero y la posición compartida); 3557/3557/0 tras la 2a (run 46774074932; 3661 tras la 1c). En la CI con KVM, en seis trozos paralelos (~12 min por run).
- **Defectos abiertos conocidos** (todos con repro): `posix_spawn: Bad address`
  intermitente, timeout ATA intermitente con TCG en local (`[MODO DEGRADADO]`;
  no se ha visto con KVM), `set_window_geometry`/`wl_shm_pool.resize` sin
  implementar, keymap US fija, MAP_FIXED memfd EINVAL.

### Compatibilidad Linux (la joya estratégica)
- **Corre .debs reales de Debian trixie**: glibc (ld-linux + libc.so.6) ejecuta
  binarios GNU sin emulación; `pkg deb-add` los instala verificando SHA-256 del índice.
- 56 paquetes Debian instalados (deb56.log): gcc-14, g++-14, cmake 3.31.6, meson,
  ninja, Qt6 base, GTK4, SDL2, EGL/GLES/Mesa, wayland, cairo, fontconfig…
- CPython, bash (login shell), busybox, coreutils.
- **2026-11-28:** bash 5.2 y nano 8.4 vienen **preinstalados** en la imagen y
  el escritorio abre una terminal xterm real (`docs/BASH_Y_TERMINAL.md`); desde
  ella `pkg deb-add tcc libc6-dev` deja un compilador C funcionando.

### Escritorio (2026-12-01: simple y real)

El escritorio del núcleo se rehízo en la 2.1.1 ([`ESCRITORIO.md`](../ESCRITORIO.md)):
barra superior con el botón Portix, la hora del RTC, el estado de red real y el
teclado; barra inferior con las ventanas; seis iconos (**Terminal** = GNU bash a
pantalla completa, **Archivos**, **Editor**, **Calculadora**, **Monitor** con
CPU, memoria, procesos y red reales, y **Ayuda**). Lo decorativo se retiró.

### Ecosistema gráfico Linux (Hito 2, v2.0.0)
- `portix-wm`: compositor Wayland (xdg-shell, wl_shm memfd+SCM_RIGHTS,
  wl_seat, portapapeles, viewporter, redimensionar y cerrar). Clientes
  verificados en la sonda: weston-simple-shm, weston-terminal,
  gtk4-widget-factory.
- Toolkits que compilan **dentro del invitado** y arrancan en portix-wm: GTK4 +
  Cairo, Qt6 Widgets (CMake+Ninja+AUTOMOC), SDL2 (Meson), EGL/GLES2 (Mesa
  llvmpipe). Sonda `sonda_ecosistema_gui_linux.py` 8/8, capturas en
  `docs/evidencias/ecosistema-gui-linux/` (de la v2.0.0, con el marco de
  `portix-wm` anterior a la limpieza; pendiente repetirlas).

### Infraestructura
- CI (`.github/workflows/build.yml`): en cada push construye las cuatro
  imágenes, las arranca en QEMU (img e ISO, BIOS y UEFI), prueba la red con las
  tres tarjetas y pasa la suite rápida; con un tag, a mano, cada noche o con
  `[suite completa]`, la completa en seis trozos paralelos con KVM. Repetir el tag de una
  versión actualiza sus imágenes ([`VERSIONADO.md`](../VERSIONADO.md)).
- Atestación de procedencia (Sigstore) en cada fichero publicado.

---

## 2. Qué tan lejos estamos — análisis por perfil

### Criterio global
Portix arranca, tiene red, sistema de ficheros, multitarea, GNU bash, paquetes
de Debian y un compositor Wayland que corre toolkits reales. **No es todavía un
sistema para uso diario.** Estimación honesta (2026-12-01):

| Perfil | Distancia | Lo que más falta |
|---|---|---|
| Desarrollador de sistemas (CLI) | **~50-60 %** | git, vim y gdb probados; hardware real; rendimiento medido |
| Usuario común (archivos, web, ofimática) | **~15 %** | navegador, ofimática, audio, instalador gráfico |
| Escritorio tipo GNOME/KDE | **~5-10 %** | DRM/KMS y GPU reales, logind, D-Bus, PipeWire, libinput, XWayland |
| Juegos de Windows (Wine/Proton) | **~5 %** | Wine, Vulkan, audio, entrada de mandos |

### a) Usuario cotidiano — ~15 %
| Necesidad | Estado |
|---|---|
| Shell/terminal usable | OK GNU bash + nano preinstalados; icono Terminal o Ctrl+Alt+T |
| Gestor de archivos | Básico (2026-12-01): ventana **Archivos** (navegar, abrir texto en el Editor, ejecutar programas); sin copiar/mover/borrar con el ratón |
| Navegador web | X no existe (la demo `portix-browser` se retiró en la 2.2.0) |
| Ofimática | X |
| Visor de imágenes, reproductor | X |
| Audio, impresión, WiFi, USB | X sin pila de audio comprobada, sin CUPS; sin WiFi ni Bluetooth (las demos se retiraron en la 2.2.0) |
| Paquetes | Medio: `pkg deb-add` instala `.deb` de Debian verificando la firma; sin interfaz gráfica |
| Instalador | Medio: `install N` desde la ISO (texto, probado en QEMU con IDE) |

### b) Desarrollador — ~50-60 %
| Necesidad | Estado |
|---|---|
| Toolchain C/C++ dentro del sistema | OK gcc-14/g++-14, make, cmake, meson, ninja, pkg-config (`.deb`) |
| Compilar apps Qt6/GTK4/SDL2 dentro | OK (sonda del Hito 2) |
| Editor | OK nano; vim vía `.deb` sin probar |
| git | X sin probar (el `git` de `userland/bin` es propio y mínimo) |
| Depurador | Medio: `dbg` propio; gdb vía `.deb` sin probar |
| Python, Java, Rust | OK en la suite (CPython, OpenJDK, rustc de Alpine) |
| ssh | Medio: `ssh`/`sshd` propios, sin auditar |

### c) Escritorio gráfico avanzado — ~5-10 %
| Necesidad | Estado |
|---|---|
| Compositor Wayland | OK portix-wm (cliente a cliente, en software) |
| Shell de escritorio | Básico (2026-12-01): barras, menú, iconos y ventanas del núcleo; sin notificaciones ni bandeja |
| Aceleración GPU | X llvmpipe en software; sin DRM/KMS real, Vulkan ni dmabuf |
| Multi-monitor, HiDPI | X |
| XWayland | X |

---

## 2 bis. Lo que todavía es falso

Inventario honesto (2026-12-01). Cada fila es algo que se presenta como si
funcionara y no lo hace; es la lista de partida de la etapa «quitar lo falso».

| Qué | Qué hace en realidad |
|---|---|
| `/dev/fb0` | `write` sólo registra los bytes en el log; no dibuja nada. Sin `mmap` ni `FBIOGET_*`. |
| Consola del núcleo y terminal del escritorio | Unas cien órdenes (`vulkan`, `wasm`, `pbox`, `ebpf`, `fx`, `epic38`…`epic60`, `singularity`…) que imprimen subsistemas inventados desde módulos del núcleo que no hacen nada. Etapa 1b. |
| `portix-wm` | Pinta una terminal y un listado de `/bin` inventados (`pbox`, `portix-lsp`, TPM). Etapa 2. |
| `test_ui` y las cadenas `[EPIC-xx]` | Líneas que la suite busca literalmente y que el núcleo imprime sin comprobar nada (épicas del roadmap de 4000 fases). |
| Cientos de `[TEST N] … verified` de `test_posix` | Parte son `println!` incondicionales; algunos ya se marcaron `PENDIENTE` (CICLO 47). Hay que auditar el resto. |
| `ab_update` | Declara una «v2.5.0-titan» que no existe. |

**Retirado en la etapa 1 (2.2.0):** 23 programas de demostración que no
hacían lo que decían: `doom` (*raycasting* propio con «35 FPS» fijos),
`portix-wifi`, `portix-bluetooth`, `wasm`, `portix-browser`, `portix-synth`,
`portix-trace`, `portix-pkg-p2p`, `portix-vanguard`, `portix-tpm`,
`portix-snapper`, `pbox`, `ssh`, `sshd`, `portix-paint`, `portix-vulkan`,
`portix-probe`, `java` (banner de OpenJDK falso; el Java de verdad es el de
Debian), `portix-dns` (respondía siempre 10.0.2.15 sin consultar),
`portix-install`, `portix-lsp`, `portix-chat` y `portix-migrate`. Con ellos se
fueron las 48 pruebas de `test_posix` que los usaban (10 contaban), el paquete
`doom.pkg` y las entradas del catálogo de `pkg` sin paquete detrás (`binutils`,
`python3`, `libportix-dev`); las versiones del catálogo ya no imitan a GNU.
Se quedan `aplay` (escribe PCM real en `/dev/dsp`), `portix-wl` (compositor
Wayland real de la sonda gráfica) y `wp-demo`.

Quitar esto **cambia el total certificado** (3860 → 3816 → 3658 → 3661 → 3557 → 3146, certificados en la CI → 3048 tras IPC System V → 3049 con TEST 4916 → 3050 con TEST 4917 → 3051 con TEST 4918 → 3052 con TEST 4919 → 3053 con TEST 4920 → 3054 con TEST 4921 → 3055 con TEST 4922 → 3056 con TEST 4923 → 3057 con TEST 4924 → 3058 con TEST 4925 → 3059 con TEST 4926 → 3067 con TEST 4927 y siete de syslog que pasan a contar → 3068 con TEST 4928 → 3094 con TEST 4929 y 25 de pkey que pasan a contar → 3107 con TEST 4930 y 12 de chroot → 3108 con TEST 4931): cada comprobación falsa
que se retira baja el número, y el número nuevo pasa a ser el que exige la
release.

### ¿DOOM de verdad? (2026-12-01)

Hoy **no** corre DOOM (la demo de *raycasting* se retiró en la 2.2.0). Lo que
faltaría para el DOOM original (doomgeneric o Chocolate Doom con el WAD libre
de Freedoom):

1. **`/dev/fb0` real** (la pieza más grande): `mmap` del framebuffer e `ioctl`
   `FBIOGET_VSCREENINFO`/`FBIOGET_FSCREENINFO`, o un backend de doomgeneric que
   dibuje con la ABI nativa.
2. **Teclado en crudo** para un programa de Linux (la tty ya funciona para bash
   y nano; falta comprobar el modo sin eco con pulsar/soltar).
3. **Reloj y esperas** (`clock_gettime`, `nanosleep`): ya existen.
4. **Compilarlo**: el gcc de Debian ya compila dentro de Portix.
5. **Sonido**: opcional; sin pila de audio comprobada, primero sin sonido.

Estimación: **unos días de trabajo** para DOOM jugable sin sonido, casi todo en
el punto 1, que además sirve a cualquier programa de Linux que dibuje en
`/dev/fb0`. Chocolate Doom por Wayland (SDL2) podría ir antes si la ruta SDL2 de
la sonda aguanta un juego a 35 fps, pero no se ha probado.

---

## 3. Camino recomendado (2026-12-01)

1. **Quitar lo falso** (sección 2 bis) y fijar el nuevo total certificado.
2. **Estabilizar y medir el núcleo:** línea base de rendimiento y consumo frente
   a Debian y Alpine, y después optimizar con números (ver `ROADMAP.md`).
3. **Cerrar el perfil desarrollador:** git, vim y gdb de Debian probados;
   hardware real.
4. **Framebuffer real y DOOM** como primera función nueva: prueba gráfica,
   de entrada y de temporización con un programa conocido.
5. Después: navegador ligero (Netsurf/Dillo), audio y, en la 3.x, DRM/KMS y
   Vulkan.

---

## 4. Inventario de respaldos (carpeta Drive `0AIusRJxYqU2GUk9PVA`)

- `DEFECTO_EXIT_DEADLOCK_COW.md` (v3) — defecto bloqueante con evidencia.
- `serial_v7_qt6_hang_ninja.log` — serial completo del deadlock (fase Qt6 [1/5..5/5]).
- `sonda_v8_python_log.txt` — log de la v8 (MEDICION 0/1/2 = True).
- Este documento + `portix-hito2-b3fdbef.bundle` (todo el historial git).
- Anteriores: informe Hito 1/2 (`1kt0rYQrIJBlHCm98IABGbjJ04CI1GQSO`),
  bundle `portix-hito2-04f11fd.bundle`.

## 5. Siguiente paso inmediato

Probar `portix.vdi` de la release v2.1.1 en VirtualBox y empezar la etapa
«quitar lo falso» con el alcance que apruebe el usuario.
