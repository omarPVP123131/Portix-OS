#!/usr/bin/env python3
"""Ejecuta el ELF dinámico de glibc que probó sigaction en el anfitrión."""
import argparse
import hashlib
import os
from pathlib import Path
import re
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from headless_runner import PortixHeadlessRunner  # noqa: E402
from rutas_imagenes import dentro_de_dist  # noqa: E402

ROOT = Path(__file__).resolve().parents[1]
BIN = ROOT / "build/packages/t006-sigaction-glibc"


def main() -> int:
    ap = argparse.ArgumentParser()
    ap.add_argument("--img", type=Path, required=True)
    ap.add_argument("--serial", type=Path)
    args = ap.parse_args()
    image = args.img.resolve()
    if not dentro_de_dist(image) or not image.is_file() or not BIN.is_file():
        print("[FAIL] imagen o ELF dinámico ausente", flush=True)
        return 1
    print(f"[INFO] ELF dinámico sha256={hashlib.sha256(BIN.read_bytes()).hexdigest()}", flush=True)
    runner = None
    first = 0
    try:
        runner = PortixHeadlessRunner(str(image), verbose=False, silicon=True, conservar=True)
        runner.start_http_server(port=8000)
        runner.start_qemu()
        if not runner.wait_for_pattern("init process PID=1 registered", timeout=90)[0]:
            print("[FAIL] no arrancó init; el fixture no se ejecutó", flush=True)
            return 1
        if not runner.execute_and_verify(
                "run curl -o /usr/local/t006-sigaction-glibc http://10.0.2.2:8000/t006-sigaction-glibc",
                f"guardado exitosamente en '/usr/local/t006-sigaction-glibc' ({BIN.stat().st_size} bytes)",
                "T-006: descarga prueba sigaction glibc", timeout=60):
            return 1
        first = runner.get_log_len()
        runner.send_raw("run /usr/local/t006-sigaction-glibc\r")
        console, _ = runner.wait_for_pattern("[RUN] ext2 sincronizado", start_idx=first, timeout=60)
        with runner.log_lock:
            text = runner.log[first:]
        for line in text.splitlines():
            if "T006-SIGACTION-GLIBC" in line or "PROC: exit" in line or "rt_sigreturn" in line:
                print(line, flush=True)
        leader = re.search(r"PROC: create PID=(\d+) name='/usr/local/t006-sigaction-glibc'", text)
        exited = leader and re.search(
            r"PROC: exit PID=" + leader.group(1) + r" name='/usr/local/t006-sigaction-glibc' code=0(?:\s|$)", text)
        marker = "[T006-SIGACTION-GLIBC-PASS] glibc=1 handler=1 restorer=1 mask=1 fork=1 ignore=1"
        if not console or not exited or marker not in text or "[T006-SIGACTION-GLIBC-FAIL]" in text:
            print(f"[FAIL] consola={console} líder={bool(exited)} marcador={marker in text}\n" + text[-5000:], flush=True)
            return 2
        print("[PASS] glibc: sigaction/handler/restorer/máscara/fork/ignorar, líder 0", flush=True)
        return 0
    finally:
        if runner is not None:
            if args.serial:
                args.serial.parent.mkdir(parents=True, exist_ok=True)
                with runner.log_lock:
                    args.serial.write_text(runner.log[first:] if first else runner.log, encoding="utf-8")
            runner.close()


if __name__ == "__main__":
    sys.exit(main())
