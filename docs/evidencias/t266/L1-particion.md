# T-266 · Parte 1: los cinco ficheros grandes de la zona partidos en módulos

RFC-0026 §2, §3 y §5. Primera parte de T-266. La zona es `kernel/src/console/`, `ui/`, `graphics/`,
`system/`, `time/`, `util/` y `main.rs`, y en esta parte se parten sus cinco ficheros de más de 800
líneas. No se renombra nada ni cambia lo que hace el código. Los nombres pasan al inglés en la parte 2,
con el mismo método que en T-261 … T-265.

## Antes

| Fichero | Líneas |
|---|---|
| `kernel/src/console/terminal/commands/disk.rs` | 2 049 |
| `kernel/src/graphics/driver/framebuffer.rs` | 1 085 |
| `kernel/src/system/devsuite.rs` | 1 055 |
| `kernel/src/console/terminal/editor.rs` | 991 |
| `kernel/src/main.rs` | 902 |

Los cinco estaban congelados en `scripts/deuda_tamano.txt` (T-260).

- `disk.rs` juntaba las 17 órdenes de disco del terminal del núcleo.
- `framebuffer.rs` juntaba el `Framebuffer`, sus primitivas y la `Console` de texto.
- `devsuite.rs` juntaba el trazador, la cobertura de Linux, el profiler, los informes de `/proc` y las
  escrituras de control.
- `editor.rs` juntaba el estado del editor y su dibujo.
- En `main.rs`, `rust_main` era una sola función de 640 líneas, con el arranque del mando PS/2, el
  montaje de los discos y el bucle principal.

## Cambio

### Un fichero por responsabilidad

Cada fichero partido pasa a ser el módulo más una carpeta, como en T-262 … T-265. Los ficheros
nuevos se declaran con `mod y;` y se reexportan con `pub use y::*;`. Por eso las rutas de fuera
siguen igual (`commands::disk::cmd_ls`, `framebuffer::Console`, `devsuite::get_tracer_report`,
`editor::draw_editor_tab` …) y no cambia ninguna llamada.

`framebuffer/draw.rs` solo tiene métodos de `Framebuffer`, así que no lleva reexporte: un submódulo ve
lo privado de su padre, también los campos del tipo.

| Fichero | Líneas | Qué tiene |
|---|---|---|
| `commands/disk.rs` | 318 | cabecera, caché del volumen FAT32, montaje y rutas |
| `commands/disk/browse.rs` | 328 | `ls`, `pwd`, `cd` y `tree` |
| `commands/disk/read_write.rs` | 392 | `cat`, `touch`, `write` y `mkdir` |
| `commands/disk/modify.rs` | 414 | `rm`, `stat`, `mv` y `edit` |
| `commands/disk/devices.rs` | 325 | `diskpart` y `diskinfo`, con FAT32 y GPT |
| `commands/disk/sectors.rs` | 325 | `diskread`, `diskedit`, `diskwrite` y `mkfs` |
| `framebuffer.rs` | 648 | `Color`, `DirtyRegion`, `Layout`, `FbMode` y el `Framebuffer` con su volcado |
| `framebuffer/draw.rs` | 247 | rectángulos, degradados, líneas, círculos, desplazamiento, sprites y cursor |
| `framebuffer/console.rs` | 209 | `Console` |
| `system/devsuite.rs` | 380 | trazador, cobertura de Linux e informe de la suite |
| `system/devsuite/profiler.rs` | 208 | profiler por proceso |
| `system/devsuite/reports.rs` | 283 | nombres de syscalls e informes de `/proc/syscalls`, `/proc/profiler` y `/proc/dbg` |
| `system/devsuite/control.rs` | 213 | escrituras de control e informe de mapas |
| `terminal/editor.rs` | 634 | estado y teclas del editor, modos hexadecimal y texto |
| `terminal/editor/render.rs` | 366 | dibujo hexadecimal, de texto y barra de estado |
| `main.rs` | 635 | entrada en ensamblador, CPU, `rust_main` y bucle principal |
| `startup/ps2.rs` | 62 | `startup::ps2::start`: vacía el FIFO del 8042 y configura el mando y el teclado |
| `startup/storage.rs` | 229 | `startup::storage::mount_disks`: registra los discos, monta la FAT y la raíz ext2 y arranca la red |

**Los cuatro primeros ficheros los parte un guion.** Le da una lista de líneas del original, cada una
con su destino. Cuando no se pide un corte exacto, el corte retrocede sobre los comentarios pegados al
primer ítem, así que la documentación sigue a su ítem.

**`main.rs` se parte a mano.**

- Los dos tramos de `rust_main` se copian sin cambios a dos funciones nuevas de `kernel/src/startup/`.
  Son el bloque del mando PS/2 y el bloque que monta los discos con la variable `mount_ok`, que solo
  usaba ese bloque.
- `rust_main` las llama en el mismo sitio.
- `ata_bus_boot` pasa por valor, como antes pasaba a `let bus = ata_bus_boot;`.
- El bloque PS/2 lleva ahora su `// SAFETY:`, porque `startup/` es un módulo sin deuda y clippy lo
  vigila. La deuda de `// SAFETY:` baja de 650 a 649.

**Lo único que cambia en el texto del código Rust:**

- las cabeceras `//!` y los `use super::*;`;
- los `mod` y `pub use` de los submódulos;
- el `#![deny(clippy::undocumented_unsafe_blocks)]` de los siete submódulos sin deuda;
- la envoltura `impl Framebuffer { … }` de `draw.rs`;
- en `main.rs`, las dos llamadas nuevas y los `use` que pasan a `startup/storage.rs`.
- seis nombres locales en español que, al cambiar de fichero, ya no podían seguir en la deuda de
  nombres (la deuda es por fichero y solo baja). Se adelantan de la parte 2: `tipo_s` → `kind_s`,
  `tipo_str` → `kind_str`, `par_len` → `parent_len`, `write_at_transparente` → `write_at_transparent`
  (sin llamadas), `peso` → `weight`, y `controller: controlador` → `controller`.

**Otros cambios:**

- `scripts/test_modulos_vivos.py` acepta `framebuffer/draw.rs`, que solo tiene métodos.
- `scripts/test_sonda_t023.py` lee `devsuite` con sus submódulos.
- Las citas de `docs/STORAGE.md` apuntan a `startup/storage.rs` y a `disk/sectors.rs`. Varias ya
  estaban desfasadas.

## Prueba

- Las líneas de Rust son las mismas que en `HEAD`, salvo lo de arriba. Lo comprueba un guion que
  compara los cuatro ficheros partidos con sus submódulos, y `main.rs` con `startup/`.
- Los 7 410 literales de cadena del núcleo no cambian, así que las trazas tampoco.
- Compila el núcleo, también la variante desechable (`portix_tlb_fault_test`), y la build completa.
- Pasan `test_modulos_vivos`, `code_order`, `verificar_reglas`, `clippy_safety` y `check_repo.py`.
- Ningún fichero de la zona pasa de 800 líneas. El mayor es `commands/mod.rs`, con 723; de los
  partidos, `disk/modify.rs`, con 414.
- La deuda de tamaño baja de 13 a 8 ficheros.
- Suite completa en la CI: **3305/3305/0**, run 50719948357, `4ddda97`, con todos los jobs al primer intento.
