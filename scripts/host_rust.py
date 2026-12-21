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

RAIZ = Path(__file__).resolve().parents[1]
EN_CI = os.environ.get("GITHUB_ACTIONS") == "true"


def rustc() -> str | None:
    compilador = os.environ.get("PORTIX_RUSTC") or shutil.which("rustc")
    if not compilador:
        cand = Path(os.environ.get("CARGO_HOME", str(Path.home() / ".cargo"))) / "bin/rustc"
        compilador = str(cand) if cand.exists() else None
    return compilador


def correr(caso: unittest.TestCase, nombre: str, fuente: str | None = None,
           fichero: Path | None = None, args: tuple[str, ...] = ()) -> str:
    """Compila `fuente` (o `fichero`) con `--test` y corre el binario con `args`; devuelve su salida."""
    compilador = rustc()
    if not compilador:
        if EN_CI:
            caso.fail(f"la CI no tiene rustc: las pruebas de {nombre} no corren")
        caso.skipTest("sin rustc")
    with tempfile.TemporaryDirectory() as tmp:
        if fichero is None:
            fichero = Path(tmp) / f"{nombre}.rs"
            fichero.write_text(fuente or "", encoding="utf-8")
        binario = Path(tmp) / nombre
        r = subprocess.run([compilador, toolchain.mas(RAIZ), "--edition=2021", "--test", str(fichero),
                            "-o", str(binario)], cwd=RAIZ, capture_output=True, text=True)
        caso.assertEqual(r.returncode, 0, f"{nombre}: no compila\n{r.stderr[-3000:]}")
        r = subprocess.run([str(binario), *args], capture_output=True, text=True)
        salida = r.stdout + r.stderr
        caso.assertEqual(r.returncode, 0, f"{nombre}: fallan pruebas\n{salida[-3000:]}")
        caso.assertRegex(r.stdout, r"test result: ok\. [1-9]\d* passed; 0 failed",
                         f"{nombre}: no corrió ninguna prueba")
        return salida
