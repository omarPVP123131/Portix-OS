#!/usr/bin/env python3
"""Cada prueba SIN-SUSTRATO de test_posix cuelga de un ticket abierto (T-154, RFC-0014).

Una prueba `SIN-SUSTRATO` dice que en Portix falta el subsistema que comprueba. Para que
eso no sea un cajón sin dueño, cada una lleva en su mensaje el ticket que traerá ese
subsistema: `[TEST N] SIN-SUSTRATO (T-NNN): ...`. Este guion falla si:

  - una línea `[TEST N] SIN-SUSTRATO` no lleva `(T-NNN)`;
  - el ticket no existe en `docs/plan/TICKETS.md` o ya está «Hecho» (si el subsistema
    llegó, la prueba tiene que contar o volver a `PENDIENTE`);
  - las líneas de una misma prueba citan tickets distintos;
  - la tabla de `docs/PRUEBAS_PENDIENTES_TEST_POSIX.md` no da el mismo número de pruebas
    `SIN-SUSTRATO` que hay en el código.

Uso: python3 scripts/verificar_sin_sustrato.py [--resumen]
"""
from __future__ import annotations

import re
import sys
from collections import Counter
from pathlib import Path

RAIZ = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(Path(__file__).resolve().parent))
import posix_suite_sources  # noqa: E402  [T-270] test_posix partido en módulos

SRC = posix_suite_sources.SRC_REL
TICKETS = Path("docs/plan/TICKETS.md")
DOC = Path("docs/PRUEBAS_PENDIENTES_TEST_POSIX.md")

_LINEA = re.compile(r'\[TEST (\d+)\] SIN-SUSTRATO(?: \((T-\d{3})\))?:?')


def estados_tickets(raiz: Path) -> dict[str, str]:
    estados = {}
    for linea in (raiz / TICKETS).read_text(encoding="utf-8").splitlines():
        if re.match(r"^\| T-\d{3} \|", linea):
            celdas = [c.strip() for c in linea.strip().strip("|").split(" | ")]
            estados[celdas[0]] = celdas[4] if len(celdas) > 4 else ""
    return estados


def duenos(raiz: Path) -> tuple[dict[int, set], list[str]]:
    """{test: {tickets}} y errores de formato."""
    por_test: dict[int, set] = {}
    errores = []
    for fichero in posix_suite_sources.files(raiz):
        rel = fichero.relative_to(raiz)
        for i, linea in enumerate(fichero.read_text(encoding="utf-8", errors="replace").split("\n"), 1):
            for m in _LINEA.finditer(linea):
                n, t = int(m.group(1)), m.group(2)
                if t is None:
                    errores.append(f"{rel}:{i}: TEST {n} es SIN-SUSTRATO sin ticket (falta «(T-NNN)»)")
                    continue
                por_test.setdefault(n, set()).add(t)
    return por_test, errores


def recuento_doc(raiz: Path) -> int | None:
    m = re.search(r"^\| `SIN-SUSTRATO` \| (\d+) \|", (raiz / DOC).read_text(encoding="utf-8"), re.M)
    return int(m.group(1)) if m else None


def comprobar(raiz: Path = RAIZ) -> list[str]:
    estados = estados_tickets(raiz)
    por_test, errores = duenos(raiz)
    for n, ts in sorted(por_test.items()):
        if len(ts) > 1:
            errores.append(f"TEST {n}: sus líneas citan tickets distintos ({', '.join(sorted(ts))})")
        for t in sorted(ts):
            if t not in estados:
                errores.append(f"TEST {n}: {t} no existe en {TICKETS}")
            elif estados[t] == "Hecho":
                errores.append(f"TEST {n}: {t} ya está Hecho; la prueba debe contar o pasar a PENDIENTE")
    doc = recuento_doc(raiz)
    if doc is None:
        errores.append(f"{DOC}: falta la fila «| `SIN-SUSTRATO` | N |» de la tabla")
    elif doc != len(por_test):
        errores.append(f"{DOC}: la tabla dice {doc} SIN-SUSTRATO y el código tiene {len(por_test)}")
    return errores


def main() -> int:
    errores = comprobar()
    if "--resumen" in sys.argv:
        por_test, _ = duenos(RAIZ)
        c = Counter(t for ts in por_test.values() for t in ts)
        for t, k in sorted(c.items()):
            print(f"  {t}: {k}")
    for e in errores:
        print(f"[FAIL] {e}")
    if errores:
        print(f"SIN-SUSTRATO sin dueño válido: {len(errores)} problema(s)")
        return 1
    por_test, _ = duenos(RAIZ)
    print(f"[PASS] {len(por_test)} pruebas SIN-SUSTRATO, todas con un ticket abierto")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
