#!/usr/bin/env python3
"""RT ignorada recibida durante ppoll con/sin máscara y poll."""
import argparse
from pathlib import Path
import re
import sys
sys.path.insert(0,str(Path(__file__).resolve().parent))
from headless_runner import PortixHeadlessRunner
from rutas_imagenes import dentro_de_dist
from sonda_t006_sigsuspend import cambio_a_hijo
ROOT=Path(__file__).resolve().parents[1]
BIN=ROOT/'build/packages/t006-ppoll-ignarrival'
NAME='/usr/local/t006-polliga'
CASES=('mask','nomask','poll')
READY={c:f'[T006-PPOLL-IGA-{c.upper()}-READY]' for c in CASES}
OK={c:f'[T006-PPOLL-IGA-{c.upper()}-PASS]' for c in CASES}
BLOCKED='[T006-PPOLL-IGA-BLOCKED-PASS]'
PASS='[T006-PPOLL-IGA-PASS] mask=1 nomask=1 poll=1'
OLD='[T006-PPOLL-IGA-OLD] RT ignoradas agotaron cola durante espera'

def evaluar(case,text,console,control):
    if case not in (*CASES,'all') or (control and case=='all'):return False,'caso inválido'
    selected=CASES if case=='all' else (case,)
    marker,code=(OLD,63) if control else (PASS if case=='all' else OK[case],0)
    required=[marker]+([OK[c] for c in CASES] if case=='all' else [])
    m=re.search(rf"PROC: create PID=(\d+) name='{re.escape(NAME)}'",text);pid=m.group(1) if m else None
    exits=re.findall(rf"PROC: exit PID=(\d+) name='{re.escape(NAME)}' code=(\d+)(?:\s|$)",text)
    leader=bool(pid and (pid,str(code)) in exits)
    children=[]
    for c in selected:
        pos=text.find(READY[c]);forks=re.findall(rf"\[FORK\] parent PID={pid} created child PID=(\d+)",text[:pos]) if pid and pos>=0 else []
        children.append(forks[-1] if forks else None)
    child_code=str(91<<8 if control else 0)
    child_ok=all(child and (child,child_code) in exits for child in children) and len(set(children))==len(children)
    switched=all(cambio_a_hijo(text,pid,READY[c]) for c in selected)
    errors=re.findall(r'\[T006-PPOLL-IGA-(?:FAIL|OLD)\]',text)
    bad=any(e!='[T006-PPOLL-IGA-OLD]' or not control for e in errors) or (control and OK[case] in text)
    missing=[x for x in required if x not in text]
    blocked=text.count(BLOCKED)>=len(selected)
    ok=bool(console and leader and child_ok and switched and blocked and not missing and not bad)
    return ok,f'consola={console} líder={pid} salida={leader} hijos={children} hijos_ok={child_ok} cesión={switched} bloqueadas={blocked} faltan={missing} fallo_inesperado={bad}'

def main():
    ap=argparse.ArgumentParser();ap.add_argument('--img',type=Path,required=True);ap.add_argument('--serial',type=Path)
    ap.add_argument('--control-v51a',action='store_true');args=ap.parse_args();img=args.img.resolve()
    if not dentro_de_dist(img) or not img.is_file() or not BIN.is_file():return 1
    r=None;first=0
    try:
        r=PortixHeadlessRunner(str(img),verbose=False,silicon=True,conservar=True);r.start_http_server(port=8000);r.start_qemu()
        if not r.wait_for_pattern('init process PID=1 registered',timeout=90)[0]:print('[FAIL] no arrancó init');return 1
        if not r.execute_and_verify(f'run curl -o {NAME} http://10.0.2.2:8000/{BIN.name}',
             f"guardado exitosamente en '{NAME}' ({BIN.stat().st_size} bytes)",'T-006: RT ignorada al llegar a poll',timeout=60):return 1
        first=r.get_log_len()
        for c in (CASES if args.control_v51a else (*CASES,'all')):
            idx=r.get_log_len();print(f'[INFO] caso {c}',flush=True);r.send_raw(f'run {NAME} {c}\r')
            console,_=r.wait_for_pattern('[RUN] ext2 sincronizado',start_idx=idx,timeout=45)
            with r.log_lock:text=r.log[idx:]
            for line in text.splitlines():
                if 'T006-PPOLL-IGA' in line or 'PROC: exit' in line:print(line,flush=True)
            valid,detail=evaluar(c,text,console,args.control_v51a)
            print(f"[{'PASS' if valid else 'FAIL'}] {c}: {detail}",flush=True)
            if not valid:print(text[-5000:],flush=True);return 2
        print(f"[PASS] ignoradas al llegar {'control con fallos esperados' if args.control_v51a else 'candidato'}",flush=True);return 0
    finally:
        if r is not None:
            if args.serial:
                args.serial.parent.mkdir(parents=True,exist_ok=True)
                with r.log_lock:args.serial.write_text(r.log[first:] if first else r.log,encoding='utf-8')
            r.close()
if __name__=='__main__':sys.exit(main())
