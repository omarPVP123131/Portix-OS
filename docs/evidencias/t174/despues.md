# T-174 · salida DESPUÉS del cambio

Núcleo de `ba9487a` con el cambio de `kernel/src/process/mod.rs` y la TEST 4979. `headless_runner.py --solo test_posix` con dos CPU, 2026-11-28.
Resumen: TOTAL: 2455 | PASSED: 2453 | FAILED: 2

Los dos fallos son los de siempre con `--solo` (T-001 y L2b). Pasan también la TEST 4965 (T-167) y la 4978 (T-175).

## El cambio

`set_watchpoint`, `get_watchpoints`, `set_bp_condn`, `clear_bp_cond` y `set_bp_cond_ignore` esperan el cerrojo de la tabla con `lock()`, como ya hacían `clear_watchpoints` y `get_process_cr3` desde T-167. Solo las llama `ptrace`, desde una syscall.

Las que corren en la trampa de depuración (contexto de excepción) conservan `try_lock`: `eval_bp_cond`, `marcar_rearmado`, `tomar_rearmado` y `clear_watchpoints_desde_trampa`. Ahí esperar podría bloquear la CPU, y si la tabla está ocupada hay una salida razonable: tratar el punto sin condición o dejar el re-armado para la siguiente trampa.

```
[T4979-SONDA] 79974 rondas de vigilancia y condiciones en 505 ticks con la otra CPU girando sobre la tabla: EAGAIN=0 vacios_falsos=0 otros=0 por llamada [set_wp, get_wp, set_cond, ignore, clear_cond, clear_wp]=[0, 0, 0, 0, 0, 0] (primero: llamada=0 r=0) carga=[479, 480, 481, 482, 483, 484, 485, 486, 487, 488, 489, 490]
[TEST 4979] vigilancia y condiciones de ptrace con la tabla de procesos ocupada: 5 s de SETWATCHPOINT, GETWATCHPOINTS, SETBPCONDN, SETBPCIGNORE, CLEARBPCOND y CLEARWATCHPOINTS a una victima viva con la otra CPU girando sobre la tabla, sin un solo EAGAIN ni conjunto vacio falso
```

## Límites

- Esperar con `lock()` en una syscall es seguro si ninguna interrupción toma la tabla con `lock()` en la misma CPU. El comentario de T-167 en `clear_watchpoints` dice que todas usan `try_lock`, pero hay una excepción: `notify_irq` (IRQ 1 y 12 con una ruta de `REG_IRQ`) llama a `pid_to_slot`, que toma la tabla con `lock()`. Eso ya era así antes de T-174 para cualquier syscall que tome la tabla con `lock()`. Está registrado como punto 3 de T-186, y sin una ruta registrada por root no se da.
- La TEST 4979 dura 5 s más en la suite.

Registros completos en `notas/t174/` (fuera del repo): `posix_despues.txt.gz` y `runner_despues.txt.gz`.

CI: **3136/3136/0** en la run 48656459011 (`94e6327`, commit vacío sobre `e486965`: la run 48654568293 no llegó a probar el trozo base porque apt falló al instalar dependencias).
