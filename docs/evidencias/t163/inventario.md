# T-163 — Inventario de las llamadas que en Linux exigen privilegio (capabilities(7))

Fecha: 2026-11-28. RFC-0025 p6. Modelo de Portix: **root o no root** (RFC-0025); cada
capacidad de Linux se traduce como «euid 0». Las capacidades troceadas no se copian.

Cómo se hizo: se cruzaron las llamadas que capabilities(7) asocia a una capacidad con los
dos despachos del núcleo (`kernel/src/syscall/mod.rs`: nativo, brazos 74–468; ABI Linux,
`linux_syscall_match`, brazos 553–1176) y se leyó el cuerpo de cada una. Los números de
línea son los del commit de T-163. «mod.rs» es `kernel/src/syscall/mod.rs`; «proc» es
`kernel/src/process/mod.rs`. Las pruebas son de `userland/bin/test_posix`; las que dicen
«uid 1001» corren tras la TEST 25 (la suite deja de ser root) o en un hijo que baja a
uid 1001.

Estados: **cerrada** (comprueba como Linux) · **arreglada en T-163** · **ENOSYS** (no
existe: falla cerrada) · **sin efecto** (no hay nada que conceder) · **ticket** (decide
el usuario).

## 1. Hallazgos de T-163

| # | Llamada | Defecto (antes) | Estado | Prueba (falla antes, pasa después) |
|---|---|---|---|---|
| F1 | `setgid` nativa (`SYS_SETGID`) | el privilegio lo daba el **egid 0**, no el euid 0: un uid 1001 con gid 0 cambiaba a cualquier gid | arreglada en T-163: proc:3360 (`set_current_gid`, regla de `__sys_setgid`) | TEST 4958 |
| F2 | TEST 26 | pasaba solo gracias a F1 (corría como uid 1001) | movida antes de la TEST 25 (aún root) | TEST 26 |
| F3 | `setpriority` nativa | no miraba el dueño del objetivo: subía el nice de procesos de otros | arreglada: `process/scheduler.rs:165` (`set_one_prio`) | TEST 4957 |
| F4 | `sched_setaffinity` (L 203 y nativa) | no miraba el dueño | arreglada: mod.rs:13152 (`check_same_owner`, vía `puede_planificar` mod.rs:8902) | TEST 4957 |
| F5 | `ioprio_set` nativa | no miraba el dueño (con `which` = 2 o 3, ni el grupo ni el usuario) | arreglada: mod.rs:14300 (`set_task_ioprio`; si un objetivo es ajeno, EPERM y no cambia ninguno) | TEST 4957 |
| F7 | `bind` (L 49 y nativa) | cualquiera ocupaba un puerto menor que 1024 | arreglada: mod.rs:6980 (`CAP_NET_BIND_SERVICE`, EACCES) | TEST 4960 |
| F8 | `open` de `/proc/syscalls`, `/proc/sys/portix/traza`, `/proc/profiler`, `/proc/dbg` para escribir | cualquiera encendía el trazador del núcleo, el profiler y el canal dbg | arreglada: mod.rs:3456 (como tracefs: root) | TEST 4959 |
| F9 | `write` sobre un nodo de `/proc` abierto de solo lectura | el fd no guardaba el modo: se abría `bkl_free` de solo lectura y se escribía, **saltando su puerta de root** | arreglada: mod.rs:1862 (EBADF, también para root) y `process/types.rs:159` | TEST 4959 |
| F6 | `setxattr`, `lsetxattr`, `fsetxattr`, `removexattr`, `lremovexattr`, `fremovexattr` (L 188–199 y nativas) | ningún permiso: cualquiera pone `trusted.*` o `security.*` en ficheros ajenos. El almacén (`XATTR_TABLE`, proc:1827) va por hash de ruta y, en las `f*`, por **número de fd global** (el fd 3 de dos procesos comparte atributos). Nada del núcleo lee esos atributos: no hay escalada | **ticket T-170** (usuario: implementar por inodo con permisos, o EOPNOTSUPP) | — |
| F10 | `GET_MOUSE`, `POLL_KEY` nativas (mod.rs:7387, 7428) | cualquier proceso lee el teclado y el ratón globales, también lo que teclea otro usuario | **ticket T-171** (usuario: solo root ya, como la opción (a) de RFC-0004, o esperar a T-139) | — |

Divergencias que no conceden privilegio (van al **ticket T-172**, éxito sin trabajo o más
cerrado que Linux):

- `prlimit64` con límite nuevo (mod.rs:11213): sin root, EPERM **incluso para bajar el
  límite propio** (Linux lo permite); con root devuelve 0 y **no aplica nada**.
- `setrlimit` (proc:3545): solo `RLIMIT_NOFILE` es real; los demás recursos devuelven 0
  sin efecto.
- `utimensat` (mod.rs:11126) y `utimes`: devuelven 0 y no cambian las fechas.
- `process_madvise` (mod.rs:12895): no hace nada sobre el objetivo y no comprueba el
  acceso (Linux: `PTRACE_MODE_READ` y `CAP_SYS_NICE`); devuelve la suma de longitudes.
- `fchown` (mod.rs:8424): sin root, siempre EPERM; Linux deja al dueño cambiar el grupo a
  uno suyo (`chown` sí lo permite, mod.rs:8392).
- `mknod` de un dispositivo de bloques (mod.rs:10899): EINVAL para todos (Linux: EPERM
  sin root; con root lo crea).
- `seteuid`/`setegid` nativas (proc:3382, 3393): no aceptan el id guardado (Linux sí). Se
  apunta en T-164.

## 2. Inventario por capacidad

| Capacidad (Linux) | Llamadas | ABI | Comprobación en Portix | Estado | Prueba como uid 1001 |
|---|---|---|---|---|---|
| CAP_CHOWN | `chown`, `lchown`, `fchownat` | L 92, 94, 260; nativas | mod.rs:8392 (dueño solo al fsgid), 16039 (`lchown` → `chown`), 11106 (`con_dirfd`) | cerrada | TEST 208, 349, 1215 |
| CAP_CHOWN | `fchown` | L 93; nativa | mod.rs:8424 (sin root siempre EPERM) | cerrada (de más: T-172) | TEST 211, 213 |
| CAP_FOWNER | `chmod`, `fchmod`, `fchmodat`, `fchmodat2` | L 90, 91, 268, 452; nativas | mod.rs:8341 y 8379 (euid 0 o fsuid dueño), 11071 | cerrada | (sin prueba propia de fichero ajeno; la comprobación es la misma que `chown`) |
| CAP_FOWNER | `utimensat`, `utimes` | L 280; nativas | no cambian nada | sin efecto (T-172) | — |
| CAP_FOWNER / CAP_SYS_ADMIN | `*setxattr`, `*removexattr` | L 188–190, 197–199; nativas | ninguna | **ticket T-170** | — |
| CAP_MKNOD | `mknod`, `mknodat` | L 133, 259; nativas | mod.rs:10899 (+12 líneas: dispositivo exige euid 0), 15518 | cerrada | **TEST 4958** (nueva) |
| CAP_SETUID | `setresuid`, `setfsuid` | L 117, 122; nativas | proc:3612, 3323 (regla de Linux) | cerrada | TEST 226, 2301, 996; **4958** (`setfsuid(0)`) |
| CAP_SETUID | `setuid`, `seteuid` nativas | N | proc:3347 (ignora el guardado: T-164), 3382 | cerrada (T-164) | TEST 25 |
| CAP_SETUID | `setuid`, `setreuid` | L 105, 113 | sin brazo | ENOSYS | — |
| CAP_SETGID | `setgid` nativa | N | proc:3360 | **arreglada (F1)** | **TEST 4958** |
| CAP_SETGID | `setresgid`, `setfsgid`, `setgroups`, `setegid` | L 119, 123; nativas | proc:3638, 3335, 3593 (solo root), 3393 | cerrada | TEST 231, 2302, 194 |
| CAP_SETGID | `setgid`, `setregid`, `setgroups` | L 106, 114, 116 | sin brazo | ENOSYS | — |
| CAP_SETPCAP | `capset` | L 126; N 212 | sin brazo / ENOSYS explícito | ENOSYS | — |
| CAP_KILL | `kill`, `tkill`, `tgkill`, `rt_sigqueueinfo`, `rt_tgsigqueueinfo`, `pidfd_send_signal` | L 62, 200, 234; nativas | `process/signals.rs:1421` (`veredicto_senal`, T-162) | cerrada | TEST 4953, 4954 |
| CAP_KILL | `rt_sigqueueinfo`, `rt_tgsigqueueinfo`, `pidfd_send_signal` | L 129, 297, 424 | sin brazo | ENOSYS (T-168) | — |
| CAP_SYS_CHROOT | `chroot` | L 161; nativa | `syscall/raiz.rs:112` | cerrada | TEST 953, 1161, 4930 |
| CAP_SYS_ADMIN | `mount`, `umount2` | L 165, 166; nativas | mod.rs:16545, 16573 (`llamador_es_root`, 16510) | cerrada | TEST 4951 |
| CAP_SYS_ADMIN | `pivot_root`, `move_mount`, `open_tree`, `fsopen`, `fsconfig`, `fsmount`, `mount_setattr`, `unshare`, `setns`, `quotactl`, `swapon`, `swapoff`, `lookup_dcookie`, `fanotify_*`, `name_to_handle_at`, `open_by_handle_at`, `bpf`, `perf_event_open`, `add_key`/`request_key`/`keyctl`, `_sysctl`, `nfsservctl` | L | sin brazo (N 196 y 210: ENOSYS explícito) | ENOSYS | TEST 4914 (lista de ENOSYS) |
| CAP_SYS_ADMIN | `sethostname` | nativa | mod.rs:10736 | cerrada | TEST 4956 |
| CAP_SYS_ADMIN | `sethostname`, `setdomainname` | L 170, 171 | sin brazo | ENOSYS (T-168) | — |
| CAP_SYS_ADMIN | `syslog` (salvo READ_ALL y SIZE_BUFFER) | L 103; nativa | `syscall/syslog.rs:212` | cerrada | TEST 988, 989, 1184, 4927 |
| CAP_SYS_ADMIN | `clone`/`clone3` con `CLONE_NEW*` | L 56, 435 | los flags de espacio de nombres se ignoran: no se crea ninguno | sin efecto | — |
| CAP_SYS_ADMIN | `setsockopt` (`SO_MARK`, `SO_PRIORITY` > 6, `SO_BINDTODEVICE`) | L 54; nativa | mod.rs:10605: solo opciones inocuas; el resto EINVAL | cerrada | — |
| CAP_SYS_ADMIN | `ioctl` (`TIOCSTI`, `TIOCSCTTY` robando, `KD*`/`VT*`, `SIOCSIF*`, `FS_IOC_SETFLAGS`) | L 16; nativa | mod.rs:10302: solo UDMABUF, FIOCLEX, TIOCSCTTY, TIOCGPGRP/TIOCSPGRP, TIOCGPTN, TIOCSPTLCK; `tiocsctty` (proc:1392) nunca roba una terminal ajena | cerrada | — |
| CAP_SYS_ADMIN | `fcntl` `F_SETPIPE_SZ` por encima del máximo, `F_SETLEASE` | L 72; nativa | mod.rs:3718: no existen (EINVAL) | cerrada | — |
| CAP_SYS_ADMIN (tracefs) | escribir `/proc/syscalls`, `/proc/sys/portix/traza`, `/proc/profiler`, `/proc/dbg` | `open` | mod.rs:3456 | **arreglada (F8)** | **TEST 4959** |
| CAP_SYS_ADMIN (sysctl) | escribir `process_traces`, `dirty_expire_centisecs`, `pipe_poll_us`, `bkl_free`, `console_batch_us`, `perfil_vida` | `open`, `write` | mod.rs:3456 (open) y 1862 (write sin modo de escritura) | **arreglada (F9)** | TEST 4939, 4941; **4959** |
| CAP_SYS_MODULE | `init_module`, `finit_module`, `delete_module` | nativas (L 175, 176, 313: sin brazo) | mod.rs:7279 (`puede_cargar_modulos`) en 7307, 7336, 14692 | cerrada | TEST 793–795, 1499, 1842, 1843, 4928 |
| CAP_SYS_TIME | `settimeofday`, `clock_settime` | L 164, 227; nativas | mod.rs:12942 (`puede_cambiar_hora`) en 12970, 13215 | cerrada | TEST 531, 1882, 1912, 4944 |
| CAP_SYS_TIME | `adjtimex`, `clock_adjtime` | L 159, 305 | sin brazo | ENOSYS | — |
| CAP_WAKE_ALARM | `timerfd_create`, `timer_create` con relojes `*_ALARM` | L 283; nativas | mod.rs:11320 (relojes 0/1), 13984 (0/1/7) | cerrada (no existen) | TEST 372 |
| CAP_SYS_NICE | `sched_setparam`, `sched_setscheduler`, `sched_setattr` | nativas (L 142, 144, 314: sin brazo) | mod.rs:8928 (`sched_fijar`, EPERM en 8944), 13518; `puede_planificar` mod.rs:8902; tiempo real siempre EPERM | cerrada | TEST 4945; **4957** |
| CAP_SYS_NICE | `setpriority` | nativa (L 141: sin brazo) | `process/scheduler.rs:165` | **arreglada (F3)** | **TEST 4957**; TEST 178 (bajar el nice propio) |
| CAP_SYS_NICE | `sched_setaffinity` | L 203; nativa | mod.rs:13152 | **arreglada (F4)** | **TEST 4957** |
| CAP_SYS_NICE | `ioprio_set` | nativa (L 251: sin brazo) | mod.rs:14300; clase RT exige root | **arreglada (F5)** | **TEST 4957** |
| CAP_SYS_NICE | `migrate_pages`, `move_pages` (`MPOL_MF_MOVE_ALL`), `mbind`, `set_mempolicy` | nativas (L 237, 238, 256, 279: sin brazo) | `syscall/numa.rs:204` (otro uid EPERM), 213 (MOVE_ALL root) | cerrada | TEST 4921 |
| CAP_SYS_RESOURCE | `setrlimit`, `prlimit64` | L 302; nativas (L 160: sin brazo) | proc:3545 (NOFILE: subir el máximo exige root); mod.rs:11213 (nuevo límite: EPERM sin root, sin aplicar con root) | cerrada (de más y sin efecto: T-172) | — |
| CAP_IPC_LOCK | `mlock`, `mlockall`, `mlock2` | nativas (L 149, 151, 325: sin brazo) | mod.rs:12785, 12793, 14237: sin efecto (no hay intercambio) | sin efecto | TEST 4918 |
| CAP_SYS_PTRACE | `ptrace`, `process_vm_readv`, `process_vm_writev`, `pidfd_getfd`, `kcmp` | L 101, 310, 311; nativas (L 312, 438: sin brazo) | `syscall/acceso_proceso.rs:31` (`comprobar`) en mod.rs:16235, 13340, 13108; `syscall/vm_remoto.rs:75` | cerrada | TEST 4948, 4949, 4931 |
| CAP_SYS_PTRACE | `process_madvise` | nativa | ninguna (no hace nada) | sin efecto (T-172) | — |
| CAP_SYS_RAWIO | `REG_IRQ`, `IOPORT`, `IOREAD`, `IOWRITE`, `MMAP_DEVICE` | nativas | mod.rs:5555 (`puede_tocar_hardware`) en cada una | cerrada | TEST 4943 |
| CAP_SYS_RAWIO | `iopl`, `ioperm`, `modify_ldt` | L 172, 173, 154 | sin brazo | ENOSYS | — |
| CAP_SYS_RAWIO (dispositivo) | `GET_MOUSE`, `POLL_KEY` | nativas | ninguna | **ticket T-171** | — |
| CAP_SYS_BOOT | `reboot`, `kexec_load`, `kexec_file_load` | L 169, 246, 320 | sin brazo | ENOSYS | — |
| CAP_SYS_PACCT | `acct` | L 163 | sin brazo | ENOSYS | — |
| CAP_SYS_TTY_CONFIG | `vhangup` | L 153 | sin brazo | ENOSYS | — |
| CAP_NET_BIND_SERVICE | `bind` a un puerto < 1024 | L 49; nativa | mod.rs:6980 | **arreglada (F7)** | **TEST 4960** |
| CAP_NET_RAW | `socket(AF_PACKET)`, `SOCK_RAW` | L 41; nativa | mod.rs:6906: dominios 1/2/10 y tipos 1/2/5; el resto EINVAL | cerrada (no existen) | — |
| CAP_NET_ADMIN | `ioctl` `SIOCSIF*`, `setsockopt` `SO_MARK` | L 16, 54 | no existen (ver arriba) | cerrada | — |
| CAP_AUDIT_*, CAP_MAC_*, CAP_BPF, CAP_PERFMON, CAP_CHECKPOINT_RESTORE, CAP_LEASE, CAP_LINUX_IMMUTABLE, CAP_BLOCK_SUSPEND | `bpf`, `perf_event_open`, `fcntl F_SETLEASE`, `FS_IOC_SETFLAGS`, `epoll` `EPOLLWAKEUP`, auditoría, LSM | L | sin brazo o sin la opción | ENOSYS / no existen | — |
| (ninguna) | `prctl` | L 157; nativa | mod.rs:8966: solo NAME, DUMPABLE y PDEATHSIG (sin efecto) y `PR_SET_PTRACER`; el resto EINVAL | cerrada | TEST 266, 4948 |
| (ninguna) | `setpgid`, `setsid` | L 109, 112; nativas | proc:3446, 3498 (regla de Linux, no hay capacidad) | cerrada | — |

## 3. Resumen

- **Arregladas en T-163:** 7 (F1, F3, F4, F5, F7, F8, F9), con las TEST 4957–4960; las
  cuatro fallan antes del cambio y pasan después
  ([`antes.md`](antes.md), [`despues.md`](despues.md)).
- **Tickets para el usuario:** T-170 (xattr), T-171 (teclado y ratón), T-172 (éxito sin
  trabajo o más cerrado que Linux). `seteuid`/`setegid` se apuntan en T-164.
- **ABI Linux:** 52 llamadas con capacidad tienen brazo y todas comprueban; 85 no tienen
  brazo y dan ENOSYS (fallan cerradas). T-168 recoge las cinco que deberían existir.
- **Sin prueba como uid 1001** quedan solo las que no existen o no tienen efecto, y
  `chmod`/`fchmod` sobre un fichero ajeno (la comprobación es la misma que la de `chown`,
  que sí tiene prueba).
