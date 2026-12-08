# T-160 · salida ANTES del arreglo

Núcleo de `e4fd4b3` (sin cambios en el núcleo) con la prueba nueva de `test_posix`; trozo ecosistema, 2026-11-28.
El padre ve el 0xCC que se escribió en el hijo, en la página de datos (COW) y en la de código.

```
[TEST 4950] FAIL: poke datos=0 codigo=0 peek datos=0 (0x90909090909090cc) codigo=0 (0x49502404c748cc) padre datos=0x90909090909090cc (era 0x9090909090909090) codigo=0x49502404c748cc (era 0x49502404c74850) hijo=0 (1 datos, 2 codigo)
```

Sonda del depurador (`scripts/dbg_probe.py`) antes del arreglo:

```
  SONDA DE DEPURACIÓN: 64/64 comprobaciones PASS
  [DBG-PROBE-PASS] cadena de depuración de Ring 3 verificada en runtime
```
