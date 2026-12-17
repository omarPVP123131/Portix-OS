# T-209 · salida ANTES del cambio

Núcleo de `6080939` **sin** el cambio, con las pruebas nuevas ya puestas: TEST 3367 (antes `PENDIENTE`), 5012 y 5013 en `test_posix` y en la lista del runner, el namespace NVMe de 4 KiB conectado y el arranque con la raíz en NVMe en el cierre. Ejecutado con `headless_runner.py --solo posix`, dos CPU, 2026-12-14.

Resumen: TOTAL: 2494 | PASSED: 2488 | FAILED: 6.

- **TEST 3367, 5012, 5013 y el arranque con la raíz en NVMe:** fallan (abajo).
- **T-001 y L2b:** los de siempre con `--solo`; leen ficheros que escriben secciones que no se ejecutan.

## El defecto

El driver NVMe arrancaba el controlador y leía y escribía bloques por DMA, pero no era un `BlockDevice` ni se registraba: solo lo usaban su telemetría y `/proc/nvme`. Un disco NVMe no tenía nodo en `/dev`, no salía en `/proc/diskstats`, no se podía montar ni llevar la raíz. Con `portix.img` solo en un NVMe, la BIOS arrancaba de él y el núcleo veía el controlador, pero no encontraba la raíz y acababa en el modo degradado (en la salida de abajo, `degradado=True` y la cola de la serie). Los dos mensajes de ese camino en el núcleo de `6080939` (`kernel/src/main.rs:575` y `:638`):

```
sin particion ext2 en dispositivos ATA
[MODO DEGRADADO] raiz ext2 no montada o sin /bin/init: sin PID 1; consola del nucleo solamente
```

## Las pruebas

El runner pone el controlador NVMe con dos namespaces (`nvme-ns` de QEMU): el 1 es el disco de silicio de siempre (512 B, firma del anfitrión en el bloque 0); el 2, nuevo en cada pasada (`crear_disco_t209` en `scripts/rutas_imagenes.py`), tiene bloques de 4096 B, una MBR con las cuentas en bloques de 4096 (como la deja una herramienta en un disco 4Kn) y en la partición 1 una ext2 de bloques de 1 KiB (`PORTIX_T209`, UUID fijo, con `arbol/hola.txt`), hecha con el `mke2fs` del anfitrión. Linux no monta esa ext2 en ese disco: el bloque del sistema de ficheros es menor que el del disco.

- **3367:** `/dev/sda` y `/dev/sdb` (8:0 y 8:16) y `/dev/nvme0n1` (259:0) son `S_IFBLK` y salen en `/proc/diskstats` con esos números.
- **5012:** `nvme0n1`, `nvme0n2` y `nvme0n2p1` son `S_IFBLK` 259 con menores 0, 16 y 17; `nvme0n1p1` y `nvme0n2p2` no existen; `fstat` da el mismo `st_rdev`; salen en `getdents(/dev)` como `DT_BLK` y en diskstats; leer `nvme0n1` da la firma del anfitrión.
- **5013:** en el namespace de 4 KiB la ext2 de 1 KiB monta por nodo, `hola.txt` se lee, se escribe `escrito.txt`, `umount2` lo vuelca (la marca está en los sectores crudos) y se vuelve a montar por `LABEL=` y por `UUID=`; `/proc/nvme` cuenta lecturas parciales y escrituras con lectura, modificación y escritura.
- **Arranque con la raíz en NVMe** (cierre del runner, trozo `base`): una copia de `portix.img` solo en un NVMe, sin disco IDE. Se exige el namespace registrado como `nvme0n1`, la raíz ext2 con origen `/dev/nvme0n1p3`, la FAT de ese disco en `/boot`, PID 1 y la consola viva, sin `[MODO DEGRADADO]`.

## Salida

```
  ✗ TEST 3367: Automated Storage Enumeration   [FAIL]
  ✗ TEST 5012: los namespaces NVMe son discos: nvme0n1, nvme0n2 y nvme0n2p1 S_IFBLK 259 con menores fijos, en /dev y en diskstats (T-209) [FAIL]
    --> ACTUAL LOG: [TEST 5012] FAIL: /dev/nvme0n1: Err(-2) (se esperaba S_IFBLK 259:0); /dev/nvme0n2: Err(-2) (se esperaba S_IFBLK 259:16); /dev/nvme0n2p1: Err(-2) (se esperaba S_IFBLK 259:17); fstat de /dev/nvme0n2p1 (fd -2) rdev 0x0; /proc/diskstats nvme0n1: None (se esperaba 259 0); /proc/diskstats nvme0n2: None (se esperaba 259 16); getdents(/dev) sin nvme0n1 como DT_BLK; getdents(/dev) sin nvme0n2 como DT_BLK; getdents(/dev) sin nvme0n2p1 como DT_BLK; /dev/nvme0n1 no lee la firma del bloque 0: Err(-2);
  ✗ TEST 5013: ext2 de 1 KiB en un namespace NVMe de 4096 B: monta, escribe con lectura-modificacion-escritura y vuelve a montar por LABEL= y UUID= (T-209) [FAIL]
    --> ACTUAL LOG: [TEST 5013] FAIL: /proc/nvme no da el namespace 2 de 4096 B: []
    [DEBUG FAIL LOG]: registrado=False raiz=False pid1=False viva=True degradado=True cola='… [ INF ] FB  present done\n[MODO DEGRADADO] raiz ext2 no montada o sin /…'
  ✗ T-209 raiz en NVMe: portix.img solo en un NVMe -> ext2 de /dev/nvme0n1p3 en /, PID 1 y consola viva [FAIL]
  TOTAL: 2494 | PASSED: 2488 | FAILED: 6
```

La 3367 falla porque `/dev/nvme0n1` no existe (el mismo `Err(-2)` de la 5012). La etiqueta del arranque ganó después «su FAT en /boot»: se exige también eso.
