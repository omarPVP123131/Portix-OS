#!/usr/bin/env python3
"""Sonda estricta de kmscube: lanzamiento con un solo Enter (CR).

El cliente y las condiciones de salida son idénticos a la sonda histórica;
la captura es más estricta: se hace con el proceso vivo. El runner
general envía CRLF; al despachar la consola con CR, el LF adicional queda
como entrada real del programa y kmscube lo interpreta como interrupción.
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
from sonda_t006_drm import leer_png  # noqa: E402

ROOT = Path(__file__).resolve().parents[1]
CLIENT = ROOT / "build/packages/kmscube"
CLIENT_SHA = "62fefff785138c95d54affbfeca03feb7eb9682e2ad98046d41e38c8473e15df"
MARKER = "[DRM] PAGE_FLIP copia software completada"


def lider_vivo_tras_copia(text: str):
    """PID sólo si la primera copia es del intervalo de un cliente aún vivo."""
    match = re.search(r"PROC: create PID=(\d+) name='/usr/bin/kmscube'", text)
    copy_at = text.find(MARKER)
    if not match or copy_at < match.end() or "[RUN] de vuelta en la consola" in text:
        return None
    leader = match.group(1)
    if re.search(r"PROC: exit PID=" + leader + r" name='/usr/bin/kmscube'", text):
        return None
    return leader


def cierre_aceptable(text: str, leader: str) -> bool:
    return (bool(re.search(r"PROC: exit PID=" + re.escape(leader) +
                           r" name='/usr/bin/kmscube' code=0(?:\s|$)", text))
            and "Rendered 1 frames" in text and "user interrupted!" not in text
            and "[RUN] de vuelta en la consola" in text)


def conservacion_fallida(r, destino: Path) -> bool:
    return (not destino.is_file() or
            r.results.get("T-030: imagen conservada correctamente") is False)


def sha256(path: Path) -> str:
    h = hashlib.sha256()
    with path.open("rb") as f:
        for block in iter(lambda: f.read(1 << 20), b""):
            h.update(block)
    return h.hexdigest()


def instalar(r) -> bool:
    idx = r.get_log_len()
    # libgl1-mesa-dri se pide explícitamente: el objetivo incluye el
    # rasterizador Mesa real, no sólo las bibliotecas de dispatcheo GLVND.
    r.send_command("run pkg deb-add kmscube libgl1-mesa-dri coreutils")
    deadline = time.monotonic() + 600
    while time.monotonic() < deadline:
        with r.log_lock:
            text = r.log[idx:]
        if "[DEB-OK]" in text:
            return True
        if "[DEB-FAIL]" in text:
            print("[FAIL] instalación kmscube/Mesa\n" + text[-8000:], flush=True)
            return False
        time.sleep(0.4)
    print("[FAIL] timeout instalando kmscube/Mesa", flush=True)
    return False


def verificar_captura(path: Path) -> None:
    width, height, rows, channels = leer_png(path)
    colors = set()
    step_y = max(1, height // 64)
    step_x = max(1, width // 64)
    for y in range(0, height, step_y):
        for x in range(0, width, step_x):
            i = x * channels
            colors.add(tuple(rows[y][i:i + 3]))
    if len(colors) < 16:
        raise AssertionError(f"captura casi uniforme: sólo {len(colors)} colores en la rejilla")
    print(f"[PASS] captura QMP {width}x{height}: {len(colors)} colores en la rejilla", flush=True)


def main() -> int:
    ap = argparse.ArgumentParser()
    ap.add_argument("--img", type=Path, required=True)
    ap.add_argument("--reuse", action="store_true")
    ap.add_argument("--refresh-packages", action="store_true")
    ap.add_argument("--preserve", type=Path)
    ap.add_argument("--serial", type=Path)
    ap.add_argument("--capture", type=Path, required=True)
    args = ap.parse_args()
    image = args.img.resolve()
    if not dentro_de_dist(image) or not image.is_file() or not CLIENT.is_file() or sha256(CLIENT) != CLIENT_SHA:
        return 1
    if args.preserve:
        dest = args.preserve.resolve()
        if not dentro_de_dist(dest) or dest.exists():
            return 1
        os.environ["PORTIX_CONSERVAR_IMG"] = str(dest)
    else:
        os.environ.pop("PORTIX_CONSERVAR_IMG", None)
    r = None
    idx = 0
    try:
        r = PortixHeadlessRunner(str(image), verbose=False, silicon=True, conservar=True)
        r.start_http_server(port=8000)
        r.start_qemu()
        if not r.wait_for_pattern("init process PID=1 registered", timeout=90)[0]:
            return 1
        if (not args.reuse or args.refresh_packages) and not instalar(r):
            return 2
        if not r.execute_and_verify("run /usr/bin/sha256sum /usr/bin/kmscube", CLIENT_SHA,
                                    "T-006: kmscube oficial íntegro", timeout=45):
            return 3
        idx = r.get_log_len()
        # El Enter de la consola es CR; CRLF añadiría un segundo Enter a stdin.
        print("[INFO] lanzamiento con un único Enter (CR), sin input extra", flush=True)
        r.send_raw("run /usr/bin/kmscube -D /dev/dri/card0 --count=2\r")
        # Capturar ANTES de terminar el cliente: al volver a la consola el
        # escritorio redibuja el LFB y una imagen multicolor daría falso PASS.
        deadline = time.monotonic() + 150
        captured = False
        leader = None
        while time.monotonic() < deadline:
            with r.log_lock:
                text = r.log[idx:]
            if MARKER in text:
                stop = r.qmp("stop")
                print(f"[INFO] QMP stop tras la copia: {stop!r}", flush=True)
                if b'"return"' not in stop: return 5
                try:
                    time.sleep(0.05)  # drenar mensajes seriales previos al stop
                    with r.log_lock:
                        stopped_text = r.log[idx:]
                    leader = lider_vivo_tras_copia(stopped_text)
                    if leader is None:
                        print("[FAIL] sin copia acreditada con el cliente vivo al congelar", flush=True)
                        return 5
                    status = r.qmp("query-status")
                    print(f"[INFO] estado de QMP al capturar: {status!r}; PID líder={leader} sin exit", flush=True)
                    if b'"paused"' not in status: return 5
                    args.capture.parent.mkdir(parents=True, exist_ok=True)
                    args.capture.unlink(missing_ok=True)
                    response = r.qmp("screendump", {"filename": str(args.capture.resolve()), "format": "png"})
                    print(f"[INFO] screendump con cliente vivo={response!r}", flush=True)
                    if b'"return"' not in response or not args.capture.is_file(): return 5
                    verificar_captura(args.capture)
                    captured = True
                finally:
                    print(f"[INFO] QMP cont={r.qmp('cont')!r}", flush=True)
                break
            if "[RUN] de vuelta en la consola" in text:
                break
            time.sleep(0.002)
        if not captured:
            print("[FAIL] no se observó una copia de page flip con el cliente vivo\n" + text[-5000:], flush=True)
            return 5
        ok, _ = r.wait_for_pattern("[RUN] de vuelta en la consola", start_idx=idx, timeout=150)
        with r.log_lock:
            text = r.log[idx:]
        for line in text.splitlines():
            if any(word in line.lower() for word in (
                    "gbm", "egl", "gles", "drm", "rendered", "failed", "error",
                    "exception", "proc: exit", "unknown", "llvmpipe", "swrast")):
                print(line, flush=True)
        exit0 = re.search(r"PROC: exit PID=" + leader + r" name='/usr/bin/kmscube' code=0(?:\s|$)", text)
        required = ("Rendered 1 frames",)
        missing = [item for item in required if item not in text]
        if not ok or not cierre_aceptable(text, leader):
            print(f"[FAIL] kmscube: consola={ok} exit0={bool(exit0)} faltan={missing}\n" + text[-9000:], flush=True)
            return 4
        print("[PASS] kmscube oficial --count=2 informó Rendered 1 frames y completó page-flips", flush=True)
        return 0
    finally:
        if r is not None:
            if args.serial:
                args.serial.parent.mkdir(parents=True, exist_ok=True)
                with r.log_lock:
                    args.serial.write_text(r.log[idx:] if idx else r.log, encoding="utf-8")
            r.close()
            if args.preserve and conservacion_fallida(r, args.preserve.resolve()):
                print("[FAIL] La imagen solicitada no se conservó; el disco privado se mantiene si existe", flush=True)
                return 6


if __name__ == "__main__":
    sys.exit(main())
