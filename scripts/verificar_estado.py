#!/usr/bin/env python3
"""Comprueba que los documentos vigentes coinciden con `docs/estado.json` (T-054, RFC-0011).

`docs/estado.json` es la única fuente de la versión publicada, la versión en desarrollo, la etapa en
curso y el último total certificado. Esta comprobación falla si:

- la versión del código (`kernel/src/version.rs`) no es la publicada ni la de desarrollo;
- `readme.md`, `ROADMAP.md` o `docs/index.mdx` declaran otra versión o etapa;
- `readme.md` no cita el último total certificado y su run en «Estado ahora»;
- la cabecera de `[Sin publicar]` del CHANGELOG no cita el último total certificado y su run;
- un documento vigente escribe un total «NNNN/NNNN» distinto del certificado. Las excepciones son
  los documentos que citan totales viejos a propósito (lista `HISTORICOS`, cada uno con su motivo)
  y las filas de la sección «## Historial» de las RFC, que es un registro que solo crece y en el
  que cada fila lleva el total de su momento (el resto de la RFC sí se comprueba), y los totales
  seguidos de «en la run N» (T-229): son el resultado de esa run, no la cifra de hoy;
- el plan maestro no dice qué etapa está en curso o dice otra.

Las cifras se escriben en un solo sitio para que no se queden viejas en otros.
"""
from __future__ import annotations

import json
import re
import sys
from pathlib import Path

RAIZ = Path(__file__).resolve().parents[1]
ESTADO = RAIZ / "docs" / "estado.json"

# Documentos vigentes que pueden citar totales antiguos, con el motivo.
HISTORICOS = {
    "CHANGELOG.md": "registro de cada versión: cada entrada lleva el total de su momento",
    "docs/VERSIONADO.md": "tabla de versiones publicadas, cada una con su total",
    "docs/PRUEBAS_PENDIENTES_TEST_POSIX.md": "historia de cada prueba; se generará desde test_posix",
    "docs/plan/AUDITORIA_DOCUMENTACION.md": "cita las cifras viejas como evidencia del problema",
    "docs/LINEA_BASE.md": "cada medida cita la suite de su run",
}
TOTAL = re.compile(r"(?<![\d.])(\d{4})/(\d{4})(?:/(\d+))?(?!\d|\.\d)")
# [T-229] «3293/3293/0 en la run 50666522781»: el total de esa run, que no envejece.
WITH_RUN = re.compile(r"(?<![\d.])\d{4}/\d{4}(?:/\d+)?,? en la run \d+")


def cargar(raiz: Path = RAIZ) -> dict:
    datos = json.loads((raiz / "docs" / "estado.json").read_text(encoding="utf-8"))
    for c in ("version_publicada", "version_en_desarrollo", "etapa_en_curso", "certificacion"):
        if c not in datos:
            raise ValueError(f"docs/estado.json: falta «{c}»")
    for c in ("total", "fallos", "commit", "run"):
        if c not in datos["certificacion"]:
            raise ValueError(f"docs/estado.json: falta «certificacion.{c}»")
    return datos


def vigentes(raiz: Path) -> list[Path]:
    fs = [raiz / n for n in ("readme.md", "ROADMAP.md", "QUICKSTART.md", "CONTRIBUTING.md",
                             "PREREQUISITES.md", "CHANGELOG.md")]
    fs += sorted((raiz / "docs").glob("*.md")) + [raiz / "docs" / "index.mdx"]
    fs += sorted((raiz / "docs" / "plan").rglob("*.md"))
    return [f for f in fs if f.is_file()]


def comprobar(raiz: Path = RAIZ) -> list[str]:
    try:
        e = cargar(raiz)
    except (OSError, ValueError) as ex:
        return [str(ex)]
    errores: list[str] = []
    pub, dev, etapa = e["version_publicada"], e["version_en_desarrollo"], e["etapa_en_curso"]
    cert = e["certificacion"]
    total = cert["total"]

    vrs = raiz / "kernel" / "src" / "version.rs"
    if vrs.is_file():
        # T-232: una preversión (2.2.0-alpha.N, 2.2.0-rc.N) cuenta como la versión en desarrollo.
        m = re.search(r'PORTIX_VERSION: &str = "(\d+\.\d+\.\d+)(-(?:alpha|rc)\.\d+)?"', vrs.read_text(encoding="utf-8"))
        codigo = (m[1] + (m[2] or "")) if m else "?"
        if not m or (m[1] not in (pub, dev)) or (m[2] and m[1] != dev):
            errores.append(f"kernel/src/version.rs: {codigo} no es ni {pub} ni {dev} ni una preversión de {dev}")

    def leer(rel: str) -> str:
        p = raiz / rel
        return p.read_text(encoding="utf-8") if p.is_file() else ""

    readme = leer("readme.md")
    if f"badge/versión-v{pub}-" not in readme:
        errores.append(f"readme.md: la insignia de versión no es v{pub}")
    if f"**Versión publicada:** v{pub}" not in readme:
        errores.append(f"readme.md: falta «**Versión publicada:** v{pub}»")
    if f"**En desarrollo:** {dev}" not in readme:
        errores.append(f"readme.md: falta «**En desarrollo:** {dev}»")
    if f"**Etapa en curso:** {etapa}" not in readme:
        errores.append(f"readme.md: falta «**Etapa en curso:** {etapa}»")
    if f"**{total}/{total}/{cert['fallos']}**" not in readme or str(cert["run"]) not in readme:
        errores.append(f"readme.md: «Estado ahora» no cita {total}/{total}/{cert['fallos']} ni el run {cert['run']}")
    roadmap = leer("ROADMAP.md")
    for txt in (f"**Versión publicada:** {pub}", f"**en desarrollo:** {dev}",
                f"**etapa en curso:** {etapa} "):
        if txt not in roadmap:
            errores.append(f"ROADMAP.md: falta «{txt.strip()}»")
    index = leer("docs/index.mdx")
    if f"publicada es la **{pub}**" not in index or f"la **{dev}** está en desarrollo" not in index:
        errores.append(f"docs/index.mdx: no dice publicada {pub} y en desarrollo {dev}")

    plan = leer("docs/plan/PLAN_MAESTRO.md")
    filas = re.findall(r"^\| \*\*([0A-F])\. [^|]*\|.*\| ([^|]*) \|$", plan, re.M)
    en_curso = [n for n, est in filas if est.strip().startswith("en curso")]
    if filas and en_curso != [etapa]:
        errores.append(f"PLAN_MAESTRO §3: etapas en curso {en_curso}, estado.json dice «{etapa}»")

    cab = leer("CHANGELOG.md").split("## [Sin publicar]", 1)[-1].split("\n### ", 1)[0]
    if f"**{total}/{total}/{cert['fallos']}**" not in cab or str(cert["run"]) not in cab:
        errores.append(f"CHANGELOG.md [Sin publicar]: la cabecera no cita {total}/{total}/"
                       f"{cert['fallos']} ni el run {cert['run']}")

    for f in vigentes(raiz):
        rel = f.relative_to(raiz).as_posix()
        if rel in HISTORICOS:
            continue
        es_rfc = rel.startswith("docs/plan/rfc/")
        en_historial = False
        for i, linea in enumerate(f.read_text(encoding="utf-8").splitlines(), 1):
            if es_rfc and linea.startswith("## "):
                en_historial = linea.strip() == "## Historial"
            if en_historial and linea.startswith("|"):
                continue
            for a, b, _ in TOTAL.findall(WITH_RUN.sub("", linea)):
                if a == b and int(a) != total and 1000 <= int(a) <= 9999:
                    errores.append(f"{rel}:{i}: total «{a}/{b}» distinto del certificado ({total})")
    return errores


def main() -> int:
    errores = comprobar()
    for e in errores:
        print(f"[FAIL] {e}")
    if errores:
        return 1
    d = cargar()
    print(f"[PASS] Estado: publicada {d['version_publicada']}, en desarrollo {d['version_en_desarrollo']}, "
          f"etapa {d['etapa_en_curso']}, certificado {d['certificacion']['total']}/"
          f"{d['certificacion']['total']} (run {d['certificacion']['run']})")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
