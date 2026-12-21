#!/usr/bin/env python3
"""Ignoradas pendientes: controlador exacto para v49, v50a y candidato."""
from __future__ import annotations
import argparse
from pathlib import Path
import re
import sys
sys.path.insert(0,str(Path(__file__).resolve().parent))
from headless_runner import PortixHeadlessRunner
from image_paths import dentro_de_dist
ROOT=Path(__file__).resolve().parents[1]
BIN=ROOT/'build/packages/t006-sigsuspend-ignpend'
NAME='/usr/local/t006-ignpend'
OK={'multi':'[T006-SIGSUSPEND-IGM-PASS]', 'rtqueue':'[T006-SIGSUSPEND-IGRT-PASS]', 'all':'[T006-SIGSUSPEND-IGP-PASS]'}
OLD={'multi':('[T006-SIGSUSPEND-IGM-OLD] dos ignoradas interrumpieron antes de SIGALRM',61),
     'rtqueue':('[T006-SIGSUSPEND-IGRT-OLD] instancias ignoradas ocuparon cola',62)}

def evaluar(case:str,text:str,console:bool,profile:str)->tuple[bool,str]:
    if case not in OK or profile not in ('v49','v50a','current') or (case=='all' and profile!='current'):
        return False,'caso/perfil inválido'
    old=case in OLD and (profile=='v49' or (profile=='v50a' and case=='rtqueue'))
    marker,code=OLD[case] if old else (OK[case],0)
    required=[marker]+([OK['multi'],OK['rtqueue']] if case=='all' else [])
    leader=re.search(rf"PROC: create PID=(\d+) name='{re.escape(NAME)}'",text)
    pid=leader.group(1) if leader else None
    exited=bool(pid and re.search(rf"PROC: exit PID={pid} name='{re.escape(NAME)}' code={code}(?:\s|$)",text))
    missing=[m for m in required if m not in text]
    errors=re.findall(r"\[T006-SIGSUSPEND-IG[^\]]*-(?:FAIL|OLD)\]",text)
    allowed=marker.split(']')[0]+']' if old else None
    unexpected=any(e!=allowed for e in errors)
    return bool(console and exited and not missing and not unexpected),f'consola={console} líder={pid} salida={exited} faltan={missing} fallo_inesperado={unexpected}'

def main()->int:
    ap=argparse.ArgumentParser(); ap.add_argument('--img',type=Path,required=True); ap.add_argument('--serial',type=Path)
    ap.add_argument('--profile',choices=('v49','v50a','current'),default='current'); ap.add_argument('--cases')
    args=ap.parse_args(); img=args.img.resolve()
    if not dentro_de_dist(img) or not img.is_file() or not BIN.is_file(): return 1
    cases=args.cases.split(',') if args.cases else (['multi','rtqueue','all'] if args.profile=='current' else ['multi','rtqueue'])
    if len(cases)!=len(set(cases)) or any(x not in OK or (x=='all' and args.profile!='current') for x in cases): return 1
    r=None; first=0
    try:
        r=PortixHeadlessRunner(str(img),verbose=False,silicon=True,conservar=True); r.start_http_server(port=8000); r.start_qemu()
        if not r.wait_for_pattern('init process PID=1 registered',timeout=90)[0]: print('[FAIL] no arrancó init'); return 1
        if not r.execute_and_verify(f'run curl -o {NAME} http://10.0.2.2:8000/{BIN.name}',
              f"guardado exitosamente en '{NAME}' ({BIN.stat().st_size} bytes)",'T-006: sonda ignoradas pendientes',timeout=60): return 1
        first=r.get_log_len()
        for case in cases:
            idx=r.get_log_len(); print(f'[INFO] caso {case}',flush=True); r.send_raw(f'run {NAME} {case}\r')
            console,_=r.wait_for_pattern('[RUN] ext2 sincronizado',start_idx=idx,timeout=35)
            with r.log_lock: text=r.log[idx:]
            for line in text.splitlines():
                if 'T006-SIGSUSPEND-IG' in line or 'PROC: exit' in line: print(line,flush=True)
            ok,detail=evaluar(case,text,console,args.profile)
            if not ok: print(f'[FAIL] {case}: {detail}\n'+text[-5000:],flush=True); return 2
            print(f'[PASS] {case}: {detail}',flush=True)
        print(f'[PASS] ignoradas pendientes perfil={args.profile}',flush=True); return 0
    finally:
        if r is not None:
            if args.serial:
                args.serial.parent.mkdir(parents=True,exist_ok=True)
                with r.log_lock: args.serial.write_text(r.log[first:] if first else r.log,encoding='utf-8')
            r.close()
if __name__=='__main__': sys.exit(main())
