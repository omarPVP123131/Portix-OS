#!/usr/bin/env python3
"""Genera el tablero del plan (RFC y tickets) desde docs/plan/ (RFC-0001).

El repo es la fuente de verdad: este script lee `docs/plan/TICKETS.md` y las
cabeceras de `docs/plan/rfc/RFC-*.md` y escribe `build/tablero/tickets.csv` y
`build/tablero/rfc.csv`, que son los que se cargan en la hoja de Google Sheets.
Con `--json` imprime las filas en JSON (para subirlas por la API de Sheets).
Con `--comprobar` solo valida: cada ticket con una RFC existente y un estado
válido, y que una RFC no aprobada no tenga tickets «Listo»/«En curso».
"""
import csv, json, re, sys
from pathlib import Path

RAIZ = Path(__file__).resolve().parent.parent
PLAN = RAIZ / "docs" / "plan"
ESTADOS = {"Hecho", "En curso", "Listo", "Bloqueado", "En espera", "Usuario"}
COLS_T = ["ID", "Título", "RFC", "Etapa", "Estado", "Prioridad", "Criterio de hecho", "Origen"]
COLS_R = ["RFC", "Título", "Estado", "Etapa", "Depende de", "Tickets", "Fichero"]


def limpiar(s: str) -> str:
    return re.sub(r"\*\*|`", "", s).strip()


def tickets():
    filas = []
    for linea in (PLAN / "TICKETS.md").read_text(encoding="utf-8").splitlines():
        if not re.match(r"^\| T-\d{3} \|", linea):
            continue
        celdas = [c.strip() for c in linea.strip().strip("|").split(" | ")]
        if len(celdas) != len(COLS_T):
            raise SystemExit(f"TICKETS.md: {len(celdas)} columnas en {celdas[0]}")
        filas.append(dict(zip(COLS_T, (limpiar(c) for c in celdas))))
    return filas


def rfcs():
    filas = []
    for f in sorted((PLAN / "rfc").glob("RFC-*.md")):
        texto = f.read_text(encoding="utf-8")
        titulo = texto.splitlines()[0]
        m = re.match(r"# RFC-(\d{4}) · (.+)", titulo)
        if not m:
            raise SystemExit(f"{f.name}: título sin el formato «# RFC-NNNN · Título»")
        campo = lambda n: limpiar((re.search(rf"^- \*\*{n}:\*\* (.+)$", texto, re.M) or [None, ""])[1])
        filas.append({"RFC": m[1], "Título": limpiar(m[2]), "Estado": campo("Estado"),
                      "Etapa": campo("Etapa"), "Depende de": campo("Depende de"),
                      "Tickets": campo("Tickets"), "Fichero": f"docs/plan/rfc/{f.name}"})
    return filas


def decisiones():
    """Tabla de la sección 5 del plan maestro: decisiones pendientes del usuario."""
    texto = (PLAN / "PLAN_MAESTRO.md").read_text(encoding="utf-8")
    seccion = texto.split("## 5.", 1)[1].split("\n## ", 1)[0]
    filas = [["Estado", "# o fecha", "Decisión", "RFC", "Desbloquea"]]
    estado = ""
    for linea in seccion.splitlines():
        if linea.startswith("### "):
            estado = linea[4:].strip()
        elif re.match(r"^\| (\d+|\d{4}-\d\d-\d\d) \|", linea):
            filas.append([estado] + [limpiar(c) for c in linea.strip().strip("|").split(" | ")])
    return filas


def resumen(ts, rs):
    from collections import Counter
    filas = [["Qué", "Cuántos"]]
    filas += [[f"Tickets · {k}", str(v)] for k, v in sorted(Counter(t["Estado"] for t in ts).items())]
    filas += [[f"Tickets · {k}", str(v)] for k, v in sorted(Counter(t["Prioridad"] for t in ts).items())]
    filas += [[f"RFC · {k}", str(v)] for k, v in sorted(Counter(r["Estado"].split(" (")[0] for r in rs).items())]
    return filas


def comprobar(ts, rs):
    errores = []
    por_num = {r["RFC"]: r for r in rs}
    vistos = set()
    for t in ts:
        if t["ID"] in vistos:
            errores.append(f"{t['ID']} repetido")
        vistos.add(t["ID"])
        if t["Estado"] not in ESTADOS:
            errores.append(f"{t['ID']}: estado «{t['Estado']}» no válido")
        r = por_num.get(t["RFC"])
        if r is None:
            errores.append(f"{t['ID']}: RFC-{t['RFC']} no existe")
        elif t["Estado"] in ("Listo", "En curso") and not r["Estado"].startswith("Aprobada"):
            errores.append(f"{t['ID']}: «{t['Estado']}» con RFC-{t['RFC']} sin aprobar ({r['Estado'][:30]})")
    return errores


def main():
    ts, rs = tickets(), rfcs()
    errores = comprobar(ts, rs)
    if "--comprobar" in sys.argv:
        for e in errores:
            print("[FAIL]", e)
        print("[PASS] Plan: %d tickets y %d RFC coherentes" % (len(ts), len(rs)) if not errores else "")
        return 1 if errores else 0
    if errores:
        for e in errores:
            print("[FAIL]", e, file=sys.stderr)
        return 1
    if "--json" in sys.argv:
        print(json.dumps({"tickets": [COLS_T] + [[t[c] for c in COLS_T] for t in ts],
                          "rfc": [COLS_R] + [[r[c] for c in COLS_R] for r in rs],
                          "decisiones": decisiones(), "resumen": resumen(ts, rs)},
                         ensure_ascii=False))
        return 0
    out = RAIZ / "build" / "tablero"
    out.mkdir(parents=True, exist_ok=True)
    for nombre, cols, filas in (("tickets", COLS_T, ts), ("rfc", COLS_R, rs)):
        with open(out / f"{nombre}.csv", "w", newline="", encoding="utf-8") as fh:
            w = csv.DictWriter(fh, fieldnames=cols)
            w.writeheader()
            w.writerows(filas)
    print(f"{len(ts)} tickets y {len(rs)} RFC en {out}")
    return 0


if __name__ == "__main__":
    sys.exit(main())
