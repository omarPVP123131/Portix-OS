#!/usr/bin/env python3
"""T-006: presentación VBE, evento DRM real y espera select/poll.

La captura QMP debe coincidir con cuatro colores del segundo BO; la sonda no
reclama vsync de hardware. RC 0 exige evento, limpieza, captura y salida 0.
"""
import argparse
import os
from pathlib import Path
import re
import sys
import time

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from headless_runner import PortixHeadlessRunner  # noqa: E402
from rutas_imagenes import dentro_de_dist  # noqa: E402
from sonda_t006_drm import leer_png  # noqa: E402

ROOT = Path(__file__).resolve().parents[1]
BIN = ROOT / "build/packages/t006-drmflip"
HELPER = ROOT / "build/packages/t006-fdexec"
READY = "[T006-FLIP-SCANOUT-READY] yellow=1 cyan=1 magenta=1 black=1"
PASS = "[T006-FLIP-PASS] copy=1 poll=1 select=1 pselect=1 event=1 isolation=1 dup=1 queue=1 fork=1 exec=1 emfile=1"


def verificar_captura(path):
    width, height, rows, channels = leer_png(path)
    checks = ((width // 4, height // 4, (255, 255, 0), "amarillo"),
              (width * 3 // 4, height // 4, (0, 255, 255), "cian"),
              (width // 4, height * 3 // 4, (255, 0, 255), "magenta"),
              (width * 3 // 4, height * 3 // 4, (0, 0, 0), "negro"))
    observed = []
    for x, y, expected, name in checks:
        i = x * channels
        color = tuple(rows[y][i:i + 3])
        observed.append(f"{name}@{x},{y}={color}")
        if color != expected:
            raise AssertionError(f"QMP: {name} esperado={expected} observado={color}")
    print(f"[PASS] QMP {width}x{height}: " + ", ".join(observed), flush=True)


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--img", type=Path, required=True)
    ap.add_argument("--serial", type=Path)
    ap.add_argument("--capture", type=Path, required=True)
    args = ap.parse_args()
    img = args.img.resolve()
    if not dentro_de_dist(img) or not img.is_file() or not BIN.is_file() or not HELPER.is_file():
        return 1
    r = None
    idx = 0
    try:
        r = PortixHeadlessRunner(str(img), verbose=False, silicon=True, conservar=True)
        r.start_http_server(port=8000)
        r.start_qemu()
        if not r.wait_for_pattern("init process PID=1 registered", timeout=90)[0]:
            return 1
        for binary, label in ((BIN, "sonda de presentación"), (HELPER, "destino exec")):
            size = binary.stat().st_size
            name = binary.name
            if not r.execute_and_verify(
                    f"run curl -o /usr/local/{name} http://10.0.2.2:8000/{name}",
                    f"guardado exitosamente en '/usr/local/{name}' ({size} bytes)",
                    f"T-006: descarga {label}", timeout=60):
                return 1
        idx = r.get_log_len()
        r.send_command("run /usr/local/t006-drmflip")
        deadline = time.monotonic() + 150
        while time.monotonic() < deadline:
            with r.log_lock:
                text = r.log[idx:]
            if READY in text or "[T006-FLIP-FAIL]" in text or "[RUN] de vuelta en la consola" in text:
                break
            time.sleep(0.1)
        if READY not in text:
            # Esperar el código del proceso si éste ya ha informado su fallo.
            if "[T006-FLIP-FAIL]" in text:
                r.wait_for_pattern("[RUN] de vuelta en la consola", start_idx=idx, timeout=20)
            with r.log_lock:
                text = r.log[idx:]
            print("[FAIL] presentación no llegó al punto de captura\n" + text[-4000:], flush=True)
            return 2
        args.capture.parent.mkdir(parents=True, exist_ok=True)
        args.capture.unlink(missing_ok=True)
        response = r.qmp("screendump", {"filename": str(args.capture.resolve()), "format": "png"})
        print(f"[INFO] screendump={response!r}", flush=True)
        if b'"return"' not in response or not args.capture.is_file():
            return 3
        verificar_captura(args.capture)
        console, _ = r.wait_for_pattern("[RUN] de vuelta en la consola", start_idx=idx, timeout=30)
        with r.log_lock:
            text = r.log[idx:]
        for line in text.splitlines():
            if "T006-FLIP" in line or "PROC: exit" in line:
                print(line, flush=True)
        leader = re.search(r"PROC: create PID=(\d+) name='/usr/local/t006-drmflip'", text)
        exit0 = leader and re.search(r"PROC: exit PID=" + leader.group(1) + r" name='/usr/local/t006-drmflip' code=0(?:\s|$)", text)
        required = (PASS, "[T006-FLIP-READ-PASS]", "[T006-FLIP-FORK-PASS]",
                    "[T006-FLIP-EXEC-PASS]", "[T006-FLIP-QUEUE-PASS]")
        missing = [m for m in required if m not in text]
        if not console or not exit0 or missing or "[T006-FLIP-FAIL]" in text or "[T006-FLIP-EXEC-FAIL]" in text:
            print(f"[FAIL] presentación: consola={console} exit0={bool(exit0)} faltan={missing}\n" + text[-4000:], flush=True)
            return 4
        print("[PASS] presentación VBE con evento y espera; sin prometer vsync físico", flush=True)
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
