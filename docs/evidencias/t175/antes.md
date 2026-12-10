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

## Reproducción real con el i8042 (TEST 4978, 2026-11-28)

Pedida por el usuario para que la prueba falle antes del cambio. Núcleo de `6bf07ea` (el `ipc.rs` de antes de T-175) con las TEST 4977 y 4978. `headless_runner.py --solo test_posix`.
Resumen: TOTAL: 2454 | PASSED: 2451 | FAILED: 3 (T-001, L2b y la TEST 4978).

**Montaje.** La sonda (root) va en la CPU 1 con todos sus hijos, registra los puertos 0x60 y 0x64 (`IOPORT`) y enruta la IRQ 1 a sí misma (`REG_IRQ`). Con la ruta puesta, el stub de la IRQ 1 no lee el teclado: llama a `notify_irq`, que toma el cerrojo de la IPC, escribe «[IPC] IRQ1 -> PID» en la serie, busca el pid en la tabla de procesos y encola un aviso. Todo eso con el cerrojo tomado.

**Cada ronda (160).** La víctima V espera la señal del padre por una tubería; el padre le encola tres mensajes (tipo 0x4978) y se la da. V, sin leerlos, escribe 0xD2 en el 0x64 y 0xAA en el 0x60: el i8042 pone ese byte en su salida como si viniera del teclado y levanta la IRQ 1, que el 8259 entrega a la CPU 0. 0xAA es soltar Shift izquierdo, inocuo si llegara al driver. V espera un retardo que cambia con la ronda (de 0 a 62 000 vueltas) y sale: `process_exit` en la CPU 1 coincide con `notify_irq` en la CPU 0. El padre recoge a V, vacía el i8042 y sus propios avisos, y un hijo nuevo (uid 1001 en las rondas impares) cuenta su buzón.

**Al final**, `REG_IRQ(1, 0)` debe quitar la ruta. Se inyecta otro byte y, tras 3 ticks, el bit OBF (bit 0) del 0x64 debe estar a 0: lo ha leído el driver del núcleo.

```
[T4978-SONDA] 160 rondas con IRQ 1 inyectada (i8042 0xD2) mientras la victima sale en la otra CPU: rondas con fuga=3 (primera: ronda=0 muerto=157 mensajes=3 src=156 tipo=0x4978) avisos_irq_recibidos=160 send_mal=0 montaje_mal=0; quitar ruta=0 inyeccion=true estado_8042_tras_quitar=0x1d
[TEST 4978] FAIL: fallos_sonda=0x9 (bits: 0 un hijo nuevo recibio mensajes del muerto, 1 SYS_SEND al vivo fallo, 2 sin montaje, 3 REG_IRQ con pid 0 no quito la ruta)
```

- **Bit 0, el defecto:** en 3 rondas el hijo nuevo recibió los tres mensajes del muerto (src = la sonda, tipo 0x4978). La serie tiene exactamente 3 «lock busy», y cada uno va justo detrás de un aviso de la IRQ:

  ```
  PROC: exit PID=157 name='test_posix' code=0 ...
  [IPC] IRQ1 -> PID 156
  [IPC] cleanup_process: lock busy, skipping
  ```

  Es una carrera: cuántas rondas pierden la vaciada depende de cuándo atiende la CPU 0 la IRQ, y varía de una pasada a otra. Con 160 rondas y el retardo barriendo la ventana, en esta pasada fueron 3.
- **Bit 3:** el núcleo viejo guardaba `Some(0)` como ruta, así que la IRQ seguía desviada y nadie leía el byte (0x1d: OBF a 1).
- Los 160 avisos de la IRQ llegaron a la sonda: cada inyección produjo su IRQ.

Registros completos en `notas/t175/irq/` (fuera del repo): `antes_posix.txt.gz`, `antes_serial.log.gz` y `antes_runner.txt.gz`.
