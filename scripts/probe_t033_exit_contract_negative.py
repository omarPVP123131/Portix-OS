#!/usr/bin/env python3
"""Prueba negativa real en QEMU del contrato fail-closed de process_exit.

La imagen desechable tiene un hook de test protegido por cfg que invoca
process_exit(pid_actual) mientras el proceso sigue en su CPU y en su pila
kernel activa, sin retiro exclusivo ni transferencia de pila. El contrato debe
panicear antes de borrar identidad, liberar recursos o publicar Zombie.
"""
import argparse
import os
import sys
from pathlib import Path

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from headless_runner import PortixHeadlessRunner  # noqa: E402

ROOT = Path(__file__).resolve().parents[1]
BIN = ROOT / "build/packages/t033_exec_lifecycle"


def main() -> int:
    ap = argparse.ArgumentParser(description=__doc__)
    ap.add_argument("--img", type=Path, default=ROOT / "build/dist/exit-contract-negative.img")
    args = ap.parse_args()
    image = args.img.resolve()
    try:
        image.relative_to((ROOT / "build/dist").resolve())
    except ValueError:
        print("[FAIL] la imagen debe estar bajo build/dist", flush=True)
        return 1
    if not image.is_file() or not BIN.is_file():
        print("[FAIL] falta imagen instrumentada o build/packages/t033_exec_lifecycle", flush=True)
        return 1

    runner = None
    try:
        runner = PortixHeadlessRunner(str(image), verbose=False, silicon=True, keep=False)
        runner.start_http_server(8000)
        runner.start_qemu()
        boot, _ = runner.wait_for_pattern("init process PID=1 registered", timeout=90)
        if not boot:
            print("[FAIL] init no llegó a PID 1", flush=True)
            return 1
        destination = "/usr/local/t033_exec_lifecycle"
        if not runner.execute_and_verify(
            f"run curl -o {destination} http://10.0.2.2:8000/t033_exec_lifecycle",
            f"guardado exitosamente en '{destination}' ({BIN.stat().st_size} bytes)",
            "descarga del fixture de contrato negativo",
            timeout=90,
        ):
            return 1
        start = runner.get_log_len()
        runner.send_command(f"run {destination} exit-contract")
        found, tail = runner.wait_for_pattern(
            "process_exit without exclusive retirement or stack handoff",
            start_idx=start,
            timeout=30,
            ignore_echo=f"run {destination} exit-contract",
        )
        with runner.log_lock:
            text = runner.log[start:]
        trigger = "[T033-EXIT-CONTRACT-TRIGGER] pid="
        ok = (found
              and trigger in text
              and "=== KERNEL PANIC ===" in text
              and "[T033-EXIT-CONTRACT-FAIL]" not in text
              and "process_exit returned" not in text)
        if ok:
            trigger_pos = text.index(trigger)
            after_trigger = text[trigger_pos:]
            ok = "PROC: exit PID=" not in after_trigger
        if not ok:
            print("[FAIL] contrato no rechazó cerrado: " + text[-4000:], flush=True)
            return 1
        print("[PASS] process_exit sin handoff panició antes del desmontaje", flush=True)
        return 0
    finally:
        if runner is not None:
            log = ROOT / "docs/evidencias/t033-lifecycle/exit-contract-negative-serial.log"
            with runner.log_lock:
                log.write_text(runner.log, encoding="utf-8")
            runner.close()


if __name__ == "__main__":
    raise SystemExit(main())
