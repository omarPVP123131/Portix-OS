# T-164 · salida ANTES del arreglo

Núcleo de `67872ac` sin el arreglo, solo con las pruebas nuevas de `test_posix` (TEST 4961 y 4962, y la TEST 25 dejando a propósito el estado uid 1001/1001/0). `headless_runner.py --solo posix`, 2026-11-28.
Resumen: TOTAL: 2438 | PASSED: 2434 | FAILED: 4

Los otros dos fallos (T-001 y L2b) son comprobaciones del cierre que leen ficheros escritos por secciones que `--solo posix` no ejecuta.

Lo que muestran las pruebas:

- **4961, root:** `setuid(1001)` deja el uid real y el efectivo en 1001 pero el guardado en 0 (`resuid=(1001, 1001, 0)`). Con ese 0, el proceso puede volver a ser root por `setresuid`, justo lo que un servicio que suelta privilegios no debe poder hacer.
- **4961, sin root:** con 1001/1001/0, `setuid(0)` da EPERM aunque 0 es el guardado (Linux lo acepta y cambia solo el efectivo).
- **4962:** con uid 1001/1001/0 y gid 1002/1002/0, `seteuid(0)` y `setegid(0)` dan EPERM: no aceptan el guardado. Además, tras `setfsuid(0)` y `seteuid(1001)` el fsuid sigue en 0, y lo mismo el fsgid con `setegid(1002)`: en Linux, todo cambio del efectivo devuelve el fsuid/fsgid al efectivo.
- Los ids ajenos (`seteuid(2001)`, `setegid(2002)`, `setuid(2001)`) ya daban EPERM.
- **TEST 25:** pasa, ahora con `setresuid(1001, 1001, 0)` de root en vez de `setuid(1001)` y la vuelta `setuid(0)`, que fallaba en silencio.

```
[T4961-SONDA] root: setuid(1001)=0 resuid=(1001, 1001, 0); setuid(0)=-1 resuid=(1001, 1001, 0)
[T4961-SONDA] 1001/1001/0: setuid(2001)=-1 resuid=(1001, 1001, 0); setuid(0)=-1 resuid=(1001, 1001, 0)
[TEST 4961] FAIL: root=0xa (bits: 0 setuid(1001) fallo, 1 no quedaron 1001/1001/1001, 2 setuid(0) no dio EPERM, 3 los ids cambiaron) guardado=0xc0 (bits: 4 setuid(2001) no dio EPERM, 5 los ids cambiaron, 6 setuid(0) al guardado fallo, 7 no quedaron 1001/0/0, 8 sin estado previo)
[T4962-SONDA] seteuid(2001)=Err(-1) setegid(2002)=Err(-1) ids=((1001, 1001, 0), (1002, 1002, 0)); fsgid 0->setegid(1002)=Ok(())->0; fsuid 0->seteuid(1001)=Ok(())->0; setegid(0)=Err(-1) resgid=(1002, 1002, 0); seteuid(0)=Err(-1) resuid=(1001, 1001, 0)
[TEST 4962] FAIL: fallos_sonda=0x1f8 (bits: 0 seteuid(2001) no dio EPERM, 1 setegid(2002) no dio EPERM, 2 los ids cambiaron, 3 el fsgid no siguio al egid, 4 el fsuid no siguio al euid, 5 setegid(0) al guardado fallo, 6 no quedaron 1002/0/0, 7 seteuid(0) al guardado fallo, 8 no quedaron 1001/0/0, 10 sin estado previo)
[TEST 25] UID credentials transition verified: 0 -> 1001
```
