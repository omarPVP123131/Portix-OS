#!/usr/bin/env python3
"""Prueba dirigida de MADV_DONTNEED/MAP_FIXED tras endurecer la reclamación TLB."""
import argparse
import os
import re
import sys
from pathlib import Path

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from headless_runner import PortixHeadlessRunner  # noqa: E402

ROOT = Path(__file__).resolve().parents[1]
BIN = ROOT / "build/packages/t033_tlb_reclaim"


def main() -> int:
    ap = argparse.ArgumentParser(description=__doc__)
    ap.add_argument("--img", type=Path, default=ROOT / "build/dist/portix.img")
    args = ap.parse_args()
    image = args.img.resolve()
    try:
        image.relative_to((ROOT / "build/dist").resolve())
    except ValueError:
        print("[FAIL] la imagen debe estar bajo build/dist", flush=True)
        return 1
    if not image.is_file() or not BIN.is_file():
        print("[FAIL] falta imagen o build/packages/t033_tlb_reclaim", flush=True)
        return 1

    runner = None
    try:
        runner = PortixHeadlessRunner(str(image), verbose=False, silicon=True, conservar=False)
        runner.start_http_server(8000)
        runner.start_qemu()
        boot, _ = runner.wait_for_pattern("init process PID=1 registered", timeout=90)
        if not boot:
            print("[FAIL] init no llegó a PID 1", flush=True)
            return 1
        destino = "/usr/local/t033_tlb_reclaim"
        if not runner.execute_and_verify(
            f"run curl -o {destino} http://10.0.2.2:8000/t033_tlb_reclaim",
            f"guardado exitosamente en '{destino}' ({BIN.stat().st_size} bytes)",
            "descarga del fixture TLB", timeout=90,
        ):
            return 1
        start = runner.get_log_len()
        if not runner.execute_and_verify(
            f"run {destino}",
            "[T033-TLB-RECLAIM-PASS] MADV presente/protegido y MAP_FIXED: 3/3",
            "MADV_DONTNEED y MAP_FIXED con reclamación TLB segura", timeout=30,
        ):
            return 1
        with runner.log_lock:
            text = runner.log[start:]
        cases = re.findall(r"\[T033-TLB-RECLAIM\] ([^\r\n]+)", text)
        if len(cases) != 3:
            print(f"[FAIL] casos registrados {len(cases)}/3: {cases}", flush=True)
            return 1
        exits = re.findall(r"PROC: exit PID=\d+ name='/usr/local/t033_tlb_reclaim' code=(-?\d+)", text)
        if not exits or exits[-1] != "0":
            print(f"[FAIL] código de salida del fixture: {exits}", flush=True)
            return 1
        print("[PASS] T-033 TLB reclamation: tres casos, salida 0; prueba dirigida, no reproduce fallo de acuse", flush=True)
        return 0
    finally:
        if runner is not None:
            runner.close()


if __name__ == "__main__":
    raise SystemExit(main())
