# T-223 y T-188 · DESPUÉS del cambio

Árbol de `2b1b09f` con el cambio, 2.2.0-alpha.7, 2026-12-15. Local, en TCG (sin KVM). La
certificación es la suite completa de la CI: [Resultado](#resultado).

## Suites locales

| Suite | Resultado | Fallos |
|---|---|---|
| `--solo posix`, primera pasada | 2492/2497 | T-001 y L2b (fallan siempre en local), y TEST 1076, 1257 y 2076 |
| `--solo posix`, con las tres corregidas | 2495/2497 | T-001 y L2b |
| `--rapida` (misma imagen) | **2814/2814/0** | ninguno |

La rápida daba 2811 en la 2.2.0-alpha.6. Las tres de más son las TEST 5014, 5015 y 5016.

### TEST 1076, 1257 y 2076: leían el valor falso

Las tres esperaban `getsockopt(SO_REUSEADDR) = 1` sin haberlo puesto, que era lo que devolvía
Portix siempre (Linux da 0 en un socket nuevo). Con el valor guardado, fallaron:

```
[TEST 1076] sys_getsockopt roundtrip failed: r=0 gval=0 glen=4
[TEST 1257] getsockopt so_reuseaddr failed
[TEST 2076] sys_getsockopt SO_REUSEADDR failed: res=0, val=0
```

Ahora cada una comprueba algo distinto y cierto en Linux:

```
[TEST 1076] sys_getsockopt SO_REUSEADDR ida y vuelta: puesto 1 se lee 1, puesto 0 se lee 0 verified
[TEST 1257] sys_getsockopt SOL_SOCKET SO_REUSEADDR de un socket nuevo da 0 verified
[TEST 2076] sys_getsockopt SO_REUSEADDR query verified: val=1
```

## T-223 · bind de AF_UNIX

```
[TEST 5014] bind de AF_UNIX como Linux: fichero ocupado -98 (sigue fichero true), socket cerrado 0 y -98 y tras unlink 0, relativa cd=0 bind=0 listen=0 nodo=true connect abs/rel=[0, 0], umask 022 0o140755 (0) y 077 0o140700 (0), sin directorio -2, /boot -30 (sin nodo true), despues 0, connect a la fallida -2
```

- **Ruta ocupada:** un fichero da `EADDRINUSE` (-98) y no se toca. El nodo de un socket cerrado
  también ocupa la ruta (-98); tras `unlink`, el bind vale otra vez.
- **Ruta relativa:** el nodo queda en el cwd, y `connect` lo encuentra por la ruta absoluta y por la
  relativa.
- **Umask:** 022 da 0755 y 077 da 0700.
- **Nodo que no se crea:**
  - sin el directorio, `ENOENT`;
  - en la FAT de `/boot`, `EROFS`, sin dejar nada;
  - el mismo socket se liga después a otra ruta (0), porque el bind fallido no lo dejó ligado;
  - `connect` a la ruta fallida da `ENOENT`.

```
[T5015-SONDA] uid 1001: bits 0x0
[TEST 5015] bind de AF_UNIX sin privilegios: EACCES en un directorio de root sin dejar nodo, el nodo de /tmp es suyo con 0777 & ~umask, EADDRINUSE (no EACCES) sobre un fichero de root en ese directorio, ruta relativa al cwd
```

## T-188 · puertos, SO_REUSEADDR y vmsplice

```
[TEST 5016] bind de TCP y UDP con EADDRINUSE y SO_REUSEADDR como Linux: TCP 0 -98 y tras cerrar 0, UDP 0 -98 y tras cerrar 0, UDP con SO_REUSEADDR 0 0, TCP con SO_REUSEADDR y el primero escuchando 0 -98, sin escuchar 0 0, getsockopt SO_REUSEADDR 0 y 1
[TEST 1908] sys_vmsplice con 0 segmentos devuelve 0 como Linux verified
[TEST 2186] sys_vmsplice con nr_segs 0 sobre una tuberia devuelve 0 como Linux verified
```

## Resultado

Run 49712933815 (`292427a`), conclusión `success`, todos los trozos de la suite completa en verde.
Anotación de la certificación:

```
CERTIFICA: la unión de los trozos equivale a la suite completa
  TOTAL: 3178 | PASSED: 3178 | FAILED: 0  (esperadas: 3178)
```
