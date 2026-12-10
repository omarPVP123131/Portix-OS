# T-174 · salida ANTES del cambio

Núcleo de `ba9487a` sin el cambio, con la prueba nueva de `test_posix` (TEST 4979). `headless_runner.py --solo test_posix` con dos CPU (`-smp 2`), 2026-11-28.
Resumen: TOTAL: 2455 | PASSED: 2452 | FAILED: 3

Los otros dos fallos (T-001 y L2b) son comprobaciones del cierre que leen ficheros escritos por secciones que `--solo` no ejecuta.

## El defecto

Cinco funciones de `process/mod.rs` que solo se llaman desde `ptrace` (una syscall) tomaban la tabla de procesos con `try_lock`. Si la tenía la otra CPU, no esperaban:

| Función | Petición de `ptrace` | Con la tabla ocupada |
|---|---|---|
| `set_watchpoint` | `PTRACE_SETWATCHPOINT` | `EAGAIN` (-11) |
| `get_watchpoints` | `PTRACE_GETWATCHPOINTS` | 0 puntos, **sin error**: no se distingue de «no hay puntos» |
| `set_bp_condn` | `PTRACE_SETBPCOND`, `SETBPCOND2` y `SETBPCONDN` | `EAGAIN` |
| `clear_bp_cond` | `PTRACE_CLEARBPCOND` | `EAGAIN` |
| `set_bp_cond_ignore` | `PTRACE_SETBPCIGNORE` | `EAGAIN` |

Es el mismo patrón que T-167 arregló en `get_process_cr3` y `clear_watchpoints`, donde la tabla ocupada se leía como `ESRCH`.

## La prueba (TEST 4979)

La carga es la de la TEST 4965: cuatro procesos de cómputo puro, que el temporizador expulsa en cada tick (`pick_next_ready` toma la tabla en la otra CPU), y ocho dormilones, que alargan el barrido de `wake_blocked`. Con el cerrojo grande, la carga no puede ser de syscalls: se serializarían con las de `ptrace`.

Root hace rondas durante 500 ticks (5 s) sobre una víctima viva y bloqueada en una tubería. En cada ronda:

1. `SETWATCHPOINT` (escritura, 8 bytes) debe dar la ranura 0;
2. `GETWATCHPOINTS` debe dar un punto en esa dirección;
3. `SETBPCONDN` (una cláusula) debe dar la ranura 0;
4. `SETBPCIGNORE` debe dar 0;
5. `CLEARBPCOND` debe dar 0;
6. `CLEARWATCHPOINTS` debe dar 0.

No cuentan como fallos propios las consecuencias de un fallo anterior en la misma ronda. Sin el punto puesto, un `GETWATCHPOINTS` vacío es la verdad. Sin la condición puesta, `SETBPCIGNORE` y `CLEARBPCOND` dan `ENOENT` con razón.

```
[T4979-SONDA] 88399 rondas de vigilancia y condiciones en 502 ticks con la otra CPU girando sobre la tabla: EAGAIN=3 vacios_falsos=2 otros=0 por llamada [set_wp, get_wp, set_cond, ignore, clear_cond, clear_wp]=[0, 2, 3, 0, 0, 0] (primero: llamada=2 r=-11) carga=[479, 480, 481, 482, 483, 484, 485, 486, 487, 488, 489, 490]
[TEST 4979] FAIL: fallos_sonda=0x3 (bits: 0 EAGAIN en alguna, 1 GETWATCHPOINTS vacio o distinto con el punto puesto, 2 otro error, 3 sin montaje)
```

Tres `SETBPCONDN` dieron `EAGAIN` y dos `GETWATCHPOINTS` devolvieron un conjunto vacío con el punto puesto.

## Cómo se llegó a esta prueba

El planificador de la otra CPU toma la tabla una vez por tick, así que lo que cuenta es el tiempo que dura la prueba, no el número de llamadas.

| Intento | Duración | Resultado con el núcleo viejo |
|---|---|---|
| 5000 rondas | ~20 ticks | 1 `EAGAIN` (en `CLEARBPCOND`) |
| 15000 rondas | 57 ticks | ninguno: la prueba pasaba con el defecto |
| 500 ticks, sin separar las consecuencias | 501 ticks | 7 `EAGAIN`, 1 vacío falso y 8 «otros», que eran los `ENOENT` que siguen a un `SETBPCONDN` fallido |
| **500 ticks (la prueba final)** | 502 ticks | 3 `EAGAIN` y 2 vacíos falsos |

Es una carrera: el número exacto cambia de una pasada a otra. Con 5 s, cada pasada con el núcleo viejo tuvo varios fallos.

Registros completos en `notas/t174/` (fuera del repo): `posix_antes.txt.gz` y `runner_antes.txt.gz`.
