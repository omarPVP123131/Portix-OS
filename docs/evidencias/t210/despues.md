# T-210 · salida DESPUÉS del cambio

Núcleo de `ff1180c` con el cambio, y la TEST 5003 en la lista del runner. Ejecutado con `headless_runner.py --solo posix`, dos CPU, 2026-12-14.

Resumen: TOTAL: 2482 | PASSED: 2480 | FAILED: 2.

- **T-001 y L2b:** los dos fallos, los de siempre con `--solo`.
- La prueba nueva pasa. Las de T-207 (5000 a 5002) siguen pasando.

```
[SIG] SIGKILL -> terminacion PID 839
[TEST 5003] SIGKILL llega a un proceso que siempre cede la CPU en la syscall: V muere por SIGKILL 0 ticks despues del kill (WTERMSIG 9) aunque cada sleep conmuta a W
```

CI: **3163/3163/0** en la run 49225460269 (`bb4f7ea`).

## El cambio

Las decisiones del usuario: ticket propio (T-210, P1) y solo `SIGKILL`.

`reanudar_en_usuario` (`kernel/src/syscall/sueno.rs:165`) corre en cada vuelta a usuario tras un cambio de contexto, ya sobre la pila, el CR3 y el PID del proceso entrante. Ahora mira también si ese proceso tiene un `SIGKILL` pendiente. Si lo tiene, y el marco es de Ring 3, llama a `deliver_pending` (`sueno.rs:195`). El proceso termina por el trampolín de salida sin volver a Ring 3, igual que si la syscall hubiera vuelto por su marco.

- **Solo SIGKILL.** No tiene manejador ni marco de usuario que respetar, así que entregarlo aquí siempre es correcto.
- **Las demás señales no cambian.** Esperan a la siguiente salida de syscall sin cambio de contexto o a un tick en Ring 3. Entregar aquí las que tienen manejador tocaría la semántica de `EINTR` y `SA_RESTART` en `waitpid`, los futex o las tuberías, que se reinician rebobinando el RIP. El usuario decidió no hacerlo en este ticket.
- **Coste.** Una lectura de `sig_pending` por cambio de contexto, en la misma línea que la del sueño.

## La CI de T-207

La TEST 4977 de la run 49065910884 era este defecto: el hijo 448 dormía en bucle y el 357 despertaba en cada tick. T-207 se certifica con la CI de este commit.
