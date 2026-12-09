# T-178 · salida DESPUÉS del arreglo

Núcleo con el arreglo de T-178 sobre `fd2f006`; `headless_runner.py --solo conformance` con dos CPU, 2026-11-28.
Resumen: TOTAL: 2444 | PASSED: 2442 | FAILED: 2 (T-001 y L2b, que con `--solo` siempre fallan, como en [`antes.md`](antes.md)).

- **TEST 4968:** la lectura de 8192 tras morir el escritor devuelve los 4000 bytes y la siguiente, fin de datos. Leyendo como libuv, con el mismo lector lento, llegan los 16 512 bytes, todos correctos.
- **Arreglo:** la rama `SocketPairEnd` de `sys_read_impl` lee como `PipeRead`: copia por trozos de 512 bytes todo lo que hay en cola hasta `count` y para en cuanto la tubería se vacía. La espera de antes (bloqueante o `EAGAIN`) no cambia.
- **Réplica de `uv_spawn` (libuv 1.50) en local**, con la misma imagen: 16 512 de 16 512 y 200 000 de 200 000, en el hilo principal y desde un hilo.
- **Diferencia que queda y no es un defecto:** cada sentido del `socketpair` tiene un búfer de 4 KiB (Linux da unos 200 KiB). Un escritor que manda más espera a que el lector vacíe, como con una tubería llena.
- **Lo que no arregla:** dentro de `ninja`, el hijo de `uv_spawn` de CMake también moría antes de `execve` («libuv process spawn failed: » con el texto vacío). Eso es T-179 y se mira con la sonda gráfica de la CI sobre este arreglo.

```
[T4968-SONDA] socketpair: primera lectura=4000 segunda=0 (esperado 4000 y 0); como libuv=16512 de 16512 bytes, 0 distintos
[TEST 4968] read de socketpair devuelve todo lo que hay en cola: 4000 bytes de una vez tras morir el escritor, y 16512 enteros leyendo como libuv
```

CI: **3125/3125/0** en la run 48428155949 (`be53fd9`).
