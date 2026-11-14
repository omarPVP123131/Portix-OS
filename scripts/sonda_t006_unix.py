#!/usr/bin/env python3
"""Transporte mínimo T-006: sendmsg/recvmsg bidireccional AF_UNIX."""
import argparse
import os
from pathlib import Path
import re
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from headless_runner import PortixHeadlessRunner  # noqa: E402
from rutas_imagenes import dentro_de_dist  # noqa: E402
ROOT = Path(__file__).resolve().parents[1]
BIN = ROOT / "build/packages/t006_unix"
MARCA = "[T006-UNIX-PASS] request=24 response=124 bidireccional=1"


def evaluar_resultado(texto, consola):
    """Exige marcador, final del comando y salida 0 del líder, no de un hijo."""
    lider = re.search(r"PROC: create PID=(\d+) name='/usr/local/t006unix'", texto)
    salida0 = bool(lider and re.search(r"PROC: exit PID=" + lider.group(1) +
                                      r" name='/usr/local/t006unix' code=0(?:\s|$)", texto))
    marca = MARCA in texto
    correcto = bool(consola and marca and salida0 and "[T006-UNIX-FAIL]" not in texto)
    return correcto, salida0, marca


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--img", type=Path, default=ROOT / "build/dist/portix.img")
    ap.add_argument("--serial", type=Path)
    args = ap.parse_args()
    img = args.img.resolve()
    if not dentro_de_dist(img) or not img.is_file() or not BIN.is_file():
        print("[FAIL] imagen o fixture AF_UNIX ausente", flush=True)
        return 1
    r = None
    idx = 0
    try:
        r = PortixHeadlessRunner(str(img), verbose=False, silicon=True, conservar=False)
        r.start_http_server(port=8000)
        r.start_qemu()
        if not r.wait_for_pattern("init process PID=1 registered", timeout=90)[0]:
            print("[FAIL] no arrancó init; el fixture no se ejecutó", flush=True)
            return 1
        size = BIN.stat().st_size
        if not r.execute_and_verify("run curl -o /usr/local/t006unix http://10.0.2.2:8000/t006_unix",
                f"guardado exitosamente en '/usr/local/t006unix' ({size} bytes)", "descarga T-006 UNIX", timeout=60):
            return 1
        idx = r.get_log_len()
        r.send_command("run /usr/local/t006unix")
        consola, _ = r.wait_for_pattern("[RUN] ext2 sincronizado", start_idx=idx, timeout=60)
        with r.log_lock:
            texto = r.log[idx:]
        for linea in texto.splitlines():
            if "T006-UNIX" in linea or "PROC: exit" in linea:
                print(linea, flush=True)
        correcto, salida0, marca = evaluar_resultado(texto, consola)
        if not correcto:
            print(f"[FAIL] AF_UNIX: consola={consola} líder={salida0} marca={marca}\n" + texto[-3000:], flush=True)
            return 2
        print("[PASS] sendmsg/recvmsg bidireccional 24/124; líder 0", flush=True)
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
