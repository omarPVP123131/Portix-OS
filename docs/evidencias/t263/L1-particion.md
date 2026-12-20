# T-263 · Parte 1: `drivers/` sin ficheros de más de 800 líneas

RFC-0026 §2, §3 y §5. Primera parte de T-263: se parten los nueve ficheros de `kernel/src/drivers/`
que pasaban de 800 líneas, sin renombrar nada y sin cambiar lo que hace el código. Los nombres pasan
al inglés en la parte 2, con el mismo método que T-261, T-076 y T-262.

## Antes

Nueve ficheros de la zona estaban congelados en `scripts/deuda_tamano.txt` (T-260):

| Fichero | Líneas |
|---|---|
| `kernel/src/drivers/bus/xhci.rs` | 1 432 |
| `kernel/src/drivers/storage/ata.rs` | 1 416 |
| `kernel/src/drivers/storage/vfs.rs` | 1 200 |
| `kernel/src/drivers/storage/nvme.rs` | 1 058 |
| `kernel/src/drivers/storage/procfs.rs` | 1 055 |
| `kernel/src/drivers/storage/zstd.rs` | 898 |
| `kernel/src/drivers/storage/ahci.rs` | 825 |
| `kernel/src/drivers/virtio_console.rs` | 824 |
| `kernel/src/drivers/storage/fat32.rs` | 816 |

En `xhci.rs` y `nvme.rs` casi todo era un único `impl` de más de 700 líneas (`XhciController`,
líneas 206-1419; `NvmeControllerState`, 184-919). `procfs.rs` tenía una función,
`generate_content`, de más de 500 líneas.

## Cambio

### Un fichero por responsabilidad

Cada módulo pasa a ser `x.rs` más la carpeta `x/`, como en T-262. Los ficheros nuevos se declaran con
`mod y;` y se reexportan con un glob a la medida de lo más visible que tienen: `pub use y::*;`,
`pub(crate) use y::*;` o `use y::*;`. Así, las rutas `crate::drivers::storage::vfs::…`,
`crate::drivers::storage::ata::…` y las demás siguen igual, y no cambia ninguna llamada de fuera.

Los trozos de un `impl` grande van a su fichero dentro de un `impl Tipo { … }` propio. Rust deja
repartir los métodos de un tipo entre varios bloques `impl` del mismo crate, y un submódulo ve lo
privado de su padre. Esos ficheros no tienen nada que reexportar: los métodos se usan por el tipo.

| Fichero | Líneas | Qué tiene |
|---|---|---|
| `bus/xhci.rs` | 461 | registros, puertos, informes HID, `XhciController` (estado y consultas), `xhci_init` |
| `bus/xhci/init.rs` | 332 | PCI, anillos, habilitar ranura y dar dirección al dispositivo |
| `bus/xhci/control.rs` | 258 | transferencias de control, descriptores, arranque del almacenamiento masivo |
| `bus/xhci/bulk.rs` | 408 | endpoints bulk, órdenes SCSI, lectura y escritura de sectores |
| `storage/ata.rs` | 228 | tipos: `DriveId`, `DriveType`, `DriveInfo`, `AtaError` |
| `storage/ata/channel.rs` | 299 | `Channel`: registros, reinicio, esperas, IDENTIFY; plazos |
| `storage/ata/pio.rs` | 314 | `AtaDrive` por PIO: LBA28 y LBA48, vaciado, `BlockDevice` |
| `storage/ata/bus.rs` | 247 | canales, sondeo de discos, caché del disco primario |
| `storage/ata/dma.rs` | 359 | DMA de bus maestro: preparación, tabla PRD, órdenes |
| `storage/vfs.rs` | 290 | rutas normalizadas, árbol `VFS_TREE`, `FsType`, `MountEntry` y enlaces |
| `storage/vfs/state.rs` | 196 | `VfsState`: tabla de montajes, resolución por prefijo, el cerrojo `VFS` |
| `storage/vfs/mounts.rs` | 283 | orígenes, dispositivos montados, `montajes()`, modo degradado |
| `storage/vfs/access.rs` | 209 | montar, desmontar, `con_fs` y operaciones sobre una ruta |
| `storage/vfs/flush.rs` | 105 | volcado diferido, `sincronizar_todos`, `verificar_todos` |
| `storage/vfs/helpers.rs` | 155 | ramfs, devfs y atajos |
| `storage/nvme.rs` | 513 | registros, `NvmeControllerState` (estado y consultas), `nvme_init`, `NvmeDisco` |
| `storage/nvme/init.rs` | 356 | PCI, colas, IDENTIFY, espacios de nombres |
| `storage/nvme/io.rs` | 208 | PRP, lectura, escritura y vaciado por espacio de nombres |
| `storage/procfs.rs` | 334 | rutas de `/proc`, nombres de nodos, listado de directorios y `stat` |
| `storage/procfs/content.rs` | 521 | `generate_content` |
| `storage/procfs/reports.rs` | 219 | CPU, red y perfiles de exec y de disco |
| `storage/zstd.rs` | 207 | errores, lector de bits, constantes y tablas predefinidas |
| `storage/zstd/tables.rs` | 369 | tablas FSE, Huffman y de secuencias |
| `storage/zstd/decoder.rs` | 339 | decodificador de tramas |
| `storage/ahci.rs` | 366 | registros, FIS, `AhciController`, texto ATA, `ahci_init`, `AhciDisco` |
| `storage/ahci/controller.rs` | 341 | PCI, HBA, puertos e IDENTIFY (primer `impl AhciController`) |
| `storage/ahci/io.rs` | 132 | órdenes DMA de lectura, escritura y vaciado (segundo `impl`) |
| `virtio_console.rs` | 359 | registros, memoria de las colas, `Vring`, estado y su cerrojo |
| `virtio_console/device.rs` | 229 | colas, mensajes de control, negociación |
| `virtio_console/io.rs` | 253 | envío, recepción, vaciado y el informe de `/proc` |
| `storage/fat32.rs` | 327 | errores, BPB, entradas 8.3 y LFN, nombres y `resolve_path` |
| `storage/fat32/volume.rs` | 497 | `impl Fat32Volume`: FAT, clústeres, directorios y ficheros |

El corte lo hace un guion con una lista de líneas del original, cada una con su destino. El corte
retrocede sobre los comentarios y atributos pegados al primer ítem, así que la documentación sigue a
su ítem. Los cortes de DMA de `ata.rs` y de las ayudas de `fat32.rs` empiezan en el comentario de
sección (`// ── … ──`), y el de `ahci.rs` en el comentario de `AhciDisco`, para que no se separen
de lo que explican.

**Lo único que cambia en el texto del código Rust:**

- 76 definiciones privadas que ahora se usan desde otro fichero pasan a `pub(super)`: 48 funciones, 13
  campos, 7 estructuras, 4 constantes y 4 estáticos. Las estructuras son las que aparecen en la firma
  de algo que ya es `pub(super)` (`VfsState`, `VfsLectura`, `SequenceKind`, las tablas FSE y Huffman…).
  La visibilidad no sale del módulo partido.
- En el código que baja un nivel, `super::` pasa a `super::super::` (sigue nombrando el mismo
  módulo).
- `procfs/reports.rs` no tiene ningún `unsafe` sin `// SAFETY:`. Por eso lleva
  `#![deny(clippy::undocumented_unsafe_blocks)]`, como pide `verificar_reglas.py` a los módulos sin
  deuda. Los demás heredan la deuda de su padre. La deuda de `// SAFETY:` sigue en 652 entradas con
  las mismas huellas; con `--actualizar-deuda` solo cambia el `fichero:línea` orientativo de 102.

### Herramientas y documentos

- `test_t239_zstd` compila `zstd.rs` y `crc32.rs` en el anfitrión con un `#[path]` sobre cada
  fichero, y Rust buscaría los submódulos de `zstd` junto al fichero. Ahora el arnés declara un
  módulo en línea `#[path = "…/storage"] mod storage { pub mod zstd; pub mod crc32; }`, que hace de
  carpeta igual que en el núcleo.
- `test_modulos_vivos` (T-151) busca que alguien nombre cada módulo desde fuera. Los seis
  submódulos que solo tienen métodos (`xhci/{init,control,bulk}`, `ahci/controller`,
  `fat32/volume` y `nvme/init`) entran en su lista de módulos que se usan sin nombrarlos.
- `test_sonda_t023` lee `procfs.rs` y busca la ruta `sys/portix/traza`. Esas líneas se quedan en
  `procfs.rs`, así que la prueba no cambia.
- `docs/STORAGE.md` tiene 51 citas `fichero:línea` de la zona, que ahora apuntan a su fichero
  nuevo. 25 de ellas, todas de `vfs.rs`, ya estaban desfasadas unas doce líneas: por ejemplo,
  `vfs.rs:274` («16 entradas») caía en una llave de cierre y no en `MAX_MOUNTS`. Ahora apuntan a lo
  que dice el texto. El esquema del principio nombra las carpetas `vfs/` y `procfs/`.
- Deudas:
  - `deuda_tamano.txt`: 30 → 21 ficheros. Salen los nueve de la zona.
  - `deuda_nombres.txt`: las entradas por fichero bajan de 9 388 a 9 201. Un nombre congelado sigue
    a su código y no se repite si ya estaba congelado en otro fichero. Los nombres congelados
    distintos siguen siendo 4 933: no desaparece ninguno del árbol.

## Prueba

- **El texto del código Rust es el mismo.** Para cada fichero partido se compararon las líneas con
  contenido de HEAD con las del módulo y sus submódulos, quitando lo que añade el corte: cabeceras,
  `use super::*;`, declaraciones, globs, `pub(super)`, `super::super::` y las líneas `impl Tipo {` /
  `}` que envuelven los trozos de un `impl`. No falta ni sobra ninguna línea en ninguno de los nueve.
- **Las trazas no pueden cambiar:** los literales de cadena del núcleo son los mismos, 7 347 antes y
  7 347 después.
- **Compilación y herramientas:**
  - `cargo check` del núcleo, normal y con `--cfg portix_tlb_fault_test`;
  - `scripts/build.py`;
  - `test_t239_zstd` (8 pruebas contra libzstd), `test_modulos_vivos` y `test_sonda_t023`;
  - `code_order.py`, `verificar_reglas.py` y `check_repo.py`.
- **Suite en QEMU:** `--trozo base` en local; la suite completa la certifica la CI del commit
  (`[suite completa]`).

## Resultado

- Ningún fichero de `kernel/src/drivers/` pasa de 800 líneas. El mayor de los partidos es
  `storage/procfs/content.rs`, con 521; en toda la zona, `serial.rs`, con 796, que no se tocó.
- En local pasan `cargo check` (normal y tlb), `build.py`, las tres pruebas de anfitrión de la zona,
  `code_order.py`, `verificar_reglas.py` y `check_repo.py` (887 pruebas de anfitrión; nombres: 9 201
  entradas en 386 ficheros; tamaño: 21 ficheros).
- `--trozo base` da **187/187/0**, con la raíz en NVMe (T-209), la instalación en disco (T-111) y el
  apagado ACPI.
- Suite completa en la CI: **3293/3293/0**, run 50588518386, `cc31c1c`, con todos los jobs en verde al primer
  intento.
- Los nombres en español de la zona pasan al inglés en la parte 2.
