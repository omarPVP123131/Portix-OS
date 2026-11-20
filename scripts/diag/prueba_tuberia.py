#!/usr/bin/env python3
"""Prueba aislada de tuberías en Ring 3 (defecto 8 del Hito 2, Fase C).

Reproduce sin CMake ni Qt6 lo que hace `c++ -dM -E | lector` dentro de AUTOMOC:
un proceso hijo escribe mas de una tuberia llena por stdout mientras el padre
lee. Si el nucleo propaga O_NONBLOCK del lector al escritor, el hijo muere con
EAGAIN ("Resource temporarily unavailable"); si la tuberia esta sana, el hijo
escribe todo y el padre lo recibe completo.

Uso:
    python3 scripts/diag/prueba_tuberia.py --img /var/tmp/portix_qt.img
"""
import argparse
import os
import re
import shlex
import sys
import time

RAIZ = os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
sys.path.insert(0, os.path.join(RAIZ, "scripts"))

from headless_runner import PortixHeadlessRunner  # noqa: E402
from sonda_compilar_gui_linux import limpiar_ruido  # noqa: E402


def run_espera(r, comando, timeout):
    idx = r.get_log_len()
    t0 = time.monotonic()
    r.send_command(comando)
    fin, _ = r.wait_for_pattern("[RUN] de vuelta en la consola", start_idx=idx, timeout=timeout)
    with r.log_lock:
        texto = limpiar_ruido(r.log[idx:])
    return fin, texto, time.monotonic() - t0


def codigo_proceso(texto, ruta):
    """Código del PID lanzado por la consola, no de un hijo con el mismo nombre."""
    padre = re.search(r"\[OK\] Proceso PID (\d+) finalizado", texto)
    if not padre:
        return None
    patron = r"PROC: exit PID=" + padre.group(1) + r" name='" + re.escape(ruta) + r"' code=(-?\d+)\b"
    encontrado = re.search(patron, texto)
    return int(encontrado.group(1)) if encontrado else None


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--img", default="/var/tmp/portix_qt.img")
    ap.add_argument("--binario", default="/root/p_tuberia")
    ap.add_argument("--timeout", type=float, default=300.0)
    ap.add_argument("--marca", default="", help="marca exacta exigida en la salida del binario principal")
    ap.add_argument("--codigo-esperado", type=int, default=0,
                    help="código de salida exigido al binario principal (9 = muerto por SIGKILL)")
    ap.add_argument("--comandos", default="",
                    help="comandos extra separados por ';' (se ejecutan tras el binario)")
    a = ap.parse_args()

    r = PortixHeadlessRunner(a.img, verbose=False, silicon=True, conservar=True)
    try:
        r.start_qemu()
        ok, _ = r.wait_for_pattern("init process PID=1 registered", timeout=120)
        print("boot PID1:", ok, flush=True)
        if not ok:
            return 2
        fin, texto, dt = run_espera(r, f"run {a.binario}", a.timeout)
        codigo = codigo_proceso(texto, a.binario)
        marca_ok = not a.marca or a.marca in texto
        print(f"[TUBERIA] fin={fin} codigo={codigo} marca={marca_ok} dt={dt:.0f}s", flush=True)
        for l in texto.splitlines():
            limpia = l.strip()
            if (limpia.startswith("[T-") or limpia.startswith("[EPOLL") or limpia.startswith("[POLL")
                    or limpia.startswith("[HIJO") or limpia.startswith("[GEN")
                    or "OOM" in limpia
                    or "SIGPIPE" in limpia or "EAGAIN" in limpia):
                print("   ", limpia[:200], flush=True)
        lineas = [l for l in texto.splitlines() if l.strip()]
        print("---- cola ----", flush=True)
        for l in lineas[-6:]:
            print("   ", l.strip()[:200], flush=True)
        acepta_codigo = codigo == a.codigo_esperado
        if not acepta_codigo and 1 <= a.codigo_esperado <= 64:
            # Convención shell: 128+señal. Ambas formas valen para muertes por señal.
            acepta_codigo = codigo == a.codigo_esperado + 128
        exito = fin and acepta_codigo and marca_ok
        # Si aún no ha vuelto el prompt, no introducir más comandos en un
        # programa vivo: podría interpretarlos como entrada del propio proceso.
        if not fin:
            return 1
        for cmd in [c.strip() for c in a.comandos.split(";") if c.strip()]:
            partes = shlex.split(cmd)
            if len(partes) < 2 or partes[0] != "run":
                print(f"[CMD] comando no soportado: {cmd!r}", flush=True)
                exito = False
                continue
            fin2, texto2, dt2 = run_espera(r, cmd, a.timeout)
            codigo2 = codigo_proceso(texto2, partes[1])
            print(f"[CMD] {cmd} fin={fin2} codigo={codigo2} dt={dt2:.0f}s", flush=True)
            for l in texto2.splitlines():
                limpia = l.strip()
                if limpia.startswith("[T-"):
                    print("    |", limpia[:200], flush=True)
            for l in texto2.splitlines()[-6:]:
                print("    |", l.strip()[:200], flush=True)
            exito = exito and fin2 and codigo2 == 0
            if not fin2:
                return 1
        run_espera(r, "run sync", 60)
        return 0 if exito else 1
    finally:
        r.close()


if __name__ == "__main__":
    sys.exit(main())
