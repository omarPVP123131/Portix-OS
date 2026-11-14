#!/usr/bin/env python3
"""rt_sigsuspend A/B: mismo ELF en Linux y QEMU; control v49 de máscara."""
from __future__ import annotations
import argparse
from pathlib import Path
import re
import sys

sys.path.insert(0, str(Path(__file__).resolve().parent))
from headless_runner import PortixHeadlessRunner
from rutas_imagenes import dentro_de_dist

ROOT = Path(__file__).resolve().parents[1]
BIN = ROOT / "build/packages/t006-sigsuspend"
NAME = "/usr/local/t006-sigsuspend"
MARKERS = {
    "size": "[T006-SIGSUSPEND-SIZE-PASS]",
    "pending": "[T006-SIGSUSPEND-PENDING-PASS]",
    "native": "[T006-SIGSUSPEND-NATIVE-PASS]",
    "wake": "[T006-SIGSUSPEND-WAKE-PASS]",
    "ignored": "[T006-SIGSUSPEND-IGN-PASS]",
    "default": "[T006-SIGSUSPEND-DEFAULT-PASS]",
    "all": "[T006-SIGSUSPEND-PASS]",
}
CONTROL = "[T006-SIGSUSPEND-PENDING-OLD] mascara temporal Linux incorrecta"
OLD = {
    "pending": (CONTROL, 42),
    "wake": ("[T006-SIGSUSPEND-WAKE-OLD] despertador de seguridad", 43),
    "ignored": ("[T006-SIGSUSPEND-IGN-OLD] despertador de seguridad", 44),
    "default": ("[T006-SIGSUSPEND-DEFAULT-OLD] accion mortal quedo bloqueada", 45),
}


def cambio_a_hijo(texto: str, pid: str | None, ready: str) -> bool:
    """El READY precede a una cesión al hijo concreto antes de que éste salga."""
    if not pid or ready not in texto: return False
    pos = texto.index(ready)
    forks = re.findall(rf"\[FORK\] parent PID={pid} created child PID=(\d+)", texto[:pos])
    if not forks: return False
    child = forks[-1]
    tail = texto[pos:]
    end = re.search(rf"PROC: exit PID={child}\b", tail)
    if end: tail = tail[:end.start()]
    return bool(re.search(rf"SCHED\[\d+\]: PID {pid}\b[^\r\n]*\b{child}\b", tail))


def evaluar(caso: str, texto: str, consola: bool, control: bool) -> tuple[bool, str]:
    if caso not in MARKERS or (control and caso == "all"):
        return False, "caso inválido para este modo"
    marker, expected = OLD[caso] if control and caso in OLD else (MARKERS[caso], 0)
    required = [marker]
    if caso == "all" and not control:
        required += [MARKERS[c] for c in ("size", "pending", "wake", "ignored", "default")]
    leader = re.search(rf"PROC: create PID=(\d+) name='{re.escape(NAME)}'", texto)
    pid = leader.group(1) if leader else None
    exits = re.findall(rf"PROC: exit PID=(\d+) name='{re.escape(NAME)}' code=(\d+)(?:\s|$)", texto)
    exit_ok = bool(pid and (pid, str(expected)) in exits)
    children = [(child, int(code)) for child, code in exits if child != pid]
    if caso in ("wake", "ignored"):
        child_ok = any(code == 0 for _, code in children)
    elif caso == "default":
        child_ok = any(code == (97 << 8 if control else 10) for _, code in children)
    elif caso == "all":
        child_ok = len({child for child, code in children if code == 0}) >= 2 and any(code == 10 for _, code in children)
    else:
        child_ok = True
    readiness = []
    if caso in ("wake", "all"): readiness.append("[T006-SIGSUSPEND-WAKE-READY]")
    if caso in ("ignored", "all"): readiness.append("[T006-SIGSUSPEND-IGN-READY]")
    switched = all(cambio_a_hijo(texto, pid, ready) for ready in readiness) if readiness else None
    missing = [m for m in required if m not in texto]
    failures = re.findall(r"\[T006-SIGSUSPEND[^\]]*-(?:FAIL|OLD)\]", texto)
    allowed = marker.split("]")[0] + "]" if control and caso in OLD else None
    unexpected = any(failure != allowed for failure in failures)
    ok = bool(consola and exit_ok and child_ok and switched is not False and not missing and not unexpected)
    detail_switch = switched if switched is not None else "no_aplica"
    return ok, f"consola={consola} líder={pid} salida={exit_ok} hijos={child_ok} cesión={detail_switch} faltan={missing} fallo_inesperado={unexpected}"


def main() -> int:
    ap = argparse.ArgumentParser()
    ap.add_argument("--img", type=Path, required=True)
    ap.add_argument("--serial", type=Path)
    ap.add_argument("--control-v49", action="store_true", help="exige fallos específicos de máscara y despertar")
    ap.add_argument("--cases", help="casos separados por coma; defecto: todos los disponibles")
    args = ap.parse_args()
    image = args.img.resolve()
    if not dentro_de_dist(image) or not image.is_file() or not BIN.is_file():
        print("[FAIL] imagen o ELF ausente", flush=True); return 1
    default = ["size", "native", "pending", "wake", "ignored", "default"] if args.control_v49 else list(MARKERS)
    cases = args.cases.split(",") if args.cases else default
    if not cases or len(set(cases)) != len(cases) or any(c not in MARKERS for c in cases):
        print("[FAIL] casos inválidos o duplicados", flush=True); return 1
    if args.control_v49 and "all" in cases:
        print("[FAIL] control-v49 no admite all", flush=True); return 1
    r = None; first = 0
    try:
        r = PortixHeadlessRunner(str(image), verbose=False, silicon=True, conservar=True)
        r.start_http_server(port=8000); r.start_qemu()
        if not r.wait_for_pattern("init process PID=1 registered", timeout=90)[0]:
            print("[FAIL] no arrancó init; no se ejecutó el fixture", flush=True); return 1
        if not r.execute_and_verify(f"run curl -o {NAME} http://10.0.2.2:8000/t006-sigsuspend",
                f"guardado exitosamente en '{NAME}' ({BIN.stat().st_size} bytes)",
                "T-006: descarga sonda rt_sigsuspend", timeout=60): return 1
        first = r.get_log_len()
        for caso in cases:
            idx = r.get_log_len(); print(f"[INFO] caso {caso}", flush=True)
            r.send_raw(f"run {NAME} {caso}\r")
            console, _ = r.wait_for_pattern("[RUN] ext2 sincronizado", start_idx=idx, timeout=45)
            with r.log_lock: text = r.log[idx:]
            for line in text.splitlines():
                if "T006-SIGSUSPEND" in line or "PROC: exit" in line or "rt_sigreturn" in line:
                    print(line, flush=True)
            valid, detail = evaluar(caso, text, console, args.control_v49)
            if not valid:
                print(f"[FAIL] {caso}: {detail}\n" + text[-5000:], flush=True); return 2
            print(f"[PASS] {caso}: {detail}", flush=True)
        print(f"[PASS] {'control v49' if args.control_v49 else 'sigsuspend dirigido'}: casos={len(cases)}", flush=True)
        return 0
    finally:
        if r is not None:
            if args.serial:
                args.serial.parent.mkdir(parents=True, exist_ok=True)
                with r.log_lock: args.serial.write_text(r.log[first:] if first else r.log, encoding="utf-8")
            r.close()

if __name__ == "__main__": sys.exit(main())
