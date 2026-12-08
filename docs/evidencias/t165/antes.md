# T-165 · salida ANTES del arreglo

Núcleo de `6d5756f` sin el arreglo, solo con las pruebas nuevas de `test_posix` (TEST 4963 y 4964). `headless_runner.py --solo posix`, 2026-11-28.
Resumen: TOTAL: 2440 | PASSED: 2437 | FAILED: 3

Los otros dos fallos (T-001 y L2b) son comprobaciones del cierre que leen ficheros escritos por secciones que `--solo posix` no ejecuta.

Lo que muestran las pruebas:

- **4963, el hijo escribe:** tras `fork`, el hijo pone `PROT_WRITE` en una página de código heredada y escribe `0xcc` en ella. El byte del padre pasa de `0x50` a `0xcc`: el hijo escribió en el código del padre.
- **4963, el padre escribe:** el defecto va en los dos sentidos. El padre hace lo mismo sobre una página que su hijo ya heredó y el hijo ve `0xcc`.
- **4964:** pasa ya antes. Escribir en el código heredado *sin* `mprotect` mata al hijo con SIGSEGV y el padre no cambia. Es una guarda para el arreglo, que añade una marca a esas páginas: la marca no debe conceder la escritura.

Causa: `fork` heredaba las páginas de sólo lectura de la imagen y del intérprete con el MISMO marco y sin marca COW (las escribibles sí la llevaban). `mprotect(PROT_WRITE)` sólo protege las páginas con marca COW, así que hacía escribible el marco compartido en el sitio. `fork_share_range` (mmap y brk) ya evitaba esto copiando esas páginas.

```
[T4963-SONDA] el hijo escribe: status=0x0 byte del padre antes=0x50 despues=0xcc
[T4963-SONDA] el padre escribe: mprotect=0 byte propio=0xcc; byte del hijo antes=0x50 despues=0xcc
[TEST 4963] FAIL: hijo=0x2 (bits: 0 el hijo no pudo escribir, 1 el byte del padre cambio, 2 byte inicial raro) padre=0x20 (bits: 3 mprotect del padre fallo, 4 el padre no ve su escritura, 5 el byte del hijo cambio, 6 el hijo no informo)
[T4964-SONDA] escritura sin mprotect: status=0xb byte del padre antes=0x50 despues=0x50
[TEST 4964] el codigo heredado por fork sigue siendo de solo lectura: escribirlo sin mprotect mata al hijo con SIGSEGV y el padre no cambia
```
