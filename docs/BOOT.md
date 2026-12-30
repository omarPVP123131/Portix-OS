# Portix OS — Cadena de Arranque

> **Estado:** vigente · **Depende de:** [RFC-0013](plan/rfc/RFC-0013-rapido-y-medido.md) · **Revisado:** `c60afd4`

## Visión general

Portix soporta dos rutas de arranque (BIOS y UEFI). Ambas producen la misma estructura
`PortixBootInfo` (en `0xE00000`; el cargador UEFI la pone en otra dirección por
debajo de 16 MiB si el firmware tiene ocupada esa) y saltan al kernel en
`0x200000` con su dirección en RDI.

Desde 2.1.0 hay **dos imágenes de arranque**, y las dos sirven para BIOS y
para UEFI (`portix.vdi` y `portix.vmdk` son `portix.img` convertida):

| Imagen | Firmware | Cargador | Raíz |
|---|---|---|---|
| `portix.img` (MBR + ESP 0xEF + ext2) | BIOS | `boot.asm` (LBA 0) + `stage2.asm` (LBA 1-64) | ext2 de la partición 3 |
| `portix.img` | UEFI | `\EFI\BOOT\BOOTX64.EFI` de la partición 2 (ESP) | ext2 de la partición 3 |
| `portix.iso` (ISO9660, El Torito BIOS + EFI) | BIOS | `boot_cd.img` (boot + stage2 + núcleo) | `\PORTIX\ROOTFS.PXR` de `efi.img`, leída por stage2 en su posición del CD y copiada a RAM (T-236: la raíz va una sola vez en la ISO; T-239: comprimida, ver «Raíz de la ISO») |
| `portix.iso` | UEFI | `BOOTX64.EFI` de `efi.img` | `\PORTIX\ROOTFS.PXR` copiada a RAM |

Disposición de `portix.img`:

```
LBA 0          boot.asm (MBR con la tabla de particiones)
LBA 1-64       stage2.asm
LBA 68-...     kernel.bin (BIOS)
P1 0x83        LBA 1-8191: protege la zona de arranque
P2 0xEF        LBA 8192, 33 MB: FAT32, ESP (BOOTX64.EFI, /PORTIX/KERNEL.BIN)
P3 0x83        LBA 75776, 2 GiB: raíz ext2 (incluye las piezas de `install` en /usr/lib/portix)
```

No se usa GPT: el MBR más stage2 desde el LBA 1 pisarían la cabecera GPT. El
firmware UEFI arranca desde la partición MBR de tipo 0xEF.

---

## Arranque BIOS (ISO / MBR)

### `boot.asm` (LBA 0)

- MBR estándar con tabla de particiones
- En disco: lee stage2 (64 sectores desde el LBA 1) a `0x8000` vía INT 13h/42h
  y deja `0` en `0x7E00` (LBA base)
- En CD: usa `bi_file` de la Boot Information Table para leer stage2 del boot
  image
- Salta a `0x8000`

### `stage2.asm` (32 KB)

- **Detección de CD**: por la El Torito Boot Information Table (offset 8 del
  boot image, `0x7C08`-`0x7C17`): si `bi_file` es válido, el núcleo se lee del
  CD en `bi_file + KERNEL_LBA/4`. La tabla la escribe `build.py`
  (`_parchear_bit`) después de xorriso: `-boot-info-table` no admite boot
  images de más de 32 MiB, y el de la ISO llegó a medir unos 54 MB cuando
  llevaba la raíz (hasta T-236; hoy son el cargador y el núcleo, unos 4 MB).
- **Raíz de la ISO**: el blob PXRDISK1 (`rootfs.pxr`) va una sola vez, como
  `\PORTIX\ROOTFS.PXR` dentro de `efi.img` (T-236). stage2 lo lee por su
  posición en el CD (el build la escribe tras la marca `PXRCDREL`), lo copia a
  `0x6000000` y lo anuncia como módulo en la bootinfo (`0x1A80`). Ver «Raíz de
  la ISO» más abajo.
- **Carga del kernel**: lee `kernel.bin` a `0x200000` vía INT 13h/42h (LBA48).
- **Puerta A20**: habilitada vía puerto `0x92`.
- **VESA**: INT 10h/4F01 (info de modo), INT 10h/4F02 (seleccionar modo).
  Prueba por orden 0x118 (1024×768), 0x11B (1280×1024), 0x115 (800×600),
  0x112 y 0x111 (640×480) y se queda con el primero que el BIOS acepta. El
  escritorio supone 1024×768 (ver `GRAPHICS.md`, T-194).
- **E820**: INT 15h/E820 para mapa de memoria en `0x5100` (`BINFO_E820`).
- **BootInfo**: escribe `PortixBootInfo` en `0xE00000` con magic
  `0x50525458424F4F54` ("PRTXBOOT").
- **Salto**: far jump al kernel en `0x200000` (RDI = `0xE00000`).

---

## Raíz de la ISO (`rootfs.pxr`)

La ext2 de la raíz mide 2 GiB, pero sólo unos 9800 bloques de 4 KiB tienen datos. `build.py`
(`_package_root_ram`) guarda esos bloques en un blob `PXRDISK1` que los dos cargadores dejan
en RAM sin interpretarlo: sólo comprueban la firma y el tamaño total (byte `0x20`). Lo abre el
núcleo (`kernel/src/drivers/storage/ramdisk.rs`) como disco de la raíz.

- **Versión 1** (hasta 2.2.0-alpha.13): cabecera, índice de bloques lógicos en `0x1000` y los
  bloques tal cual (unos 40 MB). El núcleo la sigue aceptando.
- **Versión 2** (T-239, la que genera el build; formato completo en `scripts/rootfs_pack.py`):
  misma cabecera, índice y suma (la persistencia identifica la raíz con ellos), más una tabla de
  trozos: cada 64 bloques presentes (256 KiB) son un frame zstd de nivel 19, con la CRC-32 del
  frame y la del trozo descomprimido. La raíz baja a unos 12 MB. Al registrar el disco el núcleo
  comprueba la CRC de los metadatos y de todos los frames, y si algo falla rechaza la raíz con
  el motivo; cada trozo se descomprime (`drivers/storage/zstd.rs`, decodificador propio) la
  primera vez que se lee uno de sus bloques, en la pila de núcleo del proceso que lee: el
  decodificador guarda sus tablas en el montón y `build.py` falla si la lectura pide más de 6 KiB
  de pila (`scripts/stack_frames.py`; T-244: con las tablas en la pila pedía 31 KiB y pisaba el
  PML4 del proceso; desde T-251 la pila tiene una página de guarda, ver
  [`MEMORY.md`](MEMORY.md) §3). El compresor es `zstandard==0.26.0`
  (`requirements-dev.txt`): otra versión puede dar otros bytes.

**La FAT de la ISO** (`efi.img`) mide lo que ocupan sus ficheros más 1 MiB (T-235) y lleva
`BOOTX64.EFI`, `KERNEL.BIN` y `ROOTFS.PXR`, contiguos. Con la raíz comprimida mide unos 17 MB,
así que es FAT16 (pyfatfs no formatea FAT32 por debajo de unos 33 MiB); el build sube sus
sectores reservados para que la zona de datos empiece en un sector de CD de 2048 bytes, de modo
que `ROOTFS.PXR` empiece también en uno y stage2 lo pueda leer por su LBA (T-236). La ESP de
`portix.img` sigue siendo FAT32.

---

## Arranque UEFI

### Cargador UEFI (`boot/efi/src/main.rs`)

Compilado con:
```
cargo build --release -Z build-std=core --target x86_64-unknown-uefi   # nightly de rust-toolchain.toml
```
Usa la convención de llamada `extern "efiapi"` (Microsoft x64: RCX, RDX, R8, R9).

**Secuencia**:

1. `LocateHandleBuffer(312)` → buscar handles con protocolo GOP
2. Fallback a `ConsoleOutHandle` (`SystemTable + 0x38`) si no hay handles
3. `OpenProtocol(280)` → abrir GOP en el handle candidato
4. Leer modo GOP: `interface+8 → mode; mode+24 → fb_base; mode+32 → fb_size`
5. Leer info de modo: `mode+8 → info; info+4 → width; info+12 → pixel_format; info+32 → pixels_per_scanline`
6. Abrir Block I/O en el handle del dispositivo → leer la ESP (FAT32 en
   `portix.img`, FAT16 en la `efi.img` de la ISO desde T-239)
7. Parsear el VBR (FAT16 o FAT32 según el número de clústeres, como manda la
   especificación) → recorrer clústeres hasta `/PORTIX/KERNEL.BIN` (y, en
   la ISO, `/PORTIX/ROOTFS.PXR`, que se carga como módulo de raíz en RAM)
8. Reservar páginas en `0x200000` vía `AllocatePages(40)`
9. Leer clústeres del kernel en memoria
10. Construir `PortixBootInfo` en `0xE00000` (si `AllocatePages` no puede
    darla, en cualquier bloque por debajo de 16 MiB), traduciendo el mapa de memoria
    UEFI: `LoaderCode`, `BootServices*` y `Conventional` → libre; `LoaderData`
    → del cargador (núcleo, raíz); `ACPIReclaim` → ACPI recuperable;
    `ACPINVS` → ACPI NVS; MMIO → MMIO; runtime y el resto → reservado (hasta
    2.0.0 la tabla iba desplazada y la memoria de *runtime services* se daba
    por libre)
11. Preparar tablas de páginas propias (identidad de 8 GB: PML4, PDPT y 8 PD)
12. `ExitBootServices(232)` → cargar CR3 con esas tablas y saltar al kernel
    (RDI = dirección de la bootinfo)

**Si GOP no está disponible** (OVMF en Windows): el cargador EFI establece
`fb_ok = false`. El fallback PCI + VBE del kernel se encarga de descubrir el
framebuffer.

### Offsets de Boot Services (UEFI x86\_64)

| Offset | Servicio             |
|--------|----------------------|
| 40     | AllocatePages        |
| 56     | GetMemoryMap         |
| 64     | AllocatePool         |
| 72     | FreePool             |
| 280    | OpenProtocol         |
| 312    | LocateHandleBuffer   |

---

## Formato de PortixBootInfo

Ubicada en `0xE00000` (hasta T-025 iba en `0x600000`, y el `.bss` del núcleo
la pisaba), tamaño `0x1B00` (6 912 bytes), cabecera de `0xE0`. Validada por el magic
`0x50525458424F4F54` y un checksum de 32 bits (suma de todas las palabras
de la cabecera debe ser 0).

| Offset | Tamaño | Campo               | Descripción                                |
|--------|--------|---------------------|--------------------------------------------|
| 0x00   | 8      | `magic`             | `0x50525458424F4F54` ("PRTXBOOT")          |
| 0x08   | 4      | `abi_version`       | 1                                          |
| 0x0C   | 4      | `arch`              | 1 = x86\_64                                |
| 0x10   | 4      | `endian`            | 1 = little-endian                          |
| 0x14   | 4      | `header_size`       | Tamaño de la cabecera                      |
| 0x18   | 4      | `total_size`        | Tamaño total de la estructura              |
| 0x1C   | 4      | `checksum`          | Checksum 32 bits (suma = 0)                |
| 0x20   | 8      | `flags`             | bit 0 = fb válido, bit 1 = mapa de mem., bit 8 = módulos |
| 0x28   | 24     | `cpu_caps`, `firmware_caps`, `loader_caps` | capacidades (u64 cada una) |
| 0x40   | 4      | `boot_source`       | 1 = BIOS, 2 = UEFI                         |
| 0x44   | 4      | `boot_protocol`     | 1 = stage2, 2 = UEFI native               |
| 0x48   | 8      | `memory_map_generation` | generación del mapa de memoria         |
| 0x50   | 8      | `fb.base`           | Dirección física del framebuffer           |
| 0x58   | 8      | `fb.size`           | Tamaño del framebuffer en bytes            |
| 0x60   | 4      | `fb.width`          | Resolución horizontal                      |
| 0x64   | 4      | `fb.height`         | Resolución vertical                        |
| 0x68   | 4      | `fb.pitch`          | Bytes por línea de pantalla                |
| 0x6C   | 4      | `fb.bpp`            | 32 (bits por píxel)                        |
| 0x70   | 4      | `fb.source`         | 1 = VESA, 2 = EFI GOP                     |
| 0x74   | 4      | `fb.canonical_format`| 1 = XRGB8888                             |
| 0x78   | 32     | `fb.pixel_format` … `fb.reserved_mask` | formato, píxeles por línea, caché y máscaras |
| 0x94   | 4      | `fb.*_shift`        | desplazamientos de rojo, verde, azul y reservado (u8) |
| 0x98   | 8      | `kernel_base`       | `0x200000`                                 |
| 0xA0   | 8      | `kernel_size`       | Tamaño del kernel en bytes                 |
| 0xA8   | 12     | `memory_map_offset`, `_count`, `_entry_size` | `0x100`, n, 48 |
| 0xB4   | 12     | `reserved_ranges_offset`, `_count`, `_entry_size` | `0x1900`, n, 32 |
| 0xC0   | 12     | `firmware_tables_offset`, `_count`, `_entry_size` | `0x1A00`, n, 24 |
| 0xCC   | 8      | `modules_offset`, `modules_count` | `0x1A80`, n |
| 0xD4   | 8      | `strings_offset`, `strings_size` | no se usan |
| 0x100  | 128×48 | `memory_map`        | Array de `PortixMemoryRegion` (máx. 128)  |
| 0x1900 | 8×32   | `reserved_ranges`   | Array de `ReservedRange` (stage2 escribe 7) |
| 0x1A00 | 5×24   | `firmware_tables`   | Array de `FirmwareTableEntry`             |
| 0x1A80 | 4×32   | módulos             | base, longitud, tipo (1 = raíz de la ISO), flags |

---

## Raíz en RAM, persistencia e instalación (ISO)

Al arrancar la ISO, el núcleo monta la raíz ext2 desde el disco en RAM
(`[EXT2] montado en / (raiz): ramdisk de la ISO`). Es escribible; por defecto
los cambios se pierden al apagar.

**Persistencia opcional.** Un disco sin particiones cuyo sector 0 lleva la
firma `PXPERS01` guarda los bloques modificados de la raíz
(`kernel/src/drivers/storage/persistence.rs`). Se crea desde el propio sistema
con `persistence create N confirm` (N = número de disco de `persistence`) o
en QEMU con `build.py --mode=iso --persistence`. En cada arranque de la ISO el
núcleo lo detecta y recupera los bloques (`[PERSIST] ... N bloques
recuperados`). Formato: cabecera en el sector 0 (firma, versión, bloque de
4096, bloques lógicos, suma, presentes), mapa de bits desde el sector 8 y el
bloque N en el sector 2048 + N×8.

**Instalación.** `install N confirm` escribe en el disco ATA o SATA N el
mismo diseño que `portix.img`: el área de arranque (MBR, stage2, núcleo y ESP)
y la raíz ext2 copiada de la raíz viva, con los cambios persistentes incluidos.
El área de arranque se compone con piezas de `/usr/lib/portix` (T-238):
`arranque.img` es la zona con ceros donde va el núcleo, `kernel.bin` el núcleo
(una vez) y `arranque.piezas` los bytes donde se escribe (en bruto para stage2 y
los dos ficheros de la ESP); el build comprueba que el resultado es, byte a
byte, el de `portix.img`. El disco resultante arranca en BIOS y en UEFI, y la CI
lo prueba (`scripts/ci_boot.py`, casos `inst-bios`, `inst-uefi` e
`inst-persist`). Si el disco ya tenía una instalación de Portix, su `/home`
se conserva al reinstalar (T-294: se guarda antes de copiar, montando el
disco en sólo lectura, y se restaura después sin pisar el de la raíz viva;
`install N confirm fresco` no lo conserva). Se niega
a escribir en el disco de la raíz o en el de persistencia.

---

## Depuración del arranque

- `dmesg [N | -g TEXTO]` en la consola del núcleo muestra el registro del
  núcleo (anillo de 128 KiB; funciona sin puerto serie). Al llegar a PID 1 se
  guarda en `/var/log/dmesg`.
- `debug on` activa las trazas detalladas; para tenerlas desde el
  arranque, crea `/etc/portix/debug`.
- `build/dist/kernel.elf` (también en cada release como `kernel.elf.xz`) tiene
  las tablas de líneas: `addr2line -f -e kernel.elf <RIP>` traduce el RIP de un
  `#PF` o de un pánico; con `qemu ... -s -S` se puede usar `gdb kernel.elf`.
- `scripts/ci_boot.py` arranca las cuatro combinaciones (img/iso × BIOS/UEFI)
  y falla si no se monta la raíz o no llega PID 1. Lo ejecuta la CI.

---

## Problemas conocidos

- **VirtualBox**: con 3,5 GiB de RAM el arranque BIOS fallaba (`#PF` en las tablas ACPI, al final de la RAM baja); arreglado en T-276. El arranque de la ISO en VirtualBox sigue sin confirmar: la CI cubre QEMU, y su configuración de 1 GiB no ejercía ese camino.
- **Secure Boot**: `BOOTX64.EFI` no está firmado; desactiva Secure Boot.
- **RAM**: la ISO necesita unos 256 MB (la raíz ocupa ~51 MB en RAM a partir de
  `0x6000000`).
