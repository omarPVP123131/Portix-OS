#!/usr/bin/env python3
"""Reglas de código de RFC-0024 que se pueden comprobar sin compilar.

Regla 8, cero avisos (T-096): el núcleo compila con `#![deny(warnings)]`, así que un aviso
nuevo rompe el build. Este guion falla si:

  - `kernel/src/main.rs` no lleva `#![deny(warnings)]` entre sus atributos de crate;
  - algún fichero de `kernel/src` vuelve a permitir todos los avisos (`allow(warnings)`,
    `#![warn(warnings)]`), lo que anularía la regla sin que el build lo diga.

Los `allow` de un aviso concreto (`allow(dead_code)`) siguen valiendo: nombran lo que
permiten y quedan a la vista.

Uso: python3 scripts/verificar_reglas.py
"""
from __future__ import annotations

import re
import sys
from pathlib import Path

RAIZ = Path(__file__).resolve().parents[1]
NUCLEO = Path("kernel/src")
MAIN = NUCLEO / "main.rs"

_DENY = re.compile(r"^#!\[deny\(([^)]*)\)\]")
_ANULA = re.compile(r"#!?\[(?:allow|warn|expect)\(([^)]*)\)\]")


def _sin_comentarios(linea: str) -> str:
    i = linea.find("//")
    return linea if i < 0 else linea[:i]


def atributos_de_crate(texto: str) -> list[str]:
    """Las líneas `#![...]` del principio del fichero (las de crate), sin comentarios."""
    atributos = []
    for linea in texto.splitlines():
        s = _sin_comentarios(linea).strip()
        if not s:
            continue
        if s.startswith("#!["):
            atributos.append(s)
            continue
        break
    return atributos


def comprobar_avisos(raiz: Path) -> list[str]:
    errores = []
    main = raiz / MAIN
    attrs = atributos_de_crate(main.read_text(encoding="utf-8"))
    if not any("warnings" in [x.strip() for x in m.group(1).split(",")]
               for a in attrs if (m := _DENY.match(a))):
        errores.append(f"{MAIN} no lleva #![deny(warnings)] entre sus atributos de crate "
                       "(RFC-0024, regla 8; T-096)")
    for f in sorted((raiz / NUCLEO).rglob("*.rs")):
        for n, linea in enumerate(f.read_text(encoding="utf-8").splitlines(), 1):
            for m in _ANULA.finditer(_sin_comentarios(linea)):
                if "warnings" in [x.strip() for x in m.group(1).split(",")]:
                    errores.append(f"{f.relative_to(raiz)}:{n}: {m.group(0)} anula #![deny(warnings)]; "
                                   "permite el aviso concreto, no todos")
    return errores


def comprobar(raiz: Path = RAIZ) -> list[str]:
    return comprobar_avisos(raiz)


def main() -> int:
    errores = comprobar()
    for e in errores:
        print(f"[FAIL] {e}")
    if errores:
        print(f"Reglas de RFC-0024 incumplidas: {len(errores)}")
        return 1
    print("[PASS] Reglas de RFC-0024: el núcleo compila con #![deny(warnings)] y nada lo anula")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
