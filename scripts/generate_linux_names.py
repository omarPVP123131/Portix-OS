#!/usr/bin/env python3
"""Genera `kernel/src/system/linux_names.rs`: nombre de cada llamada al
sistema de Linux x86_64 por número, a partir de la referencia versionada
`scripts/reference/linux-6.12-unistd_64.h` (la misma de docs/ABI_SYSCALLS.md).

El trazador del núcleo (`strace`, `/proc/syscalls`) guarda el número tal como
llega por cada ABI; con esta tabla, las llamadas de los programas de Linux
salen con su nombre de Linux y no con el de la ABI nativa.

    python3 scripts/generate_linux_names.py             # escribe el fichero
    python3 scripts/generate_linux_names.py --check  # ¿está al día?
"""
import re
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
REFERENCE = ROOT / "scripts/reference/linux-6.12-unistd_64.h"
DESTINATION = ROOT / "kernel/src/system/linux_names.rs"


def generate() -> str:
    names = {}
    for m in re.finditer(r"#define __NR_(\w+)\s+(\d+)", REFERENCE.read_text()):
        names[int(m.group(2))] = m.group(1)
    cap = max(names) + 1
    rows = []
    for n in range(cap):
        rows.append(f'    "{names.get(n, "")}",')
    return (
        "// kernel/src/system/linux_names.rs — GENERADO por\n"
        "// scripts/generate_linux_names.py desde scripts/reference/linux-6.12-unistd_64.h.\n"
        "// No editar a mano.\n"
        "// Sin deuda de `// SAFETY:` (RFC-0024, regla 7; T-214): clippy vigila que siga así.\n"
        "#![deny(clippy::undocumented_unsafe_blocks)]\n"
        "\n"
        "/// Nombres de las llamadas al sistema de Linux x86_64, por número.\n"
        f"static NAMES: [&str; {cap}] = [\n" + "\n".join(rows) + "\n];\n"
        "\n"
        "/// Nombre de la llamada de Linux `num`, o \"?\" si no existe.\n"
        "pub fn name(num: u64) -> &'static str {\n"
        "    match NAMES.get(num as usize) {\n"
        "        Some(n) if !n.is_empty() => n,\n"
        "        _ => \"?\",\n"
        "    }\n"
        "}\n"
    )


def main() -> int:
    text = generate()
    if "--check" in sys.argv:
        if not DESTINATION.exists() or DESTINATION.read_text() != text:
            print(f"[FAIL] {DESTINATION.relative_to(ROOT)} no está al día: python3 scripts/generate_linux_names.py")
            return 1
        print(f"[PASS] {DESTINATION.relative_to(ROOT)} al día")
        return 0
    DESTINATION.write_text(text)
    print(f"escrito {DESTINATION.relative_to(ROOT)}")
    return 0


if __name__ == "__main__":
    sys.exit(main())
