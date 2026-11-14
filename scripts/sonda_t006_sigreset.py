#!/usr/bin/env python3
"""T-006: A/B de SA_RESETHAND Linux con el mismo ELF en Linux y Portix.

El control sólo pasa si se observan marcadores específicos del comportamiento
antiguo y el código esperado del líder (y del hijo cuando aplica). Un timeout,
una caída o un defecto distinto no cuentan como reproducción.
"""
from __future__ import annotations
import argparse
from pathlib import Path
import re
import sys

sys.path.insert(0, str(Path(__file__).resolve().parent))
from headless_runner import PortixHeadlessRunner
from rutas_imagenes import dentro_de_dist

ROOT = Path(__file__).resolve().parents[1]
BIN = ROOT / "build/packages/t006-sigreset"
NAME = "/usr/local/t006-sigreset"
CASES = {
    "inspect": ("[T006-SIGRESET-INSPECT-PASS]", "[T006-SIGRESET-INSPECT-OLD]", 51, None),
    "repeat": ("[T006-SIGRESET-REPEAT-PASS]", "[T006-SIGRESET-REPEAT-OLD]", 52, 91),
    "nodefer": ("[T006-SIGRESET-NODEFER-PASS]", "[T006-SIGRESET-NODEFER-OLD]", 53, 94),
    "fault": ("[T006-SIGRESET-FAULT-PASS]", "[T006-SIGRESET-FAULT-OLD]", 54, 95),
    "all": ("[T006-SIGRESET-PASS]", None, None, None),
}

def evaluar(caso: str, text: str, console: bool, control: bool) -> tuple[bool, str]:
    ok_marker, old_marker, old_code, old_child = CASES[caso]
    if control and old_marker is None:
        return False, "sin control definido"
    leader = re.search(rf"PROC: create PID=(\d+) name='{re.escape(NAME)}'", text)
    pid = leader.group(1) if leader else None
    code = old_code if control else 0
    leader_ok = bool(pid and re.search(
        rf"PROC: exit PID={pid} name='{re.escape(NAME)}' code={code}(?:\s|$)", text))
    marker = old_marker if control else ok_marker
    child_ok = True
    if control and old_child is not None and pid:
        # Al recoger el hijo con wait4, Portix registra el *estado wait* (código
        # de salida desplazado 8 bits), no el argumento original de exit(2).
        wait_status = old_child << 8
        children = re.findall(rf"PROC: exit PID=(\d+) name='{re.escape(NAME)}' code={wait_status}(?:\s|$)", text)
        child_ok = any(child != pid for child in children)
    required = [marker]
    if not control and caso in ("fault", "all"):
        required.append("[T006-SIGRESET-FAULT-HANDLER]")
    if not control and caso == "all":
        required.extend(CASES[name][0] for name in ("inspect", "repeat", "nodefer", "fault"))
    missing = [item for item in required if item not in text]
    failure = not control and bool(re.search(r"\[T006-SIGRESET[^\]]*-(?:FAIL|OLD)\]", text))
    ok = bool(console and leader_ok and not missing and child_ok and not failure)
    detail = (f"consola={console} pid={pid} líder={leader_ok} "
              f"faltan={missing} hijo={child_ok} fallo_inesperado={failure}")
    return ok, detail

def main() -> int:
    ap = argparse.ArgumentParser()
    ap.add_argument("--img", type=Path, required=True)
    ap.add_argument("--serial", type=Path)
    ap.add_argument("--control-v48", action="store_true", help="exige los fallos específicos v48")
    args = ap.parse_args()
    image = args.img.resolve()
    if not dentro_de_dist(image) or not image.is_file() or not BIN.is_file():
        print("[FAIL] imagen o ELF de sonda ausente", flush=True); return 1
    runner = None; first = 0
    try:
        runner = PortixHeadlessRunner(str(image), verbose=False, silicon=True, conservar=True)
        runner.start_http_server(port=8000); runner.start_qemu()
        if not runner.wait_for_pattern("init process PID=1 registered", timeout=90)[0]:
            print("[FAIL] no arrancó init; el fixture no se ejecutó", flush=True); return 1
        size = BIN.stat().st_size
        if not runner.execute_and_verify(
                f"run curl -o {NAME} http://10.0.2.2:8000/t006-sigreset",
                f"guardado exitosamente en '{NAME}' ({size} bytes)",
                "T-006: descarga sonda SA_RESETHAND", timeout=60):
            return 1
        first = runner.get_log_len()
        for case in CASES:
            if args.control_v48 and case == "all": continue
            idx = runner.get_log_len(); print(f"[INFO] caso {case}", flush=True)
            runner.send_raw(f"run {NAME} {case}\r")
            console, _ = runner.wait_for_pattern("[RUN] ext2 sincronizado", start_idx=idx, timeout=60)
            with runner.log_lock: text = runner.log[idx:]
            for line in text.splitlines():
                if "T006-SIGRESET" in line or "PROC: exit" in line or "rt_sigreturn" in line:
                    print(line, flush=True)
            valid, detail = evaluar(case, text, console, args.control_v48)
            if not valid:
                print(f"[FAIL] {case}: {detail}\n" + text[-5000:], flush=True); return 2
            print(f"[PASS] {case}: {detail}", flush=True)
        print("[PASS] control v48: cuatro fallos concretos reproducidos" if args.control_v48
              else "[PASS] SA_RESETHAND dirigido: cinco ejecuciones, líderes 0", flush=True)
        return 0
    finally:
        if runner is not None:
            if args.serial:
                args.serial.parent.mkdir(parents=True, exist_ok=True)
                with runner.log_lock: args.serial.write_text(runner.log[first:] if first else runner.log, encoding="utf-8")
            runner.close()

if __name__ == "__main__": sys.exit(main())
