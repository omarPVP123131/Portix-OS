#!/usr/bin/env python3
"""Paso 3 D-Bus — medición del bus de sesión completo.

Secuencia, cada paso con su veredicto:

  1. `run portix-bus`          -> dbus-daemon oficial en segundo plano
  2. `run ls /tmp`             -> el nodo dbus-0 está en el VFS
  3. `run env`                 -> DBUS_SESSION_BUS_ADDRESS exportable
  4. `run dbus-send ...`       -> un cliente D-Bus oficial completa su saludo
  5. widget-factory con el bus -> ¿desaparece el Gtk-WARNING del session bus?

Nada se declara cumplido si el paso correspondiente no deja marca en el log.
"""
import argparse
import hashlib
import os
from pathlib import Path
import re
import sys
import time

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from headless_runner import PortixHeadlessRunner  # noqa: E402
from rutas_imagenes import dentro_de_dist  # noqa: E402
from sonda_t006_wayland import hmp, mouse_move_to  # noqa: E402

ROOT = Path(__file__).resolve().parents[1]
CLIENTE = ROOT / "build/packages/gtk4-widget-factory"
CLIENTE_SHA = "d51e5277f591cf3f5d903e3fc613d6192d9ed335aecea895e91f1bffe1daa62e"
PAQUETES = ("dbus dbus-bin dbus-daemon dbus-session-bus-common "
            "libdbus-1-3 libexpat1 libapparmor1 libcap-ng0 libaudit1 libselinux1 libsystemd0 "
            "gtk-4-examples fonts-cantarell librsvg2-common gsettings-desktop-schemas libglib2.0-bin")


def sha256(p: Path) -> str:
    return hashlib.sha256(p.read_bytes()).hexdigest()


def volcar(texto: str, filtro, maximo=40):
    n = 0
    for l in texto.splitlines():
        if filtro(l):
            print("  " + l, flush=True)
            n += 1
            if n >= maximo:
                break


def main() -> int:
    ap = argparse.ArgumentParser()
    ap.add_argument("--img", type=Path, default=ROOT / "build/dist/portix.img")
    ap.add_argument("--rapido", action="store_true", help="solo mide hasta el paso 3 (bus)")
    ap.add_argument("--reuse", action="store_true", help="reutiliza una imagen con dbus+gtk4 ya instalados")
    ap.add_argument("--preserve", type=Path, help="conserva la imagen preparada dentro de build/dist")
    ap.add_argument("--cache-local", action="store_true", help="usa build/cache-pkgs verificado por SHA-256")
    ap.add_argument("--screenshot", type=Path, help="captura PNG vía QMP tras componer GTK4 con bus activo")
    ap.add_argument("--serial", type=Path,
                    default=ROOT / "docs/evidencias/dbus/SONDA-DBUS-BUS.serial.log")
    args = ap.parse_args()

    imagen = args.img.resolve()
    if not dentro_de_dist(imagen) or not imagen.is_file():
        print("[FAIL] imagen fuera de build/dist", flush=True)
        return 1
    if not CLIENTE.is_file() or sha256(CLIENTE) != CLIENTE_SHA:
        print("[FAIL] cliente GTK4 ausente o con hash distinto", flush=True)
        return 1
    if args.preserve:
        destino = args.preserve.resolve()
        if not dentro_de_dist(destino) or destino.exists():
            print("[FAIL] --preserve debe ser una ruta nueva dentro de build/dist", flush=True)
            return 1
        os.environ["PORTIX_CONSERVAR_IMG"] = str(destino)
    else:
        os.environ.pop("PORTIX_CONSERVAR_IMG", None)

    r = None
    veredictos = {}
    try:
        r = PortixHeadlessRunner(str(imagen), verbose=False, silicon=True, conservar=True)
        r.start_http_server(port=8000)
        r.start_qemu()
        ok, _ = r.wait_for_pattern("init process PID=1 registered", timeout=90)
        if not ok:
            with r.log_lock:
                print("[DIAG] bytes=", len(r.log), flush=True)
                print(r.log[-4000:], flush=True)
            print("[FAIL] no arrancó init", flush=True)
            return 2

        # ── instalación ────────────────────────────────────────────────────
        if args.cache_local:
            r.send_command("write /etc/pkg/cache-local http://10.0.2.2:8000/cache?u=")
            time.sleep(0.3)
        idx = r.get_log_len()
        r.send_command(f"run pkg deb-add {PAQUETES}")
        plazo = time.monotonic() + 1500
        while time.monotonic() < plazo:
            with r.log_lock:
                t = r.log[idx:]
            if "[DEB-OK] instalados:" in t or "[DEB-OK] nada que instalar" in t:
                print("[PASS] paquetes dbus + gtk4 instalados", flush=True)
                break
            if "[DEB-FAIL]" in t:
                print("[FAIL] pkg deb-add: " + t[-2000:], flush=True)
                return 2
            time.sleep(0.5)
        else:
            print("[FAIL] timeout pkg deb-add", flush=True)
            return 2

        # ── 1-2. bus + nodo ───────────────────────────────────────────────
        idx = r.get_log_len()
        r.send_command("run portix-bus")
        fin, _ = r.wait_for_pattern("[BUS-ENV]", start_idx=idx, timeout=60)
        with r.log_lock:
            tb = r.log[idx:]
        volcar(tb, lambda l: "BUS" in l or "dbus" in l.lower())
        veredictos["1_bus_arranca"] = "[BUS-OK]" in tb
        print(f"[MEDICION 1] bus_arranca={veredictos['1_bus_arranca']}", flush=True)

        idx = r.get_log_len()
        r.send_command("run ls /tmp")
        r.wait_for_pattern("[RUN] de vuelta en la consola", start_idx=idx, timeout=30)
        with r.log_lock:
            tl = r.log[idx:]
        volcar(tl, lambda l: "dbus" in l or "wayland" in l or "PROC:" in l)
        veredictos["2_nodo_en_vfs"] = "dbus-0" in tl
        print(f"[MEDICION 2] nodo_dbus0_en_vfs={veredictos['2_nodo_en_vfs']}", flush=True)

        # ── 3. cliente D-Bus oficial contra el bus ────────────────────────
        idx = r.get_log_len()
        r.send_command("run /usr/bin/dbus-send --session --print-reply "
                       "--dest=org.freedesktop.DBus /org/freedesktop/DBus "
                       "org.freedesktop.DBus.ListNames")
        fin, _ = r.wait_for_pattern("[RUN] de vuelta en la consola",
                                    start_idx=idx, timeout=60)
        with r.log_lock:
            td = r.log[idx:]
        volcar(td, lambda l: ("dbus" in l.lower() or "ENOSYS" in l or "PROC:" in l
                              or "org.freedesktop" in l or "method return" in l
                              or "Error" in l or "error" in l))
        code0 = bool(re.search(r"PROC: exit PID=\d+ name='/usr/bin/dbus-send' code=0", td))
        veredictos["3_cliente_dbus"] = ("method return" in td and code0)
        print(f"[MEDICION 3] cliente_dbus_recibe_respuesta="
              f"{veredictos['3_cliente_dbus']}", flush=True)

        # ── 3b. log del daemon ────────────────────────────────────────────
        idx = r.get_log_len()
        r.send_command("run cat /tmp/dbus-daemon.log")
        r.wait_for_pattern("PROC: exit PID", start_idx=idx, timeout=60)
        with r.log_lock:
            tl2 = r.log[idx:]
        print("[MEDICION 3b] log del dbus-daemon:", flush=True)
        for l in tl2.splitlines():
            print("  " + l, flush=True)

        if args.rapido:
            if args.serial:
                args.serial.parent.mkdir(parents=True, exist_ok=True)
                with r.log_lock:
                    args.serial.write_text(r.log)
            print("[RESUMEN] " + " ".join(f"{k}={v}" for k, v in veredictos.items()), flush=True)
            return 0

        # ── 4. GTK4 con el bus arriba ─────────────────────────────────────
        r.execute_and_verify(
            "run curl -o /usr/local/gtk4-widget-factory "
            "http://10.0.2.2:8000/gtk4-widget-factory",
            f"guardado exitosamente en '/usr/local/gtk4-widget-factory' ({CLIENTE.stat().st_size} bytes)",
            "T-006: cliente oficial listo", timeout=180)
        r.send_command("run /usr/bin/glib-compile-schemas /usr/share/glib-2.0/schemas")
        r.wait_for_pattern("PROC: exit PID", timeout=120)

        mouse_move_to(r, 0, 0)
        idx = r.get_log_len()
        r.send_command("run portix-wm --wayland-gtk4")
        fin, _ = r.wait_for_pattern("[T006-WM-PASS]",
                                    start_idx=idx, timeout=240)
        time.sleep(6)
        with r.log_lock:
            tg = r.log[idx:]
        tg_limpio = "\n".join(
            l for l in re.sub(r"\x1b\[[0-9;]*m", "", tg).splitlines()
            if not l.startswith("SCHED[")
        )
        volcar(tg_limpio, lambda l: ("Gtk-WARNING" in l or "WARNING" in l or "session bus" in l
                                     or "D-Bus" in l or "T006-WM" in l or "T006-CLIENT" in l
                                     or "app_id" in l),
               maximo=60)
        aviso = re.findall(r"(?:Gtk-[^\n]*WARNING[^\n]*|[^\n]*Unable to acquire session bus[^\n]*)", tg_limpio)
        veredictos["4_gtk_frame"] = fin and "[T006-WM-PASS]" in tg
        veredictos["4b_sin_aviso_bus"] = (
            "Unable to acquire session bus" not in tg
            and "session bus" not in tg.lower()
            and not any("session bus" in a.lower() for a in aviso)
        )
        if args.screenshot:
            args.screenshot.parent.mkdir(parents=True, exist_ok=True)
            r.qmp("screendump", {"filename": str(args.screenshot.resolve()), "format": "png"})
        print(f"[MEDICION 4] gtk_frame={veredictos['4_gtk_frame']} "
              f"aviso_session_bus={'session bus' in tg.lower()} "
              f"avisos={aviso[:3]}", flush=True)

        # Cerrar limpiamente cliente + WM para sincronizar ext2 antes de salir
        hmp(r, "sendkey ctrl-q")
        r.wait_for_pattern("[T006-DISCONNECT]", start_idx=idx, timeout=45)
        r.send_raw("\t")
        r.send_raw("q")
        r.wait_for_pattern("root@portix:", start_idx=idx, timeout=30)

        if args.serial:
            args.serial.parent.mkdir(parents=True, exist_ok=True)
            with r.log_lock:
                args.serial.write_text(r.log)
            print(f"[INFO] serial volcado en {args.serial}", flush=True)

        print("[RESUMEN] " + " ".join(f"{k}={v}" for k, v in veredictos.items()), flush=True)
        return 0 if all(veredictos.values()) else 2
    finally:
        if r is not None:
            try:
                r.close()
            except Exception:
                pass


if __name__ == "__main__":
    sys.exit(main())
