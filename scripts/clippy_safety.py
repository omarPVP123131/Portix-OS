#!/usr/bin/env python3
"""clippy con un solo lint, `clippy::undocumented_unsafe_blocks` (RFC-0024, regla 7; T-214).

Los módulos del núcleo sin deuda de `// SAFETY:` llevan `#![deny(clippy::undocumented_unsafe_blocks)]`
(lo exige `scripts/check_rules.py`); este guion pasa clippy sobre el núcleo con el resto de
lints de clippy apagados (`-A clippy::all`), así que solo falla un bloque `unsafe` sin
`// SAFETY:` en uno de esos módulos. Los avisos de rustc siguen siendo errores
(`#![deny(warnings)]`, T-096), igual que en el build.

Necesita el árbol ya construido (`scripts/build.py`): el núcleo incluye con `include_bytes!`
binarios de `build/`. En la CI va detrás de «Preparar y construir».

Uso: python3 scripts/clippy_safety.py
"""
from __future__ import annotations

import os
import subprocess
import sys
from pathlib import Path

import toolchain

ROOT = Path(__file__).resolve().parents[1]
KERNEL = ROOT / "kernel"
TARGET = KERNEL / "x86_64-portix.json"


def main() -> int:
    if not TARGET.exists():
        print(f"[FAIL] falta {TARGET.relative_to(ROOT)}: ejecuta antes scripts/build.py")
        return 1
    canal = toolchain.canal()  # [T-219] el nightly fijado en rust-toolchain.toml
    installed = subprocess.run(["rustup", "component", "list", "--toolchain", canal, "--installed"],
                               capture_output=True, text=True).stdout
    if not any(l.startswith("clippy") for l in installed.splitlines()):
        subprocess.run(["rustup", "component", "add", "clippy", "--toolchain", canal], check=True)
    env = os.environ.copy()
    env.pop("RUSTFLAGS", None)
    env.pop("CARGO_ENCODED_RUSTFLAGS", None)
    command = ["cargo", "+" + canal, "clippy", "--release",
             "-Z", "build-std=core,alloc", "-Z", "json-target-spec", "--target", str(TARGET),
             "--message-format=short", "--", "-A", "clippy::all"]
    print("[CLIPPY]", " ".join(command[:-3]), "-- -A clippy::all", flush=True)
    rc = subprocess.run(command, cwd=KERNEL, env=env).returncode
    if rc:
        print("[FAIL] clippy: bloque unsafe sin // SAFETY: en un módulo sin deuda (o aviso de rustc)")
        return 1
    print("[PASS] clippy: los módulos sin deuda de // SAFETY: siguen sin ella")
    return 0


if __name__ == "__main__":
    sys.exit(main())
