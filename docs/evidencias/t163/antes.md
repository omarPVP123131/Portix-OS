# T-163 · salida ANTES del arreglo

Núcleo de `55fcaf1` sin el arreglo, solo con las pruebas nuevas de `test_posix` (TEST 4957–4960 y la TEST 26 adelantada a antes de la 25). `headless_runner.py --solo posix`, 2026-11-28.
Resumen: TOTAL: 2436 | PASSED: 2430 | FAILED: 6

Los otros dos fallos (T-001 y L2b) son comprobaciones del cierre que leen ficheros escritos por secciones que `--solo posix` no ejecuta.

Lo que muestran las pruebas (inventario en [`inventario.md`](inventario.md)):

- **4957:** como uid 1001, `setpriority`, `sched_setaffinity` e `ioprio_set` sobre un proceso de root dan 0 y le cambian el nice (0 → 19), la clase de E/S (16388 → 16391) y la afinidad (0x3 → 0x1). `sched_setparam` y `sched_setscheduler` ya daban EPERM.
- **4958:** como uid 1001 con gid 0, `setgid(1002)` da 0 y cambia el gid: el privilegio lo daba el egid 0. Después ya no puede volver (`setgid(0)` = -1). `mknod` de un dispositivo ya daba EPERM.
- **4959:** como uid 1001 se abren para escribir `/proc/syscalls`, `/proc/sys/portix/traza`, `/proc/profiler` y `/proc/dbg` (fd 3), y `bkl_free`, abierto de solo lectura, admite el `write` (2 bytes): su puerta de root (EACCES al abrirlo para escribir) no servía.
- **4960:** como uid 1001, `bind` a los puertos 80, 1023, 1 (UDP) y 443 (IPv6) da 0.
- **TEST 26:** pasa, ahora como root.

```
[T4957-SONDA] uid=1001 setpriority(R)=0 sched_setaffinity(R)=0 ioprio_set(R)=0 sched_setparam(R)=-1 sched_setscheduler(R)=-1 setpriority(O)=0 sched_setaffinity(O)=0 ioprio_set(O)=0
[TEST 4957] FAIL: fallos_sonda=0x7 (bits: 0 setpriority R, 1 setaffinity R, 2 ioprio_set R, 3 setparam R, 4 setscheduler R, 5 setpriority O, 6 setaffinity O, 7 ioprio_set O, 8 sin hijo O) nice R 0->19 ioprio R 16388->16391 afinidad R 0x3->0x1
[T4958-SONDA] uid=1001 gid=0 setgid(1002)=0 gid/egid=1002/1002 setgid(0)=-1 gid/egid=1002/1002 mknod(chr)=-1 stat_despues=-2 mknod(fifo)=0 setfsuid(0)=1001 fsuid_despues=1001
[TEST 4958] FAIL: fallos_sonda=0x7 (bits: 0 setgid(1002) no dio EPERM, 1 el gid cambio, 2 setgid(0) al gid real fallo, 3 mknod chr no dio EPERM, 4 quedo el nodo, 5 mknod fifo fallo, 6 setfsuid cambio el fsuid)
[T4959-SONDA] uid=1001 open(O_WRONLY) syscalls=3 traza=3 profiler=3 dbg=3 bkl_free=-13 write(bkl_free abierto O_RDONLY)=2 (leidos 2)
[TEST 4959] FAIL: fallos_sonda=0x4f (bits: 0 syscalls, 1 traza, 2 profiler, 3 dbg, 4 bkl_free O_WRONLY no dieron EACCES; 5 no se pudo leer bkl_free; 6 write en O_RDONLY no dio EBADF) root: open(/proc/dbg, O_WRONLY)=3 write(bkl_free O_RDONLY)=2 leidos=2
[T4960-SONDA] uid=1001 bind tcp:80=0 tcp:1023=0 udp:1=0 tcp6:443=0 tcp:8091=0
[TEST 4960] FAIL: fallos_sonda=0xf (bits: 0 tcp:80, 1 tcp:1023, 2 udp:1, 3 tcp6:443 no dieron EACCES; 4 tcp:8091 fallo) root bind(79)=0
[TEST 26] GID credentials transition verified: 0 -> 1002
[TEST 25] UID credentials transition verified: 0 -> 1001
```
