# T-211 · salida DESPUÉS del cambio

Núcleo de `0501312` con el cambio y las TEST 5004 a 5006 en la lista del runner. Ejecutado con `headless_runner.py --solo posix`, dos CPU, 2026-11-28.

Resumen: TOTAL: 2485 | PASSED: 2483 | FAILED: 2.

- **T-001 y L2b:** los dos fallos, los de siempre con `--solo`.
- Las tres pruebas nuevas pasan. La de T-210 (5003) y las de T-207 (5000 a 5002) siguen pasando.
- Trozos locales `ring3` (162/162) y `rust-hilos` (83/83): sin fallos.

```
[TEST 5004] un manejador corre aunque el proceso vuelva siempre por un cambio de contexto: el manejador de SIGUSR1 corre 0 ticks despues del kill y el sleep sigue devolviendo 0
[SIG] Accion por defecto SIGTERM -> terminacion PID 843
[TEST 5005] SIGTERM por defecto termina a un proceso que siempre cede la CPU en la syscall: V muere por SIGTERM 0 ticks despues del kill (WTERMSIG 15)
[JOB] SIGSTOP -> PID 845 detenido (esperando SIGCONT)
[JOB] SIGCONT -> PID 845 reanudado
[TEST 5006] SIGSTOP detiene en el acto a un proceso que siempre cede la CPU y SIGCONT lo reanuda: V se detiene 0 ticks despues del kill (WIFSTOPPED 19), no da ninguna vuelta en 30 ticks (20 = 20) y con SIGCONT sigue (51 vueltas)
```

CI: **3166/3166/0** en la run 49386812990 (`5210408`).

## El cambio

Las decisiones del usuario: la parada exacta y tres pruebas.

- **Todas las señales en la vuelta tras un cambio de contexto.** `reanudar_en_usuario` (`kernel/src/syscall/sueno.rs:173`) llama a `deliver_pending(frame, None)` (`sueno.rs:213`) cuando el proceso entrante tiene una señal entregable y el marco es de Ring 3: manejador, terminar, ignorar o parar. En ese marco RAX ya tiene el resultado de la syscall que terminó (o el valor del usuario, si lo expropió un tick), y el marco de señal lo guarda. Tras `rt_sigreturn` el programa ve el mismo resultado: la TEST 5004 lo comprueba con el `sleep` que sigue devolviendo 0.
- **La parada es exacta.** Si la señal detiene al proceso, `ceder_detenido` (`sueno.rs:223`) hace lo mismo que el despachador: suelta el cerrojo, cede la CPU con `switch_away` y devuelve el `kernel_rsp` del proceso al que cede (o espera en `hlt` si no hay nadie listo). El gancho ahora devuelve `u64`. Si no es 0, `LIBERAR_SALIENTE` (`kernel/src/arch/isr.asm:265`) cambia la pila a ese marco y repite el traspaso con el nuevo entrante. El detenido no vuelve a Ring 3; con `SIGCONT` vuelve por un cambio de contexto normal.
- **Las syscalls rebobinadas no se tocan.** Una syscall que cede la CPU con el RIP rebobinado (una tubería sin datos, por ejemplo) se repite al volver, y es ella la que ve la señal y decide `EINTR` o reinicio (`SA_RESTART`). Los dos despachadores anotan en el proceso si la syscall dejó el RIP dos bytes atrás (`marca_rebobinado_salida`, `kernel/src/syscall/mod.rs:533`). El gancho lee y borra la marca; con ella solo entrega `SIGKILL` (`entregar_sigkill`, `kernel/src/process/signals.rs:833`), como en T-210. Lo mismo para el sueño de `nanosleep` que se reinicia.
- **`nanosleep` cortado.** Sigue igual: `-EINTR` con el manejador, que corre antes de que el programa vea el valor.
- **Coste.** Una lectura de `sig_pending` y `sig_blocked` por cambio de contexto, y dos lecturas del RIP del marco en las syscalls que ceden la CPU.
