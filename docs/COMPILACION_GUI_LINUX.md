# Compilación y Ejecución Nativa de Aplicaciones Gráficas Linux en Portix OS

> **Estado:** vigente · **Depende de:** [RFC-0018](plan/rfc/RFC-0018-escritorios-linux.md) · **Revisado:** `c60afd4`

Primera certificación de esta vía: **2026-11-16**; desde entonces la cubre el trozo ecosistema de cada suite completa en la CI (Qt6, GTK4, SDL2 y OpenJDK).

## Resumen ejecutivo

Portix OS compila, enlaza y ejecuta **dentro de su propio Ring 3** aplicaciones
gráficas Linux reales escritas en C sobre **Wayland (`libwayland-client` +
`xdg-shell` + `wl_shm` + `wl_output` + Cairo 2D)** y **GTK 4 (`libgtk-4-dev` +
`GtkApplication` + CSS + `GskCairoRenderer` + `dbus-daemon` de sesión)**,
utilizando sin modificar la cadena oficial de Debian `trixie` (`amd64`):

- Compilador y enlazador en huésped: `/usr/bin/x86_64-linux-gnu-gcc-14` (GCC 14.2.0-19) + GNU `as`/`ld` 2.44 (`/bin/gcc` nativo `portix-cc` permanece intacto).
- Metadatos y generación de protocolos: `/usr/bin/pkg-config` (`pkgconf` 1.8.1) y `/usr/bin/wayland-scanner` 1.23.1 sobre `/usr/share/wayland-protocols/stable/xdg-shell/xdg-shell.xml`.
- Bibliotecas gráficas: `wayland-client` 1.23.1, `cairo` 1.18.4, `gtk4` 4.18.6, `glib/gio` 2.84.4 y `dbus-daemon` 1.16.2.

---

## Defectos raíz resueltos

### 1. Kernel (`kernel/src/syscall/` y `kernel/src/process/`)
1. **`sys_sendmsg` (`SCM_CREDENTIALS` sin avance de cursor)**: cuando un cliente
   GIO/GTK4 enviaba un mensaje de control `SOL_SOCKET` / `SCM_CREDENTIALS`
   (`cmsg_type = 2`), el bucle hacía `continue` antes de sumar
   `(cmsg_len + 7) & !7`, provocando un bucle infinito en Ring 0. Se corrigió el
   avance y la coexistencia con `SCM_RIGHTS` en una misma llamada.
2. **`sys_recvmsg` (encadenamiento `SCM_CREDENTIALS` + `SCM_RIGHTS`)**: se
   escriben ambos `cmsghdr` alineados a 8 bytes en `msg_control` cuando
   `SO_PASSCRED` está activo y llegan descriptores en el mismo mensaje, fijando
   `MSG_CTRUNC` si el búfer del usuario es insuficiente.
3. **`sys_recvfrom` (`nr=45`) sobre `FdType::SocketPairEnd`**: `sys_sendto`
   soportaba `SocketPairEnd` (`AF_UNIX`), pero `sys_recvfrom` devolvía `-EBADF`,
   haciendo que GIO (`g_socket_receive`) abortara la conexión al `dbus-daemon`
   tras autenticar. Se delegó `FdType::SocketPairEnd` a `sys_read_impl`.
4. **`clone_fd_from_pid` (`tabla_fds`)**: la duplicación de descriptores para
   `SCM_RIGHTS` ahora consulta `tabla_fds(proc)` en lugar de leer únicamente el
   arreglo legado `proc.fds`, funcionando también con procesos `CLONE_FILES`.
5. **Trazas serie `[DBUS-TX]` / `[DBUS-RX]`**: acotadas a `serial::trace_enabled()`
   para evitar contención UART en sesiones gráficas intensivas.

### 2. Gestor de paquetes `pkg` (`userland/bin/pkg/src/deb.rs`)
1. **Límite de línea en `Packages.gz` (`4096` -> `131_072` bytes)**: estrofas con
   campos largos en `Debian trixie` ya no se truncan en flujo.
2. **Resolución simultánea de paquete real + paquete virtual (`Provides:`)**:
   `libgtk-4-dev` solicita en la misma pasada paquetes reales junto con los
   paquetes virtuales que ellos mismos proveen (p. ej. `libgdk-pixbuf-2.0-dev` y
   `gir1.2-gdkpixbuf-2.0-dev`, `libpango1.0-dev` y `gir1.2-pango-1.0-dev`,
   24 virtuales en total). El `else` que omitía `p.provides` cuando `p.name`
   también estaba en `wanted` fue eliminado.

### 3. Compositor Wayland `portix-wl` y escritorio `portix-wm`
1. **Globales y peticiones Wayland completas para toolkits modernos**
   (`userland/bin/portix-wl/src/real.rs`):
   - `wl_output` v3 (`geometry`, `mode` `1024x768@60000`, `scale(1)`, `done`, `release`).
   - `wl_subcompositor` + `wl_subsurface` (`set_position`, `place_above`, `place_below`, `set_sync`, `set_desync`).
   - `xdg_positioner` + `xdg_wm_base.get_xdg_popup` + `xdg_popup` (`configure` + `popup_done`) para menús/popovers de GTK4.
   - `wl_shm_pool.resize` real remapeando el respaldo compartido cuando el cliente amplía su pool `memfd`.
   - `wl_data_device_manager` / `wl_data_source` / `wl_data_device` seguros.
   - `Args::string` acepta cadenas Wayland anulables (`len == 0`).
2. **Lanzamiento arbitrario de clientes gráficos compilados en Portix**:
   - `portix-wl --exec <ruta>` y `portix-wm --wayland-exec <ruta>`.
   - `envp` terminado estrictamente en `NULL` con `GDK_BACKEND=wayland`,
     `GSK_RENDERER=cairo`, `GTK_A11Y=none`,
     `DBUS_SESSION_BUS_ADDRESS=unix:path=/tmp/dbus-0` y
     `PATH=/usr/local/bin:/usr/local:/usr/bin:/bin`.
   - Redimensionado dinámico de la ventana contenedora en `portix-wm` y título
     dinámico seguro ante UTF-8 multibyte.

---

## Fuentes incluidas en `/usr/src/linux-gui/` (imagen e ISO)

| Ruta en Portix OS | Ruta en repositorio | Descripción |
|---|---|---|
| `/usr/src/linux-gui/portix_wayland_cairo.c` | `userland/linux-gui/portix_wayland_cairo.c` | Cliente C Wayland nativo (`xdg-shell`, `wl_output` v3, `memfd` + `wl_shm_pool_resize`, doble búfer ARGB8888, Cairo 2D, teclado + botones de ratón) |
| `/usr/src/linux-gui/portix_gtk4_studio.c` | `userland/linux-gui/portix_gtk4_studio.c` | Aplicación C GTK 4 (`GtkApplication` `org.portix.Gtk4Studio`, `GtkCssProvider`, `GtkProgressBar`, botones, teclado y telemetría `GDBusConnection` `:1.x`) |
| `/usr/src/linux-gui/Makefile` | `userland/linux-gui/Makefile` | Construcción con GNU Make, `wayland-scanner`, `pkg-config` y `x86_64-linux-gnu-gcc-14` |
| `/usr/src/linux-gui/build.sh` | `userland/linux-gui/build.sh` | Guion autónomo (`-O2 -Wall -Wextra -Werror`) + inspección `readelf` de `PT_INTERP` y `DT_NEEDED` |

### Uso interactivo dentro de Portix OS

```sh
# 1. Instalar SDK gráfico C de Debian trixie
run pkg deb-add gcc-14 libc6-dev binutils pkgconf libwayland-dev libwayland-bin wayland-protocols libcairo2-dev
run pkg deb-add libgtk-4-dev dbus dbus-bin fonts-cantarell librsvg2-common gsettings-desktop-schemas libglib2.0-bin
run /usr/bin/glib-compile-schemas /usr/share/glib-2.0/schemas

# 2. Compilar ambas aplicaciones gráficas dentro de Portix OS
run /bin/bash /usr/src/linux-gui/build.sh

# 3. Iniciar bus D-Bus de sesión y ejecutar cada aplicación en portix-wm
run portix-bus
run portix-wm --wayland-exec /usr/local/bin/portix-wl-studio
run portix-wm --wayland-exec /usr/local/bin/portix-gtk4-studio
```

`build.sh` usa bash y las órdenes de la base (coreutils, grep); no hace falta busybox. Los
pasos 1 y 2 se probaron así en QEMU con `99a44b4` (T-150): los dos binarios compilan y enlazan.
Las sondas `scripts/probe_compile_gui_linux.py` y `scripts/probe_gui_linux_ecosystem.py` siguen
lanzándolo con `busybox sh`, que también vale: el guion no usa nada propio de bash.

---

## Certificación automatizada en QEMU

Las sondas `sonda_dbus_bus.py` y `sonda_t006_gtk4.py` no las lanzaba ningún job y T-222 las borró
(RFC-0024, regla 11); sus filas quedan como resultado medido y el guion se recupera con
`git show 355ffa1:scripts/<sonda>`. Las otras dos las ejecuta `gui-probe.yml`.

| Sonda | Resultado | Evidencia verificada |
|---|---|---|
| `scripts/sonda_dbus_bus.py` | **PASS (5/5, rc=0)** | `1_bus_arranca=True 2_nodo_en_vfs=True 3_cliente_dbus=True 4_gtk_frame=True 4b_sin_aviso_bus=True` (`app_id=org.gtk.WidgetFactory4`) |
| `scripts/probe_t006_wayland.py` | **PASS (rc=0)** | `weston-simple-shm` compone `wl_shm` no uniforme y cierra con `status=0` |
| `scripts/sonda_t006_gtk4.py` | **PASS (rc=0)** | `gtk4-widget-factory` compone `wl_shm`, cambia a tema oscuro (`Ctrl+D`) y cierra con `Ctrl+Q` (`status=0`) |
| `scripts/probe_compile_gui_linux.py` | **PASS (6/6, rc=0)** | `1_sdk_instalado=True 2_compilacion_wayland_cairo=True 3_compilacion_gtk4_dbus=True 4_bus_sesion_activo=True 5_ejecucion_wayland_cairo=True 6_ejecucion_gtk4_studio=True` |

## El ecosistema completo en la CI (T-109)

`scripts/probe_gui_linux_ecosystem.py` (Qt6 con CMake, SDL2 con Meson, EGL/GLES2,
multiventana con portapapeles, resize y cierre, GTK4 con `GSK_RENDERER=gl`) compila
Qt6 dentro de Portix y necesita KVM, así que corre en la CI:

- **Dónde:** el workflow [`gui-probe.yml`](../.github/workflows/gui-probe.yml), con el
  guion `scripts/ci_gui_probe.sh`.
- **Cuándo:** a mano, con «[gui probe]» en el commit y cada domingo sobre master.
- **Resultado:**
  - Las capturas, el serie y el log van al artefacto `sonda-gui-<commit>`.
  - Cada captura tiene que mostrar algo: 16 colores distintos o más
    (`scripts/capture_png.py`).
  - Las mediciones salen como anotaciones del run.
- **Capturas del repositorio:** las de
  [`docs/evidencias/ecosistema-gui-linux/`](evidencias/ecosistema-gui-linux/LEEME.md) son
  de la v2.0.0.
