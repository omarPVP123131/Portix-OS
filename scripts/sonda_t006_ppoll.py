#!/usr/bin/env python3
"""Prueba dirigida ppoll: controles negativos v50d y candidato, mismo ELF."""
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
BIN=ROOT/'build/packages/t006-ppoll'
NAME='/usr/local/t006-ppoll'
OK={
 'basic':'[T006-PPOLL-BASIC-PASS]', 'time':'[T006-PPOLL-TIME-PASS]',
 'blocked':'[T006-PPOLL-BLOCK-PASS]', 'pending':'[T006-PPOLL-PENDING-PASS]',
 'ready':'[T006-PPOLL-READY-PASS]', 'nomask':'[T006-PPOLL-NOMASK-PASS]',
 'ignored':'[T006-PPOLL-IGN-PASS]', 'infinite':'[T006-PPOLL-INFINITE-PASS]',
 'pollzero':'[T006-POLL-ZERO-PASS]', 'pollfd':'[T006-POLL-FD-PASS]',
 'all':'[T006-PPOLL-PASS]',
}
OLD={
 'time':('[T006-PPOLL-TIME-OLD] timeout raw no actualizado',71),
 'pending':('[T006-PPOLL-PENDING-OLD] espera ignoro pendiente',72),
 'nomask':('[T006-PPOLL-NOMASK-OLD] poll no interrumpio',73),
 'infinite':('[T006-PPOLL-INFINITE-OLD] espera infinita retorno en el acto',74),
 'pollzero':('[T006-POLL-ZERO-OLD] espera infinita retorno en el acto',79),
 'pollfd':('[T006-POLL-FD-OLD] espera no interrumpio',80),
}
READY={
 'nomask':'[T006-PPOLL-NOMASK-READY]', 'ignored':'[T006-PPOLL-IGN-READY]',
 'infinite':'[T006-PPOLL-INFINITE-READY]',
 'pollzero':'[T006-POLL-ZERO-READY]', 'pollfd':'[T006-POLL-FD-READY]',
}

def evaluar(case:str,text:str,console:bool,control:bool)->tuple[bool,str]:
    if case not in OK or (control and case=='all'): return False,'caso inválido'
    old=control and case in OLD
    marker,code=OLD[case] if old else (OK[case],0)
    required=[marker]
    if case=='all': required += [OK[x] for x in ('basic','time','pending','nomask','ignored','infinite','pollzero','pollfd')]
    m=re.search(rf"PROC: create PID=(\d+) name='{re.escape(NAME)}'",text)
    pid=m.group(1) if m else None
    exits=re.findall(rf"PROC: exit PID=(\d+) name='{re.escape(NAME)}' code=(\d+)(?:\s|$)",text)
    leader=bool(pid and (pid,str(code)) in exits)
    async_cases=('nomask','ignored','infinite','pollzero','pollfd') if case=='all' else ((case,) if case in READY else ())
    children=[]
    for c in async_cases:
        pos=text.find(READY[c])
        forks=re.findall(rf"\[FORK\] parent PID={pid} created child PID=(\d+)",text[:pos]) if pid and pos>=0 else []
        children.append(forks[-1] if forks else None)
    child_ok=all(child and (child,'0') in exits for child in children) and len(set(children))==len(children)
    switched=all(cambio_a_hijo(text,pid,READY[c]) for c in async_cases) if async_cases else None
    errors=re.findall(r'\[T006-(?:PPOLL|POLL)[^\]]*-(?:FAIL|OLD)\]',text)
    allowed=marker.split(']')[0]+']' if old else None
    bad=any(e!=allowed for e in errors) or (old and OK[case] in text)
    missing=[x for x in required if x not in text]
    valid=bool(console and leader and child_ok and switched is not False and not bad and not missing)
    sw=switched if switched is not None else 'no_aplica'
    return valid,f'consola={console} líder={pid} salida={leader} hijos={child_ok} cesión={sw} faltan={missing} fallo_inesperado={bad}'

def main()->int:
    ap=argparse.ArgumentParser();ap.add_argument('--img',type=Path,required=True);ap.add_argument('--serial',type=Path)
    ap.add_argument('--control-v50d',action='store_true',help='exige los fallos OLD exactos del control')
    ap.add_argument('--cases',help='casos separados por coma')
    args=ap.parse_args();img=args.img.resolve()
    if not dentro_de_dist(img) or not img.is_file() or not BIN.is_file(): print('[FAIL] imagen o ELF ausente');return 1
    cases=args.cases.split(',') if args.cases else ([x for x in OK if x!='all'] if args.control_v50d else list(OK))
    if len(cases)!=len(set(cases)) or any(c not in OK or (args.control_v50d and c=='all') for c in cases): return 1
    r=None;first=0
    try:
        r=PortixHeadlessRunner(str(img),verbose=False,silicon=True,conservar=True);r.start_http_server(port=8000);r.start_qemu()
        if not r.wait_for_pattern('init process PID=1 registered',timeout=90)[0]:print('[FAIL] no arrancó init');return 1
        if not r.execute_and_verify(f'run curl -o {NAME} http://10.0.2.2:8000/{BIN.name}',
             f"guardado exitosamente en '{NAME}' ({BIN.stat().st_size} bytes)",'T-006: descarga sonda ppoll',timeout=60):return 1
        first=r.get_log_len()
        for case in cases:
            idx=r.get_log_len();print(f'[INFO] caso {case}',flush=True);r.send_raw(f'run {NAME} {case}\r')
            console,_=r.wait_for_pattern('[RUN] ext2 sincronizado',start_idx=idx,timeout=50)
            with r.log_lock:text=r.log[idx:]
            for line in text.splitlines():
                if 'T006-PPOLL' in line or 'T006-POLL' in line or 'PROC: exit' in line:print(line,flush=True)
            valid,detail=evaluar(case,text,console,args.control_v50d)
            if not valid:print(f'[FAIL] {case}: {detail}\n'+text[-5000:],flush=True);return 2
            print(f'[PASS] {case}: {detail}',flush=True)
        print(f"[PASS] {'control v50d con fallos esperados' if args.control_v50d else 'ppoll candidato'}: casos={len(cases)}",flush=True);return 0
    finally:
        if r is not None:
            if args.serial:
                args.serial.parent.mkdir(parents=True,exist_ok=True)
                with r.log_lock:args.serial.write_text(r.log[first:] if first else r.log,encoding='utf-8')
            r.close()
if __name__=='__main__':sys.exit(main())
