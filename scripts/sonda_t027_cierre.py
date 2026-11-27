#!/usr/bin/env python3
"""Ejercicio de cierre de T-027 (defecto 24): 10 pasadas seguidas de Java en verde.

El ticket exige «10 pasadas seguidas de la sonda Java en verde» para declarar
cerrado el SIGSEGV intermitente de HotSpot (familia TLB rancio; arreglo puesto
en d0dbe7f, sin ejercicio hasta ahora). Este driver:

  1. arranca una imagen con el kernel fijo;
  2. instala OpenJDK 21 de Debian sin modificar (`pkg deb-add
     openjdk-21-jre-headless`, el mismo mecanismo de b191);
  3. copia T010Java.class (y T027Rep.class como disparador extra) a /usr/local;
  4. ejecuta `java -cp /usr/local T010Java` N veces; cada pasada es verde si
     `verificaciones_java_b203.resultado_java` la valida (T010-1..8 en orden,
     [T010-PASS], código de salida 0).

Uso: python3 -u scripts/sonda_t027_cierre.py --img build/dist/eco_work.img [--vueltas 10]
"""
import argparse
import os
import sys
import time
from pathlib import Path

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from headless_runner import PortixHeadlessRunner  # noqa: E402
from verificaciones_java_b203 import resultado_java  # noqa: E402

RAIZ = Path(__file__).resolve().parent.parent
JAVA = "run /usr/lib/jvm/java-21-openjdk-amd64/bin/java"


def main() -> int:
    ap = argparse.ArgumentParser()
    ap.add_argument("--img", type=Path, default=RAIZ / "build/dist/eco_work.img")
    ap.add_argument("--vueltas", type=int, default=10)
    args = ap.parse_args()

    for clase in ("T010Java.class", "T027Rep.class"):
        if not (RAIZ / "build" / "packages" / clase).is_file():
            print(f"[FAIL] falta build/packages/{clase} (javac --release 11)", flush=True)
            return 2

    r = PortixHeadlessRunner(str(args.img.resolve()), verbose=False,
                             silicon=True, conservar=True)
    try:
        r.start_http_server(port=8000)
        r.start_qemu()
        ok, _ = r.wait_for_pattern("init process PID=1 registered", timeout=90)
        if not ok:
            print("[FAIL] no arranco init", flush=True)
            return 2

        # 1. OpenJDK 21 sin modificar (igual que b191).
        idx = r.get_log_len()
        r.send_command("run pkg deb-add openjdk-21-jre-headless")
        ok, _ = r.wait_for_pattern("[DEB-OK]", start_idx=idx, timeout=1800)
        with r.log_lock:
            t_deb = r.log[idx:]
        if not ok and "ya esta instalado" not in t_deb:
            print("[FAIL] pkg deb-add openjdk-21-jre-headless:\n" + t_deb[-1500:], flush=True)
            return 2
        r.wait_for_pattern("[RUN] de vuelta en la consola", start_idx=idx, timeout=120)
        print("[PASS] OpenJDK 21 disponible", flush=True)

        # 2. Clases a /usr/local.
        for clase in ("T010Java.class", "T027Rep.class"):
            idx = r.get_log_len()
            r.send_command(f"run /bin/curl -o /usr/local/{clase} "
                           f"http://10.0.2.2:8000/{clase}")
            r.wait_for_pattern("[RUN] de vuelta en la consola", start_idx=idx, timeout=120)

        # 3. N pasadas de T010Java.
        verdes = 0
        for v in range(1, args.vueltas + 1):
            idx = r.get_log_len()
            r.send_command(JAVA + " -cp /usr/local T010Java")
            r.wait_for_pattern("[RUN] de vuelta en la consola", start_idx=idx, timeout=420)
            with r.log_lock:
                t = r.log[idx:]
            ok_v, motivo = resultado_java(t.replace("\r", ""), "clase")
            verdes += 1 if ok_v else 0
            print(f"[VUELTA {v}/{args.vueltas}] verde={ok_v} ({motivo})", flush=True)

        # 4. Disparador extra T027Rep (secuencia completa en bucle).
        idx = r.get_log_len()
        r.send_command(JAVA + " -cp /usr/local T027Rep")
        r.wait_for_pattern("[RUN] de vuelta en la consola", start_idx=idx, timeout=900)
        with r.log_lock:
            t_rep = r.log[idx:].replace("\r", "")
        rep_ok = "[T027R-PASS]" in t_rep and "T027R-FAIL" not in t_rep \
            and "SIGSEGV" not in t_rep
        print(f"[DISPARADOR T027Rep] ok={rep_ok}", flush=True)

        print(f"[RESUMEN T-027] verdes={verdes}/{args.vueltas} "
              f"{'CIERRE-OK' if verdes == args.vueltas and rep_ok else 'SIN-CIERRE'}",
              flush=True)
        return 0 if verdes == args.vueltas and rep_ok else 3
    finally:
        try:
            r.close()
        except Exception:
            pass


if __name__ == "__main__":
    sys.exit(main())
