# T-236 · Una sola copia de la raíz en la ISO

Medido en local con el log de `scripts/build.py --no-run`, `xorriso -indev build/dist/portix.iso
-find / -exec report_lba` y `scripts/ci_arranque.py` (QEMU con TCG, sin KVM).

## Antes (2.2.0-alpha.11, `a74c6dd`)

La raíz empaquetada (`rootfs.pxr`, PXRDISK1, 44 912 640 bytes desde T-237) iba dos veces: detrás
del núcleo en `/boot/boot_cd.img`, para el arranque BIOS (stage2, `load_ramdisk_cd`), y como
`\PORTIX\ROOTFS.PXR` dentro de `efi.img`, para el cargador UEFI.

```
Boot CD img: raiz ext2 PXRDISK1 en el byte 3864576 (42.8 MB)
Boot CD img: 48777216B (kernel en LBA 68-7547)
```

`portix.iso`: **100 534 272 bytes**. La comprobación nueva de `scripts/ci_arranque.py` sobre esa
ISO:

```
::error title=raíz de la ISO::portix.iso lleva 2 copias de la raíz (LBA [1921, 26174]); tiene que ser una (T-236)
```

## Cambio

- **stage2** (`boot/stage2.asm`): `load_ramdisk_cd` lee la raíz en
  `rootfs_cd_rel` sectores de CD tras la imagen de arranque, sumados a la misma base que el núcleo
  (`bi_file` de la Boot Information Table, o 0 sin ella). El dword va detrás de la marca
  `PXRCDREL`. A 0 (la ISO solo BIOS, sin `efi.img`) se lee detrás del núcleo, como antes.
- **build** (`scripts/build.py` y `scripts/iso_rootfs.py`, nuevo): en la ISO dual, `boot_cd.img`
  lleva el cargador y el núcleo y nada más. Tras `xorriso`, el build busca `efi.img` en el catálogo
  El Torito (sección con plataforma EFI), `ROOTFS.PXR` dentro de su FAT (contiguo), comprueba que
  en ese LBA está la cabecera de `rootfs.pxr` y escribe el número de sectores tras la marca de
  stage2. Esto va antes de la Boot Information Table, que suma esos bytes. Después cuenta las
  cabeceras PXRDISK1 al principio de un sector de CD y con un tamaño válido, y se para si no hay
  exactamente una. La cadena `PXRDISK1` del driver del ramdisk, dentro del núcleo, no cuenta.
- **FAT de la ISO**: los clusters son de 512 B y stage2 lee sectores de CD de 2048 B, así que
  `ROOTFS.PXR` tiene que empezar en un múltiplo de 2048 dentro de `efi.img`. Si no, el build rehace
  la FAT con un fichero de relleno (`\PORTIX\PAD.BIN`, de 512 a 1536 bytes) delante. Con el núcleo
  de hoy no hace falta (relleno de 0 bytes).

## Pruebas

- `scripts/test_t236_single_rootfs.py` (6 pruebas, ISO hechas a mano con FAT de verdad):
  `ROOTFS.PXR` empieza en un sector de CD con cuatro núcleos que lo dejan en cada posición posible
  dentro del sector (tres necesitan relleno: 1536, 1024 y 512 bytes); el dword de stage2 lleva a la
  cabecera; una ISO como la de antes (raíz también detrás del núcleo) da **dos** copias; la cadena
  del núcleo no cuenta; stage2 sin la marca para el build; y el build parchea stage2 antes de la
  BIT y comprueba la copia única después.
- `scripts/ci_arranque.py` cuenta las copias en la `portix.iso` construida antes de arrancarla y
  falla con dos.

## Después (2.2.0-alpha.12)

Log del build:

```
Boot CD img: 3864576B (kernel en LBA 68-7547)
[T-236] ROOTFS.PXR empieza en un sector de CD de efi.img (relleno: 0 bytes)
[T-236] stage2 lee ROOTFS.PXR de efi.img: LBA 4244 (4210 sectores de CD tras la imagen de arranque)
Boot Information Table: boot image en LBA 34 (3864576 B), csum=0x0be9d5d4
[T-236] una sola copia de la raíz en la ISO (LBA 4244)
[OK]    portix.iso — 53.0 MB (dual BIOS+UEFI, boot=7548s)
```

```
File data lba:  0 ,       34 ,     1887 ,  3864576 , '/boot/boot_cd.img'
File data lba:  0 ,     1921 ,    25088 , 51380224 , '/efi.img'
```

| | Antes | Después | Diferencia |
|---|---:|---:|---:|
| `/boot/boot_cd.img` | 48 777 216 | 3 864 576 | −44 912 640 |
| `portix.iso` | 100 534 272 | 55 621 632 | **−44 912 640** |

La ISO baja exactamente lo que mide `rootfs.pxr`: unos 45 MB y no los 51 del ticket porque T-237
ya había quitado 8 MB de la raíz.

Arranque (`scripts/ci_arranque.py`, los cuatro casos):

```
[ARRANQUE] portix.iso: una sola copia de la raíz (LBA 4244)
[ARRANQUE] OK   img-bios en 2 s: raíz ext2 montada y PID 1 registrado
[ARRANQUE] OK   img-uefi en 8 s: raíz ext2 montada y PID 1 registrado
[ARRANQUE] OK   iso-bios en 4 s: raíz ext2 montada y PID 1 registrado
[ARRANQUE] OK   iso-uefi en 4 s: raíz ext2 montada y PID 1 registrado
```

En `iso-bios` la raíz llega entera desde la FAT por stage2:

```
[RAMDISK] modulo de raiz del cargador en 0x0000000006000000 (44912640 bytes)
[RAMDISK] PXRDISK1 valido: 2048 MiB logicos, 10953 bloques presentes (42 MiB en RAM)
[EXT2] montado en / (raiz): ramdisk de la ISO device=2
```

## Certificación

Run 49740652417 (`adec8ca`): la construcción con `ci_arranque.py` (los cuatro casos y la copia
única), todos los trozos de la suite completa y las comprobaciones del repositorio en verde.
Anotación de la certificación:

```
CERTIFICA: la unión de los trozos equivale a la suite completa
  TOTAL: 3183 | PASSED: 3183 | FAILED: 0  (esperadas: 3183)
```
