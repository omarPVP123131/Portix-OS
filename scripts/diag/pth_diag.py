#!/usr/bin/env python3
"""Lanza el banco de diagnóstico de hilos dentro del invitado.

Uso:
    python3 scripts/diag/pth_diag.py [--guion pth_run.sh] [--img RUTA]

Publica `scripts/diag/*` por HTTP (se copian a build/packages, que es lo que
sirve el runner), arranca QEMU con la imagen indicada y ejecuta el guion.
"""
import argparse
import os
import shutil
import sys
import threading

RAIZ = os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
sys.path.insert(0, os.path.join(RAIZ, "scripts"))
from headless_runner import PortixHeadlessRunner  # noqa: E402

DIAG = os.path.join(RAIZ, "scripts", "diag")


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--guion", default="pth_run.sh")
    ap.add_argument("--img", default="/var/tmp/portix_test.img")
    ap.add_argument("--timeout", type=int, default=900)
    ap.add_argument("--log", default="/home/user/pth_live.log")
    a = ap.parse_args()

    paquetes = os.path.join(RAIZ, "build", "packages")
    os.makedirs(paquetes, exist_ok=True)
    for f in os.listdir(DIAG):
        if f.endswith((".sh", ".c")):
            shutil.copy(os.path.join(DIAG, f), os.path.join(paquetes, f))
    binario = os.path.join(paquetes, "pth_test")
    if a.guion == "sig":
        binario = os.path.join(paquetes, "sig_test")
    if not os.path.exists(binario):
        raise SystemExit(f"falta {binario}: compilar antes los binarios estaticos de scripts/diag (ver README)")

    r = PortixHeadlessRunner(a.img, verbose=False, silicon=True, conservar=True)
    parar = threading.Event()

    def volcador():
        while not parar.wait(10):
            try:
                with r.log_lock:
                    data = r.log
                open(a.log, "w", encoding="utf-8", errors="replace").write(data)
            except Exception:
                pass

    try:
        r.start_http_server(port=8000)
        r.start_qemu()
        ok, _ = r.wait_for_pattern("init process PID=1 registered", timeout=120)
        print("boot PID1:", ok, flush=True)
        if not ok:
            with r.log_lock:
                print(r.log[-3000:], flush=True)
        cmds = []
        # El arreglo de senales (EFAULT con RSP bajo la zona roja) se verifica
        # aparte del banco de hilos, con su propio binario estatico.
        if a.guion == "sig":
            cmds = ["run curl -o /tmp/sig_test http://10.0.2.2:8000/sig_test",
                    "run /bin/chmod 755 /tmp/sig_test",
                    "run /tmp/sig_test"]
            for cmd in cmds:
                idx = r.get_log_len()
                r.send_command(cmd)
                fin, _ = r.wait_for_pattern("[RUN] de vuelta en la consola",
                                            start_idx=idx, timeout=a.timeout)
                with r.log_lock:
                    t = r.log[idx:]
                print("CMD:", cmd, "fin:", fin, flush=True)
                for l in t.splitlines():
                    if "[SIGT]" in l or "SIG-PILA" in l or "SIG-DIAG" in l:
                        print("  ", l.strip()[:200], flush=True)
            return
        # El binario va compilado estatico desde el anfitrion (no hace falta SDK).
        cmds.append("run curl -o /tmp/pth_test http://10.0.2.2:8000/pth_test")

        cmds.append("run /tmp/pth_test all")
        threading.Thread(target=volcador, daemon=True).start()
        for cmd in cmds:
            idx = r.get_log_len()
            r.send_command(cmd)
            fin, _ = r.wait_for_pattern("[RUN] de vuelta en la consola", start_idx=idx, timeout=a.timeout)
            with r.log_lock:
                t = r.log[idx:]
            print("CMD:", cmd, "fin:", fin, flush=True)
            for l in t.splitlines():
                s = l.strip()
                if s and ("[PT]" in s or "DIAG" in s or "STEP" in s):
                    print("  ", s[:220], flush=True)
        parar.set()
    finally:
        parar.set()
        try:
            with r.log_lock:
                open(a.log.replace("_live", "_serial"), "w", encoding="utf-8", errors="replace").write(r.log)
        except Exception as e:
            print("no se pudo guardar serial:", e, flush=True)
        r.close()


if __name__ == "__main__":
    main()
