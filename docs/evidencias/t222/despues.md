# T-222 · DESPUÉS del cambio

Árbol de `355ffa1` con el cambio, 2.2.0-alpha.8, 2026-11-28. Local, en TCG (sin KVM). La
certificación es la suite completa de la CI: [Resultado](#resultado).

## El comprobador

`python3 scripts/codigo_vivo.py` (en `check_repo.py`), código 0:

```
[PASS] Código vivo: cada .rs lo declara su crate y cada guion lo alcanza la CI o tiene motivo
```

Antes daba código 1 con 152 piezas ([`antes.md`](antes.md)). Se borraron 162 ficheros; de las 152,
cinco se quedan:

| Pieza | Qué la ejecuta ahora |
|---|---|
| `scripts/test_exit_status.rs` | `scripts/test_t222_codigo_vivo.py` la compila con `rustc --test` y la corre: `test result: ok. 7 passed; 0 failed` |
| `scripts/portix_sdk.py` | prueba de humo en `test_t222_codigo_vivo.py`: `new` crea el proyecto y su ruta a portix-rt existe; `list` lista los módulos |
| `scripts/flash_usb.py` | excepción: necesita un USB físico |
| `scripts/forensia.py` | excepción: necesita un QEMU vivo con QMP |
| `scripts/sonda_spawn_cierre.py` | excepción: criterio de aceptación de T-092, abierto |

Las excepciones están en `scripts/codigo_vivo_excepciones.txt`, cada una con su motivo; el
comprobador falla si una no tiene motivo, no existe, ya la alcanza la CI o (las `.py`) no compila.

Para ver que falla de verdad, se repuso `terminal.rs` sin declararlo:

```
[FAIL] kernel/src/console/terminal/terminal.rs: ningún `mod` lo declara en el crate kernel (no se compila)
```

## Lo que cambia con el borrado

- `scripts/build.py`: sin `_compile_c_userland` ni `_find_xgcc` (solo la usaba esa), ni el import
  de `AVISOS_C`.
- `scripts/c_del_repo.py`: `[PASS] C del repo: 4 ficheros (4 variantes, …)`; el inventario queda en
  `t005_hilos.c`, `t017_exec_hilo.c`, `t018_futex_pi.c` (la suite) y `px-banco.c` (la línea base).
  Sus pruebas usan un guion de shell sintético, porque ya no queda ninguno que compile C.
- `scripts/deuda_safety.txt`: de 1004 a 988 entradas; las 16 que salen son de `terminal.rs`.
- `.gitignore`, `docs/CODING_STANDARDS.md`, `docs/COMPILACION_GUI_LINUX.md`, un comentario de
  `kernel/src/process/scheduler.rs` y un docstring de `scripts/paquetes_base.py` ya no citan lo
  borrado como vigente.
- `legacy/README.md`: el archivo, fuera de las comprobaciones.

## Suites locales

| Suite | Resultado | Fallos |
|---|---|---|
| `--rapida` (build limpia de la 2.2.0-alpha.8) | **2814/2814/0** | ninguno |
| `check_repo.py` | PASS, 734 pruebas unitarias (5 omitidas) | ninguno |

La rápida da lo mismo que en la 2.2.0-alpha.7: el borrado no toca nada que la suite ejecute.

## Resultado

Run 49720848833 (`8d71845`), todos los trozos de la suite completa y las comprobaciones del repositorio en verde.
Anotación de la certificación:

```
CERTIFICA: la unión de los trozos equivale a la suite completa
  TOTAL: 3178 | PASSED: 3178 | FAILED: 0  (esperadas: 3178)
```
