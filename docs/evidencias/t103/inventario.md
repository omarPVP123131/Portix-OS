# T-103 · Stubs nativos: inventario y lo que se hizo con cada uno

- **Ticket:** T-103 (RFC-0014, etapa 0) · **Criterio:** «revisados uno a uno».
- **Base:** master `17fe6bd`. Decisiones del usuario del 2026-11-28 (RFC-0014, «Decisiones»).

## Método

Se buscaron en `kernel/src/syscall/mod.rs` los manejadores que el despachador nativo puede alcanzar y
que **devuelven 0 sin tocar el estado del núcleo**, o que **copian al usuario datos fijos**. Primero
con un escáner y después leyendo cada uno a mano.

Ninguno estaba traducido en la ABI Linux: un binario de Linux ya recibía `ENOSYS`. El problema estaba
en la ABI nativa y en las pruebas de `test_posix` que daban por buena la simulación.

## Inventario y resolución

| Grupo | Llamada | Antes | Ahora | Pruebas |
|---|---|---|---|---|
| Reloj | `settimeofday` | root → 0 y la hora no cambiaba | real, solo root; precisión de µs; no escribe el CMOS (como Linux); zona horaria ≠ 0 → `EINVAL` (el núcleo no guarda zona); traducida en la ABI Linux (164) | 503, 504, 1911, 1912 (uid 1001: `EPERM`), 4944, `abi-linux hora`, `vdso-check ajuste` |
| Reloj | `clock_settime` | **cualquier usuario** → 0 y la hora no cambiaba | real, solo root, ns; solo `CLOCK_REALTIME`; una hora anterior al reloj monótono → `EINVAL`; traducida en la ABI Linux (227) | 528–530, 531 y 1882 (uid 1001: `EPERM`), 1883, 1884, 2204, 2205, 4944, `abi-linux hora`, `vdso-check ajuste` |
| Reloj | vDSO | época fija del arranque | la época (REALTIME − monótono) se publica empaquetada en segundos y ns, con acarreo, y la leen las tres rutas del vDSO | `vdso-check ajuste` |
| Montajes | `pivot_root` | root → 0 y no hacía nada | `ENOSYS`; necesita espacios de nombres de montaje, que tendrán su propia RFC | 518, 1892, 2458, 2459 → 1892 |
| Montajes | `move_mount` | root → 0 y no hacía nada | `ENOSYS`, por la misma razón | 1816, 1817 → 1816 |
| Montajes | `statmount` | se inventaba `mnt_id` 1 y FAT32 | lee la tabla real: id estable, padre (prefijo más largo; la raíz es su propio padre) y tipo | 589–591, 1125, 1812, 1813, 4946 |
| Montajes | `listmount` | se inventaba `[1, 2]` | todos los montajes o los hijos de uno, paginados por el último id visto; id inexistente → `ENOENT` | 592–594, 1814, 1815, 4946 |
| Capacidades | `capset` | validaba y devolvía 0 | `ENOSYS`; las concesiones llegan con la ABI propia (RFC-0004, RFC-0009) | 554, 555, 1798, 1799 → 554 |
| Capacidades | `capget` | root lo tiene todo, el resto nada | sin cambios: dice la verdad con «solo root» | 550, 551, 1795, 1796, 2447 |
| Planificador | `sched_setscheduler` / `setparam` | aceptaba FIFO/RR y prioridad 0–99 sin efecto | solo `SCHED_OTHER`; FIFO, RR, BATCH, IDLE y DEADLINE → `EPERM` hasta un planificador de tiempo real con RFC propia; prioridad ≠ 0 → `EINVAL` | 556–563, 4945 |
| Planificador | `sched_setattr` / `getattr` | ignoraba el nice y devolvía ceros | aplican y leen el nice real del proceso | 556, 557, 560, 1867–1871 (560 y 1870 piden el nice actual: sin root no se puede bajar), 2481, 4945 |
| Planificador | `sched_rr_get_interval` | 10 ms fijos | el cuanto real, `TIME_SLICE` (100 ms) | 680, 1090, 1433, 1624, 1649, 1982, 2427, 4945 |
| Planificador | puntero nulo en `sched_*` | `EFAULT` | `EINVAL`, como Linux (`!param` → `EINVAL`) | 257, 559, 563 |
| TLS de 32 bits | `set/get_thread_area` | **un descriptor global compartido por todos los procesos** | `ENOSYS`: Portix no tiene modo de 32 bits | 771–775, 1587–1589 → 771, 773 |
| Obsoletas | `ustat` | se inventaba 65 536 bloques libres | `ENOSYS` | 985–987, 1181–1183, 1449, 1640, 1641, 2028, 2029, 2640–2642 → 987; 1200 |
| Obsoletas | `lookup_dcookie` | siempre `ENOENT` | `ENOSYS` (Linux 6.8 también la retiró) | 519, 1893, 1894, 2248 → 1894 |
| Nombres | `getdomainname` | «portix.local» fijo, y `uname` decía «localdomain» | una sola fuente para las dos; sin sitio para el NUL → `EINVAL` | 954–956, 1164–1166, 1426, 1427, 1754, 1755, 2441, 2442, 4947 |
| Correctos | `mlockall`/`munlockall` | sin swap, todo está residente | sin cambios | 468–470 |
| Correctos | `sched_get_priority_max/min` | constantes por definición | sin cambios | 1222–1224, 2136, 2137, 2489–2492 |

«A → B» en la columna de pruebas: las pruebas A comprobaban el detalle de una simulación que ya no
existe y se borran; queda B, que comprueba `ENOSYS`.

## Recuento de la suite

29 pruebas de `test_posix` borradas (validaban simulaciones), 4 nuevas (4944–4947) y 2 comprobaciones
nuevas del ejecutor (`abi-linux hora`, `vdso-check ajuste`): de 3126 a **3103**.

## Hallazgos

- **El nice no pesa en el reparto.** `setpriority` lo guarda, pero el planificador no lo lee. Va a
  T-155, en la etapa B.
- **Temporizadores absolutos sobre `CLOCK_REALTIME`.** Los armados con `TIMER_ABSTIME` se convierten
  a relativos al armarlos, así que no siguen un cambio de hora. Linux sí los reajusta. Queda como
  pregunta para el usuario.
- **`setpriority` no comprueba el dueño.** Un proceso puede cambiar el nice de otro sin ser su dueño
  ni root. Queda como pregunta para el usuario.
- **Ids de montaje.** Son estables y crecientes por orden de montaje. La raíz no tiene el 1, porque
  `/tmp` y `/dev/shm` se montan antes. Linux tampoco garantiza número: desde 6.8, el `mnt_id` de
  `statmount` es un id único de 64 bits, distinto del de `mountinfo`.
