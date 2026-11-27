#!/usr/bin/env python3
"""Ejercicio de cierre del síntoma «posix_spawn: Bad address» (familia TLB rancio).

Carga `t_spawn_stress` (estático, compilado en el anfitrión) en el invitado y lo
ejecuta N veces seguidas bajo afinidad multi-CPU. Criterio de cierre: las N
pasadas terminan con «T-SPAWN-FIN ... TODO-OK» y cero «T-SPAWN-FALLO».

Uso: python3 -u scripts/sonda_spawn_cierre.py --img build/dist/portix.img [--vueltas 20]
"""
import argparse
import os
import sys
import time
from pathlib import Path

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from headless_runner import PortixHeadlessRunner  # noqa: E402

RAIZ = Path(__file__).resolve().parent.parent


def main() -> int:
    ap = argparse.ArgumentParser()
    ap.add_argument("--img", type=Path, default=RAIZ / "build/dist/portix.img")
    ap.add_argument("--vueltas", type=int, default=20)
    ap.add_argument("--hilos", type=int, default=2)
    ap.add_argument("--spawns", type=int, default=250)
    args = ap.parse_args()

    pkg = RAIZ / "build" / "packages" / "t_spawn_stress"
    if not pkg.is_file():
        print(f"[FAIL] falta {pkg} (compilar t_spawn_stress.c estático)", flush=True)
        return 2

    r = PortixHeadlessRunner(str(args.img.resolve()), verbose=False,
                             silicon=True, conservar=True)
    try:
        r.start_http_server(port=8000)
        r.start_qemu()
        ok, _ = r.wait_for_pattern("init process PID=1 registered", timeout=90)
        if not ok:
            print("[FAIL] no arranco init", flush=True)
            return 2

        idx = r.get_log_len()
        r.send_command("run /bin/curl -o /tmp/t_spawn_stress http://10.0.2.2:8000/t_spawn_stress")
        r.wait_for_pattern("[RUN] de vuelta en la consola", start_idx=idx, timeout=120)
        idx = r.get_log_len()
        r.send_command("run /bin/busybox chmod 755 /tmp/t_spawn_stress")
        r.wait_for_pattern("[RUN] de vuelta en la consola", start_idx=idx, timeout=60)

        verdes = 0
        for v in range(1, args.vueltas + 1):
            idx = r.get_log_len()
            r.send_command(f"run /tmp/t_spawn_stress {args.hilos} {args.spawns}")
            ok, _ = r.wait_for_pattern("T-SPAWN-FIN", start_idx=idx, timeout=600)
            with r.log_lock:
                t = r.log[idx:]
            todo_ok = ok and "TODO-OK" in t and "T-SPAWN-FALLO" not in t
            verdes += 1 if todo_ok else 0
            fin = [l for l in t.splitlines() if "T-SPAWN-FIN" in l]
            print(f"[VUELTA {v}/{args.vueltas}] ok={todo_ok} {fin[-1].strip() if fin else '(sin FIN)'}",
                  flush=True)
            r.wait_for_pattern("[RUN] de vuelta en la consola", start_idx=idx, timeout=120)

        print(f"[RESUMEN SPAWN] verdes={verdes}/{args.vueltas} "
              f"{'CIERRE-OK' if verdes == args.vueltas else 'SIN-CIERRE'}", flush=True)
        return 0 if verdes == args.vueltas else 3
    finally:
        try:
            r.close()
        except Exception:
            pass


if __name__ == "__main__":
    sys.exit(main())
