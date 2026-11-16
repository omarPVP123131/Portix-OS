#!/usr/bin/env python3
"""T-006: gtk4-widget-factory Debian sobre el wl_shm real de portix-wm.

El ELF oficial no se modifica. GDK usa Wayland y GSK usa Cairo; Ctrl+D debe
cambiar el frame y Ctrl+Q debe cerrar la aplicación con status 0.
RC 2 = fallo del invitado; RC 1 = arnés/preparación.
"""
import argparse
import hashlib
import os
from pathlib import Path
import re
import sys
import time

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from headless_runner import PortixHeadlessRunner  # noqa: E402
from rutas_imagenes import dentro_de_dist  # noqa: E402
from sonda_t006_wayland import hmp, mouse_move_to  # noqa: E402

ROOT = Path(__file__).resolve().parents[1]
CLIENTE = ROOT / "build/packages/gtk4-widget-factory"
WM_BIN = ROOT / "build/packages/portix-wm"
PASO_WM = "[T006-WM-PASS] frame wl_shm real compuesto en ventana de portix-wm"
CLIENTE_SHA = "d51e5277f591cf3f5d903e3fc613d6192d9ed335aecea895e91f1bffe1daa62e"


def sha256(path: Path) -> str:
    return hashlib.sha256(path.read_bytes()).hexdigest()


def captura(r, destino: Path) -> bool:
    destino.parent.mkdir(parents=True, exist_ok=True)
    respuesta = r.qmp("screendump", {"filename": str(destino.resolve()), "format": "png"})
    ok = destino.is_file() and destino.stat().st_size > 0
    print(f"[INFO] screendump={respuesta!r} archivo={destino} ok={ok}", flush=True)
    return ok


def hashes_frames(texto: str) -> set[str]:
    return set(re.findall(r"\[T006-FRAME\][^\n]*hash=(\d+) no_uniforme=true", texto))


def esperar_primer_frame(r, idx: int, timeout: int = 180) -> bool:
    plazo = time.monotonic() + timeout
    fallos = ("[R3-EXC]", "[EXCEPTION] #GP", "[T006-CLIENT]",
              "[T006-DISCONNECT]", "[T006-FAIL]", "[T006-WM-FAIL]")
    while time.monotonic() < plazo:
        with r.log_lock:
            texto = r.log[idx:]
        if PASO_WM in texto:
            return True
        if any(marca in texto for marca in fallos):
            print("[FAIL] el cliente terminó o falló antes del primer frame", flush=True)
            return False
        time.sleep(0.25)
    return False


def instalar_gtk4(r) -> bool:
    """Espera éxito o error del pkg; un DEB-FAIL no debe consumir el timeout."""
    idx = r.get_log_len()
    r.send_command("run pkg deb-add gtk-4-examples fonts-cantarell librsvg2-common gsettings-desktop-schemas libglib2.0-bin")
    plazo = time.monotonic() + 1200
    while time.monotonic() < plazo:
        with r.log_lock:
            texto = r.log[idx:]
        if "[DEB-OK] instalados:" in texto or "[DEB-OK] nada que instalar" in texto:
            print("[PASS] T-006: GTK4 y cierre Debian oficial instalados", flush=True)
            return True
        if "[DEB-FAIL]" in texto:
            lineas = [l for l in texto.splitlines() if "[DEB" in l]
            print("[FAIL] instalación GTK4: " + " | ".join(lineas[-4:]), flush=True)
            return False
        time.sleep(0.5)
    with r.log_lock:
        texto = r.log[idx:]
    print("[FAIL] timeout instalando GTK4\n" + texto[-5000:], flush=True)
    return False


def compilar_schemas(r) -> bool:
    idx = r.get_log_len()
    r.send_command("run /usr/bin/glib-compile-schemas /usr/share/glib-2.0/schemas")
    ok, _ = r.wait_for_pattern("[RUN] de vuelta en la consola", start_idx=idx, timeout=90)
    with r.log_lock:
        texto = r.log[idx:]
    exit0 = re.search(r"PROC: exit PID=\d+ name='/usr/bin/glib-compile-schemas' code=0", texto)
    if ok and exit0:
        print("[PASS] T-006: glib-compile-schemas status 0", flush=True)
        return True
    print("[FAIL] glib-compile-schemas no devolvió status 0\n" + texto[-2500:], flush=True)
    return False


def main() -> int:
    ap = argparse.ArgumentParser()
    ap.add_argument("--img", type=Path, default=ROOT / "build/dist/portix.img")
    ap.add_argument("--reuse", action="store_true", help="reutiliza una imagen ya preparada")
    ap.add_argument("--refresh-packages", action="store_true", help="comprueba de nuevo los paquetes incluso con --reuse")
    ap.add_argument("--update-wm", action="store_true")
    ap.add_argument("--preserve", type=Path)
    ap.add_argument("--serial", type=Path)
    ap.add_argument("--screenshot", type=Path)
    args = ap.parse_args()

    imagen = args.img.resolve()
    if not dentro_de_dist(imagen) or not imagen.is_file():
        print("[FAIL] imagen fuera de build/dist o inexistente", flush=True)
        return 1
    if not CLIENTE.is_file() or sha256(CLIENTE) != CLIENTE_SHA:
        print("[FAIL] cliente GTK4 ausente o con hash distinto; ejecute preparar_t006_gtk4.sh", flush=True)
        return 1
    if args.update_wm and not WM_BIN.is_file():
        print("[FAIL] falta build/packages/portix-wm", flush=True)
        return 1
    if args.preserve:
        destino = args.preserve.resolve()
        if not dentro_de_dist(destino) or destino.exists():
            print("[FAIL] --preserve debe ser una ruta nueva dentro de build/dist", flush=True)
            return 1
        os.environ["PORTIX_CONSERVAR_IMG"] = str(destino)
    else:
        os.environ.pop("PORTIX_CONSERVAR_IMG", None)

    print(f"[INFO] gtk4-widget-factory sha256={CLIENTE_SHA}", flush=True)
    r = None
    rc = 1
    idx = 0
    try:
        r = PortixHeadlessRunner(str(imagen), verbose=False, silicon=True, conservar=True)
        r.start_http_server(port=8000)
        r.start_qemu()
        ok, _ = r.wait_for_pattern("init process PID=1 registered", timeout=90)
        if not ok:
            print("[FAIL] no arrancó init", flush=True)
            return 1
        if not args.reuse or args.refresh_packages:
            if not instalar_gtk4(r):
                print("[FAIL] no se instaló GTK4", flush=True)
                return 2
        if not args.reuse:
            size = CLIENTE.stat().st_size
            if not r.execute_and_verify(
                    "run curl -o /usr/local/gtk4-widget-factory "
                    "http://10.0.2.2:8000/gtk4-widget-factory",
                    f"guardado exitosamente en '/usr/local/gtk4-widget-factory' ({size} bytes)",
                    "T-006: ejecutable GTK4 oficial sin modificar", timeout=120):
                return 2
        if args.update_wm:
            size = WM_BIN.stat().st_size
            if not r.execute_and_verify(
                    "run curl -o /bin/portix-wm http://10.0.2.2:8000/portix-wm",
                    f"guardado exitosamente en '/bin/portix-wm' ({size} bytes)",
                    "T-006: actualización explícita de portix-wm", timeout=90):
                return 2
        if not compilar_schemas(r):
            print("[FAIL] no se generó el caché GSettings", flush=True)
            return 2

        mouse_move_to(r, 0, 0)
        idx = r.get_log_len()
        inicio = time.monotonic()
        r.send_command("run portix-wm --wayland-gtk4")
        fin = esperar_primer_frame(r, idx)
        print(f"[TIMING] gtk4_primer_frame={fin} segundos={time.monotonic() - inicio:.3f}", flush=True)
        if not fin:
            print("[FAIL] GTK4 no compuso un frame wl_shm", flush=True)
            return 2
        time.sleep(3)
        with r.log_lock:
            antes = r.log[idx:]
        vivo = "[T006-DISCONNECT]" not in antes and "[T006-CLIENT]" not in antes
        hashes_antes = hashes_frames(antes)
        captura_ok = True
        if args.screenshot:
            captura_ok = captura(r, args.screenshot)

        # El atajo está declarado por el propio Widget Factory: Ctrl+D = tema oscuro.
        idx_oscuro = r.get_log_len()
        print("[INFO] Ctrl+D PS/2: cambio de tema GTK4", flush=True)
        hmp(r, "sendkey ctrl-d")
        tecla_oscura, _ = r.wait_for_pattern(
            "[T006-KEY] ascii=4 key=32 modificadores=4", start_idx=idx_oscuro, timeout=30)
        time.sleep(4)
        with r.log_lock:
            despues_oscuro = r.log[idx_oscuro:]
        hashes_nuevos = hashes_frames(despues_oscuro)
        cambio = re.search(
            r"\[T006-INPUT-FRAME\] tecla=1 frame=(\d+) hash=(\d+) hash_anterior=(\d+) no_uniforme=true",
            despues_oscuro)
        frame_oscuro = bool(cambio and cambio.group(2) != cambio.group(3))
        print(f"[INFO] gtk4_tecla_oscura={tecla_oscura} frame_distinto={frame_oscuro} "
              f"hashes_antes={sorted(hashes_antes)} hashes_nuevos={sorted(hashes_nuevos)} "
              f"commit_post_tecla={cambio.group(0) if cambio else None}", flush=True)
        if args.screenshot:
            destino = args.screenshot.with_name(args.screenshot.stem + "-dark" + args.screenshot.suffix)
            captura_ok = captura(r, destino) and captura_ok

        # El mismo binario declara Ctrl+Q = Quit. Debe salir sin stop_child/SIGINT.
        print("[INFO] Ctrl+Q PS/2: salida natural GTK4", flush=True)
        hmp(r, "sendkey ctrl-q")
        desconectado, _ = r.wait_for_pattern("[T006-DISCONNECT]", start_idx=idx_oscuro, timeout=45)
        r.send_raw("\t")
        r.send_raw("q")
        entrada_ok, _ = r.wait_for_pattern(
            "[T006-INPUT] teclas_enviadas=2 botones_enviados=0", start_idx=idx, timeout=30)
        cliente_ok, _ = r.wait_for_pattern("[T006-CLIENT]", start_idx=idx, timeout=20)
        prompt, _ = r.wait_for_pattern("root@portix:", start_idx=idx, timeout=20)

        with r.log_lock:
            texto = r.log[idx:]
        for linea in texto.splitlines():
            if ("T006" in linea or "GSK" in linea or "renderer" in linea.lower()
                    or "gtk" in linea.lower() or "ABI" in linea):
                print(linea, flush=True)
        requisitos = {
            "frame wl_shm compuesto": fin,
            "app_id GTK4 oficial": ("app_id=gtk4-widget-factory" in texto
                                    or "app_id=org.gtk.WidgetFactory4" in texto),
            "frame no uniforme": bool(hashes_antes),
            "cliente vivo antes de interactuar": vivo,
            "Ctrl+D evdev y Control": tecla_oscura,
            "frame distinto tras Ctrl+D": frame_oscuro,
            "Ctrl+Q evdev y Control": "[T006-KEY] ascii=17 key=16 modificadores=4" in texto,
            "desconexión natural": desconectado,
            "dos teclas y ningún botón": entrada_ok,
            "cliente status=0": (cliente_ok and
                re.search(r"\[T006-CLIENT\] pid=\d+ status=0", texto) is not None),
            "sin cierre forzado": "terminado_forzado" not in texto,
            "prompt": prompt,
            "sin fallo WM": "[T006-WM-FAIL]" not in texto,
            "sin #GP Ring 3": ("[EXCEPTION] #GP" not in texto and
                "[R3-EXC] general_protection" not in texto),
            "sin syscall Linux ausente": "[ABI] syscall Linux sin traduccion" not in texto,
            "capturas QMP": captura_ok,
        }
        malos = [nombre for nombre, ok in requisitos.items() if not ok]
        if malos:
            print("[FAIL] corte GTK4 incompleto: " + ", ".join(malos), flush=True)
            print("--- últimos 8000 bytes serie ---\n" + texto[-8000:], flush=True)
            rc = 2
        else:
            print("[PASS] T-006 GTK4: Widget Factory compuso wl_shm, Ctrl+D cambió el frame y Ctrl+Q cerró con status 0", flush=True)
            rc = 0
        return rc
    finally:
        if r is not None:
            if args.serial:
                args.serial.parent.mkdir(parents=True, exist_ok=True)
                with r.log_lock:
                    args.serial.write_text(r.log[idx:] if idx else r.log, encoding="utf-8")
            r.close()


if __name__ == "__main__":
    sys.exit(main())
