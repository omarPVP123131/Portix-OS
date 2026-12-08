# T-167 · salida DESPUÉS del arreglo

Núcleo con el arreglo de T-167 sobre `acd9b0e`; `headless_runner.py --solo posix` con dos CPU, 2026-11-28.
Resumen: TOTAL: 2441 | PASSED: 2439 | FAILED: 2 (T-001 y L2b, que con `--solo posix` siempre fallan, como en [`antes.md`](antes.md)).

Tanda local con el mismo build:

| Parte | Resultado |
|---|---|
| `--solo posix` | 2439/2441 (T-001 y L2b, esperados) |
| trozo ecosistema | 2656/2656 |
| trozo base | 178/178 |
| trozo ring3 | 162/162 |
| `dbg_probe.py` | DBG_RC=0 |
| `ci_arranque.py` (BIOS y UEFI) | ARRANQUE_RC=0 |
| `check_repo.py` | RC=0 |

- **TEST 4965:** 0 `ESRCH` en 20000 `PTRACE_PEEKDATA` y 20000 `PTRACE_CLEARWATCHPOINTS`, con la misma carga que antes. Todas las lecturas devuelven el valor correcto.
- **Por qué ya no puede fallar:** `get_process_cr3` y `clear_watchpoints` esperan el cerrojo con `lock()`. Si la tabla está ocupada, la llamada espera a que la otra CPU la suelte; ya no responde «no existe». Esperar es seguro: ninguna ISR toma la tabla con `lock()`, todas usan `try_lock`. Así, quien la tiene la suelta sin depender de la CPU que espera. Es el mismo patrón que `get_pgid` y las demás syscalls que leen la tabla.
- **Prueba probabilística antes, determinista después:** antes, la prueba caza el fallo con alta probabilidad, no con certeza (es del orden de 1 por cada 10000 llamadas). Después, la contención ya no tiene un camino que acabe en `ESRCH`.
- **La trampa de depuración** (`isr_handlers.rs`, contexto de excepción) conserva `try_lock` con su propia función, `clear_watchpoints_desde_trampa`. Si la tabla está ocupada, el proceso muere igual con SIGTRAP. `dbg_probe.py` sigue en verde.
- **Fuera de este ticket**, registradas como hallazgos (no cambian a `ESRCH`):
  - `set_watchpoint` y las tres de condiciones de parada (`set_bp_condn`, `clear_bp_cond`, `set_bp_cond_ignore`) dan `EAGAIN` (-11) con la tabla ocupada.
  - `get_watchpoints` devuelve un conjunto vacío en silencio.

```
[T4965-SONDA] 20000 PEEKDATA y 20000 CLEARWATCHPOINTS con la otra CPU girando sobre la tabla: ESRCH en PEEK=0 en CLEAR=0 otros=0 (primero=0) carga=[44, 45, 46, 47, 48, 49, 50, 51, 52, 53, 54, 55]
[TEST 4965] ptrace con la tabla de procesos ocupada: 20000 PEEKDATA y 20000 CLEARWATCHPOINTS a una victima viva con la otra CPU girando sobre la tabla, sin un solo ESRCH
```

CI: **3121/3121/0** en la run 48151269200 (`dbea1ef`).
