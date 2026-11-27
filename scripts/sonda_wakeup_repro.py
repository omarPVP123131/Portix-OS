#!/usr/bin/env python3
"""Reproduccion minima del DEFECTO-25 (despertares perdidos en pipes/hijos).

Arranca el sistema y ejecuta cuatro pruebas cortas con plazo. La primera que
se cuelga identifica el camino exacto del defecto. Uso:

    python3 scripts/sonda_wakeup_repro.py
"""
import os
import sys
import time
from pathlib import Path

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from headless_runner import PortixHeadlessRunner  # noqa: E402
from sonda_ecosistema_gui_linux import _ejecutar_sincronizado  # noqa: E402

ROOT = Path(__file__).resolve().parents[1]

# (etiqueta, comando, marca de exito (NO debe aparecer en el eco del comando), plazo_s, obligatoria)
PRUEBAS = [
    ("prep gcc-toolchain", "run pkg install gcc-toolchain", "instalado exitosamente", 200, True),
    ("prep g++-14 (glibc)", "run pkg deb-add g++-14", "DEB-OK", 600, False),
    ("descarga pruebas", "run curl -o /tmp/t2.c http://10.0.2.2:8000/repro/t2_pollhup.c", "descargado guardado exitosamente", 60, True),
    ("descarga t3", "run curl -o /tmp/t3.c http://10.0.2.2:8000/repro/t3_waitpid.c", "descargado guardado exitosamente", 60, True),
    ("descarga t4", "run curl -o /tmp/t4.c http://10.0.2.2:8000/repro/t4_spawn.c", "descargado guardado exitosamente", 60, True),
    ("descarga t1", "run curl -o /tmp/t1.sh http://10.0.2.2:8000/repro/t1_epipe.sh", "descargado guardado exitosamente", 60, True),
    ("descarga t5", "run curl -o /tmp/t5.c http://10.0.2.2:8000/repro/t5_waitdormir.c", "descargado guardado exitosamente", 60, True),
    ("descarga t6", "run curl -o /tmp/t6.c http://10.0.2.2:8000/repro/t6_polldormir.c", "descargado guardado exitosamente", 60, True),
    ("descarga t7", "run curl -o /tmp/t7.c http://10.0.2.2:8000/repro/t7_epolldormir.c", "descargado guardado exitosamente", 60, True),
    ("descarga build", "run curl -o /tmp/build_tests.sh http://10.0.2.2:8000/repro/build_tests.sh", "descargado guardado exitosamente", 60, True),
    ("compila todo", "run /bin/busybox sh /tmp/build_tests.sh", "COMPILACION-REPRO-COMPLETADA", 180, True),
    # T1: escritor enorme con lector que se sale -> debe terminar (EPIPE), no colgar
    ("T1 epipe (x3)", "run /bin/busybox sh /tmp/t1.sh", "T1-EPIPE-OK", 45, True),
    # T2: poll POLLHUP tras salirse el hijo (x5 dentro del binario)
    ("T2 pollhup (x5)", "run /tmp/t2", "T2-POLLHUP-OK", 45, True),
    # T3: waitpid con hijo inmediato (x20 dentro del binario)
    ("T3 waitpid (x20)", "run /tmp/t3", "T3-WAITPID-OK", 45, True),
    # T4: posix_spawn + waitpid
    ("T4 posix_spawn", "run /tmp/t4", "T4-SPAWN-OK", 45, False),
    # T5: waitpid con hijo que sale TRAS un retardo (camino dormido -> despertar)
    ("T5 wait dormir (x30)", "run /tmp/t5", "T5-WAITDORMIR-OK", 120, True),
    # T6: poll con tuberia que se llena tras un retardo + POLLHUP tras drenar
    ("T6 poll dormir (x30)", "run /tmp/t6", "T6-POLLDORMIR-OK", 120, True),
    # T7: epoll_wait con plazo infinito mientras el hijo llena la tuberia
    #     (el camino exacto de cmake en el atasco del DEFECTO-25)
    ("T7 epoll dormir (x30)", "run /tmp/t7", "T7-EPOLLDORMIR-OK", 120, True),
    ("T7b repeticion", "run /tmp/t7", "T7-EPOLLDORMIR-OK", 120, True),
    # repeticion para provocar la carrera intermitente
    ("T5b repeticion", "run /tmp/t5", "T5-WAITDORMIR-OK", 120, True),
    ("T6b repeticion", "run /tmp/t6", "T6-POLLDORMIR-OK", 120, True),
]


def main() -> int:
    img = ROOT / "build" / "dist" / "eco_work_v12.img"
    import glob as _glob
    for _vieja in _glob.glob(str(ROOT / "build/dist/pruebas/run/*.img")):
        try:
            os.remove(_vieja)
        except OSError:
            pass
    r = PortixHeadlessRunner(str(img), is_iso=False, verbose=True,
                             silicon=False, conservar=True)
    r.start_http_server(8000)
    try:
        r.start_https_server(8443)
    except Exception:
        pass
    print("[*] arrancando ...", flush=True)
    r.start_qemu()
    ok, _ = r.wait_for_pattern("init process PID=1 registered", timeout=150)
    print(f"[{'OK' if ok else 'FALLO'}] init", flush=True)
    r.wait_for_pattern("[RUN] de vuelta en la consola", timeout=150)

    resultados = []
    for etiqueta, cmd, marca, to, obligatoria in PRUEBAS:
        t0 = time.monotonic()
        fin, texto = _ejecutar_sincronizado(r, cmd, to)
        dt = time.monotonic() - t0
        if not fin:
            estado = "CUELGA" if obligatoria else "OMITIDA"
        elif marca == "[RUN]" or marca in texto:
            estado = "OK"
        elif "Error:" in texto:
            estado = "ERROR"
        else:
            estado = "SIN-MARCA"
        print(f"[{estado}] {etiqueta} ({dt:.0f} s)", flush=True)
        lineas = [ln for ln in texto.splitlines() if ln.strip()]
        utiles = [ln for ln in lineas
                  if not ln.strip().startswith(("[EXIT", "[FORK", "bkl", "[INF", "[FS]", "[EXT2",
                                                "[RUN] de vuelta", "root@portix:", "run "))]
        if estado != "OK":
            print("  --- ventana del paso (ultimas 15 lineas) ---", flush=True)
            for ln in utiles[-15:]:
                print(f"  | {ln[:200]}", flush=True)
        else:
            for ln in utiles[-8:]:
                print(f"  > {ln[:200]}", flush=True)
        resultados.append((etiqueta, estado, dt))
        if estado == "CUELGA":
            print(">> primera prueba colgada:", etiqueta, flush=True)

    print("\n=== RESUMEN DEFECTO-25 ===", flush=True)
    for e, est, dt in resultados:
        print(f"  {est:9} {e} ({dt:.0f} s)", flush=True)
    try:
        r.proc.terminate()
        r.proc.wait(timeout=15)
    except Exception:
        try:
            r.proc.kill()
        except Exception:
            pass
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
