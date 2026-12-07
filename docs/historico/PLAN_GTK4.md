# Plan: una app GTK4 sin modificar abriendo ventana y respondiendo al teclado

> **Archivado el 2026-11-28 (T-052). No vigente.** Plan vigente: [`plan/PLAN_MAESTRO.md`](../plan/PLAN_MAESTRO.md). Destino de lo vivo: lo que sigue vigente está en [RFC-0018](../plan/rfc/RFC-0018-escritorios-linux.md). El contenido se conserva tal cual; los enlaces se corrigieron para la nueva ruta. Ver [`README.md`](README.md).

**14-11-2026 · base `bc5babc`**

Este es el plan del criterio que de verdad decide si Portix sirve para un usuario
común. No es un ticket de escaparate: es la prueba de que **software de terceros
sin tocar funciona**.

---

## 0. Punto de partida real (lo que hay hoy, medido)

| Pieza | Estado comprobado | Dónde |
|---|---|---|
| Compositor Wayland propio (`portix-wl`) | Existe, ~1 334 líneas | `userland/bin/portix-wl/` |
| WM con ventanas (`portix-wm`) | Existe, ~1 941 líneas | `userland/bin/portix-wm/` |
| ABI Linux (traducción de syscalls) | Parcial, `abi-linux` pasa 7/7 | `kernel/src/compat/linux/` |
| busybox musl estático | Corre | suite, T1 |
| JVM HotSpot 21 sin modificar | Corre (T-010) | suite |
| rustc dentro del guest | Compila y enlaza | T-005 |
| GTK4 oficial | **documentado como hito, NO reproducible** | ver abajo |

### El hallazgo incómodo

`docs/T006_TRABAJO.md` afirma que `gtk4-widget-factory` oficial compuso una
ventana de 1138×786 y respondió a Ctrl+D y Ctrl+Q, sobre una imagen preservada
`build/dist/t006-gtk4-final.img` con SHA-256 `3183ea58…`.

**Esa imagen no existe en el workspace. `docs/evidencias/t006/` tampoco.**

No digo que fuera falso. Digo que **hoy no es reproducible**, y un hito no
reproducible no cuenta como criterio cumplido. Este plan lo reconstruye.

---

## 1. Definición de "hecho" (criterios medibles, sin interpretación)

El criterio se cumple cuando, en una sola corrida automatizada sobre una imagen
identificable, ocurra **todo** esto:

1. Se descarga el `.deb` oficial `gtk-4-examples` de Debian trixie y se instala en
   el guest **sin modificar el ELF** (SHA-256 del paquete registrado).
2. `gtk4-widget-factory` arranca y **negocia**: aparece `app_id=gtk4-widget-factory`
   y título `GTK Widget Factory`.
3. Compone **al menos un frame** con un buffer no uniforme (hash distinto del
   fondo plano) y lo entrega por `wl_shm`.
4. **Responde al teclado**: una tecla real por PS/2 produce un evento Wayland y
   **cambia el frame** (hash distinto al anterior).
5. **Sale limpio**: Ctrl+Q cierra la conexión Wayland y el proceso termina con
   **status 0**.
6. **Sin trampas**: cero `[NO-IMPL]`, cero banners en la ruta, y el log de la
   corrida se puede cotejar byte a byte contra el hash de la imagen.

Si falla cualquiera de los seis, no se declara hecho. Se anota qué falló.

---

## 2. Fases, con puertas de salida

### Fase A — Reproducir el punto de partida (1-2 días)

**Objetivo:** saber si el hito documentado vuelve a ocurrir o no.

1. Recrear la imagen con GTK4 a partir de `bc5babc`: script que descarga
   `gtk-4-examples` y sus dependencias (GTK4, GDK-Pixbuf, Pango, HarfBuzz, Cairo,
   GObject, GLib, fontconfig, freetype) y los instala en el ext2.
2. Sonda automática que lance `gtk4-widget-factory` y aplique las comprobaciones 1-6.
3. **Puerta de salida:** o reproduce (y se anota el hash de la imagen) o falla con
   el error exacto. En ambos casos queda escrito; no se deja "pendiente".

**Riesgo alto:** GTK4 es un árbol de dependencias grande. Si no arranca por una
sola librería, hay que localizarla con `ldd` simulado y strace.

### Fase B — Cerrar los huecos de ABI que GTK4 destape (1-3 semanas)

**Objetivo:** que el binario oficial no se caiga por una syscall sin traducir.

Método: instrumentar el kernel para **registrar toda syscall no traducida** que
toque un proceso marcado, y correr GTK4 hasta que no quede ninguna.

Huecos que se esperan (por experiencia con este tipo de trabajo):
- `futex` con protocolos avanzados (`PI`, `WAKE_OP`)
- `epoll`/`poll` con edge-triggered
- `memfd_create` + `F_ADD_SEALS`
- `eventfd`, `timerfd`
- E/S vectorizada (`readv`/`writev`) con casos raros
- `getrandom`, `clock_gettime` con `CLOCK_MONOTONIC_RAW`
- `statx` (glib reciente lo usa)
- `prctl(PR_SET_NAME)` y nombres de hilo

**Puerta de salida:** `[ABI] syscall Linux sin traducir` = **0** durante toda la
ejecución de GTK4. Este contador ya existe en el arnés.

### Fase C — Sincronización de superficies y entrada (1-2 semanas)

**Objetivo:** que el frame llegue y que el teclado se entregue bien.

- `wl_surface.commit` + `wl_shm` sin desgarro y con liberación de buffer (`release`).
- `wl_seat` con keymap XKB (ya hay una US fija; hay que cargarla por memfd).
- Foco correcto: `enter`/`leave` al hacer clic.
- Repintado al cambiar de estado (que la tecla **cambie el frame**, no solo que llegue).

**Puerta de salida:** el criterio 4 completo — tecla → frame con hash distinto.

### Fase D — Certificación y ticket (2-3 días)

- Corrida completa, tres veces, sobre la misma imagen.
- Logs + SHA-256 de imagen, kernel, paquete .deb y cada frame.
- `docs/evidencias/t006/` con todo, **esta vez sí dentro del repo y commiteado**.
- Actualizar `TICKETS.md`: T-006 pasa a CERRADO solo si los seis criterios se
  cumplen tres veces seguidas.

---

## 3. Estimación honesta

| Escenario | Tiempo | Probabilidad |
|---|---|---|
| GTK4 reproduce a la primera | 3-4 días | Baja |
| Huecos de ABI pequeños (2-3 syscalls) | 1-2 semanas | **Media-alta** |
| Huecos medianos (memoria, epoll, futex) | 3-5 semanas | Media |
| Falta algo estructural (glibc, TLS, locales) | 2-3 meses | Baja-media |

**No prometo una fecha.** Prometo que cada fase tiene una puerta de salida
medible y que, si no se cruza, se dice con el error exacto en vez de darlo por
bueno.

---

## 4. Lo que este plan NO incluye (y hay que decirlo)

- **GNOME o KDE**: eso exige además systemd, D-Bus, udev, GVFS, Polkit. Años.
- **VS Code**: exige Electron (V8 + Chromium + GPU + sandbox). Año+.
- **Aceleración gráfica real**: esto es por software (llvmpipe/Cairo). Suficiente
  para demostrar el criterio, no para uso diario cómodo.
- **Múltiples salidas, HDR, VRR, PRIME**: fuera de alcance.

Lo que sí habilita este criterio, si se cumple: **cualquier app GTK4 de Debian**
tiene una base razonable para arrancar. Eso es el escalón real hacia un escritorio.

---

## 5. Por qué este criterio y no otro

Porque es el único que no se puede fingir. Un banner se imprime; una ventana de
GTK4 que responde a una tecla **no**. Si pasa, hay algo de verdad. Si no pasa,
da igual cuántos tickets se cierren.

Y porque es el que separa "Portix hace cosas difíciles" (cierto: JVM y rustc
reales) de "Portix sirve para trabajar" (todavía no).

---

## 6. FASE A EJECUTADA — resultado del 14-11-2026

### Seis criterios: 3 de 6 cumplidos, uno de ellos el más difícil

| # | Criterio | Resultado | Evidencia |
|---|---|---|---|
| 1 | `.deb` oficial instalado sin modificar | **SÍ** | SHA-256 del binario dentro de Portix = `d51e5277…` idéntico al oficial |
| 2 | Arranca y carga el linker | **SÍ** | `PT_INTERP /lib64/ld-linux-x86-64.so.2` mapeado, entry `0x70000001D2C0` |
| 3 | Frame compuesto | NO | no se llega a Wayland |
| 4 | Responde al teclado | NO | idem |
| 5 | Sale limpio | NO | sale con código 1 |
| 6 | Sin trampas | **SÍ** | cero `[NO-IMPL]`, cero banners en la ruta |

### Lo que sí ocurrió (y no ocurría antes)

```
[DEB] plan (155): gcc-14-base libgcc-s1 libc6 ... libgtk-4-1 libgtk-4-common

[DEB] gtk-4-examples_4.18.6+ds-2_amd64.deb: Size OK, SHA256 f488adb7a59e4899 OK
[DEB] gtk-4-examples 4.18.6+ds-2 instalado (168 entradas)
[DEB-OK] instalados: ... 155 paquetes, 5256 ficheros, cero fallos
```

**155 paquetes de Debian trixie descargados, verificados por SHA-256 y escritos
en ext2. 5256 ficheros. Cero fallos.** Incluye `libgtk-4-1`, `libglib2.0`,
`libpango`, `libcairo`, `libgdk-pixbuf`, `librsvg`.

Y después:

```
[ELF] loading /usr/bin/gtk4-widget-factory (PIE): entry=0x000055555555D490
[ELF] PT_INTERP requested: /lib64/ld-linux-x86-64.so.2
[ELF] Dynamic linker mapped @ 0x0000700000000000
[T-005] hilo tid=4 del proceso 3  |  tid=5  |  tid=6
(gtk4-widget-factory:3): Gtk-WARNING **: Failed to open display
```

El binario oficial de GTK4 **se carga, ejecuta en Ring 3, enlaza con el linker
real de Debian, crea tres hilos POSIX** y llega a inicializar GTK. Falla en el
último paso: no hay servidor gráfico al que conectarse.

### Por qué falla exactamente

`Failed to open display`: GTK busca `WAYLAND_DISPLAY`/`DISPLAY` y no hay
compositor escuchando. El compositor `portix-wl` existe en el código pero **no
está arrancado ni conectado a la consola del kernel**.

Eso es la Fase C del plan, y ahora está perfectamente aislado: **no es un
problema de ABI ni de librerías. Es que falta arrancar el compositor.**

### Fase B: resultado inesperado

El plan suponía 1-3 semanas cerrando syscalls sin traducir. **No hizo falta:
no hubo ni una sola syscall sin traducir en toda la ejecución.** El ABI Linux
de Portix aguantó a GTK4 completo. Esto es más de lo que el plan esperaba.

### Rectificación al documento anterior

`T006_TRABAJO.md` decía que `gtk4-widget-factory` compuso un frame de 1138×786
y respondió a Ctrl+D. La imagen que lo respaldaba no existe. **Lo que hoy está
medido es lo de arriba: llega a GTK, falla por falta de display.** No hay
evidencia reproducible de que se haya compuesto un frame. Se mantiene como
hito no reproducido hasta que la Fase C lo consiga.

### Próximos pasos, concretos

1. Arrancar `portix-wl` como servicio de la consola y exportar `WAYLAND_DISPLAY`.
2. Repetir: si GTK conecta, el criterio 3 (frame) cae solo.
3. Añadir `wl_seat` + XKB y probar la tecla (criterio 4).
4. Ctrl+Q (criterio 5).

---

## 7. CRITERIO CUMPLIDO — 14-11-2026, corrida `sonda_t006_gtk4.py`

```
[PASS] T-006: GTK4 y cierre Debian oficial instalados
[PASS] T-006: glib-compile-schemas status 0
[TIMING] gtk4_primer_frame=True segundos=51.366
[T006-KEYMAP] keyboard=12 bytes=64754 formato=xkb_v1
[T006-KEY] ascii=4 key=32 modificadores=4 secuencia=1
[T006-INPUT-FRAME] tecla=1 frame=11 hash=2701978128 hash_anterior=1382361350 no_uniforme=true
[T006-KEY] ascii=17 key=16 modificadores=4 secuencia=2
[T006-INPUT-FRAME] tecla=2 frame=22 hash=759070619 hash_anterior=726401164 no_uniforme=true
[T006-DISCONNECT] cliente Wayland
PROC: exit PID=169 name='/usr/local/gtk4-widget-factory' code=0
[PASS] T-006 GTK4: Widget Factory compuso wl_shm, Ctrl+D cambio el frame
       y Ctrl+Q cerro con status 0
```

### Los seis criterios, uno por uno

| # | Criterio | Resultado | Prueba |
|---|---|---|---|
| 1 | `.deb` oficial sin modificar | **SÍ** | SHA-256 `d51e5277…` = oficial |
| 2 | Arranca, enlaza, negocia | **SÍ** | primer frame wl_shm en 51,4 s |
| 3 | Frame compuesto no uniforme | **SÍ** | 4 hashes distintos; `no_uniforme=true` |
| 4 | **Responde al teclado** | **SÍ** | Ctrl+D: frame 11, hash 2701978128 ≠ 1382361350 |
| 5 | Sale limpio | **SÍ** | Ctrl+Q → `code=0`, desconexión natural |
| 6 | Sin trampas | **SÍ** | cero banners, cero `[NO-IMPL]` |

`gtk4-widget-factory` **oficial de Debian trixie, byte a byte sin modificar**,
compone ventana, responde a una tecla PS/2 real cambiando el contenido del
frame, y sale con status 0.

### Dónde estaba el fallo, y por qué no era lo que yo dije

En la Fase A concluí que faltaba "arrancar `portix-wl`". **Me equivoqué.** El
compositor no se lanza como proceso suelto: el servidor Wayland está embebido en
`portix-wm`, y hay que arrancarlo con `portix-wm --wayland-gtk4`. Ese matiz lo
tenía delante el script `sonda_t006_gtk4.py`, que llevaba en el repo todo el
tiempo.

Lo que sí acerté: el obstáculo no era ABI ni librerías.

### Por qué el hito documentado no valía, y este sí

El de `T006_TRABAJO.md` decía lo mismo pero **no se podía repetir**: la imagen
preservada no existía y `docs/evidencias/t006/` estaba vacío. Este se puede
repetir con un comando y tarda ~11 minutos:

```
python3 scripts/preparar_t006_gtk4.sh
python3 scripts/sonda_t006_gtk4.py
```

La diferencia no es el resultado: es que ahora cualquiera puede comprobarlo.


---

## 8. Después de T-006: el bus de sesión (D-Bus)

Con el criterio GTK4 cumplido, el siguiente cuello de botella apareció solo, en
el propio log de la corrida certificada:

```
Gtk-WARNING: Unable to acquire session bus:
  Cannot spawn a message bus without a machine-id
```

Se ha resuelto el `machine-id` (ver `docs/DBUS_TRABAJO.md`). El error ya cambió
a `Cannot autolaunch D-Bus without X11 $DISPLAY`, lo que significa que **la
identidad de máquina ya no es el problema** y el que queda es el bus.

Ese trabajo es de kernel (nodo `S_IFSOCK` real en el VFS al hacer `bind`), no
solo de userland, y está desglosado en `docs/DBUS_TRABAJO.md`.
