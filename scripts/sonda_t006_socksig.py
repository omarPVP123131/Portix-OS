#!/usr/bin/env python3
"""Socketpair con señal bloqueada pendiente: EOF, espera y despertar reales."""
import argparse
import os
from pathlib import Path
import re
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from headless_runner import PortixHeadlessRunner  # noqa: E402
from rutas_imagenes import dentro_de_dist  # noqa: E402

ROOT = Path(__file__).resolve().parents[1]


def main() -> int:
    parser = argparse.ArgumentParser()
    parser.add_argument("--img", required=True, type=Path)
    parser.add_argument("--serial", type=Path)
    parser.add_argument("--native-setup", action="store_true",
                        help="usa ABI nativa sólo para enmascarar en el control v40")
    parser.add_argument("--control-anterior", action="store_true",
                        help="exige el EOF falso y salida 61, no un PASS normal")
    args = parser.parse_args()
    image = args.img.resolve()
    binary = ROOT / ("build/packages/t006-socksig-native" if args.native_setup else "build/packages/t006-socksig")
    if not dentro_de_dist(image) or not image.is_file() or not binary.is_file():
        return 1
    runner = None
    idx = 0
    try:
        runner = PortixHeadlessRunner(str(image), verbose=False, silicon=True, conservar=True)
        runner.start_http_server(port=8000)
        runner.start_qemu()
        if not runner.wait_for_pattern("init process PID=1 registered", timeout=90)[0]:
            return 1
        size = binary.stat().st_size
        if not runner.execute_and_verify(
                f"run curl -o /usr/local/t006-socksig http://10.0.2.2:8000/{binary.name}",
                f"guardado exitosamente en '/usr/local/t006-socksig' ({size} bytes)",
                "T-006: descarga sonda socket/señal", timeout=60):
            return 1
        idx = runner.get_log_len()
        runner.send_raw("run /usr/local/t006-socksig\r")
        console, _ = runner.wait_for_pattern("[RUN] ext2 sincronizado", start_idx=idx, timeout=60)
        with runner.log_lock:
            text = runner.log[idx:]
        for line in text.splitlines():
            if "T006-SOCKSIG" in line or "PROC: exit" in line:
                print(line, flush=True)
        leader = re.search(r"PROC: create PID=(\d+) name='/usr/local/t006-socksig'", text)
        code = 61 if args.control_anterior else 0
        exited = leader and re.search(r"PROC: exit PID=" + leader.group(1) +
                                     r" name='/usr/local/t006-socksig' code=" + str(code) + r"(?:\s|$)", text)
        marker = ("[T006-SOCKSIG-FAIL] EOF falso con escritor vivo" if args.control_anterior else
                  "[T006-SOCKSIG-PASS] bloqueada=1 sin_eof_falso=1 despertar=1 byte=H hijo=0 eagain=1 eof_real=1")
        if not console or not exited or marker not in text or "[T006-SOCKSIG-READY]" not in text:
            print(f"[FAIL] sonda: consola={console} líder={bool(exited)} marcador={marker in text}\n" + text[-4000:], flush=True)
            return 2
        print("[PASS] " + ("control: EOF falso reproducido" if args.control_anterior else
                           "señal bloqueada no interrumpe; socket despierta con byte real"), flush=True)
        return 0
    finally:
        if runner is not None:
            if args.serial:
                args.serial.parent.mkdir(parents=True, exist_ok=True)
                with runner.log_lock:
                    args.serial.write_text(runner.log[idx:] if idx else runner.log, encoding="utf-8")
            runner.close()


if __name__ == "__main__":
    sys.exit(main())
