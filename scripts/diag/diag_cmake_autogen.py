#!/usr/bin/env python3
"""Fase 3 del plan: reproducir el paso 1 de CMake (`cmake -E cmake_autogen`).

Todo ocurre en UNA sesión: instalar el SDK dentro del invitado, configurar el
proyecto CMake/Qt6 del ecosistema y ejecutar los comandos de Ninja en orden. Al
terminar se hace `sync` en el invitado para que sus escrituras queden en la
imagen (matar QEMU sin `sync` pierde los paquetes instalados).

Uso:
    python3 scripts/diag/diag_cmake_autogen.py --img /var/tmp/portix_sdk.img \
        --cache-local --qt

Progreso en vivo: `--live` (por defecto /home/user/diag_f3_live.log) se
reescribe cada 10 s con el serial completo.
"""
import argparse
import os
import re
import sys
import threading
import time

RAIZ = os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
sys.path.insert(0, os.path.join(RAIZ, "scripts"))

from headless_runner import PortixHeadlessRunner  # noqa: E402
from sonda_compilar_gui_linux import esperar_deb_add, limpiar_ruido  # noqa: E402

PKGS = os.path.join(RAIZ, "build", "packages")
FICHEROS_CMake = ["CMakeLists.txt", "main.cpp", "portix-toolchain.cmake",
                  "studio_window.h", "studio_window.cpp"]

# Proyecto mínimo con hilos: comprueba que CMake configura y construye sin
# depender de Qt6 (que son cientos de MB de paquetes).
MIN_PROYECTO = {
    "CMakeLists.txt": """cmake_minimum_required(VERSION 3.16)
project(mini C CXX)
set(CMAKE_CXX_STANDARD 17)
find_package(Threads REQUIRED)
add_executable(mini main.cpp)
target_link_libraries(mini PRIVATE Threads::Threads)
""",
    "main.cpp": """#include <cstdio>
#include <thread>
#include <mutex>
#include <condition_variable>
int main() {
    std::mutex m; std::condition_variable cv; bool listo = false;
    std::thread t([&] { std::lock_guard<std::mutex> g(m); listo = true; cv.notify_one(); });
    { std::unique_lock<std::mutex> l(m); cv.wait(l, [&] { return listo; }); }
    t.join();
    std::puts("[MINI] hilos y condvar OK");
    return 0;
}
""",
}

# Proyecto Qt6 mínimo: clases con Q_OBJECT + AUTOMOC. Es la misma cadena que
# ejecuta `cmake -E cmake_autogen` en el ecosistema (moc, incluir el .moc,
# recompilar) sin arrastrar QtWidgets.
MIN_QT = {
    "CMakeLists.txt": """cmake_minimum_required(VERSION 3.16)
project(miniqt CXX)
set(CMAKE_CXX_STANDARD 17)
set(CMAKE_AUTOMOC ON)
find_package(Qt6 COMPONENTS Core REQUIRED)
add_executable(miniqt main.cpp ventana.cpp ventana.h)
target_link_libraries(miniqt PRIVATE Qt6::Core)
""",
    "ventana.h": """#pragma once
#include <QObject>
class Ventana : public QObject {
    Q_OBJECT
public:
    explicit Ventana(QObject *padre = nullptr);
signals:
    void lista();
};
""",
    "ventana.cpp": """#include "ventana.h"
Ventana::Ventana(QObject *padre) : QObject(padre) { emit lista(); }
""",
    "main.cpp": """#include <QCoreApplication>
#include <cstdio>
#include "ventana.h"
int main(int argc, char **argv) {
    QCoreApplication app(argc, argv);
    Ventana v;
    std::puts("[MINIQT] objeto con Q_OBJECT creado y senal emitida");
    return 0;
}
""",
}


def lineas_error(texto, maximo=25):
    """Líneas que explican un fallo de CMake, sin el ruido del núcleo."""
    claves = ("CMake Error", "Could not find", "not found", "error:", "Error at",
              "incomplete", "No such file", "missing:", "Failed", "cannot find")
    salida = []
    for l in texto.splitlines():
        limpia = l.strip()
        if limpia and any(c in limpia for c in claves):
            salida.append(limpia[:200])
    return salida[-maximo:]


def codigo_proceso(texto, nombre):
    """Último código de salida observado en la serie, o None si no existe."""
    patron = r"PROC: exit PID=\d+ name='" + re.escape(nombre) + r"' code=(-?\d+)\b"
    hallados = re.findall(patron, texto)
    return int(hallados[-1]) if hallados else None


def conteo_salidas_ok(texto, nombre):
    """Cuántas veces el proceso `nombre` terminó con código 0 en el texto."""
    patron = r"PROC: exit PID=\d+ name='" + re.escape(nombre) + r"' code=0\b"
    return len(re.findall(patron, texto))


def evidencias_miniqt(texto):
    """Evidencias del build final de miniqt, sin falsos positivos.

    No confundir 'moc' en una ruta/error con el proceso moc real, y no dar por
    compilado/enlazado algo que sólo aparece en el configure: `texto` debe ser
    el segmento de la invocación final de Ninja.
    """
    moc_ok = codigo_proceso(texto, "/usr/lib/qt6/libexec/moc") == 0
    # Compilación explícita: líneas de Ninja -v para main.cpp y ventana.cpp, o
    # al menos tres invocaciones de /usr/bin/c++ con código 0 (main, ventana y
    # mocs_compilation). El enlace es la cuarta invocación de c++.
    compila_main = bool(re.search(r"/usr/bin/c\+\+[^\n]*main\.cpp", texto))
    compila_ventana = bool(re.search(r"/usr/bin/c\+\+[^\n]*ventana\.cpp", texto))
    cxx_ok = conteo_salidas_ok(texto, "/usr/bin/c++")
    compilacion_ok = (compila_main and compila_ventana) or cxx_ok >= 3
    # Enlace: comando con -o miniqt, o la cuarta invocación de c++ (el enlace).
    enlace_cmd = bool(re.search(r"(?m)^\s*\[\d+/\d+\][^\n]*\s-o\s+(?:\S*/)?miniqt(?:\s|$)", texto))
    enlace_ok = enlace_cmd or cxx_ok >= 4
    ninja_ok = codigo_proceso(texto, "/usr/bin/ninja") == 0
    return moc_ok, compilacion_ok, enlace_ok, ninja_ok


def resumen_pkg(texto):
    """Cuántos paquetes se encolaron, cuántos se despacharon y cuáles fallaron."""
    cola = len(re.findall(r"^\[PKG\] (?:plan|encolad)", texto, re.M))
    despachados = len(re.findall(r"^\[DEB-T\]", texto, re.M))
    fallos = re.findall(r"\[DEB-FAIL\][^\n]*", texto)
    hechos = len(re.findall(r"\[DEB\] ([^:\n]+): Size OK", texto))
    return {"cola": cola, "despachados": despachados, "hechos": hechos,
            "fallos": fallos[:5]}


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
    ap.add_argument("--qt", action="store_true", help="instala también Qt6 (proyecto real)")
    ap.add_argument("--cache-local", action="store_true",
                    help="caché de paquetes del anfitrión (GET /cache?u=)")
    ap.add_argument("--sin-mini", action="store_true", help="no construye el proyecto mínimo")
    ap.add_argument("--sin-descarga", action="store_true",
                    help="los ficheros de prueba ya están en la imagen (inyectados)")
    ap.add_argument("--sin-sdk", action="store_true",
                    help="la imagen ya trae el SDK inyectado: no instala nada (ruta rápida)")
    ap.add_argument("--mini-qt", action="store_true",
                    help="construye un proyecto Qt6 con Q_OBJECT: dispara AUTOMOC "
                         "(el paso 1 real) sin arrastrar QtWidgets")
    ap.add_argument("--solo-mini-qt", action="store_true",
                    help="termina tras mini-qt, con código 0 sólo si se ejecutan moc y el enlace")
    ap.add_argument("--pasos", type=int, default=6, help="comandos de Ninja a ejecutar")
    ap.add_argument("--ninja-jobs", type=int, default=0,
                    help="paralelismo de Ninja (0 = el que elija Ninja)")
    ap.add_argument("--timeout-sdk", type=float, default=3000.0)
    ap.add_argument("--timeout-qt", type=float, default=3600.0)
    ap.add_argument("--timeout-configure", type=float, default=900.0)
    ap.add_argument("--timeout-paso", type=float, default=600.0)
    ap.add_argument("--live", default="/home/user/diag_f3_live.log")
    ap.add_argument("--log", default="/home/user/diag_cmake_autogen.log")
    a = ap.parse_args()
    sufijo_j = f" -j{a.ninja_jobs}" if a.ninja_jobs > 0 else ""
    if a.solo_mini_qt and not a.mini_qt:
        ap.error("--solo-mini-qt requiere --mini-qt")

    r = None
    parar = threading.Event()
    # [HITO2] Cierre ordenado a petición: `kill -USR1 <pid>` termina QEMU con
    # `close()` (nunca a la fuerza) y conserva la imagen de trabajo, de modo que
    # una pasada interrumpida no deja la imagen incoherente.
    import signal

    def _pedir_cierre(*_):
        print("[CIERRE] petición recibida: cerrando QEMU de forma ordenada", flush=True)
        parar.set()
        try:
            if r is not None:
                r.close()
        finally:
            raise SystemExit(0)

    signal.signal(signal.SIGUSR1, _pedir_cierre)
    try:
        r = PortixHeadlessRunner(a.img, verbose=False, silicon=True, conservar=True)
        r.start_http_server(port=8000)
        r.start_qemu()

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

        ok, _ = r.wait_for_pattern("init process PID=1 registered", timeout=120)
        print("boot PID1:", ok, flush=True)
        if not ok:
            return 2
        # OJO: el `mkdir` de Portix no entiende `-p` (creaba un directorio
        # llamado "-p"), así que se crea cada ruta por separado y sin opciones.
        for d in ("/usr/src", "/usr/src/linux-gui", "/usr/src/linux-gui/cmake-qt6",
                  "/root/mini", "/root/miniqt", "/root/cmds"):
            run_espera(r, f"run mkdir {d}", 60)
        if a.cache_local:
            r.send_command("write /etc/pkg/cache-local http://10.0.2.2:8000/cache?u=")
            time.sleep(0.5)
            print("[INFO] caché de paquetes del anfitrión activada", flush=True)

        # ── 1. SDK mínimo ────────────────────────────────────────────────
        t0 = time.monotonic()
        if a.sin_sdk:
            # La imagen trae el SDK inyectado en la ext2 (scripts/diag/inyectar_sdk.py):
            # no se descarga nada y la pasada baja de ~25 min a ~2 min.
            _, t, _ = run_espera(r, "run /usr/bin/cmake --version", 120)
            print(f"[SDK] inyectado, cmake responde: {'version' in t.lower()}", flush=True)
        else:
            idx = r.get_log_len()
            if not esperar_deb_add(r, "run pkg deb-add cmake ninja-build g++-14",
                                   "cmake + ninja + g++-14", a.timeout_sdk):
                with r.log_lock:
                    print("[SDK-DIAG]", resumen_pkg(r.log[idx:]), flush=True)
                return 2
        print(f"[SDK] listo en {time.monotonic() - t0:.0f}s", flush=True)

        # ── 2. Proyecto mínimo con hilos (independiente de Qt6) ──────────
        if not a.sin_mini:
            for nombre, contenido in MIN_PROYECTO.items():
                ruta = os.path.join(PKGS, nombre)
                with open(ruta, "w", encoding="utf-8") as fh:
                    fh.write(contenido)
                run_espera(r, f"run curl -o /root/mini/{nombre} http://10.0.2.2:8000/{nombre}", 60)
            fin, t, dt = run_espera(
                r, "run /usr/bin/cmake -S /root/mini -B /root/mini/build -G Ninja "
                   "-DCMAKE_BUILD_TYPE=Release", a.timeout_configure)
            print(f"[MINI-CONFIGURE] fin={fin} dt={dt:.0f}s", flush=True)
            print(t[-600:], flush=True)
            fin, t, dt = run_espera(r, "run /usr/bin/ninja -C /root/mini/build" + sufijo_j, a.timeout_paso)
            print(f"[MINI-BUILD] fin={fin} dt={dt:.0f}s", flush=True)
            print(t[-800:], flush=True)
            fin, t, dt = run_espera(r, "run /root/mini/build/mini", 120)
            print(f"[MINI-RUN] fin={fin} dt={dt:.0f}s", flush=True)
            print(t[-400:], flush=True)
            print("[MINI-OK]" if "hilos y condvar OK" in t else "[MINI-FALLO]", flush=True)

        # ── 2a. Qt6 (sólo si se pide): imprescindible ANTES del proyecto Qt6 ──
        if a.qt and not a.sin_sdk:
            idx = r.get_log_len()
            t0 = time.monotonic()
            if not esperar_deb_add(r, "run pkg deb-add qt6-base-dev qt6-base-dev-tools",
                                   "Qt6 base + tools", a.timeout_qt):
                with r.log_lock:
                    print("[QT-DIAG]", resumen_pkg(r.log[idx:]), flush=True)
                return 2
            print(f"[QT] listo en {time.monotonic() - t0:.0f}s", flush=True)

        # ── 2b. Proyecto Qt6 mínimo: AUTOMOC de verdad (ya con Qt6 dentro) ──────────────────
        if a.mini_qt:
            for nombre, contenido in ([] if a.sin_descarga else MIN_QT.items()):
                with open(os.path.join(PKGS, nombre), "w", encoding="utf-8") as fh:
                    fh.write(contenido)
                run_espera(r, f"run curl -o /root/miniqt/{nombre} "
                              f"http://10.0.2.2:8000/{nombre}", 60)
            t0 = time.monotonic()
            fin, t_config, dt = run_espera(
                r, "run /usr/bin/cmake -S /root/miniqt -B /root/miniqt/build -G Ninja "
                   "-DCMAKE_BUILD_TYPE=Release -DCMAKE_AUTOGEN_VERBOSE=ON "
                   "-DCMAKE_PREFIX_PATH=/usr/lib/x86_64-linux-gnu/cmake", a.timeout_configure)
            codigo_config = codigo_proceso(t_config, "/usr/bin/cmake")
            config_ok = fin and codigo_config == 0
            print(f"[MINIQT-CONFIGURE] fin={fin} codigo={codigo_config} dt={dt:.0f}s", flush=True)
            for l in lineas_error(t_config):
                print("   !", l, flush=True)
            if not config_ok:
                print("[MINIQT-AUTOMOC-FALLO] configure no comprobado", flush=True)
                return 1
            fin, t_build, dt = run_espera(r, "run /usr/bin/ninja -C /root/miniqt/build"
                                       + sufijo_j + " -v", a.timeout_paso)
            print(f"[MINIQT-BUILD] fin={fin} dt={dt:.0f}s", flush=True)
            for l in t_build.splitlines():
                if any(k in l for k in ("moc", "Linking", "Building", "FAILED", "error", "-o miniqt")):
                    print("   >", l.strip()[:300], flush=True)
            moc_build, compilacion_ok, enlace_ok, ninja_ok = evidencias_miniqt(t_build)
            # CMake ejecuta moc también en el generate del configure; se acepta
            # en cualquiera de las dos fases, pero se registra dónde apareció.
            moc_config = codigo_proceso(t_config, "/usr/lib/qt6/libexec/moc") == 0
            moc_ok = moc_build or moc_config
            # cmake_autogen (AUTOMOC) corre como hijo de Ninja en el build final.
            autogen_ok = codigo_proceso(t_build, "/usr/bin/cmake") == 0
            # Ejecutar el binario: sin el código generado por moc el enlace
            # fallaría (metaobjeto indefinido), así que si corre y emite la
            # señal, moc+compilación+enlace funcionaron en esta invocación.
            binario_ok = False
            codigo_run = None
            if fin:
                fin_run, t_run, dt_run = run_espera(
                    r, "run /root/miniqt/build/miniqt -platform offscreen", 120)
                codigo_run = codigo_proceso(t_run, "/root/miniqt/build/miniqt")
                binario_ok = (fin_run and codigo_run == 0
                              and "objeto con Q_OBJECT creado" in t_run)
                print(f"[MINIQT-RUN] fin={fin_run} codigo={codigo_run} dt={dt_run:.0f}s", flush=True)
                for l in t_run.splitlines():
                    if "MINIQT" in l or "objeto" in l:
                        print("   >", l.strip()[:300], flush=True)
            enlace_ok = enlace_ok or binario_ok
            miniqt_ok = (fin and ninja_ok and compilacion_ok and enlace_ok
                         and moc_ok and binario_ok)
            print(f"[MINIQT] moc_build={moc_build} moc_config={moc_config} "
                  f"autogen={autogen_ok} compilacion={compilacion_ok} "
                  f"enlace={enlace_ok} ninja_rc0={ninja_ok} binario={binario_ok}", flush=True)
            print("[MINIQT-AUTOMOC-OK]" if miniqt_ok else "[MINIQT-AUTOMOC-FALLO]", flush=True)
            print(f"[MINIQT] total {time.monotonic() - t0:.0f}s", flush=True)
            if a.solo_mini_qt:
                # No enviar órdenes por consola si Ninja sigue ejecutándose.
                if fin:
                    run_espera(r, "run sync", 120)
                return 0 if miniqt_ok else 1

        # ── 4. Proyecto CMake/Qt6 del ecosistema ────────────────────────
        for f in FICHEROS_CMake:
            run_espera(r, f"run curl -o /usr/src/linux-gui/cmake-qt6/{f} "
                          f"http://10.0.2.2:8000/{f}", 60)
        fin, t, dt = run_espera(
            r, "run /usr/bin/cmake -S /usr/src/linux-gui/cmake-qt6 -B /tmp/eco-build/qt6 "
               "-G Ninja -DCMAKE_TOOLCHAIN_FILE=/usr/src/linux-gui/cmake-qt6/portix-toolchain.cmake "
               "-DCMAKE_BUILD_TYPE=Release", a.timeout_configure)
        print(f"[CONFIGURE] fin={fin} dt={dt:.0f}s", flush=True)
        print(t[-1500:], flush=True)

        # ── 5. El paso 1 real: `ninja` construye el proyecto ─────────────
        # La consola del invitado no interpreta redirecciones (`>` acaba como
        # objetivo de ninja), así que no se puede capturar `-t commands` a
        # fichero: se lanza `ninja -v` y se lee el orden real de construcción.
        t0 = time.monotonic()
        fin, t, dt = run_espera(r, "run /usr/bin/ninja -C /tmp/eco-build/qt6" + sufijo_j + " -v",
                                a.timeout_paso)
        print(f"[BUILD] fin={fin} dt={dt:.0f}s", flush=True)
        for l in t.splitlines():
            s2 = l.strip()
            if any(k in s2 for k in ("moc", "Linking", "Building", "FAILED", "error",
                                     "ninja: build stopped", "Automatic MOC")):
                print("   >", s2[:200], flush=True)
        hubo_moc = " moc " in t or "moc " in t or "_autogen" in t
        hubo_link = "Linking CXX executable" in t
        print(f"[BUILD] moc={hubo_moc} enlazado={hubo_link}", flush=True)
        print("[BUILD-AUTOGEN-OK]" if (fin and hubo_moc and hubo_link)
              else "[BUILD-AUTOGEN-FALLO]", flush=True)

        # ── 6. Dejar el disco coherente para poder reutilizar la imagen ──
        run_espera(r, "run sync", 120)
        print("[SYNC] hecho", flush=True)
    finally:
        parar.set()
        try:
            if r is not None:
                with r.log_lock:
                    open(a.log, "w", encoding="utf-8", errors="replace").write(r.log)
                r.close()
        except Exception as e:
            print("no se pudo guardar el serial:", e, flush=True)


if __name__ == "__main__":
    sys.exit(main())
