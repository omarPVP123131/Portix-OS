# T-262 · Parte 1: `mem/`, `arch/` y `boot/` sin ficheros de más de 800 líneas

RFC-0026 §2, §3 y §5. Primera parte de T-262: se parten los seis ficheros de la zona que pasaban de
800 líneas, sin renombrar nada y sin cambiar lo que hace el código. Los nombres pasan al inglés en la
parte 2, con el mismo método que T-261 y T-076.

## Antes

Seis ficheros de la zona estaban congelados en `scripts/deuda_tamano.txt` (T-260):

| Fichero | Líneas |
|---|---|
| `kernel/src/mem/paging.rs` | 3 031 |
| `kernel/src/arch/isr_handlers.rs` | 2 137 |
| `boot/stage2.asm` | 2 069 |
| `kernel/src/arch/smp.rs` | 1 516 |
| `boot/efi/src/main.rs` | 1 248 |
| `kernel/src/arch/isr.asm` | 840 |

`paging.rs` juntaba las tablas de páginas, la TLB, la copia en escritura, las páginas perezosas, el
swap, los espacios de direcciones y el acceso a memoria de usuario. `isr_handlers.rs` juntaba la
pantalla de pánico, todas las excepciones, el #PF, las colas de teclado y ratón y los `memcpy` del
núcleo. En el cargador UEFI, `efi_main` era una sola función de 840 líneas.

## Cambio

### Rust del núcleo: un fichero por responsabilidad

Cada módulo pasa a ser `x.rs` más la carpeta `x/`. Los ficheros nuevos se declaran con `mod y;` y se
reexportan con un glob a la medida de lo más visible que tienen (`pub use y::*;` o `use y::*;`). Así,
las rutas `crate::mem::paging::…`, `crate::arch::isr_handlers::…` y `crate::arch::smp::…` siguen igual
y no cambia ninguna llamada de fuera. Los dos submódulos de `isr_handlers` que solo tienen manejadores
`#[no_mangle]` llamados desde `isr.asm` (`page_fault` y `faults`) no se reexportan: nadie los nombra
desde Rust.

| Fichero | Líneas | Qué tiene |
|---|---|---|
| `mem/paging.rs` | 188 | bits de las entradas, contadores, índices, NX, ventana física directa, `read_cr3`/`write_cr3` |
| `mem/paging/tlb.rs` | 161 | invalidación local, por página, en lote y en otras CPU |
| `mem/paging/tables.rs` | 460 | entradas, marcos de usuario, `map_page`, `unmap_page`, partir páginas grandes |
| `mem/paging/cow.rs` | 424 | cerrojos de PTE, `mprotect`, copia en escritura |
| `mem/paging/lazy.rs` | 724 | páginas perezosas y protegidas, guardas de pila, fallos espurios, copia en `fork` |
| `mem/paging/swap.rs` | 136 | swap y estadísticas de memoria virtual |
| `mem/paging/address_space.rs` | 485 | CR3 del núcleo, recorridos, tablas vacías, liberación del espacio |
| `mem/paging/user_access.rs` | 505 | volcado de tablas, acceso a memoria de usuario y de otros procesos |
| `arch/isr_handlers.rs` | 229 | `CrashFrame` y su captura, `dump_ring3_gp`, `vga_error` |
| `arch/isr_handlers/panic_screen.rs` | 420 | paleta y pantalla de pánico, `#[panic_handler]` |
| `arch/isr_handlers/exceptions.rs` | 378 | excepciones desde ring 3: señales, trampas de depuración, recuperación |
| `arch/isr_handlers/page_fault.rs` | 402 | `isr_page_fault` |
| `arch/isr_handlers/faults.rs` | 453 | #GP, doble fallo, división, BOUND, #UD y genérica |
| `arch/isr_handlers/mem_intrinsics.rs` | 111 | ERMS y `memset`, `memcpy`, `memmove`, `memcmp` (`#[no_mangle]`) |
| `arch/isr_handlers/input.rs` | 187 | colas de teclado y ratón, espera de stdin, IRQ 1 y 12 |
| `arch/smp.rs` | 373 | registros del LAPIC, estado de los núcleos, consultas, `cpu_count` |
| `arch/smp/acpi.rs` | 212 | RSDP y MADT |
| `arch/smp/ap.rs` | 122 | entrada de las CPU secundarias y tareas en ellas |
| `arch/smp/tlb.rs` | 235 | derribo de TLB entre CPU y pruebas de estrés (con el código `portix_tlb_fault_test`) |
| `arch/smp/ipi.rs` | 178 | interrupciones entre procesadores |
| `arch/smp/boot.rs` | 244 | trampolín y arranque de las CPU secundarias |
| `arch/smp/idle.rs` | 196 | vigilancia de las CPU secundarias, tic local, bucles ociosos |

El corte lo hace un guion con una lista de rangos de líneas del original, cada uno con su destino. El
corte retrocede sobre los comentarios y atributos pegados al primer ítem, así que la documentación
sigue a su ítem. `mem_intrinsics.rs` junta dos rangos de `isr_handlers.rs` (los cuatro `mem*` estaban
a los dos lados de las colas de entrada).

**Lo único que cambia en el texto del código Rust:**

- 43 definiciones privadas que ahora se usan desde otro fichero pasan a `pub(super)`, y también la
  estructura `GuardPte` (la devuelven `cerrojo_pte` y `try_cerrojo_pte`). La visibilidad no sale del
  módulo partido.
- `use core::sync::atomic::{AtomicU32, AtomicU64, Ordering};` estaba a mitad de `isr_handlers.rs`,
  delante de las colas de entrada. Sube con los demás `use` del principio. Es la misma línea, en otro
  sitio del mismo fichero.
- `mem_intrinsics.rs` no tiene ningún `unsafe` sin `// SAFETY:`. Por eso lleva
  `#![deny(clippy::undocumented_unsafe_blocks)]`, como pide `verificar_reglas.py` a los módulos sin
  deuda. Los demás ficheros nuevos de `isr_handlers/` y `smp/` heredan su deuda, y los de `paging/`
  heredan el `deny` de `paging.rs`. La deuda de `// SAFETY:` sigue en 652 entradas; con
  `--actualizar-deuda` solo cambia el `fichero:línea` orientativo de 63 de ellas.

### Ensamblador: `%include`, mismo binario

- `boot/stage2.asm` (718 líneas) trae tres trozos con `%include`:
  - `boot/stage2/hardware.inc` (426): modo protegido de 32 bits, lector ATA PIO, CPU, A20, VESA y PCI;
  - `boot/stage2/disk_load.inc` (562): carga desde CD, LBA y CHS, mensajes y errores;
  - `boot/stage2/long_mode.inc` (375): datos, GDT de 64 bits, modo largo y BootInfo.
- `kernel/src/arch/isr.asm` (575 líneas) trae `kernel/src/arch/isr_macros.inc` (269): las macros
  de captura del marco, registros, `swapgs` y stubs de excepción.

Los trozos son rangos seguidos del original, en el mismo orden, con dos líneas de cabecera en
comentario. `scripts/build.py` pasa `-i` a NASM con la carpeta del fuente (las tres llamadas). La
fecha de `isr.o` es la del más reciente de `isr.asm` e `isr_macros.inc`, para que cargo vuelva a
enlazar si cambia solo la macro.

### Cargador UEFI: `efi_main` en su fichero

- `boot/efi/src/main.rs` (412 líneas) se queda con los atributos del crate (`#![deny(warnings)]`), los
  tipos de UEFI, el puerto serie, las constantes de BootInfo y el `#[panic_handler]`.
- `boot/efi/src/loader.rs` (734) es `efi_main` tal cual. Es un módulo hijo y ve lo privado de
  `main.rs`, así que no cambia ninguna visibilidad.
- `boot/efi/src/diagnostics.rs` (123) es el bloque de diagnóstico del principio de `efi_main`: firma
  de los servicios de arranque, `GetNextMonotonicCount`, `Stall`, `LocateProtocol` y `OpenProtocol`
  por GUID y Block I/O. Era un bloque `unsafe { … }` que no lee ni escribe ninguna variable de
  `efi_main` salvo `bs` e `image`. Pasa entero a `probe_boot_services(bs, image)`, y `efi_main` lo
  llama en el mismo sitio.

### Herramientas y documentos

- `test_t033_tlb_reclamation` lee `paging`, `smp` e `isr_handlers` enteros con
  `rust_source.read_module`.
- `test_modulos_vivos` (T-151) busca que alguien nombre cada módulo desde fuera. `faults.rs` y
  `page_fault.rs` solo tienen manejadores `#[no_mangle]` que llama `isr.asm`, así que entran en su
  lista de módulos que se usan sin nombrarlos.
- `docs/ABI_SYSCALLS.md` y su plantilla en `generar_abi_doc.py` citan las líneas de `isr.asm` que
  llaman a los dos despachadores. Ya estaban desfasadas antes de esta parte (decían 577 y 623, y eran
  608 y 662). Ahora dicen 343 y 397.
- Citas `fichero:línea` de los documentos vigentes, que ahora apuntan a la función en su fichero
  nuevo: `docs/MEMORY.md` (4), RFC-0025 (1) y RFC-0006 (1). Todas estaban ya desfasadas; por ejemplo,
  `mem/paging.rs:972` caía en una llave de cierre y no en `handle_cow_fault`. Las dos de RFC-0024 citan la build de
  `c27f1b9`; dicen ahora «la línea 1202 de entonces» para que la comprobación de citas no las lea como
  vigentes.
- Deudas:
  - `deuda_tamano.txt`: 36 → 30 ficheros. Salen los seis de la zona.
  - `deuda_nombres.txt`: las entradas por fichero bajan de 10 250 a 10 115. Un nombre congelado sigue
    a su código y no se repite si ya estaba congelado en otro fichero. No desaparece ningún nombre del
    árbol.

## Prueba

- **El texto del código Rust es el mismo.** Se compararon las líneas con contenido de los tres
  módulos en HEAD con las de los ficheros nuevos, quitando lo que añade el corte (cabeceras,
  `use super::*;`, declaraciones, globs y `pub(super)`). No falta ni sobra ninguna línea.
- **El ensamblador da los mismos bytes.** `stage2.bin` (con `-DKERNEL_SECTORS=2400 -DKERNEL_LBA=68`)
  e `isr.o` son idénticos byte a byte a los de HEAD.
- **El cargador UEFI da el mismo código.** `BOOTX64.EFI` mide lo mismo (21 504 bytes). El
  desensamblado de `.text` solo difiere en 18 `lea` a `.rdata`. Esos `lea` apuntan a los mismos GUID,
  que el enlazador coloca en otro orden. `.rdata` cambia además en la ruta y las líneas de los
  `Location` de pánico (`src/main.rs` → `src/loader.rs`), que el `#[panic_handler]` del cargador no
  lee.
- **Las trazas no pueden cambiar:** los literales de cadena del núcleo y del cargador son los mismos,
  7 347 antes y 7 347 después.
- **Compilación y herramientas:**
  - `cargo check` del núcleo, normal y con `--cfg portix_tlb_fault_test`;
  - compilación del cargador UEFI;
  - `scripts/build.py`;
  - `code_order.py`, `verificar_reglas.py`, `clippy_safety.py` y `check_repo.py`.
- **Suite en QEMU:** `--trozo base` en local; la suite completa la certifica la CI del commit
  (`[suite completa]`).

## Resultado

- Ningún fichero de `kernel/src/mem/`, `kernel/src/arch/` ni `boot/` pasa de 800 líneas. El mayor es
  `boot/efi/src/loader.rs`, con 734; en el núcleo, `mem/paging/lazy.rs`, con 724.
- En local pasan:
  - `cargo check`, normal y con `--cfg portix_tlb_fault_test`;
  - la compilación del cargador UEFI y `build.py`;
  - `verificar_reglas.py` y `clippy_safety.py`;
  - `check_repo.py` (886 pruebas de anfitrión; nombres: 10 115 entradas en 411 ficheros; tamaño: 30
    ficheros).
- `--trozo base` da **187/187/0**.
- Suite completa en la CI: **3293/3293/0**, run 50577089955, `a5c427b`, con todos los jobs en verde al primer
  intento.
- Los nombres en español de la zona pasan al inglés en la parte 2.
