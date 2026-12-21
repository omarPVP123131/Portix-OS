"""Ficheros de la suite headless para quien lee su código sin importarlo (T-272).

Las pruebas de texto (trazas de una línea, rótulos, SCRIPTS_PY) y scripts/merge_chunks.py miran el código
de la suite: la entrada scripts/headless_runner.py y los módulos de scripts/headless/.
"""
from pathlib import Path

PACKAGE_DIR = Path(__file__).resolve().parent
ENTRY_POINT = PACKAGE_DIR.parent / "headless_runner.py"


def suite_files():
    """La entrada y los módulos del paquete, en orden alfabético."""
    return [ENTRY_POINT] + sorted(PACKAGE_DIR.glob("*.py"))


def suite_source():
    """El código de todos los ficheros de la suite, uno detrás de otro."""
    return "\n".join(p.read_text(encoding="utf-8") for p in suite_files())
