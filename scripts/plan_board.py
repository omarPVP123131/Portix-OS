#!/usr/bin/env python3
"""Genera el tablero del plan (RFC y tickets) desde docs/plan/ (RFC-0001).

El repo es la fuente de verdad: este script lee `docs/plan/TICKETS.md` y las
cabeceras de `docs/plan/rfc/RFC-*.md` y escribe `build/tablero/tickets.csv` y
`build/tablero/rfc.csv`, que son los que se cargan en la hoja de Google Sheets.
Con `--json` imprime las filas en JSON (para subirlas por la API de Sheets).
Con `--check` solo valida: cada ticket con una RFC existente y un estado
válido, y que una RFC no aprobada no tenga tickets «Listo»/«En curso».
"""
import csv, json, re, sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
PLAN = ROOT / "docs" / "plan"
STATES = {"Hecho", "En curso", "Listo", "Bloqueado", "En espera", "Usuario"}
COLS_T = ["ID", "Título", "RFC", "Etapa", "Estado", "Prioridad", "Criterio de hecho", "Origen"]
COLS_R = ["RFC", "Título", "Estado", "Etapa", "Depende de", "Tickets", "Fichero"]


def clean_up(s: str) -> str:
    return re.sub(r"\*\*|`", "", s).strip()


def tickets():
    rows = []
    for line in (PLAN / "TICKETS.md").read_text(encoding="utf-8").splitlines():
        if not re.match(r"^\| T-\d{3} \|", line):
            continue
        cells = [c.strip() for c in line.strip().strip("|").split(" | ")]
        if len(cells) != len(COLS_T):
            raise SystemExit(f"TICKETS.md: {len(cells)} columnas en {cells[0]}")
        rows.append(dict(zip(COLS_T, (clean_up(c) for c in cells))))
    return rows


def rfcs():
    rows = []
    for f in sorted((PLAN / "rfc").glob("RFC-*.md")):
        text = f.read_text(encoding="utf-8")
        title = text.splitlines()[0]
        m = re.match(r"# RFC-(\d{4}) · (.+)", title)
        if not m:
            raise SystemExit(f"{f.name}: título sin el formato «# RFC-NNNN · Título»")
        field = lambda n: clean_up((re.search(rf"^- \*\*{n}:\*\* (.+)$", text, re.M) or [None, ""])[1])
        rows.append({"RFC": m[1], "Título": clean_up(m[2]), "Estado": field("Estado"),
                      "Etapa": field("Etapa"), "Depende de": field("Depende de"),
                      "Tickets": field("Tickets"), "Fichero": f"docs/plan/rfc/{f.name}"})
    return rows


def decisions():
    """Tabla de la sección 5 del plan maestro: decisiones pendientes del usuario."""
    text = (PLAN / "PLAN_MAESTRO.md").read_text(encoding="utf-8")
    section = text.split("## 5.", 1)[1].split("\n## ", 1)[0]
    rows = [["Estado", "# o fecha", "Decisión", "RFC", "Desbloquea"]]
    state = ""
    for line in section.splitlines():
        if line.startswith("### "):
            state = line[4:].strip()
        elif re.match(r"^\| (\d+|\d{4}-\d\d-\d\d) \|", line):
            rows.append([state] + [clean_up(c) for c in line.strip().strip("|").split(" | ")])
    return rows


def summary(ts, rs):
    from collections import Counter
    rows = [["Qué", "Cuántos"]]
    rows += [[f"Tickets · {k}", str(v)] for k, v in sorted(Counter(t["Estado"] for t in ts).items())]
    rows += [[f"Tickets · {k}", str(v)] for k, v in sorted(Counter(t["Prioridad"] for t in ts).items())]
    rows += [[f"RFC · {k}", str(v)] for k, v in sorted(Counter(r["Estado"].split(" (")[0] for r in rs).items())]
    return rows


# Plantilla v2 de RFC (T-141): campos de la ficha y secciones obligatorias, en este orden.
FIELDS_RFC = ["Estado", "Etapa", "Depende de", "Tickets", "Sustituye / absorbe", "Creada"]
SECTIONS_RFC = ["Resumen", "Problema", ("Propuesta", "Decisión vigente"), "Preguntas para el usuario",
                 "Decisiones", "Criterio de aceptación", "Historial"]


def check_template(ids_tickets):
    errors = []
    for f in sorted((PLAN / "rfc").glob("RFC-*.md")):
        text = f.read_text(encoding="utf-8")
        for c in FIELDS_RFC:
            if not re.search(rf"^- \*\*{re.escape(c)}:\*\* ", text, re.M):
                errors.append(f"{f.name}: falta el campo «{c}»")
        titles = re.findall(r"^## (.+)$", text, re.M)
        pos = []
        for s in SECTIONS_RFC:
            alts = s if isinstance(s, tuple) else (s,)
            i = next((k for k, t in enumerate(titles) if t.startswith(alts)), None)
            if sum(t.startswith(alts) for t in titles) > 1:
                errors.append(f"{f.name}: sección «{' | '.join(alts)}» repetida")
            if i is None:
                errors.append(f"{f.name}: falta la sección «{' | '.join(alts)}»")
            else:
                pos.append(i)
        if pos != sorted(pos):
            errors.append(f"{f.name}: secciones obligatorias fuera de orden")
        summary = text.split("## Resumen", 1)[-1].split("\n## ", 1)[0].strip()
        if not summary or summary.count("\n") > 3:
            errors.append(f"{f.name}: el resumen debe tener entre 1 y 3 líneas")
        m = re.search(r"^- \*\*Tickets:\*\* (.+)$", text, re.M)
        if m:
            nums = [int(x) for x in re.findall(r"T-(\d{3})", m[1])]
            for a, b in re.findall(r"T-(\d{3}) ?… ?T-(\d{3})", m[1]):
                nums += range(int(a), int(b) + 1)
            for n in sorted(set(nums)):
                if f"T-{n:03d}" not in ids_tickets:
                    errors.append(f"{f.name}: cita T-{n:03d}, que no está en TICKETS.md")
    return errors


def check_tally(ts, rs):
    """La línea «**Tickets:** N en TICKETS.md: …» del plan maestro tiene que cuadrar con TICKETS.md."""
    from collections import Counter
    text = (PLAN / "PLAN_MAESTRO.md").read_text(encoding="utf-8")
    m = re.search(r"\*\*Tickets:\*\* (\d+) en .*?: (\d+) hechos, (\d+) listos, (\d+) en espera de su etapa,\s*"
                  r"(\d+) del usuario y (ninguno|\d+) bloqueados?", text, re.S)
    if not m:
        return ["PLAN_MAESTRO: no encuentro la línea de recuento «**Tickets:** N en TICKETS.md: …»"]
    c = Counter(t["Estado"] for t in ts)
    real = [len(ts), c["Hecho"], c["Listo"], c["En espera"], c["Usuario"], c["Bloqueado"]]
    said = [int(x) for x in m.groups()[:5]] + [0 if m[6] == "ninguno" else int(m[6])]
    if real != said:
        return [f"PLAN_MAESTRO: el recuento dice {said} y TICKETS.md da {real} "
                "(total, hechos, listos, en espera, usuario, bloqueados)"]
    return []


def check(ts, rs):
    errors = check_template({t["ID"] for t in ts}) + check_tally(ts, rs)
    by_num = {r["RFC"]: r for r in rs}
    seen = set()
    for t in ts:
        if t["ID"] in seen:
            errors.append(f"{t['ID']} repetido")
        seen.add(t["ID"])
        if t["Estado"] not in STATES:
            errors.append(f"{t['ID']}: estado «{t['Estado']}» no válido")
        r = by_num.get(t["RFC"])
        if r is None:
            errors.append(f"{t['ID']}: RFC-{t['RFC']} no existe")
        elif t["Estado"] in ("Listo", "En curso") and not r["Estado"].startswith("Aprobada"):
            errors.append(f"{t['ID']}: «{t['Estado']}» con RFC-{t['RFC']} sin aprobar ({r['Estado'][:30]})")
    return errors


# Zona del calendario del usuario: las fechas del plan son las suyas (RFC-0001, T-055).
USER_TIMEZONE = "America/Mexico_City"

COLS_H = ["Sincronizado", "Commit", "Tickets", "Hecho", "Listo", "En espera", "Usuario", "RFC aprobadas"]


def history(ts, rs):
    """Fila que cada sincronización añade a la pestaña «Historial» (T-148).

    No se guardan copias del tablero: la historia completa es git; esta fila deja
    en la hoja cuándo y desde qué commit se sincronizó y cómo estaba el plan.
    """
    import datetime
    import subprocess

    commit = subprocess.run(["git", "-C", str(ROOT), "rev-parse", "--short", "HEAD"],
                            capture_output=True, text=True).stdout.strip()
    dirty = subprocess.run(["git", "-C", str(ROOT), "status", "--porcelain", "docs/plan"],
                           capture_output=True, text=True).stdout.strip()
    count = lambda e: sum(1 for t in ts if t["Estado"] == e)  # noqa: E731
    # La fecha es la del calendario del usuario (America/Mexico_City, RFC-0001), no la del reloj
    # en UTC de la máquina que sincroniza; PORTIX_DATE la fija a mano si hace falta.
    import os
    from zoneinfo import ZoneInfo
    date = os.environ.get("PORTIX_DATE") or datetime.datetime.now(ZoneInfo(USER_TIMEZONE)).date().isoformat()
    return [date, commit + ("+cambios" if dirty else ""), len(ts),
            count("Hecho"), count("Listo"), count("En espera"), count("Usuario"),
            sum(1 for r in rs if r["Estado"].startswith("Aprobada"))]


def main():
    ts, rs = tickets(), rfcs()
    errors = check(ts, rs)
    if "--check" in sys.argv:
        for e in errors:
            print("[FAIL]", e)
        print("[PASS] Plan: %d tickets y %d RFC coherentes" % (len(ts), len(rs)) if not errors else "")
        return 1 if errors else 0
    if errors:
        for e in errors:
            print("[FAIL]", e, file=sys.stderr)
        return 1
    if "--json" in sys.argv:
        print(json.dumps({"tickets": [COLS_T] + [[t[c] for c in COLS_T] for t in ts],
                          "rfc": [COLS_R] + [[r[c] for c in COLS_R] for r in rs],
                          "decisiones": decisions(), "resumen": summary(ts, rs),
                          "historial": [COLS_H, history(ts, rs)]},
                         ensure_ascii=False))
        return 0
    out = ROOT / "build" / "tablero"
    out.mkdir(parents=True, exist_ok=True)
    for name, cols, rows in (("tickets", COLS_T, ts), ("rfc", COLS_R, rs)):
        with open(out / f"{name}.csv", "w", newline="", encoding="utf-8") as fh:
            w = csv.DictWriter(fh, fieldnames=cols)
            w.writeheader()
            w.writerows(rows)
    print(f"{len(ts)} tickets y {len(rs)} RFC en {out}")
    return 0


if __name__ == "__main__":
    sys.exit(main())
