#!/usr/bin/env python3
"""ppoll Linux raw con timespec sólo lectura: control v51b y candidato."""
import argparse
from pathlib import Path
import re
import sys
sys.path.insert(0,str(Path(__file__).resolve().parent))
from headless_runner import PortixHeadlessRunner
from rutas_imagenes import dentro_de_dist
ROOT=Path(__file__).resolve().parents[1]
BIN=ROOT/'build/packages/t006-ppoll-readonly';NAME='/usr/local/t006-pollro'
OK={'time':'[T006-PPOLL-RO-TIME-PASS]','eintr':'[T006-PPOLL-RO-EINTR-PASS]','all':'[T006-PPOLL-RO-PASS]'}
OLD={'time':('[T006-PPOLL-RO-TIME-OLD] copia fallida reemplazo retorno',85),
     'eintr':('[T006-PPOLL-RO-EINTR-OLD] copia fallida impidio EINTR y handler',86)}
def evaluar(case,text,console,control):
    if case not in OK or (control and case=='all'):return False,'caso inválido'
    marker,code=OLD[case] if control else (OK[case],0)
    required=[marker]+([OK['time'],OK['eintr']] if case=='all' else [])
    m=re.search(rf"PROC: create PID=(\d+) name='{re.escape(NAME)}'",text);pid=m.group(1) if m else None
    exited=bool(pid and re.search(rf"PROC: exit PID={pid} name='{re.escape(NAME)}' code={code}(?:\s|$)",text))
    errors=re.findall(r'\[T006-PPOLL-RO[^\]]*-(?:FAIL|OLD)\]',text)
    allowed=marker.split(']')[0]+']' if control else None
    bad=any(x!=allowed for x in errors) or (control and OK[case] in text)
    missing=[m for m in required if m not in text]
    return bool(console and exited and not bad and not missing),f'consola={console} líder={pid} salida={exited} faltan={missing} fallo_inesperado={bad}'
def main():
    ap=argparse.ArgumentParser();ap.add_argument('--img',type=Path,required=True);ap.add_argument('--serial',type=Path)
    ap.add_argument('--control-v51b',action='store_true');args=ap.parse_args();img=args.img.resolve()
    if not dentro_de_dist(img) or not img.is_file() or not BIN.is_file():return 1
    r=None;first=0
    try:
        r=PortixHeadlessRunner(str(img),verbose=False,silicon=True,conservar=True);r.start_http_server(port=8000);r.start_qemu()
        if not r.wait_for_pattern('init process PID=1 registered',timeout=90)[0]:print('[FAIL] no arrancó init');return 1
        if not r.execute_and_verify(f'run curl -o {NAME} http://10.0.2.2:8000/{BIN.name}',
             f"guardado exitosamente en '{NAME}' ({BIN.stat().st_size} bytes)",'T-006: ppoll timeout solo lectura',timeout=60):return 1
        first=r.get_log_len()
        for c in (['time','eintr'] if args.control_v51b else list(OK)):
            idx=r.get_log_len();print(f'[INFO] caso {c}',flush=True);r.send_raw(f'run {NAME} {c}\r')
            console,_=r.wait_for_pattern('[RUN] ext2 sincronizado',start_idx=idx,timeout=40)
            with r.log_lock:text=r.log[idx:]
            for line in text.splitlines():
                if 'T006-PPOLL-RO' in line or 'PROC: exit' in line:print(line,flush=True)
            good,detail=evaluar(c,text,console,args.control_v51b)
            print(f"[{'PASS' if good else 'FAIL'}] {c}: {detail}",flush=True)
            if not good:print(text[-5000:],flush=True);return 2
        print(f"[PASS] timespec solo lectura {'control con fallos esperados' if args.control_v51b else 'candidato'}",flush=True);return 0
    finally:
        if r is not None:
            if args.serial:
                args.serial.parent.mkdir(parents=True,exist_ok=True)
                with r.log_lock:args.serial.write_text(r.log[first:] if first else r.log,encoding='utf-8')
            r.close()
if __name__=='__main__':sys.exit(main())
