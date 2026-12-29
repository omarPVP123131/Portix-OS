# Portix OS — Gestión de memoria

> **Estado:** vigente · **Depende de:** [RFC-0006](plan/rfc/RFC-0006-sin-paradas.md), [RFC-0008](plan/rfc/RFC-0008-objetos-y-concurrencia.md) · **Revisado:** `c60afd4`

Describe cómo está hecha la memoria hoy. Lo que se va a cambiar y por qué lo deciden RFC-0006
(copias de usuario que no paran el núcleo, montón falible) y RFC-0008 (objetos, cerrojo por VMA y
reclamación propia). Las cifras y constantes salen del código de `c27f1b9`.

## 1. Mapa físico

El cargador (BIOS o UEFI) entrega el mapa de memoria en `PortixBootInfo.memory_map`
(`kernel/src/bootinfo.rs:147`). Cada región lleva `base`, `length`, `kind`, `owner`,
`reclaim_policy`, `cache_attributes`, `firmware_type` y `attributes`. Los tipos (`kind`) son
`MEM_USABLE_MAPPED` (1) y `MEM_USABLE_UNMAPPED` (2), utilizables, y del 3 al 16 lo que no se
entrega: reservada, ACPI, MMIO, framebuffer, imagen y pila del núcleo, tablas de páginas, código,
datos, pila y montículo del cargador, servicios del firmware y memoria defectuosa.

El cargador UEFI traduce los tipos de UEFI así (`boot/efi/src/loader.rs:578`):

| Tipo UEFI | Tipo Portix |
|---|---|
| 1, 3, 4, 7 (código del cargador, servicios de arranque, memoria convencional) | utilizable |
| 2 (datos del cargador: núcleo, bootinfo, tablas, raíz en RAM) | `MEM_LOADER_DATA` |
| 9 (ACPI reclamable) | `MEM_ACPI_RECLAIM` |
| 10 (ACPI NVS) | `MEM_ACPI_NVS` |
| 11, 12 (E/S mapeada) | `MEM_MMIO` |
| el resto (servicios en ejecución, inutilizable, persistente…) | `MEM_RESERVED` |

El `stage2` de BIOS escribe las entradas E820 directamente en este formato.

| Rango físico | Qué es | Constante |
|---|---|---|
| `0x0`–`0x200000` | IVT, BDA, `stage2`, tablas de arranque, trampolín SMP | `ZONAS_IDENTIDAD_RESERVADAS` |
| desde `0x200000` | imagen del núcleo | `KERNEL_PHYS_BASE` |
| `0xE00000` (14 MiB; si está ocupada, otro bloque bajo 16 MiB) | `PortixBootInfo` | — |
| `0x1000000`–`0x5000000` (64 MiB) | montículo del núcleo | `HEAP_PHYS_START`, `HEAP_SIZE` |
| `0x5000000`–`0x5300000` (3 MiB) | back buffer del escritorio | `BACKBUF_PHYS`, `BACKBUF_LEN` |
| `0x6000000` | raíz en RAM al arrancar desde la ISO (`PXRDISK1`) | ver [`BOOT.md`](BOOT.md) |
| `0x5300000`–1 GiB, solo lo utilizable | marcos de 4 KiB para procesos (§4) | `MARCOS_LIMITE` |
| `0xC0000000`–4 GiB | BAR de PCI, framebuffer, APIC, ACPI | `ZONAS_IDENTIDAD_RESERVADAS` |

## 2. Paginación y mitad superior

- Cuatro niveles (PML4, PDPT, PD, PT) y páginas de 4 KiB; el mapa del núcleo usa páginas de 2 MiB.
- `_start` mapea el primer GiB físico en `KERNEL_VMA_OFFSET = 0xFFFFFFFF80000000` (`PML4[511]`)
  y salta allí antes de entrar en Rust (ver [`ARCHITECTURE.md`](ARCHITECTURE.md) §3). Todo puntero
  del núcleo es de la mitad superior; quien necesita la dirección física usa
  `paging::virt_to_phys`, y para leer un marco, `phys_to_virt`.
- Cada proceso tiene su espacio de direcciones (su CR3); los hilos lo comparten.
  `rango_usuario_permitido()` (`mem/paging.rs:165`) impide conceder a un proceso las zonas de la
  tabla de arriba o la mitad del núcleo.
- Bits de las entradas: los de x86 (`PRESENT`, `WRITABLE`, `USER`, `NX`…) y los de software
  `COW_FLAG` (9), `DEMAND_PAGING_FLAG` (10), `SWAP_FLAG` (11), `COMPARTIDA_FLAG` (56) y
  `COW_READ_ONLY` (57), y `KERNEL_STACK_GUARD_FLAG` (58) en la PTE no presente de la guarda de
  una pila de núcleo (§3). `NX` solo se escribe si `EFER.NXE` está activo. Hoy no hay SMEP, SMAP ni
  ASLR: los añade la etapa C (RFC-0007).
- **Copia al escribir:** tras `fork`, las páginas se comparten de solo lectura con `COW_FLAG`.
  `handle_cow_fault` (`mem/paging/cow.rs:302`) copia la página, o la hace escribible sin copiar si el
  proceso es el único dueño.
- **Páginas perezosas:** `mmap` reserva sin asignar y el primer acceso materializa la página. Los
  `mmap` privados de un fichero se rellenan en ese momento con su trozo del fichero
  (`mem/vmas.rs`), sin copiar el fichero entero.
- **Intercambio:** existe el camino de vuelta (`swap_page_in`, llamado desde el fallo de página),
  pero nada desaloja páginas: `swap_page_out` no tiene llamadas.
- **TLB:** los cambios de entradas se agrupan en un lote que termina en `fin_lote_tlb`
  (`mem/paging/tlb.rs:72`), que invalida en las demás CPU por IPI. Los marcos se liberan después de
  `fin_lote_tlb`, nunca antes.

## 3. Montículo del núcleo (`mem/allocator.rs`)

- Asignador *buddy* sobre los 64 MiB del montículo, a los que se accede por su alias alto.
- Bloques de 16 B (`MIN_ORDER` 4) a 4 MiB (`MAX_ORDER` 22), con listas libres por orden y un mapa de
  bits (`FREE_MAP`). Al liberar se fusiona con el compañero mientras esté libre.
- Es el `#[global_allocator]` del núcleo: sirve tablas de páginas, pilas del núcleo y estructuras
  internas.
- **Pilas de núcleo de los procesos (T-251, `process/kernel_stack.rs`):** bloques de 32 KiB
  alineados a 32 KiB. La página más baja es una guarda: su PTE de las tablas compartidas de la
  mitad superior queda no presente con `KERNEL_STACK_GUARD_FLAG` (partiendo la página de 2 MiB
  del mapa directo, con shootdown de TLB), y quedan 28 KiB utilizables. Un desbordamiento toca la
  guarda: el `#PF` no puede apilar su marco y la CPU da `#DF`, que corre en su pila IST1; los dos
  manejadores reconocen la guarda y escriben `[STACK-OVERFLOW]` con CR2, RSP y RIP antes de
  parar, sin haber pisado nada. El objetivo del núcleo lleva `stack-probes` en línea, así que un
  marco de más de 4 KiB baja de página en página y no puede saltarse la guarda. Hasta 16 bloques
  liberados se guardan con la guarda puesta para no pagar un shootdown en cada `fork`.
  `build.py` mide con `scripts/stack_frames.py` las entradas de las llamadas al sistema
  (15 KiB), los fallos `#PF`/`#GP` (13 KiB) y una llamada al sistema con un `#PF` encima, contra
  los 28 KiB.
- `AllocStats`: contadores atómicos (asignaciones, liberaciones, fallos, bloques libres por orden)
  que el escritorio lee sin cerrojo.
- Con `debug_assertions`, cada asignación y liberación deja una traza por la serie.
- Hoy, si el montículo se agota, el núcleo se para; RFC-0006 lo cambia por `ENOMEM` en el camino de
  las syscalls (T-062).

## 4. Marcos de usuario (`mem/frame_alloc.rs`, `mem/frames.rs`)

- La memoria de los procesos (imagen ELF, pila, `brk`, `mmap`, copias COW) sale de un asignador de
  marcos de 4 KiB independiente del montículo. Cubre la RAM utilizable que declara el firmware entre
  el fin del back buffer y 1 GiB, menos lo que ocupan los módulos del cargador.
- Mapa de bits estático (un bit a 1 = marco libre) bajo un cerrojo de giro, con una caché de marcos
  por CPU que se rellena por lotes. `asignar` devuelve el marco a cero; `asignar_contiguos` sirve la
  pila de usuario.
- Si no hay mapa del firmware o se agotan los marcos, el llamador cae al montículo y se cuenta
  (`RESPALDO_HEAP`); la suite exige que sea 0.
- Cuenta de referencias para la copia al escribir: un contador atómico de 2 bytes por marco para los
  marcos de este asignador, y una tabla hash para los que vinieron del montículo. El marco vuelve al
  asignador cuando la cuenta llega a 0.
- `mem/shared_pages.rs`: páginas compartidas de `memfd` con `MAP_SHARED` (Wayland, `wl_shm`). Cada
  mapeo tiene una referencia y la caché otra.

## 5. Dónde se comprueba

- `test_posix` y `headless_runner.py`: fork y COW, `mmap`/`munmap` con varias CPU, la prueba 4910
  (procesos en el rango del antiguo montículo) y `RESPALDO_HEAP = 0`.
- `/proc/meminfo` y la pestaña Memoria del Monitor leen `marcos::estadisticas()`.
- Todo `unsafe` de `mem/` lleva su `// SAFETY:` y el módulo está en
  `#![deny(clippy::undocumented_unsafe_blocks)]` (T-224, `scripts/clippy_safety.py`). Las tablas
  de páginas se leen entrada a entrada con `read_entry` (volátil), nunca como `&[u64]`: el fallo
  de página rápido las cambia sin el cerrojo grande.
