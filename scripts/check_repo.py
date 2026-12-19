#!/usr/bin/env python3
"""Ejecuta todas las comprobaciones rápidas que no requieren una build."""
from __future__ import annotations

import os
import re
import subprocess
import sys
from pathlib import Path

RAIZ = Path(__file__).resolve().parents[1]
PYTHON = sys.executable
COMPROBACIONES = [
    ("Pruebas unitarias del anfitrión", [PYTHON, "-m", "unittest", "discover", "-s", "scripts", "-p", "test_*.py"]),
    ("Auditoría estricta de test_posix", [PYTHON, "scripts/auditoria_pruebas.py", "--estricto"]),
    ("Cada SIN-SUSTRATO de test_posix con un ticket abierto", [PYTHON, "scripts/verificar_sin_sustrato.py"]),
    ("Estructura y enlaces del changelog", [PYTHON, "scripts/verificar_changelog.py"]),
    ("Enlaces de la documentación", [PYTHON, "scripts/verificar_enlaces.py"]),
    ("Sellos de versión en el código", [PYTHON, "scripts/subir_version.py", "--comprobar"]),
    ("Plan: tickets, RFC y plantilla", [PYTHON, "scripts/tablero.py", "--comprobar"]),
    ("Estado único: versión, etapa y total certificado", [PYTHON, "scripts/verificar_estado.py"]),
    ("Coherencia de los documentos con el plan", [PYTHON, "scripts/verificar_semantica.py"]),
    ("Reglas de código de RFC-0024 (cero avisos)", [PYTHON, "scripts/verificar_reglas.py"]),
    ("C del repo con -Werror (RFC-0024, regla 9)", [PYTHON, "scripts/c_del_repo.py"]),
    ("Reglas de C medidas: cadenas con límite, malloc con free, guardas, stdint (RFC-0024, regla 10)", [PYTHON, "scripts/reglas_c.py"]),
    ("Código vivo: cada .rs con su mod, cada guion en la CI (RFC-0024, regla 11)", [PYTHON, "scripts/codigo_vivo.py"]),
    ("Orden del código: nombres nuevos en inglés y ficheros de 800 líneas como mucho (RFC-0026, T-260)", [PYTHON, "scripts/code_order.py"]),
    ("Tabla de nombres de syscalls de Linux", [PYTHON, "scripts/generar_nombres_linux.py", "--comprobar"]),
    ("Nightly de Rust fijado (T-219)", [PYTHON, "scripts/toolchain.py", "--comprobar"]),
    ("PREREQUISITES.md: cada sistema probado por el job Plataformas o dice que no (T-192)", [PYTHON, "scripts/probar_prerequisitos.py", "--comprobar"]),
]


# Líneas que explican un fallo: cabeceras de unittest (FAIL:/ERROR:), la
# excepción final de cada traza y los [FAIL] de los verificadores.
_MOTIVO = re.compile(r"^(FAIL|ERROR): |^\w*(Error|Exception)\b|^\[FAIL\] ")
# Primera línea de un error de compilación de rustc (`error[E0425]: …`, `error: …`).
_RUSTC = re.compile(r"^error(\[E\d+\])?: ")


def anotar_fallo(nombre: str, salida: str) -> None:
    """En GitHub Actions, el porqué del fallo como anotaciones ::error (los
    logs de los jobs sólo los ven los administradores del repositorio)."""
    if os.environ.get("GITHUB_ACTIONS") != "true":
        return
    motivos = [l.strip() for l in salida.splitlines() if _MOTIVO.search(l.strip())]
    if nombre.startswith("Pruebas unitarias"):
        # Los [FAIL] que imprimen las pruebas de los verificadores son esperados.
        motivos = [l for l in motivos if not l.startswith("[FAIL]")]
    # Los errores de rustc van primero y sin repetir: con varias pruebas que no
    # compilan, sus FAIL/AssertionError llenaban el tope y la causa no se veía
    # (CI de 30dbcde).
    rustc = list(dict.fromkeys(l.strip() for l in salida.splitlines() if _RUSTC.search(l.strip())))
    for linea in (rustc[:4] + motivos or salida.strip().splitlines()[-5:])[:9]:
        print(f"::error title=check_repo ({nombre})::{linea[:400]}")


def main() -> int:
    for nombre, comando in COMPROBACIONES:
        print(f"\n=== {nombre} ===", flush=True)
        resultado = subprocess.run(comando, cwd=RAIZ, check=False,
                                   stdout=subprocess.PIPE, stderr=subprocess.STDOUT, text=True)
        print(resultado.stdout, end="", flush=True)
        if resultado.returncode:
            anotar_fallo(nombre, resultado.stdout)
            print(f"[FAIL] {nombre}: código {resultado.returncode}", file=sys.stderr)
            return resultado.returncode
    print("\n[PASS] Todas las comprobaciones rápidas del repositorio")
    print("[INFO] Esto no sustituye la compilación ni las suites QEMU.")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
