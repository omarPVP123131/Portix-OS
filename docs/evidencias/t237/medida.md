# T-237 · Los conversores `gconv` de glibc, al mínimo

Hallazgo de la medida de la ISO (RFC-0013): la raíz lleva 8 MB de conversores de glibc
(`usr/lib/x86_64-linux-gnu/gconv`) que trae `libc6` de trixie, y casi nada los usa.

## Antes

Raíz de `a1d6628` (`build/rootfs-ext2`, la que deja `scripts/paquetes_base.py`):

- `gconv/` ocupa 8 070 846 bytes: 253 módulos `.so`, `gconv-modules` (26 líneas `module`),
  `gconv-modules.d/gconv-modules-extra.conf` (524 líneas `module`: IBM, BIG5, CNS, EUC, JIS…) y
  `gconv-modules.cache` (27 028 bytes);
- la raíz entera, 81 816 102 bytes; `rootfs.pxr`, 53 420 032 bytes; `portix.iso`, 117 417 984 bytes;
- la raíz no trae `iconv` ni `locale` (`libc-bin` está en `EXCLUIDOS`); llaman a `iconv_open`
  `bash`, `diff`, `cmp`, `sdiff`, `diff3` y `printf`.

## Qué queda y por qué

El conjunto base que el propio glibc declara en `gconv-modules`, 8 módulos y 168 844 bytes con
el fichero de configuración:

| Módulo | Conversiones |
|---|---|
| `ISO8859-1` | ISO-8859-1 (Latin-1): la pide el criterio del ticket |
| `UTF-16` | UTF-16, UTF-16LE, UTF-16BE: la pide el criterio del ticket |
| `ISO8859-15`, `CP1252` | Latin-9 y Windows-1252: los textos en español que no son UTF-8 |
| `UTF-32`, `UNICODE`, `UTF-7` | el resto de codificaciones de Unicode |
| `ANSI_X3.110` | la declara el mismo `gconv-modules`; quitarla obligaría a reescribirlo |

Se quitan `gconv-modules.d/` (declara los demás), sus 245 módulos y `gconv-modules.cache`, que
los nombraría; sin caché glibc lee `gconv-modules`. `gconv-modules` no se toca: queda coherente
con lo que hay. `prune_gconv` (`scripts/paquetes_base.py`) se para si `gconv-modules` deja de
declarar UTF-16 o ISO-8859-1, si falta su módulo o si al final lo declarado y lo instalado no
coinciden; lo prueba `scripts/test_t237_gconv.py` (5 pruebas).

## Pruebas

`scripts/sondas/t237_iconv.c`, compilada en el anfitrión **sin** `-static` para que use la glibc y
los conversores de Portix, dentro de la sección T-004 de `headless_runner.py`:

- `t237 base`, con la raíz de la imagen: UTF-8 a UTF-16LE y a UTF-16 (con BOM) y a ISO-8859-1 con
  los bytes exactos, el euro a ISO-8859-1 da `EILSEQ`, e IBM037 no está (`iconv_open` da `EINVAL`);
- `t237 completo`, después de `pkg deb-add hello`, que vuelve a desplegar `libc6` entero: lo mismo,
  e IBM037 convierte «A» en 0xC1.

Así se recupera el resto dentro de Portix: `pkg deb-add libc6`, o cualquier paquete que dependa de
él, despliega el paquete entero (la raíz base no lo registra como instalado). Son +4 comprobaciones
(compilar, descargar y las dos ejecuciones): el total esperado pasa de 3179 a 3183.

La sonda falla antes del cambio: con los conversores enteros (glibc 2.41 del anfitrión, la misma
versión) `t237 base` da `T237-5: FALLO (IBM037 no esta en la raiz (iconv_open da EINVAL))` y
`[T237-FAIL] 1 comprobaciones fallan`.

## Después

Build con el cambio:

```
[BASE] gconv: quedan 8 módulos (ANSI_X3.110 CP1252 ISO8859-1 ISO8859-15 UNICODE UTF-16 UTF-32 UTF-7), 168844 bytes; quitados 7902002 bytes
```

| | Antes | Después | Diferencia |
|---|---:|---:|---:|
| `gconv/` | 8 070 846 | 168 844 | −7 902 002 |
| raíz (`build/rootfs-ext2`) | 81 816 102 | 73 914 100 | −7 902 002 |
| `rootfs.pxr` | 53 420 032 | 44 912 640 | −8 507 392 |
| `portix.iso` | 117 417 984 | 100 534 272 | −16 883 712 |

La ISO baja el doble porque la raíz va dos veces (lo arregla T-236).

Trozo `ecosistema` de la suite completa en local (con la prueba nueva): TOTAL 2717, PASSED 2717,
FAILED 0. Salida de la consola serie:

```
T237-1: ok (UTF-8 a UTF-16LE con los bytes exactos)
T237-2: ok (UTF-8 a UTF-16 con BOM)
T237-3: ok (UTF-8 a ISO-8859-1 con los bytes exactos)
T237-4: ok (el euro a ISO-8859-1 da EILSEQ)
T237-5: ok (IBM037 no esta en la raiz (iconv_open da EINVAL))
[T237-PASS] iconv base: UTF-16, ISO-8859-1 e IBM037 como se espera
T237-1: ok (UTF-8 a UTF-16LE con los bytes exactos)
T237-2: ok (UTF-8 a UTF-16 con BOM)
T237-3: ok (UTF-8 a ISO-8859-1 con los bytes exactos)
T237-4: ok (el euro a ISO-8859-1 da EILSEQ)
T237-5: ok (IBM037 convierte tras reinstalar libc6)
[T237-PASS] iconv completo: UTF-16, ISO-8859-1 e IBM037 como se espera
```

Que la suite completa no pierde comprobaciones lo certifica la CI: `scripts/agregar_trozos.py`
exige exactamente 3183 (3179 + 4) y cero fallos.

## Certificación

Run 49738089116 (`a74c6dd`), todos los trozos de la suite completa y las comprobaciones del
repositorio en verde. Anotación de la certificación:

```
CERTIFICA: la unión de los trozos equivale a la suite completa
  TOTAL: 3183 | PASSED: 3183 | FAILED: 0  (esperadas: 3183)
```
