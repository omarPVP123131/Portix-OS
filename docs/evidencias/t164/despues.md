# T-164 · salida DESPUÉS del arreglo

Núcleo con el arreglo de T-164 sobre `67872ac`; `headless_runner.py --solo posix`, 2026-11-28.
Resumen: TOTAL: 2438 | PASSED: 2436 | FAILED: 2 (T-001 y L2b, que con `--solo posix` siempre fallan, como en [`antes.md`](antes.md)).

Tanda local con el mismo build:

| Parte | Resultado |
|---|---|
| `--solo posix` | 2436/2438 (T-001 y L2b, esperados) |
| trozo ecosistema | 2653/2653 |
| trozo base | 178/178 |
| trozo ring3 | 162/162 |
| `dbg_probe.py` | DBG_RC=0 |
| `ci_arranque.py` (BIOS y UEFI) | ARRANQUE_RC=0 |
| `check_repo.py` | RC=0 |

- **Sin regresiones a la primera.** El estado de credenciales en que corre la suite tras la TEST 25 (uid 1001/1001/0) es el mismo que antes, ahora dejado a propósito. Las pruebas antiguas que tocan esos ids (109 `seteuid`, 110 `setegid`, 1200 vuelta al uid real 0, 2301 `setresuid(0, 0, 0)` sin root) pasan igual.
- **Fuera del ticket, del mismo tipo:** el fsuid y el fsgid no seguían al efectivo tras `seteuid`/`setegid`. Está en las mismas dos funciones y lo cubre la TEST 4962.

```
[T4961-SONDA] root: setuid(1001)=0 resuid=(1001, 1001, 1001); setuid(0)=-1 resuid=(1001, 1001, 1001)
[T4961-SONDA] 1001/1001/0: setuid(2001)=-1 resuid=(1001, 1001, 0); setuid(0)=0 resuid=(1001, 0, 0)
[TEST 4961] setuid con la regla de Linux: root que llama setuid(1001) queda 1001/1001/1001 y setuid(0) da EPERM; con 1001/1001/0, setuid(2001) EPERM y setuid(0) solo cambia el efectivo
[T4962-SONDA] seteuid(2001)=Err(-1) setegid(2002)=Err(-1) ids=((1001, 1001, 0), (1002, 1002, 0)); fsgid 0->setegid(1002)=Ok(())->1002; fsuid 0->seteuid(1001)=Ok(())->1001; setegid(0)=Ok(()) resgid=(1002, 0, 0); seteuid(0)=Ok(()) resuid=(1001, 0, 0)
[TEST 4962] seteuid y setegid con la regla de Linux: aceptan el id guardado y rechazan uno ajeno (EPERM); el fsuid y el fsgid siguen al efectivo tras el cambio
[TEST 25] UID credentials transition verified: 0 -> 1001
[TEST 109] sys_seteuid unprivileged privilege escalation rejected and identity reasserted
[TEST 110] sys_setegid unprivileged privilege escalation rejected and identity reasserted
[TEST 1200] SIN-SUSTRATO: sched_getaffinity, statvfs, socket, pidfd_open y mas (sys_vhangup sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito)
[TEST 2301] sys_setresuid unprivileged root escalation returns -EPERM verified
```

CI: **3118/3118/0** en la run 48128567128 (`e627566`).
