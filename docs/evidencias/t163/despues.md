# T-163 · salida DESPUÉS del arreglo

Núcleo con el arreglo de T-163 sobre `55fcaf1`; `headless_runner.py --solo posix`, 2026-11-28.
Resumen: TOTAL: 2436 | PASSED: 2434 | FAILED: 2 (T-001 y L2b, que con `--solo posix` siempre fallan, como en [`antes.md`](antes.md)).

Tanda completa con el núcleo y el `test_posix` definitivos:

| Ejecución | Resultado |
|---|---|
| trozo ecosistema | 2651/2651/0 (la primera vez 2650/2651: T-025 E3c midió una aceleración de 1,2, por debajo del 1,25 exigido; `paralelo` no usa ninguna llamada tocada y en la repetición midió 1,66) |
| trozo base | 178/178/0 |
| trozo ring3 | 162/162/0 |
| `dbg_probe.py` | 64/64 |
| `ci_arranque.py` | 4/4 (img y iso, BIOS y UEFI) |

- **Primera ejecución tras el arreglo:** fallaron diez pruebas antiguas de gid (42, 110, 1190, 1446, 1648, 1996, 2299, 2302, 2543 y 2663). Antes, la TEST 26 corría como uid 1001 y su `setgid(old_gid)` de vuelta fallaba en silencio: el resto de la suite quedaba con gid real y efectivo 1002 y guardado 0, y esas pruebas están escritas para ese estado (la 42 exige `uid=1001 gid=1002`). Ahora la TEST 26 corre como root y deja ese mismo estado a propósito: `setgid(1002)` (root cambia los tres) y `setresgid(-1, -1, 0)`. Con el estado intermedio (los tres en 1002) fallaron todavía la 1446 y la 1995, que necesitan el guardado en 0.

```
[T4957-SONDA] uid=1001 setpriority(R)=-1 sched_setaffinity(R)=-1 ioprio_set(R)=-1 sched_setparam(R)=-1 sched_setscheduler(R)=-1 setpriority(O)=0 sched_setaffinity(O)=0 ioprio_set(O)=0
[TEST 4957] planificar a otro usuario es de root: como uid 1001, setpriority, sched_setaffinity, ioprio_set, sched_setparam y sched_setscheduler sobre un proceso de root dan EPERM y no le cambian nada; sobre un hijo propio, 0
[T4958-SONDA] uid=1001 gid=0 setgid(1002)=-1 gid/egid=0/0 setgid(0)=0 gid/egid=0/0 mknod(chr)=-1 stat_despues=-2 mknod(fifo)=0 setfsuid(0)=1001 fsuid_despues=1001
[TEST 4958] setgid con la regla de Linux: como uid 1001 con gid 0, setgid(1002) da EPERM y el gid no cambia; al gid real, 0; mknod de un dispositivo EPERM sin nodo, FIFO si; setfsuid(0) no cambia el fsuid
[T4959-SONDA] uid=1001 open(O_WRONLY) syscalls=-13 traza=-13 profiler=-13 dbg=-13 bkl_free=-13 write(bkl_free abierto O_RDONLY)=-9 (leidos 2)
[TEST 4959] los nodos de control de /proc son de root: como uid 1001 abrirlos para escribir da EACCES; un nodo abierto de solo lectura no admite write (EBADF), tampoco para root; root sigue abriendolos para escribir
[T4960-SONDA] uid=1001 bind tcp:80=-13 tcp:1023=-13 udp:1=-13 tcp6:443=-13 tcp:8091=0
[TEST 4960] los puertos menores que 1024 son de root: como uid 1001 bind a 80, 1023, 1 (UDP) y 443 (IPv6) da EACCES; a 8091, 0; root sigue pudiendo
[TEST 26] GID credentials transition verified: 0 -> 1002
[TEST 25] UID credentials transition verified: 0 -> 1001
[TEST 42] Credential query idempotency verified: uid=1001 gid=1002
[TEST 1446] sys_setfsgid transition verified
[TEST 1995] sys_setfsgid transition verified
[TEST 2302] sys_setresgid unprivileged root escalation returns -EPERM verified
```

CI: el commit `a1d6d80` salió sin la marca «[suite completa]» y solo lanzó la suite rápida (la run se canceló por concurrencia); el commit vacío `84d2001` certifica el mismo árbol: **3116/3116/0** en la run 48109571517.
