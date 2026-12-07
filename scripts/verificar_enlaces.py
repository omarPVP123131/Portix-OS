#!/usr/bin/env python3
"""Comprueba enlaces e imágenes Markdown locales de la documentación vigente.

El historial congelado de CHANGELOG se valida con verificar_changelog.py; aquí
se revisan el resto de documentos públicos para evitar referencias rotas.
"""
from __future__ import annotations

import re
import sys
from pathlib import Path
from urllib.parse import unquote, urlsplit

RAIZ = Path(__file__).resolve().parents[1]
DOCUMENTOS = [
    RAIZ / "readme.md",
    RAIZ / "QUICKSTART.md",
    RAIZ / "ROADMAP.md",
    RAIZ / "CONTRIBUTING.md",
    RAIZ / "PREREQUISITES.md",
    *sorted((RAIZ / "docs").glob("*.md")),
    RAIZ / "docs" / "index.mdx",
    RAIZ / "docs" / "historico" / "README.md",
    *sorted((RAIZ / "docs" / "plan").rglob("*.md")),
]
ENLACE = re.compile(r"!?\[[^\]]*\]\(([^)]+)\)")


def errores_en_documento(documento: Path) -> list[str]:
    errores: list[str] = []
    texto = documento.read_text(encoding="utf-8", errors="strict")
    for destino in ENLACE.findall(texto):
        if not destino.strip():
            continue
        # Admite el formato opcional Markdown: (ruta "título").
        destino = destino.strip().split(maxsplit=1)[0].strip("<>")
        partes = urlsplit(destino)
        if partes.scheme or partes.netloc or not partes.path:
            continue
        ruta = (documento.parent / unquote(partes.path)).resolve()
        if not ruta.is_relative_to(RAIZ):
            errores.append(f"{documento.relative_to(RAIZ)}: enlace fuera del proyecto: {destino}")
        elif not ruta.exists():
            errores.append(f"{documento.relative_to(RAIZ)}: enlace local inexistente: {destino}")
    return errores


def main() -> int:
    errores: list[str] = []
    for documento in DOCUMENTOS:
        if documento.is_file():
            errores.extend(errores_en_documento(documento))
    if errores:
        for error in errores:
            print(f"[FAIL] {error}", file=sys.stderr)
        return 1
    print(f"[PASS] Enlaces e imágenes Markdown locales ({len(DOCUMENTOS)} documentos)")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
