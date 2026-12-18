#!/usr/bin/env python3
"""Las secciones de sistema de PREREQUISITES.md, probadas tal cual (T-192).

Cada sección de un sistema lleva un bloque ```bash que se puede pegar en una
terminal desde la raíz del clon. El job «Plataformas» (.github/workflows/
plataformas.yml) lo ejecuta sin tocar en un contenedor limpio de ese sistema (o
en un runner de macOS) y después construye Portix con `build.py --no-run`; así lo
que dice la guía es lo que se prueba.

  --listar              secciones, su estado y el entorno donde se prueban
  --comprobar           la guía y la matriz del job dicen lo mismo (check_repo)
  --guion SECCION       guion de shell para el job: el bloque de la sección,
                        la construcción y la comprobación de lo construido
"""
from __future__ import annotations

import argparse
import re
import sys
from pathlib import Path

RAIZ = Path(__file__).resolve().parent.parent
GUIA = RAIZ / "PREREQUISITES.md"
FLUJO = RAIZ / ".github" / "workflows" / "plataformas.yml"

# Secciones que no son de un sistema.
NO_SISTEMA = {"Tabla de contenidos", "Dependencias requeridas", "Verificación rápida",
              "Solución de problemas", "Sistemas retirados"}
PROBADA = "**Probada** (T-192)"
SIN_PROBAR = "**Sin probar** (T-192)"

# Lo que deja una construcción completa (build.py --no-run).
ARTEFACTOS = ("build/dist/kernel.elf", "build/dist/portix.img", "build/dist/portix.iso")


def secciones(texto: str) -> dict[str, str]:
    """{título de sección ##: su cuerpo} de las secciones de sistema."""
    partes = re.split(r"^## (.+)$", texto, flags=re.M)
    return {t.strip(): c for t, c in zip(partes[1::2], partes[2::2]) if t.strip() not in NO_SISTEMA}


def bloque(cuerpo: str) -> str | None:
    """El único bloque ```bash de la sección (None si no hay exactamente uno)."""
    b = re.findall(r"^```bash\n(.*?)^```", cuerpo, flags=re.M | re.S)
    return b[0] if len(b) == 1 else None


def matriz() -> dict[str, list[str]]:
    """{sección: [entornos]} de la matriz del job (líneas `- seccion: "…"` + `entorno: …`)."""
    if not FLUJO.is_file():
        return {}
    texto = FLUJO.read_text(encoding="utf-8")
    pares = re.findall(r"^\s*- seccion: \"(.+?)\"\n\s*entorno: \"?(.+?)\"?\s*$", texto, flags=re.M)
    mat: dict[str, list[str]] = {}
    for titulo, entorno in pares:
        mat.setdefault(titulo, []).append(entorno)
    return mat


def estado(cuerpo: str) -> str:
    if PROBADA in cuerpo:
        return "probada"
    if SIN_PROBAR in cuerpo:
        return "sin probar"
    return "sin estado"


def comprobar() -> list[str]:
    errores = []
    secs = secciones(GUIA.read_text(encoding="utf-8"))
    mat = matriz()
    for titulo, cuerpo in secs.items():
        e = estado(cuerpo)
        if e == "sin estado":
            errores.append(f"«{titulo}»: no dice si está probada ({PROBADA}) o no ({SIN_PROBAR})")
        elif e == "probada" and titulo not in mat:
            errores.append(f"«{titulo}» dice que está probada y el job Plataformas no la prueba")
        elif e == "sin probar" and titulo in mat:
            errores.append(f"«{titulo}» la prueba el job Plataformas y la guía dice que no")
        if titulo in mat and bloque(cuerpo) is None:
            errores.append(f"«{titulo}»: el job necesita exactamente un bloque ```bash en la sección")
    for titulo in mat:
        if titulo not in secs:
            errores.append(f"el job Plataformas prueba «{titulo}», que no es una sección de PREREQUISITES.md")
    return errores


def guion(titulo: str) -> str:
    secs = secciones(GUIA.read_text(encoding="utf-8"))
    if titulo not in secs:
        raise SystemExit(f"[ERROR] no hay sección «{titulo}» en PREREQUISITES.md")
    cuerpo = bloque(secs[titulo])
    if cuerpo is None:
        raise SystemExit(f"[ERROR] «{titulo}» no tiene exactamente un bloque ```bash")
    comprobaciones = "\n".join(f'test -s "{a}" || {{ echo "[FAIL] falta {a}"; exit 1; }}' for a in ARTEFACTOS)
    return f"""# Generado por scripts/probar_prerequisitos.py (T-192): «{titulo}»
set -eu
# La firma de Debian del sistema base se exige: así se prueba que el gpgv de la guía funciona.
export PORTIX_EXIGIR_FIRMA=1
# En un contenedor se es root y no hay sudo: la guía lo usa como lo usaría alguien con su cuenta.
if [ "$(id -u)" = 0 ] && ! command -v sudo >/dev/null 2>&1; then sudo() {{ "$@"; }}; fi
echo "::group::PREREQUISITES.md: {titulo}"
set -x
# ── Bloque de la guía, sin tocar ──────────────────────────────────────────────
{cuerpo}# ──────────────────────────────────────────────────────────────────────────────
set +x
echo "::endgroup::"
python3 scripts/build.py --no-run
{comprobaciones}
echo "[PASS] PREREQUISITES.md «{titulo}»: build completa ($(ls -l build/dist/portix.img | awk '{{print $5}}') bytes de portix.img)"
"""


def main() -> int:
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    g = ap.add_mutually_exclusive_group(required=True)
    g.add_argument("--listar", action="store_true")
    g.add_argument("--comprobar", action="store_true")
    g.add_argument("--guion", metavar="SECCION")
    a = ap.parse_args()
    if a.guion:
        sys.stdout.write(guion(a.guion))
        return 0
    if a.listar:
        mat = matriz()
        for titulo, cuerpo in secciones(GUIA.read_text(encoding="utf-8")).items():
            print(f"{titulo:45} {estado(cuerpo):11} {', '.join(mat.get(titulo, ['-']))}")
        return 0
    errores = comprobar()
    for e in errores:
        print(f"[FAIL] PREREQUISITES.md: {e}")
    if errores:
        return 1
    mat = matriz()
    print(f"[PASS] PREREQUISITES.md: {len(mat)} secciones probadas por el job Plataformas en "
          f"{sum(map(len, mat.values()))} entornos; ninguna dice otra cosa")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
