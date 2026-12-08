# T-161 · salida ANTES del arreglo

Núcleo de `9421259` (sin cambios en el núcleo) con las pruebas nuevas de `test_posix`; `headless_runner.py --solo posix`, 2026-11-28.
Resumen: TOTAL: 2428 | PASSED: 2423 | FAILED: 5

Los otros dos fallos (T-001 y L2b) son comprobaciones del cierre que leen ficheros escritos por secciones que `--solo posix` no ejecuta.

```
[TEST 2977] dynamic ramfs mount to /mnt verified
[TEST 2980] unmount syscall (sys_umount2, syscall 166) execution verified
[TEST 2982] root mount protection (-ebusy on '/') verified
[TEST 2984] mount unsupported failed: r=0 (se esperaba -19)
[T4951-SONDA] uid=1001 mount=0 umount2=0 umount2(/)=-16 mount(tipo inventado)=0
[TEST 4951] FAIL: base=0 fallos_sonda=15 (1 mount, 2 umount2, 4 umount2 de /, 8 mount con tipo inventado) tabla_igual=false fin=-22 final_igual=true
[TEST 4952] FAIL: inventado=0 vacio=0 (se esperaba -19) nulo=0 (se esperaba -22) tabla_igual=false tmpfs=0 umount2=0
```
