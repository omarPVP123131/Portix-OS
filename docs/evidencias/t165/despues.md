# T-165 · salida DESPUÉS del arreglo

Núcleo con el arreglo de T-165 sobre `6d5756f`; `headless_runner.py --solo posix`, 2026-11-28.
Resumen: TOTAL: 2440 | PASSED: 2438 | FAILED: 2 (T-001 y L2b, que con `--solo posix` siempre fallan, como en [`antes.md`](antes.md)).

Tanda local con el mismo build:

| Parte | Resultado |
|---|---|
| `--solo posix` | 2438/2440 (T-001 y L2b, esperados) |
| trozo ecosistema | 2655/2655 |
| trozo base | 178/178 |
| trozo ring3 | 162/162 |
| `dbg_probe.py` | DBG_RC=0 |
| `ci_arranque.py` (BIOS y UEFI) | ARRANQUE_RC=0 |
| `check_repo.py` | RC=0 |

- **TEST 4963:** el byte se queda en `0x50` en los dos sentidos. Quien escribe ve su `0xcc` en su propia copia.
- **TEST 4964:** escribir sin `mprotect` sigue dando SIGSEGV (`status=0xb`).
- **Los fallos de página del resto de la suite** son los mismos que antes: las mismas líneas `[COW]` y `[EXCEPTION]`, en el mismo número.
- **Primer intento descartado:** la primera versión marcaba de sólo lectura toda página sin escritura de la imagen. Tras un `fork`, los datos del padre ya son COW y han perdido la escritura; en un segundo `fork` parecían código y el padre dejaba de poder escribirlos. `test_posix` murió con #PF (EC=7) tras la TEST 4945 y la suite lo cazó. La versión final solo marca páginas sin marca COW; las que ya la llevan se heredan tal cual, como en `fork_share_range`.

```
[T4963-SONDA] el hijo escribe: status=0x0 byte del padre antes=0x50 despues=0x50
[T4963-SONDA] el padre escribe: mprotect=0 byte propio=0xcc; byte del hijo antes=0x50 despues=0x50
[TEST 4963] mprotect sobre codigo heredado por fork: el hijo que pone PROT_WRITE y escribe no cambia el codigo del padre, ni el padre el del hijo (copia al escribir)
[T4964-SONDA] escritura sin mprotect: status=0xb byte del padre antes=0x50 despues=0x50
[TEST 4964] el codigo heredado por fork sigue siendo de solo lectura: escribirlo sin mprotect mata al hijo con SIGSEGV y el padre no cambia
```

CI: **3120/3120/0** en la run 48139823836 (`cda57e0`).
