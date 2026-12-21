#!/usr/bin/env python3
"""Las fases más lentas de build.py, a partir de su salida (CI).

build.py marca cada fase con «=== NOMBRE  (T s) ===», donde T es el tiempo desde
el inicio. Uso: python3 scripts/ci_build_phases.py salida.txt [N]  ->  una línea
«fase 12.3 s · otra 8.1 s · …» con las N más lentas (por defecto 4).
Con --cargo: cuántos crates compiló y descargó cargo (con o sin color).
"""
import re
import sys


def phases(text):
    marks = [(m.group(1).strip(), float(m.group(2)))
              for m in re.finditer(r"=== (.+?)\s+\(([\d.]+)s\) ===", text)]
    return [(name, t_sig - t) for (name, t), (_, t_sig) in zip(marks, marks[1:])]


def cargo(text):
    """(compilados, descargados) de la salida de cargo, con o sin color ANSI."""
    clean = re.sub(r"\x1b\[[0-9;]*m", "", text)
    compiled = re.findall(r"^\s*Compiling (\S+) v[0-9]", clean, re.M)
    downloaded = re.findall(r"^\s*Downloaded (\S+) v[0-9]", clean, re.M)
    return compiled, downloaded


def main(argv):
    text = open(argv[1], encoding="utf-8", errors="replace").read()
    if len(argv) > 2 and argv[2] == "--cargo":
        compiled, downloaded = cargo(text)
        print(f"{len(compiled)} crates compilados ({', '.join(compiled[:8])}{'…' if len(compiled) > 8 else ''}),"
              f" {len(downloaded)} descargados")
        return
    n = int(argv[2]) if len(argv) > 2 else 4
    slow = sorted(phases(text), key=lambda f: -f[1])[:n]
    print(" · ".join(f"{name.lower()[:40]} {d:.0f} s" for name, d in slow) or "sin fases")


if __name__ == "__main__":
    main(sys.argv)
