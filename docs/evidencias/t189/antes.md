# T-189 · salida ANTES del cambio

Núcleo de `41b2ad3` sin el cambio, con la prueba nueva de `test_posix` (TEST 4981) y la parte de usuario ya puesta (`sys_open_modo` en portix-rt). `headless_runner.py --solo test_posix` con dos CPU, 2026-11-28.
Resumen: TOTAL: 2457 | PASSED: 2454 | FAILED: 3

Los otros dos fallos (T-001 y L2b) son comprobaciones del cierre que leen ficheros escritos por secciones que `--solo` no ejecuta.

## El defecto

Solo `access` (T-187) miraba los permisos del inodo. El resto de llamadas no los comprobaba:

- **`open`:** un proceso sin privilegios abría para leer o escribir un fichero 0600 de otro dueño.
- **`execve`:** ejecutaba ficheros sin ningún bit x, también siendo root.
- **Crear, borrar y renombrar:** se podía hacer en un directorio 0755 de root (`creat`, `mkdir`, `unlink`, `rename`, `rmdir`, `link`, `symlink`, `mknod`).
- **Directorios del camino:** no hacía falta permiso x en ellos.
- **`open`, `creat` y `mkdir`:** ignoraban el modo pedido. Todo fichero nuevo salía 0666 & ~umask, así que `creat(f, 0600)` lo dejaba legible por todos.
- **`/tmp` de ramfs:** era 0755 de root, sin el bit sticky.

## La prueba (TEST 4981)

Root prepara en `/tmp`:

- un directorio 0755 con un fichero 0644, otro 0600 y un subdirectorio;
- un directorio 0700 con un fichero dentro;
- un guion 0644 (`#!/bin/sh`);
- un fichero 0666 suyo, directamente en `/tmp`.

Comprobaciones como root:

- ejecutar el guion sin bit x da `EACCES`;
- `/tmp` es 1777;
- puede crear y borrar en el 0755;
- con umask 022, `open(…, 0750)` y `mkdir(…, 0710)` quedan así en ramfs y en ext2.

Comprobaciones de un hijo con uid 1001 (gid 1002, suplementario 1003):

- **`open`:**
  - `O_RDONLY` del 0600 ajeno da `EACCES`;
  - en el 0644, `O_WRONLY`, `O_RDWR` y `O_TRUNC` dan `EACCES` y `O_RDONLY` vale;
  - crear un fichero o un directorio dentro del 0755 da `EACCES`.
- **Modificar el directorio 0755:** `unlink`, `rename`, `rmdir`, `link`, `symlink` y `mknod` dentro de él dan `EACCES`.
- **Directorio 0700:** `open`, `chdir` y `access` a través de él dan `EACCES`.
- **`execve`:** el guion sin bit x da `EACCES`; `/bin/false` (0755) se ejecuta y sale con 1.
- **Sticky de `/tmp`:** `unlink` y `rename` del fichero de root dan `EPERM`.
- **Lo suyo:** `open(…, 0600)` crea un fichero 0600 de 1001 y lo borra; `mkdir(…, 0700)` igual.
- **`truncate`:** en el 0644 ajeno da `EACCES`.

```
[T4981-SONDA] root=0xb0000 uid1001=0x3eff tmp=Some((493, 0))
[TEST 4981] FAIL: fallos=0xb3eff (uid 1001: bit 0 O_RDONLY en 0600 ajeno no dio EACCES, 1 O_WRONLY en 0644 ajeno no dio EACCES u O_RDONLY fallo, 2 O_RDWR u O_TRUNC no dieron EACCES, 3 crear o mkdir en un 0755 ajeno no dio EACCES, 4 unlink o rename ahi no dio EACCES, 5 rmdir, link, symlink o mknod ahi no dio EACCES, 6 open o chdir por un 0700 ajeno no dio EACCES, 7 execve sin bit x no dio EACCES, 8 execve de /bin/false no salio 1, 9 sticky: unlink o rename de uno ajeno en /tmp no dio EPERM, 10 creat 0600 propio no quedo 0600 de 1001 o no se borro, 11 mkdir 0700 no quedo 0700 o no se borro, 12 truncate de un 0644 ajeno no dio EACCES, 13 access por un 0700 ajeno no dio EACCES; root: bit 16 execve sin bit x no dio EACCES, 17 /tmp no es 1777, 18 root no creo o no borro en el 0755, 19 creat 0750 o mkdir 0710 con umask 022 en ramfs o ext2 no quedo asi; bit 29 sin montaje, 30 un hijo no informo)
```

Lo que falló:

- **Uid 1001:** fallaron todas las comprobaciones salvo la del bit 8 (`/bin/false` se ejecuta).
  - Abrió, truncó, creó, borró, renombró y enlazó donde no debía.
  - Atravesó el directorio 0700 y ejecutó el guion sin bit x.
  - Borró el fichero de root en `/tmp`.
  - Sus ficheros salieron 0644 y sus directorios 0755, aunque pidió 0600 y 0700.
- **Root:** ejecutó el guion sin bit x; `/tmp` era 0755 (`493`); los modos 0750 y 0710 se perdieron.

Registros completos en `notas/t189/` (fuera del repo): `posix_antes.txt.gz` y `runner_antes.txt.gz`.
