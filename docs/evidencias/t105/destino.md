# T-105: destino de cada `PENDIENTE` y `RESUMEN-DE-EPOCA` de `test_posix`

> **Estado:** vigente · **Depende de:** `userland/bin/test_posix/src/main.rs`, `scripts/headless_runner.py` · **Revisado:** pendiente (T-105)

Antes de T-105, `test_posix` tenía **1618** pruebas fuera del cómputo que no eran `SIN-SUSTRATO`: **1399** `PENDIENTE` y **219** `RESUMEN-DE-EPOCA`. Casi todas eran solo un título: un `println!` sin ninguna comprobación detrás. Solo 9 tenían código. Esta tabla da el destino de cada una.

**Criterio (decisión del usuario, 2026-12-17):**

- Se borran los 219 `RESUMEN-DE-EPOCA`.
- Se borra todo título que sea vago, que nombre algo que Portix no tiene o que ya cubra una prueba que cuenta.
- Lo que Portix no tiene se **borra**; no pasa a `SIN-SUSTRATO`. Si el subsistema llega, su ticket trae sus pruebas.
- Se convierten en pruebas que pueden fallar las que nombran un comportamiento concreto de Portix sin cubrir.

**Lotes:**

| Lote | Qué | Commit |
|---|---|---|
| 1 | Se borran los `RESUMEN-DE-EPOCA`, los títulos vagos y lo que Portix no tiene | `72f603c`. Suite local: 3185/3185/0; el runner da `test_posix: 1146 pruebas fuera del computo (PENDIENTE=572, SIN-SUSTRATO=574)` |
| 3 | Llamadas al sistema: de 91 `PENDIENTE`, 81 se borran y 10 pasan a contar (2743, 2823, 2839-2841, 4018, 4019, 4056-4058). Siete de las 98 del plan ya se habían borrado en el lote 1 | `0d178ef`. Suite local: 3195/3195/0; el runner da `test_posix: 1055 pruebas fuera del computo (PENDIENTE=481, SIN-SUSTRATO=574)` |
| 2 | Herramientas y shell: de 166 `PENDIENTE`, 139 se borran, 23 pasan a contar en `test_posix` (2906-2912, 2914, 2927, 2928, 2930-2933, 2939, 2940, 2993, 3057, 3060, 3062, 3960-3962) y 4 pasan a seis comprobaciones de `make` en el runner (2898, 2901-2903) | `f36d5cd`. Suite local: 3224/3224/0; el runner da `test_posix: 889 pruebas fuera del computo (PENDIENTE=315, SIN-SUSTRATO=574)` |
| 4 | Red, DNS, IPv6 y criptografía: de 79 `PENDIENTE`, 75 se borran, 3611 pasa a contar en `test_posix` y 3 pasan a cuatro comprobaciones del runner (2749 y 2750, DHCP; 4043, SNI) | `6371ae1`. Suite local: 3229/3229/0, con el arreglo de T-254 (antes de él, dos pasadas se colgaron en la prueba T-015 y la primera falló una vez en TEST 4937, que en esta pasa); el runner da `test_posix: 810 pruebas fuera del computo (PENDIENTE=236, SIN-SUSTRATO=574)` |
| 5 | ELF dinámico, Python, discos y particiones, arranque, controladores, SMP y A/B: de 149 `PENDIENTE`, 143 se borran, 2718 se queda (ya cuenta con glibc instalada), 3031 pasa a contar en `test_posix` (una GPT de verdad en el namespace 3 del NVMe) y 4 pasan a seis comprobaciones del runner (2686-2688, `run python --test`; 3249, apagado ACPI S5) | `a035a92`. Suite local: 3237/3237/0 (la primera pasada dio 3232/3236: `python --test` destapó un defecto del intérprete con las cadenas, ya arreglado, y faltaba la 2718, que contaba); el runner da `test_posix: 662 pruebas fuera del computo (PENDIENTE=88, SIN-SUSTRATO=574)` |
| 6 | Escritorio, Wayland, audio, consola y el resto: de las 88 `PENDIENTE` que quedaban, 71 se borran y 17 pasan a dos pruebas nuevas que cuentan: TEST 5023 (3587-3594, 3936-3938, 3943, 4127, 4128, 4130, 4131: un cliente Wayland escrito a mano abre una ventana wl_shm en `portix-wl`, y el runner exige que el servidor imprima el mismo hash de píxeles que calcula el cliente) y TEST 5024 (3720: `execve` da ENOEXEC con cinco cabeceras ELF estropeadas). De las borradas, 15 nombran lógica de `portix-wm` sin punto de entrada que se pueda probar y las trae T-111; 4 viven en la consola de texto del núcleo y las trae T-112; 3 de audio las trae T-184 (los tres tickets lo anotan). Hallazgo: `/api/uptime` de `httpd` da 4200 fijo (T-258). No queda ninguna `PENDIENTE`: solo la 2718 puede imprimirlo, si falta glibc | este. Suite local: 3245/3245/0; el runner da `test_posix: 574 pruebas fuera del computo (SIN-SUSTRATO=574)` |

**Cómo se borra:**

- Un bloque `{ … }` que solo tenía pruebas borradas se borra entero, con su cabecera `// N. …`.
- En un bloque compartido con otras pruebas (las épocas tardías juntan varias líneas por bloque) se borra solo la línea `println!` de la prueba.
- En `scripts/headless_runner.py` se borra su entrada de `posix_checks`.
- Los resúmenes 2600 y 2660 cerraban descriptores de pruebas anteriores: el cierre se queda y se borra solo la línea.
- Las cabeceras de época que ya no encabezan ninguna prueba se quitan.

**Recuento:** borrada: 1554, convertida: 63, se queda: 1.

| TEST | Categoría | Título | Lote | Destino | Motivo o prueba |
|---|---|---|---|---|---|
| 365 | `PENDIENTE` | Global Memory & Page Table Heap Stress Invariance | 1 | borrada | título vago: no nombra un comportamiento comprobable |
| 2000 | `RESUMEN-DE-EPOCA` | Epoch XXXVII Grand Master Milestone | 1 | borrada | resumen de época sin prueba propia |
| 2030 | `PENDIENTE` | syslog Action 0 | 3 | borrada | ya la cubre TEST 4927 (syslog real: acción 0, acción inválida -EINVAL, búfer NULL y longitud negativa -EINVAL, búfer no escribible -EFAULT) |
| 2031 | `PENDIENTE` | syslog Bad Action EINVAL | 3 | borrada | ya la cubre TEST 4927 (syslog real: acción 0, acción inválida -EINVAL, búfer NULL y longitud negativa -EINVAL, búfer no escribible -EFAULT) |
| 2100 | `RESUMEN-DE-EPOCA` | Epoch XXXIX Grand Master Milestone | 1 | borrada | resumen de época sin prueba propia |
| 2150 | `RESUMEN-DE-EPOCA` | Epoch XL Grand Master Zero Drift | 1 | borrada | resumen de época sin prueba propia |
| 2250 | `RESUMEN-DE-EPOCA` | Epoch XLII Grand Master Zero Drift | 1 | borrada | resumen de época sin prueba propia |
| 2300 | `RESUMEN-DE-EPOCA` | Epoch XLIII Grand Master Zero Drift | 1 | borrada | resumen de época sin prueba propia |
| 2350 | `RESUMEN-DE-EPOCA` | Epoch XLIV Grand Master Zero Drift | 1 | borrada | resumen de época sin prueba propia |
| 2400 | `RESUMEN-DE-EPOCA` | Epoch XLV Grand Master Zero Drift | 1 | borrada | resumen de época sin prueba propia |
| 2450 | `RESUMEN-DE-EPOCA` | Epoch XLVI Grand Master Zero Drift | 1 | borrada | resumen de época sin prueba propia |
| 2500 | `RESUMEN-DE-EPOCA` | Epoch XLVII Grand Master Zero Drift | 1 | borrada | resumen de época sin prueba propia |
| 2550 | `RESUMEN-DE-EPOCA` | Epoch XLVIII Grand Master Zero Drift | 1 | borrada | resumen de época sin prueba propia |
| 2600 | `RESUMEN-DE-EPOCA` | Epoch XLIX Grand Master Zero Drift | 1 | borrada | resumen de época sin prueba propia |
| 2634 | `PENDIENTE` | syslog Bad Action EINVAL | 3 | borrada | ya la cubre TEST 4927 (syslog real: acción 0, acción inválida -EINVAL, búfer NULL y longitud negativa -EINVAL, búfer no escribible -EFAULT) |
| 2635 | `PENDIENTE` | syslog Action 2 Neg Len EINVAL | 3 | borrada | ya la cubre TEST 4927 (len < 0 da -EINVAL) |
| 2636 | `PENDIENTE` | syslog Action 2 Null EFAULT | 3 | borrada | ya la cubre TEST 4927; el título estaba mal: con búfer NULL Linux da -EINVAL, no -EFAULT, y así lo comprueba 4927 |
| 2637 | `PENDIENTE` | syslog Action 0 Valid 0 | 3 | borrada | ya la cubre TEST 4927 (syslog real: acción 0, acción inválida -EINVAL, búfer NULL y longitud negativa -EINVAL, búfer no escribible -EFAULT) |
| 2660 | `RESUMEN-DE-EPOCA` | Epoch LI Grand Master TCP, BSD Sockets & Ring-3 Window | 1 | borrada | resumen de época sin prueba propia |
| 2670 | `RESUMEN-DE-EPOCA` | Epoch LII Grand Master Linux ABI, C/Rust Compilers & Network Package Manager | 1 | borrada | resumen de época sin prueba propia |
| 2676 | `RESUMEN-DE-EPOCA` | Epoch LIII Grand Master Rust Calculator, Math Crate & Portix-CC | 1 | borrada | resumen de época sin prueba propia |
| 2683 | `PENDIENTE` | Standard User Project Directory Structure | 1 | borrada | título vago: no nombra un comportamiento comprobable |
| 2684 | `PENDIENTE` | Standard Rust Calculator Project Execution Simulation | 1 | borrada | título vago: no nombra un comportamiento comprobable |
| 2685 | `RESUMEN-DE-EPOCA` | Epoch LIV Grand Master Linux Concurrency ABI, TLS 1.3 & Self-Hosting | 1 | borrada | resumen de época sin prueba propia |
| 2686 | `PENDIENTE` | Python 3 Ring-3 Interpreter: Basic Arithmetic & Variables | 5 | convertida | comprobación del runner: «Python --test: aritmetica y precedencia (42+58, 12*12, 2**10)» y «las cinco pruebas del autodiagnostico pasan» (run python --test) |
| 2687 | `PENDIENTE` | Python 3 Ring-3 Interpreter: Data Structures & User Functions | 5 | convertida | comprobación del runner: «Python --test: cadenas, listas, diccionarios y funciones de usuario» (run python --test) |
| 2688 | `PENDIENTE` | Python 3 Ring-3 Interpreter: Math Module & Factorials | 5 | convertida | comprobación del runner: «Python --test: modulo math, raiz y factorial» (run python --test) |
| 2689 | `PENDIENTE` | ELF64 Dynamic Linker & ldd Inspection | 5 | borrada | ya la cubre el runner («ELF: /bin/ldd Shared Library Dependency Query» y «ELF: /bin/ld-portix Dynamic Linker Verification») |
| 2691 | `PENDIENTE` | ELF64 Dynamic Linker: AMD64 System V Relocations (GLOB_DAT, JUMP_SLOT, RELATIVE) | 5 | borrada | ya la cubre el runner (T1b: busybox dinámico (PIE) de Alpine arranca vía ld-musl por PT_INTERP; T-003 y T1c: binarios dinámicos compilados por gcc y tcc corren vía ld-musl); las reubicaciones GLOB_DAT, JUMP_SLOT y RELATIVE las resuelve ld-musl en espacio de usuario |
| 2695 | `RESUMEN-DE-EPOCA` | Epoch LV Grand Master Python 3, Dynamic Linker, Audio & Ext4 | 1 | borrada | resumen de época sin prueba propia |
| 2699 | `PENDIENTE` | HTTP/1.1 Request Header & Method Parser (GET /index.html) | 4 | borrada | ya la cubre el runner (httpd atiende el GET /api/status de curl por IPv4 e IPv6 y el de OpenSSL desde el host) |
| 2701 | `PENDIENTE` | HTTP/1.1 200 OK Response Serialization (RFC 7230) | 4 | borrada | ya la cubre el runner (curl recibe «HTTP/1.1 200 OK» de httpd con su Content-Length) |
| 2702 | `PENDIENTE` | HTTP Static Document Root File Serving | 4 | borrada | ya la cubre el runner («FAT32: /var/www/html/index.html Document Root» y el GET de httpd) |
| 2703 | `PENDIENTE` | HTTP REST API Telemetry Endpoint /api/status (JSON) | 4 | borrada | ya la cubre el runner (curl y OpenSSL piden /api/status a httpd; el cliente del host exige el JSON con "os":"Portix OS") |
| 2705 | `RESUMEN-DE-EPOCA` | Epoch LVI Grand Master TLS PKI, HTTP Daemon & SMP | 1 | borrada | resumen de época sin prueba propia |
| 2712 | `PENDIENTE` | HTTPS TLS 1.3 Server Cert & Key Presence | 4 | borrada | ya la cubre TEST 2714 (cadena real server.crt -> Portix Repo CA); y el runner (httpd sirve HTTPS con ese certificado y su clave) |
| 2716 | `PENDIENTE` | Linux Auxiliary Vector (auxv) Inspection & Validation | 5 | borrada | ya la cubre el runner («T1: sh -c anidado (execve con auxv real)») y el runner (T1b: busybox dinámico (PIE) de Alpine arranca vía ld-musl por PT_INTERP; T-003 y T1c: binarios dinámicos compilados por gcc y tcc corren vía ld-musl); ld-musl necesita AT_PHDR, AT_ENTRY y AT_BASE para arrancar |
| 2717 | `PENDIENTE` | Dynamic ELF PIE (ET_DYN) Format Validation & Load Bias | 5 | borrada | ya la cubre el runner («T1b: ld-musl mapeado en INTERP_LOAD_BASE (sesgo correcto)») y el runner (T1b: busybox dinámico (PIE) de Alpine arranca vía ld-musl por PT_INTERP; T-003 y T1c: binarios dinámicos compilados por gcc y tcc corren vía ld-musl) |
| 2718 | `PENDIENTE` | glibc no instalada en esta imagen (/lib64/ld-linux-x86-64.so.2 ausente); se verifica tras `pkg deb-add libc6` | 5 | se queda | ya es una prueba real que cuenta: TEST 2718 exige que /lib64/ld-linux-x86-64.so.2 sea un ELF64 ET_DYN x86-64 y que exista libc.so.6 de glibc (pasa en la suite: glibc la instala T-004 antes); solo imprime PENDIENTE si falta glibc |
| 2726 | `PENDIENTE` | Dynamic ELF GOT/PLT AMD64 Relocation Types | 5 | borrada | ya la cubre el runner (T1b: busybox dinámico (PIE) de Alpine arranca vía ld-musl por PT_INTERP; T-003 y T1c: binarios dinámicos compilados por gcc y tcc corren vía ld-musl); las entradas GOT/PLT las rellena ld-musl |
| 2727 | `PENDIENTE` | Standard C Dynamic Library Symbol Resolution | 5 | borrada | ya la cubre el runner (T1b: busybox dinámico (PIE) de Alpine arranca vía ld-musl por PT_INTERP; T-003 y T1c: binarios dinámicos compilados por gcc y tcc corren vía ld-musl); los símbolos de libc los resuelve ld-musl |
| 2735 | `RESUMEN-DE-EPOCA` | Epoch LIX Grand Master Dynamic Linking, PTYs, DNS & JBD2 | 1 | borrada | resumen de época sin prueba propia |
| 2736 | `PENDIENTE` | Copy-On-Write (COW) Page Protection Bit (Bit 9) & Fault Handling | 3 | borrada | ya la cubre TEST 2741, 3151 y 4904 (COW real en fork, con su refcount) |
| 2742 | `PENDIENTE` | Hardware No-Execute (NX Bit 63) Enforcement | 3 | borrada | ya la cubre TEST 4909 (NX en datos y pila, PROT_EXEC por mprotect) |
| 2743 | `PENDIENTE` | CR0.WP Supervisor Write Protection Integrity Check | 3 | convertida | con CR0.WP a 1, una syscall del hijo (read de /dev/zero) que escribe en una página COW compartida con el padre rompe la copia: el padre no ve los ceros y el hijo sí |
| 2744 | `PENDIENTE` | Page Table Translation Caching & TLB Invalidation (INVLPG) | 3 | borrada | ya la cubre TEST 2737 y 2864 (mprotect a solo lectura y munmap dan SIGSEGV al momento: sin INVLPG quedaría la traducción vieja) |
| 2748 | `PENDIENTE` | UDP Pseudo-Header & Payload RFC 768 Checksum Verification | 4 | borrada | ya la cubre TEST 2731 (DNS real contra 10.0.2.2:10053: dos registros A, CNAME con compresión y NXDOMAIN) y el runner (consulta AAAA real a [fec0::3]:53); slirp descarta los datagramas UDP con la suma mal |
| 2749 | `PENDIENTE` | DHCP Client State Machine (Init, Discovering, Requesting, Bound) | 4 | convertida | comprobación del runner: el registro serie del arranque muestra la oferta de 10.0.2.2 y la petición (Discovering -> Requesting) |
| 2750 | `PENDIENTE` | DHCP Dynamic Lease Parameters (IP, Netmask, Gateway, DNS) | 4 | convertida | comprobación del runner: el registro serie del arranque muestra la concesión: IP 10.0.2.15, máscara 255.255.255.0, pasarela 10.0.2.2 y DNS 10.0.2.3 |
| 2752 | `PENDIENTE` | NTP RFC 5905 Client Request Formatting on UDP Port 123 | 1 | borrada | no existe en Portix: no hay cliente NTP |
| 2753 | `PENDIENTE` | NTP Timestamp Conversion to UNIX Epoch | 1 | borrada | no existe en Portix: no hay cliente NTP |
| 2766 | `PENDIENTE` | Ring-3 Interactive Text Editor (/bin/pvi) | 2 | borrada | ya la cubre el runner («ELF: /bin/pvi Interactive Text Editor Test»: pvi --test recibe :q, y su identidad) |
| 2767 | `PENDIENTE` | Ring-3 Terminal Pager less (/bin/less) | 2 | borrada | ya la cubre el runner («ELF: /bin/less File Pagination» y el alias more) |
| 2768 | `PENDIENTE` | Ring-3 Terminal Pager more (/bin/more) | 1 | borrada | no existe en Portix: /bin/more no existe |
| 2769 | `PENDIENTE` | Ring-3 Shell history Command Tracking & Inspection | 2 | borrada | no existe en Portix: historial del shell (el sh no tiene orden history ni historial de líneas) |
| 2770 | `PENDIENTE` | PTY Interactive Command Pipeline | 2 | borrada | ya la cubre TEST 3959 (tubería de tres etapas) y TEST 2730 (PTY bidireccional) |
| 2771 | `PENDIENTE` | ANSI Terminal Escape Code Rendering & Raw Mode | 2 | borrada | ya la cubre TEST 4019 (modo raw del PTY: sin ICANON ni ECHO, byte a byte); el dibujo de secuencias ANSI es de la consola y del WM (lote 6) |
| 2773 | `RESUMEN-DE-EPOCA` | Multi-Epoch Stress Test: Memory, Network, Signals, VFS | 1 | borrada | resumen de época sin prueba propia |
| 2774 | `PENDIENTE` | Zero Memory Leaks, Kernel Faults & TLB Consistency | 1 | borrada | título vago: no nombra un comportamiento comprobable |
| 2775 | `RESUMEN-DE-EPOCA` | Epoch LXIII Grand Master Utilities & Stability | 1 | borrada | resumen de época sin prueba propia |
| 2790 | `PENDIENTE` | POSIX Message Queue Priority Queueing Verification | 3 | borrada | ya la cubre TEST 760 y 761 (mq_timedreceive saca primero la de más prioridad) |
| 2800 | `PENDIENTE` | Advisory Lock Contention Detection | 3 | borrada | ya la cubre TEST 2797 a 2799 y 4917 |
| 2801 | `PENDIENTE` | Range-Based Byte Locking (l_start, l_len) | 3 | borrada | ya la cubre TEST 4917 (-EAGAIN por rango, F_GETLK da pid y rango del dueño) |
| 2802 | `PENDIENTE` | Atomic Temporary File Creation with O_TMPFILE Flag | 3 | borrada | no existe en Portix: O_TMPFILE (open no lo trata; ni el VFS ni ext2 tienen inodos sin nombre) |
| 2803 | `PENDIENTE` | File Lock Cleanup on Process Descriptor Closure | 3 | borrada | ya la cubre TEST 4917 (salir y cerrar otro fd del fichero sueltan los cerrojos) |
| 2804 | `PENDIENTE` | Multiple Non-Overlapping Byte Range Locks | 3 | borrada | ya la cubre TEST 4917 (rangos partidos y varios rangos del mismo proceso) |
| 2808 | `PENDIENTE` | inotify Watch Descriptor Validation (wd >= 1) | 3 | borrada | ya la cubre TEST 821 a 830 y 2811 (wd >= 1, re-watch, EINVAL) |
| 2809 | `PENDIENTE` | inotify Event Mask Definition (IN_ACCESS, IN_MODIFY, IN_CREATE, IN_DELETE) | 3 | borrada | ya la cubre TEST 2813 y 819 a 830 (eventos de inotify) |
| 2819 | `PENDIENTE` | Structured Message Reception via sys_recvmsg | 3 | borrada | ya la cubre TEST 615 a 617 (recvmsg vectorial real) |
| 2820 | `PENDIENTE` | Passing File Descriptor across Processes using SCM_RIGHTS | 3 | borrada | ya la cubre TEST 3142 (SCM_RIGHTS: el descriptor viaja y se usa) |
| 2821 | `PENDIENTE` | Extraction of Transmitted File Descriptor in Receiver Process | 3 | borrada | ya la cubre TEST 3142 |
| 2823 | `PENDIENTE` | Verification of Caller PID and UID Matching in struct ucred | 3 | convertida | SO_PEERCRED en un socketpair AF_UNIX: pid, uid y gid del proceso y optlen 12 |
| 2826 | `PENDIENTE` | Syscall Tracer strace (/bin/strace) | 2 | borrada | ya la cubre el runner («ELF: /bin/strace Trace Execution»: strace /bin/hello) |
| 2827 | `PENDIENTE` | Network Tool netstat (/bin/netstat) | 2 | borrada | ya la cubre el runner («ELF: /bin/netstat Interface Inspection»: netstat -i lista eth0) |
| 2828 | `PENDIENTE` | CPU Reporter lscpu (/bin/lscpu) | 2 | borrada | ya la cubre el runner («ELF: /bin/lscpu Topology Query») |
| 2829 | `PENDIENTE` | Multi-Core SMP Scheduling Consistency across all Active CPUs | 1 | borrada | título vago: no nombra un comportamiento comprobable |
| 2830 | `PENDIENTE` | Memory Allocator Buddy System Verification under Concurrent Load | 1 | borrada | título vago: no nombra un comportamiento comprobable |
| 2831 | `PENDIENTE` | VFS File Descriptor Table Integrity across Process Slots | 1 | borrada | título vago: no nombra un comportamiento comprobable |
| 2832 | `PENDIENTE` | Network Stack Packet Throughput & ICMP/UDP Stability | 1 | borrada | título vago: no nombra un comportamiento comprobable |
| 2833 | `PENDIENTE` | Real-Time Signals & PTY Line Discipline Resilience | 1 | borrada | título vago: no nombra un comportamiento comprobable |
| 2834 | `PENDIENTE` | Zero Memory Leaks, Page Table Corruption or Double Frees | 1 | borrada | título vago: no nombra un comportamiento comprobable |
| 2835 | `RESUMEN-DE-EPOCA` | Epoch LXIX Grand Master 6-Epoch Completion | 1 | borrada | resumen de época sin prueba propia |
| 2839 | `PENDIENTE` | schedule_tick Per-Process FS_BASE Preservation | 3 | convertida | FS_BASE por proceso tras dormir y con un hijo que pone el suyo: ARCH_GET_FS y %fs:0 siguen siendo los del padre |
| 2840 | `PENDIENTE` | sys_clone CLONE_SETTLS Propagation to Child PCB | 3 | convertida | clone con CLONE_SETTLS: el hijo arranca con FS_BASE = tls y lee %fs:0; el padre no cambia |
| 2841 | `PENDIENTE` | AMD64 TLS Segment Register Dereference Model | 3 | convertida | mov %fs:0 lee la palabra de la base puesta con ARCH_SET_FS, en el padre y en el hijo |
| 2842 | `PENDIENTE` | GCC/Clang Stack Protector Canary Compatibility | 3 | borrada | título vago: el canario de pila en %fs:0x28 lo pone la libc; el núcleo solo guarda FS_BASE (2839, 2840) |
| 2843 | `PENDIENTE` | Thread-Local Storage Memory Allocation & Teardown | 3 | borrada | título vago: la reserva y el desmontaje del TLS los hace la libc; lo del núcleo (FS_BASE) es 2839 y 2840 |
| 2844 | `PENDIENTE` | Glibc/Musl TCB Structure Alignment | 3 | borrada | título vago: la alineación del TCB es cosa de glibc/musl, no del núcleo |
| 2853 | `PENDIENTE` | Linux openat O_CLOEXEC Flag Handling | 3 | borrada | ya la cubre TEST 998 y 1301 (O_CLOEXEC real en open/openat y exec) |
| 2854 | `PENDIENTE` | Linux Errno Mapping and Standard Error Codes | 3 | borrada | título vago: no nombra ninguna llamada ni ningún errno concreto |
| 2858 | `PENDIENTE` | Page-Aligned Address Allocation for Compiler Heap Buffers | 1 | borrada | título vago: no nombra un comportamiento comprobable |
| 2866 | `PENDIENTE` | Internet Download Client /bin/curl | 2 | borrada | ya la cubre TEST 2867 (curl -o) y el runner (curl por HTTP, HTTPS e IPv6) |
| 2868 | `PENDIENTE` | Resolution of Remote Package Hostnames via UDP DNS Port 53 | 2 | borrada | ya la cubre TEST 2731 (DNS real: A, CNAME y NXDOMAIN) y el runner (curl resuelve AAAA y NXDOMAIN) |
| 2869 | `PENDIENTE` | Network Payload Transfer over Intel e1000 NIC Driver | 2 | borrada | ya la cubre el runner (con la NIC e1000 por defecto: «PKG: gcc-toolchain descargado por HTTPS y SHA-256 verificado» y la descarga íntegra tras pérdida de segmentos) |
| 2870 | `PENDIENTE` | Secure Package Download Flight Negotiation via TLS 1.3 | 2 | borrada | ya la cubre el runner («PKG: gcc-toolchain descargado por HTTPS y SHA-256 verificado», TLS 1.3) |
| 2871 | `PENDIENTE` | Binary Package Integrity Verification on Disk | 2 | borrada | ya la cubre el runner («PKG: paquete corrupto RECHAZADO por SHA-256 real») |
| 2872 | `PENDIENTE` | Dynamic Library Package in /usr/lib/ | 2 | borrada | ya la cubre el runner (paquete musl con ld-musl-x86_64.so.1 y busybox dinámico de Alpine, T1b) |
| 2873 | `PENDIENTE` | Shared Library Discovery via /etc/ld.so.conf | 2 | borrada | no existe en Portix: un cargador propio que lea /etc/ld.so.conf (los de musl y glibc corren sin modificar: T1b y T-004) |
| 2874 | `PENDIENTE` | C Compiler Package Dependencies Resolution | 2 | borrada | ya la cubre el runner (plan de dependencias de pkg deb-add: OpenJDK con 41 .deb y rustc con las suyas) |
| 2875 | `RESUMEN-DE-EPOCA` | Epoch LXXIII Grand Master Package Distribution | 1 | borrada | resumen de época sin prueba propia |
| 2876 | `PENDIENTE` | Native C Compiler /bin/portix-cc | 2 | borrada | ya la cubre el runner («ELF: /bin/portix-cc Compiler Identity» y «PCC: ejecuta prueba_pcc.c hasta el final») |
| 2877 | `PENDIENTE` | Standard C Source /usr/src/demo.c | 2 | borrada | ya la cubre el runner («gcc: traduce la linea de ordenes y compila con PCC» sobre /usr/src/demo.c) |
| 2878 | `PENDIENTE` | Lexical & AST Analysis of Standard C99 printf and main Entry | 2 | borrada | ya la cubre el runner («PCC: diagnostico real de error semantico» y la compilación de demo.c) |
| 2879 | `PENDIENTE` | ANSI C Headers in /usr/include/ | 2 | borrada | ya la cubre el runner (musl-dev con /usr/include instalado en el ext2 y gcc de Alpine compilando, T1c y T-003) |
| 2880 | `PENDIENTE` | Native ELF64 Machine Code Generation for x86_64 | 2 | borrada | ya la cubre el runner («Binario ELF64 generado: /tmp/demo_gcc») |
| 2881 | `PENDIENTE` | Static Linking & Output Binary Creation in /tmp/demo_c_out | 2 | borrada | ya la cubre el runner (gcc -o /tmp/demo_gcc y portix-cc -o /tmp/prueba_pcc) |
| 2882 | `PENDIENTE` | Execution of Compiled Native C Binary Directly from Disk | 2 | borrada | ya la cubre el runner («PCC: ejecuta prueba_pcc.c hasta el final») |
| 2883 | `PENDIENTE` | C Standard Library libc.a Archive Symbol Resolution | 2 | borrada | ya la cubre el runner (T-003: gcc -static de Alpine enlaza contra libc.a y el ejecutable corre) |
| 2884 | `PENDIENTE` | Native Compiler Alias /bin/gcc | 2 | borrada | ya la cubre el runner («ELF: /bin/gcc = controlador real de portix-cc» y la compilación con gcc) |
| 2885 | `RESUMEN-DE-EPOCA` | Epoch LXXIV Grand Master Native C Compiler | 1 | borrada | resumen de época sin prueba propia |
| 2886 | `PENDIENTE` | Closed-Loop Self-Hosting: Source to Binary without Host Intervention | 1 | borrada | título vago: no nombra un comportamiento comprobable |
| 2887 | `PENDIENTE` | Standard User Project via cargo run | 2 | borrada | no existe en Portix: cargo nativo (cargo run lo comprueba el runner: «cargo run: ya no simula una compilacion»; Rust se compila con el rustc de Debian, T-005b) |
| 2888 | `PENDIENTE` | Optimized Release Compilation via cargo release | 2 | borrada | no existe en Portix: cargo nativo (ver 2887) |
| 2889 | `PENDIENTE` | Multi-Language Toolchain Co-existence | 1 | borrada | título vago: no nombra un comportamiento comprobable |
| 2890 | `PENDIENTE` | Direct Execution of User-Compiled Binaries on FAT32 Filesystem | 2 | borrada | no existe en Portix: escritura en la FAT32 de arranque, que es de solo lectura (T-245); compilar y ejecutar lo cubren /tmp (PCC) y el ext2 (T-005b) |
| 2891 | `PENDIENTE` | SMP Multi-Core Stability during Concurrent Compilation Workloads | 1 | borrada | título vago: no nombra un comportamiento comprobable |
| 2892 | `PENDIENTE` | zero memory leaks, descriptor leaks or page faults across self-hosting pipeline | 1 | borrada | título vago: no nombra un comportamiento comprobable |
| 2893 | `PENDIENTE` | Linux x86_64 Binary Compatibility Validation for Unmodified Executables | 1 | borrada | título vago: no nombra un comportamiento comprobable |
| 2894 | `PENDIENTE` | Complete Self-Contained Toolchain Operational on Portix OS | 1 | borrada | título vago: no nombra un comportamiento comprobable |
| 2895 | `RESUMEN-DE-EPOCA` | Epoch LXXV Grand Master Self-Hosting | 1 | borrada | resumen de época sin prueba propia |
| 2896 | `PENDIENTE` | Makefile Syntax & Targets | 2 | borrada | ya la cubre el runner (make -C /usr/src: clean, regla con receta por /bin/sh, run y objetivo al día) |
| 2897 | `PENDIENTE` | Makefile Variable Assignment and Recursive Expansion | 2 | borrada | ya la cubre el runner (la regla usa $(CC), $(CFLAGS) y $(OUT)); la expansión recursiva de variables no existe en el make propio |
| 2898 | `PENDIENTE` | Makefile Special Automatic Variables ($@, $<, $^) | 2 | convertida | comprobación del runner: make -n -B imprime la receta con $(CC) $(CFLAGS) $< -o $@ expandidos y el echo con $^ |
| 2900 | `PENDIENTE` | Out-of-Date Target Detection & Reconstruction Logic | 2 | borrada | ya la cubre el runner («make: objetivo al dia por mtime (no recompila)» y la primera construcción sin objetivo) |
| 2901 | `PENDIENTE` | Make Dry-Run Execution (-n / --dry-run) | 2 | convertida | comprobación del runner: make -n clean imprime «unlink /tmp/demo_make» y no lo ejecuta (después el objetivo sigue al día) |
| 2902 | `PENDIENTE` | Make Unconditional Rebuild (-B / --always-make) | 2 | convertida | comprobación del runner: make -B reconstruye un objetivo al día (gcc vuelve a generar /tmp/demo_make) |
| 2903 | `PENDIENTE` | Custom Makefile Specification via -f Flag | 2 | convertida | comprobación del runner: make -f /usr/src/Makefile run desde / (sin Makefile en el directorio actual) |
| 2904 | `PENDIENTE` | Directory Change Execution via -C Flag | 2 | borrada | ya la cubre el runner (todas las comprobaciones de make usan -C /usr/src) |
| 2905 | `RESUMEN-DE-EPOCA` | Epoch LXXVI Grand Master Make | 1 | borrada | resumen de época sin prueba propia |
| 2906 | `PENDIENTE` | Unix Archive Header Magic (!<arch>\n) Validation | 2 | convertida | ar rcs escribe la cabecera «!<arch>\n» |
| 2907 | `PENDIENTE` | 60-Byte Member Header Struct Encoding | 2 | convertida | cabecera de miembro de 60 bytes: nombre «a.txt/», uid, gid, tamaño y «`\n» |
| 2908 | `PENDIENTE` | Archive Creation (ar rcs) | 2 | convertida | ar rcs crea el archivo con los dos miembros |
| 2909 | `PENDIENTE` | Table of Contents Inspection (ar t) | 2 | convertida | ar t lista los miembros en orden |
| 2910 | `PENDIENTE` | Member Extraction to Filesystem (ar x) | 2 | convertida | ar x extrae solo el miembro pedido al directorio actual, con su contenido |
| 2911 | `PENDIENTE` | Member Deletion from Archive (ar d) | 2 | convertida | ar d quita el miembro y ar t ya no lo lista |
| 2912 | `PENDIENTE` | 2-Byte Alignment and Padding Rules for Odd-Sized Objects | 2 | convertida | un miembro de tamaño impar va seguido de un byte de relleno y la siguiente cabecera empieza en offset par |
| 2913 | `PENDIENTE` | Static Library Compatibility with gcc/ld-portix | 2 | borrada | no existe en Portix: enlazar bibliotecas .a con portix-cc (no compila a objetos: «gcc: lo no soportado devuelve error, no finge» con -c) |
| 2914 | `PENDIENTE` | Archive Modification Timestamp Preservation | 2 | convertida | la fecha de la cabecera es el mtime del fichero de origen |
| 2915 | `RESUMEN-DE-EPOCA` | Epoch LXXVII Grand Master ar | 1 | borrada | resumen de época sin prueba propia |
| 2916 | `PENDIENTE` | Page Table Duplication Optimization for User Address Spaces | 3 | borrada | título vago: optimización interna sin efecto observable; el reparto COW de fork lo comprueba 4904 |
| 2917 | `PENDIENTE` | Shared Read-Only Page Mapping Across Process Boundaries | 3 | borrada | ya la cubre TEST 4904 y 4925 (marco compartido entre procesos tras fork) |
| 2918 | `PENDIENTE` | Write Protection Enforcement on Shared Text Pages | 3 | borrada | ya la cubre TEST 4964 (escribir código heredado sin mprotect da SIGSEGV) |
| 2920 | `PENDIENTE` | Stack Frame Safety in fork() | 3 | borrada | título vago: no dice qué comprobar del marco de pila en fork |
| 2922 | `PENDIENTE` | COW Page Allocation Metrics Telemetry Query | 3 | borrada | ya la cubre TEST 4904 (contadores de copias COW realizadas y evitadas) |
| 2923 | `PENDIENTE` | Multi-Process Memory Footprint Reduction Validation | 3 | borrada | ya la cubre TEST 4904 (el último dueño escribe sin copiar) |
| 2925 | `RESUMEN-DE-EPOCA` | Epoch LXXVIII Grand Master Conformance: Copy-On-Write Fork Engine | 1 | borrada | resumen de época sin prueba propia |
| 2927 | `PENDIENTE` | Stderr Output Redirection to File (2> error.log) | 2 | convertida | 2> manda el stderr de fdisk a su fichero y el stdout queda aparte |
| 2928 | `PENDIENTE` | Combined Stderr-to-Stdout Redirection (2>&1) | 2 | convertida | > f 2>&1 junta stdout y stderr de fdisk en el mismo fichero |
| 2929 | `PENDIENTE` | File Append Redirection Operator (>>) | 2 | borrada | ya la cubre TEST 641 y 748 (>> añade y la salida exacta se comprueba) |
| 2930 | `PENDIENTE` | Conditional Logical AND Execution (cmd1 && cmd2) | 2 | convertida | true && echo ejecuta la segunda orden y false && echo no; false && true da 1 |
| 2931 | `PENDIENTE` | Conditional Logical OR Fallback Execution (cmd1 \|\| cmd2) | 2 | convertida | false || echo ejecuta la segunda orden y true || echo no; false || true da 0 |
| 2932 | `PENDIENTE` | Shell Exit Status Variable ($?) Propagation | 2 | convertida | $? vale 1 tras false y tras wc de un fichero que no existe, y 0 tras true |
| 2933 | `PENDIENTE` | Non-Interactive Shell Script File Execution (sh script.sh) | 2 | convertida | sh guion.sh ejecuta cada línea y devuelve el código de la última |
| 2935 | `RESUMEN-DE-EPOCA` | Epoch LXXIX Grand Master Shell | 1 | borrada | resumen de época sin prueba propia |
| 2937 | `PENDIENTE` | Core Toolchain Package Manifest Query (gcc, make, binutils) | 2 | borrada | ya la cubre el runner («ELF: /bin/pkg List Installed & Available Packages») |
| 2938 | `PENDIENTE` | Package Installation Registry in installed.db | 2 | borrada | ya la cubre el runner («Store: instalacion real reflejada desde /var/pkg/installed.db») |
| 2939 | `PENDIENTE` | Package Metadata and Dependency Inspection (pkg info) | 2 | convertida | pkg info tcc da nombre, dependencias (musl, musl-dev) y el estado que dice installed.db; un paquete que no existe da rc 1 |
| 2940 | `PENDIENTE` | Package Repository Search Subsystem (pkg search) | 2 | convertida | pkg search make lista make-utils y un término sin coincidencias lo dice |
| 2941 | `PENDIENTE` | Package File Cleanup and De-registration (pkg remove) | 2 | borrada | ya la cubre el runner («PKG: remove borra de verdad los archivos instalados» y «/bin/make ya no existe tras remove») |
| 2942 | `PENDIENTE` | Remote Index Synchronization Protocol (pkg update) | 2 | borrada | ya la cubre el runner («PKG: indice del repositorio descargado por HTTPS (TLS 1.3 real)») |
| 2943 | `PENDIENTE` | SHA256 Cryptographic Checksum Validation for Tarballs | 2 | borrada | ya la cubre el runner («PKG: paquete corrupto RECHAZADO por SHA-256 real» y los SHA-256 verificados) |
| 2944 | `PENDIENTE` | Automated Toolchain Dependency Resolution | 2 | borrada | ya la cubre el runner (plan de dependencias de pkg deb-add para OpenJDK y rustc) |
| 2945 | `RESUMEN-DE-EPOCA` | Epoch LXXX Grand Master pkg | 1 | borrada | resumen de época sin prueba propia |
| 2946 | `PENDIENTE` | In-OS Make Compilation | 2 | borrada | ya la cubre el runner («make: regla con $(CC) $(CFLAGS) $< -o $@ ejecutada via /bin/sh») |
| 2947 | `PENDIENTE` | Archive Library Creation (ar) | 2 | borrada | ya la cubre TEST 2908 (ar rcs, convertida en este lote) |
| 2948 | `PENDIENTE` | Direct Execution of Make-Generated ELF64 Binary (/tmp/demo_app) | 2 | borrada | ya la cubre el runner («make run: binario compilado por make+gcc+PCC se ejecuta») |
| 2949 | `PENDIENTE` | Cargo In-OS Build & Exec | 2 | borrada | no existe en Portix: cargo nativo (ver 2887) |
| 2950 | `PENDIENTE` | Multi-Language Coexistence | 1 | borrada | título vago: no nombra un comportamiento comprobable |
| 2951 | `PENDIENTE` | Desktop Compositor Metrics | 1 | borrada | título vago: no nombra un comportamiento comprobable |
| 2952 | `PENDIENTE` | SMP Multi-Core Scheduler Load During Concurrent Builds | 1 | borrada | título vago: no nombra un comportamiento comprobable |
| 2953 | `RESUMEN-DE-EPOCA` | Zero Memory Leaks Across 75+ Epochs and 2,955 Tests | 1 | borrada | resumen de época sin prueba propia |
| 2954 | `PENDIENTE` | Complete Unmodified Linux Userland Toolchain Conformance | 1 | borrada | título vago: no nombra un comportamiento comprobable |
| 2955 | `RESUMEN-DE-EPOCA` | Epoch LXXXI Grand Master Self-Hosting | 1 | borrada | resumen de época sin prueba propia |
| 2956 | `PENDIENTE` | Git Repository Init (.git) | 2 | borrada | git propio es parcial y se retira (T-100, T-144); la prueba real será la de la herramienta de Debian en T-149 |
| 2957 | `PENDIENTE` | Git Status Clean Detection & HEAD Parsing | 2 | borrada | git propio es parcial y se retira (T-100, T-144); la prueba real será la de la herramienta de Debian en T-149 |
| 2958 | `PENDIENTE` | Git SHA-1 Hashing & Blob Object Creation | 2 | borrada | git propio es parcial y se retira (T-100, T-144); la prueba real será la de la herramienta de Debian en T-149 |
| 2959 | `PENDIENTE` | Git Staging Index Addition (git add) | 2 | borrada | git propio es parcial y se retira (T-100, T-144); la prueba real será la de la herramienta de Debian en T-149 |
| 2960 | `PENDIENTE` | Git Tree & Commit Object Generation (git commit) | 2 | borrada | git propio es parcial y se retira (T-100, T-144); la prueba real será la de la herramienta de Debian en T-149 |
| 2961 | `PENDIENTE` | Git Commit Log History Traversal (git log) | 2 | borrada | git propio es parcial y se retira (T-100, T-144); la prueba real será la de la herramienta de Debian en T-149 |
| 2962 | `PENDIENTE` | Git Branch Creation & Switching (git branch & checkout) | 2 | borrada | git propio es parcial y se retira (T-100, T-144); la prueba real será la de la herramienta de Debian en T-149 |
| 2963 | `PENDIENTE` | Git Working Tree Diff Calculation (git diff) | 2 | borrada | git propio es parcial y se retira (T-100, T-144); la prueba real será la de la herramienta de Debian en T-149 |
| 2964 | `PENDIENTE` | Git Version Query & Metadata Verification | 2 | borrada | ya la cubre el runner («ELF: /bin/git Version Control Identity») |
| 2965 | `RESUMEN-DE-EPOCA` | Epoch LXXXII Grand Master Git | 1 | borrada | resumen de época sin prueba propia |
| 2975 | `RESUMEN-DE-EPOCA` | Epoch LXXXIII Grand Master Debugger | 1 | borrada | resumen de época sin prueba propia |
| 2978 | `PENDIENTE` | Mount Point Path Resolution & Routing in VFS | 2 | borrada | ya la cubre TEST 5008 (mount por nodo, LABEL= y UUID= y uso del punto montado) y TEST 2977 |
| 2979 | `PENDIENTE` | File Creation on Mounted Point | 2 | borrada | ya la cubre TEST 5008 (lo escrito en el punto montado llega al disco) |
| 2981 | `PENDIENTE` | Post-Unmount Path Cleanup & Target Restoration | 2 | borrada | ya la cubre TEST 5008 y 5011 (umount2 vuelca y suelta el volumen; ocupado da EBUSY) |
| 2983 | `PENDIENTE` | Mount Table Iteration (/proc/mounts) | 2 | borrada | ya la cubre TEST 492 y 4987 (/proc/mounts y mountinfo contra la tabla real) |
| 2985 | `RESUMEN-DE-EPOCA` | Epoch LXXXIV Grand Master Mount | 1 | borrada | resumen de época sin prueba propia |
| 2993 | `PENDIENTE` | Target Preservation after Removal | 2 | convertida | tras unlink del enlace /tmp/sh_symlink, lstat da ENOENT y /bin/sh sigue siendo un fichero regular |
| 2995 | `RESUMEN-DE-EPOCA` | Epoch LXXXV Grand Master Symlinks | 1 | borrada | resumen de época sin prueba propia |
| 2997 | `PENDIENTE` | Well-Known Port 23 Binding & Listening | 2 | borrada | ya la cubre el runner (httpd escucha y acepta en el bucle local: «HTTPS por bucle local IPv6»); telnetd no es un servicio: solo tiene --version y un --test |
| 2998 | `PENDIENTE` | Telnet Protocol IAC Option Frames (RFC 854) | 2 | borrada | no existe en Portix: el protocolo telnet (telnetd no habla IAC) |
| 2999 | `PENDIENTE` | IAC WILL ECHO & SUPPRESS_GO_AHEAD Handshake | 2 | borrada | no existe en Portix: la negociación WILL ECHO / SUPPRESS-GO-AHEAD de telnet |
| 3000 | `PENDIENTE` | User Auth against /etc/passwd | 2 | borrada | no existe en Portix: autenticación de telnetd contra /etc/passwd |
| 3001 | `PENDIENTE` | PTY Master/Slave Allocation | 2 | borrada | ya la cubre TEST 384, 387, 388 y 2730 (posix_openpt, TIOCGPTN y datos en los dos sentidos) |
| 3002 | `PENDIENTE` | Remote Shell Session Spawning | 2 | borrada | no existe en Portix: sesiones remotas de shell por telnetd |
| 3004 | `PENDIENTE` | Daemon Multi-Client Concurrency Preparedness | 1 | borrada | título vago: no nombra un comportamiento comprobable |
| 3005 | `RESUMEN-DE-EPOCA` | Epoch LXXXVI Grand Master Telnetd | 1 | borrada | resumen de época sin prueba propia |
| 3006 | `PENDIENTE` | In-OS Git Repository Workflow | 1 | borrada | título vago: no nombra un comportamiento comprobable |
| 3007 | `PENDIENTE` | In-OS Debugger Execution (dbg) | 2 | borrada | ya la cubre el runner («Debugger: bufer de 32 B repartido entre DR0-DR3» y su identidad) |
| 3008 | `PENDIENTE` | Dynamic Mount & Symlink Workspace | 1 | borrada | título vago: no nombra un comportamiento comprobable |
| 3009 | `PENDIENTE` | Remote Network Telnetd Telemetry | 1 | borrada | título vago: no nombra un comportamiento comprobable |
| 3010 | `PENDIENTE` | Native Toolchain Coexistence | 1 | borrada | título vago: no nombra un comportamiento comprobable |
| 3011 | `RESUMEN-DE-EPOCA` | Multi-Core SMP Stability Across 87 Epochs | 1 | borrada | resumen de época sin prueba propia |
| 3012 | `PENDIENTE` | Zero Memory Leaks Across All Syscalls (101, 165, 166, 88) | 1 | borrada | título vago: no nombra un comportamiento comprobable |
| 3013 | `PENDIENTE` | Linux x86_64 ABI Full Conformance | 1 | borrada | título vago: no nombra un comportamiento comprobable |
| 3014 | `PENDIENTE` | Free Standing OS Self-Contained Ecosystem | 1 | borrada | título vago: no nombra un comportamiento comprobable |
| 3015 | `RESUMEN-DE-EPOCA` | Epoch LXXXVII Grand Master 6-Epoch | 1 | borrada | resumen de época sin prueba propia |
| 3025 | `RESUMEN-DE-EPOCA` | Epoch LXXXVIII Grand Master Loop | 1 | borrada | resumen de época sin prueba propia |
| 3026 | `PENDIENTE` | Master Boot Record (MBR) 512-Byte Sector Layout | 5 | borrada | ya la cubre TEST 5007 (los nodos sdX1..3 salen de la MBR del disco T-090 con su LBA y tamaño) |
| 3027 | `PENDIENTE` | MBR Partition Signature Verification (0x55, 0xAA) | 5 | borrada | ya la cubre TEST 5007 (una MBR sin 0x55AA no daría particiones) |
| 3028 | `PENDIENTE` | MBR 4-Entry Partition Table Offset (0x1BE) | 5 | borrada | ya la cubre TEST 5007 (las tres entradas de 0x1BE dan sdX1..3 y la cuarta, vacía, no da sdX4) |
| 3029 | `PENDIENTE` | Partition Type Identifiers (0x83 Linux, 0x0B FAT32) | 5 | borrada | no existe en Portix: interpretación del tipo de partición (el núcleo solo salta las entradas vacías y los contenedores extendidos; el tipo 0x0B no se usa) |
| 3030 | `PENDIENTE` | Protective MBR Detection (0xEE Type Byte) | 5 | borrada | ya la cubre TEST 3031 (la MBR protectora 0xEE manda al camino GPT: por la MBR saldría una sola partición desde el LBA 1) |
| 3031 | `PENDIENTE` | GUID Partition Table (GPT) \ | 5 | convertida | TEST 3031: disco GPT del runner en el namespace NVMe 3 (MBR protectora, entradas 1 y 5): nodos 259:33 y 259:37, sin p2-p4 ni p6, y cada nodo empieza y acaba donde dice su entrada |
| 3032 | `PENDIENTE` | Fdisk Binary Identity & Version | 2 | borrada | ya la cubre el runner («ELF: /bin/fdisk Partition Manager Identity») |
| 3033 | `PENDIENTE` | Fdisk Non-Destructive Partition Query (-l) | 2 | borrada | ya la cubre el runner («ELF: /bin/fdisk avisa de lo que no hace»: fdisk -l) y TEST 5007 (particiones leídas de la MBR) |
| 3034 | `PENDIENTE` | Logical vs Physical Sector Geometry (512B) | 2 | borrada | título vago: la geometría de 512 B no tiene comportamiento propio; la lectura por sectores la cubren TEST 5007 y 5008 |
| 3035 | `RESUMEN-DE-EPOCA` | Epoch LXXXIX Grand Master Partition | 1 | borrada | resumen de época sin prueba propia |
| 3036 | `PENDIENTE` | FAT32 Volume Boot Record (VBR) Jump Code (0xEB, 0x58, 0x90) | 2 | borrada | mkfs.fat propio es parcial y se retira (T-099, T-144); la prueba real será la de la herramienta de Debian en T-149 |
| 3037 | `PENDIENTE` | BIOS Parameter Block (BPB) Sector Size & Cluster Ratio | 2 | borrada | mkfs.fat propio es parcial y se retira (T-099, T-144); la prueba real será la de la herramienta de Debian en T-149 |
| 3038 | `PENDIENTE` | FAT32 Reserved Sectors Count (32 Sectors) | 2 | borrada | mkfs.fat propio es parcial y se retira (T-099, T-144); la prueba real será la de la herramienta de Debian en T-149 |
| 3039 | `PENDIENTE` | FAT32 Dual Allocation Tables (NUM_FATS = 2) | 2 | borrada | mkfs.fat propio es parcial y se retira (T-099, T-144); la prueba real será la de la herramienta de Debian en T-149 |
| 3040 | `PENDIENTE` | FAT32 Root Cluster Pointer (Cluster 2) | 2 | borrada | mkfs.fat propio es parcial y se retira (T-099, T-144); la prueba real será la de la herramienta de Debian en T-149 |
| 3041 | `PENDIENTE` | FAT32 FSInfo Sector Struct & Signatures | 2 | borrada | mkfs.fat propio es parcial y se retira (T-099, T-144); la prueba real será la de la herramienta de Debian en T-149 |
| 3042 | `PENDIENTE` | FAT32 Volume Label Serialization (11 Bytes) | 2 | borrada | mkfs.fat propio es parcial y se retira (T-099, T-144); la prueba real será la de la herramienta de Debian en T-149 |
| 3043 | `PENDIENTE` | Mkfs.fat Binary Identity | 2 | borrada | ya la cubre el runner («ELF: /bin/mkfs.fat Formatter Identity») |
| 3044 | `PENDIENTE` | Mkfs.fat File Image Formatting Execution | 2 | borrada | mkfs.fat propio es parcial y se retira (T-099, T-144); la prueba real será la de la herramienta de Debian en T-149 |
| 3045 | `RESUMEN-DE-EPOCA` | Epoch XC Grand Master FAT32 | 1 | borrada | resumen de época sin prueba propia |
| 3046 | `PENDIENTE` | Ext2 Superblock Offset & Size (Offset 1024, 1024 Bytes) | 2 | borrada | mkfs.ext2 propio es parcial y se retira (T-099, T-144); la prueba real será la de la herramienta de Debian en T-149 |
| 3047 | `PENDIENTE` | Ext2 Magic Number Verification (0xEF53) | 2 | borrada | mkfs.ext2 propio es parcial y se retira (T-099, T-144); la prueba real será la de la herramienta de Debian en T-149 |
| 3048 | `PENDIENTE` | Ext2 Total Inodes & Total Blocks Alignment | 2 | borrada | mkfs.ext2 propio es parcial y se retira (T-099, T-144); la prueba real será la de la herramienta de Debian en T-149 |
| 3049 | `PENDIENTE` | Ext2 Block Size Calculation (1024 Bytes / 1KB) | 2 | borrada | mkfs.ext2 propio es parcial y se retira (T-099, T-144); la prueba real será la de la herramienta de Debian en T-149 |
| 3050 | `PENDIENTE` | Ext2 Filesystem State (EXT2_VALID_FS = 1) | 2 | borrada | mkfs.ext2 propio es parcial y se retira (T-099, T-144); la prueba real será la de la herramienta de Debian en T-149 |
| 3051 | `PENDIENTE` | Ext2 Block Group Descriptors Accounting | 2 | borrada | mkfs.ext2 propio es parcial y se retira (T-099, T-144); la prueba real será la de la herramienta de Debian en T-149 |
| 3052 | `PENDIENTE` | Ext2 Root Inode (Inode 2) Special Allocation | 2 | borrada | mkfs.ext2 propio es parcial y se retira (T-099, T-144); la prueba real será la de la herramienta de Debian en T-149 |
| 3053 | `PENDIENTE` | Mkfs.ext2 Binary Identity | 2 | borrada | ya la cubre el runner («ELF: /bin/mkfs.ext2 Formatter Identity») |
| 3054 | `PENDIENTE` | Mkfs.ext2 Image Creation & Superblock Writing | 2 | borrada | mkfs.ext2 propio es parcial y se retira (T-099, T-144); la prueba real será la de la herramienta de Debian en T-149 |
| 3055 | `RESUMEN-DE-EPOCA` | Epoch XCI Grand Master Ext2 | 1 | borrada | resumen de época sin prueba propia |
| 3056 | `PENDIENTE` | Fsck Binary Identity & Version | 2 | borrada | ya la cubre el runner («ELF: /bin/fsck Integrity Checker Identity») |
| 3057 | `PENDIENTE` | Fsck FAT32 Boot Sector Validation Pass | 2 | convertida | fsck lee el sector de arranque FAT32 de una imagen: coherente da rc 0 y con sectores/cluster que no es potencia de 2 da INCOHERENTE y rc 4 |
| 3058 | `PENDIENTE` | Fsck FAT1 & FAT2 Mirror Consistency Audit | 2 | borrada | no existe en Portix: comparar FAT1 y FAT2 (fsck solo lee el sector de arranque) |
| 3059 | `PENDIENTE` | Fsck Root Directory Cluster Chain Integrity | 2 | borrada | no existe en Portix: recorrer cadenas de clústeres (fsck solo lee el sector de arranque) |
| 3060 | `PENDIENTE` | Fsck Ext2 Magic 0xEF53 Inode Verification Pass | 2 | convertida | fsck reconoce el superbloque ext2 (0xEF53) de una imagen y cuenta inodos y bloques en uso; con estado de error da rc 4 |
| 3061 | `PENDIENTE` | Fsck Block & Inode Bitmap Checksum Pass | 2 | borrada | no existe en Portix: comprobar mapas de bits de ext2 (fsck solo lee el superbloque) |
| 3062 | `PENDIENTE` | Fsck Read-Only Non-Destructive Inspection (-n) | 2 | convertida | fsck -n no modifica la imagen y lo que no es ext2 ni FAT32 da rc 8 |
| 3063 | `PENDIENTE` | Fsck Automatic Repair Clean Exit (-y) | 2 | borrada | no existe en Portix: reparación (fsck -y no repara nada) |
| 3064 | `PENDIENTE` | Fsck Alias Compatibility | 2 | borrada | título vago: no hay alias de fsck en /bin; la identidad la cubre el runner |
| 3065 | `RESUMEN-DE-EPOCA` | Epoch XCII Grand Master Fsck | 1 | borrada | resumen de época sin prueba propia |
| 3066 | `PENDIENTE` | closed-loop formatting pipeline (mkfs -> mount -> file) | 2 | borrada | mkfs propio es parcial y se retira (T-099, T-144); la prueba real será la de la herramienta de Debian en T-149 |
| 3067 | `PENDIENTE` | Loop Device Mount & Read-Back Workflow | 1 | borrada | no existe en Portix: no hay dispositivos loop |
| 3068 | `PENDIENTE` | In-OS Multi-FS Coexistence (FAT32, RamFS, Ext2) | 1 | borrada | título vago: no nombra un comportamiento comprobable |
| 3069 | `PENDIENTE` | Disk Partition Table & Filesystem Type Discovery | 2 | borrada | ya la cubre TEST 5007 (particiones de la MBR) y 5008 (ext2 encontrado por LABEL= y UUID=) |
| 3070 | `PENDIENTE` | Native Storage Toolchain | 1 | borrada | título vago: no nombra un comportamiento comprobable |
| 3071 | `PENDIENTE` | SMP Multi-Core Storage Stress Test | 1 | borrada | título vago: no nombra un comportamiento comprobable |
| 3072 | `PENDIENTE` | Zero Memory Leaks Across Storage Syscalls & Ioctls | 1 | borrada | título vago: no nombra un comportamiento comprobable |
| 3073 | `PENDIENTE` | Unmodified Linux Toolchain Storage Conformance | 1 | borrada | título vago: no nombra un comportamiento comprobable |
| 3074 | `PENDIENTE` | Full Freestanding OS Autonomous Storage Subsystem | 1 | borrada | título vago: no nombra un comportamiento comprobable |
| 3075 | `RESUMEN-DE-EPOCA` | Epoch XCIII Grand Master Storage | 1 | borrada | resumen de época sin prueba propia |
| 3077 | `PENDIENTE` | PDP ARGB32 Color Layout & Byte Order | 6 | borrada | Portix no tiene el protocolo PDP: solo una `Surface` en memoria en `portix-rt/src/gfx.rs`, sin IPC ni `/tmp/wm/client.win` |
| 3078 | `PENDIENTE` | PDP Shared Buffer (SHM) Key Exchange (/tmp/wm/client.win) | 6 | borrada | Portix no tiene el protocolo PDP: solo una `Surface` en memoria en `portix-rt/src/gfx.rs`, sin IPC ni `/tmp/wm/client.win` |
| 3080 | `PENDIENTE` | PDP Damage Rect Tracking & Incremental Updates | 6 | borrada | Portix no tiene el protocolo PDP: solo una `Surface` en memoria en `portix-rt/src/gfx.rs`, sin IPC ni `/tmp/wm/client.win` |
| 3082 | `PENDIENTE` | PDP Bidirectional Event Multiplexing (Pointer & Keyboard) | 6 | borrada | Portix no tiene el protocolo PDP: solo una `Surface` en memoria en `portix-rt/src/gfx.rs`, sin IPC ni `/tmp/wm/client.win` |
| 3084 | `PENDIENTE` | PDP Hardware Framebuffer Blit & Scaling | 1 | borrada | no existe en Portix: sin aceleración gráfica (escalado por hardware, desenfoque) |
| 3085 | `RESUMEN-DE-EPOCA` | Epoch XCIV Grand Master Portix Display Protocol | 1 | borrada | resumen de época sin prueba propia |
| 3086 | `PENDIENTE` | Text Glyph Bounding Box Accounting | 6 | borrada | título vago: no nombra un comportamiento comprobable |
| 3088 | `PENDIENTE` | Dynamic Word Wrap & Line Breaking Prevention | 6 | borrada | `portix-wm` no parte líneas por palabras |
| 3089 | `PENDIENTE` | Multi-Layer Alpha Compositing (32-bit ARGB) | 6 | borrada | la lógica existe en `portix-wm`, pero no tiene un punto de entrada que `test_posix` pueda llamar; T-111, que reescribe esa parte, trae sus pruebas en el anfitrión (anotado en el ticket) |
| 3090 | `PENDIENTE` | Drop Shadow Rendering without Degradation | 6 | borrada | título de aspecto: no nombra un resultado comprobable |
| 3091 | `PENDIENTE` | Translucent Taskbar & Blur Accent | 1 | borrada | no existe en Portix: sin aceleración gráfica (escalado por hardware, desenfoque) |
| 3092 | `PENDIENTE` | Window Titlebar Gradient Blending | 6 | borrada | título de aspecto: no nombra un resultado comprobable |
| 3093 | `PENDIENTE` | Offscreen Buffer Memory Protection | 1 | borrada | título vago: no nombra un comportamiento comprobable |
| 3094 | `PENDIENTE` | Hardware Blit Throughput & Zero Artifacts | 1 | borrada | título vago: no nombra un comportamiento comprobable |
| 3095 | `RESUMEN-DE-EPOCA` | Epoch XCV Grand Master Advanced Compositor | 1 | borrada | resumen de época sin prueba propia |
| 3096 | `PENDIENTE` | Window Client Area vs Non-Client Geometry | 6 | borrada | la lógica existe en `portix-wm`, pero no tiene un punto de entrada que `test_posix` pueda llamar; T-111, que reescribe esa parte, trae sus pruebas en el anfitrión (anotado en el ticket) |
| 3097 | `PENDIENTE` | Hit-Testing Titlebar Drag Area | 6 | borrada | la lógica existe en `portix-wm`, pero no tiene un punto de entrada que `test_posix` pueda llamar; T-111, que reescribe esa parte, trae sus pruebas en el anfitrión (anotado en el ticket) |
| 3098 | `PENDIENTE` | Window Close [X] Button Boundary Hit Test | 6 | borrada | la lógica existe en `portix-wm`, pero no tiene un punto de entrada que `test_posix` pueda llamar; T-111, que reescribe esa parte, trae sus pruebas en el anfitrión (anotado en el ticket) |
| 3099 | `PENDIENTE` | Window Maximize [+] & Minimize [-] Hit Test | 6 | borrada | `portix-wm` no tiene botones de maximizar ni minimizar (maximiza con doble clic en la barra) |
| 3100 | `PENDIENTE` | Dock Boundary Collision & Screen Margin Restraints | 6 | borrada | `portix-wm` no tiene dock |
| 3101 | `PENDIENTE` | Z-Order Elevation on Window Click | 6 | borrada | la lógica existe en `portix-wm`, pero no tiene un punto de entrada que `test_posix` pueda llamar; T-111, que reescribe esa parte, trae sus pruebas en el anfitrión (anotado en el ticket) |
| 3102 | `PENDIENTE` | Focus Switching & Active Titlebar State | 6 | borrada | la lógica existe en `portix-wm`, pero no tiene un punto de entrada que `test_posix` pueda llamar; T-111, que reescribe esa parte, trae sus pruebas en el anfitrión (anotado en el ticket) |
| 3103 | `PENDIENTE` | Context Menu Sub-Item Coordinate Mapping | 6 | borrada | `portix-wm` no tiene menú contextual |
| 3104 | `PENDIENTE` | Start Menu Hit Boundary & Auto-Dismiss | 6 | borrada | la lógica existe en `portix-wm`, pero no tiene un punto de entrada que `test_posix` pueda llamar; T-111, que reescribe esa parte, trae sus pruebas en el anfitrión (anotado en el ticket) |
| 3105 | `RESUMEN-DE-EPOCA` | Epoch XCVI Grand Master Geometric Precision | 1 | borrada | resumen de época sin prueba propia |
| 3106 | `PENDIENTE` | Terminal Ring Buffer Geometry (History Tail Calculation) | 6 | borrada | el terminal propio de `portix-wm` (8 líneas, `InteractiveTerminal`) lo sustituye T-111 por bash en un pty |
| 3108 | `PENDIENTE` | Non-Destructive 2px Vertical Cursor Inversion | 6 | borrada | título de aspecto: no nombra un resultado comprobable |
| 3110 | `PENDIENTE` | Dynamic Command Dispatch | 1 | borrada | título vago: no nombra un comportamiento comprobable |
| 3112 | `PENDIENTE` | Input Buffer Line Editing & Backspace Handling | 6 | borrada | el terminal propio de `portix-wm` (8 líneas, `InteractiveTerminal`) lo sustituye T-111 por bash en un pty |
| 3114 | `PENDIENTE` | Zero Artifact Scrolling under Rapid Output | 1 | borrada | título vago: no nombra un comportamiento comprobable |
| 3115 | `RESUMEN-DE-EPOCA` | Epoch XCVII Grand Master Flicker-Free Terminal | 1 | borrada | resumen de época sin prueba propia |
| 3117 | `PENDIENTE` | E1M1 Hangar Map Matrix & Cell Types | 1 | borrada | título vago: no nombra un comportamiento comprobable (interioridades del motor de DOOM: no se ven desde fuera) |
| 3119 | `PENDIENTE` | Fish-Eye Distortion Correction (Perpendicular Distance) | 1 | borrada | título vago: no nombra un comportamiento comprobable (interioridades del motor de DOOM: no se ven desde fuera) |
| 3120 | `PENDIENTE` | Procedural Wall Textures (STARTAN, COMP, BRONZE, SLIME) | 1 | borrada | título vago: no nombra un comportamiento comprobable (interioridades del motor de DOOM: no se ven desde fuera) |
| 3121 | `PENDIENTE` | Depth Diminishing Light Shading Calculation | 1 | borrada | título vago: no nombra un comportamiento comprobable (interioridades del motor de DOOM: no se ven desde fuera) |
| 3122 | `PENDIENTE` | Sprite Z-Buffer Distance Sorting & Occlusion | 1 | borrada | título vago: no nombra un comportamiento comprobable (interioridades del motor de DOOM: no se ven desde fuera) |
| 3123 | `PENDIENTE` | Weapons 1-7 Arsenal & Muzzle Flash Animation | 1 | borrada | título vago: no nombra un comportamiento comprobable (interioridades del motor de DOOM: no se ven desde fuera) |
| 3126 | `PENDIENTE` | Closed-Loop PDP Display Server & Client Workflow | 1 | borrada | título vago: no nombra un comportamiento comprobable |
| 3128 | `PENDIENTE` | Standalone OS Identity: Non-Linux Core with Full Linux ABI Support | 1 | borrada | título vago: no nombra un comportamiento comprobable |
| 3129 | `PENDIENTE` | Multi-Core SMP Graphic Stress Stability | 1 | borrada | título vago: no nombra un comportamiento comprobable |
| 3130 | `PENDIENTE` | Framebuffer Memory Zero-Leak Audit | 1 | borrada | título vago: no nombra un comportamiento comprobable |
| 3131 | `PENDIENTE` | Unmodified Linux Toolchain Graphic Conformance | 1 | borrada | título vago: no nombra un comportamiento comprobable |
| 3134 | `PENDIENTE` | Full Freestanding Autonomous OS Operating System | 1 | borrada | título vago: no nombra un comportamiento comprobable |
| 3140 | `PENDIENTE` | sockaddr_un Path Resolution | 3 | borrada | ya la cubre TEST 3141 y 5015 (bind de AF_UNIX con ruta) |
| 3145 | `RESUMEN-DE-EPOCA` | Epoch C Grand Master 100th Epoch Milestone: Advanced IPC & Sockets | 1 | borrada | resumen de época sin prueba propia |
| 3155 | `RESUMEN-DE-EPOCA` | Epoch CI Grand Master Virtual Memory Subsystem | 1 | borrada | resumen de época sin prueba propia |
| 3156 | `PENDIENTE` | PCM Audio Node (/dev/dsp) | 6 | borrada | `/dev/dsp` descarta las muestras; abrir y escribir ya lo cubren 2692, 2693 y 2723; el formato y la salida al HDA los trae T-184 (anotado en el ticket: hoy SNDCTL_DSP_SPEED y _CHANNELS no devuelven el valor elegido y un ioctl desconocido da 0) |
| 3157 | `PENDIENTE` | Software Multi-Channel Audio Mixer (up to 8 channels) | 1 | borrada | no existe en Portix: no hay mezclador, síntesis ni ruta de audio (las muestras de /dev/dsp se descartan, T-184) |
| 3158 | `PENDIENTE` | Linear Gain Volume Control & Logarithmic Attenuation | 1 | borrada | no existe en Portix: no hay mezclador, síntesis ni ruta de audio (las muestras de /dev/dsp se descartan, T-184) |
| 3160 | `PENDIENTE` | Pure Synthesis Tone Generation (sine, square, noise) | 1 | borrada | no existe en Portix: no hay mezclador, síntesis ni ruta de audio (las muestras de /dev/dsp se descartan, T-184) |
| 3161 | `PENDIENTE` | Sound Blaster 16 DSP Register Compatibility | 1 | borrada | no existe en Portix: no hay mezclador, síntesis ni ruta de audio (las muestras de /dev/dsp se descartan, T-184) |
| 3162 | `PENDIENTE` | Audio Ioctls (SNDCTL_DSP_SPEED, SNDCTL_DSP_CHANNELS) | 6 | borrada | `/dev/dsp` descarta las muestras; abrir y escribir ya lo cubren 2692, 2693 y 2723; el formato y la salida al HDA los trae T-184 (anotado en el ticket: hoy SNDCTL_DSP_SPEED y _CHANNELS no devuelven el valor elegido y un ioctl desconocido da 0) |
| 3164 | `PENDIENTE` | Buffer Underrun/Overrun Protection with Padding | 1 | borrada | no existe en Portix: no hay mezclador, síntesis ni ruta de audio (las muestras de /dev/dsp se descartan, T-184) |
| 3165 | `RESUMEN-DE-EPOCA` | Epoch CII Grand Master Sound Subsystem & Audio Pipeline | 1 | borrada | resumen de época sin prueba propia |
| 3166 | `PENDIENTE` | DNS Packet Framing (RFC 1035 header, question, answer) | 4 | borrada | ya la cubre TEST 2731 (DNS real contra 10.0.2.2:10053: dos registros A, CNAME con compresión y NXDOMAIN) |
| 3167 | `PENDIENTE` | /etc/resolv.conf Nameservers | 4 | borrada | ya la cubre TEST 2751 (/etc/resolv.conf con el servidor de la concesión DHCP) |
| 3168 | `PENDIENTE` | /etc/hosts Static Resolution | 1 | borrada | no existe en Portix: el resolvedor no lee /etc/hosts |
| 3169 | `PENDIENTE` | TCP Sliding Window & Advertised Window Flow Control | 4 | borrada | ya la cubre el runner (control de flujo: lector dormido con 256 KiB entrantes, ventana dinámica y escalado RFC 7323) |
| 3170 | `PENDIENTE` | TCP Exponential Backoff Retransmission Timer | 4 | borrada | ya la cubre el runner («TCP: retransmision de SYN con RTO exponencial hacia 10.255.255.1») |
| 3171 | `PENDIENTE` | HTTP 1.1 Keep-Alive Connection Reuse | 4 | borrada | no existe en Portix: HTTP keep-alive (httpd y curl usan una conexión por petición) |
| 3174 | `PENDIENTE` | Loopback Throughput with Zero Dropped Packets | 1 | borrada | título vago: no nombra un comportamiento comprobable |
| 3175 | `RESUMEN-DE-EPOCA` | Epoch CIII Grand Master Advanced Networking & DNS | 1 | borrada | resumen de época sin prueba propia |
| 3177 | `PENDIENTE` | SMP Multi-Core Stability Across 4 Virtual CPUs | 1 | borrada | título vago: no nombra un comportamiento comprobable |
| 3178 | `PENDIENTE` | In-OS Self-Hosting Capability | 1 | borrada | título vago: no nombra un comportamiento comprobable |
| 3179 | `PENDIENTE` | Fast Syscall Dispatch Latency (< 200 cycles) | 1 | borrada | título vago: no nombra un comportamiento comprobable |
| 3180 | `PENDIENTE` | Concurrent FS Stress Integrity | 1 | borrada | título vago: no nombra un comportamiento comprobable |
| 3181 | `PENDIENTE` | Clean Graphic-to-Text Console Mode Switching | 6 | borrada | vive en la consola de texto del núcleo (`kernel/src/ui/terminal_r3.rs`), que la suite no abre; T-112 la convierte en la VT y trae sus pruebas (anotado en el ticket). **Vuelve en T-112 L1** (2026-12-19, `82d2f4e`): prueba en el anfitrión en `scripts/test_t112_consola_host.py` ([evidencia](../t112/L1.md)) |
| 3182 | `PENDIENTE` | Zero Memory Leak Across 10,000 Process Spawn/Exit Cycles | 6 | borrada | ya la cubre la comprobación del runner «Procesos: sin fuga de marcos tras 100 fork+exec (/proc/frames estable)» |
| 3183 | `PENDIENTE` | Segmentation Fault Recovery & Kernel Resilience | 6 | borrada | ya la cubren TEST 2737, 2864 y 4964 (el hijo muere por SIGSEGV y el padre sigue) |
| 3184 | `PENDIENTE` | Standalone Independent OS Architecture with Complete Linux ABI | 1 | borrada | título vago: no nombra un comportamiento comprobable |
| 3185 | `RESUMEN-DE-EPOCA` | Epoch CIV Grand Master 104-Epoch Triumph: Full Operating System | 1 | borrada | resumen de época sin prueba propia |
| 3186 | `PENDIENTE` | rootfs footprint minimization and on-demand package layout | 1 | borrada | título vago: no nombra un comportamiento comprobable |
| 3187 | `PENDIENTE` | dynamic package registration via /var/pkg/installed.db verified | 2 | borrada | ya la cubre el runner («Store: instalacion real reflejada desde /var/pkg/installed.db») |
| 3188 | `PENDIENTE` | headless payload delivery protocol and repository manifest verified | 1 | borrada | título vago: no nombra un comportamiento comprobable |
| 3189 | `PENDIENTE` | sha256 cryptographic package integrity validation verified | 2 | borrada | ya la cubre el runner («PKG: paquete corrupto RECHAZADO por SHA-256 real») |
| 3190 | `PENDIENTE` | lazy component loading and relocatable package boundaries verified | 1 | borrada | título vago: no nombra un comportamiento comprobable |
| 3191 | `PENDIENTE` | modular runtime abi isolation for ring-3 application modules verified | 1 | borrada | título vago: no nombra un comportamiento comprobable |
| 3192 | `PENDIENTE` | dynamic symlink resolution for package binaries in /bin/ verified | 2 | borrada | ya la cubre el runner (T-002: los enlaces simbólicos de musl-dev se siguen en el ext2 y tcc enlaza) |
| 3193 | `PENDIENTE` | atomic package upgrade and transaction rollback state verified | 2 | borrada | no existe en Portix: transacciones y vuelta atrás en pkg |
| 3194 | `PENDIENTE` | zero preinstalled payload invariant on default rootfs image verified | 1 | borrada | título vago: no nombra un comportamiento comprobable |
| 3195 | `RESUMEN-DE-EPOCA` | Epoch CV Grand Master Modular Packaging & Footprint Decoupling verified | 1 | borrada | resumen de época sin prueba propia |
| 3196 | `PENDIENTE` | non-blocking http get request dispatch via userspace curl verified | 2 | borrada | título vago: «non-blocking» sin comportamiento comprobable; las descargas de curl las cubre el runner |
| 3197 | `PENDIENTE` | chunked transfer encoding stream parsing without buffer overflow verified | 1 | borrada | no existe en Portix: curl no entiende chunked |
| 3198 | `PENDIENTE` | tls 1.3 frame serialization (rfc 8446 chacha20-poly1305) verified | 2 | borrada | ya la cubre el runner («[CURL-TLS-OK] canal TLS 1.3 verificado: TLS_CHACHA20_POLY1305_SHA256») |
| 3199 | `PENDIENTE` | payload streaming directly into vfs destination file verified | 2 | borrada | ya la cubre TEST 2867 y el runner (curl -o guarda en el ext2: «Python: script de la sonda descargado al ext2») |
| 3200 | `PENDIENTE` | http 1.1 keep-alive connection reuse across package fetches verified | 2 | borrada | no existe en Portix: reutilizar conexiones HTTP (curl manda Connection: close) |
| 3201 | `PENDIENTE` | byte-range download resumption header (bytes=0- / 206 partial) verified | 2 | borrada | no existe en Portix: reanudar descargas con Range |
| 3202 | `PENDIENTE` | mime-type binary verification (application/octet-stream) verified | 2 | borrada | no existe en Portix: comprobar Content-Type en las descargas |
| 3203 | `PENDIENTE` | dns caching with ttl expiry and fast resolver fallback verified | 2 | borrada | no existe en Portix: caché de DNS con TTL |
| 3204 | `PENDIENTE` | user-agent rfc header compliance (portix-curl/1.0 x86_64 rust) verified | 2 | borrada | título vago: la cabecera User-Agent es una constante que ningún servidor de la suite lee |
| 3205 | `RESUMEN-DE-EPOCA` | Epoch CVI Grand Master Userspace HTTP/HTTPS Ingest Pipeline verified | 1 | borrada | resumen de época sin prueba propia |
| 3206 | `PENDIENTE` | on-demand c/c++ toolchain unpacking and elf execution permission verified | 2 | borrada | ya la cubre el runner (pkg install gcc-toolchain y gcc compila y el binario corre) |
| 3207 | `PENDIENTE` | clang/gcc compatibility engine argument parsing (-v, -o, -c) verified | 2 | borrada | ya la cubre el runner (gcc -v, gcc -O2 -Wall -o y gcc -c rechazado con error) |
| 3208 | `PENDIENTE` | rustc ast and mir compilation staging buffers in /tmp verified | 1 | borrada | título vago: no nombra un comportamiento comprobable |
| 3209 | `PENDIENTE` | cargo project manifest parsing (Cargo.toml [package] [dependencies]) verified | 2 | borrada | no existe en Portix: leer Cargo.toml (cargo-portix solo mira si existe) |
| 3210 | `PENDIENTE` | dynamic compiler invocation via sys_execve from shell verified | 2 | borrada | ya la cubre el runner (make lanza gcc por /bin/sh -c: «ejecutada via /bin/sh») |
| 3211 | `PENDIENTE` | relocatable compiler search prefix (/usr/bin, /usr/lib) verified | 2 | borrada | título vago: «prefijo reubicable» sin comportamiento comprobable |
| 3212 | `PENDIENTE` | standard c library header inclusion paths (/usr/include) verified | 2 | borrada | ya la cubre el runner (T-003: gcc de Alpine con las cabeceras de musl-dev en /usr/include) |
| 3213 | `PENDIENTE` | static library linking (libc.a, libportix.a) with zero missing symbols verified | 2 | borrada | ya la cubre el runner (T-003: gcc -static enlaza sin símbolos que falten y el ejecutable corre) |
| 3214 | `PENDIENTE` | out-of-tree userland project compilation and immediate execution verified | 2 | borrada | ya la cubre el runner (T-005b: rustc compila hola.rs y el binario corre; PCC compila y ejecuta) |
| 3215 | `RESUMEN-DE-EPOCA` | Epoch CVII Grand Master On-Demand Toolchain & Compiler Infrastructure verified | 1 | borrada | resumen de época sin prueba propia |
| 3217 | `PENDIENTE` | subpixel font rendering anti-flicker double buffering verified | 1 | borrada | no existe en Portix: sin rasterizador de fuentes vectoriales ni composición por hardware |
| 3218 | `PENDIENTE` | precise window border collision detection and dragging constraint verified | 6 | borrada | la lógica existe en `portix-wm`, pero no tiene un punto de entrada que `test_posix` pueda llamar; T-111, que reescribe esa parte, trae sus pruebas en el anfitrión (anotado en el ticket) |
| 3219 | `PENDIENTE` | hardware-accelerated 32bpp alpha blending compositing algorithm verified | 1 | borrada | no existe en Portix: sin rasterizador de fuentes vectoriales ni composición por hardware |
| 3220 | `PENDIENTE` | pdp (portix display protocol) ipc message passing between wm and clients verified | 6 | borrada | Portix no tiene el protocolo PDP: solo una `Surface` en memoria en `portix-rt/src/gfx.rs`, sin IPC ni `/tmp/wm/client.win` |
| 3221 | `PENDIENTE` | multi-window z-order depth sorting and focus management verified | 6 | borrada | la lógica existe en `portix-wm`, pero no tiene un punto de entrada que `test_posix` pueda llamar; T-111, que reescribe esa parte, trae sus pruebas en el anfitrión (anotado en el ticket) |
| 3222 | `PENDIENTE` | mouse cursor sprite overlay without background dirt artifacts verified | 1 | borrada | título vago: no nombra un comportamiento comprobable |
| 3223 | `PENDIENTE` | clean vbe 1024x768 dirty rectangle update batching verified | 1 | borrada | título vago: no nombra un comportamiento comprobable |
| 3224 | `PENDIENTE` | display refresh rate synchronization (60 hz vsync emulation) verified | 1 | borrada | título vago: no nombra un comportamiento comprobable |
| 3225 | `RESUMEN-DE-EPOCA` | Epoch CVIII Grand Master Modern Window Compositor & PDP Protocol verified | 1 | borrada | resumen de época sin prueba propia |
| 3226 | `PENDIENTE` | unified portixbootinfo structure contract between bios and uefi verified | 5 | borrada | ya la cubre scripts/ci_arranque.py (CI: portix.img y portix.iso arrancan en BIOS y en UEFI hasta PID 1 con la raíz ext2) |
| 3227 | `PENDIENTE` | contiguous block i/o disk sector reading for kernel.bin verified | 5 | borrada | ya la cubre scripts/ci_arranque.py (CI: portix.img y portix.iso arrancan en BIOS y en UEFI hasta PID 1 con la raíz ext2); el cargador UEFI lee kernel.bin por Block I/O |
| 3228 | `PENDIENTE` | clean 8gb identity page table initialization in uefi loader verified | 5 | borrada | ya la cubre scripts/ci_arranque.py (CI: portix.img y portix.iso arrancan en BIOS y en UEFI hasta PID 1 con la raíz ext2); las tablas de páginas del cargador son un detalle interno: sin ellas no se llega a PID 1 |
| 3229 | `PENDIENTE` | exitbootservices memory map transition and runtime reclamation verified | 5 | borrada | ya la cubre scripts/ci_arranque.py (CI: portix.img y portix.iso arrancan en BIOS y en UEFI hasta PID 1 con la raíz ext2); el núcleo corre después de ExitBootServices |
| 3230 | `PENDIENTE` | acpi rsdp / xsdt table discovery across firmware types verified | 5 | borrada | ya la cubre el runner («T-025: la MADT lista exactamente N LAPIC») y TEST 2704 (/proc/cpuinfo con una entrada por CPU); el núcleo encuentra la MADT desde el RSDP |
| 3231 | `PENDIENTE` | dual gpt and mbr partition scheme coexistence and esp detection verified | 5 | borrada | ya la cubre TEST 5007 (MBR) y TEST 3031 (GPT); la ESP solo se busca al arrancar de un disco GPT, que la imagen no usa |
| 3232 | `PENDIENTE` | linear framebuffer detection via gop and vbe interfaces verified | 5 | borrada | ya la cubre el runner («VBE LFB modo real (1024x768, bpp/pitch del HW)»); el camino GOP lo ejerce el arranque UEFI de scripts/ci_arranque.py |
| 3233 | `PENDIENTE` | cr3 paging isolation from firmware table corruption verified | 1 | borrada | título vago: no nombra un comportamiento comprobable |
| 3234 | `PENDIENTE` | virtualbox and qemu dual-firmware resilience and recovery verified | 1 | borrada | título vago: no nombra un comportamiento comprobable |
| 3235 | `RESUMEN-DE-EPOCA` | Epoch CIX Grand Master Dual Bootloader Architecture (BIOS + UEFI) verified | 1 | borrada | resumen de época sin prueba propia |
| 3236 | `PENDIENTE` | vdi dynamic sparse header validation and block allocation table verified | 1 | borrada | título vago: no nombra un comportamiento comprobable (formato de la imagen que fabrica el anfitrión: no es del sistema en marcha) |
| 3237 | `PENDIENTE` | vmdk monolithic flat and sparse descriptor parsing verified | 1 | borrada | título vago: no nombra un comportamiento comprobable (formato de la imagen que fabrica el anfitrión: no es del sistema en marcha) |
| 3238 | `PENDIENTE` | iso 9660 and raw disk image dual-hybrid layout verification verified | 1 | borrada | título vago: no nombra un comportamiento comprobable (formato de la imagen que fabrica el anfitrión: no es del sistema en marcha) |
| 3239 | `PENDIENTE` | block device sector geometry alignment (512-byte and 4096-byte) verified | 1 | borrada | título vago: no nombra un comportamiento comprobable (formato de la imagen que fabrica el anfitrión: no es del sistema en marcha) |
| 3241 | `PENDIENTE` | virtualbox ide / sata storage controller compatibility verified | 1 | borrada | título vago: no nombra un comportamiento comprobable |
| 3242 | `PENDIENTE` | qemu e1000 and virtio hardware fallback negotiation verified | 1 | borrada | título vago: no nombra un comportamiento comprobable |
| 3243 | `PENDIENTE` | headless ci automated test pipeline determinism | 1 | borrada | título vago: no nombra un comportamiento comprobable |
| 3245 | `RESUMEN-DE-EPOCA` | Epoch CX Grand Master Virtualization & Multi-Format Storage Engine verified | 1 | borrada | resumen de época sin prueba propia |
| 3246 | `PENDIENTE` | acpi dsdt and ssdt bytecode table parsing and header validation verified | 1 | borrada | no existe en Portix: no hay intérprete de AML |
| 3247 | `PENDIENTE` | aml (acpi machine language) opcode execution environment verified | 1 | borrada | no existe en Portix: no hay intérprete de AML |
| 3248 | `PENDIENTE` | cpu c-states (c0-c3) halt instruction and idle scheduler loop verified | 1 | borrada | título vago: no nombra un comportamiento comprobable |
| 3249 | `PENDIENTE` | s5 software poweroff acpi shutdown sequence via pm1a control port verified | 5 | convertida | comprobación del runner: «Apagado ACPI S5: poweroff para la maquina y QEMU sale solo con codigo 0» (arranque con la raíz en NVMe, sin -no-reboot: un triple fallo reiniciaría) |
| 3250 | `PENDIENTE` | real-time clock (rtc) cmos alarm interrupts and periodic ticks verified | 5 | borrada | no existe en Portix: alarma y tick periódico del RTC (time/rtc.rs solo lee la hora del CMOS) |
| 3253 | `PENDIENTE` | apic timer recalibration on power state change verified | 1 | borrada | título vago: no nombra un comportamiento comprobable |
| 3254 | `PENDIENTE` | pci power management (d0-d3) device state transitions verified | 1 | borrada | no existe en Portix: sin gestión de energía PCI |
| 3255 | `RESUMEN-DE-EPOCA` | Epoch CXI Grand Master ACPI Power Management & Thermal Control verified | 1 | borrada | resumen de época sin prueba propia |
| 3256 | `PENDIENTE` | cluster chain allocation atomic commit and rollback protection verified | 1 | borrada | no existe en Portix: FAT sin transacciones; no hay dcache |
| 3257 | `PENDIENTE` | fat mirroring consistency check between fat1 and fat2 verified | 5 | borrada | no existe en Portix: escritura observable en una FAT (la de /boot es de solo lectura, vfat no se monta en dispositivos, T-212, y fsck no compara las FAT) |
| 3258 | `PENDIENTE` | lfn (long file name) directory entry checksum verification verified | 5 | borrada | no existe en Portix: comprobación de la suma de las entradas LFN (el lector FAT no la verifica) |
| 3259 | `PENDIENTE` | ext2 superblock revision 1 inode allocation bitmap integrity verified | 5 | borrada | ya la cubre el runner («L2: e2fsck -fn del anfitrion sobre el ext2 escrito por Portix (salida 0)» y T-001: indirecto triple) y TEST 4912 |
| 3260 | `PENDIENTE` | dirty buffer cache flushing on sys_sync syscall verified | 5 | borrada | ya la cubre TEST 4941 (volcado diferido: los datos esperan en memoria hasta sync/fsync y entonces bajan a disco) |
| 3261 | `PENDIENTE` | directory traversal cache (dcache) lru eviction policy verified | 1 | borrada | no existe en Portix: FAT sin transacciones; no hay dcache |
| 3262 | `PENDIENTE` | file truncation with cluster deallocation accounting verified | 5 | borrada | ya la cubre el runner («T-001: truncar libera todo el arbol triple») y TEST 4912 (ftruncate) |
| 3263 | `PENDIENTE` | sparse file hole punching and non-allocated cluster reads verified | 5 | borrada | no existe en Portix: FALLOC_FL_PUNCH_HOLE (fallocate solo admite KEEP_SIZE); la lectura de huecos la cubre «T-001: fichero disperso de 4,5 GiB con solo 4 bloques» |
| 3265 | `RESUMEN-DE-EPOCA` | Epoch CXII Grand Master Filesystem Integrity & Transactional Storage verified | 1 | borrada | resumen de época sin prueba propia |
| 3266 | `PENDIENTE` | process capability sets (cap_sys_admin, cap_net_raw) enforcement verified | 3 | borrada | no existe en Portix: capacidades por separado (capset da ENOSYS; el privilegio es euid 0) |
| 3267 | `PENDIENTE` | chroot jail filesystem path isolation and escape prevention verified | 3 | borrada | ya la cubre TEST 4930 (chroot real: «..» no sube de la raíz) |
| 3268 | `PENDIENTE` | strict file permission bit enforcement (0755, 0644, 0600) verified | 3 | borrada | ya la cubre TEST 4980 y 4981 (access, open, execve y creación con los bits del inodo) |
| 3269 | `PENDIENTE` | user and group credential switching (setuid, setgid, seteuid) verified | 3 | borrada | ya la cubre TEST 4961 y 4962 (setuid, setgid y seteuid con la regla de Linux) |
| 3271 | `PENDIENTE` | w^x (write xor execute) memory page permission enforcement verified | 3 | borrada | ya la cubre TEST 4909 (W^X por página) |
| 3272 | `PENDIENTE` | aslr virtual address entropy generation for elf segments verified | 1 | borrada | no existe en Portix: no hay ASLR ni canario en la pila del núcleo |
| 3273 | `PENDIENTE` | kernel stack canary validation (__stack_chk_fail handling) verified | 1 | borrada | no existe en Portix: no hay ASLR ni canario en la pila del núcleo |
| 3274 | `PENDIENTE` | zero privilege escalation via ptrace or signals verified | 1 | borrada | título vago: no nombra un comportamiento comprobable |
| 3275 | `RESUMEN-DE-EPOCA` | Epoch CXIII Grand Master Ring-3 Sandboxing & Privilege Separation verified | 1 | borrada | resumen de época sin prueba propia |
| 3276 | `PENDIENTE` | zero external crate dependency kernel invariant (100% rust freestanding no_std) verified | 1 | borrada | título vago: no nombra un comportamiento comprobable |
| 3277 | `PENDIENTE` | zero unhandled kernel panics across multi-million operation stress verified | 1 | borrada | título vago: no nombra un comportamiento comprobable |
| 3278 | `PENDIENTE` | dual bios/uefi boot robustness verified on qemu and virtualbox verified | 1 | borrada | título vago: no nombra un comportamiento comprobable |
| 3279 | `PENDIENTE` | on-demand compiler and application ecosystem via headless http delivery verified | 1 | borrada | título vago: no nombra un comportamiento comprobable |
| 3280 | `PENDIENTE` | self-contained ring-3 userland resilience without host libc verified | 1 | borrada | título vago: no nombra un comportamiento comprobable |
| 3281 | `PENDIENTE` | high-performance window compositor with zero text overflow and subpixel quality verified | 1 | borrada | título vago: no nombra un comportamiento comprobable |
| 3282 | `PENDIENTE` | full linux abi compatibility without any linux source code verified | 1 | borrada | título vago: no nombra un comportamiento comprobable |
| 3283 | `PENDIENTE` | deterministic headless ci verification suite with zero test failures verified | 1 | borrada | título vago: no nombra un comportamiento comprobable |
| 3284 | `PENDIENTE` | standalone independent operating system identity and sovereignty verified | 1 | borrada | título vago: no nombra un comportamiento comprobable |
| 3285 | `RESUMEN-DE-EPOCA` | Epoch CXIV Grand Master 114-Epoch Sovereign Operating System Triumph verified | 1 | borrada | resumen de época sin prueba propia |
| 3286 | `PENDIENTE` | ahci sata hba controller probe & pci capability identification verified | 5 | borrada | ya la cubre el runner («Silicio SATA: disco real operado por DMA» y «firma del bloque 0 COINCIDE») |
| 3287 | `PENDIENTE` | ahci generic host control (ghc) & abar mmio memory register mapping verified | 5 | borrada | ya la cubre el runner («Silicio SATA: disco real operado por DMA» y «firma del bloque 0 COINCIDE») |
| 3288 | `PENDIENTE` | ahci enable (ghc.ae = 1) & hba reset (ghc.hr = 1) handshake verified | 5 | borrada | ya la cubre el runner («Silicio SATA: disco real operado por DMA» y «firma del bloque 0 COINCIDE») |
| 3289 | `PENDIENTE` | frame information structure (fis) command h2d (0x27) construction verified | 5 | borrada | ya la cubre el runner («Silicio SATA: disco real operado por DMA» y «firma del bloque 0 COINCIDE») |
| 3290 | `PENDIENTE` | physical region descriptor table (prdt) 64-bit dma descriptor allocation verified | 5 | borrada | ya la cubre el runner («Silicio SATA: disco real operado por DMA» y «firma del bloque 0 COINCIDE») |
| 3291 | `PENDIENTE` | ahci command list header 32-slot command issue & completion tracking verified | 5 | borrada | ya la cubre el runner («Silicio SATA: disco real operado por DMA» y «firma del bloque 0 COINCIDE») |
| 3292 | `PENDIENTE` | sata identify device (0xec) data buffer parsing verified | 5 | borrada | ya la cubre el runner («Silicio SATA: disco real operado por DMA» y «firma del bloque 0 COINCIDE») |
| 3293 | `PENDIENTE` | sata read dma ext (0x25) 48-bit lba high-speed block reading verified | 5 | borrada | ya la cubre el runner («Silicio SATA: disco real operado por DMA» y «firma del bloque 0 COINCIDE») |
| 3294 | `PENDIENTE` | sata write dma ext (0x35) block commit & fis d2h acknowledge verified | 5 | borrada | ya la cubre el runner («Silicio SATA: disco real operado por DMA» y «firma del bloque 0 COINCIDE») y TEST 5008 (mount escribe en la ext2 del disco AHCI y umount2 la vuelca) |
| 3295 | `RESUMEN-DE-EPOCA` | Epoch CXV Grand Master AHCI SATA Storage Architecture verified | 1 | borrada | resumen de época sin prueba propia |
| 3296 | `PENDIENTE` | nvme pcie express controller detection (class 0x01, subclass 0x08) verified | 5 | borrada | ya la cubre el runner («Silicio NVMe: bloque 0 leído por DMA» y «escritura y relectura reales») |
| 3297 | `PENDIENTE` | nvme mmio register layout (cap, vs, cc, csts, aqa, asq, acq) verified | 5 | borrada | ya la cubre el runner («Silicio NVMe: bloque 0 leído por DMA» y «escritura y relectura reales») |
| 3298 | `PENDIENTE` | nvme admin submission queue & admin completion queue setup verified | 5 | borrada | ya la cubre el runner («Silicio NVMe: bloque 0 leído por DMA» y «escritura y relectura reales») |
| 3299 | `PENDIENTE` | nvme doorbell register stride & submission tracking verified | 5 | borrada | ya la cubre el runner («Silicio NVMe: bloque 0 leído por DMA» y «escritura y relectura reales») |
| 3300 | `PENDIENTE` | nvme identify controller (0x06) command execution & capability parse verified | 5 | borrada | ya la cubre el runner («Silicio NVMe: bloque 0 leído por DMA» y «escritura y relectura reales») |
| 3301 | `PENDIENTE` | nvme i/o queue pair creation (create i/o cq & create i/o sq) verified | 5 | borrada | ya la cubre el runner («Silicio NVMe: bloque 0 leído por DMA» y «escritura y relectura reales») |
| 3302 | `PENDIENTE` | nvme block read command with physical region page (prp1/prp2) verified | 5 | borrada | ya la cubre el runner («Silicio NVMe: bloque 0 leído por DMA» y «escritura y relectura reales») |
| 3303 | `PENDIENTE` | nvme block write command with completion queue phase tag verified | 5 | borrada | ya la cubre el runner («Silicio NVMe: bloque 0 leído por DMA» y «escritura y relectura reales») |
| 3304 | `PENDIENTE` | nvme namespace (nsid 1) lba formatting (512b / 4096b block size) verified (el sustrato existe: driver NVMe rea | 5 | borrada | ya la cubre el runner («Silicio NVMe: bloque 0 leído por DMA» y «escritura y relectura reales») y TEST 5012/5013 (namespace de 4096 B junto al de 512 B) |
| 3305 | `RESUMEN-DE-EPOCA` | Epoch CXVI Grand Master NVMe PCIe Storage Architecture verified | 1 | borrada | resumen de época sin prueba propia |
| 3306 | `PENDIENTE` | ipv6 40-byte fixed header validation (version 6, hop limit, flow label) verified | 4 | borrada | ya la cubre el runner (ping6 real a fec0::3 y ::1) |
| 3307 | `PENDIENTE` | ipv6 128-bit address manipulation and zero-compressed string formatting verified | 4 | borrada | ya la cubre el runner (fec0::5054:ff:fe12:3456/64 impresa comprimida por ip6) |
| 3308 | `PENDIENTE` | ipv6 link-local address derivation (fe80::/64) from mac via eui-64 verified | 4 | borrada | ya la cubre el runner (SLAAC desde el RA real, vecino fe80::2 en la caché NDP, NS/NA reales y DAD) |
| 3309 | `PENDIENTE` | icmpv6 framing and pseudo-header checksum calculation verified | 4 | borrada | ya la cubre el runner («IPv6: ICMPv6 Echo con suma de pseudo-cabecera, 3 respuestas reales y RTT por TSC») |
| 3310 | `PENDIENTE` | ipv6 neighbor discovery (neighbor solicitation / neighbor advertisement) verified | 4 | borrada | ya la cubre el runner (SLAAC desde el RA real, vecino fe80::2 en la caché NDP, NS/NA reales y DAD) |
| 3311 | `PENDIENTE` | ipv6 router solicitation & router advertisement for slaac auto-configuration verified | 4 | borrada | ya la cubre el runner (SLAAC desde el RA real, vecino fe80::2 en la caché NDP, NS/NA reales y DAD) |
| 3312 | `PENDIENTE` | ipv6 solicited-node multicast address mapping (ff02::1:ffxx:xxxx) verified | 4 | borrada | ya la cubre el runner (DAD: NS al multicast de nodo solicitado) |
| 3313 | `PENDIENTE` | POSIX AF_INET6 Socket API | 4 | borrada | ya la cubre el runner (curl por TCP/IPv6 y accept4 con sockaddr_in6 de 28 bytes) |
| 3314 | `PENDIENTE` | dual-stack ipv4/ipv6 transparent routing based on address family verified | 4 | borrada | ya la cubre el runner (HTTPS por bucle local IPv4 e IPv6 con el mismo httpd) |
| 3315 | `RESUMEN-DE-EPOCA` | Epoch CXVII Grand Master IPv6 Dual-Stack Network Architecture verified | 1 | borrada | resumen de época sin prueba propia |
| 3316 | `PENDIENTE` | Raw Socket Allocation | 4 | borrada | no existe en Portix: sockets crudos (socket() da EINVAL con SOCK_RAW) |
| 3318 | `PENDIENTE` | promiscuous network frame capture in ring 3 for diagnostics verified | 1 | borrada | no existe en Portix: no hay modo promiscuo ni cortafuegos |
| 3320 | `PENDIENTE` | firewall rule matching by protocol, cidr subnet, and port ranges verified | 1 | borrada | no existe en Portix: no hay modo promiscuo ni cortafuegos |
| 3322 | `PENDIENTE` | per-rule packet and byte accounting telemetry in firewall verified | 1 | borrada | no existe en Portix: no hay modo promiscuo ni cortafuegos |
| 3323 | `PENDIENTE` | syn flood protection with sliding-window connection rate limiting verified | 1 | borrada | no existe en Portix: no hay modo promiscuo ni cortafuegos |
| 3325 | `RESUMEN-DE-EPOCA` | Epoch CXVIII Grand Master Network Firewall & Raw Sockets verified | 1 | borrada | resumen de época sin prueba propia |
| 3326 | `PENDIENTE` | pure rust vector font rasterizer (quadratic & cubic bezier curves) verified | 1 | borrada | no existe en Portix: sin rasterizador de fuentes vectoriales ni composición por hardware |
| 3327 | `PENDIENTE` | subpixel antialiased text rendering with 8-bit coverage blending verified | 1 | borrada | no existe en Portix: sin rasterizador de fuentes vectoriales ni composición por hardware |
| 3328 | `PENDIENTE` | horizontal font metric tables (advance width, left side bearing, kerning) verified | 1 | borrada | no existe en Portix: sin rasterizador de fuentes vectoriales ni composición por hardware |
| 3329 | `PENDIENTE` | in-memory glyph cache for zero-latency 60 fps text rendering verified | 1 | borrada | título vago: no nombra un comportamiento comprobable |
| 3331 | `PENDIENTE` | gaussian drop shadows with soft edge gradient for active windows verified | 6 | borrada | título de aspecto: no nombra un resultado comprobable |
| 3332 | `PENDIENTE` | interactive gui button widget with normal, hover, and pressed states verified | 6 | borrada | `portix-wm` no tiene widgets de botón ni de caja de texto |
| 3333 | `PENDIENTE` | interactive gui text box widget with blinking text insertion cursor verified | 6 | borrada | `portix-wm` no tiene widgets de botón ni de caja de texto |
| 3334 | `PENDIENTE` | resizable window frame with edge grip collision and aspect ratio constraints verified | 6 | borrada | `portix-wm` no redimensiona arrastrando el borde |
| 3335 | `RESUMEN-DE-EPOCA` | Epoch CXIX Grand Master Vector Graphics & Next-Gen UI verified | 1 | borrada | resumen de época sin prueba propia |
| 3336 | `PENDIENTE` | ansi truecolor 24-bit color sequence parsing verified | 1 | borrada | no existe en Portix: la consola no tiene color de 24 bits ni transparencia |
| 3337 | `PENDIENTE` | direct rgb 16.7-million color depth rendering without 256-color truncation verified | 1 | borrada | no existe en Portix: la consola no tiene color de 24 bits ni transparencia |
| 3338 | `PENDIENTE` | compound text attributes: simultaneous bold, italic, underline, strikethrough verified | 6 | borrada | la fuente de `portix-wm` no tiene negrita, cursiva, subrayado ni tachado |
| 3340 | `PENDIENTE` | interactive mouse text selection and clipboard buffer copy/paste verified | 6 | borrada | `portix-wm` no tiene selección de texto ni portapapeles propio |
| 3341 | `PENDIENTE` | intelligent word-wrap with full word boundary preservation verified | 6 | borrada | `portix-wm` no parte líneas por palabras |
| 3342 | `PENDIENTE` | terminal background variable transparency with composite layer pass-through verified | 1 | borrada | no existe en Portix: la consola no tiene color de 24 bits ni transparencia |
| 3344 | `PENDIENTE` | sub-millisecond terminal render latency per text frame verified | 1 | borrada | título vago: no nombra un comportamiento comprobable |
| 3345 | `RESUMEN-DE-EPOCA` | Epoch CXX Grand Master 24-Bit TrueColor Terminal verified | 1 | borrada | resumen de época sin prueba propia |
| 3347 | `PENDIENTE` | hierarchical extent indexing: internal branch nodes and leaf nodes verified | 5 | borrada | no existe en Portix: extents de ext4 (el ext2 de Portix no monta un volumen con extents: TEST 5009 exige EINVAL en la p2 ext4) |
| 3348 | `PENDIENTE` | 48-bit physical block addressing via split high/low extent fields verified | 5 | borrada | no existe en Portix: extents de ext4 (el ext2 de Portix no monta un volumen con extents) |
| 3349 | `PENDIENTE` | uninitialized extent flag handling for fast fallocate preallocation verified | 5 | borrada | no existe en Portix: extents de ext4 sin inicializar (no hay extents; fallocate lo cubre TEST 394) |
| 3351 | `PENDIENTE` | contiguous block clusters: single extent mapping up to 128 mb of data verified | 5 | borrada | no existe en Portix: extents de ext4 (el ext2 de Portix no monta un volumen con extents) |
| 3352 | `PENDIENTE` | dynamic extent tree growth and block allocation in runtime verified | 5 | borrada | no existe en Portix: extents de ext4 (el ext2 de Portix no monta un volumen con extents) |
| 3353 | `PENDIENTE` | jbd2 journaling block parsing (descriptor, commit, and revoke blocks) verified | 1 | borrada | no existe en Portix: no hay journaling (jbd2) |
| 3355 | `RESUMEN-DE-EPOCA` | Epoch CXXI Grand Master Modern Ext4 Filesystem verified | 1 | borrada | resumen de época sin prueba propia |
| 3356 | `PENDIENTE` | iso 9660 supplementary volume descriptor (svd) detection at sector 17 verified | 1 | borrada | no existe en Portix: sin Joliet ni Rock Ridge |
| 3357 | `PENDIENTE` | joliet unicode ucs-2 / big-endian string decoding verified | 1 | borrada | no existe en Portix: sin Joliet ni Rock Ridge |
| 3358 | `PENDIENTE` | long filename support (up to 64 unicode characters) on optical media verified | 1 | borrada | no existe en Portix: sin Joliet ni Rock Ridge |
| 3359 | `PENDIENTE` | system use sharing protocol (susp) record discovery in directory entries verified | 1 | borrada | no existe en Portix: sin Joliet ni Rock Ridge |
| 3360 | `PENDIENTE` | rock ridge interchange protocol (rrip) nm & px parsing verified | 1 | borrada | no existe en Portix: sin Joliet ni Rock Ridge |
| 3361 | `PENDIENTE` | rock ridge symbolic link (sl) record resolution verified | 1 | borrada | no existe en Portix: sin Joliet ni Rock Ridge |
| 3364 | `PENDIENTE` | 2048-byte sector read cache with multi-block continuous read optimization verified | 5 | borrada | no existe en Portix: caché de lectura de sectores ATAPI (atapi.rs lee cada sector del CD bajo demanda) |
| 3365 | `RESUMEN-DE-EPOCA` | Epoch CXXII Grand Master ISO 9660 Joliet & Rock Ridge Extensions verified | 1 | borrada | resumen de época sin prueba propia |
| 3368 | `PENDIENTE` | dual-boot partitioning scheme generation (mbr for bios / gpt for uefi) verified | 2 | borrada | no existe en Portix: un instalador en disco (no hay ninguno en userland ni en el WM) |
| 3369 | `PENDIENTE` | esp fat32 (64 mb) & root filesystem partition creation and layout verified | 2 | borrada | no existe en Portix: un instalador en disco (no hay ninguno en userland ni en el WM) |
| 3370 | `PENDIENTE` | rootfs base directory hierarchy deployment (/bin, /etc, /usr, /lib, /var) verified | 2 | borrada | no existe en Portix: un instalador en disco (no hay ninguno en userland ni en el WM) |
| 3371 | `PENDIENTE` | dual bootloader installer verification (boot.bin + stage2.bin & bootx64.efi) verified | 2 | borrada | no existe en Portix: un instalador en disco (no hay ninguno en userland ni en el WM) |
| 3372 | `PENDIENTE` | system configuration synthesis (/etc/fstab, /etc/os-release, /etc/hostname) verified | 2 | borrada | no existe en Portix: un instalador en disco (no hay ninguno en userland ni en el WM) |
| 3373 | `PENDIENTE` | non-destructive dry-run installation mode (--dry-run) verified | 2 | borrada | no existe en Portix: un instalador en disco (no hay ninguno en userland ni en el WM) |
| 3374 | `PENDIENTE` | clean installation return code and completion banner verification verified | 2 | borrada | no existe en Portix: un instalador en disco (no hay ninguno en userland ni en el WM) |
| 3375 | `RESUMEN-DE-EPOCA` | Epoch CXXIII Grand Master Interactive Guided System Installer verified | 1 | borrada | resumen de época sin prueba propia |
| 3376 | `PENDIENTE` | intel high definition audio (hda / azalia) controller reset (gctl.crst = 1) verified | 5 | borrada | ya la cubre el runner («Silicio HDA: identidad del códec por verbos» y «VendorID real del códec»: hacen falta el reset del controlador, el CORB/RIRB y STATESTS) |
| 3377 | `PENDIENTE` | hda command output ring buffer (corb) dma memory descriptor allocation verified | 5 | borrada | ya la cubre el runner («Silicio HDA: identidad del códec por verbos» y «VendorID real del códec»: hacen falta el reset del controlador, el CORB/RIRB y STATESTS) |
| 3379 | `PENDIENTE` | hda codec interrogation verb dispatch and parameter query parsing verified | 5 | borrada | ya la cubre el runner («Silicio HDA: identidad del códec por verbos» y «VendorID real del códec»: hacen falta el reset del controlador, el CORB/RIRB y STATESTS) |
| 3380 | `PENDIENTE` | high definition audio output stream setup (48 khz / 24-bit / multi-channel) verified | 5 | borrada | no existe en Portix: salida de audio PCM (setup_bdl_ring reserva el anillo pero write_pcm_samples no tiene llamadas; /dev/dsp descarta las muestras, T-184) |
| 3381 | `PENDIENTE` | usb 3.0 xhci host controller detection (class 0x0c, subclass 0x03, prog_if 0x30) verified | 5 | borrada | ya la cubre el runner («Silicio USB: descriptor leído por EP0», «almacenamiento masivo verificado» y «escritura y relectura por Bulk-Only») |
| 3382 | `PENDIENTE` | xhci operational register mapping (usbcmd, usbsts, crcr, dcbaap) verified | 5 | borrada | ya la cubre el runner («Silicio USB: descriptor leído por EP0», «almacenamiento masivo verificado» y «escritura y relectura por Bulk-Only») |
| 3383 | `PENDIENTE` | xhci command ring & event ring setup with transfer request blocks (trbs) verified | 5 | borrada | ya la cubre el runner («Silicio USB: descriptor leído por EP0», «almacenamiento masivo verificado» y «escritura y relectura por Bulk-Only») |
| 3385 | `RESUMEN-DE-EPOCA` | Epoch CXXIV Centennial Grand Master Triumph of Portix OS: Modern Storage, Dual-Stack Net, Vector UI & Sovereig | 1 | borrada | resumen de época sin prueba propia |
| 3386 | `PENDIENTE` | acpi madt table signature 'apic' and length header parsing verified | 5 | borrada | ya la cubre el runner («T-025: la MADT lista exactamente N LAPIC») y TEST 2704 (/proc/cpuinfo con una entrada por CPU) |
| 3387 | `PENDIENTE` | local apic default physical base address (0xfee00000) mapping verified | 5 | borrada | ya la cubre el runner («T-025: N nucleos en linea (BSP + AP arrancados de verdad)» y «el AP 1 leyo su propio APIC ID»); el AP lee su APIC ID por la LAPIC en 0xFEE00000 |
| 3388 | `PENDIENTE` | logical processor enumeration via type 0 records (apic id & flags) verified | 5 | borrada | ya la cubre el runner («T-025: la MADT lista exactamente N LAPIC») y TEST 2704 (/proc/cpuinfo con una entrada por CPU) |
| 3389 | `PENDIENTE` | io apic identification via type 1 records (gsi base & mmio) verified | 5 | borrada | no existe en Portix: IO APIC (las interrupciones externas van por el PIC 8259 al BSP) |
| 3390 | `PENDIENTE` | interrupt source override (iso) bus irq to gsi remapping verified | 5 | borrada | no existe en Portix: remapeo por Interrupt Source Override (no hay IO APIC) |
| 3391 | `PENDIENTE` | local apic non-maskable interrupt (nmi) source routing verified | 5 | borrada | no existe en Portix: enrutado de NMI por la LAPIC (LINT0/LINT1 quedan enmascarados) |
| 3392 | `PENDIENTE` | per-cpu data block structure allocation and gs segment base verified | 5 | borrada | ya la cubre el runner («T-025 E3a: invariante swapgs/GS por CPU intacto» y «T-025 E3b: N TSS distintas, una por CPU») |
| 3393 | `PENDIENTE` | local apic timer calibration against pit frequency reference verified | 5 | borrada | ya la cubre el runner («T-025 E3b: temporizador LAPIC de cada AP a 100 Hz frente al PIT del BSP») |
| 3394 | `PENDIENTE` | inter-processor interrupt (ipi) dispatch register (icr) layout verified | 5 | borrada | ya la cubre el runner («T-025: IPI 0xF0 atendida por el AP» y «segunda IPI, el contador del AP avanza otra vez (2 -> 3)») |
| 3395 | `RESUMEN-DE-EPOCA` | Epoch CXXV Grand Master Multiprocessor Hardware Discovery verified | 1 | borrada | resumen de época sin prueba propia |
| 3396 | `PENDIENTE` | application processor (ap) 16-bit real-mode bootstrap trampoline verified | 5 | borrada | ya la cubre el runner («T-025: N nucleos en linea (BSP + AP arrancados de verdad)» y «el AP 1 leyo su propio APIC ID») |
| 3397 | `PENDIENTE` | init ipi delivery (command 0x000c4500) assert and deassert cycle verified | 5 | borrada | ya la cubre el runner («T-025: N nucleos en linea (BSP + AP arrancados de verdad)» y «el AP 1 leyo su propio APIC ID») |
| 3398 | `PENDIENTE` | startup ipi (sipi) dispatch with 200us hardware pacing verified | 5 | borrada | ya la cubre el runner («T-025: N nucleos en linea (BSP + AP arrancados de verdad)» y «el AP 1 leyo su propio APIC ID») |
| 3399 | `PENDIENTE` | ap core online atomic handshake barrier (atomic_usize core counter) verified | 5 | borrada | ya la cubre el runner («T-025: N nucleos en linea (BSP + AP arrancados de verdad)» y «el AP 1 leyo su propio APIC ID») |
| 3400 | `PENDIENTE` | independent per-core cr3 paging root and kernel stack isolation verified | 5 | borrada | ya la cubre el runner («T-025 E3b: N TSS distintas» y «T-025 E3c: fork+execve+waitpid con smp on»); cada proceso tiene su CR3 y su pila de núcleo |
| 3401 | `PENDIENTE` | distributed per-cpu runqueues for concurrent lock-free scheduling verified | 5 | borrada | no existe en Portix: la planificación usa la tabla global de procesos bajo el cerrojo grande (arch/bkl.rs): no hay colas por CPU |
| 3402 | `PENDIENTE` | work-stealing algorithm for automatic load rebalancing between cores verified | 1 | borrada | no existe en Portix: sin robo de trabajo ni spinlocks de ticket |
| 3403 | `PENDIENTE` | posix process cpu affinity control (sched_setaffinity & sched_getaffinity) verified | 3 | borrada | ya la cubre TEST 521 a 527 |
| 3404 | `PENDIENTE` | fine-grained ticket spinlock synchronization for shared kernel structures verified | 1 | borrada | no existe en Portix: sin robo de trabajo ni spinlocks de ticket |
| 3405 | `RESUMEN-DE-EPOCA` | Epoch CXXVI Grand Master SMP Multicore Execution Engine verified | 1 | borrada | resumen de época sin prueba propia |
| 3407 | `PENDIENTE` | arm64 general-purpose register bank representation (x0 to x30, sp_el0, sp_el1) verified | 1 | borrada | no existe en Portix: Portix es solo x86_64 |
| 3408 | `PENDIENTE` | processor state (pstate) nzcv condition flags & daif interrupt masks verified | 1 | borrada | no existe en Portix: Portix es solo x86_64 |
| 3409 | `PENDIENTE` | armv8-a exception levels hierarchy (el0 user, el1 kernel, el2 hypervisor, el3 secure) verified | 1 | borrada | no existe en Portix: Portix es solo x86_64 |
| 3410 | `PENDIENTE` | arm64 vector base address register (vbar_el1) exception table layout verified | 1 | borrada | no existe en Portix: Portix es solo x86_64 |
| 3412 | `PENDIENTE` | gic interrupt routing categories (sgi, ppi, spi) verified | 1 | borrada | no existe en Portix: Portix es solo x86_64 |
| 3413 | `PENDIENTE` | arm primecell pl011 uart serial communication driver verified | 1 | borrada | no existe en Portix: Portix es solo x86_64 |
| 3414 | `PENDIENTE` | flattened device tree (fdt / dtb) header magic 0xd00dfeed parser verified | 1 | borrada | no existe en Portix: Portix es solo x86_64 |
| 3415 | `RESUMEN-DE-EPOCA` | Epoch CXXVII Grand Master AArch64 Architectural Foundation verified | 1 | borrada | resumen de época sin prueba propia |
| 3416 | `PENDIENTE` | arm64 4-level translation table descriptor structure (level 0 to 3) verified | 1 | borrada | no existe en Portix: Portix es solo x86_64 |
| 3417 | `PENDIENTE` | translation table base registers (ttbr0_el1 user & ttbr1_el1 kernel) verified | 1 | borrada | no existe en Portix: Portix es solo x86_64 |
| 3418 | `PENDIENTE` | translation control register (tcr_el1) 4kb granule & address size configuration verified | 1 | borrada | no existe en Portix: Portix es solo x86_64 |
| 3419 | `PENDIENTE` | memory attribute indirection register (mair_el1) normal vs device-ngnrne verified | 1 | borrada | no existe en Portix: Portix es solo x86_64 |
| 3420 | `PENDIENTE` | arm64 tlb invalidation instruction sequence (tlbi vmalle1is, dsb ish, isb) verified | 1 | borrada | no existe en Portix: Portix es solo x86_64 |
| 3421 | `PENDIENTE` | arm64 hardware context switch (saving/restoring x0-x30, lr, sp, pstate) verified | 1 | borrada | no existe en Portix: Portix es solo x86_64 |
| 3422 | `PENDIENTE` | arm64 supervisor call (svc #0) userspace syscall dispatch verified | 1 | borrada | no existe en Portix: Portix es solo x86_64 |
| 3423 | `PENDIENTE` | uefi aarch64 bootloader target bootaa64.efi generation & compliance verified | 1 | borrada | no existe en Portix: Portix es solo x86_64 |
| 3424 | `PENDIENTE` | device tree & acpi hardware description handoff from uefi to arm64 kernel verified | 1 | borrada | no existe en Portix: Portix es solo x86_64 |
| 3425 | `RESUMEN-DE-EPOCA` | Epoch CXXVIII Grand Master Dual-Architecture Sovereign Kernel verified | 1 | borrada | resumen de época sin prueba propia |
| 3426 | `PENDIENTE` | html5 token stream lexer (open tags, close tags, self-closing, comments, text) verified | 1 | borrada | no existe en Portix: no hay navegador |
| 3427 | `PENDIENTE` | in-memory document object model (dom) tree builder & node hierarchy verified | 1 | borrada | no existe en Portix: no hay navegador |
| 3428 | `PENDIENTE` | core html element nodes support (html, head, title, body, h1-h6, p, div, a, img, table) verified | 1 | borrada | no existe en Portix: no hay navegador |
| 3429 | `PENDIENTE` | html attribute key-value extractor (id, class, href, src, style, width, height) verified | 1 | borrada | no existe en Portix: no hay navegador |
| 3430 | `PENDIENTE` | standard html entity decoding (&amp;, &lt;, &gt;, &quot;, &nbsp;, numeric) verified | 1 | borrada | no existe en Portix: no hay navegador |
| 3431 | `PENDIENTE` | error-tolerant parsing & automatic tag closure for malformed html streams verified | 1 | borrada | no existe en Portix: no hay navegador |
| 3432 | `PENDIENTE` | dom tree traversal and element lookup by tag name, id and class verified | 1 | borrada | no existe en Portix: no hay navegador |
| 3433 | `PENDIENTE` | hyperlink (<a>) extraction and absolute/relative url resolution verified | 1 | borrada | no existe en Portix: no hay navegador |
| 3434 | `PENDIENTE` | compact textual content representation and whitespace normalization verified | 1 | borrada | no existe en Portix: no hay navegador |
| 3435 | `RESUMEN-DE-EPOCA` | Epoch CXXIX Grand Master DOM Tree & HTML5 Parsing Engine verified | 1 | borrada | resumen de época sin prueba propia |
| 3436 | `PENDIENTE` | css stylesheet tokenizer (selectors, declaration blocks, properties, values) verified | 1 | borrada | no existe en Portix: no hay navegador |
| 3437 | `PENDIENTE` | css cascading rules & specificity computation (inline style > id > class > tag) verified | 1 | borrada | no existe en Portix: no hay navegador |
| 3438 | `PENDIENTE` | box model properties calculation (margin, border, padding, width, height) verified | 1 | borrada | no existe en Portix: no hay navegador |
| 3439 | `PENDIENTE` | typographic styling properties (font-size, font-weight, color, line-height, text-align) verified | 1 | borrada | no existe en Portix: no hay navegador |
| 3440 | `PENDIENTE` | css color format parsing (hex #rgb, #rrggbb, rgb(r,g,b), named standard colors) verified | 1 | borrada | no existe en Portix: no hay navegador |
| 3441 | `PENDIENTE` | render tree construction merging dom nodes with computed css properties verified | 1 | borrada | no existe en Portix: no hay navegador |
| 3442 | `PENDIENTE` | block-level and inline-level normal flow layout positioning verified | 1 | borrada | no existe en Portix: no hay navegador |
| 3443 | `PENDIENTE` | absolute coordinate and dimension calculation (x, y, width, height) per render box verified | 1 | borrada | no existe en Portix: no hay navegador |
| 3445 | `RESUMEN-DE-EPOCA` | Epoch CXXX Grand Master CSS Cascading & Layout Engine verified | 1 | borrada | resumen de época sin prueba propia |
| 3446 | `PENDIENTE` | layout engine integration with os bezier vector rasterizer verified | 1 | borrada | no existe en Portix: no hay navegador |
| 3447 | `PENDIENTE` | subpixel antialiased text rendering at variable points and weights verified | 1 | borrada | no existe en Portix: no hay navegador |
| 3448 | `PENDIENTE` | background fills, rectangular borders and rounded corner rendering verified | 1 | borrada | no existe en Portix: no hay navegador |
| 3450 | `PENDIENTE` | multi-tab browsing support with active document context switching verified | 1 | borrada | no existe en Portix: no hay navegador |
| 3451 | `PENDIENTE` | interactive vertical scrollbar with mouse drag and wheel navigation verified | 1 | borrada | no existe en Portix: no hay navegador |
| 3452 | `PENDIENTE` | hyperlink click collision detection and navigation event trigger verified | 1 | borrada | no existe en Portix: no hay navegador |
| 3453 | `PENDIENTE` | HTTP/1.1 & HTTPS TLS 1.3 Client | 4 | borrada | ya la cubre el runner (curl contra openssl s_server: «ELF: /bin/curl HTTPS real: TLS 1.3 (X25519 + ChaCha20-Poly1305) con cadena X.509 validada» y el GET descifrado) |
| 3454 | `PENDIENTE` | local documentation browsing support (file:///usr/share/doc/index.html) verified | 1 | borrada | no existe en Portix: no hay navegador |
| 3455 | `RESUMEN-DE-EPOCA` | Epoch CXXXI Grand Master Native Graphic Web Browser verified | 1 | borrada | resumen de época sin prueba propia |
| 3456 | `PENDIENTE` | cow superblock structure (magic 0x53574f43, generation, root tree block, uuid) verified | 1 | borrada | no existe en Portix: no hay sistema de ficheros CoW (subvolúmenes, instantáneas, sumas por bloque) |
| 3457 | `PENDIENTE` | copy-on-write invariant (never overwrite blocks in-place, out-of-place allocation) verified | 1 | borrada | no existe en Portix: no hay sistema de ficheros CoW (subvolúmenes, instantáneas, sumas por bloque) |
| 3458 | `PENDIENTE` | b-tree node header and key/item array layout (cowkey: object_id, type, offset) verified | 1 | borrada | no existe en Portix: no hay sistema de ficheros CoW (subvolúmenes, instantáneas, sumas por bloque) |
| 3459 | `PENDIENTE` | b-tree node split and balanced tree growth upon capacity limit verified | 1 | borrada | no existe en Portix: no hay sistema de ficheros CoW (subvolúmenes, instantáneas, sumas por bloque) |
| 3460 | `PENDIENTE` | o(log n) binary search traversal for inode and extent records verified | 1 | borrada | no existe en Portix: no hay sistema de ficheros CoW (subvolúmenes, instantáneas, sumas por bloque) |
| 3461 | `PENDIENTE` | b-tree item deletion with sibling node merging and borrowing verified | 1 | borrada | no existe en Portix: no hay sistema de ficheros CoW (subvolúmenes, instantáneas, sumas por bloque) |
| 3462 | `PENDIENTE` | logical extent to physical block mapping with sparse file hole support verified | 1 | borrada | no existe en Portix: no hay sistema de ficheros CoW (subvolúmenes, instantáneas, sumas por bloque) |
| 3463 | `PENDIENTE` | shared block reference counting for zero-cost deduplication and cloning verified | 1 | borrada | no existe en Portix: no hay sistema de ficheros CoW (subvolúmenes, instantáneas, sumas por bloque) |
| 3464 | `PENDIENTE` | free space management b-tree tracking contiguous block extents verified | 1 | borrada | no existe en Portix: no hay sistema de ficheros CoW (subvolúmenes, instantáneas, sumas por bloque) |
| 3465 | `RESUMEN-DE-EPOCA` | Epoch CXXXII Grand Master Copy-on-Write B-Tree Storage Architecture verified | 1 | borrada | resumen de época sin prueba propia |
| 3466 | `PENDIENTE` | two-phase atomic transaction commit (cow block write then superblock swap) verified | 1 | borrada | no existe en Portix: no hay sistema de ficheros CoW (subvolúmenes, instantáneas, sumas por bloque) |
| 3467 | `PENDIENTE` | independent subvolume isolation within shared storage pool verified | 1 | borrada | no existe en Portix: no hay sistema de ficheros CoW (subvolúmenes, instantáneas, sumas por bloque) |
| 3468 | `PENDIENTE` | o(1) instant read-only snapshot creation sharing subvolume tree root verified | 1 | borrada | no existe en Portix: no hay sistema de ficheros CoW (subvolúmenes, instantáneas, sumas por bloque) |
| 3469 | `PENDIENTE` | writable snapshot branch via copy-on-write fork of modified leaf nodes verified | 1 | borrada | no existe en Portix: no hay sistema de ficheros CoW (subvolúmenes, instantáneas, sumas por bloque) |
| 3470 | `PENDIENTE` | instantaneous rollback of subvolume to prior snapshot generation verified | 1 | borrada | no existe en Portix: no hay sistema de ficheros CoW (subvolúmenes, instantáneas, sumas por bloque) |
| 3471 | `PENDIENTE` | orphan block garbage collection upon snapshot deletion verified | 1 | borrada | no existe en Portix: no hay sistema de ficheros CoW (subvolúmenes, instantáneas, sumas por bloque) |
| 3472 | `PENDIENTE` | storage quota enforcement and live space accounting per subvolume verified | 1 | borrada | no existe en Portix: no hay sistema de ficheros CoW (subvolúmenes, instantáneas, sumas por bloque) |
| 3473 | `PENDIENTE` | incremental snapshot difference stream (send/receive delta) generation verified | 1 | borrada | no existe en Portix: no hay sistema de ficheros CoW (subvolúmenes, instantáneas, sumas por bloque) |
| 3474 | `PENDIENTE` | atomic sys_sync disk flush with memory barrier ordering verified | 5 | borrada | ya la cubre TEST 1348 (sync tras una ráfaga de escrituras) y TEST 4941 (volcado diferido) |
| 3475 | `RESUMEN-DE-EPOCA` | Epoch CXXXIII Grand Master Atomic Transactions & Snapshot Subvolumes verified | 1 | borrada | resumen de época sin prueba propia |
| 3476 | `PENDIENTE` | cryptographic sha256 checksum computation per 4kb block on write verified | 1 | borrada | no existe en Portix: no hay sistema de ficheros CoW (subvolúmenes, instantáneas, sumas por bloque) |
| 3477 | `PENDIENTE` | silent bit rot detection via automatic checksum verification on read verified | 1 | borrada | no existe en Portix: no hay sistema de ficheros CoW (subvolúmenes, instantáneas, sumas por bloque) |
| 3478 | `PENDIENTE` | transparent block self-healing using mirrored redundancy copies verified | 1 | borrada | no existe en Portix: no hay sistema de ficheros CoW (subvolúmenes, instantáneas, sumas por bloque) |
| 3479 | `PENDIENTE` | online background filesystem scrubbing and consistency audit verified | 1 | borrada | no existe en Portix: no hay sistema de ficheros CoW (subvolúmenes, instantáneas, sumas por bloque) |
| 3481 | `PENDIENTE` | concurrent smp multicore execution of cow i/o and browser layout tasks verified | 1 | borrada | título vago: no nombra un comportamiento comprobable |
| 3482 | `PENDIENTE` | multiprocessor synchronized shared file descriptors across cores verified | 1 | borrada | título vago: no nombra un comportamiento comprobable |
| 3484 | `PENDIENTE` | zero external dependencies and zero unhandled panics kernel invariant verified | 1 | borrada | título vago: no nombra un comportamiento comprobable |
| 3485 | `RESUMEN-DE-EPOCA` | Epoch CXXXIV Centennial Sovereign Grand Master: SMP Multicore, AArch64 Dual Architecture, Native Web Browser & | 1 | borrada | resumen de época sin prueba propia |
| 3487 | `PENDIENTE` | virtio pci common configuration mmio mapping (status, queue select, size) verified | 5 | borrada | no existe en Portix: configuración común MMIO de virtio 1.0 (los controladores usan la interfaz legacy por BAR0 de E/S, que cubre TEST 4940 (virtio-console: vring legacy con descriptores, anillos disponible y usado, estado ACK -> DRIVER -> DRIVER_OK, envío y cola de recepción)) |
| 3488 | `PENDIENTE` | virtqueue ring allocation (desc table, available ring, used ring) 4kb aligned verified | 5 | borrada | ya la cubre TEST 4940 (virtio-console: vring legacy con descriptores, anillos disponible y usado, estado ACK -> DRIVER -> DRIVER_OK, envío y cola de recepción) |
| 3490 | `PENDIENTE` | virtio device status transition (ack -> driver -> driver_ok) verified | 5 | borrada | ya la cubre TEST 4940 (virtio-console: vring legacy con descriptores, anillos disponible y usado, estado ACK -> DRIVER -> DRIVER_OK, envío y cola de recepción) |
| 3494 | `PENDIENTE` | virtio command submission and synchronous response polling loop verified | 5 | borrada | ya la cubre TEST 4940 (virtio-console: vring legacy con descriptores, anillos disponible y usado, estado ACK -> DRIVER -> DRIVER_OK, envío y cola de recepción) |
| 3495 | `RESUMEN-DE-EPOCA` | Epoch CXXXV Grand Master VirtIO-GPU PCI Initialization verified | 1 | borrada | resumen de época sin prueba propia |
| 3502 | `PENDIENTE` | double-buffered hardware swap chain (front/back buffer) zero-flicker verified | 1 | borrada | título vago: no nombra un comportamiento comprobable |
| 3505 | `RESUMEN-DE-EPOCA` | Epoch CXXXVI Grand Master VirtIO-GPU 2D/3D Rendering Engine verified | 1 | borrada | resumen de época sin prueba propia |
| 3506 | `PENDIENTE` | kernel software pcm audio mixer (32 simultaneous channels @ 48khz/16-bit) verified | 1 | borrada | no existe en Portix: no hay mezclador, síntesis ni MIDI |
| 3507 | `PENDIENTE` | linear interpolation dynamic sample rate converter (11/22/44.1khz to 48khz) verified | 1 | borrada | no existe en Portix: no hay mezclador, síntesis ni MIDI |
| 3508 | `PENDIENTE` | logarithmic per-channel gain and attenuation control (0db to -96db) verified | 1 | borrada | no existe en Portix: no hay mezclador, síntesis ni MIDI |
| 3509 | `PENDIENTE` | stereo panning law and left/right balance compensation (3db pan law) verified | 1 | borrada | no existe en Portix: no hay mezclador, síntesis ni MIDI |
| 3513 | `PENDIENTE` | digital delay and echo effect line with configurable feedback verified | 1 | borrada | no existe en Portix: no hay mezclador, síntesis ni MIDI |
| 3515 | `RESUMEN-DE-EPOCA` | Epoch CXXXVII Grand Master Multichannel Kernel Audio Mixer verified | 1 | borrada | resumen de época sin prueba propia |
| 3517 | `PENDIENTE` | mathematical oscillator bank (sine, square, sawtooth, triangle waves) verified | 1 | borrada | no existe en Portix: no hay mezclador, síntesis ni MIDI |
| 3518 | `PENDIENTE` | 4-stage adsr (attack, decay, sustain, release) acoustic envelope generator verified | 1 | borrada | no existe en Portix: no hay mezclador, síntesis ni MIDI |
| 3520 | `PENDIENTE` | standard midi protocol frame parser (3-byte status, data1, data2) verified | 1 | borrada | no existe en Portix: no hay mezclador, síntesis ni MIDI |
| 3521 | `PENDIENTE` | midi note on dynamic velocity and note off release event processing verified | 1 | borrada | no existe en Portix: no hay mezclador, síntesis ni MIDI |
| 3522 | `PENDIENTE` | midi pitch bend sensitivity (+/- 2 semitones pitch curve) verified | 1 | borrada | no existe en Portix: no hay mezclador, síntesis ni MIDI |
| 3523 | `PENDIENTE` | midi continuous controller handling (cc7 volume, cc10 pan, cc64 sustain) verified | 1 | borrada | no existe en Portix: no hay mezclador, síntesis ni MIDI |
| 3524 | `PENDIENTE` | real-time polyphonic chord synthesis rendering to /dev/dsp verified | 1 | borrada | no existe en Portix: no hay mezclador, síntesis ni MIDI |
| 3525 | `RESUMEN-DE-EPOCA` | Epoch CXXXVIII Grand Master Polyphonic MIDI Synthesizer verified | 1 | borrada | resumen de época sin prueba propia |
| 3535 | `RESUMEN-DE-EPOCA` | Epoch CXXXIX Grand Master Hardware Virtualization Probe verified | 1 | borrada | resumen de época sin prueba propia |
| 3539 | `PENDIENTE` | host state fields configuration (cr0, cr3, cr4, rsp, rip, segments, gdtr, idtr) verified | 1 | borrada | no existe en Portix: no hay hipervisor (VMX) |
| 3540 | `PENDIENTE` | guest state fields configuration (rip, rsp, rflags, segment registers, limits) verified | 1 | borrada | no existe en Portix: no hay hipervisor (VMX) |
| 3541 | `PENDIENTE` | nested extended page tables (ept) 2-level memory virtualization setup verified | 1 | borrada | no existe en Portix: no hay hipervisor (VMX) |
| 3542 | `PENDIENTE` | virtual machine launch preparation (vmlaunch) and rflags error checking verified | 1 | borrada | no existe en Portix: no hay hipervisor (VMX) |
| 3543 | `PENDIENTE` | vm-exit reason parser (io instruction, hlt, ept violation, cpuid) verified | 1 | borrada | no existe en Portix: no hay hipervisor (VMX) |
| 3544 | `PENDIENTE` | guest privileged instruction emulation in ring 0 hypervisor handler verified | 1 | borrada | no existe en Portix: no hay hipervisor (VMX) |
| 3545 | `RESUMEN-DE-EPOCA` | Epoch CXL Grand Master Native Type-2 Hypervisor Core verified | 1 | borrada | resumen de época sin prueba propia |
| 3546 | `PENDIENTE` | 12-byte binary dns datagram header packing and unpacking (id, flags, counts) verified | 4 | borrada | ya la cubre TEST 2731 (DNS real contra 10.0.2.2:10053: dos registros A, CNAME con compresión y NXDOMAIN) |
| 3547 | `PENDIENTE` | length-prefixed domain name label encoding (e.g. \\x06google\\x03com\\x00) verified | 4 | borrada | ya la cubre TEST 2731 (DNS real contra 10.0.2.2:10053: dos registros A, CNAME con compresión y NXDOMAIN) |
| 3548 | `PENDIENTE` | dns message compression pointer resolution (0xc000 offset pointers) verified | 4 | borrada | ya la cubre TEST 2731 (DNS real contra 10.0.2.2:10053: dos registros A, CNAME con compresión y NXDOMAIN) |
| 3549 | `PENDIENTE` | dns question section decoding (qname, qtype a=1, aaaa=28, cname=5; qclass in=1) verified | 4 | borrada | ya la cubre TEST 2731 (DNS real contra 10.0.2.2:10053: dos registros A, CNAME con compresión y NXDOMAIN) y el runner (registro AAAA recibido por curl -6) |
| 3550 | `PENDIENTE` | dns resource record (rr) answer parsing (name, type, class, ttl, rdlength, rdata) verified | 4 | borrada | ya la cubre TEST 2731 (DNS real contra 10.0.2.2:10053: dos registros A, CNAME con compresión y NXDOMAIN) |
| 3551 | `PENDIENTE` | ipv4 address formatting from 4-byte rdata in type a records verified | 4 | borrada | ya la cubre TEST 2731 (DNS real contra 10.0.2.2:10053: dos registros A, CNAME con compresión y NXDOMAIN) |
| 3552 | `PENDIENTE` | ipv6 address formatting from 16-byte rdata in type aaaa records verified | 4 | borrada | ya la cubre el runner («UDP/IPv6: consulta AAAA real a [fec0::3]:53 respondida»: fec0::2 formateada) |
| 3553 | `PENDIENTE` | canonical name (cname) alias resolution and hierarchical recursion verified | 4 | borrada | ya la cubre TEST 2731 (DNS real contra 10.0.2.2:10053: dos registros A, CNAME con compresión y NXDOMAIN); la recursión es del servidor: el resolutor de Portix es de tipo stub |
| 3554 | `PENDIENTE` | standard dns error response codes handling (nxdomain, servfail, formerr) verified | 4 | borrada | ya la cubre TEST 2731 (DNS real contra 10.0.2.2:10053: dos registros A, CNAME con compresión y NXDOMAIN) y el runner (NXDOMAIN real por IPv6: fallo honesto) |
| 3555 | `RESUMEN-DE-EPOCA` | Epoch CXLI Grand Master Binary DNS Protocol Engine verified | 1 | borrada | resumen de época sin prueba propia |
| 3557 | `PENDIENTE` | in-memory lru dns cache table with automatic oldest eviction verified | 4 | borrada | no existe en Portix: caché DNS (cada consulta va al servidor) |
| 3558 | `PENDIENTE` | deterministic cache expiration tracking based on record time-to-live (ttl) verified | 4 | borrada | no existe en Portix: caché DNS con TTL (cada consulta va al servidor) |
| 3559 | `PENDIENTE` | recursive upstream dns query dispatch to servers defined in /etc/resolv.conf verified | 4 | borrada | ya la cubre TEST 2751 y TEST 2731 (el servidor sale de /etc/resolv.conf) |
| 3560 | `PENDIENTE` | local udp port 53 dns proxy server for system-wide name resolution verified | 1 | borrada | no existe en Portix: no hay proxy DNS, /etc/hosts, dig ni telemetría del resolvedor |
| 3561 | `PENDIENTE` | static hosts file (/etc/hosts) resolution override with precedence verified | 1 | borrada | no existe en Portix: no hay proxy DNS, /etc/hosts, dig ni telemetría del resolvedor |
| 3562 | `PENDIENTE` | interactive cli query diagnostic mode (dig / nslookup format) verified | 1 | borrada | no existe en Portix: no hay proxy DNS, /etc/hosts, dig ni telemetría del resolvedor |
| 3563 | `PENDIENTE` | dns cache poisoning mitigation and transaction id randomization verified | 4 | borrada | no existe en Portix: identificador de consulta DNS aleatorio (el núcleo y curl usan uno secuencial) |
| 3564 | `PENDIENTE` | resolver telemetry accounting (total queries, cache hits, average latency) verified | 1 | borrada | no existe en Portix: no hay proxy DNS, /etc/hosts, dig ni telemetría del resolvedor |
| 3565 | `RESUMEN-DE-EPOCA` | Epoch CXLII Grand Master Caching DNS Resolver Daemon verified | 1 | borrada | resumen de época sin prueba propia |
| 3566 | `PENDIENTE` | p2p local node discovery datagram framing with magic 'ptxp2p01' verified | 1 | borrada | no existe en Portix: no hay red P2P ni lista de revocación de paquetes |
| 3567 | `PENDIENTE` | periodic beacon announcements via udp broadcast (port 7777) and ipv6 multicast verified | 1 | borrada | no existe en Portix: no hay red P2P ni lista de revocación de paquetes |
| 3568 | `PENDIENTE` | local network peer table tracking active node id, ip and timestamp verified | 1 | borrada | no existe en Portix: no hay red P2P ni lista de revocación de paquetes |
| 3569 | `PENDIENTE` | peer heartbeat mechanism and inactive node eviction after 30s timeout verified | 1 | borrada | no existe en Portix: no hay red P2P ni lista de revocación de paquetes |
| 3570 | `PENDIENTE` | node capability query and response protocol (shared files, cluster compute) verified | 1 | borrada | no existe en Portix: no hay red P2P ni lista de revocación de paquetes |
| 3571 | `PENDIENTE` | ed25519 public key handshake for peer-to-peer authenticated channels verified | 1 | borrada | no existe en Portix: no hay red P2P ni lista de revocación de paquetes |
| 3572 | `PENDIENTE` | chunked data block transfer protocol with sha-256 chunk integrity verification verified | 1 | borrada | no existe en Portix: no hay red P2P ni lista de revocación de paquetes |
| 3573 | `PENDIENTE` | automatic packet retransmission protocol over lossy network links verified | 1 | borrada | no existe en Portix: no hay red P2P ni lista de revocación de paquetes |
| 3574 | `PENDIENTE` | symmetric channel encryption using chacha20-poly1305 for confidential p2p streams verified | 1 | borrada | no existe en Portix: no hay red P2P ni lista de revocación de paquetes |
| 3575 | `RESUMEN-DE-EPOCA` | Epoch CXLIII Grand Master Peer-to-Peer Discovery Protocol verified | 1 | borrada | resumen de época sin prueba propia |
| 3579 | `PENDIENTE` | smp real-time core dedication for audio mixing threads eliminating jitter verified | 1 | borrada | no existe en Portix: no hay mezclador, síntesis ni MIDI |
| 3580 | `PENDIENTE` | lockless audio ring buffer synchronization between mixer and dma output drivers verified | 1 | borrada | no existe en Portix: no hay mezclador, síntesis ni MIDI |
| 3581 | `PENDIENTE` | virtqueue coexistence with sata ahci, nvme and cow filesystem storage verified | 1 | borrada | título vago: no nombra un comportamiento comprobable |
| 3582 | `PENDIENTE` | zero external crate dependencies in kernel cargo.toml and zero c in kernel verified | 1 | borrada | título vago: no nombra un comportamiento comprobable |
| 3583 | `PENDIENTE` | absolute system resilience: zero unhandled panics, zero descriptor leaks verified | 1 | borrada | título vago: no nombra un comportamiento comprobable |
| 3584 | `PENDIENTE` | deterministic automated headless ci/cd pipeline execution without human intervention | 1 | borrada | título vago: no nombra un comportamiento comprobable |
| 3585 | `RESUMEN-DE-EPOCA` | Epoch CXLIV Centennial Sovereign Grand Master: VirtIO-GPU Acceleration, Polyphonic MIDI Synth, Native VMX Hype | 1 | borrada | resumen de época sin prueba propia |
| 3586 | `PENDIENTE` | Wayland Server Unix Socket | 6 | borrada | título falso: no hay `/dev/shm/wayland-0`; `/tmp/wayland-0` ya lo usan 4988 y 5023 |
| 3587 | `PENDIENTE` | wayland binary wire protocol message header format (32-bit object id, 16-bit opcode, 16-bit size) verified | 6 | convertida | TEST 5023: un cliente Wayland escrito a mano abre una ventana wl_shm en `portix-wl --serve --once` (registro, formatos ARGB8888 y XRGB8888, pool por SCM_RIGHTS sobre un memfd, dos wl_buffer con desplazamiento y stride, attach, damage, frame callback y release en cada frame, el mismo hash de píxeles en el `[T006-FRAME]` del servidor y salida 0) |
| 3588 | `PENDIENTE` | dispatch of wl_display::get_registry requests and emission of global registry events verified | 6 | convertida | TEST 5023: un cliente Wayland escrito a mano abre una ventana wl_shm en `portix-wl --serve --once` (registro, formatos ARGB8888 y XRGB8888, pool por SCM_RIGHTS sobre un memfd, dos wl_buffer con desplazamiento y stride, attach, damage, frame callback y release en cada frame, el mismo hash de píxeles en el `[T006-FRAME]` del servidor y salida 0) |
| 3589 | `PENDIENTE` | binding of wl_compositor interface and dynamic allocation of wl_surface objects verified | 6 | convertida | TEST 5023: un cliente Wayland escrito a mano abre una ventana wl_shm en `portix-wl --serve --once` (registro, formatos ARGB8888 y XRGB8888, pool por SCM_RIGHTS sobre un memfd, dos wl_buffer con desplazamiento y stride, attach, damage, frame callback y release en cada frame, el mismo hash de píxeles en el `[T006-FRAME]` del servidor y salida 0) |
| 3590 | `PENDIENTE` | wl_shm shared memory management with support for argb8888 and xrgb8888 native color formats verified | 6 | convertida | TEST 5023: un cliente Wayland escrito a mano abre una ventana wl_shm en `portix-wl --serve --once` (registro, formatos ARGB8888 y XRGB8888, pool por SCM_RIGHTS sobre un memfd, dos wl_buffer con desplazamiento y stride, attach, damage, frame callback y release en cada frame, el mismo hash de píxeles en el `[T006-FRAME]` del servidor y salida 0) |
| 3591 | `PENDIENTE` | allocation and mapping of wl_shm_pool shared memory pools backed by posix shm file descriptors verified | 6 | convertida | TEST 5023: un cliente Wayland escrito a mano abre una ventana wl_shm en `portix-wl --serve --once` (registro, formatos ARGB8888 y XRGB8888, pool por SCM_RIGHTS sobre un memfd, dos wl_buffer con desplazamiento y stride, attach, damage, frame callback y release en cada frame, el mismo hash de píxeles en el `[T006-FRAME]` del servidor y salida 0) |
| 3592 | `PENDIENTE` | creation of wl_buffer objects with byte offset, width, height, and stride within shm pool verified | 6 | convertida | TEST 5023: un cliente Wayland escrito a mano abre una ventana wl_shm en `portix-wl --serve --once` (registro, formatos ARGB8888 y XRGB8888, pool por SCM_RIGHTS sobre un memfd, dos wl_buffer con desplazamiento y stride, attach, damage, frame callback y release en cada frame, el mismo hash de píxeles en el `[T006-FRAME]` del servidor y salida 0) |
| 3593 | `PENDIENTE` | atomic binding of buffers to surfaces via wl_surface::attach and commit synchronization verified | 6 | convertida | TEST 5023: un cliente Wayland escrito a mano abre una ventana wl_shm en `portix-wl --serve --once` (registro, formatos ARGB8888 y XRGB8888, pool por SCM_RIGHTS sobre un memfd, dos wl_buffer con desplazamiento y stride, attach, damage, frame callback y release en cada frame, el mismo hash de píxeles en el `[T006-FRAME]` del servidor y salida 0) |
| 3594 | `PENDIENTE` | damaged region notification via wl_surface::damage for differential screen blitting verified | 6 | convertida | TEST 5023: un cliente Wayland escrito a mano abre una ventana wl_shm en `portix-wl --serve --once` (registro, formatos ARGB8888 y XRGB8888, pool por SCM_RIGHTS sobre un memfd, dos wl_buffer con desplazamiento y stride, attach, damage, frame callback y release en cada frame, el mismo hash de píxeles en el `[T006-FRAME]` del servidor y salida 0) |
| 3595 | `RESUMEN-DE-EPOCA` | Epoch CXLV Grand Master Native Wayland Surface & Shm Protocol verified | 1 | borrada | resumen de época sin prueba propia |
| 3599 | `PENDIENTE` | rasterization state setup, z-buffer depth testing, and hardware alpha blending configuration verified | 1 | borrada | no existe en Portix: sin aceleración 3D (virgl) |
| 3600 | `PENDIENTE` | hardware-accelerated triangle mesh rendering via VIRGL_CCMD_DRAW_VBO without cpu overhead verified | 1 | borrada | no existe en Portix: sin aceleración 3D (virgl) |
| 3602 | `PENDIENTE` | vertical synchronization (vsync) and display frame pacing for constant 60 fps refresh rate verified | 1 | borrada | título vago: no nombra un comportamiento comprobable |
| 3605 | `RESUMEN-DE-EPOCA` | Epoch CXLVI Grand Master Virgl 3D Shaders & Hardware Wayland Compositor verified | 1 | borrada | resumen de época sin prueba propia |
| 3606 | `PENDIENTE` | curve25519 (x25519) elliptic curve scalar multiplication per rfc 7748 in pure rust verified | 4 | borrada | ya la cubre TEST 2682 (vectores X25519 de la RFC 7748) |
| 3607 | `PENDIENTE` | chacha20 stream cipher with 256-bit key and 96-bit nonce conforming to rfc 8439 verified | 4 | borrada | ya la cubre TEST 2697 (ChaCha20-Poly1305 con el vector de la RFC 8439) |
| 3608 | `PENDIENTE` | poly1305 130-bit message authentication code tag generation per rfc 8439 verified | 4 | borrada | ya la cubre TEST 2697 (etiqueta Poly1305 del vector de la RFC 8439) |
| 3609 | `PENDIENTE` | chacha20-poly1305 aead authenticated encryption with additional associated data (aad) verified | 4 | borrada | ya la cubre TEST 2697 (sellar, abrir y rechazar el texto alterado, con AAD) |
| 3610 | `PENDIENTE` | sha-256 cryptographic hash function implementation conforming to fips pub 180-4 in rust no_std verified | 4 | borrada | ya la cubre el runner (sha256sum de coreutils y paquetes rechazados por SHA-256) |
| 3611 | `PENDIENTE` | sha-384 cryptographic hash function implementation for high-security cipher suites verified | 4 | convertida | SHA-384 con los vectores de FIPS 180-4 («abc» y 112 bytes) y la autoprueba ECDSA P-384 de la RFC 6979 A.2.6 (verifica y rechaza la firma alterada), que nadie llamaba |
| 3612 | `PENDIENTE` | hmac-sha256 hash-based message authentication code generation conforming to rfc 2104 verified | 4 | borrada | ya la cubre el runner (curl contra openssl s_server: «ELF: /bin/curl HTTPS real: TLS 1.3 (X25519 + ChaCha20-Poly1305) con cadena X.509 validada» y el GET descifrado); el Finished y el binder PSK son HMAC-SHA256 |
| 3613 | `PENDIENTE` | hkdf-extract and hkdf-expand key derivation functions conforming to rfc 5869 verified | 4 | borrada | ya la cubre el runner (curl contra openssl s_server: «ELF: /bin/curl HTTPS real: TLS 1.3 (X25519 + ChaCha20-Poly1305) con cadena X.509 validada» y el GET descifrado); el plan de claves es HKDF |
| 3614 | `PENDIENTE` | ed25519 digital signature algorithm conforming to rfc 8032 for sovereign host key validation verified | 4 | borrada | ya la cubre el runner (httpd con certificado Ed25519: CertificateVerify firmado y verificado por curl) |
| 3615 | `RESUMEN-DE-EPOCA` | Epoch CXLVII Grand Master Pure Rust TLS 1.3 Cryptographic Primitives verified | 1 | borrada | resumen de época sin prueba propia |
| 3616 | `PENDIENTE` | tls 1.3 record layer format (contenttype: handshake, alert, application_data; legacy 0x0303) verified | 4 | borrada | ya la cubre el runner (curl contra openssl s_server: «ELF: /bin/curl HTTPS real: TLS 1.3 (X25519 + ChaCha20-Poly1305) con cadena X.509 validada» y el GET descifrado) |
| 3617 | `PENDIENTE` | clienthello message generation and parsing with tls 1.3 extensions (supported_versions, key_share) verified | 4 | borrada | ya la cubre el runner (curl contra openssl s_server: «ELF: /bin/curl HTTPS real: TLS 1.3 (X25519 + ChaCha20-Poly1305) con cadena X.509 validada» y el GET descifrado) |
| 3618 | `PENDIENTE` | serverhello message generation and parsing selecting TLS_CHACHA20_POLY1305_SHA256 cipher suite verified | 4 | borrada | ya la cubre el runner (curl contra openssl s_server: «ELF: /bin/curl HTTPS real: TLS 1.3 (X25519 + ChaCha20-Poly1305) con cadena X.509 validada» y el GET descifrado) |
| 3619 | `PENDIENTE` | ephemeral diffie-hellman shared secret exchange using x25519 public keys verified | 4 | borrada | ya la cubre TEST 2682 (secreto compartido X25519); y el apretón de manos real |
| 3620 | `PENDIENTE` | tls 1.3 key schedule: derivation of client_handshake_traffic_secret and server_handshake_traffic_secret verifi | 4 | borrada | ya la cubre el runner (curl contra openssl s_server: «ELF: /bin/curl HTTPS real: TLS 1.3 (X25519 + ChaCha20-Poly1305) con cadena X.509 validada» y el GET descifrado) |
| 3621 | `PENDIENTE` | encryptedextensions message parsing with cipher-protected negotiation parameters verified | 4 | borrada | ya la cubre el runner (curl contra openssl s_server: «ELF: /bin/curl HTTPS real: TLS 1.3 (X25519 + ChaCha20-Poly1305) con cadena X.509 validada» y el GET descifrado) |
| 3622 | `PENDIENTE` | x.509 certificate chain validation and certificateverify signature computation verified | 4 | borrada | ya la cubre TEST 2696 y TEST 2714 (almacén de raíces y cadena X.509 real); y el runner (CertificateVerify RSA-PSS, ECDSA y Ed25519) |
| 3623 | `PENDIENTE` | finished message generation and verification using hmac over complete session transcript verified | 4 | borrada | ya la cubre el runner (curl contra openssl s_server: «ELF: /bin/curl HTTPS real: TLS 1.3 (X25519 + ChaCha20-Poly1305) con cadena X.509 validada» y el GET descifrado) |
| 3624 | `PENDIENTE` | transition to encrypted application_traffic_secret_0 state with monotonic record sequence numbers verified | 4 | borrada | ya la cubre el runner («httpd HTTPS real: 2 conexiones OpenSSL->Portix (ECDSA P-256 + reanudacion PSK + KeyUpdate)»); KeyUpdate rota las claves de aplicación en ambos sentidos |
| 3625 | `RESUMEN-DE-EPOCA` | Epoch CXLVIII Grand Master TLS 1.3 Handshake & Encrypted Record Layer verified | 1 | borrada | resumen de época sin prueba propia |
| 3626 | `PENDIENTE` | binary ssh-2 transport packets with random padding and hmac integrity checking per rfc 4253 verified | 1 | borrada | no existe en Portix: no hay servidor SSH |
| 3627 | `PENDIENTE` | ssh_msg_kexinit algorithm negotiation prioritizing curve25519-sha256 and chacha20-poly1305 verified | 1 | borrada | no existe en Portix: no hay servidor SSH |
| 3628 | `PENDIENTE` | ephemeral diffie-hellman key exchange via ssh_msg_kexdh_init and ssh_msg_kexdh_reply verified | 1 | borrada | no existe en Portix: no hay servidor SSH |
| 3629 | `PENDIENTE` | exchange hash h verification using server ed25519 host key verified | 1 | borrada | no existe en Portix: no hay servidor SSH |
| 3630 | `PENDIENTE` | active cipher keys activation via bidirectional ssh_msg_newkeys transition verified | 1 | borrada | no existe en Portix: no hay servidor SSH |
| 3631 | `PENDIENTE` | ssh_msg_service_request negotiation for ssh-userauth authentication service verified | 1 | borrada | no existe en Portix: no hay servidor SSH |
| 3632 | `PENDIENTE` | ssh_msg_userauth_request public key authentication method negotiation verified | 1 | borrada | no existe en Portix: no hay servidor SSH |
| 3633 | `PENDIENTE` | parsing and matching of authorized_keys public key file in /etc/ssh and /home/user/.ssh verified | 1 | borrada | no existe en Portix: no hay servidor SSH |
| 3634 | `PENDIENTE` | cryptographic user signature verification granting login access via ssh_msg_userauth_success verified | 1 | borrada | no existe en Portix: no hay servidor SSH |
| 3635 | `RESUMEN-DE-EPOCA` | Epoch CXLIX Grand Master SSH-2 Key Exchange & Public Key Authentication verified | 1 | borrada | resumen de época sin prueba propia |
| 3636 | `PENDIENTE` | ssh_msg_channel_open session multiplexing channel allocation verified | 1 | borrada | no existe en Portix: no hay servidor SSH |
| 3637 | `PENDIENTE` | channel number assignment, flow control window size and maximum packet size negotiation verified | 1 | borrada | no existe en Portix: no hay servidor SSH |
| 3638 | `PENDIENTE` | interactive pseudo-terminal pty-req request with term env and terminal dimensions (rows, cols) verified | 1 | borrada | no existe en Portix: no hay servidor SSH |
| 3639 | `PENDIENTE` | binding of ssh channel to master /dev/ptmx device and slave /dev/pts/N allocation verified | 1 | borrada | no existe en Portix: no hay servidor SSH |
| 3640 | `PENDIENTE` | shell interactive session startup request cleanly spawning /bin/sh binary verified | 1 | borrada | no existe en Portix: no hay servidor SSH |
| 3641 | `PENDIENTE` | bidirectional interactive terminal payload streaming via ssh_msg_channel_data verified | 1 | borrada | no existe en Portix: no hay servidor SSH |
| 3642 | `PENDIENTE` | terminal and graphical window resize event notification via window-change messages verified | 1 | borrada | no existe en Portix: no hay servidor SSH |
| 3643 | `PENDIENTE` | clean interactive channel shutdown sequence with ssh_msg_channel_eof and ssh_msg_channel_close verified | 1 | borrada | no existe en Portix: no hay servidor SSH |
| 3644 | `PENDIENTE` | background execution of /bin/sshd daemon listening on tcp port 22 verified | 1 | borrada | no existe en Portix: no hay servidor SSH |
| 3645 | `RESUMEN-DE-EPOCA` | Epoch CL Grand Master Interactive SSH-2 PTY Multiplexing & Daemon verified | 1 | borrada | resumen de época sin prueba propia |
| 3646 | `PENDIENTE` | 64-bit CpuAffinityMask field in kernel process control block structures verified | 5 | borrada | ya la cubre TEST 4936 (sched_setaffinity migra la tarea en ejecución) |
| 3647 | `PENDIENTE` | sys_sched_setaffinity syscall (#203) validating user bitmask descriptors verified | 3 | borrada | ya la cubre TEST 525 a 527 y 2707 |
| 3648 | `PENDIENTE` | sys_sched_getaffinity syscall (#204) returning allowed cpu bitmask for target pid verified | 3 | borrada | ya la cubre TEST 521 a 524 y 2707 |
| 3651 | `PENDIENTE` | independent per-cpu run queues minimizing spinlock contention in SMP scheduler verified | 3 | borrada | título vago: detalle interno del planificador sin efecto comprobable |
| 3652 | `PENDIENTE` | preemptive round-robin multi-core task scheduling adhering to affinity bitmasks verified | 3 | borrada | ya la cubre TEST 4936 (getcpu da la CPU de la máscara justo después y durante 30 ms de cálculo) |
| 3653 | `PENDIENTE` | strict single-core pinned affinity execution (mask = 1 << N) verified | 3 | borrada | ya la cubre TEST 4936 |
| 3654 | `PENDIENTE` | niceness and priority task weighting distributed across multi-core topology verified | 5 | borrada | título vago: no dice qué reparto se espera (nice real lo cubre TEST 4945) |
| 3655 | `RESUMEN-DE-EPOCA` | Epoch CLI Grand Master Multi-Core Scheduler & CPU Affinity Enforcement verified | 1 | borrada | resumen de época sin prueba propia |
| 3656 | `PENDIENTE` | inter-processor interrupt (ipi) dispatch to specific vectors via local apic icr registers verified | 5 | borrada | ya la cubre el runner («T-025: IPI 0xF0 atendida por el AP» y «segunda IPI, el contador del AP avanza otra vez (2 -> 3)») |
| 3657 | `PENDIENTE` | ipi vector for immediate secondary core rescheduling (IPI_VECTOR_RESCHEDULE = 0xFD) verified | 5 | borrada | título vago: el vector no es el de Portix (0xF2) y la IPI de replanificación no tiene efecto observable propio: sin ella el AP despierta en su tick de 10 ms |
| 3658 | `PENDIENTE` | ipi vector for page table invalidation tlb shootdown (IPI_VECTOR_TLB_FLUSH = 0xFE) verified | 5 | borrada | ya la cubre el runner («T-025 E2: TLB shootdown por IPI 0xF1 acusado por todos los AP»); el vector es 0xF1, no 0xFE |
| 3659 | `PENDIENTE` | stochastic load balancer migrating ready threads from saturated cores to idle cores verified | 5 | borrada | no existe en Portix: equilibrador de carga (la planificación usa la tabla global de procesos bajo el cerrojo grande (arch/bkl.rs): no hay colas por CPU) |
| 3660 | `PENDIENTE` | lockless synchronization for thread context transfers between cpu run queues verified | 5 | borrada | no existe en Portix: traspaso sin cerrojo entre colas por CPU (la planificación usa la tabla global de procesos bajo el cerrojo grande (arch/bkl.rs): no hay colas por CPU) |
| 3661 | `PENDIENTE` | atomic remote tlb invalidation ensuring address space coherence in sys_mprotect and sys_munmap verified | 5 | borrada | ya la cubre el runner («T-025 E2: TLB shootdown por IPI 0xF1 acusado por todos los AP» y «T-025 85a: ningun TLB shootdown sin acuse en 500 ms»); mem/paging.rs lo pide al cambiar o quitar mapeos |
| 3662 | `PENDIENTE` | last_cpu execution tracking preserving cache-hot memory affinity verified | 5 | borrada | no existe en Portix: afinidad de caché por last_cpu (el campo solo se anota y se muestra; no guía la elección) |
| 3663 | `PENDIENTE` | concurrent page fault handling across multiple cores without page table lock collisions verified | 5 | borrada | no existe en Portix: fallos de página concurrentes sin cerrojo (el cerrojo grande los serializa) |
| 3664 | `PENDIENTE` | secondary cpu hot-unplug resilience and thread evacuation to remaining cores verified | 1 | borrada | no existe en Portix: sin desconexión en caliente de CPU |
| 3665 | `RESUMEN-DE-EPOCA` | Epoch CLII Grand Master Lockless IPIs, Dynamic Thread Migration & TLB Shootdown verified | 1 | borrada | resumen de época sin prueba propia |
| 3666 | `PENDIENTE` | simultaneous execution of portix-wl on cpu 0 and sshd on cpu 1 via affinity pinning verified | 1 | borrada | no existe en Portix: no hay servidor SSH |
| 3669 | `PENDIENTE` | multiplexing of concurrent interactive ssh terminals attached to multiple virtual consoles verified | 1 | borrada | no existe en Portix: no hay servidor SSH |
| 3674 | `PENDIENTE` | Abrupt Disconnect Socket Resilience | 4 | borrada | título vago: no dice qué desconexión ni qué debe pasar (el RST real y el cierre en cuatro pasos ya los mira el runner) |
| 3675 | `RESUMEN-DE-EPOCA` | Epoch CLIII Grand Master Unified Sovereign Services: 3D Wayland, SSH-2 PTY & Multi-Core SMP verified | 1 | borrada | resumen de época sin prueba propia |
| 3676 | `PENDIENTE` | sovereign kernel invariant: zero external crate dependencies in kernel/Cargo.toml verified | 1 | borrada | título vago: no nombra un comportamiento comprobable |
| 3677 | `PENDIENTE` | sovereign language invariant: 100% pure rust in kernel and core system utilities verified | 1 | borrada | título vago: no nombra un comportamiento comprobable |
| 3678 | `PENDIENTE` | system stability invariant: zero unsafe unwrap panics in critical kernel execution paths verified | 1 | borrada | título vago: no nombra un comportamiento comprobable |
| 3679 | `PENDIENTE` | storage cleanliness invariant: zero artifact contamination in /home, exclusive consolidation in build/dist ver | 1 | borrada | título vago: no nombra un comportamiento comprobable |
| 3681 | `PENDIENTE` | impeccable dual-boot firmware compatibility: legacy bios x86_64 long mode and native uefi gpt+esp verified | 1 | borrada | título vago: no nombra un comportamiento comprobable |
| 3682 | `PENDIENTE` | fully deterministic headless ci/cd pipeline execution across all 3,685 posix tests | 1 | borrada | título vago: no nombra un comportamiento comprobable |
| 3683 | `PENDIENTE` | physical memory allocation efficiency: buddy allocator maintaining zero fragmentation verified | 1 | borrada | título vago: no nombra un comportamiento comprobable |
| 3684 | `RESUMEN-DE-EPOCA` | complete backwards compatibility preservation across all 143 preceding epochs (#1 to #3585) verified | 1 | borrada | resumen de época sin prueba propia |
| 3685 | `RESUMEN-DE-EPOCA` | Epoch CLIV Centennial Sovereign Grand Master: Native 3D Wayland Compositor, Pure Rust TLS 1.3, Full SSH-2 Suit | 1 | borrada | resumen de época sin prueba propia |
| 3686 | `PENDIENTE` | xhci host controller pci device probing and mmio register space mapping verified | 5 | borrada | ya la cubre el runner («Silicio USB: descriptor leído por EP0», «almacenamiento masivo verificado» y «escritura y relectura por Bulk-Only») |
| 3687 | `PENDIENTE` | xhci 16-byte transfer request block (trb) data structures with cycle bit validation verified | 5 | borrada | ya la cubre el runner («Silicio USB: descriptor leído por EP0», «almacenamiento masivo verificado» y «escritura y relectura por Bulk-Only») |
| 3688 | `PENDIENTE` | xhci command ring buffer allocation and doorbell register signaling verified | 5 | borrada | ya la cubre el runner («Silicio USB: descriptor leído por EP0», «almacenamiento masivo verificado» y «escritura y relectura por Bulk-Only») |
| 3689 | `PENDIENTE` | xhci event ring buffer and interrupter management for asynchronous transfer completion verified | 5 | borrada | ya la cubre el runner («Silicio USB: descriptor leído por EP0», «almacenamiento masivo verificado» y «escritura y relectura por Bulk-Only») |
| 3690 | `PENDIENTE` | port status and control (portsc) register polling for usb 2.0 and usb 3.0 superspeed devices verified | 5 | borrada | ya la cubre el runner («Silicio USB: descriptor leído por EP0», «almacenamiento masivo verificado» y «escritura y relectura por Bulk-Only») |
| 3691 | `PENDIENTE` | usb device slot allocation via TRB_TYPE_ENABLE_SLOT verified | 5 | borrada | ya la cubre el runner («Silicio USB: descriptor leído por EP0», «almacenamiento masivo verificado» y «escritura y relectura por Bulk-Only») |
| 3692 | `PENDIENTE` | device context base address array (dcbaap) 64-byte alignment and endpoint context setup verified | 5 | borrada | ya la cubre el runner («Silicio USB: descriptor leído por EP0», «almacenamiento masivo verificado» y «escritura y relectura por Bulk-Only») |
| 3694 | `PENDIENTE` | usb standard device descriptor request and bcdusb specification version parsing verified | 5 | borrada | ya la cubre el runner («Silicio USB: descriptor leído por EP0», «almacenamiento masivo verificado» y «escritura y relectura por Bulk-Only») |
| 3695 | `RESUMEN-DE-EPOCA` | Epoch CLV Grand Master USB 3.0 xHCI Controller & TRB Ring Engine verified | 1 | borrada | resumen de época sin prueba propia |
| 3697 | `PENDIENTE` | usb hid keyboard boot protocol report decoding and scan code translation verified | 5 | borrada | no existe en Portix: teclado USB HID (UsbHidKeyboardReport está declarado y nada lo usa) |
| 3698 | `PENDIENTE` | usb hid mouse relative motion report parsing (buttons, delta_x, delta_y, wheel) verified | 5 | borrada | no existe en Portix: ratón USB HID (UsbHidMouseReport está declarado y nada lo usa) |
| 3699 | `PENDIENTE` | usb mass storage class bulk-only transport (bot) 31-byte command block wrapper (cbw) verified | 5 | borrada | ya la cubre el runner («Silicio USB: descriptor leído por EP0», «almacenamiento masivo verificado» y «escritura y relectura por Bulk-Only») |
| 3700 | `PENDIENTE` | scsi inquiry (opcode 0x12) command execution retrieving vendor and product strings verified | 5 | borrada | ya la cubre el runner («Silicio USB: descriptor leído por EP0», «almacenamiento masivo verificado» y «escritura y relectura por Bulk-Only») |
| 3701 | `PENDIENTE` | scsi read capacity 10 (opcode 0x25) retrieving total block count and 512-byte block size verified | 5 | borrada | ya la cubre el runner («Silicio USB: descriptor leído por EP0», «almacenamiento masivo verificado» y «escritura y relectura por Bulk-Only») |
| 3702 | `PENDIENTE` | scsi read 10 (opcode 0x28) bulk endpoint data transfer reading lba sectors verified | 5 | borrada | ya la cubre el runner («Silicio USB: descriptor leído por EP0», «almacenamiento masivo verificado» y «escritura y relectura por Bulk-Only») |
| 3703 | `PENDIENTE` | usb mass storage 13-byte command status wrapper (csw) verification with zero residue verified | 5 | borrada | ya la cubre el runner («Silicio USB: descriptor leído por EP0», «almacenamiento masivo verificado» y «escritura y relectura por Bulk-Only») |
| 3704 | `PENDIENTE` | vfs dynamic mount point /mnt/usb mounting usb fat32 storage volume verified | 5 | borrada | no existe en Portix: montaje de un USB FAT32 (el almacenamiento USB no es un disco del registro (DriveType no tiene variante USB): no hay /dev/sdX para él; vfat no se monta en dispositivos, T-212) |
| 3705 | `RESUMEN-DE-EPOCA` | Epoch CLVI Grand Master USB HID & SCSI Mass Storage Subsystem verified | 1 | borrada | resumen de época sin prueba propia |
| 3707 | `PENDIENTE` | decentralized p2p package repository index discovery via local udp beacons verified | 1 | borrada | no existe en Portix: no hay red P2P ni lista de revocación de paquetes |
| 3708 | `PENDIENTE` | cryptographic package signature verification using ed25519 maintainer public keys verified | 2 | borrada | no existe en Portix: firmas Ed25519 de paquetes (pkg verifica SHA-256 y el InRelease de Debian con RSA; Ed25519 no se valida) |
| 3709 | `PENDIENTE` | chunked p2p package payload transfer with per-block sha-256 integrity verification verified | 1 | borrada | no existe en Portix: no hay red P2P ni lista de revocación de paquetes |
| 3710 | `PENDIENTE` | parallel block fetching across multiple peer nodes on local area network verified | 1 | borrada | no existe en Portix: no hay red P2P ni lista de revocación de paquetes |
| 3711 | `PENDIENTE` | package dependency tree resolution and topological sort ordering verified | 2 | borrada | ya la cubre el runner (plan de dependencias de pkg deb-add para OpenJDK y rustc) |
| 3712 | `PENDIENTE` | atomic package unpack and payload extraction into /bin and /lib without filesystem corruption verified | 2 | borrada | título vago: «sin corromper» no es comprobable; el despliegue real lo cubre el runner (deb-add, apk) |
| 3713 | `PENDIENTE` | package registry database update in /var/pkg/installed.db with rollback support verified | 2 | borrada | ya la cubre el runner («Store: instalacion real reflejada desde /var/pkg/installed.db»); la vuelta atrás no existe |
| 3714 | `PENDIENTE` | cryptographic package revocation list (crl) audit rejecting tampered packages verified | 1 | borrada | no existe en Portix: no hay red P2P ni lista de revocación de paquetes |
| 3715 | `RESUMEN-DE-EPOCA` | Epoch CLVII Grand Master Decentralized P2P Package Manager verified | 1 | borrada | resumen de época sin prueba propia |
| 3716 | `PENDIENTE` | linux software packaging repository metadata and multi-architecture specification verified | 1 | borrada | título vago: no nombra un comportamiento comprobable |
| 3720 | `PENDIENTE` | linux elf binary header validation (EI_OSABI, PT_LOAD, PT_DYNAMIC) for downloaded binaries verified | 6 | convertida | TEST 5024: `execve` de una copia de /bin/true con la cabecera estropeada (texto sin #!, 40 bytes, ELFCLASS32, e_machine ARM, ET_REL) da ENOEXEC; la copia intacta sale con 0 |
| 3723 | `PENDIENTE` | sound driver audio buffer binding (/dev/dsp) for real-time sound effects verified | 6 | borrada | `/dev/dsp` descarta las muestras; abrir y escribir ya lo cubren 2692, 2693 y 2723; el formato y la salida al HDA los trae T-184 (anotado en el ticket: hoy SNDCTL_DSP_SPEED y _CHANNELS no devuelven el valor elegido y un ioctl desconocido da 0) |
| 3729 | `PENDIENTE` | deterministic lockstep network synchronization running at 35 tics per second verified | 1 | borrada | no existe en Portix: DOOM no tiene partidas en red |
| 3731 | `PENDIENTE` | deathmatch and cooperative game mode packet negotiation over udp verified | 1 | borrada | no existe en Portix: DOOM no tiene partidas en red |
| 3732 | `PENDIENTE` | packet loss detection and adaptive packet redundancy buffering verified | 1 | borrada | no existe en Portix: DOOM no tiene partidas en red |
| 3733 | `PENDIENTE` | Low-Latency Socket Dispatch | 1 | borrada | título vago: no nombra un comportamiento comprobable |
| 3734 | `PENDIENTE` | graceful player disconnect handling without game freeze or kernel panic verified | 1 | borrada | no existe en Portix: DOOM no tiene partidas en red |
| 3738 | `PENDIENTE` | hci reset command and local bd_addr MAC query (00:1A:7D:DA:71:13) verified | 1 | borrada | no existe en Portix: no hay Bluetooth ni Wi-Fi |
| 3740 | `PENDIENTE` | service discovery protocol (sdp) record querying for audio profiles verified | 1 | borrada | no existe en Portix: no hay Bluetooth ni Wi-Fi |
| 3742 | `PENDIENTE` | advanced audio distribution profile (a2dp) stereo pcm stream encoding verified | 1 | borrada | no existe en Portix: no hay Bluetooth ni Wi-Fi |
| 3743 | `PENDIENTE` | low-complexity subband codec (sbc) real-time audio frame compression verified | 1 | borrada | no existe en Portix: no hay Bluetooth ni Wi-Fi |
| 3745 | `RESUMEN-DE-EPOCA` | Epoch CLX Grand Master Bluetooth HCI, L2CAP & A2DP Wireless Audio verified | 1 | borrada | resumen de época sin prueba propia |
| 3750 | `PENDIENTE` | wpa2-psk 4-way eapol handshake: anonce, snonce and pairwise transient key (ptk) derivation verified | 1 | borrada | no existe en Portix: no hay Bluetooth ni Wi-Fi |
| 3751 | `PENDIENTE` | ccmp aes-128 encryption and mic integrity protection for wireless data frames verified | 1 | borrada | no existe en Portix: no hay Bluetooth ni Wi-Fi |
| 3752 | `PENDIENTE` | wpa3 simultaneous authentication of equals (sae) dragonfly handshake against dictionary attacks verified | 1 | borrada | no existe en Portix: no hay Bluetooth ni Wi-Fi |
| 3754 | `PENDIENTE` | roaming and automatic wireless link re-association on signal degradation verified | 1 | borrada | no existe en Portix: no hay Bluetooth ni Wi-Fi |
| 3755 | `RESUMEN-DE-EPOCA` | Epoch CLXI Grand Master IEEE 802.11 Wi-Fi & WPA2/WPA3 Security verified | 1 | borrada | resumen de época sin prueba propia |
| 3761 | `PENDIENTE` | dynamic kprobe attachment to kernel syscall entry points (sys_enter_write, sys_enter_read) verified | 1 | borrada | no existe en Portix: no hay kprobes |
| 3765 | `RESUMEN-DE-EPOCA` | Epoch CLXII Grand Master Ring-0 eBPF Virtual Machine & Dynamic Tracer verified | 1 | borrada | resumen de época sin prueba propia |
| 3766 | `PENDIENTE` | cryptographic zero-knowledge filesystem (zk-fs) superblock and metadata design verified | 1 | borrada | no existe en Portix: no hay sistema de ficheros cifrado |
| 3767 | `PENDIENTE` | per-inode chacha20-poly1305 transparent file data block encryption verified | 1 | borrada | no existe en Portix: no hay sistema de ficheros cifrado |
| 3768 | `PENDIENTE` | unique 96-bit initialization vector (iv) derived from inode number and logical block offset verified | 1 | borrada | no existe en Portix: no hay sistema de ficheros cifrado |
| 3769 | `PENDIENTE` | encrypted directory entry names and opaque metadata hiding file sizes verified | 1 | borrada | no existe en Portix: no hay sistema de ficheros cifrado |
| 3770 | `PENDIENTE` | master key derivation from user passphrase using argon2id / scrypt key stretching verified | 1 | borrada | no existe en Portix: no hay sistema de ficheros cifrado |
| 3771 | `PENDIENTE` | in-memory key storage protected with mlock preventing key material swapping to disk verified | 1 | borrada | no existe en Portix: no hay sistema de ficheros cifrado |
| 3772 | `PENDIENTE` | instantaneous cryptographic file shredding via atomic key erasure (zeroize) verified | 1 | borrada | no existe en Portix: no hay sistema de ficheros cifrado |
| 3773 | `PENDIENTE` | cow b-tree integration writing encrypted blocks out-of-place preserving integrity verified | 1 | borrada | no existe en Portix: no hay sistema de ficheros cifrado |
| 3774 | `PENDIENTE` | transparent on-the-fly decryption during vfs read syscalls without plaintext disk persistence verified | 1 | borrada | no existe en Portix: no hay sistema de ficheros cifrado |
| 3775 | `RESUMEN-DE-EPOCA` | Epoch CLXIII Grand Master Zero-Knowledge Cryptographic Filesystem (ZK-FS) verified | 1 | borrada | resumen de época sin prueba propia |
| 3776 | `PENDIENTE` | absolute sovereign kernel invariant: zero external crates in kernel/Cargo.toml verified | 1 | borrada | título vago: no nombra un comportamiento comprobable |
| 3777 | `PENDIENTE` | sovereign language invariant: 100% pure rust across all kernel and system utilities verified | 1 | borrada | título vago: no nombra un comportamiento comprobable |
| 3778 | `RESUMEN-DE-EPOCA` | system resilience invariant: zero unhandled panics, zero unwrap faults across all 164 epochs verified | 1 | borrada | resumen de época sin prueba propia |
| 3779 | `PENDIENTE` | storage cleanliness invariant: zero artifact contamination in /home, exclusive consolidation in build/dist ver | 1 | borrada | título vago: no nombra un comportamiento comprobable |
| 3781 | `PENDIENTE` | dual-boot firmware compatibility: legacy bios x86_64 and native uefi gpt+esp verified | 1 | borrada | título vago: no nombra un comportamiento comprobable |
| 3782 | `PENDIENTE` | fully deterministic headless ci/cd pipeline execution across all 3,785 posix tests | 1 | borrada | título vago: no nombra un comportamiento comprobable |
| 3783 | `PENDIENTE` | physical memory allocation efficiency: buddy allocator maintaining zero fragmentation verified | 1 | borrada | título vago: no nombra un comportamiento comprobable |
| 3784 | `RESUMEN-DE-EPOCA` | complete backwards compatibility preservation across all 163 preceding epochs (#1 to #3685) verified | 1 | borrada | resumen de época sin prueba propia |
| 3790 | `PENDIENTE` | vkGetPhysicalDeviceQueueFamilyProperties exposes graphics, compute and transfer queue flags verified | 1 | borrada | no existe en Portix: no hay Vulkan ni SPIR-V |
| 3791 | `PENDIENTE` | vkGetPhysicalDeviceMemoryProperties exposes 256 MB device local host visible memory verified | 1 | borrada | no existe en Portix: no hay Vulkan ni SPIR-V |
| 3792 | `PENDIENTE` | vkEnumerateDeviceExtensionProperties enumerates standard VK_KHR_swapchain extension verified | 1 | borrada | no existe en Portix: no hay Vulkan ni SPIR-V |
| 3793 | `PENDIENTE` | vkEnumerateDeviceExtensionProperties enumerates VK_EXT_extended_dynamic_state extension verified | 1 | borrada | no existe en Portix: no hay Vulkan ni SPIR-V |
| 3794 | `PENDIENTE` | vkEnumerateDeviceExtensionProperties enumerates VK_KHR_synchronization2 extension verified | 1 | borrada | no existe en Portix: no hay Vulkan ni SPIR-V |
| 3795 | `PENDIENTE` | vkCreateDevice allocates logical graphics device queues returning VK_SUCCESS verified | 1 | borrada | no existe en Portix: no hay Vulkan ni SPIR-V |
| 3796 | `PENDIENTE` | vkCreateCommandPool initializes command pool with RESET_COMMAND_BUFFER_BIT flag verified | 1 | borrada | no existe en Portix: no hay Vulkan ni SPIR-V |
| 3797 | `PENDIENTE` | vkAllocateCommandBuffers allocates primary level command buffer verified | 1 | borrada | no existe en Portix: no hay Vulkan ni SPIR-V |
| 3798 | `PENDIENTE` | vkBeginCommandBuffer transitions command buffer to recording state verified | 1 | borrada | no existe en Portix: no hay Vulkan ni SPIR-V |
| 3799 | `PENDIENTE` | vkCmdSetViewport configures dynamic 1024x768 viewport with depth bounds min=0.0 max=1.0 verified | 1 | borrada | no existe en Portix: no hay Vulkan ni SPIR-V |
| 3800 | `PENDIENTE` | vkCmdSetScissor sets screen-bounded scissor rectangle verified | 1 | borrada | no existe en Portix: no hay Vulkan ni SPIR-V |
| 3801 | `PENDIENTE` | vkCmdPipelineBarrier inserts memory barrier with TOP_OF_PIPE to COLOR_ATTACHMENT_OUTPUT stages verified | 1 | borrada | no existe en Portix: no hay Vulkan ni SPIR-V |
| 3802 | `PENDIENTE` | vkEndCommandBuffer completes command buffer recording with VK_SUCCESS verified | 1 | borrada | no existe en Portix: no hay Vulkan ni SPIR-V |
| 3805 | `PENDIENTE` | vkResetCommandPool recycles allocated command buffer descriptors with zero leaks verified | 1 | borrada | no existe en Portix: no hay Vulkan ni SPIR-V |
| 3806 | `PENDIENTE` | strict validation of SPIR-V magic number 0x07230203 in little-endian byte order verified | 1 | borrada | no existe en Portix: no hay Vulkan ni SPIR-V |
| 3807 | `PENDIENTE` | discrimination of SPIR-V version 1.3 encoded as 0x00010300 verified | 1 | borrada | no existe en Portix: no hay Vulkan ni SPIR-V |
| 3809 | `PENDIENTE` | verification of bound IDs allocation and schema reserved equals zero verified | 1 | borrada | no existe en Portix: no hay Vulkan ni SPIR-V |
| 3811 | `PENDIENTE` | decoding of OpMemoryModel Logical GLSL450 opcode 14 for logical addressing verified | 1 | borrada | no existe en Portix: no hay Vulkan ni SPIR-V |
| 3812 | `PENDIENTE` | parsing of OpEntryPoint Vertex opcode 15 with entry symbol main verified | 1 | borrada | no existe en Portix: no hay Vulkan ni SPIR-V |
| 3813 | `PENDIENTE` | decoding of OpTypeFloat 32 opcode 22 for IEEE-754 single-precision scalars verified | 1 | borrada | no existe en Portix: no hay Vulkan ni SPIR-V |
| 3814 | `PENDIENTE` | decoding of OpTypeVector 4 float opcode 23 for homogeneous vec4 coordinates verified | 1 | borrada | no existe en Portix: no hay Vulkan ni SPIR-V |
| 3815 | `PENDIENTE` | decoding of OpTypeMatrix 4 vec4 opcode 24 for 4x4 perspective projection matrices verified | 1 | borrada | no existe en Portix: no hay Vulkan ni SPIR-V |
| 3816 | `PENDIENTE` | execution of OpMatrixTimesVector opcode 145 computing matrix-vector transform verified | 1 | borrada | no existe en Portix: no hay Vulkan ni SPIR-V |
| 3817 | `PENDIENTE` | execution of OpDot opcode 148 for vector dot product in lighting calculations verified | 1 | borrada | no existe en Portix: no hay Vulkan ni SPIR-V |
| 3818 | `PENDIENTE` | execution of OpFMul and OpFAdd with 32-bit deterministic float precision verified | 1 | borrada | no existe en Portix: no hay Vulkan ni SPIR-V |
| 3820 | `PENDIENTE` | evaluation of ambient and specular lighting components verified | 1 | borrada | no existe en Portix: no hay Vulkan ni SPIR-V |
| 3826 | `PENDIENTE` | creation of VkRenderPass with color attachment format VK_FORMAT_B8G8R8A8_UNORM verified | 1 | borrada | no existe en Portix: no hay Vulkan ni SPIR-V |
| 3827 | `PENDIENTE` | depth attachment VK_FORMAT_D32_SFLOAT with LOAD_OP_CLEAR and STORE_OP_STORE verified | 1 | borrada | no existe en Portix: no hay Vulkan ni SPIR-V |
| 3828 | `PENDIENTE` | subpass dependencies configured with VK_SUBPASS_EXTERNAL to subpass 0 verified | 1 | borrada | no existe en Portix: no hay Vulkan ni SPIR-V |
| 3832 | `PENDIENTE` | VkPipelineMultisampleStateCreateInfo configured for single-sample rasterization verified | 1 | borrada | no existe en Portix: no hay Vulkan ni SPIR-V |
| 3833 | `PENDIENTE` | VkPipelineDepthStencilStateCreateInfo with depthTestEnable and depthWriteEnable verified | 1 | borrada | no existe en Portix: no hay Vulkan ni SPIR-V |
| 3834 | `PENDIENTE` | VkPipelineColorBlendStateCreateInfo configured for opaque high-speed rendering verified | 1 | borrada | no existe en Portix: no hay Vulkan ni SPIR-V |
| 3835 | `PENDIENTE` | final assembly of immutable VkGraphicsPipeline ready for dispatch verified | 1 | borrada | no existe en Portix: no hay Vulkan ni SPIR-V |
| 3845 | `PENDIENTE` | fault tolerance and transparent fallback to software rasterizer verified | 1 | borrada | no existe en Portix: no hay Vulkan ni SPIR-V |
| 3850 | `PENDIENTE` | vkCreateSwapchainKHR creates swapchain with 1024x768 native scanout dimensions verified | 1 | borrada | no existe en Portix: no hay Vulkan ni SPIR-V |
| 3851 | `PENDIENTE` | vkGetSwapchainImagesKHR retrieves handles for 3 backbuffer images verified | 1 | borrada | no existe en Portix: no hay Vulkan ni SPIR-V |
| 3852 | `PENDIENTE` | vkAcquireNextImageKHR acquires available image index synchronized by semaphore verified | 1 | borrada | no existe en Portix: no hay Vulkan ni SPIR-V |
| 3854 | `PENDIENTE` | cyclic buffer rotation ensuring zero screen tearing verified | 1 | borrada | no existe en Portix: no hay Vulkan ni SPIR-V |
| 3856 | `PENDIENTE` | edge equation calculation E(x, y) = (x - x0)(y1 - y0) - (y - y0)(x1 - x0) verified | 1 | borrada | no existe en Portix: no hay rasterizador 3D por software |
| 3857 | `PENDIENTE` | normalized barycentric coordinates (lambda0, lambda1, lambda2) summing to 1.0 verified | 1 | borrada | no existe en Portix: no hay rasterizador 3D por software |
| 3858 | `PENDIENTE` | perspective-correct interpolation of vertex attributes verified | 1 | borrada | no existe en Portix: no hay rasterizador 3D por software |
| 3860 | `PENDIENTE` | conditional fragment discard when Z_new >= Z_current under LESS depth test verified | 1 | borrada | no existe en Portix: no hay rasterizador 3D por software |
| 3861 | `PENDIENTE` | atomic 32bpp (R, G, B) pixel write upon passing depth test verified | 1 | borrada | no existe en Portix: no hay rasterizador 3D por software |
| 3863 | `PENDIENTE` | smooth Gouraud shading with color gradients across adjacent vertices verified | 1 | borrada | no existe en Portix: no hay rasterizador 3D por software |
| 3865 | `PENDIENTE` | 100% Z-buffer precision coherence verified across 1000 simulation frames verified | 1 | borrada | no existe en Portix: no hay rasterizador 3D por software |
| 3866 | `PENDIENTE` | desktop compositor initializes expanded catalog of 11 floating windows with Z-ordering verified | 6 | borrada | título vago: no nombra un comportamiento comprobable |
| 3867 | `PENDIENTE` | Z-ordering manages bring_to_front elevation and Tab key focus cycle verified | 6 | borrada | la lógica existe en `portix-wm`, pero no tiene un punto de entrada que `test_posix` pueda llamar; T-111, que reescribe esa parte, trae sus pruebas en el anfitrión (anotado en el ticket) |
| 3868 | `PENDIENTE` | window minimization and restoration to bottom dock preserving geometry verified | 6 | borrada | `portix-wm` no tiene dock |
| 3869 | `PENDIENTE` | window maximization toggle preserving original coordinates (orig_x, orig_y, orig_w, orig_h) verified | 6 | borrada | la lógica existe en `portix-wm`, pero no tiene un punto de entrada que `test_posix` pueda llamar; T-111, que reescribe esa parte, trae sus pruebas en el anfitrión (anotado en el ticket) |
| 3870 | `PENDIENTE` | modern taskbar with start button [PORTIX], quick launch pins and active window tabs verified | 6 | borrada | título de aspecto: no nombra un resultado comprobable |
| 3872 | `PENDIENTE` | two-column modern start menu with 11 executable applications directly launchable verified | 6 | borrada | título de aspecto: no nombra un resultado comprobable |
| 3873 | `PENDIENTE` | 11 styled desktop icons in clean grid layout with centered labels verified | 6 | borrada | título de aspecto: no nombra un resultado comprobable |
| 3874 | `PENDIENTE` | desktop right-click context menu with direct window launching options verified | 6 | borrada | `portix-wm` no tiene menú contextual |
| 3875 | `PENDIENTE` | decoupled mouse and keyboard dispatch with smooth coordinate bounds clamping verified | 6 | borrada | la lógica existe en `portix-wm`, pero no tiene un punto de entrada que `test_posix` pueda llamar; T-111, que reescribe esa parte, trae sus pruebas en el anfitrión (anotado en el ticket) |
| 3876 | `PENDIENTE` | two-pane file explorer with left sidebar quick access (/ , /bin , /etc , /home , /tmp) verified | 6 | borrada | el explorador de `portix-wm` no tiene barra lateral |
| 3877 | `PENDIENTE` | file explorer navigation toolbar with back, forward, up and reload buttons verified | 6 | borrada | el explorador de `portix-wm` no tiene barra de navegación |
| 3878 | `PENDIENTE` | file explorer breadcrumb address bar (Portix > /bin) path display verified | 6 | borrada | el explorador de `portix-wm` no tiene barra de direcciones |
| 3879 | `PENDIENTE` | detailed multi-column file list with themed icons, format, size and UNIX permissions verified | 6 | borrada | título de aspecto: no nombra un resultado comprobable |
| 3880 | `PENDIENTE` | interactive directory navigation via sidebar clicks or file list item clicks verified | 6 | borrada | el explorador de `portix-wm` no tiene barra lateral |
| 3881 | `PENDIENTE` | graphic web browser with dynamic tab strip and close tab buttons verified | 1 | borrada | no existe en Portix: no hay navegador |
| 3882 | `PENDIENTE` | web browser navigation toolbar with back, forward, reload and TLS 1.3 URL bar verified | 1 | borrada | no existe en Portix: no hay navegador |
| 3883 | `PENDIENTE` | rich card-based web page layout rendering with gradients and structured typography verified | 1 | borrada | no existe en Portix: no hay navegador |
| 3884 | `PENDIENTE` | seamless file explorer to code editor linkage opening text files automatically verified | 6 | borrada | el explorador no abre ficheros en un editor; el editor que guarda lo trae T-111 |
| 3885 | `RESUMEN-DE-EPOCA` | Epoch CLXXIV Grand Master: Vulkan 1.3, Modern Desktop, Two-Pane Explorer & Web Browser verified | 1 | borrada | resumen de época sin prueba propia |
| 3886 | `PENDIENTE` | 8-channel stereo software audio mixer initialization at 44.1 kHz sampling rate verified | 1 | borrada | no existe en Portix: no hay mezclador ni síntesis de audio |
| 3887 | `PENDIENTE` | independent per-channel PCM sample buffering and active playback tracking verified | 1 | borrada | no existe en Portix: no hay mezclador ni síntesis de audio |
| 3888 | `PENDIENTE` | dynamic master volume control across 0% to 100% with logarithmic attenuation verified | 1 | borrada | no existe en Portix: no hay mezclador ni síntesis de audio |
| 3889 | `PENDIENTE` | master audio mute toggle and instant silence gating verified | 1 | borrada | no existe en Portix: no hay mezclador ni síntesis de audio |
| 3890 | `PENDIENTE` | synthesized UI click transient chime audio generation verified | 1 | borrada | no existe en Portix: no hay mezclador ni síntesis de audio |
| 3891 | `PENDIENTE` | synthesized window restore and focus two-tone chime generation verified | 1 | borrada | no existe en Portix: no hay mezclador ni síntesis de audio |
| 3892 | `PENDIENTE` | tempered equal pitch musical note synthesis with sine carrier oscillator verified | 1 | borrada | no existe en Portix: no hay mezclador ni síntesis de audio |
| 3893 | `PENDIENTE` | interactive top bar volume quick-settings rotation cycling (100-75-50-25-0) verified | 1 | borrada | no existe en Portix: no hay mezclador ni síntesis de audio |
| 3895 | `RESUMEN-DE-EPOCA` | Epoch CLXXV Grand Master: Multichannel Audio Mixer, Volume Gating & FM Synthesis verified | 1 | borrada | resumen de época sin prueba propia |
| 3896 | `PENDIENTE` | SMP multi-core topology detection up to 8 logical cores verified | 1 | borrada | título vago: no nombra un comportamiento comprobable |
| 3897 | `PENDIENTE` | per-CPU data structures with isolated APIC ID and task queue tracking verified | 5 | borrada | no existe en Portix: colas de tareas por CPU (la planificación usa la tabla global de procesos bajo el cerrojo grande (arch/bkl.rs): no hay colas por CPU) |
| 3898 | `PENDIENTE` | least-loaded core scheduler algorithm selecting optimal target CPU verified | 5 | borrada | no existe en Portix: elección del núcleo menos cargado (cada CPU toma de la tabla global) |
| 3899 | `PENDIENTE` | dynamic task assignment and CPU migration policy verified | 5 | borrada | ya la cubre TEST 4936 (sched_setaffinity migra la tarea); y el runner («T-025 E3c: algun hijo corrio en la CPU 1») |
| 3900 | `PENDIENTE` | inter-processor interrupt (IPI) dispatch counter and tracking verified | 5 | borrada | ya la cubre el runner («T-025: IPI 0xF0 atendida por el AP» y «segunda IPI, el contador del AP avanza otra vez (2 -> 3)») |
| 3901 | `PENDIENTE` | real-time per-core CPU load calculation and percentage telemetry verified | 5 | borrada | ya la cubre TEST 4934 (/proc/stat con una línea cpuN por CPU, loadavg y uptime reales) |
| 3902 | `PENDIENTE` | resource monitor UI multi-core CPU bar graphs rendering verified | 1 | borrada | no existe en Portix: no hay monitor de recursos |
| 3903 | `PENDIENTE` | SMP scheduler thread queue count balancing and core load distribution verified | 5 | borrada | no existe en Portix: equilibrado de colas (la planificación usa la tabla global de procesos bajo el cerrojo grande (arch/bkl.rs): no hay colas por CPU) |
| 3904 | `PENDIENTE` | SMP AP startup sequence and initialization flag synchronization verified | 5 | borrada | ya la cubre el runner («T-025: N nucleos en linea (BSP + AP arrancados de verdad)» y «el AP 1 leyo su propio APIC ID») |
| 3905 | `RESUMEN-DE-EPOCA` | Epoch CLXXVI Grand Master: Symmetric Multiprocessing SMP & Multi-Core Scheduler verified | 1 | borrada | resumen de época sin prueba propia |
| 3906 | `PENDIENTE` | sovereign P2P App Store repository package catalogue initialization verified | 2 | borrada | no existe en Portix: tienda P2P (la Store lee el índice HTTPS de pkg update) |
| 3908 | `PENDIENTE` | package Ed25519 digital signature and SHA-256 integrity metadata verification verified | 2 | borrada | ya la cubre el runner (SHA-256 por paquete); las firmas Ed25519 de paquetes no existen |
| 3909 | `PENDIENTE` | on-demand one-click package installation and VFS deployment to /var/pkg verified | 2 | borrada | ya la cubre el runner («Store: boton Instalar -> /bin/pkg descarga por TLS 1.3 y verifica SHA-256») |
| 3910 | `PENDIENTE` | dynamic package state transitions between available and installed verified | 2 | borrada | ya la cubre el runner (Instalar, Quitar y reinstalar desde la Store con el estado releído) |
| 3911 | `PENDIENTE` | instant application launching and target window focus restoration on package open verified | 2 | borrada | no existe en Portix: abrir aplicaciones desde la Store |
| 3912 | `PENDIENTE` | P2P distribution network swarm discovery and peer node replication tracking verified | 1 | borrada | no existe en Portix: no hay red P2P |
| 3913 | `PENDIENTE` | persistent package database recording installed applications to /var/pkg/installed.db verified | 2 | borrada | ya la cubre el runner («Store: instalacion real reflejada desde /var/pkg/installed.db») |
| 3914 | `PENDIENTE` | interactive App Store UI button hit-testing and responsive installation feedback verified | 2 | borrada | ya la cubre el runner (botones Instalar y Quitar de la Store, por teclado); el hit-test del ratón no tiene salida propia |
| 3915 | `RESUMEN-DE-EPOCA` | Epoch CLXXVII Grand Master: P2P App Store, Dynamic Catalogue & Hot Deployment verified | 1 | borrada | resumen de época sin prueba propia |
| 3916 | `PENDIENTE` | sovereign web browser dynamic multi-tab state management verified | 1 | borrada | no existe en Portix: no hay navegador |
| 3917 | `PENDIENTE` | URL bar address parsing and protocol scheme handling for http, https and file verified | 1 | borrada | no existe en Portix: no hay navegador |
| 3918 | `PENDIENTE` | local HTTP server home page rendering and document parsing verified | 1 | borrada | no existe en Portix: no hay navegador |
| 3920 | `PENDIENTE` | REST telemetry extraction of Portix OS version, memory usage, PIT ticks, and SMP cores verified | 6 | borrada | `/api/status` solo lleva la versión (ya la comprueba el runner con TLS, T-232); memoria, ticks y núcleos no existen. Hallazgo: `/api/uptime` da 4200 fijo (T-258) |
| 3921 | `PENDIENTE` | distributed package list endpoint http://p2p.portix.org/packages browser rendering verified | 1 | borrada | no existe en Portix: no hay navegador |
| 3922 | `PENDIENTE` | official documentation portal https://portix.org/docs navigation and content layout verified | 1 | borrada | no existe en Portix: no hay navegador |
| 3923 | `PENDIENTE` | interactive browser tab switching with real-time viewport update verified | 1 | borrada | no existe en Portix: no hay navegador |
| 3924 | `PENDIENTE` | interactive URL navigation Go button hit-testing and address dispatch verified | 1 | borrada | no existe en Portix: no hay navegador |
| 3925 | `RESUMEN-DE-EPOCA` | Epoch CLXXVIII Grand Master: Web Browser, Multi-Tab Engine & REST Telemetry API verified | 1 | borrada | resumen de época sin prueba propia |
| 3926 | `PENDIENTE` | BSD Socket Family & Stream Protocols | 1 | borrada | título vago: no nombra un comportamiento comprobable |
| 3927 | `PENDIENTE` | Socket Bind & Listen Backlog | 1 | borrada | título vago: no nombra un comportamiento comprobable |
| 3928 | `PENDIENTE` | TCP accept queue non-blocking connection polling verified | 4 | borrada | ya la cubre TEST 814 y TEST 818 (accept sin cliente da -EAGAIN); y el runner (accept4 con el par real) |
| 3929 | `PENDIENTE` | TCP send and recv buffer ring streaming verified | 4 | borrada | ya la cubre el runner (256 KiB por un búfer de 128 KiB y 64 KiB íntegros tras la retransmisión selectiva) |
| 3930 | `PENDIENTE` | SSH-2 protocol version exchange and banner handshake verified | 1 | borrada | no existe en Portix: no hay servidor SSH |
| 3931 | `PENDIENTE` | SSH-2 Curve25519 key exchange initial packet processing verified | 1 | borrada | no existe en Portix: no hay servidor SSH |
| 3932 | `PENDIENTE` | SSH-2 ChaCha20-Poly1305 symmetric cipher state initialization verified | 1 | borrada | no existe en Portix: no hay servidor SSH |
| 3933 | `PENDIENTE` | SSH-2 Ed25519 host key authentication verification verified | 1 | borrada | no existe en Portix: no hay servidor SSH |
| 3934 | `PENDIENTE` | SSH-2 interactive PTY pseudo-terminal channel multiplexing verified | 1 | borrada | no existe en Portix: no hay servidor SSH |
| 3935 | `RESUMEN-DE-EPOCA` | Epoch CLXXIX Grand Master: Advanced Networking & Sovereign SSH-2 Suite verified | 1 | borrada | resumen de época sin prueba propia |
| 3936 | `PENDIENTE` | Wayland protocol wl_display and registry dispatching verified | 6 | convertida | TEST 5023: un cliente Wayland escrito a mano abre una ventana wl_shm en `portix-wl --serve --once` (registro, formatos ARGB8888 y XRGB8888, pool por SCM_RIGHTS sobre un memfd, dos wl_buffer con desplazamiento y stride, attach, damage, frame callback y release en cada frame, el mismo hash de píxeles en el `[T006-FRAME]` del servidor y salida 0) |
| 3937 | `PENDIENTE` | wl_shm shared memory backing pool creation verified | 6 | convertida | TEST 5023: un cliente Wayland escrito a mano abre una ventana wl_shm en `portix-wl --serve --once` (registro, formatos ARGB8888 y XRGB8888, pool por SCM_RIGHTS sobre un memfd, dos wl_buffer con desplazamiento y stride, attach, damage, frame callback y release en cada frame, el mismo hash de píxeles en el `[T006-FRAME]` del servidor y salida 0) |
| 3938 | `PENDIENTE` | zero-copy 32bpp ARGB shared buffer allocation verified | 6 | convertida | TEST 5023: un cliente Wayland escrito a mano abre una ventana wl_shm en `portix-wl --serve --once` (registro, formatos ARGB8888 y XRGB8888, pool por SCM_RIGHTS sobre un memfd, dos wl_buffer con desplazamiento y stride, attach, damage, frame callback y release en cada frame, el mismo hash de píxeles en el `[T006-FRAME]` del servidor y salida 0) |
| 3940 | `PENDIENTE` | compositor alpha blending algorithm with 8-bit channel arithmetic verified | 6 | borrada | la lógica existe en `portix-wm`, pero no tiene un punto de entrada que `test_posix` pueda llamar; T-111, que reescribe esa parte, trae sus pruebas en el anfitrión (anotado en el ticket) |
| 3941 | `PENDIENTE` | modern Adwaita soft drop shadow geometry compositing verified | 6 | borrada | título de aspecto: no nombra un resultado comprobable |
| 3942 | `PENDIENTE` | translucent window frame blending with desktop background verified | 1 | borrada | no existe en Portix: no hay translucidez de ventanas |
| 3943 | `PENDIENTE` | Wayland surface commit and damage region redraw clipping verified | 6 | convertida | TEST 5023: un cliente Wayland escrito a mano abre una ventana wl_shm en `portix-wl --serve --once` (registro, formatos ARGB8888 y XRGB8888, pool por SCM_RIGHTS sobre un memfd, dos wl_buffer con desplazamiento y stride, attach, damage, frame callback y release en cada frame, el mismo hash de píxeles en el `[T006-FRAME]` del servidor y salida 0) |
| 3944 | `PENDIENTE` | asynchronous multi-client frame synchronization verified | 6 | borrada | `portix-wl --serve` atiende a un cliente cada vez |
| 3945 | `RESUMEN-DE-EPOCA` | Epoch CLXXX Grand Master: Wayland Compositor, SHM Buffers & Alpha Blending verified | 1 | borrada | resumen de época sin prueba propia |
| 3946 | `PENDIENTE` | Ext2 superblock parsing and magic number 0xEF53 validation verified | 5 | borrada | ya la cubre el runner («L2: e2fsck -fn del anfitrion sobre el ext2 escrito por Portix (salida 0)» y T-001: indirecto triple) y TEST 4912; la raíz ext2 se monta en cada arranque |
| 3947 | `PENDIENTE` | Ext2 block group descriptor table traversal verified | 5 | borrada | ya la cubre el runner («L2: e2fsck -fn del anfitrion sobre el ext2 escrito por Portix (salida 0)» y T-001: indirecto triple) y TEST 4912 |
| 3948 | `PENDIENTE` | Ext2 inode direct and indirect block pointer resolution verified | 5 | borrada | ya la cubre el runner («L2: e2fsck -fn del anfitrion sobre el ext2 escrito por Portix (salida 0)» y T-001: indirecto triple) y TEST 4912; TEST 4912 escribe y relee 300000 B por el indirecto doble |
| 3949 | `PENDIENTE` | Ext2 directory entry iteration and filename matching verified | 5 | borrada | ya la cubre el runner («L2: e2fsck -fn del anfitrion sobre el ext2 escrito por Portix (salida 0)» y T-001: indirecto triple) y TEST 4912; cada open por ruta recorre los directorios |
| 3950 | `PENDIENTE` | Page Cache LRU block replacement policy initialization verified | 5 | borrada | ya la cubre el runner («[T-011] bench del nucleo»: la segunda pasada sale de la caché de bloques con aciertos); la caché es asociativa por conjuntos con expulsión LRU |
| 3951 | `PENDIENTE` | Page Cache read-through sector lookup and hit counter tracking verified | 5 | borrada | ya la cubre el runner («[T-011] bench del nucleo»: aciertos y fallos de la caché de bloques medidos) |
| 3952 | `PENDIENTE` | Page Cache write-through dirty sector synchronization verified | 5 | borrada | ya la cubre TEST 4941 (Portix escribe en diferido, no write-through: Dirty sube y sync lo baja) |
| 3953 | `PENDIENTE` | Page Cache sector invalidation on file mutation verified | 5 | borrada | ya la cubre TEST 4912 (escribir y releer da lo escrito); y el runner (L2: debugfs lee la huella exacta que escribió Portix) |
| 3954 | `PENDIENTE` | VFS dynamic multi-filesystem mount table inspection (/mnt/ext2) verified | 1 | borrada | título vago: no nombra un comportamiento comprobable |
| 3955 | `RESUMEN-DE-EPOCA` | Epoch CLXXXI Grand Master: Ext2/Ext4 Filesystem Driver & Page Cache Subsystem verified | 1 | borrada | resumen de época sin prueba propia |
| 3960 | `PENDIENTE` | interactive shell stream filter grep pattern matching verified | 2 | convertida | cat | grep filtra por la entrada estándar: dos líneas con coincidencia y rc 0; sin coincidencias, nada y rc 1 |
| 3961 | `PENDIENTE` | interactive shell stream filter wc line, word and byte accounting verified | 2 | convertida | cat | wc cuenta líneas, palabras y bytes de la entrada estándar (3 3 20) |
| 3962 | `PENDIENTE` | stream head and tail truncation filters verified | 2 | convertida | seq 1 10 | head -n 3 | tail -n 1 da 3 (head y tail leyendo de la tubería) |
| 3964 | `PENDIENTE` | standard stream append redirection to VFS file (>>) verified | 2 | borrada | ya la cubre TEST 641 y 748 (>> añade y la salida exacta se comprueba) |
| 3965 | `RESUMEN-DE-EPOCA` | Epoch CLXXXII Grand Master: Shell Pipelines, Stream Redirections & Filters verified | 1 | borrada | resumen de época sin prueba propia |
| 3970 | `PENDIENTE` | JBD2 Journal Superblock Magic 0xC03B3998 Verified | 1 | borrada | no existe en Portix: no hay journaling (jbd2) |
| 3971 | `PENDIENTE` | JBD2 Descriptor Block Transaction Sequence Verified | 1 | borrada | no existe en Portix: no hay journaling (jbd2) |
| 3972 | `PENDIENTE` | JBD2 Commit Block Atomic Transaction Boundary Verified | 1 | borrada | no existe en Portix: no hay journaling (jbd2) |
| 3973 | `PENDIENTE` | JBD2 Revoke Block Record Verification | 1 | borrada | no existe en Portix: no hay journaling (jbd2) |
| 3975 | `RESUMEN-DE-EPOCA` | Epoch CLXXXIII Grand Master: Ext4 Filesystem & JBD2 Journaling Verified | 1 | borrada | resumen de época sin prueba propia |
| 3977 | `PENDIENTE` | 12 Cube Edges Topological Connectivity Verified | 1 | borrada | no existe en Portix: no hay demo del cubo 3D |
| 3978 | `PENDIENTE` | Fixed-Point Integer Trigonometry (sin_fp & cos_fp) Verified | 1 | borrada | no existe en Portix: no hay demo del cubo 3D |
| 3980 | `PENDIENTE` | Homogeneous Perspective Projection to Screen Pixels Verified | 1 | borrada | no existe en Portix: no hay demo del cubo 3D |
| 3983 | `PENDIENTE` | Bresenham Line Drawing Algorithm Rasterizer Verified | 1 | borrada | no existe en Portix: no hay demo del cubo 3D |
| 3984 | `PENDIENTE` | Continuous Smooth Time-Based Auto-Rotation & 60 FPS Rate Verified | 1 | borrada | no existe en Portix: no hay demo del cubo 3D |
| 3985 | `RESUMEN-DE-EPOCA` | Epoch CLXXXIV Grand Master: Real-Time 3D Mesh & UI Rendering Verified | 1 | borrada | resumen de época sin prueba propia |
| 3995 | `RESUMEN-DE-EPOCA` | Epoch CLXXXV Grand Master: Process Namespaces & Lightweight Containers Verified | 1 | borrada | resumen de época sin prueba propia |
| 4006 | `PENDIENTE` | Virtual Memory COW Flag & Bit 9 PTE Allocation | 3 | borrada | ya la cubre TEST 2741, 3151 y 4904 (fallo COW, copia del marco y escritura de vuelta) |
| 4008 | `PENDIENTE` | Page Fault (#PF) Vector 14 Interception for COW | 3 | borrada | ya la cubre TEST 2741, 3151 y 4904 (fallo COW, copia del marco y escritura de vuelta) |
| 4009 | `PENDIENTE` | On-Demand Physical Frame Duplication & Copy | 3 | borrada | ya la cubre TEST 2741, 3151 y 4904 (fallo COW, copia del marco y escritura de vuelta) |
| 4010 | `PENDIENTE` | Write-Permission Restoration Post-COW Split | 3 | borrada | ya la cubre TEST 2741, 3151 y 4904 (fallo COW, copia del marco y escritura de vuelta) |
| 4012 | `PENDIENTE` | Zeroed Frame Initialization on Demand Fault | 3 | borrada | ya la cubre TEST 4011 (paginación por demanda: el medio lee 0) |
| 4013 | `PENDIENTE` | Swap Space Slot Allocation & Bitmap Tracking | 3 | borrada | no existe en Portix: intercambio a disco (SwapManager no tiene ningún llamador que desaloje páginas; swapon no está) |
| 4014 | `PENDIENTE` | Cold Page Swap-Out to Simulated Storage | 3 | borrada | no existe en Portix: intercambio a disco (nadie llama a swap_page_out) |
| 4015 | `RESUMEN-DE-EPOCA` | Epoch CLXXXVII Grand Master: Advanced Virtual Memory (COW, Demand, Swap) Verified | 1 | borrada | resumen de época sin prueba propia |
| 4016 | `PENDIENTE` | PTY Master Allocation via /dev/ptmx | 3 | borrada | ya la cubre TEST 2728 y 384 |
| 4017 | `PENDIENTE` | PTY Slave Node Enumeration (/dev/pts/N) | 3 | borrada | ya la cubre TEST 1665 y 387 |
| 4018 | `PENDIENTE` | Termios Flags & Canonical Line Buffering Mode | 3 | convertida | PTY en modo canónico (ICANON|ECHO): sin NL no hay nada que leer, VERASE borra, la línea llega entera y el eco vuelve al maestro |
| 4019 | `PENDIENTE` | Termios Raw Mode & Single-Byte Dispatch | 3 | convertida | PTY en crudo (sin ICANON ni ECHO, VMIN=1): cada byte llega solo y sin eco |
| 4021 | `PENDIENTE` | ANSI CSI Color Escape Sequence Parsing (30-37, 40-47) | 6 | borrada | vive en la consola de texto del núcleo (`kernel/src/ui/terminal_r3.rs`), que la suite no abre; T-112 la convierte en la VT y trae sus pruebas (anotado en el ticket). **Vuelve en T-112 L1** (2026-12-19, `82d2f4e`): prueba en el anfitrión en `scripts/test_t112_consola_host.py` ([evidencia](../t112/L1.md)) |
| 4022 | `PENDIENTE` | ANSI 256-Color & 24-bit TrueColor RGB Formatting | 1 | borrada | no existe en Portix: la consola no tiene color de 24 bits |
| 4023 | `PENDIENTE` | ANSI Cursor Positioning (\\e[row;colH) & Relative Motion | 6 | borrada | vive en la consola de texto del núcleo (`kernel/src/ui/terminal_r3.rs`), que la suite no abre; T-112 la convierte en la VT y trae sus pruebas (anotado en el ticket). **Vuelve en T-112 L1** (2026-12-19, `82d2f4e`): prueba en el anfitrión en `scripts/test_t112_consola_host.py` ([evidencia](../t112/L1.md)) |
| 4024 | `PENDIENTE` | Screen Clearance (\\e[2J) & Line Erase (\\e[K) | 6 | borrada | vive en la consola de texto del núcleo (`kernel/src/ui/terminal_r3.rs`), que la suite no abre; T-112 la convierte en la VT y trae sus pruebas (anotado en el ticket). **Vuelve en T-112 L1** (2026-12-19, `82d2f4e`): prueba en el anfitrión en `scripts/test_t112_consola_host.py` ([evidencia](../t112/L1.md)) |
| 4025 | `RESUMEN-DE-EPOCA` | Epoch CLXXXVIII Grand Master: PTY Subsystem & ANSI/VT100 Terminal Engine Verified | 1 | borrada | resumen de época sin prueba propia |
| 4032 | `PENDIENTE` | Dynamic Tmpfs Memory Quota (16MB Hard Limit) | 1 | borrada | no existe en Portix: tmpfs no tiene cuota |
| 4033 | `PENDIENTE` | Tmpfs Enospc Enforcement on Quota Overflow | 1 | borrada | no existe en Portix: tmpfs no tiene cuota |
| 4035 | `RESUMEN-DE-EPOCA` | Epoch CLXXXIX Grand Master: Filesystem in Userspace (FUSE) & Dynamic Tmpfs Verified | 1 | borrada | resumen de época sin prueba propia |
| 4036 | `PENDIENTE` | Curve25519 Montgomery Ladder Scalar Multiplication | 4 | borrada | ya la cubre TEST 2682 (vectores X25519 de la RFC 7748) |
| 4037 | `PENDIENTE` | X25519 Key Exchange Agreement (Alice & Bob) | 4 | borrada | ya la cubre TEST 2682 (vectores X25519 de la RFC 7748) |
| 4038 | `PENDIENTE` | ChaCha20 Quarter-Round & Stream Cipher Core | 4 | borrada | ya la cubre TEST 2697 (ChaCha20-Poly1305 con el vector de la RFC 8439) |
| 4039 | `PENDIENTE` | Poly1305 One-Time MAC Authenticator (RFC 8439) | 4 | borrada | ya la cubre TEST 2697 (etiqueta Poly1305 del vector de la RFC 8439) |
| 4040 | `PENDIENTE` | ChaCha20-Poly1305 AEAD Symmetric Encryption | 4 | borrada | ya la cubre TEST 2697 (sellar, abrir y rechazar el texto alterado, con AAD) |
| 4041 | `PENDIENTE` | SHA-512 Cryptographic 512-bit Digest (FIPS 180-4) | 4 | borrada | ya la cubre el runner (firma Ed25519 verificada por curl: Ed25519 usa SHA-512) |
| 4042 | `PENDIENTE` | HMAC-SHA-512 Keyed-Hash Message Authentication | 4 | borrada | no existe en Portix: HMAC-SHA-512 (TLS solo usa HMAC-SHA256) |
| 4043 | `PENDIENTE` | TLS 1.3 ClientHello Packet Construction & SNI | 4 | convertida | comprobación del runner: httpd lee el SNI localhost del ClientHello de OpenSSL; curl ya no manda una IP literal en el SNI (RFC 6066) |
| 4044 | `PENDIENTE` | TLS 1.3 Session Key Derivation & Handshake | 4 | borrada | ya la cubre el runner (curl contra openssl s_server: «ELF: /bin/curl HTTPS real: TLS 1.3 (X25519 + ChaCha20-Poly1305) con cadena X.509 validada» y el GET descifrado) |
| 4045 | `RESUMEN-DE-EPOCA` | Epoch CXC Grand Master: Sovereign TLS 1.3 & Curve25519 Cryptographic Suite Verified | 1 | borrada | resumen de época sin prueba propia |
| 4047 | `PENDIENTE` | VirtIO Virtqueue Command Buffer Descriptors | 5 | borrada | ya la cubre TEST 4940 (virtio-console: vring legacy con descriptores, anillos disponible y usado, estado ACK -> DRIVER -> DRIVER_OK, envío y cola de recepción) |
| 4051 | `PENDIENTE` | Host Transfer & Flush Synchronization (TRANSFER_TO_HOST_3D) | 1 | borrada | no existe en Portix: sin aceleración 3D (virgl) |
| 4055 | `RESUMEN-DE-EPOCA` | Epoch CXCI Grand Master: VirtIO-GPU 3D Virgl Hardware Acceleration Verified | 1 | borrada | resumen de época sin prueba propia |
| 4056 | `PENDIENTE` | x86-64 Debug Register DR0-DR3 Linear Address Mapping | 3 | convertida | cuatro vigilancias por hardware (DR0-DR3): ranuras 0 a 3, la quinta -ENOSPC, GETWATCHPOINTS lee las direcciones de los registros y CLEAR las quita |
| 4057 | `PENDIENTE` | Debug Control Register DR7 Breakpoint Arming & Condition Mask | 3 | convertida | DR7: la escritura vigilada da un SIGTRAP por escritura, la lectura no; con lectura/escritura la lectura sí; CLEAR desarma |
| 4058 | `PENDIENTE` | Debug Status Register DR6 Trap Vector #DB Identification | 3 | convertida | DR6: PTRACE_GETTRAPINFO dice qué ranura disparó y su dirección |
| 4059 | `PENDIENTE` | Syscall sys_ptrace Process Attachment (PTRACE_ATTACH / DETACH) | 3 | borrada | ya la cubre TEST 2967 y 2974 |
| 4060 | `PENDIENTE` | Syscall sys_ptrace Memory Peek & Poke (PTRACE_PEEKTEXT / POKETEXT) | 3 | borrada | ya la cubre TEST 2970, 2971 y 4950 |
| 4061 | `PENDIENTE` | Single-Step Execution Mode via EFLAGS Trap Flag (TF) | 3 | borrada | ya la cubre TEST 2972 (PTRACE_SINGLESTEP con TF) |
| 4062 | `PENDIENTE` | Process Register Context Read & Write (PTRACE_GETREGS / SETREGS) | 3 | borrada | ya la cubre TEST 2968 y 2969 (GETREGS y SETREGS) |
| 4063 | `PENDIENTE` | GDB Remote Serial Protocol (RSP) Packet Framing ($data#checksum) | 1 | borrada | no existe en Portix: no hay stub del protocolo remoto de GDB |
| 4064 | `PENDIENTE` | GDB RSP Breakpoint Insertion & Query Commands (Z0, Z1, ?) | 1 | borrada | no existe en Portix: no hay stub del protocolo remoto de GDB |
| 4065 | `RESUMEN-DE-EPOCA` | Epoch CXCII Grand Master: Runtime Debugger, Ptrace & Hardware Breakpoints Verified | 1 | borrada | resumen de época sin prueba propia |
| 4066 | `PENDIENTE` | Intel HDA Controller MMIO Offset & GCTL Reset | 5 | borrada | ya la cubre el runner («Silicio HDA: identidad del códec por verbos» y «VendorID real del códec»: hacen falta el reset del controlador, el CORB/RIRB y STATESTS) |
| 4067 | `PENDIENTE` | Intel HDA Codec State Status (STATESTS) Enumeration | 5 | borrada | ya la cubre el runner («Silicio HDA: identidad del códec por verbos» y «VendorID real del códec»: hacen falta el reset del controlador, el CORB/RIRB y STATESTS) |
| 4068 | `PENDIENTE` | Buffer Descriptor List (BDL) 4-Period Ring Buffer | 5 | borrada | no existe en Portix: salida de audio PCM (setup_bdl_ring reserva el anillo pero write_pcm_samples no tiene llamadas; /dev/dsp descarta las muestras, T-184) |
| 4069 | `PENDIENTE` | Link Position In Buffer (LPIB) DMA Tracking | 5 | borrada | no existe en Portix: salida de audio PCM (setup_bdl_ring reserva el anillo pero write_pcm_samples no tiene llamadas; /dev/dsp descarta las muestras, T-184) |
| 4070 | `PENDIENTE` | Audio Format 48kHz 16-bit Stereo (0x0011) Packing | 5 | borrada | no existe en Portix: salida de audio PCM (setup_bdl_ring reserva el anillo pero write_pcm_samples no tiene llamadas; /dev/dsp descarta las muestras, T-184) |
| 4071 | `PENDIENTE` | Real-time Audio Mixer Channel Multiplexing | 1 | borrada | no existe en Portix: no hay mezclador ni síntesis de audio |
| 4073 | `PENDIENTE` | ALSA Device Nodes (/dev/snd/pcmC0D0p, /dev/snd/controlC0) | 5 | borrada | no existe en Portix: nodos ALSA (/dev/snd); salida de audio PCM (setup_bdl_ring reserva el anillo pero write_pcm_samples no tiene llamadas; /dev/dsp descarta las muestras, T-184) |
| 4074 | `PENDIENTE` | Per-Client Volume Attenuation & Pan Control | 1 | borrada | no existe en Portix: no hay mezclador ni síntesis de audio |
| 4075 | `RESUMEN-DE-EPOCA` | Epoch CXCIII Grand Master: Intel HDA & Low-Latency Audio Mixer Verified | 1 | borrada | resumen de época sin prueba propia |
| 4077 | `PENDIENTE` | Cryptographic Salt & HMAC Key Derivation | 1 | borrada | no existe en Portix: no hay cifrado de disco (dm-crypt) |
| 4078 | `PENDIENTE` | Virtual Mapped Device /dev/mapper/secure_root | 1 | borrada | no existe en Portix: no hay cifrado de disco (dm-crypt) |
| 4080 | `PENDIENTE` | LBA Nonce Generation & Tweak IV Isolation | 1 | borrada | no existe en Portix: no hay cifrado de disco (dm-crypt) |
| 4081 | `PENDIENTE` | Sector-by-Sector Transparent Decryption | 1 | borrada | no existe en Portix: no hay cifrado de disco (dm-crypt) |
| 4083 | `PENDIENTE` | O(1) Instantaneous Copy-On-Write Snapshot Creation | 1 | borrada | no existe en Portix: no hay sistema de ficheros CoW con instantáneas |
| 4084 | `PENDIENTE` | Atomic Rollback to Historical Snapshot Generation | 1 | borrada | no existe en Portix: no hay sistema de ficheros CoW con instantáneas |
| 4085 | `RESUMEN-DE-EPOCA` | Epoch CXCIV Grand Master: LUKS2 Full Disk Encryption & Btrfs Snapshots Verified | 1 | borrada | resumen de época sin prueba propia |
| 4086 | `PENDIENTE` | TrueType 'head' Table Magic (0x5F0F3CF5) & Units-Per-Em | 1 | borrada | no existe en Portix: no hay rasterizador de fuentes vectoriales |
| 4087 | `PENDIENTE` | Quadratic Bezier Curve Interpolation Formula B(t) | 1 | borrada | no existe en Portix: no hay rasterizador de fuentes vectoriales |
| 4088 | `PENDIENTE` | Subpixel Antialiased Glyph Alpha Coverage Rasterization | 1 | borrada | no existe en Portix: no hay rasterizador de fuentes vectoriales |
| 4089 | `PENDIENTE` | AdwaitaButton Geometry, Rounded Radius (6px) & Focus State | 1 | borrada | no existe en Portix: no hay biblioteca de widgets Adwaita ni /dev/clipboard |
| 4090 | `PENDIENTE` | AdwaitaEntry Text Manipulation & Cursor Movement | 1 | borrada | no existe en Portix: no hay biblioteca de widgets Adwaita ni /dev/clipboard |
| 4091 | `PENDIENTE` | Global Clipboard Device Node /dev/clipboard | 1 | borrada | no existe en Portix: no hay biblioteca de widgets Adwaita ni /dev/clipboard |
| 4092 | `PENDIENTE` | Inter-Application Copy and Paste via System Clipboard | 1 | borrada | no existe en Portix: no hay biblioteca de widgets Adwaita ni /dev/clipboard |
| 4093 | `PENDIENTE` | AdwaitaScrollbar Proportional Thumb Calculation | 1 | borrada | no existe en Portix: no hay biblioteca de widgets Adwaita ni /dev/clipboard |
| 4094 | `PENDIENTE` | AdwaitaModalDialog State Machine (Open, Confirm, Cancel) | 1 | borrada | no existe en Portix: no hay biblioteca de widgets Adwaita ni /dev/clipboard |
| 4095 | `RESUMEN-DE-EPOCA` | Epoch CXCV Grand Master: Adwaita-Rust Reactive Widgets & TrueType Verified | 1 | borrada | resumen de época sin prueba propia |
| 4101 | `PENDIENTE` | VM-Execution Control Fields (Pin-based & Processor-based) | 1 | borrada | no existe en Portix: no hay hipervisor (VMX) |
| 4102 | `PENDIENTE` | VM-Exit Reason Interception & Decoding (CPUID, HLT, I/O) | 1 | borrada | no existe en Portix: no hay hipervisor (VMX) |
| 4103 | `PENDIENTE` | MicroVM Instance Creation & Memory Allocation | 1 | borrada | no existe en Portix: no hay hipervisor (VMX) |
| 4104 | `PENDIENTE` | vCPU Execution Cycle Dispatch & Trap Handling | 1 | borrada | no existe en Portix: no hay hipervisor (VMX) |
| 4105 | `RESUMEN-DE-EPOCA` | Epoch CXCVI Grand Master: Sovereign x86-64 MicroVM & Hardware Virtualization Verified | 1 | borrada | resumen de época sin prueba propia |
| 4106 | `PENDIENTE` | USB 3.0 xHCI PCI Class (0x0C) & Subclass (0x03) Verification | 5 | borrada | ya la cubre el runner («Silicio USB: descriptor leído por EP0», «almacenamiento masivo verificado» y «escritura y relectura por Bulk-Only») |
| 4107 | `PENDIENTE` | Command Block Wrapper (CBW) Signature 0x43425355 ('USBC') | 5 | borrada | ya la cubre el runner («Silicio USB: descriptor leído por EP0», «almacenamiento masivo verificado» y «escritura y relectura por Bulk-Only») |
| 4108 | `PENDIENTE` | Command Status Wrapper (CSW) Signature 0x53425355 ('USBS') | 5 | borrada | ya la cubre el runner («Silicio USB: descriptor leído por EP0», «almacenamiento masivo verificado» y «escritura y relectura por Bulk-Only») |
| 4109 | `PENDIENTE` | SCSI READ(10) CDB Packet Construction & LBA Packing | 5 | borrada | ya la cubre el runner («Silicio USB: descriptor leído por EP0», «almacenamiento masivo verificado» y «escritura y relectura por Bulk-Only») |
| 4110 | `PENDIENTE` | SCSI WRITE(10) CDB Packet Construction & Buffer Size | 5 | borrada | ya la cubre el runner («Silicio USB: descriptor leído por EP0», «almacenamiento masivo verificado» y «escritura y relectura por Bulk-Only») |
| 4111 | `PENDIENTE` | SCSI INQUIRY (0x12) Standard Device Descriptor (36 bytes) | 5 | borrada | ya la cubre el runner («Silicio USB: descriptor leído por EP0», «almacenamiento masivo verificado» y «escritura y relectura por Bulk-Only») |
| 4112 | `PENDIENTE` | SCSI READ CAPACITY (10) Logical Block Address Query | 5 | borrada | ya la cubre el runner («Silicio USB: descriptor leído por EP0», «almacenamiento masivo verificado» y «escritura y relectura por Bulk-Only») |
| 4113 | `PENDIENTE` | USB Mass Storage Device Node Creation /dev/sdb | 5 | borrada | no existe en Portix: el almacenamiento USB no es un disco del registro (DriveType no tiene variante USB): no hay /dev/sdX para él (/dev/sdb es el disco SATA) |
| 4114 | `PENDIENTE` | Kernel USB Hotplug Event Dispatch & State Transition | 5 | borrada | no existe en Portix: conexión en caliente USB (el xHCI enumera los puertos solo al arrancar) |
| 4115 | `RESUMEN-DE-EPOCA` | Epoch CXCVII Grand Master: Native USB 3.0 xHCI & SCSI BOT Verified | 1 | borrada | resumen de época sin prueba propia |
| 4116 | `PENDIENTE` | Immutable Store Path Hierarchy /var/pkg/store/<hash>-name | 1 | borrada | no existe en Portix: no hay almacén de paquetes por generaciones |
| 4117 | `PENDIENTE` | SHA-512 Package Content Hash Integrity Calculation | 1 | borrada | no existe en Portix: no hay almacén de paquetes por generaciones |
| 4118 | `PENDIENTE` | Deterministic DAG Dependency Graph Resolution | 1 | borrada | no existe en Portix: no hay almacén de paquetes por generaciones |
| 4119 | `PENDIENTE` | Atomic Generation Profile Pointer Swap (Gen 1 -> Gen 2) | 1 | borrada | no existe en Portix: no hay almacén de paquetes por generaciones |
| 4120 | `PENDIENTE` | Software Rollback to Previous Generation Snapshot | 1 | borrada | no existe en Portix: no hay almacén de paquetes por generaciones |
| 4121 | `PENDIENTE` | CoW Subvolume Linkage with Package Store Generations | 1 | borrada | no existe en Portix: no hay sistema de ficheros CoW con instantáneas |
| 4122 | `PENDIENTE` | Multi-Package Isolated Environmental Closures | 1 | borrada | no existe en Portix: no hay almacén de paquetes por generaciones |
| 4123 | `PENDIENTE` | Cryptographic Signature Verification over Manifest | 6 | borrada | ya la cubre T-004 en el runner (InRelease real aceptado y manipulado rechazado, firma OpenPGP) |
| 4124 | `PENDIENTE` | Package Store Garbage Collection Unreferenced Sweeping | 1 | borrada | no existe en Portix: no hay almacén de paquetes por generaciones |
| 4125 | `RESUMEN-DE-EPOCA` | Epoch CXCVIII Grand Master: Nix-Style Reproducible Package Engine Verified | 1 | borrada | resumen de época sin prueba propia |
| 4126 | `PENDIENTE` | Unix Domain Socket Wayland Endpoint /run/user/1000/wayland-0 | 6 | borrada | título falso: el socket es `/tmp/wayland-0`, no `/run/user/1000/wayland-0` |
| 4127 | `PENDIENTE` | Protocol Interface Registry Binding (wl_compositor & wl_shm) | 6 | convertida | TEST 5023: un cliente Wayland escrito a mano abre una ventana wl_shm en `portix-wl --serve --once` (registro, formatos ARGB8888 y XRGB8888, pool por SCM_RIGHTS sobre un memfd, dos wl_buffer con desplazamiento y stride, attach, damage, frame callback y release en cada frame, el mismo hash de píxeles en el `[T006-FRAME]` del servidor y salida 0) |
| 4128 | `PENDIENTE` | XDG Shell Surface Lifecycle (xdg_wm_base & xdg_toplevel) | 6 | convertida | TEST 5023: un cliente Wayland escrito a mano abre una ventana wl_shm en `portix-wl --serve --once` (registro, formatos ARGB8888 y XRGB8888, pool por SCM_RIGHTS sobre un memfd, dos wl_buffer con desplazamiento y stride, attach, damage, frame callback y release en cada frame, el mismo hash de píxeles en el `[T006-FRAME]` del servidor y salida 0) |
| 4129 | `PENDIENTE` | Toplevel Window State Transitions (Normal, Maximized, Fullscreen) | 6 | borrada | `xdg_toplevel` de `portix-wl` ignora set_maximized y set_fullscreen |
| 4130 | `PENDIENTE` | Shared Memory Buffer (wl_shm) Zero-Copy Frame Submission | 6 | convertida | TEST 5023: un cliente Wayland escrito a mano abre una ventana wl_shm en `portix-wl --serve --once` (registro, formatos ARGB8888 y XRGB8888, pool por SCM_RIGHTS sobre un memfd, dos wl_buffer con desplazamiento y stride, attach, damage, frame callback y release en cada frame, el mismo hash de píxeles en el `[T006-FRAME]` del servidor y salida 0) |
| 4131 | `PENDIENTE` | Compositor Damage Tracking & Frame Callback Synchronization | 6 | convertida | TEST 5023: un cliente Wayland escrito a mano abre una ventana wl_shm en `portix-wl --serve --once` (registro, formatos ARGB8888 y XRGB8888, pool por SCM_RIGHTS sobre un memfd, dos wl_buffer con desplazamiento y stride, attach, damage, frame callback y release en cada frame, el mismo hash de píxeles en el `[T006-FRAME]` del servidor y salida 0) |
| 4135 | `RESUMEN-DE-EPOCA` | Epoch CXCIX Grand Master: Wayland Compositor & XWayland Architecture Verified | 1 | borrada | resumen de época sin prueba propia |
| 4136 | `PENDIENTE` | CFS Nice Priority to Weight Mapping (-20 to +19) | 1 | borrada | no existe en Portix: no hay CFS (vruntime, árbol rojinegro) ni robo de trabajo |
| 4137 | `PENDIENTE` | Virtual Runtime (vruntime) Proportional Calculation | 1 | borrada | no existe en Portix: no hay CFS (vruntime, árbol rojinegro) ni robo de trabajo |
| 4138 | `PENDIENTE` | Red-Black Tree Runqueue Minimum vruntime Selection | 1 | borrada | no existe en Portix: no hay CFS (vruntime, árbol rojinegro) ni robo de trabajo |
| 4139 | `PENDIENTE` | Multi-Core SMP Work-Stealing Load Balancing | 1 | borrada | no existe en Portix: no hay CFS (vruntime, árbol rojinegro) ni robo de trabajo |
| 4140 | `PENDIENTE` | Latency-Sensitive Interactive Thread Preemption | 6 | borrada | título vago: no nombra un comportamiento comprobable |
| 4142 | `RESUMEN-DE-EPOCA` | RCU Quiescent State Detection & Grace Period Epoch | 1 | borrada | resumen de época sin prueba propia |
| 4145 | `RESUMEN-DE-EPOCA` | Epoch CC Grand Master: Completely Fair Scheduler & Lockless RCU Verified | 1 | borrada | resumen de época sin prueba propia |
| 4146 | `PENDIENTE` | IPv6 Header Format & Version 6 Field (0x86DD) | 4 | borrada | ya la cubre el runner (ping6 real a fec0::3 y ::1) |
| 4147 | `PENDIENTE` | IPv6 Link-Local Address EUI-64 Derivation (fe80::) | 4 | borrada | ya la cubre el runner (SLAAC desde el RA real, vecino fe80::2 en la caché NDP, NS/NA reales y DAD) |
| 4148 | `PENDIENTE` | Neighbor Discovery Protocol (NDP) Solicitation & Advertisement | 4 | borrada | ya la cubre el runner (SLAAC desde el RA real, vecino fe80::2 en la caché NDP, NS/NA reales y DAD) |
| 4149 | `PENDIENTE` | ICMPv6 Echo Request & Pseudo-Header Checksum Verification | 4 | borrada | ya la cubre el runner («IPv6: ICMPv6 Echo con suma de pseudo-cabecera, 3 respuestas reales y RTT por TSC») |
| 4151 | `PENDIENTE` | WireGuard Curve25519 Ephemeral Key Agreement (Noise_IK) | 1 | borrada | no existe en Portix: no hay WireGuard |
| 4152 | `PENDIENTE` | WireGuard ChaCha20-Poly1305 Data Packet Encapsulation | 1 | borrada | no existe en Portix: no hay WireGuard |
| 4155 | `RESUMEN-DE-EPOCA` | Epoch CCI Grand Master: IPv6, WireGuard VPN & XDP eBPF Verified | 1 | borrada | resumen de época sin prueba propia |
| 4157 | `PENDIENTE` | SPIR-V Stream Header Magic Number (0x07230203) & OpCode Dispatch | 1 | borrada | no existe en Portix: no hay Vulkan ni SPIR-V |
| 4158 | `PENDIENTE` | SPIR-V MatrixTimesVector Transformation Evaluation | 1 | borrada | no existe en Portix: no hay Vulkan ni SPIR-V |
| 4162 | `PENDIENTE` | Parametric Drop Shadow Alpha Attenuation on xdg_toplevel | 6 | borrada | título de aspecto: no nombra un resultado comprobable |
| 4163 | `PENDIENTE` | Cubic Ease-In-Out Animation Progress Formula (3t^2 - 2t^3) | 1 | borrada | no existe en Portix: no hay animaciones con easing |
| 4165 | `RESUMEN-DE-EPOCA` | Epoch CCII Grand Master: Vulkan 1.3 ICD, SPIR-V & Wayland FX Verified | 1 | borrada | resumen de época sin prueba propia |
| 4166 | `PENDIENTE` | Capability Space (CSpace) Token Structure & Badge Authentication | 1 | borrada | no existe en Portix: Portix es monolítico: no hay CSpace ni servidores IPC |
| 4167 | `PENDIENTE` | Capability Access Rights Mask (CAP_READ, CAP_WRITE, CAP_CALL, CAP_GRANT) | 1 | borrada | no existe en Portix: Portix es monolítico: no hay CSpace ni servidores IPC |
| 4168 | `PENDIENTE` | Fast-IPC Register Transfer Calling Convention (<100 CPU cycles) | 1 | borrada | no existe en Portix: Portix es monolítico: no hay CSpace ni servidores IPC |
| 4169 | `PENDIENTE` | Synchronous Rendezvous IPC Handshake Completion | 1 | borrada | no existe en Portix: Portix es monolítico: no hay CSpace ni servidores IPC |
| 4170 | `PENDIENTE` | Ring-3 Microservice Memory Isolation & Privilege Separation | 1 | borrada | no existe en Portix: Portix es monolítico: no hay CSpace ni servidores IPC |
| 4171 | `PENDIENTE` | Microkernel Virtual Filesystem Server (vfs-server) IPC Endpoint | 1 | borrada | no existe en Portix: Portix es monolítico: no hay CSpace ni servidores IPC |
| 4172 | `PENDIENTE` | Microkernel Network Server (net-server) IPC Routing | 1 | borrada | no existe en Portix: Portix es monolítico: no hay CSpace ni servidores IPC |
| 4173 | `PENDIENTE` | Microkernel Audio Server (audio-server) Low-Latency Ring Buffer | 1 | borrada | no existe en Portix: Portix es monolítico: no hay CSpace ni servidores IPC |
| 4174 | `PENDIENTE` | Microservice Crash & Respawn Hot-Recovery (Self-Healing) | 1 | borrada | no existe en Portix: Portix es monolítico: no hay CSpace ni servidores IPC |
| 4175 | `RESUMEN-DE-EPOCA` | Epoch CCIII Grand Master: Modular Microkernel & Capability IPC Verified | 1 | borrada | resumen de época sin prueba propia |
| 4176 | `PENDIENTE` | Self-Hosting Native Compiler Pipeline Verification (/bin/portix-cc) | 2 | borrada | ya la cubre el runner (PCC compila y ejecuta prueba_pcc.c y diagnostica errores) |
| 4177 | `PENDIENTE` | Self-Hosting Dynamic Linker & Runtime Verification (/bin/ld-portix) | 2 | borrada | ya la cubre el runner («ELF: /bin/ld-portix Dynamic Linker Verification») |
| 4178 | `PENDIENTE` | Autonomous In-Memory Compilation & Assembly of System Utilities | 1 | borrada | no existe en Portix: no hay compilación de utilidades en memoria |
| 4179 | `PENDIENTE` | Binary Space Partitioning (BSP) Screen Tiling Geometry Calculation | 6 | borrada | el mosaico de `portix-wm` son cuatro disposiciones fijas, no BSP |
| 4180 | `PENDIENTE` | Dynamic Window Insertion & Split Direction (Horizontal vs Vertical) | 6 | borrada | el mosaico de `portix-wm` son cuatro disposiciones fijas, no BSP |
| 4181 | `PENDIENTE` | Zero-Overlap Window Partitioning on 1024x768 Display | 6 | borrada | la lógica existe en `portix-wm`, pero no tiene un punto de entrada que `test_posix` pueda llamar; T-111, que reescribe esa parte, trae sus pruebas en el anfitrión (anotado en el ticket) |
| 4182 | `PENDIENTE` | Directional Focus Navigation Across Tiled Workspaces | 6 | borrada | el mosaico de `portix-wm` no tiene foco direccional |
| 4183 | `PENDIENTE` | Waybar / Portix-Bar Integrated System Telemetry (CPU, RAM, Workspaces) | 1 | borrada | no existe en Portix: no hay barra de telemetría ni portix-mux |
| 4184 | `PENDIENTE` | Terminal Multiplexer (portix-mux) Split-Pane Virtual Terminals | 1 | borrada | no existe en Portix: no hay barra de telemetría ni portix-mux |
| 4185 | `RESUMEN-DE-EPOCA` | Epoch CCIV Grand Master: Self-Hosting System & Sway/i3 Tiling Engine Verified | 1 | borrada | resumen de época sin prueba propia |
| 4186 | `PENDIENTE` | Microkernel CAP_SHARE and CAP_REVOKE Rights Bitmask Definition | 1 | borrada | no existe en Portix: Portix es monolítico: no hay CSpace ni servidores IPC |
| 4187 | `PENDIENTE` | Shared Memory Page Frame Registration and Physical/Virtual Alignment | 1 | borrada | no existe en Portix: Portix es monolítico: no hay CSpace ni servidores IPC |
| 4188 | `PENDIENTE` | Zero-Copy Page Transfer via Fast-IPC without Memory Copying | 1 | borrada | no existe en Portix: Portix es monolítico: no hay CSpace ni servidores IPC |
| 4189 | `PENDIENTE` | Dynamic Capability Derivation Tree and Parent-Child Tracking | 1 | borrada | no existe en Portix: Portix es monolítico: no hay CSpace ni servidores IPC |
| 4190 | `PENDIENTE` | Atomic Capability Revocation and Borrower Eviction | 1 | borrada | no existe en Portix: Portix es monolítico: no hay CSpace ni servidores IPC |
| 4191 | `PENDIENTE` | Mutual Exclusive Page Reclamation by Root Owner Service | 1 | borrada | no existe en Portix: Portix es monolítico: no hay CSpace ni servidores IPC |
| 4192 | `PENDIENTE` | Fast-IPC Message Passing with Shared Buffer Descriptors | 1 | borrada | no existe en Portix: Portix es monolítico: no hay CSpace ni servidores IPC |
| 4193 | `PENDIENTE` | Permission Restriction on Derived Capabilities (Read-Only Borrowing) | 1 | borrada | no existe en Portix: Portix es monolítico: no hay CSpace ni servidores IPC |
| 4194 | `PENDIENTE` | Microkernel CSpace Isolation and Badged Capability Guarding | 1 | borrada | no existe en Portix: Portix es monolítico: no hay CSpace ni servidores IPC |
| 4195 | `RESUMEN-DE-EPOCA` | Epoch CCV Grand Master: Microkernel Zero-Copy IPC & Revocation Engine Verified | 1 | borrada | resumen de época sin prueba propia |
| 4196 | `PENDIENTE` | Wayland wl_seat Multi-Device Protocol & Capabilities Bitmask | 1 | borrada | no existe en Portix: no hay multiseat ni atajos con Mod4 |
| 4197 | `PENDIENTE` | Independent Seat Pointers (seat0 and seat1) Coordinates Isolation | 1 | borrada | no existe en Portix: no hay multiseat ni atajos con Mod4 |
| 4198 | `PENDIENTE` | Per-Seat Window Focus and Independent Keyboard State | 1 | borrada | no existe en Portix: no hay multiseat ni atajos con Mod4 |
| 4199 | `PENDIENTE` | Sway/i3 Mod4+Enter Terminal Spawn Keybinding Dispatch | 1 | borrada | no existe en Portix: no hay multiseat ni atajos con Mod4 |
| 4200 | `PENDIENTE` | Mod4+Shift+Q Focused Window Termination Keybinding | 1 | borrada | no existe en Portix: no hay multiseat ni atajos con Mod4 |
| 4201 | `PENDIENTE` | Mod4+J / Mod4+K Directional Focus Navigation per Seat | 1 | borrada | no existe en Portix: no hay multiseat ni atajos con Mod4 |
| 4202 | `PENDIENTE` | Mod4+V Tiling Binary Space Partition Split Toggle | 1 | borrada | no existe en Portix: no hay multiseat ni atajos con Mod4 |
| 4203 | `PENDIENTE` | Multi-Seat Workspace Switching (Workspaces 1 to 4) | 1 | borrada | no existe en Portix: no hay multiseat ni atajos con Mod4 |
| 4204 | `PENDIENTE` | Multi-Seat Pointer Event Routing Without Focus Contention | 1 | borrada | no existe en Portix: no hay multiseat ni atajos con Mod4 |
| 4205 | `RESUMEN-DE-EPOCA` | Epoch CCVI Grand Master: Multi-Seat Wayland & Tiling Keybindings Verified | 1 | borrada | resumen de época sin prueba propia |
| 4206 | `PENDIENTE` | IPv6 Longest Prefix Match (LPM) Arbitrary Bitmask Algorithm | 4 | borrada | no existe en Portix: encaminamiento IPv6 por prefijo más largo (el código de kernel/src/net/ipv6.rs no tiene llamadas: la pila no lo usa) |
| 4207 | `PENDIENTE` | Dynamic Route Table Updates with Metric and Lifetime Expiry | 4 | borrada | no existe en Portix: tabla de rutas IPv6 dinámica (el código de kernel/src/net/ipv6.rs no tiene llamadas: la pila no lo usa) |
| 4208 | `PENDIENTE` | RFC 8200 IPv6 Next Header 44 Fragment Header Encoding | 4 | borrada | no existe en Portix: cabecera de fragmento IPv6 (el código de kernel/src/net/ipv6.rs no tiene llamadas: la pila no lo usa) |
| 4209 | `PENDIENTE` | IPv6 Packet Segmentation into MTU-Bounded Fragment Frames | 4 | borrada | no existe en Portix: fragmentación IPv6 (el código de kernel/src/net/ipv6.rs no tiene llamadas: la pila no lo usa) |
| 4210 | `PENDIENTE` | Out-of-Order Fragment Reassembly and Total Length Verification | 4 | borrada | no existe en Portix: reensamblado de fragmentos IPv6 (el código de kernel/src/net/ipv6.rs no tiene llamadas: la pila no lo usa) |
| 4211 | `PENDIENTE` | Fragment Identifier Generation and Collision Avoidance | 4 | borrada | no existe en Portix: identificadores de fragmento IPv6 (el código de kernel/src/net/ipv6.rs no tiene llamadas: la pila no lo usa) |
| 4212 | `PENDIENTE` | Raw IPv6 Sockets (AF_INET6 SOCK_RAW) Descriptor Creation | 4 | borrada | no existe en Portix: sockets crudos (socket() da EINVAL con SOCK_RAW) |
| 4213 | `PENDIENTE` | ICMPv6 Packet Injection and Direct Header Sniffing via Raw Sockets | 4 | borrada | no existe en Portix: sockets crudos (socket() da EINVAL con SOCK_RAW) |
| 4215 | `RESUMEN-DE-EPOCA` | Epoch CCVII Grand Master: Advanced IPv6 LPM, Fragments & Raw Sockets Verified | 1 | borrada | resumen de época sin prueba propia |
| 4216 | `PENDIENTE` | AudioChannelLayout Enum (Mono, Stereo, 5.1 Surround, 7.1 Surround) | 1 | borrada | no existe en Portix: no hay servicio de audio, mezcla envolvente ni mezclador |
| 4217 | `PENDIENTE` | Ring-3 Audio Microservice IPC Protocol Handshake | 1 | borrada | no existe en Portix: no hay servicio de audio, mezcla envolvente ni mezclador |
| 4218 | `PENDIENTE` | Zero-Copy Shared Audio Buffer Passing from Userland Client | 1 | borrada | no existe en Portix: no hay servicio de audio, mezcla envolvente ni mezclador |
| 4219 | `PENDIENTE` | ITU-R BS.775 5.1-to-Stereo Fixed-Point Downmixing Matrix | 1 | borrada | no existe en Portix: no hay servicio de audio, mezcla envolvente ni mezclador |
| 4220 | `PENDIENTE` | ITU-R BS.775 7.1 Surround Downmixing with Rear/Side Balance | 1 | borrada | no existe en Portix: no hay servicio de audio, mezcla envolvente ni mezclador |
| 4221 | `PENDIENTE` | Center and LFE Channel Attenuation (-3dB and -6dB Normalization) | 1 | borrada | no existe en Portix: no hay servicio de audio, mezcla envolvente ni mezclador |
| 4224 | `PENDIENTE` | Intel HDA / AC97 Hardware DMA Decoupled Microservice Abstraction | 1 | borrada | no existe en Portix: no hay servicio de audio, mezcla envolvente ni mezclador |
| 4225 | `RESUMEN-DE-EPOCA` | Epoch CCVIII Grand Master: Ring-3 Multichannel Audio Microservice Verified | 1 | borrada | resumen de época sin prueba propia |
| 4227 | `PENDIENTE` | IORING_OP_NOP Asynchronous Batch Processing | 3 | borrada | no existe en Portix: io_uring (io_uring_setup e io_uring_enter dan ENOSYS) |
| 4228 | `PENDIENTE` | IORING_OP_READV & WRITEV Zero-Copy Vectored I/O | 3 | borrada | no existe en Portix: io_uring (io_uring_setup e io_uring_enter dan ENOSYS) |
| 4229 | `PENDIENTE` | memfd_create Anonymous File Descriptor Allocation | 3 | borrada | ya la cubre TEST 317, 319 y 320 (memfd_create) |
| 4230 | `PENDIENTE` | memfd F_ADD_SEALS File Sealing (F_SEAL_SHRINK \| F_SEAL_GROW) | 3 | borrada | no existe en Portix: sellos de memfd (fcntl no trata F_ADD_SEALS ni F_GET_SEALS) |
| 4234 | `PENDIENTE` | Non-Blocking CQE Event Retrieval without Context Switch Overhead | 3 | borrada | no existe en Portix: io_uring (io_uring_setup e io_uring_enter dan ENOSYS) |
| 4235 | `RESUMEN-DE-EPOCA` | Epoch CCIX Grand Master: io_uring & Modern Descriptors Verified | 1 | borrada | resumen de época sin prueba propia |
| 4236 | `PENDIENTE` | ACPI AC Adapter Online / Offline Power State Sensing | 1 | borrada | no existe en Portix: no hay perfiles de energía, adaptador de CA ni gobernador de frecuencia |
| 4238 | `PENDIENTE` | PowerProfile Enum (PowerSave, Balanced, Performance) | 1 | borrada | no existe en Portix: no hay perfiles de energía, adaptador de CA ni gobernador de frecuencia |
| 4239 | `PENDIENTE` | PowerSave Dynamic CPU Frequency Throttling (1600 MHz Target) | 1 | borrada | no existe en Portix: no hay perfiles de energía, adaptador de CA ni gobernador de frecuencia |
| 4240 | `PENDIENTE` | Performance Maximum CPU Frequency Governor (4400 MHz Target) | 1 | borrada | no existe en Portix: no hay perfiles de energía, adaptador de CA ni gobernador de frecuencia |
| 4241 | `PENDIENTE` | CFS Scheduler Tick Modulation based on Power Profile | 1 | borrada | no existe en Portix: no hay perfiles de energía, adaptador de CA ni gobernador de frecuencia |
| 4245 | `RESUMEN-DE-EPOCA` | Epoch CCX Grand Master: ACPI Power Management & Dynamic Profiles Verified | 1 | borrada | resumen de época sin prueba propia |
| 4246 | `PENDIENTE` | BootSlot Dual Architecture Definition (SlotA vs SlotB) | 5 | borrada | no existe en Portix: arranque A/B (T-009, En espera): ab_slot cuenta intentos y cambia el número de slot, pero no hay segundo slot ni cargador que lo lea y commit_arranque nunca se llama |
| 4247 | `PENDIENTE` | Atomic Slot Stage Update and Pending Verification Flag | 5 | borrada | no existe en Portix: arranque A/B (T-009, En espera): ab_slot cuenta intentos y cambia el número de slot, pero no hay segundo slot ni cargador que lo lea y commit_arranque nunca se llama |
| 4248 | `PENDIENTE` | Boot Attempt Counter and Threshold Guard (3 Attempts Max) | 5 | borrada | no existe en Portix: arranque A/B (T-009, En espera): ab_slot cuenta intentos y cambia el número de slot, pero no hay segundo slot ni cargador que lo lea y commit_arranque nunca se llama |
| 4249 | `PENDIENTE` | Automatic Boot Fallback Trigger (Rollback to Known Good Slot) | 5 | borrada | no existe en Portix: arranque A/B (T-009, En espera): ab_slot cuenta intentos y cambia el número de slot, pero no hay segundo slot ni cargador que lo lea y commit_arranque nunca se llama |
| 4250 | `PENDIENTE` | Mark Boot Successful Handshake on Healthy Desktop Launch | 5 | borrada | no existe en Portix: arranque A/B (T-009, En espera): ab_slot cuenta intentos y cambia el número de slot, pero no hay segundo slot ni cargador que lo lea y commit_arranque nunca se llama |
| 4251 | `PENDIENTE` | Partition LBA Boundary Isolation (64 MB Per System Slot) | 1 | borrada | no existe en Portix: sin particiones de 64 MB por slot, variable UEFI NextBoot ni escritura en vivo del slot pasivo |
| 4252 | `PENDIENTE` | GPT Partition GUID Header Verification for Slot A/B | 5 | borrada | no existe en Portix: arranque A/B (T-009, En espera): ab_slot cuenta intentos y cambia el número de slot, pero no hay segundo slot ni cargador que lo lea y commit_arranque nunca se llama |
| 4253 | `PENDIENTE` | UEFI Boot Variable NextBoot Slot Pointer Update | 1 | borrada | no existe en Portix: sin particiones de 64 MB por slot, variable UEFI NextBoot ni escritura en vivo del slot pasivo |
| 4254 | `PENDIENTE` | Zero-Downtime Live Background Image Writing to Passive Slot | 1 | borrada | no existe en Portix: sin particiones de 64 MB por slot, variable UEFI NextBoot ni escritura en vivo del slot pasivo |
| 4255 | `RESUMEN-DE-EPOCA` | Epoch CCXI Grand Master: Atomic A/B Partitioning & Auto-Rollback Verified | 1 | borrada | resumen de época sin prueba propia |
| 4256 | `PENDIENTE` | Storage Target Device Discovery (ATA, AHCI, NVMe) | 2 | borrada | no existe en Portix: un instalador en disco (no hay ninguno en userland ni en el WM) |
| 4257 | `PENDIENTE` | SHA-512 System Image Integrity Verification Hash | 1 | borrada | no existe en Portix: sin hash SHA-512 de la imagen, clonado en crudo ni instalación dual sin pérdida |
| 4258 | `PENDIENTE` | Automatic Disk Partitioning Table Generation (MBR / GPT) | 2 | borrada | no existe en Portix: un instalador en disco (no hay ninguno en userland ni en el WM) |
| 4259 | `PENDIENTE` | Fast-Block Direct Raw Disk Cloning Pipeline | 1 | borrada | no existe en Portix: sin hash SHA-512 de la imagen, clonado en crudo ni instalación dual sin pérdida |
| 4260 | `PENDIENTE` | Target ESP FAT32 Formatter for UEFI Firmware Bootstrapping | 2 | borrada | no existe en Portix: un instalador en disco (no hay ninguno en userland ni en el WM) |
| 4262 | `PENDIENTE` | Non-Destructive Dual-Boot Side-by-Side Installation | 1 | borrada | no existe en Portix: sin hash SHA-512 de la imagen, clonado en crudo ni instalación dual sin pérdida |
| 4263 | `PENDIENTE` | Post-Install Boot Sector Sync and BIOS Stage1 Pointers | 2 | borrada | no existe en Portix: un instalador en disco (no hay ninguno en userland ni en el WM) |
| 4264 | `PENDIENTE` | Guided Userland Installation Script & CLI Wrapper | 2 | borrada | no existe en Portix: un instalador en disco (no hay ninguno en userland ni en el WM) |
| 4265 | `RESUMEN-DE-EPOCA` | Epoch CCXII Grand Master: Autonomous Disk Installer & SHA-512 Verification Verified | 1 | borrada | resumen de época sin prueba propia |
| 4269 | `PENDIENTE` | Virtual Ethernet Pair (veth_host <-> eth0) Link Creation | 1 | borrada | no existe en Portix: no hay pares veth |
| 4273 | `PENDIENTE` | sys_setns Closed Descriptor Rejection with -EBADF | 3 | borrada | no existe en Portix: setns (espacios de nombres; da ENOSYS) |
| 4274 | `PENDIENTE` | sys_pivot_root Atomic Chroot and Old Root Stashing | 3 | borrada | ya la cubre TEST 1892 (pivot_root retirada: ENOSYS, T-103) |
| 4275 | `RESUMEN-DE-EPOCA` | Epoch CCXIII Grand Master: Kernel Namespaces & Chroot Jails Verified | 1 | borrada | resumen de época sin prueba propia |
| 4285 | `RESUMEN-DE-EPOCA` | Epoch CCXIV Grand Master: Lightweight Containers & cgroups v2 Verified | 1 | borrada | resumen de época sin prueba propia |
| 4290 | `PENDIENTE` | Landlock Filesystem Rule Definition (LANDLOCK_ACCESS_FS) | 3 | borrada | no existe en Portix: Landlock (da ENOSYS) |
| 4291 | `PENDIENTE` | Landlock Path Confinement for Sensitive Directories (/etc) | 3 | borrada | no existe en Portix: Landlock (da ENOSYS) |
| 4292 | `PENDIENTE` | Landlock Sandbox Enforcement on Read/Write Permissions | 3 | borrada | no existe en Portix: Landlock (da ENOSYS) |
| 4293 | `PENDIENTE` | Privilege Escalation Prevention (PR_SET_NO_NEW_PRIVS) | 3 | borrada | no existe en Portix: PR_SET_NO_NEW_PRIVS (prctl da -EINVAL) |
| 4294 | `PENDIENTE` | Seccomp Filter Inheritance on Fork | 3 | borrada | no existe en Portix: seccomp (da ENOSYS) |
| 4295 | `RESUMEN-DE-EPOCA` | Epoch CCXV Grand Master: Seccomp-BPF & Landlock LSM Sandboxing Verified | 1 | borrada | resumen de época sin prueba propia |
| 4296 | `PENDIENTE` | Deterministic HTML5 DOM Tree Parser and Node Hierarchy | 1 | borrada | no existe en Portix: no hay navegador |
| 4297 | `PENDIENTE` | CSS Box Model Geometry Computation (Margin, Padding, Border) | 1 | borrada | no existe en Portix: no hay navegador |
| 4298 | `PENDIENTE` | TrueType (TTF) Vector Font Glyph Rasterization | 1 | borrada | no existe en Portix: no hay navegador |
| 4299 | `PENDIENTE` | Block and Inline Flow Layout Formatting Engine | 1 | borrada | no existe en Portix: no hay navegador |
| 4302 | `PENDIENTE` | Hyperlink Anchor Click Event Routing and URL Navigation | 1 | borrada | no existe en Portix: no hay navegador |
| 4303 | `PENDIENTE` | CSS Background and Foreground Color Alpha Blending | 1 | borrada | no existe en Portix: no hay navegador |
| 4304 | `PENDIENTE` | Web Engine Dynamic Dirty Region Repaint Tracking | 1 | borrada | no existe en Portix: no hay navegador |
| 4305 | `RESUMEN-DE-EPOCA` | Epoch CCXVI Grand Master: Portix Web Engine v2 & DOM/CSS Verified | 1 | borrada | resumen de época sin prueba propia |
| 4306 | `PENDIENTE` | Simultaneous Audio Playback and Capture Ring Buffer Setup | 1 | borrada | no existe en Portix: no hay captura ni mezcla de audio por aplicación |
| 4308 | `PENDIENTE` | Per-Application Independent Audio Volume Control (0-100%) | 1 | borrada | no existe en Portix: no hay captura ni mezcla de audio por aplicación |
| 4309 | `PENDIENTE` | Channel Gain Calibration (-24dB to +12dB Dynamic Range) | 1 | borrada | no existe en Portix: no hay captura ni mezcla de audio por aplicación |
| 4311 | `PENDIENTE` | Zero-Latency Loopback Monitor Routing | 1 | borrada | no existe en Portix: no hay captura ni mezcla de audio por aplicación |
| 4313 | `PENDIENTE` | Multi-Client Audio Stream Multiplexing and Mixing | 1 | borrada | no existe en Portix: no hay captura ni mezcla de audio por aplicación |
| 4315 | `RESUMEN-DE-EPOCA` | Epoch CCXVII Grand Master: Ring-3 Full Duplex Audio & Gain Mixer Verified | 1 | borrada | resumen de época sin prueba propia |
| 4317 | `PENDIENTE` | Smooth Brightness Transition Curve (0% to 100%) | 1 | borrada | no existe en Portix: no hay control de brillo, sensor de luz ni atenuación por inactividad |
| 4318 | `PENDIENTE` | Ambient Light Sensor Reading and Dynamic Brightness Adjustment | 1 | borrada | no existe en Portix: no hay control de brillo, sensor de luz ni atenuación por inactividad |
| 4319 | `PENDIENTE` | User Inactivity Idle Counter Tracking (Keyboard / Mouse) | 1 | borrada | no existe en Portix: no hay control de brillo, sensor de luz ni atenuación por inactividad |
| 4320 | `PENDIENTE` | Auto-Dimming Power Save State (20% PWM after 5 minutes) | 1 | borrada | no existe en Portix: no hay control de brillo, sensor de luz ni atenuación por inactividad |
| 4321 | `PENDIENTE` | Display Screen Blanking and VESA DPMS Standby Mode | 5 | borrada | no existe en Portix: DPMS y apagado de pantalla (drm_device no los implementa) |
| 4325 | `RESUMEN-DE-EPOCA` | Epoch CCXVIII Grand Master: Display Backlight PWM & Idle Guard Verified | 1 | borrada | resumen de época sin prueba propia |
| 4327 | `PENDIENTE` | CPU Architectural Register Context Snapshot (RAX..R15, RSP, RIP) | 1 | borrada | no existe en Portix: no hay suspensión S3 ni hibernación |
| 4328 | `PENDIENTE` | CR0, CR3 and CR4 Control Register State Preservation | 1 | borrada | no existe en Portix: no hay suspensión S3 ni hibernación |
| 4329 | `PENDIENTE` | MSR FS_BASE, GS_BASE and EFER State Serialization | 1 | borrada | no existe en Portix: no hay suspensión S3 ni hibernación |
| 4330 | `PENDIENTE` | PIC and Local APIC Interrupt Mask State Saving | 1 | borrada | no existe en Portix: no hay suspensión S3 ni hibernación |
| 4331 | `PENDIENTE` | Real Mode Wake-Up Trampoline Vector Setup (0x0020_1000) | 1 | borrada | no existe en Portix: no hay suspensión S3 ni hibernación |
| 4332 | `PENDIENTE` | Low-Power S3 RAM Refresh Auto-Maintenance | 1 | borrada | no existe en Portix: no hay suspensión S3 ni hibernación |
| 4333 | `PENDIENTE` | Wake Event Hardware Trigger (Power Button / Keyboard / RTC) | 1 | borrada | no existe en Portix: no hay suspensión S3 ni hibernación |
| 4334 | `PENDIENTE` | Post-Wake CPU Context Restoration and Execution Resumption | 1 | borrada | no existe en Portix: no hay suspensión S3 ni hibernación |
| 4335 | `RESUMEN-DE-EPOCA` | Epoch CCXIX Grand Master: ACPI S3 Suspend-to-RAM & Wakeup Verified | 1 | borrada | resumen de época sin prueba propia |
| 4337 | `PENDIENTE` | Active Physical RAM Page Compaction and Zero-Page Skip | 1 | borrada | no existe en Portix: no hay suspensión S3 ni hibernación |
| 4338 | `PENDIENTE` | High-Speed Memory Image Compression (LZ4 / Snappy Ratio) | 1 | borrada | no existe en Portix: no hay suspensión S3 ni hibernación |
| 4341 | `PENDIENTE` | System Power Down to S5 after State Serialization | 1 | borrada | no existe en Portix: no hay suspensión S3 ni hibernación |
| 4343 | `PENDIENTE` | Decompression and In-Place Memory Restoration Pipeline | 1 | borrada | no existe en Portix: no hay suspensión S3 ni hibernación |
| 4344 | `PENDIENTE` | Atomic Swap Image Header Invalidation on Successful Resume | 1 | borrada | no existe en Portix: no hay suspensión S3 ni hibernación |
| 4345 | `RESUMEN-DE-EPOCA` | Epoch CCXX Grand Master: ACPI S4 Suspend-to-Disk & Auto-Resume Verified | 1 | borrada | resumen de época sin prueba propia |
| 4347 | `PENDIENTE` | Active Cooling Fan Trigger Threshold (_AC0 = 55 Celsius) | 1 | borrada | no existe en Portix: no hay control térmico ni ventiladores |
| 4348 | `PENDIENTE` | Passive CPU Clock Throttling Threshold (_PSV = 75 Celsius) | 1 | borrada | no existe en Portix: no hay control térmico ni ventiladores |
| 4350 | `PENDIENTE` | PWM Fan Speed Multi-Stage Controller (25% to 100%) | 1 | borrada | no existe en Portix: no hay control térmico ni ventiladores |
| 4351 | `PENDIENTE` | Fan Tachometer RPM Measurement and Stalling Detection | 1 | borrada | no existe en Portix: no hay control térmico ni ventiladores |
| 4354 | `PENDIENTE` | Quiet Mode Acoustic Fan Profile Configuration | 1 | borrada | no existe en Portix: no hay control térmico ni ventiladores |
| 4355 | `RESUMEN-DE-EPOCA` | Epoch CCXXI Grand Master: Active ACPI Thermal Management & PWM Fan Verified | 1 | borrada | resumen de época sin prueba propia |
| 4363 | `PENDIENTE` | VMLAUNCH First Virtual CPU Instruction Execution | 1 | borrada | no existe en Portix: no hay hipervisor (VMX) |
| 4364 | `PENDIENTE` | VMRESUME Re-Entry Loop after Handled VM-Exit | 1 | borrada | no existe en Portix: no hay hipervisor (VMX) |
| 4365 | `RESUMEN-DE-EPOCA` | Epoch CCXXII Grand Master: Intel VMX & AMD SVM Virtualization Verified | 1 | borrada | resumen de época sin prueba propia |
| 4370 | `PENDIENTE` | Extended Page Tables (EPT / NPT) 4-Level Nested Paging Setup | 1 | borrada | no existe en Portix: no hay hipervisor (VMX) |
| 4373 | `PENDIENTE` | I/O Port VM-Exit Interception and Emulation (Port 0x3F8 COM1) | 1 | borrada | no existe en Portix: no hay hipervisor (VMX) |
| 4374 | `PENDIENTE` | Guest Memory Read/Write Isolation without Host Compromise | 1 | borrada | no existe en Portix: no hay hipervisor (VMX) |
| 4375 | `RESUMEN-DE-EPOCA` | Epoch CCXXIII Grand Master: /dev/kvm API & Nested EPT/NPT Paging Verified | 1 | borrada | resumen de época sin prueba propia |
| 4376 | `PENDIENTE` | Kademlia 160-Bit Node Identifier and XOR Distance Metric | 1 | borrada | no existe en Portix: no hay red P2P ni DHT |
| 4377 | `PENDIENTE` | k-Bucket Routing Table Structure and Ping-Store-Find RPCs | 1 | borrada | no existe en Portix: no hay red P2P ni DHT |
| 4378 | `PENDIENTE` | Content Addressable Hash Storage for Package Blobs | 1 | borrada | no existe en Portix: no hay red P2P ni DHT |
| 4379 | `PENDIENTE` | Decentralized Package Discovery without Central Repository | 1 | borrada | no existe en Portix: no hay red P2P ni DHT |
| 4380 | `PENDIENTE` | BitTorrent-Style Parallel Piece Hashing and Swarm Download | 1 | borrada | no existe en Portix: no hay red P2P ni DHT |
| 4381 | `PENDIENTE` | SHA-512 Package Merkle Tree Verification Pipeline | 1 | borrada | no existe en Portix: no hay red P2P ni DHT |
| 4382 | `PENDIENTE` | P2P Bandwidth Throttling and Seeding Ratio Enforcer | 1 | borrada | no existe en Portix: no hay red P2P ni DHT |
| 4383 | `PENDIENTE` | NAT Traversal via STUN / UDP Hole Punching | 1 | borrada | no existe en Portix: no hay red P2P ni DHT |
| 4384 | `PENDIENTE` | Local Peer Discovery (LPD) Multicast Broadcast on LAN | 1 | borrada | no existe en Portix: no hay red P2P ni DHT |
| 4385 | `RESUMEN-DE-EPOCA` | Epoch CCXXIV Grand Master: P2P Package DHT & Decentralized Swarm Verified | 1 | borrada | resumen de época sin prueba propia |
| 4386 | `PENDIENTE` | Lattice-Based Cryptography Polynomial Arithmetic in Ring R_q | 1 | borrada | no existe en Portix: no hay criptografía de retículos |
| 4394 | `PENDIENTE` | Side-Channel Resistant Constant-Time Polynomial Vector Math | 1 | borrada | no existe en Portix: no hay criptografía de retículos |
| 4395 | `RESUMEN-DE-EPOCA` | Epoch CCXXV Grand Master: Post-Quantum ML-KEM & ML-DSA Cryptography Verified | 1 | borrada | resumen de época sin prueba propia |
| 4397 | `PENDIENTE` | HCI Device Inquiry and Remote Device Advertising Discovery | 1 | borrada | no existe en Portix: no hay Bluetooth ni Wi-Fi |
| 4399 | `PENDIENTE` | Service Discovery Protocol (SDP) UUID Query and Attributes | 1 | borrada | no existe en Portix: no hay Bluetooth ni Wi-Fi |
| 4400 | `PENDIENTE` | RFCOMM Serial Emulation Layer for Virtual Terminal COM Ports | 1 | borrada | no existe en Portix: no hay Bluetooth ni Wi-Fi |
| 4401 | `PENDIENTE` | Advanced Audio Distribution Profile (A2DP) Source Setup | 1 | borrada | no existe en Portix: no hay Bluetooth ni Wi-Fi |
| 4402 | `PENDIENTE` | Subband Codec (SBC) High-Quality Audio Encoding Stream | 1 | borrada | no existe en Portix: no hay Bluetooth ni Wi-Fi |
| 4404 | `PENDIENTE` | Secure Simple Pairing (SSP) with Numeric Comparison Auth | 1 | borrada | no existe en Portix: no hay Bluetooth ni Wi-Fi |
| 4405 | `RESUMEN-DE-EPOCA` | Epoch CCXXVI Grand Master: Bluetooth HCI Stack & A2DP Audio Streaming Verified | 1 | borrada | resumen de época sin prueba propia |
| 4407 | `PENDIENTE` | Active Probe Request and Probe Response Exchange Pipeline | 1 | borrada | no existe en Portix: no hay Bluetooth ni Wi-Fi |
| 4408 | `PENDIENTE` | Open and Shared Key Authentication Management Frames | 1 | borrada | no existe en Portix: no hay Bluetooth ni Wi-Fi |
| 4409 | `PENDIENTE` | Association Request and Response State Transitions | 1 | borrada | no existe en Portix: no hay Bluetooth ni Wi-Fi |
| 4410 | `PENDIENTE` | WPA2/WPA3 4-Way Handshake EAPOL-Key Exchange Processing | 1 | borrada | no existe en Portix: no hay Bluetooth ni Wi-Fi |
| 4411 | `PENDIENTE` | Pairwise Master Key (PMK) and Temporal Key (PTK) Derivation | 1 | borrada | no existe en Portix: no hay Bluetooth ni Wi-Fi |
| 4412 | `PENDIENTE` | AES-CCMP 128-Bit Encryption and Packet Decapsulation | 1 | borrada | no existe en Portix: no hay Bluetooth ni Wi-Fi |
| 4413 | `PENDIENTE` | Wi-Fi Roaming and RSSI Threshold Dynamic Re-Association | 1 | borrada | no existe en Portix: no hay Bluetooth ni Wi-Fi |
| 4415 | `RESUMEN-DE-EPOCA` | Epoch CCXXVII Grand Master: Native Wi-Fi 802.11 & WPA2/WPA3 Security Verified | 1 | borrada | resumen de época sin prueba propia |
| 4416 | `PENDIENTE` | Kernel Probe (Kprobe) Breakpoint Instruction Injection (0xCC) | 1 | borrada | no existe en Portix: no hay kprobes, uprobes ni trace_pipe |
| 4417 | `PENDIENTE` | Kprobe Post-Execution Single-Step Trap and Instruction Resume | 1 | borrada | no existe en Portix: no hay kprobes, uprobes ni trace_pipe |
| 4418 | `PENDIENTE` | User Probe (Uprobe) ELF Ring-3 Function Entry Hooking | 1 | borrada | no existe en Portix: no hay kprobes, uprobes ni trace_pipe |
| 4421 | `PENDIENTE` | Zero-Overhead Probe Disabling and Clean Removal | 1 | borrada | no existe en Portix: no hay kprobes, uprobes ni trace_pipe |
| 4423 | `PENDIENTE` | Kernel Call Stack Unwinding without Frame Pointer Corruption | 1 | borrada | título vago: no nombra un comportamiento comprobable |
| 4424 | `PENDIENTE` | Real-Time Event Ring Buffer Streaming to Userspace (/dev/trace_pipe) | 1 | borrada | no existe en Portix: no hay kprobes, uprobes ni trace_pipe |
| 4425 | `RESUMEN-DE-EPOCA` | Epoch CCXXVIII Grand Master: Dynamic eBPF Kprobes & Uprobes Tracing Verified | 1 | borrada | resumen de época sin prueba propia |
| 4428 | `PENDIENTE` | PostScript / PDF Raster Image Processor (RIP) Translation | 1 | borrada | no existe en Portix: no hay sistema de impresión |
| 4429 | `PENDIENTE` | Monochrome and Color Halftone Dithering Matrix Pipeline | 1 | borrada | no existe en Portix: no hay sistema de impresión |
| 4430 | `PENDIENTE` | CUPS Print Spooler Queue Management and Job Prioritization | 1 | borrada | no existe en Portix: no hay sistema de impresión |
| 4433 | `PENDIENTE` | Duplex Page Layout and Collation Reordering Algorithm | 1 | borrada | no existe en Portix: no hay sistema de impresión |
| 4435 | `RESUMEN-DE-EPOCA` | Epoch CCXXIX Grand Master: IPP Printing Spooler & mDNS ZeroConf Verified | 1 | borrada | resumen de época sin prueba propia |
| 4436 | `PENDIENTE` | ZSWAP In-RAM Compressed Cache Pool Allocation | 1 | borrada | no existe en Portix: no hay zswap ni zram |
| 4437 | `PENDIENTE` | High-Speed LZ4 Block Compression (Ratio > 2.5x) | 1 | borrada | no existe en Portix: no hay zswap ni zram |
| 4438 | `PENDIENTE` | ZSTD High-Density Multi-Level Compression Engine | 1 | borrada | no existe en Portix: no hay zswap ni zram |
| 4439 | `PENDIENTE` | ZSWAP Page Lookup B-Tree / Radix Tree Indexing | 1 | borrada | no existe en Portix: no hay zswap ni zram |
| 4440 | `PENDIENTE` | Compressed Pool Eviction Policy (LRU) on Memory Pressure | 1 | borrada | no existe en Portix: no hay zswap ni zram |
| 4441 | `PENDIENTE` | Direct Page Decompression into User Virtual Address Space | 1 | borrada | no existe en Portix: no hay zswap ni zram |
| 4442 | `PENDIENTE` | Writeback Pipeline to Physical Disk Swap on Cache Full | 1 | borrada | no existe en Portix: no hay zswap ni zram |
| 4443 | `PENDIENTE` | ZRAM In-Memory Block Device Abstraction (/dev/zram0) | 1 | borrada | no existe en Portix: no hay zswap ni zram |
| 4444 | `PENDIENTE` | Double Swap Prevention and Dirty Page Eviction Deduplication | 1 | borrada | no existe en Portix: no hay zswap ni zram |
| 4445 | `RESUMEN-DE-EPOCA` | Epoch CCXXX Grand Master: Compressed Memory ZSWAP & ZRAM Engine Verified | 1 | borrada | resumen de época sin prueba propia |
| 4452 | `PENDIENTE` | Activation Functions (ReLU, GELU, Sigmoid) Vector Evaluation | 1 | borrada | no existe en Portix: no hay cómputo de aprendizaje automático ni Vulkan |
| 4454 | `PENDIENTE` | Compute-to-Graphics Pipeline Synchronization (VkEvent Barrier) | 1 | borrada | no existe en Portix: no hay cómputo de aprendizaje automático ni Vulkan |
| 4455 | `RESUMEN-DE-EPOCA` | Epoch CCXXXI Grand Master: Vulkan Compute & Tensor AI Acceleration Verified | 1 | borrada | resumen de época sin prueba propia |
| 4456 | `PENDIENTE` | In-Memory VFS ISO-9660 Primary Volume Descriptor Serialization | 1 | borrada | no existe en Portix: no se genera la ISO dentro del sistema |
| 4457 | `PENDIENTE` | El Torito Dual-Boot Catalog (BIOS MBR + UEFI ESP) Formatting | 1 | borrada | no existe en Portix: no se genera la ISO dentro del sistema |
| 4458 | `PENDIENTE` | Autonomous portix-build Executable Invocation in Ring-3 | 1 | borrada | no existe en Portix: no se genera la ISO dentro del sistema |
| 4459 | `PENDIENTE` | SHA-512 In-Memory Checksum of Built Live ISO Image | 1 | borrada | no existe en Portix: no se genera la ISO dentro del sistema |
| 4460 | `PENDIENTE` | GraphicalBootloader Resolution Query (1024x768 VBE/GOP) | 1 | borrada | título vago: no nombra un comportamiento comprobable |
| 4461 | `PENDIENTE` | Smooth Splash Screen Animation Progress Interpolation | 1 | borrada | no existe en Portix: sin animación de arranque, menú de arranque múltiple ni encadenado |
| 4462 | `PENDIENTE` | Multi-Boot OS Selector Menu Dispatch (Portix Native vs Safe Mode) | 1 | borrada | no existe en Portix: sin animación de arranque, menú de arranque múltiple ni encadenado |
| 4463 | `PENDIENTE` | Windows Boot Manager (bootmgfw.efi) Side-by-Side Coexistence | 1 | borrada | no existe en Portix: sin animación de arranque, menú de arranque múltiple ni encadenado |
| 4464 | `PENDIENTE` | Linux GRUB Chainloading Pointer Handshake | 1 | borrada | no existe en Portix: sin animación de arranque, menú de arranque múltiple ni encadenado |
| 4465 | `RESUMEN-DE-EPOCA` | Epoch CCXXXII Grand Master: Sovereign ISO Build & Graphical Bootloader Verified | 1 | borrada | resumen de época sin prueba propia |
| 4467 | `PENDIENTE` | Platform Configuration Register (PCR) Bank Discovery (SHA-256) | 1 | borrada | no existe en Portix: no hay TPM |
| 4468 | `PENDIENTE` | PCR 0..7 Cumulative Boot Stage Measurement Extension | 1 | borrada | no existe en Portix: no hay TPM |
| 4471 | `PENDIENTE` | Kernel Public Root Key Embedding in Core ELF Image | 1 | borrada | no existe en Portix: los módulos no llevan firma |
| 4472 | `PENDIENTE` | Ed25519 Curve25519 Digital Signature Verification on LKM (.ko) | 1 | borrada | no existe en Portix: los módulos no llevan firma |
| 4473 | `PENDIENTE` | Unsigned Kernel Module Rejection with -EKEYREJECTED | 1 | borrada | no existe en Portix: los módulos no llevan firma |
| 4474 | `PENDIENTE` | Tampered Binary Signature Mismatch Detection and Alert | 1 | borrada | no existe en Portix: los módulos no llevan firma |
| 4475 | `RESUMEN-DE-EPOCA` | Epoch CCXXXIII Grand Master: Hardware TPM 2.0 & Ed25519 Module Signing Verified | 1 | borrada | resumen de época sin prueba propia |
| 4477 | `PENDIENTE` | NTLMv2 Session Authentication and Cryptographic Challenge | 1 | borrada | no existe en Portix: no hay SMB |
| 4479 | `PENDIENTE` | Local Path Sharing and Windows/macOS Interoperability (/home) | 1 | borrada | no existe en Portix: no hay SMB |
| 4482 | `PENDIENTE` | USB HID Joystick/Gamepad 64-Byte Report Parsing Engine | 1 | borrada | no existe en Portix: no hay mandos de juego |
| 4483 | `PENDIENTE` | Dual-Analog Thumbsticks and Pressure-Sensitive Trigger Mapping | 1 | borrada | no existe en Portix: no hay mandos de juego |
| 4484 | `PENDIENTE` | Hat Switch 8-Way Directional Navigation State Synchronization | 1 | borrada | no existe en Portix: no hay mandos de juego |
| 4485 | `RESUMEN-DE-EPOCA` | Epoch CCXXXIV Grand Master: SMB3 CIFS, USB4 Thunderbolt & HID Gamepad Verified | 1 | borrada | resumen de época sin prueba propia |
| 4486 | `PENDIENTE` | Parallel PCI Bus Asynchronous Device Probing | 1 | borrada | título vago: no nombra un comportamiento comprobable |
| 4487 | `PENDIENTE` | ATA / AHCI Storage Read Ahead Buffer Pre-Caching | 1 | borrada | título vago: no nombra un comportamiento comprobable |
| 4488 | `PENDIENTE` | Legacy Delay Bypass and Optimized Timer Calibration Loop | 1 | borrada | título vago: no nombra un comportamiento comprobable |
| 4489 | `PENDIENTE` | Sub-Second Cold-Boot Execution Metric Validation (< 1000 ms) | 1 | borrada | título vago: no nombra un comportamiento comprobable |
| 4490 | `PENDIENTE` | DeploymentProfile Switcher (Server, Desktop, EmbeddedIot) | 1 | borrada | no existe en Portix: no hay perfiles de despliegue |
| 4491 | `PENDIENTE` | Portix Server Headless Optimization (< 48 MB RAM Quota) | 1 | borrada | no existe en Portix: no hay perfiles de despliegue |
| 4493 | `PENDIENTE` | Portix Embedded Ultra-Low Footprint Mode (< 24 MB RAM) | 1 | borrada | no existe en Portix: no hay perfiles de despliegue |
| 4494 | `PENDIENTE` | Dynamic Memory Cap Enforcement and CFS Batch Tuning | 1 | borrada | no existe en Portix: no hay perfiles de despliegue |
| 4495 | `RESUMEN-DE-EPOCA` | Epoch CCXXXV Grand Master: Sub-Second Cold-Boot & Sovereign Deployment Profiles Verified | 1 | borrada | resumen de época sin prueba propia |
| 4496 | `PENDIENTE` | i18n Engine String Lookup O(1) in no_std | 1 | borrada | no existe en Portix: no hay internacionalización |
| 4497 | `PENDIENTE` | English en-US Translation Catalog Mapping | 1 | borrada | no existe en Portix: no hay internacionalización |
| 4498 | `PENDIENTE` | Spanish es-ES Translation Catalog Mapping | 1 | borrada | no existe en Portix: no hay internacionalización |
| 4499 | `PENDIENTE` | Dynamic Language Hot-Switching | 1 | borrada | no existe en Portix: no hay internacionalización |
| 4500 | `PENDIENTE` | Fallback to Default Translation on Missing Keys | 1 | borrada | no existe en Portix: no hay internacionalización |
| 4501 | `PENDIENTE` | System Status Message Internationalization | 1 | borrada | no existe en Portix: no hay internacionalización |
| 4502 | `PENDIENTE` | Shell and Terminal Error Message Translation | 1 | borrada | no existe en Portix: no hay internacionalización |
| 4503 | `PENDIENTE` | Desktop GUI Window Title Localization | 1 | borrada | no existe en Portix: no hay internacionalización |
| 4504 | `PENDIENTE` | Number and Date Format Localization Spec | 1 | borrada | no existe en Portix: no hay internacionalización |
| 4505 | `RESUMEN-DE-EPOCA` | Epoch CCXXXVI Grand Master: Sovereign Multi-Language i18n Engine | 1 | borrada | resumen de época sin prueba propia |
| 4506 | `PENDIENTE` | A11y High-Contrast Monochromatic Rendering Palette | 1 | borrada | no existe en Portix: no hay funciones de accesibilidad |
| 4507 | `PENDIENTE` | Dynamic Font Scaling Factor (100% to 200%) | 1 | borrada | no existe en Portix: no hay funciones de accesibilidad |
| 4509 | `PENDIENTE` | StickyKeys and Modifier Latching Emulation | 1 | borrada | no existe en Portix: no hay funciones de accesibilidad |
| 4511 | `PENDIENTE` | Audio Cue Generation for Window Management Events | 1 | borrada | no existe en Portix: no hay funciones de accesibilidad |
| 4512 | `PENDIENTE` | Inverted Color LUT for Night and Photophobia Modes | 1 | borrada | no existe en Portix: no hay funciones de accesibilidad |
| 4513 | `PENDIENTE` | Keyboard-Only Desktop Navigation Shortcuts | 1 | borrada | no existe en Portix: no hay funciones de accesibilidad |
| 4514 | `PENDIENTE` | WCAG 2.1 AAA Accessibility Conformance Check | 1 | borrada | no existe en Portix: no hay funciones de accesibilidad |
| 4515 | `RESUMEN-DE-EPOCA` | Epoch CCXXXVII Grand Master: Universal Accessibility and TTS Speech Subsystem | 1 | borrada | resumen de época sin prueba propia |
| 4517 | `PENDIENTE` | Windows Profile Discovery (/Users/*) | 1 | borrada | no existe en Portix: no hay migración de perfiles |
| 4518 | `PENDIENTE` | Linux Profile Discovery (/home/*) | 1 | borrada | no existe en Portix: no hay migración de perfiles |
| 4519 | `PENDIENTE` | Non-Destructive User Data Ingestion to /home/user | 1 | borrada | no existe en Portix: no hay migración de perfiles |
| 4520 | `PENDIENTE` | SSH Key Pair and Known Hosts Extraction (~/.ssh) | 1 | borrada | no existe en Portix: no hay migración de perfiles |
| 4521 | `PENDIENTE` | Browser Bookmarks and History Import | 1 | borrada | no existe en Portix: no hay migración de perfiles |
| 4522 | `PENDIENTE` | Network Profile and WPA Passphrase Migration | 1 | borrada | no existe en Portix: no hay migración de perfiles |
| 4523 | `PENDIENTE` | Cryptographic SHA-256 Verification of Migrated Files | 1 | borrada | no existe en Portix: no hay migración de perfiles |
| 4524 | `PENDIENTE` | Migration Rollback and Transaction Journaling | 1 | borrada | no existe en Portix: no hay migración de perfiles |
| 4525 | `RESUMEN-DE-EPOCA` | Epoch CCXXXVIII Grand Master: Seamless OS Profile Migration Pipeline | 1 | borrada | resumen de época sin prueba propia |
| 4526 | `PENDIENTE` | Strict Opt-In Privacy Gate Enforcement (opt_in = false default) | 1 | borrada | no existe en Portix: no hay telemetría |
| 4527 | `PENDIENTE` | Pseudonymous Cryptographic Session ID Generation | 1 | borrada | no existe en Portix: no hay telemetría |
| 4528 | `PENDIENTE` | Zero Personally Identifiable Information (Zero PII) Guarantee | 1 | borrada | no existe en Portix: no hay telemetría |
| 4529 | `PENDIENTE` | Transparent Local Health Audit Log (/var/log/telemetry.log) | 1 | borrada | no existe en Portix: no hay telemetría |
| 4530 | `PENDIENTE` | CPU Performance Governor: PowerSave Mode (800 MHz, 50 Hz CFS) | 1 | borrada | no existe en Portix: no hay perfiles de energía, adaptador de CA ni gobernador de frecuencia |
| 4531 | `PENDIENTE` | CPU Performance Governor: Balanced Mode (2.4 GHz, 100 Hz CFS) | 1 | borrada | no existe en Portix: no hay perfiles de energía, adaptador de CA ni gobernador de frecuencia |
| 4532 | `PENDIENTE` | CPU Performance Governor: UltraPerformance Turbo (4.8 GHz, 250 Hz CFS) | 1 | borrada | no existe en Portix: no hay perfiles de energía, adaptador de CA ni gobernador de frecuencia |
| 4533 | `PENDIENTE` | Dynamic Frequency Voltage Scaling (DVFS) Emulation | 1 | borrada | no existe en Portix: no hay perfiles de energía, adaptador de CA ni gobernador de frecuencia |
| 4534 | `PENDIENTE` | Sub-Millisecond Task Dispatch Latency in Ultra Mode | 1 | borrada | no existe en Portix: no hay perfiles de energía, adaptador de CA ni gobernador de frecuencia |
| 4535 | `RESUMEN-DE-EPOCA` | Epoch CCXXXIX Grand Master: Ethical Local Telemetry and Dynamic Performance Governor | 1 | borrada | resumen de época sin prueba propia |
| 4536 | `PENDIENTE` | Deterministic Bit-by-Bit Compilation Hash Verification | 1 | borrada | título vago: no nombra un comportamiento comprobable |
| 4537 | `PENDIENTE` | Official Release Image SHA-512 Master Checksum Validation | 1 | borrada | título vago: no nombra un comportamiento comprobable |
| 4538 | `PENDIENTE` | Kernel Long-Term Support (LTS) ABI Freeze Seal | 1 | borrada | título vago: no nombra un comportamiento comprobable |
| 4539 | `PENDIENTE` | 360 Stable POSIX Syscalls Immutability Contract | 1 | borrada | título vago: no nombra un comportamiento comprobable |
| 4540 | `PENDIENTE` | Ring-3 Backward Compatibility Guarantee across Generations | 1 | borrada | título vago: no nombra un comportamiento comprobable |
| 4541 | `PENDIENTE` | Enterprise Deployment Readiness Checklist (Server/Cloud/Desktop) | 1 | borrada | título vago: no nombra un comportamiento comprobable |
| 4542 | `PENDIENTE` | Self-Hosting Pipeline Full Re-Validation in Pure Rust | 1 | borrada | título vago: no nombra un comportamiento comprobable |
| 4543 | `PENDIENTE` | Zero-Panic Microkernel and Safe Driver Boundary Assertion | 1 | borrada | título vago: no nombra un comportamiento comprobable |
| 4544 | `PENDIENTE` | Portix OS v1.0.0 Genesis Official Release Verification | 1 | borrada | título vago: no nombra un comportamiento comprobable |
| 4545 | `RESUMEN-DE-EPOCA` | Epoch CCXL Grand Master: 500-Phase Mastery & Portix OS v1.0.0 Genesis Achieved | 1 | borrada | resumen de época sin prueba propia |
| 4550 | `PENDIENTE` | Zero-Allocation Context Switch Path (O(1) Deterministic) | 1 | borrada | título vago: no nombra un comportamiento comprobable |
| 4551 | `PENDIENTE` | Per-CPU Lockless Slab Pool Cache Line Isolation | 1 | borrada | título vago: no nombra un comportamiento comprobable |
| 4552 | `PENDIENTE` | 64-Byte Cache Line Alignment (Anti-False Sharing) | 1 | borrada | título vago: no nombra un comportamiento comprobable |
| 4553 | `PENDIENTE` | Microarchitectural Hardware Prefetch (prefetcht0/nta) | 1 | borrada | título vago: no nombra un comportamiento comprobable |
| 4555 | `RESUMEN-DE-EPOCA` | Epoch CCXLI Grand Master: Non-Temporal Memory Streaming (movntdq) | 1 | borrada | resumen de época sin prueba propia |
| 4557 | `PENDIENTE` | Dynamic Display Modes Enumeration (1080p@144Hz & 4K@120Hz) | 1 | borrada | no existe en Portix: sin modos múltiples, modesetting atómico, multimonitor, LUT de gamma, GEM/TTM ni framework de UI reactiva |
| 4559 | `PENDIENTE` | Atomic Modesetting Commit Property Transaction | 1 | borrada | no existe en Portix: sin modos múltiples, modesetting atómico, multimonitor, LUT de gamma, GEM/TTM ni framework de UI reactiva |
| 4561 | `PENDIENTE` | CRTC VBlank Counter and Vertical Blank Synchronization | 5 | borrada | no existe en Portix: contador de VBlank (no hay interrupción vblank: el evento de page flip sale sin ella) |
| 4562 | `PENDIENTE` | Direct Scanout Pipeline for Fullscreen Workloads | 1 | borrada | no existe en Portix: sin modos múltiples, modesetting atómico, multimonitor, LUT de gamma, GEM/TTM ni framework de UI reactiva |
| 4563 | `PENDIENTE` | Multimonitor Display Matrix Coordinate Translation | 1 | borrada | no existe en Portix: sin modos múltiples, modesetting atómico, multimonitor, LUT de gamma, GEM/TTM ni framework de UI reactiva |
| 4564 | `PENDIENTE` | Gamma 256-Entry LUT Hardware Correction Curve | 1 | borrada | no existe en Portix: sin modos múltiples, modesetting atómico, multimonitor, LUT de gamma, GEM/TTM ni framework de UI reactiva |
| 4565 | `RESUMEN-DE-EPOCA` | Epoch CCXLII Grand Master: Sub-Millisecond Display Mode Switching | 1 | borrada | resumen de época sin prueba propia |
| 4566 | `PENDIENTE` | GEM Buffer Object (BO) Allocation in Dedicated VRAM | 1 | borrada | no existe en Portix: sin modos múltiples, modesetting atómico, multimonitor, LUT de gamma, GEM/TTM ni framework de UI reactiva |
| 4567 | `PENDIENTE` | TTM Dynamic Migration between VRAM and GTT Memory Domains | 1 | borrada | no existe en Portix: sin modos múltiples, modesetting atómico, multimonitor, LUT de gamma, GEM/TTM ni framework de UI reactiva |
| 4568 | `PENDIENTE` | Pinned Buffer Protection against Eviction Throttling | 1 | borrada | no existe en Portix: sin modos múltiples, modesetting atómico, multimonitor, LUT de gamma, GEM/TTM ni framework de UI reactiva |
| 4571 | `PENDIENTE` | Ring Head/Tail Pointer Synchronization and Flushes | 1 | borrada | no existe en Portix: sin modos múltiples, modesetting atómico, multimonitor, LUT de gamma, GEM/TTM ni framework de UI reactiva |
| 4572 | `PENDIENTE` | Hardware Sync Fence Creation and TSC Timestamping | 1 | borrada | no existe en Portix: sin modos múltiples, modesetting atómico, multimonitor, LUT de gamma, GEM/TTM ni framework de UI reactiva |
| 4574 | `PENDIENTE` | VRAM Allocation Tracking and Memory Limit Enforcement | 1 | borrada | no existe en Portix: sin modos múltiples, modesetting atómico, multimonitor, LUT de gamma, GEM/TTM ni framework de UI reactiva |
| 4575 | `RESUMEN-DE-EPOCA` | Epoch CCXLIII Grand Master: Zero-Copy GPU Buffer Sharing | 1 | borrada | resumen de época sin prueba propia |
| 4576 | `PENDIENTE` | Reactive Component Lifecycle and Virtual Render Tree | 1 | borrada | no existe en Portix: sin modos múltiples, modesetting atómico, multimonitor, LUT de gamma, GEM/TTM ni framework de UI reactiva |
| 4577 | `PENDIENTE` | Dynamic Dark / Light / OLED Theme Hot-Switching | 1 | borrada | no existe en Portix: sin temas, colores de acento, desenfoque ni fuentes vectoriales |
| 4578 | `PENDIENTE` | Accent Color Palette Calibration (BlueNeon/Emerald/Violet) | 1 | borrada | no existe en Portix: sin temas, colores de acento, desenfoque ni fuentes vectoriales |
| 4579 | `PENDIENTE` | Acrylic Blur Radius and Modern Rounded Corners (10px) | 1 | borrada | no existe en Portix: sin temas, colores de acento, desenfoque ni fuentes vectoriales |
| 4580 | `PENDIENTE` | Vector Font Subpixel Glyphs Rendering Smoothness | 1 | borrada | no existe en Portix: sin temas, colores de acento, desenfoque ni fuentes vectoriales |
| 4581 | `PENDIENTE` | High-Contrast Theme for Accessibility Compliance | 1 | borrada | no existe en Portix: sin temas, colores de acento, desenfoque ni fuentes vectoriales |
| 4582 | `PENDIENTE` | Multi-Window Z-Ordering and Focus Elevation Tracking | 6 | borrada | la lógica existe en `portix-wm`, pero no tiene un punto de entrada que `test_posix` pueda llamar; T-111, que reescribe esa parte, trae sus pruebas en el anfitrión (anotado en el ticket) |
| 4583 | `PENDIENTE` | Damage Tracking and Partial Dirty Rectangles Redraw | 6 | borrada | `portix-wm` no lleva cuenta de rectángulos dañados: repinta entero |
| 4585 | `RESUMEN-DE-EPOCA` | Epoch CCXLIV Grand Master: Color Space Mapping (sRGB to Linear) | 1 | borrada | resumen de época sin prueba propia |
| 4586 | `PENDIENTE` | Trackpad Two-Finger Inertial Scroll Physics | 1 | borrada | no existe en Portix: no hay gestos de trackpad |
| 4587 | `PENDIENTE` | Pinch-to-Zoom Centroid and Scale Factor Calculation | 1 | borrada | no existe en Portix: no hay gestos de trackpad |
| 4588 | `PENDIENTE` | Three-Finger Swipe Virtual Desktop Navigation | 1 | borrada | no existe en Portix: no hay gestos de trackpad |
| 4589 | `PENDIENTE` | Four-Finger Swipe Mission Control Windows Overview | 1 | borrada | no existe en Portix: no hay gestos de trackpad |
| 4590 | `PENDIENTE` | Palm Rejection Contact Area and Pressure Thresholding | 1 | borrada | no existe en Portix: no hay gestos de trackpad |
| 4591 | `PENDIENTE` | Portix-Bar Modular Workspace and Status Pager Dispatch | 1 | borrada | no existe en Portix: no hay Portix-Bar, Portix-Runner ni Portix-Files |
| 4593 | `PENDIENTE` | Portix-Runner Spotlight Fuzzy Search Indexing | 1 | borrada | no existe en Portix: no hay Portix-Bar, Portix-Runner ni Portix-Files |
| 4594 | `PENDIENTE` | Real-time Inline Mathematical Expression Evaluation | 1 | borrada | no existe en Portix: no hay Portix-Bar, Portix-Runner ni Portix-Files |
| 4595 | `RESUMEN-DE-EPOCA` | Epoch CCXLV Desktop Shell Achieved | 1 | borrada | resumen de época sin prueba propia |
| 4596 | `PENDIENTE` | Portix-Files VFS Directory Traversal (Grid & List View) | 1 | borrada | no existe en Portix: no hay Portix-Bar, Portix-Runner ni Portix-Files |
| 4597 | `PENDIENTE` | Quick Access Bookmarks (Documents, Downloads, Code, USB) | 1 | borrada | no existe en Portix: no hay Portix-Bar, Portix-Runner ni Portix-Files |
| 4598 | `PENDIENTE` | Multi-Tab File Manager Isolation and Tab Reordering | 1 | borrada | no existe en Portix: no hay Portix-Bar, Portix-Runner ni Portix-Files |
| 4599 | `PENDIENTE` | Quick Look Preview Rendering (Spacebar Invocation) | 1 | borrada | no existe en Portix: no hay Portix-Bar, Portix-Runner ni Portix-Files |
| 4600 | `PENDIENTE` | Asynchronous File Copy Pipeline with Progress Tracking | 1 | borrada | no existe en Portix: no hay Portix-Bar, Portix-Runner ni Portix-Files |
| 4602 | `PENDIENTE` | Typographic Ligatures Parsing (=>, !=, ->) | 1 | borrada | no existe en Portix: la terminal no tiene ligaduras, paneles divididos ni color de 24 bits |
| 4603 | `PENDIENTE` | Split Pane Matrix (Horizontal/Vertical Multiplexing) | 1 | borrada | no existe en Portix: la terminal no tiene ligaduras, paneles divididos ni color de 24 bits |
| 4604 | `PENDIENTE` | ANSI TrueColor 24-Bit RGB Stream Decoding | 1 | borrada | no existe en Portix: la terminal no tiene ligaduras, paneles divididos ni color de 24 bits |
| 4605 | `RESUMEN-DE-EPOCA` | Epoch CCXLVI Grand Master: Portix-Files & Term Productivity Suite | 1 | borrada | resumen de época sin prueba propia |
| 4606 | `PENDIENTE` | Real-time 60 FPS Multi-Core CPU Vector History | 1 | borrada | no existe en Portix: no hay monitor gráfico de CPU |
| 4610 | `PENDIENTE` | Process Signal Dispatch and Termination (Kill) | 3 | borrada | ya la cubre TEST 21, 4993 y 4995 (kill y SIGKILL terminan al proceso) |
| 4611 | `PENDIENTE` | Dynamic Theme Switching (Dark, Light, OLED Black) | 1 | borrada | no existe en Portix: sin temas, colores de acento, desenfoque ni fuentes vectoriales |
| 4612 | `PENDIENTE` | Accent Color Palette Hot-Reloading | 1 | borrada | no existe en Portix: sin temas, colores de acento, desenfoque ni fuentes vectoriales |
| 4613 | `PENDIENTE` | Display Resolution and Refresh Rate Switcher (60-240Hz) | 1 | borrada | no existe en Portix: sin cambio de modo, multimonitor, HDR ni LUT de gamma |
| 4614 | `PENDIENTE` | Trackpad Natural Scrolling and Tap-to-Click Calibration | 1 | borrada | no existe en Portix: no hay gestos de trackpad |
| 4615 | `RESUMEN-DE-EPOCA` | Epoch CCXLVII Grand Master: Portix-Monitor & Settings Control Center | 1 | borrada | resumen de época sin prueba propia |
| 4617 | `PENDIENTE` | HTTP/2 HPACK Header Compression and Stream Demux | 1 | borrada | no existe en Portix: no hay HTTP/2, QUIC ni AES-GCM |
| 4618 | `PENDIENTE` | HTTP/3 QUIC UDP 0-RTT Connection Establishment | 1 | borrada | no existe en Portix: no hay HTTP/2, QUIC ni AES-GCM |
| 4619 | `PENDIENTE` | TLS 1.3 High-Throughput Cipher Stream (AES-256-GCM) | 1 | borrada | no existe en Portix: no hay HTTP/2, QUIC ni AES-GCM |
| 4620 | `PENDIENTE` | VA-API Hardware Video Decoding Session Initialization | 1 | borrada | no existe en Portix: no hay decodificación de vídeo por hardware ni motor web Chromium |
| 4624 | `PENDIENTE` | Sub-Millisecond Frame Latency (<0.5ms) Zero Dropped Frames | 1 | borrada | título vago: no nombra un comportamiento comprobable |
| 4625 | `RESUMEN-DE-EPOCA` | Epoch CCXLVIII Grand Master: Web Acelerado & VA-API 4K/8K Engine | 1 | borrada | resumen de época sin prueba propia |
| 4626 | `PENDIENTE` | Modern Standby S0ix Low Power Idle State Transition | 1 | borrada | no existe en Portix: no hay Modern Standby S0ix |
| 4628 | `PENDIENTE` | Fast Resume from S0ix (<150ms) without State Loss | 1 | borrada | no existe en Portix: no hay Modern Standby S0ix |
| 4629 | `PENDIENTE` | Fn Key Screen Brightness PWM Dimming (Flicker-Free 24kHz) | 1 | borrada | no existe en Portix: sin teclas Fn, control de brillo, ventiladores ni ajustes de potencia o memoria |
| 4630 | `PENDIENTE` | Fn Key Audio Volume Adjustment with Logarithmic dB Curve | 1 | borrada | no existe en Portix: sin teclas Fn, control de brillo, ventiladores ni ajustes de potencia o memoria |
| 4631 | `PENDIENTE` | Fn Key External Display Mirror and Extend Switcher | 1 | borrada | no existe en Portix: sin cambio de modo, multimonitor, HDR ni LUT de gamma |
| 4632 | `PENDIENTE` | Silent 0 dB Fan Stop Profile Below 50C | 1 | borrada | no existe en Portix: sin teclas Fn, control de brillo, ventiladores ni ajustes de potencia o memoria |
| 4633 | `PENDIENTE` | Active Hardware PWM Fan Curve Hysteresis Response | 1 | borrada | no existe en Portix: sin teclas Fn, control de brillo, ventiladores ni ajustes de potencia o memoria |
| 4635 | `RESUMEN-DE-EPOCA` | Epoch CCXLIX Grand Master: Laptop Power Perfection & Modern Standby | 1 | borrada | resumen de época sin prueba propia |
| 4641 | `PENDIENTE` | Flatpak Sandbox Landlock Filesystem Access Restriction | 1 | borrada | no existe en Portix: no hay Flatpak ni xdg-desktop-portal |
| 4643 | `PENDIENTE` | xdg-desktop-portal Native Permission Mediation | 1 | borrada | no existe en Portix: no hay Flatpak ni xdg-desktop-portal |
| 4644 | `PENDIENTE` | Flathub 1-Click Application Bundle Ingestion (Spotify, Discord, VS Code, OBS) | 1 | borrada | no existe en Portix: no hay Flatpak ni xdg-desktop-portal |
| 4645 | `RESUMEN-DE-EPOCA` | Epoch CCL Grand Master: 250 Epochs Milestone - Desktop Suite, Web, Laptop & OCI Achieved | 1 | borrada | resumen de época sin prueba propia |
| 4646 | `PENDIENTE` | Asynchronous Multi-Monitor Pipeline without Vertical Tearing | 1 | borrada | no existe en Portix: sin cambio de modo, multimonitor, HDR ni LUT de gamma |
| 4647 | `PENDIENTE` | Independent Per-Display Fractional Scaling (100% to 200%) | 1 | borrada | no existe en Portix: sin cambio de modo, multimonitor, HDR ni LUT de gamma |
| 4648 | `PENDIENTE` | Mixed Refresh Rates Synchronization (4K@144Hz + 1080p@60Hz) | 1 | borrada | no existe en Portix: sin cambio de modo, multimonitor, HDR ni LUT de gamma |
| 4650 | `PENDIENTE` | Direct Scanout Compositor Bypass for Fullscreen Workloads | 1 | borrada | no existe en Portix: sin cambio de modo, multimonitor, HDR ni LUT de gamma |
| 4652 | `PENDIENTE` | Display Mirror, Extend and Span Matrix Modes | 1 | borrada | no existe en Portix: sin cambio de modo, multimonitor, HDR ni LUT de gamma |
| 4653 | `PENDIENTE` | High-Frequency CRTC VBlank Interrupt Demultiplexing | 1 | borrada | no existe en Portix: sin cambio de modo, multimonitor, HDR ni LUT de gamma |
| 4654 | `PENDIENTE` | Sub-Millisecond Display Hotplug Event Processing | 1 | borrada | no existe en Portix: sin cambio de modo, multimonitor, HDR ni LUT de gamma |
| 4655 | `RESUMEN-DE-EPOCA` | Epoch CCLI Grand Master: Extreme Graphics & Multimonitor Synchronization | 1 | borrada | resumen de época sin prueba propia |
| 4657 | `PENDIENTE` | SMPTE ST 2084 Perceptual Quantizer (PQ) Curve Mapping | 1 | borrada | no existe en Portix: sin cambio de modo, multimonitor, HDR ni LUT de gamma |
| 4658 | `PENDIENTE` | Wide Color Gamut BT.2020 and DCI-P3 Matrix Calibration | 1 | borrada | no existe en Portix: sin cambio de modo, multimonitor, HDR ni LUT de gamma |
| 4659 | `PENDIENTE` | Hardware 12-Bit LUT Gamma Correction Curve Programming | 1 | borrada | no existe en Portix: sin cambio de modo, multimonitor, HDR ni LUT de gamma |
| 4660 | `PENDIENTE` | Portix-GameMode Intelligent P-Core / E-Core Scheduling | 1 | borrada | no existe en Portix: no hay GameMode ni DualSense |
| 4662 | `PENDIENTE` | DualSense Adaptive Triggers Pressure Curve Resistance | 1 | borrada | no existe en Portix: no hay GameMode ni DualSense |
| 4665 | `RESUMEN-DE-EPOCA` | Epoch CCLII Grand Master: HDR10 Wide Gamut & Pro Gaming Controllers | 1 | borrada | resumen de época sin prueba propia |
| 4666 | `PENDIENTE` | NTFS MFT Record Parsing and Transactional Journaling | 1 | borrada | no existe en Portix: no hay NTFS, exFAT ni TexFAT |
| 4667 | `PENDIENTE` | Windows Security ACL Mapping to Native POSIX Permissions | 1 | borrada | no existe en Portix: no hay NTFS, exFAT ni TexFAT |
| 4668 | `PENDIENTE` | exFAT Large File (>4GB) Allocation and Directory Hash Trees | 1 | borrada | no existe en Portix: no hay NTFS, exFAT ni TexFAT |
| 4669 | `PENDIENTE` | TexFAT Transactional Safe Commit against Abrupt Power Loss | 1 | borrada | no existe en Portix: no hay NTFS, exFAT ni TexFAT |
| 4672 | `PENDIENTE` | USB-PD (Power Delivery) 100W Contract Negotiation | 1 | borrada | no existe en Portix: no hay USB-PD |
| 4675 | `RESUMEN-DE-EPOCA` | Epoch CCLIII Grand Master: NTFS/exFAT & Thunderbolt 4 Peripherals | 1 | borrada | resumen de época sin prueba propia |
| 4676 | `PENDIENTE` | Immutable Root Filesystem Read-Only Enforcement | 1 | borrada | no existe en Portix: sin raíz inmutable, verificación criptográfica de slots, dm-verity, overlay ni restablecimiento |
| 4677 | `PENDIENTE` | Dual A/B System Slots Cryptographic SHA-512 Verification | 1 | borrada | no existe en Portix: sin raíz inmutable, verificación criptográfica de slots, dm-verity, overlay ni restablecimiento |
| 4678 | `PENDIENTE` | Automatic 1-Second Rollback on Boot Healthcheck Failure | 1 | borrada | no existe en Portix: sin raíz inmutable, verificación criptográfica de slots, dm-verity, overlay ni restablecimiento |
| 4679 | `PENDIENTE` | Seamless Background Staging Slot Update Installation | 1 | borrada | no existe en Portix: sin raíz inmutable, verificación criptográfica de slots, dm-verity, overlay ni restablecimiento |
| 4680 | `PENDIENTE` | Sub-15ms CoW Snapshot Creation (Portix-Snapshots) | 1 | borrada | no existe en Portix: no hay sistema de ficheros CoW con instantáneas |
| 4681 | `PENDIENTE` | Pre-Update and User-Manual Snapshot Metadata Indexing | 1 | borrada | no existe en Portix: no hay sistema de ficheros CoW con instantáneas |
| 4682 | `PENDIENTE` | 1-Click System Reversion to Previous Snapshot Point | 1 | borrada | no existe en Portix: no hay sistema de ficheros CoW con instantáneas |
| 4683 | `PENDIENTE` | File Version History Traversal and Point-in-Time Recovery | 1 | borrada | no existe en Portix: no hay sistema de ficheros CoW con instantáneas |
| 4684 | `PENDIENTE` | Zero-Downtime Live RootFS Atomic Slot Switching | 1 | borrada | no existe en Portix: sin raíz inmutable, verificación criptográfica de slots, dm-verity, overlay ni restablecimiento |
| 4685 | `RESUMEN-DE-EPOCA` | Epoch CCLIV Grand Master: Immutable A/B System & Millisecond CoW Snapshots | 1 | borrada | resumen de época sin prueba propia |
| 4688 | `PENDIENTE` | Tampered Firmware PCR Mismatch Boot Lock & Passphrase Gate | 1 | borrada | no existe en Portix: sin TPM, telemetría, auditoría de sockets, cortafuegos ni permisos por aplicación |
| 4689 | `PENDIENTE` | Strict Zero Forced Telemetry Policy (100% Anonymous Opt-In) | 1 | borrada | no existe en Portix: sin TPM, telemetría, auditoría de sockets, cortafuegos ni permisos por aplicación |
| 4690 | `PENDIENTE` | Local Outgoing Network Socket Audit Ring Buffer | 1 | borrada | no existe en Portix: sin TPM, telemetría, auditoría de sockets, cortafuegos ni permisos por aplicación |
| 4691 | `PENDIENTE` | Interactive Real-Time Application Network Firewall Rules | 1 | borrada | no existe en Portix: sin TPM, telemetría, auditoría de sockets, cortafuegos ni permisos por aplicación |
| 4694 | `PENDIENTE` | Per-Application Granular Hardware Permission Revocation | 1 | borrada | no existe en Portix: sin TPM, telemetría, auditoría de sockets, cortafuegos ni permisos por aplicación |
| 4695 | `RESUMEN-DE-EPOCA` | Epoch CCLV Grand Master: Enterprise Security, TPM 2.0 & Absolute Privacy Achieved | 1 | borrada | resumen de época sin prueba propia |
| 4696 | `PENDIENTE` | Multi-Toolchain Environment Isolation (Rust, Python, Go, C/C++) | 1 | borrada | no existe en Portix: sin cadenas de herramientas Go/Node/Clang/mold, LSP ni DWARF5 en pvi |
| 4697 | `PENDIENTE` | Rust Incremental Compilation Cache & rust-lld Linker Integration | 1 | borrada | no existe en Portix: sin cadenas de herramientas Go/Node/Clang/mold, LSP ni DWARF5 en pvi |
| 4698 | `PENDIENTE` | Python 3 Granular GIL Execution & Bytecode PyCache Verification | 1 | borrada | no existe en Portix: sin cadenas de herramientas Go/Node/Clang/mold, LSP ni DWARF5 en pvi |
| 4699 | `PENDIENTE` | Clang/GCC Mold Linker Acceleration & ThinLTO Object Optimization | 1 | borrada | no existe en Portix: sin cadenas de herramientas Go/Node/Clang/mold, LSP ni DWARF5 en pvi |
| 4700 | `PENDIENTE` | Go Runtime Goroutines M:N Kernel CFS Threads Scheduling | 1 | borrada | no existe en Portix: sin cadenas de herramientas Go/Node/Clang/mold, LSP ni DWARF5 en pvi |
| 4701 | `PENDIENTE` | Language Server Protocol (LSP) JSON-RPC 2.0 In-Memory Engine | 1 | borrada | no existe en Portix: sin cadenas de herramientas Go/Node/Clang/mold, LSP ni DWARF5 en pvi |
| 4702 | `PENDIENTE` | Real-time Code Completion Response Under 8 Milliseconds | 1 | borrada | no existe en Portix: sin cadenas de herramientas Go/Node/Clang/mold, LSP ni DWARF5 en pvi |
| 4703 | `PENDIENTE` | Background Static Code Diagnostics & Semantic Token Parsing | 1 | borrada | no existe en Portix: sin cadenas de herramientas Go/Node/Clang/mold, LSP ni DWARF5 en pvi |
| 4704 | `PENDIENTE` | DWARF5 Debugging Symbol Tables Parsing in Native pvi Editor | 1 | borrada | no existe en Portix: sin cadenas de herramientas Go/Node/Clang/mold, LSP ni DWARF5 en pvi |
| 4705 | `RESUMEN-DE-EPOCA` | Epoch CCLVI Grand Master: Professional Developer Platform Achieved | 1 | borrada | resumen de época sin prueba propia |
| 4707 | `PENDIENTE` | Microservices Rapid Cold-Start (PostgreSQL & Redis in <20ms) | 1 | borrada | no existe en Portix: no hay contenedores de microservicios ni veth |
| 4708 | `PENDIENTE` | Virtual Ethernet Pair (veth) Automated Port Forwarding (5432, 6379) | 1 | borrada | no existe en Portix: no hay contenedores de microservicios ni veth |
| 4711 | `PENDIENTE` | Microservice Healthcheck Probe and Automatic Service Restart | 1 | borrada | no existe en Portix: no hay contenedores de microservicios ni veth |
| 4713 | `PENDIENTE` | Host Volume Bind-Mount Direct Zero-Copy Pass-Through | 1 | borrada | no existe en Portix: no hay contenedores de microservicios ni veth |
| 4715 | `RESUMEN-DE-EPOCA` | Epoch CCLVII Grand Master: pbox Microservices Container Runtime | 1 | borrada | resumen de época sin prueba propia |
| 4717 | `PENDIENTE` | Independent TrueColor 24-Bit ANSI Virtual Buffers Rendering | 1 | borrada | no existe en Portix: la terminal no tiene ligaduras, paneles divididos ni color de 24 bits |
| 4719 | `PENDIENTE` | OOBE Welcome Wizard: Region, Keyboard and Language Localization | 1 | borrada | no existe en Portix: no hay asistente de primer arranque (OOBE) |
| 4720 | `PENDIENTE` | OOBE Smooth User Setup and Zero-Telemetry Explicit Opt-In Gate | 1 | borrada | no existe en Portix: no hay asistente de primer arranque (OOBE) |
| 4721 | `PENDIENTE` | Out of Box Desktop Visual Theme Customization (OLED/Dark/Light) | 1 | borrada | no existe en Portix: sin temas, colores de acento, desenfoque ni fuentes vectoriales |
| 4722 | `PENDIENTE` | Fast Initial Provisioning & Default User Shell Profile Generation | 1 | borrada | no existe en Portix: no hay asistente de primer arranque (OOBE) |
| 4723 | `PENDIENTE` | Portix-Welcome First-Run Tour and Feature Introduction Cards | 1 | borrada | no existe en Portix: no hay asistente de primer arranque (OOBE) |
| 4724 | `PENDIENTE` | Accessibility Screen Reader and Keyboard Navigation in OOBE Flow | 1 | borrada | no existe en Portix: no hay asistente de primer arranque (OOBE) |
| 4725 | `RESUMEN-DE-EPOCA` | Epoch CCLVIII Grand Master: GPU Terminal Multiplexer & Commercial OOBE | 1 | borrada | resumen de época sin prueba propia |
| 4726 | `PENDIENTE` | Windows 11 BitLocker / NTFS Filesystem Detection on NVMe Drive | 1 | borrada | no existe en Portix: no hay NTFS, exFAT ni TexFAT |
| 4727 | `PENDIENTE` | Non-Destructive NTFS Volume Shrink Allocation for Dual-Boot | 1 | borrada | no existe en Portix: no hay NTFS, exFAT ni TexFAT |
| 4729 | `PENDIENTE` | Portix / Windows Boot Manager Dual Bootloader Entry Registration | 1 | borrada | no existe en Portix: sin arranque dual con Windows ni portix-migrate |
| 4730 | `PENDIENTE` | Automated Portix-Migrate Windows User Profile Directory Discovery | 1 | borrada | no existe en Portix: sin arranque dual con Windows ni portix-migrate |
| 4731 | `PENDIENTE` | Selective Import of Documents, Pictures, and Desktop User Files | 1 | borrada | no existe en Portix: sin arranque dual con Windows ni portix-migrate |
| 4732 | `PENDIENTE` | Chromium and Edge Browser Bookmarks & History Import Pipeline | 1 | borrada | no existe en Portix: sin arranque dual con Windows ni portix-migrate |
| 4733 | `PENDIENTE` | Portix-Store Flathub Commercial Application Catalog Synchronization | 1 | borrada | no existe en Portix: no hay Flatpak ni xdg-desktop-portal |
| 4734 | `PENDIENTE` | Verified Flatpak Application Ingestion, Signature & Sandboxing | 1 | borrada | no existe en Portix: no hay Flatpak ni xdg-desktop-portal |
| 4735 | `RESUMEN-DE-EPOCA` | Epoch CCLIX Grand Master: Dual-Boot Installer & 1-Click Migration | 1 | borrada | resumen de época sin prueba propia |
| 4736 | `PENDIENTE` | Tri-Band 2.4 / 5.0 / 6.0 GHz Wireless Beacon Scan Enumeration | 1 | borrada | no existe en Portix: no hay Wi-Fi |
| 4737 | `PENDIENTE` | WPA3-SAE Dragonfly Handshake Authentication & Dynamic Key Derivation | 1 | borrada | no existe en Portix: no hay Wi-Fi |
| 4738 | `PENDIENTE` | Real-Time Signal Quality (RSSI -44 dBm) and Link Speed (2400 Mbps) | 1 | borrada | no existe en Portix: no hay Wi-Fi |
| 4740 | `PENDIENTE` | Portix-Bar Native Wi-Fi Dropdown Menu and Quick Network Switcher | 1 | borrada | no existe en Portix: no hay Portix-Bar, Portix-Runner ni Portix-Files |
| 4741 | `PENDIENTE` | xdg-desktop-portal D-Bus Broker Initialization (org.freedesktop.portal) | 1 | borrada | no existe en Portix: no hay Flatpak ni xdg-desktop-portal |
| 4742 | `PENDIENTE` | Native FileChooser Portal Interactive File Picker and Dialog | 1 | borrada | no existe en Portix: no hay Flatpak ni xdg-desktop-portal |
| 4743 | `PENDIENTE` | Granular Per-Document Read/Write Capability Granting to Sandboxed Apps | 1 | borrada | no existe en Portix: no hay Flatpak ni xdg-desktop-portal |
| 4744 | `PENDIENTE` | OpenURI and Interactive Desktop Notification Portal Delegation | 1 | borrada | no existe en Portix: no hay Flatpak ni xdg-desktop-portal |
| 4745 | `RESUMEN-DE-EPOCA` | Epoch CCLX Grand Master: 260 Epochs Milestone - Professional Dev & Commercial Ecosystem | 1 | borrada | resumen de época sin prueba propia |
| 4746 | `PENDIENTE` | clone3 Syscall with CLONE_CLEAR_SIGHAND Flag | 1 | borrada | no existe en Portix: clone3 no admite CLONE_CLEAR_SIGHAND |
| 4748 | `PENDIENTE` | Deterministic Process Descriptors (pidfd_open Syscall 434) | 3 | borrada | ya la cubre TEST 418 a 421 |
| 4749 | `PENDIENTE` | pidfd_send_signal Target Verification Without Race Conditions | 3 | borrada | ya la cubre TEST 422 a 426 |
| 4750 | `PENDIENTE` | pidfd_getfd Descriptor Duplication Across Process Boundaries | 3 | borrada | ya la cubre TEST 536 y 4926 |
| 4751 | `PENDIENTE` | fanotify_init and fanotify_mark VFS Event Monitoring (Syscall 301) | 3 | borrada | no existe en Portix: fanotify (fanotify_init y fanotify_mark dan ENOSYS) |
| 4752 | `PENDIENTE` | statx Modern File Metadata with Extended Timestamp Attributes | 3 | borrada | ya la cubre TEST 411 a 414 |
| 4753 | `PENDIENTE` | memfd_create with File Sealing (F_SEAL_GROW, F_SEAL_WRITE) | 3 | borrada | no existe en Portix: sellos de memfd (fcntl no trata F_ADD_SEALS ni F_GET_SEALS) |
| 4754 | `PENDIENTE` | copy_file_range Accelerated In-Kernel Cross-VFS Transfer | 3 | borrada | ya la cubre TEST 401 a 403 |
| 4755 | `RESUMEN-DE-EPOCA` | Epoch CCLXI Grand Master: Linux ABI 450+ Syscalls & Modern IPC Achieved | 1 | borrada | resumen de época sin prueba propia |
| 4756 | `PENDIENTE` | Vectorized Multiple Futex Waiting (futex_waitv Syscall 449) | 3 | borrada | ya la cubre TEST 662 a 665 y 694 |
| 4757 | `PENDIENTE` | High-Resolution Monotonic Futex Timeout Evaluation | 3 | borrada | ya la cubre TEST 291, 694 y 1218 (plazos de futex) |
| 4758 | `PENDIENTE` | Zero-Lock Contention on Multi-Threaded AAA Gaming Loops | 1 | borrada | título vago: no nombra un comportamiento comprobable |
| 4760 | `PENDIENTE` | Sub-Microsecond Lock Wake-Up Latency under CFS Multicore Load | 1 | borrada | título vago: no nombra un comportamiento comprobable |
| 4763 | `PENDIENTE` | Atomic Robust Futex Recovery upon Abnormal Thread Termination | 3 | borrada | ya la cubre TEST 4922 (FUTEX_OWNER_DIED por exit, SIGKILL y execve) |
| 4764 | `PENDIENTE` | Seamless Compatibility with glibc 2.38+ and Musl NPTL Pthreads | 1 | borrada | título vago: no nombra un comportamiento comprobable |
| 4765 | `RESUMEN-DE-EPOCA` | Epoch CCLXII Grand Master: FUTEX2 Vectorized Synchronization for Gaming | 1 | borrada | resumen de época sin prueba propia |
| 4767 | `PENDIENTE` | Asynchronous Non-Blocking Zero-Copy File Read/Write Operations | 3 | borrada | no existe en Portix: io_uring (io_uring_setup e io_uring_enter dan ENOSYS) |
| 4768 | `PENDIENTE` | Polled E/S (IORING_SETUP_IOPOLL) Exceeding 100,000 IOPS | 1 | borrada | no existe en Portix: io_uring sin IOPOLL ni buffers registrados |
| 4769 | `PENDIENTE` | Ring Fixed Buffers (IORING_REGISTER_BUFFERS) Registration | 1 | borrada | no existe en Portix: io_uring sin IOPOLL ni buffers registrados |
| 4771 | `PENDIENTE` | Standard Linux Network Utilities (ip, ss, route) Seamless Execution | 1 | borrada | no existe en Portix: no hay ip ni ss |
| 4772 | `PENDIENTE` | Virtual /proc and /sys (SysFS) PCI Bus Device Hierarchy | 1 | borrada | no existe en Portix: no hay sysfs |
| 4773 | `PENDIENTE` | /proc/cpuinfo and /proc/meminfo Deterministic Format Parity | 3 | borrada | ya la cubre TEST 489, 490 y 1322 |
| 4775 | `RESUMEN-DE-EPOCA` | Epoch CCLXIII Grand Master: io_uring 100k IOPS & Netlink SysFS Parity | 1 | borrada | resumen de época sin prueba propia |
| 4776 | `PENDIENTE` | Direct MSR IA32_THERM_STATUS (0x19C) Per-Core Temperature Reads | 1 | borrada | no existe en Portix: sin teclas Fn, control de brillo, ventiladores ni ajustes de potencia o memoria |
| 4778 | `PENDIENTE` | Intel Power Limits (PL1, PL2, Tau) Dynamic Window Programming | 1 | borrada | no existe en Portix: sin teclas Fn, control de brillo, ventiladores ni ajustes de potencia o memoria |
| 4779 | `PENDIENTE` | AMD Precision Boost Overdrive (PPT, TDC, EDC) Workstation Profile | 1 | borrada | no existe en Portix: sin teclas Fn, control de brillo, ventiladores ni ajustes de potencia o memoria |
| 4780 | `PENDIENTE` | Intelligent Undervolting Frequency Curve Voltage Tuning | 1 | borrada | no existe en Portix: sin teclas Fn, control de brillo, ventiladores ni ajustes de potencia o memoria |
| 4781 | `PENDIENTE` | Anti-Oscillation Hysteresis Fan Curve Modulation (0 dB to 100%) | 1 | borrada | no existe en Portix: sin teclas Fn, control de brillo, ventiladores ni ajustes de potencia o memoria |
| 4782 | `PENDIENTE` | AC Power Connected Maximum Performance Governor Auto-Switch | 1 | borrada | no existe en Portix: sin teclas Fn, control de brillo, ventiladores ni ajustes de potencia o memoria |
| 4784 | `PENDIENTE` | XMP 3.0 & AMD EXPO High-Speed Memory Profile Auto-Configuration | 1 | borrada | no existe en Portix: sin teclas Fn, control de brillo, ventiladores ni ajustes de potencia o memoria |
| 4785 | `RESUMEN-DE-EPOCA` | Epoch CCLXIV Grand Master: Silicon Overclocking, RAPL & Power Mastery | 1 | borrada | resumen de época sin prueba propia |
| 4786 | `PENDIENTE` | Sub-500ms Instantaneous Cold-Boot Sequence (468ms Measured) | 1 | borrada | título vago: no nombra un comportamiento comprobable |
| 4787 | `PENDIENTE` | 20-Year Multi-Decade Kernel ABI Freeze Contract Enforcement | 1 | borrada | título vago: no nombra un comportamiento comprobable |
| 4788 | `PENDIENTE` | Deterministic Bit-by-Bit Compilation Hash SHA-512 Verification | 1 | borrada | título vago: no nombra un comportamiento comprobable |
| 4789 | `PENDIENTE` | Zero Unhandled Kernel Panics Across 5,140+ Automated Checks | 1 | borrada | título vago: no nombra un comportamiento comprobable |
| 4790 | `PENDIENTE` | 100% Freestanding Pure Rust Execution (0 External Crate Crutches) | 1 | borrada | título vago: no nombra un comportamiento comprobable |
| 4791 | `PENDIENTE` | Dual BIOS & UEFI Universal Boot Compatibility Retained | 1 | borrada | título vago: no nombra un comportamiento comprobable |
| 4794 | `RESUMEN-DE-EPOCA` | Culmination of 1,000 Engineering Phases (v2.0 'Titan' Milestone) | 1 | borrada | resumen de época sin prueba propia |
| 4795 | `RESUMEN-DE-EPOCA` | Epoch CCLXV Grand Master: PORTIX OS v2.0 'TITAN' OFFICIALLY CONSECRATED | 1 | borrada | resumen de época sin prueba propia |
| 4796 | `PENDIENTE` | Chromium Blink & V8 Engine Runtime Initial Handshake | 1 | borrada | no existe en Portix: no hay decodificación de vídeo por hardware ni motor web Chromium |
| 4800 | `PENDIENTE` | Zero-Copy VA-API Video Pipeline Overlay for 4K/8K 60FPS | 1 | borrada | no existe en Portix: no hay decodificación de vídeo por hardware ni motor web Chromium |
| 4802 | `PENDIENTE` | Fullscreen Direct Scanout Frame Bypass for Web Media | 1 | borrada | no existe en Portix: no hay decodificación de vídeo por hardware ni motor web Chromium |
| 4803 | `PENDIENTE` | HTTP/3 QUIC 0-RTT Stream Multiplexing in Native Web Engine | 1 | borrada | no existe en Portix: no hay HTTP/2, QUIC ni AES-GCM |
| 4805 | `RESUMEN-DE-EPOCA` | Epoch CCLXVI Grand Master: Epic 21 - Commercial Web Browsers & Media Engine | 1 | borrada | resumen de época sin prueba propia |
| 4806 | `PENDIENTE` | Flathub 2,500+ Apps Metadata Repository Ingestion | 1 | borrada | no existe en Portix: no hay Flatpak ni xdg-desktop-portal |
| 4807 | `PENDIENTE` | 1-Click Atomic Installation with Cryptographic GPG Signatures | 1 | borrada | no existe en Portix: no hay Flatpak ni xdg-desktop-portal |
| 4808 | `PENDIENTE` | xdg-desktop-portal FileChooser Native Preview & Path Translation | 1 | borrada | no existe en Portix: no hay Flatpak ni xdg-desktop-portal |
| 4809 | `PENDIENTE` | xdg-desktop-portal OpenURI Safe Default Browser Redirection | 1 | borrada | no existe en Portix: no hay Flatpak ni xdg-desktop-portal |
| 4811 | `PENDIENTE` | Flatpak Sandbox Landlock Fine-Grained Permissions Revocation | 1 | borrada | no existe en Portix: no hay Flatpak ni xdg-desktop-portal |
| 4812 | `RESUMEN-DE-EPOCA` | Zero-Overhead Sandboxed App Launching (VS Code, Spotify, Discord) | 1 | borrada | resumen de época sin prueba propia |
| 4813 | `PENDIENTE` | Background Silent Delta Updates for Installed Flatpak Bundles | 1 | borrada | no existe en Portix: no hay Flatpak ni xdg-desktop-portal |
| 4814 | `PENDIENTE` | Clean 1-Click Complete Application & Data Uninstallation | 1 | borrada | no existe en Portix: no hay Flatpak ni xdg-desktop-portal |
| 4815 | `RESUMEN-DE-EPOCA` | Epoch CCLXVII Grand Master: Epic 22 - Universal Flathub Ecosystem & Portals | 1 | borrada | resumen de época sin prueba propia |
| 4816 | `PENDIENTE` | Intel Wi-Fi 6E/7 (AX210/BE200) PCIe Driver Initialization | 1 | borrada | no existe en Portix: no hay Wi-Fi |
| 4818 | `PENDIENTE` | Tri-Band 6 GHz 160/320 MHz Channel Negotiation with WPA3-SAE | 1 | borrada | no existe en Portix: no hay Wi-Fi |
| 4820 | `PENDIENTE` | Modern Standby S0ix Sub-0.18W Ultra-Low Power Draw | 1 | borrada | no existe en Portix: no hay Modern Standby S0ix |
| 4822 | `PENDIENTE` | Hardware PWM 24kHz Display Brightness Curve Anti-Flicker | 1 | borrada | no existe en Portix: sin teclas Fn, control de brillo, ventiladores ni ajustes de potencia o memoria |
| 4823 | `PENDIENTE` | Logarithmic Decibel Volume Curve with Audio Amp Headroom | 1 | borrada | no existe en Portix: sin teclas Fn, control de brillo, ventiladores ni ajustes de potencia o memoria |
| 4825 | `RESUMEN-DE-EPOCA` | Epoch CCLXVIII Grand Master: Epic 23 - Modern Laptop Hardware & Power Mastery | 1 | borrada | resumen de época sin prueba propia |
| 4828 | `PENDIENTE` | Asynchronous Multimonitor Sync: 4K@144Hz + 1080p@60Hz Zero-Tearing | 1 | borrada | no existe en Portix: sin cambio de modo, multimonitor, HDR ni LUT de gamma |
| 4831 | `PENDIENTE` | Hardware 12-Bit LUT Per-Channel Gamma Correction Programming | 1 | borrada | no existe en Portix: sin cambio de modo, multimonitor, HDR ni LUT de gamma |
| 4835 | `RESUMEN-DE-EPOCA` | Epoch CCLXIX Grand Master: Epic 24 - Extreme Desktop Graphics & Pro Gaming | 1 | borrada | resumen de época sin prueba propia |
| 4836 | `PENDIENTE` | Native NTFS Read/Write with USN Journal ($UsnJrnl) Consistency | 1 | borrada | no existe en Portix: no hay NTFS, exFAT ni TexFAT |
| 4837 | `PENDIENTE` | exFAT TexFAT Transactional Commit Resilient to Abrupt Disconnects | 1 | borrada | no existe en Portix: no hay NTFS, exFAT ni TexFAT |
| 4841 | `PENDIENTE` | Professional USB Audio DAC 384kHz / 32-Bit Bit-Perfect Playback | 1 | borrada | no existe en Portix: sin audio USB ni montaje automático |
| 4843 | `PENDIENTE` | Universal Plug-and-Play Hot-Plug Events Multiplexing & Automount | 1 | borrada | no existe en Portix: sin audio USB ni montaje automático |
| 4844 | `RESUMEN-DE-EPOCA` | Comprehensive Cross-Epic Interoperability Suite (Epics 20 to 25) | 1 | borrada | resumen de época sin prueba propia |
| 4845 | `RESUMEN-DE-EPOCA` | Epoch CCLXX Grand Master: EPICS 20 TO 25 TRIUMPHANTLY CONSOLIDATED | 1 | borrada | resumen de época sin prueba propia |
| 4850 | `PENDIENTE` | Modern Python 3.12+ Scientific Stack (uv, poetry, NumPy, PyTorch) | 1 | borrada | no existe en Portix: sin cadenas de herramientas Go/Node/Clang/mold, LSP ni DWARF5 en pvi |
| 4851 | `PENDIENTE` | JavaScript / TypeScript Runtimes (Node.js, pnpm, bun, deno) on V8 | 1 | borrada | no existe en Portix: sin cadenas de herramientas Go/Node/Clang/mold, LSP ni DWARF5 en pvi |
| 4852 | `PENDIENTE` | Go 1.23+ Compiler & Fast M:N Goroutine Profiling Engine | 1 | borrada | no existe en Portix: sin cadenas de herramientas Go/Node/Clang/mold, LSP ni DWARF5 en pvi |
| 4853 | `PENDIENTE` | C/C++ Modern Toolchains (GCC 14, Clang 19, Mold Linker, ThinLTO) | 1 | borrada | no existe en Portix: sin cadenas de herramientas Go/Node/Clang/mold, LSP ni DWARF5 en pvi |
| 4854 | `PENDIENTE` | In-Memory LSP Language Server Protocol (<8ms Diagnostics Latency) | 1 | borrada | no existe en Portix: sin cadenas de herramientas Go/Node/Clang/mold, LSP ni DWARF5 en pvi |
| 4855 | `RESUMEN-DE-EPOCA` | Epoch CCLXXI Grand Master: Epic 26 - Professional Developer Platform | 1 | borrada | resumen de época sin prueba propia |
| 4856 | `PENDIENTE` | Dual A/B Partitioning Architecture (Active Slot A / Staged Slot B) | 5 | borrada | no existe en Portix: arranque A/B (T-009, En espera): ab_slot cuenta intentos y cambia el número de slot, pero no hay segundo slot ni cargador que lo lea y commit_arranque nunca se llama |
| 4857 | `PENDIENTE` | Zero-Downtime Background Atomic OS Update Staging | 1 | borrada | no existe en Portix: sin raíz inmutable, verificación criptográfica de slots, dm-verity, overlay ni restablecimiento |
| 4858 | `PENDIENTE` | Atomic Bootloader Slot Pointer Commutation on Next Cold Reboot | 5 | borrada | no existe en Portix: arranque A/B (T-009, En espera): ab_slot cuenta intentos y cambia el número de slot, pero no hay segundo slot ni cargador que lo lea y commit_arranque nunca se llama |
| 4859 | `PENDIENTE` | Cryptographic Ed25519 Image Signature & Merkle Tree Integrity | 1 | borrada | no existe en Portix: sin raíz inmutable, verificación criptográfica de slots, dm-verity, overlay ni restablecimiento |
| 4861 | `PENDIENTE` | Read-Only Root Filesystem with dm-verity Hardware Tamper Proofing | 1 | borrada | no existe en Portix: sin raíz inmutable, verificación criptográfica de slots, dm-verity, overlay ni restablecimiento |
| 4862 | `PENDIENTE` | Ephemeral OverlayFS Layering for /etc Configuration Diffs | 1 | borrada | no existe en Portix: sin raíz inmutable, verificación criptográfica de slots, dm-verity, overlay ni restablecimiento |
| 4863 | `PENDIENTE` | Instant Factory Reset (<10s) Preserving All /home/user Data | 1 | borrada | no existe en Portix: sin raíz inmutable, verificación criptográfica de slots, dm-verity, overlay ni restablecimiento |
| 4864 | `PENDIENTE` | Complete Immunity to System Deterioration (Zero Windows Rot) | 1 | borrada | no existe en Portix: sin raíz inmutable, verificación criptográfica de slots, dm-verity, overlay ni restablecimiento |
| 4865 | `RESUMEN-DE-EPOCA` | Epoch CCLXXII Grand Master: Epic 27 - Immutable A/B System & Auto-Rollback | 1 | borrada | resumen de época sin prueba propia |
| 4866 | `PENDIENTE` | Sub-5ms Subvolume Copy-On-Write (CoW) Snapshot Creation | 1 | borrada | no existe en Portix: no hay sistema de ficheros CoW con instantáneas |
| 4867 | `PENDIENTE` | 1-Click Graphical Undo Restore Point for /home/user Documents | 1 | borrada | no existe en Portix: no hay sistema de ficheros CoW con instantáneas |
| 4868 | `PENDIENTE` | Granular File Version History Tree & Block Deduplication Engine | 1 | borrada | no existe en Portix: no hay sistema de ficheros CoW con instantáneas |
| 4869 | `PENDIENTE` | Background Asynchronous Snapshot Compaction & Zero-Fragmentation | 1 | borrada | no existe en Portix: no hay sistema de ficheros CoW con instantáneas |
| 4870 | `PENDIENTE` | Read-Only Snapshot Export to External NVMe & USB Storage Drives | 1 | borrada | no existe en Portix: no hay sistema de ficheros CoW con instantáneas |
| 4871 | `PENDIENTE` | Crash-Consistent Transactional Journal Resilient to Power Outages | 1 | borrada | no existe en Portix: no hay sistema de ficheros CoW con instantáneas |
| 4872 | `PENDIENTE` | File System Integrity Self-Healing from CoW Metadata Checksums | 1 | borrada | no existe en Portix: no hay sistema de ficheros CoW con instantáneas |
| 4873 | `PENDIENTE` | Automated Hourly / Daily Snapshot Schedule with Quota Policy | 1 | borrada | no existe en Portix: no hay sistema de ficheros CoW con instantáneas |
| 4874 | `PENDIENTE` | Continuous Churn of 10,000 Snapshot Creations & Deletions | 1 | borrada | no existe en Portix: no hay sistema de ficheros CoW con instantáneas |
| 4875 | `RESUMEN-DE-EPOCA` | Epoch CCLXXIII Grand Master: Epic 28 - Instant CoW Restoration Points | 1 | borrada | resumen de época sin prueba propia |
| 4878 | `PENDIENTE` | Zero Mandatory Telemetry Contract with Fully Auditable Local Outbound Logs | 1 | borrada | no existe en Portix: sin TPM, telemetría, auditoría de sockets, cortafuegos ni permisos por aplicación |
| 4881 | `PENDIENTE` | Fine-Grained Landlock LSM Sandbox Revocation for Background Services | 1 | borrada | no existe en Portix: no hay Flatpak ni xdg-desktop-portal |
| 4882 | `PENDIENTE` | Memory Address Space Layout Randomization (KASLR & PIE) Enforcement | 1 | borrada | no existe en Portix: no hay KASLR |
| 4885 | `RESUMEN-DE-EPOCA` | Epoch CCLXXIV Grand Master: Epic 29 - Enterprise Security & Transparent Privacy | 1 | borrada | resumen de época sin prueba propia |
| 4886 | `PENDIENTE` | Turnkey OOBE Welcome Assistant with Native Spanish/English Locales | 1 | borrada | no existe en Portix: no hay asistente de primer arranque (OOBE) |
| 4887 | `PENDIENTE` | Non-Destructive Dual Boot Installer alongside Windows 11 BitLocker | 1 | borrada | no existe en Portix: sin arranque dual con Windows ni portix-migrate |
| 4888 | `PENDIENTE` | Fast Profile Migration (portix-migrate) for User Docs, SSH Keys & Browser Data | 1 | borrada | no existe en Portix: sin arranque dual con Windows ni portix-migrate |
| 4889 | `PENDIENTE` | Sub-500ms Deterministic Cold-Boot Performance on Bare-Metal Hardware | 1 | borrada | título vago: no nombra un comportamiento comprobable |
| 4890 | `PENDIENTE` | Sub-1ms Direct Scanout Frame Latency (0.68ms) for Esports & Gaming | 1 | borrada | título vago: no nombra un comportamiento comprobable |
| 4891 | `PENDIENTE` | Universal App Store (Flathub 2,600+ Apps & Native Portix Bundles) | 1 | borrada | no existe en Portix: no hay Flatpak ni xdg-desktop-portal |
| 4892 | `PENDIENTE` | 20-Year LTS ABI Stability Guarantee with 100% Freestanding Rust Core | 1 | borrada | título vago: no nombra un comportamiento comprobable |
| 4893 | `PENDIENTE` | Deterministic SHA-512 Reproducible Binary Verification of Kernel Image | 1 | borrada | título vago: no nombra un comportamiento comprobable |
| 4894 | `RESUMEN-DE-EPOCA` | Zero Unhandled Kernel Panics & Zero Memory Leaks Across 1,500 Phases | 1 | borrada | resumen de época sin prueba propia |
| 4895 | `RESUMEN-DE-EPOCA` | Epoch CCLXXV Grand Master: PORTIX OS v3.0 'SINGULARITY' OFFICIAL LAUNCH CONSECRATED | 1 | borrada | resumen de época sin prueba propia |
