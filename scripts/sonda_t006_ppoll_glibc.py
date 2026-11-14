#!/usr/bin/env python3
"""ppoll de glibc: control v50d y candidato con el mismo ELF dinámico."""
from __future__ import annotations
import argparse
from pathlib import Path
import re
import sys
sys.path.insert(0,str(Path(__file__).resolve().parent))
from headless_runner import PortixHeadlessRunner
from rutas_imagenes import dentro_de_dist
from sonda_t006_sigsuspend import cambio_a_hijo
ROOT=Path(__file__).resolve().parents[1]
BIN=ROOT/'build/packages/t006-ppoll-glibc'
NAME='/usr/local/t006-ppoll-glibc'
READY='[T006-PPOLL-GLIBC-WAKE-READY]'
OK={'time':'[T006-PPOLL-GLIBC-TIME-PASS]', 'pending':'[T006-PPOLL-GLIBC-PENDING-PASS]',
    'wake':'[T006-PPOLL-GLIBC-WAKE-PASS]', 'all':'[T006-PPOLL-GLIBC-PASS]'}
OLD={'pending':('[T006-PPOLL-GLIBC-PENDING-OLD] pendiente no interrumpio',81),
     'wake':('[T006-PPOLL-GLIBC-WAKE-OLD] senal no interrumpio',83)}

def evaluar(case:str,text:str,console:bool,control:bool)->tuple[bool,str]:
    if case not in OK or (control and case=='all'):return False,'caso inválido'
    old=control and case in OLD; marker,code=OLD[case] if old else (OK[case],0)
    required=[marker]+([OK[c] for c in ('time','pending','wake')] if case=='all' else [])
    m=re.search(rf"PROC: create PID=(\d+) name='{re.escape(NAME)}'",text);pid=m.group(1) if m else None
    exits=re.findall(rf"PROC: exit PID=(\d+) name='{re.escape(NAME)}' code=(\d+)(?:\s|$)",text)
    leader=bool(pid and (pid,str(code)) in exits)
    needs_child=case in ('wake','all')
    pos=text.find(READY)
    forks=re.findall(rf"\[FORK\] parent PID={pid} created child PID=(\d+)",text[:pos]) if pid and pos>=0 else []
    child=forks[-1] if forks else None
    child_ok=not needs_child or bool(child and (child,'0') in exits)
    switched=cambio_a_hijo(text,pid,READY) if needs_child else None
    errors=re.findall(r'\[T006-PPOLL-GLIBC[^\]]*-(?:FAIL|OLD)\]',text)
    allowed=marker.split(']')[0]+']' if old else None
    bad=any(e!=allowed for e in errors) or (old and OK[case] in text)
    missing=[s for s in required if s not in text]
    good=bool(console and leader and child_ok and switched is not False and not bad and not missing)
    sw=switched if switched is not None else 'no_aplica'
    return good,f'consola={console} líder={pid} salida={leader} hijo={child_ok} cesión={sw} faltan={missing} fallo_inesperado={bad}'

def main()->int:
    ap=argparse.ArgumentParser();ap.add_argument('--img',type=Path,required=True);ap.add_argument('--serial',type=Path)
    ap.add_argument('--control-v50d',action='store_true');args=ap.parse_args();img=args.img.resolve()
    if not dentro_de_dist(img) or not img.is_file() or not BIN.is_file():print('[FAIL] imagen o ELF ausente');return 1
    r=None;first=0
    try:
        r=PortixHeadlessRunner(str(img),verbose=False,silicon=True,conservar=True);r.start_http_server(port=8000);r.start_qemu()
        if not r.wait_for_pattern('init process PID=1 registered',timeout=90)[0]:print('[FAIL] no arrancó init');return 1
        if not r.execute_and_verify(f'run curl -o {NAME} http://10.0.2.2:8000/{BIN.name}',
             f"guardado exitosamente en '{NAME}' ({BIN.stat().st_size} bytes)",'T-006: descarga ppoll glibc',timeout=60):return 1
        first=r.get_log_len()
        for case in (['time','pending','wake'] if args.control_v50d else list(OK)):
            idx=r.get_log_len();print(f'[INFO] caso {case}',flush=True);r.send_raw(f'run {NAME} {case}\r')
            console,_=r.wait_for_pattern('[RUN] ext2 sincronizado',start_idx=idx,timeout=50)
            with r.log_lock:text=r.log[idx:]
            for line in text.splitlines():
                if 'T006-PPOLL-GLIBC' in line or 'PROC: exit' in line:print(line,flush=True)
            good,detail=evaluar(case,text,console,args.control_v50d)
            if not good:print(f'[FAIL] {case}: {detail}\n'+text[-5000:],flush=True);return 2
            print(f'[PASS] {case}: {detail}',flush=True)
        print(f"[PASS] ppoll glibc {'control con fallos esperados' if args.control_v50d else 'candidato'}",flush=True);return 0
    finally:
        if r is not None:
            if args.serial:
                args.serial.parent.mkdir(parents=True,exist_ok=True)
                with r.log_lock:args.serial.write_text(r.log[first:] if first else r.log,encoding='utf-8')
            r.close()
if __name__=='__main__':sys.exit(main())
