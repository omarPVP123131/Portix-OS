# T-235 · La FAT de UEFI de la ISO, sin los 16 MB de ceros

Medido en local, 2026-12-15, con `xorriso -indev build/dist/portix.iso -find / -exec report_lba`
y el log de `scripts/build.py --no-run`.

## Antes (2.2.0-alpha.8, `8d71845`)

`_build_esp_fat32` medía lo que ocupan sus ficheros más 16 MB, con 64 MB (`ESP_SIZE_MB`) como poco:

```
File data lba:  0 ,       34 ,    27965 , 57272320 , '/boot/boot_cd.img'
File data lba:  0 ,    27999 ,    36352 , 74448896 , '/efi.img'
```

`portix.iso` de la build local: **132 098 048 bytes**. La publicada, v2.2.0-alpha.8: 132 102 144.

## Cambio

En la ISO, la FAT mide lo que ocupan sus ficheros (cada uno redondeado a clusters, más los
directorios) más `ESP_ISO_MARGEN` = 1 MiB libre, en MiB enteros, y como poco lo que exige FAT32
(66 600 sectores). El tamaño se busca formateando de prueba (solo el BPB y las FAT) y midiendo los
clusters de datos en el BPB, no con la fórmula de la biblioteca. Tras copiar los ficheros, el build
mide en la FAT lo que queda libre y se para si no está entre 1 MiB y 2 MiB
(`ESP_ISO_MARGEN_MAX`). La ESP sin raíz, la de `portix.img`, sigue con `ESP_SIZE_MB`.

## Después (2.2.0-alpha.9)

Log del build:

```
[05:24:46.347]   FAT32 formateada (label=EFI, 57 MB)
[05:24:46.777]   FAT copy rootfs.pxr -> /PORTIX/ROOTFS.PXR  (53420032 bytes)
[05:24:46.812]   ESP: KERNEL.BIN y ROOTFS.PXR contiguos (verificado en la FAT)
[05:24:46.828]   ESP de la ISO: 59768832 bytes, 1475072 libres (margen de T-235)
[05:24:49.141] [OK]    portix.iso — 112.0 MB (dual BIOS+UEFI, boot=7521s)
```

```
File data lba:  0 ,       34 ,    27965 , 57272320 , '/boot/boot_cd.img'
File data lba:  0 ,    27999 ,    29184 , 59768832 , '/efi.img'
```

| | Antes | Después | Diferencia |
|---|---:|---:|---:|
| `efi.img` | 74 448 896 | 59 768 832 | −14 680 064 (−14 MiB) |
| `portix.iso` | 132 098 048 | 117 417 984 | −14 680 064 |
| Libre en la FAT de la ISO | unos 16 MB | 1 475 072 (1,41 MiB) | |

`portix.img` mide lo mismo (2 187 329 536 bytes): su ESP no cambia.

## Arranque

Suite rápida local con la imagen nueva: **2814/2814/0**. `scripts/ci_arranque.py` (los cuatro
casos: `portix.img` y `portix.iso`, BIOS y UEFI) en [`arranque.md`](arranque.md).

## La prueba

`scripts/test_t235_esp_iso.py` (en `check_repo.py`) construye la ESP de la ISO con ficheros de
prueba del tamaño de los reales (núcleo de 3,8 MB, raíz de 52 MB) y comprueba, leyendo la FAT, que
queda entre 1 MiB y 2 MiB libre, que los ficheros están y son los mismos (sha256), que KERNEL.BIN y
ROOTFS.PXR siguen contiguos, que mide menos que con la regla de antes y que la ESP sin raíz sigue
en `ESP_SIZE_MB`. Con el margen de antes (16 MiB) fallan dos de sus cuatro pruebas.

## Certificación

Run 49727256002 (`ece7ace`), todos los trozos de la suite completa y las comprobaciones del
repositorio en verde. Anotación de la certificación:

```
CERTIFICA: la unión de los trozos equivale a la suite completa
  TOTAL: 3178 | PASSED: 3178 | FAILED: 0  (esperadas: 3178)
```
