# T-210 · salida ANTES del cambio

Núcleo de `ff1180c` (T-207) **sin** el cambio, con la prueba nueva de `test_posix` (TEST 5003) ya en la lista del runner. Ejecutado con `headless_runner.py --solo posix`, dos CPU, 2026-12-14.

Resumen: TOTAL: 2482 | PASSED: 2479 | FAILED: 3.

- **TEST 5003:** falla (abajo).
- **T-001 y L2b:** los de siempre con `--solo`; leen ficheros que escriben secciones que no se ejecutan.

## Cómo se encontró

La CI de T-207 (run 49065910884, `ff1180c`) no certificó. El trozo «ecosistema» se colgó en la TEST 4977, la sonda del buzón IPC de T-175: 40 rondas de `fork` de un hijo V que duerme en bucle, tres `SYS_SEND`, `SIGKILL` y `waitpid`. En la octava ronda el `SIGKILL` no llegó nunca. Los volcados `[VOLCADO-SMP]` lo muestran:

```
  pid 357 ppid 0 'test_posix' Running cpu 0 sleep_until 0
  pid 431 ppid 357 'test_posix' Blocked cpu 0 sleep_until 0
  pid 448 ppid 431 'test_posix' Blocked cpu 0 sleep_until 57903
```

El padre (431) esperaba en `waitpid`. El hijo (448) seguía en su `sleep(1)`, con la serie llena de `SCHED[0]: PID 448 → 357` y `357 → 448`. El 357 (el `test_posix` principal) leía la tubería de la sonda con `sleep_until = ticks + 1` (`kernel/src/syscall/mod.rs:2181`), así que despertaba en cada tick, igual que el 448.

## El defecto

`syscall_dispatch` solo entrega las señales pendientes si la syscall vuelve por el mismo marco (`new_rsp == 0`, `kernel/src/syscall/mod.rs:486`). Cuando la syscall cede la CPU, el proceso vuelve más tarde a Ring 3 directamente desde su marco guardado, sin pasar por esa entrega. El único gancho de esa vuelta (`reanudar_en_usuario`, `kernel/src/syscall/sueno.rs:165`, llamado desde `LIBERAR_SALIENTE` en `kernel/src/arch/isr.asm:270`) solo resolvía `nanosleep`.

Un proceso que sale de cada syscall cediendo la CPU y vuelve siempre por un cambio de contexto no recibe nunca sus señales. Solo las recibe si un tick lo pilla en Ring 3, y un bucle de `sleep` casi no pasa tiempo ahí. El `SIGKILL` queda pendiente para siempre. T-207 no creó el defecto: cambió los tiempos y la sonda cayó en ese vaivén.

## La prueba

- **5003:** dos hijos fijados a la CPU 0 con `sched_setaffinity`: W cede la CPU en bucle (`sys_yield`) y V duerme 1 tick en bucle. Cada `sleep` de V conmuta a W, y V vuelve siempre por un cambio de contexto. Tras 20 ticks, el padre manda `SIGKILL` a V y lo espera con `wait4`. V debe morir por la señal 9 en menos de 50 ticks. Para que la prueba no cuelgue la suite antes del cambio, V sale sola con el código 7 tras 300 vueltas y W, a los 15 s.

## Salida

```
[TEST 5003] FAIL: el SIGKILL no llego: V salio sola con estado 0x700 279 ticks despues del kill;
```

V siguió viva 279 ticks después del `SIGKILL` y salió por su cuenta con el código 7. En la serie no aparece `[SIG] SIGKILL -> terminacion` para V.
