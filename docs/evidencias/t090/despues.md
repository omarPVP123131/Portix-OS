# T-090 · salida DESPUÉS del cambio

Mismo árbol que [`antes.md`](antes.md) con el cambio del núcleo. Ejecutado con `headless_runner.py --solo posix`, dos CPU, 2026-11-28.

Resumen: TOTAL: 2490 | PASSED: 2488 | FAILED: 2. Solo fallan T-001 y L2b, los de siempre con `--solo`. El trozo `base` (silicio, con el AHCI) da 178/178.

## El cambio

- **AHCI:** `base_puerto` usa `abar + 0x100 + 0x80·p` (`kernel/src/drivers/storage/ahci.rs`). El segundo disco SATA se ve:

```
[AHCI] Puerto 1: DET=3 SIG=0x0000000000000101 -> DISCO PRESENTE
[AHCI] Puerto 1 IDENTIFY: modelo="QEMU HARDDISK" LBA48=40960 sectores (20 MiB) DMA=no
[AHCI] disco SATA registrado como device=2
```

- **Nodos de bloque** (`kernel/src/drivers/storage/bloques.rs`, nuevo): `sdX` y `sdXN` salen del registro de discos y de sus tablas MBR (primarias) o GPT, con los números de Linux (mayor 8, menor 16·n+p), y `srN` y `ramN`. Son `S_IFBLK` en `stat`, `getdents` y `fstat`, y se leen. La raíz lleva ahora como origen su partición (`/dev/sda3`), no el disco.
- **`mount(2)`** (`kernel/src/syscall/montaje.rs`, nuevo): resuelve el origen (ruta, `UUID=…` o `LABEL=…`, leídos del superbloque en el núcleo), comprueba que es un nodo de bloque, monta una instancia de ext2 sobre esa partición (`Ext2::montar_con`) y la pone en la tabla con su origen y sus opciones.
  - `MS_RDONLY`: no se escribe nada, tampoco el contador de montajes del superbloque; crear y escribir dan `EROFS`.
  - Características `ro_compat` desconocidas: monta de solo lectura y `mountinfo` lo dice (`ro,portix_ro_auto=…`). Las `incompat` desconocidas (ext4) dan `EINVAL`.
  - El mismo volumen dos veces, o el de la raíz, da `EBUSY`.
  - `umount2` vuelca y suelta; con un fichero abierto o un directorio de trabajo dentro da `EBUSY` y el motivo nombra el PID (`quien_usa_ruta` en `kernel/src/process/mod.rs`).
  - Cada resultado deja su motivo en `/proc/self/motivo_montaje` y una línea `[MONTAJE]` en la serie. Si falla, no queda ninguna entrada en la tabla.
- **Ajustes de las pruebas al hacerlo:**
  - las cinco se ejecutan junto a las demás de montaje: más adelante `test_posix` deja de ser root (TEST 109), y montar es de root (T-161);
  - la 5008 busca la marca leyendo el nodo a trozos de 4 KiB con un búfer fijo; un `Vec` de 8 MiB dejaba el `brk` arriba y rompía la TEST 17, que mide su crecimiento;
  - el motivo de la solo lectura automática en `mountinfo` va sin espacios (los campos se separan por espacios).

## Salida

```
[TEST 5007] los nodos de bloque salen del registro de discos y de la MBR: /dev/sdc y sdc1..3 son S_IFBLK 8:32..35, salen en /dev y cada uno lee su particion
[TEST 5008] mount monta la ext2 de la particion pedida y umount2 la vuelca y la suelta: /dev/sdc1 se monta por nodo, LABEL= y UUID=; hola.txt se lee, lo escrito queda en el disco tras umount2 y vuelve a verse
[TEST 5009] cada error de mount con su errno y su motivo, sin entrada vacia: /dev/sdz9=-2 /dev/null=-15 /etc=-15 /dev/sdc2=-22 LABEL=NO_EXISTE_T090=-2 /dev/sdc1=-22 con su motivo y sin entrada en mountinfo
[TEST 5010] MS_RDONLY no escribe nada y una ro_compat desconocida monta de solo lectura: MS_RDONLY lee, da EROFS y no escribe ningun sector (Some(28) -> Some(28)); huge_file monta de solo lectura con el motivo en mountinfo
[TEST 5011] un volumen se monta una vez y umount2 ocupado da EBUSY nombrando el PID: doble mount y raiz EBUSY; umount2 con fd, cwd o el hijo 19 dentro EBUSY nombrando el PID; luego desmonta
```

## Los motivos (serie)

```
[MONTAJE] mount /dev/sdc1 en /mnt/t090 (ext2): ok (0): /dev/sdc1 (LABEL=PORTIX_T090 UUID=0f9a3c1e-5b7d-4e21-9c4a-7d2e1b6f8a90) montado en /mnt/t090, lectura y escritura, montaje 10
[MONTAJE] umount2 /mnt/t090: ok (0): /dev/sdc1 desmontado; lo pendiente se volcó antes de soltarlo
[MONTAJE] mount /dev/sdz9 en /mnt/t090 (ext2): ENOENT (-2): /dev/sdz9 no existe: los nodos de bloque son sda sda1 sda2 sda3 sdb sdc sdc1 sdc2 sdc3
[MONTAJE] mount /dev/null en /mnt/t090 (ext2): ENOTBLK (-15): /dev/null es un dispositivo de caracteres, no de bloques
[MONTAJE] mount /etc en /mnt/t090 (ext2): ENOTBLK (-15): /etc es un directorio, no un dispositivo de bloques (los ficheros de imagen aún no se montan sin loop)
[MONTAJE] mount /dev/sdc2 en /mnt/t090 (ext2): EINVAL (-22): /dev/sdc2: características incompat que ext2 no sabe mantener: extents, 64bit, flex_bg, metadata_csum_seed (0x22c0); antes no montado que corrompido
[MONTAJE] mount LABEL=NO_EXISTE_T090 en /mnt/t090 (ext2): ENOENT (-2): ningún volumen ext2 tiene LABEL=NO_EXISTE_T090
[MONTAJE] mount /dev/sdc1 en /mnt/t090 (vfat): EINVAL (-22): vfat sobre un dispositivo aún no se monta (T-212); la FAT de arranque está en /boot
[MONTAJE] mount /dev/sdc1 en /mnt/t090 (ext2): ok (0): /dev/sdc1 (…) montado en /mnt/t090, solo lectura (MS_RDONLY), montaje 13
[MONTAJE] mount /dev/sdc3 en /mnt/t090 (ext2): ok (0): /dev/sdc3 (LABEL=PORTIX_T090_RO …) montado en /mnt/t090, solo lectura automático: ro_compat desconocidas: huge_file (0x8), montaje 14
[MONTAJE] mount LABEL=PORTIX_T090 en /mnt/t090b (ext2): EBUSY (-16): /dev/sdc1 ya está montado en /mnt/t090 (desde /dev/sdc1): un volumen se monta una sola vez
[MONTAJE] mount /dev/sda3 en /mnt/t090b (ext2): EBUSY (-16): /dev/sda3 ya está montado: es el volumen de la raíz /
[MONTAJE] umount2 /mnt/t090: EBUSY (-16): lo usa el PID 2: tiene abierto /mnt/t090/arbol/hola.txt en el fd 3
[MONTAJE] umount2 /mnt/t090: EBUSY (-16): lo usa el PID 2: su directorio de trabajo es /mnt/t090/arbol
[MONTAJE] umount2 /mnt/t090: EBUSY (-16): lo usa el PID 19: tiene abierto /mnt/t090/arbol/hola.txt en el fd 3
```

Las pruebas de montaje que ya había (2977, 2980, 2982, 2984, 4946, 4951, 4952, 4987) y la de `/proc/diskstats` (4941, que ahora ve también el disco de prueba) siguen pasando.

Total de la suite completa: **3171** (+5). CI: **3171/3171/0** en la run 49406842244 (`a748333`).
