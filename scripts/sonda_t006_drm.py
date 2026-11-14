#!/usr/bin/env python3
"""Regresión T-006: nodo DRM, dumb buffers compartidos y scanout VBE real."""
import argparse
import os
from pathlib import Path
import struct
import sys
import time
import zlib

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from headless_runner import PortixHeadlessRunner  # noqa: E402
from rutas_imagenes import dentro_de_dist  # noqa: E402

ROOT = Path(__file__).resolve().parents[1]
BIN = ROOT / "build/packages/t006-drm"
READY = "[T006-DRM-SCANOUT-READY] shared=2 quadrants=4"
PASS = "[T006-DRM-PASS] version=1 resources=1 dumb=1 shared=2 scanout=1 lifetime=1"
MISSING = "[T006-DRM-FAIL] open /dev/dri/card0"


def leer_png(path: Path):
    """Devuelve (ancho, alto, RGB); admite PNG QMP RGB/RGBA de 8 bits."""
    data = path.read_bytes()
    if data[:8] != b"\x89PNG\r\n\x1a\n":
        raise ValueError("no es PNG")
    pos = 8
    compressed = bytearray()
    width = height = color = None
    while pos + 12 <= len(data):
        size = struct.unpack_from(">I", data, pos)[0]
        kind = data[pos + 4:pos + 8]
        payload = data[pos + 8:pos + 8 + size]
        pos += size + 12
        if kind == b"IHDR":
            width, height, depth, color, comp, filt, interlace = struct.unpack(">IIBBBBB", payload)
            if depth != 8 or color not in (2, 6) or comp or filt or interlace:
                raise ValueError(f"PNG no admitido: depth={depth} color={color} interlace={interlace}")
        elif kind == b"IDAT":
            compressed.extend(payload)
        elif kind == b"IEND":
            break
    channels = 3 if color == 2 else 4
    stride = width * channels
    raw = zlib.decompress(bytes(compressed))
    if len(raw) != height * (stride + 1):
        raise ValueError("longitud PNG inesperada")
    rows = []
    previous = bytearray(stride)
    offset = 0

    def paeth(a, b, c):
        p = a + b - c
        da, db, dc = abs(p - a), abs(p - b), abs(p - c)
        return a if da <= db and da <= dc else b if db <= dc else c

    for _ in range(height):
        filter_type = raw[offset]
        source = raw[offset + 1:offset + 1 + stride]
        offset += stride + 1
        row = bytearray(stride)
        for i, value in enumerate(source):
            left = row[i - channels] if i >= channels else 0
            up = previous[i]
            upper_left = previous[i - channels] if i >= channels else 0
            if filter_type == 0:
                predictor = 0
            elif filter_type == 1:
                predictor = left
            elif filter_type == 2:
                predictor = up
            elif filter_type == 3:
                predictor = (left + up) // 2
            elif filter_type == 4:
                predictor = paeth(left, up, upper_left)
            else:
                raise ValueError(f"filtro PNG {filter_type}")
            row[i] = (value + predictor) & 0xff
        rows.append(row)
        previous = row
    return width, height, rows, channels


def verificar_captura(path: Path):
    width, height, rows, channels = leer_png(path)
    points = (
        (width // 4, height // 4, (255, 0, 0), "rojo"),
        (width * 3 // 4, height // 4, (0, 255, 0), "verde"),
        (width // 4, height * 3 // 4, (0, 0, 255), "azul"),
        (width * 3 // 4, height * 3 // 4, (255, 255, 255), "blanco"),
    )
    observed = []
    for x, y, expected, name in points:
        i = x * channels
        actual = tuple(rows[y][i:i + 3])
        observed.append(f"{name}@{x},{y}={actual}")
        if actual != expected:
            raise AssertionError(f"pixel {name}: esperado={expected} observado={actual}; " + ", ".join(observed))
    print(f"[PASS] captura QMP {width}x{height}: " + ", ".join(observed), flush=True)


def main() -> int:
    ap = argparse.ArgumentParser()
    ap.add_argument("--img", type=Path, required=True)
    ap.add_argument("--serial", type=Path)
    ap.add_argument("--capture", type=Path)
    ap.add_argument("--expect-missing", action="store_true",
                    help="control anterior: exige ENOENT al abrir card0")
    args = ap.parse_args()
    img = args.img.resolve()
    if not dentro_de_dist(img) or not img.is_file() or not BIN.is_file():
        return 1
    if not args.expect_missing and args.capture is None:
        ap.error("--capture es obligatorio en la certificación")
    r = None
    idx = 0
    try:
        r = PortixHeadlessRunner(str(img), verbose=False, silicon=True, conservar=True)
        r.start_http_server(port=8000)
        r.start_qemu()
        if not r.wait_for_pattern("init process PID=1 registered", timeout=90)[0]:
            return 1
        size = BIN.stat().st_size
        if not r.execute_and_verify(
                "run curl -o /usr/local/t006-drm http://10.0.2.2:8000/t006-drm",
                f"guardado exitosamente en '/usr/local/t006-drm' ({size} bytes)",
                "T-006: descarga sonda DRM", timeout=60):
            return 1
        idx = r.get_log_len()
        r.send_command("run /usr/local/t006-drm")
        if args.expect_missing:
            ok, _ = r.wait_for_pattern(MISSING, start_idx=idx, timeout=30)
            if not ok:
                return 2
            print("[PASS] control anterior: /dev/dri/card0 no existe", flush=True)
            return 0

        ok, _ = r.wait_for_pattern(READY, start_idx=idx, timeout=60)
        if not ok:
            with r.log_lock:
                print("[FAIL] no hubo scanout\n" + r.log[idx:][-5000:], flush=True)
            return 2
        time.sleep(0.2)
        args.capture.parent.mkdir(parents=True, exist_ok=True)
        response = r.qmp("screendump", {"filename": str(args.capture.resolve()), "format": "png"})
        print(f"[INFO] screendump={response!r}", flush=True)
        if not args.capture.is_file():
            return 3
        verificar_captura(args.capture)
        ok, _ = r.wait_for_pattern(PASS, start_idx=idx, timeout=25)
        with r.log_lock:
            text = r.log[idx:]
        for line in text.splitlines():
            if "T006-DRM" in line or "PROC: exit" in line:
                print(line, flush=True)
        if not ok or "[T006-DRM-FAIL]" in text:
            return 4
        print("[PASS] DRM dumb buffer compartido y scanout VBE", flush=True)
        return 0
    finally:
        if r is not None:
            if args.serial:
                args.serial.parent.mkdir(parents=True, exist_ok=True)
                with r.log_lock:
                    args.serial.write_text(r.log[idx:] if idx else r.log, encoding="utf-8")
            r.close()


if __name__ == "__main__":
    sys.exit(main())
