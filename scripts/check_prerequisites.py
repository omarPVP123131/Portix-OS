#!/usr/bin/env python3
"""Las secciones de sistema de PREREQUISITES.md, probadas tal cual (T-192).

Cada sección de un sistema lleva un bloque ```bash que se puede pegar en una
terminal desde la raíz del clon. El job «Plataformas» (.github/workflows/
platforms.yml) lo ejecuta sin tocar en un contenedor limpio de ese sistema (o
en un runner de macOS) y después construye Portix con `build.py --no-run`; así lo
que dice la guía es lo que se prueba.

  --list              secciones, su estado y el entorno donde se prueban
  --check           la guía y la matriz del job dicen lo mismo (check_repo)
  --script SECTION       guion de shell para el job: el bloque de la sección,
                        la construcción y la comprobación de lo construido
"""
from __future__ import annotations

import argparse
import re
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
GUIDE = ROOT / "PREREQUISITES.md"
FLOW = ROOT / ".github" / "workflows" / "platforms.yml"

# Secciones que no son de un sistema.
NO_SYSTEM = {"Tabla de contenidos", "Dependencias requeridas", "Verificación rápida",
              "Solución de problemas", "Sistemas retirados"}
TESTED = "**Probada** (T-192)"
UNTESTED = "**Sin probar** (T-192)"

# Lo que deja una construcción completa (build.py --no-run).
ARTIFACTS = ("build/dist/kernel.elf", "build/dist/portix.img", "build/dist/portix.iso")


def sections(text: str) -> dict[str, str]:
    """{título de sección ##: su cuerpo} de las secciones de sistema."""
    parts = re.split(r"^## (.+)$", text, flags=re.M)
    return {t.strip(): c for t, c in zip(parts[1::2], parts[2::2]) if t.strip() not in NO_SYSTEM}


def block(body: str) -> str | None:
    """El único bloque ```bash de la sección (None si no hay exactamente uno)."""
    b = re.findall(r"^```bash\n(.*?)^```", body, flags=re.M | re.S)
    return b[0] if len(b) == 1 else None


def matrix() -> dict[str, list[str]]:
    """{sección: [entornos]} de la matriz del job (líneas `- section: "…"` + `environment: …`)."""
    if not FLOW.is_file():
        return {}
    text = FLOW.read_text(encoding="utf-8")
    pairs = re.findall(r"^\s*- section: \"(.+?)\"\n\s*environment: \"?(.+?)\"?\s*$", text, flags=re.M)
    mat: dict[str, list[str]] = {}
    for title, environment in pairs:
        mat.setdefault(title, []).append(environment)
    return mat


def state(body: str) -> str:
    if TESTED in body:
        return "probada"
    if UNTESTED in body:
        return "sin probar"
    return "sin estado"


def check() -> list[str]:
    errors = []
    secs = sections(GUIDE.read_text(encoding="utf-8"))
    mat = matrix()
    for title, body in secs.items():
        e = state(body)
        if e == "sin estado":
            errors.append(f"«{title}»: no dice si está probada ({TESTED}) o no ({UNTESTED})")
        elif e == "probada" and title not in mat:
            errors.append(f"«{title}» dice que está probada y el job Plataformas no la prueba")
        elif e == "sin probar" and title in mat:
            errors.append(f"«{title}» la prueba el job Plataformas y la guía dice que no")
        if title in mat and block(body) is None:
            errors.append(f"«{title}»: el job necesita exactamente un bloque ```bash en la sección")
    for title in mat:
        if title not in secs:
            errors.append(f"el job Plataformas prueba «{title}», que no es una sección de PREREQUISITES.md")
    return errors


def script(title: str) -> str:
    secs = sections(GUIDE.read_text(encoding="utf-8"))
    if title not in secs:
        raise SystemExit(f"[ERROR] no hay sección «{title}» en PREREQUISITES.md")
    body = block(secs[title])
    if body is None:
        raise SystemExit(f"[ERROR] «{title}» no tiene exactamente un bloque ```bash")
    checks = "\n".join(f'test -s "{a}" || {{ echo "[FAIL] falta {a}"; exit 1; }}' for a in ARTIFACTS)
    return f"""# Generado por scripts/check_prerequisites.py (T-192): «{title}»
set -eu
# La firma de Debian del sistema base se exige: así se prueba que el gpgv de la guía funciona.
export PORTIX_REQUIRE_SIGNATURE=1
# En un contenedor se es root y no hay sudo: la guía lo usa como lo usaría alguien con su cuenta.
if [ "$(id -u)" = 0 ] && ! command -v sudo >/dev/null 2>&1; then sudo() {{ "$@"; }}; fi
echo "::group::PREREQUISITES.md: {title}"
set -x
# ── Bloque de la guía, sin tocar ──────────────────────────────────────────────
{body}# ──────────────────────────────────────────────────────────────────────────────
set +x
echo "::endgroup::"
python3 scripts/build.py --no-run
{checks}
echo "[PASS] PREREQUISITES.md «{title}»: build completa ($(ls -l build/dist/portix.img | awk '{{print $5}}') bytes de portix.img)"
"""


def main() -> int:
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    g = ap.add_mutually_exclusive_group(required=True)
    g.add_argument("--list", action="store_true")
    g.add_argument("--check", action="store_true")
    g.add_argument("--script", metavar="SECTION")
    a = ap.parse_args()
    if a.script:
        sys.stdout.write(script(a.script))
        return 0
    if a.list:
        mat = matrix()
        for title, body in sections(GUIDE.read_text(encoding="utf-8")).items():
            print(f"{title:45} {state(body):11} {', '.join(mat.get(title, ['-']))}")
        return 0
    errors = check()
    for e in errors:
        print(f"[FAIL] PREREQUISITES.md: {e}")
    if errors:
        return 1
    mat = matrix()
    print(f"[PASS] PREREQUISITES.md: {len(mat)} secciones probadas por el job Plataformas en "
          f"{sum(map(len, mat.values()))} entornos; ninguna dice otra cosa")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
