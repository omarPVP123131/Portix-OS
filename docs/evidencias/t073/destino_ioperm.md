# T-073 (2026-12-24): destino de las 18 `NO-SUBSTRATE (T-139)` de `ioperm`/`iopl`

T-139 cerró la concesión de dispositivos con `GRANT_DEVICE`/`REVOKE_DEVICE` nativos (PR 5ac0ac8).
El ABI Linux `ioperm`/`iopl` sigue sin existir en Portix: sus números (268/269) caen al fallback
genérico que devuelve `-ENOSYS` (-38). Las 18 pruebas que citaban T-139 pasan a **contar**
(verifican el `-ENOSYS` honesto; si el stub vuelve a fingir éxito, la prueba falla).

| TEST | Comprobación que cuenta |
|---|---|
| 736 | `ioperm(0x80, 1, 1)` devuelve -ENOSYS |
| 737 | `ioperm(0x10001, 1, 1)` devuelve -ENOSYS |
| 738 | `ioperm(0x80, 1, 2)` devuelve -ENOSYS |
| 739 | `iopl(0)` e `iopl(3)` devuelven -ENOSYS |
| 740 | `iopl(4)` devuelve -ENOSYS |
| 1122 | `ioperm(0x3f8, 8, 1)` e `iopl(3)` devuelven -ENOSYS |
| 1456 | `ioperm(0x3F8, 8, 1)` devuelve -ENOSYS |
| 1457 | `ioperm(0x10000, 1, 1)` devuelve -ENOSYS |
| 1458 | `ioperm(0x3F8, 8, 2)` devuelve -ENOSYS |
| 1459 | `iopl(3)` devuelve -ENOSYS |
| 1460 | `iopl(4)` devuelve -ENOSYS |
| 1759 | `ioperm(0x3f8, 8, 1)` devuelve -ENOSYS |
| 1760 | `ioperm(0x10000, 1, 1)` devuelve -ENOSYS |
| 1761 | `ioperm(0x3f8, 8, 2)` devuelve -ENOSYS |
| 1762 | `iopl(0)` devuelve -ENOSYS |
| 1763 | `iopl(3)` devuelve -ENOSYS |
| 1764 | `iopl(-1)` devuelve -ENOSYS |
| 1765 | `iopl(5)` devuelve -ENOSYS |

Si algún día el ABI Linux `ioperm`/`iopl` llega de verdad, estas 18 pruebas se reescriben con la
semántica de Linux (EINVAL por rango/flag) como hizo T-105 con las syscalls que se hicieron reales.

Recuentos resultantes: cómputo certificado 3306 → **3325** (TEST 5033 de T-073 + estas 18);
fuera del cómputo: 574 → **556** `NO-SUBSTRATE` (0 `PENDING`, 0 `EPOCH-SUMMARY`).
