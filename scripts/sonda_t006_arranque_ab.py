#!/usr/bin/env python3
"""Muestreo alternado de arranque BIOS; registra cada fallo sin reintentos ocultos.

Una pasada no es la suite integral. Si alguna ejecución no llega a PID 1, RC 2;
se registran también las muestras del control y se conservan series individuales.
"""
import argparse
import hashlib
import os
from pathlib import Path
import sys
import time

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from headless_runner import PortixHeadlessRunner  # noqa: E402
from rutas_imagenes import dentro_de_dist  # noqa: E402


def sha256(path):
    h = hashlib.sha256()
    with path.open("rb") as f:
        for chunk in iter(lambda: f.read(1 << 20), b""):
            h.update(chunk)
    return h.hexdigest()


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--img-a", type=Path, required=True)
    ap.add_argument("--img-b", type=Path, required=True)
    ap.add_argument("--runs", type=int, default=8)
    ap.add_argument("--out", type=Path, required=True)
    args = ap.parse_args()
    imgs = {"A": args.img_a.resolve(), "B": args.img_b.resolve()}
    if not 1 <= args.runs <= 20 or any(not dentro_de_dist(p) or not p.is_file() for p in imgs.values()):
        return 1
    args.out.mkdir(parents=True, exist_ok=True)
    hashes = {name: sha256(path) for name, path in imgs.items()}
    for name in imgs:
        print(f"[INFO] imagen {name} {imgs[name]} sha256={hashes[name]}", flush=True)
    totals = {"A": {}, "B": {}}
    for i in range(1, args.runs + 1):
        for name in ("A", "B") if i % 2 else ("B", "A"):
            r = None; state = "timeout"
            try:
                r = PortixHeadlessRunner(str(imgs[name]), verbose=False, silicon=True, conservar=False)
                r.start_qemu()
                deadline = time.monotonic() + 60
                while time.monotonic() < deadline:
                    with r.log_lock: log = r.log
                    if "init process PID=1 registered" in log:
                        state = "pid1"
                        break
                    if "[MODO DEGRADADO] raiz ext2 no montada" in log:
                        state = "sin-raiz"
                        break
                    if r.proc.poll() is not None:
                        state = "qemu-exit"
                        break
                    time.sleep(0.05)
            except Exception as exc:
                state = "arnes-error"
                print(f"[ERROR] {name} {i}: {exc!r}", flush=True)
            finally:
                if r is not None:
                    with r.log_lock: log = r.log
                    (args.out / f"arranque-{name}-{i:02d}-serial.log").write_text(log, encoding="utf-8")
                    r.close()
            totals[name][state] = totals[name].get(state, 0) + 1
            print(f"[MUESTRA] {name} {i}/{args.runs}: {state}", flush=True)
    for name in imgs:
        intacta = sha256(imgs[name]) == hashes[name]
        print(f"[RESUMEN] {name}: {totals[name]} imagen_intacta={intacta}", flush=True)
        if not intacta: return 1
    if any(totals[name].get("pid1", 0) != args.runs for name in imgs):
        print("[FAIL] hubo arranques que no llegaron a PID 1; ver series individuales", flush=True)
        return 2
    print("[PASS] todas las muestras observadas alcanzaron PID 1", flush=True)
    return 0

if __name__ == "__main__": sys.exit(main())
