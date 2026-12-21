#!/usr/bin/env python3
"""El nightly de Rust fijado (T-219, RFC-0024).

La fuente única es `rust-toolchain.toml`, en la raíz del repositorio. El build, clippy, las pruebas
y la CI compilan con ese nightly y con ningún otro: con `#![deny(warnings)]` (T-096, T-218), un
lint nuevo de un nightly posterior rompería el build sin que cambie el código. Subir de nightly es
un commit propio, con «nightly» en el mensaje y la suite completa (`[suite completa]`).

Uso:
  python3 scripts/toolchain.py               imprime el canal (p. ej. nightly-2026-12-15)
  python3 scripts/toolchain.py --comprobar   falla si algo del repo pide otro nightly
  python3 scripts/toolchain.py --comprobar-push
      en la CI: con la lista de commits del push en COMMITS_JSON (toJSON(github.event.commits))
      y el mensaje del último en MENSAJE_HEAD, falla si un commit cambia rust-toolchain.toml sin
      ser un commit propio de nightly o sin la suite completa.
  python3 scripts/toolchain.py --instalar
      instala el nightly fijado con sus componentes y comprueba que quedó entero; si la descarga
      falla o deja un toolchain a medias («missing manifest», T-259), lo desinstala y lo reintenta
      (3 intentos). Lo usan todos los jobs de la CI que compilan Rust.
"""
from __future__ import annotations

import json
import os
import re
import subprocess
import sys
import time
from pathlib import Path

RAIZ = Path(__file__).resolve().parents[1]
FICHERO = "rust-toolchain.toml"
COMPONENTES = ("rust-src", "clippy", "rustfmt")
_CANAL = re.compile(r'^channel\s*=\s*"([^"]+)"\s*$', re.M)
_FIJADO = re.compile(r"^nightly-\d{4}-\d{2}-\d{2}$")

# Dónde se pide un toolchain: la CI, las acciones y los guiones. Los documentos explican cómo
# instalarlo y se comprueban aparte (que citen `rust-toolchain.toml`, no `nightly` a secas).
_DONDE = (".github/workflows/*.yml", ".github/actions/*/action.yml", "scripts/*.py", "scripts/*/*.py", "scripts/*.sh")
# `+nightly` suelto, `--toolchain nightly` (también en una lista de Python:
# `"--toolchain", "nightly"`), `toolchain install nightly`, `default nightly` y
# `--default-toolchain nightly`: cualquier «nightly» que no lleve fecha detrás.
_SIN_FECHA = re.compile(r"""(?:\+|toolchain["']?\s*[ ,=]\s*["']?|install |default )nightly(?!-\d{4}-\d{2}-\d{2})\b""")
_CON_FECHA = re.compile(r"nightly-(\d{4}-\d{2}-\d{2})")
# Este fichero describe los patrones prohibidos en su propio texto.
_EXCEPTUADOS = {"scripts/toolchain.py", "scripts/test_toolchain.py"}


def canal(raiz: Path = RAIZ) -> str:
    """El canal fijado en rust-toolchain.toml. Falla si no hay o no lleva fecha."""
    ruta = raiz / FICHERO
    if not ruta.exists():
        raise SystemExit(f"[FAIL] falta {FICHERO} en la raíz (T-219)")
    m = _CANAL.search(ruta.read_text(encoding="utf-8"))
    if not m:
        raise SystemExit(f"[FAIL] {FICHERO} sin `channel = \"…\"`")
    if not _FIJADO.match(m.group(1)):
        raise SystemExit(f"[FAIL] {FICHERO}: el canal `{m.group(1)}` no está fijado (nightly-AAAA-MM-DD)")
    return m.group(1)


def mas(raiz: Path = RAIZ) -> str:
    """El argumento de cargo/rustc para ese canal: `+nightly-AAAA-MM-DD`."""
    return "+" + canal(raiz)


_PODAR = {".git", "build", "target", "legacy", "node_modules", "__pycache__", ".venv"}


def _otros_ficheros(raiz: Path) -> list[str]:
    """rust-toolchain(.toml) fuera de la raíz: rustup usa el más cercano, así que uno en un
    subdirectorio (como el que tenía kernel/) taparía el fijado."""
    otros = []
    for dirpath, dirnames, filenames in os.walk(raiz):
        dirnames[:] = sorted(d for d in dirnames if d not in _PODAR)
        if Path(dirpath) == raiz:
            continue
        for nombre in (FICHERO, "rust-toolchain"):
            if nombre in filenames:
                otros.append((Path(dirpath) / nombre).relative_to(raiz).as_posix())
    return otros


def problemas(raiz: Path = RAIZ) -> list[str]:
    """Todo lo que contradice el nightly fijado; vacío si está bien."""
    try:
        fijado = canal(raiz)
    except SystemExit as e:
        return [str(e).removeprefix("[FAIL] ")]
    fallos: list[str] = []
    texto = (raiz / FICHERO).read_text(encoding="utf-8")
    for comp in COMPONENTES:
        if f'"{comp}"' not in texto:
            fallos.append(f"{FICHERO}: falta el componente {comp}")
    for rel in _otros_ficheros(raiz):
        fallos.append(f"{rel}: segundo fichero de toolchain; la fuente única es el de la raíz")
    for patron in _DONDE:
        for ruta in sorted(raiz.glob(patron)):
            rel = ruta.relative_to(raiz).as_posix()
            if rel in _EXCEPTUADOS:
                continue
            for n, linea in enumerate(ruta.read_text(encoding="utf-8", errors="replace").splitlines(), 1):
                if _SIN_FECHA.search(linea):
                    fallos.append(f"{rel}:{n}: pide `nightly` sin fecha; usa scripts/toolchain.py ({fijado})")
                for fecha in _CON_FECHA.findall(linea):
                    if f"nightly-{fecha}" != fijado:
                        fallos.append(f"{rel}:{n}: pide nightly-{fecha}, pero el fijado es {fijado}")
    return fallos


def problemas_push(commits: list[dict], mensaje_head: str) -> list[str]:
    """Un cambio de rust-toolchain.toml va en un commit propio («nightly» en el mensaje) y el
    push lleva la suite completa (la CI solo mira el mensaje del último commit)."""
    fallos = []
    for c in commits:
        tocados = set(c.get("added", [])) | set(c.get("modified", [])) | set(c.get("removed", []))
        if FICHERO not in tocados:
            continue
        mensaje = c.get("message", "")
        corto = c.get("id", "")[:7]
        if "nightly" not in mensaje.split("\n", 1)[0].lower():
            fallos.append(f"{corto}: cambia {FICHERO} y no es un commit propio de nightly "
                          f"(la primera línea del mensaje no dice «nightly»)")
        if "[suite completa]" not in mensaje_head:
            fallos.append(f"{corto}: cambia {FICHERO} y el push no lleva «[suite completa]» "
                          f"en el último commit")
    return fallos


# [T-259] Lo que deja rustup en el sysroot de un toolchain completo. Si una descarga se corta,
# queda el directorio sin este fichero y cada `rustc +canal` falla con «missing manifest».
MANIFEST = "lib/rustlib/multirust-channel-manifest.toml"
INSTALL_ATTEMPTS = 3


def install_command(channel: str) -> list[str]:
    """La orden de rustup que instala `channel` con los componentes de rust-toolchain.toml."""
    command = ["rustup", "toolchain", "install", channel, "--profile", "minimal"]
    for component in COMPONENTES:
        command += ["--component", component]
    return command


def missing_parts(channel: str, run=subprocess.run) -> list[str]:
    """Lo que le falta al toolchain instalado; vacío si está entero."""
    version = run(["rustc", "+" + channel, "-V"], capture_output=True, text=True)
    if version.returncode != 0:
        return [f"rustc +{channel} -V: {(version.stderr or version.stdout).strip()[-300:]}"]
    sysroot = run(["rustc", "+" + channel, "--print", "sysroot"], capture_output=True, text=True)
    missing = []
    if sysroot.returncode != 0 or not (Path(sysroot.stdout.strip()) / MANIFEST).is_file():
        missing.append(f"falta {MANIFEST} en el sysroot")
    listed = run(["rustup", "component", "list", "--installed", "--toolchain", channel],
                 capture_output=True, text=True)
    installed = listed.stdout.split() if listed.returncode == 0 else []
    for component in COMPONENTES:
        if not any(name == component or name.startswith(component + "-") for name in installed):
            missing.append(f"falta el componente {component}")
    return missing


def install(root: Path = RAIZ, attempts: int = INSTALL_ATTEMPTS, run=subprocess.run,
            sleep=time.sleep, log=print) -> bool:
    """Instala el nightly fijado y comprueba que quedó entero. Entre intentos desinstala lo que
    quedó a medias: rustup no repara solo un toolchain sin manifiesto."""
    channel = canal(root)
    for attempt in range(1, attempts + 1):
        result = run(install_command(channel), capture_output=True, text=True)
        missing = missing_parts(channel, run)
        if result.returncode == 0 and not missing:
            log(f"[PASS] {channel} instalado y entero (intento {attempt} de {attempts})")
            return True
        reason = "; ".join(missing) or (result.stderr or result.stdout).strip()[-300:]
        log(f"[WARN] {channel}, intento {attempt} de {attempts}: rustup salió {result.returncode}; {reason}")
        run(["rustup", "toolchain", "uninstall", channel], capture_output=True, text=True)
        if attempt < attempts:
            sleep(15 * attempt)
    log(f"[FAIL] {channel} no se pudo instalar entero en {attempts} intentos")
    return False


def main(argv: list[str]) -> int:
    if not argv:
        print(canal())
        return 0
    if argv == ["--comprobar"]:
        fallos = problemas()
        for f in fallos:
            print(f"[FAIL] {f}")
        if fallos:
            return 1
        print(f"[PASS] Nightly fijado: {canal()} en {FICHERO}, y nada pide otro")
        return 0
    if argv == ["--comprobar-push"]:
        commits = json.loads(os.environ.get("COMMITS_JSON") or "[]") or []
        fallos = problemas_push(commits, os.environ.get("MENSAJE_HEAD", ""))
        for f in fallos:
            print(f"::error title=nightly (T-219)::{f}")
            print(f"[FAIL] {f}")
        if fallos:
            return 1
        print(f"[PASS] {len(commits)} commit(s) del push: ningún cambio de nightly mezclado ni sin la suite completa")
        return 0
    if argv == ["--instalar"]:
        if install():
            return 0
        if os.environ.get("GITHUB_ACTIONS") == "true":
            print(f"::error title=nightly (T-259)::{canal()} no se pudo instalar entero en {INSTALL_ATTEMPTS} intentos")
        return 1
    print(__doc__)
    return 2


if __name__ == "__main__":
    raise SystemExit(main(sys.argv[1:]))
