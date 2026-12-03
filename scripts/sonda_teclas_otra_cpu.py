#!/usr/bin/env python3
"""Entrada por la serie leída desde la otra CPU (`portix-bench teclas`).

El lector se fija a la CPU 1 y lee con `poll_key` mientras el temporizador del
BSP vacía la misma UART. La sonda envía de golpe una ráfaga conocida y exige
que lleguen todos los bytes, una vez y en orden. Repite N vueltas.

Uso: python3 -u scripts/sonda_teclas_otra_cpu.py [--img build/dist/portix.img] [--vueltas 10] [--n 2000]
"""
import argparse
import os
import sys
from pathlib import Path

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from headless_runner import PortixHeadlessRunner  # noqa: E402

RAIZ = Path(__file__).resolve().parent.parent
PATRON = "abcdefghijklmnoprstuvwxyz0123456789"


def main() -> int:
    ap = argparse.ArgumentParser()
    ap.add_argument("--img", type=Path, default=RAIZ / "build/dist/portix.img")
    ap.add_argument("--vueltas", type=int, default=10)
    ap.add_argument("--n", type=int, default=2000)
    args = ap.parse_args()
    rafaga = "".join(PATRON[i % len(PATRON)] for i in range(args.n))

    r = PortixHeadlessRunner(str(args.img.resolve()), verbose=False, silicon=True, conservar=True)
    verdes = 0
    try:
        r.start_qemu()
        ok, _ = r.wait_for_pattern("init process PID=1 registered", timeout=120)
        if not ok:
            print("[FAIL] no arranco init", flush=True)
            return 2
        r.wait_for_pattern("root@portix:", timeout=30)
        for v in range(1, args.vueltas + 1):
            idx = r.get_log_len()
            r.send_command(f"run portix-bench teclas {args.n}")
            ok, t = r.wait_for_pattern("[TECLAS] listo", start_idx=idx, timeout=30)
            if not ok:
                print(f"[vuelta {v}] no llego '[TECLAS] listo'", flush=True)
                break
            r.send_raw(rafaga)
            ok, t = r.wait_for_pattern(r"\[TECLAS-(OK|FALLO)\][^\n]*", start_idx=idx, timeout=60, regex=True)
            linea = next((l for l in t.splitlines() if "[TECLAS-" in l or "[TECLAS] listo" in l), "")
            fin = [l.strip() for l in t.splitlines() if "[TECLAS-" in l]
            print(f"[vuelta {v}] {linea.strip()} | {fin[-1] if fin else 'SIN RESULTADO'}", flush=True)
            verdes += 1 if fin and "[TECLAS-OK]" in fin[-1] else 0
            r.wait_for_pattern("root@portix:", start_idx=idx + 1, timeout=10)
            r.send_command("")
        print(f"RESULTADO: {verdes}/{args.vueltas} vueltas sin perdidas", flush=True)
        return 0 if verdes == args.vueltas else 1
    finally:
        try:
            r.close()
        except Exception:
            pass


if __name__ == "__main__":
    sys.exit(main())
