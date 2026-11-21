#!/usr/bin/env python3
"""Experimento decisivo del defecto 7 (atasco TCP con .deb grandes).

1. `pkg deb-add qt6-base-dev` (la descarga grande que se atasca).
2. Si hay silencio > 240 s tras haber progresado, se lanza `pkg deb-add hello`
   en la MISMA sesión: si la descarga nueva funciona, el estado roto es por
   conexión (cola de retransmisión/ranura); si tampoco, la pila entera está atascada.
"""
import sys
import time

sys.path.insert(0, "/home/user/portix-os/scripts")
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


def main():
    img = sys.argv[1]
    r = PortixHeadlessRunner(img, verbose=False, silicon=True, conservar=True)
    try:
        r.start_qemu()
        ok, _ = r.wait_for_pattern("init process PID=1 registered", timeout=120)
        print("boot PID1:", ok, flush=True)
        if not ok:
            return 2
        # Fase 1: la descarga grande. Se vigila el crecimiento del log para
        # detectar el atasco (silencio prolongado con transferencia incompleta).
        idx = r.get_log_len()
        r.send_command("run pkg deb-add qt6-base-dev")
        ultimo = -1
        quieto = 0
        t0 = time.monotonic()
        while time.monotonic() - t0 < 2400:
            time.sleep(20)
            with r.log_lock:
                n = len(r.log)
                cola = limpiar_ruido(r.log[idx:])
            if n == ultimo:
                quieto += 20
            else:
                quieto = 0
            ultimo = n
            if "[RUN] de vuelta en la consola" in cola:
                print(f"[F1] qt6-base-dev terminó en {time.monotonic()-t0:.0f}s (sin atasco)", flush=True)
                break
            if quieto >= 240:
                print(f"[F1] ATASCO confirmado: {quieto}s sin bytes nuevos tras {time.monotonic()-t0:.0f}s", flush=True)
                break
        with r.log_lock:
            cola1 = limpiar_ruido(r.log[idx:])
        print("========== FASE 1 (cola) ==========", flush=True)
        print(cola1[-3000:], flush=True)
        # Fase 2: segundo pkg corto en la MISMA sesión (el discriminador).
        print("========== FASE 2: pkg deb-add hello en la misma sesión ==========", flush=True)
        fin2, texto2, dt2 = run_espera(r, "run pkg deb-add hello", 300)
        print(f"[F2] fin={fin2} dt={dt2:.0f}s", flush=True)
        print(texto2[-3000:], flush=True)
        if fin2 and "[DEB-OK]" in texto2:
            print("[VEREDICTO] el segundo pkg FUNCIONA: el atasco es de estado por CONEXIÓN (cola de retransmisión/ranura sin liberar)", flush=True)
        else:
            print("[VEREDICTO] el segundo pkg TAMBIÉN falla/colga: la pila TCP entera está atascada (net::poll/timer)", flush=True)
        return 0
    finally:
        try:
            r.close()
        except Exception:
            pass


if __name__ == "__main__":
    sys.exit(main())
