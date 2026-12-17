# T-207 · salida ANTES del cambio

Núcleo y portix-rt de `ce4081a` **sin** el cambio, con las pruebas nuevas de `test_posix` (TEST 5000 a 5002) ya en la lista del runner. Ejecutado con `headless_runner.py --solo posix`, dos CPU, 2026-12-12.

Resumen: TOTAL: 2481 | PASSED: 2476 | FAILED: 5.

- **TEST 5000 a 5002:** fallan las tres (abajo).
- **T-001 y L2b:** los de siempre con `--solo`; leen ficheros que escriben secciones que no se ejecutan.

## El defecto

Al terminar, un proceso con padre pasaba a Zombie con **todo** su espacio de direcciones: páginas, tablas de páginas, pila de usuario y páginas COW compartidas con el padre. `process_exit_trampoline` cerraba los descriptores y dejaba lo demás «para el padre al recoger» (`kernel/src/process/scheduler.rs`, comentario de T-025 E3d). Si el padre no recogía, los marcos seguían ocupados. En Linux la memoria se libera al salir y el zombi solo guarda el estado de espera y los tiempos.

Al liberar, `process_exit` esperaba girando hasta 2 s si otra CPU tenía cargado el CR3 del muerto. Si vencía el plazo, dejaba las tablas huérfanas para siempre (`[E3d] … tablas huerfanas`).

## Las pruebas

- **5000:** seis hijos tocan cada uno 2 MiB anónimos (512 páginas) y salen sin que el padre los recoja. Cuando los seis están en `Z` (`/proc/<pid>/stat`), el padre comprueba:
  - `MemFree` de `/proc/meminfo` (el contador `marcos_libres`): los Zombie deben retener menos de un cuarto de lo que tocaron;
  - la ficha de `/proc/<pid>/status`: `VmHWM` y `Liberado`;
  - `ptrace(PEEKDATA)` sobre un Zombie debe dar `ESRCH`.

  Después los recoge con `wait4`: el código de salida y `ru_maxrss` deben seguir ahí, y `MemFree` debe volver a su valor.
- **5001:** el hijo toca 2 MiB, crea un hilo que gira sin llamadas al sistema (en la otra CPU) y sale con `exit_group`. Su espacio debe liberarse en menos de 1 s después de verlo Zombie, sin que nadie lo recoja.
- **5002:** igual que la 5001, pero con `sys_exit_group` de portix-rt. Debe salir con 53.

## Salida

```
[TEST 5000] FAIL: 6 Zombie retienen 3189 paginas (tocaron 3072; deben retener menos de un cuarto); ficha del Zombie: VmHWM=None kB, Liberado=None marcos (deben ser >= 2048 kB y >= 512); ptrace PEEKDATA de un Zombie = 0 (debe ser ESRCH, -3);
[TEST 5001] FAIL: el Zombie con un hilo que estaba sobre su CR3 no libero su espacio en 1 s (Liberado=None, retiene 553 paginas);
[TEST 5002] FAIL: sys_exit_group(53) murio por la senal 11 (estado 0xb) en vez de salir con 53
```

- **5000:** los seis Zombie retienen 3189 páginas, más de las 3072 que tocaron, porque también retienen sus tablas y su pila. `ptrace` lee la memoria del muerto como si estuviera vivo.
- **5001:** retiene 553 páginas hasta que lo recogen.
- **5002:** en la serie aparece `[R3-EXC] general_protection PID=836 RIP=0x000000002000C010 … signal=11`. `sys_exit_group` de portix-rt llamaba a `int 0x80` con el 231, que en la tabla nativa es `SYS_SHMAT`. La llamada volvía con error, el proceso caía en el `hlt` de después y moría con #GP. Este hallazgo salió al escribir la 5001; el usuario eligió arreglarlo dentro de T-207. Lo usa `dbg` (`userland/bin/dbg/src/main.rs:2209` y `2388`).
