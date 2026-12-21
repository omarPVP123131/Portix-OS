#!/usr/bin/env python3
"""Comprueba el registro actual y, con --base, que acompañe cambios del proyecto.

El tramo v1.0.0 y anterior se preserva por decisión del usuario. La inspección
mecánica detecta omisiones y enlaces rotos; no demuestra la veracidad de lo
escrito. En CI se compara la base común con HEAD; no se inspecciona el árbol
sin confirmar cuando se usa --base.
"""
from __future__ import annotations

import argparse
import datetime
import hashlib
import re
import subprocess
import sys
from pathlib import Path
from urllib.parse import unquote, urlsplit

ROOT = Path(__file__).resolve().parents[1]
MARK = b"## [v1.0.0]"
# Revisión explícita 2026-11-28: la purga de emojis del 16-11-2026 (decisión
# documentada en el changelog) cambió dos símbolos decorativos del tramo
# v1.0.0 ("✕" -> "X", "❖" -> "-"); el contenido histórico es el mismo.
# Huella anterior: 033e3920776ab2f7ff4bd8802622cd169fcd313516bbf91f68c755e77131e183
FINGERPRINT_LEGACY = "774b0089653ab5fa1f621becb0047645b6a62a13922989c4325252efb75ded6f"
RELEVANT_PREFIXES = ("kernel/", "userland/", "boot/", "scripts/", "docs/", ".github/workflows/")
RELEVANT_FILES = {
    "docs/historico/BITACORA_HISTORICA.md",
    "ROADMAP.md",
    "readme.md",
    "CONTRIBUTING.md",
    "QUICKSTART.md",
    "PREREQUISITES.md",
    "requirements-dev.txt",
}


def current_header(data: bytes) -> bytes:
    """Porción anterior al historial que se conserva, o excepción inequívoca."""
    if data.count(MARK) != 1:
        raise ValueError("debe existir exactamente una entrada v1.0.0")
    return data.split(MARK, 1)[0]


def check_format(root: Path, data: bytes) -> list[str]:
    errors: list[str] = []
    try:
        actual = current_header(data)
    except ValueError as e:
        return [str(e)]
    legacy = data[len(actual):]
    if hashlib.sha256(legacy).hexdigest() != FINGERPRINT_LEGACY:
        errors.append("el tramo v1.0.0 y anterior cambió; requiere revisión explícita")
    try:
        text = actual.decode("utf-8", "strict")
    except UnicodeDecodeError:
        return errors + ["la sección actual no es UTF-8 válido"]
    if text.count("## [Sin publicar]") != 1:
        errors.append("debe existir exactamente una sección [Sin publicar]")
    date = re.search(r"Última actualización:\s*(\d{4}-\d{2}-\d{2})", text)
    if date is None:
        errors.append("falta la fecha ISO de última actualización")
    else:
        try:
            datetime.date.fromisoformat(date.group(1))
        except ValueError:
            errors.append("fecha de última actualización inválida")
    if "no certific" not in text.lower():
        errors.append("falta distinguir resultados parciales de una certificación")
    # Enlaces locales. Los que apuntan a evidencia retirada a propósito
    # (por decisión del usuario: docs/evidencias/** de lotes antiguos) no son
    # enlaces rotos: el changelog debe conservarlos como referencia histórica.
    removed = tuple(
        (root / p).resolve() for p in (
            "docs/evidencias/t006/",
            "docs/evidencias/b203/",
            "docs/evidencias/changelog/",
        )
    )
    for destination in re.findall(r"\]\(([^)]+)\)", text):
        parts = urlsplit(destination)
        if parts.scheme or parts.netloc or not parts.path:
            continue
        path = (root / unquote(parts.path)).resolve()
        if not path.is_relative_to(root.resolve()):
            errors.append(f"enlace fuera del proyecto: {destination}")
        elif not path.exists():
            if path.is_relative_to(root.resolve()) and any(
                    path.is_relative_to(r) for r in removed):
                continue  # evidencia retirada: se conserva la referencia
            errors.append(f"enlace local inexistente: {destination}")
    return errors


def _git(root: Path, *args: str) -> bytes:
    p = subprocess.run(["git", *args], cwd=root, capture_output=True, check=False, timeout=15)
    if p.returncode:
        raise RuntimeError(f"git {' '.join(args)} falló: {p.stderr.decode('utf-8', 'replace').strip()}")
    return p.stdout


def check_changes_git(root: Path, base: str) -> list[str]:
    """Exige actualizar la sección actual si el diff incluye archivos relevantes."""
    if not re.fullmatch(r"[0-9a-fA-F]{7,64}", base):
        return ["la base Git debe ser un identificador hexadecimal"]
    try:
        common = _git(root, "merge-base", base, "HEAD").decode("ascii").strip()
        changes = _git(root, "diff", "--name-only", "-z", "--no-renames", "--diff-filter=ACMRTD", common, "HEAD")
        names = [n.decode("utf-8", "surrogateescape") for n in changes.split(b"\0") if n]
        relevant = [n for n in names if n in RELEVANT_FILES or n.startswith(RELEVANT_PREFIXES)]
        if not relevant:
            return []
        if "CHANGELOG.md" not in names:
            return [f"hay {len(relevant)} archivo(s) relevantes sin actualizar CHANGELOG.md"]
        previous = _git(root, "show", f"{common}:CHANGELOG.md")
        actual = _git(root, "show", "HEAD:CHANGELOG.md")
        if current_header(previous) == current_header(actual):
            return ["cambió el proyecto, pero no la sección actual del changelog"]
    except (OSError, subprocess.TimeoutExpired, RuntimeError, ValueError, UnicodeError) as e:
        return [f"no se pudo comparar el historial Git: {e}"]
    return []


def main() -> int:
    ap = argparse.ArgumentParser(description=__doc__)
    ap.add_argument("--base", help="SHA de la base Git para exigir una actualización en el diff")
    args = ap.parse_args()
    try:
        data = (ROOT / "CHANGELOG.md").read_bytes()
    except OSError as e:
        print(f"[FAIL] No se puede leer CHANGELOG.md: {e}", file=sys.stderr)
        return 1
    errors = check_format(ROOT, data)
    if args.base:
        errors += check_changes_git(ROOT, args.base)
    if errors:
        for error in errors:
            print(f"[FAIL] {error}", file=sys.stderr)
        return 1
    print("[PASS] Estructura, enlaces locales y tramo histórico del changelog")
    if args.base:
        print("[PASS] Los cambios relevantes actualizan la sección vigente")
    print("[INFO] Esta comprobación no valida la veracidad ni certifica el sistema")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
