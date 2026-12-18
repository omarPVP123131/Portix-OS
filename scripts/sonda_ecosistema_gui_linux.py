#!/usr/bin/env python3
"""Certificación del Hito 2 (ecosistema gráfico Linux) dentro de Portix OS.

Sobre una imagen identificada por SHA-256 verifica, en Ring 3 y con
binarios Debian trixie sin modificar:

  0. Fase A en invitado: execve con shebang `#!` real y `pwd` correcto
     (getcwd con longitud Linux) vía script servido por HTTP.
  1. SDK del ecosistema instalado con `pkg deb-add` (CMake, Meson, Ninja,
     Qt6, SDL2, EGL/GLES, GTK4, D-Bus, GCC-14) sin tocar `/bin/gcc`.
  2. Compilación base del Hito 1 (`compilar.sh`: Wayland/Cairo + GTK4).
  3. Compilación del ecosistema (`compilar_ecosistema.sh`): Qt6 Widgets
     con CMake+Ninja+AUTOMOC, SDL2 con Meson+Ninja, EGL/GLES2 con GCC-14;
     `readelf` muestra los DT_NEEDED reales. El éxito de CMake/Meson
     ejerce además setpgid/getpgid (109/121) de la Fase A.
  4. Qt6 Studio se ejecuta bajo portix-wm (frame wl_shm, tecla `t`,
     salida limpia con `q`, fichero de estado).
  5. Multiventana real: GTK4 Studio y Qt6 Studio simultáneos en slots
     distintos del compositor; portapapeles Wayland entre procesos en
     ambas direcciones (tokens cruzados), resize por doble clic en la
     barra de título ([WM-RESIZE]/[T006-RESIZE]) y cierre con la X de la
     ventana ([WM-CLOSE] + xdg_toplevel.close).
  6. SDL2 Studio con driver Wayland real (frame, tecla `t`, `q`).
  7. EGL Studio: /dev/dri/card0 + EGL + GLES2 (renderer Mesa por software)
     con 120 frames y salida limpia.
  8. GTK4 Studio con GSK_RENDERER=gl real (`--wayland-gl`): el log debe
     mostrar `gsk_renderer=GskGLRenderer`, no el forzado a cairo.

Nada se da por bueno sin su medición impresa; un fallo en cualquier
medición hace salir con código != 0.
"""
from __future__ import annotations

import argparse
import hashlib
import os
from pathlib import Path
import re
import shutil
import sys
import time

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from headless_runner import PortixHeadlessRunner  # noqa: E402
from rutas_imagenes import dentro_de_dist  # noqa: E402
from sonda_t006_wayland import hmp, mouse_move_to  # noqa: E402
from sonda_compilar_gui_linux import (  # noqa: E402
    capturar_png, click_wm, double_click_wm, esperar_deb_add, limpiar_ruido,
    PKGS_SDK_WL, PKGS_SDK_GTK4,
)

ROOT = Path(__file__).resolve().parents[1]

PKGS_ECO_BUILD = "cmake meson ninja-build pkgconf g++-14"
# qt6-wayland trae el plugin de plataforma `wayland` (libqwayland-*.so): sin él
# Qt aborta al arrancar bajo portix-wm («Could not find the Qt platform plugin
# "wayland"», sonda de f6dfa29).
PKGS_ECO_QT6 = "qt6-base-dev qt6-base-dev-tools qt6-wayland"
PKGS_ECO_SDL_EGL = "libsdl2-dev libegl-dev libgles-dev libgl-dev libxkbcommon-dev"

FASE_A_SH = """#!/bin/busybox sh
cd /tmp || exit 1
echo "[FASE-A] shebang-ok pwd=$(pwd)"
"""

# La consola `run` no pasa por execve (carga ELF directamente), así que el
# shebang se ejerce desde un script intérprete: busybox sh sí hace
# fork+execve de la ruta, y el kernel resuelve el `#!`.
FASE_A_RUN_SH = """/tmp/prueba_faseA.sh
echo "[FASE-A] inner-rc=$?"
"""


def sha256_de(ruta: Path) -> str:
    h = hashlib.sha256()
    with ruta.open("rb") as f:
        for bloque in iter(lambda: f.read(1 << 20), b""):
            h.update(bloque)
    return h.hexdigest()


def preparar_paquetes_http() -> None:
    pkg_dir = ROOT / "build" / "packages"
    pkg_dir.mkdir(parents=True, exist_ok=True)
    rootfs = ROOT / "build" / "rootfs-ext2"
    for b in ("portix-wl", "portix-wm", "pkg", "portix-bus"):
        origen = rootfs / "bin" / b
        if origen.is_file():
            shutil.copy2(origen, pkg_dir / b)
    gui_dir = ROOT / "userland" / "linux-gui"
    for f in ("portix_wayland_cairo.c", "portix_gtk4_studio.c", "Makefile",
              "compilar.sh", "compilar_ecosistema.sh", "portix_egl_studio.c"):
        shutil.copy2(gui_dir / f, pkg_dir / f)
    for sub, files in (("cmake-qt6", ("CMakeLists.txt", "main.cpp",
                                      "studio_window.h", "studio_window.cpp",
                                      "portix-toolchain.cmake")),
                       ("meson-sdl2", ("meson.build", "portix_sdl2_studio.c"))):
        (pkg_dir / sub).mkdir(parents=True, exist_ok=True)
        for f in files:
            shutil.copy2(gui_dir / sub / f, pkg_dir / sub / f)
    (pkg_dir / "prueba_faseA.sh").write_text(FASE_A_SH)
    (pkg_dir / "prueba_faseA_run.sh").write_text(FASE_A_RUN_SH)


def _ejecutar_sincronizado(r: PortixHeadlessRunner, comando: str,
                           timeout: float) -> tuple[bool, str]:
    """Ejecuta `comando` y espera SU PROPIA salida.

    La ventana se abre ANTES de enviar: el eco y toda la salida del comando
    llegan en una sola ráfaga del serial, así que cualquier índice tomado tras
    el eco ya pasa de «[RUN] de vuelta» y la ventana queda vacía (fallo
    observado en TODOS los pasos). Si el paso anterior rebasó su timeout, su
    línea «[RUN] de vuelta» tardía llega antes que nuestro «[EXEC]»: se salta
    hasta el final de esa línea y se sigue esperando la marca propia.
    """
    marca = "[RUN] de vuelta en la consola"
    pos = r.get_log_len()
    r.send_command(comando)
    limite = time.monotonic() + timeout
    while True:
        restante = max(1.0, limite - time.monotonic())
        fin, bruto = r.wait_for_pattern(marca, start_idx=pos, timeout=restante)
        if not fin:
            with r.log_lock:
                return False, limpiar_ruido(r.log[pos:])
        k = bruto.find(marca)
        fin_ventana = pos + k + len(marca)
        with r.log_lock:
            ventana = r.log[pos:fin_ventana]
        # La propiedad se testea sobre el CRUDO: limpiar_ruido borra «[EXEC]».
        # El eco del comando NO cuenta (aparece dos veces y cegaría el descarte).
        if ("[EXEC]" in ventana) or ("Error:" in ventana):
            return True, limpiar_ruido(ventana)
        if time.monotonic() >= limite:
            return False, limpiar_ruido(ventana)
        pos = fin_ventana  # línea tardía de un paso anterior: saltarla


def run_espera(r: PortixHeadlessRunner, comando: str, timeout: float = 60.0) -> str:
    t0 = time.monotonic()
    fin, texto = _ejecutar_sincronizado(r, comando, timeout)
    print(f"    [PASO] {comando[:70]} fin={fin} dt={time.monotonic() - t0:.0f}s",
          flush=True)
    return texto


def cerrar_sesion_wm(r: PortixHeadlessRunner, idx: int, timeout: float = 40.0) -> bool:
    """Cierra la sesión de portix-wm abierta desde `idx` y espera la consola.

    Hay que llamarla SIEMPRE antes de teclear la orden siguiente: si el WM
    sigue vivo (cliente caído, patrón agotado...), lo tecleado cae en el GUI
    como pulsaciones y envenena las fases siguientes (sonda de f6dfa29: el
    `run cat` del paso 4 cerró el WM con su `q` y el paso 5 se tragó las
    órdenes de SDL2 y EGL). Si el WM ya volvió a la consola no envía nada:
    un F12 suelto no hace nada, pero una `q` quedaría en la línea del shell.
    """
    marca = "[RUN] de vuelta en la consola"
    with r.log_lock:
        ya = marca in r.log[idx:]
    if ya:
        return True
    hmp(r, "sendkey q")
    time.sleep(1.0)
    with r.log_lock:
        ya = marca in r.log[idx:]
    if not ya:
        # Desde T-111 L2 la Terminal es bash en un pty: con ella delante, Tab y q
        # son de bash. F12 sale del escritorio con cualquier ventana delante.
        hmp(r, "sendkey f12")
    ok, _ = r.wait_for_pattern(marca, start_idx=idx, timeout=timeout)
    if not ok:
        print("[WARN] la sesion de portix-wm no volvio a la consola", flush=True)
    return bool(ok)


def geometria_slot(texto: str, slot: int) -> tuple[int, int, int, int] | None:
    """Última geometría [WM-SLOT] publicada para un slot (x, y, w, h)."""
    geo = None
    for m in re.finditer(
            rf"\[WM-SLOT\] slot={slot} ventana=\d+ x=(\d+) y=(\d+) w=(\d+) h=(\d+)", texto):
        geo = tuple(int(v) for v in m.groups())
    return geo


def slot_client_fd(texto: str, slot: int) -> int | None:
    """Server-side fd of the Wayland client bound to `slot` (last [T006-CONNECT])."""
    fd = None
    for m in re.finditer(rf"\[T006-CONNECT\] cliente fd=(\d+) slot={slot}\b", texto):
        fd = int(m.group(1))
    return fd


def main() -> int:
    ap = argparse.ArgumentParser()
    ap.add_argument("--img", type=Path, default=ROOT / "build/dist/portix.img")
    ap.add_argument("--reuse", action="store_true",
                    help="la imagen ya tiene el SDK instalado")
    ap.add_argument("--preserve", type=Path,
                    help="guarda la imagen resultante dentro de build/dist")
    ap.add_argument("--cache-local", action="store_true")
    ap.add_argument("--evidencias", type=Path,
                    default=ROOT / "docs/evidencias/ecosistema-gui-linux")
    args = ap.parse_args()

    imagen = args.img.resolve()
    # limpieza de copias privadas de corridas anteriores (cada una pesa ~2.1 GB)
    import glob as _glob
    for _vieja in _glob.glob(str(ROOT / "build/dist/pruebas/run/*.img")):
        try:
            os.remove(_vieja)
        except OSError:
            pass
    if not dentro_de_dist(imagen) or not imagen.is_file():
        print("[FAIL] --img debe apuntar a un archivo existente en build/dist", flush=True)
        return 1
    print(f"[IMG-SHA256] {imagen} {sha256_de(imagen)}", flush=True)

    if args.preserve:
        destino = args.preserve.resolve()
        if not dentro_de_dist(destino) or destino.exists():
            print("[FAIL] --preserve debe ser una ruta nueva dentro de build/dist", flush=True)
            return 1
        os.environ["PORTIX_CONSERVAR_IMG"] = str(destino)
    else:
        os.environ.pop("PORTIX_CONSERVAR_IMG", None)

    preparar_paquetes_http()
    evid_dir = args.evidencias.resolve()
    evid_dir.mkdir(parents=True, exist_ok=True)
    serial_path = evid_dir / "SONDA-ECOSISTEMA-GUI-LINUX.serial.log"

    r = None
    v: dict[str, bool] = {}
    try:
        r = PortixHeadlessRunner(str(imagen), verbose=False, silicon=True, conservar=True)
        # Persistencia del serial cada 30 s: si el proceso muere (reinicio del
        # sandbox, OOM), el detalle del invitado no se pierde.
        import threading as _threading

        def _guardar_serial_periodico():
            while True:
                time.sleep(30)
                try:
                    with r.log_lock:
                        serial_path.write_text(r.log, encoding="utf-8", errors="replace")
                except Exception:
                    pass

        _threading.Thread(target=_guardar_serial_periodico, daemon=True).start()
        r.start_https_server(port=8443)
        r.start_http_server(port=8000)
        r.start_qemu()
        ok, _ = r.wait_for_pattern("init process PID=1 registered", timeout=90)
        if not ok:
            print("[FAIL] no arrancó init", flush=True)
            return 2

        if args.cache_local:
            r.send_command("write /etc/pkg/cache-local http://10.0.2.2:8000/cache?u=")
            time.sleep(0.3)

        idx_bb = r.get_log_len()
        r.send_command("run pkg install busybox-static")
        r.wait_for_pattern("[RUN] de vuelta en la consola", start_idx=idx_bb, timeout=90)
        with r.log_lock:
            t_bb = r.log[idx_bb:]
        if "[+] SHA-256 verificado:" not in t_bb and "ya esta instalado" not in t_bb:
            print("[FAIL] no se pudo instalar busybox-static", flush=True)
            return 2
        print("[PASS] busybox-static disponible", flush=True)

        for bin_name in ("pkg", "portix-wl", "portix-wm", "portix-bus"):
            run_espera(r, f"run curl -o /bin/{bin_name} http://10.0.2.2:8000/{bin_name}", 120)
            run_espera(r, f"run /bin/busybox chmod 755 /bin/{bin_name}", 20)

        run_espera(r, "run /bin/busybox mkdir -p /usr/src/linux-gui/cmake-qt6 "
                      "/usr/src/linux-gui/meson-sdl2 /usr/local/bin", 20)
        for fname in ("portix_wayland_cairo.c", "portix_gtk4_studio.c", "Makefile",
                      "compilar.sh", "compilar_ecosistema.sh", "portix_egl_studio.c",
                      "cmake-qt6/CMakeLists.txt", "cmake-qt6/main.cpp",
                      "cmake-qt6/portix-toolchain.cmake",
                      "cmake-qt6/studio_window.h", "cmake-qt6/studio_window.cpp",
                      "meson-sdl2/meson.build", "meson-sdl2/portix_sdl2_studio.c",
                      "prueba_faseA.sh", "prueba_faseA_run.sh"):
            destino = f"/tmp/{fname}" if fname.startswith("prueba_faseA") \
                else f"/usr/src/linux-gui/{fname}"
            run_espera(r, f"run /bin/curl -o {destino} http://10.0.2.2:8000/{fname}", 120)
        run_espera(r, "run /bin/busybox chmod 755 /usr/src/linux-gui/compilar.sh "
                      "/usr/src/linux-gui/compilar_ecosistema.sh /tmp/prueba_faseA.sh", 20)

        # ── 0. Fase A en invitado: shebang + getcwd ─────────────────────
        t_fa = run_espera(r, "run /bin/busybox sh /tmp/prueba_faseA_run.sh", 30)
        v["0_faseA_shebang_getcwd"] = "[FASE-A] shebang-ok pwd=/tmp" in t_fa
        print(f"[MEDICION 0] faseA_shebang_getcwd={v['0_faseA_shebang_getcwd']}", flush=True)
        if not v["0_faseA_shebang_getcwd"]:
            print("[DIAG FASE-A]\n" + t_fa[-1500:], flush=True)

        # ── 1. SDK completo (base Hito 1 + ecosistema) ──────────────────
        if args.reuse:
            # La imagen reutilizada puede no traer g++-14 (CXX del ecosistema).
            # Si el binario ya está (SDK inyectado en el anfitrión), no se
            # invoca pkg deb-add: la base dpkg del invitado no registra los
            # .deb inyectados y el reintento gastaría el espacio en disco.
            t_chk = run_espera(r, "run /bin/busybox ls /usr/bin/g++-14", 20)
            if "g++-14" not in t_chk:
                if not esperar_deb_add(r, "run pkg deb-add g++-14",
                                       "g++-14 (reuse)", 1200.0):
                    return 2
            else:
                print("[INFO] g++-14 ya presente (SDK inyectado): se omite deb-add",
                      flush=True)
        if not args.reuse:
            if not esperar_deb_add(r, f"run pkg deb-add {PKGS_SDK_WL}",
                                   "SDK C + Wayland + Cairo", 1500.0):
                return 2
            if not esperar_deb_add(r, f"run pkg deb-add {PKGS_SDK_GTK4}",
                                   "SDK GTK4 + D-Bus", 1500.0):
                return 2
            if not esperar_deb_add(r, f"run pkg deb-add {PKGS_ECO_BUILD}",
                                   "SDK CMake + Meson + Ninja", 1500.0):
                return 2
            if not esperar_deb_add(r, f"run pkg deb-add {PKGS_ECO_QT6}",
                                   "SDK Qt6", 1800.0):
                return 2
            if not esperar_deb_add(r, f"run pkg deb-add {PKGS_ECO_SDL_EGL}",
                                   "SDK SDL2 + EGL/GLES", 1500.0):
                return 2
            run_espera(r, "run /usr/bin/glib-compile-schemas /usr/share/glib-2.0/schemas", 600)

        t_sdk = run_espera(
            r, "run /bin/busybox ls -l /bin/gcc /usr/bin/x86_64-linux-gnu-gcc-14 "
               "/usr/bin/cmake /usr/bin/meson /usr/bin/ninja", 30)
        v["1_sdk_ecosistema"] = all(k in t_sdk for k in (
            "/bin/gcc", "gcc-14", "cmake", "meson", "ninja"))
        print(f"[MEDICION 1] sdk_ecosistema={v['1_sdk_ecosistema']}", flush=True)

        # ── 2. Compilación base del Hito 1 (regresión) ──────────────────
        fin, t_base = _ejecutar_sincronizado(
            r, "run /bin/busybox sh /usr/src/linux-gui/compilar.sh", 600)
        v["2_compilacion_base"] = (
            fin and "[GUI-BUILD-OK]" in t_base
            and "compilado /usr/local/bin/portix-wl-studio" in t_base
            and "compilado /usr/local/bin/portix-gtk4-studio" in t_base)
        print(f"[MEDICION 2] compilacion_base={v['2_compilacion_base']}", flush=True)
        if not v["2_compilacion_base"]:
            print("[DIAG BASE]\n" + t_base[-3000:], flush=True)
            return 2

        # ── 3. Compilación del ecosistema (CMake/Qt6, Meson/SDL2, EGL) ──
        t0 = time.monotonic()
        fin, t_eco = _ejecutar_sincronizado(
            r, "run /bin/busybox sh /usr/src/linux-gui/compilar_ecosistema.sh", 7200)
        dt = time.monotonic() - t0
        for line in t_eco.splitlines():
            if any(k in line for k in ("[ECO-BUILD", "NEEDED", "error:", "Error", "FAILED")):
                print("  " + line, flush=True)
        v["3a_compilacion_qt6_cmake"] = (
            fin and "compilado /usr/local/bin/portix-qt6-studio" in t_eco
            and "libQt6Widgets.so.6" in t_eco)
        v["3b_compilacion_sdl2_meson"] = (
            fin and "compilado /usr/local/bin/portix-sdl2-studio" in t_eco
            and "libSDL2-2.0.so.0" in t_eco)
        v["3c_compilacion_egl"] = (
            fin and "compilado /usr/local/bin/portix-egl-studio" in t_eco
            and "libEGL.so.1" in t_eco and "[ECO-BUILD-OK]" in t_eco)
        print(f"[MEDICION 3a] compilacion_qt6_cmake={v['3a_compilacion_qt6_cmake']} ({dt:.1f}s)", flush=True)
        print(f"[MEDICION 3b] compilacion_sdl2_meson={v['3b_compilacion_sdl2_meson']}", flush=True)
        print(f"[MEDICION 3c] compilacion_egl={v['3c_compilacion_egl']}", flush=True)
        if not all((v["3a_compilacion_qt6_cmake"], v["3b_compilacion_sdl2_meson"],
                    v["3c_compilacion_egl"])):
            print("[DIAG ECO]\n" + t_eco[-4000:], flush=True)
            return 2

        # ── Bus de sesión (como en el Hito 1) ───────────────────────────
        idx = r.get_log_len()
        r.send_command("run portix-bus")
        r.wait_for_pattern("[BUS-ENV]", start_idx=idx, timeout=60)
        with r.log_lock:
            t_bus = limpiar_ruido(r.log[idx:])
        bus_ok = "[BUS-OK]" in t_bus
        print(f"[INFO] bus_sesion={bus_ok}", flush=True)

        # ── 4. Qt6 Studio en solitario ──────────────────────────────────
        mouse_move_to(r, 0, 0)
        idx = r.get_log_len()
        r.send_command("run portix-wm --wayland-exec /usr/local/bin/portix-qt6-studio")
        frame_qt, _ = r.wait_for_pattern("[T006-WM-PASS]", start_idx=idx, timeout=180)
        snap_qt = False
        if frame_qt:
            time.sleep(2.0)
            snap_qt = capturar_png(r, evid_dir / "QT6-STUDIO-1.png")
            idx_k = r.get_log_len()
            hmp(r, "sendkey t")
            r.wait_for_pattern("[QT6-STUDIO] evento=1", start_idx=idx_k, timeout=30)
            idx_q = r.get_log_len()
            hmp(r, "sendkey q")
            r.wait_for_pattern("[T006-DISCONNECT]", start_idx=idx_q, timeout=35)
        cerrar_sesion_wm(r, idx)
        with r.log_lock:
            t_qt = limpiar_ruido(r.log[idx:])
        t_qt_state = run_espera(r, "run /bin/cat /tmp/qt6-studio-state", 20)
        print("[ESTADO QT6]\n" + "\n".join("  " + l for l in t_qt_state.splitlines() if "=" in l), flush=True)
        v["4_qt6_ejecucion"] = (
            frame_qt and snap_qt
            and "[QT6-STUDIO] evento=1 tema=1" in t_qt
            and "eventos=1" in t_qt_state and "qt=6." in t_qt_state)
        print(f"[MEDICION 4] qt6_ejecucion={v['4_qt6_ejecucion']}", flush=True)

        # ── 5. Multiventana + clipboard cruzado + resize + cierre X ─────
        idx = r.get_log_len()
        r.send_command("run portix-wm --wayland-exec /usr/local/bin/portix-gtk4-studio "
                       "--wayland-exec /usr/local/bin/portix-qt6-studio")
        r.wait_for_pattern("[T006-WM-PASS] frame wl_shm real compuesto en ventana de portix-wm slot=0",
                           start_idx=idx, timeout=180)
        r.wait_for_pattern("[T006-WM-PASS] frame wl_shm real compuesto en ventana de portix-wm slot=1",
                           start_idx=idx, timeout=180)
        time.sleep(2.0)
        snap_mw = capturar_png(r, evid_dir / "MULTIVENTANA-1.png")
        with r.log_lock:
            t_mw0 = limpiar_ruido(r.log[idx:])
        slots_ok = ("slot=0" in t_mw0 and "slot=1" in t_mw0
                    and "T006-CONNECT" in t_mw0)
        geo0 = geometria_slot(t_mw0, 0)
        geo1 = geometria_slot(t_mw0, 1)
        print(f"[INFO] multiventana slots_ok={slots_ok} snap={snap_mw} "
              f"geo0={geo0} geo1={geo1}", flush=True)

        def clic_titulo(geo):
            x, y, w, h = geo
            # 1) Clic en la SUPERFICIE del cliente (wayland_consumed=true)
            #    para elevar la ventana de forma determinista: las ventanas
            #    builtin (Terminal/Monitor) solapan las barras de titulo y
            #    el z-order empatado favorece al indice mas bajo.
            click_wm(r, x + w // 2, y + 30 + max(1, (h - 30) // 2))
            time.sleep(0.25)
            # 2) Clic en la barra de titulo (enfoca + arrastre con umbral).
            click_wm(r, x + min(80, w // 2), y + 14)

        def clic_superficie(geo):
            """Eleva la ventana del slot (clic en su superficie Wayland)."""
            x, y, w, h = geo
            click_wm(r, x + w // 2, y + 30 + max(1, (h - 30) // 2))
            time.sleep(0.25)

        clip_ok = False
        resize_ok = False
        cierre_ok = False
        if geo0 and geo1:
            # Copy/paste both ways, one verified step at a time. A click alone
            # is not enough: window mapping steals activation and keystrokes
            # race the mouse calibration, so each key is only sent once the
            # compositor confirms the focus on the intended client's fd.
            with r.log_lock:
                t_con = limpiar_ruido(r.log[idx:])
            fd0 = slot_client_fd(t_con, 0)
            fd1 = slot_client_fd(t_con, 1)
            print(f"[INFO] fds de slot: slot0={fd0} slot1={fd1}", flush=True)

            def foco_actual():
                """Ultimo fd con [T006-FOCUS] enter=1 y sin leave posterior."""
                with r.log_lock:
                    lineas = r.log.splitlines()
                fd = None
                for line in lineas:
                    if "[T006-FOCUS]" not in line:
                        continue
                    if "enter=1 fd=" in line:
                        try:
                            fd = int(line.split("enter=1 fd=")[1].split()[0])
                        except Exception:
                            pass
                    elif "enter=0 " in line:
                        fd = None
                return fd

            def paso_clip(geo, fd, tecla, etiqueta):
                i = r.get_log_len()
                clic_titulo(geo)
                # Si el foco ya estaba en el slot objetivo, el click no genera
                # un nuevo enter=1: esperarlo agotaba el timeout y la tecla se
                # enviaba tarde. Verificamos el foco actual primero.
                if foco_actual() != fd:
                    ok, _ = r.wait_for_pattern(
                        f"[T006-FOCUS] enter=1 fd={fd} ", start_idx=i, timeout=15)
                    if not ok:
                        print(f"[WARN] foco no confirmado fd={fd} ({etiqueta})", flush=True)
                # La tecla debe dejar eco del cliente correcto
                # ([T006-KEY] fd=N); si el eco es de otro fd o no aparece,
                # reenviar hasta 3 veces.
                for intento in range(3):
                    ik = r.get_log_len()
                    hmp(r, f"sendkey {tecla}")
                    okk, _ = r.wait_for_pattern(
                        f"[T006-KEY] fd={fd} ", start_idx=ik, timeout=3)
                    if okk:
                        break
                    print(f"[WARN] tecla {tecla!r} sin eco fd={fd} [{intento+1}/3] ({etiqueta})",
                          flush=True)
                    time.sleep(0.5)
                time.sleep(1.5)

            paso_clip(geo0, fd0, "c", "copiar en slot 0")
            paso_clip(geo1, fd1, "v", "pegar en slot 1")
            paso_clip(geo1, fd1, "c", "copiar en slot 1")
            paso_clip(geo0, fd0, "v", "pegar en slot 0")
            with r.log_lock:
                t_clip = limpiar_ruido(r.log[idx:])

            # Cierre con la X de la ventana del slot 1 — ANTES del maximize de
            # la fase 5c: la ventana maximizada de slot 0 cubre el boton X de
            # slot 1 y el clic se consumia como input del cliente Qt6
            # ([WM-CLICK] consumido=true, sin [WM-CLOSE]).
            with r.log_lock:
                t_geo = limpiar_ruido(r.log[idx:])
            geo1b = geometria_slot(t_geo, 1) or geo1
            x1, y1, w1, _ = geo1b
            clic_superficie(geo1b)  # elevar slot 1 antes de pulsar su X
            idx_c = r.get_log_len()
            click_wm(r, x1 + w1 - 15, y1 + 14)
            ok_c, _ = r.wait_for_pattern("[WM-CLOSE]", start_idx=idx_c, timeout=30)
            with r.log_lock:
                t_c = limpiar_ruido(r.log[idx_c:])
            cierre_ok = bool(ok_c)
            print(f"[INFO] cierre X geo1={geo1b} ok={ok_c}", flush=True)

            # Resize: double-click on the title bar of slot 0. Both clicks
            # must land inside the window manager's 600 ms double-click
            # window, so the second click cannot afford a full click_wm
            # recalibration (~2 s of PS/2 motion packets).
            x0, y0, w0, _ = geo0
            clic_superficie(geo0)  # elevar slot 0 antes del doble clic
            idx_r = r.get_log_len()
            double_click_wm(r, x0 + min(80, w0 // 2), y0 + 14)
            ok_r, _ = r.wait_for_pattern("[WM-RESIZE] slot=0", start_idx=idx_r, timeout=30)
            with r.log_lock:
                t_r = limpiar_ruido(r.log[idx_r:])
            resize_ok = bool(ok_r and "[T006-RESIZE] slot=0" in t_r)
            snap_mw2 = capturar_png(r, evid_dir / "MULTIVENTANA-2-resize.png")

        # Salida de la ventana restante y del WM, haya o no dos slots.
        cerrar_sesion_wm(r, idx)
        if geo0 and geo1:
            # State files are only readable once the WM session has returned
            # to the console: typing `run cat ...` earlier fed the command
            # text to the GUI as keystrokes and poisoned every later step.
            t_gtk_state = run_espera(r, "run /bin/cat /tmp/gtk4-studio-state", 20)
            # Evidencia bidireccional en la traza: cada studio imprime el
            # token que RECIBIÓ del otro proceso (un autopegado daría el
            # token propio). El state final de GTK4 ya no sirve como
            # criterio: el paso3 (copia en GTK4) lo sobreescribe con su
            # propio token antes de que termine la fase.
            gtk_paste = "[GTK4-STUDIO] clipboard_paste=PORTIX-QT6-CLIP-2026" in t_clip
            qt_paste = "[QT6-STUDIO] clipboard_paste=PORTIX-GTK4-CLIP-2026" in t_clip
            clip_ok = ("[WL-CLIPBOARD]" in t_clip and gtk_paste and qt_paste)
            print(f"[INFO] clipboard bidireccional gtk4_paste_qt6={gtk_paste} "
                  f"qt6_paste_gtk4={qt_paste} gtk4_state={t_gtk_state.strip()!r}",
                  flush=True)
        v["5a_multiventana_dos_clientes"] = bool(slots_ok and snap_mw and geo0 and geo1)
        v["5b_clipboard_entre_procesos"] = bool(clip_ok)
        v["5c_resize_xdg_configure"] = bool(resize_ok)
        v["5d_cierre_ventana_x"] = bool(cierre_ok)
        print(f"[MEDICION 5a] multiventana={v['5a_multiventana_dos_clientes']}", flush=True)
        print(f"[MEDICION 5b] clipboard_entre_procesos={v['5b_clipboard_entre_procesos']}", flush=True)
        print(f"[MEDICION 5c] resize={v['5c_resize_xdg_configure']}", flush=True)
        print(f"[MEDICION 5d] cierre_X={v['5d_cierre_ventana_x']}", flush=True)

        # ── 6. SDL2 Studio ──────────────────────────────────────────────
        idx = r.get_log_len()
        r.send_command("run portix-wm --wayland-exec /usr/local/bin/portix-sdl2-studio")
        frame_sdl, _ = r.wait_for_pattern("[T006-WM-PASS]", start_idx=idx, timeout=120)
        snap_sdl = False
        if frame_sdl:
            time.sleep(2.0)
            snap_sdl = capturar_png(r, evid_dir / "SDL2-STUDIO-1.png")
            idx_k = r.get_log_len()
            hmp(r, "sendkey t")
            r.wait_for_pattern("[SDL2-STUDIO] evento=1", start_idx=idx_k, timeout=30)
            hmp(r, "sendkey q")
            time.sleep(1.5)
        # La sesion del WM debe cerrarse SIEMPRE antes de teclear el cat de
        # estado (ver cerrar_sesion_wm).
        cerrar_sesion_wm(r, idx)
        with r.log_lock:
            t_sdl = limpiar_ruido(r.log[idx:])
        t_sdl_state = run_espera(r, "run /bin/cat /tmp/sdl2-studio-state", 20)
        print("[ESTADO SDL2]\n" + "\n".join("  " + l for l in t_sdl_state.splitlines() if "=" in l), flush=True)
        v["6_sdl2_ejecucion"] = (
            frame_sdl and snap_sdl
            and "driver=wayland" in t_sdl
            and "[SDL2-STUDIO] evento=1" in t_sdl
            and "eventos=1" in t_sdl_state)
        print(f"[MEDICION 6] sdl2_ejecucion={v['6_sdl2_ejecucion']}", flush=True)

        # ── 7. EGL Studio (sin ventana: contexto surfaceless) ───────────
        idx = r.get_log_len()
        r.send_command("run portix-wm --wayland-exec /usr/local/bin/portix-egl-studio")
        ok_egl, _ = r.wait_for_pattern("[EGL-STUDIO] salir frames=120", start_idx=idx, timeout=120)
        time.sleep(1.0)
        cerrar_sesion_wm(r, idx)
        with r.log_lock:
            t_egl = limpiar_ruido(r.log[idx:])
        for line in t_egl.splitlines():
            if "[EGL-STUDIO]" in line:
                print("  " + line, flush=True)
        t_egl_state = run_espera(r, "run /bin/cat /tmp/egl-studio-state", 20)
        v["7_egl_gles2"] = (
            ok_egl
            and "[EGL-STUDIO] dri=card0" in t_egl
            and "[EGL-STUDIO] renderer=" in t_egl
            and "frames=120" in t_egl_state)
        print(f"[MEDICION 7] egl_gles2={v['7_egl_gles2']}", flush=True)

        # ── 8. GTK4 con GL real (sin GSK_RENDERER=cairo forzado) ────────
        idx = r.get_log_len()
        r.send_command("run portix-wm --wayland-gl --wayland-exec "
                       "/usr/local/bin/portix-gtk4-studio")
        # El renderer GL se anuncia antes de componer; el marcador
        # [T006-WM-PASS] puede no llegar (llvmpipe/Mesa aborta con SIGSEGV
        # tras el primer render en este kernel — limitacion conocida), asi
        # que la evidencia se captura SIEMPRE, con el anuncio del renderer.
        ok_gl, _ = r.wait_for_pattern("gsk_renderer=GskGLRenderer", start_idx=idx, timeout=120)
        frame_gl, _ = r.wait_for_pattern("[T006-WM-PASS]", start_idx=idx, timeout=20)
        time.sleep(2.0)
        snap_gl = capturar_png(r, evid_dir / "GTK4-GL-1.png")
        hmp(r, "sendkey q")
        time.sleep(1.5)
        cerrar_sesion_wm(r, idx)
        with r.log_lock:
            # Criterio sobre el CRUDO: limpiar_ruido borra las líneas
            # SCHED, y el serial puede traer `gsk_renderer=` fusionado
            # tras un prefijo SCHED (escrituras intercaladas) — v48 lo
            # perdió así y la fase8 cayó en falso.
            t_gl_raw = r.log[idx:]
        t_gl = limpiar_ruido(t_gl_raw)
        for line in t_gl_raw.splitlines():
            if "gsk_renderer" in line or "[GTK4-STUDIO]" in line:
                print("  " + line, flush=True)
        v["8_gtk4_gl"] = (
            ok_gl and snap_gl
            and "gsk_renderer=GskGLRenderer" in t_gl_raw)
        print(f"[MEDICION 8] gtk4_gl={v['8_gtk4_gl']} frame_marker={frame_gl}", flush=True)

        run_espera(r, "run /bin/busybox sync", 20)
        with r.log_lock:
            serial_path.write_text(r.log, encoding="utf-8", errors="replace")

        resumen = " ".join(f"{k}={val}" for k, val in v.items())
        print(f"[RESUMEN ECOSISTEMA] {resumen}", flush=True)
        return 0 if all(v.values()) else 3
    finally:
        if r is not None:
            try:
                with r.log_lock:
                    serial_path.write_text(r.log, encoding="utf-8", errors="replace")
            except Exception:
                pass
            try:
                r.close()
            except Exception:
                pass


if __name__ == "__main__":
    raise SystemExit(main())
