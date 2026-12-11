# T-187 · salida ANTES del cambio

Núcleo de `a3ed3fd` sin el cambio, con la prueba nueva de `test_posix` (TEST 4980). `headless_runner.py --solo test_posix` con dos CPU, 2026-11-28.
Resumen: TOTAL: 2456 | PASSED: 2453 | FAILED: 3

Los otros dos fallos (T-001 y L2b) son comprobaciones del cierre que leen ficheros escritos por secciones que `--solo` no ejecuta.

## El defecto

`sys_access` (y con él `faccessat` y `faccessat2`) solo comprobaba que la ruta existiera. Con `R_OK`, `W_OK` o `X_OK` devolvía 0 aunque el proceso no tuviera ese permiso. Ignoraba `AT_EACCESS`, y en `/dev` daba `ENODEV` porque solo miraba los sistemas de ficheros del contrato.

## La prueba (TEST 4980)

Root crea en `/tmp` (ramfs) y en `/` (ext2) ficheros con dueño, grupo y modo conocidos: 0600, 0644, 0755, 0640 del grupo 1002, 0040 del grupo 1003, 0407 del uid 1001, 0100, y un directorio 0700. Luego comprueba tres cosas:

- **Como root:** `R_OK|W_OK` en 0600 da 0. `X_OK` sin ningún bit x da `EACCES`, y con un bit x o en un directorio da 0. `W_OK` en `/boot/kernel.bin` (FAT de solo lectura) da `EROFS`. `/dev/null` con `R_OK|W_OK` da 0.
- **Un hijo con uid 1001, gid 1002 y grupo suplementario 1003:** cada bit pedido se mira en su clase.
  - 0600 de root: `R_OK` da `EACCES` (también en ext2 y con `faccessat` y `faccessat2`).
  - 0644: `R_OK` da 0, y `W_OK` y `X_OK` dan `EACCES`.
  - 0640 del grupo 1002 y 0040 del 1003: `R_OK` da 0 y `W_OK` da `EACCES`.
  - 0407 suyo: `R_OK` da 0 y `W_OK` da `EACCES`. Cuenta la clase de dueño, aunque «otros» tenga `w`.
  - Directorio 0700: `X_OK` da `EACCES`.
- **Uid real frente a efectivo:**
  - Con real 1001 y efectivo 0: `access` da `EACCES` y `faccessat2` con `AT_EACCESS` da 0.
  - Con real 0 y efectivo 1001: `access` da 0 y `AT_EACCESS` da `EACCES`.

```
[T4980-SONDA] root=0x1a uid1001=0x7fa real1001_ef0=0x1 real0_ef1001=0x2
[TEST 4980] FAIL: fallos=0x97fa1a (root: bit 0 R_OK|W_OK en 0600 no dio 0, 1 X_OK sin bits x no dio EACCES, 2 X_OK con un bit x o en directorio no dio 0, 3 W_OK en /boot no dio EROFS, 4 /dev/null no dio 0, 5 sin montaje; uid 1001: bit 8 F_OK, 9 R_OK en 0600 ajeno no dio EACCES, 10 R_OK en 0644, 11 W_OK en 0644 no dio EACCES, 12 X_OK, 13 clase de grupo, 14 grupo suplementario, 15 clase de dueno, 16 ext2 no dio EACCES, 17 faccessat/faccessat2 no dieron EACCES, 18 X_OK en directorio 0700; real/efectivo: bit 20 access con real 1001 no dio EACCES, 21 AT_EACCESS con efectivo 0 no dio 0, 22 access con real 0 no dio 0, 23 AT_EACCESS con efectivo 1001 no dio EACCES; bit 30 un hijo no informo)
```

Lo que falló:

- **Root:** `X_OK` sin bits x dio 0; `W_OK` en `/boot` dio 0 en vez de `EROFS`; `/dev/null` dio `ENODEV` (-19).
- **Uid 1001:** todas las comprobaciones que esperan `EACCES` dieron 0 (ramfs, ext2, `faccessat`, `faccessat2`, las tres clases y el directorio).
- **Real frente a efectivo:** `access` con real 1001 dio 0 y `AT_EACCESS` con efectivo 1001 dio 0. Las dos comprobaciones que esperan 0 pasaban por casualidad, porque antes todo daba 0.

Registros completos en `notas/t187/` (fuera del repo): `posix_antes.txt.gz` y `runner_antes.txt.gz`.
