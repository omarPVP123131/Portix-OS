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

Uso: python3 scripts/check_no_substrate.py [--summary]
"""
from __future__ import annotations

import re
import sys
from collections import Counter
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(Path(__file__).resolve().parent))
import posix_suite_sources  # noqa: E402  [T-270] test_posix partido en módulos

SRC = posix_suite_sources.SRC_REL
TICKETS = Path("docs/plan/TICKETS.md")
DOC = Path("docs/PRUEBAS_PENDIENTES_TEST_POSIX.md")

_LINE = re.compile(r'\[TEST (\d+)\] SIN-SUSTRATO(?: \((T-\d{3})\))?:?')


def states_tickets(root: Path) -> dict[str, str]:
    states = {}
    for line in (root / TICKETS).read_text(encoding="utf-8").splitlines():
        if re.match(r"^\| T-\d{3} \|", line):
            cells = [c.strip() for c in line.strip().strip("|").split(" | ")]
            states[cells[0]] = cells[4] if len(cells) > 4 else ""
    return states


def owners(root: Path) -> tuple[dict[int, set], list[str]]:
    """{test: {tickets}} y errores de formato."""
    by_test: dict[int, set] = {}
    errors = []
    for file in posix_suite_sources.files(root):
        rel = file.relative_to(root)
        for i, line in enumerate(file.read_text(encoding="utf-8", errors="replace").split("\n"), 1):
            for m in _LINE.finditer(line):
                n, t = int(m.group(1)), m.group(2)
                if t is None:
                    errors.append(f"{rel}:{i}: TEST {n} es SIN-SUSTRATO sin ticket (falta «(T-NNN)»)")
                    continue
                by_test.setdefault(n, set()).add(t)
    return by_test, errors


def tally_doc(root: Path) -> int | None:
    m = re.search(r"^\| `SIN-SUSTRATO` \| (\d+) \|", (root / DOC).read_text(encoding="utf-8"), re.M)
    return int(m.group(1)) if m else None


def check(root: Path = ROOT) -> list[str]:
    states = states_tickets(root)
    by_test, errors = owners(root)
    for n, ts in sorted(by_test.items()):
        if len(ts) > 1:
            errors.append(f"TEST {n}: sus líneas citan tickets distintos ({', '.join(sorted(ts))})")
        for t in sorted(ts):
            if t not in states:
                errors.append(f"TEST {n}: {t} no existe en {TICKETS}")
            elif states[t] == "Hecho":
                errors.append(f"TEST {n}: {t} ya está Hecho; la prueba debe contar o pasar a PENDIENTE")
    doc = tally_doc(root)
    if doc is None:
        errors.append(f"{DOC}: falta la fila «| `SIN-SUSTRATO` | N |» de la tabla")
    elif doc != len(by_test):
        errors.append(f"{DOC}: la tabla dice {doc} SIN-SUSTRATO y el código tiene {len(by_test)}")
    return errors


def main() -> int:
    errors = check()
    if "--summary" in sys.argv:
        by_test, _ = owners(ROOT)
        c = Counter(t for ts in by_test.values() for t in ts)
        for t, k in sorted(c.items()):
            print(f"  {t}: {k}")
    for e in errors:
        print(f"[FAIL] {e}")
    if errors:
        print(f"SIN-SUSTRATO sin dueño válido: {len(errors)} problema(s)")
        return 1
    by_test, _ = owners(ROOT)
    print(f"[PASS] {len(by_test)} pruebas SIN-SUSTRATO, todas con un ticket abierto")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
