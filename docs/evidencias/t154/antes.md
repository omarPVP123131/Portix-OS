# T-154 · salida ANTES del cambio

Árbol de `1604a59` (T-150) con el comprobador nuevo, `scripts/verificar_sin_sustrato.py`, ejecutado
sobre los ficheros de ese commit (`userland/bin/test_posix/src/main.rs`, `docs/plan/TICKETS.md` y
`docs/PRUEBAS_PENDIENTES_TEST_POSIX.md`), 2026-11-28.

## El defecto

`test_posix` tenía **867** pruebas `SIN-SUSTRATO` (1345 líneas `println!`). Ninguna decía qué ticket
traería el subsistema que comprueba: `SIN-SUSTRATO` funcionaba como un cajón sin dueño. Además
mezclaba dos clases distintas:

- **467 llaman a una syscall de verdad** y reciben `-ENOSYS`: las 412 de la etapa 2c y las 99 de IPC
  System V, menos las que ya cuentan. Seis de ellas son de `syslog`, que es real desde TEST 4927, y
  seguían diciendo «`sys_syslog` sin implementar».
- **400 no tienen código**: un bloque `{ // [CICLO 46] … println!(…) }` que quedó al quitar la
  tautología («Vulkan», «Bluetooth 5.4», «TPM 2.0», «ML-KEM-768», «Docker Compose»…). Quince
  afirman cosas que Portix sí tiene (protocolo Wayland de `portix-wl`, `grep`/`wc`/`head`/`tail`,
  NVMe, edición de línea, VBE).

## Salida del comprobador

```
$ python3 -c 'import verificar_sin_sustrato as v; e = v.comprobar(Path("<árbol de 1604a59>")); print(len(e)); ...'
1346
userland/bin/test_posix/src/main.rs:10882: TEST 516 es SIN-SUSTRATO sin ticket (falta «(T-NNN)»)
userland/bin/test_posix/src/main.rs:10884: TEST 516 es SIN-SUSTRATO sin ticket (falta «(T-NNN)»)
userland/bin/test_posix/src/main.rs:10892: TEST 517 es SIN-SUSTRATO sin ticket (falta «(T-NNN)»)
…
docs/PRUEBAS_PENDIENTES_TEST_POSIX.md: la tabla dice 867 SIN-SUSTRATO y el código tiene 0
```

1346 errores: cada una de las 1345 líneas sin `(T-NNN)` y la tabla del documento, que dice 867
cuando el comprobador no encuentra ninguna con ticket.

Con el árbol de `1604a59` y la prueba nueva (`scripts/test_verificar_sin_sustrato.py`), `check_repo.py`
termina con código 1. De los 7 casos de la prueba nueva, 6 fallan; solo pasa el del recuento desfasado del
documento:

```
FAIL: test_hay_sin_sustrato_con_ticket
FAIL: test_repo_actual_pasa
FAIL: test_sin_ticket_falla            (no hay ninguna línea «SIN-SUSTRATO (T-201)» que quitar)
FAIL: test_ticket_inexistente_falla
ERROR: test_ticket_hecho_falla         (T-201 no existe en TICKETS.md)
ERROR: test_tickets_distintos_en_la_misma_prueba_falla
Ran 7 tests
FAILED (failures=4, errors=2)
```
