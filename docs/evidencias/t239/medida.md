# T-239 · La raíz de la ISO, comprimida con zstd

Medido en local con el log de `scripts/build.py --no-run`, `scripts/ci_arranque.py` y QEMU con
TCG (sin KVM). «Bloques con datos» son bloques de 4 KiB que no son todo ceros: los de ceros no
ocupan nada ni en la ext2 ni en `rootfs.pxr`. El «antes» es el commit `4c4fbc2`
(2.2.0-alpha.13) construido en la misma máquina; el «después», ese commit con T-239.

## Antes (2.2.0-alpha.13, `4c4fbc2`)

`rootfs.pxr` (PXRDISK1 versión 1) guardaba tal cual los bloques con datos de la ext2. Va dentro
de `efi.img` (la FAT de UEFI de la ISO), que lee también stage2 (T-236):

```
[OK]    rootfs.pxr — raiz ext2 para las ISO: 2048 MiB logicos, 9785 bloques con datos (38.3 MB)
FAT32 formateada (label=EFI, 44 MB)
FAT copy rootfs.pxr -> /PORTIX/ROOTFS.PXR  (40124416 bytes)
ESP de la ISO: 46137344 bytes, 1312768 libres (margen de T-235)
[OK]    portix.iso — 48.1 MB (dual BIOS+UEFI, boot=7591s)
```

`portix.iso`: **50 401 280 bytes**. El núcleo copiaba la raíz entera a RAM (38 MiB).

## Elección del algoritmo

Los 9785 bloques con datos de esa raíz (40 079 360 bytes), comprimidos en trozos
independientes (cada trozo se puede leer sin los demás). Tiempos de un núcleo de la máquina de
medida, descompresión con las bibliotecas de C (`lz4`, `zstandard`):

| Algoritmo | trozo 4 KiB | 64 KiB | 256 KiB | 1 MiB | descomprimir todo (256 KiB) |
|---|---:|---:|---:|---:|---:|
| lz4 | 23 809 327 | 21 234 123 | 20 555 486 | 20 404 999 | 13 ms |
| lz4hc-12 | 22 107 551 | 18 224 505 | 16 740 243 | 16 375 588 | 11 ms |
| zstd-3 | 18 096 976 | 16 072 456 | 14 073 626 | 13 052 263 | 31 ms |
| zstd-19 | 16 796 539 | 14 055 208 | **12 243 404** | 11 118 793 | 45 ms |

Con lz4 la ISO quedaría en unos 27 MB, por encima del objetivo de 25. Elegido **zstd nivel 19 en
trozos de 64 bloques (256 KiB)**: con 1 MiB se ganan 1,1 MB más, pero cada lectura de un bloque
suelto descomprime cuatro veces más. Comprimir cuesta unos 7,5 s en el build; descomprimir la
raíz entera, decenas de milisegundos, y el núcleo sólo descomprime lo que se lee.

## Cambio

- **Formato** (`scripts/rootfs_pack.py`, nuevo): PXRDISK1 versión 2. La firma, el tamaño total
  (byte 0x20), el índice (0x1000) y la suma del índice siguen donde estaban, así que los dos
  cargadores no cambian (sólo miran la firma y el tamaño) y la persistencia identifica la raíz
  como antes. Detrás del índice, una tabla con un frame zstd por trozo: desplazamiento, bytes,
  CRC-32 del frame y CRC-32 del trozo descomprimido, y en la cabecera la CRC-32 del índice y la
  tabla. Los frames no llevan XXH64 (lo cubren las CRC). El compresor es `zstandard==0.26.0`,
  fijado en `requirements-dev.txt`: otra versión puede dar otros bytes.
- **Núcleo**: decodificador zstd propio (`kernel/src/drivers/storage/zstd.rs`, sin crates por la
  regla 1 de RFC-0024) y `crc32.rs`. `ramdisk.rs` acepta las versiones 1 y 2; al registrar el
  disco comprueba la CRC de los metadatos y de todos los frames, y si algo falla rechaza la raíz
  con el motivo (`motivo_rechazo()`). Cada trozo se descomprime la primera vez que se lee uno de
  sus bloques, a marcos propios, y se comprueba su CRC.
- **FAT de la ISO en FAT16**: con la raíz de 12 MB, `efi.img` mide unos 17 MB, y pyfatfs no sabe
  formatear FAT32 por debajo de unos 33 MiB (y ese tamaño rompería el margen de T-235). El build
  la formatea en FAT16 y sube los sectores reservados para que la zona de datos empiece en un
  sector de CD (2048 bytes): así `ROOTFS.PXR` sigue empezando en uno, como exige stage2 (T-236).
  El lector de FAT de `scripts/iso_rootfs.py` lee FAT16 y FAT32 (`fat_file_extent`) y el
  cargador UEFI (`boot/efi/src/main.rs`) también: el tipo sale del número de clústeres, como
  manda la especificación. La ESP de `portix.img` sigue en FAT32.
- **Pruebas**: `scripts/test_t239_zstd.py` (8: el decodificador del núcleo, compilado para el
  anfitrión, frente a libzstd con datos que cubren 23 caminos del formato y más de 1000 frames
  dañados sin pánico; el empaquetado de ida y vuelta, los mismos bytes dos veces, los campos que
  leen los cargadores y el daño detectado). Las pruebas detectan, además, 19 de 19 mutaciones del
  decodificador hechas a mano para comprobarlas, y
  `scripts/test_t239_iso_esp.py` (5: FAT16 por número de clústeres, datos y `ROOTFS.PXR` en un
  sector de CD, ficheros contiguos y enteros, margen de T-235 y la ESP del disco en FAT32).

## Después

```
[OK]    rootfs.pxr — raiz ext2 para las ISO: 2048 MiB logicos, 9787 bloques con datos (38 MiB), zstd 19 en trozos de 256 KiB (11.7 MB)
FAT16 formateada (label=EFI, 17 MB)
FAT copy rootfs.pxr -> /PORTIX/ROOTFS.PXR  (12312576 bytes)
ESP de la ISO: 17825792 bytes, 1464320 libres (margen de T-235)
[T-236] ROOTFS.PXR empieza en un sector de CD de efi.img (relleno: 0 bytes)
[T-236] una sola copia de la raíz en la ISO (LBA 3916)
[OK]    portix.iso — 21.1 MB (dual BIOS+UEFI, boot=7619s)
```

| | Antes | Después | Diferencia |
|---|---:|---:|---:|
| `rootfs.pxr` | 40 124 416 | 12 312 576 | −27 811 840 (−69 %) |
| `efi.img` | 46 137 344 | 17 825 792 | −28 311 552 |
| `portix.iso` | 50 401 280 | **22 104 064** | −28 297 216 (−56 %) |

La ISO queda en 21,1 MB, por debajo de los 25 del ticket. Dos bloques con datos más que antes
(9787 frente a 9785): el núcleo nuevo, que va también en la raíz para `install` (T-238).

Del puerto serie, en `iso-bios` (en `iso-uefi` igual, más `EFI:fat16=0000000000000001` del
cargador):

```
[RAMDISK] modulo de raiz del cargador en 0x0000000006000000 (12312576 bytes)
[RAMDISK] PXRDISK1 valido: 2048 MiB logicos, 9787 bloques presentes (11 MiB en RAM, v2: 153 trozos zstd con CRC correcta, se descomprimen al leerlos)
[EXT2] montado en / (raiz): ramdisk de la ISO device=2
```

`scripts/ci_arranque.py`, los seis casos:

```
[ARRANQUE] OK   img-bios en 2 s: raíz ext2 montada y PID 1 registrado
[ARRANQUE] OK   img-uefi en 8 s: raíz ext2 montada y PID 1 registrado
[ARRANQUE] OK   iso-bios en 2 s: raíz ext2 montada y PID 1 registrado
[ARRANQUE] OK   iso-uefi en 4 s: raíz ext2 montada y PID 1 registrado
[ARRANQUE] OK   instalar desde la ISO en 10 s: instalado; zona de arranque igual a la de portix.img y ext2 con firma
[ARRANQUE] OK   inst-bios en 2 s: raíz ext2 montada y PID 1 registrado
[ARRANQUE] OK   inst-uefi en 8 s: raíz ext2 montada y PID 1 registrado
```

`install` lee la raíz entera desde la ISO, así que descomprime todos los trozos. La ext2 que deja
en el disco, comparada bloque a bloque con la partición ext2 del build: de los bloques con datos,
9768 iguales y 19 distintos, que son la escritura de la sesión en vivo antes de instalar
(superbloque y sus copias, descriptores de grupo y mapas de bits, `/etc/resolv.conf` y el
directorio `/var/log`).

## Tiempo de arranque

Segundos desde que se lanza QEMU hasta `init process PID=1 registered` en el puerto serie, con la
ISO como CD, TCG, 1 GiB y 2 CPU; cinco arranques seguidos de cada ISO en la misma máquina:

| | Arranques (s) | Mediana antes | Arranques (s) | Mediana después |
|---|---|---:|---|---:|
| iso-bios | 4,17 4,02 3,87 3,67 3,72 | 3,87 s | 1,96 1,97 2,06 1,91 1,91 | **1,96 s** |
| iso-uefi | 4,37 4,38 4,42 4,38 4,42 | 4,38 s | 3,37 3,42 3,27 3,39 3,22 | **3,37 s** |

El arranque desde la ISO baja un 49 % en BIOS y un 23 % en UEFI: el cargador lee del CD 28 MB
menos, y el núcleo descomprime al arrancar sólo los trozos que tocan el montaje y PID 1. Los
arranques desde disco no cambian (no llevan `rootfs.pxr`).

## Certificación

Run 49872581766 (`5f87cfe`): la construcción con `ci_arranque.py` (los seis casos, con la ISO
comprimida, la instalación desde ella y los dos arranques del disco instalado), todos los trozos
de la suite completa y las comprobaciones del repositorio en verde. Anotación de la
certificación:

```
CERTIFICA: la unión de los trozos equivale a la suite completa
  TOTAL: 3183 | PASSED: 3183 | FAILED: 0  (esperadas: 3183)
```
