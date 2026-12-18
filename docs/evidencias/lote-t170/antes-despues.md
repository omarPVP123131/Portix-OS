# T-170, T-177, T-206 y T-208: antes y después

Cuatro tickets de la limpieza de la etapa 0 resueltos juntos (decisión del usuario del
2026-12-16: varios a la vez si se resuelven rápido, sin perder calidad). Cada uno tiene su
prueba nueva en `test_posix` (TEST 5019 a 5022), que corre como root, antes de que el
proceso pase a uid 1001.

## Cómo se midió

- **Antes:** el núcleo y `pkg` de `051539d` con las pruebas nuevas
  (`git stash push -- kernel userland/bin/pkg`), `--solo posix`: 2540/2526/14.
- **Después:** el árbol del commit, `--solo posix`: 2540/2537/3 en la primera pasada. Las
  tres que fallaban:
  - La TEST 5019, por la parte del enlace simbólico (ver «Hallazgo»).
  - Las dos del `debugfs` del anfitrión, «T-001 TIND/FIFO» y «L2b almacén». Fallan también
    en el «antes»: miran ficheros que escriben secciones que `--solo posix` omite.
- **Suite completa** con el árbol del commit: 3243/3243/0.

## Lo que da cada prueba

| Prueba | Antes | Después |
|---|---|---|
| 5019 (T-170) | `root: trusted.*=0 security.*=0 (0 y 0), otro prefijo=0 (EOPNOTSUPP), user. vacio=0 (EINVAL)`: se aceptaba cualquier nombre | pasa; en ext2 el fichero recreado recibió el mismo inodo (`Some(10711) -> Some(10711)`) y no heredó los atributos del borrado |
| 5020 (T-206) | la línea decía `5 punto(s) de montaje activos` y `mountinfo` tenía 6, con la raíz en ext2 (el «/ fat32» fijo no casaba con nada) | `OK con 6 montajes y la raiz en ext2, como mountinfo` |
| 5021 (T-208) | con la marca `f=0x77`, sin ella `f=0x4`: `PR_SET` y `PR_GET` fallaban, y el hijo intermedio veía la marca porque `PR_GET` no la ponía a 0 | pasa en los dos casos |
| 5022 (T-177) | `rc=0 y '[APK-OK] t177-probe eliminado (1 ficheros)'` con `/var/pkg/apk/installed` convertido en directorio | `rc=1 y '[APK-FAIL] t177-probe: 1 ficheros borrados, pero no se pudo reescribir /var/pkg/apk/installed: errno 21'` |

## Pruebas antiguas que cambian

La regla de Linux cambia lo que esperaban algunas pruebas de xattr, que corren como uid
1001:

- **831-863, 1047, 1501-1517, 1550, 1922, 2040-2043 y 2401-2410.** Usaban `/etc/hostname`
  o `/etc/passwd`, que son de root; desde T-170, `user.*` pide permiso de escritura y daría
  `EACCES`. Ahora usan su propio fichero (`/tmp/xattr_fixture`, de uid 1001), creado la
  primera vez que hace falta.
- **2035-2039 y 2411-2414.** Ponían atributos en stdout, que es un dispositivo de
  caracteres. Como en Linux, `user.*` solo vale en ficheros regulares y directorios:
  cambiarlo da `EPERM`, leerlo `ENODATA` y la lista sale vacía. Con el núcleo anterior
  fallan las ocho; la 2039 pasa a usar el fichero propio.
- **2419 y 2420** no cambian: el nombre nulo (`EFAULT`) y el valor de 256 bytes (`EINVAL`)
  se comprueban antes que el destino.

## Pila del núcleo

La primera construcción falló en `scripts/stack_frames.py`. La autocomprobación del VFS
llama ahora a `vfs::montajes()`, y `montajes()` ordenaba con `sort_by_key`, cuya ordenación
estable reserva 4160 B de pila.

Se llega ahí por el camino `fd_close` → `al_cerrar` → `stat` de `/proc/certification` →
`generate_content`, desde la salida de un proceso en la pila de una syscall. Ese camino
pedía 17 608 B, de 15 360 B de presupuesto.

`montajes()` pone ahora la raíz delante con un `partition` estable en el montón (el mismo
orden) y el presupuesto vuelve a cumplirse.

## Hallazgo: T-257

En ramfs (`/tmp`), `stat` no sigue los enlaces simbólicos: `RamFs::metadatos` devuelve los
del enlace, como `lstat`. Por eso `getxattr` sobre un enlace de `/tmp` veía los atributos
del propio enlace (`ENODATA`) y no los del destino.

La parte del enlace de la TEST 5019 se hace en `/var/tmp` (ext2, que sí los sigue), y el
defecto de ramfs queda en T-257.
