#!/usr/bin/env python3
"""Regresión T-006: mremap y pistas mmap frente a reservas existentes."""
import argparse
import os
from pathlib import Path
import re
import sys
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from headless_runner import PortixHeadlessRunner  # noqa: E402
from rutas_imagenes import dentro_de_dist  # noqa: E402

ROOT = Path(__file__).resolve().parents[1]
BIN = ROOT / "build/packages/t006-mremap"
PASS = "[T006-MREMAP-PASS] lazy_neighbor=1 highwater=1 hints=1 payload=1 independent=1"


def main() -> int:
    ap = argparse.ArgumentParser()
    ap.add_argument("--img", type=Path, required=True)
    ap.add_argument("--serial", type=Path)
    args = ap.parse_args()
    img = args.img.resolve()
    if not dentro_de_dist(img) or not img.is_file() or not BIN.is_file():
        return 1
    r = None
    idx = 0
    try:
        # Trabaja siempre sobre la copia privada del runner; no altera --img.
        r = PortixHeadlessRunner(str(img), verbose=False, silicon=True, conservar=True)
        r.start_http_server(port=8000)
        r.start_qemu()
        if not r.wait_for_pattern("init process PID=1 registered", timeout=90)[0]:
            return 1
        size = BIN.stat().st_size
        if not r.execute_and_verify(
                "run curl -o /usr/local/t006-mremap http://10.0.2.2:8000/t006-mremap",
                f"guardado exitosamente en '/usr/local/t006-mremap' ({size} bytes)",
                "T-006: descarga sonda mremap", timeout=60):
            return 1
        idx = r.get_log_len()
        r.send_command("run /usr/local/t006-mremap")
        consola, _ = r.wait_for_pattern("[RUN] de vuelta en la consola", start_idx=idx, timeout=30)
        with r.log_lock:
            texto = r.log[idx:]
        for linea in texto.splitlines():
            if "T006-MREMAP" in linea or "T006-MMAP" in linea or "PROC: exit" in linea:
                print(linea, flush=True)
        exit0 = re.search(r"PROC: exit PID=\d+ name='/usr/local/t006-mremap' code=0(?:\s|$)", texto)
        if not consola or PASS not in texto or "[T006-MREMAP-FAIL]" in texto or not exit0:
            print(f"[FAIL] regresión mremap/mmap: consola={consola} exit0={bool(exit0)}\n" + texto[-2500:], flush=True)
            return 2
        print("[PASS] mremap y pistas mmap preservan las VMA independientes", flush=True)
        return 0
    finally:
        if r is not None:
            if args.serial:
                args.serial.parent.mkdir(parents=True, exist_ok=True)
                with r.log_lock:
                    args.serial.write_text(r.log[idx:] if idx else r.log, encoding="utf-8")
            r.close()


if __name__ == "__main__":
    sys.exit(main())
