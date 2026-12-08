# T-167 · salida ANTES del arreglo

Núcleo de `acd9b0e` sin el arreglo, solo con la prueba nueva de `test_posix` (TEST 4965). `headless_runner.py --solo posix` con dos CPU (`-smp 2`), 2026-11-28.
Resumen: TOTAL: 2441 | PASSED: 2438 | FAILED: 3

Los otros dos fallos (T-001 y L2b) son comprobaciones del cierre que leen ficheros escritos por secciones que `--solo posix` no ejecuta.

Lo que muestra la prueba:

- **PTRACE_PEEKDATA:** de 20000 lecturas a una víctima viva, una dio `ESRCH` (-3).
- **PTRACE_CLEARWATCHPOINTS:** de 20000 llamadas, dos dieron `ESRCH`.
- **Ningún otro error:** las lecturas que pasaron devolvieron el valor correcto.

Causa: `get_process_cr3` y `clear_watchpoints` tomaban la tabla de procesos con `try_lock`. Si en ese instante la tenía la otra CPU, la respuesta era «no existe». Con el cerrojo grande del núcleo, las syscalls de las dos CPU no se solapan: quien tiene la tabla es el planificador de la otra CPU, desde la IRQ del temporizador. Por eso la carga de la prueba no hace syscalls:

- cuatro procesos de cómputo puro, que el temporizador expulsa en cada tick (`pick_next_ready` toma la tabla);
- ocho dormilones, que alargan el barrido de `wake_blocked`.

**Primer intento descartado:** 4000 iteraciones con una carga de `yield` y `getppid` no reprodujeron el fallo (0 `ESRCH`). Esa carga son syscalls y el cerrojo grande las serializa con las de `ptrace`. El fallo es raro (del orden de 1 por cada 10000 llamadas), así que la prueba hace 20000 de cada.

```
[T4965-SONDA] 20000 PEEKDATA y 20000 CLEARWATCHPOINTS con la otra CPU girando sobre la tabla: ESRCH en PEEK=1 en CLEAR=2 otros=0 (primero=0) carga=[44, 45, 46, 47, 48, 49, 50, 51, 52, 53, 54, 55]
[TEST 4965] FAIL: fallos_sonda=0x3 (bits: 0 ESRCH en PEEK, 1 ESRCH en CLEARWATCHPOINTS, 2 otro error o valor equivocado, 3 sin montaje)
```
