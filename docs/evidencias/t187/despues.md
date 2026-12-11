# T-187 · salida DESPUÉS del cambio

Núcleo de `a3ed3fd` con el cambio y la TEST 4980. `headless_runner.py --solo test_posix` con dos CPU, 2026-11-28.
Resumen: TOTAL: 2456 | PASSED: 2454 | FAILED: 2

Los dos fallos son los de siempre con `--solo` (T-001 y L2b).

## El cambio

- **`sys_access`, `faccessat` y `faccessat2`** pasan por `acceso_ruta`, que sigue la regla de Linux (`do_faccessat` e `inode_permission`):
  - Los metadatos salen de `stat`, o de `lstat` con `AT_SYMLINK_NOFOLLOW`. Así vale para ramfs, ext2, la FAT de `/boot`, `/dev` y `/proc`.
  - `W_OK` en un sistema de solo lectura da `EROFS` antes de mirar los permisos, para ficheros, directorios y enlaces.
  - Se usan el uid y el gid reales, o el fsuid y el fsgid con `AT_EACCESS`, y los grupos suplementarios cuentan en los dos casos.
  - Root pasa `R_OK` y `W_OK` siempre, y `X_OK` solo si hay algún bit x o es un directorio.
  - Para los demás, cada bit pedido se mira en la primera clase que toque (dueño, grupo u otros). Si falta uno, `EACCES`.
- **`process::credenciales_acceso`** da esas credenciales con una sola toma de la tabla de procesos.
- **`SistemaDeFicheros::solo_lectura`** devuelve `false` por defecto; la FAT de `/boot` devuelve `true`.

```
[T4980-SONDA] root=0x0 uid1001=0x0 real1001_ef0=0x0 real0_ef1001=0x0
[TEST 4980] access mira el modo con la regla de Linux: root pasa R_OK y W_OK y X_OK solo con un bit x, W_OK en /boot da EROFS; uid 1001 por clase dueno, grupo, suplementario y otros en ramfs y ext2; uid real en access y efectivo con AT_EACCESS
```

## Límites

- **No se mira el permiso de búsqueda (x) de los directorios del camino.** Linux da `EACCES` si falta en alguno. Portix no lo comprueba en ninguna llamada, así que `access` sigue la misma regla que `open`.
- **`open` y `execve` siguen sin mirar los permisos del inodo.** Ahora `access` puede decir `EACCES` en un fichero que `open` abre igualmente. `access` dice la verdad; lo que falta es que `open` y `execve` la apliquen. Queda anotado como hallazgo de T-187.
- **Las ACL y las capacidades finas** (`CAP_DAC_READ_SEARCH` sin `CAP_DAC_OVERRIDE`) no existen en Portix: root es uid 0.

Registros completos en `notas/t187/` (fuera del repo): `posix_despues.txt.gz` y `runner_despues.txt.gz`.

CI: **3137/3137/0** en la run 48678705617 (`ad4d433`).
