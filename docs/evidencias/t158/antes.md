# T-158 · salida ANTES del cambio

Árbol de `713c94c` (núcleo sin tocar) con las pruebas nuevas en `test_posix`: TEST 4946 rehecha y
TEST 4987, nueva. `scripts/headless_runner.py --solo http,posix` en QEMU sin KVM, 2026-11-28.

## El defecto

Había dos tablas de montajes que no casaban:

- `statmount` y `listmount` (T-103) leían la tabla del VFS, con el id de `SIGUIENTE_ID_MONTAJE`
  (1, 2, 3, 4 en el arranque). No contaban `/proc` ni `/dev`, que el núcleo sirve por prefijo,
  fuera de la tabla.
- `/proc/self/mountinfo` se inventaba los ids: 20 para la raíz, 21, 22… para los demás por orden
  de la tabla, y dos líneas fijas para `/proc` y `/dev`. La raíz decía tener padre 1, que no
  existe, y todos los demás colgaban de la raíz, `/dev/shm` también.

Un programa que cruce las dos fuentes (`findmnt` lee `mountinfo`; uno moderno, `statmount`) no
encuentra ningún montaje de una en la otra.

## Salida de las pruebas

```
[TEST 4946] FAIL: n=4 de_disco=6 anidados=1 malos=0 raices=1 tipo=0xef53 raiz_en_proc=ext2 hijos=3 paginados=3 id_falso=-2
[TEST 4987] FAIL: fallos=0x4d2 lineas=6 listmount=4 (bits: 0 linea mal formada, 1 statmount, 2 padre, 3 tipo, 4 id ausente de listmount, 5 repetido, 6 listmount(padre), 7 conjuntos, 8 /proc, 9 /dev, 10 /dev/shm, 11 /proc/mounts)
[TEST 4987]   mountinfo: 20 1 0:18 / / rw,relatime - ext2 /dev/sda rw
[TEST 4987]   mountinfo: 21 20 0:16 / /tmp rw,relatime - ramfs ramfs rw
[TEST 4987]   mountinfo: 22 20 0:17 / /dev/shm rw,relatime - ramfs ramfs rw
[TEST 4987]   mountinfo: 23 20 0:19 / /boot ro,relatime - vfat vfat ro
[TEST 4987]   mountinfo: 24 20 0:0 / /proc rw,nosuid,nodev,noexec,relatime - proc proc rw
[TEST 4987]   mountinfo: 25 20 0:5 / /dev rw,nosuid,relatime - devtmpfs devfs rw
[TEST 4987]   listmount: [1, 2, 3, 4]
  TOTAL: 2506 | PASSED: 2502 | FAILED: 4
```

- **TEST 4946:** `listmount(0)` da 4 montajes y `/proc/mounts` tiene 6 líneas. La prueba ya no
  descuenta `/proc` y `/dev`: son montajes y tienen que estar en la tabla.
- **TEST 4987, `fallos=0x4d2`:** bits 1 (ningún id de `mountinfo` existe en `statmount`), 4 (ni en
  `listmount`), 6 (ni en `listmount(padre)`), 7 (los conjuntos de ids no casan) y 10 (`/dev/shm`
  cuelga de la raíz, no de `/dev`).

Los otros dos fallos son los de siempre con `--solo` (T-001 y L2b, `debugfs` del anfitrión sobre un
disco sin el almacén de paquetes) y no tienen que ver con este ticket.
