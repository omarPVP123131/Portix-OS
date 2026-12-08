# T-171 · salida ANTES del arreglo

Núcleo de `3d963e6` sin el arreglo, solo con las pruebas nuevas de `test_posix` (TEST 4966 de T-171 y 4967 de T-173, en la misma tanda). `headless_runner.py --solo posix`, 2026-11-28.
Resumen: TOTAL: 2443 | PASSED: 2439 | FAILED: 4 (TEST 4966, TEST 4967, y T-001 y L2b, que con `--solo posix` siempre fallan).

Lo que muestra la prueba: un proceso que empieza como root y baja a 1001/1001/1001 sigue leyendo el ratón y el teclado globales.

- **GET_MOUSE:** devuelve 0 y escribe la posición real del puntero (x=0x1ff, y=0x17f) en el búfer.
- **POLL_KEY:** devuelve 10, el `\n` que había quedado en la consola serie. El proceso de uid 1001 se quedó con una tecla que no era suya, y se la quitó a quien la esperaba.

Las TEST 2295 y 2296 pasaban a correr como 1001/1001/0 en este punto de `test_posix`. Desde T-171, cada una sube el euid a 0 con el uid guardado, consulta y lo devuelve a 1001, como un programa setuid. Pasan antes y después.

**Decisión del 2026-11-28:** POLL_KEY sin root da `EACCES` (-13) y no `EPERM`. EPERM es -1, que en esta llamada ya significa «sin tecla» (la TEST 2296 lo exige exacto).

```
[T4966-SONDA] uid 1001: GET_MOUSE=0 (x=0x1ff y=0x17f botones=0x0 rueda=0x0) POLL_KEY=10
[TEST 4966] FAIL: fallos_sonda=0x7 (bits: 0 GET_MOUSE no dio EPERM, 1 el bufer cambio, 2 POLL_KEY no dio EACCES, 3 sin montaje)
[TEST 2295] sys_get_mouse query state verified
[TEST 2296] sys_poll_key query verified
```
