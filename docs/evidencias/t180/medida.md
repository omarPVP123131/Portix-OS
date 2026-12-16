# T-180 · El errno de `chdir` y de la ruta vacía

Hallazgo de T-109: `chdir` a una ruta que no existe devolvía `ENOTDIR` en vez de `ENOENT`, y la
ruta vacía llegaba al VFS como una ruta que ningún montaje sirve (`ENODEV`, «[VFS] MODO DEGRADADO:
ninguna raiz montada sirve ''»).

## Prueba

TEST 5017 de `test_posix` (`t180_errno`), con lo que da Linux en cada caso:

- `chdir` a `/tmp/t180_nx` y a `/tmp/t180_nx/sub` (no existen): `ENOENT` (−2);
- `chdir` a `/tmp/t180_f` (un fichero) y a `/tmp/t180_f/sub` (un fichero en medio del camino):
  `ENOTDIR` (−20);
- la ruta vacía en `chdir`, `stat`, `lstat`, `open`, `openat`, `fstatat`, `access`, `unlink`,
  `rmdir`, `mkdir`, `rename` (origen y destino), `truncate`, `chmod` y `readlink`: `ENOENT`;
- un `chdir` que falla no cambia el directorio actual;
- `chdir` a un directorio de 72 bytes entra entero y `getcwd` lo devuelve igual;
- `chdir(/tmp)` da 0 y `getcwd` dice `/tmp`.

## Antes

Núcleo de `799f07f` con la prueba nueva, `headless_runner.py --solo posix` en local:

```
[TEST 5017] FAIL: chdir(/tmp/t180_nx) da -20 (Linux: -2); chdir(/tmp/t180_nx/sub) da -20 (Linux: -2); unlink('') da -19 (Linux: -2); rmdir('') da -22 (Linux: -2); mkdir('') da -19 (Linux: -2); truncate('') da -19 (Linux: -2); chmod('') da 0 (Linux: -2); readlink('') da -22 (Linux: -2);
```

`chmod('')` daba 0: decía que había cambiado el modo de algo. El `ENODEV` de la sonda de T-109 sale
de `unlink`, `mkdir` y `truncate`, que pasaban la ruta vacía al VFS. La primera versión de la prueba
no tenía el caso de 72 bytes: el directorio actual del proceso medía 64 bytes y `chdir` copiaba
`len.min(63)` sin avisar, así que el proceso quedaba en otro directorio (visto al leer el código).

## Cambio

- `sys_chdir` mira la ruta con `stat_path_internal` (como `bind` de AF_UNIX): `ENOENT` si no
  existe, `ENOTDIR` si no es un directorio, y la búsqueda (x) en los directorios del camino con
  `permiso_camino`; antes solo preguntaba «¿es un directorio?» y daba −20 para todo lo demás. Lee
  hasta 256 bytes, como las demás llamadas con ruta (antes 128; `unlink` también).
- La ruta vacía da `ENOENT` en `unlink`, `rmdir`, `mkdir`, `truncate`, `chmod` y `readlink`
  (`chdir`, `stat`, `open` y las demás ya lo hacían).
- ramfs (`/tmp`) da `ENOTDIR` si un componente intermedio existe y no es un directorio, como ext2
  (antes `ENOENT` siempre).
- `Process::cwd` pasa de 64 a 256 bytes, lo que admite una ruta en las llamadas.

## Después

Mismo arranque con el cambio:

```
[TEST 5017] chdir y la ruta vacia con el errno de Linux: ENOENT sin la ruta, ENOTDIR con un fichero en el camino, cwd de 70 bytes entero, ENOENT con la ruta vacia en las 15 llamadas que buscan una ruta
```

Suite rápida local: TOTAL 2815, PASSED 2815, FAILED 0 (la TEST 5017 es nueva: 2814 + 1). Las
pruebas de chdir que ya había siguen pasando: la TEST 4981 (T-189, que espera `EACCES` en un
directorio sin x) y la TEST 337 (`fchdir` sobre un fichero).

La línea citada es la de la 2.2.0-alpha.10 y dice «70 bytes», pero la ruta de la prueba mide 72
(`/tmp/t180_` y 62 `a`). Desde la 2.2.0-alpha.11 (commit de T-237) el mensaje, el comentario de
`t180_errno` y la etiqueta de la suite dicen 72; la prueba no cambia.

## Certificación

Run 49731216870 (`a1d6628`), todos los trozos de la suite completa y las comprobaciones del
repositorio en verde. Anotación de la certificación:

```
CERTIFICA: la unión de los trozos equivale a la suite completa
  TOTAL: 3179 | PASSED: 3179 | FAILED: 0  (esperadas: 3179)
```
