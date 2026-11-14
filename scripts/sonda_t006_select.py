#!/usr/bin/env python3
"""Prueba select/pselect con pipes, señales y un byte real en stdin."""
import argparse
import os
from pathlib import Path
import re
import sys
import time

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from headless_runner import PortixHeadlessRunner  # noqa: E402
from rutas_imagenes import dentro_de_dist  # noqa: E402

ROOT = Path(__file__).resolve().parents[1]
BIN = ROOT / "build/packages/t006-select"
READY = "[T006-SELECT-STDIN-READY] enviar X"
PASS = "[T006-SELECT-PASS] pipe=1 eof=1 timeout=1 wake=1 errno=1 mask=1 signal=1 stdin=1"


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--img", type=Path, required=True)
    ap.add_argument("--serial", type=Path)
    args = ap.parse_args()
    img = args.img.resolve()
    if not dentro_de_dist(img) or not img.is_file() or not BIN.is_file(): return 1
    r = None
    idx = 0
    try:
        r = PortixHeadlessRunner(str(img), verbose=False, silicon=True, conservar=True)
        r.start_http_server(port=8000)
        r.start_qemu()
        if not r.wait_for_pattern("init process PID=1 registered", timeout=90)[0]: return 1
        size = BIN.stat().st_size
        if not r.execute_and_verify(
                "run curl -o /usr/local/t006-select http://10.0.2.2:8000/t006-select",
                f"guardado exitosamente en '/usr/local/t006-select' ({size} bytes)",
                "T-006: descarga sonda select", timeout=60): return 1
        idx = r.get_log_len()
        # Un solo Enter no introduce un LF espurio en stdin del cliente.
        r.send_raw("run /usr/local/t006-select\r")
        deadline = time.monotonic() + 45
        text = ""
        while time.monotonic() < deadline:
            with r.log_lock: text = r.log[idx:]
            if READY in text or "[T006-SELECT-FAIL]" in text or "[RUN] de vuelta en la consola" in text: break
            time.sleep(0.02)
        if READY not in text:
            r.wait_for_pattern("[RUN] de vuelta en la consola", start_idx=idx, timeout=5)
            with r.log_lock: text = r.log[idx:]
            print("[FAIL] select antes de la inyección de stdin\n" + text[-6000:], flush=True)
            return 2
        # Sin CR/LF: el único carácter suministrado al proceso es realmente X.
        r.send_raw("X")
        console, _ = r.wait_for_pattern("[RUN] de vuelta en la consola", start_idx=idx, timeout=25)
        with r.log_lock: text = r.log[idx:]
        for line in text.splitlines():
            if "T006-SELECT" in line or "PROC: exit" in line: print(line, flush=True)
        leader = re.search(r"PROC: create PID=(\d+) name='/usr/local/t006-select'", text)
        exit0 = leader and re.search(r"PROC: exit PID=" + leader.group(1) + r" name='/usr/local/t006-select' code=0(?:\s|$)", text)
        if not console or not exit0 or PASS not in text or "[T006-SELECT-FAIL]" in text:
            print("[FAIL] select: consola/salida/marcadores\n" + text[-6000:], flush=True)
            return 3
        print("[PASS] select/pselect, señales y stdin real", flush=True)
        return 0
    finally:
        if r:
            if args.serial:
                args.serial.parent.mkdir(parents=True, exist_ok=True)
                with r.log_lock: args.serial.write_text(r.log[idx:] if idx else r.log, encoding="utf-8")
            r.close()


if __name__ == "__main__": sys.exit(main())
