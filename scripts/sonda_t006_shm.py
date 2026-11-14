#!/usr/bin/env python3
"""Prueba dirigida T-006: visibilidad real de memfd MAP_SHARED entre procesos.

No usa msync en las comprobaciones cruzadas. RC 0 = todas las lecturas pasan;
RC 2 = el invitado ejecutó el fixture pero falló; RC 1 = arnés/transporte.
"""
import argparse
import os
from pathlib import Path
import re
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from headless_runner import PortixHeadlessRunner  # noqa: E402
from rutas_imagenes import dentro_de_dist  # noqa: E402

ROOT = Path(__file__).resolve().parents[1]
BINARIO = ROOT / "build/packages/t006_shm"
MARCA = "[T006-SHM-PASS] independiente=8192 heredado=4096 remaps=16 sin_msync=1"


def main() -> int:
    ap = argparse.ArgumentParser()
    ap.add_argument("--img", default=str(ROOT / "build/dist/portix.img"), type=Path)
    ap.add_argument("--serial", type=Path)
    args = ap.parse_args()
    imagen = args.img.resolve()
    if not dentro_de_dist(imagen) or not imagen.is_file():
        print("[FAIL] imagen fuera de build/dist o inexistente", flush=True)
        return 1
    if not BINARIO.is_file():
        print("[FAIL] falta build/packages/t006_shm; compilar scripts/sondas/t006_shm.c", flush=True)
        return 1

    r = None
    idx = 0
    try:
        r = PortixHeadlessRunner(str(imagen), verbose=False, silicon=True, conservar=False)
        r.start_http_server(port=8000)
        r.start_qemu()
        ok, _ = r.wait_for_pattern("init process PID=1 registered", timeout=90)
        if not ok:
            print("[FAIL] no arrancó init", flush=True)
            return 1
        size = BINARIO.stat().st_size
        if not r.execute_and_verify(
                "run curl -o /usr/local/t006shm http://10.0.2.2:8000/t006_shm",
                f"guardado exitosamente en '/usr/local/t006shm' ({size} bytes)",
                "T-006: descarga del fixture memfd", timeout=60):
            print("[FAIL] transporte del fixture", flush=True)
            return 1
        idx = r.get_log_len()
        r.send_raw("run /usr/local/t006shm\r")
        fin, _ = r.wait_for_pattern("[RUN] ext2 sincronizado", start_idx=idx, timeout=60)
        with r.log_lock:
            texto = r.log[idx:]
        for linea in texto.splitlines():
            if "T006-SHM" in linea or "PROC: exit" in linea:
                print(linea, flush=True)
        lider = re.search(r"PROC: create PID=(\d+) name='/usr/local/t006shm'", texto)
        salida0 = lider and re.search(r"PROC: exit PID=" + lider.group(1) +
                                     r" name='/usr/local/t006shm' code=0(?:\s|$)", texto)
        if not fin or MARCA not in texto or not salida0 or "[T006-SHM-FAIL]" in texto:
            print(f"[FAIL] memfd: consola={fin} salida0={bool(salida0)} marca={MARCA in texto}\n" + texto[-4000:], flush=True)
            return 2
        print("[PASS] T-006 memfd: procesos independientes + herencia fork + 16 remaps; líder 0", flush=True)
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
