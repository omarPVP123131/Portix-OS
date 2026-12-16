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

Run 49691443018 (`c50204f`), conclusión `success`. Anotación de la certificación:

```
CERTIFICA: la unión de los trozos equivale a la suite completa
  TOTAL: 3175 | PASSED: 3175 | FAILED: 0  (esperadas: 3175)
```

Con `[suite completa]` la CI no lanza la suite rápida (su job sale `skipped`), y es ahí donde
`pvi --test` y `test_posix` comparten arranque: la «Suite rápida — ring3» se comprueba en el
siguiente push sin `[suite completa]`.
