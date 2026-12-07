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

Freno de versiones (RFC-0003, T-142), también con --simular:

- **Menor** (2.2.0 → 2.3.0): solo si están en «Hecho» todos los tickets de las etapas que cierra esa
  versión (`ETAPAS_DE_VERSION`). Una menor que no cierra etapa es una línea de producto: hay que
  decir cuál con `--producto NNNN`; la etapa B tiene que estar cerrada y todos los tickets de esa RFC
  hechos.
- **Mayor** (2.x → 3.0.0): además de lo anterior, `--rompe NNNN` con una RFC aprobada que justifique
  romper la ABI nativa o el formato en disco. La ABI de Linux no se rompe nunca.
- **Parche** (2.2.0 → 2.2.1): sin freno; solo lleva arreglos.

    python3 scripts/subir_version.py 2.2.0 --simular    # dice qué tickets faltan
"""
import argparse
import importlib.util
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


# Qué etapas del plan cierra cada versión menor (RFC-0003, «Mapa»). F es «la menor siguiente» a E:
# se añade aquí cuando se sepa si E sale como 3.0.0 o como 2.6.0.
ETAPAS_DE_VERSION = {"2.2": ["0", "A"], "2.3": ["B"], "2.4": ["C"], "2.5": ["D"], "3.0": ["E"]}


def _tablero():
    spec = importlib.util.spec_from_file_location("tablero", RAIZ / "scripts" / "tablero.py")
    mod = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(mod)
    return mod


def freno(actual: str, nueva: str, tickets, rfcs, producto=None, rompe=None) -> list:
    """Motivos por los que no se puede pasar de `actual` a `nueva`; lista vacía si se puede."""
    a = tuple(int(x) for x in actual.split("."))
    n = tuple(int(x) for x in nueva.split("."))
    if n <= a:
        return [f"{nueva} no es mayor que {actual}"]
    if n[0] == a[0] and n[1] == a[1]:
        return []  # parche: solo arreglos
    motivos = []
    aprobada = {r["RFC"]: r["Estado"].startswith("Aprobada") for r in rfcs}
    abiertos = lambda etapas: [t["ID"] for t in tickets if t["Etapa"] in etapas and t["Estado"] != "Hecho"]
    if n[0] > a[0]:
        if n[1] != 0 or n[2] != 0:
            motivos.append(f"una versión mayor empieza en {n[0]}.0.0")
        if not rompe:
            motivos.append("una versión mayor exige --rompe NNNN: la RFC aprobada que rompe la ABI nativa o el formato en disco")
        elif not aprobada.get(rompe):
            motivos.append(f"RFC-{rompe} no existe o no está aprobada")
    elif n[2] != 0:
        motivos.append(f"una versión menor empieza en {n[0]}.{n[1]}.0")
    etapas = ETAPAS_DE_VERSION.get(f"{n[0]}.{n[1]}")
    if etapas:
        faltan = abiertos(etapas)
        if faltan:
            motivos.append(f"la {nueva} cierra la etapa {' y '.join(etapas)} y quedan {len(faltan)} tickets sin «Hecho»: "
                           + ", ".join(faltan))
    elif not producto:
        motivos.append(f"la {nueva} no cierra ninguna etapa (ETAPAS_DE_VERSION): si es una línea de producto, "
                       "dila con --producto NNNN")
    else:
        if abiertos(["B"]):
            motivos.append("una línea de producto sale después de cerrar la etapa B y B tiene tickets abiertos")
        if not aprobada.get(producto):
            motivos.append(f"RFC-{producto} no existe o no está aprobada")
        suyos = [t["ID"] for t in tickets if t["RFC"] == producto and t["Estado"] != "Hecho"]
        if suyos:
            motivos.append(f"RFC-{producto} tiene tickets sin «Hecho»: " + ", ".join(suyos))
    return motivos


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
    ap.add_argument("--producto", metavar="NNNN", help="RFC de la línea de producto que justifica una menor sin etapa")
    ap.add_argument("--rompe", metavar="NNNN", help="RFC aprobada que justifica una versión mayor")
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
    tab = _tablero()
    motivos = freno(actual, a.nueva, tab.tickets(), tab.rfcs(), a.producto, a.rompe)
    if motivos:
        for m in motivos:
            print(f"[FRENO] {m}")
        print(f"[FAIL] no se sube {actual} -> {a.nueva} (RFC-0003)")
        return 1
    n = aplicar(actual, a.nueva, a.simular)
    print(f"{'[SIMULADO] ' if a.simular else ''}{actual} -> {a.nueva}: {n} líneas")
    if not a.simular:
        print("Siguiente: compilar (actualiza los Cargo.lock), CHANGELOG y documentación.")
    return 0


if __name__ == "__main__":
    sys.exit(main())
