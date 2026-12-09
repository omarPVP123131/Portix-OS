"""Comprobación de que una captura de pantalla muestra algo (T-109).

`capturar_png` (sonda_compilar_gui_linux.py) daba por buena cualquier fichero
no vacío: una pantalla negra, o un framebuffer sin componer, contaba como
captura. Aquí se decodifica el PNG que escribe el `screendump` de QEMU (sin
dependencias: zlib y los cinco filtros de PNG) y se cuentan los colores
distintos. Una ventana de Qt6, GTK4 o SDL2 compuesta en portix-wm tiene texto
suavizado, bordes y barra de título: cientos de colores. Una pantalla vacía,
uno o dos.

Uso desde la línea de órdenes (lo llama scripts/ci_sonda_gui.sh):

    python3 scripts/captura_png.py DIRECTORIO
        comprueba las CAPTURAS de la sonda del ecosistema gráfico; sale con 1
        si falta alguna o no llega a MIN_COLORES.
"""
from __future__ import annotations

from pathlib import Path
import struct
import sys
import zlib

# Las cinco capturas de scripts/sonda_ecosistema_gui_linux.py, en su orden.
CAPTURAS = (
    "QT6-STUDIO-1.png",
    "MULTIVENTANA-1.png",
    "MULTIVENTANA-2-resize.png",
    "SDL2-STUDIO-1.png",
    "GTK4-GL-1.png",
)

# Por debajo de esto la captura no muestra una ventana compuesta.
MIN_COLORES = 16

_FIRMA = b"\x89PNG\r\n\x1a\n"
_CANALES = {0: 1, 2: 3, 4: 2, 6: 4}  # gris, RGB, gris+alfa, RGBA


def _paeth(a: int, b: int, c: int) -> int:
    p = a + b - c
    pa, pb, pc = abs(p - a), abs(p - b), abs(p - c)
    if pa <= pb and pa <= pc:
        return a
    return b if pb <= pc else c


def colores_distintos(ruta: Path, tope: int = 4096) -> int | None:
    """Colores distintos del PNG (hasta `tope`), o None si no es un PNG legible.

    Sólo PNG de 8 bits por canal sin entrelazado (lo que escribe QEMU).
    """
    try:
        datos = Path(ruta).read_bytes()
    except OSError:
        return None
    if not datos.startswith(_FIRMA):
        return None
    pos, idat, cab = len(_FIRMA), bytearray(), None
    while pos + 8 <= len(datos):
        (largo,), tipo = struct.unpack(">I", datos[pos:pos + 4]), datos[pos + 4:pos + 8]
        cuerpo = datos[pos + 8:pos + 8 + largo]
        if tipo == b"IHDR":
            cab = struct.unpack(">IIBBBBB", cuerpo)
        elif tipo == b"IDAT":
            idat += cuerpo
        elif tipo == b"IEND":
            break
        pos += 12 + largo
    if cab is None:
        return None
    ancho, alto, bits, tipo_color, _, _, entrelazado = cab
    if bits != 8 or entrelazado != 0 or tipo_color not in _CANALES or ancho == 0 or alto == 0:
        return None
    bpp = _CANALES[tipo_color]
    paso = ancho * bpp
    try:
        crudo = zlib.decompress(bytes(idat))
    except zlib.error:
        return None
    if len(crudo) < alto * (paso + 1):
        return None
    vistos: set[bytes] = set()
    previa = bytearray(paso)
    for y in range(alto):
        inicio = y * (paso + 1)
        filtro = crudo[inicio]
        fila = bytearray(crudo[inicio + 1:inicio + 1 + paso])
        if filtro == 1:
            for i in range(bpp, paso):
                fila[i] = (fila[i] + fila[i - bpp]) & 0xFF
        elif filtro == 2:
            for i in range(paso):
                fila[i] = (fila[i] + previa[i]) & 0xFF
        elif filtro == 3:
            for i in range(paso):
                izq = fila[i - bpp] if i >= bpp else 0
                fila[i] = (fila[i] + ((izq + previa[i]) >> 1)) & 0xFF
        elif filtro == 4:
            for i in range(paso):
                izq = fila[i - bpp] if i >= bpp else 0
                arr_izq = previa[i - bpp] if i >= bpp else 0
                fila[i] = (fila[i] + _paeth(izq, previa[i], arr_izq)) & 0xFF
        elif filtro != 0:
            return None
        for i in range(0, paso, bpp):
            vistos.add(bytes(fila[i:i + bpp]))
        if len(vistos) >= tope:
            return tope
        previa = fila
    return len(vistos)


def captura_valida(ruta: Path) -> tuple[bool, int | None]:
    """(válida, colores): válida si es un PNG legible con MIN_COLORES o más."""
    n = colores_distintos(ruta)
    return (n is not None and n >= MIN_COLORES), n


def main(argv: list[str]) -> int:
    if len(argv) != 2:
        print(__doc__)
        return 2
    carpeta = Path(argv[1])
    fallos = 0
    for nombre in CAPTURAS:
        ok, n = captura_valida(carpeta / nombre)
        estado = "OK" if ok else "FALLO"
        print(f"[CAPTURA] {nombre} {estado} colores={n if n is not None else 'ilegible'} (mínimo {MIN_COLORES})")
        fallos += not ok
    return 1 if fallos else 0


if __name__ == "__main__":
    raise SystemExit(main(sys.argv))
