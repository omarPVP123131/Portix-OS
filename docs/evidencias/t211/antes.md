# T-211 · salida ANTES del cambio

Núcleo de `0501312` **sin** el cambio, con las pruebas nuevas de `test_posix` (TEST 5004 a 5006) ya en la lista del runner. Ejecutado con `headless_runner.py --solo posix`, dos CPU, 2026-11-28.

Resumen: TOTAL: 2485 | PASSED: 2480 | FAILED: 5.

- **TEST 5004, 5005 y 5006:** fallan (abajo).
- **T-001 y L2b:** los de siempre con `--solo`; leen ficheros que escriben secciones que no se ejecutan.

## El defecto

T-210 hizo que `reanudar_en_usuario` (`kernel/src/syscall/sueno.rs`, llamado desde `LIBERAR_SALIENTE` en `kernel/src/arch/isr.asm`) entregara un `SIGKILL` pendiente en la vuelta a usuario tras un cambio de contexto. Las demás señales seguían sin llegar a un proceso que sale de cada syscall cediendo la CPU: `syscall_dispatch` solo las entrega si la syscall vuelve por el mismo marco (`new_rsp == 0`). Solo llegaban si un tick pillaba al proceso en Ring 3, y un bucle de `sleep` casi no pasa tiempo ahí.

## Las pruebas

El escenario es el de la TEST 5003: dos hijos fijados a la CPU 0 con `sched_setaffinity`. W cede la CPU en bucle (`sys_yield`) y V duerme 1 tick en bucle, así que cada `sleep` de V conmuta a W y V vuelve siempre por un cambio de contexto. Tras 20 ticks, el padre manda la señal a V. Para que las pruebas no cuelguen la suite antes del cambio, V sale sola con el código 7 tras 300 vueltas y W, a los 15 s.

- **5004:** V instala un manejador de `SIGUSR1` y duerme con un `int 0x80` propio que lee RAX. Si el manejador corre, V sale con 40. Si el `sleep` devuelve algo distinto de 0 tras el manejador (RAX pisado), sale con 51.
- **5005:** `SIGTERM` sin manejador. V debe morir por la señal 15 en menos de 50 ticks.
- **5006:** `SIGSTOP`. `waitpid(WUNTRACED)` debe ver a V detenido por la 19 en menos de 50 ticks. V cuenta sus vueltas en una página `MAP_SHARED`: mientras está detenido, el contador no se mueve en 30 ticks. Tras `SIGCONT` vuelve a moverse. La vuelta de V no hace ninguna otra syscall: un `write` o un `uptime` vuelven por el mismo marco y ya entregarían la parada (así pasaban las dos primeras versiones de la prueba antes del cambio, y se descartaron).

## Salida

```
[TEST 5004] FAIL: el manejador de SIGUSR1 no corrio: V salio sola (codigo 7) 279 ticks despues del kill;
[TEST 5005] FAIL: el SIGTERM no llego: V acabo con estado 0x700 279 ticks despues del kill;
[TEST 5006] FAIL: el SIGSTOP no llego: V salio sola (codigo 7, 300 vueltas) 279 ticks despues del kill;
```

Las tres señales quedaron pendientes 279 ticks, hasta que V salió por su cuenta con el código 7.
