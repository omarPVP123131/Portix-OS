# T-076 · Parte 1: `kernel/src/syscall/mod.rs` partido por familias

RFC-0026 §2, §3 y §5. Primera parte de T-076: se parte `syscall/mod.rs` en `linux/`, `portix/` y una
parte común con un fichero por familia, sin renombrar nada y sin cambiar lo que hace. Los nombres pasan
al inglés en la parte 2, con el mismo método que T-261.

## Antes

`kernel/src/syscall/mod.rs` tenía **17 476 líneas** y estaba congelado en `scripts/deuda_tamano.txt`
(T-260). Mezclaba en un solo fichero los dos despachadores (el nativo de Portix y el traductor de
Linux), la tabla de traducción de 624 líneas y unas 450 llamadas al sistema de todas las familias:
ficheros, memoria, procesos, señales, tiempo, sockets, ioctl, DRM y `ptrace`. Los 14 submódulos que ya
había (`futex`, `cerrojos`, `xattr`, `montaje`…) no se tocan en esta parte.

## Cambio

**`syscall/mod.rs` → 43 ficheros (más los `mod.rs` de `linux/` y `portix/`), el mayor de 751 líneas.** `mod.rs` se queda con lo que comparten
las dos entradas: las ayudas de memoria de usuario, las declaraciones, la última llamada anotada, el
aparcamiento de procesos detenidos y las marcas de rebobinado (293 líneas). Cada fichero se declara
con `mod x;` y se reexporta con un glob a la medida de lo más visible que tiene (`pub use x::*;`,
`pub(crate) use x::*;` o `use x::*;`), así
que las rutas `crate::syscall::…` siguen igual y no cambia ninguna llamada fuera de `syscall/`.

**Qué va a cada sitio.** El despachador nativo llega a casi todas las llamadas, y el traductor de Linux
cae en él para los números que coinciden. Por eso la división es así:

- `linux/` es la capa de traducción. Lo que solo existe para la ABI de Linux.
- `portix/` es lo que solo tiene la ABI nativa.
- La parte común son las implementaciones que usan las dos.

Los adaptadores `sys_linux_*` siguen junto a su familia (`signal.rs`, `epoll.rs`, `poll.rs`,
`statfs.rs`).

| Fichero | Líneas | Qué tiene |
|---|---|---|
| `linux/dispatch.rs` | 283 | entrada de Linux: traza `STRACE_PREFIJO`, cerrojo grande, llamadas sin cerrojo, salida |
| `linux/table.rs` | 627 | `linux_syscall_match`: número de Linux → implementación |
| `portix/dispatch.rs` | 430 | `syscall_dispatch`, `syscall_dispatch_core` y `TOPE_BLOQUEO_TICKS` |
| `portix/ipc.rs` | 104 | `send` y `recv` |
| `portix/hardware.rs` | 309 | IRQ, puertos, `ioread`/`iowrite`, `mmap_device`, lectura de dispositivos |
| `portix/input.rs` | 113 | ratón, `poll_key`, datos del framebuffer |
| `portix/modules.rs` | 166 | módulos cargables: `init_module`, `delete_module`, `query_module`, `finit_module` |
| `exit.rs` | 203 | `exit`, `exit_group` y la salida de un hilo |
| `write.rs` | 427 | `write` y el búfer del teclado |
| `read.rs` | 601 | `read`, la espera en tuberías y la escritura en ramfs |
| `console_input.rs` | 417 | stdin del núcleo, dueño del teclado y su bombeo |
| `open.rs` | 641 | `open` en ramfs, procfs y devfs, `openat`, `openat2` |
| `fd.rs` | 425 | `close`, `dup*`, `fcntl`, `lseek`, `pipe*`, `close_range`, `flock` |
| `path.rs` | 189 | base de `dirfd`, resolución con el directorio actual y la raíz |
| `permissions.rs` | 250 | la credencial y los `permiso_*` con la regla de Linux |
| `stat.rs` | 482 | `stat`, `fstat`, `lstat`, `fstatat`, `statx` |
| `statfs.rs` | 262 | `statfs`, `statvfs`, `statmount`, `listmount`, `mount` y `umount2` |
| `dir.rs` | 399 | `getdents*`, `mkdir*`, `rmdir`, `getcwd`, `chdir`, `fchdir`, `mknod*` |
| `links.rs` | 304 | `unlink*`, `rename*`, `link*`, `symlink*`, `readlink*` |
| `attrs.rs` | 499 | `chmod*`, `chown*`, `utimensat`, `utimes`, `access*`, `truncate` |
| `file_io.rs` | 517 | `readv`/`writev`, `pread`/`pwrite` y variantes, `fsync`, `sync*`, `fadvise64`, `fallocate`, `readahead` |
| `splice.rs` | 584 | `copy_file_range`, `splice`, `tee`, `vmsplice`, `sendfile` |
| `mmap.rs` | 751 | `brk`, `mmap`, `munmap` y las proyecciones compartidas |
| `memory.rs` | 671 | `mprotect`, `mremap`, `madvise`, `mlock*`, `mincore`, memfd, NUMA, `process_vm_*` |
| `exec.rs` | 707 | `execve`, `execveat` y el candidato de `exec` |
| `perfil_exec.rs` | 141 | el reparto del tiempo de `execve` (era un módulo interno de `mod.rs`) |
| `task.rs` | 602 | `fork`, `clone*`, `wait*`, `kill`, `tgkill`, rebobinado, `prctl`, pidfd, `kcmp`, `arch_prctl` |
| `limits.rs` | 164 | `getrlimit`, `setrlimit`, `prlimit64`, `getrusage` |
| `identity.rs` | 377 | pid, tid, uid y gid, grupos, `uname`, nombre de máquina, `sysinfo`, `getrandom`, `capget` |
| `sched.rs` | 493 | ceder la CPU, dormir, políticas, prioridades, afinidad, `ioprio` |
| `signal.rs` | 504 | `sigaction`, máscaras, pendientes, `pause`, `sigaltstack`, colas de señales |
| `time.rs` | 692 | relojes, `nanosleep`, `gettimeofday`, `setitimer`, timerfd, temporizadores POSIX |
| `poll.rs` | 478 | `poll`, `ppoll`, `select`, `pselect6` |
| `epoll.rs` | 295 | `epoll_*` |
| `notify.rs` | 185 | eventfd, signalfd, inotify |
| `futex_calls.rs` | 538 | `futex`, `futex_waitv`, lista robusta (las colas siguen en `futex.rs`) |
| `socket.rs` | 722 | `socket`, `bind`, `connect`, `listen`, `accept*`, `socketpair`, opciones y nombres |
| `socket_io.rs` | 555 | `sendto`, `recvfrom`, `sendmsg`, `recvmsg`, `recvmmsg` |
| `ioctl.rs` | 413 | `ioctl` y pseudoterminales |
| `drm.rs` | 366 | los ioctl de DRM |
| `mqueue.rs` | 248 | `mq_*` |
| `ptrace.rs` | 325 | `ptrace` |

El corte lo hace un guion: una lista de rangos de líneas del original, cada uno con su destino. El
corte retrocede sobre los comentarios y atributos pegados al primer ítem, así que la documentación
sigue a su ítem. El guion comprueba que cada línea del original va a parar exactamente a un fichero.

**Lo único que cambia en el texto del código:**

- 331 definiciones privadas que ahora se usan desde otro fichero pasan a `pub(super)`. En `linux/` y
  `portix/` pasan a `pub(in crate::syscall)`. Lo mismo ocurre con un campo (`Credencial::uid`, que lee
  `xattr.rs`). La visibilidad no sale de `syscall`.
- `perfil_exec` deja de ser un módulo interno y pasa a su propio fichero. Se le quitan los 4 espacios
  de sangría y su comentario `///` pasa a `//!`. Sigue siendo `crate::syscall::perfil_exec`, que se usa
  24 veces fuera de `syscall/`.
- Ningún fichero nuevo tiene deuda de `// SAFETY:`. Heredan el
  `#![deny(clippy::undocumented_unsafe_blocks)]` de `syscall/mod.rs`.

**Arreglo de paso (T-261 en la imagen desechable).** `cargo check` con `--cfg portix_tlb_fault_test`
dejó ver que T-261 había roto esa variante, que no compila ninguna build normal ni la CI:

- Tres brazos de prueba (495–497) seguían llamando a los nombres viejos `exec_test_propiedad_ocupada`,
  `exec_test_retener_propiedad` y `exec_test_sin_acuse`.
- Cuatro estáticas de prueba de `process/dispatch.rs` y `process/exec.rs` eran privadas, pero las usa
  `process/thread.rs`.

Ahora los brazos usan `exec_test_ownership_busy`, `exec_test_hold_ownership` y `exec_test_no_ack`, y
las estáticas son `pub(super)`. La variante vuelve a compilar.

**Herramientas y documentos:**

- `scripts/abi_inventario.py` busca `syscall_dispatch_core` y `linux_syscall_match` en el fichero del
  módulo `syscall` en que estén, sin mirar la visibilidad. El JSON dice en qué fichero está la tabla.
  Da los mismos números que antes: 302 brazos nativos y 193 llamadas de Linux traducidas de 375.
- `docs/ABI_SYSCALLS.md` y su plantilla en `generar_abi_doc.py` citan `portix/dispatch.rs`,
  `linux/table.rs` y `linux/dispatch.rs`.
- Las pruebas de anfitrión que leían `syscall/mod.rs` leen ahora el módulo entero con
  `rust_source.read_module`: `test_t033_exec_frame_host`, `test_t033_exec_rollback_host`,
  `test_t033_tlb_reclamation` y `test_sonda_t023`. `test_t033_exec_owner_host` busca la estática ya
  con `pub(super)`.
- Citas `fichero:línea` de los documentos vigentes, que ahora apuntan a la función (17 citas en total):
  - RFC-0025: 7 citas;
  - RFC-0023: 1;
  - RFC-0010: 1;
  - RFC-0007: 1;
  - `docs/STORAGE.md`: 7.

  Varias ya estaban desfasadas antes de esta parte; por ejemplo, una apuntaba a una llave de cierre.
  También se actualizan las menciones sueltas de `syscall/mod.rs` en `BASH_Y_TERMINAL.md`,
  `LINEA_BASE.md`, `STORAGE.md` y `COMPILACION_GUI_LINUX.md`.
- Deudas:
  - `deuda_tamano.txt`: 37 → 36 ficheros.
  - `deuda_nombres.txt`: las entradas por fichero bajan de 11 105 a 10 820. Un nombre congelado sigue
    a su código y no se repite si ya estaba congelado en otro fichero.
  - El conjunto de nombres distintos baja de 5 740 a 5 736. Son los tres nombres viejos de los brazos
    de prueba y `_lineas` de `abi_inventario.py`.

## Prueba

- **El texto del código es el mismo.** Se compararon las líneas con contenido de `syscall/mod.rs` en
  HEAD con las de los ficheros nuevos, quitando lo que añade el corte (cabeceras, `use super::*;`,
  declaraciones, visibilidad y la sangría de `perfil_exec`). No falta ni sobra ninguna línea, salvo
  `pub mod perfil_exec {` y su `}`.
- **Las trazas no pueden cambiar:** los literales de cadena son los mismos, 482 antes y 482 después.
- **Compilación y herramientas:**
  - `cargo check` del núcleo, normal y con `--cfg portix_tlb_fault_test`;
  - `scripts/build.py`;
  - `code_order.py`, `verificar_reglas.py` y `check_repo.py` (886 pruebas de anfitrión).
- **Suite en QEMU:** `--trozo base` en local; la suite completa la certifica la CI del commit
  (`[suite completa]`).

## Resultado

- Ningún fichero de `syscall/` pasa de 800 líneas. El mayor es `mmap.rs`, con 751. `mod.rs` baja de
  17 476 líneas a 293.
- En local pasan:
  - `cargo check`, normal y con `--cfg portix_tlb_fault_test`;
  - `build.py`;
  - `clippy_safety.py`;
  - `check_repo.py` (886 pruebas de anfitrión; nombres: 10 820 entradas en 427 ficheros; tamaño: 36
    ficheros).
- `--trozo base` da **187/187/0**.
- Suite completa en la CI: **3293/3293/0**, run 50570553129, `01e509c`, con todos los jobs en verde al
  primer intento.
- Los nombres en español de la zona pasan al inglés en la parte 2. Eso incluye los de los submódulos
  `cerrojos`, `sueno`, `robusta`, `raiz`, `acceso_proceso`, `montaje`, `vm_remoto` y `perfil_exec`.
