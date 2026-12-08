# Tickets

Trabajo ejecutable. Cada ticket nace de una RFC ([índice](PLAN_MAESTRO.md#4-rfc)). Solo
los de una RFC **Aprobada** pueden estar «Listo» o «En curso». La numeración sigue la de
[`docs/historico/TICKETS.md`](../historico/TICKETS.md) (T-000…T-049), archivado con T-052, que conserva el historial.
Los tickets heredados que siguen abiertos conservan su número.

**Estados:** Hecho · En curso · Listo · Bloqueado (la RFC no está aprobada) · En espera
(aprobada, pero su etapa no ha llegado, RFC-0003) · Usuario (lo hace el usuario).
**Prioridad:** P0 urgente · P1 la etapa en curso · P2 la siguiente · P3 después.

La tabla la lee `scripts/tablero.py` para generar el tablero de Google Sheets. Hay que
mantener las columnas.

| ID | Título | RFC | Etapa | Estado | Prioridad | Criterio de hecho | Origen |
|---|---|---|---|---|---|---|---|
| T-050 | Auditoría de la documentación | 0001 | 0 | Hecho | P1 | `docs/plan/AUDITORIA_DOCUMENTACION.md` con causas y destino de cada documento | conversación |
| T-051 | Plan maestro, RFC, tickets y tablero | 0001 | 0 | Hecho | P1 | `docs/plan/` completo y hoja de Sheets generada desde el repo | conversación |
| T-052 | Absorber y archivar los documentos de plan según la auditoría | 0011 | 0 | Hecho | P1 | ningún documento vigente contradice al plan; archivados con nota | auditoría §2 |
| T-053 | Sitio público (`docs.json`) y `readme.md` al día | 0011 | 0 | Hecho | P1 | el sitio solo publica referencia vigente, el plan y las RFC; versión correcta | auditoría C2, C3 |
| T-054 | `docs/estado.json` y `check_repo.py` que compruebe datos | 0011 | 0 | Hecho | P1 | falla si la versión o el total no coinciden, o si un ticket no tiene RFC | auditoría §3 |
| T-055 | Fechas con el calendario del usuario y nota del desfase | 0001 | 0 | Hecho | P2 | regla escrita y aplicada a los documentos nuevos | auditoría C7 |
| T-140 | Migrar a RFC las decisiones sueltas en documentos de referencia (`VERSIONADO`, `ARCHITECTURE`, `CODING_STANDARDS`, `MEMORY`…) | 0011 | 0 | Hecho | P2 | cada decisión vigente tiene RFC; la referencia enlaza a ella y lleva la cabecera estándar | petición del usuario |
| T-141 | Plantilla v2 de RFC (ficha, resumen, evidencia, registro de decisiones, historial) y paso de las 23 RFC | 0011 | 0 | Hecho | P1 | `tablero.py --comprobar` falla si falta una sección obligatoria; las 23 RFC pasan | petición del usuario |
| T-148 | Comprobador semántico de los `.md` vigentes y pestaña «Historial» del tablero | 0011 | 0 | Hecho | P2 | falla si un documento cita un ticket o RFC inexistente, le da a un ticket otro estado, da otra versión, etapa o total, o enlaza un archivado como vigente; prueba de cada caso | decisión 2026-11-28 |
| T-150 | Revisar contra el código los documentos de referencia con «Revisado: pendiente» | 0011 | 0 | Listo | P2 | ningún documento vigente queda con «Revisado: pendiente (T-150)»; cada uno, comprobado contra un commit que se cita en su cabecera | T-140 |
| T-151 | Módulos del núcleo que prometen más de lo que la suite comprueba (`net/wifi_80211.rs`, `gpu/`, audio multicanal, `ext4.rs`, `tmpfs.rs`…) | 0014 | 0 | Listo | P2 | inventario medido de cada uno (qué dice, qué hace, qué prueba la suite); retirar o probar cada uno se decide con el usuario | T-140 |
| T-154 | Repartir las 867 `SIN-SUSTRATO` de `test_posix` por subsistema | 0014 | 0 | Listo | P2 | cada `SIN-SUSTRATO` cuelga de un ticket de su subsistema (existente, o nuevo con su RFC); ninguna queda sin dueño | decisión 2026-11-28 (alcance de T-105) |
| T-158 | `/proc/*/mountinfo` con los ids reales de la tabla de montajes (hoy inventa 20, 21…) | 0014 | 0 | Listo | P2 | los ids y los ids del padre de `mountinfo` coinciden con los de `statmount`/`listmount`; una prueba cruza las dos fuentes | decisión 2026-11-28 (hallazgo de T-103) |
| T-159 | `ptrace` con credenciales: solo sobre los propios descendientes (o quien lo autorice con `PR_SET_PTRACER`) o con root; `TRACEME` solo deja trazar al padre real; `pidfd_getfd` con la misma regla y `kcmp` con la de lectura (mismo uid o root) | 0025 | 0 | Hecho | P0 | como uid 1001, `ATTACH`, `PEEK`, `POKE`, `GETREGS`, `SETREGS`, `CONT`, `KILL` y `pidfd_getfd` sobre un proceso que no desciende de él dan `EPERM` y sobre su hijo funcionan; `kcmp` sobre un proceso de otro uid da `EPERM`; la prueba falla antes del cambio (evidencia en `docs/evidencias/`) | RFC-0025 p1, p5; antes y después en [`docs/evidencias/t159/`](../evidencias/t159/despues.md); TEST 2966, 2973, 4948, 4949 |
| T-160 | `PTRACE_POKE` escribe en una copia privada del objetivo (rompe el COW) en vez de en el marco físico compartido | 0025 | 0 | Hecho | P0 | un `POKE` en el hijo tras `fork` no cambia la memoria del padre; un punto de parada de `dbg` sobre el código sigue funcionando; la prueba falla antes del cambio | RFC-0025 p2; antes y después en [`docs/evidencias/t160/`](../evidencias/t160/despues.md); TEST 4950 |
| T-161 | `mount` y `umount2` solo con root; un tipo de sistema de ficheros desconocido da `ENODEV` | 0025 | 0 | Hecho | P0 | como uid 1001 los dos dan `EPERM` y la tabla de montajes no cambia; con root, un tipo inventado da `ENODEV`; la prueba falla antes del cambio | RFC-0025 p3; antes y después en [`docs/evidencias/t161/`](../evidencias/t161/despues.md); TEST 2984, 4951, 4952 |
| T-162 | `kill` con la regla de Linux y el pid 1 protegido; `sethostname` solo con root | 0025 | 0 | Hecho | P0 | como uid 1001, una señal a un proceso de otro uid da `EPERM` y `kill(-1, …)` solo alcanza los propios; el pid 1 no muere por una señal sin manejador, tampoco enviada por root; `sethostname` sin root da `EPERM`; la prueba falla antes del cambio | RFC-0025 p4, p5; antes y después en [`docs/evidencias/t162/`](../evidencias/t162/despues.md); TEST 4953, 4954, 4955, 4956 |
| T-163 | Inventario de las llamadas que en Linux exigen privilegio (capabilities(7)) con una prueba como uid 1001 para cada una | 0025 | 0 | Listo | P0 | un inventario en `docs/evidencias/` con cada llamada, su comprobación en el núcleo (`fichero:línea`) y la prueba que la ejerce; las que no comprueban, cerradas o con decisión del usuario | RFC-0025 p6 |
| T-164 | `setuid` nativo (44): con root cambia los tres ids (real, efectivo y guardado), como Linux; hoy deja el guardado en 0 | 0025 | 0 | Listo | P0 | root que llama `setuid(1001)` queda con real, efectivo y guardado 1001 (`getresuid`) y un `setuid(0)` posterior da `EPERM`; la prueba falla antes del cambio | hallazgo de T-159 (2026-11-28); relacionado con T-152 |
| T-165 | `mprotect(PROT_WRITE)` sobre una página heredada por `fork` rompe el COW: el hijo no escribe en el marco del padre | 0025 | 0 | Listo | P0 | tras `fork`, el hijo pone `PROT_WRITE` en una página de código heredada y la escribe; el padre conserva sus bytes (hoy pasa de 0x50 a 0xcc); la prueba falla antes del cambio | hallazgo de T-160 (2026-11-28): el defecto que T-160 cerró para `POKE`, por otra vía |
| T-166 | El pid 1 (`/bin/init`) se crea bloqueado y no llega a ejecutarse; `init` es un bucle de `yield` sin manejadores ni recogida de huérfanos | 0014 | 0 | Listo | P2 | o `/bin/init` corre como pid 1 de verdad (recoge huérfanos y la suite lo comprueba), o la documentación dice que el pid 1 es un marcador que no corre; lo decide el usuario | hallazgo de T-162 (2026-11-28): `kernel/src/main.rs` lo deja `Blocked`; relacionado con T-112 |
| T-167 | `get_process_cr3` usa `try_lock`: con la tabla de procesos ocupada por otra CPU, `PEEK`/`POKE` de `ptrace` dan `ESRCH` con el objetivo vivo | 0014 | 0 | Listo | P1 | ninguna llamada traduce la contención del cerrojo en `ESRCH`; una prueba de estrés con dos CPU lee mil veces a un objetivo vivo sin un solo `ESRCH` | hallazgo de T-162 (2026-11-28): la TEST 4948 falló así una vez (`root_peek=-3`) y pasó al repetir |
| T-168 | ABI Linux: `rt_sigqueueinfo` (129), `rt_tgsigqueueinfo` (297), `pidfd_send_signal` (424), `sethostname` (170) y `setdomainname` (171) dan `ENOSYS`; la nativa no despacha `SETDOMAINNAME` (265) | 0012 | A | Listo | P2 | las seis llamadas existen con la regla de credenciales de RFC-0025 y una prueba con un binario de Linux ejerce cada una | hallazgo de T-162 (2026-11-28) |
| T-169 | `rt_tgsigqueueinfo` nativa ignora el `siginfo` (`si_code`, `si_value`) y el tid: señala al grupo entero como `kill` | 0014 | B | Listo | P3 | el manejador `SA_SIGINFO` del hilo `tid` recibe el `si_code` y el `si_value` enviados; un tid fuera del grupo da `ESRCH` | hallazgo de T-162 (2026-11-28) |
| T-142 | Regla de versiones en `subir_version.py`: no sube la menor con tickets de la etapa abiertos ni la mayor sin RFC que rompa la ABI | 0003 | 0 | Hecho | P2 | `subir_version.py --simular 2.2.0` falla con un ticket de la etapa 0 o A abierto; prueba en `check_repo.py` | RFC-0003 p3 |
| T-056 | Prueba que demuestre el acceso al hardware desde un binario de Linux sin privilegios | 0004 | A | Hecho | P0 | la prueba falla hoy (lee el disco en crudo) y pasa tras T-057 | RFC-0004 |
| T-057 | Cerrar `BLOCK_READ`, `IOPORT`, `IOREAD`, `IOWRITE`, `MMAP_DEVICE`, `REG_IRQ` | 0004 | A | Hecho | P0 | T-056 en verde: las cinco exigen euid 0 y `BLOCK_READ` retirada (opción a de RFC-0004) | RFC-0004 |
| T-058 | Personalidad por proceso decidida en `execve` (nota ELF), frontera en modo `vigilar` | 0005 | A | Listo | P0 | prueba de armonía 5 de RFC-0012 §9 | RFC-0005 |
| T-059 | CSPRNG para `getrandom`, `/dev/urandom` y `AT_RANDOM` | 0007 | A | Listo | P0 | `AT_RANDOM` distinto en cada `execve`; generador sembrado con RDSEED/RDRAND | RFC-0007 |
| T-152 | `setuid` (105) y `setgid` (106) en la capa de Linux (hoy `ENOSYS`) | 0012 | A | Listo | P2 | semántica de Linux: root cambia los tres ids; sin root, solo al real o al guardado, si no `EPERM`; prueba con un binario de Linux | decisión 2026-11-28 (hallazgo de T-056) |
| T-153 | `current_euid()` falla cerrado: sin proceso actual no devuelve root | 0004 | A | Listo | P1 | sin proceso actual ninguna comprobación de privilegios concede (tampoco `puede_cargar_modulos`); prueba | decisión 2026-11-28 (hallazgo de T-057) |
| T-156 | Los temporizadores de hora absoluta (`TIMER_ABSTIME` sobre `CLOCK_REALTIME`) siguen los cambios de hora | 0014 | A | Listo | P2 | como pide POSIX: un temporizador para dentro de 5 s salta en cuanto root adelanta la hora más allá; vale para `timer_settime`, `timerfd_settime` y `clock_nanosleep` | decisión 2026-11-28 (hallazgo de T-103) |
| T-157 | `setpriority` solo sobre procesos propios: hoy cualquiera sube el nice de cualquier proceso | 0004 | A | Listo | P1 | sin root, solo procesos con el mismo uid real o efectivo, si no `EPERM`; bajar el nice sigue siendo de root; prueba con dos usuarios | decisión 2026-11-28 (hallazgo de T-103) |
| T-060 | Tabla de excepciones: copias de usuario que devuelven `EFAULT` en vez de parar | 0006 | B | En espera | P1 | prueba de la carrera munmap-contra-copia sin cerrojo grande → `EFAULT` | RFC-0006 |
| T-061 | `UserPtr`/`UserSlice` y conversión de los 77 `from_raw_parts` de usuario | 0006 | B | En espera | P1 | cero accesos directos a memoria de usuario fuera de las copias | RFC-0006 |
| T-062 | Montón falible en el camino de las syscalls (`ENOMEM`, no pánico) | 0006 | B | En espera | P1 | prueba con el montón agotado: la syscall devuelve `ENOMEM` | RFC-0006 |
| T-063 | Shootdown sin acuse → escalera (reenvío, NMI, aislar la CPU con cuarentena por generación); quitar los 5 `panic!` de `paging.rs` | 0006 | B | En espera | P1 | con `portix_tlb_fault_test`: una CPU con IF=0 se recupera por NMI sin perder marcos; una CPU muda queda aislada, el sistema sigue y `/proc/portix/tlb` lo cuenta | RFC-0006 |
| T-064 | Quitar `unwrap`/`expect`/`assert!` alcanzables; lints por módulo | 0006 | B | En espera | P1 | `deny(clippy::indexing_slicing, unwrap_used, expect_used, panic)` activo en `syscall/`, `mem/`, `fs/` y drivers con datos de usuario | RFC-0006 |
| T-065 | Fuzzer de syscalls en la CI (hilos que desmapean mientras otros llaman) | 0006 | B | En espera | P1 | 5 min por push y 60 min cada noche, cero paradas | RFC-0006 |
| T-066 | Riesgos abiertos del trabajo sin cerrojo grande de la 2.2.0 | 0006 | B | En espera | P1 | cada uno con prueba o corregido: `pico_usados` que se queda corto; auditoría de WP; `romper_cow` rápido sin excluir COMPARTIDA/memfd/PROTEGIDA; fuga de un marco en tocar-contra-munmap; `ESTADO` con IF=0 al rellenar la caché por CPU; `munmap` sin reserva; spinlocks de ext2 con IF=0; colisión de la celda hash; desalojo con `cerrojo_pte` | memoria de la 2.2.0 |
| T-143 | Lints sin pánico (`indexing_slicing`, `unwrap`, `expect`, `panic`) en el resto del núcleo | 0006 | D | En espera | P2 | `deny` activo en todo `kernel/src` salvo excepciones documentadas | RFC-0006 p2 |
| T-067 | SMEP y UMIP | 0007 | C | En espera | P2 | prueba que lee CR4 | RFC-0007 |
| T-068 | SMAP (exige T-061) | 0007 | C | En espera | P2 | prueba: el núcleo no puede leer usuario fuera de las copias | RFC-0007 |
| T-069 | W^X del núcleo y páginas de guarda en sus pilas | 0007 | C | En espera | P2 | prueba que recorre las tablas del núcleo; desbordamiento de pila detectado | RFC-0007 |
| T-070 | ASLR de pila, `mmap`, PIE y vDSO | 0007 | C | En espera | P2 | dos arranques con direcciones distintas | RFC-0007 |
| T-071 | Spectre v1 en el índice de syscalls; KPTI/MDS solo en CPU vulnerables | 0007 | C | En espera | P2 | política según CPUID/MSR, visible en `/proc` | RFC-0007 |
| T-072 | Línea base rehecha con todas las protecciones activas | 0007 | C | En espera | P2 | `LINEA_BASE.md` con la run de KVM; sin «más rápido que Linux» antes | RFC-0007 |
| T-073 | Descriptor → fichero abierto → inodo | 0008 | D | En espera | P2 | `read`/`write` no resuelven la ruta | RFC-0008, `PENDIENTES.md` 665 |
| T-074 | Cerrojo por VMA o por tabla de hojas (7 044 reintentos `pte_ocupado`) | 0008 | D | En espera | P2 | `fallos_hilos` con KVM escala ×1,5 o más | RFC-0008 |
| T-075 | Reclamación propia (generaciones con publicación al aviso) para VFS, rutas y tabla de procesos; `DIRFD_BASE` por proceso | 0008 | D | En espera | P2 | `stat`/`open` relativos a dirfd sin cerrojo grande | RFC-0008 |
| T-076 | Dividir `syscall/mod.rs` (16 464 líneas) en `linux/`, `portix/` y núcleo común | 0008 | D | En espera | P2 | ningún fichero de más de ~3 000 líneas | RFC-0008, ROADMAP «Después» |
| T-077 | `POSICIONES` como BTreeMap y `buscar_trozo` | 0008 | D | En espera | P3 | medido antes y después | memoria de la 2.2.0 |
| T-078 | ABI nativa nueva, primera pieza: permisos por recurso (capacidades) | 0009 | E | En espera | P3 | RFC de diseño aprobada; un proceso lanzado con «solo este directorio» recibe `EACCES` fuera de él | RFC-0009 |
| T-144 | Retirar la ABI nativa actual y las herramientas que duplican GNU; pasar `pkg`, `portix-wm`, `instalar`… a la ABI nueva (3.0.0) | 0009 | E | En espera | P3 | ninguna llamada de la ABI vieja en el despachador; la suite usa las herramientas de GNU; fuera `mkfs.ext2`, `mkfs.fat`, `fdisk` y `git` propios (exige T-149) | RFC-0009 p2-3 |
| T-149 | Probar dentro de Portix `e2fsprogs`, `dosfstools`, `fdisk` (util-linux) y `git` de Debian | 0009 | E | En espera | P3 | la suite formatea, particiona y hace un commit con las herramientas de Debian | decisión 2026-11-28 (T-099/T-100) |
| T-145 | Reemplazo en caliente de drivers y servicios de Ring 3 con traspaso de estado versionado | 0023 | E | En espera | P2 | con tráfico activo se sustituye el driver de red por otra versión sin cortar las conexiones; si la nueva falla, vuelve sola a la anterior (A/B) | RFC-0023 |
| T-146 | Componentes del núcleo intercambiables (interfaz versionada, estado separado, vuelta atrás) | 0023 | F | En espera | P3 | se cambia el planificador con procesos corriendo y se vuelve atrás sin parar; la versión anterior se conserva hasta que la nueva demuestra funcionar | RFC-0023 |
| T-147 | Módulos de Ring 0 solo firmados; el cargador sin firma se retira | 0023 | C | En espera | P2 | un módulo sin firma recibe `EPERM`, también con root | RFC-0023 |
| T-079 | `portix aislar` y `seccomp`/`landlock` reales | 0010 | E | En espera | P3 | binario de Debian aislado a un directorio | RFC-0010 |
| T-139 | Concesión explícita de un dispositivo (puertos, MMIO, IRQ, IOMMU) a un proceso; ni root sin concesión | 0004 | E | En espera | P2 | driver de prueba funciona con la concesión y recibe `EPERM` sin ella, también como root; `REG_IRQ` solo para el proceso con la concesión de esa IRQ (hoy root puede desviar teclado y ratón, IRQ 1/12) | RFC-0004 opción c |
| T-080 | Syscall vacía en Intel (~950 ciclos de ruta base) | 0013 | D | En espera | P2 | `getppid` medido con KVM en Intel | `PENDIENTES.md` 532, 714 |
| T-081 | `stat`, `open`+`close`, crear y borrar en Intel | 0013 | D | En espera | P2 | cifras con KVM en Intel | `PENDIENTES.md` 558 |
| T-082 | Tubería: lo que sigue esperando al tick (escritor lleno, `poll`/`epoll`, `socketpair`, `splice`) | 0013 | D | En espera | P2 | despertar inmediato medido | `PENDIENTES.md` 668 |
| T-083 | Temporizador de alta resolución (LAPIC *one-shot*) y núcleo sin tick en reposo | 0017 | D | En espera | P2 | temporizadores sin 10 ms de retraso; cero despertares en reposo | `PENDIENTES.md` 685; v2.4.0 |
| T-084 | virtio-blk (escribir con `fsync`: 70 MB/s frente a 240) | 0013 | D | En espera | P2 | medido con KVM | `PENDIENTES.md` 497 |
| T-085 | Avisos de virtio-console con `VRING_USED_F_NO_NOTIFY` | 0013 | D | En espera | P3 | menos salidas de E/S por vuelta de tubería | `PENDIENTES.md` 481 |
| T-086 | CPUID desde Ring 3 con KVM en Intel (41 por proceso en forkexec) | 0013 | D | En espera | P3 | fork+execve con KVM en Intel | `PENDIENTES.md` 644 |
| T-087 | Memoria del núcleo en `/proc/meminfo` y `free`; consumo en reposo e imagen | 0017 | D | En espera | P2 | memoria en reposo real publicada | `PENDIENTES.md` 103, 729, 733 |
| T-088 | Carga media sin espera ininterrumpible; `/proc/stat` con `nice`/`iowait`/`irq`… a 0 | 0013 | D | En espera | P3 | campos reales o documentados | `PENDIENTES.md` 401 |
| T-089 | `ru_maxrss` muestreado solo en `munmap` grandes; fallos «mayores» desde la caché | 0013 | D | En espera | P3 | pico exacto en prueba | `PENDIENTES.md` 385 |
| T-090 | `mount(2)` que monta el dispositivo pedido (segundo disco) | 0013 | D | En espera | P2 | montar un segundo disco ext2 | `PENDIENTES.md` 726 |
| T-091 | Confirmar con KVM en AMD el arreglo de `sysret` (STAR con RPL 3) | 0014 | A | Listo | P2 | `gs_invalido` 0 en una run con EPYC; la run 47740408572 (EPYC 9V45) ya usó `sysretq` sin fallos: falta leer el contador | `PENDIENTES.md` 516 |
| T-092 | `posix_spawn: Bad address` intermitente al compilar con gcc | 0014 | B | Listo | P1 | `sonda_spawn_cierre.py` N veces sin fallo | `PENDIENTES.md` 292 |
| T-093 | Hueco de 216 ms con IF=0 dentro de una syscall (T-026 intermitente) | 0014 | B | Listo | P2 | causa o descarte con evidencia | `PENDIENTES.md` 301 |
| T-094 | ATA en TCG que a veces da TIMEOUT | 0014 | B | Listo | P3 | causa o descarte | `PENDIENTES.md` 309 |
| T-095 | Entrada por la serie que no llega a `portix-wm` | 0014 | B | Listo | P2 | reproducido y corregido | `PENDIENTES.md` 310 |
| T-096 | Avisos de compilación (`slot`, `pipe_id`) | 0014 | B | Listo | P3 | build sin avisos | `PENDIENTES.md` 389 |
| T-097 | `/proc` inventados (`/proc/ebpf`, `portix_dfs`, `release`, `certification`…) | 0014 | 0 | Hecho | P2 | retirados o con datos reales | `PENDIENTES.md` 44 |
| T-098 | `losetup` y dispositivos loop: retirarlos (decidido el 2026-11-28) | 0014 | 0 | Hecho | P2 | las `ioctl` `LOOP_*` devuelven `ENOTTY`, `losetup` y `/dev/loop*` fuera; una prueba lo comprueba | `PENDIENTES.md` 94 |
| T-099 | `mkfs.ext2`/`mkfs.fat`: se quedan avisando que son parciales y se retiran con T-144 (decidido el 2026-11-28) | 0014 | 0 | Hecho | P3 | cada uno avisa al ejecutarse de lo que no hace; T-144 los incluye y T-149 es su condición | `PENDIENTES.md` 98 |
| T-100 | `fdisk` sin GPT y `git` propio parcial: se quedan avisando y se retiran con T-144 (decidido el 2026-11-28) | 0014 | 0 | Hecho | P3 | cada uno avisa al ejecutarse de lo que no hace; T-144 los incluye y T-149 es su condición | `PENDIENTES.md` 101 |
| T-101 | IPC System V de verdad | 0014 | B | Listo | P3 | PostgreSQL o prueba equivalente | `PENDIENTES.md` 128 |
| T-155 | El planificador respeta el nice (hoy se guarda y no pesa en el reparto) | 0014 | B | Listo | P2 | dos procesos en la misma CPU con nice 0 y 10 reciben un reparto medido acorde al nice | decisión 2026-11-28 (hallazgo de T-103) |
| T-102 | Caché de páginas de verdad (`mmap` coherente con `read`/`write`) | 0014 | D | En espera | P2 | dos `mmap` del mismo fichero se ven | `PENDIENTES.md` 152 |
| T-103 | Stubs nativos que devuelven 0 sin efecto | 0014 | 0 | Hecho | P2 | revisados uno a uno | `PENDIENTES.md` 176; inventario y decisiones en [`docs/evidencias/t103/`](../evidencias/t103/inventario.md); TEST 531, 1882, 1912, 4944…4947 |
| T-104 | Etapa 2c: nombres de `test_posix` que prometen más de lo que comprueban | 0014 | 0 | Hecho | P2 | renombrados o convertidos | `PENDIENTES.md` 204; inventario en [`docs/evidencias/t104/`](../evidencias/t104/inventario.md); TEST 1–15, 18, 21, 60, 83–86, 90, 125, 127, 128, 209, 213, 241, 511, 1014, 1033, 1140, 1194, 1780, 1909, 1930, 2666–2669, 2671, 2672, 2860, 2967, 2976, 2991 |
| T-105 | Las `PENDIENTE` (1 378) y `RESUMEN-DE-EPOCA` (219) de `test_posix` | 0014 | 0 | Listo | P2 | convertidas en pruebas que pueden fallar o borradas; las `SIN-SUSTRATO` van a T-154 | `PENDIENTES.md` 208 |
| T-106 | Comprobaciones del runner que solo buscan un rótulo | 0014 | 0 | Listo | P2 | revisadas con `banners.json` | `PENDIENTES.md` 210 |
| T-107 | `portix-wm`: retirar la ventana «Cliente externo», que solo cuenta clics (decidido el 2026-11-28) | 0014 | 0 | Hecho | P3 | la ventana ya no existe; el Visor sigue como visor y el editor que guarda pasa a T-111 | `PENDIENTES.md` 215 |
| T-108 | `interactive_runner.py` con cadenas obsoletas | 0014 | 0 | Hecho | P3 | retirado o al día | `PENDIENTES.md` 218 |
| T-109 | Repetir la sonda del ecosistema gráfico (Qt6, GTK4, SDL2, EGL) sobre el `portix-wm` limpio | 0014 | 0 | Listo | P3 | capturas nuevas como artefacto de la CI | `PENDIENTES.md` 221 |
| T-110 | Borrar `rescue_console.rs`, que nadie usa (decidido el 2026-11-28) | 0014 | 0 | Hecho | P3 | borrado; la consola de texto del núcleo se diseña con T-112 | `PENDIENTES.md` 226 |
| T-111 | `portix-wm` iguala al escritorio del núcleo (pty, editor, recuperación) | 0015 | producto | En espera | P3 | bash y nano en una ventana; un editor que guarda (viene de T-107); `install` desde el menú | `PENDIENTES.md` 256 |
| T-112 | `init` lanza `portix-wm`; el núcleo solo con consola de texto (VT) | 0015 | producto | En espera | P3 | sin ventanas en el núcleo; consola si el WM muere | `PENDIENTES.md` 251, 252 |
| T-113 | Mover las comprobaciones de la suite que miran la interfaz del núcleo | 0015 | producto | En espera | P3 | suite en verde sin `verification.rs` de UI | `PENDIENTES.md` 260 |
| T-114 | `/dev/fb0` real (`mmap`, `FBIOGET_*`) | 0016 | producto | En espera | P3 | programa de Linux dibuja en `fb0` | `PENDIENTES.md` 738 |
| T-115 | Teclado en crudo / evdev para programas de Linux | 0016 | producto | En espera | P3 | pulsar/soltar sin eco | `PENDIENTES.md` 740, 270 |
| T-116 | doomgeneric + Freedoom compilado dentro de Portix, con prueba en la suite | 0016 | producto | En espera | P3 | fotogramas, entrada y temporización comprobados | `PENDIENTES.md` 741, 742 |
| T-117 | Sonido para DOOM | 0016 | producto | En espera | P3 | por definir | `PENDIENTES.md` 743 |
| T-118 | *merged /usr*, árbol `/portix` y un nombre, un programa | 0012 | F | En espera | P2 | ningún nombre de `/portix/bin` en `/usr/bin` | `MODELO_DOS_ABIS.md` §7 |
| T-119 | Credenciales como Linux (`setgid`, `setuid`, `capget`…) y rehacer las pruebas que dependen de los atajos | 0012 | F | En espera | P2 | pruebas encadenadas rehechas | v2.3.0 del ROADMAP |
| T-120 | Pruebas de armonía de las dos ABI en la suite | 0012 | F | En espera | P2 | las 8 pruebas de armonía de RFC-0012 §9 | `MODELO_DOS_ABIS.md` §9 |
| T-121 | `instalar`, `persistencia`, `dmesg`, `depuracion` desde bash; errores legibles | 0012 | F | En espera | P3 | funcionan desde bash | v2.3.0 del ROADMAP |
| T-122 | Perfiles `servidor`/`desarrollo`, `consola`/`grafico` y metapaquetes | 0017 | producto | En espera | P3 | imagen por perfil | v2.4.0 del ROADMAP |
| T-123 | ISO en vivo con menos RAM | 0017 | producto | En espera | P3 | arranca con menos de 256 MB | v2.4.0 del ROADMAP |
| T-124 | Umbrales de regresión de rendimiento en la CI | 0017 | C | En espera | P2 | la CI falla si una cifra empeora más del umbral | v2.4.0 del ROADMAP |
| T-006 | Wayland en `portix-wm` + `/dev/dri` (heredado, en curso) | 0018 | producto | En espera | P3 | ver `docs/historico/TICKETS.md` T-006 | T-006 |
| T-125 | DRM/KMS completo, evdev, ioctls de VT y `/sys` para udev | 0018 | producto | En espera | P3 | labwc arranca | v2.6.0 del ROADMAP |
| T-126 | seatd, udev mínimo, D-Bus de sistema, gestor de sesión | 0018 | producto | En espera | P3 | sesión elegible al entrar | v2.6.0 del ROADMAP |
| T-127 | Xfce → KDE Plasma → GNOME | 0018 | producto | En espera | P3 | cada uno arranca y se usa | v2.6.0 del ROADMAP |
| T-128 | LTP en la CI y cifra de compatibilidad publicada | 0019 | F | En espera | P2 | cifra por run | ROADMAP «Después» |
| T-129 | Otras distribuciones en su raíz detrás de `pkg` | 0019 | F | En espera | P3 | Alpine primero | ROADMAP «Después» |
| T-130 | Nivel 2: VM ligera con Linux real (opcional, aprobada en RFC-0002) | 0019 | F | En espera | P3 | un programa que la capa no cubre corre en la VM; no cuenta en la cifra de LTP | `MODELO_DOS_ABIS.md` |
| T-131 | Prototipo mínimo de `pxc` | 0020 | E | En espera | P3 | compila un programa con el gcc de Debian | v2.5.0 del ROADMAP |
| T-007 | Wine sin modificar (heredado) | 0021 | F | En espera | P3 | ver `docs/historico/TICKETS.md` T-007 | T-007 |
| T-008 | Drivers reiniciables en caliente en Ring 3 (heredado) | 0021 | E | En espera | P3 | ver `docs/historico/TICKETS.md` T-008 | T-008 |
| T-009 | Actualización atómica A/B (heredado) | 0021 | E | En espera | P3 | ver `docs/historico/TICKETS.md` T-009 | T-009 |
| T-027 | HotSpot aborta a ratos (arreglo puesto, sin verificar por ejercicio; heredado) | 0014 | B | En espera | P3 | se cierra si reaparece el síntoma y se ejercita | T-027 |
| T-032 | ATA en el arranque en hardware físico (heredado) | 0022 | F | En espera | P3 | ver `docs/historico/TICKETS.md` T-032 | T-032 |
| T-132 | Matriz pequeña de hardware físico con resultados por máquina | 0022 | F | En espera | P3 | resultados publicados por equipo | ROADMAP «Después» |
| T-133 | Medidas y CPUID en Xeon en la CI | 0022 | C | En espera | P3 | línea base por CPU | memoria de la 2.2.0 |
| T-134 | Acciones de la CI en Node.js 20 obsoleto | 0014 | 0 | Hecho | P2 | sin avisos de Node 20 | `PENDIENTES.md` 750 |
| T-135 | `check_repo.py` completo en la CI | 0014 | 0 | Hecho | P2 | se ejecuta en cada push | ROADMAP «Mantenimiento» |
| T-136 | Probar `portix.vdi` en VirtualBox | 0014 | — | Usuario | P3 | informe del usuario | `PENDIENTES.md` 763 |
| T-137 | Borrar las deploy keys antiguas de GitHub | 0001 | — | Usuario | P2 | hecho en GitHub | `PENDIENTES.md` 764 |
| T-138 | Publicar el borrador de la release v2.0.0 | 0014 | — | Usuario | P3 | publicado | `PENDIENTES.md` 766 |
