"""[T-227] Comprobaciones de la suite: la fuente TrueType de portix-wm y los caracteres de la Terminal.

Corren dentro de la prueba de la Terminal del WM (`_terminal_del_wm` de `headless_runner.py`), con
bash ya listo en el pty:

1. Al arrancar, el WM rasteriza DejaVu Sans Mono y lo dice por la serie: el tamaño y la celda.
   A 1024x768 (la pantalla de la suite) la celda es de 8 px, la de la rejilla de la Terminal.
2. `printf` con ñ, ú, ¿, €, la raya y una flecha en UTF-8 (escrito en octal, se teclea en ASCII):
   la Terminal guarda cada carácter en una celda con su byte de Windows-1252 y la línea vuelve por
   la serie en UTF-8. La flecha no cabe en Windows-1252 y sale como '?'.

Fuera de `headless_runner.py` porque ese fichero está en la deuda de tamaño (T-260).
"""
from __future__ import annotations

import re

FONT_LABEL = "T-227: portix-wm pinta el texto con DejaVu Sans Mono (TrueType suavizada) en celdas de 8 px a 1024x768"
TEXT_LABEL = "T-227: la Terminal del WM guarda y devuelve ñ, ú, ¿, € y la raya (UTF-8 en celdas de Windows-1252)"
FONT_PATTERN = r"\[PORTIX-WM\] \[T-227\] fuente DejaVu Sans Mono a 13\.3 px: celda de 8 px[^\r\n]*1024x768"
# El texto, y lo que bash le da a la Terminal: los bytes UTF-8 en octal.
SHOWN_TEXT = "ñandú ¿sí? 5 € — →"
EXPECTED_LINE = "ñandú ¿sí? 5 € — ?"


def as_serial_log(text: str) -> str:
    """El registro de la serie se decodifica como Latin-1: así se ven ahí los bytes UTF-8."""
    return text.encode("utf-8").decode("latin1")


def printf_command(text: str) -> str:
    octal = "".join(c if c.isascii() else "".join(f"\\{b:03o}" for b in c.encode()) for c in text)
    return f"printf '{octal}\\n'"


def run(runner, start_idx: int) -> None:
    """`start_idx`: donde empieza el arranque del WM en el registro."""
    with runner.log_lock:
        tail = runner.log[start_idx:]
    seen = re.search(r"\[PORTIX-WM\] \[T-227\][^\r\n]*", tail)
    runner._tramos.append((start_idx, FONT_LABEL))
    ok = re.search(FONT_PATTERN, tail) is not None
    runner.results[FONT_LABEL] = ok
    mark = "\033[32m✓\033[0m" if ok else "\033[31m✗\033[0m"
    print(f"  {mark} {FONT_LABEL} [{'PASS' if ok else 'FAIL'}] ({seen.group(0) if seen else 'sin la línea [T-227]'})")
    idx = runner.get_log_len()
    runner.send_raw(printf_command(SHOWN_TEXT) + "\r")
    runner.check_pattern(f"[WM-PTY] > {as_serial_log(EXPECTED_LINE)}", TEXT_LABEL, start_idx=idx, timeout=10.0,
                         motivo=lambda: _last_line(runner, idx))


def _last_line(runner, idx: int) -> str:
    with runner.log_lock:
        tail = runner.log[idx:]
    lines = re.findall(r"\[WM-PTY\] > [^\r\n]*", tail)
    return lines[-1].encode("latin1", "replace").decode("utf-8", "replace") if lines else "sin líneas [WM-PTY]"
