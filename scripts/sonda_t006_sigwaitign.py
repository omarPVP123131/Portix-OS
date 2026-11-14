#!/usr/bin/env python3
"""rt_sigtimedwait: señal ignorada no debe interrumpir."""
import argparse
import os
from pathlib import Path
import re
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from headless_runner import PortixHeadlessRunner  # noqa: E402
from rutas_imagenes import dentro_de_dist  # noqa: E402
ROOT = Path(__file__).resolve().parents[1]
BIN = ROOT / "build/packages/t006-sigwaitign-portix"
LINUX_BIN = ROOT / "build/packages/t006-sigwaitign-host"


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--img", type=Path, required=True)
    ap.add_argument("--serial", type=Path)
    ap.add_argument("--linux-action", action="store_true", help="usa el mismo ELF con rt_sigaction Linux que se probó en el anfitrión")
    ap.add_argument("--control-anterior", action="store_true")
    args = ap.parse_args()
    image = args.img.resolve()
    binary = LINUX_BIN if args.linux_action else BIN
    if not dentro_de_dist(image) or not image.is_file() or not binary.is_file(): return 1
    print(f"[INFO] disposición={'Linux' if args.linux_action else 'nativa'} ELF={binary.name}", flush=True)
    r = None; idx = 0
    try:
        r = PortixHeadlessRunner(str(image), verbose=False, silicon=True, conservar=True)
        r.start_http_server(port=8000); r.start_qemu()
        if not r.wait_for_pattern("init process PID=1 registered", timeout=90)[0]: return 1
        if not r.execute_and_verify(
                f"run curl -o /usr/local/t006-sigwaitign http://10.0.2.2:8000/{binary.name}",
                f"guardado exitosamente en '/usr/local/t006-sigwaitign' ({binary.stat().st_size} bytes)",
                "T-006: descarga sonda sigtimedwait/ignorada", timeout=60): return 1
        idx = r.get_log_len(); r.send_raw("run /usr/local/t006-sigwaitign\r")
        console, _ = r.wait_for_pattern("[RUN] ext2 sincronizado", start_idx=idx, timeout=60)
        with r.log_lock: text = r.log[idx:]
        for line in text.splitlines():
            if "T006-SIGWAITIGN" in line or "PROC: exit" in line: print(line, flush=True)
        leader = re.search(r"PROC: create PID=(\d+) name='/usr/local/t006-sigwaitign'", text)
        code = 61 if args.control_anterior else 0
        exited = leader and re.search(r"PROC: exit PID=" + leader.group(1) +
                                     r" name='/usr/local/t006-sigwaitign' code=" + str(code) + r"(?:\s|$)", text)
        marker = ("[T006-SIGWAITIGN-FAIL] EINTR falso por senal ignorada" if args.control_anterior else
                  "[T006-SIGWAITIGN-PASS] no_eintr=1 ignored=1 usr1=1 sender=1 hijo=0")
        if not console or not exited or marker not in text or "[T006-SIGWAITIGN-READY]" not in text:
            print(f"[FAIL] consola={console} líder={bool(exited)} marcador={marker in text}\n" + text[-5000:], flush=True)
            return 2
        print("[PASS] " + ("control: EINTR falso para señal ignorada" if args.control_anterior else
                           "señal ignorada no interrumpe sigtimedwait; recibe señal esperada"), flush=True)
        return 0
    finally:
        if r:
            if args.serial:
                args.serial.parent.mkdir(parents=True, exist_ok=True)
                with r.log_lock: args.serial.write_text(r.log[idx:] if idx else r.log, encoding="utf-8")
            r.close()

if __name__ == "__main__": sys.exit(main())
