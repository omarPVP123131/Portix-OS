# D-Bus en Portix: estado real y qué falta

**15-11-2026 · base `5f0387d`**

## Punto de partida: sin identidad de máquina

Al ejecutar `gtk4-widget-factory` oficial dentro de Portix, GTK avisaba:

```
(gtk4-widget-factory:169): Gtk-WARNING: Unable to acquire session bus:
  Cannot spawn a message bus without a machine-id:
  Unable to load /var/lib/dbus/machine-id or /etc/machine-id
```

GTK **funcionaba** (componía frames, respondía al teclado), pero sin bus de
sesión. Casi todas las apps de GNOME usan `GApplication`, que aborta sin bus.

## Paso 1 — HECHO: `machine-id` real

`userland/bin/machine-id/`. Deriva el id de la MAC del e1000 y lo persiste en
`/etc/machine-id` y `/var/lib/dbus/machine-id`.

- Formato validado: 32 hex minúsculas, no todo ceros (lo que exige dbus).
- Idempotente: si ya existe y es válido, **no se toca** (la identidad es estable).
- Verificado en el guest y luego con `debugfs` sobre la imagen:

```
[MACHINE-ID] creado: 59009d6b4affa4f3afa35f3767c36292
/etc/machine-id           EXISTE   contenido '59009d6b4affa4f3afa35f3767c36292\n'
/var/lib/dbus/machine-id  EXISTE
```

**Límite honesto:** se deriva de la MAC, y en QEMU todas las instancias comparten
MAC. No es un id único por instalación; es estable y verificable. Documentado
como tal en el propio binario.

## Paso 2 — MEDIDO: el error cambió

Antes y después con GTK4 oficial, misma build:

| Antes | Después de `machine-id` |
|---|---|
| `Cannot spawn a message bus without a machine-id` | `Cannot autolaunch D-Bus without X11 $DISPLAY` |

Es decir: **el machine-id ya no es el problema**. El nuevo mensaje es el de una
app Wayland que intenta autolanzar el bus porque no lo encuentra.

## Paso 3 — PENDIENTE: el bus de sesión

Lo que falta, concreto:

1. **`dbus-daemon` de Debian** en la imagen (`pkg deb-add dbus`), que trae el
   binario oficial y sus políticas en `/usr/share/dbus-1/`.
2. **Arrancarlo** escuchando en `unix:path=/tmp/dbus-XXXX` y exportar
   `DBUS_SESSION_BUS_ADDRESS` al entorno del cliente.
3. **Handshake D-Bus**: el protocolo es binario con alineación a 8 bytes, SASL
   EXTERNAL con el uid en hex, y mensajes `Hello`/`AddMatch`. Hay que
   implementarlo o hacer que el propio `dbus-daemon` funcione sobre el socket
   AF_UNIX de Portix.

## El hueco de kernel que destapa el paso 3

`unix_bind` (kernel/src/net/socket.rs:499) registra el socket en una **tabla
interna** pero **no crea el nodo en el sistema de ficheros**. Consecuencia
medida: `ls /tmp` no muestra `wayland-0` aunque el compositor esté escuchando,
y `connect()` por ruta funciona solo porque el kernel resuelve contra su tabla
en vez del `VFS`.

Para D-Bus esto **no basta**: el protocolo exige que el cliente descubra el
socket por su ruta. Hay que crear un nodo `S_IFSOCK` real en el VFS al hacer
`bind`, y borrarlo al cerrar. Ese es el siguiente trabajo, y es de kernel, no
de userland.

## Paso 3 — HECHO: nodo `S_IFSOCK` real en el VFS

El hueco descrito arriba está cerrado. `unix_bind` ahora crea el nodo en el
sistema de ficheros montado en esa ruta:

```
[ INF ] UNIX  [UNIX-BIND] nodo S_IFSOCK creado en el VFS
[WM-SH] > wayland-0
[WM-SH] 'ls /tmp' rc=0 (12 bytes capturados por la tuberia)
```

Antes: `ls /tmp` → `(directorio vacio)`. Ahora: `wayland-0`.

Cambios:
- `S_IFSOCK` (0o140000) y su tipo de entrada ext2 (0xC) en `fs/ext2.rs`.
- `crear_nodo_socket` en el trait `SistemaDeFicheros`, con dos implementaciones
  reales: `Ext2` y `RamFs`.
- `unix_bind` llama al VFS tras apuntar el nombre en la tabla e informa por
  serial de qué ha pasado.

### Dos errores míos que esto destapó

1. **`Ok(false)` es ambiguo.** Era a la vez "ya existía" y el valor por defecto
   del trait para un FS que no lo implementa. Eso me hizo leer `nodo ya existia`
   cuando en realidad el FS no lo soportaba. Corregido el mensaje.
2. **`/tmp` es RamFs, no ext2.** Implementé sólo `Ext2` y daba `false`. Con la
   implementación en `RamFs` es cuando aparece el nodo.

Y un tercero, de método: di por bueno `ls /tmp` vacío tras leer un mensaje de
log ambiguo, en vez de comprobar el inodo. Es el mismo error de siempre:
creer una cadena en lugar de medir el efecto.

## Lo que NO se afirma

- No hay bus de sesión funcionando todavía.
- No hay ninguna app de GNOME probada con bus.
- El `machine-id` es correcto, pero **no único** entre instancias QEMU.

## Cómo comprobar lo que sí está

```bash
python3 scripts/preparar_t006_gtk4.sh
python3 scripts/sonda_t006_gtk4.py     # debe seguir en PASS
# y en el guest:
run /bin/machine-id
cat /etc/machine-id                    # 32 hex
run /bin/machine-id                    # dice "existente: ... (se conserva)"
```
