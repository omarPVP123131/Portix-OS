# T-158 · salida DESPUÉS del cambio

El mismo árbol que en [`antes.md`](antes.md), con el cambio del núcleo. `headless_runner.py --solo
http,posix` en QEMU sin KVM, 2026-11-28.
Resumen: TOTAL: 2506 | PASSED: 2504 | FAILED: 2. Los dos fallos (T-001 y L2b) son los de siempre con
`--solo`: comprobaciones del cierre que leen ficheros de secciones que no se ejecutan.

CI: **3144/3144/0** en la run 48956115888 (`daee773`).

## El cambio

Decisión del usuario del 2026-11-28: **una sola tabla** («tabla_unica»).

1. **`/proc` y `/dev` son montajes de la tabla.** Siguen sin un `SistemaDeFicheros` detrás (el
   núcleo los sirve por prefijo, y la ruta de `resolve_fs` no cambia), pero tienen id del mismo
   contador que los demás (`SIGUIENTE_ID_MONTAJE`, que nunca reutiliza un id), tipo (`proc`,
   `devtmpfs`), origen y opciones. `kmain` les da id antes del primer montaje
   (`vfs::registrar_montajes_del_nucleo`); si no lo ha hecho, lo hace la primera lectura.
2. **`vfs::montajes()` es la única fuente.** Devuelve id, padre, punto, tipo, origen, opciones y
   MAJ:MIN de cada montaje. De ahí salen `proc_mountinfo`, `proc_mounts` y `montajes_con_id`, que
   leen `statmount` y `listmount`. El padre es el montaje con el prefijo más largo y la raíz es su
   propio padre, como ya hacía `statmount` desde T-103.
3. **`statmount` toma el tipo de la tabla** (`magia_fs` del nombre), no del `SistemaDeFicheros` que
   sirve la ruta, porque `/proc` y `/dev` no tienen. `devtmpfs` da la magia de `tmpfs`
   (0x01021994, como Linux).

`/proc/mounts` escribe lo mismo que antes, línea a línea.

## Salida

```
[TEST 4946] statmount y listmount reales: 6 montajes como en /proc/mounts, una raiz de tipo ext2 y sus 4 hijos; paginacion y ENOENT
[TEST 4987] mountinfo y statmount/listmount cuentan los mismos 6 montajes con los mismos ids y padres, /proc y /dev incluidos
[TEST 4987]   mountinfo: 5 5 0:18 / / rw,relatime - ext2 /dev/sda rw
[TEST 4987]   mountinfo: 3 5 0:16 / /tmp rw,relatime - ramfs ramfs rw
[TEST 4987]   mountinfo: 4 2 0:17 / /dev/shm rw,relatime - ramfs ramfs rw
[TEST 4987]   mountinfo: 6 5 0:19 / /boot ro,relatime - vfat vfat ro
[TEST 4987]   mountinfo: 1 5 0:0 / /proc rw,nosuid,nodev,noexec,relatime - proc proc rw
[TEST 4987]   mountinfo: 2 5 0:5 / /dev rw,nosuid,relatime - devtmpfs devfs rw
[TEST 589] sys_statmount queried root mount attributes and filesystem type (id=5 tipo=0xef53)
[TEST 592] sys_listmount listed active system mount IDs (count=6)
```

| Prueba | Antes | Después |
|---|---|---|
| TEST 4946 | FAIL: `listmount` da 4 y `/proc/mounts` tiene 6 líneas | PASS: 6 y 6; la raíz tiene 4 hijos (`/dev/shm` cuelga de `/dev`) |
| TEST 4987 | FAIL `0x4d2`: ningún id de `mountinfo` (20…25) existe en `statmount`/`listmount` (1…4); `/dev/shm` cuelga de la raíz | PASS: los 6 ids y padres coinciden; `/proc` y `/dev` están |

## Lo que no prueba y lo que queda

- **El orden de los ids no es el de las rutas.** `/proc` y `/dev` tienen 1 y 2 porque se registran
  primero. `/tmp` y `/dev/shm` se montan antes que la raíz ext2, así que la raíz tiene el 5. Un id solo
  dice el orden de montaje, como en Linux.
- **`/dev/shm` sale antes que `/dev`**: las líneas van en el orden de la tabla (la raíz primero), no en
  el del árbol. `findmnt` monta el árbol con los padres, no con el orden.
- **Un montaje en tiempo de ejecución** (`mount(2)`, root) entra por `vfs::mount` y recibe id
  nuevo; ninguna prueba de esta entrega lo cruza con `mountinfo`. Lo hará la prueba de T-205, que
  monta y desmonta entre dos lecturas.
- **Hallazgo: `list_mounts()`** no es ninguna de las cuatro vistas de la ABI y no se toca aquí. La
  usa solo la autocomprobación del arranque (`system/autocomprobacion.rs`, «VFS: sistemas de
  archivos montados y accesibles»), y empieza con una línea inventada «/ fat32». Por eso la lista nunca
  está vacía y la comprobación pasa siempre, con raíz o sin ella. Es una tautología; queda para
  decidir con el usuario.
- **Generación de la tabla:** saber si cambió entre dos lecturas va a T-205 (RFC-0009, etapa E, P3).
