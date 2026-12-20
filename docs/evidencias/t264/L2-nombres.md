# T-264 · Parte 2: los nombres de `fs/`, `elf.rs`, `ipc.rs` y `lkm/` en inglés

RFC-0026 §2 y §4. Segunda y última parte de T-264: los nombres del código de `kernel/src/fs/`,
`kernel/src/elf.rs`, `kernel/src/ipc.rs` y `kernel/src/lkm/` pasan al inglés según el
[glosario](../../GLOSARIO_CODIGO.md). Los comentarios, las trazas y los textos siguen en español. La
parte 1 ([L1-particion.md](L1-particion.md)) partió `fs/ext2.rs` en módulos sin renombrar nada. El
método es el de T-263 ([L2-nombres.md](../t263/L2-nombres.md)).

## Antes

- La zona tenía 560 entradas en `scripts/deuda_nombres.txt`, en 16 ficheros, con 343 nombres
  distintos. Por ejemplo `SistemaDeFicheros`, `Metadatos`, `metadatos_sin_seguir`, `CacheBloques`,
  `FuenteElf`, `entregar_avisos` o `esta_cargado`.
- Dos ficheros tenían nombre en español: `fs/ramfs_adaptador.rs` y `fs/fat_adaptador.rs`.
- La deuda de nombres tenía 8 401 entradas en total, en 339 ficheros.

## Cambio

**Qué se renombra.** Se clasificó cada nombre según dónde se define y dónde se usa:

| Grupo | Nombres | Qué se hace |
|---|---|---|
| Definidos en la zona (función, tipo, constante, estático, campo, variante, módulo, método del rasgo) y locales sin ambigüedad | 343 | Se renombran en la zona y en cada sitio de fuera que los nombra |
| Locales, parámetros y campos de nombre general que también existen fuera (`ruta`, `tipo`, `datos`, `nombre`, `modo`, `tam`…) | 64 | En la zona, siempre; fuera, solo donde rustc señala un campo o método de un tipo de la zona |
| Definidos fuera de la zona: `huella_imagen` y `register_for_pid_con_huella` (de `system/symbols.rs`) | 2 | No se tocan: son de otra zona |

El rasgo `SistemaDeFicheros` pasa a `FileSystem` y sus métodos toman el nombre de la llamada POSIX que
implementan: `metadatos` → `metadata`, `metadatos_sin_seguir` → `symlink_metadata`, `crear_directorio` →
`mkdir`, `eliminar` → `unlink`, `listar` → `read_dir`, `enlace_simbolico` → `symlink`, `leer_enlace` →
`readlink`, `cambiar_modo` → `chmod`, `cambiar_propietario` → `chown`, `fijar_tiempos` → `set_times`.

Algunos pares:

| Antes | Después |
|---|---|
| `SistemaDeFicheros`, `Metadatos`, `EntradaDir`, `Resultado`, `InformeVerificacion` | `FileSystem`, `Metadata`, `DirEntry`, `FsResult`, `VerifyReport` |
| `montado_en`, `fijar_montaje`, `volcar_vencido`, `pendiente_de_volcar` | `mount_point`, `set_mount_point`, `flush_due`, `flush_pending` |
| `ext2::perfil`, `LECT_CICLOS`, `VOLCADO_PLAZO`, `CacheBloques`, `Inodo`, `RAIZ` | `ext2::profile`, `READ_CALL_CYCLES`, `FLUSH_DEADLINE`, `BlockCache`, `Inode`, `ROOT_INO` |
| `modificar_bloque`, `recorrer_dir`, `anadir_entrada`, `en_lote`, `con_respaldos` | `modify_block`, `walk_dir`, `add_entry`, `in_batch`, `with_backups` |
| `FatSoloLectura`, `hallar_particion_en`, `metadatos_concurrentes` | `FatReadOnly`, `find_partition_on`, `concurrent_metadata` |
| `elf::imagenes`, `FuenteElf::{Memoria, Propia, Fichero, Compartida}`, `Entrada` | `elf::images`, `ElfSource::{Memory, Owned, File, Shared}`, `CacheEntry` |
| `cargar_interprete`, `crear_proceso_desde_fuente`, `load_segments_fuente` | `load_interpreter`, `create_process_from_source`, `load_segments_source` |
| `ipc::entregar_avisos`, `AVISOS_PENDIENTES`, `RUTAS_IRQ`, `PENDIENTES` | `ipc::deliver_notifications`, `NOTIFICATIONS_PENDING`, `IRQ_ROUTES`, `PENDING_IRQS` |
| `lkm::esta_cargado`, `cabecera_valida`, `ULTIMO_RET_INIT` | `lkm::is_loaded`, `valid_header`, `LAST_INIT_RET` |

La traducción sigue el glosario: `volcar` a disco es `flush`; el `aviso` de una IRQ a un proceso es
`notification`; las copias de `respaldo` del superbloque son `backup`; `acierto`/`fallo` de caché son
`hit`/`miss`. El glosario gana 20 filas (`metadatos`, `propietario`, `simbólico`, `enlazar`, `eliminar`,
`truncar`, `renombrar`, `partición`, `intérprete`, `sucio`, `ranura`…) y precisa las de `aviso`,
`fallo` y `respaldo`.

`renombrar.py --comprobar` avisó de dos posibles choques en `elf.rs`: `ruta` → `path` en `abrir` y
`abrir_directo`, donde `path` ya era el parámetro. No lo son: `ruta` era solo el campo de `Entrada` y de
`FuenteElf::Fichero`, y el campo y el parámetro pueden llamarse igual (`CacheEntry { path:
String::from(path), … }`).

**Ficheros:** `fs/ramfs_adaptador.rs` → `fs/ramfs_adapter.rs` y `fs/fat_adaptador.rs` →
`fs/fat_adapter.rs` (con `git mv`), con su `mod` en `fs/mod.rs`, la entrada de
`scripts/test_modulos_vivos.py` y las rutas que los citan en `docs/STORAGE.md`.

**Cómo se renombra:**

- **Dentro de la zona** se cambia cada ficha de código por su nombre nuevo (2 676). Las posiciones las da
  `code_order.strip_rust`, que deja en blanco los comentarios y los literales.
- **Fuera de la zona** no se reemplaza en todo el árbol. Se compila el núcleo y cada error «no se
  encuentra `x`» se arregla en su fila y columna: 31 ficheros (`syscall/*`, `drivers/storage/vfs/*`,
  `drivers/storage/procfs/*`, `console/terminal/*`, `process/*`, `system/*`, `main.rs`…). A mano: los
  `use crate::fs::ext2::perfil as …` de `procfs/reports.rs` y `syscall/open.rs`, la llamada
  `FileSystem::verificar` de `vfs/flush.rs`, el constructor `FatReadOnly::new` de `main.rs` y los
  constructores `BlockCache::new` e `Inode::new`.
- **`RamFs` tiene métodos propios con el mismo nombre que los del rasgo** (`link`, `rename`, `chmod`,
  `chown`). En el adaptador, `self.link(…)` habría pasado a resolverse al método del rasgo, que es el
  que se está implementando: una recursión sin fin. Esas cuatro llamadas se escriben `RamFs::link(self,
  …)`, como ya se hacía con `RamFs::set_times` desde T-263.
- **Comentarios.** 99 citas entre comillas invertidas de un nombre renombrado apuntan al nombre nuevo,
  también fuera de la zona (por ejemplo `SistemaDeFicheros` en `syscall/*` y `vfs/*`), y 21 citas de
  parámetros y campos de la zona (`tam` → `size`, `existente` → `existing`…). Las siete líneas de
  `console/terminal/commands/` que decían «el contrato SistemaDeFicheros» sin comillas también cambian,
  igual que el comentario de `test_posix` que lo citaba.
  No se tocan las órdenes de la consola (`persistencia crear N`, `install N confirmar`), la cabecera de
  `/proc/self/mountinfo`, el formato de la traza `fsync <t0> <ciclos> <vaciado>` ni los homónimos de
  otras zonas (`limpiar` en `mem/frame_alloc.rs`, `plazo` en `syscall/futex.rs`). En
  `docs/STORAGE.md` 14 líneas pasan al nombre nuevo y en `docs/LINEA_BASE.md` una (`block_cache`). Los
  documentos históricos, el CHANGELOG ya publicado y las evidencias no se tocan.

**Pruebas del anfitrión:** `test_t033_tlb_reclamation` busca en `syscall/exec.rs` la llamada a
`crate::elf::load_segments_source` (antes `load_segments_fuente`). `test_modulos_vivos` permite
`fs/ramfs_adapter.rs` sin referencia por nombre (se usa por el rasgo).

**Deudas:**

- `deuda_nombres.txt`: 8 401 → 7 789 entradas (`--actualizar-deuda`), en 318 ficheros. Bajan las de la
  zona y las de los ficheros de fuera que nombraban sus funciones.
- En la zona quedan 3 entradas: `huella_imagen` y `register_for_pid_con_huella` en `elf.rs`, que se
  definen en `system/symbols.rs` y se renombran con su zona (T-266), y `xC0DE` en `ipc.rs`, que no es un nombre sino la cola del literal
  `0xC0DE` tal como la corta el comprobador.
- `deuda_safety.txt` sigue con 652 entradas. Las 6 de bloques `unsafe` con nombres renombrados cambian
  de huella; se emparejaron por orden los bloques de cada fichero en HEAD y en el árbol (renombrar no
  añade ni quita bloques) y `verificar_reglas` pasa: ningún bloque nuevo.
- `deuda_tamano.txt` sigue con 20 ficheros. En la zona ninguno pasa de 800 líneas (el mayor,
  `elf.rs`, tiene 627).

## Prueba

- **Literales:** los 7 347 literales de cadena de `kernel/src` y `boot/efi/src` son iguales que en
  la parte 1. Las trazas (también `[VFS] montaje generico (SistemaDeFicheros)`), las claves de `/proc`
  (`ext2_ciclos_volcado`, `lect_ciclos`…) y las órdenes no cambian.
- **Compilación y comprobaciones:**
  - `cargo check` del núcleo (`#![deny(warnings)]`) sin avisos, también la variante desechable
    (`--cfg portix_tlb_fault_test`), y `scripts/build.py --no-run` completo.
  - `clippy_safety.py`, `verificar_reglas.py`, `code_order.py`, `test_modulos_vivos.py` y
    `check_repo.py` en verde.
- **Suite en QEMU:** `--trozo base` en local da 187/187/0. La suite completa la certifica la CI de este
  commit.

## Resultado

- La parte 1 quedó certificada con la suite completa en la CI: **3293/3293/0**, run 50602511618,
  `48f4c3d` (el código de `ecff0d9`).
- Suite completa en la CI: **3293/3293/0**, run 50603545421, `6d34def`, con todos los jobs al primer intento.
- La deuda de nombres baja de 8 401 a 7 789 entradas; en la zona solo quedan dos nombres de
  `system/symbols.rs` y `xC0DE`. T-264 queda hecho.
