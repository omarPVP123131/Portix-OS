# T-257 y T-258: antes y después

Los dos últimos tickets de la limpieza de la etapa 0, juntos. Cada uno tiene su prueba nueva en
`test_posix` (TEST 5025 y 5026), y las dos fallan sin el cambio.

## Cómo se midió

Tres pasadas de `--solo posix` y una suite completa, todas en local:

- **Sin ninguno de los dos cambios:** el núcleo de `8b661a5` con las pruebas nuevas.
  Resultado: 2543/2540/3. Falla la TEST 5025; la 5026 aún no estaba escrita.
- **Con T-257 y sin T-258:** el núcleo arreglado y el `httpd` de `8b661a5`, al que solo se le
  añade `--get` para que la prueba llegue a la respuesta. Resultado: 2544/2541/3. La TEST 5025
  pasa y la 5026 falla.
- En las dos pasadas fallan también, como siempre en `--solo posix`, las dos comprobaciones del
  `debugfs` del anfitrión («T-001 TIND/FIFO» y «L2b almacén»). Miran ficheros que escriben
  secciones que esa pasada omite (ver `lote-t170/antes-despues.md`).
- **Suite completa** con el árbol del commit: 3247/3247/0 (574 `SIN-SUSTRATO` fuera del cómputo).

## Lo que da cada prueba

| Prueba | Antes | Después |
|---|---|---|
| 5025 (T-257) | `fallos=0x37d (stat del enlace: Ok((41471, 6)), getxattr: -61)`. `stat` de `/tmp/t257_l` daba `0o120777` y 6 bytes, los del propio enlace, como `lstat`. Fallaban todos los casos que siguen el enlace: relativo, cadena, a ext2, a un directorio, con `..`, roto (no daba `ENOENT`) y bucle (no daba `ELOOP`). `getxattr` por el enlace daba `ENODATA`. Solo pasaban los dos `lstat` | pasa |
| 5026 (T-258) | `fallos=0x7 (en centesimas: primera 420000 entre 594 y 597, segunda 420000 entre 798 y 800; diferencia 0, medida entre 201 y 206)`: 4200 s fijos en las dos respuestas | pasa: `1019.36 s y 1021.40 s, 204 centesimas de diferencia con 202..206 medidas` |

## El cambio

- **T-257.** `stat_path_internal` (`kernel/src/syscall/mod.rs`) recorre los enlaces. Cuando un
  sistema de ficheros devuelve un enlace simbólico al pedirle los metadatos siguiendo enlaces, se
  lee su destino con `leer_enlace` y se vuelve a resolver desde el VFS. Es el caso de ramfs, que
  guarda los nodos por ruta. Así:
  - el destino puede estar en otro montaje (`/tmp/l -> /etc/passwd` da el inodo de ext2);
  - los destinos relativos se resuelven desde el directorio del enlace;
  - los absolutos se resuelven desde la raíz del proceso (chroot), y `..` no sube por encima de ella;
  - más de 40 saltos dan `ELOOP`, como `MAXSYMLINKS` de Linux;
  - un destino que no existe da `ENOENT`.

  ext2 ya seguía los enlaces dentro de su montaje y no cambia. `lstat` tampoco cambia. Todo lo que
  resuelve con `stat_path_internal` ve ahora el destino: `stat`, `getxattr`, `access` y los
  demás.
- **T-258.** `/api/uptime` de `httpd` da el primer campo de `/proc/uptime` tal cual. Si no puede
  leerlo, responde 503 en vez de inventar un número. `httpd --get RUTA` imprime la respuesta de
  `handle_request` a un GET de esa ruta, para probar los endpoints sin red.

## Límites

- Un enlace de ramfs en un componente intermedio (`/tmp/dir_enlace/fichero`) sigue sin
  resolverse: ramfs busca la ruta entera. El ticket pedía el último componente, que es lo que
  usan `stat` y `getxattr`.
- La TEST 5019 (T-170) sigue haciendo su parte del enlace en `/var/tmp`. La 5025 cubre `getxattr`
  por un enlace de `/tmp`.
