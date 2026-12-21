"""Compilar y correr en el anfitrión un arnés de Rust con `#[test]` desde una prueba de unittest.

Lo usan las pruebas que extraen código del núcleo (las `test_t033_*_host.py`, la de
`exit_status`). El arnés se escribe en un directorio temporal, no en el repo; se compila con el
nightly fijado (T-219) y tiene que dar «N passed; 0 failed» con N > 0, para que una prueba
renombrada o un `#[cfg]` mal puesto no pase en blanco. Sin rustc se omite en local y falla en la
CI, donde siempre lo hay.
"""
from __future__ import annotations

import os
import shutil
import subprocess
import tempfile
import unittest
from pathlib import Path

import toolchain

ROOT = Path(__file__).resolve().parents[1]
EN_CI = os.environ.get("GITHUB_ACTIONS") == "true"


def rustc() -> str | None:
    compiler = os.environ.get("PORTIX_RUSTC") or shutil.which("rustc")
    if not compiler:
        cand = Path(os.environ.get("CARGO_HOME", str(Path.home() / ".cargo"))) / "bin/rustc"
        compiler = str(cand) if cand.exists() else None
    return compiler


def run(case: unittest.TestCase, name: str, source: str | None = None,
           file: Path | None = None, args: tuple[str, ...] = ()) -> str:
    """Compila `fuente` (o `fichero`) con `--test` y corre el binario con `args`; devuelve su salida."""
    compiler = rustc()
    if not compiler:
        if EN_CI:
            case.fail(f"la CI no tiene rustc: las pruebas de {name} no corren")
        case.skipTest("sin rustc")
    with tempfile.TemporaryDirectory() as tmp:
        if file is None:
            file = Path(tmp) / f"{name}.rs"
            file.write_text(source or "", encoding="utf-8")
        binary = Path(tmp) / name
        r = subprocess.run([compiler, toolchain.more(ROOT), "--edition=2021", "--test", str(file),
                            "-o", str(binary)], cwd=ROOT, capture_output=True, text=True)
        case.assertEqual(r.returncode, 0, f"{name}: no compila\n{r.stderr[-3000:]}")
        r = subprocess.run([str(binary), *args], capture_output=True, text=True)
        output = r.stdout + r.stderr
        case.assertEqual(r.returncode, 0, f"{name}: fallan pruebas\n{output[-3000:]}")
        case.assertRegex(r.stdout, r"test result: ok\. [1-9]\d* passed; 0 failed",
                         f"{name}: no corrió ninguna prueba")
        return output
