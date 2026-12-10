# T-175 · salida DESPUÉS del cambio

Núcleo de `6bf07ea` con el cambio de `kernel/src/ipc.rs` y la TEST 4977. `headless_runner.py --solo test_posix`, 2026-11-28.
Resumen: TOTAL: 2453 | PASSED: 2451 | FAILED: 2

Los dos fallos son los mismos de siempre con `--solo` (T-001 y L2b, que leen ficheros de secciones que no se ejecutan). La TEST 4977 pasa, y también la 4967 (`SYS_SEND` con la regla de `kill`) y la autocomprobación de ida y vuelta de la IPC.

## El cambio

1. **`cleanup_process` espera con `lock()`.** Ya no hay «lock busy, skipping»: al recoger un proceso, su buzón se vacía siempre. Esperar es seguro:
   - las syscalls de la IPC corren con el cerrojo grande, igual que `process_exit`, así que nunca coinciden;
   - quien llama ya soltó la tabla de procesos, y el orden es IPC → tabla, así que no hay ciclo;
   - los stubs de las IRQ 1 y 12 prueban el cerrojo con `try_lock` (`irq_routed`) antes de tomarlo. Una IRQ en la misma CPU mientras se vacía lo ve ocupado y no espera; en la otra CPU lo tiene unas pocas instrucciones.
2. **Cada buzón lleva su dueño (`dueno`, el pid).** `send` descarta lo que haya de otro pid antes de encolar, y `recv` trata como vacío (y vacía) un buzón que no es del pid que lee. Ningún proceso puede leer lo del anterior de su ranura, aunque algún día el vaciado no llegue o llegue tarde.
3. La autocomprobación (`loopback_selftest`) guarda y restaura también el dueño.

## La prueba (TEST 4977)

```
[T4977-SONDA] 40 rondas de tres mensajes sin leer y SIGKILL: rondas con fuga=0 (primera: muerto=0 mensajes=0 src=0 dst=0) send_mal=0 montaje_mal=0
[TEST 4977] el buzon IPC de un proceso muerto no pasa al siguiente: 40 rondas de tres mensajes sin leer, SIGKILL y un hijo nuevo (root o uid 1001) que encuentra su buzon vacio
```

## Lo que la prueba no demuestra

La TEST 4977 pasa antes y después, porque en la CI nada compite por el cerrojo (ver `antes.md`). Comprueba la garantía, pero no puede distinguir el núcleo viejo del nuevo. Lo que cierra el defecto es el cambio en sí: el vaciado ya no tiene un camino que lo salte, y el dueño del buzón lo cubre por construcción. Para que fallase antes habría que generar IRQ 1 o 12 en la otra CPU (por ejemplo, con el comando 0xD2 del i8042 desde root), con efectos en la entrada del sistema durante el resto de la suite.

Registros completos en `notas/t175/` (fuera del repo): `posix_despues.txt.gz` y `runner_despues.txt.gz`.

CI: **3134/3134/0** en la run 48641729971 (`f015ec0`).
