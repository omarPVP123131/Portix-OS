# D-Bus en Portix: estado real y qué falta

> **Archivado el 2026-11-28 (T-052). No vigente.** Plan vigente: [`plan/PLAN_MAESTRO.md`](../plan/PLAN_MAESTRO.md). Destino de lo vivo: registro histórico; no tiene nada abierto. El contenido se conserva tal cual; los enlaces se corrigieron para la nueva ruta. Ver [`README.md`](README.md).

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

## Paso 3 (segunda mitad) — el bus oficial arranca dentro de Portix

`pkg deb-add dbus` instala el **dbus-daemon 1.16.2 oficial de trixie** sin
parchear. Medido en `docs/evidencias/dbus/SONDA-DBUS.serial.log`:

```
[EXEC] Cargando: /usr/bin/dbus-daemon
PROC: create PID=46 name='/usr/bin/dbus-daemon'
[ UNIX-BIND] nodo S_IFSOCK creado en el VFS
unix:path=/tmp/dbus-0,guid=053bd23d2baebc068e16c8d16af94daf
dbus-daemon[46]: [session uid=0] Cannot initialize inotify: Function not implemented
```

Es decir: el binario **ejecuta** (`--version` sale con code=0), **binda** el
socket, **imprime su dirección** y sigue vivo. El único aviso es `inotify`,
que no es fatal: es su watcher del disco de configuración.

### Lo que faltaba no era D-Bus, era el kernel

| Hueco medido | Por qué rompía el bus |
|---|---|
| `setsockopt(SO_PASSCRED)` → `EINVAL` | dbus **autentica por credenciales** (EXTERNAL). Sin aceptar la opción, el handshake no llega a empezar. |
| `recvmsg` sólo entregaba `SCM_RIGHTS` | libdbus espera `SCM_CREDENTIALS`; al no llegar nunca, el cliente caduca el plazo sin error visible. |
| `run` es síncrono | el daemon no termina nunca y bloqueaba la consola para siempre. |
| `ENTORNO_ARRANQUE` no llevaba dirección | ningún cliente podía *descubrir* el bus. |

### Cambios

- `kernel/src/net/socket.rs`: campo `passcred`, `set_passcred/get_passcred`
  y `PARES_PASSCRED` (marca por par de tuberías) + `marcar/passcred_de_par`.
- `kernel/src/syscall/mod.rs`: `SO_PASSCRED` real en `setsockopt`/`getsockopt`
  y `SCM_CREDENTIALS` en `recvmsg` cuando el receptor lo pide.
- `kernel/src/process/mod.rs`: `DBUS_SESSION_BUS_ADDRESS=unix:path=/tmp/dbus-0`
  en `ENTORNO_ARRANQUE` (viaja en `envp`, no en una global del kernel).
- `userland/bin/portix-bus/`: lo que hace `dbus-launch` — `fork`+`setsid`,
  `stdin` a `/dev/null`, `stdout/stderr` a `/tmp/dbus-daemon.log`, `execve`
  del daemon oficial. Garantiza antes el `machine-id`.
- `userland/bin/portix-wl/src/real.rs`: el decodificador de `cmsgs` ahora es
  `CMSG_NXTHDR` de verdad (antes se perdía el fd del `wl_shm` si no era el
  primer cmsg).

### Medido tras los cambios (`docs/evidencias/dbus/SONDA-DBUS-BUS.serial.log`)

```
[BUS] machine-id ausente: ejecutando /bin/machine-id
[BUS-OK] bus de sesion escuchando en el socket
[BUS-ENV] DBUS_SESSION_BUS_ADDRESS=unix:path=/tmp/dbus-0
[MEDICION 2] nodo_dbus0_en_vfs=True      (ls /tmp → dbus-0 dbus-daemon.log)
[T006-WM-PASS] frame wl_shm real compuesto en ventana de portix-wm
```

### Lo que NO está cumplido todavía (dicho tal cual)

1. **`dbus-send` conecta y no recibe respuesta**:
   `Did not receive a reply`. Ya no dice "cannot autolaunch": recorre el bus,
   pregunta y espera, así que el transporte funciona; falta el diálogo.
2. **GTK4 sigue avisando** al arrancar:
   `Unable to acquire session bus: Cannot autolaunch D-Bus without X11 $DISPLAY`.
   Causa encontrada: `portix-wm` lanza el cliente con un `envp` **propio** de
   5 huecos (`launch_debian`), así que no hereda `DBUS_SESSION_BUS_ADDRESS`
   aunque el kernel ya lo ponga. Es el siguiente cambio, y es pequeño.

Conclusión honesta: **el bus oficial arranca, escucha y es visible; la
variable existe; el cliente todavía no la ve.**

## Dónde está exactamente el corte (medido con el kernel instrumentado)

Con logs en `unix_connect`/`unix_accept` (`docs/evidencias/dbus/RAPIDO.serial.log`):

```
[UNIX-BIND]    nodo S_IFSOCK creado en el VFS
[UNIX-CONNECT] conexion encolada al listener     <- el cliente llega
[UNIX-ACCEPT]  conexion aceptada por el servidor <- el daemon la recoge
[UNIX-CONNECT] conexion encolada al listener     <- libdbus reintenta
[UNIX-ACCEPT]  conexion aceptada por el servidor
```

Es decir: **transporte y aceptación funcionan**. Lo que no completa es el
**handshake de autenticación D-Bus**: el cliente conecta, el daemon acepta,
y no hay respuesta (`Did not receive a reply`). Descartado por medición, uno
a uno:

| Sospechoso | Estado medido |
|---|---|
| socket no visible | **OK** (nodo en el VFS, `ls /tmp`) |
| cliente sin dirección | **OK** (el aviso pasó de *autolaunch* a *conectar*) |
| `SO_PASSCRED` en el listener | **OK** (aceptado, guardado) |
| `SO_PASSCRED` en el extremo aceptado | **OK** (se marca en el par) |
| `SCM_CREDENTIALS` al enviar | **OK** (ya no da EPERM) |
| `SCM_CREDENTIALS` al recibir | **OK** (se adjunta si el fd lo pide) |
| `connect`→`accept` | **OK** (logs de arriba) |
| `SO_PEERCRED` | devuelve pid/uid/gid del consultante (0/0/0) |
| `inotify_init1` | **ENOSYS** (no fatal, sólo un aviso del daemon) |

Queda por medir la traza de la propia autenticación (qué byte espera cada
lado). Eso es lo siguiente, y no se declara cumplido hasta verlo.

### Aviso de GTK: evolución medida (tres corridas)

```
1  Unable to acquire session bus: Cannot spawn a message bus without a machine-id
2  Unable to acquire session bus: Cannot autolaunch D-Bus without X11 $DISPLAY
3  Unable to acquire session bus: Error sending data: Operation not permitted
4  (sin aviso de session bus; el cliente arranca hilos y no conecta a Wayland)
```

Cada paso es un avance real y distinto: identidad → descubrimiento → permiso
de envío → handshake pendiente.

## CUMPLIDO — el bus de sesión funciona (medido)

Causa final encontrada con trazas de bytes en el kernel (`sys/sendmsg`,
`sys/sendto`, `sys_write`): **`sendto()` sobre un AF_UNIX ya aceptado devolvía
`-1`** (no `sendmsg`, no `write`). libdbus usa `sendto` para sus mensajes, así
que el cliente conectaba, no escribía nada y caducaba el plazo; de ahí el
silencio absoluto del daemon, que aceptaba y esperaba.

Implementado en `sys_sendto`: escribe en la tubería del par aceptado.

### Evidencia (`docs/evidencias/dbus/TRAZA2.serial.log`)

```
[UNIX-CONNECT] conexion encolada al listener
[UNIX-ACCEPT]  conexion aceptada por el servidor
[DBUS-RX] '.AUTH EXTERNAL 30..'      <- el cliente se autentica
[DBUS-RX] 'OK 6de0981b44fe97ba7c99f' <- el daemon AUTENTICA
[DBUS-RX] 'NEGOTIATE_UNIX_FD..'
[DBUS-RX] 'AGREE_UNIX_FD..'          <- Unix FD negociado
[DBUS-RX] 'BEGIN..'
[DBUS-TX] 'l...........n.....'        <- Hello
[DBUS-TX] '....:1.0.'                 <- nombre :1.0 asignado
method return time=... sender=org.freedesktop.DBus -> destination=:1.0 serial=3
   array [ string "org.freedesktop.DBus"  string ":1.0" ]
PROC: exit PID=170 name='/usr/bin/dbus-send' code=0
```

Es un bus de sesión **real y oficial**: handshake `EXTERNAL` completo, `OK`
con el machine-id, Unix FD negociado, `method return` recibida y salida 0.
No hay una reimplementación de D-Bus en el camino: el binario es el
`dbus-daemon` 1.16.2 de Debian.

### Cierre del paso 6 (16-11-2026): cliente GTK4 componiendo frame con el bus activo

Al instrumentar el fallo en `sonda_dbus_bus.py` se aislaron cuatro causas
exactas que impedían completar el paso 6:

1. **`sys_sendmsg` (`kernel/src/syscall/mod.rs`)**: la rama `SCM_CREDENTIALS`
   (`SOL_SOCKET=1`, `tipo=2`) ejecutaba `continue` **antes** de avanzar
   `off += (cmsg_len + 7) & !7`, dejando a Ring 0 en un bucle infinito en el
   instante en que GIO enviaba credenciales explícitas en `AUTH EXTERNAL`.
   Además, `sys_recvmsg` debe encadenar `SCM_CREDENTIALS` + `SCM_RIGHTS` en el
   mismo `msg_control` cuando ambos coinciden.
2. **`sys_recvfrom` nr=45 (`kernel/src/syscall/mod.rs`)**: `sys_sendto`
   aceptaba `FdType::SocketPairEnd`, pero `sys_recvfrom` devolvía `-EBADF`
   porque le faltaba el brazo `FdType::SocketPairEnd`. Tras el handshake, GIO
   lee el bus con `recvfrom(fd, buf, len, 0, NULL, NULL)` y abortaba con
   `Error receiving data: Bad file descriptor`. Delegar ese brazo a
   `sys_read_impl` resolvió la recepción por completo.
3. **`envp` en `spawn_wayland_process` (`userland/bin/portix-wl/src/real.rs`)**:
   faltaba el puntero `NULL` terminal al final de `envp` en `execve`, y se
   añadió `GTK_A11Y=none` para no invocar el bus auxiliar `org.a11y.Bus` cuando
   `at-spi2-core` no está instalado.
4. **Patrones literales en `scripts/sonda_dbus_bus.py`**: `wait_for_pattern`
   usa subcadena literal (`in`), no expresión regular; pasar `"\\[T006-WM-PASS\\]"`
   y `"\\[BUS-OK\\]|\\[BUS-FAIL\\]"` esperaba barras invertidas y tuberías literales.

Con las cuatro correcciones aplicadas, `scripts/sonda_dbus_bus.py` pasa **5/5**
(`EXIT_CODE=0`):

```
[T006-WINDOW] app_id=org.gtk.WidgetFactory4 titulo=GTK Widget Factory framebuffer=1138x786
[T006-WM-PASS] frame wl_shm real compuesto en ventana de portix-wm
[MEDICION 4] gtk_frame=True aviso_session_bus=False avisos=[]
[RESUMEN] 1_bus_arranca=True 2_nodo_en_vfs=True 3_cliente_dbus=True 4_gtk_frame=True 4b_sin_aviso_bus=True
```

Obsérvese la prueba irrefutable de registro en el bus de sesión: sin `dbus-daemon`,
GTK publica `app_id=gtk4-widget-factory`; con `portix-bus` activo, adquiere su
nombre en el bus y publica **`app_id=org.gtk.WidgetFactory4`**.

## Estado final de la directiva D-Bus

| Paso | Estado |
|---|---|
| 1. `machine-id` real y persistente | **CUMPLIDO** |
| 2. Nodo `S_IFSOCK` visible en el VFS | **CUMPLIDO** |
| 3. `dbus-daemon` oficial arrancando solo | **CUMPLIDO** (`portix-bus`) |
| 4. Bus de sesión funcionando (auth + respuesta) | **CUMPLIDO** (`AUTH EXTERNAL`, `method return`, code=0) |
| 5. App GTK4 oficial usando el bus | **CUMPLIDO** (`app_id=org.gtk.WidgetFactory4`, cero avisos de bus de sesión) |
| 6. Cliente GTK componiendo frame DENTRO de la sonda del bus | **CUMPLIDO** (`sonda_dbus_bus.py` 5/5 `EXIT_CODE=0`, captura `SONDA-DBUS-BUS.png`) |
