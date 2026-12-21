# RFC-0025 · Credenciales en las llamadas que actúan sobre otros procesos o sobre el sistema (urgente)

- **Estado:** Aprobada (2026-12-07: todas las recomendaciones; urgente tras T-104)
- **Etapa:** 0 (urgente, como la excepción de T-056/T-057)
- **Depende de:** RFC-0002 (la promesa), RFC-0004 (llamadas privilegiadas de hardware)
- **Tickets:** T-159 … T-165, T-170, T-173, T-175, T-186, T-187, T-189 … T-191, T-210, T-211
- **Sustituye / absorbe:** — (nueva: el agujero apareció revisando las pruebas en T-104)
- **Creada:** 2026-12-07 (commit `d3620dc`) · **Última revisión:** 2026-12-07

## Resumen

Siete llamadas no comprueban quién llama: cualquier usuario puede tomar el control de un proceso de root
con `ptrace`, montar y desmontar sistemas de ficheros o matar a cualquier proceso. Se propone cerrarlo en la etapa 0 con
comprobaciones que fallan cerradas y una prueba por llamada, ejecutada como uid 1001, que hoy falla.

## Problema

RFC-0004 cerró las llamadas de hardware. Al revisar las pruebas que prometen de más (T-104), TEST 2977
resultó montar un ramfs en `/mnt` y recibir 0 ejecutándose como uid 1001: la suite baja a ese uid en
`userland/bin/test_posix/src/suite/tests_0022_0058.rs:197` (desde T-270), antes de la TEST 25. Al leer el núcleo (commit `9428e86`)
aparecen estas llamadas sin ninguna comprobación de credenciales:

| Llamada | Dónde | Qué puede hacer hoy un usuario sin privilegios |
|---|---|---|
| `ptrace` | `kernel/src/syscall/ptrace.rs:43` | `ATTACH`, `PEEK`/`POKE`, `GETREGS`/`SETREGS`, `CONT` y `KILL` sobre **cualquier** pid, también uno de root. Puede reescribir el código o los registros de un proceso de root, así que escala a root |
| `ptrace` `POKE` | `kernel/src/mem/paging/user_access.rs:297` (`write_remote`) | escribe en el marco físico sin romper el COW. Una página compartida tras `fork` se cambia también en el otro proceso. Está deducido del código; todavía no hay prueba |
| `mount` | `kernel/src/syscall/mount.rs:144` | montar un ramfs vacío encima de `/etc` o `/bin` (por ejemplo para suplantar `/bin/sh`). Un tipo desconocido se convierte en ramfs sin avisar |
| `umount2` | `kernel/src/syscall/mount.rs:236` | desmontar cualquier cosa salvo `/` (por ejemplo `/tmp` o `/dev/shm`) |
| `kill` | `kernel/src/syscall/task.rs:267` → `kernel/src/process/signals/posix_api.rs:233` | enviar cualquier señal a cualquier proceso; `kill(-1, 9)` mata a todos salvo al pid 1. Falta comprobar si el pid 1 está protegido y qué pasa si muere |
| `sethostname` | `kernel/src/syscall/identity.rs:274` | cambiar el nombre de la máquina |
| `pidfd_getfd` | `kernel/src/syscall/task.rs:479` | copiar cualquier descriptor abierto de otro proceso, por ejemplo un fichero que root tenga abierto |
| `kcmp` | `kernel/src/syscall/task.rs:443` | comparar objetos del núcleo de otros procesos (fuga de información menor) |

Las que **sí** comprueban: `process_vm_readv`/`writev` (`kernel/src/syscall/remote_vm.rs`, regla de Linux
`PTRACE_MODE_ATTACH_REALCREDS`), `setrlimit`, `setgroups`, `chmod`/`chown`, el reloj (T-103) y las de
hardware (RFC-0004). Este recorrido es manual, sobre 40 llamadas; no es un inventario completo.

## Propuesta (opciones)

**1. ¿Quién puede usar `ptrace` sobre otro proceso?**

| | Qué | A favor | En contra |
|---|---|---|---|
| a | Regla clásica de Linux: mismo uid real y el objetivo no cambió de credenciales, o root | lo que espera todo programa | un programa comprometido lee cualquier otro proceso del mismo usuario (claves, sesiones SSH) |
| b | **Solo sobre los propios descendientes** (o sobre quien lo autorice con `PR_SET_PTRACER`), o root. Es el modo 1 de Yama, que Ubuntu y Fedora traen por defecto | `dbg programa` (fork + `TRACEME`) sigue funcionando; `dbg -p` funciona con root | `dbg -p` sobre un proceso propio no hijo exige root |
| c | Solo root | lo más cerrado | la depuración normal exige root |

Recomendación: **(b)**, fija y sin sysctl para relajarla (como las mitigaciones: nunca desactivables).
`TRACEME` solo deja trazar al padre real. Fuente: [Yama, ptrace_scope](https://www.kernel.org/doc/html/latest/admin-guide/LSM/Yama.html).

**2. `POKE` sobre páginas de solo lectura o compartidas.** (a) Como Linux (`FOLL_FORCE`): se escribe, pero
en una copia privada del proceso objetivo (se rompe el COW). (b) Rechazar escribir en páginas sin
permiso de escritura, lo que impide poner puntos de parada en el código y rompe `dbg`.
Recomendación: **(a)**.

**3. `mount` y `umount2`.** (a) Solo root ya; en Linux hace falta `CAP_SYS_ADMIN`. (b) Root más montajes
de usuario declarados (estilo `user` en fstab). Además, un tipo desconocido devuelve `ENODEV` en vez de
convertirse en ramfs. Recomendación: **(a) + `ENODEV`**; los montajes de usuario, si hacen falta, con su RFC.

**4. `kill`.** La regla de Linux: el uid real o efectivo de quien envía debe coincidir con el uid real o
guardado del objetivo, o el remitente es root; `SIGCONT` vale dentro de la misma sesión. El pid 1 solo
recibe las señales para las que instaló un manejador, ni siquiera de root (Linux hace lo mismo).
Recomendación: **regla de Linux + pid 1 protegido**.

**5. El resto.** `sethostname`, solo root. `pidfd_getfd` exige la misma regla que `ptrace` (pregunta 1) y
`kcmp`, la de lectura. Recomendación: **sí**.

**6. Inventario sistemático.** Recorrer todas las llamadas que en Linux exigen un privilegio
(capabilities(7)) y añadir una prueba como uid 1001 para cada una. Opciones: (a) dentro de esta RFC, en
la etapa 0; (b) dentro de T-151 (inventario de lo que el núcleo promete de más); (c) en la etapa A.
Recomendación: **(a)**. Este recorrido manual ya encontró siete llamadas; puede haber más.

**7. Cuándo.** (a) Excepción urgente, como T-056/T-057: justo después del commit de T-104 y antes de T-106.
(b) En la etapa A con el resto de agujeros. Recomendación: **(a)**.

## Lo que NO se copia de Linux (y por qué)

- **Las capabilities (`CAP_*`) troceadas.** Hasta las concesiones de RFC-0009 el modelo es root o no root,
  coherente con RFC-0004 (c).
- **Un sysctl para relajar `ptrace`** (`ptrace_scope` 0). Una protección que se puede apagar acaba
  apagada.

## Preguntas para el usuario

Ninguna abierta.

## Decisiones

- **2026-12-07 · Registro.** El usuario eligió una RFC nueva urgente, en la etapa 0, antes de seguir con T-106.
  No se parchea nada hasta que se apruebe.
- **2026-12-07 · Preguntas 1–7, todas con la recomendación.** (1) `ptrace` solo sobre los propios
  descendientes, sobre quien lo autorice con `PR_SET_PTRACER`, o con root; fijo, sin sysctl (T-159).
  (2) `POKE` escribe en una copia privada del objetivo (T-160). (3) `mount`/`umount2` solo con root y
  `ENODEV` para un tipo desconocido (T-161). (4) `kill` con la regla de Linux y el pid 1 protegido
  también frente a root (T-162). (5) `sethostname` solo con root; `pidfd_getfd` con la regla de
  `ptrace` y `kcmp` con la de lectura (T-159, T-162). (6) Inventario sistemático aquí, en la etapa 0
  (T-163). (7) Excepción urgente, como T-056/T-057: tras el commit de T-104 y antes de T-106.
- **2026-12-07 · Detalles de T-159 tomados sin pregunta (revisables).** El pid 0 sigue significando «yo
  mismo» en `PEEK`/`POKE`/`GETREGS`/`SETREGS` (extensión de Portix). `TRACEME` vale una vez por proceso y
  da `EPERM` sin padre vivo o si quien lo pide tiene privilegio y su padre no. `PR_SET_PTRACER` se guarda
  en el líder del grupo: no se hereda en `fork` y `exec` lo conserva.
- **2026-12-07 · Hallazgos registrados.** El `setuid` nativo deja el uid guardado en 0 cuando lo llama
  root (T-164) y `mprotect(PROT_WRITE)` sobre código heredado por `fork` escribe en el marco del padre
  (T-165). Entran en esta RFC, etapa 0, P0, por ser agujeros de credenciales y de aislamiento.
- **2026-12-08 · Detalles de T-162 tomados sin pregunta (revisables).** El pid 1 descarta también
  las señales que ignora (`SIG_IGN`), pero conserva en cola una señal bloqueada, como Linux. Para que la
  prueba vea esa cola, `/proc/<pid>/status` trae `SigPnd`, `ShdPnd` (siempre 0), `SigBlk`, `SigIgn` y
  `SigCgt`. `rt_tgsigqueueinfo` nativa pasa por la regla de `kill`, pero sigue ignorando el `siginfo` y el tid (T-169).
- **2026-12-08 · Hallazgos de T-162 registrados.**
  - El pid 1 no llega a ejecutarse: el núcleo lo deja bloqueado (T-166, hecho: ya corre y recoge a los huérfanos).
  - `ptrace` `PEEK`/`POKE` pueden dar `ESRCH` por un `try_lock` (T-167).
  - Faltan cinco llamadas en la ABI Linux y `SETDOMAINNAME` en la nativa (T-168).
- **2026-12-10 · Permisos de ficheros (T-189, hallazgo de T-187).** `access` ya decía la verdad, pero
  `open`, `execve`, crear, borrar y renombrar no la aplicaban. El usuario eligió un ticket P1 en la
  etapa 0, uno solo, que incluye:
  - el modo de `open`, `creat` y `mkdir` (si `execve` pide x y el modo se ignora, lo que escriben
    `portix-cc` o tcc no se puede ejecutar);
  - el bit sticky de `/tmp`.

  Detalles tomados sin pregunta (revisables):
  - `stat`, `readlink`, los xattr, `chmod`, `chown` y `utimes` no miran todavía la x del camino;
  - `/proc` no se mira;
  - `shm_open` y `sem_open` de portix-rt siguen creando con 0666.
- **2026-12-11 · La IPC nativa en contexto de interrupción (T-186).** El usuario eligió:
  - rutas atómicas y aviso aplazado (la IRQ solo suma; el tick lo entrega con `try_lock` o lo hace el
    `recv` del proceso);
  - probar el punto 3 con un contador de tomas con espera en `/proc/ipc`;
  - escribir las líneas de la serie de `send`/`recv` solo con la traza activa;
  - con el buzón lleno, perder el aviso y contarlo.

  Detalles tomados sin pregunta (revisables):
  - el gancho de prueba `irq1_con_cerrojo` en `/proc/ipc` (solo root) se queda en el núcleo;
  - el camino sin ruta del teclado sigue tomando la tabla desde la IRQ (T-191).

  Hallazgos registrados: ninguna señal despierta a un proceso bloqueado en `SYS_RECV` (T-190) y el
  del teclado (T-191).
- **2026-12-11 · La IRQ 1 sin ruta y el lector del teclado (T-191).** El usuario eligió:
  - despertar al lector con `try_lock` de la tabla y, si está ocupada, dejarlo al tick, que
    reintenta (sin pérdida; como mucho un tick de retraso);
  - incluir el bombeo del terminal del escritorio desde el tick, que llama a la misma función;
  - probarlo ampliando el contador de T-186 (`cerrojos_con_espera_en_aviso_irq`) a todo el
    manejador de las IRQ 1 y 12;
  - arreglar también aquí el EOF falso de `read` de stdin y `/dev/tty`, que estas pruebas
    sacaron: al bloquearse con otro proceso listo devolvía 0; ahora la llamada se rebobina
    (`SYSCALL_RESTART`) y, si no puede (`readv`), espera en `hlt` sin ceder la CPU.

  Detalles tomados sin pregunta (revisables):
  - el gancho de prueba `irq1_con_tabla` en `/proc/ipc` (solo root) se queda en el núcleo;
  - `read` de stdin mira otra vez si hay datos ya registrado y bloqueado (un carácter llegado en
    ese hueco dejaba al lector dormido hasta la tecla siguiente);
  - el bombeo del tick solo corre con el terminal del escritorio: ninguna prueba de la suite lo
    ejercita.
- **2026-12-12 · Las señales y las esperas sin plazo (T-190).** El usuario eligió:
  - una marca de espera interrumpible en el proceso: `kill` solo despierta a las esperas que la
    llevan y las internas del núcleo no se tocan;
  - revisar y arreglar todas las esperas sin plazo con el defecto: `SYS_RECV`, `waitpid` y la
    lectura de la consola, cada una con su prueba que falla antes;
  - incluir los futex: `SIGKILL` saca al momento a un futex sin plazo y su entrada de la tabla se
    vacía al despertar.

  Detalles tomados sin pregunta (revisables):
  - dos valores de la marca: cualquier señal entregable (`SYS_RECV`, `waitpid`, consola,
    `FUTEX_WAIT`, `futex_waitv`) o solo `SIGKILL` (`FUTEX_LOCK_PI`, que solo miraba `SIGKILL`);
  - las señales de parada con la acción por defecto no despiertan;
  - `SYS_RECV` despertado por una señal vuelve 0 (sin mensaje), como ya hacía al despertar sin
    mensaje; `recv_message` de portix-rt ya repetía con 0.

  Hallazgo y arreglo: un huérfano no cambiaba de padre (su `getppid` seguía dando el pid muerto) y,
  al terminar, se quedaba Zombie para siempre con todo su espacio de direcciones (la TEST 4995 deja
  uno y la 4904 fallaba por sus páginas COW). Se habló de cómo hacerlo mejor que Linux, que los
  pasa a init o a un subreaper. El usuario eligió:
  - en T-190, sin init: al morir un proceso, sus hijos vivos pasan a `ppid` 0 (como los lanzados
    desde la consola) y se recogen solos al terminar, y los que ya son Zombie se recogen en ese
    momento; los detenidos reciben `SIGHUP` y `SIGCONT` al morir el padre, no al recogerlo;
    `getppid` da 0 (TEST 4999); desde T-166, con init corriendo de verdad (decisión del
    usuario del 2026-12-14), los hijos vivos y los Zombie pasan al pid 1, como en Linux, y los
    recoge init; sin init (modo degradado) sigue lo de T-190;
  - que un Zombie sea solo un registro, con la memoria liberada al salir: T-207 (P1);
  - `PR_SET_CHILD_SUBREAPER` para un supervisor propio: T-208 (P3).
- **2026-12-14 · Hallazgo de la CI de T-207 → T-210 (P1).** La TEST 4977 se colgó con un `SIGKILL`
  pendiente para siempre. El despachador solo entrega señales si la syscall vuelve por su marco, y
  un proceso que sale de cada syscall cediendo la CPU vuelve siempre por un cambio de contexto. El
  usuario eligió un ticket propio y entregar solo `SIGKILL` en la vuelta tras el cambio de contexto:
  no tiene manejador ni marco de usuario. Las demás señales esperan, como antes, a una salida de
  syscall sin cambio de contexto o a un tick en Ring 3.
- **2026-12-14 · Las demás señales → T-211 (P1, antes de T-090).** El usuario eligió entregarlas
  también en la vuelta tras el cambio de contexto: manejador, terminar e ignorar. La parada es
  exacta: si la señal detiene al proceso, `reanudar_en_usuario` devuelve otro marco y el stub de
  ensamblador cambia a él (o espera en `hlt`, como el despachador); el proceso no vuelve a Ring 3.
  Las syscalls rebobinadas no se tocan: al reejecutarse ven la señal y deciden `EINTR` o reinicio.
  Tres pruebas: manejador con el resultado intacto, `SIGTERM` por defecto y `SIGSTOP`/`SIGCONT`.
  Hecho en T-211: los dos despachadores anotan si la syscall que cedió la CPU dejó el RIP
  rebobinado, y el gancho, con esa marca, solo entrega `SIGKILL`. Al probarlo, una vuelta con
  `write` o `uptime` ya entregaba la parada a la salida; la prueba de la parada solo duerme.

## Criterio de aceptación

Una prueba en la suite, ejecutada como uid 1001, que falla antes del cambio (la salida se guarda en
`docs/evidencias/`) y pasa después:

- `ptrace` `ATTACH`/`PEEK`/`POKE` sobre un proceso de root o ajeno da `EPERM`;
- un `POKE` en el hijo no cambia la memoria del padre;
- `mount` y `umount2` dan `EPERM`;
- `kill` a un proceso de otro uid y `kill(1, 9)` dan `EPERM`;
- `sethostname` da `EPERM`;
- `pidfd_getfd` de un proceso ajeno da `EPERM`.

## Historial

| Commit | Cambio |
|---|---|
| `d3620dc` | RFC nueva, en discusión: siete llamadas sin credenciales encontradas en T-104 |
| `a49bc00` | Aprobada con todas las recomendaciones; tickets T-159 … T-163 |
| `4c14100` | T-159 y T-160 hechos: `ptrace`, `pidfd_getfd` y `kcmp` con credenciales; `POKE` en una copia privada; certificado 3106/3106/0 en la run 47959439438 |
| `9e1ad7e` | T-161 hecho: `mount` y `umount2` solo para root (`EPERM`), tipo desconocido `ENODEV`, sin tipo `EINVAL`; certificado 3108/3108/0 en la run 47992214667 |
| `11171d3` | T-162 hecho: `kill` y las otras cuatro vías de envío con la regla de Linux (`EPERM`), `kill(-1)` solo a los propios, el pid 1 descarta las señales sin manejador, `sethostname` solo para root; certificado 3112/3112/0 en la run 48003327711 |
| `a1d6d80` | T-163 hecho (pregunta 6): inventario en `docs/evidencias/t163/inventario.md`; siete puertas cerradas (`setgid`, `setpriority`, `sched_setaffinity`, `ioprio_set`, `bind` < 1024, nodos de control de `/proc`, `write` en `O_RDONLY`); tickets T-170, T-171, T-172; certificado 3116/3116/0 en la run 48109571517 (sobre `84d2001`, el mismo árbol) |
| `e627566` | T-164 hecho: `setuid` con la regla de Linux (root cambia real, efectivo y guardado; sin root, al real o al guardado), `seteuid`/`setegid` aceptan el guardado; certificado 3118/3118/0 en la run 48128567128 |
| `cda57e0` | T-165 hecho: `mprotect(PROT_WRITE)` sobre código heredado por `fork` copia al escribir, en los dos sentidos (el defecto de T-160 por otra vía); certificado 3120/3120/0 en la run 48139823836 |
| `89a7477` | T-173 hecho: `SYS_SEND` (IPC nativa) con la regla de credenciales de `kill`; sin root y sin uid en común, `EPERM` y nada encolado (TEST 4967); certificado 3123/3123/0 en la run 48170174134 |
| `1f8a3be` | T-190 hecho: marca de espera interrumpible; `SIGKILL` y las señales con manejador despiertan `SYS_RECV`, `waitpid`, la lectura de la consola y los futex sin plazo (TEST 4993…4998); los huérfanos pasan a `ppid` 0 y se recogen solos (TEST 4999); certificado 3159/3159/0 en la run 49033149233 (reintento `05f1072`) |
| `bb4f7ea` | T-210 hecho: `reanudar_en_usuario` entrega un `SIGKILL` pendiente al proceso que vuelve a usuario por un cambio de contexto (TEST 5003); era el cuelgue de la TEST 4977 en la CI de T-207; certificado 3163/3163/0 en la run 49225460269 |
| `5210408` | T-211 hecho: `reanudar_en_usuario` entrega todas las señales (manejador con el resultado intacto, terminar, ignorar y parar); si la señal detiene, devuelve el marco del siguiente proceso y `LIBERAR_SALIENTE` cambia a él; las syscalls rebobinadas quedan marcadas y solo reciben `SIGKILL` (TEST 5004…5006); certificado 3166/3166/0 en la run 49386812990 |
