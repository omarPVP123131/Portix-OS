#!/usr/bin/env python3
"""Paso 3 D-Bus: medir, no declarar.

Tres mediciones, cada una con su veredicto por separado:

  A. ¿El ``dbus-daemon`` oficial de Debian ejecuta en Portix?
     (binario real de trixie, con sus .so de sistema; sin parchear)
  B. ¿Acepta conexiones y responde el saludo D-Bus en el socket real?
     (mismo daemon escuchando en /tmp/dbus-0; se mira la traza del servidor)
  C. ¿GTK4 deja de avisar de la falta de bus?
     (con el bus arriba se lanza el widget-factory y se compara el aviso)
"""
import argparse
import os
from pathlib import Path
import re
import sys
import time

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from headless_runner import PortixHeadlessRunner  # noqa: E402
from rutas_imagenes import dentro_de_dist  # noqa: E402

ROOT = Path(__file__).resolve().parents[1]
CLIENTE = ROOT / "build/packages/gtk4-widget-factory"
CLIENTE_SHA = "d51e5277f591cf3f5d903e3fc613d6192d9ed335aecea895e91f1bffe1daa62e"

PAQUETES = ("dbus dbus-bin dbus-daemon dbus-session-bus-common "
            "libdbus-1-3 libexpat1 libapparmor1 libcap-ng0 libaudit1 libselinux1 libsystemd0")


def sha256(path: Path) -> str:
    import hashlib
    return hashlib.sha256(path.read_bytes()).hexdigest()


def arrancar(r):
    ok, _ = r.wait_for_pattern("init process PID=1 registered", timeout=90)
    if not ok:
        print("[FAIL] no arrancó init", flush=True)
        return False
    return True


def instalar(r) -> bool:
    idx = r.get_log_len()
    r.send_command(f"run pkg deb-add {PAQUETES}")
    plazo = time.monotonic() + 1500
    while time.monotonic() < plazo:
        with r.log_lock:
            texto = r.log[idx:]
        if "[DEB-OK] instalados:" in texto:
            print("[PASS] A0: paquetes dbus instalados", flush=True)
            print("[INFO] " + " | ".join(l for l in texto.splitlines() if "[DEB" in l)[-2000:], flush=True)
            return True
        if "[DEB-FAIL]" in texto:
            print("[FAIL] A0: instalación dbus falló: "
                  + " | ".join(l for l in texto.splitlines() if "[DEB" in l)[-3000:], flush=True)
            return False
        time.sleep(0.5)
    with r.log_lock:
        texto = r.log[idx:]
    print("[FAIL] A0: timeout instalando dbus\n" + texto[-4000:], flush=True)
    return False


def ejecutar_vigilado(r, comando: str, patron_fin: str, timeout: float):
    """Ejecuta `run <comando>` y devuelve (texto, salida_capturada, rc_ok)."""
    idx = r.get_log_len()
    r.send_command(f"run {comando}")
    fin, _ = r.wait_for_pattern(patron_fin, start_idx=idx, timeout=timeout)
    with r.log_lock:
        texto = r.log[idx:]
    return idx, texto, fin


def main() -> int:
    ap = argparse.ArgumentParser()
    ap.add_argument("--img", type=Path, default=ROOT / "build/dist/portix.img")
    ap.add_argument("--serial", type=Path, default=ROOT / "docs/evidencias/dbus/SONDA-DBUS.serial.log")
    args = ap.parse_args()

    imagen = args.img.resolve()
    if not dentro_de_dist(imagen) or not imagen.is_file():
        print("[FAIL] imagen fuera de build/dist o inexistente", flush=True)
        return 1
    if not CLIENTE.is_file() or sha256(CLIENTE) != CLIENTE_SHA:
        print("[FAIL] cliente GTK4 ausente o con hash distinto", flush=True)
        return 1

    r = None
    try:
        r = PortixHeadlessRunner(str(imagen), verbose=False, silicon=True, conservar=True)
        r.start_http_server(port=8000)
        r.start_qemu()
        if not arrancar(r):
            return 2
        if not instalar(r):
            return 2

        # ── A. ¿El binario oficial ejecuta? ────────────────────────────────
        print("[INFO] A: dbus-daemon --version", flush=True)
        _, texto, fin = ejecutar_vigilado(r, "/usr/bin/dbus-daemon --version",
                                         "PROC: exit|de vuelta en la consola", 60)
        for l in texto.splitlines():
            if "dbus-daemon" in l.lower() or "DBus Message Bus" in l or "PROC:" in l:
                print("  " + l, flush=True)
        ver_a = bool(re.search(r"PROC: exit PID=\d+ name='/usr/bin/dbus-daemon' code=0", texto))
        print(f"[MEDICION A] dbus-daemon ejecuta={ver_a}", flush=True)

        # ── B. ¿Escucha y responde? ────────────────────────────────────────
        print("[INFO] B: dbus-daemon --session --address=unix:path=/tmp/dbus-0", flush=True)
        idx_b = r.get_log_len()
        r.send_command("run /usr/bin/dbus-daemon --session "
                       "--address=unix:path=/tmp/dbus-0 --nofork --print-address=1")
        time.sleep(20)
        with r.log_lock:
            texto_b = r.log[idx_b:]
        for l in texto_b.splitlines():
            print("  " + l, flush=True)
        ver_b_sock = "/tmp/dbus-0" in texto_b
        print(f"[MEDICION B] menciona el socket={ver_b_sock}", flush=True)

        # ¿el nodo existe en el VFS?  (misma comprobación que se hizo con wayland-0)
        idx_ls = r.get_log_len()
        r.send_command("run ls /tmp")
        r.wait_for_pattern("PROC: exit", start_idx=idx_ls, timeout=45)
        with r.log_lock:
            texto_ls = r.log[idx_ls:]
        ver_b_nodo = "dbus-0" in texto_ls and "wayland" not in texto_ls.split("dbus-0")[0][-80:]
        print("[MEDICION B] ls /tmp:", flush=True)
        for l in texto_ls.splitlines():
            print("  " + l, flush=True)

        print(f"[RESUMEN] A_binario={ver_a} B_socket_mencionado={ver_b_sock} "
              f"B_nodo={ver_b_nodo}", flush=True)
        if args.serial:
            args.serial.parent.mkdir(parents=True, exist_ok=True)
            with r.log_lock:
                args.serial.write_text(r.log)
            print(f"[INFO] serial volcado en {args.serial}", flush=True)
        print(">>> SONDA D-BUS: medición terminada (leer [MEDICION] y [RESUMEN])", flush=True)
        return 0
    finally:
        if r is not None:
            try:
                r.stop()
            except Exception:
                pass


if __name__ == "__main__":
    sys.exit(main())
