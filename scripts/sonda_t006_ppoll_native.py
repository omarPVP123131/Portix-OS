#!/usr/bin/env python3
"""ppoll nativo vs referencia Linux: control v51c y candidato, mismo ELF."""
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
BIN=ROOT/'build/packages/t006-ppoll-native'
NAME='/usr/local/t006-nppoll'
OK={'basic':'[T006-NPPOLL-BASIC-PASS]', 'efault':'[T006-NPPOLL-EFAULT-PASS]',
    'pending':'[T006-NPPOLL-PENDING-PASS]', 'errors':'[T006-NPPOLL-ERROR-PASS]',
    'ready':'[T006-NPPOLL-READY-PASS]', 'block':'[T006-NPPOLL-BLOCK-PASS]',
    'wake':'[T006-NPPOLL-WAKE-PASS]', 'null':'[T006-NPPOLL-NULL-PASS]',
    'rt':'[T006-NPPOLL-RT-PASS]', 'fatal':'[T006-NPPOLL-FATAL-PASS]',
    'all':'[T006-NPPOLL-PASS]'}
OLD={'efault':('[T006-NPPOLL-EFAULT-OLD] puntero de mascara ignorado',88),
     'pending':('[T006-NPPOLL-PENDING-OLD] pendiente permanecio bloqueada',89),
     'block':('[T006-NPPOLL-BLOCK-OLD] mascara temporal no bloqueo',92),
     'wake':('[T006-NPPOLL-WAKE-OLD] mascara temporal no desbloqueo',93),
     'rt':('[T006-NPPOLL-RT-OLD] RT bloqueadas agotaron cola',94),
     'fatal':('[T006-NPPOLL-FATAL-OLD] accion mortal quedo bloqueada',95)}
READY={c:f'[T006-NPPOLL-{c.upper()}-READY]' for c in ('block','wake','null','rt')}
BLOCKED='[T006-NPPOLL-RT-BLOCKED-PASS]'

def evaluar(case:str,text:str,console:bool,control:bool)->tuple[bool,str]:
    if case not in OK or (control and case=='all'):return False,'caso inválido'
    old=control and case in OLD
    marker,code=OLD[case] if old else (OK[case],0)
    required=[marker]+([OK[c] for c in OK if c!='all'] if case=='all' else [])
    m=re.search(rf"PROC: create PID=(\d+) name='{re.escape(NAME)}'",text);pid=m.group(1) if m else None
    exits=re.findall(rf"PROC: exit PID=(\d+) name='{re.escape(NAME)}' code=(\d+)(?:\s|$)",text)
    leader=bool(pid and (pid,str(code)) in exits)
    async_cases=tuple(READY) if case=='all' else ((case,) if case in READY else ())
    children=[];expected=[]
    for c in async_cases:
        pos=text.find(READY[c]);forks=re.findall(rf"\[FORK\] parent PID={pid} created child PID=(\d+)",text[:pos]) if pid and pos>=0 else []
        children.append(forks[-1] if forks else None)
        expected.append(str(91<<8 if old and c=='rt' else 0))
    fatal_case=case in ('fatal','all')
    if fatal_case:
        pos=text.find(marker if case=='fatal' else OK['fatal'])
        forks=re.findall(rf"\[FORK\] parent PID={pid} created child PID=(\d+)",text[:pos]) if pid and pos>=0 else []
        children.append(forks[-1] if forks else None);expected.append(str(91<<8 if old else 10))
    child_ok=all(child and (child,code) in exits for child,code in zip(children,expected)) and len(set(children))==len(children)
    switched=all(cambio_a_hijo(text,pid,READY[c]) for c in async_cases) if async_cases else None
    if 'rt' in async_cases:required.append(BLOCKED)
    errors=re.findall(r'\[T006-NPPOLL[^\]]*-(?:FAIL|OLD)\]',text)
    allowed=marker.split(']')[0]+']' if old else None
    bad=any(e!=allowed for e in errors) or (old and OK[case] in text)
    missing=[x for x in required if x not in text]
    valid=bool(console and leader and child_ok and switched is not False and not bad and not missing)
    sw=switched if switched is not None else 'no_aplica'
    return valid,f'consola={console} líder={pid} salida={leader} hijos={children} hijos_ok={child_ok} cesión={sw} faltan={missing} fallo_inesperado={bad}'

def main()->int:
    ap=argparse.ArgumentParser();ap.add_argument('--img',type=Path,required=True);ap.add_argument('--serial',type=Path)
    ap.add_argument('--dialect',choices=('native','linux'),default='native')
    ap.add_argument('--control-v51c',action='store_true',help='exige los fallos exactos del ppoll nativo v51c')
    ap.add_argument('--cases',help='casos separados por coma');args=ap.parse_args();img=args.img.resolve()
    if not dentro_de_dist(img) or not img.is_file() or not BIN.is_file() or (args.control_v51c and args.dialect!='native'):
        print('[FAIL] imagen, ELF o perfil inválido');return 1
    cases=args.cases.split(',') if args.cases else ([c for c in OK if c!='all'] if args.control_v51c else list(OK))
    if len(cases)!=len(set(cases)) or any(c not in OK or (args.control_v51c and c=='all') for c in cases):return 1
    r=None;first=0
    try:
        r=PortixHeadlessRunner(str(img),verbose=False,silicon=True,conservar=True);r.start_http_server(port=8000);r.start_qemu()
        if not r.wait_for_pattern('init process PID=1 registered',timeout=90)[0]:print('[FAIL] no arrancó init');return 1
        if not r.execute_and_verify(f'run curl -o {NAME} http://10.0.2.2:8000/{BIN.name}',
              f"guardado exitosamente en '{NAME}' ({BIN.stat().st_size} bytes)",'T-006: ppoll nativo',timeout=60):return 1
        first=r.get_log_len()
        for c in cases:
            idx=r.get_log_len();print(f'[INFO] {args.dialect} {c}',flush=True);r.send_raw(f'run {NAME} {args.dialect} {c}\r')
            console,_=r.wait_for_pattern('[RUN] ext2 sincronizado',start_idx=idx,timeout=50)
            with r.log_lock:text=r.log[idx:]
            for line in text.splitlines():
                if 'T006-NPPOLL' in line or 'PROC: exit' in line:print(line,flush=True)
            valid,detail=evaluar(c,text,console,args.control_v51c)
            print(f"[{'PASS' if valid else 'FAIL'}] {c}: {detail}",flush=True)
            if not valid:print(text[-6000:],flush=True);return 2
        print(f"[PASS] {'control v51c con fallos esperados' if args.control_v51c else args.dialect+' candidato'}: casos={len(cases)}",flush=True);return 0
    finally:
        if r is not None:
            if args.serial:
                args.serial.parent.mkdir(parents=True,exist_ok=True)
                with r.log_lock:args.serial.write_text(r.log[first:] if first else r.log,encoding='utf-8')
            r.close()
if __name__=='__main__':sys.exit(main())
