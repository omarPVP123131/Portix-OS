#!/usr/bin/env python3
"""Comprueba enlaces e imágenes Markdown locales de la documentación vigente.

El historial congelado de CHANGELOG se valida con check_changelog.py; aquí
se revisan el resto de documentos públicos para evitar referencias rotas.
"""
from __future__ import annotations

import re
import sys
from pathlib import Path
from urllib.parse import unquote, urlsplit

ROOT = Path(__file__).resolve().parents[1]
DOCUMENTS = [
    ROOT / "readme.md",
    ROOT / "QUICKSTART.md",
    ROOT / "ROADMAP.md",
    ROOT / "CONTRIBUTING.md",
    ROOT / "PREREQUISITES.md",
    *sorted((ROOT / "docs").glob("*.md")),
    ROOT / "docs" / "index.mdx",
    ROOT / "docs" / "historico" / "README.md",
    *sorted((ROOT / "docs" / "plan").rglob("*.md")),
]
LINK = re.compile(r"!?\[[^\]]*\]\(([^)]+)\)")


def errors_in_document(document: Path) -> list[str]:
    errors: list[str] = []
    text = document.read_text(encoding="utf-8", errors="strict")
    for destination in LINK.findall(text):
        if not destination.strip():
            continue
        # Admite el formato opcional Markdown: (ruta "título").
        destination = destination.strip().split(maxsplit=1)[0].strip("<>")
        parts = urlsplit(destination)
        if parts.scheme or parts.netloc or not parts.path:
            continue
        path = (document.parent / unquote(parts.path)).resolve()
        if not path.is_relative_to(ROOT):
            errors.append(f"{document.relative_to(ROOT)}: enlace fuera del proyecto: {destination}")
        elif not path.exists():
            errors.append(f"{document.relative_to(ROOT)}: enlace local inexistente: {destination}")
    return errors


def main() -> int:
    errors: list[str] = []
    for document in DOCUMENTS:
        if document.is_file():
            errors.extend(errors_in_document(document))
    if errors:
        for error in errors:
            print(f"[FAIL] {error}", file=sys.stderr)
        return 1
    print(f"[PASS] Enlaces e imágenes Markdown locales ({len(DOCUMENTS)} documentos)")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
