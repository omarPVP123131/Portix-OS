# Pruebas de `/bin/test_posix` fuera del cómputo (segunda pasada de credibilidad, ciclo 47)

Total fuera del cómputo: **1146** (2.2.0, T-105 lote 1: se borran los 219 `RESUMEN-DE-EPOCA` y 826 `PENDIENTE` vagas o de cosas que Portix no tiene; recuento del runner: PENDIENTE 572, SIN-SUSTRATO 574, RESUMEN-DE-EPOCA 0; la tabla de destino de cada una está en [`docs/evidencias/t105/destino.md`](evidencias/t105/destino.md)) (2.2.0, total anterior **2191**: 2.2.0, T-209: 3367 `PENDIENTE` pasa a contar con los discos NVMe del registro; recuento del runner: PENDIENTE 1398, SIN-SUSTRATO 574, RESUMEN-DE-EPOCA 219) (2.2.0, T-185: 4052 `PENDIENTE` y 4053 y 4054 `SIN-SUSTRATO` de T-125 pasan a contar con el dispositivo DRM; recuento del runner: PENDIENTE 1399, SIN-SUSTRATO 574, RESUMEN-DE-EPOCA 219) (2.2.0, tras T-154: 7 de las retiradas vuelven con dueño, 6 `SIN-SUSTRATO` y 1 `PENDIENTE`; recuento del runner: PENDIENTE 1400, SIN-SUSTRATO 576, RESUMEN-DE-EPOCA 219) (2.2.0, T-154: 276 menos al retirar las `SIN-SUSTRATO` genéricas que ningún ticket del plan recoge, y 21 pasan a `PENDIENTE` porque el sustrato existe; recuento del runner: PENDIENTE 1399, SIN-SUSTRATO 570, RESUMEN-DE-EPOCA 219) (2.2.0: 6 menos al retirar los dispositivos loop, T-098; 12 menos con `chroot` real, TEST 4930; recuento del runner: PENDIENTE 1378, SIN-SUSTRATO 867, RESUMEN-DE-EPOCA 219) (2.2.0: 25 menos al seguir `pkey_*` la semántica de Linux sin PKU, TEST 4929; recuento del runner: PENDIENTE 1384, SIN-SUSTRATO 879, RESUMEN-DE-EPOCA 219; también se quitan de la tabla las 7 filas de `syslog` que ya contaban) (2.2.0: 7 menos al hacer real `syslog`, TEST 4927) (2.2.0 etapa 2c: 99 más por IPC System V y 412 más, `SIN-SUSTRATO`, porque 45 syscalls nativas que fingían éxito ahora devuelven -ENOSYS; ver abajo) (2.2.0 etapa 2a: 104 más al retirar del cómputo las pruebas que sólo comprobaban que un fichero existe, las de `let ok = true;` y los resúmenes «Grand Master» que sólo llamaban a getpid; recuento sacado del propio `test_posix`) (2.2.0: 38 menos al borrar los programas de demostración de la etapa 1; antes 1936, cifra de la suite 48f) (ciclo 46: 1 605; en el ciclo 47 el detector de `scripts/build.py` encontró **373 tautologías más** que habían escapado: 349 `println!` incondicionales en TEST 4546-4895 y 24 bloques `let ok = true;` cuya descripción contenía palabras clave como `pipe(`).

| Categoría | Cantidad | Significado |
|---|---|---|
| `PENDIENTE` | 572 | Hay sustrato real en Portix; falta escribir una prueba que pueda fallar o borrarla si ya la cubre una que cuenta (T-105). |
| `SIN-SUSTRATO` | 574 | Falta en Portix el subsistema que comprueban. **No verificables** hasta que llegue. Cada una lleva en el mensaje el ticket que lo traerá (`SIN-SUSTRATO (T-NNN):`); `scripts/verificar_sin_sustrato.py` falla si falta, si el ticket no existe o si ya está Hecho (T-154). |
| `RESUMEN-DE-EPOCA` | 0 | Bloques «Grand Master/Epoch» sin prueba propia. Los 219 se borraron en T-105; el avance de una época lo certifican sus pruebas individuales. |

## Convertidas en pruebas reales en el ciclo 47 (18)

| TEST | Comprobación real |
|---|---|
| 17 | `Vec` de 200 000 `u64` y `brk(0)` antes/después: el break crece ≥1,6 MB |
| 2741 / 3151 / 4007 | COW tras `fork`: el hijo escribe (1 y 64 páginas), el padre conserva el valor; la escritura del padre no se filtra al hijo |
| 2756 | `sigaction`+`kill` a sí mismo con señales RT 40 y 63: el manejador recibe el número correcto; 65 → `EINVAL` |
| 2757 | `sigprocmask` con bits 40 y 63: se leen bloqueados y luego desbloqueados |
| 2926 / 3959 | `/bin/sh -c 'echo etapa-uno \| cat \| cat > /tmp/f'` y lectura del fichero |
| 3264 | `rename` ramfs→FAT32 devuelve `EXDEV` (-18) y el origen queda intacto |
| 3362 | `st_mode` de fichero regular, `/bin` y `/dev/null` (S_IFREG/S_IFDIR/S_IFCHR) |
| 3649 | `sched_setaffinity` en el padre, `sched_getaffinity` en el hijo: la máscara se hereda |
| 3956 / 3957 / 3958 | `pipe()` escribir/leer; `dup2` a stdout del hijo (`/bin/echo`) y a stdin del hijo (lee del pipe) |
| 3963 | `sh -c 'echo … > /tmp/f'` vía `fork`+`execve` y lectura del fichero |
| 4011 | `mmap` anónimo de 8 MiB: primera y última página escritas, el medio lee 0 |
| 4020 | `TIOCGWINSZ` real sobre fd 1 (25×80) |
| 4034 | crear 3000 B en `/tmp`, `stat` OK, `unlink`, `stat` falla |

## Convertidas en el lote 2 del ciclo 47 (16)

| TEST | Comprobación real |
|---|---|
| 597 / 598 / 599 / 639 / 640 / 641 / 642 / 643 / 747 / 748 / 849 | `date +FMT`, `head -n`, `tail -n`, `basename`, `dirname`, `seq a b c`, `tee`, `export`+`env`, `cut -d: -f2`, `paste`, `base64`+`cksum` (4003563917, igual que GNU): ejecutadas en `/bin/sh` con `>` y comparadas byte a byte |
| 2422 | `sched_getaffinity` incluye CPU 0; `sched_setaffinity` a la CPU 63 inexistente → `EINVAL` y máscara intacta |
| 2437 | `statx`: 1234 B regulares y `/tmp` directorio |
| 2824 | `socketpair` AF_UNIX bidireccional; `SOCK_SEQPACKET` rechazado |
| 3003 | `close` de socket: `write`/`fstat` fallan después y el fd se reutiliza |
| 3173 | `setsockopt`: opciones válidas 0, opción inválida -22, nivel inválido -92, pipe -88 |

Defectos reales destapados por este lote: ausencia total de entorno de proceso (`envp` NULL, `env` fijo, sin `export`/`$VAR`), `echo` con espacio final, `cut`/`seq`/`date` sin formas POSIX, afinidad a CPUs inexistentes aceptada. 3141 (AF_UNIX con nombre) se convirtió en el lote 3, tras implementar `bind`/`listen`/`connect`/`accept` sobre `sun_path` en el kernel (lote 8: 3142 SCM_RIGHTS, 615 reescrita, 2760 ampliada con sigtimedwait; lote 7: 2813 inotify real; lote 6: 3143 FIFO con nombre, 4231/4232 eventfd; lote 5: 2760 cola FIFO real de señales RT; lote 4: 2759 `SA_SIGINFO` convertido; defecto destapado: `sa_flags` usado como `sa_mask`) (defectos destapados: purga prematura de la cola de conexiones al cerrar el socket heredado por el hijo; `read()` no bloqueante en `SocketPairEnd`).

## Lote 9 (ciclo 48, 2026-11-21): PENDIENTE → pruebas reales

Conversión por lotes de las 1349 `PENDIENTE` restantes en pruebas que puedan
**fallar**, empezando por las de sustrato más claro (calculadora
`/bin/calc_rust`, CLI `eval`/`sqrt`/`fact`):

| TEST | Comprobación real |
|---|---|
| 2673 | `calc_rust eval` con las cuatro operaciones reales vía `sh -c` + lectura del fichero: `2 + 3` = 5, `10 - 4` = 6, `6 * 7` = 42, división = 9 |
| 2674 | `calc_rust` avanzado (potencia, módulo, `sqrt`, `fact`): 1024 / 2 / 12 / 120 |
| 2675 | `calc_rust` expresiones compuestas (precedencia de operadores): 14 / 50 / 9 / 4 (`18 / 3 - 2` = 4: división antes que resta) |
| 2151 → 2151+2155 | El test acumulado 2151 («varias llamadas con un solo hilo») se **divide** en dos pruebas independientes que pueden fallar por separado: 2151 (primera tanda) y 2155 (`socketpair` con dominio inválido → `-EAFNOSUPPORT`) |

Criterio del lote: ninguna comprobación es tautológica — cada una compara la
salida real de `/bin/calc_rust` (valores calculados que no aparecen en la orden
tecleada: libres de eco) y todas llevan rama de fallo explícita
(`[TEST NNNN] … failed: …`). Lotes siguientes (10+): seguir descendiendo por
categorías con sustrato (fs, señales, red) hasta agotar las convertibles.

**Certificado**: las tres pruebas (2673/2674/2675) y la división 2151/2155
pasaron en las dos pasadas consecutivas **3860/3860/0** del MASTER-PASS del
22-11-2026 (`/home/user/cert_p1.log`, `/home/user/cert_p2.log`). Nota: las
cadenas de éxito imprimen la identidad registrada del arnés
(`[TEST 2673] native rust calculator basic arithmetic verified` etc.,
`headless_runner.py:6082`); una expectativa errónea del lote (`18/3-2 = 2` en
2675) se detectó en la primera pasada y se corrigió contra el comportamiento
real de la CLI (`= 4`), sin tocar el programa.

## Etapa 2a de la limpieza (2.2.0): fuera del cómputo 104 «verified» que no comprobaban nada

El detector de `scripts/build.py` (`detectar_tautologias_test_posix`) dejaba pasar dos formas de prueba falsa:

- **Sólo existencia** (65 `PENDIENTE`): el veredicto dependía únicamente de que `File::open(...)` tuviera éxito. Ejemplos: TEST 2826 «strace … execution verified» sólo abría `/bin/strace`; TEST 3016 «/dev/loop0» aceptaba que existiera `/bin/losetup`; TEST 3178 «self-hosting» bastaba con `/bin/portix-cc`. La ejecución real de esas herramientas ya la comprueban otras secciones del runner (cargador ELF, `strace`, `mount`, gcc).
- **Constantes** (dentro de las anteriores): `let ok = true; if ok { println!("… verified") }`. Pasaban el detector porque la cabecera en comentario contenía palabras como «socket».
- **Resúmenes «Grand Master/Epoch»** (39 `RESUMEN-DE-EPOCA`): sólo llamaban a `getpid`/`getuid`/`getgid` o abrían ficheros.

El detector ahora ignora los comentarios y rechaza un veredicto que sólo dependa de `File::open(...).is_ok()`: estos patrones ya no pueden volver.

Además, 36 resúmenes «Grand Master» que **sí** comprueban llamadas reales (TEST 1000-1950 cada 50, 2050, 2200, 2650, 2700, 2715, 2745-2865) siguen contando, pero su mensaje ya no promete «all N subsystem primitives verified with 0 leaks»: ahora dice `comprobado con llamadas reales: <lista de syscalls>`.

| TEST | Categoría | Descripción original |
|---|---|---|
| 2150 | `RESUMEN-DE-EPOCA` | Epoch XL Grand Master Full Conformance & Zero Drift: all 2150 POSIX subsystem primitives |
| 2250 | `RESUMEN-DE-EPOCA` | Epoch XLII Grand Master Full Conformance & Zero Drift: all 2250 POSIX subsystem primitives |
| 2300 | `RESUMEN-DE-EPOCA` | Epoch XLIII Grand Master Zero Drift: 2300 POSIX primitives |
| 2350 | `RESUMEN-DE-EPOCA` | Epoch XLIV Grand Master Full Conformance & Zero Drift: all 2350 POSIX subsystem primitives |
| 2400 | `RESUMEN-DE-EPOCA` | Epoch XLV Grand Master Full Conformance & Zero Drift: all 2400 POSIX subsystem primitives |
| 2450 | `RESUMEN-DE-EPOCA` | Epoch XLVI Grand Master Full Conformance & Zero Drift: all 2450 POSIX subsystem primitives |
| 2500 | `RESUMEN-DE-EPOCA` | Epoch XLVII Grand Master Full Conformance & Zero Drift: all 2500 POSIX subsystem primitives |
| 2550 | `RESUMEN-DE-EPOCA` | Epoch XLVIII Grand Master Full Conformance & Zero Drift: all 2550 POSIX subsystem primitives |
| 2600 | `RESUMEN-DE-EPOCA` | Epoch XLIX Grand Master Conformance & Zero Drift: all 2600 POSIX primitives |
| 2660 | `RESUMEN-DE-EPOCA` | Epoch LI Grand Master Conformance: TCP/IP Stack, BSD Sockets & Ring-3 Window Protocol |
| 2670 | `RESUMEN-DE-EPOCA` | Epoch LII Grand Master Conformance: Linux ABI Syscall Emulation, C & Rust Native Compilers and Network Package Manager |
| 2676 | `RESUMEN-DE-EPOCA` | Epoch LIII Grand Master Conformance: Rust Calculator, Network Math Crate Download via cargo-portix, Portix-CC Compiler & Zero Drift |
| 2683 | `PENDIENTE` | Standard user project directory structure |
| 2685 | `RESUMEN-DE-EPOCA` | Epoch LIV Grand Master Conformance: Linux Concurrency ABI (clone3, futex), Pure Rust TLS 1.3, Standard Rust Project Cargo Run & Zero Drift |
| 2689 | `PENDIENTE` | Elf64 dynamic linker & ldd utility inspection |
| 2695 | `RESUMEN-DE-EPOCA` | Epoch LV Grand Master Conformance: Python 3 Standard Runtime, ELF64 Dynamic Linker, Hardware Audio PCM /dev/dsp, Ext4 Filesystem & Zero Drift |
| 2702 | `PENDIENTE` | Http static document root file serving |
| 2705 | `RESUMEN-DE-EPOCA` | Epoch LVI Grand Master Conformance: X.509 PKI CA Store, HTTP/1.1 Daemon, SMP Multicore Discovery, Full POSIX Compliance & Zero Drift |
| 2712 | `PENDIENTE` | Https tls 1.3 server certificate and private key presence |
| 2735 | `RESUMEN-DE-EPOCA` | Epoch LIX Grand Master Conformance: Full Dynamic Linking GOT/PLT, POSIX PTYs, DNS Resolver & Ext4 JBD2 Journaling |
| 2753 | `PENDIENTE` | Ntp timestamp conversion (ntp 1900 epoch delta 2,208,988,800s to unix) |
| 2766 | `PENDIENTE` | Ring-3 interactive text editor pvi (/bin/pvi) execution |
| 2767 | `PENDIENTE` | Ring-3 terminal pager less (/bin/less) line-based terminal pagination |
| 2768 | `PENDIENTE` | Ring-3 terminal pager more (/bin/more) alias and viewing functionality |
| 2770 | `PENDIENTE` | Pty interactive command execution pipeline (sh over /dev/ptmx) |
| 2775 | `RESUMEN-DE-EPOCA` | Epoch LXIII Grand Master Conformance: Interactive POSIX Utilities & Global System Stability |
| 2826 | `PENDIENTE` | Syscall tracer strace (/bin/strace) binary presence and execution |
| 2827 | `PENDIENTE` | Network statistics tool netstat (/bin/netstat) binary presence and interface inspection |
| 2828 | `PENDIENTE` | Cpu architecture reporter lscpu (/bin/lscpu) binary presence and topology output |
| 2835 | `RESUMEN-DE-EPOCA` | Epoch LXIX Grand Master Conformance: Full System Stability and 6-Epoch Roadmap Completion |
| 2866 | `PENDIENTE` | Internet package download client /bin/curl binary presence and execution |
| 2872 | `PENDIENTE` | Dynamic library package extraction and resolution in /usr/lib/ |
| 2875 | `RESUMEN-DE-EPOCA` | Epoch LXXIII Grand Master Conformance: Internet Package & Toolchain Distribution |
| 2876 | `PENDIENTE` | Native c compiler /bin/portix-cc execution and syntax engine |
| 2877 | `PENDIENTE` | Standard c source file /usr/src/demo.c parsing |
| 2879 | `PENDIENTE` | Resolution of ansi c headers in /usr/include/ (stdio.h, stdlib.h) |
| 2884 | `PENDIENTE` | Native compiler alias /bin/gcc execution and version reporting |
| 2885 | `RESUMEN-DE-EPOCA` | Epoch LXXIV Grand Master Conformance: Native C Compiler Deployment & Code Generation |
| 2887 | `PENDIENTE` | Standard user project compilation via cargo run in /home/user/calculadora |
| 2889 | `PENDIENTE` | Multi-language toolchain co-existence: c, rust, python on single os |
| 2895 | `RESUMEN-DE-EPOCA` | Epoch LXXV Grand Master Conformance: Full Self-Hosting Pipeline and Linux Compatibility |
| 2896 | `PENDIENTE` | Makefile syntax parsing & target definition |
| 2905 | `RESUMEN-DE-EPOCA` | Epoch LXXVI Grand Master Conformance: Build Engine Make |
| 2908 | `PENDIENTE` | Archive creation and member insertion (ar rcs) |
| 2915 | `RESUMEN-DE-EPOCA` | Epoch LXXVII Grand Master Conformance: Static Archive Tool ar |
| 2920 | `PENDIENTE` | Stack frame allocation and pointer safety in fork() |
| 2935 | `RESUMEN-DE-EPOCA` | Epoch LXXIX Grand Master Conformance: Advanced Shell Pipeline Engine |
| 2945 | `RESUMEN-DE-EPOCA` | Epoch LXXX Grand Master Conformance: Portix Package Manager |
| 2946 | `PENDIENTE` | In-os closed-loop compilation of /usr/src/demo.c via /bin/make |
| 2947 | `PENDIENTE` | Archive library creation of /tmp/libdemo.a via /bin/ar |
| 2949 | `PENDIENTE` | Cargo project build & execute pipeline (/home/user/calculadora) |
| 2950 | `PENDIENTE` | Multi-language coexistence (c, c++, rust, python) under single abi |
| 2951 | `PENDIENTE` | Desktop window compositor rendering of build & system metrics |
| 2955 | `RESUMEN-DE-EPOCA` | Epoch LXXXI Grand Master Conformance: Full Self-Hosting and Desktop Ecosystem |
| 2956 | `PENDIENTE` | Git repository initialization (.git directory structure) |
| 2965 | `RESUMEN-DE-EPOCA` | Epoch LXXXII Grand Master Git Version Control |
| 2975 | `RESUMEN-DE-EPOCA` | Epoch LXXXIII Grand Master Debugger & Ptrace |
| 2979 | `PENDIENTE` | File creation & persistence on mounted mount point |
| 2983 | `PENDIENTE` | Mount table iteration (/proc/mounts listing) |
| 2985 | `RESUMEN-DE-EPOCA` | Epoch LXXXIV Grand Master Dynamic Mount & VFS |
| 2993 | `PENDIENTE` | Target preservation after symlink removal |
| 2995 | `RESUMEN-DE-EPOCA` | Epoch LXXXV Grand Master Symbolic Links |
| 3000 | `PENDIENTE` | User authentication against /etc/passwd |
| 3001 | `PENDIENTE` | Pty master/slave allocation for remote session |
| 3002 | `PENDIENTE` | Remote shell session spawning (/bin/sh) |
| 3005 | `RESUMEN-DE-EPOCA` | Epoch LXXXVI Grand Master Network Terminal |
| 3006 | `PENDIENTE` | In-os git repository workflow execution |
| 3007 | `PENDIENTE` | In-os debugger execution on ring-3 binary |
| 3008 | `PENDIENTE` | Dynamic mount & symlink combined workspace |
| 3009 | `PENDIENTE` | Remote network telnetd daemon telemetry |
| 3010 | `PENDIENTE` | Native toolchain coexistence (git + make + gcc + cargo) |
| 3015 | `RESUMEN-DE-EPOCA` | Epoch LXXXVII Grand Master 6-Epoch Completion |
| 3025 | `RESUMEN-DE-EPOCA` | Epoch LXXXVIII Grand Master Loop Devices |
| 3032 | `PENDIENTE` | Fdisk binary identity & version (/bin/fdisk) |
| 3035 | `RESUMEN-DE-EPOCA` | Epoch LXXXIX Grand Master Partition Management |
| 3043 | `PENDIENTE` | Mkfs.fat binary identity & version (/bin/mkfs.fat) |
| 3045 | `RESUMEN-DE-EPOCA` | Epoch XC Grand Master FAT32 Formatter |
| 3053 | `PENDIENTE` | Mkfs.ext2 binary identity & version (/bin/mkfs.ext2) |
| 3055 | `RESUMEN-DE-EPOCA` | Epoch XCI Grand Master Ext2 Formatter |
| 3056 | `PENDIENTE` | Fsck binary identity & version (/bin/fsck) |
| 3064 | `PENDIENTE` | Fsck alias compatibility (/bin/fsck.fat, /bin/fsck.ext2) |
| 3065 | `RESUMEN-DE-EPOCA` | Epoch XCII Grand Master Filesystem Integrity |
| 3070 | `PENDIENTE` | Native storage toolchain coexistence (/bin/fdisk, /bin/mkfs, /bin/fsck) |
| 3075 | `RESUMEN-DE-EPOCA` | Epoch XCIII Grand Master 6-Epoch Completion: Complete Storage Suite |
| 3110 | `PENDIENTE` | Dynamic command dispatch against vfs /bin directory |
| 3140 | `PENDIENTE` | Sockaddr_un path resolution (/tmp/portix.sock) |
| 3156 | `PENDIENTE` | Pcm audio node structure (/dev/dsp, 44.1khz 16-bit stereo) |
| 3167 | `PENDIENTE` | /etc/resolv.conf nameserver parsing (10.0.2.3, 8.8.8.8) |
| 3168 | `PENDIENTE` | /etc/hosts static name resolution (localhost, portix) |
| 3178 | `PENDIENTE` | Self-hosting capability (rust & c in-os compilation) |
| 3180 | `PENDIENTE` | Concurrent filesystem stress integrity (fat32 & ext2) |
| 3313 | `PENDIENTE` | Posix af_inet6 socket creation and sockaddr_in6 structure handling |
| 3316 | `PENDIENTE` | Raw socket allocation (socket af_inet, sock_raw, ipproto_raw) |
| 3453 | `PENDIENTE` | Native http/1.1 and https tls 1.3 socket client connection for web fetch |
| 3586 | `PENDIENTE` | Creation and binding of wayland server unix domain socket (/tmp/wayland-0 and /dev/shm/wayland-0) |
| 3674 | `PENDIENTE` | Socket resilience: clean recovery from abrupt ssh and wayland unix socket client disconnects |
| 3733 | `PENDIENTE` | Low-latency socket dispatch eliminating jitter in multiplayer gameplay |
| 3926 | `PENDIENTE` | BSD socket layer family and stream protocol initialization |
| 3927 | `PENDIENTE` | Socket bind and listen backlog allocation |
| 4294 | `PENDIENTE` | Seccomp Filter Inheritance across fork() / clone() |
| 4595 | `RESUMEN-DE-EPOCA` | Epoch CCXLV Grand Master: Portix-DM Lockscreen & Desktop Shell Achieved |

## Etapa 2c de la limpieza (2.2.0): 45 syscalls que fingían éxito → -ENOSYS

En `kernel/src/syscall/mod.rs` había 45 syscalls nativas que validaban los argumentos y devolvían 0, una constante o un descriptor de `/dev/null`, sin hacer nada. Por ejemplo:

- `seccomp`, `landlock_*`, `chroot`, `unshare` y `setns` decían que aislaban el proceso y no aislaban nada.
- `io_uring_setup` daba un fd de `/dev/null` e `io_uring_enter` devolvía `to_submit` sin hacer ninguna E/S.
- `open_by_handle_at` abría siempre `/etc/hostname`, y `name_to_handle_at` escribía un handle fijo.
- `ioperm` e `iopl` no tocaban el mapa de puertos de la TSS.
- `bpf`, `perf_event_open` y `userfaultfd` daban un fd de `/dev/null`.
- `pkey_*`, `rseq`, `kexec_*`, `swapon`/`swapoff`, `acct`, `syslog`, `vhangup`, `modify_ldt`, `adjtimex`/`clock_adjtime`, `quotactl*`, `fsopen`/`fspick`/`fsconfig`/`fsmount`, `mount_setattr`, `fanotify_*`, `remap_file_pages`, `futimesat`, `sendmmsg`, `setdomainname` e `io_pgetevents` estaban igual.

**Qué cambia:**
- Ahora el núcleo responde **-ENOSYS** a todas, igual que Linux con lo que no tiene compilado; glibc y musl ya cuentan con ello y usan su alternativa.
- En la ABI de Linux, `rseq` (334) también da -ENOSYS (antes daba 0 sin registrar nada).
- io_uring de Linux (425-427) ya daba -ENOSYS.
- Desaparecen unas 770 líneas de cuerpos falsos.

**Pruebas:**
- Las 412 pruebas de `test_posix` que comprobaban esos éxitos falsos pasan a `SIN-SUSTRATO`, con la syscall nombrada en el mensaje.
- El código de las pruebas sigue ejecutándose: sólo cambia el veredicto.
- La nueva **TEST 4914** comprueba que las 45 devuelven -38. Si alguna se implementa de verdad, sale de esa lista y recibe su propia prueba real.

**Total certificado:** 3557 → **3146** (−412 + 1).

## Etapa 2c (2.2.0): IPC System V era una maqueta → -ENOSYS

Toda la familia `shmget`/`shmat`/`shmdt`/`shmctl`, `semget`/`semop`/`semctl`/`semtimedop` y `msgget`/`msgsnd`/`msgrcv`/`msgctl` era una maqueta:

- **Memoria compartida sin memoria.** `shmat` devolvía una dirección inventada (`0x4000_0000_0000 + id·256 MiB`) sin mapear nada, y quien escribiera ahí moría por SIGSEGV. `shmdt` descontaba el primer segmento que encontraba, no el de esa dirección.
- **Semáforos que nunca bloqueaban.** `semop` sumaba sin bloquear ni dar EAGAIN y sin atomicidad entre operaciones. `semtimedop` sólo validaba y devolvía 0.
- **Colas mínimas.** Admitían 4 mensajes de 128 B, `msgrcv` ignoraba `msgtyp` y nunca bloqueaba. Además se ignoraban IPC_CREAT/IPC_EXCL y los permisos.

**Qué cambia:**
- Las 12 llamadas devuelven ahora **-ENOSYS**, como Linux compilado sin `CONFIG_SYSVIPC`.
- En la ABI de Linux ya estaban sin traducir (29-31, 64-71 y 220 daban ENOSYS), así que ningún binario de distro las veía.
- Desaparecen unas 430 líneas.

**Pruebas:**
- Las 99 de `test_posix` que comprobaban la maqueta pasan a `SIN-SUSTRATO`.
- Una de ellas, TEST 2355, «pasaba» con -ENOSYS porque comparaba el `usize` devuelto con `0x4000_0000_0000`.
- La nueva **TEST 4915** exige -ENOSYS en las 12.
- Implementarla de verdad (segmentos con marcos compartidos que sobreviven a `fork`, `semop` atómico y bloqueante, colas con tipos y límites) queda en T-101 (`docs/plan/TICKETS.md`).

**Total certificado:** 3146 → **3048** (−99 + 1).

## Defectos reales encontrados al convertirlas (y corregidos)

1. **`isr.asm` (ISR_ERR)**: `pop rdi` antes de `PUSH_REGS` dejaba el código de error en la ranura RDI del frame; tras cualquier #PF resuelto (COW/paginación por demanda) el usuario recuperaba un RDI corrupto. Detectado porque el manejador de la señal 40 recibía `7` (= EC del fallo COW al escribir el `static`).
2. **Señales de tiempo real**: `deliver_pending` y `current_sig_consume` sólo recorrían 1..=32; las señales 33..63 quedaban pendientes para siempre. SIGRTMAX en Portix es 63 (la máscara usa el bit `sig`).
3. **`read()` sobre tubería vacía** devolvía 0 (EOF falso) aunque hubiera escritores: ahora bloquea cediendo la CPU hasta que llegan datos, se cierra el último escritor o hay señal pendiente (tope de seguridad 10 s).
4. **`stat('/dev/null')`** devolvía ENOENT: devfs ahora informa S_IFCHR/S_IFBLK y `/dev` como directorio.
5. **`/bin/cat` no leía stdin**: sin argumentos o con `-` copia fd 0 → fd 1 (imprescindible para `a | cat`).
6. **`rename` entre ramfs y FAT32** no devolvía `EXDEV`.

## T-154 (2.2.0): cada `SIN-SUSTRATO` con su ticket

Antes de T-154 había 867 pruebas `SIN-SUSTRATO` sin dueño. Eran dos clases distintas:

- **467 llamaban a una syscall de verdad** que da `-ENOSYS` (las 412 de la etapa 2c y las 99 de IPC System V, menos las que ya cuentan). De ellas, 461 llevan ahora el ticket de su familia. Las otras seis son de `syslog`, que es real desde TEST 4927, y pasan a `PENDIENTE`.
- **400 no tenían código**: solo un `println!` que quedó al retirar la tautología en el ciclo 46 (Vulkan, Bluetooth, Wi-Fi, TPM, ML-KEM, ACPI, impresión, Docker…). Solo conservan un dueño las 109 que encajan en un ticket del plan; 15 con sustrato en Portix pasan a `PENDIENTE` (Wayland de `portix-wl`, `grep`/`wc`/`head`/`tail`, NVMe, edición de línea, VBE). Las **276** restantes se borran de `test_posix` y de `headless_runner.py`.

| Ticket | Subsistema | Pruebas |
|---|---|---|
| T-101 | IPC System V de verdad | 99 |
| T-202 | llamadas de Linux sueltas | 72 |
| T-199 | llamadas de administración | 67 |
| T-197 | `fanotify` y *handles* de fichero | 44 |
| T-079 | `seccomp` y `landlock` reales | 42 |
| T-195 | `io_uring` e `io_pgetevents` | 39 |
| T-201 | espacios de nombres y cgroups v2 | 35 |
| T-196 | API de montaje nueva | 32 |
| T-130 | VM de nivel 2 (VMX/SVM, VMCS, interfaz tipo KVM) | 31 |
| T-200 | eBPF y `perf_event_open` | 30 |
| T-198 | cuotas y FUSE | 21 |
| T-139 | concesión de puertos (`ioperm`, `iopl`) | 18 |
| T-125 | DRM/KMS (virtio-gpu 2D, conectores, `/sys/class/drm`) | 15 |
| T-168 | `setdomainname` en la capa de Linux | 12 |
| T-006 | Wayland en `portix-wm` (XWayland, varios asientos) | 3 |
| T-075 | reclamación por generaciones (lo que llaman RCU) | 3 |
| T-184 | `/dev/dsp` al controlador HDA | 3 |
| T-009 | A/B con vuelta atrás | 1 |
| T-203 | USB: xHCI con un dispositivo conectado y HID | 3 |
| T-155 | prioridades en el planificador (nice, herencia de prioridad) | 2 |
| T-204 | páginas gigantes para procesos (THP, `MAP_HUGETLB`) | 2 |
| **Total** | | **574** |

El total certificado no cambia (3143): ninguna de estas pruebas contaba.

**Revisión de las retiradas (decisión del usuario, 2026-12-12).** Siete de las 276 retiradas sí tenían dueño y vuelven:
- 3384 y 3693 (velocidad del puerto raíz y transferencia de control por EP0) y 3696 (HID) → T-203, nuevo. El driver xHCI del núcleo ya hace las dos primeras, pero ninguna prueba lo ejecuta con un dispositivo conectado, y no hay driver HID;
- 4546 y 4547 (THP de 2 MB, páginas de 1 GB) → T-204, nuevo: los procesos solo tienen páginas de 4 KB;
- 4609 (nice) → T-155;
- 4126 → `PENDIENTE`: `portix-wl` escucha en el socket Unix `/tmp/wayland-0`, aunque la prueba nombra `/run/user/1000/wayland-0`.

Quedan retiradas 269. El reparto prueba a prueba está en [`docs/evidencias/t154/`](evidencias/t154/despues.md).

## T-185 (2.2.0): el dispositivo DRM con pruebas que cuentan

`/dev/dri/card0` (`kernel/src/drivers/gpu/drm_device.rs`) solo lo ejercitaba la sonda gráfica semanal.
4053 y 4054 estaban como `SIN-SUSTRATO` de T-125, pero el ioctl de versión y `ADDFB2` en XRGB8888
existen: pasan a contar con 4052, que era `PENDIENTE`, y cuatro nuevas.

| TEST | Comprobación real |
|---|---|
| 4052 | `open` con `O_CLOEXEC` y `O_NONBLOCK` (`F_GETFD`/`F_GETFL`), otra apertura independiente, `card1` → `ENOENT`, `close` doble → `EBADF` |
| 4053 | `DRM_IOCTL_VERSION` en dos pasadas, como libdrm: `portix-vbe`, fecha de 8 cifras y sin escribir más allá de la capacidad |
| 4054 | `ADDFB2` acepta XRGB8888 lineal de un plano y rechaza ARGB8888 y dos planos; `GETFB` devuelve lo registrado y, tras `RMFB`, `ENOENT` |
| 4989 | `MODE_GETRESOURCES` en dos pasadas (un CRTC, un conector, un encoder), conector conectado con el modo de la pantalla, `GETENCODER`, `GETCRTC` |
| 4990 | *dumb buffer*: `CREATE` (EINVAL con 24 bpp o ancho 0), `MAP_DUMB` y `mmap` compartido a cero que conserva lo escrito, `MAP_PRIVATE` → `EINVAL`, `DESTROY` con `EBUSY` mientras lo usa un framebuffer y `ENOENT` después |
| 4991 | `SETCRTC` con un *dumb buffer* de la pantalla; `GETCRTC` lo da, los `SETCRTC` malos no lo cambian y `RMFB` lo apaga |
| 4992 | `PAGE_FLIP` con evento: `DRM_EVENT_FLIP_COMPLETE` solo en su apertura (`poll`/`read` de otra → nada, `EAGAIN`), un búfer de 16 bytes no lo consume, `dup` comparte la cola, la secuencia avanza uno |

Cada una falla con un fallo deliberado de lo que mide: [`docs/evidencias/t185/`](evidencias/t185/antes.md).

## T-209 (2.2.0): el NVMe es un disco y 3367 cuenta

Cada namespace NVMe es ahora un disco del registro (`/dev/nvme0n1`, mayor 259).
3367, `PENDIENTE` desde el ciclo 46, pasa a comprobación real, con dos nuevas.

| TEST | Comprobación real |
|---|---|
| 3367 | `/dev/sda` y `/dev/sdb` (8:0 y 8:16) y `/dev/nvme0n1` (259:0) son `S_IFBLK` y salen en `/proc/diskstats` con esos números |
| 5012 | `nvme0n1`, `nvme0n2` y `nvme0n2p1` son `S_IFBLK` 259 con menores fijos 0, 16 y 17 (MBR en bloques de 4096), salen en `getdents(/dev)` y en diskstats, `fstat` da lo mismo y `nvme0n1` lee la firma del anfitrión |
| 5013 | ext2 de bloques de 1 KiB en un namespace de 4096 B: monta por nodo, `LABEL=` y `UUID=`, lo escrito llega a los sectores crudos y `/proc/nvme` cuenta lecturas parciales y escrituras con lectura, modificación y escritura |

Cada una falla antes del cambio: [`docs/evidencias/t209/`](evidencias/t209/antes.md).

## T-105 (2.2.0): se borran los resúmenes de época, los títulos vagos y lo que Portix no tiene (lote 1)

Antes había **1618** pruebas que eran solo un título: **1399** `PENDIENTE` y **219** `RESUMEN-DE-EPOCA`. Por decisión del usuario (2026-12-17), cada una se convierte en una prueba que puede fallar o se borra. Lo que Portix no tiene (Vulkan, NTFS, SSH, Bluetooth…) también se borra; no pasa a `SIN-SUSTRATO`. Si el subsistema llega, su ticket trae sus pruebas.

El lote 1 borra **1045**:

- los 219 `RESUMEN-DE-EPOCA`;
- 150 `PENDIENTE` con un título vago, que no nombra nada comprobable («Zero-Panic Microkernel…», «20-Year ABI Freeze…»);
- 676 `PENDIENTE` de cosas que Portix no tiene, cada una con su motivo.

Se borran el bloque o la línea en `test_posix` y la entrada de `posix_checks`. El cómputo de la suite no cambia, porque ninguna contaba. Quedan **572** `PENDIENTE` en el runner (573 en `test_posix`; la 2718 es una prueba real que solo sale `PENDIENTE` si falta glibc). Los lotes siguientes las convierten o las borran si ya las cubre una prueba que cuenta.

La tabla [`docs/evidencias/t105/destino.md`](evidencias/t105/destino.md) da el destino de cada una de las 1618. El listado de abajo sale ahora de `test_posix`: antes tenía 1007 filas que ya no estaban fuera del cómputo y le faltaban 46.

## Listado completo por categoría

Sale de `test_posix` (T-105): una fila por cada prueba que hoy imprime `PENDIENTE` o `SIN-SUSTRATO`. Las que se borraron o se convirtieron están en [`docs/evidencias/t105/destino.md`](evidencias/t105/destino.md).

| TEST | Categoría | Época (cabecera en test_posix) | Descripción original |
|---|---|---|---|
| 516 | `SIN-SUSTRATO` (T-201) | etapa 2c: sys_setns | setns Invalid FD EBADF |
| 517 | `SIN-SUSTRATO` (T-201) | etapa 2c: sys_unshare | unshare Invalid Flags EINVAL |
| 549 | `SIN-SUSTRATO` (T-195) | etapa 2c: sys_io_pgetevents | io_pgetevents Inverted Bounds EINVAL |
| 564 | `SIN-SUSTRATO` (T-196) | etapa 2c: sys_fsopen | fsopen Context Allocation |
| 565 | `SIN-SUSTRATO` (T-196) | etapa 2c: sys_fsopen | fsopen Unsupported ENODEV |
| 566 | `SIN-SUSTRATO` (T-196) | etapa 2c: sys_fsopen | fsopen Invalid Flags EINVAL |
| 567 | `SIN-SUSTRATO` (T-196) | etapa 2c: sys_fsopen | fsopen Null Pointer EFAULT |
| 568 | `SIN-SUSTRATO` (T-196) | etapa 2c: sys_fspick | fspick Mount Context Pick |
| 569 | `SIN-SUSTRATO` (T-196) | etapa 2c: sys_fspick | fspick Non-Existent ENOENT |
| 570 | `SIN-SUSTRATO` (T-196) | etapa 2c: sys_fspick | fspick Invalid Flags EINVAL |
| 571 | `SIN-SUSTRATO` (T-196) | etapa 2c: sys_fsconfig, sys_fsopen | fsconfig Context Configuration |
| 572 | `SIN-SUSTRATO` (T-196) | etapa 2c: sys_fsconfig | fsconfig Invalid Descriptor EBADF |
| 573 | `SIN-SUSTRATO` (T-196) | etapa 2c: sys_fsconfig, sys_fsopen | fsconfig Invalid Command EINVAL |
| 574 | `SIN-SUSTRATO` (T-198) | etapa 2c: sys_quotactl | quotactl Root Filesystem Quota |
| 575 | `SIN-SUSTRATO` (T-198) | etapa 2c: sys_quotactl | quotactl Negative ID EINVAL |
| 576 | `SIN-SUSTRATO` (T-198) | etapa 2c: sys_quotactl | quotactl Null Pointer EFAULT |
| 577 | `SIN-SUSTRATO` (T-079) | etapa 2c: sys_landlock_create_ruleset | landlock_create_ruleset Allocation |
| 578 | `SIN-SUSTRATO` (T-079) | etapa 2c: sys_landlock_create_ruleset | landlock_create_ruleset Small Size EINVAL |
| 579 | `SIN-SUSTRATO` (T-079) | etapa 2c: sys_landlock_create_ruleset | landlock_create_ruleset Flags EINVAL |
| 580 | `SIN-SUSTRATO` (T-079) | etapa 2c: sys_landlock_add_rule, sys_landlock_create_ruleset | landlock_add_rule Path Rule Addition |
| 581 | `SIN-SUSTRATO` (T-079) | etapa 2c: sys_landlock_add_rule | landlock_add_rule Invalid FD EBADF |
| 582 | `SIN-SUSTRATO` (T-079) | etapa 2c: sys_landlock_add_rule, sys_landlock_create_ruleset | landlock_add_rule Invalid Type EINVAL |
| 583 | `SIN-SUSTRATO` (T-079) | etapa 2c: sys_landlock_restrict_self, sys_landlock_create_ruleset | landlock_restrict_self Sandbox Enforcement |
| 584 | `SIN-SUSTRATO` (T-079) | etapa 2c: sys_landlock_restrict_self | landlock_restrict_self Invalid FD EBADF |
| 585 | `SIN-SUSTRATO` (T-079) | etapa 2c: sys_seccomp | seccomp Strict Mode Probe |
| 586 | `SIN-SUSTRATO` (T-079) | etapa 2c: sys_seccomp | seccomp Invalid Operation EINVAL |
| 587 | `SIN-SUSTRATO` (T-079) | etapa 2c: sys_seccomp | seccomp Strict Flags EINVAL |
| 588 | `SIN-SUSTRATO` (T-079) | etapa 2c: sys_seccomp | seccomp Strict Args EINVAL |
| 618 | `SIN-SUSTRATO` (T-101) | etapa 2c (IPC System V): sys_shmget | shmget Allocate Segment |
| 619 | `SIN-SUSTRATO` (T-101) | etapa 2c (IPC System V): sys_shmget | shmget Zero Size EINVAL |
| 620 | `SIN-SUSTRATO` (T-101) | etapa 2c (IPC System V): sys_shmat, sys_shmget, sys_shmdt | shmat Attach Segment |
| 621 | `SIN-SUSTRATO` (T-101) | etapa 2c (IPC System V): sys_shmat | shmat Invalid Shmid EINVAL |
| 622 | `SIN-SUSTRATO` (T-101) | etapa 2c (IPC System V): sys_shmdt, sys_shmget, sys_shmat | shmdt Detach Segment |
| 623 | `SIN-SUSTRATO` (T-101) | etapa 2c (IPC System V): sys_shmdt | shmdt Unaligned EINVAL |
| 624 | `SIN-SUSTRATO` (T-101) | etapa 2c (IPC System V): sys_shmctl, sys_shmget | shmctl IPC_STAT Metadata |
| 625 | `SIN-SUSTRATO` (T-101) | etapa 2c (IPC System V): sys_shmctl, sys_shmget | shmctl IPC_RMID Removal |
| 626 | `SIN-SUSTRATO` (T-101) | etapa 2c (IPC System V): sys_shmctl | shmctl Invalid Shmid EINVAL |
| 627 | `SIN-SUSTRATO` (T-101) | etapa 2c (IPC System V): sys_semget | semget Allocate Semaphore Set |
| 628 | `SIN-SUSTRATO` (T-101) | etapa 2c (IPC System V): sys_semget | semget Negative Count EINVAL |
| 629 | `SIN-SUSTRATO` (T-101) | etapa 2c (IPC System V): sys_semop, sys_semget | semop Atomic Operations |
| 630 | `SIN-SUSTRATO` (T-101) | etapa 2c (IPC System V): sys_semop | semop Invalid Semid EINVAL |
| 631 | `SIN-SUSTRATO` (T-101) | etapa 2c (IPC System V): sys_semctl, sys_semget | semctl SETVAL & GETVAL |
| 632 | `SIN-SUSTRATO` (T-101) | etapa 2c (IPC System V): sys_semctl, sys_semget | semctl IPC_RMID Destruction |
| 633 | `SIN-SUSTRATO` (T-101) | etapa 2c (IPC System V): sys_msgget | msgget Allocate Queue |
| 634 | `SIN-SUSTRATO` (T-101) | etapa 2c (IPC System V): sys_msgsnd, sys_msgget | msgsnd Send Message |
| 635 | `SIN-SUSTRATO` (T-101) | etapa 2c (IPC System V): sys_msgsnd | msgsnd Invalid Msqid EINVAL |
| 636 | `SIN-SUSTRATO` (T-101) | etapa 2c (IPC System V): sys_msgrcv, sys_msgget | msgrcv Receive Message |
| 637 | `SIN-SUSTRATO` (T-101) | etapa 2c (IPC System V): sys_msgctl, sys_msgget | msgctl IPC_STAT Metadata |
| 638 | `SIN-SUSTRATO` (T-101) | etapa 2c (IPC System V): sys_msgctl, sys_msgget | msgctl IPC_RMID Destruction |
| 644 | `SIN-SUSTRATO` (T-101) | etapa 2c (IPC System V): sys_shmget, sys_shmat, sys_shmdt | SHM Lifecycle Verification |
| 645 | `SIN-SUSTRATO` (T-101) | etapa 2c (IPC System V): sys_semget, sys_semctl, sys_semop | SEM Mutex State Machine |
| 646 | `SIN-SUSTRATO` (T-101) | etapa 2c (IPC System V): sys_msgget, sys_msgsnd, sys_msgrcv | MSG FIFO Queue Ordering |
| 648 | `SIN-SUSTRATO` (T-101) | etapa 2c (IPC System V): sys_shmget, sys_semget, sys_msgget, sys_shmctl, sys_semctl, sys_msgctl | POSIX IPC Parallel Churn |
| 649 | `SIN-SUSTRATO` (T-101) | etapa 2c (IPC System V): sys_semop, sys_msgsnd, sys_shmat | Syscall Boundary Matrix |
| 688 | `SIN-SUSTRATO` (T-199) | etapa 2c: sys_kexec_load | kexec_load Empty Config |
| 689 | `SIN-SUSTRATO` (T-199) | etapa 2c: sys_kexec_load | kexec_load Bounds Check |
| 690 | `SIN-SUSTRATO` (T-199) | etapa 2c: sys_kexec_file_load | kexec_file_load Bad FD EBADF |
| 691 | `SIN-SUSTRATO` (T-199) | etapa 2c: sys_kexec_file_load | kexec_file_load Descriptor Validation |
| 709 | `SIN-SUSTRATO` (T-202) | etapa 2c: sys_rseq | rseq Registration |
| 710 | `SIN-SUSTRATO` (T-202) | etapa 2c: sys_rseq | rseq Invalid Length EINVAL |
| 711 | `SIN-SUSTRATO` (T-202) | etapa 2c: sys_rseq | rseq Null Pointer EFAULT |
| 712 | `SIN-SUSTRATO` (T-195) | etapa 2c: sys_io_uring_setup | io_uring_setup Instance |
| 713 | `SIN-SUSTRATO` (T-195) | etapa 2c: sys_io_uring_setup | io_uring_setup Params |
| 714 | `SIN-SUSTRATO` (T-195) | etapa 2c: sys_io_uring_setup | io_uring_setup entries=0 EINVAL |
| 715 | `SIN-SUSTRATO` (T-195) | etapa 2c: sys_io_uring_setup | io_uring_setup entries>4096 EINVAL |
| 716 | `SIN-SUSTRATO` (T-195) | etapa 2c: sys_io_uring_setup | io_uring_setup Null EFAULT |
| 717 | `SIN-SUSTRATO` (T-195) | etapa 2c: sys_io_uring_setup, sys_io_uring_enter | io_uring_enter Submission |
| 718 | `SIN-SUSTRATO` (T-195) | etapa 2c: sys_io_uring_enter | io_uring_enter Bad FD EBADF |
| 719 | `SIN-SUSTRATO` (T-195) | etapa 2c: sys_io_uring_setup, sys_io_uring_register | io_uring_register Dispatch |
| 720 | `SIN-SUSTRATO` (T-195) | etapa 2c: sys_io_uring_register | io_uring_register Bad FD EBADF |
| 721 | `SIN-SUSTRATO` (T-195) | etapa 2c: sys_io_uring_setup | io_uring Close Cleanup |
| 727 | `SIN-SUSTRATO` (T-168) | etapa 2c: sys_setdomainname | setdomainname NIS Domain |
| 728 | `SIN-SUSTRATO` (T-168) | etapa 2c: sys_setdomainname | setdomainname len=0 EINVAL |
| 729 | `SIN-SUSTRATO` (T-168) | etapa 2c: sys_setdomainname | setdomainname len>64 EINVAL |
| 730 | `SIN-SUSTRATO` (T-168) | etapa 2c: sys_setdomainname | setdomainname Null EFAULT |
| 731 | `SIN-SUSTRATO` (T-199) | etapa 2c: sys_swapon | swapon Validation |
| 732 | `SIN-SUSTRATO` (T-199) | etapa 2c: sys_swapon | swapon Null Path EFAULT |
| 733 | `SIN-SUSTRATO` (T-199) | etapa 2c: sys_swapon | swapon Negative Flags EINVAL |
| 734 | `SIN-SUSTRATO` (T-199) | etapa 2c: sys_swapoff | swapoff Validation |
| 735 | `SIN-SUSTRATO` (T-199) | etapa 2c: sys_swapoff | swapoff Null Path EFAULT |
| 736 | `SIN-SUSTRATO` (T-139) | etapa 2c: sys_ioperm | ioperm Port Permissions |
| 737 | `SIN-SUSTRATO` (T-139) | etapa 2c: sys_ioperm | ioperm Out-of-Range EINVAL |
| 738 | `SIN-SUSTRATO` (T-139) | etapa 2c: sys_ioperm | ioperm Invalid Turn_on EINVAL |
| 739 | `SIN-SUSTRATO` (T-139) | etapa 2c: sys_iopl | iopl Level Switching |
| 740 | `SIN-SUSTRATO` (T-139) | etapa 2c: sys_iopl | iopl Level>3 EINVAL |
| 741 | `SIN-SUSTRATO` (T-202) | etapa 2c: sys_userfaultfd | userfaultfd Creation |
| 742 | `SIN-SUSTRATO` (T-202) | etapa 2c: sys_userfaultfd | userfaultfd Invalid Flags EINVAL |
| 743 | `SIN-SUSTRATO` (T-202) | etapa 2c: sys_userfaultfd | userfaultfd Close Cleanup |
| 744 | `SIN-SUSTRATO` (T-202) | etapa 2c: sys_io_uring_setup, sys_userfaultfd | io_uring + uffd Coexistence |
| 750 | `SIN-SUSTRATO` (T-202) | etapa 2c: sys_io_uring_setup, sys_userfaultfd | Ultra Comprehensive Invariance |
| 779 | `SIN-SUSTRATO` (T-197) | etapa 2c: sys_fanotify_init | sys_fanotify_init Instance Creation |
| 780 | `SIN-SUSTRATO` (T-197) | etapa 2c: sys_fanotify_init | sys_fanotify_init Invalid Flags EINVAL |
| 781 | `SIN-SUSTRATO` (T-197) | etapa 2c: sys_fanotify_mark | sys_fanotify_mark Directory Access |
| 782 | `SIN-SUSTRATO` (T-197) | etapa 2c: sys_fanotify_mark | sys_fanotify_mark Invalid Flags EINVAL |
| 783 | `SIN-SUSTRATO` (T-197) | etapa 2c: sys_fanotify_mark | sys_fanotify_mark Zero Mask EINVAL |
| 784 | `SIN-SUSTRATO` (T-197) | etapa 2c: sys_fanotify_mark | sys_fanotify_mark Invalid FD EBADF |
| 785 | `SIN-SUSTRATO` (T-197) | etapa 2c: sys_fanotify_mark | sys_fanotify_mark Nonexistent ENOENT |
| 786 | `SIN-SUSTRATO` (T-197) | etapa 2c: sys_name_to_handle_at | sys_name_to_handle_at Handle Generation |
| 787 | `SIN-SUSTRATO` (T-197) | etapa 2c: sys_name_to_handle_at | sys_name_to_handle_at Nonexistent ENOENT |
| 788 | `SIN-SUSTRATO` (T-197) | etapa 2c: sys_name_to_handle_at | sys_name_to_handle_at Null EFAULT |
| 789 | `SIN-SUSTRATO` (T-197) | etapa 2c: sys_name_to_handle_at | sys_name_to_handle_at Invalid Flags EINVAL |
| 790 | `SIN-SUSTRATO` (T-197) | etapa 2c: sys_open_by_handle_at | sys_open_by_handle_at Handle Open & Read |
| 791 | `SIN-SUSTRATO` (T-197) | etapa 2c: sys_open_by_handle_at | sys_open_by_handle_at Invalid Bytes EINVAL |
| 792 | `SIN-SUSTRATO` (T-197) | etapa 2c: sys_open_by_handle_at | sys_open_by_handle_at Null EFAULT |
| 796 | `SIN-SUSTRATO` (T-202) | etapa 2c: sys_remap_file_pages | sys_remap_file_pages Memory Remapping |
| 797 | `SIN-SUSTRATO` (T-202) | etapa 2c: sys_remap_file_pages | sys_remap_file_pages Unaligned EINVAL |
| 798 | `SIN-SUSTRATO` (T-202) | etapa 2c: sys_remap_file_pages | sys_remap_file_pages Zero Size EINVAL |
| 799 | `SIN-SUSTRATO` (T-202) | etapa 2c: sys_remap_file_pages | sys_remap_file_pages Bounds ENOMEM |
| 800 | `SIN-SUSTRATO` (T-197) | etapa 2c: sys_io_uring_setup, sys_userfaultfd, sys_fanotify_init | Ultra Comprehensive Invariance |
| 868 | `SIN-SUSTRATO` (T-202) | etapa 2c: sys_futimesat | sys_futimesat Path |
| 869 | `SIN-SUSTRATO` (T-202) | etapa 2c: sys_futimesat | sys_futimesat Buffer |
| 870 | `SIN-SUSTRATO` (T-202) | etapa 2c: sys_futimesat | sys_futimesat Nonexistent ENOENT |
| 871 | `SIN-SUSTRATO` (T-202) | etapa 2c: sys_futimesat | sys_futimesat Dirfd |
| 872 | `SIN-SUSTRATO` (T-202) | etapa 2c: sys_futimesat | sys_futimesat Bad Dirfd EBADF |
| 879 | `SIN-SUSTRATO` (T-199) | etapa 2c: sys_adjtimex | sys_adjtimex Buffer |
| 880 | `SIN-SUSTRATO` (T-199) | etapa 2c: sys_adjtimex | sys_adjtimex Null EFAULT |
| 881 | `SIN-SUSTRATO` (T-199) | etapa 2c: sys_clock_adjtime | sys_clock_adjtime REALTIME |
| 882 | `SIN-SUSTRATO` (T-199) | etapa 2c: sys_clock_adjtime | sys_clock_adjtime Invalid Clock EINVAL |
| 883 | `SIN-SUSTRATO` (T-199) | etapa 2c: sys_clock_adjtime | sys_clock_adjtime Null EFAULT |
| 891 | `SIN-SUSTRATO` (T-198) | etapa 2c: sys_quotactl_fd | sys_quotactl_fd Valid |
| 892 | `SIN-SUSTRATO` (T-198) | etapa 2c: sys_quotactl_fd | sys_quotactl_fd Bad FD EBADF |
| 893 | `SIN-SUSTRATO` (T-198) | etapa 2c: sys_quotactl_fd | sys_quotactl_fd Invalid Cmd EINVAL |
| 905 | `SIN-SUSTRATO` (T-200) | etapa 2c: sys_perf_event_open | sys_perf_event_open Invalid Flags EINVAL |
| 906 | `SIN-SUSTRATO` (T-200) | etapa 2c: sys_perf_event_open | sys_perf_event_open Nonexistent ESRCH |
| 907 | `SIN-SUSTRATO` (T-200) | etapa 2c: sys_perf_event_open | sys_perf_event_open Valid Config |
| 908 | `SIN-SUSTRATO` (T-200) | etapa 2c: sys_bpf | sys_bpf Invalid Cmd EINVAL |
| 909 | `SIN-SUSTRATO` (T-200) | etapa 2c: sys_bpf | sys_bpf Undersized Struct EINVAL |
| 910 | `SIN-SUSTRATO` (T-200) | etapa 2c: sys_bpf | sys_bpf Null Uattr EFAULT |
| 911 | `SIN-SUSTRATO` (T-196) | etapa 2c: sys_mount_setattr | sys_mount_setattr Invalid Flags EINVAL |
| 912 | `SIN-SUSTRATO` (T-196) | etapa 2c: sys_mount_setattr | sys_mount_setattr Null Path EFAULT |
| 913 | `SIN-SUSTRATO` (T-196) | etapa 2c: sys_mount_setattr | sys_mount_setattr Nonexistent ENOENT |
| 914 | `SIN-SUSTRATO` (T-196) | etapa 2c: sys_mount_setattr | sys_mount_setattr Undersized Usize EINVAL |
| 950 | `SIN-SUSTRATO` (T-200) | etapa 2c: sys_perf_event_open | Ultra Comprehensive Invariance |
| 966 | `SIN-SUSTRATO` (T-202) | etapa 2c: sys_sendmmsg | sys_sendmmsg Invalid Socket EBADF |
| 967 | `SIN-SUSTRATO` (T-202) | etapa 2c: sys_sendmmsg | sys_sendmmsg Invalid Flags EINVAL |
| 968 | `SIN-SUSTRATO` (T-202) | etapa 2c: sys_sendmmsg | sys_sendmmsg Zero Vlen EINVAL |
| 978 | `SIN-SUSTRATO` (T-101) | etapa 2c (IPC System V): sys_semtimedop | sys_semtimedop Invalid Semid EINVAL |
| 979 | `SIN-SUSTRATO` (T-101) | etapa 2c (IPC System V): sys_semtimedop | sys_semtimedop Zero Nsops EINVAL |
| 980 | `SIN-SUSTRATO` (T-101) | etapa 2c (IPC System V): sys_semtimedop | sys_semtimedop Null Sops EFAULT |
| 981 | `SIN-SUSTRATO` (T-101) | etapa 2c (IPC System V): sys_semtimedop | sys_semtimedop Invalid TvNsec EINVAL |
| 982 | `SIN-SUSTRATO` (T-199) | etapa 2c: sys_acct | sys_acct Null Pointer Success |
| 983 | `SIN-SUSTRATO` (T-199) | etapa 2c: sys_acct | sys_acct Nonexistent ENOENT |
| 984 | `SIN-SUSTRATO` (T-199) | etapa 2c: sys_acct | sys_acct Valid File Success |
| 991 | `SIN-SUSTRATO` (T-199) | etapa 2c: sys_vhangup | sys_vhangup Execution Success |
| 992 | `SIN-SUSTRATO` (T-202) | etapa 2c: sys_modify_ldt | sys_modify_ldt Invalid Func EINVAL |
| 993 | `SIN-SUSTRATO` (T-202) | etapa 2c: sys_modify_ldt | sys_modify_ldt Null Pointer EFAULT |
| 994 | `SIN-SUSTRATO` (T-202) | etapa 2c: sys_modify_ldt | sys_modify_ldt Valid Query Success |
| 1000 | `SIN-SUSTRATO` (T-199) | etapa 2c: sys_perf_event_open, sys_vhangup | sched_getaffinity, statvfs, socket, pidfd_open y mas |
| 1050 | `SIN-SUSTRATO` (T-199) | etapa 2c: sys_perf_event_open, sys_vhangup | sched_getaffinity, statvfs, socket, pidfd_open y mas |
| 1100 | `SIN-SUSTRATO` (T-200) | etapa 2c: sys_perf_event_open | sched_getaffinity, statvfs, socket, pidfd_open y mas |
| 1104 | `SIN-SUSTRATO` (T-101) | etapa 2c (IPC System V): sys_shmget, sys_shmat, sys_shmdt, sys_shmctl | SysV Shared Memory Lifecycle |
| 1105 | `SIN-SUSTRATO` (T-101) | etapa 2c (IPC System V): sys_semget, sys_semctl, sys_semop | SysV Semaphores Operations |
| 1106 | `SIN-SUSTRATO` (T-101) | etapa 2c (IPC System V): sys_msgget, sys_msgsnd, sys_msgrcv, sys_msgctl | SysV Message Queue Snd/Rcv |
| 1111 | `SIN-SUSTRATO` (T-202) | etapa 2c: sys_userfaultfd | sys_userfaultfd Creation & Close |
| 1112 | `SIN-SUSTRATO` (T-197) | etapa 2c: sys_fanotify_init | sys_fanotify_init Lifecycle |
| 1113 | `SIN-SUSTRATO` (T-197) | etapa 2c: sys_name_to_handle_at, sys_open_by_handle_at | sys_name_to_handle_at & open_by_handle |
| 1114 | `SIN-SUSTRATO` (T-202) | etapa 2c: sys_remap_file_pages | sys_remap_file_pages Validation |
| 1117 | `SIN-SUSTRATO` (T-202) | etapa 2c: sys_rseq | sys_rseq Length Validation EINVAL |
| 1118 | `SIN-SUSTRATO` (T-195) | etapa 2c: sys_io_uring_setup | sys_io_uring_setup Ring Init |
| 1119 | `SIN-SUSTRATO` (T-195) | etapa 2c: sys_io_uring_register | sys_io_uring_register EBADF |
| 1120 | `SIN-SUSTRATO` (T-195) | etapa 2c: sys_io_uring_enter, sys_io_uring_setup | sys_io_uring_enter Submission Accounting |
| 1121 | `SIN-SUSTRATO` (T-199) | etapa 2c: sys_swapon, sys_swapoff | sys_swapon & swapoff Null EFAULT |
| 1122 | `SIN-SUSTRATO` (T-139) | etapa 2c: sys_ioperm, sys_iopl | sys_ioperm & sys_iopl Safe Stubs |
| 1123 | `SIN-SUSTRATO` (T-199) | etapa 2c: sys_kexec_load | sys_kexec_load Invalid Flags EINVAL |
| 1124 | `SIN-SUSTRATO` (T-198) | etapa 2c: sys_quotactl_fd | sys_quotactl_fd EBADF |
| 1128 | `SIN-SUSTRATO` (T-199) | etapa 2c: sys_adjtimex, sys_clock_adjtime | adjtimex & clock_adjtime Null EFAULT |
| 1130 | `SIN-SUSTRATO` (T-202) | etapa 2c: sys_futimesat | mknodat & futimesat Bad dirfd EBADF |
| 1150 | `SIN-SUSTRATO` (T-200) | etapa 2c: sys_perf_event_open | sched_getaffinity, statvfs, socket, pidfd_open y mas |
| 1172 | `SIN-SUSTRATO` (T-202) | etapa 2c: sys_sendmmsg | sys_sendmmsg Bad fd EBADF |
| 1173 | `SIN-SUSTRATO` (T-202) | etapa 2c: sys_sendmmsg | recvmmsg/sendmmsg Zero vlen EINVAL |
| 1177 | `SIN-SUSTRATO` (T-101) | etapa 2c (IPC System V): sys_semtimedop | sys_semtimedop Invalid semid EINVAL |
| 1178 | `SIN-SUSTRATO` (T-101) | etapa 2c (IPC System V): sys_semtimedop | sys_semtimedop Null sops EFAULT |
| 1179 | `SIN-SUSTRATO` (T-199) | etapa 2c: sys_acct | sys_acct Disable Accounting |
| 1180 | `SIN-SUSTRATO` (T-199) | etapa 2c: sys_acct | sys_acct Nonexistent File ENOENT |
| 1186 | `SIN-SUSTRATO` (T-199) | etapa 2c: sys_vhangup | sys_vhangup Invocation |
| 1187 | `SIN-SUSTRATO` (T-202) | etapa 2c: sys_modify_ldt | sys_modify_ldt Invalid Func EINVAL |
| 1188 | `SIN-SUSTRATO` (T-202) | etapa 2c: sys_modify_ldt | sys_modify_ldt Null Pointer EFAULT |
| 1200 | `SIN-SUSTRATO` (T-199) | etapa 2c: sys_vhangup | sched_getaffinity, statvfs, socket, pidfd_open y mas |
| 1250 | `SIN-SUSTRATO` (T-199) | etapa 2c: sys_vhangup | sched_getaffinity, statvfs, socket, pidfd_open y mas |
| 1300 | `SIN-SUSTRATO` (T-199) | etapa 2c: sys_vhangup | socket, prlimit64, getpgrp, getsid y mas |
| 1350 | `SIN-SUSTRATO` (T-199) | etapa 2c: sys_vhangup | socket, prlimit64, getpgrp, getsid y mas |
| 1423 | `SIN-SUSTRATO` (T-168) | etapa 2c: sys_setdomainname | sys_setdomainname Valid |
| 1424 | `SIN-SUSTRATO` (T-168) | etapa 2c: sys_setdomainname | sys_setdomainname Zero Len |
| 1425 | `SIN-SUSTRATO` (T-168) | etapa 2c: sys_setdomainname | sys_setdomainname Over 64 |
| 1447 | `SIN-SUSTRATO` (T-199) | etapa 2c: sys_vhangup | sys_vhangup Terminal Hangup |
| 1448 | `SIN-SUSTRATO` (T-202) | etapa 2c: sys_modify_ldt | sys_modify_ldt Bad Func |
| 1451 | `SIN-SUSTRATO` (T-199) | etapa 2c: sys_swapon | sys_swapon Valid Path |
| 1452 | `SIN-SUSTRATO` (T-199) | etapa 2c: sys_swapon | sys_swapon Bad Path ENOENT |
| 1453 | `SIN-SUSTRATO` (T-199) | etapa 2c: sys_swapon | sys_swapon Neg Flags EINVAL |
| 1454 | `SIN-SUSTRATO` (T-199) | etapa 2c: sys_swapoff | sys_swapoff Valid Path |
| 1455 | `SIN-SUSTRATO` (T-199) | etapa 2c: sys_swapoff | sys_swapoff Bad Path ENOENT |
| 1456 | `SIN-SUSTRATO` (T-139) | etapa 2c: sys_ioperm | sys_ioperm Valid Range |
| 1457 | `SIN-SUSTRATO` (T-139) | etapa 2c: sys_ioperm | sys_ioperm Port Bound EINVAL |
| 1458 | `SIN-SUSTRATO` (T-139) | etapa 2c: sys_ioperm | sys_ioperm TurnOn EINVAL |
| 1459 | `SIN-SUSTRATO` (T-139) | etapa 2c: sys_iopl | sys_iopl Valid Level |
| 1460 | `SIN-SUSTRATO` (T-139) | etapa 2c: sys_iopl | sys_iopl Bad Level EINVAL |
| 1461 | `SIN-SUSTRATO` (T-202) | etapa 2c: sys_userfaultfd | sys_userfaultfd Creation |
| 1462 | `SIN-SUSTRATO` (T-202) | etapa 2c: sys_userfaultfd | sys_userfaultfd Flags EINVAL |
| 1478 | `SIN-SUSTRATO` (T-197) | etapa 2c: sys_fanotify_init | sys_fanotify_init Creation |
| 1479 | `SIN-SUSTRATO` (T-197) | etapa 2c: sys_fanotify_init | sys_fanotify_init Flags EINVAL |
| 1480 | `SIN-SUSTRATO` (T-197) | etapa 2c: sys_fanotify_mark, sys_fanotify_init | sys_fanotify_mark Valid Mark |
| 1481 | `SIN-SUSTRATO` (T-197) | etapa 2c: sys_fanotify_mark, sys_fanotify_init | sys_fanotify_mark Mask 0 EINVAL |
| 1482 | `SIN-SUSTRATO` (T-197) | etapa 2c: sys_fanotify_mark | sys_fanotify_mark Bad fd EBADF |
| 1483 | `SIN-SUSTRATO` (T-197) | etapa 2c: sys_name_to_handle_at | name_to_handle_at Valid |
| 1484 | `SIN-SUSTRATO` (T-197) | etapa 2c: sys_name_to_handle_at | name_to_handle_at ENOENT |
| 1485 | `SIN-SUSTRATO` (T-197) | etapa 2c: sys_name_to_handle_at | name_to_handle_at EINVAL |
| 1486 | `SIN-SUSTRATO` (T-197) | etapa 2c: sys_open_by_handle_at, sys_name_to_handle_at | open_by_handle_at Valid |
| 1487 | `SIN-SUSTRATO` (T-197) | etapa 2c: sys_open_by_handle_at | open_by_handle_at EINVAL |
| 1488 | `SIN-SUSTRATO` (T-202) | etapa 2c: sys_remap_file_pages | sys_remap_file_pages Aligned |
| 1489 | `SIN-SUSTRATO` (T-202) | etapa 2c: sys_remap_file_pages | sys_remap_file_pages Unaligned |
| 1490 | `SIN-SUSTRATO` (T-202) | etapa 2c: sys_remap_file_pages | sys_remap_file_pages Size 0 |
| 1500 | `SIN-SUSTRATO` (T-202) | etapa 2c: sys_swapon, sys_swapoff, sys_ioperm, sys_iopl, sys_userfaultfd, sys_remap_file_pages | swapon, swapoff, ioperm, iopl y mas |
| 1520 | `SIN-SUSTRATO` (T-202) | etapa 2c: sys_futimesat | sys_futimesat Valid Path |
| 1521 | `SIN-SUSTRATO` (T-202) | etapa 2c: sys_futimesat | sys_futimesat Nonexistent |
| 1526 | `SIN-SUSTRATO` (T-199) | etapa 2c: sys_adjtimex | sys_adjtimex Valid Buffer |
| 1527 | `SIN-SUSTRATO` (T-199) | etapa 2c: sys_adjtimex | sys_adjtimex NULL EFAULT |
| 1528 | `SIN-SUSTRATO` (T-199) | etapa 2c: sys_clock_adjtime | clock_adjtime REALTIME |
| 1529 | `SIN-SUSTRATO` (T-199) | etapa 2c: sys_clock_adjtime | clock_adjtime Bad Clock |
| 1534 | `SIN-SUSTRATO` (T-198) | etapa 2c: sys_quotactl_fd | sys_quotactl_fd Bad Cmd |
| 1535 | `SIN-SUSTRATO` (T-198) | etapa 2c: sys_quotactl_fd | sys_quotactl_fd Bad fd EBADF |
| 1536 | `SIN-SUSTRATO` (T-200) | etapa 2c: sys_perf_event_open | perf_event_open Bad Flags |
| 1537 | `SIN-SUSTRATO` (T-200) | etapa 2c: sys_bpf | sys_bpf Bad Cmd EINVAL |
| 1538 | `SIN-SUSTRATO` (T-196) | etapa 2c: sys_mount_setattr | mount_setattr Bad Flags |
| 1550 | `SIN-SUSTRATO` (T-199) | etapa 2c: sys_adjtimex | setxattr, getxattr, removexattr, select y mas |
| 1551 | `SIN-SUSTRATO` (T-101) | etapa 2c (IPC System V): sys_shmget | shmget Valid Creation |
| 1552 | `SIN-SUSTRATO` (T-101) | etapa 2c (IPC System V): sys_shmget, sys_shmat | shmat Attach Segment |
| 1553 | `SIN-SUSTRATO` (T-101) | etapa 2c (IPC System V): sys_shmget, sys_shmat, sys_shmctl | shmctl IPC_STAT Query |
| 1554 | `SIN-SUSTRATO` (T-101) | etapa 2c (IPC System V): sys_shmctl, sys_shmget, sys_shmat, sys_shmdt | shmdt Detach Segment |
| 1555 | `SIN-SUSTRATO` (T-101) | etapa 2c (IPC System V): sys_shmget, sys_shmat, sys_shmctl, sys_shmdt | shmctl IPC_RMID Deletion |
| 1556 | `SIN-SUSTRATO` (T-101) | etapa 2c (IPC System V): sys_shmctl, sys_shmget | shmget Zero Size EINVAL |
| 1557 | `SIN-SUSTRATO` (T-101) | etapa 2c (IPC System V): sys_shmget, sys_shmctl | shmget Excess Size EINVAL |
| 1558 | `SIN-SUSTRATO` (T-101) | etapa 2c (IPC System V): sys_shmget | shmget Negative Key EINVAL |
| 1559 | `SIN-SUSTRATO` (T-101) | etapa 2c (IPC System V): sys_shmget, sys_shmat | shmat Invalid Shmid |
| 1560 | `SIN-SUSTRATO` (T-101) | etapa 2c (IPC System V): sys_shmget, sys_shmat, sys_shmctl | shmat Unaligned Addr Error |
| 1561 | `SIN-SUSTRATO` (T-101) | etapa 2c (IPC System V): sys_shmget, sys_shmat, sys_shmctl | shmctl Bad Shmid EINVAL |
| 1562 | `SIN-SUSTRATO` (T-101) | etapa 2c (IPC System V): sys_shmget, sys_shmctl | shmctl Bad Cmd EINVAL |
| 1563 | `SIN-SUSTRATO` (T-101) | etapa 2c (IPC System V): sys_shmget, sys_shmctl, sys_semget | semget Valid Creation |
| 1564 | `SIN-SUSTRATO` (T-101) | etapa 2c (IPC System V): sys_shmctl, sys_semget, sys_semctl | semctl SEM_SETVAL |
| 1565 | `SIN-SUSTRATO` (T-101) | etapa 2c (IPC System V): sys_semget, sys_semctl | semctl SEM_GETVAL |
| 1566 | `SIN-SUSTRATO` (T-101) | etapa 2c (IPC System V): sys_semctl, sys_semget, sys_semop | semop Atomic Increment |
| 1567 | `SIN-SUSTRATO` (T-101) | etapa 2c (IPC System V): sys_semget, sys_semop, sys_semctl, sys_semtimedop | semtimedop Valid Exec |
| 1568 | `SIN-SUSTRATO` (T-101) | etapa 2c (IPC System V): sys_semtimedop, sys_semget | semtimedop Bad Nsec EINVAL |
| 1569 | `SIN-SUSTRATO` (T-101) | etapa 2c (IPC System V): sys_semtimedop, sys_semget, sys_semctl | semctl IPC_RMID Deletion |
| 1570 | `SIN-SUSTRATO` (T-101) | etapa 2c (IPC System V): sys_semget, sys_semctl | semget Excess Nsems EINVAL |
| 1571 | `SIN-SUSTRATO` (T-101) | etapa 2c (IPC System V): sys_semget, sys_semctl | semctl Bad Semnum EINVAL |
| 1572 | `SIN-SUSTRATO` (T-101) | etapa 2c (IPC System V): sys_semctl, sys_semget, sys_msgget | msgget Valid Creation |
| 1573 | `SIN-SUSTRATO` (T-101) | etapa 2c (IPC System V): sys_msgget, sys_msgsnd | msgsnd Transmit Message |
| 1574 | `SIN-SUSTRATO` (T-101) | etapa 2c (IPC System V): sys_msgsnd, sys_msgget, sys_msgctl | msgctl IPC_STAT Query |
| 1575 | `SIN-SUSTRATO` (T-101) | etapa 2c (IPC System V): sys_msgctl, sys_msgget, sys_msgrcv | msgrcv Receive Payload |
| 1576 | `SIN-SUSTRATO` (T-101) | etapa 2c (IPC System V): sys_msgrcv, sys_msgget, sys_msgctl | msgctl IPC_RMID Deletion |
| 1577 | `SIN-SUSTRATO` (T-101) | etapa 2c (IPC System V): sys_msgctl, sys_msgget | msgget Negative Key EINVAL |
| 1578 | `SIN-SUSTRATO` (T-101) | etapa 2c (IPC System V): sys_msgctl, sys_msgget, sys_msgsnd | msgsnd Bad Msqid EINVAL |
| 1579 | `SIN-SUSTRATO` (T-101) | etapa 2c (IPC System V): sys_msgctl, sys_msgget, sys_msgsnd, sys_msgrcv | msgrcv Empty EAGAIN |
| 1598 | `SIN-SUSTRATO` (T-202) | etapa 2c: sys_sendmmsg | sendmmsg Bad FD EBADF |
| 1600 | `SIN-SUSTRATO` (T-101) | etapa 2c (IPC System V): sys_shmget, sys_shmat, sys_shmdt, sys_shmctl, sys_semget, sys_semctl | shmget, shmat, shmdt, shmctl y mas |
| 1601 | `SIN-SUSTRATO` (T-195) | etapa 2c: sys_io_uring_setup | io_uring_setup Valid Setup |
| 1602 | `SIN-SUSTRATO` (T-195) | etapa 2c: sys_io_uring_setup, sys_io_uring_enter | io_uring_enter Submission |
| 1603 | `SIN-SUSTRATO` (T-195) | etapa 2c: sys_io_uring_enter, sys_io_uring_setup, sys_io_uring_register | io_uring_register Config |
| 1604 | `SIN-SUSTRATO` (T-195) | etapa 2c: sys_io_uring_register, sys_io_uring_setup | io_uring_setup Zero Entries EINVAL |
| 1605 | `SIN-SUSTRATO` (T-195) | etapa 2c: sys_io_uring_register, sys_io_uring_setup, sys_io_uring_enter | io_uring_enter Bad FD EBADF |
| 1606 | `SIN-SUSTRATO` (T-195) | etapa 2c: sys_io_uring_setup, sys_io_uring_enter, sys_io_uring_register | io_uring_register Bad Opcode EINVAL |
| 1607 | `SIN-SUSTRATO` (T-202) | etapa 2c: sys_io_uring_register, sys_io_uring_setup, sys_rseq | rseq Valid Registration |
| 1608 | `SIN-SUSTRATO` (T-202) | etapa 2c: sys_rseq | rseq Bad Length EINVAL |
| 1631 | `SIN-SUSTRATO` (T-199) | etapa 2c: sys_kexec_load | kexec_load Zero Segments |
| 1632 | `SIN-SUSTRATO` (T-199) | etapa 2c: sys_kexec_load | kexec_load Excess Segments EINVAL |
| 1633 | `SIN-SUSTRATO` (T-199) | etapa 2c: sys_kexec_load, sys_kexec_file_load | kexec_file_load Bad FD EBADF |
| 1638 | `SIN-SUSTRATO` (T-199) | etapa 2c: sys_acct | acct Disable Accounting |
| 1639 | `SIN-SUSTRATO` (T-199) | etapa 2c: sys_acct | acct Nonexistent Path ENOENT |
| 1644 | `SIN-SUSTRATO` (T-199) | etapa 2c: sys_syslog, sys_vhangup | vhangup Invocation |
| 1645 | `SIN-SUSTRATO` (T-202) | etapa 2c: sys_syslog, sys_vhangup, sys_modify_ldt | modify_ldt Read Action |
| 1646 | `SIN-SUSTRATO` (T-202) | etapa 2c: sys_vhangup, sys_modify_ldt | modify_ldt Bad Func EINVAL |
| 1650 | `SIN-SUSTRATO` (T-199) | etapa 2c: sys_io_uring_setup, sys_io_uring_enter, sys_rseq, sys_vhangup | io_uring_setup, io_uring_enter, pkey_alloc, mmap y mas |
| 1751 | `SIN-SUSTRATO` (T-168) | etapa 2c: sys_setdomainname | setdomainname Valid Config |
| 1752 | `SIN-SUSTRATO` (T-168) | etapa 2c: sys_setdomainname | setdomainname Zero Len EINVAL |
| 1753 | `SIN-SUSTRATO` (T-168) | etapa 2c: sys_setdomainname | setdomainname Excess Len EINVAL |
| 1756 | `SIN-SUSTRATO` (T-199) | etapa 2c: sys_swapon | swapon Nonexistent ENOENT |
| 1757 | `SIN-SUSTRATO` (T-199) | etapa 2c: sys_swapon | swapon Neg Flags EINVAL |
| 1758 | `SIN-SUSTRATO` (T-199) | etapa 2c: sys_swapoff | swapoff Nonexistent ENOENT |
| 1759 | `SIN-SUSTRATO` (T-139) | etapa 2c: sys_ioperm | ioperm Valid Port Range |
| 1760 | `SIN-SUSTRATO` (T-139) | etapa 2c: sys_ioperm | ioperm Excess Port EINVAL |
| 1761 | `SIN-SUSTRATO` (T-139) | etapa 2c: sys_ioperm | ioperm Bad Turn_On EINVAL |
| 1762 | `SIN-SUSTRATO` (T-139) | etapa 2c: sys_iopl | iopl Level 0 |
| 1763 | `SIN-SUSTRATO` (T-139) | etapa 2c: sys_iopl | iopl Level 3 |
| 1764 | `SIN-SUSTRATO` (T-139) | etapa 2c: sys_iopl | iopl Neg Level EINVAL |
| 1765 | `SIN-SUSTRATO` (T-139) | etapa 2c: sys_iopl | iopl Excess Level EINVAL |
| 1766 | `SIN-SUSTRATO` (T-202) | etapa 2c: sys_userfaultfd | userfaultfd Valid Alloc |
| 1767 | `SIN-SUSTRATO` (T-202) | etapa 2c: sys_userfaultfd | userfaultfd Bad Flags EINVAL |
| 1768 | `SIN-SUSTRATO` (T-202) | etapa 2c: sys_userfaultfd | close userfaultfd Cleanup |
| 1785 | `SIN-SUSTRATO` (T-202) | etapa 2c: sys_futimesat | futimesat Existing File |
| 1786 | `SIN-SUSTRATO` (T-202) | etapa 2c: sys_futimesat | futimesat Nonexistent ENOENT |
| 1787 | `SIN-SUSTRATO` (T-202) | etapa 2c: sys_futimesat | futimesat Bad DFD EBADF |
| 1788 | `SIN-SUSTRATO` (T-198) | etapa 2c: sys_quotactl | quotactl Neg ID EINVAL |
| 1789 | `SIN-SUSTRATO` (T-198) | etapa 2c: sys_quotactl_fd | quotactl_fd Bad FD EBADF |
| 1790 | `SIN-SUSTRATO` (T-198) | etapa 2c: sys_quotactl_fd | quotactl_fd Zero Cmd EINVAL |
| 1791 | `SIN-SUSTRATO` (T-198) | etapa 2c: sys_quotactl_fd | quotactl_fd Excess Cmd EINVAL |
| 1792 | `SIN-SUSTRATO` (T-079) | etapa 2c: sys_seccomp | seccomp Strict Mode |
| 1793 | `SIN-SUSTRATO` (T-079) | etapa 2c: sys_seccomp | seccomp Action Avail |
| 1794 | `SIN-SUSTRATO` (T-079) | etapa 2c: sys_seccomp | seccomp Bad Op EINVAL |
| 1800 | `SIN-SUSTRATO` (T-079) | etapa 2c: sys_setdomainname, sys_seccomp | socket, setdomainname, seccomp, capget |
| 1801 | `SIN-SUSTRATO` (T-196) | etapa 2c: sys_fsopen | fsopen Valid Fat32 |
| 1802 | `SIN-SUSTRATO` (T-196) | etapa 2c: sys_fsopen | fsopen Valid RamFS |
| 1803 | `SIN-SUSTRATO` (T-196) | etapa 2c: sys_fsopen | fsopen Bad Name ENODEV |
| 1804 | `SIN-SUSTRATO` (T-196) | etapa 2c: sys_fsopen | fsopen Bad Flags EINVAL |
| 1805 | `SIN-SUSTRATO` (T-196) | etapa 2c: sys_fsmount, sys_fsopen | fsmount Unconfigured EINVAL |
| 1806 | `SIN-SUSTRATO` (T-196) | etapa 2c: sys_fsmount | fsmount Bad FD EBADF |
| 1807 | `SIN-SUSTRATO` (T-196) | etapa 2c: sys_fsopen | close fsopen Cleanup |
| 1808 | `SIN-SUSTRATO` (T-200) | etapa 2c: sys_bpf | bpf Short Size EINVAL |
| 1809 | `SIN-SUSTRATO` (T-200) | etapa 2c: sys_bpf | bpf Bad Cmd EINVAL |
| 1818 | `SIN-SUSTRATO` (T-196) | etapa 2c: sys_mount_setattr | mount_setattr Bad Flags EINVAL |
| 1819 | `SIN-SUSTRATO` (T-196) | etapa 2c: sys_mount_setattr | mount_setattr Short Size EINVAL |
| 1820 | `SIN-SUSTRATO` (T-196) | etapa 2c: sys_mount_setattr | mount_setattr Nonexistent ENOENT |
| 1821 | `SIN-SUSTRATO` (T-196) | etapa 2c: sys_mount_setattr | mount_setattr Bad DFD EBADF |
| 1822 | `SIN-SUSTRATO` (T-079) | etapa 2c: sys_landlock_create_ruleset | landlock_create_ruleset Valid Alloc |
| 1823 | `SIN-SUSTRATO` (T-079) | etapa 2c: sys_landlock_create_ruleset | landlock_create_ruleset Short Size EINVAL |
| 1824 | `SIN-SUSTRATO` (T-079) | etapa 2c: sys_landlock_create_ruleset | landlock_create_ruleset Bad Flags EINVAL |
| 1825 | `SIN-SUSTRATO` (T-079) | etapa 2c: sys_landlock_add_rule | landlock_add_rule Bad Rule_Type EINVAL |
| 1826 | `SIN-SUSTRATO` (T-079) | etapa 2c: sys_landlock_add_rule | landlock_add_rule Bad Flags EINVAL |
| 1827 | `SIN-SUSTRATO` (T-079) | etapa 2c: sys_landlock_add_rule | landlock_add_rule Bad Ruleset_FD EBADF |
| 1828 | `SIN-SUSTRATO` (T-079) | etapa 2c: sys_landlock_restrict_self | landlock_restrict_self Valid |
| 1829 | `SIN-SUSTRATO` (T-079) | etapa 2c: sys_landlock_restrict_self | landlock_restrict_self Bad Flags EINVAL |
| 1830 | `SIN-SUSTRATO` (T-079) | etapa 2c: sys_landlock_create_ruleset | close landlock Cleanup |
| 1831 | `SIN-SUSTRATO` (T-197) | etapa 2c: sys_fanotify_init | fanotify_init Valid Alloc |
| 1832 | `SIN-SUSTRATO` (T-197) | etapa 2c: sys_fanotify_init | fanotify_init Bad Flags EINVAL |
| 1833 | `SIN-SUSTRATO` (T-197) | etapa 2c: sys_fanotify_mark | fanotify_mark Zero Mask EINVAL |
| 1834 | `SIN-SUSTRATO` (T-197) | etapa 2c: sys_fanotify_mark | fanotify_mark Bad Flags EINVAL |
| 1835 | `SIN-SUSTRATO` (T-197) | etapa 2c: sys_fanotify_mark | fanotify_mark Nonexistent ENOENT |
| 1836 | `SIN-SUSTRATO` (T-197) | etapa 2c: sys_fanotify_init | close fanotify Cleanup |
| 1837 | `SIN-SUSTRATO` (T-197) | etapa 2c: sys_name_to_handle_at | name_to_handle_at Existing File |
| 1838 | `SIN-SUSTRATO` (T-197) | etapa 2c: sys_name_to_handle_at | name_to_handle_at Bad Flags EINVAL |
| 1839 | `SIN-SUSTRATO` (T-197) | etapa 2c: sys_name_to_handle_at | name_to_handle_at Nonexistent ENOENT |
| 1840 | `SIN-SUSTRATO` (T-197) | etapa 2c: sys_open_by_handle_at | open_by_handle_at Short Handle EINVAL |
| 1841 | `SIN-SUSTRATO` (T-197) | etapa 2c: sys_open_by_handle_at | open_by_handle_at Bad DFD EBADF |
| 1844 | `SIN-SUSTRATO` (T-202) | etapa 2c: sys_remap_file_pages | remap_file_pages Unaligned EINVAL |
| 1845 | `SIN-SUSTRATO` (T-202) | etapa 2c: sys_remap_file_pages | remap_file_pages Zero Size EINVAL |
| 1846 | `SIN-SUSTRATO` (T-202) | etapa 2c: sys_remap_file_pages | remap_file_pages Bad Flags EINVAL |
| 1847 | `SIN-SUSTRATO` (T-202) | etapa 2c: sys_remap_file_pages | remap_file_pages Valid 4KB |
| 1850 | `SIN-SUSTRATO` (T-202) | etapa 2c: sys_fsopen, sys_landlock_create_ruleset, sys_fanotify_init, sys_remap_file_pages | fsopen, landlock_create_ruleset, fanotify_init, remap_file_pages |
| 1889 | `SIN-SUSTRATO` (T-201) | etapa 2c: sys_setns | setns Bad FD EBADF |
| 1890 | `SIN-SUSTRATO` (T-201) | etapa 2c: sys_unshare | unshare Valid 0 |
| 1891 | `SIN-SUSTRATO` (T-201) | etapa 2c: sys_unshare | unshare Bad Flags EINVAL |
| 1900 | `SIN-SUSTRATO` (T-201) | etapa 2c: sys_unshare | openat2, sched_setattr, personality, unshare y mas |
| 1913 | `SIN-SUSTRATO` (T-195) | etapa 2c: sys_io_pgetevents | io_pgetevents Min_Nr > Nr EINVAL |
| 1914 | `SIN-SUSTRATO` (T-195) | etapa 2c: sys_io_pgetevents | io_pgetevents Zero Query |
| 1950 | `SIN-SUSTRATO` (T-201) | etapa 2c: sys_unshare | kcmp, unshare, personality, getrandom y mas |
| 1958 | `SIN-SUSTRATO` (T-202) | etapa 2c: sys_rseq | sys_rseq Valid Registration |
| 1959 | `SIN-SUSTRATO` (T-202) | etapa 2c: sys_rseq | sys_rseq Bad Len EINVAL |
| 1960 | `SIN-SUSTRATO` (T-202) | etapa 2c: sys_rseq | sys_rseq Null Ptr EFAULT |
| 1961 | `SIN-SUSTRATO` (T-195) | etapa 2c: sys_io_uring_setup | io_uring_setup Valid Entries |
| 1962 | `SIN-SUSTRATO` (T-195) | etapa 2c: sys_io_uring_setup | io_uring_setup Zero Entries EINVAL |
| 1963 | `SIN-SUSTRATO` (T-195) | etapa 2c: sys_io_uring_setup | io_uring_setup Excess Entries EINVAL |
| 1964 | `SIN-SUSTRATO` (T-195) | etapa 2c: sys_io_uring_enter | io_uring_enter Submit |
| 1965 | `SIN-SUSTRATO` (T-195) | etapa 2c: sys_io_uring_register | io_uring_register Opcode 0 |
| 1966 | `SIN-SUSTRATO` (T-195) | etapa 2c: usa el descriptor de sys_io_uring_setup, que ya no se crea: | close io_uring Cleanup |
| 1970 | `SIN-SUSTRATO` (T-196) | etapa 2c: sys_fspick | fspick Valid Existing Dir |
| 1971 | `SIN-SUSTRATO` (T-196) | etapa 2c: sys_fspick | fspick Nonexistent ENOENT |
| 1972 | `SIN-SUSTRATO` (T-196) | etapa 2c: sys_fsconfig | fsconfig Valid Cmd |
| 1973 | `SIN-SUSTRATO` (T-196) | etapa 2c: usa el descriptor de sys_fspick, que ya no se crea: | close fs_fd Cleanup |
| 1987 | `SIN-SUSTRATO` (T-199) | etapa 2c: sys_kexec_load | kexec_load Zero Segments |
| 1988 | `SIN-SUSTRATO` (T-199) | etapa 2c: sys_kexec_load | kexec_load Excess Segments EINVAL |
| 1997 | `SIN-SUSTRATO` (T-202) | etapa 2c: sys_modify_ldt | modify_ldt Read Func 0 |
| 1998 | `SIN-SUSTRATO` (T-202) | etapa 2c: sys_modify_ldt | modify_ldt Bad Func EINVAL |
| 1999 | `SIN-SUSTRATO` (T-199) | etapa 2c: sys_vhangup | vhangup No-Op |
| 2022 | `SIN-SUSTRATO` (T-202) | etapa 2c: sys_sendmmsg | sendmmsg Bad FD EBADF |
| 2027 | `SIN-SUSTRATO` (T-199) | etapa 2c: sys_acct | acct Disable Accounting |
| 2030 | `PENDIENTE` | etapa 2c: sys_syslog | syslog Action 0 |
| 2031 | `PENDIENTE` | etapa 2c: sys_syslog | syslog Bad Action EINVAL |
| 2032 | `SIN-SUSTRATO` (T-199) | etapa 2c: sys_clock_adjtime | clock_adjtime Clock 0 |
| 2033 | `SIN-SUSTRATO` (T-199) | etapa 2c: sys_clock_adjtime | clock_adjtime Bad Clock EINVAL |
| 2034 | `SIN-SUSTRATO` (T-199) | etapa 2c: sys_adjtimex | adjtimex Query |
| 2049 | `SIN-SUSTRATO` (T-199) | etapa 2c: sys_kexec_file_load | kexec_file_load Bad FD EBADF |
| 2351 | `SIN-SUSTRATO` (T-101) | etapa 2c (IPC System V): sys_shmget | shmget IPC_PRIVATE Alloc |
| 2352 | `SIN-SUSTRATO` (T-101) | etapa 2c (IPC System V): sys_shmget | shmget Zero Size EINVAL |
| 2353 | `SIN-SUSTRATO` (T-101) | etapa 2c (IPC System V): sys_shmget | shmget Excess Size EINVAL |
| 2354 | `SIN-SUSTRATO` (T-101) | etapa 2c (IPC System V): sys_shmget | shmget Neg Key EINVAL |
| 2355 | `SIN-SUSTRATO` (T-101) | etapa 2c (IPC System V): sys_shmget, sys_shmat | shmat Attach Segment |
| 2356 | `SIN-SUSTRATO` (T-101) | etapa 2c (IPC System V): sys_shmat | shmat Bad Shmid EINVAL |
| 2357 | `SIN-SUSTRATO` (T-101) | etapa 2c (IPC System V): sys_shmat | shmat Unaligned EINVAL |
| 2358 | `SIN-SUSTRATO` (T-101) | etapa 2c (IPC System V): sys_shmctl | shmctl IPC_STAT Query |
| 2359 | `SIN-SUSTRATO` (T-101) | etapa 2c (IPC System V): sys_shmdt | shmdt Detach Segment |
| 2360 | `SIN-SUSTRATO` (T-101) | etapa 2c (IPC System V): sys_shmctl | shmctl IPC_RMID Cleanup |
| 2361 | `SIN-SUSTRATO` (T-101) | etapa 2c (IPC System V): sys_shmdt, sys_shmctl, sys_semget | semget IPC_PRIVATE Alloc |
| 2362 | `SIN-SUSTRATO` (T-101) | etapa 2c (IPC System V): sys_semget | semget Neg Nsems EINVAL |
| 2363 | `SIN-SUSTRATO` (T-101) | etapa 2c (IPC System V): sys_semget | semget Excess Nsems EINVAL |
| 2364 | `SIN-SUSTRATO` (T-101) | etapa 2c (IPC System V): sys_semctl | semctl SEM_SETVAL 5 |
| 2365 | `SIN-SUSTRATO` (T-101) | etapa 2c (IPC System V): sys_semctl | semctl SEM_GETVAL 5 |
| 2366 | `SIN-SUSTRATO` (T-101) | etapa 2c (IPC System V): sys_semop | semop Increment +3 |
| 2367 | `SIN-SUSTRATO` (T-101) | etapa 2c (IPC System V): sys_semctl | semctl SEM_GETVAL 8 |
| 2368 | `SIN-SUSTRATO` (T-101) | etapa 2c (IPC System V): sys_semctl | semctl Out-of-Bounds EINVAL |
| 2369 | `SIN-SUSTRATO` (T-101) | etapa 2c (IPC System V): sys_semop | semop Bad Semid EINVAL |
| 2370 | `SIN-SUSTRATO` (T-101) | etapa 2c (IPC System V): sys_semctl | semctl IPC_RMID Cleanup |
| 2371 | `SIN-SUSTRATO` (T-101) | etapa 2c (IPC System V): sys_semop, sys_semctl, sys_msgget | msgget IPC_PRIVATE Alloc |
| 2372 | `SIN-SUSTRATO` (T-101) | etapa 2c (IPC System V): sys_msgget | msgget Neg Key EINVAL |
| 2373 | `SIN-SUSTRATO` (T-101) | etapa 2c (IPC System V): sys_msgsnd | msgsnd Enqueue Message |
| 2374 | `SIN-SUSTRATO` (T-101) | etapa 2c (IPC System V): sys_msgctl | msgctl IPC_STAT Qnum 1 |
| 2375 | `SIN-SUSTRATO` (T-101) | etapa 2c (IPC System V): sys_msgrcv | msgrcv Dequeue Content |
| 2376 | `SIN-SUSTRATO` (T-101) | etapa 2c (IPC System V): sys_msgctl | msgctl IPC_STAT Qnum 0 |
| 2377 | `SIN-SUSTRATO` (T-101) | etapa 2c (IPC System V): sys_msgrcv | msgrcv Empty EAGAIN |
| 2378 | `SIN-SUSTRATO` (T-101) | etapa 2c (IPC System V): sys_msgsnd | msgsnd Excess Size EINVAL |
| 2379 | `SIN-SUSTRATO` (T-101) | etapa 2c (IPC System V): sys_msgsnd | msgsnd Null Ptr EFAULT |
| 2380 | `SIN-SUSTRATO` (T-101) | etapa 2c (IPC System V): sys_msgctl | msgctl IPC_RMID Cleanup |
| 2443 | `SIN-SUSTRATO` (T-168) | etapa 2c: sys_setdomainname | setdomainname Valid 0 |
| 2444 | `SIN-SUSTRATO` (T-168) | etapa 2c: sys_setdomainname | setdomainname Zero Len EINVAL |
| 2445 | `SIN-SUSTRATO` (T-079) | etapa 2c: sys_seccomp | seccomp Action ALLOW 0 |
| 2446 | `SIN-SUSTRATO` (T-079) | etapa 2c: sys_seccomp | seccomp Bad Op EINVAL |
| 2454 | `SIN-SUSTRATO` (T-201) | etapa 2c: sys_unshare | unshare 0 Returns 0 |
| 2455 | `SIN-SUSTRATO` (T-201) | etapa 2c: sys_unshare | unshare CLONE_FS 0 |
| 2456 | `SIN-SUSTRATO` (T-201) | etapa 2c: sys_unshare | unshare Bad Flags EINVAL |
| 2457 | `SIN-SUSTRATO` (T-201) | etapa 2c: sys_setns | setns Bad FD EBADF |
| 2460 | `SIN-SUSTRATO` (T-199) | etapa 2c: sys_vhangup | vhangup Returns 0 |
| 2499 | `SIN-SUSTRATO` (T-202) | etapa 2c: sys_remap_file_pages | remap_file_pages Unaligned EINVAL |
| 2511 | `SIN-SUSTRATO` (T-195) | etapa 2c: sys_io_uring_setup | io_uring_setup Valid Alloc |
| 2512 | `SIN-SUSTRATO` (T-195) | etapa 2c: sys_io_uring_setup | io_uring_setup Zero Entries EINVAL |
| 2513 | `SIN-SUSTRATO` (T-195) | etapa 2c: sys_io_uring_setup | io_uring_setup Excess Entries EINVAL |
| 2514 | `SIN-SUSTRATO` (T-195) | etapa 2c: sys_io_uring_setup | io_uring_setup Null Params EFAULT |
| 2515 | `SIN-SUSTRATO` (T-195) | etapa 2c: sys_io_uring_enter | io_uring_enter Ring FD 0 |
| 2516 | `SIN-SUSTRATO` (T-195) | etapa 2c: sys_io_uring_enter | io_uring_enter Bad FD EBADF |
| 2517 | `SIN-SUSTRATO` (T-195) | etapa 2c: usa el descriptor de sys_io_uring_setup, que ya no se crea: | close io_uring FD 0 |
| 2518 | `SIN-SUSTRATO` (T-195) | etapa 2c: sys_io_uring_enter | io_uring_enter Closed FD EBADF |
| 2521 | `SIN-SUSTRATO` (T-079) | etapa 2c: sys_landlock_create_ruleset | landlock_create_ruleset Valid Alloc |
| 2522 | `SIN-SUSTRATO` (T-079) | etapa 2c: sys_landlock_create_ruleset | landlock_create_ruleset Bad Flags EINVAL |
| 2523 | `SIN-SUSTRATO` (T-079) | etapa 2c: sys_landlock_create_ruleset | landlock_create_ruleset Small Size EINVAL |
| 2524 | `SIN-SUSTRATO` (T-079) | etapa 2c: sys_landlock_create_ruleset | landlock_create_ruleset Null Ptr EFAULT |
| 2525 | `SIN-SUSTRATO` (T-079) | etapa 2c: sys_landlock_restrict_self | landlock_restrict_self Ruleset 0 |
| 2526 | `SIN-SUSTRATO` (T-079) | etapa 2c: sys_landlock_restrict_self | landlock_restrict_self Bad Flags EINVAL |
| 2527 | `SIN-SUSTRATO` (T-079) | etapa 2c: sys_landlock_restrict_self | landlock_restrict_self Bad FD EBADF |
| 2528 | `SIN-SUSTRATO` (T-079) | etapa 2c: usa el descriptor de sys_landlock_create_ruleset, que ya no se crea: | close Landlock FD 0 |
| 2529 | `SIN-SUSTRATO` (T-079) | etapa 2c: sys_landlock_restrict_self | landlock_restrict_self Closed FD EBADF |
| 2530 | `SIN-SUSTRATO` (T-196) | etapa 2c: sys_fspick | fspick Bad Dfd EBADF |
| 2531 | `SIN-SUSTRATO` (T-199) | etapa 2c: sys_adjtimex | adjtimex Valid Buffer 0 |
| 2532 | `SIN-SUSTRATO` (T-199) | etapa 2c: sys_adjtimex | adjtimex Null Ptr EFAULT |
| 2533 | `SIN-SUSTRATO` (T-199) | etapa 2c: sys_clock_adjtime | clock_adjtime REALTIME 0 |
| 2534 | `SIN-SUSTRATO` (T-199) | etapa 2c: sys_clock_adjtime | clock_adjtime MONOTONIC 0 |
| 2535 | `SIN-SUSTRATO` (T-199) | etapa 2c: sys_clock_adjtime | clock_adjtime Bad Clock EINVAL |
| 2536 | `SIN-SUSTRATO` (T-199) | etapa 2c: sys_clock_adjtime | clock_adjtime Null Ptr EFAULT |
| 2539 | `SIN-SUSTRATO` (T-202) | etapa 2c: sys_futimesat | futimesat Bad Dirfd EBADF |
| 2540 | `SIN-SUSTRATO` (T-199) | etapa 2c: sys_acct | acct Disable Accounting 0 |
| 2541 | `SIN-SUSTRATO` (T-196) | etapa 2c: sys_fsmount | fsmount Bad FD EBADF |
| 2549 | `SIN-SUSTRATO` (T-201) | etapa 2c: sys_unshare | unshare Bad Flags EINVAL |
| 2592 | `SIN-SUSTRATO` (T-197) | etapa 2c: sys_fanotify_init | fanotify_init Valid FD |
| 2593 | `SIN-SUSTRATO` (T-197) | etapa 2c: sys_fanotify_init | fanotify_init Bad Flags EINVAL |
| 2594 | `SIN-SUSTRATO` (T-197) | etapa 2c: sys_fanotify_mark | fanotify_mark Bad Flags EINVAL |
| 2595 | `SIN-SUSTRATO` (T-197) | etapa 2c: sys_fanotify_mark | fanotify_mark Mask 0 EINVAL |
| 2596 | `SIN-SUSTRATO` (T-197) | etapa 2c: sys_fanotify_mark | fanotify_mark Bad FD EBADF |
| 2597 | `SIN-SUSTRATO` (T-197) | etapa 2c: usa el descriptor de sys_fanotify_init, que ya no se crea: | close fanotify fd 0 |
| 2598 | `SIN-SUSTRATO` (T-202) | etapa 2c: sys_fanotify_mark, sys_userfaultfd | userfaultfd Valid FD |
| 2599 | `SIN-SUSTRATO` (T-202) | etapa 2c: sys_userfaultfd | userfaultfd Bad Flags EINVAL |
| 2613 | `SIN-SUSTRATO` (T-202) | etapa 2c: sys_sendmmsg | sendmmsg Bad sockfd EBADF |
| 2614 | `SIN-SUSTRATO` (T-202) | etapa 2c: sys_sendmmsg | sendmmsg Bad Flags EINVAL |
| 2615 | `SIN-SUSTRATO` (T-202) | etapa 2c: sys_sendmmsg | sendmmsg vlen 0 EINVAL |
| 2625 | `SIN-SUSTRATO` (T-101) | etapa 2c (IPC System V): sys_semtimedop | semtimedop Neg semid EINVAL |
| 2626 | `SIN-SUSTRATO` (T-101) | etapa 2c (IPC System V): sys_semtimedop | semtimedop nsops 0 EINVAL |
| 2627 | `SIN-SUSTRATO` (T-101) | etapa 2c (IPC System V): sys_semtimedop | semtimedop Null sops EFAULT |
| 2628 | `SIN-SUSTRATO` (T-101) | etapa 2c (IPC System V): sys_semtimedop | semtimedop Invalid nsec EINVAL |
| 2634 | `PENDIENTE` | etapa 2c: sys_syslog | syslog Bad Action EINVAL |
| 2635 | `PENDIENTE` | etapa 2c: sys_syslog | syslog Action 2 Neg Len EINVAL |
| 2636 | `PENDIENTE` | etapa 2c: sys_syslog | syslog Action 2 Null EFAULT |
| 2637 | `PENDIENTE` | etapa 2c: sys_syslog | syslog Action 0 Valid 0 |
| 2638 | `SIN-SUSTRATO` (T-202) | etapa 2c: sys_modify_ldt | modify_ldt Bad Func EINVAL |
| 2639 | `SIN-SUSTRATO` (T-202) | etapa 2c: sys_modify_ldt | modify_ldt Null Ptr EFAULT |
| 2643 | `SIN-SUSTRATO` (T-200) | etapa 2c: sys_bpf | bpf Size < 8 EINVAL |
| 2644 | `SIN-SUSTRATO` (T-200) | etapa 2c: sys_bpf | bpf Size > 4096 EINVAL |
| 2645 | `SIN-SUSTRATO` (T-200) | etapa 2c: sys_bpf | bpf Null uattr EFAULT |
| 2646 | `SIN-SUSTRATO` (T-200) | etapa 2c: sys_bpf | bpf Bad Cmd EINVAL |
| 2647 | `SIN-SUSTRATO` (T-200) | etapa 2c: sys_bpf | bpf Valid Cmd Alloc FD |
| 2648 | `SIN-SUSTRATO` (T-200) | etapa 2c: usa el descriptor de sys_bpf, que ya no se crea: | close bpf fd 0 |
| 2649 | `SIN-SUSTRATO` (T-198) | etapa 2c: sys_quotactl_fd | quotactl_fd Bad FD EBADF |
| 2650 | `SIN-SUSTRATO` (T-198) | etapa 2c: sys_quotactl_fd | quotactl_fd, getuid, getgid |
| 2686 | `PENDIENTE` | Época XXXVI: Pruebas 1901 a 1950 (KCMP Comparison, Vmsplice, TimeOfDay, | Python 3 Ring-3 Interpreter: Basic Arithmetic & Variables |
| 2687 | `PENDIENTE` | Época XXXVI: Pruebas 1901 a 1950 (KCMP Comparison, Vmsplice, TimeOfDay, | Python 3 Ring-3 Interpreter: Data Structures & User Functions |
| 2688 | `PENDIENTE` | Época XXXVI: Pruebas 1901 a 1950 (KCMP Comparison, Vmsplice, TimeOfDay, | Python 3 Ring-3 Interpreter: Math Module & Factorials |
| 2689 | `PENDIENTE` | Época XXXVI: Pruebas 1901 a 1950 (KCMP Comparison, Vmsplice, TimeOfDay | ELF64 Dynamic Linker & ldd Inspection |
| 2691 | `PENDIENTE` | Época XXXVI: Pruebas 1901 a 1950 (KCMP Comparison, Vmsplice, TimeOfDay, | ELF64 Dynamic Linker: AMD64 System V Relocations (GLOB_DAT, JUMP_SLOT, RELATIVE) |
| 2699 | `PENDIENTE` | Época XXXVI: Pruebas 1901 a 1950 (KCMP Comparison, Vmsplice, TimeOfDay, | HTTP/1.1 Request Header & Method Parser (GET /index.html) |
| 2701 | `PENDIENTE` | Época XXXVI: Pruebas 1901 a 1950 (KCMP Comparison, Vmsplice, TimeOfDay, | HTTP/1.1 200 OK Response Serialization (RFC 7230) |
| 2702 | `PENDIENTE` | Época XXXVI: Pruebas 1901 a 1950 (KCMP Comparison, Vmsplice, TimeOfDay | HTTP Static Document Root File Serving |
| 2703 | `PENDIENTE` | Época XXXVI: Pruebas 1901 a 1950 (KCMP Comparison, Vmsplice, TimeOfDay, | HTTP REST API Telemetry Endpoint /api/status (JSON) |
| 2712 | `PENDIENTE` | Época XXXVI: Pruebas 1901 a 1950 (KCMP Comparison, Vmsplice, TimeOfDay | HTTPS TLS 1.3 Server Cert & Key Presence |
| 2716 | `PENDIENTE` | Época XXXVI: Pruebas 1901 a 1950 (KCMP Comparison, Vmsplice, TimeOfDay, | Linux Auxiliary Vector (auxv) Inspection & Validation |
| 2717 | `PENDIENTE` | Época XXXVI: Pruebas 1901 a 1950 (KCMP Comparison, Vmsplice, TimeOfDay, | Dynamic ELF PIE (ET_DYN) Format Validation & Load Bias |
| 2718 | `PENDIENTE` | Época XXXVI: Pruebas 1901 a 1950 (KCMP Comparison, Vmsplice, TimeOfDay | glibc no instalada en esta imagen (/lib64/ld-linux-x86-64.so.2 ausente); se verifica tras `pkg deb-a |
| 2726 | `PENDIENTE` | Época XXXVI: Pruebas 1901 a 1950 (KCMP Comparison, Vmsplice, TimeOfDay, | Dynamic ELF GOT/PLT AMD64 Relocation Types |
| 2727 | `PENDIENTE` | Época XXXVI: Pruebas 1901 a 1950 (KCMP Comparison, Vmsplice, TimeOfDay, | Standard C Dynamic Library Symbol Resolution |
| 2736 | `PENDIENTE` | Época LX: Gestión Avanzada de Memoria Virtual | Copy-On-Write (COW) Page Protection Bit (Bit 9) & Fault Handling |
| 2742 | `PENDIENTE` | Época LX: Gestión Avanzada de Memoria Virtual | Hardware No-Execute (NX Bit 63) Enforcement |
| 2743 | `PENDIENTE` | Época LX: Gestión Avanzada de Memoria Virtual | CR0.WP Supervisor Write Protection Integrity Check |
| 2744 | `PENDIENTE` | Época LX: Gestión Avanzada de Memoria Virtual | Page Table Translation Caching & TLB Invalidation (INVLPG) |
| 2748 | `PENDIENTE` | Época LXI: Pila de Red Avanzada | UDP Pseudo-Header & Payload RFC 768 Checksum Verification |
| 2749 | `PENDIENTE` | Época LXI: Pila de Red Avanzada | DHCP Client State Machine (Init, Discovering, Requesting, Bound) |
| 2750 | `PENDIENTE` | Época LXI: Pila de Red Avanzada | DHCP Dynamic Lease Parameters (IP, Netmask, Gateway, DNS) |
| 2766 | `PENDIENTE` | Época LXIII: Entorno de Utilidades POSIX Interactivas y Gran Maestro | Ring-3 Interactive Text Editor (/bin/pvi) |
| 2767 | `PENDIENTE` | Época LXIII: Entorno de Utilidades POSIX Interactivas y Gran Maestro | Ring-3 Terminal Pager less (/bin/less) |
| 2769 | `PENDIENTE` | Época LXIII: Entorno de Utilidades POSIX Interactivas y Gran Maestro | Ring-3 Shell history Command Tracking & Inspection |
| 2770 | `PENDIENTE` | Época LXIII: Entorno de Utilidades POSIX Interactivas y Gran Maestro | PTY Interactive Command Pipeline |
| 2771 | `PENDIENTE` | Época LXIII: Entorno de Utilidades POSIX Interactivas y Gran Maestro | ANSI Terminal Escape Code Rendering & Raw Mode |
| 2790 | `PENDIENTE` | Época LXV: Colas de Mensajes POSIX (mq_*) | POSIX Message Queue Priority Queueing Verification |
| 2800 | `PENDIENTE` | Época LXVI: Bloqueo de Registros POSIX & Archivos Temporales | Advisory Lock Contention Detection |
| 2801 | `PENDIENTE` | Época LXVI: Bloqueo de Registros POSIX & Archivos Temporales | Range-Based Byte Locking (l_start, l_len) |
| 2802 | `PENDIENTE` | Época LXVI: Bloqueo de Registros POSIX & Archivos Temporales | Atomic Temporary File Creation with O_TMPFILE Flag |
| 2803 | `PENDIENTE` | Época LXVI: Bloqueo de Registros POSIX & Archivos Temporales | File Lock Cleanup on Process Descriptor Closure |
| 2804 | `PENDIENTE` | Época LXVI: Bloqueo de Registros POSIX & Archivos Temporales | Multiple Non-Overlapping Byte Range Locks |
| 2808 | `PENDIENTE` | Época LXVII: Subsistema de Notificación inotify | inotify Watch Descriptor Validation (wd >= 1) |
| 2809 | `PENDIENTE` | Época LXVII: Subsistema de Notificación inotify | inotify Event Mask Definition (IN_ACCESS, IN_MODIFY, IN_CREATE, IN_DELETE) |
| 2819 | `PENDIENTE` | Época LXVIII: Sockets UNIX Domain Avanzados (SOCK_SEQPACKET, SCM_RIGHTS) | Structured Message Reception via sys_recvmsg |
| 2820 | `PENDIENTE` | Época LXVIII: Sockets UNIX Domain Avanzados (SOCK_SEQPACKET, SCM_RIGHTS) | Passing File Descriptor across Processes using SCM_RIGHTS |
| 2821 | `PENDIENTE` | Época LXVIII: Sockets UNIX Domain Avanzados (SOCK_SEQPACKET, SCM_RIGHTS) | Extraction of Transmitted File Descriptor in Receiver Process |
| 2823 | `PENDIENTE` | Época LXVIII: Sockets UNIX Domain Avanzados (SOCK_SEQPACKET, SCM_RIGHTS) | Verification of Caller PID and UID Matching in struct ucred |
| 2826 | `PENDIENTE` | Época LXIX: Utilidades de Diagnóstico y Gran Maestro de Estabilidad | Syscall Tracer strace (/bin/strace) |
| 2827 | `PENDIENTE` | Época LXIX: Utilidades de Diagnóstico y Gran Maestro de Estabilidad | Network Tool netstat (/bin/netstat) |
| 2828 | `PENDIENTE` | Época LXIX: Utilidades de Diagnóstico y Gran Maestro de Estabilidad | CPU Reporter lscpu (/bin/lscpu) |
| 2839 | `PENDIENTE` | Época LXX: Preservación de Contexto de Hilos Linux y TLS | schedule_tick Per-Process FS_BASE Preservation |
| 2840 | `PENDIENTE` | Época LXX: Preservación de Contexto de Hilos Linux y TLS | sys_clone CLONE_SETTLS Propagation to Child PCB |
| 2841 | `PENDIENTE` | Época LXX: Preservación de Contexto de Hilos Linux y TLS | AMD64 TLS Segment Register Dereference Model |
| 2842 | `PENDIENTE` | Época LXX: Preservación de Contexto de Hilos Linux y TLS | GCC/Clang Stack Protector Canary Compatibility |
| 2843 | `PENDIENTE` | Época LXX: Preservación de Contexto de Hilos Linux y TLS | Thread-Local Storage Memory Allocation & Teardown |
| 2844 | `PENDIENTE` | Época LXX: Preservación de Contexto de Hilos Linux y TLS | Glibc/Musl TCB Structure Alignment |
| 2853 | `PENDIENTE` | Época LXXI: Conformidad Exacta de la ABI del Kernel Linux | Linux openat O_CLOEXEC Flag Handling |
| 2854 | `PENDIENTE` | Época LXXI: Conformidad Exacta de la ABI del Kernel Linux | Linux Errno Mapping and Standard Error Codes |
| 2866 | `PENDIENTE` | Época LXXIII: Gestor y Descargador de Paquetes de Internet | Internet Download Client /bin/curl |
| 2868 | `PENDIENTE` | Época LXXIII: Gestor y Descargador de Paquetes de Internet | Resolution of Remote Package Hostnames via UDP DNS Port 53 |
| 2869 | `PENDIENTE` | Época LXXIII: Gestor y Descargador de Paquetes de Internet | Network Payload Transfer over Intel e1000 NIC Driver |
| 2870 | `PENDIENTE` | Época LXXIII: Gestor y Descargador de Paquetes de Internet | Secure Package Download Flight Negotiation via TLS 1.3 |
| 2871 | `PENDIENTE` | Época LXXIII: Gestor y Descargador de Paquetes de Internet | Binary Package Integrity Verification on Disk |
| 2872 | `PENDIENTE` | Época LXXIII: Gestor y Descargador de Paquetes de Internet | Dynamic Library Package in /usr/lib/ |
| 2873 | `PENDIENTE` | Época LXXIII: Gestor y Descargador de Paquetes de Internet | Shared Library Discovery via /etc/ld.so.conf |
| 2874 | `PENDIENTE` | Época LXXIII: Gestor y Descargador de Paquetes de Internet | C Compiler Package Dependencies Resolution |
| 2876 | `PENDIENTE` | Época LXXIV: Despliegue del Compilador C Nativo Real en Portix OS | Native C Compiler /bin/portix-cc |
| 2877 | `PENDIENTE` | Época LXXIV: Despliegue del Compilador C Nativo Real en Portix OS | Standard C Source /usr/src/demo.c |
| 2878 | `PENDIENTE` | Época LXXIV: Despliegue del Compilador C Nativo Real en Portix OS | Lexical & AST Analysis of Standard C99 printf and main Entry |
| 2879 | `PENDIENTE` | Época LXXIV: Despliegue del Compilador C Nativo Real en Portix OS | ANSI C Headers in /usr/include/ |
| 2880 | `PENDIENTE` | Época LXXIV: Despliegue del Compilador C Nativo Real en Portix OS | Native ELF64 Machine Code Generation for x86_64 |
| 2881 | `PENDIENTE` | Época LXXIV: Despliegue del Compilador C Nativo Real en Portix OS | Static Linking & Output Binary Creation in /tmp/demo_c_out |
| 2882 | `PENDIENTE` | Época LXXIV: Despliegue del Compilador C Nativo Real en Portix OS | Execution of Compiled Native C Binary Directly from Disk |
| 2883 | `PENDIENTE` | Época LXXIV: Despliegue del Compilador C Nativo Real en Portix OS | C Standard Library libc.a Archive Symbol Resolution |
| 2884 | `PENDIENTE` | Época LXXIV: Despliegue del Compilador C Nativo Real en Portix OS | Native Compiler Alias /bin/gcc |
| 2887 | `PENDIENTE` | Época LXXV: Autohospedaje y Gran Maestro de Compatibilidad Linux | Standard User Project via cargo run |
| 2888 | `PENDIENTE` | Época LXXV: Autohospedaje y Gran Maestro de Compatibilidad Linux | Optimized Release Compilation via cargo release |
| 2890 | `PENDIENTE` | Época LXXV: Autohospedaje y Gran Maestro de Compatibilidad Linux | Direct Execution of User-Compiled Binaries on FAT32 Filesystem |
| 2896 | `PENDIENTE` | Época LXXVI: Motor de Construcción Make (/bin/make) | Makefile Syntax & Targets |
| 2897 | `PENDIENTE` | Época LXXVI: Motor de Construcción Make (/bin/make) | Makefile Variable Assignment and Recursive Expansion |
| 2898 | `PENDIENTE` | Época LXXVI: Motor de Construcción Make (/bin/make) | Makefile Special Automatic Variables ($@, $<, $^) |
| 2900 | `PENDIENTE` | Época LXXVI: Motor de Construcción Make (/bin/make) | Out-of-Date Target Detection & Reconstruction Logic |
| 2901 | `PENDIENTE` | Época LXXVI: Motor de Construcción Make (/bin/make) | Make Dry-Run Execution (-n / --dry-run) |
| 2902 | `PENDIENTE` | Época LXXVI: Motor de Construcción Make (/bin/make) | Make Unconditional Rebuild (-B / --always-make) |
| 2903 | `PENDIENTE` | Época LXXVI: Motor de Construcción Make (/bin/make) | Custom Makefile Specification via -f Flag |
| 2904 | `PENDIENTE` | Época LXXVI: Motor de Construcción Make (/bin/make) | Directory Change Execution via -C Flag |
| 2906 | `PENDIENTE` | Época LXXVII: Archivador Unix y Bibliotecas Estáticas (/bin/ar) | Unix Archive Header Magic (!<arch>\n) Validation |
| 2907 | `PENDIENTE` | Época LXXVII: Archivador Unix y Bibliotecas Estáticas (/bin/ar) | 60-Byte Member Header Struct Encoding |
| 2908 | `PENDIENTE` | Época LXXVII: Archivador Unix y Bibliotecas Estáticas (/bin/ar) | Archive Creation (ar rcs) |
| 2909 | `PENDIENTE` | Época LXXVII: Archivador Unix y Bibliotecas Estáticas (/bin/ar) | Table of Contents Inspection (ar t) |
| 2910 | `PENDIENTE` | Época LXXVII: Archivador Unix y Bibliotecas Estáticas (/bin/ar) | Member Extraction to Filesystem (ar x) |
| 2911 | `PENDIENTE` | Época LXXVII: Archivador Unix y Bibliotecas Estáticas (/bin/ar) | Member Deletion from Archive (ar d) |
| 2912 | `PENDIENTE` | Época LXXVII: Archivador Unix y Bibliotecas Estáticas (/bin/ar) | 2-Byte Alignment and Padding Rules for Odd-Sized Objects |
| 2913 | `PENDIENTE` | Época LXXVII: Archivador Unix y Bibliotecas Estáticas (/bin/ar) | Static Library Compatibility with gcc/ld-portix |
| 2914 | `PENDIENTE` | Época LXXVII: Archivador Unix y Bibliotecas Estáticas (/bin/ar) | Archive Modification Timestamp Preservation |
| 2916 | `PENDIENTE` | Época LXXVIII: Copy-On-Write (COW) y Optimización de Memoria en fork() | Page Table Duplication Optimization for User Address Spaces |
| 2917 | `PENDIENTE` | Época LXXVIII: Copy-On-Write (COW) y Optimización de Memoria en fork() | Shared Read-Only Page Mapping Across Process Boundaries |
| 2918 | `PENDIENTE` | Época LXXVIII: Copy-On-Write (COW) y Optimización de Memoria en fork() | Write Protection Enforcement on Shared Text Pages |
| 2920 | `PENDIENTE` | Época LXXVIII: Copy-On-Write (COW) y Optimización de Memoria en fork() | Stack Frame Safety in fork() |
| 2922 | `PENDIENTE` | Época LXXVIII: Copy-On-Write (COW) y Optimización de Memoria en fork() | COW Page Allocation Metrics Telemetry Query |
| 2923 | `PENDIENTE` | Época LXXVIII: Copy-On-Write (COW) y Optimización de Memoria en fork() | Multi-Process Memory Footprint Reduction Validation |
| 2927 | `PENDIENTE` | Época LXXIX: Intérprete Shell Avanzado y Pipelines Multi-Comando (sh) | Stderr Output Redirection to File (2> error.log) |
| 2928 | `PENDIENTE` | Época LXXIX: Intérprete Shell Avanzado y Pipelines Multi-Comando (sh) | Combined Stderr-to-Stdout Redirection (2>&1) |
| 2929 | `PENDIENTE` | Época LXXIX: Intérprete Shell Avanzado y Pipelines Multi-Comando (sh) | File Append Redirection Operator (>>) |
| 2930 | `PENDIENTE` | Época LXXIX: Intérprete Shell Avanzado y Pipelines Multi-Comando (sh) | Conditional Logical AND Execution (cmd1 && cmd2) |
| 2931 | `PENDIENTE` | Época LXXIX: Intérprete Shell Avanzado y Pipelines Multi-Comando (sh) | Conditional Logical OR Fallback Execution (cmd1 \|\| cmd2) |
| 2932 | `PENDIENTE` | Época LXXIX: Intérprete Shell Avanzado y Pipelines Multi-Comando (sh) | Shell Exit Status Variable ($?) Propagation |
| 2933 | `PENDIENTE` | Época LXXIX: Intérprete Shell Avanzado y Pipelines Multi-Comando (sh) | Non-Interactive Shell Script File Execution (sh script.sh) |
| 2937 | `PENDIENTE` | Época LXXX: Gestor de Paquetes Portix y Repositorios Remotos (/bin/pkg) | Core Toolchain Package Manifest Query (gcc, make, binutils) |
| 2938 | `PENDIENTE` | Época LXXX: Gestor de Paquetes Portix y Repositorios Remotos (/bin/pkg) | Package Installation Registry in installed.db |
| 2939 | `PENDIENTE` | Época LXXX: Gestor de Paquetes Portix y Repositorios Remotos (/bin/pkg) | Package Metadata and Dependency Inspection (pkg info) |
| 2940 | `PENDIENTE` | Época LXXX: Gestor de Paquetes Portix y Repositorios Remotos (/bin/pkg) | Package Repository Search Subsystem (pkg search) |
| 2941 | `PENDIENTE` | Época LXXX: Gestor de Paquetes Portix y Repositorios Remotos (/bin/pkg) | Package File Cleanup and De-registration (pkg remove) |
| 2942 | `PENDIENTE` | Época LXXX: Gestor de Paquetes Portix y Repositorios Remotos (/bin/pkg) | Remote Index Synchronization Protocol (pkg update) |
| 2943 | `PENDIENTE` | Época LXXX: Gestor de Paquetes Portix y Repositorios Remotos (/bin/pkg) | SHA256 Cryptographic Checksum Validation for Tarballs |
| 2944 | `PENDIENTE` | Época LXXX: Gestor de Paquetes Portix y Repositorios Remotos (/bin/pkg) | Automated Toolchain Dependency Resolution |
| 2946 | `PENDIENTE` | Época LXXXI: Entorno de Escritorio y Suite Integral de Auto-Hospedaje | In-OS Make Compilation |
| 2947 | `PENDIENTE` | Época LXXXI: Entorno de Escritorio y Suite Integral de Auto-Hospedaje | Archive Library Creation (ar) |
| 2948 | `PENDIENTE` | Época LXXXI: Entorno de Escritorio y Suite Integral de Auto-Hospedaje | Direct Execution of Make-Generated ELF64 Binary (/tmp/demo_app) |
| 2949 | `PENDIENTE` | Época LXXXI: Entorno de Escritorio y Suite Integral de Auto-Hospedaje | Cargo In-OS Build & Exec |
| 2956 | `PENDIENTE` | Épocas LXXXII a LXXXVII (Tests 2956-3015) | Git Repository Init (.git) |
| 2957 | `PENDIENTE` | Época LXXXI: Entorno de Escritorio y Suite Integral de Auto-Hospedaje | Git Status Clean Detection & HEAD Parsing |
| 2958 | `PENDIENTE` | Época LXXXI: Entorno de Escritorio y Suite Integral de Auto-Hospedaje | Git SHA-1 Hashing & Blob Object Creation |
| 2959 | `PENDIENTE` | Época LXXXI: Entorno de Escritorio y Suite Integral de Auto-Hospedaje | Git Staging Index Addition (git add) |
| 2960 | `PENDIENTE` | Época LXXXI: Entorno de Escritorio y Suite Integral de Auto-Hospedaje | Git Tree & Commit Object Generation (git commit) |
| 2961 | `PENDIENTE` | Época LXXXI: Entorno de Escritorio y Suite Integral de Auto-Hospedaje | Git Commit Log History Traversal (git log) |
| 2962 | `PENDIENTE` | Época LXXXI: Entorno de Escritorio y Suite Integral de Auto-Hospedaje | Git Branch Creation & Switching (git branch & checkout) |
| 2963 | `PENDIENTE` | Época LXXXI: Entorno de Escritorio y Suite Integral de Auto-Hospedaje | Git Working Tree Diff Calculation (git diff) |
| 2964 | `PENDIENTE` | Época LXXXI: Entorno de Escritorio y Suite Integral de Auto-Hospedaje | Git Version Query & Metadata Verification |
| 2978 | `PENDIENTE` | Época LXXXI: Entorno de Escritorio y Suite Integral de Auto-Hospedaje | Mount Point Path Resolution & Routing in VFS |
| 2979 | `PENDIENTE` | Épocas LXXXII a LXXXVII (Tests 2956-3015) | File Creation on Mounted Point |
| 2981 | `PENDIENTE` | Época LXXXI: Entorno de Escritorio y Suite Integral de Auto-Hospedaje | Post-Unmount Path Cleanup & Target Restoration |
| 2983 | `PENDIENTE` | Épocas LXXXII a LXXXVII (Tests 2956-3015) | Mount Table Iteration (/proc/mounts) |
| 2993 | `PENDIENTE` | Épocas LXXXII a LXXXVII (Tests 2956-3015) | Target Preservation after Removal |
| 2997 | `PENDIENTE` | Época LXXXI: Entorno de Escritorio y Suite Integral de Auto-Hospedaje | Well-Known Port 23 Binding & Listening |
| 2998 | `PENDIENTE` | Época LXXXI: Entorno de Escritorio y Suite Integral de Auto-Hospedaje | Telnet Protocol IAC Option Frames (RFC 854) |
| 2999 | `PENDIENTE` | Época LXXXI: Entorno de Escritorio y Suite Integral de Auto-Hospedaje | IAC WILL ECHO & SUPPRESS_GO_AHEAD Handshake |
| 3000 | `PENDIENTE` | Épocas LXXXII a LXXXVII (Tests 2956-3015) | User Auth against /etc/passwd |
| 3001 | `PENDIENTE` | Épocas LXXXII a LXXXVII (Tests 2956-3015) | PTY Master/Slave Allocation |
| 3002 | `PENDIENTE` | Épocas LXXXII a LXXXVII (Tests 2956-3015) | Remote Shell Session Spawning |
| 3007 | `PENDIENTE` | Épocas LXXXII a LXXXVII (Tests 2956-3015) | In-OS Debugger Execution (dbg) |
| 3026 | `PENDIENTE` | Época LXXXI: Entorno de Escritorio y Suite Integral de Auto-Hospedaje | Master Boot Record (MBR) 512-Byte Sector Layout |
| 3027 | `PENDIENTE` | Época LXXXI: Entorno de Escritorio y Suite Integral de Auto-Hospedaje | MBR Partition Signature Verification (0x55, 0xAA) |
| 3028 | `PENDIENTE` | Época LXXXI: Entorno de Escritorio y Suite Integral de Auto-Hospedaje | MBR 4-Entry Partition Table Offset (0x1BE) |
| 3029 | `PENDIENTE` | Época LXXXI: Entorno de Escritorio y Suite Integral de Auto-Hospedaje | Partition Type Identifiers (0x83 Linux, 0x0B FAT32) |
| 3030 | `PENDIENTE` | Época LXXXI: Entorno de Escritorio y Suite Integral de Auto-Hospedaje | Protective MBR Detection (0xEE Type Byte) |
| 3031 | `PENDIENTE` | Época LXXXI: Entorno de Escritorio y Suite Integral de Auto-Hospedaje | GUID Partition Table (GPT) "EFI PART" Signature |
| 3032 | `PENDIENTE` | Épocas LXXXII a LXXXVII (Tests 2956-3015) | Fdisk Binary Identity & Version |
| 3033 | `PENDIENTE` | Época LXXXI: Entorno de Escritorio y Suite Integral de Auto-Hospedaje | Fdisk Non-Destructive Partition Query (-l) |
| 3034 | `PENDIENTE` | Época LXXXI: Entorno de Escritorio y Suite Integral de Auto-Hospedaje | Logical vs Physical Sector Geometry (512B) |
| 3036 | `PENDIENTE` | Época LXXXI: Entorno de Escritorio y Suite Integral de Auto-Hospedaje | FAT32 Volume Boot Record (VBR) Jump Code (0xEB, 0x58, 0x90) |
| 3037 | `PENDIENTE` | Época LXXXI: Entorno de Escritorio y Suite Integral de Auto-Hospedaje | BIOS Parameter Block (BPB) Sector Size & Cluster Ratio |
| 3038 | `PENDIENTE` | Época LXXXI: Entorno de Escritorio y Suite Integral de Auto-Hospedaje | FAT32 Reserved Sectors Count (32 Sectors) |
| 3039 | `PENDIENTE` | Época LXXXI: Entorno de Escritorio y Suite Integral de Auto-Hospedaje | FAT32 Dual Allocation Tables (NUM_FATS = 2) |
| 3040 | `PENDIENTE` | Época LXXXI: Entorno de Escritorio y Suite Integral de Auto-Hospedaje | FAT32 Root Cluster Pointer (Cluster 2) |
| 3041 | `PENDIENTE` | Época LXXXI: Entorno de Escritorio y Suite Integral de Auto-Hospedaje | FAT32 FSInfo Sector Struct & Signatures |
| 3042 | `PENDIENTE` | Época LXXXI: Entorno de Escritorio y Suite Integral de Auto-Hospedaje | FAT32 Volume Label Serialization (11 Bytes) |
| 3043 | `PENDIENTE` | Épocas LXXXII a LXXXVII (Tests 2956-3015) | Mkfs.fat Binary Identity |
| 3044 | `PENDIENTE` | Época LXXXI: Entorno de Escritorio y Suite Integral de Auto-Hospedaje | Mkfs.fat File Image Formatting Execution |
| 3046 | `PENDIENTE` | Época LXXXI: Entorno de Escritorio y Suite Integral de Auto-Hospedaje | Ext2 Superblock Offset & Size (Offset 1024, 1024 Bytes) |
| 3047 | `PENDIENTE` | Época LXXXI: Entorno de Escritorio y Suite Integral de Auto-Hospedaje | Ext2 Magic Number Verification (0xEF53) |
| 3048 | `PENDIENTE` | Época LXXXI: Entorno de Escritorio y Suite Integral de Auto-Hospedaje | Ext2 Total Inodes & Total Blocks Alignment |
| 3049 | `PENDIENTE` | Época LXXXI: Entorno de Escritorio y Suite Integral de Auto-Hospedaje | Ext2 Block Size Calculation (1024 Bytes / 1KB) |
| 3050 | `PENDIENTE` | Época LXXXI: Entorno de Escritorio y Suite Integral de Auto-Hospedaje | Ext2 Filesystem State (EXT2_VALID_FS = 1) |
| 3051 | `PENDIENTE` | Época LXXXI: Entorno de Escritorio y Suite Integral de Auto-Hospedaje | Ext2 Block Group Descriptors Accounting |
| 3052 | `PENDIENTE` | Época LXXXI: Entorno de Escritorio y Suite Integral de Auto-Hospedaje | Ext2 Root Inode (Inode 2) Special Allocation |
| 3053 | `PENDIENTE` | Épocas LXXXII a LXXXVII (Tests 2956-3015) | Mkfs.ext2 Binary Identity |
| 3054 | `PENDIENTE` | Época LXXXI: Entorno de Escritorio y Suite Integral de Auto-Hospedaje | Mkfs.ext2 Image Creation & Superblock Writing |
| 3056 | `PENDIENTE` | Épocas LXXXII a LXXXVII (Tests 2956-3015) | Fsck Binary Identity & Version |
| 3057 | `PENDIENTE` | Época LXXXI: Entorno de Escritorio y Suite Integral de Auto-Hospedaje | Fsck FAT32 Boot Sector Validation Pass |
| 3058 | `PENDIENTE` | Época LXXXI: Entorno de Escritorio y Suite Integral de Auto-Hospedaje | Fsck FAT1 & FAT2 Mirror Consistency Audit |
| 3059 | `PENDIENTE` | Época LXXXI: Entorno de Escritorio y Suite Integral de Auto-Hospedaje | Fsck Root Directory Cluster Chain Integrity |
| 3060 | `PENDIENTE` | Época LXXXI: Entorno de Escritorio y Suite Integral de Auto-Hospedaje | Fsck Ext2 Magic 0xEF53 Inode Verification Pass |
| 3061 | `PENDIENTE` | Época LXXXI: Entorno de Escritorio y Suite Integral de Auto-Hospedaje | Fsck Block & Inode Bitmap Checksum Pass |
| 3062 | `PENDIENTE` | Época LXXXI: Entorno de Escritorio y Suite Integral de Auto-Hospedaje | Fsck Read-Only Non-Destructive Inspection (-n) |
| 3063 | `PENDIENTE` | Época LXXXI: Entorno de Escritorio y Suite Integral de Auto-Hospedaje | Fsck Automatic Repair Clean Exit (-y) |
| 3064 | `PENDIENTE` | Épocas LXXXII a LXXXVII (Tests 2956-3015) | Fsck Alias Compatibility |
| 3066 | `PENDIENTE` | Época LXXXI: Entorno de Escritorio y Suite Integral de Auto-Hospedaje | closed-loop formatting pipeline (mkfs -> mount -> file) |
| 3069 | `PENDIENTE` | Época LXXXI: Entorno de Escritorio y Suite Integral de Auto-Hospedaje | Disk Partition Table & Filesystem Type Discovery |
| 3077 | `PENDIENTE` | Época LXXXI: Entorno de Escritorio y Suite Integral de Auto-Hospedaje | PDP ARGB32 Color Layout & Byte Order |
| 3078 | `PENDIENTE` | Época LXXXI: Entorno de Escritorio y Suite Integral de Auto-Hospedaje | PDP Shared Buffer (SHM) Key Exchange (/tmp/wm/client.win) |
| 3080 | `PENDIENTE` | Época LXXXI: Entorno de Escritorio y Suite Integral de Auto-Hospedaje | PDP Damage Rect Tracking & Incremental Updates |
| 3082 | `PENDIENTE` | Época LXXXI: Entorno de Escritorio y Suite Integral de Auto-Hospedaje | PDP Bidirectional Event Multiplexing (Pointer & Keyboard) |
| 3086 | `PENDIENTE` | Época LXXXI: Entorno de Escritorio y Suite Integral de Auto-Hospedaje | Text Glyph Bounding Box Accounting |
| 3088 | `PENDIENTE` | Época LXXXI: Entorno de Escritorio y Suite Integral de Auto-Hospedaje | Dynamic Word Wrap & Line Breaking Prevention |
| 3089 | `PENDIENTE` | Época LXXXI: Entorno de Escritorio y Suite Integral de Auto-Hospedaje | Multi-Layer Alpha Compositing (32-bit ARGB) |
| 3090 | `PENDIENTE` | Época LXXXI: Entorno de Escritorio y Suite Integral de Auto-Hospedaje | Drop Shadow Rendering without Degradation |
| 3092 | `PENDIENTE` | Época LXXXI: Entorno de Escritorio y Suite Integral de Auto-Hospedaje | Window Titlebar Gradient Blending |
| 3096 | `PENDIENTE` | Época LXXXI: Entorno de Escritorio y Suite Integral de Auto-Hospedaje | Window Client Area vs Non-Client Geometry |
| 3097 | `PENDIENTE` | Época LXXXI: Entorno de Escritorio y Suite Integral de Auto-Hospedaje | Hit-Testing Titlebar Drag Area |
| 3098 | `PENDIENTE` | Época LXXXI: Entorno de Escritorio y Suite Integral de Auto-Hospedaje | Window Close [X] Button Boundary Hit Test |
| 3099 | `PENDIENTE` | Época LXXXI: Entorno de Escritorio y Suite Integral de Auto-Hospedaje | Window Maximize [+] & Minimize [-] Hit Test |
| 3100 | `PENDIENTE` | Época LXXXI: Entorno de Escritorio y Suite Integral de Auto-Hospedaje | Dock Boundary Collision & Screen Margin Restraints |
| 3101 | `PENDIENTE` | Época LXXXI: Entorno de Escritorio y Suite Integral de Auto-Hospedaje | Z-Order Elevation on Window Click |
| 3102 | `PENDIENTE` | Época LXXXI: Entorno de Escritorio y Suite Integral de Auto-Hospedaje | Focus Switching & Active Titlebar State |
| 3103 | `PENDIENTE` | Época LXXXI: Entorno de Escritorio y Suite Integral de Auto-Hospedaje | Context Menu Sub-Item Coordinate Mapping |
| 3104 | `PENDIENTE` | Época LXXXI: Entorno de Escritorio y Suite Integral de Auto-Hospedaje | Start Menu Hit Boundary & Auto-Dismiss |
| 3106 | `PENDIENTE` | Época LXXXI: Entorno de Escritorio y Suite Integral de Auto-Hospedaje | Terminal Ring Buffer Geometry (History Tail Calculation) |
| 3108 | `PENDIENTE` | Época LXXXI: Entorno de Escritorio y Suite Integral de Auto-Hospedaje | Non-Destructive 2px Vertical Cursor Inversion |
| 3112 | `PENDIENTE` | Época LXXXI: Entorno de Escritorio y Suite Integral de Auto-Hospedaje | Input Buffer Line Editing & Backspace Handling |
| 3140 | `PENDIENTE` | Épocas XCIV a XCIX (Tests 3076-3135) | sockaddr_un Path Resolution |
| 3156 | `PENDIENTE` | Épocas XCIV a XCIX (Tests 3076-3135) | PCM Audio Node (/dev/dsp) |
| 3159 | `SIN-SUSTRATO` (T-184) | Época LXXXI: Entorno de Escritorio y Suite Integral de Auto-Hospedaje | Circular DMA Buffer for Glitch-Free Playback |
| 3162 | `PENDIENTE` | Época LXXXI: Entorno de Escritorio y Suite Integral de Auto-Hospedaje | Audio Ioctls (SNDCTL_DSP_SPEED, SNDCTL_DSP_CHANNELS) |
| 3166 | `PENDIENTE` | Época LXXXI: Entorno de Escritorio y Suite Integral de Auto-Hospedaje | DNS Packet Framing (RFC 1035 header, question, answer) |
| 3167 | `PENDIENTE` | Épocas XCIV a XCIX (Tests 3076-3135) | /etc/resolv.conf Nameservers |
| 3169 | `PENDIENTE` | Época LXXXI: Entorno de Escritorio y Suite Integral de Auto-Hospedaje | TCP Sliding Window & Advertised Window Flow Control |
| 3170 | `PENDIENTE` | Época LXXXI: Entorno de Escritorio y Suite Integral de Auto-Hospedaje | TCP Exponential Backoff Retransmission Timer |
| 3171 | `PENDIENTE` | Época LXXXI: Entorno de Escritorio y Suite Integral de Auto-Hospedaje | HTTP 1.1 Keep-Alive Connection Reuse |
| 3181 | `PENDIENTE` | Época LXXXI: Entorno de Escritorio y Suite Integral de Auto-Hospedaje | Clean Graphic-to-Text Console Mode Switching |
| 3182 | `PENDIENTE` | Época LXXXI: Entorno de Escritorio y Suite Integral de Auto-Hospedaje | Zero Memory Leak Across 10,000 Process Spawn/Exit Cycles |
| 3183 | `PENDIENTE` | Época LXXXI: Entorno de Escritorio y Suite Integral de Auto-Hospedaje | Segmentation Fault Recovery & Kernel Resilience |
| 3187 | `PENDIENTE` | Época LXXXI: Entorno de Escritorio y Suite Integral de Auto-Hospedaje | dynamic package registration via /var/pkg/installed.db verified |
| 3189 | `PENDIENTE` | Época LXXXI: Entorno de Escritorio y Suite Integral de Auto-Hospedaje | sha256 cryptographic package integrity validation verified |
| 3192 | `PENDIENTE` | Época LXXXI: Entorno de Escritorio y Suite Integral de Auto-Hospedaje | dynamic symlink resolution for package binaries in /bin/ verified |
| 3193 | `PENDIENTE` | Época LXXXI: Entorno de Escritorio y Suite Integral de Auto-Hospedaje | atomic package upgrade and transaction rollback state verified |
| 3196 | `PENDIENTE` | Época LXXXI: Entorno de Escritorio y Suite Integral de Auto-Hospedaje | non-blocking http get request dispatch via userspace curl verified |
| 3198 | `PENDIENTE` | Época LXXXI: Entorno de Escritorio y Suite Integral de Auto-Hospedaje | tls 1.3 frame serialization (rfc 8446 chacha20-poly1305) verified |
| 3199 | `PENDIENTE` | Época LXXXI: Entorno de Escritorio y Suite Integral de Auto-Hospedaje | payload streaming directly into vfs destination file verified |
| 3200 | `PENDIENTE` | Época LXXXI: Entorno de Escritorio y Suite Integral de Auto-Hospedaje | http 1.1 keep-alive connection reuse across package fetches verified |
| 3201 | `PENDIENTE` | Época LXXXI: Entorno de Escritorio y Suite Integral de Auto-Hospedaje | byte-range download resumption header (bytes=0- / 206 partial) verified |
| 3202 | `PENDIENTE` | Época LXXXI: Entorno de Escritorio y Suite Integral de Auto-Hospedaje | mime-type binary verification (application/octet-stream) verified |
| 3203 | `PENDIENTE` | Época LXXXI: Entorno de Escritorio y Suite Integral de Auto-Hospedaje | dns caching with ttl expiry and fast resolver fallback verified |
| 3204 | `PENDIENTE` | Época LXXXI: Entorno de Escritorio y Suite Integral de Auto-Hospedaje | user-agent rfc header compliance (portix-curl/1.0 x86_64 rust) verified |
| 3206 | `PENDIENTE` | Época LXXXI: Entorno de Escritorio y Suite Integral de Auto-Hospedaje | on-demand c/c++ toolchain unpacking and elf execution permission verified |
| 3207 | `PENDIENTE` | Época LXXXI: Entorno de Escritorio y Suite Integral de Auto-Hospedaje | clang/gcc compatibility engine argument parsing (-v, -o, -c) verified |
| 3209 | `PENDIENTE` | Época LXXXI: Entorno de Escritorio y Suite Integral de Auto-Hospedaje | cargo project manifest parsing (Cargo.toml [package] [dependencies]) verified |
| 3210 | `PENDIENTE` | Época LXXXI: Entorno de Escritorio y Suite Integral de Auto-Hospedaje | dynamic compiler invocation via sys_execve from shell verified |
| 3211 | `PENDIENTE` | Época LXXXI: Entorno de Escritorio y Suite Integral de Auto-Hospedaje | relocatable compiler search prefix (/usr/bin, /usr/lib) verified |
| 3212 | `PENDIENTE` | Época LXXXI: Entorno de Escritorio y Suite Integral de Auto-Hospedaje | standard c library header inclusion paths (/usr/include) verified |
| 3213 | `PENDIENTE` | Época LXXXI: Entorno de Escritorio y Suite Integral de Auto-Hospedaje | static library linking (libc.a, libportix.a) with zero missing symbols verified |
| 3214 | `PENDIENTE` | Época LXXXI: Entorno de Escritorio y Suite Integral de Auto-Hospedaje | out-of-tree userland project compilation and immediate execution verified |
| 3218 | `PENDIENTE` | Época LXXXI: Entorno de Escritorio y Suite Integral de Auto-Hospedaje | precise window border collision detection and dragging constraint verified |
| 3220 | `PENDIENTE` | Época LXXXI: Entorno de Escritorio y Suite Integral de Auto-Hospedaje | pdp (portix display protocol) ipc message passing between wm and clients verified |
| 3221 | `PENDIENTE` | Época LXXXI: Entorno de Escritorio y Suite Integral de Auto-Hospedaje | multi-window z-order depth sorting and focus management verified |
| 3226 | `PENDIENTE` | Época LXXXI: Entorno de Escritorio y Suite Integral de Auto-Hospedaje | unified portixbootinfo structure contract between bios and uefi verified |
| 3227 | `PENDIENTE` | Época LXXXI: Entorno de Escritorio y Suite Integral de Auto-Hospedaje | contiguous block i/o disk sector reading for kernel.bin verified |
| 3228 | `PENDIENTE` | Época LXXXI: Entorno de Escritorio y Suite Integral de Auto-Hospedaje | clean 8gb identity page table initialization in uefi loader verified |
| 3229 | `PENDIENTE` | Época LXXXI: Entorno de Escritorio y Suite Integral de Auto-Hospedaje | exitbootservices memory map transition and runtime reclamation verified |
| 3230 | `PENDIENTE` | Época LXXXI: Entorno de Escritorio y Suite Integral de Auto-Hospedaje | acpi rsdp / xsdt table discovery across firmware types verified |
| 3231 | `PENDIENTE` | Época LXXXI: Entorno de Escritorio y Suite Integral de Auto-Hospedaje | dual gpt and mbr partition scheme coexistence and esp detection verified |
| 3232 | `PENDIENTE` | Época LXXXI: Entorno de Escritorio y Suite Integral de Auto-Hospedaje | linear framebuffer detection via gop and vbe interfaces verified |
| 3249 | `PENDIENTE` | Época LXXXI: Entorno de Escritorio y Suite Integral de Auto-Hospedaje | s5 software poweroff acpi shutdown sequence via pm1a control port verified |
| 3250 | `PENDIENTE` | Época LXXXI: Entorno de Escritorio y Suite Integral de Auto-Hospedaje | real-time clock (rtc) cmos alarm interrupts and periodic ticks verified |
| 3257 | `PENDIENTE` | Época LXXXI: Entorno de Escritorio y Suite Integral de Auto-Hospedaje | fat mirroring consistency check between fat1 and fat2 verified |
| 3258 | `PENDIENTE` | Época LXXXI: Entorno de Escritorio y Suite Integral de Auto-Hospedaje | lfn (long file name) directory entry checksum verification verified |
| 3259 | `PENDIENTE` | Época LXXXI: Entorno de Escritorio y Suite Integral de Auto-Hospedaje | ext2 superblock revision 1 inode allocation bitmap integrity verified |
| 3260 | `PENDIENTE` | Época LXXXI: Entorno de Escritorio y Suite Integral de Auto-Hospedaje | dirty buffer cache flushing on sys_sync syscall verified |
| 3262 | `PENDIENTE` | Época LXXXI: Entorno de Escritorio y Suite Integral de Auto-Hospedaje | file truncation with cluster deallocation accounting verified |
| 3263 | `PENDIENTE` | Época LXXXI: Entorno de Escritorio y Suite Integral de Auto-Hospedaje | sparse file hole punching and non-allocated cluster reads verified |
| 3266 | `PENDIENTE` | Época LXXXI: Entorno de Escritorio y Suite Integral de Auto-Hospedaje | process capability sets (cap_sys_admin, cap_net_raw) enforcement verified |
| 3267 | `PENDIENTE` | Época LXXXI: Entorno de Escritorio y Suite Integral de Auto-Hospedaje | chroot jail filesystem path isolation and escape prevention verified |
| 3268 | `PENDIENTE` | Época LXXXI: Entorno de Escritorio y Suite Integral de Auto-Hospedaje | strict file permission bit enforcement (0755, 0644, 0600) verified |
| 3269 | `PENDIENTE` | Época LXXXI: Entorno de Escritorio y Suite Integral de Auto-Hospedaje | user and group credential switching (setuid, setgid, seteuid) verified |
| 3270 | `SIN-SUSTRATO` (T-079) | Época LXXXI: Entorno de Escritorio y Suite Integral de Auto-Hospedaje | seccomp-style syscall filtering table and bpf filter validation verified |
| 3271 | `PENDIENTE` | Época LXXXI: Entorno de Escritorio y Suite Integral de Auto-Hospedaje | w^x (write xor execute) memory page permission enforcement verified |
| 3286 | `PENDIENTE` | Época LXXXI: Entorno de Escritorio y Suite Integral de Auto-Hospedaje | ahci sata hba controller probe & pci capability identification verified |
| 3287 | `PENDIENTE` | Época LXXXI: Entorno de Escritorio y Suite Integral de Auto-Hospedaje | ahci generic host control (ghc) & abar mmio memory register mapping verified |
| 3288 | `PENDIENTE` | Época LXXXI: Entorno de Escritorio y Suite Integral de Auto-Hospedaje | ahci enable (ghc.ae = 1) & hba reset (ghc.hr = 1) handshake verified |
| 3289 | `PENDIENTE` | Época LXXXI: Entorno de Escritorio y Suite Integral de Auto-Hospedaje | frame information structure (fis) command h2d (0x27) construction verified |
| 3290 | `PENDIENTE` | Época LXXXI: Entorno de Escritorio y Suite Integral de Auto-Hospedaje | physical region descriptor table (prdt) 64-bit dma descriptor allocation verified |
| 3291 | `PENDIENTE` | Época LXXXI: Entorno de Escritorio y Suite Integral de Auto-Hospedaje | ahci command list header 32-slot command issue & completion tracking verified |
| 3292 | `PENDIENTE` | Época LXXXI: Entorno de Escritorio y Suite Integral de Auto-Hospedaje | sata identify device (0xec) data buffer parsing verified |
| 3293 | `PENDIENTE` | Época LXXXI: Entorno de Escritorio y Suite Integral de Auto-Hospedaje | sata read dma ext (0x25) 48-bit lba high-speed block reading verified |
| 3294 | `PENDIENTE` | Época LXXXI: Entorno de Escritorio y Suite Integral de Auto-Hospedaje | sata write dma ext (0x35) block commit & fis d2h acknowledge verified |
| 3296 | `PENDIENTE` | Época LXXXI: Entorno de Escritorio y Suite Integral de Auto-Hospedaje | nvme pcie express controller detection (class 0x01, subclass 0x08) verified |
| 3297 | `PENDIENTE` | Época LXXXI: Entorno de Escritorio y Suite Integral de Auto-Hospedaje | nvme mmio register layout (cap, vs, cc, csts, aqa, asq, acq) verified |
| 3298 | `PENDIENTE` | Época LXXXI: Entorno de Escritorio y Suite Integral de Auto-Hospedaje | nvme admin submission queue & admin completion queue setup verified |
| 3299 | `PENDIENTE` | Época LXXXI: Entorno de Escritorio y Suite Integral de Auto-Hospedaje | nvme doorbell register stride & submission tracking verified |
| 3300 | `PENDIENTE` | Época LXXXI: Entorno de Escritorio y Suite Integral de Auto-Hospedaje | nvme identify controller (0x06) command execution & capability parse verified |
| 3301 | `PENDIENTE` | Época LXXXI: Entorno de Escritorio y Suite Integral de Auto-Hospedaje | nvme i/o queue pair creation (create i/o cq & create i/o sq) verified |
| 3302 | `PENDIENTE` | Época LXXXI: Entorno de Escritorio y Suite Integral de Auto-Hospedaje | nvme block read command with physical region page (prp1/prp2) verified |
| 3303 | `PENDIENTE` | Época LXXXI: Entorno de Escritorio y Suite Integral de Auto-Hospedaje | nvme block write command with completion queue phase tag verified |
| 3304 | `PENDIENTE` | Época LXXXI: Entorno de Escritorio y Suite Integral de Auto-Hospedaje | nvme namespace (nsid 1) lba formatting (512b / 4096b block size) verified |
| 3306 | `PENDIENTE` | Época LXXXI: Entorno de Escritorio y Suite Integral de Auto-Hospedaje | ipv6 40-byte fixed header validation (version 6, hop limit, flow label) verified |
| 3307 | `PENDIENTE` | Época LXXXI: Entorno de Escritorio y Suite Integral de Auto-Hospedaje | ipv6 128-bit address manipulation and zero-compressed string formatting verified |
| 3308 | `PENDIENTE` | Época LXXXI: Entorno de Escritorio y Suite Integral de Auto-Hospedaje | ipv6 link-local address derivation (fe80::/64) from mac via eui-64 verified |
| 3309 | `PENDIENTE` | Época LXXXI: Entorno de Escritorio y Suite Integral de Auto-Hospedaje | icmpv6 framing and pseudo-header checksum calculation verified |
| 3310 | `PENDIENTE` | Época LXXXI: Entorno de Escritorio y Suite Integral de Auto-Hospedaje | ipv6 neighbor discovery (neighbor solicitation / neighbor advertisement) verified |
| 3311 | `PENDIENTE` | Época LXXXI: Entorno de Escritorio y Suite Integral de Auto-Hospedaje | ipv6 router solicitation & router advertisement for slaac auto-configuration verified |
| 3312 | `PENDIENTE` | Época LXXXI: Entorno de Escritorio y Suite Integral de Auto-Hospedaje | ipv6 solicited-node multicast address mapping (ff02::1:ffxx:xxxx) verified |
| 3313 | `PENDIENTE` | Épocas XCIV a XCIX (Tests 3076-3135) | POSIX AF_INET6 Socket API |
| 3314 | `PENDIENTE` | Época LXXXI: Entorno de Escritorio y Suite Integral de Auto-Hospedaje | dual-stack ipv4/ipv6 transparent routing based on address family verified |
| 3316 | `PENDIENTE` | Épocas XCIV a XCIX (Tests 3076-3135) | Raw Socket Allocation |
| 3331 | `PENDIENTE` | Época LXXXI: Entorno de Escritorio y Suite Integral de Auto-Hospedaje | gaussian drop shadows with soft edge gradient for active windows verified |
| 3332 | `PENDIENTE` | Época LXXXI: Entorno de Escritorio y Suite Integral de Auto-Hospedaje | interactive gui button widget with normal, hover, and pressed states verified |
| 3333 | `PENDIENTE` | Época LXXXI: Entorno de Escritorio y Suite Integral de Auto-Hospedaje | interactive gui text box widget with blinking text insertion cursor verified |
| 3334 | `PENDIENTE` | Época LXXXI: Entorno de Escritorio y Suite Integral de Auto-Hospedaje | resizable window frame with edge grip collision and aspect ratio constraints verified |
| 3338 | `PENDIENTE` | Época LXXXI: Entorno de Escritorio y Suite Integral de Auto-Hospedaje | compound text attributes: simultaneous bold, italic, underline, strikethrough verified |
| 3340 | `PENDIENTE` | Época LXXXI: Entorno de Escritorio y Suite Integral de Auto-Hospedaje | interactive mouse text selection and clipboard buffer copy/paste verified |
| 3341 | `PENDIENTE` | Época LXXXI: Entorno de Escritorio y Suite Integral de Auto-Hospedaje | intelligent word-wrap with full word boundary preservation verified |
| 3347 | `PENDIENTE` | Época LXXXI: Entorno de Escritorio y Suite Integral de Auto-Hospedaje | hierarchical extent indexing: internal branch nodes and leaf nodes verified |
| 3348 | `PENDIENTE` | Época LXXXI: Entorno de Escritorio y Suite Integral de Auto-Hospedaje | 48-bit physical block addressing via split high/low extent fields verified |
| 3349 | `PENDIENTE` | Época LXXXI: Entorno de Escritorio y Suite Integral de Auto-Hospedaje | uninitialized extent flag handling for fast fallocate preallocation verified |
| 3351 | `PENDIENTE` | Época LXXXI: Entorno de Escritorio y Suite Integral de Auto-Hospedaje | contiguous block clusters: single extent mapping up to 128 mb of data verified |
| 3352 | `PENDIENTE` | Época LXXXI: Entorno de Escritorio y Suite Integral de Auto-Hospedaje | dynamic extent tree growth and block allocation in runtime verified |
| 3364 | `PENDIENTE` | Época LXXXI: Entorno de Escritorio y Suite Integral de Auto-Hospedaje | 2048-byte sector read cache with multi-block continuous read optimization verified |
| 3368 | `PENDIENTE` | Época LXXXI: Entorno de Escritorio y Suite Integral de Auto-Hospedaje | dual-boot partitioning scheme generation (mbr for bios / gpt for uefi) verified |
| 3369 | `PENDIENTE` | Época LXXXI: Entorno de Escritorio y Suite Integral de Auto-Hospedaje | esp fat32 (64 mb) & root filesystem partition creation and layout verified |
| 3370 | `PENDIENTE` | Época LXXXI: Entorno de Escritorio y Suite Integral de Auto-Hospedaje | rootfs base directory hierarchy deployment (/bin, /etc, /usr, /lib, /var) verified |
| 3371 | `PENDIENTE` | Época LXXXI: Entorno de Escritorio y Suite Integral de Auto-Hospedaje | dual bootloader installer verification (boot.bin + stage2.bin & bootx64.efi) verified |
| 3372 | `PENDIENTE` | Época LXXXI: Entorno de Escritorio y Suite Integral de Auto-Hospedaje | system configuration synthesis (/etc/fstab, /etc/os-release, /etc/hostname) verified |
| 3373 | `PENDIENTE` | Época LXXXI: Entorno de Escritorio y Suite Integral de Auto-Hospedaje | non-destructive dry-run installation mode (--dry-run) verified |
| 3374 | `PENDIENTE` | Época LXXXI: Entorno de Escritorio y Suite Integral de Auto-Hospedaje | clean installation return code and completion banner verification verified |
| 3376 | `PENDIENTE` | Época LXXXI: Entorno de Escritorio y Suite Integral de Auto-Hospedaje | intel high definition audio (hda / azalia) controller reset (gctl.crst = 1) verified |
| 3377 | `PENDIENTE` | Época LXXXI: Entorno de Escritorio y Suite Integral de Auto-Hospedaje | hda command output ring buffer (corb) dma memory descriptor allocation verified |
| 3378 | `SIN-SUSTRATO` (T-184) | Época LXXXI: Entorno de Escritorio y Suite Integral de Auto-Hospedaje | hda response input ring buffer (rirb) dma buffer setup and interrupt pacing verified |
| 3379 | `PENDIENTE` | Época LXXXI: Entorno de Escritorio y Suite Integral de Auto-Hospedaje | hda codec interrogation verb dispatch and parameter query parsing verified |
| 3380 | `PENDIENTE` | Época LXXXI: Entorno de Escritorio y Suite Integral de Auto-Hospedaje | high definition audio output stream setup (48 khz / 24-bit / multi-channel) verified |
| 3381 | `PENDIENTE` | Época LXXXI: Entorno de Escritorio y Suite Integral de Auto-Hospedaje | usb 3.0 xhci host controller detection (class 0x0c, subclass 0x03, prog_if 0x30) verified |
| 3382 | `PENDIENTE` | Época LXXXI: Entorno de Escritorio y Suite Integral de Auto-Hospedaje | xhci operational register mapping (usbcmd, usbsts, crcr, dcbaap) verified |
| 3383 | `PENDIENTE` | Época LXXXI: Entorno de Escritorio y Suite Integral de Auto-Hospedaje | xhci command ring & event ring setup with transfer request blocks (trbs) verified |
| 3384 | `SIN-SUSTRATO` (T-203) | Época LXXXI: Entorno de Escritorio y Suite Integral de Auto-Hospedaje | xhci root hub port speed negotiation (superspeed 5gbps / highspeed 480mbps) verified |
| 3386 | `PENDIENTE` | Época LXXXI: Entorno de Escritorio y Suite Integral de Auto-Hospedaje | acpi madt table signature 'apic' and length header parsing verified |
| 3387 | `PENDIENTE` | Época LXXXI: Entorno de Escritorio y Suite Integral de Auto-Hospedaje | local apic default physical base address (0xfee00000) mapping verified |
| 3388 | `PENDIENTE` | Época LXXXI: Entorno de Escritorio y Suite Integral de Auto-Hospedaje | logical processor enumeration via type 0 records (apic id & flags) verified |
| 3389 | `PENDIENTE` | Época LXXXI: Entorno de Escritorio y Suite Integral de Auto-Hospedaje | io apic identification via type 1 records (gsi base & mmio) verified |
| 3390 | `PENDIENTE` | Época LXXXI: Entorno de Escritorio y Suite Integral de Auto-Hospedaje | interrupt source override (iso) bus irq to gsi remapping verified |
| 3391 | `PENDIENTE` | Época LXXXI: Entorno de Escritorio y Suite Integral de Auto-Hospedaje | local apic non-maskable interrupt (nmi) source routing verified |
| 3392 | `PENDIENTE` | Época LXXXI: Entorno de Escritorio y Suite Integral de Auto-Hospedaje | per-cpu data block structure allocation and gs segment base verified |
| 3393 | `PENDIENTE` | Época LXXXI: Entorno de Escritorio y Suite Integral de Auto-Hospedaje | local apic timer calibration against pit frequency reference verified |
| 3394 | `PENDIENTE` | Época LXXXI: Entorno de Escritorio y Suite Integral de Auto-Hospedaje | inter-processor interrupt (ipi) dispatch register (icr) layout verified |
| 3396 | `PENDIENTE` | Época LXXXI: Entorno de Escritorio y Suite Integral de Auto-Hospedaje | application processor (ap) 16-bit real-mode bootstrap trampoline verified |
| 3397 | `PENDIENTE` | Época LXXXI: Entorno de Escritorio y Suite Integral de Auto-Hospedaje | init ipi delivery (command 0x000c4500) assert and deassert cycle verified |
| 3398 | `PENDIENTE` | Época LXXXI: Entorno de Escritorio y Suite Integral de Auto-Hospedaje | startup ipi (sipi) dispatch with 200us hardware pacing verified |
| 3399 | `PENDIENTE` | Época LXXXI: Entorno de Escritorio y Suite Integral de Auto-Hospedaje | ap core online atomic handshake barrier (atomic_usize core counter) verified |
| 3400 | `PENDIENTE` | Época LXXXI: Entorno de Escritorio y Suite Integral de Auto-Hospedaje | independent per-core cr3 paging root and kernel stack isolation verified |
| 3401 | `PENDIENTE` | Época LXXXI: Entorno de Escritorio y Suite Integral de Auto-Hospedaje | distributed per-cpu runqueues for concurrent lock-free scheduling verified |
| 3403 | `PENDIENTE` | Época LXXXI: Entorno de Escritorio y Suite Integral de Auto-Hospedaje | posix process cpu affinity control (sched_setaffinity & sched_getaffinity) verified |
| 3453 | `PENDIENTE` | Épocas XCIV a XCIX (Tests 3076-3135) | HTTP/1.1 & HTTPS TLS 1.3 Client |
| 3474 | `PENDIENTE` | Época LXXXI: Entorno de Escritorio y Suite Integral de Auto-Hospedaje | atomic sys_sync disk flush with memory barrier ordering verified |
| 3486 | `SIN-SUSTRATO` (T-125) | Época LXXXI: Entorno de Escritorio y Suite Integral de Auto-Hospedaje | virtio-gpu pci device probe (vendor 0x1af4, device 0x1050) verified |
| 3487 | `PENDIENTE` | Época LXXXI: Entorno de Escritorio y Suite Integral de Auto-Hospedaje | virtio pci common configuration mmio mapping (status, queue select, size) verified |
| 3488 | `PENDIENTE` | Época LXXXI: Entorno de Escritorio y Suite Integral de Auto-Hospedaje | virtqueue ring allocation (desc table, available ring, used ring) 4kb aligned verified |
| 3490 | `PENDIENTE` | Época LXXXI: Entorno de Escritorio y Suite Integral de Auto-Hospedaje | virtio device status transition (ack -> driver -> driver_ok) verified |
| 3491 | `SIN-SUSTRATO` (T-125) | Época LXXXI: Entorno de Escritorio y Suite Integral de Auto-Hospedaje | virtio-gpu control queue and cursor queue initialization verified |
| 3492 | `SIN-SUSTRATO` (T-125) | Época LXXXI: Entorno de Escritorio y Suite Integral de Auto-Hospedaje | virtio-gpu display information query (virtio_gpu_cmd_get_display_info) verified |
| 3493 | `SIN-SUSTRATO` (T-125) | Época LXXXI: Entorno de Escritorio y Suite Integral de Auto-Hospedaje | virtio-gpu scanout surface resolution setup (1024x768x32 bpp) verified |
| 3494 | `PENDIENTE` | Época LXXXI: Entorno de Escritorio y Suite Integral de Auto-Hospedaje | virtio command submission and synchronous response polling loop verified |
| 3496 | `SIN-SUSTRATO` (T-125) | Época LXXXI: Entorno de Escritorio y Suite Integral de Auto-Hospedaje | virtio_gpu_cmd_resource_create_2d header format (b8g8r8a8_unorm) verified |
| 3497 | `SIN-SUSTRATO` (T-125) | Época LXXXI: Entorno de Escritorio y Suite Integral de Auto-Hospedaje | memory backing allocation (virtio_gpu_cmd_resource_attach_backing) verified |
| 3498 | `SIN-SUSTRATO` (T-125) | Época LXXXI: Entorno de Escritorio y Suite Integral de Auto-Hospedaje | pixel transfer to host (virtio_gpu_cmd_transfer_to_host_2d) bounding box verified |
| 3499 | `SIN-SUSTRATO` (T-125) | Época LXXXI: Entorno de Escritorio y Suite Integral de Auto-Hospedaje | resource binding to display scanout (virtio_gpu_cmd_set_scanout) verified |
| 3500 | `SIN-SUSTRATO` (T-125) | Época LXXXI: Entorno de Escritorio y Suite Integral de Auto-Hospedaje | hardware display refresh and flush (virtio_gpu_cmd_resource_flush) verified |
| 3501 | `SIN-SUSTRATO` (T-125) | Época LXXXI: Entorno de Escritorio y Suite Integral de Auto-Hospedaje | hardware cursor update and positioning (virtio_gpu_cmd_update_cursor) verified |
| 3503 | `SIN-SUSTRATO` (T-125) | Época LXXXI: Entorno de Escritorio y Suite Integral de Auto-Hospedaje | window compositor acceleration backend switch to virtio-gpu verified |
| 3504 | `SIN-SUSTRATO` (T-125) | Época LXXXI: Entorno de Escritorio y Suite Integral de Auto-Hospedaje | transparent fallback from vbe linear fb to virtio-gpu hardware acceleration verified |
| 3510 | `SIN-SUSTRATO` (T-184) | Época LXXXI: Entorno de Escritorio y Suite Integral de Auto-Hospedaje | circular mix buffer with double dma buffering preventing underrun verified |
| 3526 | `SIN-SUSTRATO` (T-130) | Época LXXXI: Entorno de Escritorio y Suite Integral de Auto-Hospedaje | hardware virtualization cpu extensions probe (cpuid.1:ecx.vmx[bit 5]) verified |
| 3527 | `SIN-SUSTRATO` (T-130) | Época LXXXI: Entorno de Escritorio y Suite Integral de Auto-Hospedaje | msr ia32_vmx_basic read (vmcs revision id, size and 32/64-bit addressing) verified |
| 3528 | `SIN-SUSTRATO` (T-130) | Época LXXXI: Entorno de Escritorio y Suite Integral de Auto-Hospedaje | msr ia32_feature_control audit (lock bit 0, vmxon outside smx bit 2) verified |
| 3529 | `SIN-SUSTRATO` (T-130) | Época LXXXI: Entorno de Escritorio y Suite Integral de Auto-Hospedaje | virtualization enable in control register cr4.vmxe[bit 13] verified |
| 3530 | `SIN-SUSTRATO` (T-130) | Época LXXXI: Entorno de Escritorio y Suite Integral de Auto-Hospedaje | 4kb-aligned vmxon memory region allocation with revision id initialization verified |
| 3531 | `SIN-SUSTRATO` (T-130) | Época LXXXI: Entorno de Escritorio y Suite Integral de Auto-Hospedaje | vmx root operation entry instruction (vmxon) verified |
| 3532 | `SIN-SUSTRATO` (T-130) | Época LXXXI: Entorno de Escritorio y Suite Integral de Auto-Hospedaje | amd secure virtual machine (svm) alternative extensions probe verified |
| 3533 | `SIN-SUSTRATO` (T-130) | Época LXXXI: Entorno de Escritorio y Suite Integral de Auto-Hospedaje | vmcs execution controls capabilities (pin-based, primary/secondary proc) verified |
| 3534 | `SIN-SUSTRATO` (T-130) | Época LXXXI: Entorno de Escritorio y Suite Integral de Auto-Hospedaje | vmcs vm-exit controls and vm-entry controls capabilities reading verified |
| 3536 | `SIN-SUSTRATO` (T-130) | Época LXXXI: Entorno de Escritorio y Suite Integral de Auto-Hospedaje | 4kb-aligned virtual machine control structure (vmcs) memory allocation verified |
| 3537 | `SIN-SUSTRATO` (T-130) | Época LXXXI: Entorno de Escritorio y Suite Integral de Auto-Hospedaje | vmclear instruction execution to initialize inactive vmcs state verified |
| 3538 | `SIN-SUSTRATO` (T-130) | Época LXXXI: Entorno de Escritorio y Suite Integral de Auto-Hospedaje | vmptrld instruction execution to set active working vmcs pointer verified |
| 3546 | `PENDIENTE` | Época LXXXI: Entorno de Escritorio y Suite Integral de Auto-Hospedaje | 12-byte binary dns datagram header packing and unpacking (id, flags, counts) verified |
| 3547 | `PENDIENTE` | Época LXXXI: Entorno de Escritorio y Suite Integral de Auto-Hospedaje | length-prefixed domain name label encoding (e.g. googlecom ) verified |
| 3548 | `PENDIENTE` | Época LXXXI: Entorno de Escritorio y Suite Integral de Auto-Hospedaje | dns message compression pointer resolution (0xc000 offset pointers) verified |
| 3549 | `PENDIENTE` | Época LXXXI: Entorno de Escritorio y Suite Integral de Auto-Hospedaje | dns question section decoding (qname, qtype a=1, aaaa=28, cname=5; qclass in=1) verified |
| 3550 | `PENDIENTE` | Época LXXXI: Entorno de Escritorio y Suite Integral de Auto-Hospedaje | dns resource record (rr) answer parsing (name, type, class, ttl, rdlength, rdata) verified |
| 3551 | `PENDIENTE` | Época LXXXI: Entorno de Escritorio y Suite Integral de Auto-Hospedaje | ipv4 address formatting from 4-byte rdata in type a records verified |
| 3552 | `PENDIENTE` | Época LXXXI: Entorno de Escritorio y Suite Integral de Auto-Hospedaje | ipv6 address formatting from 16-byte rdata in type aaaa records verified |
| 3553 | `PENDIENTE` | Época LXXXI: Entorno de Escritorio y Suite Integral de Auto-Hospedaje | canonical name (cname) alias resolution and hierarchical recursion verified |
| 3554 | `PENDIENTE` | Época LXXXI: Entorno de Escritorio y Suite Integral de Auto-Hospedaje | standard dns error response codes handling (nxdomain, servfail, formerr) verified |
| 3557 | `PENDIENTE` | Época LXXXI: Entorno de Escritorio y Suite Integral de Auto-Hospedaje | in-memory lru dns cache table with automatic oldest eviction verified |
| 3558 | `PENDIENTE` | Época LXXXI: Entorno de Escritorio y Suite Integral de Auto-Hospedaje | deterministic cache expiration tracking based on record time-to-live (ttl) verified |
| 3559 | `PENDIENTE` | Época LXXXI: Entorno de Escritorio y Suite Integral de Auto-Hospedaje | recursive upstream dns query dispatch to servers defined in /etc/resolv.conf verified |
| 3563 | `PENDIENTE` | Época LXXXI: Entorno de Escritorio y Suite Integral de Auto-Hospedaje | dns cache poisoning mitigation and transaction id randomization verified |
| 3577 | `SIN-SUSTRATO` (T-130) | Época LXXXI: Entorno de Escritorio y Suite Integral de Auto-Hospedaje | secure hardware virtualization isolation between vmx guest and host kernel verified |
| 3586 | `PENDIENTE` | Épocas XCIV a XCIX (Tests 3076-3135) | Wayland Server Unix Socket |
| 3587 | `PENDIENTE` | Época LXXXI: Entorno de Escritorio y Suite Integral de Auto-Hospedaje | wayland binary wire protocol message header format (32-bit object id, 16-bit opcode, 16-bit size) verified |
| 3588 | `PENDIENTE` | Época LXXXI: Entorno de Escritorio y Suite Integral de Auto-Hospedaje | dispatch of wl_display::get_registry requests and emission of global registry events verified |
| 3589 | `PENDIENTE` | Época LXXXI: Entorno de Escritorio y Suite Integral de Auto-Hospedaje | binding of wl_compositor interface and dynamic allocation of wl_surface objects verified |
| 3590 | `PENDIENTE` | Época LXXXI: Entorno de Escritorio y Suite Integral de Auto-Hospedaje | wl_shm shared memory management with support for argb8888 and xrgb8888 native color formats verified |
| 3591 | `PENDIENTE` | Época LXXXI: Entorno de Escritorio y Suite Integral de Auto-Hospedaje | allocation and mapping of wl_shm_pool shared memory pools backed by posix shm file descriptors verified |
| 3592 | `PENDIENTE` | Época LXXXI: Entorno de Escritorio y Suite Integral de Auto-Hospedaje | creation of wl_buffer objects with byte offset, width, height, and stride within shm pool verified |
| 3593 | `PENDIENTE` | Época LXXXI: Entorno de Escritorio y Suite Integral de Auto-Hospedaje | atomic binding of buffers to surfaces via wl_surface::attach and commit synchronization verified |
| 3594 | `PENDIENTE` | Época LXXXI: Entorno de Escritorio y Suite Integral de Auto-Hospedaje | damaged region notification via wl_surface::damage for differential screen blitting verified |
| 3606 | `PENDIENTE` | Época LXXXI: Entorno de Escritorio y Suite Integral de Auto-Hospedaje | curve25519 (x25519) elliptic curve scalar multiplication per rfc 7748 in pure rust verified |
| 3607 | `PENDIENTE` | Época LXXXI: Entorno de Escritorio y Suite Integral de Auto-Hospedaje | chacha20 stream cipher with 256-bit key and 96-bit nonce conforming to rfc 8439 verified |
| 3608 | `PENDIENTE` | Época LXXXI: Entorno de Escritorio y Suite Integral de Auto-Hospedaje | poly1305 130-bit message authentication code tag generation per rfc 8439 verified |
| 3609 | `PENDIENTE` | Época LXXXI: Entorno de Escritorio y Suite Integral de Auto-Hospedaje | chacha20-poly1305 aead authenticated encryption with additional associated data (aad) verified |
| 3610 | `PENDIENTE` | Época LXXXI: Entorno de Escritorio y Suite Integral de Auto-Hospedaje | sha-256 cryptographic hash function implementation conforming to fips pub 180-4 in rust no_std verified |
| 3611 | `PENDIENTE` | Época LXXXI: Entorno de Escritorio y Suite Integral de Auto-Hospedaje | sha-384 cryptographic hash function implementation for high-security cipher suites verified |
| 3612 | `PENDIENTE` | Época LXXXI: Entorno de Escritorio y Suite Integral de Auto-Hospedaje | hmac-sha256 hash-based message authentication code generation conforming to rfc 2104 verified |
| 3613 | `PENDIENTE` | Época LXXXI: Entorno de Escritorio y Suite Integral de Auto-Hospedaje | hkdf-extract and hkdf-expand key derivation functions conforming to rfc 5869 verified |
| 3614 | `PENDIENTE` | Época LXXXI: Entorno de Escritorio y Suite Integral de Auto-Hospedaje | ed25519 digital signature algorithm conforming to rfc 8032 for sovereign host key validation verified |
| 3616 | `PENDIENTE` | Época LXXXI: Entorno de Escritorio y Suite Integral de Auto-Hospedaje | tls 1.3 record layer format (contenttype: handshake, alert, application_data; legacy 0x0303) verified |
| 3617 | `PENDIENTE` | Época LXXXI: Entorno de Escritorio y Suite Integral de Auto-Hospedaje | clienthello message generation and parsing with tls 1.3 extensions (supported_versions, key_share) verified |
| 3618 | `PENDIENTE` | Época LXXXI: Entorno de Escritorio y Suite Integral de Auto-Hospedaje | serverhello message generation and parsing selecting TLS_CHACHA20_POLY1305_SHA256 cipher suite verified |
| 3619 | `PENDIENTE` | Época LXXXI: Entorno de Escritorio y Suite Integral de Auto-Hospedaje | ephemeral diffie-hellman shared secret exchange using x25519 public keys verified |
| 3620 | `PENDIENTE` | Época LXXXI: Entorno de Escritorio y Suite Integral de Auto-Hospedaje | tls 1.3 key schedule: derivation of client_handshake_traffic_secret and server_handshake_traffic_secret verified |
| 3621 | `PENDIENTE` | Época LXXXI: Entorno de Escritorio y Suite Integral de Auto-Hospedaje | encryptedextensions message parsing with cipher-protected negotiation parameters verified |
| 3622 | `PENDIENTE` | Época LXXXI: Entorno de Escritorio y Suite Integral de Auto-Hospedaje | x.509 certificate chain validation and certificateverify signature computation verified |
| 3623 | `PENDIENTE` | Época LXXXI: Entorno de Escritorio y Suite Integral de Auto-Hospedaje | finished message generation and verification using hmac over complete session transcript verified |
| 3624 | `PENDIENTE` | Época LXXXI: Entorno de Escritorio y Suite Integral de Auto-Hospedaje | transition to encrypted application_traffic_secret_0 state with monotonic record sequence numbers verified |
| 3646 | `PENDIENTE` | Época LXXXI: Entorno de Escritorio y Suite Integral de Auto-Hospedaje | 64-bit CpuAffinityMask field in kernel process control block structures verified |
| 3647 | `PENDIENTE` | Época LXXXI: Entorno de Escritorio y Suite Integral de Auto-Hospedaje | sys_sched_setaffinity syscall (#203) validating user bitmask descriptors verified |
| 3648 | `PENDIENTE` | Época LXXXI: Entorno de Escritorio y Suite Integral de Auto-Hospedaje | sys_sched_getaffinity syscall (#204) returning allowed cpu bitmask for target pid verified |
| 3650 | `SIN-SUSTRATO` (T-202) | Época LXXXI: Entorno de Escritorio y Suite Integral de Auto-Hospedaje | sys_getcpu syscall (#309) reporting active cpu identifier and numa node verified |
| 3651 | `PENDIENTE` | Época LXXXI: Entorno de Escritorio y Suite Integral de Auto-Hospedaje | independent per-cpu run queues minimizing spinlock contention in SMP scheduler verified |
| 3652 | `PENDIENTE` | Época LXXXI: Entorno de Escritorio y Suite Integral de Auto-Hospedaje | preemptive round-robin multi-core task scheduling adhering to affinity bitmasks verified |
| 3653 | `PENDIENTE` | Época LXXXI: Entorno de Escritorio y Suite Integral de Auto-Hospedaje | strict single-core pinned affinity execution (mask = 1 << N) verified |
| 3654 | `PENDIENTE` | Época LXXXI: Entorno de Escritorio y Suite Integral de Auto-Hospedaje | niceness and priority task weighting distributed across multi-core topology verified |
| 3656 | `PENDIENTE` | Época LXXXI: Entorno de Escritorio y Suite Integral de Auto-Hospedaje | inter-processor interrupt (ipi) dispatch to specific vectors via local apic icr registers verified |
| 3657 | `PENDIENTE` | Época LXXXI: Entorno de Escritorio y Suite Integral de Auto-Hospedaje | ipi vector for immediate secondary core rescheduling (IPI_VECTOR_RESCHEDULE = 0xFD) verified |
| 3658 | `PENDIENTE` | Época LXXXI: Entorno de Escritorio y Suite Integral de Auto-Hospedaje | ipi vector for page table invalidation tlb shootdown (IPI_VECTOR_TLB_FLUSH = 0xFE) verified |
| 3659 | `PENDIENTE` | Época LXXXI: Entorno de Escritorio y Suite Integral de Auto-Hospedaje | stochastic load balancer migrating ready threads from saturated cores to idle cores verified |
| 3660 | `PENDIENTE` | Época LXXXI: Entorno de Escritorio y Suite Integral de Auto-Hospedaje | lockless synchronization for thread context transfers between cpu run queues verified |
| 3661 | `PENDIENTE` | Época LXXXI: Entorno de Escritorio y Suite Integral de Auto-Hospedaje | atomic remote tlb invalidation ensuring address space coherence in sys_mprotect and sys_munmap verified |
| 3662 | `PENDIENTE` | Época LXXXI: Entorno de Escritorio y Suite Integral de Auto-Hospedaje | last_cpu execution tracking preserving cache-hot memory affinity verified |
| 3663 | `PENDIENTE` | Época LXXXI: Entorno de Escritorio y Suite Integral de Auto-Hospedaje | concurrent page fault handling across multiple cores without page table lock collisions verified |
| 3674 | `PENDIENTE` | Épocas XCIV a XCIX (Tests 3076-3135) | Abrupt Disconnect Socket Resilience |
| 3686 | `PENDIENTE` | Época LXXXI: Entorno de Escritorio y Suite Integral de Auto-Hospedaje | xhci host controller pci device probing and mmio register space mapping verified |
| 3687 | `PENDIENTE` | Época LXXXI: Entorno de Escritorio y Suite Integral de Auto-Hospedaje | xhci 16-byte transfer request block (trb) data structures with cycle bit validation verified |
| 3688 | `PENDIENTE` | Época LXXXI: Entorno de Escritorio y Suite Integral de Auto-Hospedaje | xhci command ring buffer allocation and doorbell register signaling verified |
| 3689 | `PENDIENTE` | Época LXXXI: Entorno de Escritorio y Suite Integral de Auto-Hospedaje | xhci event ring buffer and interrupter management for asynchronous transfer completion verified |
| 3690 | `PENDIENTE` | Época LXXXI: Entorno de Escritorio y Suite Integral de Auto-Hospedaje | port status and control (portsc) register polling for usb 2.0 and usb 3.0 superspeed devices verified |
| 3691 | `PENDIENTE` | Época LXXXI: Entorno de Escritorio y Suite Integral de Auto-Hospedaje | usb device slot allocation via TRB_TYPE_ENABLE_SLOT verified |
| 3692 | `PENDIENTE` | Época LXXXI: Entorno de Escritorio y Suite Integral de Auto-Hospedaje | device context base address array (dcbaap) 64-byte alignment and endpoint context setup verified |
| 3693 | `SIN-SUSTRATO` (T-203) | Época LXXXI: Entorno de Escritorio y Suite Integral de Auto-Hospedaje | default control pipe (endpoint 0) packet transfer with setup, data and status stages |
| 3694 | `PENDIENTE` | Época LXXXI: Entorno de Escritorio y Suite Integral de Auto-Hospedaje | usb standard device descriptor request and bcdusb specification version parsing verified |
| 3696 | `SIN-SUSTRATO` (T-203) | Época LXXXI: Entorno de Escritorio y Suite Integral de Auto-Hospedaje | usb human interface device (hid) descriptor parsing for keyboards, mice and gamepads verified |
| 3697 | `PENDIENTE` | Época LXXXI: Entorno de Escritorio y Suite Integral de Auto-Hospedaje | usb hid keyboard boot protocol report decoding and scan code translation verified |
| 3698 | `PENDIENTE` | Época LXXXI: Entorno de Escritorio y Suite Integral de Auto-Hospedaje | usb hid mouse relative motion report parsing (buttons, delta_x, delta_y, wheel) verified |
| 3699 | `PENDIENTE` | Época LXXXI: Entorno de Escritorio y Suite Integral de Auto-Hospedaje | usb mass storage class bulk-only transport (bot) 31-byte command block wrapper (cbw) verified |
| 3700 | `PENDIENTE` | Época LXXXI: Entorno de Escritorio y Suite Integral de Auto-Hospedaje | scsi inquiry (opcode 0x12) command execution retrieving vendor and product strings verified |
| 3701 | `PENDIENTE` | Época LXXXI: Entorno de Escritorio y Suite Integral de Auto-Hospedaje | scsi read capacity 10 (opcode 0x25) retrieving total block count and 512-byte block size verified |
| 3702 | `PENDIENTE` | Época LXXXI: Entorno de Escritorio y Suite Integral de Auto-Hospedaje | scsi read 10 (opcode 0x28) bulk endpoint data transfer reading lba sectors verified |
| 3703 | `PENDIENTE` | Época LXXXI: Entorno de Escritorio y Suite Integral de Auto-Hospedaje | usb mass storage 13-byte command status wrapper (csw) verification with zero residue verified |
| 3704 | `PENDIENTE` | Época LXXXI: Entorno de Escritorio y Suite Integral de Auto-Hospedaje | vfs dynamic mount point /mnt/usb mounting usb fat32 storage volume verified |
| 3708 | `PENDIENTE` | Época LXXXI: Entorno de Escritorio y Suite Integral de Auto-Hospedaje | cryptographic package signature verification using ed25519 maintainer public keys verified |
| 3711 | `PENDIENTE` | Época LXXXI: Entorno de Escritorio y Suite Integral de Auto-Hospedaje | package dependency tree resolution and topological sort ordering verified |
| 3712 | `PENDIENTE` | Época LXXXI: Entorno de Escritorio y Suite Integral de Auto-Hospedaje | atomic package unpack and payload extraction into /bin and /lib without filesystem corruption verified |
| 3713 | `PENDIENTE` | Época LXXXI: Entorno de Escritorio y Suite Integral de Auto-Hospedaje | package registry database update in /var/pkg/installed.db with rollback support verified |
| 3720 | `PENDIENTE` | Época LXXXI: Entorno de Escritorio y Suite Integral de Auto-Hospedaje | linux elf binary header validation (EI_OSABI, PT_LOAD, PT_DYNAMIC) for downloaded binaries verified |
| 3723 | `PENDIENTE` | Época LXXXI: Entorno de Escritorio y Suite Integral de Auto-Hospedaje | sound driver audio buffer binding (/dev/dsp) for real-time sound effects verified |
| 3757 | `SIN-SUSTRATO` (T-200) | Época LXXXI: Entorno de Escritorio y Suite Integral de Auto-Hospedaje | kernel ring 0 ebpf register file (r0-r10) and 64-bit instruction interpreter verified |
| 3758 | `SIN-SUSTRATO` (T-200) | Época LXXXI: Entorno de Escritorio y Suite Integral de Auto-Hospedaje | ebpf instruction set: alu64 operations, jump conditions and atomic memory additions verified |
| 3759 | `SIN-SUSTRATO` (T-200) | Época LXXXI: Entorno de Escritorio y Suite Integral de Auto-Hospedaje | formal in-kernel bytecode safety verifier: bounded loops, valid memory access and stack depth verified |
| 3760 | `SIN-SUSTRATO` (T-200) | Época LXXXI: Entorno de Escritorio y Suite Integral de Auto-Hospedaje | ebpf generic maps: bpf_map_type_hash and bpf_map_type_array for lockless userspace telemetry verified |
| 3762 | `SIN-SUSTRATO` (T-200) | Época LXXXI: Entorno de Escritorio y Suite Integral de Auto-Hospedaje | bpf helper function calls (bpf_ktime_get_ns, bpf_probe_read, bpf_map_update_elem) verified |
| 3764 | `SIN-SUSTRATO` (T-200) | Época LXXXI: Entorno de Escritorio y Suite Integral de Auto-Hospedaje | zero-overhead unhooking and detachment of ebpf filters on process termination verified |
| 3866 | `PENDIENTE` | Época LXXXI: Entorno de Escritorio y Suite Integral de Auto-Hospedaje | desktop compositor initializes expanded catalog of 11 floating windows with Z-ordering verified |
| 3867 | `PENDIENTE` | Época LXXXI: Entorno de Escritorio y Suite Integral de Auto-Hospedaje | Z-ordering manages bring_to_front elevation and Tab key focus cycle verified |
| 3868 | `PENDIENTE` | Época LXXXI: Entorno de Escritorio y Suite Integral de Auto-Hospedaje | window minimization and restoration to bottom dock preserving geometry verified |
| 3869 | `PENDIENTE` | Época LXXXI: Entorno de Escritorio y Suite Integral de Auto-Hospedaje | window maximization toggle preserving original coordinates (orig_x, orig_y, orig_w, orig_h) verified |
| 3870 | `PENDIENTE` | Época LXXXI: Entorno de Escritorio y Suite Integral de Auto-Hospedaje | modern taskbar with start button [PORTIX], quick launch pins and active window tabs verified |
| 3872 | `PENDIENTE` | Época LXXXI: Entorno de Escritorio y Suite Integral de Auto-Hospedaje | two-column modern start menu with 11 executable applications directly launchable verified |
| 3873 | `PENDIENTE` | Época LXXXI: Entorno de Escritorio y Suite Integral de Auto-Hospedaje | 11 styled desktop icons in clean grid layout with centered labels verified |
| 3874 | `PENDIENTE` | Época LXXXI: Entorno de Escritorio y Suite Integral de Auto-Hospedaje | desktop right-click context menu with direct window launching options verified |
| 3875 | `PENDIENTE` | Época LXXXI: Entorno de Escritorio y Suite Integral de Auto-Hospedaje | decoupled mouse and keyboard dispatch with smooth coordinate bounds clamping verified |
| 3876 | `PENDIENTE` | Época LXXXI: Entorno de Escritorio y Suite Integral de Auto-Hospedaje | two-pane file explorer with left sidebar quick access (/ , /bin , /etc , /home , /tmp) verified |
| 3877 | `PENDIENTE` | Época LXXXI: Entorno de Escritorio y Suite Integral de Auto-Hospedaje | file explorer navigation toolbar with back, forward, up and reload buttons verified |
| 3878 | `PENDIENTE` | Época LXXXI: Entorno de Escritorio y Suite Integral de Auto-Hospedaje | file explorer breadcrumb address bar (Portix > /bin) path display verified |
| 3879 | `PENDIENTE` | Época LXXXI: Entorno de Escritorio y Suite Integral de Auto-Hospedaje | detailed multi-column file list with themed icons, format, size and UNIX permissions verified |
| 3880 | `PENDIENTE` | Época LXXXI: Entorno de Escritorio y Suite Integral de Auto-Hospedaje | interactive directory navigation via sidebar clicks or file list item clicks verified |
| 3884 | `PENDIENTE` | Época LXXXI: Entorno de Escritorio y Suite Integral de Auto-Hospedaje | seamless file explorer to code editor linkage opening text files automatically verified |
| 3897 | `PENDIENTE` | Época CLXXVI: Multiprocesamiento Simétrico (SMP), Balanceo de Carga e IPI Inter-Core | per-CPU data structures with isolated APIC ID and task queue tracking verified |
| 3898 | `PENDIENTE` | Época CLXXVI: Multiprocesamiento Simétrico (SMP), Balanceo de Carga e IPI Inter-Core | least-loaded core scheduler algorithm selecting optimal target CPU verified |
| 3899 | `PENDIENTE` | Época CLXXVI: Multiprocesamiento Simétrico (SMP), Balanceo de Carga e IPI Inter-Core | dynamic task assignment and CPU migration policy verified |
| 3900 | `PENDIENTE` | Época CLXXVI: Multiprocesamiento Simétrico (SMP), Balanceo de Carga e IPI Inter-Core | inter-processor interrupt (IPI) dispatch counter and tracking verified |
| 3901 | `PENDIENTE` | Época CLXXVI: Multiprocesamiento Simétrico (SMP), Balanceo de Carga e IPI Inter-Core | real-time per-core CPU load calculation and percentage telemetry verified |
| 3903 | `PENDIENTE` | Época CLXXVI: Multiprocesamiento Simétrico (SMP), Balanceo de Carga e IPI Inter-Core | SMP scheduler thread queue count balancing and core load distribution verified |
| 3904 | `PENDIENTE` | Época CLXXVI: Multiprocesamiento Simétrico (SMP), Balanceo de Carga e IPI Inter-Core | SMP AP startup sequence and initialization flag synchronization verified |
| 3906 | `PENDIENTE` | Época CLXXVII: Tienda de Aplicaciones P2P, Catálogo y Despliegue en Caliente | sovereign P2P App Store repository package catalogue initialization verified |
| 3908 | `PENDIENTE` | Época CLXXVII: Tienda de Aplicaciones P2P, Catálogo y Despliegue en Caliente | package Ed25519 digital signature and SHA-256 integrity metadata verification verified |
| 3909 | `PENDIENTE` | Época CLXXVII: Tienda de Aplicaciones P2P, Catálogo y Despliegue en Caliente | on-demand one-click package installation and VFS deployment to /var/pkg verified |
| 3910 | `PENDIENTE` | Época CLXXVII: Tienda de Aplicaciones P2P, Catálogo y Despliegue en Caliente | dynamic package state transitions between available and installed verified |
| 3911 | `PENDIENTE` | Época CLXXVII: Tienda de Aplicaciones P2P, Catálogo y Despliegue en Caliente | instant application launching and target window focus restoration on package open verified |
| 3913 | `PENDIENTE` | Época CLXXVII: Tienda de Aplicaciones P2P, Catálogo y Despliegue en Caliente | persistent package database recording installed applications to /var/pkg/installed.db verified |
| 3914 | `PENDIENTE` | Época CLXXVII: Tienda de Aplicaciones P2P, Catálogo y Despliegue en Caliente | interactive App Store UI button hit-testing and responsive installation feedback verified |
| 3920 | `PENDIENTE` | Época CLXXVIII: Navegador Web Soberano, Pestañas Dinámicas y API REST | REST telemetry extraction of Portix OS version, memory usage, PIT ticks, and SMP cores verified |
| 3928 | `PENDIENTE` | Época CLXXIX: Pila de Red Avanzada, Sockets BSD y Servidor SSH-2 | TCP accept queue non-blocking connection polling verified |
| 3929 | `PENDIENTE` | Época CLXXIX: Pila de Red Avanzada, Sockets BSD y Servidor SSH-2 | TCP send and recv buffer ring streaming verified |
| 3936 | `PENDIENTE` | Época CLXXX: Servidor Wayland Desacoplado, Memoria Compartida (SHM) y Mezcla Alfa | Wayland protocol wl_display and registry dispatching verified |
| 3937 | `PENDIENTE` | Época CLXXX: Servidor Wayland Desacoplado, Memoria Compartida (SHM) y Mezcla Alfa | wl_shm shared memory backing pool creation verified |
| 3938 | `PENDIENTE` | Época CLXXX: Servidor Wayland Desacoplado, Memoria Compartida (SHM) y Mezcla Alfa | zero-copy 32bpp ARGB shared buffer allocation verified |
| 3940 | `PENDIENTE` | Época CLXXX: Servidor Wayland Desacoplado, Memoria Compartida (SHM) y Mezcla Alfa | compositor alpha blending algorithm with 8-bit channel arithmetic verified |
| 3941 | `PENDIENTE` | Época CLXXX: Servidor Wayland Desacoplado, Memoria Compartida (SHM) y Mezcla Alfa | modern Adwaita soft drop shadow geometry compositing verified |
| 3943 | `PENDIENTE` | Época CLXXX: Servidor Wayland Desacoplado, Memoria Compartida (SHM) y Mezcla Alfa | Wayland surface commit and damage region redraw clipping verified |
| 3944 | `PENDIENTE` | Época CLXXX: Servidor Wayland Desacoplado, Memoria Compartida (SHM) y Mezcla Alfa | asynchronous multi-client frame synchronization verified |
| 3946 | `PENDIENTE` | Época CLXXXI: Sistema de Archivos Ext2/Ext4 y Caché de Páginas (Page Cache) | Ext2 superblock parsing and magic number 0xEF53 validation verified |
| 3947 | `PENDIENTE` | Época CLXXXI: Sistema de Archivos Ext2/Ext4 y Caché de Páginas (Page Cache) | Ext2 block group descriptor table traversal verified |
| 3948 | `PENDIENTE` | Época CLXXXI: Sistema de Archivos Ext2/Ext4 y Caché de Páginas (Page Cache) | Ext2 inode direct and indirect block pointer resolution verified |
| 3949 | `PENDIENTE` | Época CLXXXI: Sistema de Archivos Ext2/Ext4 y Caché de Páginas (Page Cache) | Ext2 directory entry iteration and filename matching verified |
| 3950 | `PENDIENTE` | Época CLXXXI: Sistema de Archivos Ext2/Ext4 y Caché de Páginas (Page Cache) | Page Cache LRU block replacement policy initialization verified |
| 3951 | `PENDIENTE` | Época CLXXXI: Sistema de Archivos Ext2/Ext4 y Caché de Páginas (Page Cache) | Page Cache read-through sector lookup and hit counter tracking verified |
| 3952 | `PENDIENTE` | Época CLXXXI: Sistema de Archivos Ext2/Ext4 y Caché de Páginas (Page Cache) | Page Cache write-through dirty sector synchronization verified |
| 3953 | `PENDIENTE` | Época CLXXXI: Sistema de Archivos Ext2/Ext4 y Caché de Páginas (Page Cache) | Page Cache sector invalidation on file mutation verified |
| 3960 | `PENDIENTE` | Época CLXXXII: Shell Avanzado con Tuberías (Pipes), Redirecciones y Filtros | interactive shell stream filter grep pattern matching verified |
| 3961 | `PENDIENTE` | Época CLXXXII: Shell Avanzado con Tuberías (Pipes), Redirecciones y Filtros | interactive shell stream filter wc line, word and byte accounting verified |
| 3962 | `PENDIENTE` | Época CLXXXII: Shell Avanzado con Tuberías (Pipes), Redirecciones y Filtros | stream head and tail truncation filters verified |
| 3964 | `PENDIENTE` | Época CLXXXII: Shell Avanzado con Tuberías (Pipes), Redirecciones y Filtros | standard stream append redirection to VFS file (>>) verified |
| 3986 | `SIN-SUSTRATO` (T-201) | Época CLXXXV (Tests #3986 - #3995): Namespaces y Contenedores Ligeros (Aislamiento y Cgrou | Linux CLONE_NEWPID Flag & Virtual PID 1 Namespace Mapping Verified |
| 3987 | `SIN-SUSTRATO` (T-201) | Época CLXXXV (Tests #3986 - #3995): Namespaces y Contenedores Ligeros (Aislamiento y Cgrou | Linux CLONE_NEWNS Flag & Private Mount VFS Table Isolation Verified |
| 3988 | `SIN-SUSTRATO` (T-201) | Época CLXXXV (Tests #3986 - #3995): Namespaces y Contenedores Ligeros (Aislamiento y Cgrou | Linux CLONE_NEWNET Flag & Isolated Network Loopback Interface Verified |
| 3989 | `SIN-SUSTRATO` (T-201) | Época CLXXXV (Tests #3986 - #3995): Namespaces y Contenedores Ligeros (Aislamiento y Cgrou | Linux CLONE_NEWUTS Hostname & Domain Isolation Verified |
| 3990 | `SIN-SUSTRATO` (T-201) | Época CLXXXV (Tests #3986 - #3995): Namespaces y Contenedores Ligeros (Aislamiento y Cgrou | Linux CLONE_NEWIPC System V & POSIX Message Queue Isolation Verified |
| 3991 | `SIN-SUSTRATO` (T-201) | Época CLXXXV (Tests #3986 - #3995): Namespaces y Contenedores Ligeros (Aislamiento y Cgrou | Linux CLONE_NEWUSER UID & GID Mapping Credentials Verified |
| 3992 | `SIN-SUSTRATO` (T-201) | Época CLXXXV (Tests #3986 - #3995): Namespaces y Contenedores Ligeros (Aislamiento y Cgrou | Cgroups Memory Controller Hard Limit Allocation Enforcement Verified |
| 3993 | `SIN-SUSTRATO` (T-201) | Época CLXXXV (Tests #3986 - #3995): Namespaces y Contenedores Ligeros (Aislamiento y Cgrou | Cgroups CPU Bandwidth Quota & Period Scheduling Throttle Verified |
| 4006 | `PENDIENTE` | Época CLXXXVI (Tests #3996 - #4005): Motor Runtime WebAssembly (WASM) en Rust puro no_std | Virtual Memory COW Flag & Bit 9 PTE Allocation |
| 4008 | `PENDIENTE` | Época CLXXXVI (Tests #3996 - #4005): Motor Runtime WebAssembly (WASM) en Rust puro no_std | Page Fault (#PF) Vector 14 Interception for COW |
| 4009 | `PENDIENTE` | Época CLXXXVI (Tests #3996 - #4005): Motor Runtime WebAssembly (WASM) en Rust puro no_std | On-Demand Physical Frame Duplication & Copy |
| 4010 | `PENDIENTE` | Época CLXXXVI (Tests #3996 - #4005): Motor Runtime WebAssembly (WASM) en Rust puro no_std | Write-Permission Restoration Post-COW Split |
| 4012 | `PENDIENTE` | Época CLXXXVI (Tests #3996 - #4005): Motor Runtime WebAssembly (WASM) en Rust puro no_std | Zeroed Frame Initialization on Demand Fault |
| 4013 | `PENDIENTE` | Época CLXXXVI (Tests #3996 - #4005): Motor Runtime WebAssembly (WASM) en Rust puro no_std | Swap Space Slot Allocation & Bitmap Tracking |
| 4014 | `PENDIENTE` | Época CLXXXVI (Tests #3996 - #4005): Motor Runtime WebAssembly (WASM) en Rust puro no_std | Cold Page Swap-Out to Simulated Storage |
| 4016 | `PENDIENTE` | Época CLXXXVI (Tests #3996 - #4005): Motor Runtime WebAssembly (WASM) en Rust puro no_std | PTY Master Allocation via /dev/ptmx |
| 4017 | `PENDIENTE` | Época CLXXXVI (Tests #3996 - #4005): Motor Runtime WebAssembly (WASM) en Rust puro no_std | PTY Slave Node Enumeration (/dev/pts/N) |
| 4018 | `PENDIENTE` | Época CLXXXVI (Tests #3996 - #4005): Motor Runtime WebAssembly (WASM) en Rust puro no_std | Termios Flags & Canonical Line Buffering Mode |
| 4019 | `PENDIENTE` | Época CLXXXVI (Tests #3996 - #4005): Motor Runtime WebAssembly (WASM) en Rust puro no_std | Termios Raw Mode & Single-Byte Dispatch |
| 4021 | `PENDIENTE` | Época CLXXXVI (Tests #3996 - #4005): Motor Runtime WebAssembly (WASM) en Rust puro no_std | ANSI CSI Color Escape Sequence Parsing (30-37, 40-47) |
| 4023 | `PENDIENTE` | Época CLXXXVI (Tests #3996 - #4005): Motor Runtime WebAssembly (WASM) en Rust puro no_std | ANSI Cursor Positioning (\e[row;colH) & Relative Motion |
| 4024 | `PENDIENTE` | Época CLXXXVI (Tests #3996 - #4005): Motor Runtime WebAssembly (WASM) en Rust puro no_std | Screen Clearance (\e[2J) & Line Erase (\e[K) |
| 4026 | `SIN-SUSTRATO` (T-198) | Época CLXXXVI (Tests #3996 - #4005): Motor Runtime WebAssembly (WASM) en Rust puro no_std | FUSE Kernel Device /dev/fuse Registration |
| 4027 | `SIN-SUSTRATO` (T-198) | Época CLXXXVI (Tests #3996 - #4005): Motor Runtime WebAssembly (WASM) en Rust puro no_std | FUSE Protocol Initialization (FUSE_INIT v7.31) |
| 4028 | `SIN-SUSTRATO` (T-198) | Época CLXXXVI (Tests #3996 - #4005): Motor Runtime WebAssembly (WASM) en Rust puro no_std | FUSE Message Packet Header Structure (In/Out) |
| 4029 | `SIN-SUSTRATO` (T-198) | Época CLXXXVI (Tests #3996 - #4005): Motor Runtime WebAssembly (WASM) en Rust puro no_std | FUSE Lookup & Getattr Request Dispatching |
| 4030 | `SIN-SUSTRATO` (T-198) | Época CLXXXVI (Tests #3996 - #4005): Motor Runtime WebAssembly (WASM) en Rust puro no_std | FUSE Read & Write Buffer Exchange |
| 4031 | `SIN-SUSTRATO` (T-198) | Época CLXXXVI (Tests #3996 - #4005): Motor Runtime WebAssembly (WASM) en Rust puro no_std | FUSE Readdir Directory Listing Stream |
| 4036 | `PENDIENTE` | Época CLXXXVI (Tests #3996 - #4005): Motor Runtime WebAssembly (WASM) en Rust puro no_std | Curve25519 Montgomery Ladder Scalar Multiplication |
| 4037 | `PENDIENTE` | Época CLXXXVI (Tests #3996 - #4005): Motor Runtime WebAssembly (WASM) en Rust puro no_std | X25519 Key Exchange Agreement (Alice & Bob) |
| 4038 | `PENDIENTE` | Época CLXXXVI (Tests #3996 - #4005): Motor Runtime WebAssembly (WASM) en Rust puro no_std | ChaCha20 Quarter-Round & Stream Cipher Core |
| 4039 | `PENDIENTE` | Época CLXXXVI (Tests #3996 - #4005): Motor Runtime WebAssembly (WASM) en Rust puro no_std | Poly1305 One-Time MAC Authenticator (RFC 8439) |
| 4040 | `PENDIENTE` | Época CLXXXVI (Tests #3996 - #4005): Motor Runtime WebAssembly (WASM) en Rust puro no_std | ChaCha20-Poly1305 AEAD Symmetric Encryption |
| 4041 | `PENDIENTE` | Época CLXXXVI (Tests #3996 - #4005): Motor Runtime WebAssembly (WASM) en Rust puro no_std | SHA-512 Cryptographic 512-bit Digest (FIPS 180-4) |
| 4042 | `PENDIENTE` | Época CLXXXVI (Tests #3996 - #4005): Motor Runtime WebAssembly (WASM) en Rust puro no_std | HMAC-SHA-512 Keyed-Hash Message Authentication |
| 4043 | `PENDIENTE` | Época CLXXXVI (Tests #3996 - #4005): Motor Runtime WebAssembly (WASM) en Rust puro no_std | TLS 1.3 ClientHello Packet Construction & SNI |
| 4044 | `PENDIENTE` | Época CLXXXVI (Tests #3996 - #4005): Motor Runtime WebAssembly (WASM) en Rust puro no_std | TLS 1.3 Session Key Derivation & Handshake |
| 4047 | `PENDIENTE` | Época CLXXXVI (Tests #3996 - #4005): Motor Runtime WebAssembly (WASM) en Rust puro no_std | VirtIO Virtqueue Command Buffer Descriptors |
| 4056 | `PENDIENTE` | Época CLXXXVI (Tests #3996 - #4005): Motor Runtime WebAssembly (WASM) en Rust puro no_std | x86-64 Debug Register DR0-DR3 Linear Address Mapping |
| 4057 | `PENDIENTE` | Época CLXXXVI (Tests #3996 - #4005): Motor Runtime WebAssembly (WASM) en Rust puro no_std | Debug Control Register DR7 Breakpoint Arming & Condition Mask |
| 4058 | `PENDIENTE` | Época CLXXXVI (Tests #3996 - #4005): Motor Runtime WebAssembly (WASM) en Rust puro no_std | Debug Status Register DR6 Trap Vector #DB Identification |
| 4059 | `PENDIENTE` | Época CLXXXVI (Tests #3996 - #4005): Motor Runtime WebAssembly (WASM) en Rust puro no_std | Syscall sys_ptrace Process Attachment (PTRACE_ATTACH / DETACH) |
| 4060 | `PENDIENTE` | Época CLXXXVI (Tests #3996 - #4005): Motor Runtime WebAssembly (WASM) en Rust puro no_std | Syscall sys_ptrace Memory Peek & Poke (PTRACE_PEEKTEXT / POKETEXT) |
| 4061 | `PENDIENTE` | Época CLXXXVI (Tests #3996 - #4005): Motor Runtime WebAssembly (WASM) en Rust puro no_std | Single-Step Execution Mode via EFLAGS Trap Flag (TF) |
| 4062 | `PENDIENTE` | Época CLXXXVI (Tests #3996 - #4005): Motor Runtime WebAssembly (WASM) en Rust puro no_std | Process Register Context Read & Write (PTRACE_GETREGS / SETREGS) |
| 4066 | `PENDIENTE` | Época CXCIII: Intel HDA & PipeWire Audio Mixer (Tests 4066 to 4075) | Intel HDA Controller MMIO Offset & GCTL Reset |
| 4067 | `PENDIENTE` | Época CXCIII: Intel HDA & PipeWire Audio Mixer (Tests 4066 to 4075) | Intel HDA Codec State Status (STATESTS) Enumeration |
| 4068 | `PENDIENTE` | Época CXCIII: Intel HDA & PipeWire Audio Mixer (Tests 4066 to 4075) | Buffer Descriptor List (BDL) 4-Period Ring Buffer |
| 4069 | `PENDIENTE` | Época CXCIII: Intel HDA & PipeWire Audio Mixer (Tests 4066 to 4075) | Link Position In Buffer (LPIB) DMA Tracking |
| 4070 | `PENDIENTE` | Época CXCIII: Intel HDA & PipeWire Audio Mixer (Tests 4066 to 4075) | Audio Format 48kHz 16-bit Stereo (0x0011) Packing |
| 4073 | `PENDIENTE` | Época CXCIII: Intel HDA & PipeWire Audio Mixer (Tests 4066 to 4075) | ALSA Device Nodes (/dev/snd/pcmC0D0p, /dev/snd/controlC0) |
| 4096 | `SIN-SUSTRATO` (T-130) | Época CXCVI: MicroVM Native x86-64 Hypervisor & VMX (Tests 4096 to 4105) | CPUID VMX Extension Detection (CPUID.1:ECX[5]) |
| 4097 | `SIN-SUSTRATO` (T-130) | Época CXCVI: MicroVM Native x86-64 Hypervisor & VMX (Tests 4096 to 4105) | CR4.VMXE Bit Enablement & VMXON 4KB Region |
| 4098 | `SIN-SUSTRATO` (T-130) | Época CXCVI: MicroVM Native x86-64 Hypervisor & VMX (Tests 4096 to 4105) | VMCS Page Allocation & Revision ID Initialization |
| 4099 | `SIN-SUSTRATO` (T-130) | Época CXCVI: MicroVM Native x86-64 Hypervisor & VMX (Tests 4096 to 4105) | VMCS Host-State Fields (HOST_RIP, HOST_RSP, HOST_CR3) |
| 4100 | `SIN-SUSTRATO` (T-130) | Época CXCVI: MicroVM Native x86-64 Hypervisor & VMX (Tests 4096 to 4105) | VMCS Guest-State Fields (GUEST_RIP, GUEST_RSP, GUEST_CR3) |
| 4106 | `PENDIENTE` | Época CXCVII: USB 3.0 xHCI, BOT SCSI & Automount (Tests 4106 to 4115) | USB 3.0 xHCI PCI Class (0x0C) & Subclass (0x03) Verification |
| 4107 | `PENDIENTE` | Época CXCVII: USB 3.0 xHCI, BOT SCSI & Automount (Tests 4106 to 4115) | Command Block Wrapper (CBW) Signature 0x43425355 ('USBC') |
| 4108 | `PENDIENTE` | Época CXCVII: USB 3.0 xHCI, BOT SCSI & Automount (Tests 4106 to 4115) | Command Status Wrapper (CSW) Signature 0x53425355 ('USBS') |
| 4109 | `PENDIENTE` | Época CXCVII: USB 3.0 xHCI, BOT SCSI & Automount (Tests 4106 to 4115) | SCSI READ(10) CDB Packet Construction & LBA Packing |
| 4110 | `PENDIENTE` | Época CXCVII: USB 3.0 xHCI, BOT SCSI & Automount (Tests 4106 to 4115) | SCSI WRITE(10) CDB Packet Construction & Buffer Size |
| 4111 | `PENDIENTE` | Época CXCVII: USB 3.0 xHCI, BOT SCSI & Automount (Tests 4106 to 4115) | SCSI INQUIRY (0x12) Standard Device Descriptor (36 bytes) |
| 4112 | `PENDIENTE` | Época CXCVII: USB 3.0 xHCI, BOT SCSI & Automount (Tests 4106 to 4115) | SCSI READ CAPACITY (10) Logical Block Address Query |
| 4113 | `PENDIENTE` | Época CXCVII: USB 3.0 xHCI, BOT SCSI & Automount (Tests 4106 to 4115) | USB Mass Storage Device Node Creation /dev/sdb |
| 4114 | `PENDIENTE` | Época CXCVII: USB 3.0 xHCI, BOT SCSI & Automount (Tests 4106 to 4115) | Kernel USB Hotplug Event Dispatch & State Transition |
| 4123 | `PENDIENTE` | Época CXCVIII: Reproducible Nix-style Package Store & DAG (Tests 4116 to 4125) | Cryptographic Signature Verification over Manifest |
| 4126 | `PENDIENTE` | Época CXCIX: Wayland xdg-shell & XWayland Compatibility (Tests 4126 to 4135) | Unix Domain Socket Wayland Endpoint /run/user/1000/wayland-0 |
| 4127 | `PENDIENTE` | Época CXCIX: Wayland xdg-shell & XWayland Compatibility (Tests 4126 to 4135) | Protocol Interface Registry Binding (wl_compositor & wl_shm) |
| 4128 | `PENDIENTE` | Época CXCIX: Wayland xdg-shell & XWayland Compatibility (Tests 4126 to 4135) | XDG Shell Surface Lifecycle (xdg_wm_base & xdg_toplevel) |
| 4129 | `PENDIENTE` | Época CXCIX: Wayland xdg-shell & XWayland Compatibility (Tests 4126 to 4135) | Toplevel Window State Transitions (Normal, Maximized, Fullscreen) |
| 4130 | `PENDIENTE` | Época CXCIX: Wayland xdg-shell & XWayland Compatibility (Tests 4126 to 4135) | Shared Memory Buffer (wl_shm) Zero-Copy Frame Submission |
| 4131 | `PENDIENTE` | Época CXCIX: Wayland xdg-shell & XWayland Compatibility (Tests 4126 to 4135) | Compositor Damage Tracking & Frame Callback Synchronization |
| 4132 | `SIN-SUSTRATO` (T-006) | Época CXCIX: Wayland xdg-shell & XWayland Compatibility (Tests 4126 to 4135) | XWayland X11 Socket Listening /tmp/.X11-unix/X0 (DISPLAY=:0) |
| 4133 | `SIN-SUSTRATO` (T-006) | Época CXCIX: Wayland xdg-shell & XWayland Compatibility (Tests 4126 to 4135) | X11 Protocol Request Translation to Wayland Surface |
| 4134 | `SIN-SUSTRATO` (T-006) | Época CXCIX: Wayland xdg-shell & XWayland Compatibility (Tests 4126 to 4135) | Multi-Seat Input Event Dispatch (Pointer, Keyboard Focus) |
| 4140 | `PENDIENTE` | Época CC: Completely Fair Scheduler (CFS) & RCU (Tests 4136 to 4145) | Latency-Sensitive Interactive Thread Preemption |
| 4141 | `SIN-SUSTRATO` (T-075) | Época CC: Completely Fair Scheduler (CFS) & RCU (Tests 4136 to 4145) | RCU Read-Side Critical Section Lockless Concurrency |
| 4143 | `SIN-SUSTRATO` (T-075) | Época CC: Completely Fair Scheduler (CFS) & RCU (Tests 4136 to 4145) | Synchronous Grace Period Barrier (synchronize_rcu) |
| 4144 | `SIN-SUSTRATO` (T-075) | Época CC: Completely Fair Scheduler (CFS) & RCU (Tests 4136 to 4145) | Deferred Memory Reclamation Callbacks (call_rcu) |
| 4146 | `PENDIENTE` | Época CCI: Red IPv6, WireGuard VPN & eBPF/XDP (Tests 4146 to 4155) | IPv6 Header Format & Version 6 Field (0x86DD) |
| 4147 | `PENDIENTE` | Época CCI: Red IPv6, WireGuard VPN & eBPF/XDP (Tests 4146 to 4155) | IPv6 Link-Local Address EUI-64 Derivation (fe80::) |
| 4148 | `PENDIENTE` | Época CCI: Red IPv6, WireGuard VPN & eBPF/XDP (Tests 4146 to 4155) | Neighbor Discovery Protocol (NDP) Solicitation & Advertisement |
| 4149 | `PENDIENTE` | Época CCI: Red IPv6, WireGuard VPN & eBPF/XDP (Tests 4146 to 4155) | ICMPv6 Echo Request & Pseudo-Header Checksum Verification |
| 4153 | `SIN-SUSTRATO` (T-200) | Época CCI: Red IPv6, WireGuard VPN & eBPF/XDP (Tests 4146 to 4155) | eBPF/XDP Hook Registration on Intel e1000 Driver |
| 4154 | `SIN-SUSTRATO` (T-200) | Época CCI: Red IPv6, WireGuard VPN & eBPF/XDP (Tests 4146 to 4155) | eBPF/XDP Actions (XDP_PASS, XDP_DROP, XDP_REDIRECT) |
| 4162 | `PENDIENTE` | Época CCII: Vulkan 1.3 ICD, Shaders SPIR-V & Efectos Wayland (Tests 4156 to 4165) | Parametric Drop Shadow Alpha Attenuation on xdg_toplevel |
| 4176 | `PENDIENTE` | Época CCIV: Self-Hosting Autónomo, Gestor Tiling Sway/i3 & Terminal Multiplexor (Tests 417 | Self-Hosting Native Compiler Pipeline Verification (/bin/portix-cc) |
| 4177 | `PENDIENTE` | Época CCIV: Self-Hosting Autónomo, Gestor Tiling Sway/i3 & Terminal Multiplexor (Tests 417 | Self-Hosting Dynamic Linker & Runtime Verification (/bin/ld-portix) |
| 4179 | `PENDIENTE` | Época CCIV: Self-Hosting Autónomo, Gestor Tiling Sway/i3 & Terminal Multiplexor (Tests 417 | Binary Space Partitioning (BSP) Screen Tiling Geometry Calculation |
| 4180 | `PENDIENTE` | Época CCIV: Self-Hosting Autónomo, Gestor Tiling Sway/i3 & Terminal Multiplexor (Tests 417 | Dynamic Window Insertion & Split Direction (Horizontal vs Vertical) |
| 4181 | `PENDIENTE` | Época CCIV: Self-Hosting Autónomo, Gestor Tiling Sway/i3 & Terminal Multiplexor (Tests 417 | Zero-Overlap Window Partitioning on 1024x768 Display |
| 4182 | `PENDIENTE` | Época CCIV: Self-Hosting Autónomo, Gestor Tiling Sway/i3 & Terminal Multiplexor (Tests 417 | Directional Focus Navigation Across Tiled Workspaces |
| 4206 | `PENDIENTE` | Época CCIV: Self-Hosting Autónomo, Gestor Tiling Sway/i3 & Terminal Multiplexor (Tests 417 | IPv6 Longest Prefix Match (LPM) Arbitrary Bitmask Algorithm |
| 4207 | `PENDIENTE` | Época CCIV: Self-Hosting Autónomo, Gestor Tiling Sway/i3 & Terminal Multiplexor (Tests 417 | Dynamic Route Table Updates with Metric and Lifetime Expiry |
| 4208 | `PENDIENTE` | Época CCIV: Self-Hosting Autónomo, Gestor Tiling Sway/i3 & Terminal Multiplexor (Tests 417 | RFC 8200 IPv6 Next Header 44 Fragment Header Encoding |
| 4209 | `PENDIENTE` | Época CCIV: Self-Hosting Autónomo, Gestor Tiling Sway/i3 & Terminal Multiplexor (Tests 417 | IPv6 Packet Segmentation into MTU-Bounded Fragment Frames |
| 4210 | `PENDIENTE` | Época CCIV: Self-Hosting Autónomo, Gestor Tiling Sway/i3 & Terminal Multiplexor (Tests 417 | Out-of-Order Fragment Reassembly and Total Length Verification |
| 4211 | `PENDIENTE` | Época CCIV: Self-Hosting Autónomo, Gestor Tiling Sway/i3 & Terminal Multiplexor (Tests 417 | Fragment Identifier Generation and Collision Avoidance |
| 4212 | `PENDIENTE` | Época CCIV: Self-Hosting Autónomo, Gestor Tiling Sway/i3 & Terminal Multiplexor (Tests 417 | Raw IPv6 Sockets (AF_INET6 SOCK_RAW) Descriptor Creation |
| 4213 | `PENDIENTE` | Época CCIV: Self-Hosting Autónomo, Gestor Tiling Sway/i3 & Terminal Multiplexor (Tests 417 | ICMPv6 Packet Injection and Direct Header Sniffing via Raw Sockets |
| 4226 | `SIN-SUSTRATO` (T-195) | Época CCIV: Self-Hosting Autónomo, Gestor Tiling Sway/i3 & Terminal Multiplexor (Tests 417 | io_uring Submission & Completion Queue Ring Buffers Memory Mapping |
| 4227 | `PENDIENTE` | Época CCIV: Self-Hosting Autónomo, Gestor Tiling Sway/i3 & Terminal Multiplexor (Tests 417 | IORING_OP_NOP Asynchronous Batch Processing |
| 4228 | `PENDIENTE` | Época CCIV: Self-Hosting Autónomo, Gestor Tiling Sway/i3 & Terminal Multiplexor (Tests 417 | IORING_OP_READV & WRITEV Zero-Copy Vectored I/O |
| 4229 | `PENDIENTE` | Época CCIV: Self-Hosting Autónomo, Gestor Tiling Sway/i3 & Terminal Multiplexor (Tests 417 | memfd_create Anonymous File Descriptor Allocation |
| 4230 | `PENDIENTE` | Época CCIV: Self-Hosting Autónomo, Gestor Tiling Sway/i3 & Terminal Multiplexor (Tests 417 | memfd F_ADD_SEALS File Sealing (F_SEAL_SHRINK \| F_SEAL_GROW) |
| 4233 | `SIN-SUSTRATO` (T-195) | Época CCIV: Self-Hosting Autónomo, Gestor Tiling Sway/i3 & Terminal Multiplexor (Tests 417 | io_uring Async Epoll Notification Bridge (IORING_OP_POLL_ADD) |
| 4234 | `PENDIENTE` | Época CCIV: Self-Hosting Autónomo, Gestor Tiling Sway/i3 & Terminal Multiplexor (Tests 417 | Non-Blocking CQE Event Retrieval without Context Switch Overhead |
| 4246 | `PENDIENTE` | Época CCIV: Self-Hosting Autónomo, Gestor Tiling Sway/i3 & Terminal Multiplexor (Tests 417 | BootSlot Dual Architecture Definition (SlotA vs SlotB) |
| 4247 | `PENDIENTE` | Época CCIV: Self-Hosting Autónomo, Gestor Tiling Sway/i3 & Terminal Multiplexor (Tests 417 | Atomic Slot Stage Update and Pending Verification Flag |
| 4248 | `PENDIENTE` | Época CCIV: Self-Hosting Autónomo, Gestor Tiling Sway/i3 & Terminal Multiplexor (Tests 417 | Boot Attempt Counter and Threshold Guard (3 Attempts Max) |
| 4249 | `PENDIENTE` | Época CCIV: Self-Hosting Autónomo, Gestor Tiling Sway/i3 & Terminal Multiplexor (Tests 417 | Automatic Boot Fallback Trigger (Rollback to Known Good Slot) |
| 4250 | `PENDIENTE` | Época CCIV: Self-Hosting Autónomo, Gestor Tiling Sway/i3 & Terminal Multiplexor (Tests 417 | Mark Boot Successful Handshake on Healthy Desktop Launch |
| 4252 | `PENDIENTE` | Época CCIV: Self-Hosting Autónomo, Gestor Tiling Sway/i3 & Terminal Multiplexor (Tests 417 | GPT Partition GUID Header Verification for Slot A/B |
| 4256 | `PENDIENTE` | Época CCIV: Self-Hosting Autónomo, Gestor Tiling Sway/i3 & Terminal Multiplexor (Tests 417 | Storage Target Device Discovery (ATA, AHCI, NVMe) |
| 4258 | `PENDIENTE` | Época CCIV: Self-Hosting Autónomo, Gestor Tiling Sway/i3 & Terminal Multiplexor (Tests 417 | Automatic Disk Partitioning Table Generation (MBR / GPT) |
| 4260 | `PENDIENTE` | Época CCIV: Self-Hosting Autónomo, Gestor Tiling Sway/i3 & Terminal Multiplexor (Tests 417 | Target ESP FAT32 Formatter for UEFI Firmware Bootstrapping |
| 4263 | `PENDIENTE` | Época CCIV: Self-Hosting Autónomo, Gestor Tiling Sway/i3 & Terminal Multiplexor (Tests 417 | Post-Install Boot Sector Sync and BIOS Stage1 Pointers |
| 4264 | `PENDIENTE` | Época CCIV: Self-Hosting Autónomo, Gestor Tiling Sway/i3 & Terminal Multiplexor (Tests 417 | Guided Userland Installation Script & CLI Wrapper |
| 4266 | `SIN-SUSTRATO` (T-201) | Época CCIV: Self-Hosting Autónomo, Gestor Tiling Sway/i3 & Terminal Multiplexor (Tests 417 | CLONE_NEWNS Mount Namespace Isolation Bitmask Verification |
| 4267 | `SIN-SUSTRATO` (T-201) | Época CCIV: Self-Hosting Autónomo, Gestor Tiling Sway/i3 & Terminal Multiplexor (Tests 417 | CLONE_NEWUTS Hostname and Domainname Separation |
| 4268 | `SIN-SUSTRATO` (T-201) | Época CCIV: Self-Hosting Autónomo, Gestor Tiling Sway/i3 & Terminal Multiplexor (Tests 417 | CLONE_NEWPID Process ID Virtualization (Child PID 1) |
| 4270 | `SIN-SUSTRATO` (T-201) | Época CCIV: Self-Hosting Autónomo, Gestor Tiling Sway/i3 & Terminal Multiplexor (Tests 417 | sys_unshare Detaching Active Process Calling Namespace |
| 4271 | `SIN-SUSTRATO` (T-201) | Época CCIV: Self-Hosting Autónomo, Gestor Tiling Sway/i3 & Terminal Multiplexor (Tests 417 | sys_unshare Invalid Flags Rejection with -EINVAL |
| 4272 | `SIN-SUSTRATO` (T-201) | Época CCIV: Self-Hosting Autónomo, Gestor Tiling Sway/i3 & Terminal Multiplexor (Tests 417 | sys_setns Attachment to Open Namespace File Descriptor |
| 4273 | `PENDIENTE` | Época CCIV: Self-Hosting Autónomo, Gestor Tiling Sway/i3 & Terminal Multiplexor (Tests 417 | sys_setns Closed Descriptor Rejection with -EBADF |
| 4274 | `PENDIENTE` | Época CCIV: Self-Hosting Autónomo, Gestor Tiling Sway/i3 & Terminal Multiplexor (Tests 417 | sys_pivot_root Atomic Chroot and Old Root Stashing |
| 4278 | `SIN-SUSTRATO` (T-201) | Época CCIV: Self-Hosting Autónomo, Gestor Tiling Sway/i3 & Terminal Multiplexor (Tests 417 | cgroups v2 cpu.max Quota and Period Enforcement |
| 4279 | `SIN-SUSTRATO` (T-201) | Época CCIV: Self-Hosting Autónomo, Gestor Tiling Sway/i3 & Terminal Multiplexor (Tests 417 | cgroups v2 memory.max High Watermark Limit Accounting |
| 4280 | `SIN-SUSTRATO` (T-201) | Época CCIV: Self-Hosting Autónomo, Gestor Tiling Sway/i3 & Terminal Multiplexor (Tests 417 | cgroups v2 pids.max Fork Bomb Prevention Guard |
| 4283 | `SIN-SUSTRATO` (T-201) | Época CCIV: Self-Hosting Autónomo, Gestor Tiling Sway/i3 & Terminal Multiplexor (Tests 417 | cgroups v2 Memory Reclamation on Container Teardown |
| 4286 | `SIN-SUSTRATO` (T-079) | Época CCIV: Self-Hosting Autónomo, Gestor Tiling Sway/i3 & Terminal Multiplexor (Tests 417 | SECCOMP_RET_ALLOW Default Whitelist Passthrough |
| 4287 | `SIN-SUSTRATO` (T-079) | Época CCIV: Self-Hosting Autónomo, Gestor Tiling Sway/i3 & Terminal Multiplexor (Tests 417 | SECCOMP_RET_KILL Immediate Malicious Process Termination |
| 4288 | `SIN-SUSTRATO` (T-079) | Época CCIV: Self-Hosting Autónomo, Gestor Tiling Sway/i3 & Terminal Multiplexor (Tests 417 | SECCOMP_RET_ERRNO Graceful EPERM Error Simulation |
| 4289 | `SIN-SUSTRATO` (T-079) | Época CCIV: Self-Hosting Autónomo, Gestor Tiling Sway/i3 & Terminal Multiplexor (Tests 417 | Seccomp-BPF Instruction Filter Compilation and Matching |
| 4290 | `PENDIENTE` | Época CCIV: Self-Hosting Autónomo, Gestor Tiling Sway/i3 & Terminal Multiplexor (Tests 417 | Landlock Filesystem Rule Definition (LANDLOCK_ACCESS_FS) |
| 4291 | `PENDIENTE` | Época CCIV: Self-Hosting Autónomo, Gestor Tiling Sway/i3 & Terminal Multiplexor (Tests 417 | Landlock Path Confinement for Sensitive Directories (/etc) |
| 4292 | `PENDIENTE` | Época CCIV: Self-Hosting Autónomo, Gestor Tiling Sway/i3 & Terminal Multiplexor (Tests 417 | Landlock Sandbox Enforcement on Read/Write Permissions |
| 4293 | `PENDIENTE` | Época CCIV: Self-Hosting Autónomo, Gestor Tiling Sway/i3 & Terminal Multiplexor (Tests 417 | Privilege Escalation Prevention (PR_SET_NO_NEW_PRIVS) |
| 4294 | `PENDIENTE` | ÉPOCA CCXV: Sandboxing Seccomp-BPF & Landlock LSM de Confinamiento de  | Seccomp Filter Inheritance on Fork |
| 4321 | `PENDIENTE` | Época CCIV: Self-Hosting Autónomo, Gestor Tiling Sway/i3 & Terminal Multiplexor (Tests 417 | Display Screen Blanking and VESA DPMS Standby Mode |
| 4356 | `SIN-SUSTRATO` (T-130) | Época CCIV: Self-Hosting Autónomo, Gestor Tiling Sway/i3 & Terminal Multiplexor (Tests 417 | CPUID Hardware Virtualization Feature Flag Detection (VMX / SVM) |
| 4357 | `SIN-SUSTRATO` (T-130) | Época CCIV: Self-Hosting Autónomo, Gestor Tiling Sway/i3 & Terminal Multiplexor (Tests 417 | MSR IA32_FEATURE_CONTROL Lock and VMXON Enablement |
| 4358 | `SIN-SUSTRATO` (T-130) | Época CCIV: Self-Hosting Autónomo, Gestor Tiling Sway/i3 & Terminal Multiplexor (Tests 417 | VMXON Region 4KB Page Alignment and Physical Pointer Setup |
| 4359 | `SIN-SUSTRATO` (T-130) | Época CCIV: Self-Hosting Autónomo, Gestor Tiling Sway/i3 & Terminal Multiplexor (Tests 417 | VMCS Structure Initialization and Revision ID Matching |
| 4360 | `SIN-SUSTRATO` (T-130) | Época CCIV: Self-Hosting Autónomo, Gestor Tiling Sway/i3 & Terminal Multiplexor (Tests 417 | VMCS Guest State Setup (CS, SS, DS, ES, CR0, CR3, CR4, RIP, RSP) |
| 4361 | `SIN-SUSTRATO` (T-130) | Época CCIV: Self-Hosting Autónomo, Gestor Tiling Sway/i3 & Terminal Multiplexor (Tests 417 | VMCS Host State Setup (Host Segment Selectors, CR3, RIP, RSP) |
| 4362 | `SIN-SUSTRATO` (T-130) | Época CCIV: Self-Hosting Autónomo, Gestor Tiling Sway/i3 & Terminal Multiplexor (Tests 417 | VMPTRLD Pointer Activation and VMCS Cache Loading |
| 4366 | `SIN-SUSTRATO` (T-130) | Época CCIV: Self-Hosting Autónomo, Gestor Tiling Sway/i3 & Terminal Multiplexor (Tests 417 | /dev/kvm Character Device Node Registration and Major/Minor |
| 4367 | `SIN-SUSTRATO` (T-130) | Época CCIV: Self-Hosting Autónomo, Gestor Tiling Sway/i3 & Terminal Multiplexor (Tests 417 | KVM_GET_API_VERSION Conformance Handshake (Version 12) |
| 4368 | `SIN-SUSTRATO` (T-130) | Época CCIV: Self-Hosting Autónomo, Gestor Tiling Sway/i3 & Terminal Multiplexor (Tests 417 | KVM_CREATE_VM Virtual Machine Instance Creation Ioctl |
| 4369 | `SIN-SUSTRATO` (T-130) | Época CCIV: Self-Hosting Autónomo, Gestor Tiling Sway/i3 & Terminal Multiplexor (Tests 417 | KVM_SET_USER_MEMORY_REGION Guest Physical Memory Mapping |
| 4371 | `SIN-SUSTRATO` (T-130) | Época CCIV: Self-Hosting Autónomo, Gestor Tiling Sway/i3 & Terminal Multiplexor (Tests 417 | KVM_CREATE_VCPU Virtual Core Allocation and ID Binding |
| 4372 | `SIN-SUSTRATO` (T-130) | Época CCIV: Self-Hosting Autónomo, Gestor Tiling Sway/i3 & Terminal Multiplexor (Tests 417 | KVM_RUN Execution Loop and VM-Exit Reason Translation |
| 4419 | `SIN-SUSTRATO` (T-200) | Época CCIV: Self-Hosting Autónomo, Gestor Tiling Sway/i3 & Terminal Multiplexor (Tests 417 | eBPF Dynamic Tracepoint Registry and Context Dispatcher |
| 4420 | `SIN-SUSTRATO` (T-200) | Época CCIV: Self-Hosting Autónomo, Gestor Tiling Sway/i3 & Terminal Multiplexor (Tests 417 | eBPF BPF_MAP_TYPE_HASH Real-Time Metrics Aggregator |
| 4422 | `SIN-SUSTRATO` (T-200) | Época CCIV: Self-Hosting Autónomo, Gestor Tiling Sway/i3 & Terminal Multiplexor (Tests 417 | Syscall Latency Histogram Profiling via eBPF Engine |
| 4546 | `SIN-SUSTRATO` (T-204) | Época CCXLI: Ultra-Rendimiento Microarquitectónico de CPU & HugePages | Transparent Huge Pages (THP) 2MB Mapping |
| 4547 | `SIN-SUSTRATO` (T-204) | Época CCXLI: Ultra-Rendimiento Microarquitectónico de CPU & HugePages | Massive 1GB HugePages Continuous Allocation |
| 4556 | `SIN-SUSTRATO` (T-125) | Época CCXLII: Pila Gráfica Nativa DRM/KMS en Rust | DRM/KMS Primary Connector Detection (eDP & HDMI) |
| 4560 | `SIN-SUSTRATO` (T-125) | Época CCXLII: Pila Gráfica Nativa DRM/KMS en Rust | Primary and Hardware Cursor Plane PlaneType Multiplexing |
| 4561 | `PENDIENTE` | Época CCXLII: Pila Gráfica Nativa DRM/KMS en Rust | CRTC VBlank Counter and Vertical Blank Synchronization |
| 4582 | `PENDIENTE` | Época CCXLIV: Toolkit GUI Reactivo Portix-UI & Temas Dinámicos | Multi-Window Z-Ordering and Focus Elevation Tracking |
| 4583 | `PENDIENTE` | Época CCXLIV: Toolkit GUI Reactivo Portix-UI & Temas Dinámicos | Damage Tracking and Partial Dirty Rectangles Redraw |
| 4609 | `SIN-SUSTRATO` (T-155) | Época CCXLVII: Telemetría de Sistema Portix-Monitor & Portix-Settings | Interactive Process Table CFS Priority Nice Adjustment |
| 4610 | `PENDIENTE` | Época CCXLVII: Telemetría de Sistema Portix-Monitor & Portix-Settings | Process Signal Dispatch and Termination (Kill) |
| 4637 | `SIN-SUSTRATO` (T-201) | Época CCL: Ecosistema Flatpak & Contenedores OCI Ligeros | Shared-Kernel Namespaces Isolation (PID, Mount, Net, IPC, UTS) |
| 4638 | `SIN-SUSTRATO` (T-201) | Época CCL: Ecosistema Flatpak & Contenedores OCI Ligeros | cgroups v2 Hierarchical CPU and Memory Hard Caps |
| 4639 | `SIN-SUSTRATO` (T-201) | Época CCL: Ecosistema Flatpak & Contenedores OCI Ligeros | Virtual Ethernet Pair (veth) and Private Bridge Networking |
| 4642 | `SIN-SUSTRATO` (T-079) | Época CCL: Ecosistema Flatpak & Contenedores OCI Ligeros | Seccomp-BPF Syscall Filter Enforcement on Ring-3 Apps |
| 4709 | `SIN-SUSTRATO` (T-201) | Época CCLVII: Orquestación Ligera de Contenedores pbox | Dedicated cgroups v2 Memory & CPU Hard Limits per Service |
| 4747 | `SIN-SUSTRATO` (T-201) | Época CCLXI: Expansión de Linux ABI 450+ Syscalls & clone3 | clone3 Direct Insertion into cgroups v2 Hierarchy (CLONE_INTO_CGROUP) |
| 4748 | `PENDIENTE` | Época CCLXI: Expansión de Linux ABI 450+ Syscalls & clone3 | Deterministic Process Descriptors (pidfd_open Syscall 434) |
| 4749 | `PENDIENTE` | Época CCLXI: Expansión de Linux ABI 450+ Syscalls & clone3 | pidfd_send_signal Target Verification Without Race Conditions |
| 4750 | `PENDIENTE` | Época CCLXI: Expansión de Linux ABI 450+ Syscalls & clone3 | pidfd_getfd Descriptor Duplication Across Process Boundaries |
| 4751 | `PENDIENTE` | Época CCLXI: Expansión de Linux ABI 450+ Syscalls & clone3 | fanotify_init and fanotify_mark VFS Event Monitoring (Syscall 301) |
| 4752 | `PENDIENTE` | Época CCLXI: Expansión de Linux ABI 450+ Syscalls & clone3 | statx Modern File Metadata with Extended Timestamp Attributes |
| 4753 | `PENDIENTE` | Época CCLXI: Expansión de Linux ABI 450+ Syscalls & clone3 | memfd_create with File Sealing (F_SEAL_GROW, F_SEAL_WRITE) |
| 4754 | `PENDIENTE` | Época CCLXI: Expansión de Linux ABI 450+ Syscalls & clone3 | copy_file_range Accelerated In-Kernel Cross-VFS Transfer |
| 4756 | `PENDIENTE` | Época CCLXII: futex_waitv (FUTEX2) & Sincronización Proton Gaming | Vectorized Multiple Futex Waiting (futex_waitv Syscall 449) |
| 4757 | `PENDIENTE` | Época CCLXII: futex_waitv (FUTEX2) & Sincronización Proton Gaming | High-Resolution Monotonic Futex Timeout Evaluation |
| 4762 | `SIN-SUSTRATO` (T-155) | Época CCLXII: futex_waitv (FUTEX2) & Sincronización Proton Gaming | Real-time Mutex Priority Inheritance Protocol Enforcement |
| 4763 | `PENDIENTE` | Época CCLXII: futex_waitv (FUTEX2) & Sincronización Proton Gaming | Atomic Robust Futex Recovery upon Abnormal Thread Termination |
| 4766 | `SIN-SUSTRATO` (T-195) | Época CCLXIII: io_uring de Alto Rendimiento & Netlink AF_NETLINK | io_uring_setup Submission and Completion Queue Rings (SQ/CQ) |
| 4767 | `PENDIENTE` | Época CCLXIII: io_uring de Alto Rendimiento & Netlink AF_NETLINK | Asynchronous Non-Blocking Zero-Copy File Read/Write Operations |
| 4773 | `PENDIENTE` | Época CCLXIII: io_uring de Alto Rendimiento & Netlink AF_NETLINK | /proc/cpuinfo and /proc/meminfo Deterministic Format Parity |
| 4774 | `SIN-SUSTRATO` (T-125) | Época CCLXIII: io_uring de Alto Rendimiento & Netlink AF_NETLINK | /sys/class/drm Hardware Connector and Mode Introspection |
| 4856 | `PENDIENTE` | Época CCLXXII: Épica 27 — Sistema Base Inmutable con Particionado Dual A/B | Dual A/B Partitioning Architecture (Active Slot A / Staged Slot B) |
| 4858 | `PENDIENTE` | Época CCLXXII: Épica 27 — Sistema Base Inmutable con Particionado Dual A/B | Atomic Bootloader Slot Pointer Commutation on Next Cold Reboot |
| 4860 | `SIN-SUSTRATO` (T-009) | Época CCLXXII: Épica 27 — Sistema Base Inmutable con Particionado Dual A/B | Hardware Watchdog Auto-Rollback to Prior Slot after 2 Boot Failures |
