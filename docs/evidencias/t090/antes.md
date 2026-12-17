# T-090 · salida ANTES del cambio

Núcleo de `40d6f2a` **sin** el cambio, con las pruebas nuevas de `test_posix` (TEST 5007 a 5011) ya en la lista del runner y el disco de prueba del runner ya conectado al puerto AHCI 1. Ejecutado con `headless_runner.py --solo posix`, dos CPU, 2026-12-14.

Resumen: TOTAL: 2490 | PASSED: 2483 | FAILED: 7.

- **TEST 5007 a 5011:** fallan (abajo).
- **T-001 y L2b:** los de siempre con `--solo`; leen ficheros que escriben secciones que no se ejecutan.

## Los defectos

- **`mount(2)` no montaba nada.** Con tipo `ext2`, `ext4` o `vfat` ignoraba el dispositivo y las banderas, devolvía 0 y dejaba en la tabla una entrada sin sistema detrás, que tapaba lo que había bajo el punto (hallazgo de T-193).
- **No había nodos de bloque de verdad.** `/dev` tenía un `sda` fijo que siempre leía el dispositivo 0; no había particiones ni más discos.
- **El driver AHCI solo leía bien el puerto 0** (hallazgo al hacer T-090). `base_puerto` calculaba los registros del puerto `p` en `abar + 0x100·(p+1)`; la especificación (AHCI 1.3.1, §3.3) los pone en `abar + 0x100 + 0x80·p`. El «puerto 1» leía los registros del 2, que en QEMU está vacío, así que ningún segundo disco SATA se detectó nunca:

```
[AHCI] Puerto 1: DET=0 SIG=0x00000000FFFF0101 -> sin dispositivo
```

QEMU sí tenía el disco en ese puerto (`info qtree`: `drive-sata1` en `ahci.1`), y su `hw/ide/ahci.c` (v10.0.0) da `DET=3` a todo puerto con disco.

## Las pruebas

El runner crea en cada pasada un disco de 20 MiB con MBR en el puerto AHCI 1 (`crear_disco_t090` en `scripts/rutas_imagenes.py`, con el `mke2fs` del anfitrión) y lo borra al acabar:

| Partición | Sistema y etiqueta | Para qué |
|---|---|---|
| 1 | ext2 `PORTIX_T090`, UUID fijo, con `arbol/hola.txt` | montaje normal |
| 2 | ext4 `PORTIX_T090_EXT4` (extents) | `EINVAL` |
| 3 | ext2 con `huge_file`, `PORTIX_T090_RO` | solo lectura automática |

- **5007:** `/dev/sdX` y `sdX1..3` son `S_IFBLK` con 8:16n+p, `sdX4` no existe, `fstat` da el mismo `st_rdev`, cada nodo lee su partición (la 2 tiene la etiqueta de la ext4) y `getdents(/dev)` los lista como `DT_BLK`.
- **5008:** se monta por nodo; `hola.txt` se lee; se escribe `escrito.txt`; `umount2` da 0 y el punto queda vacío; la marca escrita está en los bytes crudos de `sdX1`; se vuelve a montar por `LABEL=` y por `UUID=` y lo escrito sigue ahí. `mountinfo` lleva el origen (`- ext2 /dev/sdX1 rw`).
- **5009:** seis fallos, cada uno con su errno y su motivo en `/proc/self/motivo_montaje`, y ninguna entrada en `mountinfo`: nodo inexistente (`ENOENT`), `/dev/null` y `/etc` (`ENOTBLK`), la ext4 (`EINVAL`, «extents»), una etiqueta que no existe (`ENOENT`) y vfat (`EINVAL`, «T-212»).
- **5010:** `MS_RDONLY` lee, crear y escribir dan `EROFS` y `/proc/diskstats` no cuenta ninguna escritura; la partición con `huge_file` monta de solo lectura sin pedirlo, con `portix_ro_auto=` y el motivo en `mountinfo`.
- **5011:** montar dos veces el mismo volumen (también el de la raíz) da `EBUSY`; `umount2` con un fd abierto, con el directorio de trabajo dentro o con un hijo que tiene un fichero abierto da `EBUSY` y el motivo nombra el PID; al soltarlo, desmonta.

## Salida

```
[TEST 5007] FAIL: ningun /dev/sdX1 con la ext2 PORTIX_T090 (falta el disco del runner o los nodos de particion); /dev/sdc1: Err(-2)
[TEST 5008] FAIL: sin el disco de prueba (TEST 5007)
[TEST 5009] FAIL: sin el disco de prueba (TEST 5007)
[TEST 5010] FAIL: sin el disco de prueba (TEST 5007)
[TEST 5011] FAIL: sin el disco de prueba (TEST 5007)
```

5008 a 5011 dependen del disco que busca la 5007, y antes no había ni nodos ni disco. Con solo el arreglo del AHCI, el disco aparece, pero `/dev/sdc1` no existe y `mount` sigue devolviendo 0 sin montar nada (T-193).
