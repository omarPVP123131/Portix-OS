# Portix OS — Estado y distancia a un OS completo (actualizado 2026-11-28)

Versión **2.1.0 «Chronos»** (rama `master`, tag `v2.1.0`). Hito 2 cerrado: sonda
del ecosistema GUI **8/8** y recertificación **3860/3860/0**. El análisis original
es del 2026-11-23 (rama `hito2-ecosistema-reintegracion`, HEAD `b3fdbef`); las
filas que han cambiado desde entonces se marcan con la fecha.

---

## 1. Qué tenemos HOY (hechos medidos, no promesas)

### Núcleo (certificado)
- Kernel propio en Rust (x86_64): procesos (fork/exec/señales), VM con COW, demand
  paging y swap, ext2, red completa (TCP/UDP/IPv6 con SLAAC real, sockets, RA/DAD),
  PTY/stty, epoll/timerfd, DRM/KMS (`/dev/dri/card0` + `portix-vbe`).
- Suite de certificación: 3860/3860/0 en dos runs seguidos. Estabilidad de base: alta.
- **Defectos abiertos conocidos** (todos con repro): `posix_spawn: Bad address`,
  intermitencia ATA/PID 1, `set_window_geometry`/`wl_shm_pool.resize` sin
  implementar, keymap US fija, MAP_FIXED memfd EINVAL. **Cerrados antes de
  v2.0.0:** la familia del exit-deadlock tras COW
  (`docs/DEFECTO_EXIT_DEADLOCK_COW.md`) y `sin_acuse: 3` del shootdown de TLB.

### Compatibilidad Linux (la joya estratégica)
- **Corre .debs reales de Debian trixie**: glibc (ld-linux + libc.so.6) ejecuta
  binarios GNU sin emulación; `pkg deb-add` los instala verificando SHA-256 del índice.
- 56 paquetes Debian instalados (deb56.log): gcc-14, g++-14, cmake 3.31.6, meson,
  ninja, Qt6 base, GTK4, SDL2, EGL/GLES/Mesa, wayland, cairo, fontconfig…
- CPython, bash (login shell), busybox, coreutils.
- **2026-11-28:** bash 5.2 y nano 8.4 vienen **preinstalados** en la imagen y
  el escritorio abre una terminal xterm real (`docs/BASH_Y_TERMINAL.md`); desde
  ella `pkg deb-add tcc libc6-dev` deja un compilador C funcionando.

### Escritorio gráfico (Hito 2 — cerrado en v2.0.0)

Escritorio CHRONOS del sistema (screendump real del framebuffer durante la
demostración en vivo; el núcleo dibuja el escritorio y `portix-wm` compone
encima las ventanas de los clientes):

![Escritorio de Portix OS](evidencias/demo/demo-escritorio.png)
- `portix-wm`: **compositor Wayland real** (xdg-shell, wl_shm memfd+SCM_RIGHTS,
  wl_seat XKB→PTY/puntero, clipboard bidireccional, viewporter, 4 ventanas,
  resize/cierre). Clientes verificados: weston-simple-shm, weston-terminal,
  gtk4-widget-factory.
- Toolkits que compilan **dentro del invitado** y arrancan en portix-wm:
  - GTK4 + Cairo (C, make) → `portix-gtk4-studio`, `portix-wl-studio`
  - **Qt6 Widgets con CMake+Ninja+AUTOMOC** → `portix-qt6-studio` (link OK)
  - SDL2 con Meson → `portix-sdl2-studio`
  - EGL/GLES2 (Mesa llvmpipe) → `portix-egl-studio`
- 60+ herramientas propias en `userland/bin` (dbg, strace, top, ssh/sshd, wasm,
  doom, wp-demo, winclient, Portix-Store…).

### Infraestructura
- Sonda de certificación Fase C (`scripts/sonda_ecosistema_gui_linux.py`) con
  arnés de windows sincronizado: **8/8 fases en verde** (2026-11-28), capturas
  en `docs/evidencias/ecosistema-gui-linux/`.
- Suite completa de extremo a extremo certificada: **3860/3860, 0 fallos**
  (dos ciclos en v1.0.0 y recertificación en v2.0.0; registros en Drive).
- **2026-11-28:** CI (`.github/workflows/build.yml`) que construye todas las
  imágenes y el código fuente y los adjunta a las releases.
- Imágenes con SHA-256: `portix.img`, `eco_sdk.img` (SDK precargado, `--reuse`),
  `eco_work.img` (SDK + kernel actual). Politica de imagenes y versionado en
  `docs/VERSIONADO.md`.

---

## 2. Qué tan lejos estamos — análisis por perfil

### Criterio global
En franqueza: esto ya **no es un experimento** — es un OS que arranca, tiene red,
sistema de ficheros, multitarea, shell, tienda de paquetes y un compositor Wayland
que corre toolkits reales. Pero **todavía no es un OS para usar a diario**.
Estimación global honesta: **~35 % de un OS de escritorio completo y usable**,
**~60 % de un OS de servidor/desarrollo CLI**, y el núcleo por sí solo está al
**~80 %** de lo que un POSIX básico exige (pero con defectos que bloquean cargas
pesadas, que es justo lo que estamos cazando).

### a) Usuario cotidiano (casa: archivos, web, ofimática) — ~15-20 %
| Necesidad | Estado |
|---|---|
| Shell/terminal usable | OK bash + nano preinstalados, terminal real desde el escritorio (icono Terminal / Ctrl+Alt+T), PTY, weston-terminal |
| Gestor de archivos | X **no existe** (ni CLI `mc`/`ranger` ni GUI) |
| Navegador web | X no existe (el trabajo más lejano: WebKit/Blink es enorme) |
| Ofimática | X (a favor: los .deb de Debian/LibreOffice *podrían* arrancar si la compatibilidad madura) |
| Reproductor/visor imágenes | X parcial (hay demos gráficas; falta un visor real) |
| Audio/impresión/WiFi/USB | X sin pila de audio visible, sin CUPS, sin gestión WiFi GUI |
| Tienda de apps | Medio Portix-Store CLI existe; sin GUI ni catálogo real |
| Instalador/configuración del sistema | Medio (2026-11-28, v2.1.0): `portix.img` y `portix.iso` arrancan en BIOS y UEFI; la ISO tiene persistencia opcional e `install N` (orden de texto, probada en QEMU con IDE); sin instalador gráfico |

**Lo que falta aquí es sobre todo APLICACIÓN, no kernel.** El atajo realista es la
capa de compatibilidad Debian: en vez de escribir un gestor de archivos, portar uno
GTK4 ligero (p. ej. pcmanfm-gtk3 o un FM mínimo en GTK4) y un visor de imágenes.
El navegador sigue siendo el muro: meses de trabajo en solitario, o portar Netsurf/
Dillo (viabilidad media), o asumirlo como fase tardía.

### b) Desarrollador (compilar, depurar, versionar) — ~55-65 %
| Necesidad | Estado |
|---|---|
| Toolchain C/C++ completo in-guest | OK gcc-14/g++-14, make, cmake, meson, ninja, pkg-config |
| Compilar Qt6/GTK4/SDL2 apps dentro del OS | OK **probado esta semana** (MEDICION 2/3a) |
| Editor | OK nano 8.4 preinstalado (2026-11-28); vim vía `pkg deb-add`, no probado |
| git | X (debería instalarse como .deb; pendiente de probar) |
| Depurador | Medio `dbg` propio + gdb vía .deb probable |
| Python | Medio CPython corre; ecosistema pip sin verificar |
| Terminal multiplexada, ssh | OK ssh/sshd propios |

**Este es hoy el perfil más fuerte y el que mejor justifica el proyecto**: un dev
de sistemas ya puede trabajar en el OS, y con git+editor resueltos (ambos vía
compatibilidad .deb) el perfil queda prácticamente cerrado.

### c) Escritorio gráfico avanzado — ~30-40 %
| Necesidad | Estado |
|---|---|
| Compositor Wayland con ventanas reales | OK portix-wm (xdg-shell, seat, clipboard, resize) |
| GTK4/Qt6/SDL2 corriendo | OK sonda 8/8: multiventana, EGL 120 fps, GSK_RENDERER=gl (v2.0.0) |
| Shell de escritorio (barra, menús, escritorio, notificaciones) | X **no existe** (roadmap 300: "shell GNOME-style") |
| Aceleración GPU | X llvmpipe software; sin Vulkan/dmabuf/PRIME (roadmap 1501-1800) |
| Multi-monitor, escalado HiDPI, HDR | X (roadmap: HDR10+multimonitor) |
| XWayland (apps X11) | X planificado |
| Decoraciones/tema/polish | Medio básicos (cierre/resize); sin theming |

**El compositor es real pero es un "plano" sin muebles**: falta el shell (barra de
tareas, lanzador, bandeja, switcher), que es trabajo de UI puro, y la aceleración
gráfica, que es trabajo de driver/pipeline (Vulkan) y es lo más largo del roadmap.

---

## 3. Camino más corto a "OS que un usuario podría usar" (orden recomendado)

1. ~~**Cerrar los defectos del kernel** (exit-deadlock, TLB)~~ — hecho antes de
   v2.0.0; queda `posix_spawn`.
2. ~~**Fase C steps 3-8** de la sonda~~ — hecho: 8/8 en v2.0.0.
3. **Gestor de archivos + git** (portados como .debs/GTK4): cierra el perfil
   dev. El editor (nano) y la terminal ya vienen en la imagen desde 2.0.x.
4. **Shell de escritorio** (barra+menú+launcher+bandeja sobre portix-wm): el salto
   de "compositor" a "escritorio".
5. **Terminal + configuración (red/fecha/tema) + Portix-Store GUI**: sistema usable
   para tareas básicas.
6. **Visor de imágenes, reproductor, bloc de notas** (apps GTK4 pequeñas).
7. **Navegador** (Netsurf/Dillo primero; WebKit solo si hay presupuesto de meses).
8. **Aceleración GPU (Vulkan/dmabuf) y multi-monitor** (roadmap 300 fases 1501-1800).

Con 1-5 completados (todo factible con lo que ya existe como base), el sistema
merece ya el nombre de "OS de escritorio funcional para uso ligero". Con 6-7,
"OS cotidiano creíble". El 8 es el diferenciador de gama alta.

---

## 4. Inventario de respaldos (carpeta Drive `0AIusRJxYqU2GUk9PVA`)

- `DEFECTO_EXIT_DEADLOCK_COW.md` (v3) — defecto bloqueante con evidencia.
- `serial_v7_qt6_hang_ninja.log` — serial completo del deadlock (fase Qt6 [1/5..5/5]).
- `sonda_v8_python_log.txt` — log de la v8 (MEDICION 0/1/2 = True).
- Este documento + `portix-hito2-b3fdbef.bundle` (todo el historial git).
- Anteriores: informe Hito 1/2 (`1kt0rYQrIJBlHCm98IABGbjJ04CI1GQSO`),
  bundle `portix-hito2-04f11fd.bundle`.

## 5. Siguiente paso inmediato

Recertificar la suite 3860 sobre la imagen 2.0.x con bash/nano y la terminal
del escritorio; después, scrollback y distribución de teclado en la terminal,
git y un gestor de archivos vía `.deb`, y el roadmap Wayland híbrido.
