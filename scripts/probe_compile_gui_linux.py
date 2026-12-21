#!/usr/bin/env python3
"""Certificación extremo a extremo: compilación y ejecución nativa en Portix OS
de aplicaciones gráficas Linux reales (Wayland + Cairo y GTK4 + D-Bus).

Flujo verificado dentro de Portix OS (Ring 3, sin cruce desde el anfitrión):
  1. Instala el SDK gráfico Debian trixie (`gcc-14`, `libc6-dev`, `binutils`,
     `pkgconf`, `libwayland-dev`, `libwayland-bin`, `wayland-protocols`,
     `libcairo2-dev`, `libgtk-4-dev`, `dbus`, `dbus-bin`) conservando `/bin/gcc`.
  2. Ejecuta `/usr/src/linux-gui/build.sh` dentro de Portix OS:
     - `wayland-scanner` genera `xdg-shell-client-protocol.{h,c}`
     - `pkg-config` resuelve `wayland-client`, `cairo` y `gtk4`
     - `x86_64-linux-gnu-gcc-14 -O2 -Wall -Wextra -Werror` compila y enlaza
       `/usr/local/bin/portix-wl-studio` y `/usr/local/bin/portix-gtk4-studio`
     - `readelf` verifica `PT_INTERP` y `DT_NEEDED` de ambos ELF64.
  3. Levanta `portix-bus` (`dbus-daemon` real sobre `/tmp/dbus-0`).
  4. Ejecuta `portix-wm --wayland-exec /usr/local/bin/portix-wl-studio`:
     - Verifica `wl_output` v3 (`done=1`), `wl_shm_pool_resize` y primer frame
     - Inyecta tecla `t` y clic PS/2 en `(466, 490)` verificando cambio de hash
     - Cierra con clic PS/2 en `(698, 490)` (`status=0`) y lee `/tmp/wl-studio-state`.
  5. Ejecuta `portix-wm --wayland-exec /usr/local/bin/portix-gtk4-studio`:
     - Verifica conexión real a `dbus-daemon` (`dbus_conectado=1`, `:1.x`),
       ausencia de avisos de bus de sesión y primer frame `wl_shm`
     - Inyecta tecla `t` verificando cambio de tema CSS y nuevo hash de frame
     - Cierra con tecla `q` (`status=0`) y lee `/tmp/gtk4-studio-state`.
"""
from __future__ import annotations

import argparse
import os
from pathlib import Path
import re
import shutil
import sys
import time

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from capture_png import MIN_COLORS, valid_capture  # noqa: E402
from headless_runner import PortixHeadlessRunner  # noqa: E402
from image_paths import inside_dist  # noqa: E402
from probe_t006_wayland import hmp, mouse_move_to  # noqa: E402


def click_wm(r: PortixHeadlessRunner, x: int, y: int) -> None:
    """Calibra el cursor PS/2 con cadencia segura para no saturar el FIFO de 16 paquetes."""
    for _ in range(24):
        hmp(r, "mouse_move -50 -50")
        time.sleep(0.035)
    for axis, target in ((0, x), (1, y)):
        cur = 0
        while cur != target:
            step = max(-50, min(50, target - cur))
            dx, dy = (step, 0) if axis == 0 else (0, step)
            hmp(r, f"mouse_move {dx} {dy}")
            cur += step
            time.sleep(0.035)
    time.sleep(0.15)
    hmp(r, "mouse_button 1")
    time.sleep(0.25)
    hmp(r, "mouse_button 0")
    time.sleep(0.25)


def double_click_wm(r: PortixHeadlessRunner, x: int, y: int) -> None:
    """Click (x, y) twice inside the compositor's double-click window.

    A full `click_wm` spends ~2 s recalibrating the PS/2 cursor and sleeps
    0.5 s after each click, so two of them land ~0.5 s apart — too marginal
    for the window manager's 600 ms window once HMP round-trips are added.
    Calibrate once, then press twice with a tight gap.
    """
    for _ in range(24):
        hmp(r, "mouse_move -50 -50")
        time.sleep(0.035)
    for axis, target in ((0, x), (1, y)):
        cur = 0
        while cur != target:
            step = max(-50, min(50, target - cur))
            dx, dy = (step, 0) if axis == 0 else (0, step)
            hmp(r, f"mouse_move {dx} {dy}")
            cur += step
            time.sleep(0.035)
    time.sleep(0.15)
    for _ in range(2):
        hmp(r, "mouse_button 1")
        time.sleep(0.05)
        hmp(r, "mouse_button 0")
        time.sleep(0.12)
    time.sleep(0.25)

ROOT = Path(__file__).resolve().parents[1]

PKGS_SDK_WL = (
    "gcc-14 libc6-dev binutils pkgconf "
    "libwayland-dev libwayland-bin wayland-protocols libcairo2-dev"
)
PKGS_SDK_GTK4 = (
    "libgtk-4-dev dbus dbus-bin fonts-cantarell "
    "librsvg2-common gsettings-desktop-schemas libglib2.0-bin"
)

RE_ANSI = re.compile(r"\x1b\[[0-9;]*[A-Za-z]")
RE_SCHED = re.compile(r"SCHED\[[^\]]*\][^\n]*\n?")


def clean_noise(s: str) -> str:
    return RE_SCHED.sub("", RE_ANSI.sub("", s))


def wait_deb_add(r: PortixHeadlessRunner, command: str, label: str, timeout_s: float = 1500.0) -> bool:
    idx = r.get_log_len()
    r.send_command(command)
    deadline = time.monotonic() + timeout_s
    while time.monotonic() < deadline:
        with r.log_lock:
            t = r.log[idx:]
        if "[DEB-OK] instalados:" in t or "[DEB-OK] nada que instalar" in t:
            print(f"[PASS] {label}", flush=True)
            return True
        if "[DEB-FAIL]" in t:
            print(f"[FAIL] {label}: {t[-2000:]}", flush=True)
            return False
        time.sleep(0.5)
    print(f"[FAIL] timeout en {label}", flush=True)
    return False


def capture_png(r: PortixHeadlessRunner, path: Path) -> bool:
    path.parent.mkdir(parents=True, exist_ok=True)
    # Drop any stale capture first: a leftover file from a previous run would
    # satisfy the is_file/size check even if this screendump failed.
    path.unlink(missing_ok=True)
    resp = r.qmp("screendump", {"filename": str(path.resolve()), "format": "png"})
    # [T-109] Un fichero no vacío no basta: una pantalla negra o sin componer
    # también lo es. La captura vale si es un PNG legible con
    # capture_png.MIN_COLORS colores distintos o más.
    ok, colors = valid_capture(path)
    tam = path.stat().st_size if path.is_file() else 0
    print(f"[SCREENSHOT] {path.name} ok={ok} bytes={tam} colores={colors} "
          f"(minimo {MIN_COLORS}) qmp={resp!r}", flush=True)
    return ok


def prepare_packages_http() -> None:
    """Expone en build/packages los binarios y fuentes actualizados para sincronización rápida."""
    pkg_dir = ROOT / "build" / "packages"
    pkg_dir.mkdir(parents=True, exist_ok=True)
    rootfs = ROOT / "build" / "rootfs-ext2"
    for b in ("portix-wl", "portix-wm", "pkg", "portix-bus"):
        origin = rootfs / "bin" / b
        if origin.is_file():
            shutil.copy2(origin, pkg_dir / b)
    gui_dir = ROOT / "userland" / "linux-gui"
    for f in ("portix_wayland_cairo.c", "portix_gtk4_studio.c", "Makefile", "build.sh"):
        shutil.copy2(gui_dir / f, pkg_dir / f)


def main() -> int:
    ap = argparse.ArgumentParser()
    ap.add_argument("--img", type=Path, default=ROOT / "build/dist/portix.img",
                    help="imagen dentro de build/dist sobre la que arrancar")
    ap.add_argument("--reuse", action="store_true",
                    help="reutiliza una imagen que ya tiene el SDK instalado")
    ap.add_argument("--preserve", type=Path,
                    help="guarda la imagen resultante dentro de build/dist")
    ap.add_argument("--cache-local", action="store_true",
                    help="activa caché HTTP local verificada por SHA-256")
    ap.add_argument("--evidence", type=Path,
                    default=ROOT / "docs/evidencias/gui-linux",
                    help="directorio donde dejar capturas PNG y log serie")
    args = ap.parse_args()

    image = args.img.resolve()
    if not inside_dist(image) or not image.is_file():
        print("[FAIL] --img debe apuntar a un archivo existente en build/dist", flush=True)
        return 1

    if args.preserve:
        destination = args.preserve.resolve()
        if not inside_dist(destination) or destination.exists():
            print("[FAIL] --preserve debe ser una ruta nueva dentro de build/dist", flush=True)
            return 1
        os.environ["PORTIX_KEEP_IMG"] = str(destination)
    else:
        os.environ.pop("PORTIX_KEEP_IMG", None)

    prepare_packages_http()
    evid_dir = args.evidence.resolve()
    evid_dir.mkdir(parents=True, exist_ok=True)
    serial_path = evid_dir / "SONDA-COMPILAR-GUI-LINUX.serial.log"

    r = None
    verdicts: dict[str, bool] = {}
    try:
        r = PortixHeadlessRunner(str(image), verbose=False, silicon=True, keep=True)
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

        # Asegurar busybox estático verificado y sincronizar fuentes/compositor
        idx_bb = r.get_log_len()
        r.send_command("run pkg install busybox-static")
        r.wait_for_pattern("[RUN] de vuelta en la consola", start_idx=idx_bb, timeout=90)
        with r.log_lock:
            t_bb = r.log[idx_bb:]
        if "[+] SHA-256 verificado:" not in t_bb and "ya esta instalado" not in t_bb:
            print("[FAIL] no se pudo instalar busybox-static", flush=True)
            return 2
        print("[PASS] busybox-static disponible en /bin/busybox", flush=True)
        for bin_name in ("pkg", "portix-wl", "portix-wm", "portix-bus"):
            idx = r.get_log_len()
            r.send_command(f"run curl -o /bin/{bin_name} http://10.0.2.2:8000/{bin_name}")
            r.wait_for_pattern("[RUN] de vuelta en la consola", start_idx=idx, timeout=30)
            idx = r.get_log_len()
            r.send_command(f"run /bin/busybox chmod 755 /bin/{bin_name}")
            r.wait_for_pattern("[RUN] de vuelta en la consola", start_idx=idx, timeout=20)

        idx = r.get_log_len()
        r.send_command("run /bin/busybox mkdir -p /usr/src/linux-gui /usr/local/bin")
        r.wait_for_pattern("[RUN] de vuelta en la consola", start_idx=idx, timeout=20)
        for fname in ("portix_wayland_cairo.c", "portix_gtk4_studio.c", "Makefile", "build.sh"):
            idx = r.get_log_len()
            r.send_command(f"run /bin/curl -o /usr/src/linux-gui/{fname} http://10.0.2.2:8000/{fname}")
            r.wait_for_pattern("[RUN] de vuelta en la consola", start_idx=idx, timeout=30)
        idx = r.get_log_len()
        r.send_command("run /bin/busybox chmod 755 /usr/src/linux-gui/build.sh")
        r.wait_for_pattern("[RUN] de vuelta en la consola", start_idx=idx, timeout=20)

        # ── 1. Instalación del SDK gráfico C (GCC-14 + Wayland + Cairo + GTK4) ─
        if not args.reuse:
            ok_wl = wait_deb_add(
                r, f"run pkg deb-add {PKGS_SDK_WL}",
                "SDK C + Wayland + Cairo instalado", timeout_s=1500.0)
            ok_gtk = wait_deb_add(
                r, f"run pkg deb-add {PKGS_SDK_GTK4}",
                "SDK GTK4 + D-Bus instalado", timeout_s=1500.0)
            if not (ok_wl and ok_gtk):
                return 2
            idx = r.get_log_len()
            r.send_command("run /usr/bin/glib-compile-schemas /usr/share/glib-2.0/schemas")
            r.wait_for_pattern("[RUN] de vuelta en la consola", start_idx=idx, timeout=90)

        # Verificar que /bin/gcc nativo de Portix permanece intacto
        idx = r.get_log_len()
        r.send_command("run /bin/busybox ls -l /bin/gcc /usr/bin/x86_64-linux-gnu-gcc-14")
        r.wait_for_pattern("[RUN] de vuelta en la consola", start_idx=idx, timeout=30)
        with r.log_lock:
            t_sdk = clean_noise(r.log[idx:])
        verdicts["1_sdk_instalado"] = (
            "/bin/gcc" in t_sdk and "/usr/bin/x86_64-linux-gnu-gcc-14" in t_sdk
        )
        print(f"[MEDICION 1] sdk_instalado={verdicts['1_sdk_instalado']}", flush=True)

        # ── 2-3. Compilación nativa en Ring 3 de ambas apps gráficas Linux ────
        t0_comp = time.monotonic()
        idx = r.get_log_len()
        r.send_command("run /bin/busybox sh /usr/src/linux-gui/build.sh")
        end_comp, _ = r.wait_for_pattern("[RUN] de vuelta en la consola",
                                         start_idx=idx, timeout=420)
        dt_comp = time.monotonic() - t0_comp
        with r.log_lock:
            t_comp = clean_noise(r.log[idx:])
        for line in t_comp.splitlines():
            if any(k in line for k in ("[GUI-BUILD", "interpreter", "NEEDED", "error:", "warning:", "PROC: exit")):
                print("  " + line, flush=True)

        verdicts["2_compilacion_wayland_cairo"] = (
            end_comp
            and "compilado /usr/local/bin/portix-wl-studio" in t_comp
            and "libwayland-client.so.0" in t_comp
            and "libcairo.so.2" in t_comp
            and "[GUI-BUILD-OK]" in t_comp
        )
        verdicts["3_compilacion_gtk4_dbus"] = (
            end_comp
            and "compilado /usr/local/bin/portix-gtk4-studio" in t_comp
            and "libgtk-4.so.1" in t_comp
            and "libgio-2.0.so.0" in t_comp
            and "[GUI-BUILD-OK]" in t_comp
        )
        print(f"[MEDICION 2] compilacion_wayland_cairo={verdicts['2_compilacion_wayland_cairo']} ({dt_comp:.1f}s)", flush=True)
        print(f"[MEDICION 3] compilacion_gtk4_dbus={verdicts['3_compilacion_gtk4_dbus']}", flush=True)
        if not (verdicts["2_compilacion_wayland_cairo"] and verdicts["3_compilacion_gtk4_dbus"]):
            print("[DIAG COMPILACION]\n" + t_comp[-3000:], flush=True)
            return 2

        # ── 4. Arranque de dbus-daemon de sesión ──────────────────────────────
        idx = r.get_log_len()
        r.send_command("run portix-bus")
        r.wait_for_pattern("[BUS-ENV]", start_idx=idx, timeout=60)
        with r.log_lock:
            t_bus = clean_noise(r.log[idx:])
        verdicts["4_bus_sesion_activo"] = "[BUS-OK]" in t_bus
        print(f"[MEDICION 4] bus_sesion_activo={verdicts['4_bus_sesion_activo']}", flush=True)

        # ── 5. Ejecución interactiva de portix-wl-studio (Wayland + Cairo) ────
        mouse_move_to(r, 0, 0)
        idx = r.get_log_len()
        r.send_command("run portix-wm --wayland-exec /usr/local/bin/portix-wl-studio")
        frame_wl, _ = r.wait_for_pattern("[T006-WM-PASS]", start_idx=idx, timeout=90)
        snap_wl_1 = False
        snap_wl_2 = False
        if frame_wl:
            time.sleep(2.0)
            snap_wl_1 = capture_png(r, evid_dir / "WL-STUDIO-1-inicial.png")

            idx_k = r.get_log_len()
            hmp(r, "sendkey t")
            r.wait_for_pattern("key=tema", start_idx=idx_k, timeout=25)
            time.sleep(1.0)

            idx_c = r.get_log_len()
            click_wm(r, 466, 490)
            r.wait_for_pattern("click=tema", start_idx=idx_c, timeout=25)
            time.sleep(1.5)
            snap_wl_2 = capture_png(r, evid_dir / "WL-STUDIO-2-interactivo.png")

            # Clic en botón "Salir Limpio (Q)" (x=698, y=490)
            idx_q = r.get_log_len()
            click_wm(r, 698, 490)
            disc_wl, _ = r.wait_for_pattern("[T006-DISCONNECT]", start_idx=idx_q, timeout=25)
            if not disc_wl:
                hmp(r, "sendkey q")
                r.wait_for_pattern("[T006-DISCONNECT]", start_idx=idx_q, timeout=20)
            hmp(r, "sendkey f12")  # T-111 L2: Tab y q irían a bash en la Terminal
            r.wait_for_pattern("[T006-WM-CLIENT] finalizado status=0",
                               start_idx=idx, timeout=30)
            r.wait_for_pattern("[RUN] de vuelta en la consola", start_idx=idx, timeout=30)

        with r.log_lock:
            t_wl = clean_noise(r.log[idx:])
        idx_st = r.get_log_len()
        r.send_command("run /bin/cat /tmp/wl-studio-state")
        r.wait_for_pattern("[RUN] de vuelta en la consola", start_idx=idx_st, timeout=20)
        with r.log_lock:
            t_wl_state = clean_noise(r.log[idx_st:])
        print("[ESTADO WL-STUDIO]\n" + "\n".join("  " + l for l in t_wl_state.splitlines() if "=" in l), flush=True)

        verdicts["5_ejecucion_wayland_cairo"] = (
            frame_wl
            and snap_wl_1
            and snap_wl_2
            and "app_id=org.portix.WaylandStudio" in t_wl
            and "shm_pool_resize=1228800 ok" in t_wl
            and "done=1" in t_wl
            and "key=tema teclas=1" in t_wl
            and "click=tema clics=1" in t_wl
            and "[T006-WM-CLIENT] finalizado status=0" in t_wl
            and "teclas=1" in t_wl_state
            and "clics=2" in t_wl_state
        )
        print(f"[MEDICION 5] ejecucion_wayland_cairo={verdicts['5_ejecucion_wayland_cairo']}", flush=True)

        # ── 6. Ejecución interactiva de portix-gtk4-studio (GTK4 + D-Bus) ─────
        idx = r.get_log_len()
        r.send_command("run portix-wm --wayland-exec /usr/local/bin/portix-gtk4-studio")
        frame_gtk, _ = r.wait_for_pattern("[T006-WM-PASS]", start_idx=idx, timeout=150)
        snap_gtk_1 = False
        snap_gtk_2 = False
        if frame_gtk:
            time.sleep(3.0)
            snap_gtk_1 = capture_png(r, evid_dir / "GTK4-STUDIO-1-inicial.png")

            idx_gk = r.get_log_len()
            hmp(r, "sendkey t")
            r.wait_for_pattern("[GTK4-STUDIO] evento=1", start_idx=idx_gk, timeout=35)
            time.sleep(2.5)
            snap_gtk_2 = capture_png(r, evid_dir / "GTK4-STUDIO-2-tema-esmeralda.png")

            idx_gq = r.get_log_len()
            hmp(r, "sendkey q")
            r.wait_for_pattern("[T006-DISCONNECT]", start_idx=idx_gq, timeout=35)
            hmp(r, "sendkey f12")  # T-111 L2: Tab y q irían a bash en la Terminal
            r.wait_for_pattern("[T006-WM-CLIENT] finalizado status=0",
                               start_idx=idx, timeout=35)
            r.wait_for_pattern("[RUN] de vuelta en la consola", start_idx=idx, timeout=30)

        with r.log_lock:
            t_gtk = clean_noise(r.log[idx:])
        for line in t_gtk.splitlines():
            if any(k in line for k in ("[GTK4-STUDIO]", "T006-WINDOW", "T006-WM-PASS",
                                       "T006-INPUT-FRAME", "T006-WM-CLIENT", "WARNING", "CRITICAL")):
                print("  " + line, flush=True)

        idx_gst = r.get_log_len()
        r.send_command("run /bin/cat /tmp/gtk4-studio-state")
        r.wait_for_pattern("[RUN] de vuelta en la consola", start_idx=idx_gst, timeout=20)
        with r.log_lock:
            t_gtk_state = clean_noise(r.log[idx_gst:])
        print("[ESTADO GTK4-STUDIO]\n" + "\n".join("  " + l for l in t_gtk_state.splitlines() if "=" in l), flush=True)

        without_warning_bus = (
            "Unable to acquire session bus" not in t_gtk
            and "Could not connect: No such file" not in t_gtk
        )
        verdicts["6_ejecucion_gtk4_studio"] = (
            frame_gtk
            and snap_gtk_1
            and snap_gtk_2
            and without_warning_bus
            and "dbus_conectado=1 nombre_unico=:1." in t_gtk
            and "app_id=org.portix.Gtk4Studio" in t_gtk
            and "[GTK4-STUDIO] evento=1 tema=1" in t_gtk
            and "[T006-WM-CLIENT] finalizado status=0" in t_gtk
            and "eventos=1" in t_gtk_state
            and "tema=1" in t_gtk_state
            and "dbus=:1." in t_gtk_state
        )
        print(f"[MEDICION 6] ejecucion_gtk4_studio={verdicts['6_ejecucion_gtk4_studio']} sin_aviso_bus={without_warning_bus}", flush=True)

        # Sincronizar sistema de archivos ext2 antes de cerrar si se conserva imagen
        idx = r.get_log_len()
        r.send_command("run /bin/busybox sync")
        r.wait_for_pattern("[RUN] de vuelta en la consola", start_idx=idx, timeout=20)

        with r.log_lock:
            serial_path.write_text(r.log, encoding="utf-8", errors="replace")

        summary = " ".join(f"{k}={v}" for k, v in verdicts.items())
        print(f"[RESUMEN GUI LINUX] {summary}", flush=True)
        return 0 if all(verdicts.values()) else 3
    finally:
        if r is not None:
            try:
                r.close()
            except Exception:
                pass


if __name__ == "__main__":
    raise SystemExit(main())
