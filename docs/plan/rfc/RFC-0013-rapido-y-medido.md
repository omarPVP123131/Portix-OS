# RFC-0013 · Rápido y ligero, siempre medido

- **Estado:** Aprobada (revisada el 2026-12-07: la optimización va en la etapa D según RFC-0003, y las comparaciones con Linux solo valen con las mitigaciones activas según RFC-0007)
- **Etapa:** D
- **Depende de:** RFC-0003, RFC-0007
- **Tickets:** T-080 … T-082, T-084 … T-086, T-088 … T-090, T-204, T-212, T-213, T-235 … T-239
- **Sustituye / absorbe:** «Dirección» 1 de `ROADMAP.md`, §3 de `PENDIENTES.md`, `LINEA_BASE.md` (sigue como referencia)
- **Creada:** 2026-12-06 (commit `a5db771`) · **Última revisión:** 2026-12-07

## Resumen

Rápido y ligero, siempre medido frente a Debian y Alpine, con las mitigaciones activas. Se optimiza en la etapa D y solo lo que la línea base señala.

## Problema

Es una decisión anterior al plan maestro. Se incorporó sin cambiar su contenido, para que tenga una
sola fuente y un registro auditable. Origen: «Dirección» 1 de `ROADMAP.md`, §3 de `PENDIENTES.md`, `LINEA_BASE.md` (sigue como referencia).

## Decisión vigente

Portix debe estar entre los sistemas más rápidos y ligeros; toda afirmación se respalda con
mediciones reproducibles frente a Debian y Alpine en la misma máquina; solo se optimiza lo que la
línea base señala, con la cifra antes y después.

## Revisión (2026-12-07)

- RFC-0003 pone la optimización en la etapa D: los tickets de rendimiento están **en espera** hasta entonces.
- RFC-0007: las comparaciones con Linux solo valen con las mitigaciones activas, que además no se pueden apagar.

## Preguntas para el usuario

Ninguna abierta.

## Decisiones

- **Antes del plan** · aprobada en «Dirección» 1 de `ROADMAP.md`, §3 de `PENDIENTES.md`, `LINEA_BASE.md` (sigue como referencia).
- **2026-12-07** · incorporada al plan maestro sin cambios (commit `a5db771`).
- **2026-12-07** · revisada: la optimización va en la etapa D según RFC-0003, y las comparaciones con Linux solo valen con las mitigaciones activas según RFC-0007.
- **2026-12-12 · T-154, revisión de las retiradas →** páginas gigantes para procesos (THP y `MAP_HUGETLB`) es T-204, en la etapa D: hoy solo el mapa del núcleo usa páginas de 2 MB y 1 GB. Le cuelgan las `SIN-SUSTRATO` 4546 y 4547 de `test_posix`.
- **2026-12-12 · Hallazgo de T-193 → T-090 adelantado a la etapa 0.** `mount(2)` con tipo ext2, ext4
  o vfat devolvía 0 sin montar nada: ignora el dispositivo y deja una entrada vacía en la tabla. El
  usuario eligió montar de verdad el dispositivo pedido ya, en vez de un error honesto hasta la
  etapa D.
- **2026-12-14 · Diseño de T-090 (usuario: alternativa propia donde mejore a Linux).**
  - Nodos `/dev/sdX` y `/dev/sdXN` reales, del registro de discos y de sus tablas MBR/GPT. El
    origen puede ser `UUID=…` o `LABEL=…`: lo resuelve el núcleo. En Linux `mount(2)` solo acepta
    rutas y la etiqueta la resuelve mount(8) con libblkid; FreeBSD sí da nombres estables desde el
    núcleo (`/dev/gptid`).
  - El errno es el de Linux (`ENOENT`, `ENOTBLK`, `EINVAL`), y además el proceso lee el motivo de
    su último fallo en `/proc/self/motivo_montaje` (Linux lo deja en dmesg, que lee root).
  - `MS_RDONLY` real. Características `ro_compat` desconocidas montan de solo lectura sin pedirlo,
    con el motivo en `mountinfo` (Linux rechaza el montaje de escritura). El mismo volumen dos veces
    da `EBUSY`: dos instancias de ext2 sobre un disco lo corromperían. `umount2` ocupado da `EBUSY`
    y el motivo dice qué PID lo retiene (en Linux hace falta lsof).
  - Disco de prueba: el runner crea en cada pasada un disco en el puerto AHCI 1 con mke2fs (el
    `mkfs.ext2` de Portix solo escribe el superbloque).
  - vfat sobre un dispositivo: `EINVAL` honesto; montarlo de lectura y escritura es T-212.
- **2026-12-14 · T-090 hecho.** Lo anterior, tal cual, con TEST 5007 a 5011. Hallazgo al hacerlo:
  el driver AHCI calculaba los registros del puerto `p` en `abar + 0x100·(p+1)` (la especificación
  dice `abar + 0x100 + 0x80·p`) y no veía ningún disco SATA fuera del puerto 0; se arregla en
  T-090 por decisión del usuario.
- **2026-12-14 · Diseño de T-209 → T-213.** El NVMe se registra como disco con el camino de hoy:
  una cola de E/S y sondeo de la cola de completación. Las interrupciones MSI-X y una cola por CPU
  son optimización y van a T-213 (P3, etapa D), medidas contra el sondeo con la misma carga.
- **2026-12-15 · El tamaño de la ISO → T-235 … T-239, en la etapa 0** (pregunta del usuario: «¿por
  qué pesa tanto la ISO?»; decisión: «quiero todos los cambios»). La `portix.iso` de la
  2.2.0-alpha.2 mide 132 MB, medidos sobre la imagen construida:
  - `boot_cd.img` (BIOS), 57 MB: cargador, núcleo de 3,8 MB y la raíz (`PXRDISK1`) de 51 MB;
  - `efi.img` (UEFI), 74 MB: `BOOTX64.EFI`, el núcleo, la misma raíz otra vez y unos 16 MB de ceros;
  - la raíz: 16 MB de bibliotecas de Debian, 8 MB de `gconv`, 7 MB de `arranque.img` (la zona de
    arranque que copia `install`, con el núcleo tres veces; medido en T-238: 4,8 MB con datos de más) y 7 MB de `/bin`.

  La ISO no va comprimida: con `xz` queda en 22 MB. El margen de la FAT es T-235, la copia doble
  T-236, `gconv` T-237, `arranque.img` T-238 y la compresión T-239. Se adelantan a la etapa 0 como
  T-090: es tamaño que se descarga en cada preversión, no optimización de rendimiento.
- **2026-12-16 · La ISO comprimida se cae (T-244, informe del usuario).** Desde la alpha.14 (T-239)
  la ISO se cae al ejecutar programas. La CI solo la arrancaba hasta el PID 1, así que la medida de
  T-239 (tamaño y tiempo de arranque) no veía si la ISO funcionaba. T-244 busca la causa y T-245
  pone la suite rápida sobre la ISO en la CI. Evidencia en
  [`docs/evidencias/informe-iso/hallazgo.md`](../../evidencias/informe-iso/hallazgo.md).
  Causa: el decodificador zstd pedía 31 KiB de pila y la de un proceso mide 16 KiB. Un
  decodificador propio también se mide en pila, no solo en bytes y en tiempo:
  `scripts/stack_frames.py` lo hace en cada build. Con T-245 la CI pasa la suite rápida
  arrancando desde la ISO (trabajo `iso`) en cada push y cada etiqueta, y sin ella en verde no
  se publica: lo que se mida de la ISO se mide también funcionando.

## Criterio de aceptación

Se cumple cuando sus tickets (T-080 … T-082, T-084 … T-086, T-088 … T-090, T-204, T-212, T-213, T-235 … T-239) están en «Hecho», cada uno con su propio
criterio en [`TICKETS.md`](../TICKETS.md).

## Historial

| Commit | Cambio |
|---|---|
| `a5db771` | plan: plan maestro, 22 RFC, 95 tickets, auditoria de la documentacion y scripts/tablero.py (RFC-0001) |
| `037d2a1` | plan: decisiones 2026-11-28 (3): cerradas todas las de dirección; RFC-0023 cambio en caliente |
| `1fafa88` | plantilla v2 (T-141): ficha, resumen, registro de decisiones e historial; revisión actualizada tras las decisiones de la etapa C |
| `713c94c` | T-204 nuevo (revisión de las retiradas de T-154): páginas gigantes para procesos, con 4546 y 4547 de `test_posix` |
| `ece7ace` | T-235 hecho: la FAT de UEFI de la ISO mide sus ficheros más 1 MiB (el build se para fuera de 1 a 2 MiB libres); `portix.iso` de 132 098 048 a 117 417 984 bytes; arranca en los cuatro casos de `ci_arranque.py`; certificado 3178/3178/0 en la run 49727256002 |
| `a74c6dd` | T-237 hecho: `scripts/paquetes_base.py` deja los 8 conversores `gconv` del conjunto base de glibc (165 KB de 8 MB) y quita la configuración y la caché que nombraban los demás; `iconv` a UTF-16 y a ISO-8859-1 probado con una sonda dinámica, y el resto vuelve con `pkg deb-add libc6`; la raíz baja 7 902 002 bytes y `portix.iso` de 117 417 984 a 100 534 272; certificado 3183/3183/0 en la run 49738089116 |
| `adec8ca` | T-236 hecho: la raíz va una sola vez en `portix.iso`; stage2 lee `\PORTIX\ROOTFS.PXR` de dentro de `efi.img` por su posición en el CD (el build la escribe tras la marca `PXRCDREL` y se para con dos copias); `portix.iso` de 100 534 272 a 55 621 632 bytes; certificado 3183/3183/0 en la run 49740652417 |
| `4c4fbc2` | T-238 hecho: `install` compone la zona de arranque con piezas de la raíz (`arranque.img` con ceros donde va el núcleo, el núcleo una vez y `arranque.piezas`), comprobadas contra `portix.img` en el build; `ci_arranque.py` instala desde la ISO y arranca el disco en BIOS y UEFI; la raíz baja 4 784 128 bytes y `portix.iso` de 55 621 632 a 50 401 280; certificado 3183/3183/0 en la run 49744105068 |
| `5f87cfe` | T-239 hecho: la raíz de la ISO va comprimida (PXRDISK1 versión 2, zstd 19 en trozos de 256 KiB con CRC-32, elegido por medida frente a lz4 y lz4hc); el núcleo la descomprime con su propio decodificador al leer cada trozo; la FAT de la ISO pasa a FAT16 con los datos en sectores de CD; `portix.iso` de 50 401 280 a 22 104 064 bytes y el arranque de la ISO hasta PID 1 de 3,87 a 1,96 s (BIOS) y de 4,38 a 3,37 s (UEFI); certificado 3183/3183/0 en la run 49872581766 |

Las fechas las da `git log`; los documentos se identifican por commit (RFC-0001, T-055).
