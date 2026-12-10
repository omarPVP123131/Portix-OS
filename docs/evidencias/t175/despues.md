# T-175 · salida DESPUÉS del cambio

Núcleo de `6bf07ea` con el cambio de `kernel/src/ipc.rs` y la TEST 4977. `headless_runner.py --solo test_posix`, 2026-11-28.
Resumen: TOTAL: 2453 | PASSED: 2451 | FAILED: 2

Los dos fallos son los mismos de siempre con `--solo` (T-001 y L2b, que leen ficheros de secciones que no se ejecutan). La TEST 4977 pasa, y también la 4967 (`SYS_SEND` con la regla de `kill`) y la autocomprobación de ida y vuelta de la IPC.

## El cambio

1. **`cleanup_process` espera con `lock()`.** Ya no hay «lock busy, skipping»: al recoger un proceso, su buzón se vacía siempre. Esperar es seguro:
   - las syscalls de la IPC corren con el cerrojo grande, igual que `process_exit`, así que nunca coinciden;
   - quien llama ya soltó la tabla de procesos, y el orden es IPC → tabla, así que no hay ciclo;
   - los stubs de las IRQ 1 y 12 prueban el cerrojo con `try_lock` (`irq_routed`) antes de tomarlo. Una IRQ en la misma CPU mientras se vacía lo ve ocupado y no espera; en la otra CPU lo tiene lo que tarda `notify_irq` (unas líneas en la serie y una búsqueda en la tabla de procesos), y el vaciado espera ese tiempo.
2. **Cada buzón lleva su dueño (`dueno`, el pid).** `send` descarta lo que haya de otro pid antes de encolar, y `recv` trata como vacío (y vacía) un buzón que no es del pid que lee. Ningún proceso puede leer lo del anterior de su ranura, aunque algún día el vaciado no llegue o llegue tarde.
3. La autocomprobación (`loopback_selftest`) guarda y restaura también el dueño.

## La prueba (TEST 4977)

```
[T4977-SONDA] 40 rondas de tres mensajes sin leer y SIGKILL: rondas con fuga=0 (primera: muerto=0 mensajes=0 src=0 dst=0) send_mal=0 montaje_mal=0
[TEST 4977] el buzon IPC de un proceso muerto no pasa al siguiente: 40 rondas de tres mensajes sin leer, SIGKILL y un hijo nuevo (root o uid 1001) que encuentra su buzon vacio
```

## Lo que la TEST 4977 no demuestra

La TEST 4977 pasa antes y después, porque en la CI nada compite por el cerrojo (ver `antes.md`). Comprueba la garantía, pero no distingue el núcleo viejo del nuevo. Para eso está la TEST 4978.

Registros completos en `notas/t175/` (fuera del repo): `posix_despues.txt.gz` y `runner_despues.txt.gz`.

CI: **3134/3134/0** en la run 48641729971 (`f015ec0`).

## Reproducción real con el i8042 (TEST 4978, 2026-11-28)

El núcleo con el cambio de T-175 y uno más en `register_irq`: **`REG_IRQ(irq, 0)` quita la ruta** (`None`) y la IRQ vuelve al driver del núcleo. Antes guardaba `Some(0)` y no había forma de devolverla. La serie lo dice: «[IPC] IRQ1 -> kernel (ruta quitada)». El montaje está en `antes.md`.
Resumen: TOTAL: 2454 | PASSED: 2452 | FAILED: 2 (los de siempre con `--solo`).

```
[T4978-SONDA] 160 rondas con IRQ 1 inyectada (i8042 0xD2) mientras la victima sale en la otra CPU: rondas con fuga=0 (primera: ronda=0 muerto=0 mensajes=0 src=0 tipo=0x0) avisos_irq_recibidos=160 send_mal=0 montaje_mal=0; quitar ruta=0 inyeccion=true estado_8042_tras_quitar=0x1c
[TEST 4978] el buzon IPC de un proceso muerto se vacia aunque una IRQ tenga el cerrojo: 160 rondas con IRQ 1 inyectada (i8042) mientras la victima sale en la otra CPU, ningun hijo nuevo recibe nada; REG_IRQ con pid 0 quita la ruta
```

- 0 rondas con fuga y **ningún** «lock busy» en la serie: el vaciado espera a que `notify_irq` suelte el cerrojo.
- Tras quitar la ruta, el byte inyectado lo lee el driver del núcleo: 0x1c, OBF a 0 (antes 0x1d).
- Efecto en el resto de la suite: el driver del teclado recibe un único 0xAA (soltar Shift izquierdo), que no cambia nada.

Registros completos en `notas/t175/irq/` (fuera del repo): `despues_posix.txt.gz`, `despues_serial.log.gz` y `despues_runner.txt.gz`.

CI de la TEST 4978: **3135/3135/0** en la run 48651062445 (`6b7fab3`).
