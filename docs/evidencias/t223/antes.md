# T-223 y T-188 · ANTES del cambio

Árbol de `2b1b09f` (2.2.0-alpha.6), 2026-12-15, con las pruebas nuevas ya escritas y el núcleo
sin tocar. `--solo posix` en TCG (sin KVM en local). Cada prueba nueva falla, como piden los dos
tickets.

```
TOTAL: 2497 | PASSED: 2490 | FAILED: 7
```

Los siete fallos: las cinco pruebas de abajo, y T-001 y L2b, que fallan siempre en local (el
anfitrión no tiene `debugfs` con lo que esperan; la CI sí).

## T-223 · bind de AF_UNIX

TEST 5014, como root:

```
[TEST 5014] FAIL:fichero ocupado 0 (sigue fichero true), socket cerrado 0 y 0 y tras unlink 0, relativa cd=0 bind=0 listen=0 nodo=false connect abs/rel=[-2, 0], umask 022 0o140777 (0) y 077 0o140777 (0), sin directorio 0, /boot -22 (sin nodo true), despues -22, connect a la fallida 0
```

- **Ruta ocupada:** el bind sobre un fichero regular da 0 (Linux: `EADDRINUSE`), y el segundo
  bind sobre el nodo de un socket ya cerrado también da 0.
- **Ruta relativa:** `bind("rel.sock")` en `/tmp/t223_r` no deja el nodo allí (`nodo=false`).
  `connect` por la ruta absoluta da `ENOENT`, y por la relativa conecta: la ruta se guardaba tal
  cual.
- **Umask:** con umask 022 y 077 el nodo sale 0777 las dos veces.
- **Nodo que no se crea:**
  - sin el directorio, el bind da 0 y el socket queda ligado a una ruta que no existe;
  - por eso el segundo bind del mismo socket (a `/boot`, y después a `/tmp/t223_b`) da `EINVAL`
    («ya ligado»);
  - y `connect` a la ruta fallida conecta (0).

TEST 5015, como uid 1001 (gid 1002):

```
[T5015-SONDA] uid 1001: bits 0xf
[TEST 5015] FAIL: f=0xf (bits: 0 EACCES o nodo en el directorio de root, 1 nodo de /tmp sin el dueno o el modo, 2 sin EADDRINUSE sobre el fichero de root, 3 ruta relativa, 4+ sin montaje)
```

Fallan los cuatro casos:
1. el bind en un directorio de root 0755 no da `EACCES`;
2. el nodo de `/tmp` no sale con 0755 (umask 022);
3. el bind sobre el fichero de root en ese directorio no da `EADDRINUSE`;
4. la ruta relativa no deja el nodo en el cwd.

## T-188 · bind de TCP y UDP, SO_REUSEADDR y vmsplice

```
[TEST 5016] FAIL:TCP 0 0 y tras cerrar 0, UDP 0 0 y tras cerrar 0, UDP con SO_REUSEADDR 0 0, TCP con SO_REUSEADDR y el primero escuchando 0 0, sin escuchar 0 0, getsockopt SO_REUSEADDR 1 y 1
```

- El segundo bind al mismo puerto da 0 en TCP y en UDP (Linux: `EADDRINUSE`).
- Con SO_REUSEADDR en los dos, un TCP ligado al puerto de otro que escucha también da 0.
- `getsockopt(SO_REUSEADDR)` responde 1 en un socket nuevo: setsockopt no guardaba nada.

```
[TEST 1908] unexpected: -22
[TEST 2186] sys_vmsplice zero nr_segs failed: -22
```

`vmsplice` con 0 segmentos da `EINVAL`; Linux da 0. Esta imagen tenía todavía la TEST 1908 con el
fd 0. Después pasó al extremo de escritura de una tubería, porque Linux mira que el fd sea una
tubería antes que los segmentos, y con el fd 0 daría `EBADF`. Con el núcleo de antes da lo mismo:
`sys_vmsplice` devolvía `EINVAL` con 0 segmentos antes de mirar el fd. La TEST 2186 ya usaba el
extremo de lectura de una tubería.
