# T-073 — Descriptor → fichero abierto → inodo: la identidad no se re-resuelve

## Aceptación (TICKETS.md)

- TEST 5033: tras `rename`, el descriptor sigue leyendo el inodo original; un fichero nuevo creado
  en la ruta vieja es invisible por el fd abierto; `dup` comparte la posición y `F_SETFL(O_APPEND)`
  en el duplicado hace apendar al original; `fstat` da el inodo (ext2 `/var/tmp` y ramfs `/tmp`).
- Regresión completa de la suite: CI `[full suite]` **cert 3325/3325/0** (run `51694677551`,
  commit `db058f9`) — el cómputo sube de 3306 a 3325 (TEST 5033 + los 18 de `ioperm`/`iopl` que
  ahora se ejecutan, ver abajo).
- Evidencia en `docs/evidencias/t073/` (este fichero y `destino_ioperm.md`).

## 1. El modelo (RFC-0008, propuesta 2)

La identidad (montaje + inodo) se resuelve **una sola vez** al `open` y vive en la descripción del
fichero abierto, no en el camino por ruta:

- `kernel/src/fs/open_file.rs` (nuevo): `OFDS: Spinlock<BTreeMap<u32, OpenFile>>` con
  `OpenFile { mount_id, ino, flags }`, **clave = ofd** (compartida por `dup`/`fork`, que es lo que
  pide POSIX: posición y estado del descriptor son de la descripción, no del nombre).
  - `identify(ofd, flags, mount_id, ino)`: registrado por `sys_open` justo tras crear la
    descripción (si `meta` falla en el caso `O_CREAT`, segunda resolución); ignora `ofd == 0`/
    `ino == 0` (sin identidad = camino por ruta: devfs, procfs, pipes, sockets).
  - `identity(ofd)` → `Option<(mount_id, ino)>`; `status_flags`/`set_status_flags`
    (`O_APPEND_SHARED = 0x0400`, `O_NONBLOCK_SHARED = 0x0800`); `release(ofd)`.
- `sys_open` (open.rs): registra la identidad con `vfs::mount_id_of(path)` + el inodo de los
  metadatos. `memfd` **sin** identify (memory.rs): degradación por-ruta, sin cambios.
- `sys_read` (read.rs): tamaño por `metadata_by_mount_id` (fallback: `info.size` → ruta); lectura
  por `read_by_mount_id`; `None` → `read_from` (camino por ruta, red de seguridad si el montaje
  cambió debajo).
- `sys_write_ramfs` (read.rs): `O_APPEND` se lee de `status_flags(ofd)` (compartido por
  dup/fork); tamaño y escritura por identidad (`write_by_mount_id`, trozos directos a memoria de
  usuario, sin búfer intermedio).
- `fstat` (stat.rs): metadatos primero por `metadata_by_mount_id`, luego el resto como antes.
- `sys_lseek` (fd.rs): talla por identidad (`size_ino`); `F_SETFL` actualiza `info.flags` y el
  estado del ofd (`set_status_flags`).
- `file_locks.rs`: al cerrar la última referencia del ofd (`last_ref`), `open_file::release(ofd)`
  dentro del cerrojo de POSITIONS (el mapa OFDS tiene su propio cerrojo).

## 2. Caminos por inodo en ext2, ramfs y VFS

- `trait FileSystem` (`fs/mod.rs`): `read_by_ino`/`write_by_ino`/`metadata_by_ino` con
  implementación por defecto `None` (el llamante cae al camino por ruta).
- ext2: `read_ino` (defensa `links_count > 0 && mode != 0` → `ENOENT`, inodos huérfanos),
  `write_ino` (batch del T-170, `EROFS` si solo lectura), `metadata_ino`; wrappers de
  `vfs_impl.rs` mantienen la instrumentación de profiling (READS/READ_CYCLES).
- ramfs (`ramfs_adapter.rs`): `find_ino` por posición estable del fichero (`f.ino`, decisión
  T-170); `read_ino` (`EISDIR`, offset≥len→0), `write_ino` (overflow y `RAMFS_MAX_FILE` →
  `ENOSPC`, `try_reserve_exact`, mtime/ctime) y `metadata_ino`; delegan los tres al trait.
- VFS (`vfs/access.rs`): `mount_id_of(path)`, `idx_of_mount_id`, `read_by_mount_id` (cerrojo
  compartido), `metadata_by_mount_id` y `write_by_mount_id` (cerrojo exclusivo). Todos
  `Option`: `None` = caer al camino por ruta.
- **Caducidad**: si la ruta deja de resolver (`unlink`/`rename`), el camino por ruta recalcula:
  ext2 por inodo con nlink 0/mode 0 → `ENOENT`; los helpers del VFS devuelven `None` → fallback.

## 3. inotify por la escritura por inodo (regresión detectada en la validación)

La primera pasada de la sección POSIX dejó TEST 2813 FAIL: `masks=[100, 0, 200]` — faltaba
`IN_MODIFY` porque `write_ino` de ramfs no notificaba a inotify (la escritura ya no pasa por el
camino por ruta, que era quien notificaba). Arreglo: `write_ino` notifica
`crate::process::IN_MODIFY` con el nombre completo (viaja en el propio nodo `RamFile`, la
identidad no lo pierde); `inotify_notify` sale enseguida si no hay watchers. Tras el arreglo,
TEST 2813 PASS en todas las pasadas.

## 4. Los 18 `NO-SUBSTRATE (T-139)` de `ioperm`/`iopl` pasan a contar

Al cerrar T-139 (Hecho), `scripts/check_no_substrate.py` exigía convertir sus 18 pruebas
(TEST 736-740, 1122, 1456-1460, 1759-1765): el sustrato que prometía el reparto de
T-154 («concesión de puertos ioperm/iopl») llegó como concesión **nativa** `GRANT_DEVICE`, no
como el ABI Linux `ioperm`/`iopl` (números 268/269, caen al fallback `-ENOSYS`). Las 18 cuentan
ahora verificando el `-ENOSYS` honesto (patrón T-105: si el stub vuelve a fingir éxito, fallan);
sus patrones viejos del runner (texto de éxito fingido de la etapa 2a) se sustituyeron por el
texto nuevo, sin cambiar las etiquetas. Destino fila a fila:
[`destino_ioperm.md`](destino_ioperm.md). Recuentos: certificado 3306 → 3325; fuera del cómputo
574 → 556 `NO-SUBSTRATE` (`docs/PENDING_TESTS_TEST_POSIX.md` actualizado).

## 5. Validación local (QEMU, secciones `POSIX Conformance` con `--only`)

| Pasada | Resultado | Nota |
|---|---|---|
| 1 | sección equivocada (`T1 y T-001`) | artefactos de `--only` sin siembra; raíz ext2 LIMPIA y e2fsck 0 |
| 2 | 2551: 2547/4 | TEST 5033 **PASS**; TEST 2813 FAIL (IN_MODIFY, regresión mía) |
| 3 | 2551: 2548/3 | TEST 2813 PASS tras la notificación; sólo los 3 artefactos ambientales |
| 4 | 2587: 2566/21 | los 18 convertidos fallan: sus patrones viejos del runner seguían en las listas |
| 5 | 2568: 2565/3 | patrones sustituidos; faltaba restaurar «Full POSIX Test Suite Overall» |
| 6 | **2569: 2566/3** | exacto: 2551 + 18; los 3 FAIL son los artefactos ambientales de `--only` (TEST 4913, debugfs T-001, L2b sin índice HTTPS) |

Artefactos ambientales conocidos de `--only` (sin siembra, no certifican): TEST 4913 `/boot`
FAT32, T-001 `debugfs` de TIND/uid/gid/FIFO y L2b paquetes del índice HTTPS.

## 6. Gates

`py_compile` OK; `check_rules` PASS (deuda de seguridad congelada en 647; el módulo nuevo
`open_file.rs` lleva `#![deny(clippy::undocumented_unsafe_blocks)]`); `unittest` 937 OK
(skipped 28); `merge_chunks --coverage` PASS (36 secciones en 6 trozos); `check_no_substrate`
sin incidencias; `code_order` sin identificadores en español nuevos (6 renombrados).

## 7. Certificación (tres runs)

- **Run 1** (`51687401717`, `7dafb00`): falló `code_order` (5 identificadores en español en el
  TEST 5033 nuevo: `limpiar`, `rutas`, `dato`, `nuevo`, `viejos` — renombrados a
  `cleanup`/`paths`/`data`/`fd2`/`oldfl`), TEST 4913 en `ecosystem` y T-112 (Ayuda) en
  `languages`.
- **TEST 4913 era una regresión mía, no flaky.** La línea del invitado lo dijo todo:
  `fdw=6 w=-5` — `open(O_WRONLY)` sobre la FAT32 de `/boot` abre (siempre hizo) y el `write`
  devolvía **EIO en vez de EROFS**. Causa: para un fd con identidad sobre un montaje sin
  `write_by_ino` (FAT32), `write_by_mount_id` da `None` y mi rama lo convertía en `Err(0)`,
  que el despacho de `write` traduce a `-EIO` «sin errno». Arreglo (`db058f9`): `None` cae al
  camino por ruta (errno exacto del fs); lo mismo para la talla de `O_APPEND` en `tam_ident`
  (daba 0 sobre FAT). T-112 se verificó a mano con `--chunk languages` en local (3/3 PASS; sus
  7 FAILs locales son artefactos del sandbox, sin rustc del anfitrión).
- **Run 2** (`51694677551`, `db058f9`): Certificación **3325/3325/0** con los 6 trozos, ISO,
  sin-base y fuzzer en verde; T-112 y TEST 4913 PASS. El único check en rojo fue
  «Comprobaciones del repositorio»: `check_state` exigía coherencia con `docs/estado.json`,
  un fichero que el commit de docs de T-139 dejó fuera del repo y mi `7dafb00` publicó por
  accidente con un total viejo (3305, `fa0bde6`). Actualizado a la certificación actual
  (3325/3325/0, run 51694677551) y las citas viejas de `TICKETS.md`, `RFC-0005`, `readme.md`
  y `CHANGELOG.md` puestas en la forma «... en la run N» de T-229 (el resultado de esa run no
  envejece).
- Run 3 (docs, el de este fichero): repite la suite completa con el estado documental en orden.
