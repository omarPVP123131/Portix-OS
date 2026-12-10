# T-172 · salida DESPUÉS del cambio

Mismo árbol con el cambio en el núcleo. `headless_runner.py --solo test_posix`, 2026-11-28.
Resumen: TOTAL: 2452 | PASSED: 2450 | FAILED: 2 (T-001 y L2b, que `--solo` no puede cumplir; ver `antes.md`)

## utimensat y utimes (TEST 4970, 4971)

```
[T4970-SONDA] root /tmp/t172_ut: explicito=0 stat=Some((0, 0, 1600000000, 1700000000, 1796925698)) omit=0 futimens=0 now=0 null=0
[T4970-SONDA] root /t172_ut.dat: explicito=0 stat=Some((0, 0, 1600000000, 1700000000, 1796925698)) omit=0 futimens=0 now=0 null=0
[T4970-SONDA] uid=1001 /tmp/t172_ut: explicito=-1 (EPERM) stat=Some((0, 0, 1600000000, 1700000000, 1796925698)) ahora=-13 (EACCES); 0666: explicito=-1 (EPERM) ahora=0 (0) stat=Some((0, 0, 1796925698, 1796925698, 1796925698))
[T4970-SONDA] uid=1001 /t172_ut.dat: explicito=-1 (EPERM) stat=Some((0, 0, 1600000000, 1700000000, 1796925698)) ahora=-13 (EACCES); 0666: explicito=-1 (EPERM) ahora=0 (0) stat=Some((0, 0, 1796925698, 1796925698, 1796925698))
[TEST 4970] utimensat cambia las fechas con la regla de Linux: root fija atime y mtime en ramfs y ext2 (UTIME_OMIT, UTIME_NOW, por fd) y ctime pasa a ahora; uid 1001 en fichero ajeno: explicito EPERM sin cambio, ahora EACCES sin escritura y 0 con ella
[T4971-SONDA] root /tmp/t172_um: utimes=0 stat=Some((0, 0, 1500000000, 1500000001, 1796925698)) null=0 stat=Some((0, 0, 1796925698, 1796925698, 1796925698)) usec_malo=-22 (EINVAL)
[T4971-SONDA] root /t172_um.dat: utimes=0 stat=Some((0, 0, 1500000000, 1500000001, 1796925698)) null=0 stat=Some((0, 0, 1796925698, 1796925698, 1796925698)) usec_malo=-22 (EINVAL)
[T4971-SONDA] uid=1001 /tmp/t172_um: utimes explicito=-1 (EPERM) stat=Some((0, 0, 1500000000, 1500000001, 1796925698))
[T4971-SONDA] uid=1001 /t172_um.dat: utimes explicito=-1 (EPERM) stat=Some((0, 0, 1500000000, 1500000001, 1796925698))
[TEST 4971] utimes cambia las fechas: root fija atime y mtime en ramfs y ext2, NULL pone la hora actual, microsegundos fuera de rango EINVAL; uid 1001 en fichero de root EPERM sin cambio
```

- El contrato `SistemaDeFicheros` (`kernel/src/fs/mod.rs`) tiene una operación nueva, `fijar_tiempos(ruta, atime, mtime, seguir)`. ramfs y ext2 la implementan; la FAT de /boot da EROFS. Fija atime y/o mtime (`None` es el UTIME_OMIT de Linux) y pone ctime a la hora actual.
- `Metadatos` lleva ahora atime y ctime. `stat`, `lstat`, `fstat` y `statx` dan los tres del inodo; antes repetían mtime. ramfs guarda los tres y pone ctime al día con `chmod` y `chown`.
- La regla es la de `vfs_utimes`/`setattr_prepare` de Linux:
  - Un cambio explícito exige ser el dueño (fsuid) o root; si no, EPERM. Cuenta como explícito cualquier fecha dada, o una mezcla de UTIME_NOW y UTIME_OMIT.
  - Poner las dos fechas a la hora actual (tiempos NULL o los dos UTIME_NOW) vale también con permiso de escritura; si no, EACCES.
  - Los dos UTIME_OMIT devuelven 0 sin mirar la ruta.
  - `utimensat(fd, NULL)` actúa sobre el descriptor (futimens) y AT_SYMLINK_NOFOLLOW sobre el propio enlace.
  - `utimes` recibe dos `timeval`, sin valores especiales.
- Límite que queda: los inodos guardan segundos de 32 bits sin signo, así que una fecha negativa o posterior a 2106 da EINVAL. No hay nanosegundos (`st_*time_nsec` = 0).

## setrlimit y prlimit64 (TEST 4972, 4973)

```
[T4972-SONDA] setrlimit(FSIZE)=0 getrlimit=(0, 1048576, 2097152) hijo_estado=0 setrlimit(STACK)=0 getrlimit=(0, 4194304, 8388608) blando>duro=-22 (EINVAL); uid 1001: bajar=0 subir=-1 (EPERM) getrlimit=(0, 524288, 1048576)
[TEST 4972] setrlimit guarda todos los recursos: FSIZE y STACK quedan como se fijan y se heredan en fork, blando > duro EINVAL; sin root bajar el duro vale y subirlo da EPERM
[T4973-SONDA] uid=1001 leer R=-1 (EPERM) bajar propio=0 propio=0/4096 subir=-1 (EPERM)
[TEST 4973] prlimit64 con la regla de Linux: root fija RLIMIT_CORE de otro proceso y lee el anterior y el nuevo; uid 1001 no lee los de un proceso de root (EPERM), baja su propio duro y no puede subirlo
```

- Cada proceso guarda los 16 límites (`process/types.rs`: `rlim` y la máscara `rlim_fijados`). Se heredan en fork y se conservan en execve. Un proceso que nace a ceros toma los valores iniciales, no límites 0.
- `process::fijar_rlimite` sigue la regla de `do_prlimit`:
  - blando mayor que duro da EINVAL;
  - subir el duro por encima del actual exige euid 0 en quien llama; si no, EPERM;
  - bajar lo puede cualquiera;
  - NOFILE sigue sin pasar de MAX_FDS (EINVAL).
- Los límites son del proceso entero: se aplican a todos sus hilos.
- `prlimit64` sobre otro pid aplica la regla de `check_prlimit_permission`, que es la de leer de `acceso_proceso` (T-159): el mismo proceso, root, o los uid y gid reales del llamador iguales a los real, efectivo y guardado del objetivo. Vale también para solo leer.
- Límite que queda: guardar y heredar el límite es todo el trabajo que se hace. El núcleo solo **aplica** RLIMIT_NOFILE (al reservar descriptores). FSIZE, CPU, AS, DATA, NPROC y STACK se guardan y se informan, pero ninguna llamada los consulta todavía.

## fchown (TEST 4974)

```
[T4974-SONDA] root fchown(ext2, 1001, 1002)=0 stat=Some((1001, 1002, 1796925698, 1796925698, 1796925698))
[T4974-SONDA] uid=1001 gid=1002 (+1003): fchown(propio, -1, 1003)=0 stat=Some((1001, 1003, 1796925698, 1796925698, 1796925698)) grupo 1004=-1 (EPERM) dueno 0=-1 (EPERM) /etc/hostname=-1 (EPERM) ext2 propio a 1003=0 stat=Some((1001, 1003, 1796925698, 1796925698, 1796925698))
[TEST 4974] fchown con la regla de chown: root cambia el dueno de un fichero de ext2 por su fd; el dueno sin root pasa el grupo a uno suyo (tambien suplementario) en ramfs y ext2, y da EPERM con un grupo ajeno, con otro dueno y con un fichero de root
```

- `fchown` usa la misma regla que `chown` (`chown_en_ruta`) sobre la ruta del descriptor, por el contrato: funciona en ramfs y en ext2. El dueño sin root pasa el grupo a uno suyo; root, a cualquiera.
- `chown` y `fchown` aceptan también un grupo suplementario (`process::en_grupo_actual`, como `in_group_p`).
- En un nodo de devfs o /proc, el que no es su dueño recibe EPERM antes que EROFS.
- Tuberías y sockets se quedan como estaban: EPERM sin root, EINVAL con root. La TEST 213 lo comprueba.

## process_madvise (TEST 4975)

```
[T4975-SONDA] uid=1001 process_madvise(R)=-1 (EPERM) sobre si mismo=-22 (EINVAL)
[TEST 4975] process_madvise comprueba el acceso y da EINVAL con los consejos que no aplica: uid 1001 sobre un proceso de root EPERM; sobre si mismo y root sobre otro proceso EINVAL
```

- Primero comprueba el acceso, como `mm_access` de Linux: la regla de leer de `acceso_proceso`, y root si el objetivo no es el propio proceso (CAP_SYS_NICE). Un pid muerto da ESRCH y la falta de permiso, EPERM.
- Después devuelve EINVAL con cualquier consejo. Linux acepta MADV_WILLNEED, MADV_COLD, MADV_PAGEOUT y MADV_COLLAPSE, y Portix no aplica ninguno a otro espacio de direcciones (no hay swap, ni listas LRU, ni páginas enormes).

## mknod de bloques (TEST 4976)

```
[T4976-SONDA] root mknod(/tmp, S_IFBLK)=-1 nodo=false mknodat(/tmp)=-1 nodo=false mknod(ext2)=-1 nodo=false (EPERM y sin nodo)
[T4976-SONDA] uid=1001 mknod(S_IFBLK)=-1 nodo=false (EPERM y sin nodo)
[TEST 4976] mknod de un dispositivo de bloques da EPERM documentado y no deja nodo: mknod y mknodat, ramfs y ext2, root y uid 1001
```

- `mknod` y `mknodat` de S_IFBLK dan EPERM, también a root, y no dejan nodo. Es el «error documentado hasta que haga falta» (`MKNOD_BLOQUES` en `syscall/mod.rs`, con el porqué): ningún controlador atiende un nodo de bloques creado por el usuario. Es lo que Linux devuelve cuando el sistema de ficheros no sabe crear nodos. Sin root también es EPERM, como sin CAP_MKNOD.

## Pruebas que ya existían

```
[TEST 213] sys_fchown(0, 0) on own pipe without root returns -EPERM
[TEST 480] sys_process_madvise sobre un hijo propio con la regla de Linux: sin root EPERM (el hijo guarda el suid 0), con root EINVAL (no se aplica el consejo)
[TEST 949] sys_lchown & sys_utimes operations verified
```

Las demás pruebas de estas llamadas siguen pasando: 1158, 2013 y 2275 de fechas, 2149 de `fchown`, 1077 a 1079, 1287 a 1290 y 2337 a 2340 de límites, 1737, 1738, 481 y 482 de `process_madvise`, y 4958 de `mknod` de caracteres sin root.

Registros: `notas/t172/posix_despues.txt.gz` y `notas/t172/runner_despues.txt.gz`.

CI: **3133/3133/0** en la run 48611749219 (`53b99d0`).
