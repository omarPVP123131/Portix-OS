# Portix OS — Cadena de Arranque

> **Estado:** vigente · **Depende de:** — · **Revisado:** pendiente (T-150)

## Visión general

Portix soporta dos rutas de arranque (BIOS y UEFI). Ambas producen la misma estructura
`PortixBootInfo` en la dirección física `0x600000` y saltan al kernel en
`0x200000`.

Desde 2.1.0 hay **dos imágenes de arranque**, y las dos sirven para BIOS y
para UEFI (`portix.vdi` y `portix.vmdk` son `portix.img` convertida):

| Imagen | Firmware | Cargador | Raíz |
|---|---|---|---|
| `portix.img` (MBR + ESP 0xEF + ext2) | BIOS | `boot.asm` (LBA 0) + `stage2.asm` (LBA 1-64) | ext2 de la partición 3 |
| `portix.img` | UEFI | `\EFI\BOOT\BOOTX64.EFI` de la partición 2 (ESP) | ext2 de la partición 3 |
| `portix.iso` (ISO9660, El Torito BIOS + EFI) | BIOS | `boot_cd.img` (boot + stage2 + núcleo + raíz) | `rootfs.pxr` copiada a RAM |
| `portix.iso` | UEFI | `BOOTX64.EFI` de `efi.img` | `\PORTIX\ROOTFS.PXR` copiada a RAM |

Disposición de `portix.img`:

```
LBA 0          boot.asm (MBR con la tabla de particiones)
LBA 1-64       stage2.asm
LBA 68-...     kernel.bin (BIOS)
P1 0x83        LBA 1-8191: protege la zona de arranque
P2 0xEF        LBA 8192, 33 MB: FAT32, ESP (BOOTX64.EFI, /PORTIX/KERNEL.BIN)
P3 0x83        LBA 75776, 2 GiB: raíz ext2 (incluye /usr/lib/portix/arranque.img)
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
  images de más de 32 MiB y el de la ISO (con la raíz) mide unos 57 MB.
- **Raíz de la ISO**: detrás del núcleo, en el mismo boot image, va el blob
  PXRDISK1 (`rootfs.pxr`); stage2 lo copia a `0x6000000` y lo anuncia como
  módulo en la bootinfo (`0x1A80`).
- **Carga del kernel**: lee `kernel.bin` a `0x200000` vía INT 13h/42h (LBA48).
- **Puerta A20**: habilitada vía puerto `0x92`.
- **VESA**: INT 10h/4F01 (info de modo), INT 10h/4F02 (seleccionar modo
  1024×768×32). Fallback a 640×480×32 si el modo deseado no está disponible.
- **E820**: INT 15h/E820 para mapa de memoria en `0x9100`.
- **BootInfo**: escribe `PortixBootInfo` en `0x600000` con magic
  `0x50525458424F4F54` ("PRTXBOOT").
- **Salto**: far jump al kernel en `0x200000` (RDI = `0x600000`).

---

## Arranque UEFI

### Cargador UEFI (`boot/efi/src/main.rs`)

Compilado con:
```
cargo +nightly build --release -Z build-std=core --target x86_64-unknown-uefi
```
Usa la convención de llamada `extern "efiapi"` (Microsoft x64: RCX, RDX, R8, R9).

**Secuencia**:

1. `LocateHandleBuffer(312)` → buscar handles con protocolo GOP
2. Fallback a `ConsoleOutHandle` (`SystemTable + 0x38`) si no hay handles
3. `OpenProtocol(280)` → abrir GOP en el handle candidato
4. Leer modo GOP: `interface+8 → mode; mode+24 → fb_base; mode+32 → fb_size`
5. Leer info de modo: `mode+8 → info; info+4 → width; info+12 → pixel_format; info+32 → pixels_per_scanline`
6. Abrir Block I/O en el handle del dispositivo → leer la ESP FAT32
7. Parsear VBR FAT32 → recorrer clústeres hasta `/PORTIX/KERNEL.BIN` (y, en
   la ISO, `/PORTIX/ROOTFS.PXR`, que se carga como módulo de raíz en RAM)
8. Reservar páginas en `0x200000` vía `AllocatePages(40)`
9. Leer clústeres del kernel en memoria
10. Construir `PortixBootInfo` en `0x600000`, traduciendo el mapa de memoria
    UEFI: `LoaderCode`, `BootServices*` y `Conventional` → libre; `LoaderData`
    → del cargador (núcleo, raíz); `ACPIReclaim` → ACPI recuperable;
    `ACPINVS` → ACPI NVS; MMIO → MMIO; runtime y el resto → reservado (hasta
    2.0.0 la tabla iba desplazada y la memoria de *runtime services* se daba
    por libre)
11. `ExitBootServices(232)` → saltar al kernel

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

Ubicada en `0x600000`, tamaño `0x1A00` (6 656 bytes). Validada por el magic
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
| 0x20   | 8      | `flags`             | bit 0 = fb válido, bit 1 = mapa de mem.   |
| 0x40   | 4      | `boot_source`       | 1 = BIOS, 2 = UEFI                         |
| 0x44   | 4      | `boot_protocol`     | 1 = stage2, 2 = UEFI native               |
| 0x50   | 8      | `fb.base`           | Dirección física del framebuffer           |
| 0x58   | 8      | `fb.size`           | Tamaño del framebuffer en bytes            |
| 0x60   | 4      | `fb.width`          | Resolución horizontal                      |
| 0x64   | 4      | `fb.height`         | Resolución vertical                        |
| 0x68   | 4      | `fb.pitch`          | Bytes por línea de pantalla                |
| 0x6C   | 4      | `fb.bpp`            | 32 (bits por píxel)                        |
| 0x70   | 4      | `fb.source`         | 1 = VESA, 2 = EFI GOP                     |
| 0x74   | 4      | `fb.canonical_format`| 1 = XRGB8888                             |
| 0x98   | 8      | `kernel_base`       | `0x200000`                                 |
| 0xA0   | 8      | `kernel_size`       | Tamaño del kernel en bytes                 |
| 0xA8+  | var.   | `memory_map`        | Array de `PortixMemoryRegion` (máx. 128)  |
| 0x1900+| var.   | `reserved_ranges`   | Array de `ReservedRange` (máx. 64)        |
| 0x1A00+| var.   | `firmware_tables`   | Array de `FirmwareTableEntry` (máx. 16)  |

---

## Raíz en RAM, persistencia e instalación (ISO)

Al arrancar la ISO, el núcleo monta la raíz ext2 desde el disco en RAM
(`[EXT2] montado en / (raiz): ramdisk de la ISO`). Es escribible; por defecto
los cambios se pierden al apagar.

**Persistencia opcional.** Un disco sin particiones cuyo sector 0 lleva la
firma `PXPERS01` guarda los bloques modificados de la raíz
(`kernel/src/drivers/storage/persistencia.rs`). Se crea desde el propio sistema
con `persistencia crear N confirmar` (N = número de disco de `persistencia`) o
en QEMU con `build.py --mode=iso --persistence`. En cada arranque de la ISO el
núcleo lo detecta y recupera los bloques (`[PERSIST] ... N bloques
recuperados`). Formato: cabecera en el sector 0 (firma, versión, bloque de
4096, bloques lógicos, suma, presentes), mapa de bits desde el sector 8 y el
bloque N en el sector 2048 + N×8.

**Instalación.** `install N confirmar` escribe en el disco ATA o SATA N el
mismo diseño que `portix.img` (área de arranque desde
`/usr/lib/portix/arranque.img`, ESP y raíz ext2 copiada de la raíz viva, con
los cambios persistentes incluidos). El disco resultante arranca en BIOS y en
UEFI. Se niega a escribir en el disco de la raíz o en el de persistencia.

---

## Depuración del arranque

- `dmesg [N | -g TEXTO]` en la terminal del escritorio muestra el registro del
  núcleo (anillo de 128 KiB; funciona sin puerto serie). Al llegar a PID 1 se
  guarda en `/var/log/dmesg`.
- `depuracion on` activa las trazas detalladas; para tenerlas desde el
  arranque, crea `/etc/portix/depuracion`.
- `build/dist/kernel.elf` (también en cada release como `kernel.elf.xz`) tiene
  las tablas de líneas: `addr2line -f -e kernel.elf <RIP>` traduce el RIP de un
  `#PF` o de un pánico; con `qemu ... -s -S` se puede usar `gdb kernel.elf`.
- `scripts/ci_arranque.py` arranca las cuatro combinaciones (img/iso × BIOS/UEFI)
  y falla si no se monta la raíz o no llega PID 1. Lo ejecuta la CI.

---

## Problemas conocidos

- **VirtualBox**: el arranque BIOS de la ISO depende de la Boot Information
  Table; hasta 2.0.0 se probaba sólo en QEMU. Pendiente de confirmar en
  VirtualBox con la ISO de 2.1.0.
- **Secure Boot**: `BOOTX64.EFI` no está firmado; desactiva Secure Boot.
- **RAM**: la ISO necesita unos 256 MB (la raíz ocupa ~51 MB en RAM a partir de
  `0x6000000`).
