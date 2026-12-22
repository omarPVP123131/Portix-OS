#!/usr/bin/env python3
"""[T-283] Cruces de la frontera de ABI (RFC-0005) en el serie de una pasada de la suite.

Cada proceso que usa la puerta de la otra personalidad deja una línea `[ABI] aviso:` en el
serie (`syscall/abi_gate.rs`, una por proceso y por imagen). La sonda de la frontera
(`border_check.py`) cruza a propósito: sus pids salen en la línea `[T058] pids a=… e=…` de
la misma pasada y no cuentan. Lo demás es un programa del sistema o de las pruebas que habla
la ABI que no es la suya: T-283 los quita todos antes de pasar a `strict`.

Uso: `abi_crossings.py SERIE [--annotate TITULO] [--strict]`. Imprime un resumen por programa;
con `--annotate`, una anotación de GitHub por programa; con `--strict`, sale con 1 si queda
alguno. `build/headless_serial.log` junta varias pasadas (`===== pasada …`): los pids se
repiten entre ellas, así que la sonda se descuenta pasada a pasada.
"""
from __future__ import annotations

import argparse
import re
import sys
from collections import OrderedDict
from pathlib import Path

PASS_RE = re.compile(r"^===== pasada .*=====$", re.M)
PIDS_RE = re.compile(r"\[T058\] pids a=(\d+) b=(\d+) c=(\d+) d=(\d+) e=(\d+)")
WARNING_RE = re.compile(
    r"\[ABI\] aviso: pid=(\d+) \(([^)]*)\) personalidad (portix|linux) uso la puerta (syscall|int 0x80) "
    r"\(nr (\d+)\): (permitida|ENOSYS) \(modo (watch|strict)\)")


def split_passes(text: str) -> list[str]:
    """Trozos del serie, uno por pasada (el texto anterior a la primera marca, si lo hay, también)."""
    parts = PASS_RE.split(text)
    return [p for p in parts if p.strip()]


def crossings(text: str) -> list[dict[str, str]]:
    """Los avisos de cruce que no son de la sonda de la frontera, en orden de aparición."""
    found = []
    for chunk in split_passes(text):
        probe = set()
        for m in PIDS_RE.finditer(chunk):
            probe.update(m.groups())
        for m in WARNING_RE.finditer(chunk):
            pid, name, abi, gate, nr, result, mode = m.groups()
            if pid in probe:
                continue
            found.append({"pid": pid, "name": name, "abi": abi, "gate": gate, "nr": nr,
                          "result": result, "mode": mode})
    return found


def by_program(found: list[dict[str, str]]) -> "OrderedDict[tuple[str, str, str], dict]":
    """Agrupa por (programa, personalidad, puerta): cuántos procesos y qué números abrieron el cruce."""
    groups: "OrderedDict[tuple[str, str, str], dict]" = OrderedDict()
    for c in found:
        key = (c["name"], c["abi"], c["gate"])
        g = groups.setdefault(key, {"processes": 0, "numbers": [], "results": set()})
        g["processes"] += 1
        if c["nr"] not in g["numbers"]:
            g["numbers"].append(c["nr"])
        g["results"].add(c["result"])
    return groups


def summary_lines(found: list[dict[str, str]]) -> list[str]:
    lines = []
    for (name, abi, gate), g in by_program(found).items():
        lines.append(f"{name}: personalidad {abi} por la puerta {gate}, {g['processes']} proceso(s), "
                     f"nr {','.join(g['numbers'])} ({'/'.join(sorted(g['results']))})")
    return lines


def main(argv: list[str] | None = None) -> int:
    ap = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    ap.add_argument("serial", type=Path)
    ap.add_argument("--annotate", metavar="TITULO", help="una anotación ::warning por programa")
    ap.add_argument("--strict", action="store_true", help="sale con 1 si cruza algún programa fuera de la sonda")
    args = ap.parse_args(argv)
    if not args.serial.is_file():
        print(f"sin {args.serial}")
        return 0
    text = args.serial.read_text(encoding="utf-8", errors="replace").replace("\r", "")
    found = crossings(text)
    lines = summary_lines(found)
    print(f"[T-283] cruces fuera de la sonda de la frontera: {len(found)} proceso(s), {len(lines)} programa(s)")
    for line in lines:
        print(f"  {line}")
        if args.annotate:
            print(f"::warning title={args.annotate}::{line[:300]}")
    return 1 if args.strict and found else 0


if __name__ == "__main__":
    sys.exit(main())
