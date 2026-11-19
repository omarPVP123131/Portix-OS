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

        # 1. SDK mínimo: cmake, ninja y g++.
        if not esperar_deb_add(r, "run pkg deb-add cmake ninja-build g++-14",
                               "cmake + ninja + g++-14", 2400.0):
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

        # 4. El paso que se colgaba: listar comandos y ejecutar el 1.
        fin, t, dt = run_espera(r, "run /usr/bin/ninja -C /tmp/eco-build/qt6 -t commands", 180)
        lineas = [l for l in t.splitlines() if l.strip() and not l.startswith("[")]
        print(f"[NINJA-T-COMMANDS] fin={fin} lineas={len(lineas)}", flush=True)
        for l in lineas[:4]:
            print("   " + l[:200], flush=True)
        if lineas:
            primero = lineas[0].strip()
            print(f"[AUTOGEN] ejecutando: {primero[:200]}", flush=True)
            fin, t, dt = run_espera(r, "run /bin/sh -c '" + primero.replace("'", "'\\''") + "'",
                                    a.timeout_autogen)
            print(f"[AUTOGEN] fin={fin} dt={dt:.0f}s", flush=True)
            print(t[-2500:], flush=True)
            print("[AUTOGEN-OK]" if fin else "[AUTOGEN-CUELGA] el paso 1 no terminó", flush=True)
    finally:
        try:
            if r is not None:
                with r.log_lock:
                    open(a.log, "w", encoding="utf-8", errors="replace").write(r.log)
                r.close()
        except Exception as e:
            print("no se pudo guardar el serial:", e, flush=True)


if __name__ == "__main__":
    main()
