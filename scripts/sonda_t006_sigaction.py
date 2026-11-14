#!/usr/bin/env python3
"""A/B de rt_sigaction Linux con el mismo ELF estático que pasa en Linux."""
import argparse
import os
from pathlib import Path
import re
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from headless_runner import PortixHeadlessRunner  # noqa: E402
from rutas_imagenes import dentro_de_dist  # noqa: E402

ROOT = Path(__file__).resolve().parents[1]
BIN = ROOT / "build/packages/t006-sigaction-linux"


def main() -> int:
    ap = argparse.ArgumentParser()
    ap.add_argument("--img", type=Path, required=True)
    ap.add_argument("--serial", type=Path)
    ap.add_argument("--control-v46", action="store_true",
                    help="exige los defectos de tamaño y layout del kernel v46")
    args = ap.parse_args()
    image = args.img.resolve()
    if not dentro_de_dist(image) or not image.is_file() or not BIN.is_file():
        print("[FAIL] imagen o ELF de sonda ausente", flush=True)
        return 1
    runner = None
    first = 0
    try:
        runner = PortixHeadlessRunner(str(image), verbose=False, silicon=True, conservar=True)
        runner.start_http_server(port=8000)
        runner.start_qemu()
        if not runner.wait_for_pattern("init process PID=1 registered", timeout=90)[0]:
            print("[FAIL] no arrancó init; el fixture no se ejecutó", flush=True)
            return 1
        size = BIN.stat().st_size
        if not runner.execute_and_verify(
                "run curl -o /usr/local/t006-sigaction http://10.0.2.2:8000/t006-sigaction-linux",
                f"guardado exitosamente en '/usr/local/t006-sigaction' ({size} bytes)",
                "T-006: descarga sonda rt_sigaction Linux", timeout=60):
            return 1
        first = runner.get_log_len()
        if args.control_v46:
            cases = [
                ("size", 41, ["[T006-SIGACTION-SIZE-FAIL] sigsetsize"]),
                ("layout", 42, ["[T006-SIGACTION-LAYOUT-FAIL] handler/flags/restorer/mask"]),
            ]
        else:
            cases = [
                ("size", 0, ["[T006-SIGACTION-SIZE-PASS]"]),
                ("layout", 0, ["[T006-SIGACTION-LAYOUT-PASS]"]),
                ("handler", 0, ["[T006-SIGACTION-HANDLER-PASS]"]),
                ("fork", 0, ["[T006-SIGACTION-FORK-PASS]"]),
                ("all", 0, ["[T006-SIGACTION-SIZE-PASS]", "[T006-SIGACTION-LAYOUT-PASS]",
                            "[T006-SIGACTION-HANDLER-PASS]", "[T006-SIGACTION-FORK-PASS]",
                            "[T006-SIGACTION-PASS]"]),
            ]
        for case, code, markers in cases:
            idx = runner.get_log_len()
            print(f"[INFO] caso {case}: salida esperada {code}", flush=True)
            runner.send_raw(f"run /usr/local/t006-sigaction {case}\r")
            console, _ = runner.wait_for_pattern("[RUN] ext2 sincronizado", start_idx=idx, timeout=60)
            with runner.log_lock:
                text = runner.log[idx:]
            for line in text.splitlines():
                if "T006-SIGACTION" in line or "PROC: exit" in line or "rt_sigreturn" in line:
                    print(line, flush=True)
            leader = re.search(r"PROC: create PID=(\d+) name='/usr/local/t006-sigaction'", text)
            exited = leader and re.search(
                r"PROC: exit PID=" + leader.group(1) + r" name='/usr/local/t006-sigaction' code="
                + str(code) + r"(?:\s|$)", text)
            missing = [m for m in markers if m not in text]
            unexpected = not args.control_v46 and bool(re.search(r"\[T006-SIGACTION[^\]]*-FAIL\]", text))
            if not console or not exited or missing or unexpected:
                print(f"[FAIL] {case}: consola={console} salida={bool(exited)} faltan={missing}\n" + text[-5000:], flush=True)
                return 2
        if args.control_v46:
            print("[PASS] control: fallos de tamaño y layout Linux reproducidos", flush=True)
        else:
            print("[PASS] rt_sigaction Linux dirigido, restorer y fork; líderes 0", flush=True)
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
