#!/usr/bin/env python3
"""Caché de compilación de la CI sin compilaciones viejas (2.2.0).

cargo decide qué recompilar comparando la FECHA de cada fuente con la de lo que
ya compiló. Un checkout nuevo deja todos los ficheros con la fecha de ahora, así
que con los `target/` restaurados de la caché cargo lo recompilaría todo igual;
y ponerles a todos una fecha antigua sería peor: no vería los cambios.

Este script hace que la fecha diga la verdad sobre el CONTENIDO:

    python3 scripts/ci_source_cache.py restore   # tras restaurar la caché
    python3 scripts/build.py --no-run
    python3 scripts/ci_source_cache.py save      # antes de guardarla

`save` apunta el SHA-256 de cada fichero versionado en un manifiesto que
viaja dentro de la caché (kernel/target/.portix-fuentes.json). `restore` pone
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

ROOT = Path(__file__).resolve().parents[1]
MANIFEST = ROOT / "kernel" / "target" / ".portix-fuentes.json"
FIXED_DATE = 946684800  # 2000-01-01 00:00 UTC


def versionados() -> list[str]:
    output = subprocess.run(["git", "ls-files", "-z"], cwd=ROOT, capture_output=True, check=True).stdout
    return [p for p in output.decode("utf-8", "replace").split("\0") if p]


def sha256(path: Path) -> str | None:
    try:
        h = hashlib.sha256()
        with open(path, "rb") as f:
            for block in iter(lambda: f.read(1 << 20), b""):
                h.update(block)
        return h.hexdigest()
    except (FileNotFoundError, IsADirectoryError, PermissionError):
        return None


def save() -> int:
    hashes = {}
    for rel in versionados():
        h = sha256(ROOT / rel)
        if h:
            hashes[rel] = h
    MANIFEST.parent.mkdir(parents=True, exist_ok=True)
    MANIFEST.write_text(json.dumps(hashes, sort_keys=True), encoding="utf-8")
    print(f"[CACHE-SOURCES] manifiesto con {len(hashes)} ficheros en {MANIFEST.relative_to(ROOT)}")
    return 0


def restore() -> int:
    if not MANIFEST.exists():
        print("[CACHE-SOURCES] sin manifiesto (caché vacía): compilación completa")
        return 0
    try:
        previous = json.loads(MANIFEST.read_text(encoding="utf-8"))
    except (OSError, ValueError) as e:
        print(f"[CACHE-SOURCES] manifiesto ilegible ({e}): compilación completa")
        return 0
    equal = changed = 0
    for rel in versionados():
        path = ROOT / rel
        h = sha256(path)
        if h is None:
            continue
        if previous.get(rel) == h:
            os.utime(path, (FIXED_DATE, FIXED_DATE), follow_symlinks=False)
            equal += 1
        else:
            changed += 1  # fecha de ahora: cargo los ve más nuevos que lo compilado
    print(f"[CACHE-SOURCES] {equal} ficheros sin cambios (fecha fija), {changed} cambiados o nuevos")
    return 0


# Diagnóstico: por qué cargo recompila con la caché restaurada. `restore`
# guarda las huellas de cada unidad (fingerprint/*.json: rustc, target,
# profile, rustflags, config…) y la fecha de su dep-info; `save` las compara
# tras el build y dice qué campo cambió, o «fecha» si la huella es la misma.
TARGETS = ("kernel/target", "userland/target", "boot/efi/target")
FINGERPRINTS = Path(os.environ.get("RUNNER_TEMP", "/tmp")) / "portix-huellas.json"


def fingerprints() -> dict:
    res = {}
    for obj in TARGETS:
        for js in (ROOT / obj).glob("**/fingerprint/*.json"):
            try:
                dep = next(js.parent.glob("dep-*"), None)
                res[str(js.relative_to(ROOT))] = {"json": json.loads(js.read_text()),
                                                   "dep": dep.stat().st_mtime if dep else None}
            except (OSError, ValueError):
                pass
    return res


def compare_fingerprints() -> None:
    if not FINGERPRINTS.exists():
        return
    before, now = json.loads(FINGERPRINTS.read_text()), fingerprints()
    new = [k for k in now if k not in before]
    fields, by_date, example = {}, [], {}
    for k, v in now.items():
        if k not in before:
            continue
        a, b = before[k]["json"], v["json"]
        distinct = [c for c in sorted(set(a) | set(b)) if a.get(c) != b.get(c)]
        for c in distinct:
            fields[c] = fields.get(c, 0) + 1
            example.setdefault(c, f"{Path(k).parent.parent.parent.name}: {str(a.get(c))[:70]} -> {str(b.get(c))[:70]}")
        if not distinct and before[k]["dep"] != v["dep"]:
            by_date.append(Path(k).parent.parent.parent.name)
    print(f"::notice title=cargo (huellas)::{len(before)} unidades restauradas, {len(new)} nuevas"
          f" (ej. {', '.join(Path(k).parent.parent.parent.name for k in new[:4])}); campos cambiados: "
          f"{fields or 'ninguno'}; recompiladas sólo por fecha: {len(by_date)} ({', '.join(by_date[:5])})")
    for c, e in list(example.items())[:4]:
        print(f"::notice title=cargo (huella: {c})::{e}")


def main(argv: list[str]) -> int:
    if len(argv) != 2 or argv[1] not in ("save", "restore"):
        print(__doc__)
        return 2
    if argv[1] == "restore":
        FINGERPRINTS.write_text(json.dumps(fingerprints()))
        return restore()
    if os.environ.get("GITHUB_ACTIONS") == "true":
        compare_fingerprints()
    return save()


if __name__ == "__main__":
    sys.exit(main(sys.argv))
