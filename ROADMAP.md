# Portix OS — Roadmap

> **Plan vigente (RFC-0001):** [`docs/plan/PLAN_MAESTRO.md`](docs/plan/PLAN_MAESTRO.md). Lo abierto de este documento ya está en [`docs/plan/TICKETS.md`](docs/plan/TICKETS.md); este roadmap se reescribirá desde el plan (T-052, RFC-0003).

## Estado actual

**Versión del árbol: 2.1.1 (2026-12-01) · madurez: experimental · plataforma principal: x86_64.**

v2.0.0 cerró el Hito 2 (ecosistema gráfico Linux: sonda 8/8 y recertificación 3860/3860). La línea 2.0.x añadió GNU bash y nano preinstalados con terminal real en el escritorio. v2.1.0 corrige fallos reales del userland y de la ABI (`cat` binario, stdin en `head`/`tail`/`wc`, `cp` y `od`, `df` y `mountinfo`, `chmod` de GNU, fechas de ficheros, xattr), unifica las imágenes en cuatro (`portix.img` BIOS+UEFI, `portix.iso` híbrida con raíz en RAM, `portix.vdi` y `portix.vmdk`), añade persistencia opcional e instalación desde la ISO, `dmesg`/`depuracion` y kernel con símbolos, y una CI que arranca las imágenes en QEMU y publica atestaciones de procedencia (Sigstore). v2.1.1 añade red en VirtualBox (PCnet) y KVM (virtio-net), un escritorio simple en el que todo lo que se ve es real, deja de escribir en discos ajenos, acelera el disco y el ext2 con KVM y certifica en la CI con KVM (3860/3860 en cuatro trozos paralelos).

Portix contiene un núcleo Rust `no_std`, arranque BIOS/UEFI, memoria y procesos Ring 3, sistemas de archivos, red, SMP y compatibilidad parcial con binarios Linux. La validación publicada se centra en QEMU. La lista de capacidades y sus límites se mantiene en [`readme.md`](readme.md) y [`docs/TICKETS.md`](docs/TICKETS.md).

Este roadmap no convierte objetivos en funciones disponibles. Una tarea solo se considera terminada cuando tiene una prueba específica que puede fallar y la documentación indica sobre qué imagen se ejecutó.

## Dirección (aprobada el 2026-11-29)

1. **Rápido y ligero ante todo.** Portix debe estar entre los sistemas más rápidos y de menor consumo, pensado primero para desarrollo y después para servidores mínimos. Toda afirmación de rendimiento se respalda con mediciones reproducibles frente a Debian y Alpine en la misma máquina.
2. **Dos ABI, un solo sistema.** El software nativo y el de Linux conviven en los mismos ficheros, procesos y escritorio; cada proceso habla una sola ABI; el usuario no ve la diferencia. Por ahora el software diario es el de Linux, el más estable.
3. **Perfiles como en Linux:** qué se compila en el núcleo (`servidor` / `desarrollo`), qué arranca (`consola` / `grafico`) y qué software trae la imagen (metapaquetes).

El diseño completo, con reglas, riesgos y pruebas, está en [`docs/MODELO_DOS_ABIS.md`](docs/MODELO_DOS_ABIS.md).

## Etapas

### v2.1.1 — Seguridad y pendientes (publicada el 2026-12-01)

- ✅ Portix no escribe en discos ajenos: el autotest de NVMe, AHCI y USB sólo escribe (y restaura) en los discos de prueba firmados, y el registro A/B sólo en discos con la distribución de Portix, fuera de la ext2.
- ✅ `setfsuid`/`setfsgid` con la semántica de Linux (la versión nativa cambiaba el uid real: cualquier proceso se hacía root) y traducidos para Linux (122/123); `chmod`/`chown` comprueban la propiedad con el fsuid.
- ✅ `ls /dev` en la terminal integrada; devfs con nombres de Linux (`/dev/sda`, ya sin `sda0`).
- ✅ Lectura de FAT por bloques: `cp /boot/kernel.bin` pasa de minutos a ~1 s.
- ✅ Red con la tarjeta por defecto de VirtualBox (PCnet) y con virtio-net; errores de red claros; DNS del DHCP.
- ✅ **Escritorio simple y real** ([`docs/ESCRITORIO.md`](docs/ESCRITORIO.md)): seis iconos claros, una sola terminal (bash), Monitor con datos reales (CPU, memoria, procesos y red), Ayuda en lugar del Asistente; lo decorativo se retira y queda apuntado. Probado en QEMU con clics reales.
- Prueba en VirtualBox de `portix.vdi`: la hace el usuario con las imágenes de la release (la red con PCnet ya se probó en QEMU con la misma tarjeta).
- ✅ Certificación sin frenar el desarrollo: suite rápida en cada push (~5 min de suite) y completa (**3120/3120/0** certificadas con el volcado diferido de ext2, run 47279841145, TEST 4941; **3119/3119/0** certificadas con la consola del núcleo por virtio-console, run 47270310073, TEST 4940; **3118/3118/0** certificadas con las trazas de procesos conmutables, run 47253454655; **3117/3117/0** certificadas con el reloj en nanosegundos, run 47241759999; **3116/3116/0** certificadas con el despertar de las tuberías, run 47232773662; **3115/3115/0** certificadas con la migración de `sched_setaffinity`, run 47206791586; **3114/3114/0** certificadas con los cambios de contexto y fallos de página de `getrusage`, run 47155431353; **3113/3113/0** certificadas con `/proc/stat`, `/proc/loadavg`, `/proc/uptime` y `sysinfo` reales, run 47143205135; **3112/3112/0** certificadas con la contabilidad real de CPU y memoria, run 47051752209; **3111/3111/0** certificadas con el planificador que desaloja los bucles de syscalls, run 47042521114; **3110/3110/0** certificadas con el anillo de la terminal a salvo entre CPUs, run 47032964854; 3109 con las trazas del núcleo en una sola línea de la serie (run 47030408068: 3107/3109, otra vez la terminal de `portix-wm`); **3108/3108/0** certificadas con `process_vm_readv`/`writev` reales, run 47020454083; 3107 con `chroot` real (run 47016717290: 3104/3107, entrada serie que no llegó a `portix-wm`); 3094 con las claves de protección como Linux sin PKU; 3068 con los módulos como Linux; **3067/3067/0** certificadas con `syslog` real, run 46995232220; 3059 con la posición compartida de los descriptores (run 46985516480: 3058/3059, sólo T-026, por una ventana IF=0 rancia de `exit_group`; corregido en la medida); 3056 certificadas con `fadvise64`/`readahead` reales, run 46831813626; 3055 con las listas robustas de futex, run 46826050076; 3054 con la política NUMA real, run 46816213393; 3053 certificadas con `setitimer` real, run 46813211038; 3052 certificadas con `nanosleep` ante señales, run 46812124535; 3051 certificadas con `personality`, `ioprio_*`, `sync_file_range` y `mlock*` reales, run 46804763237; 3050 certificadas con los cerrojos de ficheros reales, run 46802332576; 3049 certificadas con los temporizadores POSIX reales, run 46799263877; 3048 tras la etapa 2c de la limpieza de la 2.2.0, run 46793128827; 3557 tras la 2a, 3661 tras la 1c, 3860 antes) en tag, a mano, cada noche o con `[suite completa]` en el commit; la release sigue exigiendo la completa.
- ✅ Suite completa en 6 trozos paralelos (`--trozo`), cada uno con su VM y KVM; el job `certificacion` exige que su unión dé todas las comprobaciones distintas sin fallos (**3120/3120/0** certificadas con el volcado diferido de ext2, run 47279841145, TEST 4941; **3119/3119/0** certificadas con la consola del núcleo por virtio-console, run 47270310073, TEST 4940; **3118/3118/0** certificadas con las trazas de procesos conmutables, run 47253454655; **3117/3117/0** certificadas con el reloj en nanosegundos, run 47241759999; **3116/3116/0** certificadas con el despertar de las tuberías, run 47232773662; **3115/3115/0** certificadas con la migración de `sched_setaffinity`, run 47206791586; **3114/3114/0** certificadas con los cambios de contexto y fallos de página de `getrusage`, run 47155431353; **3113/3113/0** certificadas con `/proc/stat`, `/proc/loadavg`, `/proc/uptime` y `sysinfo` reales, run 47143205135; **3112/3112/0** certificadas con la contabilidad real de CPU y memoria, run 47051752209; **3111/3111/0** certificadas con el planificador que desaloja los bucles de syscalls, run 47042521114; **3110/3110/0** certificadas con el anillo de la terminal a salvo entre CPUs, run 47032964854; 3109 con las trazas del núcleo en una sola línea de la serie (run 47030408068: 3107/3109, otra vez la terminal de `portix-wm`); **3108/3108/0** certificadas con `process_vm_readv`/`writev` reales, run 47020454083; 3107 con `chroot` real (run 47016717290: 3104/3107, entrada serie que no llegó a `portix-wm`); 3094 con las claves de protección como Linux sin PKU; 3068 con los módulos como Linux; **3067/3067/0** certificadas con `syslog` real, run 46995232220; 3059 con la posición compartida de los descriptores (run 46985516480: 3058/3059, sólo T-026, por una ventana IF=0 rancia de `exit_group`; corregido en la medida); 3056 certificadas con `fadvise64`/`readahead` reales, run 46831813626; 3055 con las listas robustas de futex, run 46826050076; 3054 con la política NUMA real, run 46816213393; 3053 certificadas con `setitimer` real, run 46813211038; 3052 certificadas con `nanosleep` ante señales, run 46812124535; 3051 certificadas con `personality`, `ioprio_*`, `sync_file_range` y `mlock*` reales, run 46804763237; 3050 con los cerrojos de ficheros reales, run 46802332576; 3049 con los temporizadores POSIX reales, run 46799263877; 3048 tras la etapa 2c de la limpieza de la 2.2.0; 3557 tras la 2a, run 46774074932; 3860 en la v2.1.1). Cada trozo tarda 3-6 min frente a ~22 en serie.
- ✅ La raíz ext2 es de root (antes, del usuario que construía la imagen: en local la cuenta `user` era dueña de `/etc/passwd` y `/bin`); `/tmp` y `/var/tmp` 1777, `/root` 0700.
- ✅ **Fallos que sólo salen con KVM** (65 en la completa del 30-11), todos resueltos y confirmados en la CI: AVX sin habilitar y sin estado FPU por proceso (SIGILL de los glibc estáticos), STAR[31:0] (#GP al arrancar con Intel), la salida de los programas intercalada con las trazas de la otra CPU y las trazas en varios trozos que se perdían.
- ✅ Repetir el tag de una versión actualiza sus imágenes sin subir el número; el tag tiene que coincidir con la versión del código (`scripts/subir_version.py`). `/proc/cpuinfo` con los datos reales del CPUID.

### v2.2.0 — Sin nada falso, estable y medido

*(Decidido el 2026-12-01: limpiar y estabilizar antes de añadir funciones. Las dos ABI pasan a la 2.3.0 y las etapas siguientes se desplazan una versión.)*

Lista de trabajo detallada, con lo hecho y lo que falta: [`docs/PENDIENTES.md`](docs/PENDIENTES.md).

- ✅ **CI más rápida:** caché de compilación de cargo entre runs (sólo se recompila lo que cambió de contenido; el núcleo ya no se recompila en cada build), disco liberado en segundo plano, la suite completa en 6 trozos en lugar de 4 y `check_repo.py` en cada push. Tiempos medidos en el `CHANGELOG.md`; el mínimo lo marca el trozo ecosistema (T-004, ~4,5 min de suite).
- **Etapa 1, lo falso que ve el usuario:** ✅ 1a, fuera 23 programas de demostración que aparentan funciones inexistentes (`doom`, `portix-wifi`, `portix-bluetooth`, `portix-browser`, `portix-synth`, `portix-trace`, `wasm`, `portix-pkg-p2p`, `pbox`, `ssh`/`sshd`, el `java` de banner y 12 más; `portix-wl` se queda: es el compositor Wayland real que usa la sonda gráfica del Hito 2). 1b, las órdenes de la consola del núcleo que imprimen subsistemas inventados, el `/dev/fb0` que acepta escrituras sin pintar y la «v2.5.0-titan» de `ab_update`. Cada cosa retirada queda apuntada para cuando se pueda cumplir de verdad ([`docs/ESTADO_Y_DISTANCIA_OS_COMPLETO.md`](docs/ESTADO_Y_DISTANCIA_OS_COMPLETO.md) §2 bis).
- **Etapa 2, lo falso de la suite:** las épicas de `test_ui`, los `[TEST N] verified` que no comprueban nada y los `println` incondicionales. La suite queda en menos comprobaciones, todas reales; cada etapa fija el nuevo total certificado.
- **Banco de pruebas y línea base** (arranque, memoria en reposo, latencias de syscall, `fork`+`exec`, E/S, compilación, HTTP) frente a Debian y Alpine, antes de optimizar nada. ✅ Primera fase: `scripts/linea_base.py` y [`docs/LINEA_BASE.md`](docs/LINEA_BASE.md) (mismo binario estático en la misma VM; KVM en cada suite completa de la CI). Señala, por orden: el despertar de las tuberías (×102, un tick por ida y vuelta; ✅ arreglado, 10,0 ms → 25,1 µs con TCG y 83,7 µs con KVM, TEST 4937), el reloj a saltos de 10 ms (✅ arreglado: interpolado con el TSC, paso real de 10 ms a 1,4 µs con TCG y a 260 ns con KVM, TEST 4938), la caché de ficheros (×12) y `execve` (×4,8). Faltan gcc y HTTP.
- **Estabilidad y consumo:** ~~las escrituras a la serie sin cerrojo~~ (hecho: `serial::bloque`, con guarda en el cierre de cada trozo), ~~TLB shootdowns sin acuse~~ (hecho con `process_vm`), la entrada serie que a veces no llega a `portix-wm`, `posix_spawn: Bad address` intermitente al compilar con gcc y las optimizaciones que la línea base señale.
- **DOOM de verdad**, la primera función nueva tras estabilizar: `/dev/fb0` real (`mmap` e `ioctl` FBIOGET), teclado en crudo y doomgeneric con Freedoom compilado con el gcc de Debian, sin sonido al principio. Sirve de prueba real de gráficos, entrada y temporización.

### v2.3.0 — Dos ABI, un solo sistema

- **Usuario:** un solo icono Terminal (bash); `instalar`, `persistencia`, `dmesg` y `depuracion` como programas normales; la terminal integrada pasa a consola de recuperación; ningún nombre repetido entre lo nativo y GNU; errores legibles.
- **Credenciales como Linux:** `setgid` concede el cambio con egid 0 en lugar de euid 0 (CAP_SETGID), `setuid` siendo root no fija el uid guardado y `settimeofday`, `pivot_root`, `move_mount` y `capget` miran el uid real en vez del efectivo; `test_posix` depende hoy de esos atajos y hay que rehacer sus pruebas encadenadas.
- **Escritorio único (decidido el 2026-12-02, modelo Linux):** `portix-wm` pasa a ser el único escritorio, lanzado al arrancar; el núcleo se queda sólo con una consola de texto (arranque, recuperación, `install`) que se alterna con `Ctrl+Alt+F1`/`F2` como las VT de Linux y aparece sola si el escritorio muere. Antes, `portix-wm` necesita terminal con pty, editor que guarda y acceso a recuperación. Ver [`docs/PENDIENTES.md`](docs/PENDIENTES.md) §1 bis.
- **Núcleo:** personalidad por proceso decidida en `execve` (nota ELF `Portix`), frontera en modo `vigilar` con contador en `/proc/abi`, árbol `/portix`, *merged /usr* (`/bin → usr/bin`) y migración de rutas fijas del núcleo, el escritorio y la suite.

### v2.4.0 — Rendimiento y perfiles

- Perfiles de compilación `servidor` y `desarrollo`, objetivos de arranque `consola` y `grafico`, metapaquetes e imagen por perfil.
- ~~vDSO para la hora~~ (adelantado a la 2.2.0: `clock_gettime`, `gettimeofday` y `time` sin syscall).
- Núcleo sin tick en reposo con temporizador de alta resolución (hoy 100 Hz fijos).
- ISO en vivo con menos RAM (raíz comprimida o leída bajo demanda).
- Umbrales de regresión de rendimiento en la CI.

### v2.5.0 — Armonía

- Pruebas de convivencia en la suite: tuberías y `exec` cruzados, señales, ficheros, frontera y ventanas nativas y Wayland a la vez.
- Frontera `estricto` por defecto.
- Ejecutar la suite en los dos perfiles.
- Prototipo mínimo de `pxc`: el compilador propio genera C y lo compila el `gcc` de Debian (prueba de armonía de referencia; ver «Identidad» en [`docs/MODELO_DOS_ABIS.md`](docs/MODELO_DOS_ABIS.md)).

### v2.6.0 — Escritorios de Linux

*(Decidido el 2026-12-02: el modelo Linux permite que GNOME, KDE y Xfce sean
sesiones más, junto a la sesión ligera «Portix», elegidas al entrar.)*

- **Interfaces de Linux en el núcleo:** DRM/KMS completo (hoy sólo búferes
  «dumb»), `/dev/input/event*` (evdev, para libinput), ioctls de VT
  (`VT_SETMODE`, `KDSETMODE`, `VT_ACTIVATE`) y `/sys` suficiente para udev.
- **Sesión y dispositivos:** `seatd`/libseat, un udev mínimo, bus D-Bus de
  sistema y un gestor de inicio de sesión que ofrezca Portix, Xfce, KDE y GNOME.
- **Orden de los escritorios**, del más asequible al más exigente:
  1. **Xfce** sobre labwc (wlroots, funciona con seatd, sin systemd); xfwl4
     cuando sea estable.
  2. **KDE Plasma 6.8** (sólo Wayland desde octubre de 2026; KWin con
     DRM/libinput y logind, que puede venir de elogind).
  3. **GNOME**: desde GNOME 49 `gnome-session` exige systemd y mutter 50 ya no
     tiene X11, así que necesita systemd como PID 1 (cgroups v2, espacios de
     nombres...). Es el más caro.
- Con renderizado por software (llvmpipe) KDE y GNOME piden mucha CPU y RAM:
  quedan para el perfil «escritorio completo»; la sesión Portix sigue siendo la
  ligera.

### Después

- **Compatibilidad medida:** LTP (Linux Test Project) en la CI y cifra publicada; catálogo de paquetes probados.
- **Otras distribuciones:** cada una en su propia raíz detrás de `pkg` (Alpine primero, luego Arch y Ubuntu), con lista de paquetes verificados y aviso antes de instalar uno no verificado.
- **Lenguaje propio** completo, con `pxc` como compilador.
- **Compatibilidad total (nivel 2):** máquina virtual ligera con un núcleo Linux real para lo que la personalidad Linux aún no cubra; opcional.
- División de `kernel/src/syscall/` por la frontera (`linux/`, `portix/` y núcleo común) y de `test_posix` por áreas.
- Imagen de servidor mínima publicada.
- Hardware físico: matriz pequeña de equipos, resultados por máquina, sin generalizar desde QEMU.
- Opcional: sacar también la consola del núcleo a un programa dentro de la imagen (modelo Redox/Fuchsia), si las mediciones lo justifican.

## Mantenimiento continuo

- **Reproducibilidad:** la CI construye y arranca todas las imágenes en cada push (hecho en 2.1.0) y certifica con KVM (2.1.1); falta ejecutar `scripts/check_repo.py` completo en la CI (hoy sólo los sellos de versión), suites QEMU periódicas sobre imágenes identificadas por SHA-256 y comprobar la reproducibilidad bit a bit entre la CI y una máquina local (lograda en local, T-010).
- **Documentación:** `docs/ABI_SYSCALLS.md` generado desde el código; separar implementado, experimental y planeado; no usar el historial como prueba del estado actual; no publicar comparativas de rendimiento sin metodología y mediciones equivalentes.
- **Núcleo y pruebas:** acotar las regiones `unsafe` documentando sus invariantes; ningún cambio de arquitectura grande sin una regresión automatizada asociada.
- **T-032:** resolver la diferencia de SHA entre builds v3, verificar la ruta de instalación con stage2 de 6656 sectores y ampliar la captura natural sin GDB. Resultado actual pequeño e inconcluso (29/30 base y 30/30 v3 en arranques no trazados; lotes posteriores 10/10); no integrar hasta aclarar procedencia; mantener aparte la inyección host-GDB y T-046.

## En investigación o experimental

AArch64, RISC-V, Wayland completo, aceleración gráfica, Vulkan, WASM, contenedores y otros módulos históricos permanecen fuera de la ruta estable hasta que tengan alcance, criterios de aceptación y pruebas independientes. En el perfil `servidor` no se compilan.

## Referencias

- [`docs/MODELO_DOS_ABIS.md`](docs/MODELO_DOS_ABIS.md): modelo de dos ABI, perfiles y reglas de rendimiento.
- [`docs/TICKETS.md`](docs/TICKETS.md): trabajo técnico detallado y deuda conocida.
- [`CHANGELOG.md`](CHANGELOG.md): cambios y resultados acotados por build.
- [`docs/ABI_SYSCALLS.md`](docs/ABI_SYSCALLS.md): inventario ABI actual.
- [`docs/BITACORA_HISTORICA.md`](docs/BITACORA_HISTORICA.md): contexto histórico.
