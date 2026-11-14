#!/usr/bin/env python3
"""Diagnóstico dirigido de RT ignorada recibida durante rt_sigsuspend."""
import argparse
from pathlib import Path
import re
import sys
sys.path.insert(0,str(Path(__file__).resolve().parent))
from headless_runner import PortixHeadlessRunner
from rutas_imagenes import dentro_de_dist
from sonda_t006_sigsuspend import cambio_a_hijo
ROOT=Path(__file__).resolve().parents[1]
BIN=ROOT/'build/packages/t006-sigsuspend-ignarrival'
NAME='/usr/local/t006-ignarrival'
READY='[T006-SIGSUSPEND-IGA-READY]'
BLOCKED='[T006-SIGSUSPEND-IGA-BLOCKED-PASS] sigtimedwait=2 cola_vacia=1'
PASS='[T006-SIGSUSPEND-IGA-PASS] envios=40 ignoradas=1 despertar=1 restore=1'
OLD='[T006-SIGSUSPEND-IGA-OLD] RT ignoradas agotaron cola durante espera'

def evaluar(text,console,control):
    marker,code=(OLD,63) if control else (PASS,0)
    match=re.search(rf"PROC: create PID=(\d+) name='{re.escape(NAME)}'",text)
    pid=match.group(1) if match else None
    forks=re.findall(rf"\[FORK\] parent PID={pid} created child PID=(\d+)",text) if pid else []
    child=forks[-1] if forks else None
    leader=bool(pid and re.search(rf"PROC: exit PID={pid} name='{re.escape(NAME)}' code={code}(?:\s|$)",text))
    child_ok=bool(child and re.search(rf"PROC: exit PID={child} name='{re.escape(NAME)}' code={91<<8 if control else 0}(?:\s|$)",text))
    switched=cambio_a_hijo(text,pid,READY)
    errors=re.findall(r'\[T006-SIGSUSPEND-IGA-(?:FAIL|OLD)\]',text)
    bad=any(e!='[T006-SIGSUSPEND-IGA-OLD]' or not control for e in errors)
    ok=bool(console and leader and child_ok and switched and BLOCKED in text and marker in text and not bad)
    return ok,f'consola={console} líder={pid} salida={leader} hijo={child} hijo_ok={child_ok} cesión={switched} fallo_inesperado={bad}'

def main():
    ap=argparse.ArgumentParser(); ap.add_argument('--img',type=Path,required=True); ap.add_argument('--serial',type=Path)
    ap.add_argument('--control-v50b',action='store_true',help='exigir el fallo OLD exacto y sus códigos')
    args=ap.parse_args(); img=args.img.resolve()
    if not dentro_de_dist(img) or not img.is_file() or not BIN.is_file(): return 1
    r=None; first=0
    try:
        r=PortixHeadlessRunner(str(img),verbose=False,silicon=True,conservar=True); r.start_http_server(port=8000); r.start_qemu()
        if not r.wait_for_pattern('init process PID=1 registered',timeout=90)[0]: print('[FAIL] no arrancó init'); return 1
        if not r.execute_and_verify(f'run curl -o {NAME} http://10.0.2.2:8000/{BIN.name}',
             f"guardado exitosamente en '{NAME}' ({BIN.stat().st_size} bytes)",'T-006: sonda RT ignorada al llegar',timeout=60): return 1
        first=r.get_log_len(); r.send_raw(f'run {NAME}\r')
        console,_=r.wait_for_pattern('[RUN] ext2 sincronizado',start_idx=first,timeout=45)
        with r.log_lock: text=r.log[first:]
        for line in text.splitlines():
            if 'T006-SIGSUSPEND-IGA' in line or 'PROC: exit' in line: print(line,flush=True)
        valid,detail=evaluar(text,console,args.control_v50b)
        print(f"[{'PASS' if valid else 'FAIL'}] observación esperada: {detail}",flush=True)
        if not valid: print(text[-5000:],flush=True)
        return 0 if valid else 2
    finally:
        if r is not None:
            if args.serial:
                args.serial.parent.mkdir(parents=True,exist_ok=True)
                with r.log_lock: args.serial.write_text(r.log[first:] if first else r.log,encoding='utf-8')
            r.close()
if __name__=='__main__': sys.exit(main())
