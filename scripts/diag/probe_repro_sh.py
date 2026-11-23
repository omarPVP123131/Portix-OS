#!/usr/bin/env python3
"""Repro mínimo: busybox sh sobre guion en dir ext2 creado en runtime vs. horneado."""
import sys
import time

sys.path.insert(0, "/home/user/portix-os/scripts")
from headless_runner import PortixHeadlessRunner  # noqa: E402


def run_espera(r, comando, timeout=60.0):
    idx = r.get_log_len()
    t0 = time.monotonic()
    r.send_command(comando)
    fin, _ = r.wait_for_pattern("[RUN] de vuelta en la consola", start_idx=idx, timeout=timeout)
    with r.log_lock:
        texto = r._limpiar_ansi("".join(r.log[idx:]))
    return fin, texto, time.monotonic() - t0


def main():
    r = PortixHeadlessRunner("build/dist/portix.img", verbose=False, silicon=True, conservar=True)
    try:
        r.start_qemu()
        ok, _ = r.wait_for_pattern("init process PID=1 registered", timeout=120)
        print("boot PID1:", ok, flush=True)
        if not ok:
            return 2
        cmds = [
            ("control horneado", "run /bin/busybox sh /usr/src/prueba_t1.sh", 90),
            ("mkdir runtime", "run /bin/busybox mkdir -p /usr/src/tst", 30),
            ("cp a runtime", "run /bin/cp /usr/src/prueba_t1.sh /usr/src/tst/a.sh", 30),
            ("guion en dir runtime", "run /bin/busybox sh /usr/src/tst/a.sh", 90),
            ("guion con set -eu", "run /bin/busybox sh /usr/src/linux-gui/compilar.sh", 30),
        ]
        for nombre, cmd, to in cmds:
            fin, texto, dt = run_espera(r, cmd, to)
            print(f"\n===== {nombre}: fin={fin} dt={dt:.0f}s =====", flush=True)
            print(texto[-1200:], flush=True)
        run_espera(r, "run sync", 60)
        return 0
    finally:
        r.close()


if __name__ == "__main__":
    sys.exit(main())
