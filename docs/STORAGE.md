# Portix OS — Almacenamiento

> **Estado:** vigente · **Depende de:** [RFC-0014](plan/rfc/RFC-0014-version-2-2-0.md), [RFC-0011](plan/rfc/RFC-0011-documentacion.md) · **Revisado:** `1f8a3be`

Escrito desde el código de `1f8a3be` (T-193). Cada afirmación lleva su `fichero:línea`, relativo a
`kernel/src/`; si una línea se ha movido, el nombre que la acompaña sirve para encontrarla. El
montaje de dispositivos y las citas se pusieron al día en T-090, y el NVMe como disco en T-209. La raíz en
RAM de la ISO, el disco de persistencia y el instalador se cuentan desde el arranque en
[`BOOT.md`](BOOT.md); aquí van desde el almacenamiento. El documento anterior (FAT32 sobre ATA PIO)
se conserva, no vigente, en [`historico/STORAGE.md`](historico/STORAGE.md).

## De un vistazo

```
llamadas de ficheros (syscall/)
   │
   ├── /proc  → procfs        (drivers/storage/procfs/)     ┐ rutas virtuales: no pasan
   ├── /dev   → devfs         (drivers/storage/vfs/)        ┘ por el contrato
   │
   └── VFS (drivers/storage/vfs/): tabla de montajes, prefijo más largo
         ├── /          ext2 de lectura y escritura   (fs/ext2.rs)
         ├── /boot      FAT32 de solo lectura          (fs/fat_adapter.rs → drivers/storage/fat32.rs)
         └── /tmp, /dev/shm   ramfs, una sola instancia (fs/ramfs_adapter.rs → drivers/storage/ramfs.rs)
               │
               └── registro de dispositivos de bloque (drivers/storage/registry.rs, 8 huecos)
                     ├── ATA/IDE, DMA con bus maestro y PIO de reserva (drivers/storage/ata.rs)
                     ├── SATA por AHCI, DMA                            (drivers/storage/ahci.rs)
                     ├── ATAPI (CD) en IDE, solo lectura               (drivers/storage/atapi.rs)
                     ├── disco en RAM con la raíz de la ISO            (drivers/storage/ramdisk.rs)
                     └── namespaces NVMe, DMA por sondeo               (drivers/storage/nvme.rs)
```

## El contrato `FileSystem`

- Un sistema montado implementa `FileSystem` (`fs/mod.rs:97`): metadatos, leer, escribir,
  crear, truncar, eliminar, directorios, renombrar, enlaces, modo, propietario, tiempos, sincronizar,
  verificar y espacio. Lo implementan ext2 (`fs/ext2/vfs_impl.rs:10`), la FAT de `/boot`
  (`fs/fat_adapter.rs:71`) y ramfs (`fs/ramfs_adapter.rs:45`).
- Las rutas llegan absolutas y los errores son `errno` positivos; la llamada los niega al devolverlos
  (`fs/mod.rs:14-19`, la lista en `fs/mod.rs:27-44`).
- `verificar()` es el verificador de invariantes de cada sistema (`fs/mod.rs:169`). El de ext2 recuenta
  mapas de bits y contadores y recorre el árbol (`fs/ext2/vfs_impl.rs:135-140`); `vfs::verify_all` lo
  pasa a todos tras volcar lo pendiente (`drivers/storage/vfs/flush.rs:81-83`), y el runner contrasta el
  resultado con `e2fsck -fn` del anfitrión (`scripts/headless_runner.py:1664-1675`).
- Dos capacidades opcionales: `concurrent_metadata` (`fs/mod.rs:108`), que ext2 declara
  (`fs/ext2/vfs_impl.rs:10`) para que `stat` se sirva con el VFS compartido, y `solo_lectura`
  (`fs/mod.rs:112`), que declara la FAT (`fs/fat_adapter.rs:73`).

## El VFS

- **Tabla de montajes.** 16 entradas (`drivers/storage/vfs.rs:288`) en `VfsState`
  (`drivers/storage/vfs/state.rs:7`), detrás de un cerrojo de lectores y escritor
  (`drivers/storage/vfs/state.rs:196`). Cada entrada tiene un id que nunca se reutiliza (T-103,
  `drivers/storage/vfs.rs:261-267`).
- **Resolución.** Gana el punto de montaje con el prefijo más largo (`drivers/storage/vfs/state.rs:147-176`).
  `with_fs` entrega el sistema de esa entrada (`drivers/storage/vfs/access.rs:167`); `/dev` y `/proc` quedan
  fuera del contrato (`drivers/storage/vfs/access.rs:54-59`).
- **Montar.** `mount_generic` pone un `FileSystem` en la tabla (`drivers/storage/vfs/access.rs:38`).
  `mount` a secas (`drivers/storage/vfs/access.rs:7`) solo añade la entrada y, si es ramfs, crea la única
  instancia de ramfs (`drivers/storage/vfs/state.rs:62-64`), que sirven todos los montajes ramfs
  (`drivers/storage/vfs/access.rs:176-186`). Un dispositivo se monta con `mount_device`, que antes
  comprueba que el volumen no esté ya montado (`drivers/storage/vfs/mounts.rs:88`,
  `drivers/storage/vfs/mounts.rs:93`).
- **Desmontar** vuelca lo pendiente del sistema saliente y desplaza las instancias con la tabla
  (`drivers/storage/vfs/state.rs:82-106`).
- **Vistas de la tabla.** `/proc/mounts`, `/proc/self/mountinfo`, `statmount` y `listmount` salen de
  una sola función, `vfs::mounts()` (T-158, `drivers/storage/vfs/mounts.rs:176`). `/proc` y `/dev` llevan
  ids propios, tomados al arrancar (`drivers/storage/vfs/mounts.rs:143-154`).
- **Volcado diferido.** Un sistema con cambios sin volcar anuncia su plazo
  (`drivers/storage/vfs/flush.rs:11`). `flush_if_due` lo cumple solo con el cerrojo grande en la mano
  y el VFS libre (`drivers/storage/vfs/flush.rs:28-41`). Lo llaman el planificador
  (`process/scheduler/wake.rs:222`), el bucle principal (`main.rs:433`) y dos caminos de llamadas
  (`syscall/portix/dispatch.rs:421`, `syscall/linux/dispatch.rs:245`). `sync(2)` vuelca todos los sistemas
  (`syscall/file_io.rs:214-222`, `drivers/storage/vfs/flush.rs:45`).
- **Modo degradado.** Sin raíz ext2, el núcleo lo marca (`main.rs:410`,
  `drivers/storage/vfs/mounts.rs:281-283`).

## Lo que se monta al arrancar

En orden, en `kmain`:

1. Se registran los ids de `/proc` y `/dev` (`main.rs:353`), y luego `/tmp` y `/dev/shm` como ramfs
   (`main.rs:354-355`).
2. Se registran los discos: los del bus IDE (ATA o ATAPI), los SATA de AHCI y cada namespace NVMe
   (`startup/storage.rs:32-71`).
3. Si el dispositivo 0 es un disco (IDE, SATA o NVMe), se intenta montar su FAT32 (`startup/storage.rs:83-116`).
4. **Raíz.** Si el cargador dejó la raíz de la ISO en RAM, se monta esa en `/`, con origen
   `/dev/ram0` (`startup/storage.rs:124-131`). Si no, se busca en cada disco IDE, SATA o NVMe la primera partición
   ext2 (`startup/storage.rs:149-215`). `find_partition_on` mira primero una GPT (tipo «Linux filesystem») y
   luego las cuatro entradas MBR de tipo `0x83`, y en los dos casos exige la magia de ext2
   (`fs/ext2/partition.rs:32-71`); en un disco de 4 KiB las cuentas de la tabla se multiplican por 8. El origen es el nodo de esa partición, el mismo de `/dev` (`/dev/sda3`, `startup/storage.rs:161-163`).
5. Con raíz de disco, la FAT de ese mismo disco queda en `/boot`, solo lectura (`startup/storage.rs:188-197`).
6. El núcleo no formatea nada para arrancar. Antes, sin FAT, formateaba el disco 0; se retiró en T-001
   (`startup/storage.rs:223-226`). Formatear es una orden explícita, `mkfs` (`console/terminal/commands/mod.rs:545`,
   `console/terminal/commands/disk/sectors.rs:303`), y crea una FAT32 (`drivers/storage/mkfs.rs:1-8`).

## ext2 en `/`

- **Formato.** ext2 estándar rev 1, el de `mke2fs -t ext2`: lo que escribe Portix debe pasar
  `e2fsck -fn` (`fs/ext2.rs:5-7`).
- **Montaje.** Rechaza bloques de más de 4 KiB, cualquier característica `incompat` salvo `filetype`
  (ext3 y ext4 no montan) y las `ro_compat` salvo `sparse_super` y `large_file`
  (`fs/ext2/mount.rs:46-53`). `mount(2)` puede pedir solo lectura, y entonces no escribe nada
  (`fs/ext2/mount.rs:32`); con `ro_compat` desconocidas monta de solo lectura en vez de fallar. Antes «no montado» que «corrompido» (`fs/ext2.rs:17-19`).
- **Tamaño de fichero.** 12 bloques directos más indirecto simple, doble y triple; más allá, `EFBIG`
  (`fs/ext2.rs:20-21`, `fs/ext2/inodes.rs:186`).
- **Caché de bloques.** Asociativa por conjuntos de 8 vías (`fs/ext2/cache.rs:7-28`). Es de 2 MiB
  (`fs/ext2/cache.rs:30`), salvo la de la raíz, que reserva entera al montar RAM/16, entre 2 y 64 MiB
  (`fs/ext2/cache.rs:32-39`). Hay además una caché ruta → inodo de 128 entradas que se vacía con cualquier
  cambio del árbol (`fs/ext2/cache.rs:41-54`).
- **Escritura diferida.** Cada operación se hace en un lote (`fs/ext2/block_io.rs:176-184`). Lo sucio se queda
  en memoria hasta 5 s desde el primer cambio, o hasta `fsync`, `sync`, `syncfs`, desmontar, apagar,
  E/S cruda al disco o 4 MiB de lote (`fs/ext2/cache.rs:103-114`). El plazo se ajusta en
  `/proc/sys/vm/dirty_expire_centisecs` (`fs/ext2/cache.rs:116-119`, `drivers/storage/procfs.rs:49`).
  `fsync` vuelca sin reescribir las copias de respaldo del superbloque (`fs/ext2/vfs_impl.rs:103-109`, `fs/ext2/mount.rs:133-139`). Si un volcado falla,
  se reintenta en el plazo siguiente (`fs/ext2/vfs_impl.rs:111-124`).
- **Lecturas.** Los bloques contiguos que faltan en caché se piden al disco en una sola orden de hasta
  64 KiB (`fs/ext2/cache.rs:92-96`); los volcados, en tramos de hasta 2 MiB (`fs/ext2/cache.rs:98-101`).
- **Generación.** Un contador global sube con cada bloque que cambia en cualquier ext2
  (`fs/ext2/cache.rs:282-285`).

## FAT32 en `/boot`

- La FAT de arranque contiene el cargador, el núcleo y el cargador UEFI. Se monta de solo lectura:
  toda escritura da `EROFS`, porque su contenido lo producen la imagen y el instalador
  (`fs/fat_adapter.rs:1-7`).
- Cada operación vuelve a leer el BPB de su dispositivo (`fs/fat_adapter.rs:9-12`) con el
  controlador FAT32 heredado (`drivers/storage/fat32.rs`).
- Solo se monta si la raíz salió de un disco y ese disco tiene la FAT: el 0 en el arranque de
  siempre, el NVMe si la raíz va en él (`startup/storage.rs:188-197`).
  Al arrancar desde la ISO no hay `/boot`.

## ramfs: `/tmp` y `/dev/shm`

- Una sola instancia sirve los dos puntos (`drivers/storage/vfs/access.rs:176-186`). Admite 512 ficheros
  (`drivers/storage/ramfs.rs:7`) con rutas de hasta 256 bytes (`drivers/storage/ramfs.rs:8`) y de
  4 MiB cada uno como máximo (`drivers/storage/ramfs.rs:10-11`).
- El adaptador traduce su API a `errno` exactos (`fs/ramfs_adapter.rs:1-4`). `sync` no hace
  nada: no hay disco detrás (`fs/ramfs_adapter.rs:215`).

## devfs y procfs

- **devfs.** Es todo `/dev` salvo `/dev/shm` (`drivers/storage/vfs/helpers.rs:11-13`). Los nombres son una
  lista fija (`drivers/storage/vfs/helpers.rs:17-27`), más los nodos de bloque `sdX`, `sdXN`, `srN` y `ramN`
  y los NVMe `nvme<c>n<n>` y `nvme<c>n<n>p<N>`
  (`drivers/storage/blocks.rs:1-28`), `pts/*` y `dri/card0`
  (`drivers/storage/vfs/helpers.rs:45-50`). No es un `FileSystem`: cada llamada lo resuelve por su
  cuenta.
- **procfs.** Es `/proc` (`drivers/storage/procfs.rs:23`). Se resuelve ruta a ruta en
  `resolve_proc_path` (`drivers/storage/procfs.rs:28`). Las entradas de almacenamiento:
  - `mounts` y `self/mountinfo`, de `vfs::mounts()`;
  - `diskstats`, con los contadores del registro (`drivers/storage/procfs.rs:106`,
    `drivers/storage/registry.rs:111`);
  - `sys/vm/dirty_expire_centisecs` y `sys/vm/drop_caches`. Este último descarta las cachés limpias
    (T-179, `drivers/storage/vfs/flush.rs:55-61`).
  - `self/motivo_montaje`: el motivo del último `mount` o `umount2` del proceso
    (`drivers/storage/procfs.rs:169`, `syscall/mount.rs:74`);
  - `nvme`: la telemetría del controlador NVMe, con sus namespaces y la traducción a 512 B
    (`drivers/storage/procfs/content.rs:376-377`).

## Dispositivos

- **Registro.** Tiene 8 huecos (`drivers/storage/registry.rs:6`). `register_device` envuelve cada
  disco en un contador de lecturas, escrituras y vaciados (`drivers/storage/registry.rs:59-94`).
  Toda la E/S de bloque pasa por un cerrojo único, `IO_LOCK`, porque con SMP dos CPU podían entrar
  a la vez en el mismo canal ATA (`drivers/storage/traits.rs:4-17`). El contrato `BlockDevice` está
  en `drivers/storage/traits.rs:19`.
- **ATA/IDE** (`drivers/storage/ata.rs`).
  - El bus se escanea una vez al arrancar y la información queda en memoria
    (`drivers/storage/ata.rs:13-22`, `drivers/storage/ata/bus.rs:133`).
  - El disco dice si tiene LBA48 en IDENTIFY (`drivers/storage/ata/bus.rs:190`); si no, se usa LBA28
    (`drivers/storage/ata/pio.rs:23-42`).
  - Las órdenes van por DMA con bus maestro cuando se puede (`drivers/storage/ata/dma.rs:185`), con
    PIO de reserva (`drivers/storage/ata/pio.rs:158-226`, `drivers/storage/ata/pio.rs:229`).
  - El búfer DMA llega a 2 MiB por orden (32 entradas PRD de 64 KiB) y baja a 512 KiB o a 64 KiB si
    no hay memoria contigua (`drivers/storage/ata/dma.rs:61-68`).
- **AHCI** (`drivers/storage/ahci.rs`). Hasta T-090 solo leía bien el puerto 0: los registros del
  puerto `p` están en `abar + 0x100 + 0x80·p` (`drivers/storage/ahci/controller.rs:49`). Opera el HBA de verdad: IDENTIFY, y lectura y escritura por
  DMA con READ/WRITE DMA EXT (`drivers/storage/ahci.rs:1-16`). Sus discos se registran como ATA
  (`drivers/storage/ahci.rs:337-354`), así que también pueden ser raíz (`startup/storage.rs:41-47`). Un ATAPI
  en un puerto SATA se detecta (`drivers/storage/ahci/controller.rs:315`) pero no se puede leer: AHCI no
  implementa ATAPI (`drivers/storage/ramdisk.rs:4-6`).
- **ATAPI en IDE** (`drivers/storage/atapi.rs`). Solo lectura: escribir da error
  (`drivers/storage/atapi.rs:188-191`).
- **Disco en RAM** (`drivers/storage/ramdisk.rs`). Es la raíz ext2 que el cargador deja en memoria al
  arrancar desde la ISO, con su formato `PXRDISK1` (`drivers/storage/ramdisk.rs:1-39`). Desde T-239
  los bloques van en trozos comprimidos con zstd: al registrarlo se comprueban las CRC de todos los
  frames (`drivers/storage/ramdisk.rs:238`) y cada trozo se descomprime la primera vez que se lee
  (`drivers/storage/zstd.rs`, decodificador propio, con las tablas en el montón para no desbordar
  la pila de núcleo del proceso: T-244; la pila tiene guarda desde T-251); ver [`BOOT.md`](BOOT.md). Se registra desde
  `PortixBootInfo` (`drivers/storage/ramdisk.rs:455`). Cada bloque escrito se copia también al disco
  de persistencia si hay uno (`drivers/storage/ramdisk.rs:410-444`).
- **NVMe** (`drivers/storage/nvme.rs`). Inicializa el controlador y sus colas al arrancar
  (`main.rs:319`, `drivers/storage/nvme.rs:393`) y busca sus namespaces activos, hasta 4
  (`drivers/storage/nvme/init.rs:238`). Desde T-209 cada uno es un disco del registro, `NvmeDisk`
  (`drivers/storage/nvme.rs:403`, `drivers/storage/nvme.rs:483`): `/dev/nvme<c>n<n>` y sus
  particiones, mayor 259 con menores fijos 16·i+p (Linux los da dinámicos). Puede llevar la raíz y
  montarse. El contrato es de sectores de 512; en un namespace de 4096 B el driver lee los bloques
  enteros y hace lectura, modificación y escritura en las escrituras parciales
  (`drivers/storage/nvme.rs:412`), contadas en `/proc/nvme`. Por eso una ext2 de 1 KiB sirve en un
  disco de 4 KiB, que Linux no monta. Las órdenes van por una sola cola de E/S, esperadas por
  sondeo (`drivers/storage/nvme/io.rs:48`, `drivers/storage/nvme/io.rs:71`); las interrupciones MSI-X
  y las colas por CPU son T-213.

## Persistencia, A/B e instalador

- **Persistencia** (`drivers/storage/persistence.rs:1-24`). Un disco preparado con
  `persistencia crear` guarda cada bloque cambiado de la raíz en RAM. Al arrancar desde la misma ISO,
  esos bloques se cargan encima antes de montar (`drivers/storage/persistence.rs:113`,
  `drivers/storage/ramdisk.rs:323`). El formato es de correspondencia directa, sin registro que
  compactar.
- **Esquema A/B** (`drivers/storage/ab_slot.rs:1-30`). El registro vive en los últimos 4 sectores del
  disco primario, con dos copias de la cabecera. `init_boot` cuenta el intento antes de montar
  (`startup/storage.rs:29`). En un disco sin la distribución de Portix no escribe nada
  (`drivers/storage/ab_slot.rs:276-285`).
- **Instalador** (`drivers/storage/installer.rs:1-18`, orden `install`,
  `console/terminal/commands/mod.rs:518`). Copia el área de arranque de `portix.img` tal cual. Después
  copia la raíz en uso, solo los bloques que marcan los mapas de bits
  (`drivers/storage/installer.rs:155`). No deja instalar sobre el disco de persistencia
  (`drivers/storage/installer.rs:103`).

## Llamadas

- `mount(2)` (`syscall/mount.rs:142`) exige root (T-161) y un tipo conocido; si no, da `ENODEV`
  (`syscall/mount.rs:172-187`). ramfs y tmpfs ignoran el origen; vfat sobre un dispositivo da
  `EINVAL` (T-212). Con `ext2` (o `ext4`) resuelve el origen, que puede ser una ruta, `UUID=…` o
  `LABEL=…` (`syscall/mount.rs:97`), y monta una ext2 sobre esa partición con `MS_RDONLY` o la
  solo lectura automática (`syscall/mount.rs:191`). Cada resultado deja su motivo para
  `/proc/self/motivo_montaje` y la serie (`syscall/mount.rs:57`). Si falla, no queda entrada.
- `umount2` (`syscall/mount.rs:234`) exige root, no desmonta `/` y, si un proceso tiene un fichero
  abierto o el directorio de trabajo dentro, da `EBUSY` con su PID (`process/fd.rs:131`).
- `sync`, `fsync` y `syncfs` están en `syscall/file_io.rs:214`, `syscall/file_io.rs:7` y
  `syscall/file_io.rs:338`; `statfs`, en `syscall/statfs.rs:124`.
