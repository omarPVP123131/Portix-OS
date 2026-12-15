#!/usr/bin/env python3
"""Genera `kernel/src/system/nombres_linux.rs`: nombre de cada llamada al
sistema de Linux x86_64 por número, a partir de la referencia versionada
`scripts/referencia/linux-6.12-unistd_64.h` (la misma de docs/ABI_SYSCALLS.md).

El trazador del núcleo (`strace`, `/proc/syscalls`) guarda el número tal como
llega por cada ABI; con esta tabla, las llamadas de los programas de Linux
salen con su nombre de Linux y no con el de la ABI nativa.

    python3 scripts/generar_nombres_linux.py             # escribe el fichero
    python3 scripts/generar_nombres_linux.py --comprobar  # ¿está al día?
"""
import re
import sys
from pathlib import Path

RAIZ = Path(__file__).resolve().parent.parent
REFERENCIA = RAIZ / "scripts/referencia/linux-6.12-unistd_64.h"
DESTINO = RAIZ / "kernel/src/system/nombres_linux.rs"


def generar() -> str:
    nombres = {}
    for m in re.finditer(r"#define __NR_(\w+)\s+(\d+)", REFERENCIA.read_text()):
        nombres[int(m.group(2))] = m.group(1)
    tope = max(nombres) + 1
    filas = []
    for n in range(tope):
        filas.append(f'    "{nombres.get(n, "")}",')
    return (
        "// kernel/src/system/nombres_linux.rs — GENERADO por\n"
        "// scripts/generar_nombres_linux.py desde scripts/referencia/linux-6.12-unistd_64.h.\n"
        "// No editar a mano.\n"
        "// Sin deuda de `// SAFETY:` (RFC-0024, regla 7; T-214): clippy vigila que siga así.\n"
        "#![deny(clippy::undocumented_unsafe_blocks)]\n"
        "\n"
        "/// Nombres de las llamadas al sistema de Linux x86_64, por número.\n"
        f"static NOMBRES: [&str; {tope}] = [\n" + "\n".join(filas) + "\n];\n"
        "\n"
        "/// Nombre de la llamada de Linux `num`, o \"?\" si no existe.\n"
        "pub fn nombre(num: u64) -> &'static str {\n"
        "    match NOMBRES.get(num as usize) {\n"
        "        Some(n) if !n.is_empty() => n,\n"
        "        _ => \"?\",\n"
        "    }\n"
        "}\n"
    )


def main() -> int:
    texto = generar()
    if "--comprobar" in sys.argv:
        if not DESTINO.exists() or DESTINO.read_text() != texto:
            print(f"[FAIL] {DESTINO.relative_to(RAIZ)} no está al día: python3 scripts/generar_nombres_linux.py")
            return 1
        print(f"[PASS] {DESTINO.relative_to(RAIZ)} al día")
        return 0
    DESTINO.write_text(texto)
    print(f"escrito {DESTINO.relative_to(RAIZ)}")
    return 0


if __name__ == "__main__":
    sys.exit(main())
