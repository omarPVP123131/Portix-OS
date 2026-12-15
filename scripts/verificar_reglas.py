#!/usr/bin/env python3
"""Reglas de código de RFC-0024 que se pueden comprobar sin compilar.

Regla 8, cero avisos: el núcleo (T-096) y el cargador UEFI (T-218) compilan con
`#![deny(warnings)]`, así que un aviso nuevo rompe el build. Este guion falla si, en cada uno:

  - su `main.rs` no lleva `#![deny(warnings)]` entre sus atributos de crate;
  - algún fichero de su `src` vuelve a permitir todos los avisos (`allow(warnings)`,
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
CARGADOR = Path("boot/efi/src")
# (directorio de fuentes, ticket que puso la regla)
CRATES = ((NUCLEO, "T-096"), (CARGADOR, "T-218"))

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
    for src, ticket in CRATES:
        errores += _comprobar_crate(raiz, src, ticket)
    return errores


def _comprobar_crate(raiz: Path, src: Path, ticket: str) -> list[str]:
    errores = []
    main = src / "main.rs"
    attrs = atributos_de_crate((raiz / main).read_text(encoding="utf-8"))
    if not any("warnings" in [x.strip() for x in m.group(1).split(",")]
               for a in attrs if (m := _DENY.match(a))):
        errores.append(f"{main} no lleva #![deny(warnings)] entre sus atributos de crate "
                       f"(RFC-0024, regla 8; {ticket})")
    for f in sorted((raiz / src).rglob("*.rs")):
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
    print("[PASS] Reglas de RFC-0024: el núcleo y el cargador UEFI compilan con #![deny(warnings)] y nada lo anula")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
