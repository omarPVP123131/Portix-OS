# T-172 · salida ANTES del cambio

Núcleo de `40fa5cb` sin el cambio, con las pruebas nuevas de `test_posix` (TEST 4970 a 4976) y la TEST 480 y la 949 corregidas. `headless_runner.py --solo test_posix`, 2026-11-28.
Resumen: TOTAL: 2452 | PASSED: 2441 | FAILED: 11

Fallan las siete pruebas nuevas, la 480 y la 949. Los otros dos fallos (T-001 y L2b) son comprobaciones del cierre que leen ficheros escritos por secciones que `--solo` no ejecuta.

Las pruebas corren con root y repiten cada paso como uid 1001 en un hijo. Así se ve lo que hace el núcleo con los dos tipos de llamante. Cada FAIL lleva su mapa de bits.

## utimensat (TEST 4970)

Root recibe 0 en todo, pero `stat` sigue dando la hora de creación en los tres campos: no se fijó ninguna fecha, ni en ramfs ni en ext2. uid 1001 recibe 0 en un fichero de root, donde Linux da EPERM con fechas explícitas y EACCES con la hora actual sin permiso de escritura. Además `stat` repetía mtime en atime y ctime.

```
[T4970-SONDA] root /tmp/t172_ut: explicito=0 stat=Some((0, 0, 1796925581, 1796925581, 1796925581)) omit=0 futimens=0 now=0 null=0
[T4970-SONDA] root /t172_ut.dat: explicito=0 stat=Some((0, 0, 1796925581, 1796925581, 1796925581)) omit=0 futimens=0 now=0 null=0
[T4970-SONDA] uid=1001 /tmp/t172_ut: explicito=0 (EPERM) stat=Some((0, 0, 1796925581, 1796925581, 1796925581)) ahora=0 (EACCES); 0666: explicito=0 (EPERM) ahora=0 (0) stat=Some((0, 0, 1796925581, 1796925581, 1796925581))
[T4970-SONDA] uid=1001 /t172_ut.dat: explicito=0 (EPERM) stat=Some((0, 0, 1796925581, 1796925581, 1796925581)) ahora=0 (EACCES); 0666: explicito=0 (EPERM) ahora=0 (0) stat=Some((0, 0, 1796925581, 1796925581, 1796925581))
[TEST 4970] FAIL: fallos=0x74c (root, por fichero ramfs/ext2: bits 0/1 utimensat fallo, 2/3 atime o mtime no quedaron, 4/5 ctime no paso a ahora, 6 UTIME_OMIT/NOW o futimens mal; uid 1001: bit 8 explicito no dio EPERM, 9 la fecha cambio, 10 ahora sin escritura no dio EACCES, 11 ahora con escritura fallo, 12 mtime no paso a ahora; 0xffffff00 sin informe)
```

## utimes (TEST 4971)

Igual: 0 y ninguna fecha cambiada; uid 1001 recibe 0 en un fichero de root. Solo validaba los microsegundos.

```
[T4971-SONDA] root /tmp/t172_um: utimes=0 stat=Some((0, 0, 1796925581, 1796925581, 1796925581)) null=0 stat=Some((0, 0, 1796925581, 1796925581, 1796925581)) usec_malo=-22 (EINVAL)
[T4971-SONDA] root /t172_um.dat: utimes=0 stat=Some((0, 0, 1796925581, 1796925581, 1796925581)) null=0 stat=Some((0, 0, 1796925581, 1796925581, 1796925581)) usec_malo=-22 (EINVAL)
[T4971-SONDA] uid=1001 /tmp/t172_um: utimes explicito=0 (EPERM) stat=Some((0, 0, 1796925581, 1796925581, 1796925581))
[T4971-SONDA] uid=1001 /t172_um.dat: utimes explicito=0 (EPERM) stat=Some((0, 0, 1796925581, 1796925581, 1796925581))
[TEST 4971] FAIL: fallos=0x30c (root, por fichero ramfs/ext2: bits 0/1 utimes fallo, 2/3 atime o mtime no quedaron, 4/5 NULL no puso ahora, 6 usec 1000000 no dio EINVAL; uid 1001: bit 8 no dio EPERM, 9 la fecha cambio; 0xffffff00 sin informe)
```

## setrlimit (TEST 4972)

`setrlimit(RLIMIT_FSIZE)` devuelve 0 y `getrlimit` sigue dando infinito; el nieto tampoco lo ve, porque no hay nada que heredar. RLIMIT_STACK sigue en 8 MiB/8 MiB. Sin root, subir el duro por encima del actual da 0 (Linux: EPERM). Solo RLIMIT_NOFILE se guardaba.

```
[T4972-SONDA] setrlimit(FSIZE)=0 getrlimit=(0, 18446744073709551615, 18446744073709551615) hijo_estado=256 setrlimit(STACK)=0 getrlimit=(0, 8388608, 8388608) blando>duro=-22 (EINVAL); uid 1001: bajar=0 subir=0 (EPERM) getrlimit=(0, 18446744073709551615, 18446744073709551615)
[TEST 4972] FAIL: fallos=0xce (bits: 0 setrlimit FSIZE fallo, 1 getrlimit no lo devuelve, 2 el hijo no lo heredo, 3 STACK no quedo, 4 blando > duro no dio EINVAL, 5 sin root bajar fallo, 6 sin root subir no dio EPERM, 7 tras EPERM el limite cambio, 8 no se pudo ser 1001)
```

## prlimit64 (TEST 4973)

Con root, `prlimit64` sobre otro proceso devuelve 0, pero el proceso conserva su límite: no se aplicaba nada (bit 2). uid 1001 lee los límites de un proceso de root, donde Linux da EPERM; con otro pid, además, leía los límites propios. Bajar su propio duro le da EPERM; Linux lo permite.

```
[T4973-SONDA] uid=1001 leer R=0 (EPERM) bajar propio=-1 propio=0/18446744073709551615 subir=-1 (EPERM)
[TEST 4973] FAIL: fallos=0x70c (root: bit 0 prlimit64 sobre R fallo, 1 el anterior no era 0/inf, 2 R no tiene el nuevo, 3 uid 1001 cambio R, 4 sin R; uid 1001: bit 8 leer R no dio EPERM, 9 bajar el propio fallo, 10 no quedo, 11 subir no dio EPERM; 0xffffff00 sin informe)
```

## fchown (TEST 4974)

Con root, `fchown` de un fichero de ext2 da -2, porque solo se buscaba en ramfs. El dueño sin root recibe EPERM siempre, también al pasar el grupo a uno suyo, cosa que `chown` por ruta ya permitía.

```
[T4974-SONDA] root fchown(ext2, 1001, 1002)=-2 stat=Some((0, 0, 1796925581, 1796925581, 1796925581))
[T4974-SONDA] uid=1001 gid=1002 (+1003): fchown(propio, -1, 1003)=-1 stat=Some((1001, 1002, 1796925581, 1796925581, 1796925581)) grupo 1004=-1 (EPERM) dueno 0=-1 (EPERM) /etc/hostname=-1 (EPERM) ext2 propio a 1003=-1 stat=Some((0, 0, 1796925581, 1796925581, 1796925581))
[TEST 4974] FAIL: fallos=0x2303 (root: bit 0 fchown en ext2 fallo, 1 uid/gid no quedaron; uid 1001: bit 8 fchown al grupo 1003 fallo, 9 el gid no quedo, 10 grupo 1004 no dio EPERM, 11 dueno 0 no dio EPERM, 12 fichero de root no dio EPERM, 13 ext2 propio fallo, 14 no se pudo crear; 0xffffff00 sin informe)
```

## process_madvise (TEST 4975)

uid 1001 sobre un proceso de root recibe 4096, la suma de longitudes: ni se comprobaba el acceso ni se hacía nada. Sobre sí mismo, también 4096.

```
[T4975-SONDA] uid=1001 process_madvise(R)=4096 (EPERM) sobre si mismo=4096 (EINVAL)
[TEST 4975] FAIL: fallos=0x306 (root: bit 0 sin pidfd, 1 sobre si mismo no dio EINVAL, 2 sobre R no dio EINVAL; uid 1001: bit 8 sobre R no dio EPERM, 9 sobre si mismo no dio EINVAL, 10 sin pidfd; 0xffffff00 sin informe)
```

## mknod de bloques (TEST 4976)

`mknod` S_IFBLK daba EINVAL, como si el tipo no existiera, a root y a uid 1001. `mknodat` con root **creaba** en /tmp un nodo de bloques que no llevaba a ningún disco.

```
[T4976-SONDA] root mknod(/tmp, S_IFBLK)=-22 nodo=false mknodat(/tmp)=0 nodo=true mknod(ext2)=-22 nodo=false (EPERM y sin nodo)
[T4976-SONDA] uid=1001 mknod(S_IFBLK)=-22 nodo=false (EPERM y sin nodo)
[TEST 4976] FAIL: fallos=0x11d (root: bit 0 mknod /tmp no dio EPERM, 1 quedo nodo, 2 mknodat /tmp no dio EPERM, 3 quedo nodo, 4 mknod ext2 no dio EPERM, 5 quedo nodo; uid 1001: bit 8 no dio EPERM, 9 quedo nodo; 0xffffff00 sin informe)
```

## Pruebas que ya existían

```
[TEST 480] sys_process_madvise sobre un hijo: esperado -1, obtenido 4096 (pidfd=3)
[TEST 949] lchown/utimes failed: c=-1 u=0 noent=-2
```

- **TEST 480:** daba por bueno que `process_madvise` devolviera 4096 sobre un hijo. Ahí `test_posix` ya es uid 1001 (ver TEST 25) y el hijo hereda el uid guardado 0, así que Linux da EPERM.
- **TEST 949:** daba por bueno el 0 de `utimes(NULL)` sobre `/etc/hostname` (de root, 0644) sin ser root. Linux da EACCES.

Registros: `notas/t172/posix_antes.txt.gz` y `notas/t172/runner_antes.txt.gz`.
