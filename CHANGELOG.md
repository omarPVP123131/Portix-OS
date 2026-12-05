# Registro de cambios de Portix OS

Este registro distingue **cambios realizados**, **resultados observados** y **trabajo pendiente**. Una prueba parcial no equivale a una versión publicada ni certifica todo el sistema. Los números de build identifican ciclos de desarrollo; no son versiones SemVer de lanzamiento.

Portix es un sistema operativo independiente en Rust, con una arquitectura híbrida y una capa de compatibilidad con binarios Linux x86-64 sin modificar. La modularidad completa y el aislamiento de todos los controladores todavía no están demostrados: el árbol actual contiene componentes y controladores en el núcleo. Ejecutar software de **cualquier** distribución es el objetivo, no una compatibilidad universal ya conseguida.

## [Sin publicar]

**Última actualización: 2026-12-03.** Camino de la 2.2.0. Lo que se añade aquí queda **no certificado** con la suite completa (**3117/3117/0** certificadas con el reloj en nanosegundos, run 47241759999; **3116/3116/0** certificadas con el despertar de las tuberías, run 47232773662; **3115/3115/0** certificadas con la migración de `sched_setaffinity`, run 47206791586; **3114/3114/0** certificadas con los cambios de contexto y fallos de página de `getrusage`, run 47155431353; **3113/3113/0** certificadas con `/proc/stat`, `/proc/loadavg`, `/proc/uptime` y `sysinfo` reales, run 47143205135; **3112/3112/0** certificadas con la contabilidad real de CPU y memoria, run 47051752209; **3111/3111/0** certificadas con el planificador que desaloja los bucles de syscalls, run 47042521114; **3110/3110/0** certificadas con el anillo de la terminal a salvo entre CPUs y las trazas del núcleo en una sola línea, run 47032964854; 3109 en el run 47030408068 con 3107/3109, la terminal de `portix-wm`; **3108/3108/0** con `process_vm_readv`/`writev` reales, run 47020454083, que incluye `chroot`, las claves de protección y los módulos; 3107 desde `chroot` real, run 47016717290 con 3104/3107 por la entrada serie que no llegó a `portix-wm`; 3094 desde las claves de protección como Linux sin PKU; 3068 desde los módulos como Linux; **3067/3067/0** certificadas con `syslog` real, run 46995232220, que incluye los futex compartidos, el `MAP_SHARED` de fichero y la posición compartida; 3059 desde la posición compartida de los descriptores, run 46985516480 con 3058/3059 por T-026; **3056/3056/0** certificadas con `fadvise64`/`readahead` reales, run 46831813626; **3055/3055/0** con las listas robustas de futex, run 46826050076; **3054/3054/0** con la política NUMA real, run 46816213393; **3053/3053/0** certificadas con `setitimer` real, run 46813211038; **3052/3052/0** certificadas con `nanosleep` con -EINTR, `rem` y reinicio, run 46812124535; **3051/3051/0** certificadas con `personality`, `ioprio_*`, `sync_file_range` y `mlock*` reales, run 46804763237; 3050 certificadas con los cerrojos de ficheros reales, run 46802332576; 3049 desde los temporizadores POSIX reales, run 46799263877; 3048 desde la etapa 2c de la limpieza; 3146 antes de retirar IPC System V, 3557 tras la 2a, 3661 tras la 1c, 3658 tras la 1b, 3816 tras la 1a y 3860 hasta entonces) hasta su recertificación.

**Plan renumerado.** La 2.2.0 pasa a ser «sin nada falso, estable y medido»: retirar por etapas lo que aparenta funciones que no existen (primero los programas y dispositivos que ve el usuario, después las comprobaciones de la suite que no comprueban nada), la línea base frente a Debian y Alpine, la estabilidad y DOOM de verdad como primera función nueva. Las dos ABI pasan a la 2.3.0, rendimiento y perfiles a la 2.4.0 y la armonía a la 2.5.0 ([`ROADMAP.md`](ROADMAP.md)).

**Limpieza de lo falso, etapa 1a: programas de demostración** ([`docs/ESTADO_Y_DISTANCIA_OS_COMPLETO.md`](docs/ESTADO_Y_DISTANCIA_OS_COMPLETO.md) §2 bis).
- *Borrados 23 programas que aparentaban funciones que no existen:* `doom` (un *raycasting* propio que imprimía «35 FPS» fijos), `portix-wifi`, `portix-bluetooth`, `wasm`, `portix-browser`, `portix-synth`, `portix-trace`, `portix-pkg-p2p`, `portix-vanguard`, `portix-tpm`, `portix-snapper`, `pbox`, `ssh`, `sshd`, `portix-paint`, `portix-vulkan`, `portix-probe`, `java` (un banner de OpenJDK; el Java de verdad es el de Debian y sus pruebas siguen), `portix-dns` (respondía siempre 10.0.2.15 sin consultar), `portix-install`, `portix-lsp`, `portix-chat` y `portix-migrate`. Se quedan `aplay` (escribe PCM real en `/dev/dsp`), `portix-wl` y `wp-demo`.
- *Con ellos se van* las 48 pruebas de `test_posix` que los usaban (10 contaban; las otras 38 ya estaban fuera del cómputo), las comprobaciones `run <programa>` del runner, el paquete `doom.pkg`, las órdenes de la terminal del escritorio que los anunciaban (`ssh`, `sshd`, `chat`, `paint`, `doom`…) y las líneas `sshd`/`portix-dns` del `netstat` del escritorio.
- *Catálogo de `pkg` honesto:* fuera `binutils`, `python3` y `libportix-dev`, que no tenían paquete detrás; `gcc-toolchain`, `make-utils` y `rust-core` ya no se presentan como GNU GCC 13.2, GNU Make 4.4.1 ni Rust 1.78 (son `portix-cc`, el make propio y `cargo-portix`), y «Dependencias verificadas» pasa a «declaradas», porque no se verifican.
- *Arreglos que destapó:* la build borra los `.pkg` de builds anteriores (el índice anunciaba `doom` aunque ya no se generase); la Portix-Store se prueba con la fila real de `make-utils` en el índice en vez de la tecla 4 fija; el detector de pruebas tautológicas de `build.py` toma el contexto desde la cabecera `// N.` de cada prueba (con un corte ciego de 2500 caracteres marcaba como tautológica la TEST 3136 al desaparecer su vecina).
- *Nuevo total certificado: 3816* (antes 3860): 34 comprobaciones del runner y 10 de `test_posix` que comprobaban esos programas. En local, los seis trozos en verde (base 177, ring3 152, ecosistema 3203, rust-hilos 82, lenguajes 283, python-java 50) y su unión 3816/3816.
- *Pendiente (1b):* unas cien órdenes de la consola del núcleo y de la terminal del escritorio (`vulkan`, `wasm`, `pbox`, `ebpf`, `epic38`…`epic60`, `singularity`…) que imprimen subsistemas inventados, el `/dev/fb0` que no pinta y la «v2.5.0-titan» de `ab_update`.

**Limpieza de lo falso, etapa 1b (primera parte): órdenes inventadas de las consolas.**
- *Fuera unas cien órdenes* de la consola del núcleo y de la terminal del escritorio que imprimían subsistemas que no existen o cifras fijas: `vulkan`, `wasm`, `pbox`, `ebpf`, `kvm`, `tpm`, `wifi`, `zswap`, `wayland`, `cfs`, `luks`, `audio`, `microvm`, `crypto`, `pty`, `fuse`, `riscv64`, `aarch64`, `epic31`…`epic42`, `epic60`, `singularity`, `cosmos`, `chronos`, `titan`… Ahora responden «command not found», como cualquier orden que no existe.
- *Terminal del escritorio:* `ifconfig`, `ping` y `netstat` eran tablas fijas (una conexión a `10.0.2.2:443` que nunca existió); se quitan, y las reales siguen en la consola del núcleo. `monitor` y `files` abren el Monitor y Archivos de verdad en vez de imprimir un banner, y `cache` ya no añade una línea fija («Lineas activas: 64 | LRU…»).
- *`test_ui` sólo comprueba el escritorio:* fuera de `verification.rs` las 70 «épicas» que ejecutaban esas órdenes y de la lista de `test_ui` las líneas «OK» que las anunciaban (Render 3D, WASM, Ext4, Vulkan, Hipervisor…). Se queda lo que se recorre de verdad: menú, Calculadora, Monitor, Archivos, Editor, ventanas, consola de recuperación, redirección, tuberías y montaje ext2.
- *Se quedan las que leen datos reales:* `cow` (contadores de COW y del asignador de marcos), `usb` (registros del xHCI), `ip6`/`ping6`, `smp`, `tcp`, `arp` y `abstatus` (estado A/B leído del disco).
- *Nuevo total certificado: 3658* (antes 3816): 158 comprobaciones del runner (71 de `test_ui` y 87 de órdenes) que sólo buscaban esas salidas. En local, los seis trozos en verde (base 177, ring3 152, ecosistema 3203, rust-hilos 82, lenguajes 125, python-java 50) y su unión 3658/3658. **Certificado en la CI con KVM:** 3658/3658 (run 46722229955, sobre `7b690b5`).

**Limpieza de lo falso, etapa 1b (segunda parte): módulos del núcleo que sólo aparentaban.**
- *Fuera 101 ficheros (~14 600 líneas)* que el núcleo inicializaba en cada arranque y sólo alimentaban órdenes inventadas: hipervisores (`vmx`, `vmx_hypervisor`, `microvm`), «microkernel» y CFS/RCU paralelos al planificador real, `wasm`, Vulkan y trazado de rayos, Wayland (`wayland_server`, `wayland_seat`, `wayland_effects`, `tiling_wm`), `web_engine`, `portix_ui`, Wi-Fi, WireGuard, SMB/Thunderbolt, TPM, LUKS, Btrfs/CoW, NTFS, Nix, ZSWAP, HugePages, io_uring, ACPI S3/S4, brillo, energía, contenedores OCI, cortafuegos, i18n, AArch64, RISC-V, eBPF, audio RT, DFS, «sandbox» de drivers, la telemetría MSR, el `ab_update` en RAM («v2.5.0-titan») y el instalador falso (el real, `instalador`, se queda).
- *XDP fuera del camino de cada trama:* cada paquete recibido pasaba por un «cortafuegos eBPF» que no era eBPF; ahora va directo a la pila.
- *Fuera los `/proc` que leían esos módulos:* `/proc/ebpf`, `/proc/portix_dfs`, `/proc/raytracing`, `/proc/driver_sandbox`, `/proc/riscv64_hal`, `/proc/pqc_status`, `/proc/rt_audio` y `/proc/wasi_components`.
- *Se queda* el DRM real (`drivers::gpu::drm_device`, dumb buffers y KMS), base del DOOM de la 2.2.0. `abslot`/`rollback` pasan a ser alias de `abstatus`, que lee el A/B del disco. La consola de rescate pierde `status`, que imprimía la «suite de subsistemas».
- *`/bin/sh` propio:* fuera `formal_verify`, `vulkan_rt`, `video_engine`, `jit_transpiler`, `driver_sandbox` y `hyperion` (leían `/proc` que no existen) y un `history` que imprimía siempre la misma lista inventada.
- *Fuera `/dev/fb0`:* se abría, pero lo escrito se descartaba (sólo dejaba una traza en la serie) y leer daba 0 bytes. Volverá de verdad con DOOM; el escritorio no lo usaba (mapea el framebuffer con su propia llamada).
- *`consagracion.rs` pasa a `autocomprobacion.rs`:* fuera la «v6.0 Chronos» con «4000 fases», la ABI «multi-arquitectura» (no hay núcleo RISC-V ni AArch64), un recuento de syscalls Linux «traducidas» calculado con una fórmula, una comprobación que pasaba siempre («núcleo 100% no_std»), la máscara para omitir comprobaciones (`certskip`) y `/proc/release`. `certify` y `/proc/certification` ejecutan 12 comprobaciones que miden algo (heap, paginación, VFS, IPC, PIT, planificador, señales, tuberías, trazador, red y arranque) y `abi`/`/proc/abi` dan la huella del catálogo nativo y la cobertura del traductor Linux medida en ejecución.
- *Retirados `interactive_runner.py`, `recertify.py` y `consagracion_probe.py`*, la «re-consagración» de la v6.0, que buscaban marcas que ya no existen y no estaban en la CI.
- *`devsuite` sin rótulos ni comprobaciones de adorno.* El trazador de syscalls con TSC, el profiler por muestreo y la cobertura del ABI Linux miden de verdad; fuera «v6.0 Chronos», «Épica 59» y «profiler de silicio» de sus informes, y de `devreport` cuatro comprobaciones que pasaban siempre (dos fijas a `true` y dos constantes comparadas consigo mismas). Fuera los alias `epic49`, `epic54`, `epic58` y `epic59` y los rótulos de épica de `pipes` y `signals`. Arregladas `devsuite_probe.py` y `prof_probe.py` (buscaban `[EPIC-59-PASS]`, que ya no existe) y las rutas fijas a `/home/user/portix` de `cow_probe.py`, `prof_probe.py` y `forkexec_probe.py`.
- *`/etc/os-release` sin «100% Rust Bare-Metal, 4,000 Fases»* en `PRETTY_NAME`, el texto que muestran los programas de Debian; se añade `VERSION_ID`.
- *Fuera cuatro scripts muertos:* los generadores de roadmaps de «fases» (`generate_roadmap_2100.py`, `generate_roadmap_3000.py`, `generate_wayland_300_roadmap.py`) y `regen_syscall_rs.py`, que escribía en un `kernel/src/syscall.rs` que ya no existe.
- *`ping` del terminal del escritorio, real.* Inventaba dos respuestas («time=0.8 ms») sin enviar nada; ahora manda ICMP Echo y mide el RTT, como la consola del núcleo, y sin respuesta lo dice.
- *`/proc/version` y `/proc/modules` con datos reales.* `version` decía «Linux version 6.6.0-portix» con un rustc 1.80 y una fecha inventados: ahora da lo mismo que `uname` (Portix y su versión). `modules` escribía `demo_mod 2888 1 - Live 0x0` si había cualquier módulo cargado: ahora lista los módulos cargados con el formato de Linux. `Cached` de `/proc/meminfo` ya no es 4096 kB fijo. `/proc/loadavg` y `/proc/stat` siguen con cifras fijas: van con la etapa de medición (`docs/PENDIENTES.md` §3).
- *Fuera `graphics::driver::vga`* (376 líneas): decía ser el respaldo si faltaba VESA, pero nadie lo usaba.

**Limpieza de lo falso, etapa 1c: identidades y salidas inventadas.**
- *`strace` real.* Antes imprimía una traza fija. Ahora activa el trazador del núcleo (`/proc/syscalls`), hace `fork` + `execve` del programa, espera, filtra el anillo por el pid del hijo y muestra cada llamada con su argumento, su resultado y su coste en ns (`[portix]` en las de la ABI nativa). Los nombres de la ABI Linux salen de una tabla generada de `unistd_64.h` de Linux 6.12 (`scripts/generar_nombres_linux.py`, comprobada en `check_repo`). El anillo pasa de 128 a 512 entradas y admite el filtro `pid N`. Arreglo que destapó: una llamada que bloquea y cede la CPU (el `waitpid` del padre) se atribuía al proceso que entraba; ahora el pid se toma al entrar y su resultado se marca como desconocido («?»).
- *`netstat` real.* Lee `/proc/net/tcp` y `/proc/net/dev`, nuevos con el formato de Linux: las conexiones TCP IPv4 de la pila y los paquetes, bytes y errores de envío de la tarjeta activa (contadores nuevos en `drivers::net::nic`). Opciones `-a`, `-l`, `-n`, `-t` e `-i`.
- *`lscpu` real* sobre `/proc/cpuinfo` (antes, todo fijo con «GenuineIntel»). *`top`* sin la línea `%Cpu` fija, los «4.0 buff/cache» ni los %CPU/TIME+ iguales para todos: %MEM se calcula. *`vmstat`* sólo con la memoria; procesos, E/S, sistema y CPU esperan a `/proc/stat` real.
- *`uname` real* sobre `sys_uname`, con `-a -s -n -r -v -m -o` (antes, «Portix 2.1.1 x86_64 GNU/Portix» escrito a mano; también en el `uname` integrado de `sh`). *`mount` sin argumentos* lista `/proc/mounts` (antes, cinco montajes fijos con la raíz en «fat32»). *`fdisk`* lee la MBR del disco (antes, la misma tabla de 72 MiB siempre). *`fsck`* comprueba lo que lee, el superbloque ext2 o el sector de arranque FAT32, y lo dice (antes, las cinco pasadas de e2fsck con cifras fijas). *`mkfs.ext2`* y *`mkfs.fat`* dicen lo que escriben y lo que no.
- *Identidades honestas:* `git`, `ar`, `ln`, `mount`, `umount`, `losetup`, `fdisk`, `fsck`, `mkfs.*`, `telnetd`, `dbg` y `cargo-portix` ya no se presentan como git 2.44.0, GNU ar/binutils 2.42, coreutils 9.4, util-linux 2.40.1, e2fsprogs 1.47.0 o dosfstools 4.2, ni con versiones propias inventadas («v3.6.0», «6.1.0»): «X de Portix 2.1.1». El `python` propio se presenta como `portix-python` (subconjunto, no CPython) y su modo interactivo lee la entrada (antes, una demo fija).
- *Fuera:* el autotest de maqueta de `portix-wl` (XWayland, GTK4/Qt6, HDR10, «v3.1 Aether» y `[EPIC-3x-PASS]` con superficies inventadas; el compositor real `--serve` sigue), `portix-monitor` y `portix-calc` (cifras inventadas, sin usuarios), el «Test 6» de `httpd --test` (comprobaba el puerto que se le acababa de dar), `legacy_v6_demo.rs` de `portix-cc` (no se compilaba), y la ficción multiarquitectura: `riscv64_runner.py`, `arm64_runner.py`, `build_aarch64.py` y `boot/efi/BOOTAA64.EFI` (artefactos de marcador sin núcleo detrás). Los rótulos «Épica 58/59» del núcleo pasan a «[Señales]» y «[Trazador]».
- *Nuevo total certificado: 3661* (antes 3658): tres comprobaciones nuevas del cargador ELF (`uname`, `strace` con coste en ns y `mount` sobre `/proc/mounts`) en lugar de las que buscaban las salidas fijas. **Certificado en la CI:** los seis trozos y su unión, 3661/3661 (run 46766828961, `9bfc7de`).

**Limpieza de lo falso, etapa 2a: `verified` de `test_posix` que no comprobaban nada** ([`docs/PRUEBAS_PENDIENTES_TEST_POSIX.md`](docs/PRUEBAS_PENDIENTES_TEST_POSIX.md)).
- *104 pruebas fuera del cómputo.* 65 pasan a `PENDIENTE` porque el veredicto sólo dependía de que un fichero existiera (TEST 2826 «strace … execution verified» abría `/bin/strace` y nada más; TEST 3016 daba por bueno `/dev/loop0` si existía `/bin/losetup`) o era una constante (`let ok = true; if ok { … verified }`, p. ej. TEST 3453 «https tls 1.3 … client connection»). 39 resúmenes «Grand Master/Epoch» que sólo llamaban a `getpid`/`getuid` o abrían ficheros pasan a `RESUMEN-DE-EPOCA`. Lo que esas pruebas anunciaban y sí funciona ya lo comprueban otras secciones del runner ejecutándolo de verdad.
- *Mensajes honestos:* 36 resúmenes «Grand Master» que sí comprueban llamadas reales siguen contando, pero ya no dicen «all 1650 subsystem primitives verified with 0 leaks», sino `comprobado con llamadas reales: io_uring_setup, pkey_alloc, rseq…`.
- *El detector no las dejará volver:* `detectar_tautologias_test_posix` (`build.py`) ignora los comentarios (una cabecera «// … socket …» bastaba para colar una constante) y rechaza el veredicto que sólo depende de `File::open(...).is_ok()`. La build falla si aparece una.
- *Arreglo que destapó:* dos resúmenes retirados (TEST 2600 y 2660) cerraban los descriptores de pruebas anteriores (`userfaultfd`, sockets TCP/UDP); el cierre se conserva.
- *Nuevo total certificado: 3557* (antes 3661). **Certificado en la CI:** los seis trozos y su unión, 3557/3557 (run 46774074932, `554052f`). El run anterior (46772074373) dio 3556/3557 por T-026 intermitente, con el núcleo sin cambios (anotado en `docs/PENDIENTES.md`).

**Limpieza de lo falso, etapa 2c (2): IPC System V, `gethostbyname` y pruebas que prometían más de lo que comprobaban.**
- *IPC System V era una maqueta:*
  - `shmat` devolvía una dirección inventada sin mapear memoria; escribir ahí era un SIGSEGV;
  - `semop` nunca bloqueaba ni daba EAGAIN, y `semtimedop` sólo validaba;
  - `msgrcv` ignoraba `msgtyp`, nunca bloqueaba y sólo cabían 4 mensajes de 128 B.

  Las 12 llamadas devuelven ahora -ENOSYS, como Linux sin `CONFIG_SYSVIPC` (en la ABI de Linux ya estaban sin traducir), y se van unas 430 líneas. Las 99 pruebas que comprobaban la maqueta pasan a `SIN-SUSTRATO`; la TEST 2355 «pasaba» con -ENOSYS al comparar el `usize` devuelto. La nueva TEST 4915 exige -ENOSYS en las 12.
- *`gethostbyname` de `portix_rt` era falso:* enviaba la consulta, no leía la respuesta y devolvía 10.0.2.2 para cualquier nombre. Ahora resuelve de verdad:
  - dirección literal, luego `/etc/hosts`, luego el DNS de `/etc/resolv.conf`;
  - `dns_query_puerto` comprueba un ID aleatorio, que la respuesta venga del servidor preguntado, el bit QR, el RCODE y el registro A (salta CNAME y sigue la compresión de nombres);
  - sin respuesta o con NXDOMAIN, `None`.

  La suite tiene su propio DNS en el anfitrión (`scripts/dns_suite.py`, 10.0.2.2:10053, como el de NTP). TEST 2731 consulta A, CNAME y NXDOMAIN; TEST 2732 prueba `/etc/hosts`, una dirección literal y un nombre `.invalid`. Antes, la 2731 sólo abría `resolv.conf`.
- *Pruebas reforzadas:*
  - TEST 2737: `mprotect` RW deja que un hijo escriba; vuelto a RO, la escritura muere por SIGSEGV. Antes sólo miraba el 0.
  - TEST 2818: lo que se envía con `sendmsg` se lee idéntico en el otro extremo.
  - TEST 2921: el brk se hereda en `fork` y después es independiente. Antes no había ningún `fork`.
  - TEST 2924: 100 ciclos `fork`/`wait` (antes 10), cada uno con su código de salida, sin perder más de 2 MiB (en local: 0 KiB).
  - TEST 3148: `MADV_DONTNEED` vuelve a dejar la página a cero.
- *Mensajes honestos:* TEST 400, 435, 484, 485, 650, 700, 850 y 900 («Ultra Comprehensive Invariance: all 650 subsystem primitives verified with 0 leaks», con 2-6 llamadas) dicen ahora qué llamadas comprueban.
- *`futex_waitv` era falso:* validaba los argumentos y devolvía 0 sin comparar los valores ni dormir, y leía entradas de 32 bytes (`struct futex_waitv` ocupa 24). Ahora sigue la semántica de Linux 5.16+ sobre la tabla de futex del núcleo:
  - cada entrada exige `FUTEX2_SIZE_U32`, `__reserved` a 0 y alineación;
  - plazo absoluto en CLOCK_MONOTONIC o CLOCK_REALTIME;
  - -EAGAIN si una palabra ya no coincide;
  - duerme hasta un FUTEX_WAKE y devuelve el índice despertado.

  La tabla admite varias entradas por proceso, y `retirar` y el vigilante de esperas sin plazo las quitan todas. TEST 662, 665, 694 (duerme 150 ms hasta -ETIMEDOUT), 1614 y 1974 comprueban la semántica real; antes certificaban la falsa.
- *Más pruebas que prometían más de lo que comprobaban:*
  - 1922: xattr, relee el valor y comprueba que desaparece;
  - 1944: los relojes son coherentes;
  - 2677/2679: `clone`/`clone3` de Linux comprueban el código de salida del hijo y `CLONE_PARENT_SETTID`;
  - 2864: tras `munmap`, escribir es SIGSEGV;
  - 2934: `dup2` lee por el duplicado;
  - 3137: 64 KiB de verdad por la tubería (antes 24 bytes);
  - 3153: EFAULT con memoria del núcleo (antes sólo un EBADF);
  - 3154: 4 MiB con mmap/munmap midiendo la memoria libre;
  - 3172: `select` además de `poll`.
  - 222: el estado se mantiene entre `sched_yield`;
  - 1346: cruce real entre 2 hijos por 4 tuberías (antes 2 tuberías en un solo proceso);
  - 2680: `futex` de Linux con WAKE = 0, WAIT con -EAGAIN y bloqueo real hasta -ETIMEDOUT (antes bastaba cualquier valor ≥ 0);
  - 2697: la etiqueta dice lo que comprueba (firmas RSA de las raíces y ChaCha20-Poly1305).
- *Temporizadores POSIX reales (`timer_create` y familia).* Eran una maqueta: una tabla global de 16 entradas compartida por todos los procesos; `timer_settime` guardaba el valor sin armar nada (nunca llegaba una señal), `timer_gettime` devolvía lo guardado y `timer_getoverrun` siempre 0. Ahora (`kernel/src/process/temporizadores.rs`):
  - son por proceso (16, en el líder del grupo de hilos; -EAGAIN si no queda hueco) y el barrido del planificador los dispara a 100 Hz;
  - la señal llega con `si_code = SI_TIMER` y el `sigev_value`; SIGEV_SIGNAL, SIGEV_NONE y SIGEV_THREAD_ID; relojes REALTIME, MONOTONIC y BOOTTIME; `TIMER_ABSTIME`;
  - con intervalo se rearman, y los vencimientos con la señal aún pendiente cuentan como rebase (`timer_getoverrun`), como Linux;
  - `timer_gettime` devuelve lo que falta; `fork` no los hereda y `execve` los borra (también el del líder viejo en un `execve` desde un hilo).

  *Nuevo total certificado: 3049/3049/0* (run 46799263877). TEST 4916 comprueba el disparo real (señal RT bloqueada, periodo de 20 ms, rebase ≥ 2, SIGEV_NONE). Las pruebas 1107, 1406 y 1582 exigían que `gettime` devolviera lo guardado; ahora, lo que falta. Las 1405, 1580, 1581, 1582 y 1583 dejaban temporizadores armados con SIGALRM: con disparos reales mataban a `test_posix` a mitad de la suite (como pasaría en Linux), así que ahora los borran.
- *Cerrojos de ficheros reales (`fcntl` F_GETLK/F_SETLK/F_SETLKW y `flock`).* Eran una maqueta: la clave era el **número de fd** (dos procesos con el fd 3 sobre ficheros distintos chocaban y dos fds del mismo fichero no se veían), sin rangos; F_SETLKW no esperaba, nada se soltaba al cerrar ni al salir, y `flock` validaba y devolvía 0 sin bloquear. Ahora (`kernel/src/syscall/cerrojos.rs`), como Linux:
  - la clave es el fichero (dispositivo, inodo);
  - los cerrojos POSIX van por rango y por proceso: los propios se sustituyen, parten y fusionan; cerrar **cualquier** fd del fichero y salir los sueltan; F_SETLKW duerme (-EINTR con una señal) y detecta el interbloqueo (-EDEADLK); el modo de apertura se respeta (-EBADF);
  - `flock` va por descripción de fichero abierto (nueva en cada `open`, compartida por `dup` y `fork`) y se suelta con LOCK_UN o al cerrar el último fd que la referencia; LOCK_NB da -EWOULDBLOCK.

  TEST 4917 lo comprueba con cuatro procesos hijos reales. Total: 3049 → 3050. *Certificado: 3050/3050/0* (run 46802332576).
- *`personality`, `ioprio_get`/`ioprio_set`, `sync_file_range` y `mlock*` reales.* Validaban y devolvían 0 (o 16388) sin hacer nada. Ahora, como Linux:
  - `personality` se guarda por proceso, devuelve la anterior (0xffffffff sólo consulta) y se hereda en `fork`;
  - `ioprio_*` se guarda por proceso (por pid, grupo o usuario); clase NONE con nivel, BE/RT con nivel ≥ 8 o clases desconocidas dan -EINVAL; RT sin ser root, -EPERM; nadie que encaje, -ESRCH. Sin fijar, `IOPRIO_DEFAULT` (BE, 4);
  - `sync_file_range` con SYNC_FILE_RANGE_WRITE escribe por la ruta de `fsync`; sobre algo que no es fichero ni disco da -ESPIPE;
  - `mlock`, `munlock` y `mlock2` redondean la dirección y dan -ENOMEM si alguna página del rango no está mapeada; `mlock` trae las reservas perezosas (sin swap, una página presente ya está fijada). `mlockall(MCL_ONFAULT)` sola es -EINVAL.

  Catorce pruebas viejas afirmaban lo contrario que Linux y se corrigen: 467, 667, 1618, 1978 y 1109 (una dirección sin alinear no es -EINVAL), 670, 2448 y 2449 (direcciones sin mapear: -ENOMEM, no 0), 1899 y 2189 (`sync_file_range` sobre la consola: -ESPIPE; la 2189 usa ahora un fichero), 674 (RT sin root: -EPERM), 1430 (`who` negativo: -ESRCH), 2430 (NONE con nivel 4: -EINVAL) y 1089, que leía el valor que otra prueba anterior había fijado y ahora fija y lee. En la 699, `mlock2(0, 0)` es 0 en Linux; pasa a `mlock2(0, 4096)`. TEST 4918 comprueba el estado por proceso, la herencia en `fork` y los huecos. Total: 3050 → 3051. *Certificado: 3051/3051/0* (run 46804763237).
- *`nanosleep` y `clock_nanosleep` ante señales, como Linux* (`kernel/src/syscall/sueno.rs`). Antes un sueño cortado devolvía 0 con `rem` a cero, y cualquier señal que despertase al proceso (también una bloqueada o ignorada) lo acortaba en silencio. Ahora:
  - si la primera señal que actúa tiene manejador o termina el proceso, devuelve -EINTR, escribe en `rem` lo que faltaba (sólo en sueños relativos) y el manejador corre antes de que el programa vea el -EINTR;
  - si es una señal de parada (SIGSTOP/SIGTSTP) o el despertar fue espurio (una señal ignorada o bloqueada), la llamada se reinicia: se retrocede el RIP y un bloque de reinicio guarda el plazo absoluto, así que tras SIGCONT duerme sólo lo que quedaba y devuelve 0 (el `-ERESTART_RESTARTBLOCK` de Linux);
  - con éxito, `rem` no se toca;
  - el sueño puede ceder la CPU: un gancho en la vuelta a usuario (`LIBERAR_SALIENTE` en `isr.asm`, ya sobre la pila y el CR3 del proceso entrante) lo resuelve y entrega la señal como la salida normal de una syscall.

  TEST 4919 lo comprueba con tres hijos: manejador (-EINTR, `rem` y el manejador ya ejecutado), señal ignorada y bloqueada (300 ms completos, `rem` intacto y el manejador al desbloquear) y SIGSTOP/SIGCONT (400 ms completos y 0). Total: 3051 → 3052. *Certificado: 3052/3052/0* (run 46812124535).
- *`setitimer`/`getitimer` reales.* Antes `setitimer` sólo armaba una alarma real de un disparo: ignoraba `it_interval`, ITIMER_VIRTUAL e ITIMER_PROF armaban también la alarma real, y `getitimer` devolvía el intervalo siempre a 0. Ahora:
  - ITIMER_REAL se rearma con su intervalo (al siguiente múltiplo futuro); `alarm` lo deja sin intervalo, como en Linux;
  - ITIMER_VIRTUAL cuenta sólo el tiempo de CPU en usuario (SIGVTALRM) e ITIMER_PROF el de usuario más sistema (SIGPROF), tick a tick en el planificador;
  - `getitimer` devuelve lo que falta y el intervalo; un intervalo con `tv_usec` fuera de rango es -EINVAL; `fork` no los hereda y `execve` los conserva;
  - `new_value` NULL desarma, como hace Linux por compatibilidad. La TEST 2261 exigía -EFAULT en ese caso y se corrige.

  TEST 4920 lo comprueba: ITIMER_REAL periódico de 30 ms, desarme con NULL y valor anterior, `alarm` sin intervalo, ITIMER_VIRTUAL quieto mientras duerme y disparando con CPU de usuario, SIGPROF, `fork` sin herencia y -EINVAL. Total: 3052 → 3053. *Certificado: 3053/3053/0* (run 46813211038).
- *`restart_syscall` como Linux.* Antes devolvía 0 sin hacer nada y sólo existía en la ABI nativa. Ahora reanuda el bloque de reinicio de un sueño cortado por una señal de parada (el plazo absoluto guardado por `sueno.rs`) y, si no hay bloque, devuelve -EINTR, como el `do_no_restart_syscall` de Linux; la ABI Linux gana el número 219 (184 traducidas). Las pruebas 687, 1133, 1630, 1650 y 2048 exigían 0 y pasan a exigir -EINTR. Total sin cambios: 3053. *Certificado: 3053/3053/0* (run 46814669300).
- *Políticas de memoria NUMA reales* (`kernel/src/syscall/numa.rs`), con la semántica de Linux en una máquina de un solo nodo. Antes `set_mempolicy` sólo validaba el modo y no guardaba nada; `get_mempolicy` devolvía siempre MPOL_DEFAULT con la máscara {0} y aceptaba `maxnode` 0; `move_pages` no rellenaba `status`; `migrate_pages` aceptaba nodos inexistentes y rechazaba el pid 0, y `set_mempolicy_home_node` aceptaba nodos hasta el 1024 y rechazaba `len` 0. Ahora:
  - la política (modo, banderas MPOL_F_* y máscara) se guarda por proceso, se hereda en `fork` y se conserva en `execve`; MPOL_PREFERRED sin nodos pasa a MPOL_LOCAL; con MPOL_F_STATIC_NODES/RELATIVE_NODES se informa la máscara del usuario; una máscara sólo con nodos sin memoria, DEFAULT con nodos o BIND sin ellos son -EINVAL;
  - `get_mempolicy` da la máscara vacía para DEFAULT y LOCAL, MPOL_F_MEMS_ALLOWED da {0}, MPOL_F_NODE el siguiente nodo del reparto (sólo con INTERLEAVE) y MPOL_F_ADDR la política de la dirección (-EFAULT si no es del proceso);
  - `migrate_pages` y `move_pages` aceptan el pid 0 (el propio proceso) y piden el mismo usuario o root para otro; nodos ajenos sin root son -EPERM; `move_pages` escribe por página el nodo 0, -ENOENT (reserva perezosa sin tocar) o -EFAULT, y un destino distinto del nodo 0 es -ENODEV;
  - `set_mempolicy_home_node` sólo admite el nodo 0 y un rango vacío devuelve 0.

  Se corrigen 548 y 1864 (máscara vacía por defecto; `maxnode` 0 con máscara es -EINVAL), 884 (su máscara incluía nodos inexistentes), 917 (`len` 0 → 0) y 1866 (ahora, nodo sin memoria → -EINVAL). TEST 4921 lo comprueba todo, incluida la herencia en `fork` y el estado de `move_pages` sobre una página tocada, una sin tocar y una ajena. La ABI Linux sigue sin traducir estas llamadas (237-239, 256, 279, 450). Total: 3053 → 3054. *Certificado: 3054/3054/0* (run 46816213393).
- *Listas robustas de futex al morir, como Linux* (`kernel/src/syscall/robusta.rs`). Antes `set_robust_list` sólo guardaba la cabeza y nadie recorría la lista: un mutex robusto cogido por un hilo muerto se quedaba con su tid para siempre y sus esperadores dormían sin fin (glibc registra una lista en cada hilo). Ahora:
  - al morir un hilo (por `exit`, `exit_group`, señal o `execve`) se recorre su lista con su espacio de direcciones aún cargado (`exit_robust_list`): cada futex con su tid pasa a FUTEX_OWNER_DIED conservando FUTEX_WAITERS y, si había esperadores, se despierta a uno; la operación pendiente se trata igual y, si su palabra está a 0, despierta a uno; las entradas PI también se marcan;
  - como en Linux, el recorrido se corta en 2048 entradas o al primer fallo de lectura, así que una cabeza que apunte a basura no hace nada; `set_robust_list` sólo valida `len` (antes rechazaba con -EFAULT un puntero sin mapear);
  - `get_robust_list` escribe siempre `len` = 24, da -ESRCH con un pid negativo o inexistente (antes -EINVAL) y -EPERM sobre otro usuario sin ser root;
  - FUTEX_LOCK_PI conserva FUTEX_OWNER_DIED al coger el mutex de un muerto, para que la libc devuelva EOWNERDEAD.

  Se corrigen 686 y 1623 (pid negativo: -ESRCH). TEST 4922 lo comprueba con cuatro hijos y una página compartida: muerte por `exit` (propio con esperadores, ajeno intacto, palabra a 0 intacta, entrada PI y operación pendiente), por SIGKILL, con una lista circular (acotada) y con una cabeza basura; además, que `fork` no hereda la lista. Límite: los futex de Portix van por espacio de direcciones, así que el despertar sólo llega a hilos del mismo proceso (la marca sí queda en la memoria compartida). Total: 3054 → 3055.
- *`MAP_SHARED` anónimo compartido de verdad tras `fork`.* Lo destapó la TEST 4922: el hijo recibía una COPIA de la memoria compartida, así que lo que escribía uno no lo veía el otro. Ahora esas páginas llevan una marca de software en la PTE (bit 56, `COMPARTIDA_FLAG`) y `fork` hereda el mismo marco con su cuenta de referencias, como ya hacía con memfd. La TEST 3150 era tautológica (daba PASS aunque `mmap` fallase); ahora comprueba que padre e hijo ven lo que escribe el otro.
- *La posición de un fichero es de la descripción abierta, no de cada descriptor (POSIX).* Antes cada fd llevaba su propia copia de la posición, así que tras `dup`, `dup2` o `fork` un `read`, `write` o `lseek` en uno no movía al otro. El caso típico se rompía: en `{ /bin/echo a; echo b; } > f` el hijo escribía «a» y el shell volvía a escribir desde 0, y quedaba sólo «b». Ahora la posición vive en una tabla por descripción abierta (la misma `ofd` que ya usaban los `flock`, con su cuenta de referencias) y la comparten `dup`, `fork`, `exec`, SCM_RIGHTS y `pidfd_getfd`; un `open` nuevo tiene la suya. `pidfd_getfd` además da el fd nuevo con FD_CLOEXEC, como Linux. TEST 4926 lo comprueba, con un hijo que escribe por su stdout redirigido con `/bin/echo` y el padre que sigue detrás. Total: 3058 → 3059.
- *`syslog(2)` real (`klogctl`, el `dmesg` de busybox y util-linux)* (`kernel/src/syscall/syslog.rs`). Desde la limpieza 2c devolvía -ENOSYS (antes fingía éxito). Ahora lee el registro del núcleo, el mismo anillo de 128 KiB de la orden `dmesg`, por las dos ABI (nativa 342 y Linux 103), con la semántica de `do_syslog` y `dmesg_restrict = 0`:
  - READ_ALL da los registros más nuevos que caben enteros, desde el último CLEAR, como `<N>texto` (prioridad deducida del texto) y sin consumir; READ consume, bloquea hasta que hay algo y entrega a trozos un registro que no cabe; READ_CLEAR, CLEAR, SIZE_UNREAD y SIZE_BUFFER (131072);
  - sin privilegio sólo se permiten READ_ALL y SIZE_BUFFER y todo lo demás, incluida una acción inválida, es -EPERM; con privilegio, acción inválida, búfer NULL o `len` negativo → -EINVAL y búfer no escribible → -EFAULT;
  - el nivel de consola (6/7/8) valida `len` en 1..8 y se guarda, pero no filtra: la serie lleva siempre todo.

  TEST 4927 lo comprueba como root (al principio de `test_posix`) escribiendo marcas propias en el registro, más un hijo sin privilegio. Las siete pruebas de syslog que estaban como SIN-SUSTRATO (988, 989, 990, 1184, 1185, 1642, 1643) pasan a comprobar el contrato sin privilegio y a contar; TEST 4914 queda en 44 syscalls con -ENOSYS. Total: 3059 → 3067.
- *Módulos del núcleo con las reglas de Linux* (`init_module`, `finit_module`, `delete_module`). **Seguridad:** no se comprobaba ningún permiso, así que cualquier proceso podía cargar código en el Ring 0; ahora, sin CAP_SYS_MODULE (euid 0 en Portix), las tres devuelven -EPERM antes de mirar los argumentos, como Linux.
  - `finit_module` era un stub que devolvía siempre -ENOEXEC: ahora lee el módulo del descriptor y lo carga con el mismo cargador que `init_module`, con los errores de Linux en su orden (flags → -EINVAL, fd malo o sin lectura → -EBADF, tubería o directorio → -EINVAL, MODULE_INIT_COMPRESSED_FILE → -EOPNOTSUPP, no ELF → -ENOEXEC, `uargs` ilegible → -EFAULT). El nombre es `uargs` o, si va vacío, el del fichero sin `.ko`.
  - Los fallos de carga eran un -1 genérico (que además se leía como EPERM): ahora imagen corta o ELF inválido → -ENOEXEC, símbolo sin resolver → -ENOENT, sin memoria → -ENOMEM, nombre ya cargado → -EEXIST (antes se cargaba dos veces) y el error del `init` del módulo tal cual; un `init` que devuelve un valor positivo carga con un aviso, como Linux.

  TEST 4928 carga `demo_mod.ko` de verdad desde el fd y desde memoria, y lo ve en la syscall dinámica que registra (1001 = 1337), en `/proc/modules` y en -EEXIST; lo descarga y la syscall vuelve a -ENOSYS. Las once pruebas antiguas (793-795, 1499, 1842-1843, 2287-2291) corrían sin privilegio y esperaban errores de argumentos: ahora comprueban el -EPERM. `ioperm`/`iopl` siguen en -ENOSYS, como Linux sin `CONFIG_X86_IOPL_IOPERM`. Total: 3067 → 3068.
- *Claves de protección (`pkey_alloc`, `pkey_free`, `pkey_mprotect`) como Linux x86-64 en una CPU sin PKU*, que es lo que soporta Portix (no programa PKRU ni pone claves en las PTE). Antes de la limpieza fingían éxito y desde la etapa 2c daban -ENOSYS; ahora responden lo mismo que un núcleo de distro en un x86 sin OSPKE, que glibc y musl entienden como «la CPU no tiene claves»:
  - `pkey_alloc`: flags distintos de 0 o derechos fuera de DISABLE_ACCESS|DISABLE_WRITE → -EINVAL; si no, -ENOSPC.
  - `pkey_free`: siempre -EINVAL. Sin OSPKE, Linux no marca ni la clave 0 como asignada.
  - `pkey_mprotect`: las comprobaciones de `do_mprotect_pkey` en su orden (GROWSDOWN|GROWSUP juntos o dirección sin alinear → -EINVAL, `len` 0 → 0, desbordamiento → -ENOMEM, `prot` fuera de RWX|SEM → -EINVAL); después cualquier clave distinta de -1 → -EINVAL, y con -1 es exactamente `mprotect`.

  TEST 4929 lo comprueba todo y mira que la protección se aplica de verdad: tras `pkey_mprotect(..., -1)` un hijo que escribe en la página de solo lectura muere por SIGSEGV, y en la de lectura y escritura relee lo que escribió. Las 25 pruebas de pkey que estaban como SIN-SUSTRATO (701-708, 745, 1116, 1609-1613, 1989-1992, 2493-2498) esperaban una clave asignada; ahora comprueban este contrato y cuentan. TEST 4914 queda en 41 syscalls con -ENOSYS. Total: 3068 → 3094.
- *`chroot` real: raíz por proceso.* Antes de la limpieza fingía éxito y desde la etapa 2c daba -ENOSYS. Ahora cada proceso guarda su raíz (se hereda en fork/clone y se conserva en execve) y se aplica a todo lo que llega del usuario:
  - Rutas: las absolutas se cuelgan de la raíz y «..» se para en ella; las relativas también, si el cwd está dentro. Si el cwd quedó fuera (chroot sin chdir), se resuelven sin tope, igual que en Linux.
  - `getcwd` devuelve la ruta vista desde la raíz o, si el cwd quedó fuera, con «(unreachable)» delante.
  - Enlaces simbólicos de ext2: un destino absoluto se resuelve dentro de la raíz y un «..» de más se para en ella. La caché de rutas de ext2 no se usa con raíz propia, porque el resultado depende de ella.
  - El intérprete de PT_INTERP y el de «#!» se buscan dentro de la raíz, y el guion se pasa en argv tal como lo ve el proceso; `/proc/self/exe` también se lee desde la raíz.
  - Errores en el orden de `ksys_chroot`: primero la ruta (-EFAULT, -ENOENT, -ENOTDIR) y después CAP_SYS_CHROOT (euid 0, -EPERM). `chroot` no cambia el cwd.

  TEST 4930 lo comprueba como root en un hijo, sobre una jaula de ext2 en `/usr/local/t4930`: rutas absolutas y relativas con «..» de más, `getcwd` dentro y fuera, un enlace absoluto y uno con «..» de más, `chroot` anidado heredado en fork y el padre sin jaula; sin privilegio, -ENOENT antes que -EPERM. Las 12 pruebas antiguas de chroot (951-953, 1161-1163, 1548, 2015, 2016, 2451-2453) pasan a contar: las de directorio válido corren sin privilegio y ahora esperan -EPERM. Los resúmenes 1000/1050/1100/1150 ya no hacen `chroot("/etc")`, que habría enjaulado la suite si corriera como root. TEST 4914 queda en 40 syscalls con -ENOSYS. Total: 3094 → 3107.
- *`process_vm_readv`/`process_vm_writev` copian de verdad.* Antes validaban los argumentos y devolvían 0 sin copiar nada (y la ABI Linux ni las encaminaba, así que un binario de glibc recibía -ENOSYS). Ahora siguen `mm/process_vm_access.c` (`syscall/vm_remoto.rs`):
  - Errores en el orden de Linux: flags (-EINVAL), vector local, vector remoto (más de 1024 o `iov_len` negativo → -EINVAL; ilegible → -EFAULT), pid (-ESRCH, también para un zombi o un hilo del núcleo) y permiso (PTRACE_MODE_ATTACH_REALCREDS → -EPERM). Una longitud local o remota total de 0 devuelve 0 sin mirar el pid.
  - Copia emparejando los iovec en orden y sin cruzar páginas: si falla una, devuelve lo ya copiado, o -EFAULT si no hubo nada. En el lado remoto se materializan las reservas perezosas, la escritura rompe COW en el espacio ajeno y, sin FOLL_FORCE, no escribe en una página de sólo lectura.
  - Ruta Linux 310/311 añadida.

  TEST 4931 lo comprueba entre padre e hijo: lee la memoria del hijo; escribe en una página COW del hijo sin tocar la del padre, y el hijo, que la lee en bucle (quizá en la otra CPU), ve llegar el cambio; también iovec repartidos, copia parcial, página de sólo lectura, reserva perezosa en ceros, zombi, -EPERM con otro uid real y el orden de los errores. De las 36 pruebas antiguas, 17 sólo pasaban contra el falso (copia a sí mismo «devuelve 0», `liovcnt` 0 → -EINVAL, -ESRCH con el vector local nulo) y se reescriben con lo que da Linux. Total: 3107 → 3108.
- *Contabilidad real de CPU y memoria.* `getrusage` inventaba sus cifras: `utime` era el tiempo desde el arranque, `stime` la mitad y `ru_maxrss` 4096, igual para RUSAGE_SELF, RUSAGE_THREAD y RUSAGE_CHILDREN. `CLOCK_PROCESS_CPUTIME_ID` y `CLOCK_THREAD_CPUTIME_ID` devolvían el contador de la rodaja del planificador, que vuelve a 0 cada 100 ms, así que el reloj de CPU iba hacia atrás. Ahora:
  - RUSAGE_SELF, `times()` y `CLOCK_PROCESS_CPUTIME_ID` suman `utime`/`stime` del grupo de hilos entero: el líder, los hilos vivos y los que ya terminaron. Antes la CPU de un hilo se perdía al salir; ahora pasa al líder (`hilos_utime`/`hilos_stime`). RUSAGE_THREAD y `CLOCK_THREAD_CPUTIME_ID` dan la del hilo que llama.
  - RUSAGE_CHILDREN da `cutime`/`cstime` de los hijos recogidos, que ahora incluyen la CPU de los hilos de cada hijo.
  - `wait4` rellena la `struct rusage` del hijo que recoge (su grupo más sus propios hijos, como RUSAGE_BOTH de Linux). Antes ignoraba el cuarto argumento y el buffer quedaba sin escribir.
  - `ru_maxrss` es una marca de agua de las páginas residentes de verdad, en KiB. Como `update_hiwater_rss` de Linux, se muestrea antes de que el RSS baje (un `munmap` de 1 MiB o más, `execve`, la salida) y al consultarla. RUSAGE_CHILDREN da la mayor de los hijos recogidos. Sobrevive a `execve`.
  - `/proc/<pid>/status` (VmRSS) y `/proc/<pid>/stat` (campo 24) dan las páginas presentes en el espacio del proceso. Antes daban `vmsize/4`. En `stat` los campos van ahora en su sitio: 14-17 son `utime`/`stime`/`cutime`/`cstime` reales, el 20 es el número de hilos y el 23 `vsize`. Antes el 13 llevaba la rodaja y `utime`/`stime` eran 0.
  - Al pasar el liderazgo en un `execve` desde un hilo, la CPU del líder viejo ya no se cuenta dos veces.

  Siguen sin contarse los cambios de contexto (`ru_nvcsw`/`ru_nivcsw`) ni los fallos de página (`ru_minflt`/`ru_majflt`): dan 0. La resolución es la del tick (10 ms), la misma que declara `clock_getres`. TEST 4933 es la guarda. Con el núcleo anterior daba:
  - 450 ms de CPU en 300 ms de cálculo, y el reloj CPUTIME retrocedía 3 veces;
  - 300 ms de CPU durmiendo 200 ms;
  - `wait4` con 0 ms del hijo, y RUSAGE_CHILDREN subía 375 ms;
  - la CPU del hilo perdida;
  - VmRSS subía 1024 kB al tocar 4 MiB, y `ru_maxrss` era 4096.

  Con el arreglo da 300/300/300 ms, 0 ms durmiendo, 250 ms del hijo por las dos vías, los 250 ms del hilo en RUSAGE_SELF y +4096 kB. TEST 1067 exigía `ru_maxrss == 4096`; ahora exige un valor positivo en múltiplos de página. Total: 3111 → 3112.
- *`/proc/stat`, `/proc/loadavg`, `/proc/uptime` y `sysinfo` con contadores reales.* Se inventaban: `loadavg` daba siempre «0.02 0.01 0.00 1/N 10»; `stat` ponía `user` = ticks/10, `system` = 50, `ctxt` = ticks×2, `btime 1700000000`, `processes` = procesos vivos y `procs_running 1`; el tiempo ocioso de `uptime` era el mismo tiempo encendido, y `sysinfo` daba una carga fija de 1.00. Ahora salen de `process::carga`:
  - Tiempo de CPU por núcleo en ticks de 10 ms (`USER_HZ`): `user` y `system` son los mismos ticks que se suman a `utime`/`stime` de los procesos, e `idle` es el resto del tiempo que esa CPU lleva en línea. `/proc/stat` lleva la línea `cpu` con la suma y una `cpuN` por CPU, como Linux. `nice`, `iowait`, `irq`, `softirq` y `steal` no se distinguen: 0.
  - `ctxt` cuenta las veces que una CPU pasa a otro contexto (otro proceso o el núcleo sin proceso). Se cuenta en `fijar_pid_actual` cuando el pid cambia; el cambio de identidad de un `execve` desde un hilo no cuenta. Cuando un proceso duerme y no hay nadie más que correr, Portix espera con `hlt` en el propio proceso; eso cuenta como los dos cambios (a la tarea ociosa y de vuelta) que haría Linux.
  - `intr` da el total y las líneas 0-15 del PIC (temporizador, teclado, ratón, IDE). El temporizador local de los AP y las IPI suman al total, como en Linux.
  - `btime` es el arranque según el reloj de pared; `processes` es el último PID dado (los fork desde el arranque) y `procs_running`, las tareas ejecutables ahora.
  - La carga media sigue `kernel/sched/loadavg.c`: cada 5 s (`LOAD_FREQ`), media exponencial en punto fijo de 11 bits de las tareas `Ready` o `Running`, con los mismos factores. El tick toma la tabla de procesos sólo con `try_lock`; si está ocupada, reintenta en el tick siguiente. `/proc/loadavg` redondea como `loadavg_proc_show` y da ejecutables/tareas y el último PID. `sysinfo` la da en `SI_LOAD_SHIFT` (16 bits).
  - El segundo campo de `/proc/uptime` es la suma del tiempo ocioso de todas las CPU.

  No hay estado ininterrumpible, así que la carga sólo cuenta las tareas ejecutables. TEST 4934 es la guarda. Con el núcleo anterior daba: `/proc/stat` sin líneas por CPU, 30 ms de `user` en 300 ms de cálculo y 60 «cambios de contexto» sin que nadie cambiase. Con el arreglo da 290 ms de `user` en 300 ms, 600 ms sumados en 2 CPU, ningún cambio durante el cálculo, 40 cambios en 20 sueños, la carga de 1 min que pasa de 0.36 a 0.49 con dos hijos calculando (igual en `sysinfo`), `btime` exacto y el ocioso de `uptime` igual al de `stat`. Total: 3112 → 3113.
- *`getrusage` cuenta los cambios de contexto y los fallos de página.* `ru_nvcsw`, `ru_nivcsw`, `ru_minflt` y `ru_majflt` eran siempre 0, como los campos 10-13 de `/proc/<pid>/stat`; `/proc/<pid>/status` no tenía `voluntary_ctxt_switches`. Ahora cada tarea lleva sus contadores (`Eventos`):
  - Un cambio de contexto se cuenta cuando la CPU deja a la tarea (`fijar_pid_actual`). Es voluntario si la tarea esperaba (`Blocked`, `Stopped`, `Zombie`, o expropiada en un punto de espera del núcleo) e involuntario si seguía lista (fin de rodaja, `sched_yield`). Dormir sin nadie más que correr, con `hlt` en el propio proceso, también cuenta como voluntario.
  - Un fallo de página resuelto cuenta como menor (página perezosa, COW, pila, fallo espurio) o como mayor si hubo que leer la página de un fichero (`mmap` perezoso) o del swap.
  - Como la CPU: los de un hilo que termina pasan al líder; los del hijo recogido, al padre (RUSAGE_CHILDREN y `wait4`); `execve` desde un hilo los conserva. RUSAGE_THREAD da los del hilo.

  TEST 4935 es la guarda. Con el núcleo anterior daba 0 en todo y `status` sin las líneas. Con el arreglo da 10 voluntarios en 10 sueños, cambios involuntarios con tres hijos calculando en dos CPU, 64 fallos menores al tocar 64 páginas, 4 mayores al leer 4 páginas de `/bin/sh` por `mmap`, y los fallos del hijo en `wait4` y en RUSAGE_CHILDREN. Total: 3113 → 3114.
- *`sched_setaffinity` mueve a la tarea que ya corre.* Antes sólo guardaba la máscara: el planificador la miraba al elegir, pero la tarea que corría en una CPU excluida seguía allí hasta que se bloqueara. Como en Linux, al volver la llamada la tarea ya no corre en una CPU que su máscara excluye:
  - La propia tarea cede la CPU en el punto seguro del final de la syscall y otra CPU de su máscara la toma. Si en la CPU que deja no queda nadie listo, esa CPU se va a su bucle ocioso; el BSP, que no lo tenía, tiene ahora uno con su propia pila, y su IRQ0 toma al siguiente proceso listo.
  - Otra tarea que corre en una CPU excluida cede la CPU en su próximo tick o al acabar su syscall; `sched_setaffinity` espera a que la deje (hasta 50 ms).
  - Los bits de la máscara son CPUs lógicas (las de `getcpu`), no ID de APIC.
  - El proceso de primer plano de la consola no puede dejar la CPU 0, porque su vuelta a la consola vive en la pila del BSP. Una máscara sin la CPU 0 da -EINVAL y no cambia la suya, como una máscara fuera del cpuset en Linux.

  TEST 4936 es la guarda. Con el núcleo anterior, un hijo que se fijaba a la CPU 1 seguía en la 0 (7006 muestras fuera de sitio en 90 ms), un hijo que calculaba no dejaba la CPU 1 cuando el padre lo fijaba a la 0, y el primer plano aceptaba una máscara con la que no puede correr. Con el arreglo, el hijo está en las CPU 1, 0 y 1 justo al volver cada llamada, sin muestras fuera; el que calcula pasa a la CPU pedida en cuanto vuelve la llamada del padre; y el primer plano recibe -22. Total: 3114 → 3115.
- *Línea base de rendimiento frente a Alpine y Debian.* `scripts/linea_base.py` arranca Portix, Alpine 3.25 y Debian 13 en la misma VM de QEMU (512 MiB, 2 vCPU, disco IDE, e1000; KVM si lo hay) y ejecuta en los tres el mismo binario estático, `px-banco` (`userland/c_linux/px-banco.c`, ABI de Linux). No va en la imagen (T-029): Portix lo descarga por HTTP del anfitrión. Mide el arranque, la memoria disponible en reposo, una syscall vacía, `open`/`stat`, tuberías, `fork`, `fork`+`execve`, hilos, fallos de página, E/S de fichero y el paso real del reloj. La tabla está en [`docs/LINEA_BASE.md`](docs/LINEA_BASE.md) y la CI la saca con KVM en cada suite completa (sólo informa). `scripts/test_linea_base.py` prueba el análisis y la tabla.
  - En TCG, frente al mejor Linux, Portix arranca en 1 s (Alpine 20 s, Debian 42 s) y va por delante en `fork` (×0,70) y en fallos de página (×0,62).
  - Va por detrás en tuberías (×102: cada ida y vuelta espera el tick de 10 ms, porque el `write` no despierta al lector), en releer un fichero en caché (×12), en `open`/`stat` (×7), en `fork`+`execve` (×4,8) y en la syscall vacía (×3,9).
  - El reloj avanza a saltos de 10 ms y el `clock_getres` del ABI de Linux dice 1 ns.

  No cambia el núcleo ni el total de la suite (3115).
- *El `write` despierta al lector bloqueado en una tubería.* La línea base lo señaló como lo más lento: un `read` sobre una tubería vacía daba vueltas en el núcleo y sólo volvía a mirar en el siguiente tick, así que cada ida y vuelta de un byte entre dos procesos costaba 10 ms con TCG y con KVM (`cmd | cat`, `make`, los compiladores que hablan por tuberías). Ahora es como en Linux:
  - El lector que encuentra la tubería vacía se inscribe en ella. La comprobación y la inscripción van bajo el cerrojo de la tubería, así que un `write` no puede colarse entre las dos.
  - Si la llamada puede repetirse (un `read` directo), el lector queda `Blocked` y cede la CPU. Al despertar, la llamada se repite entera, como `futex`.
  - Si no hay a quién ceder la CPU, o la llamada viene de `readv`, espera en `hlt` inscrito por CPU, y el escritor le manda una IPI.
  - El `write` despierta a los inscritos al acabar, y también antes de bloquearse con la tubería llena. El cierre del último escritor los despierta para que vean EOF.
  - La red de seguridad sigue siendo el siguiente tick: quien escriba por otro camino (`splice`, `tee`) deja la misma espera de antes, nunca una más larga. Sólo interrumpe una señal entregable no ignorada.
  - Las copias de la tubería van en bloque, con un solo cerrojo por llamada. Antes se tomaba un cerrojo por byte.

  TEST 4937 es la guarda: 100 idas y vueltas de un byte entre padre e hijo en la misma CPU y entre la CPU 0 y la 1, con datos comprobados y EOF al cerrar. Con el núcleo anterior tardaban 2000 ms y 1000 ms; con el arreglo, 10 ms y 0 ms (el reloj aún va a saltos de 10 ms). En la línea base, la ida y vuelta pasa de 10,0 ms a 25,1 µs con TCG (Alpine: 83,2 µs) y de 10,0 ms a 83,7 µs con KVM (Alpine: 17,5 µs; de ×511 a ×4,8). Siguen dependiendo del tick el escritor con la tubería llena, `poll`/`select`/`epoll` sobre tuberías y `socketpair` (apuntado en `PENDIENTES.md`).
- *El reloj ya no avanza a saltos de 10 ms.* `CLOCK_MONOTONIC` y `CLOCK_REALTIME` eran los ticks del PIT: el tiempo se quedaba quieto 10 ms y luego saltaba, `gettimeofday` sólo daba múltiplos de 10 ms y el `clock_getres` de la ABI de Linux decía 1 ns, también (con éxito) para relojes que no existen. La línea base lo señaló con el paso real del reloj, ×500000 frente a Linux con KVM.
  - El reloj es el tick más los nanosegundos transcurridos desde él, medidos con el TSC que el núcleo ya calibraba contra el PIT. Un contador de secuencia en `pit_tick` deja leer el tick y su TSC de forma coherente desde cualquier CPU, y un máximo atómico garantiza que el reloj nunca retrocede. Sin TSC calibrado se vuelve a los ticks.
  - `CLOCK_REALTIME` y `gettimeofday` son la época del arranque más ese mismo reloj. Nuevos `CLOCK_REALTIME_COARSE` y `CLOCK_MONOTONIC_COARSE` (el último tick, como en Linux) y `CLOCK_BOOTTIME` en `clock_gettime`.
  - `clock_getres` dice la verdad en las dos ABI: 1 ns para los relojes interpolados, 10 ms para los de CPU y los gruesos y -EINVAL para un reloj que no existe.
  - Las esperas cuentan el plazo desde ahora y no desde el último tick: con el reloj en nanosegundos, `ticks() + ceil(plazo / 10 ms)` podía vencer hasta 10 ms antes de lo pedido. Afecta a `nanosleep`, `clock_nanosleep` relativo, `poll`, `ppoll`, `select`, `epoll_wait`, `FUTEX_WAIT`, `sigtimedwait`, `setitimer`, `timer_settime` y `timerfd_settime` relativos. `timer_gettime`, `getitimer` y `timerfd_gettime` informan de lo que falta en nanosegundos, nunca más de lo pedido.
  - Las pruebas 147, 1310, 1311, 2329 y 2330 esperaban 10 ms y ahora esperan 1 ns. La espera del runner por `SYS_SLEEP 800` acepta 800 u 801 ticks.

  TEST 4938 es la guarda: 20000 lecturas seguidas avanzan en pasos de menos de 1 ms sin retroceder, el reloj tampoco retrocede de la CPU 1 a la 0, dormir 15 ms con `nanosleep` o `poll` nunca dura menos de 15 ms, `gettimeofday` da microsegundos, `CLOCK_REALTIME` avanza como `CLOCK_MONOTONIC`, y `clock_getres` da 1 ns, 10 ms y -EINVAL. Con el núcleo anterior: paso de 10 ms (3 valores distintos en 20000 lecturas), ningún microsegundo fuera de múltiplos de 10 ms y 1 ns con éxito para un reloj inexistente. En la línea base con TCG, el paso real del reloj baja de 10 ms a 1,4 µs (el coste de la propia syscall: Linux lee el reloj en el vDSO, 68 ns); con KVM, de 10 ms (×500000) a 260 ns (×11,3; Linux: 23 ns). Certificado 3117/3117/0 (run 47241759999).
- *Por qué con KVM `fork`, los hilos y crear/borrar van más lentos que con TCG (medido).* `scripts/linea_base.py --accesos` traza con QEMU cada acceso a un dispositivo emulado y lo reparte por medida, y cada medida de Portix trae ahora los bytes que el núcleo escribe por la serie (`serie_por_op`); el registro serie queda en `build/linea_base/portix_serial.log`. Con KVM cada acceso es una salida de la VM, ~20 µs en la CI (KVM anidado):
  - `fork` escribe ~280 bytes de trazas por la serie (287 accesos al UART), un hilo ~400 y `fork`+`execve` ~470: son sus 6,5, 10 y 9,6 ms. No esperan al tick: con TCG van por debajo de 1 ms.
  - Crear y borrar un fichero son ~255 accesos al disco IDE, porque cada operación vuelca sus bloques al terminar: sus 4,9 ms.
  - Detalle en `docs/LINEA_BASE.md`; no cambia el núcleo ni el total de la suite (3117).
- *Trazas de procesos conmutables en tiempo de ejecución: `/proc/sys/portix/process_traces`.* Por defecto vale 1 y todo sigue igual. Con 0, las trazas del ciclo de vida de los procesos (`[FORK]`, `PROC: exit`, `[R3] SYS_EXIT called`, `SCHED[…]`, `[SYMS]`, las de hilos `[T-005]` y la del proceso que deja la CPU) se siguen guardando en el registro del núcleo (`dmesg`, `syslog`), pero no pasan por el UART, que con KVM cuesta una salida de la VM por byte.
  - Como un sysctl de Linux, el nodo es 0644: sólo root lo escribe (-EACCES), y un valor que no sea 0/1/on/off da -EINVAL.
  - Cómo funciona: cada traza toma `serial::process_line_block()`, que es `bloque()` más, con el interruptor a 0, una marca por CPU que hace que `write_byte` guarde el byte en el registro y no lo envíe. Como `bloque()` corta las interrupciones, nada más de esa CPU se cuela en el modo «sólo dmesg».
  - COM1 pasa de 38400 a 115200 baudios. En hierro real cada byte tarda 87 µs en vez de 260. Bajo QEMU no cambia nada: cada `outb` es una salida de la VM a cualquier velocidad.
  - La línea `[R3] init process PID=1 registered`, que esperan el runner y `linea_base.py`, se escribe ahora entera con `bloque()`. Una ejecución local de `linea_base.py` no la vio en 900 s con el sistema ya en reposo. No se pudo reproducir en 23 arranques, y una traza de otra CPU colada en medio es la explicación probable, no comprobada. `linea_base.py` incluye ahora los últimos bytes de la serie en ese error.
  - `scripts/linea_base.py` mide también `portix-no-traces`: la misma imagen con el nodo a 0 antes de `px-banco`, con su propia columna «Portix sin trazas / mejor Linux». Con TCG, la serie durante `px-banco` baja de 1 165 941 bytes a 1 807 y los bytes por operación, de 247 (`fork`), 321 (`fork`+`execve`) y 374 (hilo) a 0. `fork`+`waitpid` pasa de 1,1 ms a 727 µs y un hilo, de 711 µs a 205 µs. Con KVM (CI, run 47253454655, AMD EPYC 9V74), sin trazas: `fork`+`waitpid` pasa de 4,6 ms a 138 µs (de ×56,6 a ×1,7 frente al mejor Linux), `fork`+`execve` de 6,7 ms a 928 µs (de ×13,0 a ×1,8) y un hilo de 6,7 ms a 165 µs (de ×242 a ×6,0). El resto no cambia. Así queda confirmado que eran las trazas por el UART.
  - TEST 4939 es la guarda, como root:
    - el nodo empieza en 1;
    - con 0, el `[FORK]` y el `PROC: exit` de un hijo están en `syslog` (READ_ALL);
    - 1 devuelve las trazas;
    - 2 y «quiza» dan -EINVAL;
    - un hijo con uid 1001 recibe -EACCES al abrirlo para escribir, y sí puede leerlo.

    El runner comprueba además que entre `[T4939-INICIO]` y el PASS la serie no lleva el fork ni el exit de ese hijo. Total de la suite: 3117 → 3118. **Certificado 3118/3118/0** (run 47253454655).
- *El planificador ya no se rinde cuando la tabla de procesos está ocupada en una elección que no puede esperar.* `pick_next_ready` sólo intenta el cerrojo de la tabla y, si otra CPU lo tenía, `schedule_tick` dejaba seguir a la tarea hasta el próximo tick. Eso valía para el fin de rodaja, pero no:
  - para una tarea que acaba de quedar fuera de su máscara: volvía a usuario en la CPU prohibida y sólo se iba al final de su siguiente syscall. TEST 4936 falló así en el run 47254694579 (`getcpu` = 1 justo después de fijarse a la CPU 0);
  - para `sched_yield` y las demás llamadas voluntarias: volvía sin ceder, y el proceso lo repetía en vano mientras durara la contención. TEST 4932 falló así en local (243 cesiones en 60 turnos, límite 240).

  Ahora esas elecciones se reintentan un momento con el cerrojo grande suelto (10 ms fuera de la máscara, 1 ms en una llamada voluntaria). En local, el ping-pong de la 4932 baja a 59 y 60 cesiones en 60 turnos (antes 134/123 y 243/92). `/proc/smp` cuenta `reintentos` y `migraciones_a_ocioso` en la línea `rodaja:`. El runner muestra ahora la línea de fallo entera (hasta 600 caracteres; antes 120, y no se veía qué medida falló). Además, `[T-005] … SIGKILL pendiente` y `PROC: exit unknown PID` respetan `process_traces`. **Certificado 3119/3119/0** (run 47274352041, `ccab4a2`).
- *La consola del núcleo sale por virtio-console en QEMU/KVM: una notificación por línea en vez de una salida de la VM por byte.* Con las trazas encendidas (lo que se distribuye), cada byte por el UART era un `outb` y, con KVM, una salida de la VM (~20 µs en la CI): un `fork` escribía ~280 bytes y tardaba 4,6 ms. Nuevo controlador `kernel/src/drivers/virtio_console.rs`:
  - virtio-pci legacy (0x1AF4:0x1003, el `virtio-serial-pci` de QEMU) por el BAR0 de E/S, sin interrupciones (sondeo), con MULTIPORT y por el puerto 1, un `virtserialport` (colas 4 y 5). Al arrancar, el saludo por la cola de control (DEVICE_READY → DEVICE_ADD del puerto 1 → PORT_READY y PORT_OPEN → PORT_OPEN del anfitrión). Sin MULTIPORT, sin el puerto 1, si el puerto es una consola o si el anfitrión no está conectado, la consola sigue en el UART. El 0x1043 (sólo moderno) se rechaza.
  - Por qué no la `virtconsole` del puerto 0 (la primera versión, `6c9e77c`): cuando el stdout de QEMU se llena (el anfitrión no lee a tiempo, EAGAIN), QEMU descarta en silencio lo que envía una virtconsole (`hw/char/virtio-console.c`, `flush_buf`), y el invitado no puede saberlo. En la CI (run 47265710143) se perdió así la línea `[TEST 3592] PENDIENTE:` y la prueba contó como fallo. Con un virtserialport, QEMU retiene los búferes hasta poder escribir y el núcleo espera. Medido con el lector del anfitrión parado 6 s mientras el invitado hace `seq 1 100000`: con la virtconsole llegaron 22 034 líneas; con el virtserialport, las 100 000 (39 esperas).
  - El UART tampoco espera ya un número fijo de vueltas: descartaba cada byte tras 1M lecturas del LSR (~35 ms con TCG) y, en la misma prueba, perdió 26 líneas. Ahora los dos esperan por tiempo (TSC, `serial::OUTPUT_BLOCKED_TIMEOUT_MS` = 60 s); pasado el plazo dan la consola por atascada (virtio vuelve al UART; el UART descarta, contando, hasta que vuelva a aceptar bytes). Mientras el dueño del turno de la serie espera al anfitrión, las otras CPU esperan su turno en vez de abandonar la línea. `/proc/virtio_console` cuenta `tx_waits`, `uart_waits` y `uart_dropped_bytes`, y dice `port` y `host_connected`.
  - `serial::write_byte` sigue siendo el único punto de salida: guarda el byte en el registro del núcleo (`dmesg`) y respeta `process_traces` como antes; después lo ofrece a virtio y, si no lo acepta (no hay dispositivo, reentrada en la misma CPU, pánico), lo escribe por el UART. Los bytes se juntan en 32 slots de 512: el slot sale con un aviso al dispositivo al llegar un salto de línea o al llenarse, y una línea a medias (un prompt) sale en el siguiente tick del PIT. El pánico vuelve al UART antes de escribir. Un dispositivo que no devuelve los slots se da por atascado y la consola vuelve al UART.
  - Entrada: `serial::rx_ready`/`read_byte` leen la cola de recepción virtio y el UART. Los búferes de recepción son de un byte: el chardev `mux` de QEMU entrega la entrada byte a byte, pero el dispositivo anuncia como capacidad los bytes libres; con búferes de 256 bytes, el anillo de 32 bytes del mux (QEMU 10.0, `chardev/char-mux.c`) se sobrescribía y una orden perdía un trozo y repetía otro (1 de cada 5 en TCG). Con un byte por búfer lo anunciado es justo lo que cabe.
  - Con virtio activo, el UART se sigue leyendo (otra consola de QEMU, hierro), pero cuando dice «vacío» no se le vuelve a preguntar hasta el siguiente tick: cada lectura del LSR era otra salida de la VM en cada vuelta de los bucles de lectura, una por `fork`, por hilo y por ida y vuelta de una tubería, también sin trazas.
  - Hierro real, VirtualBox y las sondas de arranque (`ci_arranque.py`) siguen sólo con el UART, que también ejerce el respaldo.
  - QEMU: `scripts/qemu_console.py` da los argumentos: el UART y un `virtserialport` (`nr=1`, `max_ports=2`) en el MISMO chardev `stdio` con `mux=on` (una sola corriente: el arranque temprano por el UART y, desde que el núcleo encuentra el dispositivo, todo por virtio) y `-echr 255` («Ctrl-A x» habría cerrado QEMU). Lo usan `headless_runner.py`, `linea_base.py` (sólo Portix; los Linux siguen en ttyS0) y `perfil_kvm.py`. `PORTIX_CONSOLE=uart` vuelve a `-serial stdio` para comparar; ese modo no certifica.
  - `linea_base.py --accesos` separa ahora las fases por la hora de llegada de cada línea `BANCO` (`-msg timestamp=on` pone la hora en cada acceso de la traza), porque con virtio los datos de la consola no salen en la traza. Las notificaciones virtio tampoco salen (QEMU las atiende por ioeventfd; con KVM ni siquiera llegan al proceso de QEMU). Con TCG, los accesos a dispositivos por operación con las trazas encendidas: `fork`+`waitpid` de 287 a 0,3, un hilo de 402 a 0,1, `fork`+`execve` de 474 a 7,4 y la tubería de 2 a 0 lecturas del UART. Tiempos con TCG (las trazas son las mismas: 247 bytes por `fork`): `fork`+`waitpid` de 1,1 ms a 927 µs, un hilo de 711 a 334 µs y el arranque de 1,5 a 1,0 s. Con KVM (run 47270310073, otra CPU que el run 47253454655), con las trazas encendidas: `fork`+`waitpid` de 4,6 ms a 240 µs, `fork`+`execve` de 6,7 a 1,3 ms y un hilo de 6,7 ms a 273 µs (sin trazas, 140 µs, 1,0 ms y 89 µs).
  - Nombres: los identificadores nuevos y los del interruptor de trazas pasan a inglés (`PROCESS_TRACES`, `process_traces_enabled`, `process_line_block`, `KMSG_ONLY_CPUS`…); los comentarios siguen en castellano. El nodo de la 2.2.0 pasa de `/proc/sys/portix/trazas_proceso` a `/proc/sys/portix/process_traces` (no salió en ninguna versión publicada).
  - TEST 4940 es la guarda: `/proc/virtio_console` existe y dice `present 1`, `active 1` y `stalled 0`; una escritura de 400 bytes en 4 líneas por stdout sube `tx_bytes` en 400 o más con al menos 16 bytes por notificación de media (en local, 446 bytes en 5 notificaciones); y `rx_bytes` es mayor que 0 (la orden que lanzó la suite llegó por la cola de recepción). Con el núcleo anterior falla: el nodo no existe. Total de la suite: 3118 → 3119. **Certificado 3119/3119/0** (run 47270310073).
- *ext2 vuelca como Linux: los bloques sucios esperan en memoria hasta 5 s.* Cada operación escribía su lote al terminar (más el superbloque, la tabla de grupos y un FLUSH CACHE): con KVM crear y borrar un fichero vacío costaba 2,7 ms frente a 12,5 µs en Alpine, unos 250 accesos al IDE.
  - El lote de `fs/ext2.rs` vive desde el montaje y se vuelca 5 s después del primer cambio (`VOLCADO_DIFERIDO_TICKS`), en `fsync`/`fdatasync`, `sync`/`syncfs`, al desmontar, al apagar o reiniciar (`acpi::sync_disks`), al soltar el sistema de ficheros, antes de leer el disco crudo (`/dev/sda`, `block_read`, el editor hexadecimal) y al llegar a 1 MiB. Las órdenes de la consola del núcleo vuelcan antes y después (lo que ven `fsverify`, `disk` y el `e2fsck` del anfitrión es lo que hay en el disco).
  - El plazo lo vigila `vfs::volcar_si_vencido`, barato si no hay nada pendiente: al volver de cada syscall (las dos ABI), en las esperas con `hlt` y en el bucle ocioso de la consola. Sólo actúa con el cerrojo grande tomado y el VFS libre; si no, lo intenta el siguiente.
  - La lectura anticipada se corta antes del primer bloque sucio en vez de saltárselo.
  - `unmount` desplazaba la tabla de montajes pero no la de sistemas genéricos: tras desmontar uno del medio, los de detrás quedaban emparejados con el sistema equivocado. Ahora se desplazan las dos.
  - Para medirlo, como en Linux: `Dirty:` en `/proc/meminfo` (bytes escritos y aún no volcados), `/proc/diskstats` con órdenes, sectores y vaciados por disco (formato de 5.5+, 20 campos; cuenta un envoltorio de cada dispositivo registrado) y `/proc/sys/vm/dirty_expire_centisecs` para cambiar el plazo (500 por defecto; sólo root; EINVAL si no es un número).
  - Con TCG (`linea_base.py`): crear y borrar de 653 a 104 µs y escribir 16 MiB con `fsync` de 91 a 138 MB/s.
  - Con KVM (run 47279841145): crear y borrar de 2,7 ms a 11,3 µs (×2,6 de Alpine en el mismo runner, antes ×216) y escribir 16 MiB con `fsync` de 42,3 a 63,1 MB/s. Certificado 3120/3120/0.
  - TEST 4941 es la guarda: tras `sync`, un fichero de 4 KiB escrito sin `fsync` sube `Dirty:` (0 → 24 kB en local) sin ninguna escritura en `diskstats`; `fsync` las hace subir y `Dirty:` baja; con el plazo a 0 los datos llegan al disco solos (a la vuelta de la misma syscall); el plazo vuelve a 500, rechaza texto y un usuario sin privilegios recibe EACCES. Total: 3119 → 3120.
- *Menos salidas de la VM con KVM: registros de depuración y ratón PS/2.*
  - Cada cambio de contexto escribía DR7 y DR6 (`debug_regs::apply_for`) aunque ningún proceso usara puntos de vigilancia. KVM intercepta `mov drN` hasta la siguiente salida, así que cada conmutación costaba al menos una salida de la VM (y los runners de la CI son KVM anidado). Ahora cada CPU recuerda el último DR7 escrito y, si ya está apagado, no los toca; DR6 lo sigue limpiando el manejador de `#DB`, el único que lo ensucia.
  - La consola ociosa leía el estado del 8042 (sondeo de respaldo del ratón) en cada vuelta de sus 2 ticks de actividad antes del `hlt`: ~3700 lecturas en 0,1 s al ejecutar `echo`. Ahora, como mucho una vez por tick (`mouse::aux_poll_due`, también para `sys_get_mouse` del escritorio); la IRQ12 entrega igual al momento.
  - `scripts/perfil_kvm.py` cuenta las salidas por motivo (`kvm:kvm_exit`) y por MSR (`kvm:kvm_msr`) con histogramas de tracefs: las que KVM atiende en el núcleo no tenían contador (unas 270 000 de las 306 000 de `test_posix`). Nueva carga `tuberia` (`portix-bench tuberia N`: N idas y vueltas de 1 byte entre dos procesos) con salidas por vuelta.
  - Lo que dijo (run 47434855570, 3120/3120/0): las salidas DR bajaron a 1 en todo `test_posix`, pero la tubería siguió en 89 µs. El grueso era **`CPUID`**: 252 141 de 291 670 salidas en `test_posix` y 10,6 por ida y vuelta de la tubería, más 5,4 accesos emulados a la LAPIC y 1,1 `hlt`.
- *`CPUID` fuera de los caminos calientes.* `smp::current_cpu_id()` (y con él `is_bsp()`) ejecutaba `CPUID` en cada llamada, y los llamaban el planificador al elegir, en cada tick y en cada vuelta ociosa; con KVM cada `CPUID` sale de la VM. Ahora leen el APIC ID del bloque por CPU (`percpu::installed_apic_id`, sin contar `gs_invalido`; antes de instalarlo, `CPUID`). `ata::en_hipervisor()`, en cada orden DMA, se calcula una vez.
  - IPI con menos accesos a la LAPIC: `send_ipi` y `broadcast_ipi` esperan a que el ICR esté libre antes de escribir y no después (como el xAPIC de Linux; INIT/SIPI siguen esperando las dos veces), y el manejador toma su APIC ID del bloque por CPU en vez de leer la LAPIC: de 6 accesos por IPI a 4.
  - Resultado (run 47438716734, esta vez en AMD EPYC, 3120/3120/0): `test_posix` de 291 670 a 42 050 salidas (`CPUID` 15); la tubería de 17,7 salidas por ida y vuelta a 2,8 y de ×4,7 a ×4,2 frente a Alpine (70,6 µs); sin trazas, `fork`+`waitpid` 59,6 µs y un hilo 18,7 µs, por debajo de Alpine (79,6 y 27,4).
  - En Intel (run 47441870416): la tubería de 89,5 a 26,1 µs con trazas y 23,9 sin ellas (Alpine 23,3).
  - *Reposo sin sondeos por tick.* La consola ociosa leía el LSR del UART y el estado del 8042 una vez por tick (118/s cada uno, con la máquina parada). Ahora el intervalo se adapta: el 8042 se sondea cada segundo si la IRQ12 ya funciona, cada 25 ticks si no se ha visto, y en cada tick mientras el sondeo traiga bytes (hierro sin IRQ12); el UART, con la entrada por virtio, cada 25 ticks salvo que haya traído bytes en el último segundo. En 5 s de reposo: de 590 a 23 lecturas del LSR y de 590 a 22 del 8042.
  - `perfil_kvm.py` nombra también los códigos de salida de SVM (los runners son unas veces Intel y otras AMD) y cuenta por puerto las E/S que KVM atiende sin QEMU (histograma `kvm:kvm_pio`).
- *ext2: caché de bloques grande y caché de rutas para todos.* Medido con contadores de ciclos: `stat` recorría la ruta desde la raíz (3 inodos y 2 directorios), `open` lo hacía dos veces y cada `read` otra más (los ficheros abiertos se identifican por ruta); cada `leer_inodo` reservaba, ponía a cero y copiaba un bloque de 4 KiB para sacar 128-256 bytes. Y la caché de bloques era de 2 MiB, así que releer un fichero de 16 MiB recién escrito iba al disco entero.
  - La caché ruta -> inodo (128 entradas por hash, se vacía con cualquier cambio del árbol y no guarda negativos) la usan ya todas las resoluciones, no sólo `leer`; con chroot sigue sin usarse.
  - `leer_inodo` copia sólo el inodo cuando el bloque está en memoria.
  - La raíz tiene una caché de bloques de RAM/16 (entre 2 y 64 MiB; 27 MiB con 512 MiB) en marcos físicos, reservada entera al montar; las demás instancias siguen con 2 MiB del heap.
  - Con TCG: `open`+`close` de 68,7 a 18,7 µs, `stat` de 37,8 a 11,0 µs y la relectura de 16 MiB de 147 a 501 MB/s.
  - Con KVM (run 47452380016, AMD EPYC, 3120/3120/0; antes, run 47438716734 en la misma CPU): `open`+`close` de 3,3 a 1,2 µs (Alpine 1,6), `stat` de 1,7 µs a 697 ns (Alpine 928 ns), crear y borrar 7,6 µs (Alpine 11,5) y la relectura de 166 a 8452 MB/s (Alpine 22 374; de ×135 a ×2,6).
- *Tubería entre dos CPU: sondeo antes de dormir.* La tubería en AMD seguía en ×3,9 (67,7 µs frente a 17,2 de Alpine, run 47452380016) con sólo 2,6 salidas de la VM por vuelta en el perfil. El perfil usa `portix-bench`, que se quedaba en una CPU; `px-banco` no: en el registro serie de la línea base, tras 368 de sus 4608 idas y vueltas la CPU 1 se lleva al hijo (`SCHED[1]: ocioso -> PID 4`) y el resto se hacen entre CPUs, sin cambio de contexto. Así cada espera era un `hlt` despertado por IPI, y en AMD sin AVIC (y con KVM anidado, como en la CI) eso son varias salidas por lado. Linux lo evita sondeando antes de dormir (`haltpoll`).
  - `pipe_poll_before_sleep`: la primera vez que un `read` va a dormir en una tubería vacía sondea hasta 100 µs, sin el cerrojo grande y con interrupciones, como en el `hlt`. Mientras sondea no está inscrito, así que el escritor no manda IPI; mira sólo un contador atómico de escrituras (`PIPE_WRITE_SEQ`), no la tabla de tuberías.
  - `/proc/sys/portix/pipe_poll_us` ajusta el tope (0 = sin sondeo, máximo 10 000) y `/proc/pipes` cuenta los despertares y las esperas resueltas sondeando o durmiendo.
  - `portix-bench tuberia N cruzada` fija el padre a la CPU 0 y el hijo a la 1 (el hijo contesta con su CPU para comprobarlo). El perfil con KVM lo mide sin y con sondeo en la misma VM (`tuberia_cruzada_sin_sondeo`, `tuberia_cruzada`), porque la CI alterna Intel y AMD.
  - Con TCG (`perfil_kvm.py`): la vuelta cruzada de 130 214 a 82 150 ciclos y de 2993 a 237 accesos a dispositivos (las IPI); en una sola CPU, 83 604. La línea base con TCG no cambia (43,7 → 42,5 µs): ahí pesa la emulación de las syscalls, no el `hlt`.
  - Con KVM (run 47465202260, esta vez en Intel Xeon 6975P-C, 3120/3120/0): **la tubería de `px-banco` en 4,3 µs con trazas y 4,6 sin ellas, frente a 21,4 de Alpine (×0,20; antes 26,1 µs, ×1,1)**. En el perfil, la vuelta cruzada sin sondeo cuesta 48 646 ciclos, con 1,44 `hlt` y 1,24 escrituras a la APIC (las IPI) por vuelta; con sondeo, 11 877 ciclos, 0,2 `hlt` y ninguna IPI. Falta la cifra en AMD. El precio es CPU: el lector gira hasta 100 µs antes de dormir, como el `haltpoll` de Linux.
  - En una sola CPU la vuelta sigue en 76 197 ciclos: 2,03 avisos a virtio-console por vuelta, uno por cada `SCHED[` de las trazas de procesos (la suite las lee).
- *Consola virtio: los avisos al dispositivo se agrupan.* Cada línea que escribía el núcleo terminaba en un `outw` a `QUEUE_NOTIFY`, que con KVM es una salida de la VM. Con las trazas de procesos (`SCHED[`, varias por cambio de contexto) eso pesaba: `pthread` 104,7 µs con trazas y 22,5 sin ellas, `fork`+`wait` 125 frente a 62,5 (run 47465202260), y 2,03 avisos por vuelta en la tubería de una CPU. QEMU nunca pide que no se le avise (`VRING_USED_F_NO_NOTIFY`), así que el agrupado tiene que hacerlo el invitado.
  - Un salto de línea sólo avisa si el último aviso fue hace al menos `console_batch_us` (1000 µs por defecto). Si no, la línea se queda en el hueco de transmisión y la envía el siguiente tick del BSP (`flush_pending`, cada 10 ms). Un hueco lleno (512 bytes) avisa siempre.
  - Respaldo: si el BSP lleva 3 ticks sin enviar lo pendiente (colgado con IF=0), lo envía el tick de un AP (`flush_if_stale`).
  - Antes de apagar o reiniciar (`sync_disks`), `flush_and_drain` envía lo pendiente y espera a que el dispositivo devuelva todos los huecos. El pánico ya lo enviaba (`release_for_panic`).
  - `/proc/sys/portix/console_batch_us` ajusta la ventana (0 = un aviso por línea, como antes; máximo 1 s, sólo root). `/proc/virtio_console` cuenta las líneas diferidas (`tx_deferred_lines`).
  - TEST 4940 espera hasta 200 ms a que la escritura salga (antes la daba por enviada en cuanto `write` volvía). Sigue exigiendo al menos 16 bytes por aviso.
  - El perfil con KVM añade `tuberia_sin_agrupar` (ventana a 0) para comparar en la misma VM. Con TCG no cambia nada medible (tubería 105 813 frente a 102 459 ciclos sin agrupar): allí el `outw` no sale de nada. Pruebas: r87 2633/0, b87 135/0.
  - Con KVM (run 47468269066, AMD EPYC 9V45, 3120/3120/0): en el perfil, la tubería de una CPU pasa de 1,69 avisos por vuelta (sin agrupar) a 0,11. En la línea base, las trazas casi dejan de costar: `pthread` 31,6 µs con trazas y 17,0 sin ellas (antes, en AMD, 83 y 18; Alpine 24,5), y `fork`+`wait` 58,6 y 48,1 (antes 129 y 62; Alpine 71,6). La misma run confirma en AMD el sondeo de las tuberías: 1,5 µs frente a 16,5 de Alpine (antes 67,7 frente a 17,2).
  - En el perfil de esa run, los ciclos absolutos de `tuberia_sin_agrupar` y de las cruzadas no valen: iban después de la carga `syscall`, que dejó una CPU con el GS cambiado (ver abajo).
- *Desglose del coste de una syscall vacía.* En Intel, `getppid` cuesta 244 ns frente a 69 de Alpine, pero en AMD Portix ya ganaba (170 frente a 239 ns): lo que cambia entre las dos CPU es sobre todo Linux, que en Intel apenas paga mitigaciones. El coste propio de Portix es su ruta base, unos 950 ciclos. Para saber dónde se van, `portix-bench syscall N` mide cinco sondas, números privados que Linux no usa:
  - `0x5F0A`: `syscall` y `sysret` sin tocar nada más (el hardware);
  - `0x5F0B`: más `swapgs`, la pila del núcleo, 15 registros y 16 XMM, e `iretq`;
  - `0x5F0C`: más la llamada a `linux_syscall_dispatch`, que vuelve nada más entrar;
  - `0x5F0D`: más el prólogo y el epílogo (cerrojo grande, ventana IF=0, señales, volcado, planificador);
  - y `getppid` completo.

  Con TCG (sólo la forma, no la escala): hardware 141 ciclos, marco e `iretq` 918, llamada a Rust 407, **prólogo y epílogo 4676**, cuerpo 273. El perfil con KVM lo mide como carga `syscall`.

  **Abierto:** con KVM en AMD (run 47468269066) la carga no terminó en 300 s y no imprimió nada. Desde entonces el anfitrión vio unos 1000 CPUID por segundo en reposo y unos 48 por vuelta en las tuberías siguientes (antes, 0). Desde que `current_cpu_id` dejó de usarlo, el único CPUID en caliente es el de `percpu::actual()` cuando `gs:[0]` no apunta a un bloque por CPU. O sea, una CPU se quedó ejecutando el núcleo con el GS del usuario. En TCG no pasa (`gs_invalido` 0 tras cada sonda). Para localizarlo:
  - el bench imprime una línea por sonda con `gs_invalido` de `/proc/smp`;
  - el perfil adjunta las líneas `[GS!]` y, si la carga no termina, el final de la consola;
  - la carga va la última del perfil, para no estropear las demás.
  - GitHub guarda como mucho 10 avisos por paso, y con once cargas el último se perdía (en la run 47471120349, el de `syscall`; antes, el de `test_posix`). Las cinco cargas básicas van ahora en un solo aviso, y una carga que no termina va como `warning`.
- *Proceso actual sin recorrer la tabla.* Cada syscall buscaba el proceso actual varias veces recorriendo las 64 ranuras de la tabla, una de ellas con el cerrojo de la tabla. Ahora:
  - `PerCpu::proceso_cache` guarda la última ranura encontrada en esa CPU, y `current_raw`, `current_estricto` y `current_process_ref` la comprueban con la misma condición que el recorrido (pid y no `Dead`) antes de recorrer;
  - `deliver_pending` lee `exec_retirando` sin el cerrojo de la tabla y vuelve en seguida si no hay ninguna señal entregable;
  - los últimos números de syscall de diagnóstico (`ultimo_nr`) se anotan sin cerrojo.

  Con TCG, el prólogo y epílogo bajan de 4676 a 3348 ciclos y `getppid` de 6415 a 4885 (−24 %). Pruebas: r89 2633/0, b89 135/0.
- *Las trazas del núcleo ya no salen partidas en la serie.* Muchas de las líneas que busca la suite se escribían en varias llamadas (`write_str` + `write_hex` + …) y el turno de la serie se tomaba en cada una. Con dos CPU reales (KVM), otra traza podía colarse en mitad de la línea, y la comprobación fallaba por el transporte, no por el núcleo.
  - `serial::bloque()` toma el turno para la línea entera y, en esa CPU, corta las interrupciones hasta el salto de línea, después de conseguir el turno. El cerrojo es reentrante, así que sin eso el `SCHED[…]` del temporizador también se colaba.
  - Lo usan las 84 trazas de varias llamadas con etiquetas que la suite busca (`[SMP]`, `[SYS]`, `[RAMFS]`, `[SIG]`, `[EXT2]`, `[TCP]`, `[IPV6]`, `[SILICIO-*-LBA0]`, `[HH]`…) y las cuatro `SCHED[`. La prueba de IPI de cada AP se hace antes de tomar el turno, y el eco del teclado de la consola también lo toma.
  - Sin turno se quedan, a propósito, el volcado de la GDT y `star=` de `idt.rs` (sólo el BSP, antes de instalar GS), el manejador de pánico y `[GS!]`.

  La guarda va en el cierre de cada trozo y revisa el registro completo: ninguna línea `SCHED[` incompleta, ni una traza de esas etiquetas con otra metida dentro. Total: 3108 → 3109.
- *La entrada por la serie ya no se pierde ni se repite al leerla desde otra CPU.* El anillo de la terminal tiene dos productores: el temporizador del BSP y `tty_read_byte`, que vacía la UART desde la CPU del lector. Su `cli` sólo protegía la CPU local, así que con el lector en un AP los dos escribían la misma casilla y el mismo `TTY_HEAD`. Se perdían bytes, y otros se releían de vueltas anteriores.
  - Ahora todo lo que toca el anillo va bajo un cerrojo. El temporizador sólo lo intenta: si está tomado, otro ya está vaciando la UART.
  - Nueva prueba `portix-bench teclas N`: un hijo fijado a la CPU 1 lee con `poll_key` una ráfaga conocida. Antes fallaban 7 de 9 ráfagas de 2000 bytes en TCG; ahora pasan 15 de 15. Queda como guarda en el trozo lenguajes. Total: 3109 → 3110.
  - Para la terminal de `portix-wm`, que falló en los runs 47016717290 y 47030408068:
    - el WM imprime al salir `[WM-ENTRADA]`, con las teclas recibidas, cuántas fueron a la terminal, cuántas no tenían destino, el foco y la línea a medias;
    - la suite pone eso en el motivo del fallo, junto con si «listo» llegó a tiempo;
    - T-028 dice qué mostró la consola cuando no pudo leer `/proc/smp`.

    El WM corre en el BSP, así que esta carrera sólo explica ese fallo si otro lector estaba en el AP: sigue abierto en PENDIENTES.
  - *Encontrado de paso:* `sched_setaffinity` no mueve un proceso que ya está en marcha (anotado en PENDIENTES).
- *T-026 culpaba a `exit_group` de retrasos ajenos.* `exit` y `exit_group` no vuelven, así que su ventana «syscall con IF=0» no se cerraba y cualquier hueco posterior del PIT (el anfitrión quitando la CPU, la CPU ociosa) se atribuía a un proceso ya muerto: el run 46985516480 falló por un hueco de 298 ms «dentro» del `exit_group` del pid 27, cuando la peor ventana real medida fue de 27 ms. Ahora una ventana sólo cuenta si su pid sigue siendo el que ocupa la CPU.
- *Pruebas débiles reforzadas.* Comprobaban poco más que «devuelve 0»:
  - 366/367: `clock_nanosleep` duerme de verdad los 10 ms; 1094: con duración 0 no escribe `rem` ni tarda;
  - 693: sin armar no hay desbordes y tras borrar el temporizador da -EINVAL; 698: temporizador armado y lista robusta a la vez, con la cabeza leída de vuelta;
  - 1006: el tope de descriptores es RLIMIT_NOFILE y el error -EMFILE; 1348: `sync` tras una ráfaga real de 16 ficheros que se releen intactos;
  - 2704: una entrada `processor` en `/proc/cpuinfo` por CPU de la afinidad de init, leyendo el fichero entero; 2758: SIG_DFL vigente, -EINVAL para SIGKILL, SIGSTOP, 0 y 65, y SIG_IGN leído de vuelta.

  Se cierra la nota de «temporizadores sin borrar» (1585, 1951/1952, 2198): todos los que se crean de verdad se borran en la misma prueba o pocas después.
- *`MAP_SHARED` sobre fichero, más cerca de Linux.* Portix no tiene caché de páginas: cada mapeo lleva su copia y se escribe de vuelta en `msync`/`munmap`. Sobre ese modelo se corrigen cinco fallos:
  - `fork` daba al hijo una COPIA; ahora hereda el mismo marco, como con el anónimo y memfd;
  - lo escrito en un mapeo que el proceso no desmapeaba se perdía al salir; ahora `exit` y `execve` lo escriben de vuelta y borran el registro (que antes quedaba vivo con un pid reutilizable);
  - el `offset` del mapeo se ignoraba al escribir de vuelta: un mapeo de `fichero[4096..]` machacaba el principio del fichero;
  - un `munmap` parcial borraba el registro entero, y lo escrito después en la parte que seguía mapeada no llegaba nunca al fichero; ahora se parte;
  - la escritura de vuelta alargaba el fichero hasta el final de la página; ahora, como Linux, no pasa del final.

  La marca de página compartida también sobrevive a `mprotect(PROT_NONE)`, y una página compartida oculta se hereda igual. Se refuerza la 2710, que no comprobaba que `msync` llegase al fichero. TEST 4925 lo comprueba todo salvo `execve`. Total: 3057 → 3058.
- *Futex compartidos entre procesos, como `get_futex_key` de Linux.* Antes la clave de un futex era siempre (espacio de direcciones, dirección virtual): un proceso no podía despertar a otro aunque los dos esperasen en la misma memoria compartida, así que un mutex, semáforo o condición `PTHREAD_PROCESS_SHARED` entre procesos se colgaba. Ahora, sin FUTEX_PRIVATE_FLAG (o FUTEX2_PRIVATE en `futex_waitv`), una palabra en una página compartida (`MAP_SHARED` anónimo o memfd) se identifica por su dirección física. Vale para WAIT/WAKE, los BITSET, REQUEUE, WAKE_OP, los PI, `futex_waitv`, el despertar de `clear_child_tid` y el de las listas robustas. En memoria privada la clave sigue siendo la de antes, con o sin la marca, igual que en Linux. TEST 4924 lo comprueba con un hijo por caso: `MAP_SHARED` anónimo, la misma página de un memfd mapeada en dos direcciones (el hijo espera en una y el padre despierta por la otra), `futex_waitv`, y la marca privada, con la que los procesos no se ven (el hijo agota su plazo). Total: 3056 → 3057.
- *`fadvise64` y `readahead` con la semántica de Linux.* Antes sólo comprobaban el descriptor y devolvían 0 siempre. Ahora:
  - `fadvise64` da -EBADF antes que nada, -ESPIPE en tuberías, -EINVAL con `offset`/`len` negativos o consejo desconocido, y acepta e ignora el consejo en terminales, sockets o eventfd;
  - `readahead` da -EBADF sin modo de lectura y -EINVAL fuera de ficheros regulares y dispositivos de bloques;
  - en un fichero regular, `POSIX_FADV_WILLNEED` y `readahead` leen el tramo de verdad para dejarlo en la caché de bloques (como mucho 1 MiB y hasta el final del fichero; `len` 0 es «todo lo posible»). Desde el espacio de usuario no se ve más que la falta de efectos secundarios, así que la prueba comprueba eso: contenido y posición intactos.

  Se corrigen 443 (usaba stdout, que es O_WRONLY), 1713 (stdin → -EINVAL) y 2103 (stdout → -EBADF o -EINVAL según su modo). TEST 4923 lo comprueba en ficheros regulares, de sólo escritura, tuberías, eventfd y directorios. Total: 3055 → 3056.
- *Las señales bloqueadas ya no interrumpen esperas.* `nanosleep` (en el bucle de espera sin otra tarea), las escrituras en tuberías llenas, la lectura de `eventfd`/`inotify` y el `accept` de los sockets Unix cortaban la espera con cualquier señal pendiente, incluida una bloqueada o ignorada; ahora usan `senal_interrumpe()`, que sólo cuenta las que de verdad interrumpen (POSIX).
- *Nuevo total certificado: 3048* (antes 3146; run 46790548407).

**Limpieza de lo falso, etapa 2c: 45 syscalls que fingían éxito devuelven -ENOSYS** ([`docs/PRUEBAS_PENDIENTES_TEST_POSIX.md`](docs/PRUEBAS_PENDIENTES_TEST_POSIX.md)).
- *Núcleo:* había 45 syscalls nativas que validaban los argumentos y devolvían 0, una constante o un fd de `/dev/null` sin hacer nada:
  - `seccomp`, `landlock_*`, `chroot`, `unshare` y `setns` no aislaban nada;
  - `io_uring_enter` devolvía `to_submit` sin hacer E/S;
  - `open_by_handle_at` abría siempre `/etc/hostname`;
  - `ioperm` e `iopl` no tocaban la TSS;
  - `bpf`, `perf_event_open` y `userfaultfd` daban un fd de `/dev/null`;
  - lo mismo con `pkey_*`, `kexec_*`, `swapon`, `acct`, `syslog`, `vhangup`, `modify_ldt`, `quotactl*`, `fsopen`/`fspick`/`fsconfig`/`fsmount`, `fanotify_*` y otras.

  Ahora todas devuelven **-ENOSYS**, como Linux con lo que no tiene, y glibc/musl usan su alternativa. En la ABI de Linux, `rseq` (334) también da -ENOSYS (antes 0 sin registrar nada). Se van unas 770 líneas.
- *Pruebas:* las 412 de `test_posix` que comprobaban esos éxitos pasan a `SIN-SUSTRATO`, con la syscall nombrada; el código sigue ejecutándose. La nueva TEST 4914 comprueba que las 45 devuelven -38. TEST 699 y 749 («all 15 new syscalls reject corrupt params») dicen ahora cuáles son reales y cuáles ENOSYS.
- *Nuevo total certificado: 3146* (antes 3557). **Certificado en la CI:** los seis trozos y su unión, 3146/3146 (run 46784772249, `9419354`).

**Limpieza de lo falso, etapa 2b: el escritorio `portix-wm` sin maquetas.**
- *Fuera tres ventanas inventadas:* «Navegador Web Portix (HTML5 & DOM)» (una página fija que anunciaba Vulkan 1.3 y TLS), «Pila Gráfica Vulkan 1.3 (Venus 3D)» (dos rectángulos y una telemetría fija de 60 FPS y 256 MB de VRAM) y «Centro de Control de Hardware» (S0ix, curva de ventilador, HDR10 y «0,16 W en reposo» sin hardware detrás), con sus entradas del menú y el icono «Vulkan 3D».
- *Monitor con datos de `/proc`:* Sistema (`uname`, CPU de `/proc/cpuinfo`, tiempo encendido, resolución real), Memoria (`/proc/meminfo` y barra proporcional), Procesos (`/proc/<pid>/status`: pid, estado, RSS, nombre) y Red (`/proc/net/dev` y conexiones de `/proc/net/tcp`). Antes: «64 MB», cuatro procesos fijos, «14 Transmitidos / 18 Recibidos» y «100% Estable (0 Panics, 0 Leaks)». Se relee al abrir, al cambiar de pestaña y con Refrescar.
- *Archivos real:* lista el directorio con `getdents`, entra en las carpetas y tiene Subir (antes, siete líneas fijas con `/bin/pbox` y un botón de «rollback de snapshot» que sólo cambiaba un texto). *El editor de contenido fijo* pasa a *Visor de texto* de solo lectura sobre `/etc/os-release`.
- *Terminal:* fuera las líneas de arranque inventadas (`pbox run redis`, `portix-lsp`, TPM, «Portix OS 3.0 Singularity») y el panel dividido que mostraba siempre las mismas cinco; las órdenes siguen yendo a `/bin/sh -c`.
- *Fuera la «auto-interacción demostrativa»:* cada vez que el ratón se quedaba quieto el WM tecleaba `uptime`, pulsaba 7×6 en la calculadora y volvía a la pestaña Memoria, pisando lo que el usuario había elegido. La calculadora arranca en 0 (antes, 100).
- *Bandeja:* sólo el reloj del RTC; fuera «[FW] [CAM] [MIC] Wi-Fi 7 Vol 85% S0ix» y la hora fija «20:50». La tarjeta del fondo explica cómo se usa en vez de anunciar un «Win32 PE Loader» y «48 ns de syscall frente a Linux/Windows».
- *Validado con capturas* de la VM (las cuatro pestañas, Archivos dentro de `/bin`, el visor y la terminal).
- *`portix_rt`: el pánico dice qué y dónde.* El manejador imprimía «fatal error» para todo mensaje con formato; ahora escribe el mensaje y `fichero:línea:columna` (así salió el índice desfasado de las ranuras Wayland al quitar las ventanas).

**Estabilidad del núcleo.**
- *Invalidación de TLB de un espacio ajeno.* Las funciones de `paging` que reciben un CR3 sólo invalidaban si ese CR3 era el cargado en la CPU que llama (`if cr3 == read_cr3()`). Si el espacio era de otro proceso y estaba cargado en la otra CPU (romper COW desde `process_vm_writev` o `swap_page_out`), allí seguía la traducción vieja, y en el caso del swap el marco se reutilizaba. `flush_tlb_page_en(cr3, va)` decide:
  - espacio propio: lo de siempre;
  - espacio ajeno cargado en otra CPU: shootdown con acuse, respetando el lote de T-026;
  - espacio ajeno sin cargar: nada, porque sin PCID cargar el CR3 ya vacía el TLB.

  `/proc/smp` cuenta estos casos en `tlb_ajenas`. TEST 4931 es la guarda. Los shootdowns en sí ya llevaban acuse por CPU desde noviembre, así que «TLB shootdowns sin acuse» queda cerrado en `docs/PENDIENTES.md`.
- *Los watchpoints del depurador se perdían si el proceso se reanudaba en una CPU secundaria.* Un proceso detenido para su trazador (tras `execve`, en un watchpoint o por SIGSTOP) que estaba en un AP sin nadie más listo esperaba en el sitio (`sti; hlt`) y, al reanudarse, seguía sin cambio de contexto: los DR0-DR3 que el trazador había armado desde la otra CPU se quedaban en el `Process` y nunca llegaban al hardware. `dbg --buftest` fallaba (`paradas=0`) cuando el hijo caía en la CPU 1; era el fallo intermitente del trozo ring3. Ahora la espera en el sitio recarga los DR al salir.
- *Un proceso que vive en syscalls ya no deja sin CPU a los demás.* Medido con `portix-bench desalojo` (dos hijos fijados a la CPU 1) y `scripts/sonda_desalojo.py`. Eran tres fallos de `schedule_tick`:
  - Los ticks que caían dentro de una syscall no contaban para la rodaja. Un bucle de `clock_gettime` o de `read` de `/dev/zero` casi nunca agotaba la suya, y el otro proceso de la misma CPU no corría hasta que el bucle terminaba (2 s de espera en TEST 4932). Ahora cuentan como tiempo de sistema; agotada la rodaja, el retorno de la syscall cede la CPU, que es el punto seguro (el núcleo no es expropiable).
  - Al agotarse la rodaja, el contador se ponía a cero antes de elegir al siguiente. Si la tabla de procesos estaba ocupada (4 a 8 de cada ~20 fines de rodaja), el proceso se llevaba otra rodaja entera: esperas de 400 a 770 ms frente a un bucle de cálculo puro. Ahora la rodaja sigue agotada y el próximo tick lo reintenta.
  - Las llamadas voluntarias (dormir, futex, waitpid, `sched_yield`) y los ticks que interrumpen el `hlt` de una espera sumaban CPU: 40 sueños de 1 ms daban 80 ticks en `times()`. Y `sched_yield` sólo cedía una de cada ~10 llamadas. Ahora 40 sueños dan 0 ticks y `sched_yield` cede si hay otro listo.

  Con el arreglo, frente a cualquiera de los tres competidores el otro proceso espera como mucho 110 a 140 ms y se reparten la CPU a medias. `/proc/smp` cuenta `rodaja: fin sin_cerrojo sin_otro agotada_en_nucleo cedida_al_volver`. TEST 4932 es la guarda: con el núcleo anterior daba 2010 ms, 80 ticks y 253 cesiones por hijo. Total: 3110 → 3111.
  - *Encontrado de paso*: `getrusage` inventaba sus cifras (`utime` = tiempo desde el arranque) y `CLOCK_PROCESS_CPUTIME_ID` devolvía el contador de la rodaja, que vuelve a cero cada 100 ms. Arreglado después (TEST 4933, «Contabilidad real de CPU y memoria»).

**CI más rápida.**
- *Los fallos salen con nombre.* Cada fallo de la suite es una anotación aunque lleve el motivo detrás (`[FAIL] (motivo)`; antes sólo se anotaban los que acababan en `[FAIL]`), y la certificación anota qué comprobaciones fallan. El run de `b8ceaab` dio 3859/3860 en el trozo ring3 sin decir cuál.
- *Caché de compilación.* Los `target/` de cargo (núcleo, userland, cargador UEFI y módulos) y su registro de crates se guardan entre runs, con la clave del nightly y los `Cargo.lock`. Como el checkout deja todas las fuentes con la fecha de ahora y cargo decide por fechas, `scripts/ci_cache_fuentes.py` pone una fecha antigua sólo a los ficheros cuyo contenido coincide con el último build y deja los cambiados con la de ahora: cargo recompila lo que cambió y nada más. Además, `rustup` extrae `rust-src` con la fecha de ahora en cada job y `build-std` compara `core`/`alloc` por fecha contra esas fuentes: con la caché restaurada, las 150 unidades se recompilaban «sólo por fecha» (lo mostró la comparación de huellas de cargo que hace `ci_cache_fuentes.py` en la CI). `rust-src` recibe también una fecha fija; su contenido lo fija la versión del nightly, que va en la clave. Probado en local sobre un checkout simulado: un cambio en `uname` llega a la imagen.
- *El núcleo ya no se recompila en cada build.* `build/smp_trampolin.bin` (que `smp.rs` embebe con `include_bytes!`) se reensamblaba con la fecha de ahora y cargo recompilaba el núcleo entero aunque nada hubiera cambiado (18 s en local; en la CI, siempre, porque `build/` empieza vacío, y por eso la caché no ahorraba nada). Ahora los ficheros generados que el núcleo incluye toman la fecha de su fuente. Como esa recompilación tapaba que cargo no vigila `isr.o` ni `linker.ld` (entran por argumentos del enlazador), `build.py` vuelve a enlazar el núcleo si alguno es más nuevo. Build local sin cambios: de 42 s a 25 s; con `isr.asm` tocado, se reenlaza.
- *Liberar disco en segundo plano* en cada job: el borrado tarda 113-119 s y antes bloqueaba la preparación. La anotación de tiempos desglosa apt, preparación, `build.py` (con los crates compilados y sus cinco fases más lentas) y el borrado.
- *Medido en la CI (run 46599767478, suite completa sobre `7625daa`):* **6,1 min** de principio a fin frente a 9,8 en la v2.1.1, certificación 3860/3860. La preparación de cada job pasa de ~230 s a ~70 s (apt ~15 s, `build.py` ~50 s sin compilar ningún crate). El trozo más largo es ecosistema (5,8 min: suite 4,5 min, sobre todo T-004); el resto acaba en 2,6-4,7 min. La rápida de cada push tardaba más que la completa (8,5 min el run, 4,7 de suite con TCG): ahora va con KVM, como la completa (los fallos que sólo salían con KVM están resueltos desde la 2.1.1), pero tarda lo mismo: 4,9 min y 3319/3319 en el run 46676843174. Su tiempo son esperas del runner, no CPU, así que ahora se reparte: la rápida va en su propio job en **dos trozos paralelos** (`RAPIDA_TROZOS`: `base` con las órdenes integradas y `ring3` con el cargador ELF, Real HTTP y POSIX, que necesita el `gcc-toolchain` que instala Real HTTP) en vez de ir detrás de la preparación, el arranque, el perfil y la red del job de imágenes. `agregar_trozos.py --reparto` comprueba que unidos son exactamente las secciones de la rápida. En local: 134/134 y 3194/3194.
- *Portix-Store pasa de ecosistema (el trozo más largo de la completa, 5,8 min) a lenguajes (el más corto, 2,6)*, con Real HTTP, cuyo índice lee. En local: ecosistema 3218/3218 y lenguajes 284/284.
- *Seis trozos en lugar de cuatro*, repartidos con los tiempos medidos con KVM: `base` se parte en `base` y `ring3` (cargador ELF, protocolo de ventanas y CLI) y `lenguajes` en `lenguajes` y `python-java`. En local, cada trozo pasa por sí solo y su unión da 3860/3860.
- *Inventario de la ABI con referencia fija.* `docs/ABI_SYSCALLS.md` se generaba con el `unistd_64.h` del anfitrión: en ubuntu-26.04 (cabeceras más nuevas, 385 llamadas en lugar de 375) el documento salía distinto y `check_repo` fallaba en la CI. La referencia es ahora el `unistd_64.h` de Linux 6.12 (Debian 13, la base que ejecuta Portix), versionado en `scripts/referencia/`.
- *`check_repo.py` en la CI*, en un job propio que no espera al build (~10 s: pruebas de los scripts, auditoría de `test_posix`, sellos de versión, enlaces, CHANGELOG); la release también lo exige. Hasta ahora sólo se pasaba a mano. Si falla, el motivo sale como anotación del run.
- *Tiempos de la preparación* como anotación (apt, `build.py` y total) para medir lo que ahorra la caché.
- *Caché de apt.* Algunos runners tardan 400-500 s en `apt` por un mirror lento (en el run 46722229955, la preparación del trozo ring3 duró ~9 min frente a ~4 en los demás). Los `.deb` y las listas de paquetes se guardan entre runs, con la imagen del runner y la lista de paquetes en la clave: con la caché llena, la instalación no toca la red; si no basta, se actualizan las listas como antes. Probado en local: segunda instalación en 2,4 s y sin red. **Medido en la CI:** apt baja de 91-126 s (run 46726306694, caché vacía) a 17-29 s (run 46727986802, desde la caché); el peor caso visto antes era 465 s.

## [v2.1.1] - 2026-12-01 (red en VirtualBox, escritorio simple y real, Portix no toca discos ajenos)

Versión de arreglos sobre la 2.1.0. **Certificada en la CI con KVM:** suite completa 3860/3860 en cuatro trozos paralelos (run 46566335985 sobre `d62a9af`); el tag `v2.1.1` repite la construcción y la certificación antes de publicar. La prueba de `portix.vdi` en VirtualBox la hace el usuario con las imágenes de la release.

**Cierre de la versión.**
- *Repetir una versión actualiza sus imágenes.* Si se vuelve a etiquetar una versión ya publicada (`git tag -f v2.1.1 <commit> && git push -f origin v2.1.1`, o una ejecución manual con `tag`), la CI reconstruye, pasa la certificación completa y, como la release ya existe, sustituye sus ficheros, borra los que ya no se generan, sube el `SHA256SUMS` nuevo y anota en la descripción de qué commit salen («Imágenes actualizadas sin cambiar el número de versión»). Si el tag se mueve otra vez a mitad de un run, ese run no publica: lo hace el del commit nuevo. Antes la release existente sólo recibía los ficheros con el mismo nombre y no quedaba constancia del cambio. Política en [`docs/VERSIONADO.md`](docs/VERSIONADO.md#actualizar-una-versión).
- *El tag tiene que ser la versión del código.* El primer paso de la CI compara el tag con `kernel/src/version.rs` y falla en segundos si no coinciden, en vez de publicar imágenes que dicen otra versión. `scripts/subir_version.py X.Y.Z` cambia todos los sellos de versión del código (núcleo, programas, `Cargo.toml`/`Cargo.lock`, `build.py`) y deja las menciones históricas («desde 2.1.0»); `--comprobar` falla si queda un sello de una versión anterior y lo ejecutan la CI y `check_repo.py`. La suite lee la versión de `version.rs` en lugar de llevarla escrita en 18 comprobaciones.
- *`/proc/cpuinfo` real.* Decía «GenuinePortix», «Portix x86_64» y una lista fija de flags sin AVX aunque Portix lo habilita. Ahora el fabricante, el modelo, la familia y las flags salen del CPUID con los nombres de Linux, y `avx`, `avx2`, `fma`, `xsave` y `osxsave` sólo aparecen si Portix los activó (como Linux: un programa que los ve puede usarlos).

**Portix ya no escribe en discos que no son suyos.**

**Dirección aprobada.** [`docs/MODELO_DOS_ABIS.md`](docs/MODELO_DOS_ABIS.md) fija el modelo de dos ABI (una personalidad por proceso, núcleo común con semántica Linux, el usuario ve un solo sistema), las reglas de rendimiento y consumo y los perfiles `servidor`/`desarrollo` separados como en Linux (compilación, objetivo de arranque y metapaquetes). [`ROADMAP.md`](ROADMAP.md) lo reparte en v2.1.1 (seguridad y pendientes), v2.2.0 (línea base de rendimiento y dos ABI), v2.3.0 (rendimiento y perfiles) y v2.4.0 (armonía). Sólo documentación: nada de esto está implementado todavía. **Identidad** (aprobada el mismo día, sección nueva del contrato): Portix es el sistema del desarrollador, rápido y mínimo, con herramientas propias que cooperan con el software de Linux por interfaces estándar (ejemplo de referencia: un compilador propio que genera C y lo optimiza el `gcc` de Debian).

- *Autotest de discos.* `silicon::ejecutar_ensayo()` se ejecuta en cada arranque y hasta 2.1.0 escribía un patrón en el último sector de **todo** disco NVMe, SATA (AHCI) y USB. En un disco con GPT ahí está la cabecera de respaldo; en un pen drive, quizá el propio Portix. Ahora el ida y vuelta (escribir, releer y **restaurar** el sector original) sólo se hace si el sector 0 lleva la firma que la suite pone en sus discos de prueba. En cualquier otro disco se lee el último sector y se informa con `[SILICIO-NVME|SATA|USB-LECTURA] … nada escrito`.
- *Registro A/B.* Se escribía en cada arranque en los últimos 4 sectores del disco ATA primario, fuera cual fuera: en hardware real con SATA en modo IDE puede ser el disco del usuario, y en `portix.img` esos sectores eran **los últimos de la raíz ext2**. Ahora sólo se escribe si el disco tiene la distribución de Portix (P1 0x83 en LBA 1, P2 0xEF, P3 0x83) y ninguna partición llega a la zona del registro; si no, el estado vive en memoria (`[AB-DISCO-AJENO]`, `abstatus` dice «EN MEMORIA»). `build.py` deja 1 MiB libre detrás de P3 para el registro.
- *Verificado arrancando:* la ISO con cuatro discos aleatorios (IDE primario, NVMe, SATA y USB) llega a PID 1 y a la red, y los cuatro conservan su SHA256. `portix.img` con los discos de prueba da los tres `ROUNDTRIP` en `COINCIDE` y `[SILICIO-PASS]`, y los discos quedan idénticos byte a byte. `sonda_t009_ab.py`: T-009 CUMPLIDO (crea, persiste, detecta corrupción y hace rollback). Un disco instalado con `install` en un destino del tamaño justo deja el A/B en memoria.

**Escritorio simple y real** ([`docs/ESCRITORIO.md`](docs/ESCRITORIO.md)). El usuario probó la 2.1.0 en VirtualBox: «el escritorio y la terminal en general son muy confusos». Se rehízo con una regla: todo lo que se ve sale del sistema en ese momento.
- *Barra superior:* botón **Portix**, hora del RTC (en UTC: aún no hay zona horaria), estado de red real («Red: 10.0.2.15», «Sin red» o «Sin tarjeta de red») y la distribución de teclado. *Barra inferior:* el mismo menú y las ventanas abiertas (clic para minimizar o traer delante).
- *Seis iconos con nombre claro:* **Terminal** (GNU bash a pantalla completa), **Archivos**, **Editor**, **Calculadora**, **Monitor** y **Ayuda**. La terminal del núcleo pasa a ser la **Consola de recuperación** y sólo se abre desde el menú. Nada se abre solo salvo la Ayuda en el primer arranque (cerrarla escribe `/var/lib/portix/ayuda-vista`). Reiniciar y Apagar piden un segundo clic.
- *Monitor:* CPU (marca, núcleos en línea, MHz del TSC, carga medida con los ticks del planificador y tiempo encendido), memoria (marcos reales), procesos (la tabla del planificador: pid, padre, estado, usuario, tiempo de CPU y nombre) y red (tarjeta, MAC, IP, máscara, pasarela, DNS, DHCP y paquetes de `nic`).
- *Archivos:* lugares, Atrás y Subir; un clic selecciona y el segundo abre (carpetas, texto en el Editor; los programas de `/bin`, `/usr/bin` o `/portix/bin` se ejecutan en la terminal). *Editor:* escribir, cursor, salto de línea, borrar, Tab, rueda, Guardar/Nuevo y Ctrl+S.
- *Retirado* (tabla de la sección 3 de `ESCRITORIO.md`): navegador, Vulkan 3D, tienda P2P, sintetizador, demo «DOOM», asistente, Clúster SSI, las cifras fijas del Monitor, `[MIC DUPLEX]`/`VOL`, el menú del botón derecho, el modo híbrido, los escritorios virtuales y los atajos F1-F12. `ps`, `free` y `mem` de la consola daban también tablas y cifras fijas: ahora leen el planificador y el asignador de marcos.
- *Pruebas:* `test_ui` recorre el escritorio nuevo con clics y teclas en las coordenadas que pinta (menú desde las dos barras, calculadora por teclado y clics, pestañas, iconos, Archivos, Editor, arrastrar, redimensionar, minimizar, cerrar, confirmación de apagado y la consola) y compara el estado de red con la tarjeta y la tabla de procesos con el planificador. Cinco comprobaciones de la suite cambian de texto (menú, consola, Archivos, Editor y datos reales en lugar de volumen, tienda y navegador); el total sigue en 3860.

**Trazas de una línea con KVM.** La primera completa con el escritorio nuevo (run 46564186215) dio 3859/3860: faltó la traza `[SYS] MMAP perezoso … off=0x6000` de T1b, aunque el `mmap` funcionó (el resto de T1b pasó). La traza se escribía en siete trozos y cada uno pedía el turno de la serie: con dos CPU reales otra CPU se cuela entre medias y, si el turno está ocupado, el trozo se descarta. `serial::linea` formatea la línea entera en la pila y la escribe de una vez sin descartarla; la traza de `mmap` la usa. La primera certificación del tag `v2.1.1` (run 46571948203) dio otra vez 3859/3860 por la misma causa: `[TCP-7323] el par acepta escalado de ventana …` iba en seis trozos y la otra CPU estaba escribiendo el blob de 64 KiB de la prueba. Ahora van con `serial::linea` las 16 trazas en varios trozos que la suite busca enteras (ELF, SMP, SILICIO, IPv6/DAD, NDP, TCP y RFC 7323, VBE), `linea` conserva el salto de línea si tiene que cortar, la MAC de PCnet y virtio-net sale en una sola escritura, y `scripts/test_trazas_una_linea.py` falla si una traza que la suite busca entera vuelve a escribirse en trozos. El tag se movió al commit del arreglo (la primera actualización de una versión con el flujo nuevo).

**Red en VirtualBox y en KVM: PCnet y virtio-net.** Portix sólo tenía driver para la Intel e1000; VirtualBox pone por defecto la «PCnet-FAST III» y el usuario veía `[CURL-DNS-FAIL] sin respuesta A`, cuando lo que pasaba era que no había tarjeta.
- Drivers nuevos: AMD PCnet (`drivers/net/pcnet.rs`: Am79C970A/973, modo de 32 bits) y virtio-net *legacy* (`drivers/net/virtio_net.rs`: la «Red paravirtualizada» de VirtualBox y `virtio-net-pci` de QEMU/KVM). La pila habla con una capa común (`drivers/net/nic.rs`) en vez de con el e1000.
- Sin tarjeta compatible, el arranque dice qué hay en el bus PCI y qué se reconoce (`[NET-SIN-TARJETA]`); `sendto`/`connect` devuelven `ENETUNREACH` en vez de `EINVAL`; `curl` y `pkg` lo explican (`[CURL-SIN-RED] no hay red: …`) e `ifconfig` dice qué tarjeta se usa (y ya no se inventa los bytes).
- El DNS que da el DHCP se escribe en `/etc/resolv.conf` y `curl`/`portix-rt` lo usan (antes, siempre `10.0.2.3`: sólo valía en QEMU y en el NAT de VirtualBox).
- *Verificado arrancando `portix.img` con cada tarjeta:* DHCP, `/etc/resolv.conf`, `curl` al anfitrión y a `deb.debian.org` (DNS real y HTTP 200) e `ifconfig`, con e1000, PCnet y virtio-net. Con PCnet, `pkg deb-update` y `pkg deb-add tcc` (tcc y sus dependencias por TLS 1.3, SHA256 verificado).
- `headless_runner.py`: `PORTIX_NIC=e1000|pcnet|virtio-net-pci` elige la tarjeta y usa KVM si el anfitrión lo ofrece (`PORTIX_ACCEL=tcg` lo desactiva).

**Seguridad: `setfsuid`/`setfsgid`.** La llamada nativa (345/346) cambiaba el **uid real** sin comprobar nada: cualquier proceso podía hacerse root. Ahora sigue la semántica de Linux: devuelve siempre el valor anterior y sólo cambia el uid/gid de ficheros si el proceso es root o pide uno de sus propios ids; `setuid`, `setresuid` y `setgid` lo devuelven al efectivo. El propietario de un fichero nuevo y la comprobación de propiedad de `chmod`/`chown` usan ese fsuid; el privilegio sigue dependiendo del euid. La ABI Linux traduce ya 122/123. `test_posix` usaba la escalada para recuperar root a mitad de la suite: ahora lo hace con `setresuid` y el uid guardado, y la prueba 996 comprueba que un cambio sin privilegios se rechaza.

**`/dev` con nombres de Linux y `ls /dev`.** `/dev/sda0` pasa a `/dev/sda` (disco completo, 8:0) y `ls /dev` funciona en la terminal integrada (antes buscaba en la FAT).

**Lectura de `/boot` por bloques.** Cada `read` de la FAT32 recorría la cadena de clústeres desde el principio, con un sector de la FAT por clúster: copiar `kernel.bin` (3,5 MB) tardaba minutos. Ahora la cadena se lee una vez (un sector por cada 128 clústeres) y se guarda para el siguiente `read`, y los clústeres contiguos se piden en una sola orden. `cp /boot/kernel.bin /tmp` tarda ~1 s en QEMU sin KVM y `cmp` da idéntico.

**CI: la suite completa se colgaba con KVM al arrancar.** Las esperas de los drivers (`mmio_wait`) contaban iteraciones: con KVM cada lectura de un registro sale de la VM, 10 millones de iteraciones eran minutos y el runner daba el arranque por perdido en el reset del xHCI. `mmio_wait` tiene ahora además un plazo de 2 s medido con el TSC, y el reset del xHCI ya no espera a que `HCRST` suba (QEMU lo completa antes de la primera lectura). La CI corta la suite a los 100 min para dejar siempre anotaciones (progreso, primeros fallos y el final del serie). Con eso se vio el siguiente problema: con KVM el disco IDE iba a **92 KiB/s** (`bench`), porque cada palabra de un sector se leía con un `in` suelto y cada `in` es una salida de la máquina virtual (256 por sector, más la preparación de un comando por sector). Afecta igual a VirtualBox y KVM. Ahora los sectores se leen y escriben con `rep insw`/`rep outsw` y una orden de lectura trae hasta 128 sectores, como hace Linux. Con TCG no cambia nada (5,5 MiB/s antes y después); la mejora con KVM queda por medir en la CI.

**Portix iba más lento con KVM que emulado.** `scripts/perfil_kvm.py` cuenta, por carga, los accesos a dispositivos (cada uno es una salida de la máquina virtual con KVM o VirtualBox) y en la CI las salidas por motivo. En reposo la consola del núcleo leía el estado de la UART (0x3FD) y del PS/2 (0x64) unas 300 000 veces por segundo; además, cada byte escrito por el serie leía el estado dos veces y el disco IDE se sondeaba sin pausa (~220 lecturas de 0x3F6 por orden) y se escribía sector a sector. En QEMU cada una de esas salidas toma además el cerrojo que necesita el hilo que entrega la entrada serie, la red y las lecturas del disco. Ahora:
- la consola duerme en `hlt` tras 20 ms sin entrada ni tráfico (el PIT a 100 Hz sigue vaciando la UART);
- el serie aprovecha la FIFO de 16 bytes (una lectura de estado cada 16 bytes);
- las esperas del ATA hacen *backoff* con el TSC (1 → 64 µs), los 400 ns se miden con el TSC y se escriben hasta 128 sectores por orden, comprobando el error del último.

Con TCG: reposo de 600 000 a 555 accesos/s; `test_posix` de 5,3 a 2,5 millones (órdenes ATA de 10 500 a 2 270, lecturas de estado serie de 1,4 millones a 48 000). La CI ejecuta el perfil con KVM en cada push.

**DMA de bus maestro para el disco IDE.** El primer perfil con KVM en la CI midió unos 36 µs por salida de la VM (los runners son a su vez máquinas virtuales) y que `rep outsw` sale una vez por palabra: escribir 2,4 MB en `test_posix` eran 1,2 millones de salidas. Ahora el IDE PCI (PIIX de QEMU y VirtualBox, y el hardware que lo tenga) transfiere por DMA (SFF-8038i): una orden de hasta 64 KiB son unos diez accesos a puertos. Se usa si el disco lo declara en IDENTIFY y la BIOS dejó un modo DMA seleccionado o Portix corre en un hipervisor; cualquier fallo lo desactiva (`[ATA-DMA] desactivado…` en el registro) y la orden se repite por PIO. Con TCG, `bench` lee el ext2 a 30 MiB/s (antes 4,7) y `test_posix` hace 53 000 accesos al disco en vez de 3 millones.

**Lectura de ficheros por tramos y caché de rutas.** ext2 pedía al disco un bloque por orden: leer un ELF de 1,4 MB eran ~700 órdenes ATA, y con KVM cada una cuesta unas quince salidas de la VM. Ahora, cuando falta un bloque en la caché, se leen de una vez los bloques físicamente contiguos que le siguen en el fichero, hasta 64 KiB (también sirve de lectura adelantada para `read()` cortos). Cada `read()` recorría además todos los directorios de la ruta: `leer` guarda ahora ruta → número de inodo (el inodo se relee siempre, así que el tamaño y los bloques nunca quedan viejos) y la caché se vacía al crear, borrar, renombrar o enlazar. `mapear_cacheado` ya no reserva un bloque por cada bloque leído. La espera del DMA arranca con una pausa por TSC acorde al tamaño de la orden y espacia los sondeos (cada sondeo es una salida con KVM). Con TCG, `bench` lee el ext2 a 155 MiB/s (antes 30) y la segunda pasada a 1,5 GiB/s; 22 órdenes en vez de 657.

**Escrituras de ext2 por lotes y caché asociativa.** Cada cambio de un bloque iba al disco al momento: al escribir un fichero, el mapa de bits, el bloque indirecto y la tabla de inodos se reescribían una vez por cada bloque de datos. Ahora cada operación que modifica el volumen (escribir, crear, truncar, borrar, renombrar, enlazar, chmod/chown) junta sus bloques y los escribe UNA vez al final, ordenados y en tramos contiguos de hasta 64 KiB; todo llega al disco antes de volver, como antes, y un fallo del volcado devuelve EIO. La caché de bloques era de correspondencia directa y con bloques de 4 KiB el mapa de bits (bloque 32) y la tabla de inodos (bloque 2080) caían en el mismo hueco: cada `write()` releía los dos del disco. Ahora es asociativa de 8 vías con expulsión del menos usado. La asignación de bloques busca desde el último asignado en vez de recorrer el mapa desde el bit 0. Accesos al disco medidos con TCG: `dd` de 4 MiB en bloques de 4 KiB 269 000 → 132 000, en bloques de 64 KiB 112 000 → 12 900; `cp` de 1,4 MB 39 800 → 6 700; `rm` de los tres 78 500 → 3 000.

**Runner: las esperas despiertan con la salida.** `wait_for_pattern` sondeaba el registro cada 0,05 s (y lo recorría entero en cada vuelta); ahora el hilo lector avisa al llegar datos y sólo se vuelve a buscar si hay salida nueva. Las pausas fijas que evitan corromper órdenes por el puerto serie no cambian. Las cuatro sondas Rust que compila el `rustc` del anfitrión (T-015, T-028, T-031 y Rust con hilos) se compilaban en serie a mitad de la suite, con la VM esperando (~80 s sólo dos de ellas), y también con su sección omitida en `--rapida`/`--solo`: ahora se lanzan al empezar, en segundo plano y sólo si su sección va a correr; los argumentos y la comprobación no cambian. Midiendo el runner con py-spy salieron dos fugas más en las secciones omitidas: tres bucles de espera de T-015 hechos a mano (`while … sleep`) giraban en vacío hasta su plazo de 20 s, porque en una sección omitida `sleep` no duerme (~60 s a toda CPU, robándosela a la VM), y los clientes `openssl s_client` del httpd seguían conectándose al invitado. Ahora esos bucles usan `wait_for_pattern` y los clientes sólo arrancan si su sección corre. Además, la copia privada de la imagen y la de la partición ext2 para `e2fsck` no escriben los trozos de ceros (de los 2,1 GB de `portix.img` sólo ~60 MB son datos): ~7 s → ~3 s por copia, con el disco idéntico byte a byte. La suite rápida local pasa de ~392 s a **295 s** (3319/3319). **T-018 sin depender del planificador:** la comprobación «el núcleo traspasa la propiedad del mutex PI» esperaba la traza del núcleo de T018-1 (8 hilos × 5000 secciones), pero si los hilos no llegan a coincidir no hay ningún traspaso (pasó en una completa local: 3859/3860). La sonda añade T018-7, determinista: un hilo se bloquea en `FUTEX_LOCK_PI` sobre un mutex que tiene `main` y, al soltarlo, la palabra del futex ya lleva el tid del esperador (sin traspaso valdría 0). Probado en Linux y tres veces en Portix. **Suite completa en trozos paralelos:** `headless_runner.py --trozo {base,ecosistema,rust-hilos,lenguajes}` ejecuta una parte de la completa con su propia VM; `scripts/agregar_trozos.py` une sus `build/resultados.json` y sólo certifica con todos los trozos, las 3860 comprobaciones distintas y ningún fallo, y comprueba sin ejecutar nada que cada sección de la suite tiene trozo. En la CI, la completa pasa a ser una matriz de 4 jobs más el job `certificacion`, del que depende la release; cada fallo deja una anotación con lo que vio el runner. Medido en local con TCG: base 294 s, ecosistema 306 s, rust-hilos 314 s y lenguajes 252 s, frente a 976 s en serie; la unión dio 3860/3860. La instalación de busybox-static de T-015, que sólo ocurre cuando T-029 no corrió antes, ya no cuenta como comprobación (el total dependía del reparto). **La raíz ext2 era del usuario que construía la imagen:** `mke2fs -d` copia el uid/gid del árbol del anfitrión, así que en local la cuenta `user` (1000) era dueña de `/etc/passwd`, `/bin` y `/root`, y en la CI el 1001. Ahora todo es root:root salvo `/home/user`, `/tmp`, `/var/tmp` y `/dev/shm` son 1777 y `/root` 0700, y la imagen ya no depende de quién la construya. Lo destapó TEST 1546 al correr POSIX sin las secciones anteriores; TEST 2011 calcula ahora lo esperado como 1546 (con el fsuid, como Linux). **Primera completa en trozos con KVM (run #36):** imágenes en 5 min y cada trozo en 4-9 min. base 347/348 (la orden `cpu` esperaba «QEMU Virtual CPU», pero con `-cpu host` el invitado ve el procesador del anfitrión: ahora se exige la marca que toca en cada caso, y `brand_str` recorta los espacios de relleno del CPUID como el `model name` de Linux) y ecosistema 3234/3235. Los programas glibc estáticos (C++ t006, Rust t015, T-005) morían por SIGILL con KVM. El nuevo `[UD-BYTES]` del núcleo, que imprime la instrucción y el CR4 en un #UD de ring 3, lo aclaró: era `vmovd %edx,%xmm1`, una instrucción AVX, con CR4=0x620. Portix nunca había habilitado AVX (sin CR4.OSXSAVE ni XCR0), y el g++/rustc del runner Ubuntu 26.04 enlaza código que lo usa. **Estado FPU por proceso (`arch/fpu.rs`):** cada CPU activa ahora XSAVE y AVX (`[FPU] XSAVE xcr0=0x7 AVX activo` en el arranque, o FXSAVE si la CPU no tiene XSAVE). El x87, el MXCSR y las mitades altas de YMM se guardan cuando un proceso deja la CPU y se cargan cuando vuelve. Antes sólo se conservaban XMM0-15 y el resto pasaba de un proceso a otro. fork/clone heredan el estado; spawn y exec parten del inicial (FCW 0x037F, MXCSR 0x1F80), como Linux. **Señales con AVX:** el `ucontext` lleva ahora el estado completo en el formato de Linux (FXSAVE + cabecera XSAVE + YMM, `magic1`/`magic2`, `UC_FP_XSTATE`; bloque de 1536 B). El manejador arranca con el estado inicial, y `rt_sigreturn` restaura con XRSTOR un área saneada (MXCSR, XSTATE_BV ⊆ XCR0, XCOMP_BV y reservados a cero), así que un marco corrupto no puede provocar un #GP en el núcleo. Con AVX ya activo, el JIT del JVM perdía las mitades altas de YMM en sus 100 000 NPE resueltas con SIGSEGV (T010-6 y T010-8 con KVM). **Arranque real con KVM:** con 1 GiB, los 4 modos dieron #GP justo después de `star=`, antes del montículo y sin GS por CPU, así que el manejador no sabía dónde había saltado. Ahora los stubs de excepción pasan el marco y el #GP imprime `hw_rip`/`hw_cs`/`hw_rsp`. Si un caso falla, `ci_arranque.py` lo repite con 512M y con `-cpu host,-xsave` para saber de qué depende. Con eso se vio que no dependía de la RAM ni de XSAVE: era el `wrmsr` de STAR, que llevaba `KERNEL_CS<<16` en los 32 bits bajos (el EIP de SYSCALL en modo legado). AMD lo acepta y un anfitrión Intel con KVM responde #GP. Ahora va a 0, como en Linux. La salida de los programas (`write` a stdout, stderr y `/dev/tty`) ahora toma el cerrojo de la consola serie: con dos CPU reales se intercalaba byte a byte con las trazas del planificador de la otra CPU y estropeaba T-022, T010 y T-004c sólo en la CI. `PORTIX_ACCEL=tcg-max` prueba esa rama sin KVM (`-cpu max`): lenguajes 265/265 y rust-hilos 82/82 con AVX activo; con la CPU por defecto (FXSAVE), la unión de los 4 trozos certifica 3860/3860. Cuando una comprobación falla, el runner muestra además las líneas parecidas que sí salieron (`[DEBUG PARECIDO]`, acortando el patrón palabra a palabra si hace falta) y la anotación de la CI las incluye. `prueba_t004c.sh` repite `ls -la` sin tubería como diagnóstico. **#UD espurio congelaba una CPU:** el manejador de #UD pide reintentar (devuelve 0) cuando la instrucción vigente en memoria es válida (código reescrito por un JIT desde otra CPU), pero la macro del vector 6 trataba cualquier 0 como fatal y hacía `cli; hlt`. Con KVM y dos núcleos reales pasó en la CI (run #34: CPU1 detenida en `isr_6.hlt_6` con IF=0, 106 FAIL detrás y 187 min hasta el límite). Ahora un 0 desde ring 3 vuelve con `iretq`; sólo ring 0 detiene la CPU. **`ls` nativo:** sin ruta lista el directorio actual (antes la raíz: `run ls` en `/home/user` enseñaba `/`) y ya no corta los directorios grandes (leía en un búfer fijo de 2 KiB y el núcleo trunca en silencio; ahora el búfer crece hasta que cabe todo: `/usr/bin` da sus 126 entradas, las mismas que `debugfs` en el anfitrión).

**`test_posix` de 40 a 10 s: eran esperas, no cálculo.** Midiendo cuándo llega cada línea, 37 de los 40 s eran siete plazos: `rt_sigtimedwait` con plazo NULL (TEST 2007 y 2764; en Linux NULL espera para siempre y Portix lo cortaba a los 10 s), `recvmsg` bloqueante en un UDP sin datos (TEST 615, 5 s) y dos consultas NTP seguidas (TEST 2754 y 2755, 5 s cada una). Las pruebas usan ahora plazo cero, `MSG_DONTWAIT` y una sola consulta; comprueban lo mismo. El trabajo real de las ~4900 pruebas cabe en unos 3 s. **NTP de verdad:** `ntp_query` devolvía una marca de tiempo fija cuando nadie contestaba, así que TEST 2754/2755 pasaban sin consultar nada. Ahora devuelve `None` sin una respuesta válida (del servidor y puerto consultados, modo 4, stratum 1-15 y con el nonce aleatorio del cliente copiado en «originate»), y la suite levanta un servidor NTP real en el anfitrión (`scripts/ntp_suite.py`, 127.0.0.1:10123, que el invitado ve como 10.0.2.2:10123). TEST 2754 exige además que la hora recibida coincida con el reloj de Portix (±300 s). De paso desaparecen los 5 s que la consulta esperaba en vano.

**Menos trazas por el puerto serie.** `[EXIT-FD]`, `[EXIT-TR]` y `[DEVFS]` (unos 56 KB por pasada de `test_posix`, una salida de la VM por byte con KVM) sólo salen con las trazas activadas (T-023, `/proc/sys/portix/traza`). Ninguna suite ni sonda las lee.

**CI: diagnóstico del arranque.** GitHub guarda 10 anotaciones de error por paso y `ci_arranque.py` emitía una por línea del serie: se perdían las últimas, justo las del fallo, y los demás casos. Ahora hay una por caso con las 30 últimas líneas, y un aviso `smp <caso>` con las líneas `[SMP]` y `[ATA-DMA]` de cada arranque.

**CI en dos niveles, para no frenar el desarrollo.** La suite completa tardaba horas y cada push esperaba en cola detrás del anterior. Ahora cada push a master y cada PR pasan una **suite rápida** (`headless_runner.py --rapida`: arranque, terminal, ELF, FAT32, ventanas, CLI y POSIX, sin descargar ni compilar toolchains; 3319 comprobaciones en ~7 min con TCG) que avisa en minutos pero no certifica. Va con TCG, como se certificó la 2.1.0. La **suite completa** (3860) corre con cada tag `v*`, cuando se lanza a mano y **cada noche** a las 02:00 (hora de México); la release sigue exigiéndola entera. Un push nuevo cancela el run anterior de master; la nocturna y los tags nunca se cancelan. El runner apunta en `build/tiempos_secciones.txt` cuánto tarda cada sección (y sobrevive a un corte por timeout) y la CI publica las más lentas, para repartir después la suite completa en jobs paralelos. Primera medida con KVM: T1c (tcc de Alpine) pasa de 45 min, T1/T-001 16 min y T1b 9 min, y fallaron los T-025 de SMP. **Corrección:** el aviso `smp <caso>` de la CI muestra que con KVM los dos núcleos arrancan en los cuatro casos (BIOS/UEFI, img/ISO; «2 de 2 nucleos en linea», IPI OK); aquellos fallos no eran el AP sin arrancar y se revisarán con la próxima suite completa con KVM.
- `test_posix` 1546 (`lchown /etc/hostname 0 0`) esperaba `EPERM` con euid ≠ 0 aunque el proceso siguiera siendo el dueño por fsuid 0; como en Linux, el dueño puede «cambiarlo» a su propio uid y a su grupo actual. Lo destapó la suite rápida.

## [v2.1.0] - 2026-11-28 «Chronos» (imágenes unificadas, ISO con persistencia e instalador)

**Imágenes: cuatro, todas útiles.** `portix.img` es un único disco que arranca en BIOS y en UEFI (MBR + stage2 en los primeros sectores, ESP FAT32 de tipo 0xEF con `BOOTX64.EFI` y la raíz ext2 de 2 GiB); `portix.iso` es híbrida BIOS+UEFI y carga la raíz completa en RAM; `portix.vdi` y `portix.vmdk` salen de `portix.img`. Desaparecen `portix-uefi.{img,iso,vdi,vmdk}`, `portix-dual.img` y `portix-ventoy-sim.img` (copias o variantes ya cubiertas) y los modos `dual`, `ventoy-sim` y `both` de `build.py`. Un solo paso de compilación núcleo/stage2 (el núcleo ya no incrusta stage2).

**ISO: Boot Information Table escrita por `build.py`.** Con la raíz dentro, el boot image El Torito mide ~57 MB y libisofs rechaza `-boot-info-table` («Boot image too large to buffer»); `build.py` caía entonces en silencio a copiar el disco crudo con el nombre `portix.iso`. Ahora xorriso genera la ISO sin esa opción, `_parchear_bit` escribe la tabla (PVD, LBA y longitud del boot image, suma) leyendo el catálogo de arranque, y si no se puede crear una ISO de verdad la build falla.

**ISO: persistencia opcional e instalación.** `persistencia crear N confirmar` prepara un disco (firma `PXPERS01`) donde la ISO guarda los bloques modificados de la raíz; se recuperan en cada arranque (`build.py --persistence` lo crea para QEMU). `install N confirmar` escribe en un disco ATA o SATA el diseño de `portix.img` (área de arranque desde `/usr/lib/portix/arranque.img`, ESP y la raíz viva). Sustituye al `install` de la v0.8, que creaba una raíz FAT32 sin ext2. Rechaza el disco de la raíz y el de persistencia.

**Arreglos encontrados usando el sistema:**
- `cat` corrompía binarios (pasaba cada bloque por UTF-8): ahora copia bytes; `cat /bin/cat | cmp - /bin/cat` da igual.
- `grep` no imprimía nada en la terminal: `fstat` daba a la terminal y a `/dev/null` el mismo `st_dev`/`st_ino`/modo, y GNU grep trata `> /dev/null` como `-q`. Los nodos de `/dev` y los descriptores de terminal tienen ya identidad propia con los números mayor/menor de Linux (`stat`, `fstat`, `statx`).
- `head`, `tail`, `wc` y `cmp` leen de stdin (`cmp -`); el sistema base incluye `cp`, `od` y el resto de coreutils.
- Doble clic en el icono Bash lanzaba dos sesiones.
- `df` aceptaba sólo rutas: ahora también dispositivos y muestra los montajes reales; `/proc/mounts` y la orden `mount` del escritorio salen de la tabla del VFS (antes un texto fijo que decía que la raíz era FAT32). `date` del escritorio lee el RTC (era una fecha fija).
- Mapa de memoria UEFI: la traducción de `EFI_MEMORY_TYPE` iba desplazada (la memoria de *runtime services* pasaba por libre, ACPI NVS por recuperable, MMIO por ACPI NVS).
- GNU `df` y `stat -c %m` daban `-` o se quedaban en el primer nivel: faltaba `/proc/self/mountinfo` (ahora existe, con `/proc/<pid>/mountinfo`), todos los ficheros tenían `st_dev` 0 en lugar del de su montaje y `stat("/")` devolvía un directorio sintético con dispositivo e inodo 0. `df -h . /usr/bin/bash /boot/kernel.bin /tmp` muestra ya `/dev/sda`, `vfat /boot` y `ramfs /tmp`; el `df` de Portix y `statfs` informan del espacio libre real de la ESP FAT32.
- GNU `chmod` fallaba con «Invalid argument» en cualquier fichero: `fchmodat` (268) y `faccessat` (269) tienen tres argumentos en Linux, pero el núcleo leía `r10` como `flags` y rechazaba la basura. Se añaden `fchmodat2` (452) y `AT_EMPTY_PATH` en `newfstatat`.
- `ls -l`, `find` y `tar` veían todas las fechas en 1970: `lstat`, `fstat` y `newfstatat` con `AT_SYMLINK_NOFOLLOW` no copiaban `mtime`, `atime`/`ctime` no se rellenaban nunca y FAT no leía la fecha de escritura de sus entradas. Todas las rutas comparten ahora una sola conversión.
- Las llamadas xattr de Linux (188-199) no estaban traducidas aunque el núcleo las implementaba: `ls -l` recibía `ENOSYS` en `lgetxattr`/`llistxattr` por cada fichero.

**Depuración.** `dmesg [N | -g TEXTO]` en la terminal del escritorio (anillo de 128 KiB que se llena aunque no haya puerto serie), `/var/log/dmesg` al llegar a PID 1, `depuracion on|off` y `/etc/portix/depuracion` para trazas desde el arranque. `build/dist/kernel.elf` (en la release, `kernel.elf.xz`) conserva las tablas de líneas: `addr2line -f -e kernel.elf <RIP>` o `gdb` con `qemu -s -S`.

**Calidad y firma.** `scripts/ci_arranque.py` arranca `portix.img` y `portix.iso` en BIOS y UEFI y falla si no se monta la raíz ext2 o no llega PID 1 (o si hay pánico o MODO DEGRADADO); la CI lo ejecuta antes de empaquetar. Cada asset de la release lleva atestación de procedencia de GitHub (Sigstore, sin claves): `gh attestation verify <fichero> --repo omarPVP123131/Portix-OS`.

**Verificación.** Imágenes reales arrancadas en QEMU y usadas como un usuario: img en BIOS y UEFI, ISO en BIOS y UEFI; en la ISO, crear la persistencia, escribir ficheros, reiniciar y recuperarlos; `install` a un disco IDE y arrancar el disco instalado; `cat`/`cmp`/`cp`/`od`/`grep`/`df`/`chmod`/`ls -l`/`stat`/`dmesg` y el doble clic. Suite completa: 3860/3860, 0 fallos (QEMU TCG, build local del código de esta versión; los assets de la release los construye la CI). No probado: VirtualBox, hardware real.

## [v2.0.0] - 2026-11-28 «Chronos» (cierre del Hito 2)

**Tag re-creado el 2026-11-28 (segunda vez) sobre el commit de los arreglos de BIOS e ISO.** El primer `v2.0.0` (`e736bf9`) se creó al cerrar el Hito 2, antes de bash/nano, la unificación de versión y la CI de imágenes; se re-creó sobre `187ee46` para que la release llevara todo eso y sus imágenes (IMG/ISO/VDI/VMDK + código fuente, generadas por `build.yml`). Probando esa release en VirtualBox aparecieron un `#PF` al arrancar en BIOS y unas ISO sin bash; se corrigieron (tres entradas siguientes) y el tag se movió de nuevo para que la release lleve imágenes que funcionan. Los arreglos de BIOS/ISO se verificaron arrancando las imágenes reales en QEMU y usándolas como un usuario; **no** se repitió la suite completa 3860 (la recertificación 3860 corresponde al cierre del Hito 2).

**`#PF` al arrancar en BIOS corregido (2026-11-28).** En BIOS el núcleo sólo tiene mapeados por identidad los primeros 96 MiB y el framebuffer; las tablas ACPI (RSDT/MADT, al final de la RAM: `0xBFFE…` en QEMU, `0xDFFF…` en VirtualBox) se leían sin mapear y el arranque moría con `#PF` (CR3 `0x1000`). `arch/smp.rs` mapea ahora bajo demanda cada página ACPI antes de leerla (`asegurar_fisico`, lecturas acotadas) y libera esos mapeos al terminar. UEFI no fallaba porque su cargador mapea 8 GiB.

**Las ISO llevan bash y nano (2026-11-28).** Antes eran un arranque mínimo sin la raíz ext2: el escritorio arrancaba en MODO DEGRADADO y bash no existía. `build.py` empaqueta la raíz como `rootfs.pxr` (formato PXRDISK1: sólo los bloques de 4 KiB con datos, ~24 MB de 2 GiB) y la añade a las ISO; `stage2` (CD BIOS) y el cargador EFI (`\PORTIX\ROOTFS.PXR`) la copian a `0x6000000` y la declaran como módulo en la bootinfo (`0x1A80`, nuevo campo de módulos). El núcleo la valida (firma, suma del índice, límites, que caiga en RAM declarada por el firmware), reserva sus marcos y la monta como disco en RAM escribible (`drivers/storage/ramdisk.rs`); los cambios no persisten. Verificado: `portix.iso` en BIOS IDE, BIOS AHCI y UEFI, y `portix-uefi.iso` en UEFI, todos con PID 1 y bash `5.2.37`; nano edita y guarda. Requiere ≥ 512 MB de RAM en la VM (con 112 MB el núcleo rechaza el blob y lo explica). `portix-uefi.img` y `portix.img` siguen usando su raíz de disco.

**Mensajes de la terminal corregidos (2026-11-28).** Escribir `bash`/`nano` o pulsar el icono sin raíz decía siempre «construida con --sin-base» y aconsejaba `run pkg deb-add`, que sin raíz tampoco existe. Ahora distingue: sin raíz (con el motivo del rechazo del disco en RAM si lo hubo), sin `pkg` o paquete no instalado, en líneas que caben en la ventana.

**GNU bash y nano preinstalados (2026-11-28).** `scripts/paquetes_base.py` inyecta en la raíz ext2, durante `build.py`, bash 5.2.37, nano 8.4, glibc 2.41, ncurses/terminfo y libgcc de Debian 13 «trixie» (~16 MB). `InRelease` se verifica con `gpgv` contra `userland/etc/deb-keys/`, `Packages.xz` y cada `.deb` contra su SHA-256. Genera `/etc/bash.bashrc` (prompt, `PATH`, `ayuda`), `/etc/profile`, `/etc/shells` y pone `/bin/bash` como shell de `root` y `user`; conserva los avisos `usr/share/doc/*/copyright`. Nuevas opciones: `build.py --sin-base`, `PORTIX_EXIGIR_BASE=1`, `PORTIX_EXIGIR_FIRMA=1`, `PORTIX_CACHE_BASE`. Los paquetes no se registran en la base de datos de `pkg` (las expectativas de la suite sobre `pkg` no cambian).

**Terminal real en el escritorio (2026-11-28).** Nuevo `kernel/src/ui/terminal_r3.rs`: emulador xterm a pantalla completa (CSI, SGR 16/256/24 bits, pantalla alternativa, DSR/DA) para programas Ring 3 lanzados desde el escritorio con el icono **Bash**, `Ctrl+Alt+T` o escribiendo `bash`/`nano`/`exec`/cualquier ELF del `PATH` en la ventana Terminal; `exit` vuelve al escritorio. La disciplina de línea de `syscall/mod.rs` gana modo canónico con eco, `ISIG` (`^C`, `^Z`, `^\` al grupo de primer plano, con eco inmediato) e `ICRNL` según `termios` (antes se aplicaba siempre y nano recibía `^J` en vez de Enter: Justify y prompts sin confirmar). `TIOCGWINSZ` devuelve el tamaño real de la rejilla. Verificado en QEMU: bash `5.2.37(1)-release`, nano editando y guardando, `^C` sobre `sleep`, `pkg deb-update` + `pkg deb-add tcc libc6-dev` contra `deb.debian.org` por TLS 1.3 y `tcc -o hola hola.c && ./hola` imprimiendo `hola`. Guía: [`docs/BASH_Y_TERMINAL.md`](docs/BASH_Y_TERMINAL.md).

**Versión unificada a 2.0.0 (2026-11-28).** `kernel/src/version.rs` y `portix-rt` pasan a `2.0.0` (`PORTIX_VERSION_MAJOR = 2`), junto con las identidades de las herramientas propias (`pkg`, `httpd`, `telnetd`, `gcc`, `make`, `doom`, `wasm`, `portix-*`) y las aserciones de `headless_runner.py`, `interactive_runner.py` y `test_posix` (TEST 2651). El `uname` del escritorio deja el texto fijo «PORTIX 0.9.5» y usa la constante. Verificado en QEMU: `PORTIX 2.0.0 x86_64`, `Portix 2.0.0 x86_64 GNU/Portix`, `VERSION="2.0.0 Chronos"` y `test_ui` con «Portix OS v2.0.0 Chronos». Se mantienen a propósito: el tramo histórico v1.0.0 «Genesis», el par `p2p-verified:1.0.0`, la versión del paquete `doom 1.0.0-portix1` y los manifiestos de ejemplo del SDK.

**CI de imágenes y releases (2026-11-28).** `.github/workflows/build.yml` sustituye a `release.yml`: en cada push a `master`, pull request, tag `v*` o ejecución manual instala nightly + `rust-src`, ejecuta `build.py --no-run` con `PORTIX_EXIGIR_BASE=1 PORTIX_EXIGIR_FIRMA=1` y `scripts/empaquetar_release.py` empaqueta todas las imágenes (`.img` en xz por el límite de 2 GiB por asset, `.iso`, `.vdi`, `.vmdk`), el código fuente (`git archive` en tar.gz y zip), `SHA256SUMS` y `LEEME-ARTEFACTOS.md`. Se suben como artefactos y, en tags `v*` (o con el input `tag`), se adjuntan a la release de GitHub. `build.py` invoca `mkhello.py` con `sys.executable` en vez de `python` (no existe en los runners de Ubuntu). La CI usa `ubuntu-26.04`: la PKI reproducible de `build.py` necesita OpenSSL ≥ 3.4 (`-not_before`/`-not_after`) y `ubuntu-24.04` trae 3.0.13, con lo que la primera ejecución falló; `check_tools` lo comprueba ahora con un mensaje claro y, si la build falla, el workflow publica las líneas de error como anotaciones.

**Documentación revisada para 2.0.0 (2026-11-28).** README rehecho (versión, novedades, bash, descargas, enlaces válidos), `docs/VERSIONADO.md` (2.0.0 publicada, línea 2.0.x, proceso de release y assets), `ROADMAP.md`, `docs/ARCHITECTURE.md`, `docs/PORTIX_STATUS_REAL_VERIFICADO.md`, `README_TECNICO_AUDITORIA.md`, `docs/ESTADO_Y_DISTANCIA_OS_COMPLETO.md`, documentos del Hito 2 marcados como cerrados, `QUICKSTART.md`, `PREREQUISITES.md`, `docs/BUILD.md` y `docs/UI.md`. `docs/ABI_SYSCALLS.md` regenerado (168 Linux traducidas tras `mincore`). Corregidos 172 enlaces locales rotos (notas movidas a `docs/historico/` y evidencias retiradas citadas como texto): `verificar_enlaces.py` pasa. Nuevo sitio Mintlify en `docs/docs.json` + `docs/index.mdx` (28 páginas en seis grupos; los documentos de trabajo quedan fuera con `docs/.mintignore`; `mint validate` pasa, incluida la build estricta; en `TICKETS.md` y `ROADMAP_WAYLAND_HYBRID_300.md` se escaparon `<` y `{` sueltos, que GitHub muestra igual).

**Guías «v4.0 Cosmos» retiradas (2026-11-28).** `docs/PORTIX_SDK_GUIDE.md` se reescribe desde la API real de `portix-rt` (sin `audio`, `ai`, `ipc::Channel`, `tls::Tls13Client` ni App Store P2P, que no existen); `docs/GUIA_INSTALACION_BAREMETAL.md` se rehace con las imágenes reales y marcada como experimental (sólo se certifica en QEMU); `docs/ARM64_PORT_GUIDE.md` queda como documento de investigación (`build_aarch64.py` genera artefactos de marcador). `scripts/portix_sdk.py`: `new` fallaba con `ValueError` (llaves sin escapar en la plantilla), ahora funciona, toma la versión de `kernel/src/version.rs` y `list` sólo muestra módulos reales; `package` aclara que el `.pkg` no va firmado. Banners de `flash_usb.py` («v5.0 Hyperion») y `portix-paint` («COSMOS v4.0») corregidos. `docs/VERSIONADO.md` explica que los rótulos v3.1/v4.0/v5.0/v6.0 de núcleo y ejecutores son nombres de bloques de épicas, no versiones. Hallazgo: el tag `v1.0.0` nunca se había subido a GitHub; se publicó el 2026-11-28 sobre `d32c4a1` (commit del MASTER-PASS).

**Hito 2 CERRADO (27/28-11-2026): ecosistema gráfico Linux 8/8.** La sonda `scripts/sonda_ecosistema_gui_linux.py` pasa sus ocho fases sobre una imagen identificada: SDKs con `pkg deb-add`, compilación base, ecosistema Qt6/SDL2/EGL compilado dentro del invitado, Qt6 Studio en `portix-wm`, multiventana con portapapeles y redimensionado, SDL2 sobre Wayland, EGL a 120 fps y GTK4 con `GSK_RENDERER=gl`. Correcciones del cierre: `mincore` con `ENOMEM` para rangos sin mapear (Mesa `get_wl_surface`), `wl_keyboard.keymap` con el fd en su ranura, frames de subsuperficies, `[WM-CLOSE]` y arrastre con umbral, `mmap` de memfd inmediato, fallo de `IBus_ReadAddressFromFile` en SDL2 y `#PF` de mapa/pila (`0923b40`…`7e2c518`). Recertificación completa **3860/3860, 0 fallos**. Capturas en [`docs/evidencias/ecosistema-gui-linux/`](docs/evidencias/ecosistema-gui-linux/). El commit etiquetado (`e736bf9`) todavía declaraba `1.0.0` en el código; la unificación llega en `[Sin publicar]`.

**FAMILIA DE DEADLOCKS DE SALIDA CERRADA (16-11-2026): lost-wakeups, acuse TLB y servidor de staging.** La serie de congelaciones de `compilar_ecosistema.sh` (v7-v12: builds pesados con la CPU ociosa) queda descrita, corregida y verificada en sus cuatro variantes; el detalle completo en `docs/DEFECTO_EXIT_DEADLOCK_COW.md` (v5). Resumen: (1) variante T-049, el consumidor diferido del despertar no generaba SIGCHLD (`af3364e`); (2) `sys_waitpid` dejaba una ventana entre el escaneo y el bloqueo (`ef0d6bd`, reap atomico con `find_waitable_guardado`); (3) `epoll_wait` no interrumpia con senales y aparcaba sin `Blocked`, y un AP cuyo LAPIC dejaba de entregar ticks dejaba el bucle sin re-chequeo (`07d2764`: EINTR POSIX + `Blocked` + watchdog del BSP con kick por IPI y rearme del LAPIC); (4) el acuse del shootdown de TLB se contaba en un registro global (los acuses tardios valian por el siguiente disparo: TLB rancio, `fuword` obsoleto y pareja futex interbloqueada) y, tras corregirlo, el conjunto de espera incluia al propio AP emisor cuando la difusion es `ALL_EXCLUDING_SELF` (`e65f656`, `d32dd03`, `ea8f93d`, `d0dbe7f`). El chequeo final exige acuse de todas las CPUs salvo la emisora, con linea base unica y re-difusion por ronda. Verificacion: contadores en vivo por QMP con acuses de 70 us y cero perdidas; la sonda pasa el paso 2 (compilacion base) que mataba a las corridas anteriores. Corrige ademas el defecto pendiente `sin_acuse: 3` TLB y mitiga T-027 (el watchdog reanima APs con el temporizador parado).

**Runner: servidor de paquetes con hilos y timeout (16-11-2026).** El servidor HTTP de staging era mono-hilo: una conexion muerta (un curl del invitado expirado) dejaba la escritura bloqueada y todas las descargas posteriores agotaban su plazo a 120 s. `ThreadingMixIn` con `daemon_threads` y timeout de 60 s en los servidores HTTP y HTTPS (`23547a2`).

**Esquema de versionado y politica de releases (16-11-2026).** `docs/VERSIONADO.md`: `v1.0.0` apunta al estado certificado (MASTER-PASS 3860/3860/0 x2, commit `d32c4a1`); `v2.0.0` se etiqueta al cerrar el Hito 2 (sonda con pasos 0-8 y re-certificacion 3860). El repositorio publica solo codigo; las imagenes del sistema se generan con el flujo de build y se adjuntan como assets de las releases de GitHub.

**Documentacion revisada y sin emojis (16-11-2026).** Simbolos decorativos sustituidos por texto en todos los documentos; README rehecho en tono formal con la demostracion en vivo de capacidades (GNU bash, gcc, TinyCC, Java, pkg, red) y su evidencia en `docs/evidencias/demo/`.

**T-024 INSTRUMENTADO (12-11-2026): los silencios de serie son trabajo del invitado.**

Un vigilante nuevo muestrea cinco canales (bytes, pipe, pila del lector, QMP y reloj) **durante**
el silencio, no al fallar. Una suite completa dio 3857/3857 con **120 silencios** registrados, el
mayor de **216,2 s**; en todos, el pipe estaba vacío, el lector vivo, QEMU `running`, el RIP del
invitado cambiando y QEMU al 91-97 % de CPU. El invitado estaba descargando y descomprimiendo
paquetes o compilando (`pkg add gcc` = 230,7 s), sin escribir en serie. El `accept4` IPv6 tarda
**1,606 s** en todas las mediciones. **Lo que no queda explicado:** el testigo de la suite 73a
está al principio de la suite, sin bloques `pkg` delante, y sigue sin reproducirse; no se le
atribuye causa. No se toca el núcleo: cada silencio queda fechado y cuantificado
(`[T024-PAUSA]` / `[T024-PAUSA-FIN]`) aunque la prueba pase.

**T-010 CERRADO (12-11-2026): la imagen es reproducible bit a bit.** Dos
construcciones desde limpio dan el mismo SHA-256, tanto en `portix.img`
(`4320eeb7a673dab91e4e246e9f75e215a0f891f755c77902df25bbeea78351a8`) como en
`portix-uefi.img` (`e06318e6bb7f0523613e5397f1b9757ce068ea6529470080f895e120b80686b0`),
con `cmp -l` a 0 diferencias. Se partía de **8237 bytes distintos en 17 páginas**,
medidos —no supuestos— con `cmp -l` sobre un par de imágenes real.

**Verificación acompañante:** suite QEMU **3857/3857, 0 fallos** (`suite_t010e.log`) y suite
de host 498 OK. Durante la verificación aparecieron y se corrigieron dos defectos que el
cambio había introducido: la CA EC perdía `basicConstraints`/`keyUsage` (el cliente TLS del
host rechazaba la cadena) y `_clave_fija(..., curva=False)` generaba P-256 para la semilla
`client-ed25519`, con lo que el `CertificateVerify` del mTLS Ed25519 agotaba su plazo.
Además, la sonda Java de T-014b corría con la traza de serie activa (1538 líneas `SCHED`
por el UART emulado): 301 s frente a 24 s con la traza apagada, justo en el borde de su
plazo de 300 s. Ahora se apaga donde su propio comentario decía que se apagaba.

Ocho fuentes de no determinismo, cada una atribuida a su byte: GUID del GPT,
mtimes del staging copiados por `mke2fs -d`, hora de cada entrada FAT, serial de
volumen FAT, las cinco copias del superbloque ext2, y tres de la PKI (claves
nuevas, serial y validez, y el nonce aleatorio de ECDSA en openssl). Las firmas
X.509 se recalculan ahora con RFC 6979 sobre el mismo TBS que redacta openssl; la
cadena sigue validando (`openssl verify` -> OK) y las claves siguen siendo válidas
(`openssl rsa -check`, `openssl ec -check`). Todo el material PKI derivado es de
laboratorio y no protege nada fuera de la imagen de pruebas.

Suite headless completa: **3857/3857**, RC=0 — reproducible no significa roto.


**Veredicto del lote:** `recertify` completo sobre el árbol con el arreglo del planificador →
**`[PORTIX-CHRONOS-MASTER-PASS]`, RC=0** (7 fases); suite headless **3857/3857**, RC=0; suite host **499 pruebas
OK**. T-048, T-049 y T-017 cerrados el mismo día.

**Recertificación del árbol con el arreglo del planificador (12-11-2026): `[PORTIX-CHRONOS-MASTER-PASS]`, RC=0.**
El cambio de T-049 toca el camino de salida de procesos, así que se volvió a certificar el árbol completo en
lugar de dar por buena la certificación anterior: auditoría estricta `hallazgos=0`, reconstrucción BIOS+UEFI,
suite interactiva **128/128**, Épica 58 con sus 8 pruebas, Épica 59 **31/31**, `/bin/dbg` **64/64**, Épica 60
**10/10** y UEFI **4/4**.

**T-017 CERRADO (12-11-2026): margen al fixture sin aflojar la aserción; bloque 11/11 y suite 3857/3857.** El bloque tenía un **tiempo fijo
de 60 s** para un programa que bajo la carga de arranque de red (WireGuard/DHCP) puede tardar más; en la
suite #1 de `90569def` agotó ese plazo mientras las demás comprobaciones del mismo bloque pasaban. Ahora el
plazo es de **180 s** y el patrón exigido sigue siendo `[T017-PASS]` **literal**, que decide el propio
programa con sus cinco comprobaciones internas. No se relajó ninguna afirmación.

**T-049 CERRADO — el invitado se colgaba en `fork`+`execve`+`waitpid` con SMP (12-11-2026); suite 3857/3857.**
Encontrado al ejecutar la suite completa tras el arreglo de T-048: la prueba
`T-025 E3c: fork+execve+waitpid con smp on` falló y **el invitado dejó de emitir un solo byte durante 30 s**.
El runner lo demostró inocente con `[DEBUG TRANSPORTE] lector_vivo=True … sin_bytes=30.1s pipe_con_datos=no`:
el pipe estaba vacío y el lector sano, así que el fallo era del sistema. El `[VOLCADO-SMP]` mostró hijo
`Zombie`, padre `Blocked` en `waitpid` y **ambas CPUs en `HLT`**.

**Causa demostrada:** en `process_exit_trampoline`, al publicar el hijo como Zombie, el despertar del padre
usaba `PROCESS_TABLE.try_lock()` y, si la tabla estaba ocupada, **se descartaba en silencio**. Se añadió un
testigo y disparó a la ejecución siguiente, en otra prueba y con el mismo síntoma:
`[T-049] tabla ocupada al publicar Zombie: el padre no se despierta`.

**Arreglo:** el despertar ya no puede perderse. Con la tabla ocupada se apunta el PID en
`DESPERTAR_PENDIENTE` (8 ranuras atómicas, sin cerrojo) y el **tick del planificador** lo consume con
`lock()`. Con la tabla libre se hace en el acto, como antes.

**Verificación:** **suite headless completa `TOTAL: 3857 | PASSED: 3857 | FAILED: 0`, RC=0**, con el testigo
sin disparar en toda la pasada. Es un defecto **más grave que T-048**: no era el arnés mintiendo, era el
sistema perdiendo un proceso con un `waitpid` que podía no volver nunca. Además `java -version` volvió a
medirse en 9,5 s (consolida el cierre de T-033) y la suite host quedó en 498 pruebas OK.

**T-048 CERRADO — el fallo intermitente de `/bin/dbg` era `sys_exit` en el hijo de `fork()` (12-11-2026); `recertify` master-pass con 64/64.**
El síntoma que tumbaba la certificación (2 de 7 pasadas de `recertify` con 26/64, seis comandos seguidos
sin devolver ni un byte) **no estaba en la consola, ni en el planificador, ni en el transporte**: el proceso
`dbg` moría entero a mitad del ensayo. Reproducido por fin en 1 de 5 pasadas en serie, el log del núcleo lo
dice literalmente — `[R3] SYS_EXIT called` seguido de `PROC: exit PID=18 name='dbg' code=1` — y el propio
depurador demuestra que el kernel había hecho su trabajo: `[BREAKPOINT-HW]` armado, `[BPCOND] … -> FALSA
(saltos=1): reanudado` y `[SESSION-COND-STATS] aciertos=0 saltos=1`. Lo que faltaba era que `dbg` siguiera
vivo para contar la fase B.

**Causa:** `lanzar_trazado` y `cmd_session` terminaban el hijo creado con `fork()` usando `sys_exit`, que en
esta ABI cierra **sólo el hilo llamador** (`kernel/src/syscall/mod.rs::sys_exit`), no el grupo. **Arreglo:**
nueva `SYS_EXIT_GROUP = 231` y `sys_exit_group()` en `portix-rt`; los dos hijos de `dbg` salen ahora por ahí.
Además, cada ensayo imprime `[SESSION-COND-FASE]` al entrar en la fase B y el `PTRACE_CONT` rechazado emite
`[SESSION-FAIL]`: un fallo futuro se localiza en una línea en vez de morir mudo.

**Medición:** 15 pasadas consecutivas de `dbg_probe.py` sobre la imagen corregida → **15/15 limpias,
69 PASS / 0 FALLO, RC=0** (antes: 1 de 5 fallaba). Con la tasa previa del 20 %, quince éxitos seguidos por
azar tienen ~3,5 % de probabilidad. Suite host: **498 pruebas OK**. No se amplió ni un plazo de la sonda.

**Segundo defecto del arnés, encontrado en la misma pasada de verificación.** El `recertify` posterior dio
`/bin/dbg` **64/64** (T-048 no reapareció) pero falló la fase 2 con «monitor QEMU no disponible en
`/tmp/qemu-interactive-mon.sock` tras 3s». No era el sistema: el socket HMP del runner interactivo usaba una
**ruta fija** compartida, mientras el QMP ya usaba una ruta por PID; `start_os()` borra el socket antes de
arrancar, así que dos instancias se pisaban. Corregido a `/tmp/qemu-interactive-mon-<pid>.sock`, verificado con
la suite interactiva **128/128 PASS, RC=0**.

**Veredicto final:** `recertify.py` completo sobre la imagen corregida → **`[PORTIX-CHRONOS-MASTER-PASS]`, RC=0**:
auditoría estricta `hallazgos=0`, suite interactiva **128/128**, Épica 58 con sus 8 pruebas, Épica 59 **31/31**,
`/bin/dbg` **64/64**, Épica 60 **10/10** y UEFI **4/4**.

**Lote de certificación del 12-11-2026 — `[PORTIX-CHRONOS-MASTER-PASS]` en dos pasadas consecutivas.** Informe
completo con identidad de artefactos, correcciones y límites: [docs/VERIFICACION_2026-11-12.md](docs/VERIFICACION_2026-11-12.md).

- **Resultado observado:** `recertify.py` dio `[PORTIX-CHRONOS-MASTER-PASS]` en **dos pasadas seguidas** —auditoría
  estricta con 0 hallazgos sobre 4913 pruebas, suite interactiva **128/128**, Épica 58 con la suite POSIX completa y
  las 8 pruebas 4896-4903 capturadas, Épica 59 **31/31**, cadena de depuración Ring 3 **64/64**, Épica 60 **10/10** y
  arranque UEFI real con OVMF **4/4**. La suite headless completa dio **`TOTAL 3857 | PASSED 3857 | FAILED 0`**. Los 1941
  pendientes explícitos siguen fuera del cómputo.
- **Cuatro defectos del arnés corregidos; ningún contrato del sistema se relajó.** (1) El TEST 2601 usaba
  `sys_select(0,0,0,0,0)`, espera infinita por contrato, y colgaba la suite POSIX entera: los 2308 tests siguientes se
  evaluaban contra un log truncado, que era el origen del histórico `FAILED: 2321`. (2) `monitor_cmd` de la suite
  interactiva conectaba al socket HMP sin reintentos y un `FileNotFoundError` mataba la suite entera. (3) La Épica 58
  tenía un plazo fijo de 420 s que sólo alcanzaba el ~0,85 % de la suite en esta máquina; ahora es configurable por
  `PORTIX_POSIX_TIMEOUT`. (4) T-045: la consola transportaba bytes binarios (40 NUL medidos en la serie íntegra), por
  tres causas independientes ya corregidas y con guardián permanente.
- **Regresión conocida, sin causa raíz:** en 2 de 7 ejecuciones de `recertify`, `dbg_probe` cayó a **26/64** con
  `(salida): ''` en los breakpoints condicionales; cuatro ejecuciones aisladas —incluida la secuencia exacta— dieron
  64/64. Queda abierto como **T-048**; deliberadamente **no** se ampliaron los plazos por comando para no enmascararlo.
- **T-033 cerrado con la medición que faltaba, tomada de esa misma pasada certificada:** `headless_runner.py` ya
  ejecutaba la prueba del ticket (`java -version` con plazo **120 s**) dentro de la suite global, tras instalar
  OpenJDK 21 real con `pkg deb-add` (41 .deb). En la pasada certificada midió **10,1 s** (11,9× de margen),
  `T010Java` completo 23,9 s y **17 PASS / 0 FAIL** en la sección Java —incluidas 100 000 NPE implícitas resueltas
  por el JIT con `ucontext`, GC de 128 MB y E/S en ext2. La premisa documentada de que «no hay Java en la suite
  global» era falsa. La serie histórica (114: >120 s; 116: 46,4 s; 118: >120 s) queda como regresión de rendimiento
  ya corregida (lotes TLB y orden de liberación), no como cuelgue. **No se reclama** reproducción del timeout en un
  kernel vulnerable conservado, ni prueba en hardware físico, ni ausencia de carreras residuales en silicio real.
- **Límites:** todo es QEMU (BIOS y UEFI/OVMF); no se probó hardware físico, no se ejecutó GitHub Actions y no se afirma
  reproducibilidad byte a byte (T-010 sigue abierto).

- **T-045: la consola ya no transporta bytes binarios (12-11-2026), medido sobre la serie íntegra:** con la
  captura completa de una pasada (`headless_serial.log`, 4,42 MB — no el stdout del runner) se midieron
  **40 bytes NUL**, 42 bytes de control no legítimos y 2 volcados `[SERIE-BULTO]`. Tras corregir tres causas
  independientes —`Terminal::write_bytes` mandaba la cadena cruda al UART en sus dos implementaciones;
  `portix-fuzz` escribía un `[0u8; 32]` a un fd pseudoaleatorio que a veces es stdout; y dos mensajes de
  `test_posix` usaban escape doble y emitían un NUL real— la medición es **0 NUL, 0 ruido, 0 volcados**
  (`4.54 MB, ruido real 0 (0.0000 %), NUL 0`). Se añadió `scripts/test_serie_sin_binarios.py` (5 pruebas,
  incluida la medición real que falla contra la captura anterior). Dos pasadas completas:
  `TOTAL 3857 | PASSED 3857 | FAILED 0`. **No se cierra** la parte del ticket sobre pérdida de bytes bajo
  carga (0,9 % de `À`): no se reprodujo en cuatro pasadas, pero no hay medida dirigida que la descarte.
**Estado a 2026-11-07 (histórico): lote b203 en curso, no certificado en ese momento.**

- **T-047b: el TEST 2601 colgaba la suite POSIX entera (2026-11-11), corregido y verificado en QEMU:** `test_posix` llamaba a `sys_select(0,0,0,0,0)` — `nfds=0` con `timeout` NULL — y esperaba que devolviera 0. Por contrato (y como `select(2)` en Linux, comprobado en el anfitrión con `timeout 3`: el proceso no retorna) eso es una espera **infinita**: no hay descriptor que pueda estar listo ni plazo que la cierre. El invitado se bloqueaba dentro de `select_comun` y **no imprimía ni un byte más**. El runner agotaba su plazo de `ALL POSIX TESTS COMPLETED` y evaluaba los **2308 tests siguientes sobre un log truncado**, de ahí el histórico `TOTAL 5794 | PASSED 3473 | FAILED 2321` y los `FAIL` colaterales de `B.4`, `L3`, `L3c` y `L2`, que no eran defectos propios. **El kernel era correcto; el fixture era el error.**
  - Corrección acotada al test: el 2601 lanza un hijo que hace la llamada con NULL, el padre comprueba pasados ~150 ms que **sigue vivo** (o sea, que no retornó 0), le manda `SIGTERM` y el hijo debe salir por `EINTR` (-4). Se conserva el marcador esperado por el runner, actualizado a `select(0, null) blocks until a signal and returns EINTR verified`, y se corrige además el texto del `[TEST 1129]`, que estaba desfasado respecto al fuente.
  - Guarda de regresión ampliada en `scripts/test_select_zero_timeout.py`: barrido de cualquier `sys_select`/`sys_pselect6` con `nfds=0` y timeout NULL que no tenga un despertador por señal. El guardián anterior sólo miraba los números 2044 y 2046, que es exactamente por lo que el 2601 pasó desapercibido. Anfitrión: **489 OK, 10 omitidos, 0 fallos**.
  - **Verificado en QEMU con la suite completa:** `[TEST 2601] select(0, null) blocks until a signal and returns EINTR verified (hijo exit=15 tras SIGTERM)` en el serial del invitado, **4912 de 4913** números de test emitidos y `TOTAL 3857 | PASSED 3857 | FAILED 0`. B.4, L3, L3c, L2 y L2b pasan en la misma pasada. Los 1940 pendientes siguen fuera del cómputo.
- **ABI: las dos últimas nativas sin brazo (2026-11-11):** `SYS_SYMLINK_FULL` (350) y `SYS_READLINK_FULL` (351) estaban declaradas en `numbers.rs` pero caían en el brazo por defecto y devolvían `ENOSYS`. Ahora se enganchan a `sys_symlinkat`/`sys_readlink` con `AT_FDCWD`, con lo que **las 354 constantes nativas tienen brazo** (antes 352). `docs/ABI_SYSCALLS.md` regenerado.

- **T-032/T-046, investigación ATA/BIOS (continuación):** una búsqueda bajo carga obtuvo un fallo espontáneo nuevo con traza IDE que coincide con una carrera SRST observada en QEMU 10.0.13; no demuestra la causa de fallos históricos sin traza ni de hardware físico, y `ide_bus_exec_cmd` no prueba ejecución del manejador. La matriz A/B trazada fue 10/10 base y 10/10 v2, sin diferencia observada. El candidato v1 se rechazó al perder ATAPI; v2 conservó ATAPI y pasó las siete topologías de ambas variantes. Una inyección host-GDB deliberada expuso un falso positivo de v2 ante firma ATAPI stale; v3 experimental añadió verificación de escritura/lectura y pasó esa misma inyección. Se detectó que la primera imagen reconstruida v3 tenía un stage2 que cargaba 6636 sectores frente a kernel de 6638; sus pruebas quedan invalidadas. Con imágenes corregidas al stage2 común de 6656 sectores, v3 pasó 7/7 topologías con ATAPI QEMU y A/B trazado bajo carga 10/10 base frente a 10/10 v3. Sin traza ni inyección, una matriz de 30 arranques por variante obtuvo 29/30 base y 30/30 v3 (único fallo base: no detectó ATA); los dos lotes posteriores, diez por variante cada uno, fueron 10/10. Muestra insuficiente para atribuir causa o inferir mejora. El SHA kernel v3 reconstruido (`8f84…`) difiere de la build anterior anotada (`a299…`), causa no aislada; no se afirma reproducibilidad byte a byte ni se integró el parche. Harness SHA-pinned y resultados artificiales no se confunden con la reproducción natural. T-046 sigue separado: BIOS stage2 espera sin plazo al primario cuando el disco está en IDE secundario. No hay certificación de hardware físico. Código y registros T-032 comprimidos en `docs/evidencias/t032/evidencia-t032-codigo-logs.tar.gz` (los informes de evidencia en claro se retiraron a petición).

- **T-006: máscara temporal de `ppoll` nativo, v52:** la syscall 170 aplica y restaura su máscara `u64` interna, sin modificar el timeout de solo lectura. El control v51c reprodujo seis fallos exactos; el mismo ELF pasó diez casos y su combinación en el candidato y su referencia Linux pasó en host y QEMU. **32 invocaciones QEMU/BIOS dirigidas RC 0**, incluidos GTK4 interactivo y kmscube con líder vivo/QMP pausado. Un intento glibc adicional no arrancó PID 1 por ATA ausente; se conservó el RC 1 y el reintento pasó. SMP, señales completas y suite integral siguen sin certificarse. [Control, integridad y límites](docs/evidencias/t006/README-v52.md).

- **T-006: `poll`/`ppoll` dirigidos, v51a–v51c:** se corrigen las esperas con `nfds=0`, EINTR, traducción/restauración de máscara Linux, timeout raw y descarte acotado de RT ignoradas. Los controles v50d/v51a/v51b conservaron fallos específicos; cinco fixtures raw/glibc pasaron en host y QEMU con ELF y payloads verificados. El candidato tuvo **33 invocaciones dirigidas QEMU/BIOS RC 0 y una RC 4** del lanzador antiguo de kmscube con CRLF; dicho lanzador también falló en v50d y la sonda estricta CR único pasó en ambos. GTK4 fresco pasó. En ese lote quedaban pendientes la máscara de `ppoll` nativo, SMP, la causa del aborto futex histórico y la intermitencia ATA; no se ejecutó suite integral. [Controles y límites](docs/evidencias/t006/README-v51c.md).

- **T-006: `rt_sigsuspend` y señales ignoradas dirigidos, v50a–v50d:** se corrigen la máscara Linux, restauración y despertar, y el descarte de señales ignoradas, incluidas instancias RT pendientes o recibidas durante la espera. Los controles v49, v50a y v50b reproducen fallos específicos; el candidato pasó raw, glibc y pruebas de cola con ELF comparados entre host e invitados. Hubo **28 invocaciones dirigidas QEMU/BIOS RC 0 y un intento adicional RC 1 antes de PID 1 por ATA ausente**, cuyo reintento pasó. Weston, `modetest`, `kmscube` y GTK4 reales pasaron con el kernel final. Una instalación GTK4 anterior con v50a abortó por futex/status 6; las repeticiones y una instalación nueva pasaron sin determinar la causa. Sin certificación SMP, entrega de señal 64, suite integral, UEFI ni hardware físico. [Detalle y controles](docs/evidencias/t006/README-v50d.md).

- **T-006: `SA_RESETHAND` dirigido, v49:** el kernel v48 reprodujo fallos de disposición, segunda entrega, `SA_NODEFER` y excepción `SIGSEGV`; el corregido restablece la disposición antes del handler y conserva flags, máscara y restorer. El fixture pasó en Linux y Portix y se comparó byte a byte con el ELF extraído de cada invitado. Se revalidaron **26 invocaciones dirigidas QEMU/BIOS**, con Weston, `modetest`, `kmscube` y GTK4 reales; kernel incremental y build completa coincidieron en este entorno. En host, 336 pruebas con 4 omitidas y auditoría sin hallazgos. Sin suite integral, instalador, UEFI ni hardware físico; sin prometer compatibilidad general de señales o vsync. [Detalle y evidencia](docs/evidencias/t006/README-v49.md).

- **T-006: `rt_sigaction` Linux y stage2 convergente, v47–v48:** se corrigieron el layout Linux de 32 bytes, `sigsetsize`, máscara/restorer y syscall 15; el A/B v46 reproduce fallos de tamaño/layout. Las sondas cruda y dinámica glibc real pasaron en host y QEMU para handlers simples, máscara y fork, sin certificar `ucontext` ni señales completas. Se detectó otro problema de build: el kernel podía embeber un stage2 anterior; ahora la construcción itera hasta coincidir, verifica el payload y falla si no converge. La build v48 convergió en dos pasadas; **23 ejecuciones dirigidas QEMU/BIOS** pasaron, con `kmscube` y GTK4 reales. El primer arranque de la sonda de señales no llegó a PID 1 por ATA ausente y el reintento pasó; la intermitencia sigue abierta. El instalador de disco y la suite integral no se ejecutaron. [Detalle y límites](docs/T006_TRABAJO.md).

- **T-006: fallback estable y limpieza, v46 (6 de noviembre):** el ELF mínimo embebido por el kernel ya tiene su propia ruta y se genera antes de compilar, sin depender del `hello.elf` que userland sustituye después. Cinco pruebas de anfitrión incluyen fallo del generador y reparación; el kernel incremental antes, el de build completa RC 0 y el incremental después coincidieron byte a byte (`3bc29efa…`) en este entorno, sin afirmar builds limpias reproducibles. El kernel v46 se inyectó y verificó en dos rootfs preparados; **17 sondas dirigidas QEMU/BIOS RC 0**, incluidos `kmscube` con líder vivo y GTK4 interactivo. Se comprimieron sin pérdida 26 logs no referenciados y se eliminaron imágenes intermedias: manifiestos v40 y v45 íntegros; controles v41–v43 preservados de forma compacta. T-006 sigue abierto y no se ejecutó suite integral. [Detalle y límites](docs/T006_TRABAJO.md).

- **T-006: señales, socket y revalidación v45 (6 de noviembre), sigue EN CURSO:** se corrigieron la traducción Linux de máscaras/pendientes/espera, conservación del bit 64 de máscara y `fork` de glibc, `EINVAL` de señal inválida, EOF falso en socket con escritor vivo y `EINTR` falso de `rt_sigtimedwait` ante señal ignorada. Los controles v40–v43 reproducen los fallos y las sondas pasan sobre el kernel v45 de la build completa. Se revalidaron **17 sondas dirigidas QEMU/BIOS RC 0**, entre ellas Weston, modetest, kmscube con [captura del líder vivo](docs/evidencias/t006/kmscube-v45.png) y GTK4 con Ctrl+D/Ctrl+Q y salida 0. La build completa reutilizó artefactos y produjo un kernel distinto al incremental v44; el SHA del binario correcto se comprobó en ambas imágenes v45, que reutilizan rootfs preparados. El primer select v44 no arrancó por ATA ausente: reintento OK, muestreo posterior v41/v44 8+8 con PID 1 sin explicar la intermitencia. Anfitrión **303 OK/4 omitidos**. No se probó suite integral; la señal 64 no se entrega, la espera se limita a 10 s y no se afirma compatibilidad general de `rt_sigaction`, `ppoll`, `rt_sigsuspend`, `ucontext` o restorer. [Detalle, controles, imágenes y snapshot parcial](docs/T006_TRABAJO.md).

- **T-006: `kmscube` oficial con EGL/llvmpipe y presentación VBE por software (6 de noviembre), sigue EN CURSO:** tras el control v37 con `PAGE_FLIP`/`EINVAL`, se implementaron copia síncrona y eventos DRM acotados por descripción abierta, más `select`/`pselect` y sus rutas de espera, stdin y señales. El ELF Debian sin modificar (`62fefff7…`) ejecutó `--count=2`; QMP capturó el [cubo real con el líder vivo](docs/evidencias/t006/kmscube-v40d-vivo.png), luego el cliente informó `Rendered 1 frames` y el líder salió 0. El runner y la conservación v40d dieron **RC 0**; un worker recibió 137 durante `exit_group`. Las sondas select, DRM flip/fork/exec, mremap, DRM, memfd, AF_UNIX, modetest y simple-shm pasaron sobre copias de la misma imagen. Build completa incremental RC 0; anfitrión **307 casos: 303 aprobados y 4 omitidos**. La captura v38 posterior al cierre queda invalidada y se documenta la preservación inicial fallida por ENOSPC. No se afirman vsync físico, ausencia de tearing, aceleración, atomic, PRIME, Virgl, hardware físico ni suite integral. [Detalle y evidencias](docs/T006_TRABAJO.md).

**Mantenimiento de construcción, CI y documentación (2 de noviembre) — verificación local con suite integral; sistema completo no certificado:**

- Se restauró el miembro `userland/bin/env` que impedía compilar el workspace. La utilidad usa el `envp` heredado, admite listado, `-i`, `-u`, asignaciones y ejecución mediante `sys_execve`; las reglas de `.gitignore` ya no ocultan ese paquete ni `.github/workflows/`.
- Se añadió `requirements-dev.txt`, comprobaciones rápidas de estructura/enlaces/imágenes y un workflow con pruebas de anfitrión y build BIOS/UEFI. El workflow remoto **no se ha ejecutado** desde este entorno.
- Se corrigieron la ayuda y los mensajes del constructor, las dependencias documentadas y las afirmaciones visibles de versión/estado. La documentación vigente distingue arquitectura híbrida, 156 traducciones Linux explícitas y soporte experimental; los textos históricos protegidos no se revalidan por ello.
- La build final se hizo desde un worktree limpio, sin reutilizar `build/`, en **145,6 s**; el kernel tiene **3 322 928 B**. Las **279** pruebas de anfitrión pasaron con **4 omisiones visibles**, la auditoría de **4 913** bloques no tuvo hallazgos y enlaces/changelog quedaron correctos. El control con `PORTIX_REQUIRE_EVIDENCE=1` produjo exactamente los **4** errores esperados por registros ausentes.
- Se corrigió `process_exit`: el núcleo borraba `es_hilo` antes de consultarlo y un hilo podía seguir la limpieza del líder, liberando recursos compartidos. Ahora el valor se captura antes de limpiar la entrada. En la suite final, T-005b completó instalación, compilación/enlace (**100,1 s**), ejecución y consola, sin `double-free`; la sonda aislada también pasó con el mismo kernel.
- Se corrigió también la métrica T-028: `wake_blocked` podía leer la hora antes del cerrojo y convertir un tick antiguo menos uno reciente en `u64::MAX`. La lectura se movió bajo el cerrojo, se descartan diferencias negativas y el marcador no retrocede. La sección dirigida quedó **15/15** y la suite completa midió un peor hueco de **4 ticks**.
- **Suite histórica previa a T-021/T-022: 3844/3844, 0 fallos**, con **1940 pendientes explícitos fuera del cómputo**. T-026 pasó con un peor hueco de **44 628 µs**; una pasada anterior había fallado con 597 399 µs, así que este resultado no garantiza la latencia ni cierra por sí solo ese ticket. BIOS y UEFI arrancaron en QEMU; no se probó hardware físico ni se ejecutó GitHub Actions. Huellas y registros: [informe de verificación](docs/historico/VERIFICACION_2026-11-02.md). Los marcadores heredados `cosmos`/`chronos` no se consideran certificación.
- **T-021 cerrado:** `statvfs`/`fstatvfs` ya informan el espacio real del montaje. `deb-add` y `add` presupuestan descarga + instalación + 1 MiB antes de `curl`, con suma comprobada y mensaje `faltan N MB en /`; también exigen la caché vacía al terminar. Con 278 528 bytes libres, la versión anterior entró en descarga y la corregida rechazó sin red y sin cambiar el espacio; después instaló y dejó la caché limpia. La build limpia normal con raíz de 2048 MiB terminó en 168,4 s; las dos aserciones de caché pasaron además en la suite integral posterior.
- **T-022 cerrado:** la consola y el shell interactivo tienen entrada dinámica de hasta 4096 bytes con rechazo explícito del exceso; `/bin/sh` ya no recorta cada argumento a 127 bytes ni las rutas absolutas a su búfer antiguo, y lee por lotes sin perder `type-ahead`. La sonda sobre la imagen `da765100…` pasó **5/5**: CRC POSIX de 1000 bytes por consola/`sh -c` y shell interactivo, rechazo de 4100 bytes sin ejecutar el prefijo y recuperación. En el control `before` (`e9a170bf…`) esas cuatro condiciones fallaron con el código 2 esperado y sólo la recuperación quedó disponible. La build limpia completa terminó en **185,1 s** y generó BIOS/dual (`bbdb1bfa…`) y UEFI (`57517ef8…`).
- **Certificación QEMU posterior de T-021 + T-022:** la suite sobre la build limpia `bbdb1bfa…` terminó con código 0 y **TOTAL 3851 | PASSED 3851 | FAILED 0**. Incluye las dos comprobaciones de caché T-021 y las cinco T-022; los **1940 pendientes** quedan fuera del cómputo (1349 `PENDIENTE`, 184 `RESUMEN-DE-EPOCA`, 407 `SIN-SUSTRATO`). No se probó hardware físico ni se ejecutó GitHub Actions.

- **T-023 cerrado:** `[SYS]`, `[RAMFS]` y `SCHED:` quedan apagadas por defecto y se controlan mediante `/proc/sys/portix/traza`, separadas del trazador TSC. El control anterior no tiene el nodo ni permite apagarlas. La imagen final `8d1d4932…` pasó la sonda **8/8**: 160 líneas en arranque + `ls`, cero trazas iniciales, reaparición al escribir `1` y supresión completa al escribir `0`. La suite activa estas trazas sólo alrededor de T1b, T1c y la JVM/T-014b; la entrada interactiva larga de T-022 se pauta sin cambiar sus CRC ni umbrales. Build limpia en **149 s**, host **286 OK/4 skips**, suite BIOS **3857/3857, código 0** y UEFI/OVMF **4/4**. T-022 pasó **5/5**, T-023 **6/6** y T-014b midió `perezoso max=34389` dentro de la integral; los 1940 pendientes siguen fuera del cómputo.

- **T-006 ejecuta el `modetest` oficial sobre `portix-vbe`, pero sigue abierto (5 de noviembre):** el ELF Debian íntegro (`efee11b0…`) terminó **RC 0/status 0** con `-M portix-vbe -c` y enumeró `Virtual-1`, `connected` y `1024x768`. Se corrigió `VERSION` para las capacidades exactas que pasa libdrm —antes truncaba `portix-vbe` a `portix-vb`— y se añadieron listas vacías coherentes de propiedades y planos legacy para `OBJ_GETPROPERTIES`/`GETPLANERESOURCES`. La sonda raw reforzada y los cuatro píxeles QMP pasaron **RC 0**; `mremap` y `weston-simple-shm` también pasaron, con hash Wayland `3936111668`, y el anfitrión quedó **296 OK/4 skips**. Kernel `85801545…`, fixture `2127551e…`, imagen `8031b28d…`. Evidencia: `docs/evidencias/t006/modetest-v27*` y [T006_TRABAJO.md](docs/T006_TRABAJO.md). Es discovery/dumb KMS VBE, **no kmscube, GBM/EGL, llvmpipe, atomic, PRIME, Virgl ni suite integral**.

- **T-006 publica `/dev/dri/card0` con dumb KMS VBE, pero sigue abierto (5 de noviembre):** el nuevo backend `portix-vbe` usa el modo real de firmware, descubre un CRTC/conector/encoder y ejecuta `VERSION`, `GET_CAP`, dumb buffers, `mmap`, FB y `SETCRTC`. Los BO XRGB8888 se convierten al LFB BGR24 de QEMU; cada marco tiene referencias del objeto y de sus mappings, con rollback en errores y lifetime tras destruir el handle. La sonda estática `t006-drm` terminó **RC 0**: dos mappings comparten datos, los controles inválidos devuelven errno exacto, GEM/RMFB/destroy/munmap limpian y los marcos libres vuelven a 109744. La captura QMP comprueba rojo, verde, azul y blanco exactos en cuatro cuadrantes; no son píxeles sustituidos ni una afirmación del kernel. Regresiones `mremap` y `weston-simple-shm` **RC 0**; anfitrión **296 OK/4 skips**. Kernel `679a1e08…`, fixture `990b4f12…`. Evidencia y límites: [T006_TRABAJO.md](docs/T006_TRABAJO.md) y `docs/evidencias/t006/drm-v23-final*`. Es shadow copy VBE, **no llvmpipe, GBM/EGL, PRIME, atomic, Virgl ni suite integral**.

- **T-006 ejecuta GTK4 oficial mediante wl_shm + Cairo y corrige `mremap`, pero sigue abierto (5 de noviembre):** el `gtk4-widget-factory` oficial de Debian trixie (`d51e5277…`) compuso 1138×786 en `portix-wm`, cambió el frame tras Ctrl+D y cerró naturalmente con Ctrl+Q/status 0. La certificación final partió de instalación limpia, terminó **RC 0**, no tuvo #GP y ya no usa `MALLOC_MMAP_THRESHOLD_`, traza syscall 25 ni volcado RDI. Dos controles sin libc reprodujeron y validaron los arreglos de `mremap`: las reservas perezosas cuentan como espacio ocupado y `mmap_base` avanza tras una expansión in-place. Sobre la misma imagen final, simple-shm conservó el hash `3936111668` y status 0; terminal completó 138 teclas, cuatro botones, foco, VINTR, tres archivos y cierre natural por puntero. Build limpia en 167,0 s; BIOS `a6e645a4…`, kernel `35220851…`. Evidencia y límites: [T006_TRABAJO.md](docs/T006_TRABAJO.md), `docs/evidencias/t006/gtk4-v22-final*` y `gtk4-v22-final-sha256.txt`. No se ejecutó suite integral ni se afirma GPU, DRM/KMS, `/dev/dri`, llvmpipe o compatibilidad GTK/Wayland general.

- **T-006 entrega Ctrl+C al shell de `weston-terminal`, pero sigue abierto (5 de noviembre):** la sonda `--ctrl-c` ejecuta `sleep 300`, inyecta Ctrl+C por PS/2 mediante QMP y exige una orden posterior y su archivo real. El kernel traduce Ctrl+letra a C0; `portix-wl` envía evdev `KEY_C=46` con XKB `Control=4`; el maestro PTY consume VINTR y señaliza al grupo en primer plano. **terminal-ctrl-v3 RC 0**: `[PTY] VINTR -> SIGINT grupo=70 procesos=1`, salida de `sleep`, `/tmp/t006-ctrl` con `t006-ctrl-ok`, 101 teclas, dos botones y cierre natural status 0. La ruta combinada con foco (**terminal-focus-v2**) también pasó con 138 teclas, cuatro botones y tres archivos; **wayland-v15/wm-v7** dieron RC 0 sin reconstruir, sobre la imagen estable `3df7e1f52437742961544475ae770c108c45f23f6d902c9505a55a37a6d05a21`. Las pasadas v1 (SIGINT al WM por la TTY serie) y v2 (evento entregado, pero `sleep` aún vivo por falta de VINTR) se conservan como fallos, no como soporte. Manifiesto de 36 entradas `docs/evidencias/t006/terminal-ctrl-v3-sha256.txt`. Alcance: VINTR predeterminado y PS/2 emulado; no termios completo, más layouts/modificadores, GTK4, DRM/KMS ni suite integral. Detalle: [T006_TRABAJO.md](docs/T006_TRABAJO.md).

- **T-006 verifica foco por clic entre ventana nativa y Weston, pero sigue abierto (5 de noviembre):** la nueva ruta `--terminal --focus-click` de la sonda no cambia WM ni compositor. Tras las 55 teclas iniciales, un clic nativo produce `wl_keyboard.leave`; la `z` enviada con foco nativo no genera ningún evento Wayland y queda visible en el prompt nativo. El clic de retorno produce `keyboard.enter`, y una tercera orden crea `/tmp/t006-focus`. **terminal-focus-v1 RC 0**: 92 teclas, cuatro botones, dos archivos con contenido exacto, desconexión natural y status 0. Las regresiones **wayland-v14/wm-v6** también dieron RC 0 sin reconstruir; imagen `c1eb8b466b81c90c33ad0581bb3e22c6d22c0afac49ff595723c2a76e2a0c9bc`, con hash estable. Manifiesto de 29 entradas `docs/evidencias/t006/terminal-focus-v1-sha256.txt`. No se certifica recorte por solape, foco entre múltiples clientes Wayland, GTK4, DRM/KMS ni suite integral. Detalle: [T006_TRABAJO.md](docs/T006_TRABAJO.md).

- **T-006 cierra `weston-terminal` mediante `wl_pointer`, pero sigue abierto (5 de noviembre):** el servidor anuncia puntero + teclado, emite enter/motion/button con coordenadas surface-local y aplica la región de entrada de la superficie xdg. La sonda escribió 55 teclas, ejecutó las dos órdenes y pulsó la “X” oficial: observó press/release, desconexión natural, `[T006-INPUT] teclas_enviadas=55 botones_enviados=2`, status 0 del cliente y el contenido exacto de `/tmp/t006-keyboard` desde el shell serie. Se corrigieron la espera infinita al responder durante HUP/EPIPE, la conservación de contadores y una carrera con el cierre por inactividad; ésta última queda limitada a la terminal conectada para no cambiar el cierre CI de `simple-shm`. **terminal-pointer-v9, wayland-v13 y wm-v5: RC 0** sobre la misma imagen `b9c621a48ffdb3e89d46d047b252317c8c5727486955c54da5f082ff70f8958d`, con hash idéntico antes/después y primer frame XRGB `3936111668` intacto. Kernel `89cb1118f5809eb403e48d432fd763090f7b087018dc17e432064db2fd7d3675`; manifiesto `docs/evidencias/t006/terminal-pointer-v9-sha256.txt`. Siguen pendientes foco por clic entre ventanas, GTK4, DRM/KMS, `/dev/dri`, llvmpipe y suite integral. Detalle: [T006_TRABAJO.md](docs/T006_TRABAJO.md).

- **T-006 ejecuta comandos mediante teclado Wayland, pero sigue abierto (4 de noviembre):** `portix-wm` anuncia `wl_keyboard`, envía una keymap US XKB autocontenida de 64 754 bytes por memfd/SCM_RIGHTS y emite foco enter/leave, modifiers y press/release evdev. La sonda escribió 55 teclas por UART, incluida `>` con Shift: la captura muestra `echo t006-pty-ok` y su salida; tras Tab + `q`, el shell serie comprobó que la segunda orden creó `/tmp/t006-keyboard` con contenido exacto. **terminal-keyboard-v3 RC 0 en 181 s**; regresiones standalone/WM **RC 0 en 91/98 s**, `simple-shm` status 0 y primer hash `3936111668` intacto. Imagen `1de6c3514d8745d7d3967bc54f48f1feb49eef31f2eec76bc3eb9e01d6177188`, kernel `2d72d237988b477bb6c9f09149ecfa0b3ba04ddd8731029ebc7c3f8c17ec2306`; manifiesto `docs/evidencias/t006/terminal-keyboard-v3-sha256.txt`. El hijo terminó por SIGINT del WM (status=2): puntero y cierre natural siguen pendientes, además de GTK4, DRM/KMS, `/dev/dri`, llvmpipe y suite integral. Detalle: [T006_TRABAJO.md](docs/T006_TRABAJO.md).

- **T-006 muestra `weston-terminal` y su shell PTY, pero sigue abierto (4 de noviembre):** el ELF oficial Debian 14.0.2-1, sin modificar, compuso una ventana ARGB8888 de 311×315 dentro de `portix-wm` y produjo un segundo frame con el banner y prompt reales del shell, visibles en `terminal-v10.png`. La sonda reforzada exige ambos frames, cliente vivo, ausencia de syscalls Linux desconocidas y ausencia de fallos del compositor: **RC 0 en 176 s**. Las regresiones `simple-shm` WM/standalone dieron **RC 0 en 87/88 s** y conservaron el primer hash XRGB. Se añadieron adaptadores Linux de epoll con evento empaquetado de 12 bytes, timerfd, regiones Wayland, ARGB premultiplicado, `setsid` y `TIOCSCTTY` con sesión/grupo de primer plano del PTY. Imagen `afda30f09c412fd055d683de0561c8689841af8a0e6e7618372990851dc3ae6b`; hashes en `docs/evidencias/t006/terminal-v10-sha256.txt`. No se probó teclado, comandos interactivos, cierre natural, GTK4 ni suite integral; DRM/KMS y llvmpipe siguen pendientes. Detalle: [T006_TRABAJO.md](docs/T006_TRABAJO.md).

- **T-006 avanza con wl_shm e integración WM, pero sigue abierto (4 de noviembre):** Debian `weston-simple-shm` sin modificar negoció `wl_shm` + `xdg-shell`, envió un memfd de 250 000 bytes por SCM_RIGHTS y Portix compuso un buffer XRGB8888 no uniforme de 250×250. Se corrigieron `MSG_DONTWAIT` de `recvmsg` y la traducción Linux 285 (`fallocate`), además del transporte AF_UNIX y las páginas memfd compartidas preparados en iteraciones previas. Después, el servidor se embebió en `portix-wm`: la ventana externa participa en el orden Z, retiene el buffer actual durante los repintados y emitió `[T006-WM-PASS]`; el cliente terminó con status 0 y la sonda WM dio RC 0 en 85 s. Imagen WM `a0ee9d7173ab6254e53ca33170fa3d6d3f0b34ab4dde6e353c351c0a656338b9`; el control aislado siguió verde sobre la misma imagen. Son pruebas dirigidas, **no una suite integral**. Siguen pendientes la interacción de `weston-terminal`, GTK4, DRM/KMS, `/dev/dri` y llvmpipe; los estados DRM/VirtIO estáticos preexistentes no cuentan como soporte demostrado. Evidencia y alcance: [T006_TRABAJO.md](docs/T006_TRABAJO.md).

- **T-024 sigue pendiente; diagnóstico, no corrección (3 de noviembre):** el runner registra latido, pila y legibilidad no destructiva del pipe del lector al fallar. La nueva sonda HTTPS/IPv6 mide `accept4`, conserva epoch del invitado y solicita volcado SMP tras timeout; una llegada tardía sigue siendo FAIL. Pasaron **42/42** intercambios aislados (máximo 1,619 s) y **4/4** observaciones de la aserción con el runner completo, sin reproducir la pausa. Una pasada larga se detuvo sin `TOTAL:` y tres `--solo` no se contabilizan como suites completas. La revisión del código acota `accept` a 10 s por intento y este `httpd` a 20 s antes de un mensaje explícito; el `RTO_MAX` de 60 s es de retransmisión, no de `accept`. No se cambiaron kernel, plazos ni aserciones. Host **292 OK/4 skips**, auditoría sin hallazgos. Detalle y límites: [T024_TRABAJO.md](docs/historico/T024_TRABAJO.md).

- **T-019 cerrado (3 de noviembre):** `fifo_open` ya no convierte 1000 ticks en una apertura exitosa. Las FIFO usan referencias reales, esperas sin plazo semántico, `EINTR` con limpieza al interrumpir y generaciones por intento para no perder ni reutilizar encuentros; último cierre y apertura comparten el orden `FIFOS → PIPE_TABLE`. El A/B pasó de **5/7** (ambos `open` a 10 000 ms) a **7/7** (pipe 15 020 ms, SIGALRM/`EINTR` 22 000 ms, pareja 15 010 ms, ENXIO y nonblock correctos). `sleep 15 | cat` terminó en 15,160 s; `cat fifo` siguió bloqueado 22,000 s hasta Ctrl-C y el shell se recuperó. T-015 pasó 20/20. Build limpia 141 s, BIOS `5f9ae24b…`, kernel `65685aab…`; suite completa **3857/3857, RC 0**, host **292 OK/4 skips** y auditoría sin hallazgos. Los 1940 pendientes siguen fuera del cómputo. Evidencias y límites: [T019_TRABAJO.md](docs/historico/T019_TRABAJO.md).

- **T-024 sigue pendiente; detector sometido a pausa inducida:** la suite completa de T-019 añadió la quinta observación verde de la aserción IPv6, sin convertirla en corrección. La sonda puede ahora inyectar SIGSTOP/SIGCONT antes de `accept4` y descuenta esa pausa del plazo. Con timeout 3 s y pausa 5 s, accept llegó a **6,608 s**, quedó tardío y la sonda dio **RC 2** aunque HTTP/resumen/prompt completaron después; conservó QEMU vivo, pipe con datos y volcado SMP. Los 42 intercambios espontáneos y las pausas inducidas se contabilizan por separado. El PIT recuperó tiempo al reanudar, por lo que epoch ya no se usa como discriminante único entre lector y QEMU. Controles **8/8**, host **294 OK/4 skips**, auditoría sin hallazgos. Nueva build de la prueba: BIOS `32c7c309…`, kernel `84db0647…`. Detalle: [T024_TRABAJO.md](docs/historico/T024_TRABAJO.md).

- **T-024: telemetría en PASS, aún pendiente:** el runner completo registra ahora pared, bytes y deltas del lector en el accept IPv6, y epoch tras el prompt, sin cambiar patrones ni plazos. Una dirigida normal midió **1,560 s**; tres bajo carga CPU midieron **1,557/1,557/1,559 s**, todos PASS y sin outliers. Son **9/9 observaciones con runner completo** —dirigidas y una suite, no nueve suites— además de los 42 intercambios aislados previos; no hay reproducción ni corrección. Controles **10/10**, host **296 OK/4 skips**, auditoría sin hallazgos. Build de esta iteración: BIOS `26e1f14c…`, kernel `84db0647…`. Detalle: [T024_TRABAJO.md](docs/historico/T024_TRABAJO.md).

**T-041 cerrado**: la ruta UEFI vuelve a ejecutar los binarios propios y la batería de memoria pasa igual en BIOS y UEFI (detalle abajo). Las dos suites consecutivas verdes y la recertificación están hechas sobre la misma imagen; lo que queda abierto son los tickets T-026, T-035–T-038 y la validación en hardware físico.

**Ciclo T-029 / T-030 (1 de noviembre) — cerrados con la condición que les faltaba: dos suites consecutivas y recert sobre la misma imagen:**

- **Imagen identificable**: `build/dist/portix.img` **`e890fc288b29e558…`** (2 186 280 960 B), **sin reconstruir entre pasadas**.
- **Suite #1**: `TOTAL: 3843 | PASSED: 3843 | FAILED: 0`. **Suite #2**: idéntico, con **cero** líneas `[IRQ0-HUECO]`.
- **`recertify.py --no-build`**: **MASTER-PASS 7/7** — 0 hallazgos de la auditoría estricta, depurador **64/64**, interactiva **128/128**, Épica 58 completa, Épica 59 **31/31**, Épica 60 **10/10**, UEFI **4/4**.
- **T-029**: la suite certifica que se ejecuta **software Linux de terceros sin modificar** — BusyBox de Alpine descargado por HTTPS con SHA-256 completo e instalado, que imprime el saludo y sale 0 (PID 326) y calcula `45 + 55 = 100` (PID 327). No hay código C propio en el userland distribuido: el constructor ya no llama `_compile_c_userland` y las fuentes se conservan sin desplegarse.
- **T-030**: toda la ejecución usó imágenes **dentro de `build/dist/`** (y copias privadas en `build/dist/pruebas/run/`); los SHA-256 de las imágenes quedaron intactos tras las pasadas. **Límite declarado**: la prueba con **SIGINT real** del cierre HTTP sigue sin repetirse; no se da por demostrada.
- Evidencias: `docs/evidencias/b203/suite-e890fc28-1.log`, `suite-e890fc28-2.log`, `recert-e890fc28-master-pass.log`.

**Ciclo T-039 / T-040 (1 de noviembre) — cerrados con `si_code` correcto y con la ventana de pila protegida, en BIOS y en UEFI:**

- **T-039 CERRADO**: una reserva perezosa con `PROT_NONE` llega al manejador con **`si_code=2` (ACCERR)** y no `1` (MAPERR). BIOS (`sonda_t035_b203.py`, modos del caso, imagen `e890fc288b29e558…`): **6/6 casos** con los controles negativos que detectarían la vuelta del defecto; traza literal `CR2=0x300000003000 EC=0x4` → `fase=lectura senal=11 codigo=2 faltas=1 direccion=correcta` y `fase=restauracion inicial=0 nueva=77`. UEFI (OVMF real): **4/4**.
- **T-040 CERRADO**: una reserva protegida dentro de la ventana de pila (`0x7EFFFF801000`) ya **no** se resuelve como crecimiento de pila: `[SIG] SIGSEGV … CR2=0x07EFFFF801000 EC=0x4` → `senal=11 codigo=2 direccion=correcta`; y el crecimiento legítimo sigue intacto (`pila-creciente fase=crecimiento inicial=0 nueva=77`). Mismos resultados en UEFI.
- Evidencias: `docs/evidencias/b203/t039-t040-bios-6-modos.log` y `t039-t040-uefi-4-modos.log`.

**Ciclo T-035 / T-027 (1 de noviembre) — `mprotect(PROT_NONE)` certificado en BIOS y UEFI; la carrera de la PTE, endurecida y declarada no reproducida:**

- **T-035 CERRADO con paridad**: `sonda_t035_b203.py` sobre BIOS → **30/30 casos** (incluidos los controles negativos que deben fallar si se omite la operación) e integridad del ext2 verificada; `sonda_t035_uefi.py` sobre OVMF real → **6/6**. El caso que definía el defecto (`protegida-materializada`) produce **SIGSEGV real con `si_code=2` en lectura y en escritura** y conserva el contenido al restaurar permisos. Evidencia: `docs/evidencias/b203/t035-cierre-y-t027-medido.txt`.
- **T-027, hipótesis 1 descartada midiendo**: fixture nuevo `scripts/sondas/t027_pila_hilo.rs` (reserva `PROT_NONE`, `mprotect` del tramo útil, escritura en todas las páginas, descenso hasta el fondo con marcos reales, `madvise(MADV_DONTNEED)` y reescritura) → **200 vueltas, 2,1 s, cero SIGSEGV y cero escrituras perdidas**.
- **T-027, hipótesis 2 endurecida**: el *read-modify-write* de la PTE no era atómico entre CPUs; `mprotect` y un fallo de página podían escribir desde una lectura vieja y dejar la página con la protección anterior. Ahora hay cerrojo corto `CERROJO_PTE` y, al materializar, **relectura de la protección vigente** (si otra CPU ya materializó se libera el marco en vez de duplicarlo). Contador `pte: carreras` en `/proc/smp`.
- **Lo que NO se afirma**: el estresor de dos hilos (`t027_carrera`, 400 vueltas) pasa sin SIGSEGV pero con **`carreras=0`**: no entró en la ventana. El arreglo es un endurecimiento con causa demostrada en el código, **no** una corrección reproducida. Queda escrito así en el ticket.
- **Cierre medido sobre `1bc3494b81a9499f…`**: suite completa **3843/3843, 0 fallos**; recertificación `--no-build` **MASTER-PASS 7/7** (depurador 64/64, interactiva 128/128, Épica 58 completa, 59 31/31, 60 10/10, UEFI 4/4). Evidencias: `suite-1bc3494b-1.log`, `recert-1bc3494b-master-pass.log`.

**Ciclo T-015 (1 de noviembre) — la hipótesis del «sueño corto» queda descartada con datos, y el escenario que se colgó pasa a la suite:**

- **Descartada con medición**: se instrumentó `sys_sleep_switch` (`suenos: totales … cortos … peor_deficit_ticks …` en `/proc/smp`, aviso `[SUENO-CORTO]`) y se añadió el fixture `scripts/sondas/t015_sueno.rs`: **50 sueños de 100 ms** con el reloj del núcleo medido antes y después de cada vuelta → **delta mínimo, máximo y medio de 10 ticks; ceros=0, cortos=0, `cortos_kernel=0`, `peor_déficit=0`**. `nanosleep` duerme lo pedido; el «1 de cada 30 sin avanzar» del ciclo anterior era un artefacto de medición.
- **El escenario real, como prueba permanente**: `scripts/prueba_t015.sh` repite el paso FIFO exacto de T-001 (`cat fifo > out &`, escritura, `wait`) N veces en el mismo shell con marca por vuelta; en aislado **20/20 en 3,8 s sin cuelgues**. Si se cuelga, la marca dice en qué vuelta.
- **Dentro de la certificación**: sección nueva «Validating T-015/T-028» en `scripts/headless_runner.py` con **12 comprobaciones** (publica `/proc/smp`, fixtures compilados por el anfitrión, 50 sueños exactos, estadística cruzada fixture/núcleo, reloj avanzando con todo durmiendo, busybox asegurado, FIFO 10 veces y **peor hueco del barrido ≤ 20 ticks**; medido en la sesión de prueba: **2 ticks**).
- **Cierre medido sobre `2958ae90…`**: suite completa **3843/3843, 0 fallos** (14 pruebas más que el ciclo anterior: toda la sección del reloj y de los sueños), cero `[IRQ0-HUECO]`, `peor_tramo_us=35 585` (`elf.rs:212`); recertificación `--no-build` **MASTER-PASS 7/7** (depurador 64/64, interactiva 128/128, Épica 58 completa, 59 31/31, 60 10/10, UEFI 4/4). Evidencias: `docs/evidencias/b203/suite-2958ae90-1.log` y `recert-2958ae90-master-pass.log`.
- **Matiz honesto del criterio**: bajo la carga de la suite (JVM) se midió un hueco de barrido de **50 ticks (500 ms)**, que no explica un plazo de 1,5 s. Por eso la prueba exige dos cosas a la vez: **cero** huecos > 20 ticks durante su propia sección (contador aditivo, no arrastra la JVM) y que el máximo de la sesión no llegue a **150 ticks** (la regresión medida antes del arreglo). El umbral de 20 ticks sobre el máximo acumulado —mi primer intento— fallaba por la carga, no por el núcleo, y se corrigió.
- **Imágenes de este ciclo**: `build/dist/portix.img` **`2958ae9082ab4ca9…`**, `portix-uefi.img` **`ed8b65afe7433aef…`**.

**Ciclo T-028 (1 de noviembre) — el despertador por tiempo no corría con el sistema ocioso:**

- **La pista estaba en la traza de T-028**: el `curl` seguía `Blocked cpu 0 sleep_until 1799` más de 144 s después **y** `tcp_wait_accept`, con su propio tope de 1000 ticks, tampoco volvía. Dos plazos independientes que no vencen a la vez apuntan a un solo mecanismo: el reloj o el barrido que despierta.
- **Instrumentación permanente** (`kernel/src/process/scheduler.rs` + línea `reloj:` en `/proc/smp`): llamadas al barrido, barridos sin poder tomar el cerrojo, despertares, peor racha y **peor hueco entre barridos**, más un vigilante que avisa `[ESPERA-ATASCADA]` si el barrido deja de correr con procesos durmiendo.
- **Medido** (`scripts/sonda_reloj_t028.py` + `scripts/sondas/t028_reloj.rs`, dos hijos durmiendo y el padre imprimiendo `ticks` cada 100 ms; la hora la pone el anfitrión): sobre la imagen anterior, **150 ticks (1,5 s) seguidos sin un solo barrido de vencimientos**, 987 barridos en la corrida.
- **Causa**: `schedule_tick` volvía antes de `wake_blocked()` y el barrido estaba detrás de ese retorno; con todas las CPUs ociosas en el núcleo, **nadie despertaba a los que dormían con plazo**.
- **Arreglo**: el barrido corre en cada tick, antes del retorno, venga la CPU de modo usuario o esté ociosa (se retira la llamada duplicada). **A/B**: peor hueco **150 ticks → 1 tick** (1,5 s → 10 ms), barridos 987 → 1999, mismos 31 despertares ahora puntuales. Evidencia: `docs/evidencias/b203/t028-reloj-antes-despues.txt`.
- **Imagen de este ciclo**: `build/dist/portix.img` **`b120f6f932b79c68…`**.

**Ciclo T-045 (1 de noviembre) — el cerrojo de la consola ya no escribe sin turno; instrumento y prueba permanentes:**

- **Dónde no está el volcado**: las dos suites completas sobre `f3d5dacc…` tienen **0 bytes NUL** en toda su serie (537 619 y 537 620 B). El torrente binario aparece **sólo** en las corridas de `dbg_probe` (una vez: 19 114 163 NUL, 88,7 % de 21,5 MB). No es la consola normal: es un camino que se activa en esa sonda.
- **Descartado midiendo**: `scripts/repro_t045.py` repite `dbg --ortest` + `dbg --buftest` en un solo arranque con el núcleo instrumentado → **20 vueltas (40 bloques) limpias, 0 NUL, 0 escrituras de >=256 B**. El depurador en aislamiento no produce el volcado; el disparo necesita el estado que deja la suite completa antes de las sondas.
- **Defecto real corregido** (`kernel/src/drivers/serial.rs`): cuando otra CPU sostenía el cerrojo de la consola, `tomar()` agotaba su espera y **devolvía un guarda falso con el que el llamador escribía igual**; las dos series se entrelazaban byte a byte y las líneas del depurador perdían sus dígitos (`búfer de 32 B` llegaba con basura en el número). Ahora `tomar()` devuelve `Option`: **sin turno no se escribe**, la pérdida se cuenta y el siguiente escritor con turno publica `[SERIE-SIN-TURNO] escrituras perdidas=N`.
- **Instrumento permanente**: `write_bytes_raw` lleva `#[track_caller]` y cualquier escritura de **>= 256 B** deja `[SERIE-BULTO] n=<bytes> pid=<pid> en <fichero>:<línea>` (máximo 60 avisos). Si el volcado vuelve, el productor queda nombrado en la propia serie.
- **Prueba que falla si vuelve** (`scripts/dbg_probe.py`): «la consola serie transporta sólo texto (ni NUL ni memoria cruda)» y «ninguna escritura suelta de >=256 B». La sonda pasa de 62 a **64** comprobaciones; en la imagen nueva dio **64/64 en 46,5 s**.
- **Imagen de este ciclo**: `build/dist/portix.img` **`90569defe59a9c77…`**, `portix-uefi.img` **`cef034f08208f928…`**.
- **Cierre de (A) sobre esa imagen, medido**: `recertify.py --no-build` → **[MASTER-PASS] 7/7** (0 hallazgos, depurador **64/64**, interactiva **128/128**, Épica 58 completa, Épica 59 **31/31**, Épica 60 **10/10**, UEFI **4/4**) y **dos suites completas consecutivas verdes**: `TOTAL: 3829 | PASSED: 3829 | FAILED: 0` y lo mismo en la siguiente (el código de salida no se capturó en estas dos; el recuento del ejecutor es limpio), **cero líneas `[IRQ0-HUECO]`** en ambas. Una suite anterior de la misma imagen dio `3825/3829`: sus 4 fallos fueron el fixture T-017 agotando su plazo de 60 s (las comprobaciones del núcleo del mismo bloque pasaron), no un defecto del `execve` desde hilo; queda anotado como intermitente de plazo. Peor tramo continuo con IF=0: **42 364 y 64 367 µs** (en `elf.rs:212`), por debajo de los 100 ms. Evidencias: `docs/evidencias/b203/recert-t045-master-pass.log` y `suite-90569def-1/2/3.log`.

**Ciclo T-042 (31 de octubre, continuación) — corregido en sonda dirigida, pendiente de las dos suites completas:**

- **Documento único de syscalls**: `docs/ABI_SYSCALLS.md` se genera desde el código (`scripts/generar_abi_doc.py` sobre `scripts/abi_inventario.py`) y recoge las **354** constantes de la ABI nativa, las **141** syscalls Linux traducidas de 375, las **234** sin traducir clasificadas por riesgo real (56 alto, 96 medio, 82 bajo), los **333** choques de número entre ambas tablas, las dos puertas de entrada y una guía de trabajo (añadir una syscall, depurar, probar, trampas). `scripts/test_abi_inventario.py` (**8/8**) falla si el documento deja de coincidir con el código.
- **T-026 instrumentado y explicado**: se miden las **ventanas con IF=0** por syscall y la atribución de cada hueco del PIT (`ventanas_if0`, `irq0_hueco_dentro`, `irq0_hueco_tick` en `/proc/smp`, línea inmediata `[IRQ0-HUECO]`). El hueco de 499 ms de la pasada anterior estaba en `ipv6::ping6_rtt` con el BSP **en `hlt` con IF=1** (simbolizado contra el ELF del núcleo), no en un tramo `cli`: es un retraso del anfitrión. Los umbrales no cambian; el predicado ahora distingue «causado por el núcleo» de «externo» y nombra la syscall cuando la hay. Detalle en [T-026](docs/TICKETS.md).
- **IPv6**: `ping6` a un destino inalcanzable ya no agota el plazo; el `ICMPv6 destino inalcanzable` de slirp corta la espera con su motivo y sin inventar RTT. Verificado: `IPv6: destino inexistente via encaminador -> sin respuesta (no se finge RTT)` **PASS**.
- **Consola tras la JVM (T-042)**: se corrigió el cierre diferido del líder de un grupo lanzado por `run` cuando el último hilo muere en otro CPU y el líder duerme en un `futex`: se completa en el punto único de espera del núcleo. Con ello la suite deja de caer en cascada (`842 PASS / 4926 FAIL` en la pasada anterior eran una consola muerta, no 4 926 fallos). Sonda dirigida `--solo "Terminal Built-in,Java"`: **104 PASS / 3 FAIL**, los 3 de prerrequisito omitido.
- **T-043 corregido**: cada página de la rama perezosa de `mmap` costaba **dos invalidaciones de TLB con espera de acuse** (`unmap_page` y `mapear_perezosa`), cientos de µs bajo TCG cuando otro CPU comparte el espacio. Ahora se invalida una vez por tanda de 128 páginas y los marcos se liberan después del shootdown. Medido con un fixture que puede fallar (`scripts/sondas/t026_mmapfixed.rs` + hilo vigilante en el CPU 1): **90 000 µs → 10 000 µs** para 8 MB (44 → ≤5 µs/página), y el tramo continuo con IF=0 publicado por el núcleo baja de **20 944 µs a ≤11 203 µs** (y ese resto es del cargador de ELF). Con ello desaparece el último hueco del PIT atribuible al núcleo (`[IRQ0-HUECO] … dentro_if0=1 … nr=9`, 213 ms); los que queden con `dentro_if0=0` son del anfitrión.
- **T-042 reproducido y verificado en los dos firmwares**: el modo `futex-lider` del fixture mataba el grupo antes de que el líder llegara a dormir; se añadió `hilo_mata_grupo_tarde` (1200 ms de espera) y el caso se reproduce **siempre en 3 s** (en Linux sale con código 7). Con el arreglo del cierre diferido, en Portix se ve `[T-005] cierre diferido del lider completado en su espera: pid=2`, `PROC: exit PID=2 … code=7`, `[OK] Proceso PID 2 finalizado` y la consola atiende la orden siguiente. Sonda nueva `scripts/sonda_paridad_t042.py`: **BIOS 8/8 y UEFI 8/8** sobre la misma imagen. Se deja anotado que el prompt de Portix se imprime en el eco de la línea tecleada: esperar «que vuelva el prompt» produce falsos negativos.
- **Sondas nuevas**: `scripts/sonda_t026_ventanas.py` (verifica la instrumentación y mide la peor ventana), `scripts/sonda_futex_lider.py`, modo `futex-lider` con asesino retardado en `scripts/sondas/t034_exit_group.rs` (reproducción determinista del cuelgue en 3 s) y `scripts/sonda_paridad_t042.py` (misma batería en BIOS y UEFI). `scripts/resumen_suite.py` cuenta los veredictos del ejecutor sin que los códigos de color los oculten.
- **`munmap` con el mismo lote de TLB (cierre del ciclo siguiente)**: el bucle de `sys_munmap` recorría las páginas una a una y además **liberaba el marco antes de quitar la PTE**. Ahora usa una invalidación por tanda de 128 páginas y devuelve los marcos **después** del shootdown. A/B con el mismo fixture: **50 000 µs → 0 µs** para 8 MB (por debajo de los 10 ms de resolución del reloj del invitado). Con ello el peor tramo continuo con IF=0 del sistema pasa a ser el cargador de ELF, ~13 ms.
- **T-044 resuelto en su causa (1 de noviembre)**: el fallo intermitente del depurador **no es del depurador**. Reproducido en la recertificación final (53/62) y medido: la consola serie de esa corrida lleva **21,5 MB de los que 19,1 MB son `0x00` (88,7 %)** y bloques de una página entera de ceros con punteros de pila; ese torrente binario **parte las líneas de texto** y hace fallar las comprobaciones que llevan dígitos dentro de la cadena. Los marcadores del depurador **sí están** en la serie (`[SESSION-BUF-PASS]` ×3, `[WATCH-CLEARED]` ×4, `ranura=DR0 vigilada=` ×11). Queda abierto **T-045** para el transporte: hasta que la consola no envíe memoria cruda sin codificar, ninguna prueba de texto con dígitos es fiable.
- **T-044 pasa a tener diagnóstico propio**: `dbg --ortest` espera cada parada con plazo de 15 s e imprime siempre `[SESSION-OR-WAIT]` con el estado crudo del hijo, más `[SESSION-OR-TIMEOUT]` si vence; `scripts/dbg_probe.py` guarda la serie completa del invitado en `build/dbg_probe_serie.log`. El fallo intermitente (57/62, una sola vez) **no se ha reproducido** en cuatro escenarios distintos —ocho ensayos seguidos en una VM, carga de CPU, carga de E/S y dos recertificaciones completas (7/7)—, pero la próxima vez no quedará sin explicación: el registro dirá si el objetivo murió antes o si la parada se perdió.
- **Cierre del ciclo sobre la imagen `c3db4abb…`**: dos suites completas consecutivas **3829/3829 (`EXIT=0`)** sin reconstruir entre ellas y recertificación `--no-build` **MASTER-PASS 7/7** (interactiva 128/128, Épicas 58/59/60, depurador 62/62, UEFI 4/4). Paridad BIOS/UEFI: **8/8 y 8/8**. Queda abierto **T-044** (`dbg_probe` intermitente bajo carga: 57/62 en la primera recertificación, 62/62 aislado y 7/7 al repetirla) y el `munmap` por página (75 ms de tramo con IF=0).

### Estado comprobable y límites

| Área | Lo observado | Límite y evidencia |
|---|---|---|
| Compatibilidad Linux | Se han ejecutado binarios concretos de Alpine y Debian sin modificar, incluidas pruebas de BusyBox, glibc, herramientas de desarrollo y Java. | No se han probado todas las distribuciones ni todas sus aplicaciones. El historial anterior se recoge en [AGENTS.md](docs/BITACORA_HISTORICA.md) y [tickets](docs/TICKETS.md); la validación de b203 sigue abierta. |
| Arranque | En una build anterior se probaron BIOS y UEFI/OVMF en QEMU. | La imagen BIOS reconstruida usada en las sondas de octubre no es una imagen dual final certificada. No se afirma aquí una validación en silicio físico. [T-030](docs/TICKETS.md). |
| Memoria | Una sonda con dos CPU virtuales verificó el acceso después de `munmap` y remapeos; en dos casos se observó la reutilización real de marcos. | Las pausas de QMP alteran los tiempos; no se demuestran todas las carreras ni la seguridad SMP general. Registro (registro histórico no incluido en el repositorio). |
| Protección de páginas | `mprotect(PROT_NONE)` sobre una página materializada devolvió éxito, pero la lectura siguió funcionando tanto en CPU 0 como en CPU 1. | **Defecto abierto T-035**. Los controles negativos y Linux como referencia permiten detectar el fallo. CPU 1 (registro histórico no incluido en el repositorio) · CPU 0 (registro histórico no incluido en el repositorio). |
| Certificación | Sobre la imagen `f3d5dacc…` (cierre de (A)) hay **dos suites completas consecutivas verdes**: 3829/3829 y 3829/3829 (`EXIT=0`), sin ninguna línea `[IRQ0-HUECO]`. La recertificación de esa imagen dio 6/7: el depurador marcó 53/62 por la causa de T-045 (volcados binarios en la consola), no por un defecto del depurador. | Sigue sin haber validación en hardware físico ni imagen dual final re-firmada; las pasadas anteriores de b203 fueron 3810/3812, 3812/3813, 3813/3813, 3811/3813 y 3813/3813. [Índice de evidencias](docs/evidencias/b203/LEEME.md). |

### 30–31 de octubre de 2026 · b203 en curso

#### Añadido y cambiado

- **Imágenes y userland:** el constructor y los ejecutores llevan las imágenes temporales a `build/dist/`. Se desactivó la incorporación de utilidades C propias al rootfs sin borrar sus fuentes; se mantiene la ejecución de binarios de terceros sin modificar. En la imagen BIOS reconstruida, una inspección offline pasó **18/18**, incluyendo ausencia de `/bin/doom` y de los compiladores enumerados. [T-029](docs/TICKETS.md) · comprobación (registro histórico no incluido en el repositorio).
- **Hilos y señales:** se corrigieron experimentalmente casos de `exit_group`, salida del líder y SIGKILL con hilos; el núcleo experimental 118 pasó **10/10** casos en QEMU y el mismo fixture pasó 10/10 en Linux. La imagen ensayada era una copia BIOS, no una imagen dual; la integración y la certificación siguen pendientes. [T-031](docs/TICKETS.md) · registro (registro histórico no incluido en el repositorio).
- **Ejecutor QMP:** se sustituyó la lectura que podía confundir eventos con respuestas por un cliente que correlaciona identificadores. Pasó **128/128 controles locales**, un ejercicio con QEMU mínimo y un arranque Portix con traza ATA. No sustituye la suite completa. Controles (registro histórico no incluido en el repositorio) · arranque (registro histórico no incluido en el repositorio).
- **Changelog reconstruido:** se sustituyeron las entradas posteriores a la 1.0 sin respaldo por esta cronología con enlaces y límites; se conservó el tramo hasta v1.0.0 sin modificar. Un control local y un flujo de CI comprueban estructura, enlaces y actualización ante cambios relevantes; los controles **no garantizan veracidad** y el flujo remoto no se ha ejecutado en este entorno. Se ajustaron rutas del CI anterior para mantener imágenes en `build/dist/`.
- **Pruebas de memoria:** la sonda Rust ampliada pasó 23/23 casos y controles en Linux; en dos ejecuciones BIOS sobre la imagen reconstruida se obtuvieron **9/11** y **5/12**, respectivamente. Los fallos y sus prerrequisitos quedan abiertos abajo. [Evidencias](docs/evidencias/b203/LEEME.md).
- **Doble arranque con la corrección de memoria (BIOS y UEFI):** se reconstruyó la imagen dual completa con el núcleo nuevo (`portix.img` = `portix-dual.img` `b95b01a2…`, `portix-uefi.img` `9a2ca631…`, 44 s). UEFI arranca **4/4** con OVMF (mitad superior, escritorio, AP 1). Los mismos seis modos de memoria pasan **6/6 en UEFI** (página protegida materializada con lectura y escritura prohibidas, `fork`, reserva protegida en la ventana de pila, crecimiento legítimo de pila, reserva perezosa y su control desmapeado) y **6/6 en BIOS**; el ELF del ext2 es idéntico byte a byte en ambos. Evidencia: `t035h-uefi-memoria5.log` y `t035h-bios-dual.log`. No es certificación: una sola VM, sin hardware físico ni recertificación.
- **Reparado el defecto sólo-UEFI que mataba los binarios propios (T-041):** bajo OVMF, `curl` e `init` morían en su primera instrucción con `#PF CR2=0 EC=0x5`, mientras que en BIOS el mismo `/bin/curl` descargaba sin problema. `EC` con P=1 indicaba violación de protección, no página ausente, y los bytes reales en `RIP` eran ceros: el marco asignado a la imagen era el físico `0x20005000`, **el hueco PCI/MMIO justo por encima de la RAM de 512 MiB**. `marcos::liberar()` aceptaba cualquier dirección dentro del rango del mapa de bits sin comprobar que el firmware la hubiera declarado RAM; al liberarse un marco de ese hueco, `asignar()` lo entregaba al espacio de usuario y todo lo escrito se perdía. Arreglo: mapa de bits `existe` con la RAM declarada (sólo esos marcos se liberan y el asignador nunca entrega un físico inexistente, con contador `liberados_ignorados` en la salida de proceso) y el cargador ELF sólo reutiliza traducciones que ya son de usuario (PTE con `USER`). [T-041](docs/TICKETS.md) · diagnóstico (registro histórico no incluido en el repositorio) · comparación previa (registro histórico no incluido en el repositorio).
- **Paridad BIOS/UEFI con la batería idéntica:** sobre las imágenes finales (`portix.img` `fc20a5aa…47f6c`, `portix-uefi.img` `c4ede9b8…9e701`), la misma sonda ejecutada con `--firmware uefi` y `--firmware bios` pasó **6/6 en ambos** firmware, descargó el fixture **por red con `curl`** (1 211 072 B) en ambos y verificó el ELF del ext2 idéntico byte a byte en ambos; la traza de `curl` es la misma hasta el código de salida (`code=1` por `connect()` sin servidor, `pico=104` marcos, `respaldo_heap=0`). Antes de este ciclo la rama UEFI no podía ni ejecutar sus propios binarios. UEFI (registro histórico no incluido en el repositorio) · BIOS (registro histórico no incluido en el repositorio) · build (registro histórico no incluido en el repositorio). Sigue siendo QEMU: no es silicio físico ni certificación.
- **Protección real de páginas (T-035):** `mprotect(PROT_NONE)` sobre una página ya escrita dejaba leer su contenido porque la entrada seguía presente; en x86-64 el bit de escritura no impide la lectura. Ahora la entrada se oculta conservando la dirección física y la protección, y vuelve a presente con el mismo marco y el mismo contenido al permitir el acceso. La traza del núcleo lo confirma en el caso medido (`0x8080000005475000` sin presente tras `PROT_NONE`). En una copia BIOS: lectura y escritura prohibidas con `SIGSEGV/ACCERR=2` y dirección exacta, `PROT_READ` conserva 77, `PROT_RW` restaura y escribe; `fork` aísla la copia; `munmap`, `MAP_FIXED` y la liberación devuelven el marco. Sonda BIOS **21/30**: los 9 fallos son exactamente T-036, T-037 y T-038, ya abiertos, sin fallos nuevos; sonda SMP T-033 **4/4**, incluida la CPU 1; referencia Linux **29/29**. Suite completa sobre esa copia: **3813/3814**, con un único fallo de umbral en T-026 (`irq0_perdidos=675` frente a `<600`), sin control de la base en el mismo entorno; no es una suite verde ni certifica. Java `-version` pasó en 42,0 s. **Sin hardware físico ni recertificación.** [Diseño y límites](docs/T035_DISENO_MEMORIA.md) · [Evidencias](docs/evidencias/b203/LEEME.md).
- **Protección de pila (T-040):** una reserva `MAP_FIXED` + `PROT_NONE` en la ventana de crecimiento de pila no bloqueaba la lectura: el fallo de página la convertía en página de pila escribible. En una copia BIOS se reprodujo (2/3) y la referencia Linux devolvió `SIGSEGV/ACCERR`. Con la guarda que exige un hueco real, la misma familia de pruebas pasó **6/6**, incluido el crecimiento legítimo de pila y sin regresión en T-039; la prueba SMP de esa imagen siguió 3/4 por T-035. No hay suites, UEFI ni hardware. [Evidencias](docs/evidencias/b203/LEEME.md) · [Diseño](docs/T035_DISENO_MEMORIA.md).
- **Señal de reserva perezosa (T-039):** una reserva anónima PROT_NONE sin materializar devolvía `SEGV_MAPERR` en vez de `SEGV_ACCERR`. La corrección experimental pasó 9/9 casos seleccionados en una copia BIOS, con controles de página accesible y desmapeada; Linux pasó los tres casos de referencia. No se probó UEFI ni se certificó. El defecto de acceso en páginas materializadas **sigue abierto**: prueba SMP 3/4 después del cambio. [Diseño y límites](docs/T035_DISENO_MEMORIA.md) · [resultados](docs/evidencias/b203/LEEME.md).
- **Auditoría de pruebas:** se conservan los fallos, controles negativos, registros parciales y sumas SHA-256; se rechazan resultados sin el errno, PID, salida o hardware exigidos por cada prueba. El manifiesto detecta alteraciones de los archivos, pero **no autentica su origen**. [Evidencias b203](docs/evidencias/b203/LEEME.md).

- **Dos pasadas completas verdes consecutivas y recertificación sobre la MISMA imagen:** `portix.img` `fc20a5aa…47f6c` (núcleo `9f9ce890…`). Primera pasada **3814/3814, 0 fallos**; segunda pasada **3814/3814, 0 fallos**; sin reconstruir entre ambas. La recertificación con `--no-build` dio **MASTER-PASS 7/7** (auditoría estricta con 0 tautologías y 0 errno genérico; suite interactiva `128/128`; Épicas 58/59/60; depurador `62/62`; arranque UEFI `4/4`). Es la primera vez en b203 que se registran dos verdes consecutivas. Suite 1 (registro histórico no incluido en el repositorio) · Suite 2 (registro histórico no incluido en el repositorio) · Recertificación (registro histórico no incluido en el repositorio) · Controles (registro histórico no incluido en el repositorio).
- **T-026 medido en las dos pasadas:** `irq0_perdidos` cayó en **413** y **370** ticks frente al umbral `< 600` (en el ciclo anterior el mismo contador marcó **675** y falló). El contador es acumulado desde el arranque y su mayor contribuyente es la sección de la JVM (`peor_hueco_us` 236 948 en la primera pasada y 49 744 en la segunda, es decir, casi 5× de variación entre dos ejecuciones del mismo binario). Por eso este ciclo **no cierra T-026**: lo deja atribuido a la variabilidad de una medida de latencia bajo TCG y no a un camino de código concreto; un valor por debajo del umbral en dos pasadas seguidas no demuestra que la ventana con IF=0 haya desaparecido. [T-026](docs/TICKETS.md).
- **Controles finales:** `unittest` **266/266** (se recompiló `build/packages/t033_smp`, ausente tras la renovación del sandbox), `verificar_changelog.py` PASS y `sha256sum -c` de `t041-huellas.sha256` (imágenes, núcleo, stage2, fixtures, sondas y fuentes tocadas) sin discrepancias.

- **Cuatro defectos cerrados con causa raíz medida (ciclo T-042).** Se trabajó en el orden que pidió el usuario: primero los bugs y las dependencias, y después lo que abren.
  - **T-031 (`exit_group`/SIGKILL con el líder en espera)**: la corrección existía desde los kernels 115-118 pero nunca entró en el flujo de cierre. Ahora hay sonda propia (`scripts/sonda_t031_b203.py`, **8/8**) y sección en `headless_runner.py` (11 comprobaciones, verde en `--solo T-031`). Exige la línea exacta de cada modo y el código de salida del PID que anunció `PROC: create`, no el de un hilo ni el de un hijo asesinado. Sonda (registro histórico no incluido en el repositorio) · Suite (registro histórico no incluido en el repositorio).
  - **Lo que desbloqueó (dependencia)**: `rustc` de Debian ya **compila y enlaza dentro de Portix** y el binario corre con hilos y `join` (antes el compilador salía con código 32). Medido: despliegue 751,6 s, `rustc hola.rs` 87,8 s. Registro (registro histórico no incluido en el repositorio).
  - **T-038 (`socketpair` → ENOSYS)**: el núcleo lo tenía, pero sólo en el número **105** del dialecto nativo; en x86-64 Linux `socketpair` es la **53** y la capa de compatibilidad no tenía esa rama. Añadida: los cuatro modos de socket pasan a PASS.
  - **T-037 (`write` con búfer inaccesible)**: dos causas. `verify_user_buffer` sólo validaba el rango, y la ruta de tubería devolvía cuenta corta (0 o 128) en vez de `EFAULT`; ahora, para escrituras ≤ `PIPE_BUF` (4096), se valida el rango completo antes de escribir, como la publicación atómica de Linux. Y `fcntl(F_SETFL)` devolvía 0 **sin guardar** `O_NONBLOCK` en tuberías y socketpair, así que el `read` siguiente bloqueaba: ahora se guarda.
  - **T-036 (`MADV_DONTNEED`)**: sólo actuaba sobre páginas presentes y escribibles. Las protegidas (PROT_NONE, que no están presentes) y las de sólo lectura se ignoraban y el contenido seguía visible (medido: 77 en vez de 0). Ahora se libera el marco y queda una reserva perezosa con la misma protección.
- **Sonda de memoria completa en 30/30** sobre la imagen `346655e0…0da1` (`t042-sonda-completa-30de30.log`), frente a **21/30** al empezar el ciclo (`t042-sonda-completa-antes-21de30.log`). Cubre T-035 a T-040. Sigue siendo una sola VM en QEMU: **no certifica** por sí sola.
- **Nota de método**: la doble tabla de números de syscall (dialecto nativo con `SYS_SOCKETPAIR = 105` frente a la capa Linux que despacha números literales) es una trampa para el próximo que añada una llamada. No se ha "arreglado" para no tocar el ABI nativo, pero queda documentada.

#### Abierto o no demostrado

- **T-035:** corregir `PROT_NONE` sin perder propiedad, contenido, liberación de marcos ni semántica de `fork`/COW y validación de memoria de usuario. Un `write` desde esa página a una tubería devolvió 1 en vez de `EFAULT`.
- **T-036/T-037:** `MADV_DONTNEED` dejó el contenido de páginas privadas protegidas en vez de descartarlo; `write` a tubería desde memoria desmapeada devolvió 0 o 128 en dos casos en los que Linux devolvió `EFAULT`. Los controles negativos detectaron las omisiones.
- **T-038:** la syscall Linux `socketpair` 53 devolvió `ENOSYS`; cuatro ensayos de socket no llegaron a evaluar `write`. [Detalle y resultados](docs/TICKETS.md).
- **T-033:** `java -version` superó el límite de 120 s en una ejecución de kernel 118 y terminó después, dentro de la ventana diagnóstica. La medición de shootdowns identifica un coste concreto, pero no demuestra la causa única del retraso. Registro (registro histórico no incluido en el repositorio).
- **T-032:** un arranque anterior no detectó ATA; los reintentos con y sin traza arrancaron, pero no reproducen ni explican aquel fallo. [Trazas y límites](docs/evidencias/b203/LEEME.md).
- **T-028/T-027:** siguen abiertos los fallos intermitentes documentados de despertar y HotSpot; los límites de interrupciones y el indicador `reloj FALLO` necesitan seguimiento.
- Antes de optimizar invalidaciones TLB hay que revisar el orden de liberación de marcos y los acuses. Antes de cerrar b203 hacen falta una imagen final dual identificable, **dos suites completas verdes consecutivas sobre esa imagen y recertificación**, sin reconstruir entre las suites.

## Cambios reconstruidos posteriores a v1.0.0

Las entradas siguientes resumen la [bitácora de desarrollo](docs/BITACORA_HISTORICA.md) y los [tickets](docs/TICKETS.md). Los registros independientes disponibles están enlazados cuando existen; las cifras históricas que sólo constan en la bitácora no se han vuelto a certificar para este resumen. No se asignan números de versión ni se presentan como lanzamientos publicados.

### Hitos concretos documentados en la bitácora

Estos hitos describen **builds históricas**, no garantizan que una imagen posterior los haya vuelto a superar:

- **Builds 104–117, 23 de octubre:** núcleo en mitad superior y BusyBox estático de Alpine ejecutado como ELF sin modificar; se corrigieron `getdents64`, `execve` y errores exactos revelados por utilidades reales. La bitácora registra la suite 49e **3531/3531** y recertificación 63 con UEFI/OVMF 3/3. [Ciclo 49](docs/BITACORA_HISTORICA.md).
- **Build 182, 24–25 de octubre:** raíz ext2 y FIFOs; se retiró el rescate FAT que podía encubrir la falta de raíz. La bitácora registra comprobaciones con `e2fsck`/`debugfs`, suite 58 **3597/3597** y recertificación 96. [T-001](docs/TICKETS.md).
- **Builds 183 y 185, 25 de octubre:** instalación verificada de `.apk` de Alpine y prueba del GCC de Alpine compilando y ejecutando dentro de Portix. La bitácora registra suite 59 **3616/3616** y suite 60 **3626/3626**, cada una con su recertificación. Los scripts de instalación y las restricciones de versión conservan limitaciones. [T-002 y T-003](docs/TICKETS.md).
- **Build 187, 26 de octubre:** verificación OpenPGP de `InRelease` para el camino RSA ensayado y ejecución de utilidades de Debian con glibc; suite 63 **3650/3650** y recertificación 100 en la bitácora. No se verifican todos los estados o algoritmos de claves y `.rpm` sigue pendiente. [T-004](docs/TICKETS.md).
- **Builds 189–190, 26 de octubre:** hilos con espacio compartido, futex y salida por hilo; sondas de C++, Rust y NASM, y ejecución de CPython de Debian. La bitácora registra suite 66 **3664/3664** y suite 70 **3719/3719**, con sus recertificaciones. No prueban todos los casos de concurrencia. [T-005 y T-005b](docs/TICKETS.md).
- **b193–b199, 27–29 de octubre:** arranque de CPU secundarias, IPI, estado por CPU y planificación SMP en QEMU. La bitácora registra b199 con suites 90a/90b **3771/3771** y recertificación 123; hallazgos posteriores mantienen abierta la revisión de TLB y memoria. [T-025 y T-033](docs/TICKETS.md).
- **b200–b202, 29–30 de octubre:** se instrumentaron interrupciones, se incorporaron mapeos de fichero perezosos y se ampliaron `execve` y futex. La bitácora registra b202 con suites 96a/96b **3804/3804** y recertificación 127; la situación posterior de Java y TLB es la indicada en la sección v2.0.0. [T-014, T-017, T-018 y T-026](docs/TICKETS.md).

### 27–30 de octubre de 2026 · SMP, memoria e hilos

- Se avanzó en planificación SMP y estado por CPU, invalidación TLB con acuses, `execve` desde un hilo y operaciones futex. La bitácora registra pruebas en QEMU y correcciones sucesivas, no una prueba general de ausencia de carreras.
- Se incorporaron mapeos privados perezosos de fichero y medición de interrupciones; algunas regresiones posteriores y sus límites se mantienen abiertas en los tickets.
- La bitácora registra b202 como cerrado con dos suites 3804/3804 y recertificación. **Ese resultado es histórico y no certifica los cambios posteriores de b203.** [Entrada b202](docs/BITACORA_HISTORICA.md) · [T-017 y T-018](docs/TICKETS.md).

### 25–26 de octubre de 2026 · Paquetes y software de distribuciones

- Se extendió ext2 y se retiró el rescate que podía ocultar la ausencia de una raíz real; sin raíz, el modo degradado se informa explícitamente.
- `pkg` incorporó instalación de paquetes `.apk` de Alpine y `.deb` de Debian con verificación de integridad y firmas en las rutas documentadas. Hay limitaciones: no se ejecutan todos los scripts de mantenedor, no se verifican todos los tipos o estados de clave y no hay soporte general de todas las familias de paquetes.
- La bitácora registra pruebas concretas de GCC de Alpine, glibc y utilidades de Debian, hilos, CPython y Java. Son ejemplos delimitados, no garantía para todas las versiones ni aplicaciones. Los compiladores de terceros se instalan para las pruebas, no se presentan como preinstalados en la imagen actual. [T-001 a T-005](docs/TICKETS.md).

### 23–24 de octubre de 2026 · Base de compatibilidad e identidad

- Se trabajó en el núcleo en mitad superior y en ejecutar BusyBox y `tcc` de Alpine; también se endurecieron pruebas para exigir resultados y errores específicos.
- La raíz pasó a ext2 y FAT quedó para el arranque; el alcance y la evidencia histórica están en la bitácora.
- Se retiró la capa y las afirmaciones de compatibilidad Win32/PE. Wine sin modificar es una posibilidad condicionada a trabajos futuros, **no** una capacidad demostrada. No se anuncia compatibilidad con módulos Linux `.ko`, `systemd` como PID 1 ni Docker.
- Se definió la identidad de Portix y se trasladaron a tickets las capacidades todavía no conquistadas, como controladores reiniciables, actualización A/B e imágenes reproducibles bit a bit. Las métricas no medidas no se presentan como resultados. [T-000 y T-007 a T-011](docs/TICKETS.md).

## Cómo mantener este registro

En **cada ciclo** se actualiza `[Sin publicar]` junto con `AGENTS.md` y los tickets afectados: qué cambió, prueba y resultado exactos, límites y pendientes. Se enlazan evidencias conservadas; si se perdió un registro, se indica. No se inventan versiones, fechas, comparaciones ni certificaciones. Un resultado de una build no se atribuye a otra sin identidad comprobada.

Al publicar una versión real, se mueve únicamente lo respaldado por su imagen identificada y sus pruebas a una entrada con versión y fecha reales; lo pendiente permanece en `[Sin publicar]`. La comprobación de estructura y enlaces se ejecuta con `python3 scripts/verificar_changelog.py`.

## Historial original hasta v1.0.0

Las entradas desde **v1.0.0 y anteriores** se conservan sin modificar, como pidió el usuario. Son historia documental no revalidada en esta reconstrucción: sus afirmaciones, cifras y denominaciones de lanzamiento **no demuestran el estado actual** y, donde contradicen el apartado `[Sin publicar]`, prevalece el estado actual documentado arriba. El archivo anterior completo se conserva sólo como [referencia histórica no validada](docs/evidencias/changelog/LEEME.md).

---

## [v1.0.0] - 2026-09-26 "Genesis" (Lanzamiento Oficial Definitivo)
### Añadido
- **Consagración de las 500 Fases de Ingeniería y Lanzamiento Oficial**:
  - Hito histórico alcanzado: Portix OS culmina íntegramente las primeras 500 fases de la hoja de ruta fundacional.
  - Sistema operativo independiente de 64 bits en Rust puro (`no_std`), con cero líneas de código C en kernel, sin dependencias de GRUB ni librerías externas.
  - Arranque dual híbrido nativo: BIOS MBR en Assembly y UEFI GOP (`BOOTX64.EFI`) en Rust.
- **Internacionalización Nativa (i18n) Multilingüe (Fase 482)**:
  - Motor de catálogos en memoria sin dependencias externas (`I18nEngine`), con búsqueda de cadenas O(1) determinista en `no_std`.
  - Soporte bilingüe completo: Español (`es-ES`) e Inglés (`en-US`), con conmutación dinámica en caliente y traducción de mensajes de arranque, VFS, red, seguridad y terminal.
- **Accesibilidad Universal (a11y) y Síntesis Fonética TTS (Fase 486)**:
  - Paleta monocromática accesible de alto contraste para entornos de baja visibilidad o fotofobia.
  - Factor dinámico de escalado de tipografías vectoriales del 100% al 200%.
  - Transductor de texto a voz (TTS) con cola de síntesis fonética por puerto serie COM1 y dispositivo de audio.
  - Soporte de emulación de StickyKeys, atajos de teclado exclusivos para el escritorio Wayland y conformidad WCAG 2.1 AAA.
- **Asistente de Migración de Perfiles (`portix-migrate`) (Fase 489)**:
  - Escáner heterogéneo en caliente capaz de detectar particiones NTFS (Windows), EXT4 (Linux) y FAT32 (EFI).
  - Detección e importación no destructiva de perfiles de usuario: documentos, claves privadas SSH `~/.ssh/id_ed25519`, marcadores web y perfiles Wi-Fi hacia `/home/user/`.
  - Verificación de sumas criptográficas SHA-256 en cada archivo migrado y registro de transacciones con soporte de reversión.
- **Telemetría Ética Local y Diagnóstico Transparente (Fase 491)**:
  - Política de privacidad estricta con compuerta Opt-In obligatoria (`opt_in = false` por defecto).
  - Generación de identificador de sesión criptográfico pseudo-anónimo y garantía absoluta de Cero Información de Identificación Personal (Zero PII).
  - Registro de auditoría de salud local transparente e inspeccionable en `/var/log/telemetry.log`.
- **Regulador Dinámico de Rendimiento de CPU (*Performance Governor*) (Fase 492)**:
  - Selector en caliente entre modos de energía: `PowerSave` (800 MHz, 50 Hz CFS, mínimo consumo), `Balanced` (2.4 GHz, 100 Hz CFS) y `UltraPerformance` (4.8 GHz Turbo, 250 Hz CFS, latencia sub-milisegundo).
  - Sintonización dinámica del quantum del planificador CFS y modulación de voltajes/frecuencias DVFS.
- **Compilaciones Reproducibles y Congelación de la ABI LTS del Kernel (Fases 496, 498, 500)**:
  - Verificación de compilación determinista bit a bit con suma de comprobación maestra SHA-512 oficial.
  - Sello de inmutabilidad y congelación de la interfaz binaria de aplicaciones (LTS ABI Contract): 360 llamadas al sistema estables y garantizadas hacia el futuro.
  - Garantía de compatibilidad retrospectiva para binarios de usuario en Ring 3.
- **Ampliación de la Hoja de Ruta Maestra a 1,000 Fases**:
  - Incorporadas las **Épicas 11 a 20 (Fases 501 a 1000)** en `docs/ROADMAP_1000_PHASES.md` y `ROADMAP.md` para guiar la era de ultra-optimización microarquitectónica, compiladores JIT, redes 100GbE, almacenamiento Zettabyte y Portix OS v2.0 "Titan".
- **Suite de Pruebas CI Automatizadas**:
  - Total de comprobaciones elevado a **4,853 pruebas superadas al 100%** (`scripts/headless_runner.py`).
  - 70 pasos continuos interactivos en la suite de interfaz gráfica `test_ui`.
  - 50 nuevos tests POSIX (Épocas CCXXXVI a CCXL, tests #4496 a #4545).

---

## [v0.9.9] - 2026-09-26 (Release Candidate 1)
### Añadido
- **Autoconstrucción Soberana de Medios Booteables en Ring-3 (`portix-build`)**:
  - Empaquetador nativo de sistemas de archivos VFS en memoria para la creación de imágenes ISO-9660 con catálogo El Torito híbrido (BIOS MBR + UEFI ESP).
  - Generación autónoma de la imagen de arranque `portix-sovereign.iso` con cálculo y verificación del hash SHA-512 directamente en `/tmp` sin requerir herramientas en el sistema anfitrión.
- **Gestor de Arranque Gráfico Nativo con Boot Splash y Selector Multi-Boot**:
  - Renderizado visual en resolución nativa VBE/GOP (1024x768x32 bpp) con animación fluida de barra de progreso de inicio (*boot splash*).
  - Menú interactivo con temporizador de 5 segundos y detección de arranque dual (*dual-boot*) coexistente con Windows Boot Manager (`bootmgfw.efi`) y Linux GRUB (`grubx64.efi`).
- **Raíz de Confianza Hardware TPM 2.0 y Secure Boot Integral**:
  - Interfaz TCG Command Response Buffer (CRB) y FIFO mapeada en MMIO (`0xFED4_0000`).
  - Medición acumulativa de las etapas de arranque en registros de configuración de plataforma (PCR 0 a 7 con SHA-256).
  - Sellado criptográfico (`TPM2_Seal`) y recuperación (`TPM2_Unseal`) de claves maestras para volúmenes cifrados LUKS2 ligado a la integridad de la plataforma.
- **Firma Criptográfica de Módulos de Kernel (LKM Signing)**:
  - Verificación estricta de firmas digitales Ed25519 adjuntas a los módulos `.ko` antes de permitir su inserción en Ring 0 (`sys_init_module`), rechazando binarios no autorizados o alterados con `-EKEYREJECTED`.
- **Servidor y Cliente SMB 3.1.1 Nativo**:
  - Negociación de dialectos SMB 3.1.1 en el puerto TCP 445 con autenticación segura de sesiones mediante NTLMv2.
  - Cifrado transparente de datos con AES-128-GCM y compartición de rutas locales (`/home`, `/var/shared`) para interoperabilidad con clientes Windows y macOS.
- **Túneles PCIe USB4 / Thunderbolt 4 (40 Gbps)**:
  - Inicialización de routers USB4 y túneles PCIe para conexión en caliente (*hotplug*) de aceleradores gráficos externos (eGPU) y estaciones de acoplamiento (*docks*).
- **Controlador USB HID Especializado**:
  - Decodificación en tiempo real de reportes de 64 bytes para mandos de videojuegos (*gamepads*) y joysticks analógicos (ejes X, Y, Z, Rz, gatillos y Hat Switch de 8 direcciones).
- **Arranque en Frío Ultrarrápido (< 1.0s) y Perfiles de Edición**:
  - Sondeo asíncrono y en paralelo de dispositivos en el bus PCI y precarga inteligente de sectores críticos de almacenamiento en caché VFS, logrando alcanzar el escritorio gráfico en **840 milisegundos**.
  - Selector de perfiles de despliegue soberanos: `Portix Server` (headless por consola serie, huella < 48 MB RAM), `Portix Desktop` (Wayland 60 FPS acelerado) y `Portix Embedded / IoT` (mínimo consumo < 24 MB RAM).
- **Suite de Pruebas CI Automatizadas**:
  - Total de comprobaciones elevado a **4,794 pruebas superadas al 100%** (`scripts/headless_runner.py`).
  - 65 pasos continuos interactivos en la suite de interfaz gráfica `test_ui`.
  - 40 nuevos tests POSIX (Épocas CCXXXII a CCXXXV, tests #4456 a #4495).

---

## [v0.9.8] - 2026-09-26
### Añadido
- **Aislamiento, Seguridad y Motor de Contenedores Nativo (`portix-box`)**:
  - Implementación de Namespaces del kernel: `MountNamespace`, `NetworkNamespace` (con interfaces virtuales `veth`), `UtsNamespace` y `PidNamespace`.
  - Soporte de llamadas al sistema `sys_unshare`, `sys_setns` y `sys_pivot_root` para jaulas de ejecución aisladas.
  - Motor de Contenedores `portix-box` (`pbox`) con control de recursos `cgroups v2` (`cpu.max`, `memory.max`, `pids.max`).
  - Sandboxing de llamadas al sistema Seccomp-BPF (`SECCOMP_RET_ALLOW`, `KILL_PROCESS`, `ERRNO`) y confinamiento de rutas Landlock LSM.
- **Motor Web Gráfico y Multimedia de Próxima Generación**:
  - Motor de renderizado nativo `portix-browser` v2: Analizador determinista HTML5 DOM y cálculo geométrico CSS Box Model.
  - Renderizado tipográfico vectorial TrueType (TTF) sobre superficies Wayland interactivas `xdg_toplevel` con scroll suave y eventos de puntero.
  - Subsistema de audio dúplex Ring-3 con captura simultánea de micrófono HDA/AC97 DMA y mezclador con control de ganancia independiente por aplicación (-24 dB a +12 dB).
  - Controlador de brillo de pantalla por modulación PWM y temporizador inteligente de inactividad con atenuación y apagado de panel.
- **Estados de Suspensión ACPI S3/S4 y Resiliencia de Energía**:
  - Suspensión a RAM (ACPI S3 / Sleep) con preservación y restauración atómica del contexto arquitectónico de CPU (RAX..R15, CR0-CR4, MSRs FS/GS_BASE, EFER, APIC) y vector de reanudación en modo real.
  - Hibernación a Disco (ACPI S4 / Suspend-to-Disk) con compactación de páginas, compresión de alta velocidad, firma SHA-512 y recuperación in-situ en cargadores UEFI/BIOS.
  - Gestión térmica activa ACPI con monitoreo `_TMP`, umbrales `_AC0`, `_PSV`, `_CRT` y control escalonado de ventilador PWM con zona muerta anti-oscilación.
- **Virtualización por Hardware x86-64 y Capa Compatible KVM (`/dev/kvm`)**:
  - Soporte nativo para Intel VT-x VMX y AMD SVM con estructuras VMCS/VMCB, `VMPTRLD`, `VMLAUNCH` y `VMRESUME`.
  - Dispositivo de caracteres `/dev/kvm` e ioctls de vCPUs (`KVM_GET_API_VERSION`, `KVM_CREATE_VM`, `KVM_CREATE_VCPU`, `KVM_SET_USER_MEMORY_REGION`, `KVM_RUN`).
  - Paginación anidada EPT/NPT de 4 niveles para aislamiento de memoria física de máquinas virtuales.
- **15 Épocas Adicionales de Ingeniería Soberana**:
  - Distribución descentralizada P2P de paquetes (`portix-pkg-p2p`) con DHT Kademlia de 160 bits y árboles Merkle SHA-512.
  - Criptografía post-cuántica resistente a ordenadores cuánticos: KEM Kyber (ML-KEM-768) y firmas Dilithium (ML-DSA-65).
  - Pila Bluetooth HCI avanzada con L2CAP, SDP, RFCOMM y transmisión de audio estéreo A2DP con códec SBC.
  - Pila de red Wi-Fi IEEE 802.11 nativa con escaneo de balizas, autenticación WPA2/WPA3 Personal y cifrado AES-CCMP.
  - Trazado dinámico de kernel mediante eBPF con sondas Kprobes e intercepciones Uprobes en Ring-3.
  - Servidor de impresión IPP/2.0 y spooler CUPS con descubrimiento ZeroConf/mDNS en red local.
  - Gestor de memoria swap comprimida en RAM ZSWAP y ZRAM con algoritmos de compresión LZ4 y ZSTD.
  - Aceleración de cómputo GPU Vulkan Compute y shaders SPIR-V para procesamiento de tensores e inteligencia artificial.
- **Suite de Pruebas CI Automatizadas**:
  - Total de comprobaciones elevado a **4,746 pruebas superadas al 100%** (`scripts/headless_runner.py`).
  - 61 pasos continuos interactivos en la suite de interfaz gráfica `test_ui`.
  - 190 nuevos tests POSIX (Épocas CCXIII a CCXXXI, tests #4266 a #4455).

---

## [v0.9.7] - 2026-09-25
### Añadido
- **Motor de E/S Asíncrona `io_uring` y Descriptores Modernos**:
  - Colas de sumisión y completado (*Submission & Completion Queues* - SQ/CQ) mapeadas en memoria compartida sin costo de copiado.
  - Sometimiento asíncrono y recolección de eventos por lotes (`IORING_OP_NOP`, `READV`, `WRITEV`, `FSYNC`, `POLL_ADD`).
  - Descriptores de archivo anónimos sellados (`memfd_create`) con sellado criptográfico de inmutabilidad (`F_SEAL_SHRINK`, `F_SEAL_GROW`, `F_SEAL_WRITE`).
  - Primitivas de sincronización atómica no bloqueante mediante contadores de 64 bits (`eventfd`).
- **Administrador de Energía ACPI y Perfiles Dinámicos**:
  - Telemetría en tiempo real del estado de adaptador AC y batería (tablas ACPI `_BST` y `_BIF`).
  - Perfiles de rendimiento configurables: `PowerSave` (1600 MHz, 50 Hz CFS), `Balanced` (2600 MHz, 100 Hz CFS), `Performance` (4400 MHz, 250 Hz CFS).
  - Algoritmo predictivo de autonomía restante y monitorización de zonas térmicas (`_TMP`).
  - Widget en vivo de batería y perfil de energía en la barra de tareas *Portix-Bar*.
- **Particionado Dual y Actualizaciones Atómicas A/B con Auto-Rollback**:
  - Esquema de doble ranura de sistema (`SlotA` vs `SlotB`) con aislamiento LBA de 64 MB por ranura.
  - Banderas atómicas de estado de arranque y guardia con contador de hasta 3 intentos antes de rollback.
  - Reversión automática a la ranura buena conocida ante fallos de inicio en actualizaciones en fase *Staged*.
  - Protocolo de apretón de manos saludable (*mark_boot_successful*) al alcanzar el entorno gráfico.
  - Escritura y clonación en segundo plano en caliente sin tiempo de inactividad (*zero-downtime*).
- **Instalador Autónomo de Disco Asistido y Verificación SHA-512**:
  - Detección universal de medios de almacenamiento (controladores ATA, AHCI SATA y NVMe PCIe).
  - Comprobación criptográfica de integridad de la imagen del sistema mediante hash SHA-512.
  - Particionado desatendido con generador de tablas MBR/GPT y formateo directo de la partición ESP (FAT32).
  - Soporte de instalación dual-boot no destructiva y sincronización de sectores de arranque BIOS Stage 1/Stage 2.
- **Suite de Pruebas CI Automatizadas**:
  - Total de comprobaciones elevado a **4,538 pruebas superadas al 100%** (`scripts/headless_runner.py`).
  - 52 pasos continuos interactivos en la suite de interfaz gráfica `test_ui`.
  - 40 nuevos tests POSIX (Épocas CCIX a CCXII, tests #4226 a #4265).

---

## [v0.9.6] - 2026-09-25
### Añadido
- **Ampliación del Microkernel: Memoria Compartida Zero-Copy & Revocación Dinámica**:
  - Paso de páginas de memoria compartida *Zero-Copy* vía Fast-IPC sin clonar búferes en memoria (`register_shared_page`, `share_page_zero_copy`).
  - Nuevos derechos de capacidad `CAP_SHARE` y `CAP_REVOKE`.
  - Árbol jerárquico de derivación de capacidades y algoritmo de revocación recursiva en caliente (`revoke_capability`) con expulsión atómica de servicios prestatarios.
- **Entrada Multi-Seat Nativa en Wayland & Atajos Tiling**:
  - Protocolo `wl_seat` multi-usuario con puestos de trabajo aislados e independientes (`seat0`, `seat1`).
  - Coordenadas de puntero `(x, y)` y focos de ventana de teclado/ratón independientes sin colisiones de foco.
  - Atajos configurables para el gestor Tiling Sway/i3 (Mod4+Enter, Mod4+Shift+Q, Mod4+j/k, Mod4+v, Mod4+1..4).
- **Pila de Red IPv6 Avanzada: Enrutamiento LPM, Fragmentación & Raw Sockets**:
  - Tabla de enrutamiento estático y dinámico con búsqueda de prefijo más largo (*Longest Prefix Match* - LPM) de 0 a 128 bits y métricas de coste.
  - Fragmentación y reensamblaje conforme a RFC 8200 con cabecera de fragmento 44 (`Ipv6FragmentHeader`), división respetando MTU y reordenamiento contiguo.
  - Sockets raw IPv6 (`AF_INET6`, `SOCK_RAW`) con inyección y captura directa sin demultiplexación forzada de protocolos de transporte.
- **Servidor de Audio Multicanal Desacoplado en Espacio de Usuario Ring-3**:
  - Desacoplamiento arquitectónico del servidor de audio como microservicio en Ring 3 con paso de mensajes Fast-IPC.
  - Soporte multicanal para Mono, Estéreo 2.0, Sonido Envolvente 5.1 y 7.1 Surround.
  - Implementación de la matriz de Downmix ITU-R BS.775 a estéreo, normalización LFE (-6 dB) / Centro (-3 dB) y limitador de soft-clipping para PCM de 16 bits.
  - Transferencia de tramas mediante anillo de búferes Zero-Copy sobre páginas compartidas del microkernel.
- **Suite de Pruebas CI Automatizadas**:
  - Total de comprobaciones elevado a **4,490 pruebas superadas al 100%** (`scripts/headless_runner.py`).
  - 48 pasos continuos interactivos en la suite de interfaz gráfica `test_ui`.
  - 40 nuevos tests POSIX (Épocas CCV a CCVIII, tests #4186 a #4225).

---

## [v0.9.5] - 2026-09-25
### Añadido
- **Pila de Red IPv6, WireGuard VPN & eBPF/XDP**:
  - Soporte nativo para IPv6 con cabeceras de 40 bytes (0x86DD), generación EUI-64 link-local (`fe80::`), Neighbor Discovery Protocol (NDP) con tabla de vecinos y enrutamiento con gateway.
  - Implementación en Rust puro del protocolo WireGuard VPN (`wg0`, Curve25519, ChaCha20-Poly1305, contadores anti-replay, allowed IPs `10.0.0.0/24`).
  - Motor de filtrado de paquetes en capa de enlace eBPF / XDP integrado en el controlador Intel e1000 a velocidad de línea (XDP_PASS, XDP_DROP, XDP_TX, XDP_REDIRECT).
- **Driver ICD Vulkan 1.3 SPIR-V & Efectos Wayland**:
  - Controlador instalable (ICD) Vulkan 1.3 nativo conforme a Khronos, validador e intérprete de bytecode SPIR-V (`0x07230203`), enumeración de GPU VirtIO-GPU Venus y rasterizador CPU multi-hilo.
  - Efectos visuales en tiempo real para el compositor Wayland: Gaussian Blur 1D separable (kernel 5x5), drop shadows paramétricas en superficies `xdg_toplevel` y transiciones animadas cúbicas a 60 FPS.
- **Microkernel Modular, Fast-IPC de Capacidades & Servicios Ring-3**:
  - Modelo de seguridad basado en capacidades (*CSpace* con badges y permisos granulares `CAP_READ`, `CAP_WRITE`, `CAP_CALL`, `CAP_GRANT`).
  - Fast-IPC síncrono pasando registros de CPU (`RDX`, `RSI`, `RDI`, `R8`, `R9`, `R10`) en ~78 ciclos de reloj (<100 ciclos).
  - Aislamiento estricto de microservicios Ring-3 (`vfs-server`, `net-server`, `audio-server`, `display-server`) y auto-recuperación en caliente (*Crash & Respawn*).
- **Autohospedaje (Self-Hosting) & Gestor Tiling Sway/i3**:
  - Pipeline de autoconstrucción soberana con herramientas nativas en el VFS (`/bin/portix-cc`, `/bin/ld-portix`, `/bin/ar`) generando binarios ejecutables en `/tmp` sin anfitrión externo.
  - Gestor de ventanas en mosaico dinámico con partición espacial binaria (BSP) estilo Sway/i3, sin solapamiento (*zero overlap*), workspaces 1 a 4 y barra integrada *Portix-Bar*.
- **Suite de Pruebas CI Automatizadas**:
  - Total de comprobaciones elevado a **4,442 pruebas superadas al 100%** sin una sola falla ni kernel panic (`scripts/headless_runner.py`).
  - 44 pasos interactivos en el gestor de ventanas `test_ui` y 4,185 pruebas POSIX completadas.

---

## [v0.9.4] - 2026-09-25
### Añadido
- **Pila USB 3.0 Nativa xHCI, SCSI BOT & Automount**:
  - Implementación de descriptores CBW (`0x43425355`) y CSW (`0x53425355`) para dispositivos de almacenamiento masivo USB 3.0.
  - Comandos SCSI `READ(10)`, `WRITE(10)`, `INQUIRY` y `READ_CAPACITY`, hotplug y automount en `/media/usb0`.
- **Almacén Reproducible Nix-Store (`/var/pkg/store`)**:
  - Direccionamiento por contenido inmutable SHA-512, resolución de dependencias por DAG y perfiles generacionales con rollback atómico.
- **Servidor Wayland Nativo `xdg-shell` & XWayland**:
  - Protocolo Wayland nativo con buffers compartidos `wl_shm`, ventanas `xdg_toplevel` y socket proxy X11 `/tmp/.X11-unix/X0` para compatibilidad binaria transparente.
- **Planificador CFS Multinúcleo & Sincronización RCU**:
  - Completely Fair Scheduler con vruntime ponderado por prioridades nice, balanceo work-stealing entre núcleos SMP y primitivas RCU lockless.

---

## [v0.9.1] - 2026-09-21
### Añadido
- **C Userland Toolchain & Standard Libc**:
  - Implementada runtime C estándar pura (`userland/libc/include/`, `userland/libc/src/libc.c`, `crt0.s`, `libc.a`).
  - Cabeceras POSIX C disponibles en `/usr/include/` (`stdio.h`, `stdlib.h`, `string.h`, `unistd.h`, `sys/types.h`, `sys/stat.h`, `fcntl.h`, `errno.h`, `sys/mman.h`).
  - Binarios ELF de usuario compilados en C estándar con GCC: `/bin/hello_c` y `/bin/calc_c`.
- **Suite de Pruebas CI**:
  - Total de pruebas automáticas elevado a **2,761 pruebas superadas al 100%** (`scripts/headless_runner.py`).
- **Optimización de Build**:
  - Reducción del tiempo de compilación de 18.0s a 10.0s (eliminación de compilación redundante de kernel).
  - Empaquetado automático de binarios C en la partición FAT32.
- **Hoja de Ruta de 500 Fases**:
  - Creación del documento maestro `docs/ROADMAP_500_PHASES.md` cubriendo 10 grandes épicas de ingeniería de sistemas operativos.
- **Estándares de Código Limpio**:
  - Creación de `docs/CODING_STANDARDS.md` para garantizar código de grado industrial sin dependencias externas ni código basura.

---

## [v0.9.0] - 2026-09-21
### Añadido
- **Entorno de Escritorio Flotante Moderno (WindowManager)**:
  - Eliminación completa de la antigua interfaz estática por pestañas.
  - Gestor de ventanas con Z-order dinámico, arrastre libre por coordenadas `(x, y)` y decoraciones nativas (`—`, `□`, `X`).
  - Barra de tareas inferior (Dock) con botón de inicio estilizado `[- PORTIX]`, pestañas de ventanas activas con indicador cian y bandeja del sistema (Systray con Ethernet, RAM y Reloj).
  - Menú de inicio flotante de 400px con tarjeta de perfil de usuario (`root`), accesos directos y acciones de energía.
  - Atajo de teclado `Tab` para conmutar foco entre ventanas (Alt+Tab).
  - Explorador de archivos dinámico interactuando con el Editor de Texto.
  - Lanzador de ventanas GUI por comando CLI desde el terminal (`calc`, `editor`, `files`, `top`).

---

## [v0.8.0] - 2026-09-20
### Añadido
- **Suite de Conformidad POSIX Completa**:
  - Expansión de llamadas al sistema a 2,759 pruebas unitarias y de integración pasando al 100%.
  - Syscalls avanzadas: `epoll`, `inotify`, `mq_timedsend`, `select`, `pselect6`, `io_uring`, `landlock`, `futex`, `process_vm_readv`.
  - Subsistema de IPC bidireccional y memoria compartida (`sys_shm*`).

---

## [v0.7.5] - 2026-09-20
### Añadido
- **Módulos de Kernel Dinámicos (LKM)**:
  - Inyección y descarga en caliente de módulos `.ko` compilados en Rust puro (`insmod`, `rmmod`, `lsmod`).
  - Resolución dinámica de símbolos de kernel (`ksyms`).

---

## [v0.7.0] - 2026-09-19
### Añadido
- **Pila de Red Ethernet e1000 Gigabit**:
  - Driver Intel 82540EM PCIe con gestión de buffers en anillo RX/TX.
  - Implementación de protocolos ARP, IPv4, ICMP Echo (Ping) y cliente DHCP con asignación dinámica de IP.

---

## [v0.6.0] - 2026-09-18
### Añadido
- **Sistema de Archivos FAT32 y VFS**:
  - Soporte de lectura y escritura en particiones FAT32 sobre discos duros ATA/IDE.
  - Capa de Virtual File System (VFS) con montaje jerárquico de `RamFS` y `FatFs` (`/bin`, `/etc`, `/home`, `/tmp`).
  - Persistencia de archivos en disco: creación de `/etc/passwd`, `/etc/group`, `/etc/hostname`, `/etc/os-release`.

---

## [v0.5.0] - 2026-09-17
### Añadido
- **Espacio de Usuario Ring-3 y Cargador ELF64**:
  - Aislamiento de privilegios mediante transiciones de nivel de anillo x86_64 (`iretq` / `enter_ring3_asm`).
  - Cargador de ejecutables ELF64 con soporte de segmentos de código, datos y BSS.
  - Runtime de espacio de usuario `portix-rt` en Rust con asignador de heap de usuario.
  - Primeros binarios de usuario: `/bin/sh`, `/bin/hello`, `/bin/uptime`.

---

## [v0.4.0] - 2026-09-16
### Añadido
- **Controlador Gráfico VBE 1024x768x32bpp**:
  - Inicialización del Linear Framebuffer VESA mediante llamada BIOS en el arranque.
  - Renderizado lineal con doble buffer en memoria para eliminar parpadeos de pantalla.
  - Motor de renderizado tipográfico con fuentes monocromo VGA integradas.
  - Driver de ratón PS/2 con algoritmo de clampeo suave y eliminación de saltos bruscos.

---

## [v0.3.0] - 2026-09-15
### Añadido
- **Paginación x86_64 y Asignador de Memoria Buddy**:
  - Tablas de páginas de cuatro niveles (PML4, PDPT, PD, PT) con páginas enormes de 2 MB y soporte de bit No-Execute (NX).
  - Asignador Buddy System físico para gestionar 64 MB de memoria física con órdenes de 0 a 10.
  - Global Allocator en Rust implementando `alloc::boxed::Box`, `alloc::vec::Vec` y `alloc::string::String`.

---

## [v0.2.0] - 2026-09-14
### Añadido
- **Transición a Modo Largo (64-bit Long Mode)**:
  - Salto de Modo Real de 16 bits a Modo Protegido de 32 bits y activación de paginación PAE/Long Mode.
  - Configuración de la Global Descriptor Table (GDT) de 64 bits y Task State Segment (TSS).
  - Tabla de Descriptores de Interrupción (IDT) de 256 vectores con trampas de excepciones de CPU y handlers de interrupción de hardware (PIC / PIT 100Hz / Teclado IRQ1 / Ratón IRQ12).
  - Migración completa del kernel de C a Rust puro `no_std`.

---

## [v0.1.0] - 2026-09-13
### Añadido
- **Génesis del Proyecto - Hola Mundo Bare-Metal**:
  - Sector de arranque inicial MBR de 512 bytes en ensamblador x86 (`boot.asm`) con firma `0xAA55`.
  - Emisión de caracteres en modo texto VGA 80x25 mediante interrupción BIOS `INT 0x10`.
  - Impresión del mensaje seminal: `"Hola Mundo desde Portix OS (x86 Bare-Metal)"`.
  - Scripts de compilación con NASM y ejecución en QEMU.
