#!/usr/bin/env python3
"""Las fases más lentas de build.py, a partir de su salida (CI).

build.py marca cada fase con «=== NOMBRE  (T s) ===», donde T es el tiempo desde
el inicio. Uso: python3 scripts/ci_fases_build.py salida.txt [N]  ->  una línea
«fase 12.3 s · otra 8.1 s · …» con las N más lentas (por defecto 4).
Con --cargo: cuántos crates compiló y descargó cargo (con o sin color).
"""
import re
import sys


def fases(texto):
    marcas = [(m.group(1).strip(), float(m.group(2)))
              for m in re.finditer(r"=== (.+?)\s+\(([\d.]+)s\) ===", texto)]
    return [(nombre, t_sig - t) for (nombre, t), (_, t_sig) in zip(marcas, marcas[1:])]


def cargo(texto):
    """(compilados, descargados) de la salida de cargo, con o sin color ANSI."""
    limpio = re.sub(r"\x1b\[[0-9;]*m", "", texto)
    compilados = re.findall(r"^\s*Compiling (\S+) v[0-9]", limpio, re.M)
    descargados = re.findall(r"^\s*Downloaded (\S+) v[0-9]", limpio, re.M)
    return compilados, descargados


def main(argv):
    texto = open(argv[1], encoding="utf-8", errors="replace").read()
    if len(argv) > 2 and argv[2] == "--cargo":
        compilados, descargados = cargo(texto)
        print(f"{len(compilados)} crates compilados ({', '.join(compilados[:8])}{'…' if len(compilados) > 8 else ''}),"
              f" {len(descargados)} descargados")
        return
    if len(argv) > 2 and argv[2] == "--motivos":
        # Con CARGO_LOG=cargo::compiler::fingerprint=info, cargo explica
        # por qué una unidad está obsoleta («stale: ...», «dirty: ...»).
        limpio = re.sub(r"\x1b\[[0-9;]*m", "", texto)
        vistos = []
        for l in limpio.splitlines():
            m = re.search(r"(stale|dirty)\b.*", l)
            if m and m.group(0)[:160] not in vistos:
                vistos.append(m.group(0)[:160])
        for v in vistos[:6]:
            print(v)
        return
    n = int(argv[2]) if len(argv) > 2 else 4
    lentas = sorted(fases(texto), key=lambda f: -f[1])[:n]
    print(" · ".join(f"{nombre.lower()[:40]} {d:.0f} s" for nombre, d in lentas) or "sin fases")


if __name__ == "__main__":
    main(sys.argv)
