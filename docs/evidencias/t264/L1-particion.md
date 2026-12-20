# T-264 · Parte 1: `fs/ext2.rs` partido en módulos

RFC-0026 §2, §3 y §5. Primera parte de T-264: se parte `kernel/src/fs/ext2.rs`, el único fichero de
la zona (`fs/`, `elf.rs`, `ipc.rs` y `lkm/`) que pasaba de 800 líneas. No se renombra nada ni cambia
lo que hace el código. Los nombres pasan al inglés en la parte 2, con el mismo método que T-261,
T-076, T-262 y T-263.

## Antes

| Fichero | Líneas |
|---|---|
| `kernel/src/fs/ext2.rs` | 2 507 |
| `kernel/src/elf.rs` | 627 |
| `kernel/src/ipc.rs` | 524 |
| `kernel/src/lkm/mod.rs` | 497 |
| `kernel/src/fs/ramfs_adaptador.rs` | 275 |
| `kernel/src/fs/mod.rs` | 183 |
| `kernel/src/lkm/ksyms.rs` | 169 |
| `kernel/src/fs/fat_adaptador.rs` | 168 |

`ext2.rs` estaba congelado en `scripts/deuda_tamano.txt` (T-260). Casi la mitad era un único
`impl Ext2` de 1 222 líneas (676-1897), con la E/S de bloques, el montaje, los inodos, el mapeo de
bloques, los directorios y las rutas.

## Cambio

### Un fichero por responsabilidad

`ext2.rs` pasa a ser `ext2.rs` más la carpeta `ext2/`, como en T-262 y T-263. Los ficheros nuevos se
declaran con `mod y;`. `cache` y `partition` se reexportan con `pub use y::*;`, y `read` con
`use read::*;`, porque solo tiene cosas privadas del módulo. Así, las rutas `crate::fs::ext2::…`
siguen igual (`ext2::perfil`, `ext2::VOLCADO_PLAZO`, `ext2::hallar_particion_en`…), y no cambia
ninguna llamada de fuera.

El `impl Ext2` grande se reparte en cuatro ficheros, cada uno con su propio `impl Ext2 { … }`. Rust
deja repartir los métodos de un tipo entre varios bloques `impl` del mismo crate, y un submódulo ve lo
privado de su padre. El `impl Ext2 {` original y su `}` desaparecen, porque ya no envuelven nada. Se
quedan los comentarios de sección (`// ─── Montaje ───`…) que separaban los trozos. Cada uno abre su
fichero.

| Fichero | Líneas | Qué tiene |
|---|---|---|
| `fs/ext2.rs` | 308 | cabecera, constantes del formato, `Rechazo`, `Inodo`, entradas de directorio, `struct Ext2` y su `Drop` |
| `fs/ext2/cache.rs` | 322 | caché de bloques asociativa, caché de rutas, tramos, plazo del volcado diferido, contadores y `perfil` |
| `fs/ext2/partition.rs` | 71 | descubrimiento de la partición ext2 (GPT y MBR) |
| `fs/ext2/block_io.rs` | 373 | E/S de bajo nivel: leer y escribir bloques, tramos y lotes de escrituras |
| `fs/ext2/mount.rs` | 178 | montaje, superbloque y volcado de superbloque y descriptores |
| `fs/ext2/inodes.rs` | 340 | descriptores de grupo, inodos, bloques y traducción de bloques lógicos a físicos |
| `fs/ext2/dirs.rs` | 372 | entradas de directorio, búsqueda, enlaces simbólicos y resolución de rutas |
| `fs/ext2/ops.rs` | 268 | operaciones que modifican el volumen dentro de un lote |
| `fs/ext2/vfs_impl.rs` | 244 | `impl SistemaDeFicheros for Ext2` |
| `fs/ext2/read.rs` | 122 | lectura con la caché de indirectos y el reparto de `/proc/perfil_disco` |

El corte lo hace un guion con una lista de líneas del original, cada una con su destino. Cuando no se
pide un corte exacto, el corte retrocede sobre los comentarios y atributos pegados al primer ítem, así
que la documentación sigue a su ítem. El `use crate::drivers::storage::ata::profile::…` que estaba a
media altura (línea 555) se queda en `ext2.rs`, junto a `struct Ext2`, para que lo vean todos los
submódulos.

**Lo único que cambia en el texto del código Rust:**

- 89 definiciones privadas que ahora se usan desde otro fichero pasan a `pub(super)`: 77 funciones
  (casi todas métodos de `Ext2`; cinco de ellas llevan `#[inline]` delante), 3 constantes,
  3 estructuras y 6 campos. Las estructuras son las que aparecen en la firma de algo que ya es
  `pub(super)` o que se usan desde otro fichero (`CacheBloques`, `PathCache` y `CacheInd`). Los
  campos son los tres de `CacheInd`, que llena `read.rs` y usa `inodes.rs`, y `ranuras`, `aciertos`
  y `fallos` de `CacheBloques`, que leen `block_io.rs` y `read.rs`. La visibilidad no sale de `fs::ext2`.
- Ningún trozo baja de nivel con un `super::` dentro, así que no hay `super::` → `super::super::`.
- Los ocho submódulos sin ningún `unsafe` en la deuda llevan
  `#![deny(clippy::undocumented_unsafe_blocks)]`, como pide `verificar_reglas.py` a los módulos sin
  deuda. `cache.rs` hereda las dos entradas de la deuda de `// SAFETY:` que tenía `ext2.rs` (los
  `from_raw_parts` de la caché grande). Siguen con la misma huella; solo cambia el `fichero:línea`
  orientativo. La deuda sigue en 652.

### Herramientas y documentos

- `test_modulos_vivos` (T-151) busca que alguien nombre cada módulo desde fuera. Los cuatro
  submódulos que solo tienen métodos o el `impl` del rasgo (`ext2/{block_io,dirs,inodes,vfs_impl}`)
  entran en su lista de módulos que se usan sin nombrarlos.
- Ninguna prueba de anfitrión lee `ext2.rs`.
- `docs/STORAGE.md` tenía 24 citas `fichero:línea` de `fs/ext2.rs`. 21 apuntan ahora a su fichero
  nuevo y 3 se quedan en `ext2.rs` (cabecera). Cada línea se localiza por alineación con el original.
  Una de ellas, `fs/ext2.rs:2158` («Lo implementan ext2»), caía en la línea vacía de antes del `impl`
  y apunta ahora al `impl SistemaDeFicheros for Ext2` (`fs/ext2/vfs_impl.rs:10`).
- Deudas:
  - `deuda_tamano.txt`: 21 → 20 ficheros. Sale `fs/ext2.rs`.
  - `deuda_nombres.txt`: las entradas por fichero suben de 8 363 a 8 401, en 339 ficheros. Un nombre
    congelado sigue a su código: los nombres de `ext2.rs` que ahora se usan en varios submódulos
    cuentan una vez en cada uno. Por la misma regla, `procfs/content.rs`, `procfs/reports.rs` y
    `syscall/file_io.rs`, que leen contadores de `ext2` (`BYTES_SUCIOS`, `perfil::…`,
    `anotar_fsync`), tienen ahora entrada propia. Los nombres congelados distintos siguen siendo
    4 536: ni aparece ni desaparece ninguno. La parte 2 los traduce.

## Prueba

- **El texto del código Rust es el mismo.** Se compararon las líneas con contenido de HEAD con las
  del módulo y sus submódulos, quitando lo que añade el corte: cabeceras, `use super::*;`,
  declaraciones, globs, `pub(super)`, el `#![deny]` y las líneas `impl Ext2 {` / `}` que envuelven los
  trozos (menos el par original, que se quita). No falta ni sobra ninguna línea: 2 363 antes, las
  mismas después.
- **Las trazas no pueden cambiar:** los literales de cadena del núcleo son los mismos, 7 347 antes y
  7 347 después.
- **Compilación y herramientas:**
  - `cargo check` del núcleo, normal y con `--cfg portix_tlb_fault_test`;
  - `scripts/build.py`;
  - `test_modulos_vivos`;
  - `code_order.py`, `verificar_reglas.py` y `check_repo.py`.
- **Suite en QEMU:** `--trozo base` en local; la suite completa la certifica la CI del commit
  (`[suite completa]`).

## Resultado

- Ningún fichero de la zona pasa de 800 líneas. El mayor de los partidos es `fs/ext2/block_io.rs`,
  con 373; en toda la zona, `elf.rs`, con 627, que no se tocó.
- En local pasan `cargo check` (normal y tlb), `build.py`, `test_modulos_vivos`, `code_order.py`,
  `verificar_reglas.py` y `check_repo.py`.
- `clippy_safety.py` y `--trozo base` en local (187/187/0).
- Suite completa en la CI: **3293/3293/0**, run 50602511618, `48f4c3d` (el árbol de `ecff0d9` más la fila de T-275). La run 50599613325 de `ecff0d9` dio 3292/3293: en el trozo ecosistema, «T-025 E3c: el AP 1 arranco >= 1 proceso y volvio a su bucle ocioso >= 1 vez» con `arrancados=1 vueltas_ocioso=0`. El contador solo sube en `ap_go_idle`, que este commit no toca; el hallazgo queda en T-275.
- Los nombres en español de la zona pasan al inglés en la parte 2.
