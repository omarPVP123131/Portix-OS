# T-233 · DESPUÉS del cambio

TEST 2772 escribe y relee su propio fichero, `/tmp/test_posix_2772.txt`. Comprueba lo mismo
(escribir y releer idéntico), y si falla escribe el errno de cada llamada y el modo de `/tmp`.

## Dos pasadas seguidas de la suite rápida local

```
  ✓ TEST 2772: Editor File Persistence (/tmp/test_posix_2772.txt) [PASS]
  TOTAL: 2811 | PASSED: 2811 | FAILED: 0
RUNNER_RC=0
```

```
  ✓ TEST 2772: Editor File Persistence (/tmp/test_posix_2772.txt) [PASS]
  TOTAL: 2811 | PASSED: 2811 | FAILED: 0
RUNNER_RC=0
```

Antes, la misma suite daba 2810/2811 en cada pasada.

## CI

Pendiente de la suite completa.
