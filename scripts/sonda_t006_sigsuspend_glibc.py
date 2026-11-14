#!/usr/bin/env python3
"""A/B de sigsuspend usando el mismo ELF glibc del host y del invitado."""
from __future__ import annotations
import argparse
import hashlib
from pathlib import Path
import re
import sys
sys.path.insert(0,str(Path(__file__).resolve().parent))
from headless_runner import PortixHeadlessRunner
from rutas_imagenes import dentro_de_dist
from sonda_t006_sigsuspend import cambio_a_hijo

ROOT=Path(__file__).resolve().parents[1]
BIN=ROOT/"build/packages/t006-sigsuspend-glibc"
# La tabla de procesos registra como máximo 31 bytes; ruta corta sin truncar.
NAME="/usr/local/t006-sigsglibc"
OK={
    "pending":"[T006-SIGSUSPEND-GLIBC-PENDING-PASS]",
    "wake":"[T006-SIGSUSPEND-GLIBC-WAKE-PASS]",
    "all":"[T006-SIGSUSPEND-GLIBC-PASS]",
}
OLD={
    "pending":("[T006-SIGSUSPEND-GLIBC-PENDING-OLD] mascara temporal incorrecta",51),
    "wake":("[T006-SIGSUSPEND-GLIBC-WAKE-OLD] despertador de seguridad",52),
}

def evaluar(caso:str, text:str, consola:bool, control:bool)->tuple[bool,str]:
    if caso not in OK or (control and caso not in OLD): return False,"caso inválido"
    marker,code=OLD[caso] if control else (OK[caso],0)
    required=[marker]
    if caso=="all": required += [OK["pending"],OK["wake"]]
    first=re.search(rf"PROC: create PID=(\d+) name='{re.escape(NAME)}'",text)
    pid=first.group(1) if first else None
    exits=re.findall(rf"PROC: exit PID=(\d+) name='{re.escape(NAME)}' code=(\d+)(?:\s|$)",text)
    leader=bool(pid and (pid,str(code)) in exits)
    child=caso=="pending" or any(p!=pid and c=="0" for p,c in exits)
    missing=[m for m in required if m not in text]
    failures=re.findall(r"\[T006-SIGSUSPEND-GLIBC[^\]]*-(?:FAIL|OLD)\]",text)
    allow=marker.split("]")[0]+"]" if control else None
    bad=any(f!=allow for f in failures)
    switched=None if caso=="pending" else cambio_a_hijo(text,pid,"[T006-SIGSUSPEND-GLIBC-WAKE-READY]")
    result=bool(consola and leader and child and switched is not False and not missing and not bad)
    detail_switch=switched if switched is not None else "no_aplica"
    return result,f"consola={consola} líder={pid} salida={leader} hijo={child} cesión={detail_switch} faltan={missing} fallo_inesperado={bad}"

def main()->int:
    ap=argparse.ArgumentParser(); ap.add_argument("--img",type=Path,required=True)
    ap.add_argument("--serial",type=Path); ap.add_argument("--control-v49",action="store_true")
    args=ap.parse_args(); img=args.img.resolve()
    if not dentro_de_dist(img) or not img.is_file() or not BIN.is_file():
        print("[FAIL] imagen o ELF ausente",flush=True); return 1
    print(f"[INFO] ELF glibc sha256={hashlib.sha256(BIN.read_bytes()).hexdigest()}",flush=True)
    r=None; first=0
    try:
        r=PortixHeadlessRunner(str(img),verbose=False,silicon=True,conservar=True)
        r.start_http_server(port=8000); r.start_qemu()
        if not r.wait_for_pattern("init process PID=1 registered",timeout=90)[0]:
            print("[FAIL] no arrancó init",flush=True); return 1
        if not r.execute_and_verify(f"run curl -o {NAME} http://10.0.2.2:8000/{BIN.name}",
                f"guardado exitosamente en '{NAME}' ({BIN.stat().st_size} bytes)",
                "T-006: descarga sonda glibc sigsuspend",timeout=60): return 1
        first=r.get_log_len()
        for case in (["pending","wake"] if args.control_v49 else ["pending","wake","all"]):
            idx=r.get_log_len(); print(f"[INFO] caso {case}",flush=True)
            r.send_raw(f"run {NAME} {case}\r")
            console,_=r.wait_for_pattern("[RUN] ext2 sincronizado",start_idx=idx,timeout=50)
            with r.log_lock: text=r.log[idx:]
            for line in text.splitlines():
                if "T006-SIGSUSPEND-GLIBC" in line or "PROC: exit" in line or "rt_sigreturn" in line:
                    print(line,flush=True)
            valid,detail=evaluar(case,text,console,args.control_v49)
            if not valid:
                print(f"[FAIL] {case}: {detail}\n"+text[-5000:],flush=True); return 2
            print(f"[PASS] {case}: {detail}",flush=True)
        print(f"[PASS] sigsuspend glibc {'control v49' if args.control_v49 else 'candidato'}",flush=True)
        return 0
    finally:
        if r is not None:
            if args.serial:
                args.serial.parent.mkdir(parents=True,exist_ok=True)
                with r.log_lock: args.serial.write_text(r.log[first:] if first else r.log,encoding="utf-8")
            r.close()
if __name__=="__main__": sys.exit(main())
