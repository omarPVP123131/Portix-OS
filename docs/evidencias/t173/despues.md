# T-173 · salida DESPUÉS del arreglo

`headless_runner.py --solo posix` con el arreglo (T-171 y T-173 juntos; el resumen y el resto de la tanda están en [`../t171/despues.md`](../t171/despues.md)), 2026-11-28.

**Arreglo:** `sys_send` (`kernel/src/syscall/mod.rs`) llama a `comprobar_envio_ipc` (`kernel/src/process/signals.rs`) antes de copiar o encolar nada. Es la regla de credenciales de `kill`: pasan el propio grupo de hilos, root, o un emisor cuyo uid real o efectivo coincide con el uid real o guardado del destino.
- Si no, `EPERM`.
- No se aplican las excepciones de las señales (SIGCONT en la sesión, el pid 1).
- Un destino inexistente o muerto deja seguir a `ipc::send`, que da `ESRCH` como antes.
- Sin proceso actual, falla cerrado.

Ahora el envío de 1001 al proceso de root da `EPERM` y su buzón queda vacío. Los envíos permitidos siguen llegando, y las pruebas de IPC de siempre siguen pasando: la TEST 118 (padre a hijo, mismo uid) y la TEST 120 (destino inexistente).

```
[T4967-SONDA] SYS_SEND 1001->root=-1 1001->1001=0 root->1001=0; buzon de root=0 buzon de 1001=2 (esperado -1, 0, 0; 0 y 2)
[TEST 4967] SYS_SEND con la regla de kill: 1001 a un proceso de root da EPERM y no se encola; 1001 a uno propio y root a uno de 1001 llegan
```

CI: **3123/3123/0** en la run 48170174134 (`89a7477`).
