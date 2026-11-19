#!/usr/bin/env python3
"""Fase 3 del plan: reproducir el paso 1 de CMake (`cmake -E cmake_autogen`).

Instala el mínimo imprescindible dentro del invitado (`pkg deb-add cmake
ninja-build g++-14`) sobre una imagen de trabajo, descarga el proyecto CMake/Qt6
del ecosistema, configura y lanza el paso que se colgaba, con el kernel ya
parcheado (Fase C).

Uso:
    python3 scripts/diag/diag_cmake_autogen.py [--img IMG] [--pasos N]
                                               [--timeout-configure S]

La imagen de trabajo vive fuera del workspace (por defecto /var/tmp) porque
`pkg deb-add` la modifica y las imágenes no se versionan.
"""
import argparse
import os
import sys
import threading
import time

RAIZ = os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
sys.path.insert(0, os.path.join(RAIZ, "scripts"))
sys.path.insert(0, os.path.join(RAIZ, "scripts", "diag"))

from headless_runner import PortixHeadlessRunner  # noqa: E402
from sonda_compilar_gui_linux import esperar_deb_add, limpiar_ruido  # noqa: E402

DIAG = os.path.dirname(os.path.abspath(__file__))
PKGS = os.path.join(RAIZ, "build", "packages")
FICHEROS = ["cmake-qt6/CMakeLists.txt", "cmake-qt6/main.cpp",
            "cmake-qt6/portix-toolchain.cmake", "cmake-qt6/studio_window.h",
            "cmake-qt6/studio_window.cpp"]


def resumen_pkg(texto):
    """Extrae de la salida de `pkg deb-add` cuántos paquetes se encolaron, cuántos
    se despacharon y cuáles fallaron. Sirve para no volver a esperar a ciegas."""
    import re as _re
    cola = len(_re.findall(r"^\[PKG\] (?:plan|encolad|dep)", texto, _re.M))
    ok = len(_re.findall(r"^\[DEB-T\]", texto, _re.M))
    fallos = _re.findall(r"\[DEB-FAIL\][^\n]*", texto)
    hechos = _re.findall(r"\[DEB\] ([^:\n]+): Size OK", texto)
    return {"cola": cola, "despachados": ok, "hechos": len(hechos), "fallos": fallos[:5]}


def run_espera(r, comando, timeout):
    idx = r.get_log_len()
    t0 = time.monotonic()
    r.send_command(comando)
    fin, _ = r.wait_for_pattern("[RUN] de vuelta en la consola", start_idx=idx, timeout=timeout)
    with r.log_lock:
        texto = limpiar_ruido(r.log[idx:])
    return fin, texto, time.monotonic() - t0


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--img", default="/var/tmp/portix_sdk.img")
    ap.add_argument("--timeout-configure", type=float, default=900.0)
    ap.add_argument("--timeout-autogen", type=float, default=600.0)
    ap.add_argument("--cache-local", action="store_true",
                    help="usa la cache de paquetes del anfitrion (GET /cache?u=): evita "
                         "bajar los .deb por slirp en cada pasada")
    ap.add_argument("--live", default="/home/user/diag_f3_live.log",
                    help="volcado periodico del serial, para seguir el progreso")
    ap.add_argument("--qt", action="store_true",
                    help="instala tambien qt6-base-dev (el CMakeLists lo necesita)")
    ap.add_argument("--solo-autogen", action="store_true",
                    help="la imagen ya trae el SDK: salta `pkg deb-add` y va al paso 1")
    ap.add_argument("--log", default="/home/user/diag_cmake_autogen.log")
    a = ap.parse_args()

    r = None
    try:
        r = PortixHeadlessRunner(a.img, verbose=False, silicon=True, conservar=True)
        r.start_http_server(port=8000)
        r.start_qemu()
        ok, _ = r.wait_for_pattern("init process PID=1 registered", timeout=120)
        print("boot PID1:", ok, flush=True)
        if not ok:
            return 2

        # Volcado periódico: el serial completo sólo se escribe al terminar, así
        # que sin esto no hay forma de seguir un `pkg deb-add` de 10 minutos.
        parar = threading.Event()

        def volcador():
            while not parar.wait(10):
                try:
                    with r.log_lock:
                        datos = r.log
                    with open(a.live, "w", encoding="utf-8", errors="replace") as fh:
                        fh.write(datos)
                except Exception:
                    pass

        threading.Thread(target=volcador, daemon=True).start()

        if a.cache_local:
            r.send_command("write /etc/pkg/cache-local http://10.0.2.2:8000/cache?u=")
            time.sleep(0.5)
            print("[INFO] cache de paquetes del anfitrion activada", flush=True)

        # 1. SDK mínimo: cmake, ninja y g++. Con --solo-autogen se da por hecho.
        if not a.solo_autogen and not esperar_deb_add(
                r, "run pkg deb-add cmake ninja-build g++-14",
                "cmake + ninja + g++-14", 2400.0):
            return 2
        if a.qt:
            idx_qt = r.get_log_len()
            if not esperar_deb_add(r, "run pkg deb-add qt6-base-dev qt6-base-dev-tools",
                                   "Qt6 base + tools", 2400.0):
                with r.log_lock:
                    print("[QT-DIAG]", resumen_pkg(r.log[idx_qt:]), flush=True)
                return 2
        fin, t, _ = run_espera(r, "run /bin/ls -l /usr/bin/cmake /usr/bin/ninja "
                                  "/usr/bin/x86_64-linux-gnu-g++-14", 60)
        print("[SDK]\n" + t[-800:], flush=True)

        # 2. Proyecto CMake/Qt6 del ecosistema.
        run_espera(r, "run /bin/mkdir -p /usr/src/linux-gui/cmake-qt6", 60)
        for f in FICHEROS:
            run_espera(r, f"run /bin/curl -o /usr/src/linux-gui/{f} http://10.0.2.2:8000/{os.path.basename(f)}", 60)

        # 3. Configurar.
        fin, t, dt = run_espera(
            r, "run /usr/bin/cmake -S /usr/src/linux-gui/cmake-qt6 "
               "-B /tmp/eco-build/qt6 -G Ninja "
               "-DCMAKE_TOOLCHAIN_FILE=/usr/src/linux-gui/cmake-qt6/portix-toolchain.cmake "
               "-DCMAKE_BUILD_TYPE=Release", a.timeout_configure)
        print(f"[CONFIGURE] fin={fin} dt={dt:.0f}s", flush=True)
        print(t[-2500:], flush=True)
        if not fin:
            print("[FAIL] la configuración de CMake no terminó", flush=True)

        # 4. El paso que se colgaba: listar comandos y ejecutarlos en orden.
        # Se ejecutan TAL CUAL (sin prefijo `run` ni comillas): la consola ya
        # ejecuta, y `sh -c '<linea>'` con `run` dentro daba "comando no
        # encontrado" y el diagnóstico se quedaba sin datos.
        run_espera(r, "run mkdir -p /tmp/cmds", 60)
        fin, t, dt = run_espera(
            r, "run /usr/bin/ninja -C /tmp/eco-build/qt6 -t commands > /tmp/cmds/lista.txt", 180)
        _, t, _ = run_espera(r, "run /bin/cat /tmp/cmds/lista.txt", 120)
        lineas = [l.strip() for l in t.splitlines()
                  if l.strip() and "ED_COMPLET" not in l and not l.startswith("[")
                  and not l.startswith("root@")]
        print(f"[NINJA-T-COMMANDS] fin={fin} lineas={len(lineas)}", flush=True)
        for i, l in enumerate(lineas[:4], 1):
            print(f"   {i}: {l[:180]}", flush=True)
        for i, comando in enumerate(lineas[:8], 1):
            print(f"[AUTOGEN {i}] ejecutando: {comando[:170]}", flush=True)
            fin, t, dt = run_espera(r, comando, a.timeout_autogen)
            print(f"[AUTOGEN {i}] fin={fin} dt={dt:.0f}s", flush=True)
            if not fin:
                print(f"[AUTOGEN-CUELGA] el paso {i} no terminó en {a.timeout_autogen:.0f}s", flush=True)
                break
            print(t[-1200:], flush=True)
            print(f"[AUTOGEN {i} OK]", flush=True)
    finally:
        try:
            parar.set()  # noqa: F821  (sólo existe si se llegó a arrancar QEMU)
        except Exception:
            pass
        try:
            if r is not None:
                with r.log_lock:
                    open(a.log, "w", encoding="utf-8", errors="replace").write(r.log)
                r.close()
        except Exception as e:
            print("no se pudo guardar el serial:", e, flush=True)


if __name__ == "__main__":
    main()
