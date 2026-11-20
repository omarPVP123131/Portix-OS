#!/usr/bin/env python3
"""Prueba aislada de tuberías en Ring 3 (defecto 8 del Hito 2, Fase C).

Reproduce sin CMake ni Qt6 lo que hace `c++ -dM -E | lector` dentro de AUTOMOC:
un proceso hijo escribe mas de una tuberia llena por stdout mientras el padre
lee. Si el nucleo propaga O_NONBLOCK del lector al escritor, el hijo muere con
EAGAIN ("Resource temporarily unavailable"); si la tuberia esta sana, el hijo
escribe todo y el padre lo recibe completo.

Uso:
    python3 scripts/diag/prueba_tuberia.py --img /var/tmp/portix_qt.img
"""
import argparse
import os
import sys
import time

RAIZ = os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
sys.path.insert(0, os.path.join(RAIZ, "scripts"))

from headless_runner import PortixHeadlessRunner  # noqa: E402
from sonda_compilar_gui_linux import limpiar_ruido  # noqa: E402


def run_espera(r, comando, timeout):
    idx = r.get_log_len()
    t0 = time.monotonic()
    r.send_command(comando)
    fin, _ = r.wait_for_pattern("[RUN] de vuelta en la consola", start_idx=idx, timeout=timeout)
    with r.log_lock:
        texto = limpiar_ruido(r.log[idx:])
    return fin, texto, time.monotonic() - t0


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--img", default="/var/tmp/portix_qt.img")
    ap.add_argument("--binario", default="/root/p_tuberia")
    ap.add_argument("--timeout", type=float, default=300.0)
    ap.add_argument("--comandos", default="",
                    help="comandos extra separados por ';' (se ejecutan tras el binario)")
    a = ap.parse_args()

    r = PortixHeadlessRunner(a.img, verbose=False, silicon=True, conservar=True)
    try:
        r.start_qemu()
        ok, _ = r.wait_for_pattern("init process PID=1 registered", timeout=120)
        print("boot PID1:", ok, flush=True)
        if not ok:
            return 2
        fin, texto, dt = run_espera(r, f"run {a.binario}", a.timeout)
        print(f"[TUBERIA] fin={fin} dt={dt:.0f}s", flush=True)
        for l in texto.splitlines():
            limpia = l.strip()
            if (limpia.startswith("[T-PIPE") or limpia.startswith("[T-SP") or limpia.startswith("[T-EP") or limpia.startswith("[T-SF") or limpia.startswith("[T-FIO") or limpia.startswith("[EPOLL") or limpia.startswith("[POLL")
                    or limpia.startswith("[HIJO") or limpia.startswith("[GEN")
                    or "SIGPIPE" in limpia or "EAGAIN" in limpia):
                print("   ", limpia[:160], flush=True)
        lineas = [l for l in texto.splitlines() if l.strip()]
        print("---- cola ----", flush=True)
        for l in lineas[-6:]:
            print("   ", l.strip()[:160], flush=True)
        for cmd in [c.strip() for c in a.comandos.split(";") if c.strip()]:
            fin2, texto2, dt2 = run_espera(r, cmd, a.timeout)
            print(f"[CMD] {cmd} fin={fin2} dt={dt2:.0f}s", flush=True)
            for l in texto2.splitlines()[-12:]:
                print("    |", l.strip()[:150], flush=True)
        run_espera(r, "run sync", 60)
        return 0
    finally:
        r.close()


if __name__ == "__main__":
    sys.exit(main())
