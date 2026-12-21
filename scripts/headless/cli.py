"""La orden `python3 scripts/headless_runner.py`: argumentos, modos --quick/--chunk/--only y la
limpieza ante interrupciones (T-272).
"""

import argparse
import os
import re
import sys
import threading
import time

from .common import (
    BOLD, DIST_IMAGENES, GREEN, KernelHalted, RAPIDA_TROZOS, RED, RESET, ROOT_PROYECTO, SECCIONES_RAPIDAS,
    TROZOS, YELLOW)
from .runner import PortixHeadlessRunner


def ejecutar_con_limpieza(runner):
    """Ante interrupción o excepción, cerrar sólo recursos propios y propagarla."""
    try:
        return runner.run_tests()
    except KernelHalted as halted:
        # [T-246] Pasada cortada en un tiempo acotado: lo que corrió cuenta, el resto no se
        # ejecuta, y nunca sale 0.
        total = len(runner.results)
        passed = sum(1 for ok in runner.results.values() if ok)
        print(f"\n{BOLD}{RED}PASADA INTERRUMPIDA: el nucleo esta parado.{RESET} {halted}")
        print(f"  TOTAL: {total} | {GREEN}PASSED: {passed}{RESET} | {RED}FAILED: {total - passed}{RESET} (las pruebas que faltaban no se ejecutan)")
        print("  Registro serie hasta el fallo: build/headless_serial_fallo.log")
        try:
            runner.close()
        except Exception as exc:
            print(f"[ERROR] Falló el cierre tras parar el nucleo: {exc}")
        return False
    except BaseException:
        # Una pasada incompleta nunca se convierte en PASS. El cierre guarda
        # el serie, espera a QEMU y respeta PORTIX_KEEP_IMG.
        try:
            runner.close()
        except Exception as exc:
            print(f"[ERROR] Falló el cierre tras la interrupción: {exc}")
        raise


def main():
    parser = argparse.ArgumentParser(description="Portix OS Headless CI Runner")
    parser.add_argument("--img", default=os.path.join(DIST_IMAGENES, "portix.img"), help="Ruta de la imagen de Portix")
    parser.add_argument("--iso", action="store_true", help="Boot as CD-ROM ISO")
    parser.add_argument("--timeout", type=int, default=30, help="Max test timeout")
    parser.add_argument("--verbose", "-v", action="store_true", help="Stream raw QEMU output")
    parser.add_argument("--quick", action="store_true", help="suite rapida para cada push: secciones de SECCIONES_RAPIDAS + el cierre. Sale 0 si todo lo ejecutado pasa; NO certifica")
    parser.add_argument("--chunk", default=None, choices=sorted(TROZOS), help="parte de la suite completa (CI en paralelo). Sale 0 si todo lo ejecutado pasa; certifica sólo unido a los demás trozos con scripts/merge_chunks.py. Con --quick, parte de la rápida (RAPIDA_TROZOS)")
    parser.add_argument("--only", default=None, help="[desarrollo] ejecutar solo las secciones cuyo titulo contenga estos patrones (coma): p. ej. --only T-004,T-005. Resultado NO certificable")
    args = parser.parse_args()

    img_target = os.path.join(DIST_IMAGENES, "portix.iso") if args.iso else args.img
    if not os.path.exists(img_target):
        print(f"{RED}Error: Image not found at {img_target}{RESET}")
        sys.exit(1)

    try: os.remove(os.path.join("build", "headless_serial.log"))  # [b190] solo el log serie de ESTA pasada
    except OSError: pass
    runner = PortixHeadlessRunner(img_target, is_iso=args.iso, timeout=args.timeout, verbose=args.verbose)
    # [Defectos 5/6] SIGTERM/SIGHUP al runner no deben dejar QEMU huérfanos (puerto
    # 18443 ocupado, imagen privada sin sincronizar): se convierten en SystemExit
    # para que ejecutar_con_limpieza cierre QEMU de forma ordenada. atexit cubre el
    # resto de salidas. (SIGKILL es irrecuperable: el arranque ya retira huérfanos.)
    import atexit
    import signal
    atexit.register(runner.close)
    for _s in (signal.SIGTERM, signal.SIGHUP):
        signal.signal(_s, lambda *_sig, **_k: sys.exit(1))
    # [2.1.1] Tiempo de cada fase ("[*] ..."), escrito línea a línea en
    # build/tiempos_secciones.txt (segundos desde el inicio <TAB> fase) para que
    # sobreviva aunque un timeout corte la suite. Sólo observa: no cambia nada.
    import builtins
    _t_ini = time.monotonic()
    _ruta_tiempos = os.path.join(ROOT_PROYECTO, "build", "tiempos_secciones.txt")
    try:
        os.makedirs(os.path.dirname(_ruta_tiempos), exist_ok=True)
        open(_ruta_tiempos, "w").close()
    except OSError:
        _ruta_tiempos = None
    _print_base = builtins.print
    def _print_tiempos(*a, **k):
        if _ruta_tiempos and a and isinstance(a[0], str) and a[0].lstrip().startswith("[*]"):
            try:
                with open(_ruta_tiempos, "a", encoding="utf-8") as _f:
                    _f.write(f"{time.monotonic() - _t_ini:.1f}\t{re.sub(chr(27) + r'\[[0-9;]*m', '', a[0]).strip()[:100]}\n")
            except OSError:
                pass
        _print_base(*a, **k)
    builtins.print = _print_tiempos
    if args.chunk and args.only:
        parser.error("--chunk no se combina con --only")
    if args.chunk and args.quick:
        if args.chunk not in RAPIDA_TROZOS:
            parser.error(f"--quick --chunk admite {', '.join(sorted(RAPIDA_TROZOS))}")
        args.only = ",".join(RAPIDA_TROZOS[args.chunk])
        runner.quick = True
        runner.omitir_dependientes = True
    elif args.chunk:
        args.only = ",".join(TROZOS[args.chunk]["secciones"])
        runner.chunk = args.chunk
        runner.omitir_dependientes = not TROZOS[args.chunk]["dependientes"]
    if args.quick and not args.only:
        args.only = ",".join(SECCIONES_RAPIDAS)
        runner.quick = True
        runner.omitir_dependientes = True
    if args.only:
        runner.only = [p.strip().lower() for p in args.only.split(",") if p.strip()]
        _print = builtins.print
        def _print_seccion(*a, **k):
            if a and isinstance(a[0], str) and "[*] Validating" in a[0]:
                runner.seccion_actual = a[0]
                if not runner._seccion_activa():
                    _print(f"{YELLOW}[--only] omitida:{RESET} {a[0].strip()}", **k); return
            if not runner._seccion_activa():
                return  # nada de lo que imprima una seccion omitida cuenta ni se muestra
            _print(*a, **k)
        builtins.print = _print_seccion
        _sleep = time.sleep
        def _sleep_seccion(t):
            # solo se acortan las esperas del hilo principal en secciones omitidas; el lector
            # del puerto serie y los servidores siguen durmiendo de verdad
            if threading.current_thread() is not threading.main_thread() or runner._seccion_activa(): _sleep(t)
        time.sleep = _sleep_seccion
        print(f"{YELLOW}[--only] modo de desarrollo: solo secciones que contengan {runner.only}; el resultado no certifica nada.{RESET}")
    runner.precompilar_sondas()  # [2.1.1] sondas Rust en segundo plano mientras arranca la VM
    success = ejecutar_con_limpieza(runner)
    if args.only and not (runner.quick or runner.chunk): success = False  # nunca un exit 0 "certificable" en modo parcial
    sys.exit(0 if success else 1)
