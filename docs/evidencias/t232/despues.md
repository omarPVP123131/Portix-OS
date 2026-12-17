# T-232 · salida DESPUÉS del cambio

Árbol de T-232, 2026-12-15. Antes: [`antes.md`](antes.md).

## Herramienta y freno

```
$ grep -n "PORTIX_VERSION" kernel/src/version.rs
13:pub const PORTIX_VERSION_PRE: &str = "alpha.1";
15:pub const PORTIX_VERSION: &str = "2.2.0-alpha.1";

$ python3 scripts/subir_version.py --comprobar
[PASS] versión 2.2.0-alpha.1: 0 sellos de otras versiones

$ python3 scripts/subir_version.py --alpha --simular | tail -1
[SIMULADO] 2.2.0-alpha.1 -> 2.2.0-alpha.2: 54 líneas

$ python3 scripts/subir_version.py 2.2.0 --simular
[FRENO] la 2.2.0 cierra la etapa 0 y A y quedan 26 tickets sin «Hecho»: T-166, T-168, T-170, T-177, T-180, T-188, T-192, T-206, T-208, T-217, T-219, T-220, T-221, T-222, T-223, T-224, T-225, T-232, T-058, T-059, T-152, T-153, T-156, T-157, T-091, T-105
[FAIL] no se sube 2.2.0-alpha.1 -> 2.2.0 (RFC-0003)
rc=1

$ cd scripts && python3 -m unittest test_subir_version test_verificar_estado
Ran 26 tests in 3.026s

OK
```

El freno sigue en pie para la final: la 2.2.0 no sale mientras queden tickets de las etapas 0 y A sin
«Hecho». La lista sale antes de marcar T-232 como «Hecho». Las preversiones no frenan.

## Dentro de Portix (suite rápida local, TCG)

Imagen construida con `2.2.0-alpha.1`; el runner toma `VERSION` de `version.rs`:

```
  ✓ TEST 2651: Unified Version 2.2.0-alpha.1 Verification [PASS]
  ✓ ELF: /bin/uname -sr (sistema y version del nucleo) [PASS]
  ✓ FAT32: /etc/os-release Metadata            [PASS]
  ✓ TEST 487: ProcFS Version String Query      [PASS]
  ✓ TEST 1321: /proc/version Pseudo-File Read  [PASS]
  TOTAL: 2811 | PASSED: 2808 | FAILED: 3
```

Dos de los tres fallos eran las pruebas de HTTPS por bucle local, que esperaban la longitud del
JSON con «2.1.1». La respuesta sí llegaba entera, con la versión nueva:

```
[CURL] HTTP/1.1 200 OK (Content-Length: 191)
{"status":"online","os":"Portix OS","version":"2.2.0-alpha.1","arch":"x86_64","kernel":"Rust no_std","web_server":"Portix httpd/2.2.0-alpha.1","http_version":"HTTP/1.1","cores":4,"smp":true}
```

Ahora la longitud sale de la versión (`_LONGITUD_API_STATUS = 165 + 2 * len(VERSION)`). El tercero, TEST
2772 (`write` en `/tmp/pvi_out.txt`), no tiene que ver con la versión. La segunda pasada, ya con el
cambio, da `TOTAL: 2811 | PASSED: 2810 | FAILED: 1`, y TEST 2772 vuelve a fallar
(`wr=false, rd=false`). En la CI pasa, así que solo falla en local (T-233).

CI: **3175/3175/0** en la run 49613717379 (`7677fc3`):

```
CERTIFICA: la unión de los trozos equivale a la suite completa
  TOTAL: 3175 | PASSED: 3175 | FAILED: 0  (esperadas: 3175)
```
