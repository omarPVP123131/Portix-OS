# T-209 · salida DESPUÉS del cambio

Mismo árbol que [`antes.md`](antes.md) con el cambio del núcleo. Ejecutado con `headless_runner.py --solo posix`, dos CPU, 2026-11-28.

Resumen: TOTAL: 2494 | PASSED: 2492 | FAILED: 2. Solo fallan T-001 y L2b, los de siempre con `--solo`. El trozo `base` (silicio, con el arranque desde NVMe) da 179/179. CI: **3175/3175/0** en la run 49418666226 (`157e503`).

## El cambio

- **Cada namespace NVMe es un disco** (`kernel/src/drivers/storage/nvme.rs`): el driver busca hasta 4 namespaces activos y registra cada uno como `NvmeDisco`, un `BlockDevice` como los de IDE y SATA, con su contador de lecturas y escrituras.
- **Nodos `nvme<c>n<n>` y `nvme<c>n<n>p<N>`** (`kernel/src/drivers/storage/bloques.rs`), mayor 259. Linux da los menores dinámicos; aquí son fijos, 16·i+p, y para nombrar un volumen de forma estable están `UUID=` y `LABEL=` (T-090). Los números de dispositivo pasan a u32 (`Nodo::codigo`, `DeviceType::Bloque`) porque 259 no cabe en 8 bits.
- **Discos de 4 KiB:** el contrato del registro sigue en sectores de 512. En un namespace de 4096 B el driver lee los bloques enteros y, en una escritura que no cubre un bloque entero, lee, modifica y escribe; `/proc/nvme` lo cuenta (`Traduccion a 512 B : lecturas_parciales=… escrituras_rmw=…`). Las tablas de particiones se leen en la unidad del disco (`bloque_logico()`), en `bloques.rs` y en `hallar_particion_en`. Así una ext2 de 1 KiB monta y escribe en un disco 4Kn, cosa que Linux rechaza.
- **Raíz, `/boot` e instalador:** la raíz se busca también en los NVMe; la FAT de `/boot` es la del disco de la raíz (con `portix.img` solo en un NVMe, el dispositivo 0 es el lector de CD que QEMU pone por defecto); el NVMe es destino del instalador y de la persistencia (`DriveType::Nvme`, `es_disco()`).
- **Hallazgos al hacerlo, arreglados aquí:**
  - `sync(2)` solo vaciaba el dispositivo 0; ahora vacía todos (`registry::flush_all`);
  - `mount` con `LABEL=` o `UUID=` solo miraba los discos de mayor 8 y no encontraba un volumen en NVMe (la 5013 lo pilló).
  - la capacidad de cada namespace en la serie ponía mal el decimal (abajo).
- Una sola cola de E/S, esperada por sondeo; MSI-X y colas por CPU son T-213. Solo el controlador 0.

## Salida

```
  ✓ TEST 3367: Automated Storage Enumeration   [PASS]
  ✓ TEST 5012: los namespaces NVMe son discos: nvme0n1, nvme0n2 y nvme0n2p1 S_IFBLK 259 con menores fijos, en /dev y en diskstats (T-209) [PASS]
  ✓ TEST 5013: ext2 de 1 KiB en un namespace NVMe de 4096 B: monta, escribe con lectura-modificacion-escritura y vuelve a montar por LABEL= y UUID= (T-209) [PASS]
  ✓ T-209 raiz en NVMe: portix.img solo en un NVMe -> ext2 de /dev/nvme0n1p3 en /, su FAT en /boot, PID 1 y consola viva [PASS]
  TOTAL: 2494 | PASSED: 2492 | FAILED: 2
```

Lo que dice `test_posix`:

```
[TEST 3367] automated storage device enumeration (/dev/sda, /dev/sdb, /dev/nvme0n1) verified: sda 8:0, sdb 8:16, nvme0n1 259:0
[TEST 5012] los namespaces NVMe son discos con nodos nvme<c>n<n>, menores fijos y diskstats: nvme0n1 259:0, nvme0n2 259:16 y nvme0n2p1 259:17 son S_IFBLK, salen en /dev y en diskstats y nvme0n1 lee la firma del anfitrion
[TEST 5013] una ext2 de 1 KiB monta y escribe en un namespace NVMe de 4 KiB: /dev/nvme0n2p1 (ext2 de 1 KiB, namespace de 4096 B) se monta por nodo, LABEL= y UUID=; lo escrito llega al disco; lecturas_parciales +38 escrituras_rmw +17
```

La serie del arranque con la raíz en NVMe:

```
[NVME] Namespace 1: NSZE=4272128 LBADS=512 B -> capacidad 2.3 GiB
[NVME] namespace registrado como device=1 nombre=nvme0n1 sectores_512=4272128 bloque_nativo=512
[EXT2] montado en / (raiz): device=1 lba=75776 bloque=4096 bloques=524288 libres=507195 inodos=131072 libres=130176 origen=/dev/nvme0n1p3
[ INF ] FS  FAT de arranque montada en /boot (solo lectura)
```

Y la del silicio con los dos namespaces:

```
[NVME] Namespace 1: NSZE=131072 LBADS=512 B -> capacidad 0.6 GiB
[NVME] Namespace 2: NSZE=4096 LBADS=4096 B -> capacidad 0.1 GiB
[NVME] namespace registrado como device=3 nombre=nvme0n1 sectores_512=131072 bloque_nativo=512
[NVME] namespace registrado como device=4 nombre=nvme0n2 sectores_512=32768 bloque_nativo=4096
```

La capacidad salía con un decimal mal puesto cuando las centésimas eran menos de 10 (2.03 GiB se escribía «2.3» y 0.06 GiB, «0.6»); se arregla en este commit, después de esta pasada. En el trozo `base`, ya arreglado:

```
[NVME] Namespace 1: NSZE=4272128 LBADS=512 B -> capacidad 2.03 GiB
[NVME] Namespace 1: NSZE=131072 LBADS=512 B -> capacidad 0.06 GiB
[NVME] Namespace 2: NSZE=4096 LBADS=4096 B -> capacidad 0.01 GiB
```
