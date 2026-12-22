#!/usr/bin/env python3
"""Comprueba que los documentos vigentes coinciden con `docs/estado.json` (T-054, RFC-0011).

`docs/estado.json` es la única fuente de la versión publicada, la versión en desarrollo, la etapa en
curso y el último total certificado. Esta comprobación falla si:

- la versión del código (`kernel/src/version.rs`) no es la publicada ni la de desarrollo;
- `readme.md`, `ROADMAP.md` o `docs/index.mdx` declaran otra versión o etapa;
- `readme.md` no cita el último total certificado y su run en «Estado ahora»;
- la cabecera de `[Sin publicar]` del CHANGELOG no cita el último total certificado y su run;
- un documento vigente escribe un total «NNNN/NNNN» distinto del certificado. Las excepciones son
  los documentos que citan totales viejos a propósito (lista `HISTORICAL`, cada uno con su motivo)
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

ROOT = Path(__file__).resolve().parents[1]
STATE = ROOT / "docs" / "estado.json"

# Documentos vigentes que pueden citar totales antiguos, con el motivo.
HISTORICAL = {
    "CHANGELOG.md": "registro de cada versión: cada entrada lleva el total de su momento",
    "docs/VERSIONADO.md": "tabla de versiones publicadas, cada una con su total",
    "docs/PENDING_TESTS_TEST_POSIX.md": "historia de cada prueba; se generará desde test_posix",
    "docs/plan/AUDITORIA_DOCUMENTACION.md": "cita las cifras viejas como evidencia del problema",
    "docs/LINEA_BASE.md": "cada medida cita la suite de su run",
}
TOTAL = re.compile(r"(?<![\d.])(\d{4})/(\d{4})(?:/(\d+))?(?!\d|\.\d)")
# [T-229] «3293/3293/0 en la run 50666522781»: el total de esa run, que no envejece.
WITH_RUN = re.compile(r"(?<![\d.])\d{4}/\d{4}(?:/\d+)?,? en la run \d+")


def load(root: Path = ROOT) -> dict:
    data = json.loads((root / "docs" / "estado.json").read_text(encoding="utf-8"))
    for c in ("version_published", "version_in_development", "current_stage", "certification"):
        if c not in data:
            raise ValueError(f"docs/estado.json: falta «{c}»")
    for c in ("total", "failures", "commit", "run"):
        if c not in data["certification"]:
            raise ValueError(f"docs/estado.json: falta «certification.{c}»")
    return data


def current(root: Path) -> list[Path]:
    fs = [root / n for n in ("readme.md", "ROADMAP.md", "QUICKSTART.md", "CONTRIBUTING.md",
                             "PREREQUISITES.md", "CHANGELOG.md")]
    fs += sorted((root / "docs").glob("*.md")) + [root / "docs" / "index.mdx"]
    fs += sorted((root / "docs" / "plan").rglob("*.md"))
    return [f for f in fs if f.is_file()]


def check(root: Path = ROOT) -> list[str]:
    try:
        e = load(root)
    except (OSError, ValueError) as ex:
        return [str(ex)]
    errors: list[str] = []
    pub, dev, stage = e["version_published"], e["version_in_development"], e["current_stage"]
    cert = e["certification"]
    total = cert["total"]

    vrs = root / "kernel" / "src" / "version.rs"
    if vrs.is_file():
        # T-232: una preversión (2.2.0-alpha.N, 2.2.0-rc.N) cuenta como la versión en desarrollo.
        m = re.search(r'PORTIX_VERSION: &str = "(\d+\.\d+\.\d+)(-(?:alpha|rc)\.\d+)?"', vrs.read_text(encoding="utf-8"))
        code = (m[1] + (m[2] or "")) if m else "?"
        if not m or (m[1] not in (pub, dev)) or (m[2] and m[1] != dev):
            errors.append(f"kernel/src/version.rs: {code} no es ni {pub} ni {dev} ni una preversión de {dev}")

    def read(rel: str) -> str:
        p = root / rel
        return p.read_text(encoding="utf-8") if p.is_file() else ""

    readme = read("readme.md")
    if f"badge/versión-v{pub}-" not in readme:
        errors.append(f"readme.md: la insignia de versión no es v{pub}")
    if f"**Versión publicada:** v{pub}" not in readme:
        errors.append(f"readme.md: falta «**Versión publicada:** v{pub}»")
    if f"**En desarrollo:** {dev}" not in readme:
        errors.append(f"readme.md: falta «**En desarrollo:** {dev}»")
    if f"**Etapa en curso:** {stage}" not in readme:
        errors.append(f"readme.md: falta «**Etapa en curso:** {stage}»")
    if f"**{total}/{total}/{cert['failures']}**" not in readme or str(cert["run"]) not in readme:
        errors.append(f"readme.md: «Estado ahora» no cita {total}/{total}/{cert['failures']} ni el run {cert['run']}")
    roadmap = read("ROADMAP.md")
    for txt in (f"**Versión publicada:** {pub}", f"**en desarrollo:** {dev}",
                f"**etapa en curso:** {stage} "):
        if txt not in roadmap:
            errors.append(f"ROADMAP.md: falta «{txt.strip()}»")
    index = read("docs/index.mdx")
    if f"publicada es la **{pub}**" not in index or f"la **{dev}** está en desarrollo" not in index:
        errors.append(f"docs/index.mdx: no dice publicada {pub} y en desarrollo {dev}")

    plan = read("docs/plan/PLAN_MAESTRO.md")
    rows = re.findall(r"^\| \*\*([0A-F])\. [^|]*\|.*\| ([^|]*) \|$", plan, re.M)
    in_course = [n for n, est in rows if est.strip().startswith("en curso")]
    if rows and in_course != [stage]:
        errors.append(f"PLAN_MAESTRO §3: etapas en curso {in_course}, estado.json dice «{stage}»")

    cab = read("CHANGELOG.md").split("## [Sin publicar]", 1)[-1].split("\n### ", 1)[0]
    if f"**{total}/{total}/{cert['failures']}**" not in cab or str(cert["run"]) not in cab:
        errors.append(f"CHANGELOG.md [Sin publicar]: la cabecera no cita {total}/{total}/"
                       f"{cert['failures']} ni el run {cert['run']}")

    for f in current(root):
        rel = f.relative_to(root).as_posix()
        if rel in HISTORICAL:
            continue
        es_rfc = rel.startswith("docs/plan/rfc/")
        in_history = False
        for i, line in enumerate(f.read_text(encoding="utf-8").splitlines(), 1):
            if es_rfc and line.startswith("## "):
                in_history = line.strip() == "## Historial"
            if in_history and line.startswith("|"):
                continue
            for a, b, _ in TOTAL.findall(WITH_RUN.sub("", line)):
                if a == b and int(a) != total and 1000 <= int(a) <= 9999:
                    errors.append(f"{rel}:{i}: total «{a}/{b}» distinto del certificado ({total})")
    return errors


def main() -> int:
    errors = check()
    for e in errors:
        print(f"[FAIL] {e}")
    if errors:
        return 1
    d = load()
    print(f"[PASS] Estado: publicada {d['version_published']}, en desarrollo {d['version_in_development']}, "
          f"etapa {d['current_stage']}, certificado {d['certification']['total']}/"
          f"{d['certification']['total']} (run {d['certification']['run']})")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
