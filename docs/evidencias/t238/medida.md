# T-238 · `install` compone la zona de arranque con piezas de la raíz

Medido en local con el log de `scripts/build.py --no-run` y `scripts/ci_arranque.py` (QEMU con
TCG, sin KVM). «Bloques con datos» son bloques de 4 KiB que no son todo ceros: los de ceros no
ocupan nada ni en la ext2 ni en `rootfs.pxr`.

## Antes (2.2.0-alpha.12, `adec8ca`)

La raíz guardaba la zona de arranque entera de `portix.img` (los sectores hasta la ext2) en
`/usr/lib/portix/arranque.img`, e `install` la copiaba tal cual. Esa zona lleva el núcleo tres
veces: en bruto en el LBA 68 (lo carga stage2), `/kernel.bin` y `\PORTIX\KERNEL.BIN` en la FAT de
arranque (este último lo lee el cargador UEFI).

```
arranque.img 38797312 bloques 4K con datos 1808 = 7405568 B; copias del nucleo: 3
[OK]    rootfs.pxr — raiz ext2 para las ISO: 2048 MiB logicos, 10953 bloques con datos (42.8 MB)
FAT copy rootfs.pxr -> /PORTIX/ROOTFS.PXR  (44912640 bytes)
```

`portix.iso`: 55 621 632 bytes. Ninguna prueba ejecutaba `install`. Hecho a mano con la ISO de
`adec8ca` (disco vacío de 2100 MiB, `install 1 confirmar`), el disco arrancaba en BIOS y en UEFI;
la ext2 copiada tenía 509 258 bloques libres de 524 288.

## Cambio

- **build** (`scripts/boot_zone.py`, nuevo, y `_write_boot_zone_for_install` en
  `scripts/build.py`): la raíz lleva tres ficheros en `/usr/lib/portix/`:
  - `arranque.img`, la zona con ceros donde va el núcleo (en la ext2 son huecos);
  - `kernel.bin`, el núcleo una vez;
  - `arranque.piezas`, en qué byte de la zona va cada fichero.

  El build busca el núcleo en sus tres sitios (los dos de la FAT con su entrada de directorio,
  contiguos y del tamaño del núcleo) y se para si no está ahí byte a byte o si zona + piezas no es,
  byte a byte, el principio de `portix.img`.
- **núcleo** (`kernel/src/drivers/storage/instalador.rs`): `install` lee y comprueba
  `arranque.piezas` (alineadas a sector, después del MBR, sin solaparse, dentro de la zona; también
  `install` sin confirmar, para avisar antes), escribe la zona y encima cada pieza; el último
  sector de cada pieza se completa con lo que la zona tiene ahí. El MBR se sigue escribiendo el
  último.
- **CI** (`scripts/install_check.py`, nuevo, y `scripts/ci_arranque.py`): antes de dos casos
  nuevos, `inst-bios` e `inst-uefi`, arranca la ISO con un disco vacío del tamaño que pide
  `install`, escribe por el puerto serie `install` (para leer el número del disco) e
  `install N confirmar`, y espera «Instalacion completada». Comprueba en el anfitrión que la zona
  de arranque del disco es, byte a byte, la de `portix.img` y que la ext2 tiene firma. Después ese
  disco arranca en BIOS y en UEFI hasta la raíz ext2 y PID 1, como los demás casos.

## Pruebas

`scripts/test_t238_boot_zone.py` (6 pruebas; la FAT de arranque se construye con el mismo
`build._build_boot_part` y pyfatfs):

- la zona lleva el núcleo 3 veces y la plantilla ninguna; con las piezas se recompone igual, con
  un núcleo de tamaño múltiplo de 512 y con otro que no lo es;
- un byte distinto en `\PORTIX\KERNEL.BIN` o una pieza desalineada paran el build;
- el manifiesto se lee igual que se escribe y rechaza líneas mal formadas;
- `build._write_boot_zone_for_install` deja el núcleo una sola vez en la raíz;
- la CI elige el disco libre de la lista de `install` y detecta una zona distinta o una ext2 sin
  firma;
- las rutas de Python y las de `instalador.rs` son las mismas.

## Después (2.2.0-alpha.13)

Log del build:

```
[T-238] Zona de arranque para `install`: /usr/lib/portix/arranque.img (37 MB, 176128 B con datos) + el núcleo una vez (3851753 B) en 3 posiciones (34816, 4781056, 8654336)
[OK]    rootfs.pxr — raiz ext2 para las ISO: 2048 MiB logicos, 9785 bloques con datos (38.3 MB)
FAT copy rootfs.pxr -> /PORTIX/ROOTFS.PXR  (40124416 bytes)
[OK]    portix.iso — 48.1 MB (dual BIOS+UEFI, boot=7591s)
```

| | Antes | Después | Diferencia |
|---|---:|---:|---:|
| bloques con datos de la zona en la raíz | 1808 (`arranque.img`) | 43 (`arranque.img`) + 595 (`kernel.bin`) | −1170 |
| bloques con datos de la raíz (`rootfs.pxr`) | 10 953 | 9 785 | **−1168 (−4 784 128 B)** |
| `rootfs.pxr` | 44 912 640 | 40 124 416 | −4 788 224 |
| `portix.iso` | 55 621 632 | 50 401 280 | −5 220 352 |

La raíz baja 4,8 MB y no los 7 que estimaba el ticket: de los 3,85 MB del núcleo, solo 595 bloques
(2,4 MB) tienen datos, y los de ceros ya eran huecos en las dos copias que sobraban. El núcleo de
después mide 22 308 bytes más (el código nuevo de `install`, 7523 sectores frente a 7480), dentro de
la misma medida. La ISO baja algo más que la raíz porque la FAT de UEFI se mide con lo que lleva
(T-235).

`scripts/ci_arranque.py`, los seis casos:

```
[ARRANQUE] OK   img-bios en 2 s: raíz ext2 montada y PID 1 registrado
[ARRANQUE] OK   img-uefi en 8 s: raíz ext2 montada y PID 1 registrado
[ARRANQUE] OK   iso-bios en 3 s: raíz ext2 montada y PID 1 registrado
[ARRANQUE] OK   iso-uefi en 4 s: raíz ext2 montada y PID 1 registrado
[ARRANQUE] OK   instalar desde la ISO en 9 s: instalado; zona de arranque igual a la de portix.img y ext2 con firma
[ARRANQUE] OK   inst-bios en 2 s: raíz ext2 montada y PID 1 registrado
[ARRANQUE] OK   inst-uefi en 8 s: raíz ext2 montada y PID 1 registrado
```

Del puerto serie de la instalación y de los dos arranques del disco instalado:

```
[1/3] Area de arranque (37 MiB) y 3 piezas...
[2/3] Copiando la raiz (raiz en RAM de la ISO)...
      54 MiB copiados
Instalacion completada. Quita la ISO y arranca desde ese disco
[EXT2] montado en / (raiz): device=0 lba=75776 bloque=4096 bloques=524288 libres=510426 inodos=131072 libres=130421 origen=/dev/sda3
```

La ext2 instalada tiene 1168 bloques libres más que la de antes (510 426 frente a 509 258): los
mismos que baja `rootfs.pxr`.

## Certificación

Run 49744105068 (`4c4fbc2`): la construcción con `ci_arranque.py` (los seis casos, con la
instalación desde la ISO y los dos arranques del disco instalado), todos los trozos de la suite
completa y las comprobaciones del repositorio en verde. Anotación de la certificación:

```
CERTIFICA: la unión de los trozos equivale a la suite completa
  TOTAL: 3183 | PASSED: 3183 | FAILED: 0  (esperadas: 3183)
```
