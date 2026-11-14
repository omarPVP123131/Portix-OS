#!/usr/bin/env python3
"""Sonda T-006: modetest oficial de libdrm contra portix-vbe."""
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

ROOT = Path(__file__).resolve().parents[1]
CLIENT = ROOT / "build/packages/modetest"
CLIENT_SHA = "efee11b03e18ab2e1f66e8a398f2d140f559a46841063a15f2927e640dbba208"


def sha256(path: Path) -> str:
    h = hashlib.sha256()
    with path.open("rb") as f:
        for block in iter(lambda: f.read(1 << 20), b""):
            h.update(block)
    return h.hexdigest()


def instalar(r) -> bool:
    idx = r.get_log_len()
    r.send_command("run pkg deb-add libdrm-tests coreutils")
    deadline = time.monotonic() + 360
    while time.monotonic() < deadline:
        with r.log_lock:
            text = r.log[idx:]
        if "[DEB-OK]" in text:
            return True
        if "[DEB-FAIL]" in text:
            print("[FAIL] instalación libdrm-tests\n" + text[-5000:], flush=True)
            return False
        time.sleep(0.4)
    print("[FAIL] timeout instalando libdrm-tests", flush=True)
    return False


def main() -> int:
    ap = argparse.ArgumentParser()
    ap.add_argument("--img", type=Path, required=True)
    ap.add_argument("--reuse", action="store_true")
    ap.add_argument("--refresh-packages", action="store_true")
    ap.add_argument("--preserve", type=Path)
    ap.add_argument("--serial", type=Path)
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
        if not r.execute_and_verify("run /usr/bin/sha256sum /usr/bin/modetest", CLIENT_SHA,
                                    "T-006: modetest oficial íntegro", timeout=45):
            return 3
        idx = r.get_log_len()
        r.send_command("run /usr/bin/modetest -M portix-vbe -c")
        ok, _ = r.wait_for_pattern("[RUN] de vuelta en la consola", start_idx=idx, timeout=90)
        with r.log_lock:
            text = r.log[idx:]
        for line in text.splitlines():
            if any(word in line.lower() for word in ("connector", "virtual", "1024x768", "drm", "failed", "error", "proc: exit")):
                print(line, flush=True)
        exit0 = re.search(r"PROC: exit PID=\d+ name='/usr/bin/modetest' code=0", text)
        required = ("Connectors:", "Virtual-1", "connected", "1024x768")
        missing = [item for item in required if item not in text]
        if not ok or not exit0 or missing:
            print(f"[FAIL] modetest: consola={ok} exit0={bool(exit0)} faltan={missing}\n" + text[-7000:], flush=True)
            return 4
        print("[PASS] modetest oficial descubre Virtual-1 y 1024x768", flush=True)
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
