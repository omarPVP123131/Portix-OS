#!/usr/bin/env python3
"""Fault injection test-only: missing TLB ack must panic before frame release."""
import argparse
import os
import sys
from pathlib import Path

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from headless_runner import PortixHeadlessRunner  # noqa: E402

ROOT = Path(__file__).resolve().parents[1]
BIN = ROOT / "build/packages/t033_tlb_no_ack"

# Match ASCII prefixes: the serial console's legacy decoder may mojibake accents.
CASES = {
    "immediate": "TLB shootdown de p",
    "batch": "TLB shootdown por lote sin acuse",
}


def run_case(image: Path, mode: str) -> bool:
    runner = PortixHeadlessRunner(str(image), verbose=False, silicon=True, conservar=False)
    try:
        runner.start_http_server(8000)
        runner.start_qemu()
        boot, _ = runner.wait_for_pattern("init process PID=1 registered", timeout=90)
        if not boot:
            print(f"[FAIL] {mode}: init no llegó a PID 1", flush=True)
            return False
        dst = "/usr/local/t033_tlb_no_ack"
        if not runner.execute_and_verify(
            f"run curl -o {dst} http://10.0.2.2:8000/t033_tlb_no_ack",
            f"guardado exitosamente en '{dst}' ({BIN.stat().st_size} bytes)",
            f"descarga fixture no-ack {mode}", timeout=90,
        ):
            return False
        start = runner.get_log_len()
        runner.send_command(f"run {dst} {mode}")
        trigger, _ = runner.wait_for_pattern(f"[T033-NOACK-TRIGGER] {mode}/", start_idx=start, timeout=15)
        panic, _ = runner.wait_for_pattern(CASES[mode], start_idx=start, timeout=20)
        with runner.log_lock:
            text = runner.log[start:]
        returned = "[T033-NOACK-RETURNED]" in text
        ok = trigger and panic and not returned
        print(f"[{'PASS' if ok else 'FAIL'}] no-ack {mode}: trigger={trigger}, panic={panic}, returned_after_failure={returned}", flush=True)
        if not ok:
            print(text[-1500:], flush=True)
        return ok
    finally:
        runner.close()


def main() -> int:
    ap = argparse.ArgumentParser(description=__doc__)
    ap.add_argument("--img", type=Path, default=ROOT / "build/dist/portix.img")
    args = ap.parse_args()
    image = args.img.resolve()
    try:
        image.relative_to((ROOT / "build/dist").resolve())
    except ValueError:
        print("[FAIL] imagen debe estar bajo build/dist", flush=True)
        return 1
    if not image.is_file() or not BIN.is_file():
        print("[FAIL] falta imagen o fixture test-only", flush=True)
        return 1
    results = [run_case(image, mode) for mode in CASES]
    passed = sum(results)
    print(f"T-033 TLB NO-ACK FAULT-INJECTION: {passed}/2; imagen desechable con cfg de prueba, no producción", flush=True)
    return 0 if passed == len(CASES) else 1


if __name__ == "__main__":
    raise SystemExit(main())
