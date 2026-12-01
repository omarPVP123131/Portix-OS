#!/usr/bin/env python3
"""Las fases más lentas de build.py, a partir de su salida (CI).

build.py marca cada fase con «=== NOMBRE  (T s) ===», donde T es el tiempo desde
el inicio. Uso: python3 scripts/ci_fases_build.py salida.txt [N]  ->  una línea
«fase 12.3 s · otra 8.1 s · …» con las N más lentas (por defecto 4).
"""
import re
import sys


def fases(texto):
    marcas = [(m.group(1).strip(), float(m.group(2)))
              for m in re.finditer(r"=== (.+?)\s+\(([\d.]+)s\) ===", texto)]
    return [(nombre, t_sig - t) for (nombre, t), (_, t_sig) in zip(marcas, marcas[1:])]


def main(argv):
    texto = open(argv[1], encoding="utf-8", errors="replace").read()
    n = int(argv[2]) if len(argv) > 2 else 4
    lentas = sorted(fases(texto), key=lambda f: -f[1])[:n]
    print(" · ".join(f"{nombre.lower()[:40]} {d:.0f} s" for nombre, d in lentas) or "sin fases")


if __name__ == "__main__":
    main(sys.argv)
