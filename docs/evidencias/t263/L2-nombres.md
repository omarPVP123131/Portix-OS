# T-263 · Parte 2: los nombres de `drivers/` en inglés

RFC-0026 §2 y §4. Segunda y última parte de T-263: los nombres del código de `kernel/src/drivers/`
pasan al inglés según el [glosario](../../GLOSARIO_CODIGO.md). Los comentarios, las trazas y los textos
siguen en español. La parte 1 ([L1-particion.md](L1-particion.md)) partió los ficheros grandes sin
renombrar nada. El método es el de T-262 ([L2-nombres.md](../t262/L2-nombres.md)).

## Antes

- La zona tenía 703 entradas en `scripts/deuda_nombres.txt`, en 47 ficheros, con 521 nombres
  distintos. Por ejemplo `tomar_vfs`, `volcar_si_vencido`, `montajes_con_id`, `AhciPuerto`,
  `NvmeDisco`, `transferencia_bulk` o `kmsg_guardar`.
- Tres ficheros tenían nombre en español: `storage/bloques.rs`, `storage/instalador.rs` y
  `storage/persistencia.rs`.
- La deuda de nombres tenía 9 201 entradas en total, en 386 ficheros.

## Cambio

**Qué se renombra.** Se clasificó cada nombre según dónde se define y dónde se usa (658 nombres; el que
falta en la tabla es `perfil`, que es a la vez un módulo de `ata` y uno de `fs::ext2`):

| Grupo | Nombres | Qué se hace |
|---|---|---|
| Definidos en la zona (función, tipo, constante, estático, campo, variante, módulo) y locales sin ambigüedad | 508: 109 que también se usan fuera y 399 solo de la zona | Se renombran en la zona y en cada sitio de fuera que los nombra |
| Locales, parámetros y campos con un nombre general que también existe fuera (`ruta`, `estado`, `tipo`, `origen`, `nombre`, `datos`, `cadena`…) | 83, 6 de ellos definidos fuera pero también locales aquí (`ahora`, `plazo`, `celda`…) | En la zona, nunca tras `.` o `::` ni delante de `::`; los campos y métodos de la zona que se usan así los señala el compilador |
| Definidos fuera de la zona: el rasgo `SistemaDeFicheros` y sus métodos, `Metadatos`, los contadores de `fs::ext2::perfil`, los de la IRQ0 y las ventanas, `ipc::informe`, `crate::util`, `TcpState::FinWait1`… | 66 | No se tocan: son de otras zonas (T-264 y siguientes) |

En algunos sitios el nombre general no decía lo que era o ya estaba en uso. Ahí se usa otro nombre solo
en ese fichero:

- `nuevo` → `new` en los constructores (`AtaDeadline`, `AbState`, `RamDisk`), → `is_new` en
  `persistence.rs` y → `new_wp` en `hda.rs` (el puntero de escritura nuevo del RIRB);
- `marca` y `paso` del CPUID en `procfs` → `brand` y `stepping`;
- `entrada` de `construir_cbw` → `is_in` (el sentido de la transferencia);
- el módulo `perfil` de `ata` → `profile`; el de `fs::ext2` no se toca.

`renombrar.py --comprobar` avisó de siete posibles choques. Ninguno lo es: `vacio` → `empty` se llama
siempre con su tipo delante (`XhciPort::empty`), y `serie` → `serial` es un campo, que no choca con el
módulo `serial::`.

Algunos pares:

| Antes | Después |
|---|---|
| `vfs::tomar_vfs`, `tomar_vfs_lectura`, `VfsLectura` | `vfs::acquire_vfs`, `acquire_vfs_read`, `VfsRead` |
| `volcar_si_vencido`, `volcado_pendiente`, `anunciar_volcado` | `flush_if_due`, `flush_pending`, `announce_flush` |
| `montajes`, `montajes_con_id`, `MontajeDispositivo`, `montar_dispositivo` | `mounts`, `mounts_with_id`, `DeviceMount`, `mount_device` |
| `bloques::Nodo`, `nodos`, `volumen_ext2`, `uuid_texto` | `blocks::Node`, `nodes`, `ext2_volume`, `uuid_text` |
| `AhciPuerto`, `AhciDisco`, `discos_sata`, `acopiar_texto_ata` | `AhciPort`, `AhciDisk`, `sata_disks`, `copy_ata_text` |
| `NvmeDisco`, `enumerar_espacios`, `NVME_MAX_ESPACIOS` | `NvmeDisk`, `enumerate_namespaces`, `NVME_MAX_NAMESPACES` |
| `transferencia_bulk`, `transferencia_control`, `XhciPuerto` | `bulk_transfer`, `control_transfer`, `XhciPort` |
| `kmsg_guardar`, `kmsg_copia`, `kmsg_estado` | `kmsg_store`, `kmsg_copy`, `kmsg_state` |
| `instalador::orden_install_con`, `RUTA_ARRANQUE` | `installer::cmd_install_with`, `BOOT_IMAGE_PATH` |
| `persistencia::orden_persistencia`, `cargar_en_arranque` | `persistence::cmd_persistence`, `load_at_boot` |
| `ResultadoSilicio`, `Tarjeta::Ninguna`, `Cesion` | `SiliconResult`, `Card::Absent`, `Yielder` |

La traducción sigue el glosario: `volcar` a disco es `flush` y `vaciar` una cola es `drain`; `tomar` un
cerrojo es `acquire`; el `espacio` de NVMe es `namespace`; `mayor`/`menor` de un nodo son
`major`/`minor`. El glosario gana 21 filas con los términos nuevos (`volcar`, `vencido`, `sincronizar`,
`sondeo`, `tarjeta`, `verbo`, `persistencia`, `instalador`…).

**Ficheros:** `storage/bloques.rs` → `storage/blocks.rs`, `storage/instalador.rs` →
`storage/installer.rs` y `storage/persistencia.rs` → `storage/persistence.rs` (con `git mv`), con su
`mod` en `storage/mod.rs`, la cabecera de cada uno y las rutas que los citan en `build.py`,
`boot_zone.py`, `test_t238_boot_zone.py`, `docs/BOOT.md` y `docs/STORAGE.md`.

**Cómo se renombra:**

- **Dentro de la zona** se cambia cada ficha de código por su nombre nuevo (3 240). Las posiciones las da
  `code_order.strip_rust`, que deja en blanco los comentarios y los literales.
- **Fuera de la zona** no se reemplaza en todo el árbol. Se compila el núcleo y cada error «no se
  encuentra `x`» se arregla en su fila y columna: 76 ficheros (`syscall/*`, `process/*`, `system/*`,
  `net/*`, `fs/*`, `main.rs`…). Los campos y métodos de nombre general (`DeviceMount::origen`,
  `Mount::tipo`, `Node::ruta`) se arreglan igual, por el nombre que cita el mensaje de rustc. A mano: los
  `use` de `storage::bloques`, el patrón `DriveType::Nvme { controlador, espacio }` de `main.rs` y
  `RamFs::fijar_tiempos` de `ramfs_adaptador.rs`. Esa llamada habría pasado a resolverse al método del
  rasgo, que tiene otra firma, así que pasa a `RamFs::set_times`.
- **Se deshacen los cambios que nombraban cosas de otras zonas,** como el `use crate::fs::ext2::perfil`
  de `procfs`.
- **Comentarios.** 59 citas entre comillas invertidas de un nombre renombrado apuntan al nombre nuevo,
  también fuera de la zona: por ejemplo `TABLA` en `mem/` y `syscall/file_locks.rs`, que ya se
  llamaba `TABLE`. No se tocan las órdenes de la consola (`persistencia crear N`), la clave de
  `/proc` `exec_ciclos_<fase>`, ni las citas de nombres de otras zonas. En `docs/STORAGE.md` diez
  citas pasan al nombre nuevo. Los documentos históricos, el CHANGELOG ya publicado y las evidencias
  no se tocan.

**Pruebas del anfitrión:** `test_t238_boot_zone` lee `installer.rs` y busca la constante
`BOOT_IMAGE_PATH`; `test_serie_sin_binarios` busca `write_bytes_text`. `test_sonda_t023` cuenta las
trazas de una sola escritura por `serial::line(` (antes `serial::linea`), y `test_trazas_una_linea`
lo nombra así en su mensaje. Sin ese cambio la primera contaba 38 emisores en vez de 39 y fallaba.

**Deudas:**

- `deuda_nombres.txt`: 9 201 → 8 363 entradas (`--actualizar-deuda`), en 326 ficheros. Bajan las de la
  zona y las de los ficheros de fuera que nombraban sus funciones.
- En la zona queda 1 entrada, `x10DE` en `bus/pci.rs`. No es un nombre: es la cola del literal
  `0x10DE` (el fabricante NVIDIA) tal como la corta el comprobador.
- `deuda_safety.txt` sigue con 652 entradas. Su huella es el texto del bloque `unsafe`, así que las 30
  de bloques con nombres renombrados cambian de huella. Se emparejaron por orden los bloques de cada
  fichero en HEAD y en el árbol (renombrar no añade ni quita bloques) y `verificar_reglas` pasa: ningún
  bloque nuevo.
- `deuda_tamano.txt` sigue con 21 ficheros. En la zona ninguno pasa de 800 líneas (el mayor,
  `serial.rs`, tiene 796).

## Prueba

- **Literales:** los 7 347 literales de cadena de `kernel/src` y `boot/efi/src` son iguales que en
  `b203235`. Las trazas, las rutas de `/proc` y las órdenes no cambian.
- **Compilación y comprobaciones:**
  - `cargo check` del núcleo (`#![deny(warnings)]`) sin avisos, también la variante desechable
    (`--cfg portix_tlb_fault_test`), y `scripts/build.py --no-run` completo.
  - `check_repo.py`, `verificar_reglas.py`, `code_order.py` y las pruebas unitarias del anfitrión
    en verde.
- **Suite en QEMU:** `--trozo base` en local da 187/187/0. La suite completa la certifica la CI de este
  commit.

## Resultado

- La parte 1 quedó certificada con la suite completa en la CI: **3293/3293/0**, run 50588518386,
  `cc31c1c`.
- Suite completa en la CI: **3293/3293/0**, run 50593479943, `653b038`, con todos los jobs en verde al primer
  intento.
- La deuda de nombres baja de 9 201 a 8 363 entradas; en `drivers/` solo queda `x10DE`. T-263 queda
  hecho.
