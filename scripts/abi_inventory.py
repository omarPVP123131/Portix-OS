#!/usr/bin/env python3
"""Inventario de las dos ABI de syscalls de Portix, extraído del CÓDIGO.

No contiene listas escritas a mano: lee `kernel/src/syscall/numbers.rs` (tabla
nativa), el módulo `kernel/src/syscall/` (brazos del despachador nativo y del
traductor Linux, en el fichero en que estén) y la cabecera
de Linux del anfitrión para poner nombres a los números.

Uso:
    python3 scripts/abi_inventory.py            # resumen
    python3 scripts/abi_inventory.py --tables    # tablas markdown
    python3 scripts/abi_inventory.py --json      # datos para otros scripts
"""
import argparse
import json
import re
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
NUMBERS = ROOT / "kernel/src/syscall/numbers.rs"
DISPATCH = ROOT / "kernel/src/syscall/mod.rs"
sys.path.insert(0, str(ROOT / "scripts"))
import rust_source  # noqa: E402
# [2.2.0] Primero la referencia versionada (Linux 6.12 de Debian 13): con la
# del anfitrión, el documento generado dependía de la máquina que lo generaba.
HEADERS = (
    str(ROOT / "scripts/reference/linux-6.12-unistd_64.h"),
    "/usr/include/x86_64-linux-gnu/asm/unistd_64.h",
    "/usr/include/asm/unistd_64.h",
    "/usr/include/asm-generic/unistd.h",
)


# La visibilidad (`pub(super)`, `pub(in crate::syscall)`…) no cuenta para encontrar la función.
_VISIBILITY = re.compile(r"^pub(\([^)]*\))? ")


def _module_files():
    """Los ficheros del módulo `syscall` (T-076 lo partió en submódulos)."""
    return rust_source.module_files(DISPATCH)


def _body_function(prefix):
    """Líneas de la función que empieza por `prefijo`, contando llaves.

    Se ignoran comentarios y cadenas antes de contar para que un `{` dentro de un
    comentario no descuadre el rango.
    """
    file, lines, i = next((f, ls, k) for f in _module_files()
                              for ls in [f.read_text().split("\n")]
                              for k, l in enumerate(ls) if _VISIBILITY.sub("", l).startswith(prefix))
    prof, end, opened = 0, None, False
    for k in range(i, len(lines)):
        l = re.sub(r"//.*$", "", lines[k])
        l = re.sub(r'"(?:[^"\\]|\\.)*"', '""', l)
        prof += l.count("{") - l.count("}")
        opened = opened or prof > 0
        if opened and prof == 0:
            end = k
            break
    if end is None:
        raise RuntimeError(f"no se pudo delimitar la función {prefix}")
    return lines[i:end + 1], i + 1, end + 1, file.relative_to(ROOT).as_posix()


def native_table():
    """{nombre: numero} del dialecto nativo de Portix."""
    nat = {}
    for l in NUMBERS.read_text().split("\n"):
        m = re.match(r"pub const (SYS_\w+)\s*:\s*u64\s*=\s*(\d+);", l.strip())
        if m:
            nat[m.group(1)] = int(m.group(2))
    return nat


def native_dispatched():
    """Constantes SYS_ con brazo en el despachador nativo."""
    body, _, _, _ = _body_function("fn syscall_dispatch_core")
    return sorted(set(re.findall(r"^\s*(SYS_[A-Z0-9_]+)\s*=>", "\n".join(body), re.M)))


def translated_linux():
    """Números de Linux con brazo explícito en el traductor.

    Los brazos bajo `#[cfg(portix_tlb_fault_test)]` (491-500, sondas de la
    imagen desechable) NO se traducen en una build normal: contarlos como
    "traducidas" inflaba el inventario en 8 y luego la tabla del documento no
    los tenía. Se excluyen las líneas protegidas por ese atributo.
    """
    body, ini, end, file = _body_function("fn linux_syscall_match")
    text = []
    cfg_test = False
    for line in body:
        clean = re.sub(r"//.*$", "", line).strip()
        if "#[cfg(portix_tlb_fault_test)]" in clean:
            cfg_test = True
            continue
        if cfg_test:
            # el atributo se aplica sólo al brazo siguiente
            cfg_test = False
            if re.match(r"\d+(\s*\|\s*\d+)*\s*=>", clean):
                text.append("        // (brazo de prueba excluido)")
                continue
        text.append(line)
    nums = sorted({int(n) for m in re.finditer(r"^\s*(\d+(?:\s*\|\s*\d+)*)\s*=>", "\n".join(text), re.M)
                   for n in re.split(r"\s*\|\s*", m.group(1))})
    return nums, ini, end, file


def table_linux_reference():
    """{numero: nombre} de la ABI Linux x86-64 del anfitrión."""
    for path in HEADERS:
        p = Path(path)
        if not p.is_file():
            continue
        ref = {}
        for l in p.read_text().split("\n"):
            m = re.match(r"#define\s+__NR_(\w+)\s+(\d+)", l)
            if m:
                ref[int(m.group(2))] = m.group(1)
        if ref:
            return ref
    raise RuntimeError("no se encontró la cabecera unistd_64.h del anfitrión")


def inventory():
    nat = native_table()
    disp = set(native_dispatched())
    impl, ini, end, file = translated_linux()
    ref = table_linux_reference()
    missing = sorted(set(ref) - set(impl))
    # Números nativos que en Linux designan OTRA llamada: el riesgo real.
    clashes = []
    for name, n in sorted(nat.items(), key=lambda x: x[1]):
        if n in ref:
            own = name.replace("SYS_", "").lower()
            similar = own == ref[n] or own in ref[n] or ref[n] in own
            if not similar:
                clashes.append([n, name, ref[n]])
    return {
        "nativa": {"constantes": nat, "with_arm": sorted(disp),
                   "without_arm": sorted(set(nat) - disp)},
        "linux": {"traducidas": impl, "faltan": missing, "total_linux": len(ref),
                  "fichero": file, "lineas": [ini, end]},
        "referencia": ref,
        "choques": clashes,
    }


def main():
    ap = argparse.ArgumentParser(description=__doc__)
    ap.add_argument("--json", action="store_true", help="volcado completo en JSON")
    ap.add_argument("--tables", action="store_true", help="tablas markdown")
    args = ap.parse_args()
    inv = inventory()
    if args.json:
        print(json.dumps(inv, ensure_ascii=False))
        return 0
    nat, lin = inv["nativa"], inv["linux"]
    if args.tables:
        pairs = sorted(nat["constantes"].items(), key=lambda x: x[1])
        for k in range(0, len(pairs), 4):
            print("| " + " | ".join(f"`{n:3d}` {c.replace('SYS_', '')}"
                                    for c, n in pairs[k:k + 4]) + " |")
        print()
        for n in lin["traducidas"]:
            print(f"| {n} | `{inv['referencia'].get(n, '?')}` | |")
        return 0
    print(f"Nativa : {len(nat['constantes'])} constantes, "
          f"{len(nat['with_arm'])} con brazo, sin brazo: "
          f"{', '.join(nat['without_arm']) or 'ninguna'}")
    print(f"Linux  : {len(lin['traducidas'])} traducidas de {lin['total_linux']}; "
          f"sin traducir {len(lin['faltan'])}")
    print(f"Choques: {len(inv['choques'])} números nativos que en Linux son otra llamada")
    return 0


if __name__ == "__main__":
    sys.exit(main())
