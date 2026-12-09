# T-178 · salida ANTES del arreglo

Núcleo de `fd2f006` sin el arreglo, solo con la prueba nueva de `test_posix` (TEST 4968). `headless_runner.py --solo conformance` con dos CPU (`-smp 2`), 2026-11-28.
Resumen: TOTAL: 2444 | PASSED: 2441 | FAILED: 3

Los otros dos fallos (T-001 y L2b) son comprobaciones del cierre que leen ficheros escritos por secciones que `--solo` no ejecuta.

Lo que muestra la prueba:

- **Una lectura tras morir el escritor:** el hijo escribe 4000 bytes en un extremo de `socketpair` y termina. Una lectura de 8192 devuelve 128, y la siguiente otros 128 en vez de fin de datos.
- **Leyendo como libuv:** libuv da el socket por agotado cuando una lectura corta llega con `POLLHUP`. Con un lector lento (20 ms entre vueltas) llegan 12 544 de los 16 512 bytes que escribe otro hijo. Los que llegan son correctos: se pierde el final.

Causa: la rama `SocketPairEnd` de `sys_read_impl` (`kernel/src/syscall/mod.rs`) copiaba como mucho 128 bytes por llamada (`count.min(128)`). `readv`, `recv`/`recvfrom` y `recvmsg` pasan por la misma lectura.

```
[T4968-SONDA] socketpair: primera lectura=128 segunda=128 (esperado 4000 y 0); como libuv=12544 de 16512 bytes, 0 distintos
[TEST 4968] FAIL: fallos_sonda=0x2a (bits: 0 sin montaje, 1 la primera lectura no dio 4000, 2 datos distintos, 3 la segunda lectura no dio EOF, 4 el hijo no pudo escribir, 5 como libuv no llegaron los 16512)
```

## Cómo se encontró (T-109)

La sonda del ecosistema gráfico en la CI no compilaba Qt6 dentro de Portix: AutoMoc fallaba. Con el registro serie completo del artefacto se vio que, al repetir `cmake -E cmake_autogen` desde el shell, el hijo `g++ -dM -E` sí corría, pero `moc` fallaba con «could not parse file» sobre `moc_predefs.h`. CMake captura esa salida con `uv_spawn` y un `socketpair` por cada salida, y el fichero llegaba cortado.

Réplica en local, fuera de la suite: [`replica_uv_spawn.c`](replica_uv_spawn.c), `uv_spawn` de libuv 1.50 compilado estático como lo usa `cmWorkerPool` de CMake (un hijo que escribe N bytes en trozos de 8192 por su salida estándar):

```
gcc -O2 -static -pthread replica_uv_spawn.c <fuentes de libuv 1.50> -o t_uvreal
T-UVREAL principal captura=12544 esperado=16512 primer_byte_distinto=-1 CAPTURA-MAL
T-UVREAL principal captura=196736 esperado=200000 primer_byte_distinto=-1 CAPTURA-MAL
```

La traza del núcleo (`/proc/syscalls`) del proceso de libuv lo muestra: lecturas de 128 bytes una tras otra; la última de 128 llega con el hijo ya muerto y libuv cierra el socket.
