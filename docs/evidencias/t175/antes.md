# T-175 · salida ANTES del cambio

Núcleo de `6bf07ea` sin el cambio, con la prueba nueva de `test_posix` (TEST 4977). `headless_runner.py --solo test_posix`, 2026-11-28.
Resumen: TOTAL: 2453 | PASSED: 2451 | FAILED: 2

Los dos fallos (T-001 y L2b) son comprobaciones del cierre que leen ficheros escritos por secciones que `--solo` no ejecuta. **La TEST 4977 pasa también antes del cambio: el defecto no se reproduce desde la suite.** El criterio del ticket ya preveía este caso («si el defecto se reproduce, la prueba falla antes del cambio»).

## El defecto

`ipc::cleanup_process`, que vacía el buzón de la IPC nativa de un proceso al recogerlo (`process_exit`), tomaba el cerrojo con `try_lock`. Si estaba ocupado, escribía «[IPC] cleanup_process: lock busy, skipping» y no vaciaba nada. Los buzones están indexados por **ranura** de la tabla de procesos, no por pid. `find_slot` da la primera ranura libre, así que el siguiente proceso creado ocupa la del muerto y heredaba sus mensajes pendientes, aunque fuera de otro uid.

## Por qué no se reproduce desde la suite

Para saltarse el vaciado, alguien tiene que tener el cerrojo de la IPC justo cuando `process_exit` lo prueba. Quién lo toma:

| Quién | Con el cerrojo grande | ¿Puede coincidir con `process_exit`? |
|---|---|---|
| `SYS_SEND`, `SYS_RECV`, `SYS_REG_IRQ` | sí | no: `process_exit` también lo exige (`assert!(bkl::soy_dueno())`) |
| autocomprobación (`/proc` o la consola del núcleo) | según el camino | solo lo que dura un mensaje de ida y vuelta, y la suite no la lanza en paralelo |
| stubs de las IRQ 1 y 12 (`is_irq_routed`, `notify_irq`) | no | sí, desde otra CPU, unas pocas instrucciones por interrupción |

En la CI no hay teclado ni ratón PS/2: no llegan IRQ 1 ni 12, y en toda la pasada no hay **ni un** «lock busy» en la serie (`grep -c` = 0). En un escritorio, cada movimiento del ratón (IRQ 12) abre esa ventana en la otra CPU. Es una ventana estrecha, pero real.

## La prueba (TEST 4977)

Cuarenta rondas. En cada una, un hijo de root duerme y el padre le encola tres mensajes (`SYS_SEND`, tipo 0x4977) que no lee. Después lo mata con SIGKILL y lo recoge con `waitpid`. Un hijo nuevo ocupa la misma ranura (los pid no se reutilizan nunca, la ranura sí), lee su buzón con `IPC_NOWAIT` y cuenta lo que hay. En las rondas impares el hijo nuevo baja antes a 1001/1001/1001, así que un mensaje que llegase sería de otro proceso y de otro uid.

```
[T4977-SONDA] 40 rondas de tres mensajes sin leer y SIGKILL: rondas con fuga=0 (primera: muerto=0 mensajes=0 src=0 dst=0) send_mal=0 montaje_mal=0
[TEST 4977] el buzon IPC de un proceso muerto no pasa al siguiente: 40 rondas de tres mensajes sin leer, SIGKILL y un hijo nuevo (root o uid 1001) que encuentra su buzon vacio
```

La serie confirma los 120 envíos (`[IPC] PID … -> PID …: msg type=18807`, 40 × 3) y ningún «lock busy».

Registros completos en `notas/t175/` (fuera del repo): `posix_antes.txt.gz` y `runner_antes.txt.gz`.
