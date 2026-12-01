#!/usr/bin/env python3
"""Cambia la versión de Portix en el código (núcleo, userland y scripts).

    python3 scripts/subir_version.py 2.1.1            # aplica
    python3 scripts/subir_version.py 2.1.1 --simular  # sólo enseña qué cambiaría
    python3 scripts/subir_version.py --comprobar      # ¿queda algún sello viejo?

La versión de referencia es `kernel/src/version.rs`. Un «sello» es la versión
que un programa imprime o declara (`v2.1.0`, `"2.1.0"`, `version = "2.1.0"`).
Las menciones históricas («[2.1.0]», «desde 2.1.0», «hasta 2.1.0», «en
2.1.0», «2.1.0:») se dejan como están: cuentan cuándo cambió algo.

No toca la documentación: README, CHANGELOG, ROADMAP y docs/ se revisan a mano
(scripts/verificar_changelog.py comprueba el CHANGELOG). `headless_runner.py`
lee la versión de `version.rs`, así que no lleva sellos.
"""
import argparse
import re
import subprocess
import sys
from pathlib import Path

RAIZ = Path(__file__).resolve().parent.parent
VERSION_RS = RAIZ / "kernel/src/version.rs"

# Ficheros con sellos: código y configuración, no documentación.
EXTENSIONES = {".rs", ".py", ".toml", ".sh", ".json", ".c", ".h", ".S", ".asm"}
EXCLUIR = ("docs/", "Cargo.lock", "scripts/subir_version.py", "scripts/test_subir_version.py")

# Una mención histórica: se respeta.
HISTORICA = re.compile(
    r"\[\s*{v}\s*\]|[Hh]asta (la )?v?{v}|[Dd]esde (la )?v?{v}|\b[Ee]n v?{v}\b|\(v?{v},|v?{v}:|"
    r"[Aa]ntes de v?{v}|previa a v?{v}"
)


def es_sello(linea: str, vieja: str) -> bool:
    """¿`linea` declara la versión `vieja` (y no es una mención histórica)?"""
    v = re.escape(vieja)
    if not re.search(rf"(?<![\d.]){v}(?![\d])", linea):
        return False
    return not re.search(HISTORICA.pattern.replace("{v}", v), linea)


def version_actual() -> str:
    m = re.search(r'PORTIX_VERSION: &str = "(\d+\.\d+\.\d+)"', VERSION_RS.read_text())
    if not m:
        sys.exit(f"no encuentro PORTIX_VERSION en {VERSION_RS}")
    return m.group(1)


def ficheros():
    salida = subprocess.run(["git", "ls-files"], cwd=RAIZ, capture_output=True, text=True, check=True).stdout
    for linea in salida.splitlines():
        p = Path(linea)
        if p.suffix in EXTENSIONES and not linea.startswith(EXCLUIR):
            yield RAIZ / p


def sellos(vieja: str):
    """(fichero, nº de línea, línea) con la versión `vieja` que no son históricas."""
    for f in ficheros():
        try:
            texto = f.read_bytes().decode("utf-8")
        except (UnicodeDecodeError, FileNotFoundError):
            continue
        for i, linea in enumerate(texto.splitlines(), 1):
            if es_sello(linea, vieja):
                yield f, i, linea


def aplicar(vieja: str, nueva: str, simular: bool) -> int:
    patron = re.compile(rf"(?<![\d.]){re.escape(vieja)}(?![\d])")
    ma, mi, pa = (int(x) for x in nueva.split("."))
    cambios = 0
    for f in ficheros():
        try:
            texto = f.read_bytes().decode("utf-8")
        except (UnicodeDecodeError, FileNotFoundError):
            continue
        lineas = texto.split("\n")
        tocado = False
        for i, linea in enumerate(lineas):
            if es_sello(linea, vieja):
                nueva_linea = patron.sub(nueva, linea)
                print(f"{f.relative_to(RAIZ)}:{i + 1}: {nueva_linea.strip()[:110]}")
                lineas[i] = nueva_linea
                tocado = True
                cambios += 1
        if f == VERSION_RS:
            for nombre, valor in (("MAJOR", ma), ("MINOR", mi), ("PATCH", pa)):
                for j, linea in enumerate(lineas):
                    if f"PORTIX_VERSION_{nombre}: u32 =" in linea:
                        lineas[j] = re.sub(r"= \d+;", f"= {valor};", linea)
                        tocado = True
        if tocado and not simular:
            f.write_bytes("\n".join(lineas).encode("utf-8"))
    return cambios


def main():
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("nueva", nargs="?", help="versión nueva (X.Y.Z)")
    ap.add_argument("--simular", action="store_true", help="no escribe nada")
    ap.add_argument("--comprobar", action="store_true", help="falla si queda un sello de otra versión 2.x")
    a = ap.parse_args()
    actual = version_actual()
    if a.comprobar:
        # Cualquier sello de una versión 2.x distinta de la actual es sospechoso.
        malos = []
        candidatas = set()
        for f in ficheros():
            try:
                candidatas |= set(re.findall(r"(?<![\d.])(2\.\d+\.\d+)(?![\d])", f.read_bytes().decode("utf-8")))
            except (UnicodeDecodeError, FileNotFoundError):
                pass
        tupla = lambda v: tuple(int(x) for x in v.split("."))
        # Sólo versiones ANTERIORES a la actual: 2.42/2.44 son binutils y git.
        for vieja in sorted(v for v in candidatas if tupla(v) < tupla(actual)):
            malos += [(f, i, l) for f, i, l in sellos(vieja) if f"v{vieja}" in l or f'"{vieja}"' in l or f" {vieja} " in l]
        for f, i, l in malos:
            print(f"[SELLO VIEJO] {f.relative_to(RAIZ)}:{i}: {l.strip()[:110]}")
        print(f"[{'FAIL' if malos else 'PASS'}] versión {actual}: {len(malos)} sellos de otras versiones")
        return 1 if malos else 0
    if not a.nueva or not re.fullmatch(r"\d+\.\d+\.\d+", a.nueva):
        ap.error("indica la versión nueva como X.Y.Z")
    if a.nueva == actual:
        print(f"el código ya es {actual}; nada que cambiar")
        return 0
    n = aplicar(actual, a.nueva, a.simular)
    print(f"{'[SIMULADO] ' if a.simular else ''}{actual} -> {a.nueva}: {n} líneas")
    if not a.simular:
        print("Siguiente: compilar (actualiza los Cargo.lock), CHANGELOG y documentación.")
    return 0


if __name__ == "__main__":
    sys.exit(main())
