#!/usr/bin/env python3
"""Ejecuta todas las comprobaciones rápidas que no requieren una build."""
from __future__ import annotations

import subprocess
import sys
from pathlib import Path

RAIZ = Path(__file__).resolve().parents[1]
PYTHON = sys.executable
COMPROBACIONES = [
    ("Pruebas unitarias del anfitrión", [PYTHON, "-m", "unittest", "discover", "-s", "scripts", "-p", "test_*.py"]),
    ("Auditoría estricta de test_posix", [PYTHON, "scripts/auditoria_pruebas.py", "--estricto"]),
    ("Estructura y enlaces del changelog", [PYTHON, "scripts/verificar_changelog.py"]),
    ("Enlaces de la documentación", [PYTHON, "scripts/verificar_enlaces.py"]),
    ("Sellos de versión en el código", [PYTHON, "scripts/subir_version.py", "--comprobar"]),
]


def main() -> int:
    for nombre, comando in COMPROBACIONES:
        print(f"\n=== {nombre} ===", flush=True)
        resultado = subprocess.run(comando, cwd=RAIZ, check=False)
        if resultado.returncode:
            print(f"[FAIL] {nombre}: código {resultado.returncode}", file=sys.stderr)
            return resultado.returncode
    print("\n[PASS] Todas las comprobaciones rápidas del repositorio")
    print("[INFO] Esto no sustituye la compilación ni las suites QEMU.")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
