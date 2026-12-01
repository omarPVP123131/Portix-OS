#!/usr/bin/env python3
"""Caché de compilación de la CI sin compilaciones viejas (2.2.0).

cargo decide qué recompilar comparando la FECHA de cada fuente con la de lo que
ya compiló. Un checkout nuevo deja todos los ficheros con la fecha de ahora, así
que con los `target/` restaurados de la caché cargo lo recompilaría todo igual;
y ponerles a todos una fecha antigua sería peor: no vería los cambios.

Este script hace que la fecha diga la verdad sobre el CONTENIDO:

    python3 scripts/ci_cache_fuentes.py restaurar   # tras restaurar la caché
    python3 scripts/build.py --no-run
    python3 scripts/ci_cache_fuentes.py guardar     # antes de guardarla

`guardar` apunta el SHA-256 de cada fichero versionado en un manifiesto que
viaja dentro de la caché (kernel/target/.portix-fuentes.json). `restaurar` pone
una fecha fija y antigua (2000-01-01) a los ficheros cuyo contenido coincide con
el manifiesto, más antigua que todo lo compilado, y deja con la fecha de ahora
los que cambiaron o son nuevos: cargo sólo recompila lo que depende de ellos.
Sin manifiesto (primera vez o caché perdida) no toca nada: compilación completa.
"""
from __future__ import annotations

import hashlib
import json
import os
import subprocess
import sys
from pathlib import Path

RAIZ = Path(__file__).resolve().parents[1]
MANIFIESTO = RAIZ / "kernel" / "target" / ".portix-fuentes.json"
FECHA_FIJA = 946684800  # 2000-01-01 00:00 UTC


def versionados() -> list[str]:
    salida = subprocess.run(["git", "ls-files", "-z"], cwd=RAIZ, capture_output=True, check=True).stdout
    return [p for p in salida.decode("utf-8", "replace").split("\0") if p]


def sha256(ruta: Path) -> str | None:
    try:
        h = hashlib.sha256()
        with open(ruta, "rb") as f:
            for bloque in iter(lambda: f.read(1 << 20), b""):
                h.update(bloque)
        return h.hexdigest()
    except (FileNotFoundError, IsADirectoryError, PermissionError):
        return None


def guardar() -> int:
    hashes = {}
    for rel in versionados():
        h = sha256(RAIZ / rel)
        if h:
            hashes[rel] = h
    MANIFIESTO.parent.mkdir(parents=True, exist_ok=True)
    MANIFIESTO.write_text(json.dumps(hashes, sort_keys=True), encoding="utf-8")
    print(f"[CACHE-FUENTES] manifiesto con {len(hashes)} ficheros en {MANIFIESTO.relative_to(RAIZ)}")
    return 0


def restaurar() -> int:
    if not MANIFIESTO.exists():
        print("[CACHE-FUENTES] sin manifiesto (caché vacía): compilación completa")
        return 0
    try:
        previos = json.loads(MANIFIESTO.read_text(encoding="utf-8"))
    except (OSError, ValueError) as e:
        print(f"[CACHE-FUENTES] manifiesto ilegible ({e}): compilación completa")
        return 0
    iguales = cambiados = 0
    for rel in versionados():
        ruta = RAIZ / rel
        h = sha256(ruta)
        if h is None:
            continue
        if previos.get(rel) == h:
            os.utime(ruta, (FECHA_FIJA, FECHA_FIJA), follow_symlinks=False)
            iguales += 1
        else:
            cambiados += 1  # fecha de ahora: cargo los ve más nuevos que lo compilado
    print(f"[CACHE-FUENTES] {iguales} ficheros sin cambios (fecha fija), {cambiados} cambiados o nuevos")
    return 0


def main(argv: list[str]) -> int:
    if len(argv) != 2 or argv[1] not in ("guardar", "restaurar"):
        print(__doc__)
        return 2
    return guardar() if argv[1] == "guardar" else restaurar()


if __name__ == "__main__":
    sys.exit(main(sys.argv))
