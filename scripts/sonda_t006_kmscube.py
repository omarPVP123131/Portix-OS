#!/usr/bin/env python3
"""Sonda T-006: kmscube oficial, GBM/EGL y scanout DRM real."""
import argparse
import hashlib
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
CLIENT = ROOT / "build/packages/kmscube"
CLIENT_SHA = "62fefff785138c95d54affbfeca03feb7eb9682e2ad98046d41e38c8473e15df"


def sha256(path: Path) -> str:
    h = hashlib.sha256()
    with path.open("rb") as f:
        for block in iter(lambda: f.read(1 << 20), b""):
            h.update(block)
    return h.hexdigest()


def instalar(r) -> bool:
    idx = r.get_log_len()
    # libgl1-mesa-dri se pide explícitamente: el objetivo incluye el
    # rasterizador Mesa real, no sólo las bibliotecas de dispatcheo GLVND.
    r.send_command("run pkg deb-add kmscube libgl1-mesa-dri coreutils")
    deadline = time.monotonic() + 600
    while time.monotonic() < deadline:
        with r.log_lock:
            text = r.log[idx:]
        if "[DEB-OK]" in text:
            return True
        if "[DEB-FAIL]" in text:
            print("[FAIL] instalación kmscube/Mesa\n" + text[-8000:], flush=True)
            return False
        time.sleep(0.4)
    print("[FAIL] timeout instalando kmscube/Mesa", flush=True)
    return False


def verificar_captura(path: Path) -> None:
    width, height, rows, channels = leer_png(path)
    colors = set()
    step_y = max(1, height // 64)
    step_x = max(1, width // 64)
    for y in range(0, height, step_y):
        for x in range(0, width, step_x):
            i = x * channels
            colors.add(tuple(rows[y][i:i + 3]))
    if len(colors) < 16:
        raise AssertionError(f"captura casi uniforme: sólo {len(colors)} colores en la rejilla")
    print(f"[PASS] captura QMP {width}x{height}: {len(colors)} colores en la rejilla", flush=True)


def main() -> int:
    ap = argparse.ArgumentParser()
    ap.add_argument("--img", type=Path, required=True)
    ap.add_argument("--reuse", action="store_true")
    ap.add_argument("--refresh-packages", action="store_true")
    ap.add_argument("--preserve", type=Path)
    ap.add_argument("--serial", type=Path)
    ap.add_argument("--capture", type=Path, required=True)
    args = ap.parse_args()
    image = args.img.resolve()
    if not dentro_de_dist(image) or not image.is_file() or not CLIENT.is_file() or sha256(CLIENT) != CLIENT_SHA:
        return 1
    if args.preserve:
        dest = args.preserve.resolve()
        if not dentro_de_dist(dest) or dest.exists():
            return 1
        os.environ["PORTIX_CONSERVAR_IMG"] = str(dest)
    else:
        os.environ.pop("PORTIX_CONSERVAR_IMG", None)
    r = None
    idx = 0
    try:
        r = PortixHeadlessRunner(str(image), verbose=False, silicon=True, conservar=True)
        r.start_http_server(port=8000)
        r.start_qemu()
        if not r.wait_for_pattern("init process PID=1 registered", timeout=90)[0]:
            return 1
        if (not args.reuse or args.refresh_packages) and not instalar(r):
            return 2
        if not r.execute_and_verify("run /usr/bin/sha256sum /usr/bin/kmscube", CLIENT_SHA,
                                    "T-006: kmscube oficial íntegro", timeout=45):
            return 3
        idx = r.get_log_len()
        r.send_command("run /usr/bin/kmscube -D /dev/dri/card0 --count=2")
        ok, _ = r.wait_for_pattern("[RUN] de vuelta en la consola", start_idx=idx, timeout=150)
        with r.log_lock:
            text = r.log[idx:]
        for line in text.splitlines():
            if any(word in line.lower() for word in (
                    "gbm", "egl", "gles", "drm", "rendered", "failed", "error",
                    "exception", "proc: exit", "unknown", "llvmpipe", "swrast")):
                print(line, flush=True)
        args.capture.parent.mkdir(parents=True, exist_ok=True)
        response = r.qmp("screendump", {"filename": str(args.capture.resolve()), "format": "png"})
        print(f"[INFO] screendump={response!r}", flush=True)
        exit0 = re.search(r"PROC: exit PID=\d+ name='/usr/bin/kmscube' code=0", text)
        required = ("Rendered 1 frames",)
        missing = [item for item in required if item not in text]
        if not ok or not exit0 or missing:
            print(f"[FAIL] kmscube: consola={ok} exit0={bool(exit0)} faltan={missing}\n" + text[-9000:], flush=True)
            return 4
        if not args.capture.is_file():
            return 5
        verificar_captura(args.capture)
        print("[PASS] kmscube oficial renderizó dos frames y completó page-flips", flush=True)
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
