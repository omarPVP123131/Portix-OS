# Plan — Ecosistema gráfico Linux completo (Hito 2, reintegración)

> Estado al 2026-11-16: **Fase A integrada y verificada en host** en la rama
> `hito2-ecosistema-reintegracion`. El desarrollo original de este hito se
> perdió al vivir fuera del repo persistente; esta reintegración trabaja
> solo dentro de `/home/user/portix-os`, con commits por fase y respaldo en
> Drive `Portix-Os/respaldos-codigo`. Los artefactos pesados (imágenes,
> scratch QEMU) van fuera del árbol de código y se limpian al terminar.

## Objetivo
Que Portix compile y ejecute, en Ring 3 y con binarios de distro sin
modificar, el ecosistema gráfico/build completo: **Qt6 vía CMake+Ninja,
SDL2 vía Meson+Ninja, EGL/GLES2 (Mesa llvmpipe), multiventana real con
portapapeles Wayland entre procesos**, sobre la base ya certificada del
Hito 1 (Wayland + GTK4 + D-Bus de sesión).

## Fases
- **A. Kernel + shell (HECHA, sin certificar en invitado todavía):**
  getcwd devuelve longitud Linux; `setpgid/getpgid/getsid` (109/121/124),
  `epoll_create` (213) y `epoll_pwait` (281), io_uring (425-427) en
  `-ENOSYS` explícito; `execve` con shebang `#!` (cadena ≤ 4, argv
  reescrito) y restablecimiento de manejadores capturados a `SIG_DFL`;
  RamFs sin truncado de rutas (256 B / 512 ficheros); shell nativa con
  `:`/`true`/`false` y búsqueda en PATH. Verificación: ABI 167 Linux
  traducidas, suite host 503/503, build RC=0. Pendiente: sondas de
  invitado (pgid, shebang, CMake/Meson reales) en la fase de certificación.
- **B. Compositor/WM y estudios:** `portix-wl` (viewporter, decoraciones,
  clipboard `wl_data_device`, 4 slots, close/resize, GL), `portix-wm`
  multiventana, estudios Qt6/SDL2/EGL y `compilar_ecosistema.sh`.
- **C. Certificación:** `scripts/sonda_ecosistema_gui_linux.py` (SDK,
  compilación base+ecosistema, Qt6, multiventana+clipboard+resize+cierre X,
  SDL2, EGL, GTK4-GL) sobre imagen identificada por SHA-256; regresiones
  Wayland/GTK4/D-Bus/BIOS/UEFI y suite host completa.

## Regla de oro
Nada se anuncia como hecho sin sonda que pueda fallar, ejecutada sobre una
imagen identificada. Lo no certificado se declara no certificado.
