#!/usr/bin/env python3
"""T-006: ABI de máscaras Linux y pselect, con controles negativos v40."""
import argparse
import os
from pathlib import Path
import re
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from headless_runner import PortixHeadlessRunner  # noqa: E402
from rutas_imagenes import dentro_de_dist  # noqa: E402

ROOT = Path(__file__).resolve().parents[1]
BIN = ROOT / "build/packages/t006-sigmask"


def main() -> int:
    parser = argparse.ArgumentParser()
    parser.add_argument("--img", type=Path, required=True)
    parser.add_argument("--serial", type=Path)
    controls = parser.add_mutually_exclusive_group()
    controls.add_argument("--control-anterior", action="store_true",
                          help="exige los cuatro fallos independientes de v40")
    controls.add_argument("--control-mask64", action="store_true",
                          help="exige el rechazo de máscara completa de v41")
    controls.add_argument("--control-badsig", action="store_true",
                          help="exige el errno incorrecto para señal 65")
    args = parser.parse_args()
    img = args.img.resolve()
    if not dentro_de_dist(img) or not img.is_file() or not BIN.is_file():
        return 1
    runner = None
    first = 0
    try:
        runner = PortixHeadlessRunner(str(img), verbose=False, silicon=True, conservar=True)
        runner.start_http_server(port=8000)
        runner.start_qemu()
        if not runner.wait_for_pattern("init process PID=1 registered", timeout=90)[0]:
            return 1
        size = BIN.stat().st_size
        if not runner.execute_and_verify(
                "run curl -o /usr/local/t006-sigmask http://10.0.2.2:8000/t006-sigmask",
                f"guardado exitosamente en '/usr/local/t006-sigmask' ({size} bytes)",
                "T-006: descarga sonda ABI señales Linux", timeout=60):
            return 1
        first = runner.get_log_len()
        if args.control_anterior:
            cases = [
                ("size", 41, ["[T006-SIGMASK-SIZE-FAIL] sigsetsize"]),
                ("mask", 42, ["[T006-SIGMASK-MASK-FAIL] bits Linux set/query"]),
                ("pending", 43, ["[T006-SIGMASK-PENDING-FAIL] argumento y valor"]),
                ("timed", 44, ["[T006-SIGMASK-TIMED-FAIL] Linux nr128/EAGAIN"]),
            ]
        elif args.control_mask64:
            cases = [("mask64", 47, ["[T006-SIGMASK-MASK64-FAIL] set/query"])]
        elif args.control_badsig:
            cases = [("badsig", 48, ["[T006-SIGMASK-BADSIG-FAIL] kill 65"])]
        else:
            cases = [("all", 0, [
                "[T006-SIGMASK-SIZE-PASS]", "[T006-SIGMASK-MASK-PASS]",
                "[T006-SIGMASK-PENDING-PASS]", "[T006-SIGMASK-TIMED-PASS]",
                "[T006-SIGMASK-INTERACT-PASS]", "[T006-SIGMASK-MASK64-PASS]",
                "[T006-SIGMASK-BADSIG-PASS]", "[T006-SIGMASK-PASS]",
            ]), ("portix64", 0, ["[T006-SIGMASK-LIMIT-PASS]"])]
        for case, expected_code, markers in cases:
            idx = runner.get_log_len()
            print(f"[INFO] caso {case}: salida esperada {expected_code}", flush=True)
            # Un único CR: no dejar un LF espurio para el proceso invocado.
            runner.send_raw(f"run /usr/local/t006-sigmask {case}\r")
            console, _ = runner.wait_for_pattern("[RUN] ext2 sincronizado", start_idx=idx, timeout=50)
            with runner.log_lock:
                text = runner.log[idx:]
            for line in text.splitlines():
                if "T006-SIGMASK" in line or "PROC: exit" in line or "ABI] syscall" in line:
                    print(line, flush=True)
            leader = re.search(r"PROC: create PID=(\d+) name='/usr/local/t006-sigmask'", text)
            exited = leader and re.search(
                r"PROC: exit PID=" + leader.group(1) + r" name='/usr/local/t006-sigmask' code="
                + str(expected_code) + r"(?:\s|$)", text)
            missing = [marker for marker in markers if marker not in text]
            unexpected_failure = not (args.control_anterior or args.control_mask64 or args.control_badsig) and "[T006-SIGMASK-" in text and "-FAIL]" in text
            if not console or not exited or missing or unexpected_failure:
                print(f"[FAIL] {case}: consola={console} salida={bool(exited)} faltan={missing}\n" + text[-4000:], flush=True)
                return 2
        if args.control_anterior:
            print("[PASS] control anterior: cuatro incompatibilidades reproducidas", flush=True)
        elif args.control_mask64:
            print("[PASS] control v41: rechazo de máscara 64 reproducido", flush=True)
        elif args.control_badsig:
            print("[PASS] control: errno incorrecto para señal inválida reproducido", flush=True)
        else:
            print("[PASS] ABI Linux y pselect: todos los casos; líder salió 0", flush=True)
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
