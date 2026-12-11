# T-189 · salida DESPUÉS del cambio

Núcleo de `41b2ad3` con el cambio y la TEST 4981. `headless_runner.py --solo test_posix` con dos CPU, 2026-11-28.
Resumen: TOTAL: 2457 | PASSED: 2455 | FAILED: 2

Los dos fallos son los de siempre con `--solo` (T-001 y L2b).

## El cambio

La regla de `access` (T-187) pasa a `Credencial::permite` y se aplica con el fsuid, el fsgid y los grupos suplementarios, como `inode_permission` de Linux:

- **`open` y `openat`:** piden r y/o w según `O_ACCMODE`, y w con `O_TRUNC`. Si el fichero no existe y hay `O_CREAT`, piden w y x en el padre. Con `O_CREAT|O_EXCL` sobre uno que existe, w sobre un directorio u `O_PATH` deciden la apertura (`EEXIST`, `EISDIR`). `/proc` no se mira.
- **Crear:** `mkdir`, `mknod`, `link` y `symlink` piden w y x en el padre.
- **Borrar:** `unlink` y `rmdir` piden lo mismo y, si el padre tiene el bit sticky, ser el dueño del fichero o del directorio. Si no, `EPERM` (`check_sticky`).
- **`rename`:** pide borrar el origen y crear en el destino (o borrarlo, si existe). Si mueve un directorio a otro padre, pide además w en él.
- **El camino:** cada directorio pide x (búsqueda) en `open`, `chdir`, `access`, `truncate`, `execve`, crear y borrar.
- **`execve`:** pide x en un fichero regular, y también en el intérprete de un `#!`. Root necesita algún bit x. Un directorio da `EACCES`.
- **`chdir`:** pide x. **`truncate`:** pide w.
- **Orden de los errores, como Linux:** `EXDEV` en `rename` y `link` va antes que los permisos. En un sistema de solo lectura (la FAT de `/boot`) responde el sistema con `EROFS`.
- **Root (fsuid 0):** no pasa por nada de esto salvo el bit x de `execve`.
- **El modo de creación:** `open`, `openat`, `openat2`, `creat`, `mkdir` y `mkdirat` aplican el modo pedido menos la umask, en las dos ABI. Antes se ignoraba: los ficheros salían 0666 y los directorios 0777 (0755 en ext2), en los dos casos menos la umask.
  - portix-rt manda 0666 en `sys_open`/`sys_openat` y 0777 en `sys_mkdirat`, y añade `sys_open_modo`.
  - `portix-cc` escribe el ejecutable con 0777: con umask 022 sale 0755 y se puede ejecutar.
  - La libc C pasa el tercer argumento de `open`; antes mandaba 0644 fijo.
- **`/tmp` y `/dev/shm` de ramfs:** son 1777, como `/tmp` y `/var/tmp` de ext2.
- **Sin el cerrojo grande** (el intento de `open` de solo lectura): si un `stat` del camino no se puede hacer, el intento se aborta y la llamada se repite con el cerrojo.

```
[T4981-SONDA] root=0x0 uid1001=0x0 tmp=Some((1023, 0))
[TEST 4981] permisos de ficheros con la regla de Linux: open r/w y O_TRUNC, crear y borrar con w+x en el padre, x en cada directorio del camino, execve con bit x tambien para root, sticky de /tmp con EPERM, modo de open/creat/mkdir menos la umask
```

## Pruebas que dependían de que no hubiera permisos

- **TEST 4912** (ext2 de lectura y escritura en `/usr/local`, que es de root 0755) corría después de la TEST 2298. Esa prueba deja `test_posix` en uid 1001/1001/1001 sin vuelta atrás, así que la 4912 escribía como uid 1001 y ahora daba `EACCES`, como en Linux.
  - El bloque, sin cambios, pasa a ir justo antes de las TEST 26 y 25, todavía con root.
  - Primero fue junto a la 4981, pero así corría antes que la TEST 17. Esa prueba exige que el brk crezca 1,6 MB y reutilizaba el montículo que la 4912 había liberado: crecía 1,5 MB.
  - En su sitio nuevo, la 17 vuelve a crecer 2 MB.
- **TEST 3264 y 4911** esperan `EXDEV` al renombrar de `/tmp` a `/home/user` y a `/dev`. Con los permisos mirados antes, daban `EACCES`. Ahora `EXDEV` va primero, como en Linux.
- **TEST 4913** espera `EROFS` al crear, borrar y escribir en `/boot`. Como uid 1001 daba `EACCES`. Ahora responde primero el sistema de solo lectura, como `sb_permission` de Linux.

## Límites

- **Sin la x del camino:** `stat`, `readlink`, los xattr, `chmod`, `chown` y `utimes` no la miran todavía. Linux da `EACCES` si falta.
- **`/proc`:** no se mira, porque sus dueños no son los del proceso.
- **`shm_open` y `sem_open` de portix-rt:** siguen creando con 0666; no pasan su modo.
- **Las ACL y las capacidades finas** no existen en Portix: root es uid 0.

Registros completos en `notas/t189/` (fuera del repo): `posix_despues.txt.gz` y `runner_despues.txt.gz`.
