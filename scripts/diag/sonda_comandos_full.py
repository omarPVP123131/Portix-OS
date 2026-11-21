#!/usr/bin/env python3
"""Sonda de triaje: ejecuta comandos `run ...` en el invitado e imprime la
salida completa de cada uno (prueba_tuberia recorta a la cola)."""
import shlex
import sys
import time

sys.path.insert(0, "/home/user/portix-os/scripts")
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
    img = sys.argv[1]
    cmds = sys.argv[2:]
    r = PortixHeadlessRunner(img, verbose=False, silicon=True, conservar=True)
    try:
        r.start_qemu()
        ok, _ = r.wait_for_pattern("init process PID=1 registered", timeout=120)
        print("boot PID1:", ok, flush=True)
        if not ok:
            return 2
        for cmd in cmds:
            fin, texto, dt = run_espera(r, cmd, 120)
            print(f"\n===== {cmd}  (fin={fin} dt={dt:.0f}s) =====", flush=True)
            print(texto, flush=True)
            if not fin:
                return 1
        run_espera(r, "run sync", 60)
        return 0
    finally:
        r.stop()


if __name__ == "__main__":
    sys.exit(main())
