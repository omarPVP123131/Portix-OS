# T-217 · Las reglas de C, medidas

Árbol de `08707d0` (2.2.0-alpha.8), 2026-11-28. Reglas: RFC-0024, regla 10, y
`docs/CODING_STANDARDS.md` (C). El script es `scripts/reglas_c.py`; qué mide cada regla está en su
cabecera.

## Qué se mide

Los `.c` y `.h` de `git ls-files`, sin `legacy/` (archivo), `docs/` (evidencias) ni
`scripts/referencia/` (cabeceras copiadas de Linux): **14 ficheros, 2041 líneas**. El ticket pedía
`userland/`; se miden también los de `scripts/` (las tres sondas de la suite y las pruebas de los
compiladores invitados), que siguen la misma guía. `userland/linux-gui/` es de terceros: se mide y
se informa, pero no hace fallar.

## Antes

`python3 scripts/reglas_c.py --todo` sobre `08707d0`, código 1:

```
FALLO scripts/pcc_prueba.c:42: malloc-sin-comprobar: txt = malloc(…) sin comparar con NULL
FALLO scripts/pcc_prueba.c:42: malloc-sin-free: txt = malloc(…) sin free(txt) en su función ni return txt
admitido scripts/pcc_prueba.c:43: cadena-sin-limite: strcpy: escribe sin límite; usa snprintf o strncpy con terminador  [prueba del compilador invitado PCC: su runtime (PRELUDIO de portix-cc) trae strcpy y no strncpy, snprintf ni memcpy; el origen es un literal de 10 bytes en un bloque de 64]
FALLO scripts/sondas/t005_hilos.c:50: malloc-sin-free: buf3 = malloc(…) sin free(buf3) en el fichero ni return buf3
FALLO scripts/sondas/t005_hilos.c:51: cadena-sin-limite: strcpy: escribe sin límite; usa snprintf o strncpy con terminador
FALLO scripts/sondas/t017_exec_hilo.c:34: tipo-de-ancho-variable: unsigned long: usa un tipo de stdint.h (int16_t, int64_t, uint64_t…)
FALLO userland/c_linux/px-banco.c:65: tipo-de-ancho-variable: long long: usa un tipo de stdint.h (int16_t, int64_t, uint64_t…)
FALLO userland/c_linux/px-banco.c:66: tipo-de-ancho-variable: long long: usa un tipo de stdint.h (int16_t, int64_t, uint64_t…)
FALLO userland/c_linux/px-banco.c:77: tipo-de-ancho-variable: long long: usa un tipo de stdint.h (int16_t, int64_t, uint64_t…)
reglas de C (T-217): 14 ficheros; 8 fallos (cadena-sin-limite 1, malloc-sin-comprobar 1, malloc-sin-free 2, cabecera-sin-guarda 0, tipo-de-ancho-variable 4); 1 admitidos (terceros y excepciones con motivo)
FAIL: arregla cada fallo o, si hay motivo, añádelo a EXCEPCIONES con él (RFC-0024, regla 10)
```

Los 8 fallos, por regla: 1 `strcpy`, 1 `malloc` sin comprobar, 2 sin `free`, 4 tipos de ancho que
depende de la plataforma. Ninguna cabecera sin guarda (la única, `studio_window.h`, de terceros,
lleva `#pragma once`) y ningún `gets`. El código de terceros no dio ningún fallo.

## Qué se hizo con cada uno

Eran pocos y pequeños, así que se arreglaron en el mismo cambio en vez de abrir otro ticket:

| Fallo | Arreglo |
|---|---|
| `t005_hilos.c:50-51`: `strcpy` en un `malloc(64)` que nadie libera | `snprintf(buf3, 64, …)` si el `malloc` no da `NULL`; `main` lo libera tras la comprobación 3 |
| `pcc_prueba.c:42`: `malloc` sin comprobar ni liberar | `if (!txt)` con `[PCC-FAIL]` y `free(txt)` (el runtime de PCC trae `free`) |
| `pcc_prueba.c:43`: `strcpy` | **excepción con motivo**: el runtime de PCC (`PRELUDIO` de `userland/bin/portix-cc/src/codegen.rs`) solo trae `strcpy`; ni `strncpy`, ni `snprintf`, ni `memcpy` |
| `t017_exec_hilo.c:34`: `unsigned long ocupado` | `uint64_t`, impreso con `PRIu64` |
| `px-banco.c:65, 66, 77`: `long long` | `int64_t`; los `printf` con `PRId64`/`PRIu64` en vez de las conversiones a `long long` |

`long` a secas se admite: es lo que devuelven `syscall` y `sysconf` en la ABI de Linux, y lo usan
las sondas para eso. Las conversiones (`(long long)x`) no son declaraciones y no cuentan.

## Después

`python3 scripts/reglas_c.py --todo`, código 0:

```
admitido scripts/pcc_prueba.c:44: cadena-sin-limite: strcpy: escribe sin límite; usa snprintf o strncpy con terminador  [prueba del compilador invitado PCC: su runtime (PRELUDIO de portix-cc) trae strcpy y no strncpy, snprintf ni memcpy; el origen es un literal de 10 bytes en un bloque de 64]
reglas de C (T-217): 14 ficheros; 0 fallos (cadena-sin-limite 0, malloc-sin-comprobar 0, malloc-sin-free 0, cabecera-sin-guarda 0, tipo-de-ancho-variable 0); 1 admitidos (terceros y excepciones con motivo)
PASS
```

Para ver que falla de verdad, se volvió a poner el `strcpy` en `t005_hilos.c`:

```
FALLO scripts/sondas/t005_hilos.c:51: cadena-sin-limite: strcpy: escribe sin límite; usa snprintf o strncpy con terminador
reglas de C (T-217): 14 ficheros; 1 fallos (cadena-sin-limite 1, malloc-sin-comprobar 0, malloc-sin-free 0, cabecera-sin-guarda 0, tipo-de-ancho-variable 0); 1 admitidos (terceros y excepciones con motivo)
FAIL: arregla cada fallo o, si hay motivo, añádelo a EXCEPCIONES con él (RFC-0024, regla 10)
```

con código 1. `scripts/test_t217_reglas_c.py` (14 pruebas) da a cada regla un caso que falla y otro
que pasa, y comprueba que el repo real no tiene fallos fuera de lo admitido y que ninguna excepción
sobra.

Los cuatro `.c` que compila el repo siguen pasando `scripts/c_del_repo.py` (`-Wall -Wextra
-Werror`, también con `_FORTIFY_SOURCE=3`). La salida de `px-banco` no cambia de formato (misma
`BANCO-INFO` y mismas líneas `BANCO`, comparadas con el binario de antes en el anfitrión), y
`t005_hilos` da `T005-1` … `T005-5: ok` en el anfitrión.

## Certificación

Run 49727256002 (`ece7ace`), todos los trozos de la suite completa y las comprobaciones del
repositorio en verde. Anotación de la certificación:

```
CERTIFICA: la unión de los trozos equivale a la suite completa
  TOTAL: 3178 | PASSED: 3178 | FAILED: 0  (esperadas: 3178)
```
