# T-207 · salida DESPUÉS del cambio

Núcleo y portix-rt de `ce4081a` con el cambio, y las TEST 5000 a 5002 en la lista del runner. Ejecutado con `headless_runner.py --solo posix`, dos CPU, 2026-11-28.

Resumen: TOTAL: 2481 | PASSED: 2479 | FAILED: 2.

- **T-001 y L2b:** los dos fallos, los de siempre con `--solo`.
- Las tres pruebas nuevas pasan.

```
[TEST 5000] los Zombie no retienen memoria: 6 Zombie retienen 0 paginas de 3072 tocadas; ficha VmHWM 6224 kB, Liberado 528 marcos; PEEKDATA ESRCH; wait4 ru_maxrss >= 6224 KiB
[T-207] espacio de PID=834 en uso por otra CPU o hilo: a la cola de pendientes
[TEST 5001] el espacio de un Zombie con un hilo en otra CPU se libera al soltarlo: liberado 552 marcos 2 ticks despues de verlo Zombie; estado 47
[T-207] espacio de PID=836 en uso por otra CPU o hilo: a la cola de pendientes
[TEST 5002] sys_exit_group de portix-rt sale con su codigo: WEXITSTATUS 53 y el hilo terminado con el grupo
```

En la 5001 y la 5002, el hilo seguía sobre el CR3 en la otra CPU cuando el líder pasó a Zombie. El espacio entró en la cola y se liberó en cuanto el hilo murió (2 ticks).

CI: la de `ff1180c` (run 49065910884) se colgó en la TEST 4977 por el defecto de T-210 ([evidencias](../t210/antes.md)); **3163/3163/0** en la run 49225460269 (`bb4f7ea`, T-210).

## El cambio

Las decisiones del usuario están en las preguntas de T-207: «cola», «sí» y «ficha».

### 1. El espacio se libera al salir

`liberar_mm_al_salir` (`kernel/src/process/mod.rs:5020`) se llama desde el trampolín de salida (`kernel/src/process/scheduler.rs:1048`). Esa CPU ya dejó el CR3 del muerto y su pila de núcleo ya está diferida (T-025 E3d), y se llama antes de publicar el Zombie. Hace esto:

- toma el último RSS (`maxrss_pag`, para `ru_maxrss`) y escribe los `MAP_SHARED` de fichero (`cerrar_shared_mmaps`);
- pone a 0 el `cr3` de la ranura: nadie vuelve a leerlo ni a liberarlo al recogerlo;
- entrega el espacio a `entregar_mm` (`mod.rs:4973`).

No toca a los hilos ni a un líder que `exec` deja estacionado.

### 2. La cola de pendientes, sin espera

`entregar_mm` libera en el momento (`liberar_mm`, `mod.rs:4918`) si nadie usa el CR3. `mm_en_uso` (`mod.rs:4902`) comprueba tres cosas: que otra CPU no lo tenga cargado, que esta tampoco, y que ninguna ranura viva lo lleve (un hilo de `exit_group` que aún no ha muerto en su CPU).

Si alguien lo usa, el espacio va a `MM_PENDIENTES` (`mod.rs:4895`, 32 huecos). `reintentar_mm_pendientes` (`mod.rs:4997`) vuelve a mirar la cola en estos puntos:

- en cada salida, en `process_exit` (`mod.rs:5234`), donde muere también el hilo que retenía el espacio;
- en el trampolín;
- en `fork` y `wait4` (`kernel/src/syscall/mod.rs:6064` y `6198`).

`process_exit` usa la misma cola (`mod.rs:5291`). Se acabó la espera girando de hasta 2 s del que recoge y la fuga «tablas huérfanas». Solo si la cola está llena vuelve al camino anterior.

### 3. La ficha del Zombie

`Process` tiene dos campos nuevos, `rss_al_morir` y `liberados_al_salir` (`kernel/src/process/types.rs:502-503`). `liberados_al_salir` cuenta los marcos que la liberación devolvió de verdad. Se mide con la celda de esta CPU de `LIBERADOS_TOTAL` (`ContadorCpu::de_esta_cpu`, `kernel/src/arch/percpu.rs:128`). La diferencia de `marcos_libres` mezclaba lo que asignaba la otra CPU mientras tanto: en una pasada dio 398 en vez de 528.

`/proc/<pid>/status` (`kernel/src/drivers/storage/procfs.rs:696-699`):

- muestra `VmHWM` (el pico, también para los vivos);
- en un Zombie, añade `VmRSSalMorir` y `Liberado: N marcos al salir`. Linux pierde estos datos al pasar a zombi.

Lo demás, como Linux:

- `vsize` y `rss` dan 0 (`mod.rs:1900`);
- `ptrace` PEEK/POKE dan `ESRCH` (`get_process_cr3`, `mod.rs:2223`); `process_vm_readv` y NUMA ya lo daban;
- `/proc/<pid>/maps` no recorre un CR3 a 0 (`kernel/src/system/devsuite.rs:926`).

La serie dice `PROC: zombie PID=… liberados=N marcos_libres=…` al liberar.

### 4. `sys_exit_group` de portix-rt

Ahora usa `syscall` con el 231 de la ABI Linux (`userland/crates/portix-rt/src/syscall.rs:1109`), no `int 0x80`.
