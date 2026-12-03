#!/usr/bin/env python3
"""¿Se desaloja un proceso que vive en syscalls? (`portix-bench desalojo`).

Ejecuta los modos nada / calculo / syscall N veces y muestra el peor despertar
del medidor (100 sueños de 10 ms en la misma CPU que el competidor).

Uso: python3 -u scripts/sonda_desalojo.py [--img build/dist/portix.img] [--vueltas 2]
"""
import argparse
import re
import os
import sys
from pathlib import Path

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from headless_runner import PortixHeadlessRunner  # noqa: E402

RAIZ = Path(__file__).resolve().parent.parent


def smp(r):
    """(ticks_lapic, tsc, lapic_perdidos) de la CPU 1 según /proc/smp."""
    idx = r.get_log_len()
    r.send_command("cat /proc/smp")
    ok, t = r.wait_for_pattern("lapic_perdidos", start_idx=idx, timeout=15)
    r.wait_for_pattern("root@portix:", start_idx=idx + 1, timeout=5)
    m = re.search(r"ticks_lapic (\d+) pit \d+ tsc (\d+) pit_perdidos \d+ lapic_perdidos (\d+)", t)
    q = re.search(r"rodaja: fin (\d+) sin_cerrojo (\d+) sin_otro (\d+)(?: agotada_en_nucleo (\d+) cedida_al_volver (\d+))?", t)
    if not (m and q):
        return None
    return tuple(int(x or 0) for x in m.groups() + q.groups())


def main() -> int:
    ap = argparse.ArgumentParser()
    ap.add_argument("--img", type=Path, default=RAIZ / "build/dist/portix.img")
    ap.add_argument("--vueltas", type=int, default=2)
    ap.add_argument("--modos", default="nada,calculo,syscall")
    ap.add_argument("--medidores", default="dormido,activo")
    args = ap.parse_args()
    r = PortixHeadlessRunner(str(args.img.resolve()), verbose=False, silicon=True, conservar=True)
    try:
        r.start_qemu()
        if not r.wait_for_pattern("init process PID=1 registered", timeout=120)[0]:
            print("[FAIL] no arranco init", flush=True)
            return 2
        r.wait_for_pattern("root@portix:", timeout=30)
        for v in range(1, args.vueltas + 1):
            for modo, medidor in [(m, d) for d in args.medidores.split(",") for m in args.modos.split(",")]:
                antes = smp(r)
                idx = r.get_log_len()
                r.send_command(f"run portix-bench desalojo {modo} {medidor}")
                ok, t = r.wait_for_pattern(f"[DESALOJO-FIN] modo={modo} medidor={medidor}", start_idx=idx, timeout=90)
                lineas = [l.strip() for l in t.splitlines() if "[DESALOJO]" in l]
                cambios = len(re.findall(r"SCHED\[1\]", t))
                print(f"[vuelta {v}] {modo:8}/{medidor:7} {' | '.join(lineas) if ok else 'SIN FIN en 90 s'}", flush=True)
                r.wait_for_pattern("root@portix:", start_idx=idx + 1, timeout=10)
                despues = smp(r)
                if antes and despues:
                    print(f"           ticks_lapic +{despues[0]-antes[0]}  tsc +{despues[1]-antes[1]}"
                          f"  lapic_perdidos +{despues[2]-antes[2]}  SCHED[1]={cambios}"
                          f"  rodaja: fin +{despues[3]-antes[3]} sin_cerrojo +{despues[4]-antes[4]}"
                          f" sin_otro +{despues[5]-antes[5]} agotada_en_nucleo +{despues[6]-antes[6]}"
                          f" cedida_al_volver +{despues[7]-antes[7]}", flush=True)
        return 0
    finally:
        try:
            r.close()
        except Exception:
            pass


if __name__ == "__main__":
    sys.exit(main())
