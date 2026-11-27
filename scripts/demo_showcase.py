#!/usr/bin/env python3
"""Demostracion en vivo de Portix OS.

Arranca el sistema en QEMU sobre una copia privada de la imagen SDK y ejecuta
una secuencia de capacidades reales (gestor de paquetes, gcc, TinyCC, GNU bash
de Debian sin modificar, Java, red) capturando la transcripcion y capturas de
pantalla. La evidencia generada alimenta la documentacion del proyecto.

Uso:
    python3 scripts/demo_showcase.py
"""
import os
import shutil
import sys
import time
from pathlib import Path

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from headless_runner import PortixHeadlessRunner  # noqa: E402
from sonda_compilar_gui_linux import capturar_png  # noqa: E402
from sonda_ecosistema_gui_linux import _ejecutar_sincronizado  # noqa: E402

ROOT = Path(__file__).resolve().parents[1]
PKGS = ROOT / "build" / "packages"
EVID = ROOT / "docs" / "evidencias" / "demo"

# (etiqueta, comando, timeout_s)
PASOS = [
    ("Identidad del sistema",
     "run uname -a", 30),
    ("Shell del sistema (busybox ash)",
     "run /bin/busybox sh -c 'echo shell-del-sistema-ok; pwd'", 30),
    ("Gestor de paquetes: identidad",
     "run pkg version", 30),
    ("Gestor de paquetes: indice por TLS 1.3",
     "run pkg update", 90),
    ("Instalar compilador gcc (pkg install)",
     "run pkg install gcc-toolchain", 400),
    ("gcc: version",
     "run gcc --version", 30),
    ("Instalar TinyCC (pkg install)",
     "run pkg install tcc", 180),
    ("Instalar musl: cargador ld-musl de Alpine",
     "run pkg install musl", 240),
    ("Instalar musl-dev: cabeceras, crt y libc de Alpine",
     "run pkg install musl-dev", 420),
    ("Instalar GNU bash 5.2 de Debian sin modificar (pkg deb-add)",
     "run pkg deb-add bash coreutils grep sed findutils diffutils", 500),
    ("GNU bash: version",
     "run bash --version", 30),
    ("GNU bash: guion de demostracion",
     "run curl -o /tmp/bash_demo.sh http://10.0.2.2:8000/demo/bash_demo.sh", 60),
    ("GNU bash: ejecucion del guion",
     "run /bin/bash /tmp/bash_demo.sh", 90),
    ("gcc: descargar y compilar un programa C",
     "run curl -o /tmp/build_c.sh http://10.0.2.2:8000/demo/build_c.sh", 60),
    ("gcc: el programa C corre en el sistema",
     "run /bin/busybox sh /tmp/build_c.sh", 120),
    ("TinyCC: descargar y compilar un programa C",
     "run curl -o /tmp/build_tcc.sh http://10.0.2.2:8000/demo/build_tcc.sh", 60),
    ("TinyCC: el programa C corre en el sistema",
     "run /bin/busybox sh /tmp/build_tcc.sh", 120),
    ("Java: version de la maquina virtual",
     "run java -version", 30),
    ("Java: descargar una clase",
     "run curl -o /usr/local/T010Java.class http://10.0.2.2:8000/T010Java.class", 60),
    ("Java: la clase se ejecuta",
     "run java -cp /usr/local T010Java", 60),
    ("Gestor de paquetes: paquetes instalados",
     "run pkg list", 30),
    ("Red: ping al anfitrion",
     "run /bin/busybox ping -c 3 10.0.2.2", 60),
    ("Red: descarga con curl",
     "run curl -o /tmp/descarga.txt http://10.0.2.2:8000/demo/hola_mundo.txt", 60),
    ("Red: verificacion de la descarga",
     "run /bin/busybox wc -c /tmp/descarga.txt", 30),
]


def preparar() -> None:
    d = PKGS / "demo"
    d.mkdir(parents=True, exist_ok=True)
    (d / "bash_demo.sh").write_text(
        "#!/bin/bash\n"
        'echo "== GNU bash dentro de Portix OS =="\n'
        'echo "bash: $BASH_VERSION"\n'
        "declare -A mapa=( [compilador]=gcc [vm]=java [paquetes]=pkg [red]=ping )\n"
        'for k in "${!mapa[@]}"; do echo "  $k -> ${mapa[$k]}"; done\n'
        "suma=0; for i in {1..10}; do ((suma+=i)); done\n"
        'echo "suma 1..10 = $suma"\n'
        "resultado=$((6*7))\n"
        'echo "aritmetica de shell: 6*7 = $resultado"\n'
        'echo "fecha del sistema: $(date)"\n')
    (d / "build_c.sh").write_text(
        "#!/bin/sh\nset -e\ncd /tmp\n"
        "cat > hola.c <<'SRC'\n"
        "#include <stdio.h>\n"
        "int main(void) {\n"
        '    printf("C nativo compilado en Portix: %d\\n", 6 * 7);\n'
        "    return 0;\n}\nSRC\n"
        "gcc -O2 -o hola hola.c\n./hola\n")
    (d / "build_tcc.sh").write_text(
        "#!/bin/sh\nset -e\ncd /tmp\n"
        "cat > t.c <<'SRC'\n"
        "#include <stdio.h>\n"
        "int main(void) {\n"
        '    puts("TinyCC compila y ejecuta aqui mismo");\n'
        "    return 0;\n}\nSRC\n"
        "/usr/bin/tcc -run t.c\n")
    (d / "hola_mundo.txt").write_text(
        "Hola desde el servidor del anfitrion.\n"
        "Este fichero se descarga con curl dentro del sistema.\n")
    shutil.copy(ROOT / "scripts" / "sondas" / "T010Java.class",
                PKGS / "T010Java.class")


def main() -> int:
    preparar()
    EVID.mkdir(parents=True, exist_ok=True)
    img = ROOT / "build" / "dist" / "eco_work_v12.img"
    if not img.is_file():
        print(f"no existe la imagen: {img}")
        return 1
    r = PortixHeadlessRunner(str(img), is_iso=False, verbose=True,
                             silicon=False, conservar=True)
    r.start_http_server(8000)
    try:
        r.start_https_server(8443)
    except Exception as e:
        print(f"[AVISO] https no disponible: {e}")
    print("[*] arrancando Portix OS ...", flush=True)
    r.start_qemu()
    ok, _ = r.wait_for_pattern("init process PID=1 registered", timeout=150)
    print(f"[{'OK' if ok else 'FALLO'}] init registrado", flush=True)
    r.wait_for_pattern("[RUN] de vuelta en la consola", timeout=150)
    time.sleep(4)
    capturar_png(r, EVID / "demo-escritorio.png")

    transcripcion = []
    for etiqueta, comando, to in PASOS:
        t0 = time.monotonic()
        fin, texto = _ejecutar_sincronizado(r, comando, to)
        dt = time.monotonic() - t0
        if not fin:
            estado = "SIN-SALIDA"
        elif ("Error:" in texto) or ("not found" in texto) or ("FALLO" in texto):
            estado = "ERROR"
        else:
            estado = "OK"
        print(f"[{estado}] {etiqueta} ({dt:.0f} s)", flush=True)
        transcripcion.append((etiqueta, comando, estado, dt, texto))
        if etiqueta.startswith("Identidad") and estado != "OK":
            print("[FALLO CRITICO] el sistema no responde; abortando", flush=True)
            break
    capturar_png(r, EVID / "demo-terminal.png")

    with open(EVID / "DEMO_TRANSCRIPT.md", "w", encoding="utf-8") as f:
        f.write("# Transcripcion de la demostracion en vivo\n\n")
        f.write("Generada por `scripts/demo_showcase.py` sobre QEMU "
                "(imagen SDK, copia privada). Salida del sistema sin editar: "
                "cada bloque es la transcripcion literal de la consola.\n\n")
        for etiqueta, comando, estado, dt, texto in transcripcion:
            f.write(f"## {etiqueta}\n\n")
            f.write(f"- Comando: `{comando}`\n")
            f.write(f"- Resultado: {estado} ({dt:.0f} s)\n\n")
            f.write("```\n")
            f.write(texto.strip() + "\n")
            f.write("```\n\n")
    print(f"[OK] transcripcion y capturas en {EVID}", flush=True)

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
