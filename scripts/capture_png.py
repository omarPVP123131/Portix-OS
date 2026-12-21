"""Comprobación de que una captura de pantalla muestra algo (T-109).

`capture_png` (probe_compile_gui_linux.py) daba por buena cualquier fichero
no vacío: una pantalla negra, o un framebuffer sin componer, contaba como
captura. Aquí se decodifica el PNG que escribe el `screendump` de QEMU (sin
dependencias: zlib y los cinco filtros de PNG) y se cuentan los colores
distintos. Una ventana de Qt6, GTK4 o SDL2 compuesta en portix-wm tiene texto
suavizado, bordes y barra de título: cientos de colores. Una pantalla vacía,
uno o dos.

Uso desde la línea de órdenes (lo llama scripts/ci_gui_probe.sh):

    python3 scripts/capture_png.py DIRECTORIO
        comprueba las CAPTURES de la sonda del ecosistema gráfico; sale con 1
        si falta alguna o no llega a MIN_COLORS.
"""
from __future__ import annotations

from pathlib import Path
import struct
import sys
import zlib

# Las cinco capturas de scripts/probe_gui_linux_ecosystem.py, en su orden.
CAPTURES = (
    "QT6-STUDIO-1.png",
    "MULTIVENTANA-1.png",
    "MULTIVENTANA-2-resize.png",
    "SDL2-STUDIO-1.png",
    "GTK4-GL-1.png",
)

# Por debajo de esto la captura no muestra una ventana compuesta.
MIN_COLORS = 16

_SIGNATURE = b"\x89PNG\r\n\x1a\n"
_CHANNELS = {0: 1, 2: 3, 4: 2, 6: 4}  # gris, RGB, gris+alfa, RGBA


def _paeth(a: int, b: int, c: int) -> int:
    p = a + b - c
    pa, pb, pc = abs(p - a), abs(p - b), abs(p - c)
    if pa <= pb and pa <= pc:
        return a
    return b if pb <= pc else c


def _decode(path: Path) -> tuple[int, int, int, list[bytearray]] | None:
    """(ancho, alto, bytes por píxel, filas sin filtro) o None si no es un PNG legible.

    Sólo PNG de 8 bits por canal sin entrelazado (lo que escribe QEMU).
    """
    try:
        data = Path(path).read_bytes()
    except OSError:
        return None
    if not data.startswith(_SIGNATURE):
        return None
    pos, idat, cab = len(_SIGNATURE), bytearray(), None
    while pos + 8 <= len(data):
        (long,), kind = struct.unpack(">I", data[pos:pos + 4]), data[pos + 4:pos + 8]
        body = data[pos + 8:pos + 8 + long]
        if kind == b"IHDR":
            cab = struct.unpack(">IIBBBBB", body)
        elif kind == b"IDAT":
            idat += body
        elif kind == b"IEND":
            break
        pos += 12 + long
    if cab is None:
        return None
    width, high, bits, type_color, _, _, interleaved = cab
    if bits != 8 or interleaved != 0 or type_color not in _CHANNELS or width == 0 or high == 0:
        return None
    bpp = _CHANNELS[type_color]
    step = width * bpp
    try:
        raw = zlib.decompress(bytes(idat))
    except zlib.error:
        return None
    if len(raw) < high * (step + 1):
        return None
    rows: list[bytearray] = []
    previous = bytearray(step)
    for y in range(high):
        start = y * (step + 1)
        filter_fn = raw[start]
        row = bytearray(raw[start + 1:start + 1 + step])
        if filter_fn == 1:
            for i in range(bpp, step):
                row[i] = (row[i] + row[i - bpp]) & 0xFF
        elif filter_fn == 2:
            for i in range(step):
                row[i] = (row[i] + previous[i]) & 0xFF
        elif filter_fn == 3:
            for i in range(step):
                left = row[i - bpp] if i >= bpp else 0
                row[i] = (row[i] + ((left + previous[i]) >> 1)) & 0xFF
        elif filter_fn == 4:
            for i in range(step):
                left = row[i - bpp] if i >= bpp else 0
                arr_left = previous[i - bpp] if i >= bpp else 0
                row[i] = (row[i] + _paeth(left, previous[i], arr_left)) & 0xFF
        elif filter_fn != 0:
            return None
        rows.append(row)
        previous = row
    return width, high, bpp, rows


def different_colors(path: Path, cap: int = 4096,
                      box: tuple[int, int, int, int] | None = None) -> int | None:
    """Colores distintos del PNG (hasta `tope`), o None si no es un PNG legible.

    Con `caja` = (x, y, ancho, alto), sólo los de esa región (T-226: la ventana de un
    cliente, no el escritorio entero, que siempre tiene muchos).
    """
    img = _decode(path)
    if img is None:
        return None
    width, high, bpp, rows = img
    x0, y0, w, h = box if box else (0, 0, width, high)
    x1, y1 = min(width, x0 + w), min(high, y0 + h)
    seen: set[bytes] = set()
    for row in rows[y0:y1]:
        for i in range(x0 * bpp, x1 * bpp, bpp):
            seen.add(bytes(row[i:i + bpp]))
        if len(seen) >= cap:
            return cap
    return len(seen)


def different_pixels(a: Path, b: Path, box: tuple[int, int, int, int]) -> int | None:
    """Píxeles que cambian de una captura a otra dentro de `caja` = (x, y, ancho, alto).

    T-226: dos capturas seguidas de una ventana que pinta fotogramas no son iguales. None si
    alguna no es un PNG legible o no tienen el mismo tamaño.
    """
    ia, ib = _decode(a), _decode(b)
    if ia is None or ib is None or ia[:3] != ib[:3]:
        return None
    width, high, bpp, fa = ia
    fb = ib[3]
    x0, y0, w, h = box
    x1, y1 = min(width, x0 + w), min(high, y0 + h)
    changes = 0
    for y in range(max(0, y0), y1):
        ra, rb = fa[y], fb[y]
        for i in range(max(0, x0) * bpp, x1 * bpp, bpp):
            if ra[i:i + bpp] != rb[i:i + bpp]:
                changes += 1
    return changes


def valid_capture(path: Path) -> tuple[bool, int | None]:
    """(válida, colores): válida si es un PNG legible con MIN_COLORS o más."""
    n = different_colors(path)
    return (n is not None and n >= MIN_COLORS), n


def main(argv: list[str]) -> int:
    if len(argv) != 2:
        print(__doc__)
        return 2
    folder = Path(argv[1])
    failures = 0
    for name in CAPTURES:
        ok, n = valid_capture(folder / name)
        state = "OK" if ok else "FALLO"
        print(f"[CAPTURA] {name} {state} colores={n if n is not None else 'ilegible'} (mínimo {MIN_COLORS})")
        failures += not ok
    return 1 if failures else 0


if __name__ == "__main__":
    raise SystemExit(main(sys.argv))
