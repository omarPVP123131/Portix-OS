# T-249 · Un cliente Wayland que no lee ya no frena el bucle del WM

- **Ticket:** T-249 (RFC-0018, P1). Informe del usuario del 2026-12-16, [`hallazgo.md`](../informe-iso/hallazgo.md) §6.
- **Prueba:** TEST 5027 (nueva) en `test_posix`.
- **Código:** `userland/bin/portix-wl/src/real.rs`. `portix-wm` incluye este fichero con `#[path]`, así que el WM recibe el mismo cambio.

## El fallo

`send_all` escribía cada evento con `sendmsg`. Cuando el socket del cliente estaba lleno (las tuberías de AF_UNIX
miden 4096 bytes), esperaba hasta 1 s con `poll(POLLOUT)` y después devolvía `-11`. `pointer_input`
actualizaba su estado después de enviar, así que con el error no cambiaba nada y la vuelta siguiente volvía a mandar
el mismo `wl_pointer.leave`. El registro del usuario lo muestra en bucle: `[T006-POINTER] enter=0`,
`[TXH] … op=1 sz=16` y `[T006-WM-FAIL] puntero Wayland rc=-11`. Con un cliente parado, cada movimiento del ratón
congelaba el escritorio un segundo, y nadie lo desconectaba.

## El cambio

- **Una cola de salida por cliente** (`Client::encolar`). Cada evento entra en la cola, y se escribe lo que cabe
  con `sendmsg` no bloqueante. Lo que sobra sale en las vueltas siguientes: `WaylandServer::poll` vacía las colas
  al principio de cada vuelta, sin esperar a nadie. `send_all` y `send_with_fd` desaparecen, y ya no queda ningún
  `poll` con espera en el camino del WM.
- **Un límite de 64 KiB por cola** (unos 3000 movimientos del puntero). Si un evento lo superaría, el cliente queda
  marcado y se desconecta. El serial guarda el motivo en dos líneas:
  `[T249-COLA-LLENA] fd=… pendientes=… nuevos=… limite=65536` y
  `[T249-WL-DESCONECTA] slot=… motivo=cola de salida llena rc=-105 …`.
  Un error de escritura (el cliente cerró) también desconecta, con `motivo=error al escribir`. El WM sigue con
  los demás clientes y no recibe el error: `set_slot_focus`, `slot_key_char`, `slot_pointer_input`,
  `request_close_slot` y `request_resize_slot` pasan por `tras_envio`.
- **Primero el estado, después el envío.** `pointer_input` guarda `pointer_inside`, `pointer_down` y la posición
  antes de encolar. `key_char` cuenta la tecla antes de encolar, y `set_focus` ya lo hacía. Así no se vuelve a
  mandar nada, aunque falle el envío.
- **Los descriptores también van por la cola.** La keymap (`keymap_memfd`) y el fd que el portapapeles reenvía viajan
  con el primer byte de su mensaje (SCM_RIGHTS), en orden con los demás eventos. La cola es dueña del fd: lo cierra
  al enviarlo o al descartarlo.
- **`serve`** (el servidor de un solo cliente de `portix-wl --serve`, que usan TEST 5023 y TEST 4988) espera a
  `POLLOUT` cuando tiene salida pendiente. Con `--once` vacía la cola antes de cerrar.
- **`portix-wl --serve --simular-wm`** (nuevo). Corre `WaylandServer`, el código del WM, sin pantalla ni ratón, y
  en cada vuelta mueve el puntero un píxel sobre cada ventana, como hace el WM. Termina 300 ms después de quedarse
  sin clientes.

## La prueba (TEST 5027)

1. `test_posix` lanza `portix-wl --serve --simular-wm`.
2. El cliente A abre una ventana con `wl_pointer` y un frame no uniforme. Desde ese frame recibe el puntero en
   cada vuelta. Después se para con `SIGSTOP`.
3. Mientras, el cliente B hace viajes `wl_display.sync`, y ninguno puede tardar 500 ms.
4. `test_posix` guarda una copia del socket de A y ve el `POLLHUP` sin leer: es la señal de que el servidor cortó a A.
5. Tras el corte, B hace 20 viajes más.
6. Con `SIGCONT`, A lee lo que quedaba y llega al fin de la conexión.

Los dos lados se midieron con el mismo `test_posix` y la misma `--simular-wm`. Solo cambia la cola.

| | Antes (`cffbfef` + modo y prueba) | Después |
|---|---|---|
| Viajes de B en la ventana | 21 en 20 s | 35, y 20 de ellos tras el corte |
| El peor viaje de B | **1010 ms** | **12 ms** |
| La vuelta más lenta del bucle | 1012 ms | 9 ms |
| A, parado | nunca se desconecta | se desconecta a los 150 ms por cola llena (65 524 bytes pendientes) |
| A, con `SIGCONT` | sigue abierta tras 10 s (3 265 376 bytes leídos), sale con 3 | lee 4096 bytes y llega al fin, sale con 0 |
| TEST 5027 | `fallos=0xf` | PASS |

Antes, el serial muestra `[T249-SIM] puntero slot=0 rc=-11` una vez por segundo (21 veces), con la misma
ráfaga de `[TXH] fd=4 id=8 op=2 sz=20` del informe. Después:

```
[T249-COLA-LLENA] fd=4 pendientes=65524 nuevos=20 limite=65536
[T249-WL-DESCONECTA] slot=0 fd=4 motivo=cola de salida llena rc=-105 pendientes=65524 limite=65536
[T249-A] fin de la conexion tras 4096 bytes
[T249-SIM] fin vueltas=52034 vuelta_max_ms=9
[TEST 5027] un cliente Wayland parado no frena el bucle del WM: 35 viajes de B, el peor 12 ms; A cortado a los 150 ms; 20 viajes tras el corte; A sale con estado 0x0
```

## Pasadas

- `--solo posix` antes: 2542/2545. Fallan TEST 5027, T-001 y L2b; las dos últimas fallan siempre en `--solo`
  porque necesitan el `debugfs` del anfitrión sobre la imagen de la pasada completa.
- `--solo posix` después: 2543/2545. Fallan T-001 y L2b. TEST 5023 y TEST 4988 (los otros clientes de
  `portix-wl`) pasan.
- Suite completa: 3248/3248/0 (ESPERADAS 3248). En ella, TEST 5027 da «35 viajes de B, el peor 12 ms; A cortado
  a los 149 ms», con la vuelta más lenta del bucle en 9 ms.

## Lo que queda fuera

- Las líneas `[TXH]` siguen saliendo por cada mensaje, ahora desde `encolar`. Son diagnóstico de T-006, y con un
  cliente parado llegan a unas 3000 antes del corte.
- T-248 (la orden de la terminal del WM congela el bucle) y T-250 (salida después de Ctrl+Z) son otros tickets
  del mismo informe.
