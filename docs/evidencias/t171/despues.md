# T-171 · salida DESPUÉS del arreglo

`headless_runner.py --solo posix` con el arreglo (T-171 y T-173 juntos), 2026-11-28.
Resumen: TOTAL: 2443 | PASSED: 2441 | FAILED: 2 (T-001 y L2b, que con `--solo posix` siempre fallan).

**Arreglo** (`kernel/src/syscall/mod.rs`): `sys_get_mouse` y `sys_poll_key` llaman primero a `puede_tocar_hardware()`, la puerta de T-057 (euid 0; falla cerrado sin proceso actual).
- Sin root, `GET_MOUSE` devuelve `EPERM` (-1) sin tocar el búfer.
- `POLL_KEY` devuelve `EACCES` (-13) sin leer la UART ni el anillo de PS/2, así que no consume la tecla.

Con uid 1001: `EPERM` con el búfer intacto (los valores centinela 0x4966/0x5a siguen ahí) y `EACCES`. Las TEST 2295 y 2296 suben el euid a 0 con el uid guardado y siguen pasando.

```
[T4966-SONDA] uid 1001: GET_MOUSE=-1 (x=0x4966 y=0x4966 botones=0x5a rueda=0x4966) POLL_KEY=-13
[TEST 4966] teclado y raton solo para root: con uid 1001, GET_MOUSE da EPERM sin tocar el bufer y POLL_KEY da EACCES
[TEST 2295] sys_get_mouse query state verified
[TEST 2296] sys_poll_key query verified
```

## Resto de la tanda (mismo árbol)

| Tanda | Resultado |
|---|---|
| trozo ecosistema (incluye POSIX) | 2658/2658 |
| trozo base | 178/178 |
| trozo ring3 | 162/162 |
| trozo lenguajes (`portix-wm`, terminal y la ráfaga de `portix-bench teclas` desde la CPU 1) | 127/127 con build limpio (ver la nota) |
| sonda del depurador (`dbg_probe.py`) | PASS |
| arranque ISO BIOS y UEFI (`ci_arranque.py`) | PASS |
| `check_repo.py` | PASS |

**Nota sobre el trozo lenguajes.** Se ejecutó cuatro veces:
- Las dos primeras, con el arreglo y `--sin-build` sobre la imagen ya usada por la tanda anterior, se colgaron en el paso FIFO de T-015 (vueltas 2 y 7). La caída arrastró 29 comprobaciones posteriores; el WM, la terminal y la ráfaga de teclas pasaron antes del cuelgue.
  - El cuadro es siempre el mismo: el shell (busybox `sh`) queda «Running» en `wait_hlt_preemptible` con su hijo ya zombi, y las dos CPU están en `hlt`.
  - Es el cuelgue histórico de T-015/T-042, «vigilado, sin cerrar» desde la pasada 72a.
  - Ese camino no pasa por `GET_MOUSE`, `POLL_KEY` ni `SYS_SEND`: el núcleo no las llama por dentro y busybox usa la ABI Linux.
- Con build limpio pasó 127/127 sin el arreglo (A/B) y 127/127 con él.

Registrado como T-176 (etapa B, P2); no se toca aquí.

CI: **3123/3123/0** en la run 48170174134 (`89a7477`).
