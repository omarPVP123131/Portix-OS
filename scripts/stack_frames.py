#!/usr/bin/env python3
"""[T-244] Presupuesto de pila del núcleo: cuánto puede llegar a pedir una ruta.

La pila de núcleo de cada proceso mide 16 KiB (`KERNEL_STACK_SIZE`), sale del montón y no
tiene página de guarda: si se desborda, pisa en silencio lo que haya debajo. En alpha.14
(T-239) la descompresión zstd de la raíz de la ISO llegó a pedir más de 28 KiB en una
lectura desde un proceso; lo que había debajo era el PML4 del propio proceso, y el núcleo
acababa en un bucle de #PF en `isr_14` (docs/evidencias/informe-iso/hallazgo.md).

Este script lee el desensamblado del ELF del núcleo (`objdump -d`), calcula el marco de
cada función (dirección de retorno + `push` del prólogo + `sub $N,%rsp`) y el grafo de
llamadas directas, y da la peor profundidad desde unas raíces. Las llamadas indirectas
(punteros a función, `dyn`) no se ven: por eso las raíces son el punto donde entra la ruta
que se vigila, no la entrada de la llamada al sistema. Los ciclos se cortan (se cuenta cada
función una sola vez por camino) y se avisan.

`build.py` lo llama tras enlazar y falla si una raíz pasa de su presupuesto (`BUDGETS`).
A mano: `python3 scripts/stack_frames.py build/dist/kernel.elf [--top N]`.
"""
from __future__ import annotations

import argparse
import re
import subprocess
import sys
from dataclasses import dataclass, field
from pathlib import Path

# Raíz (expresión regular sobre el nombre «demangled») → presupuesto en bytes.
# La lectura del disco en RAM entra desde ext2/VFS, que ya van por encima en la pila del
# proceso. 6 KiB incluye la ruta de `panic!` (unos 2 KiB, casi todo `rust_begin_unwind`)
# y deja el resto de la pila de 16 KiB a la llamada al sistema, ext2 y la interrupción que
# llegue encima. Tras T-244 la ruta pide unos 4,9 KiB; antes, 31,5 KiB.
BUDGETS: dict[str, int] = {
    r"<kernel::drivers::storage::ramdisk::RamDisk as .*>::read_sectors$": 6144,
    r"<kernel::drivers::storage::ramdisk::RamDisk as .*>::write_sectors$": 6144,
}

_FUNCTION = re.compile(r"^([0-9a-f]+) <(.+)>:$")
_PUSH = re.compile(r"\tpush\s+%r")
_SUB_RSP = re.compile(r"\tsub\s+\$0x([0-9a-f]+),%rsp")
_CALL = re.compile(r"\tcall\s+[0-9a-f]+ <(.+?)(\+0x[0-9a-f]+)?>\s*$")
_PROLOGUE_LINES = 12


@dataclass
class Function:
    name: str
    frame: int = 8          # la dirección de retorno
    callees: set[str] = field(default_factory=set)


def parse_disassembly(text: str) -> dict[str, Function]:
    """Marco y llamadas directas de cada función de un `objdump -d --no-show-raw-insn -C`."""
    functions: dict[str, Function] = {}
    current: Function | None = None
    line_in_function = 0
    prologue_done = False
    for line in text.splitlines():
        header = _FUNCTION.match(line)
        if header:
            current = functions.setdefault(header.group(2), Function(header.group(2)))
            line_in_function = 0
            prologue_done = False
            continue
        if current is None or not line.strip():
            continue
        line_in_function += 1
        if not prologue_done and line_in_function <= _PROLOGUE_LINES:
            if _PUSH.search(line):
                current.frame += 8
            sub = _SUB_RSP.search(line)
            if sub:
                current.frame += int(sub.group(1), 16)
                prologue_done = True
        call = _CALL.search(line)
        if call and call.group(2) is None:
            current.callees.add(call.group(1))
    return functions


def worst_depth(functions: dict[str, Function], root: str) -> tuple[int, list[str], bool]:
    """Peor pila desde `root`: (bytes, camino, ¿había ciclos?)."""
    memo: dict[str, tuple[int, list[str]]] = {}
    found_cycle = False

    def visit(name: str, on_path: set[str]) -> tuple[int, list[str]]:
        nonlocal found_cycle
        if name in memo:
            return memo[name]
        function = functions.get(name)
        if function is None:
            return 0, []
        on_path.add(name)
        best, best_path = 0, []
        for callee in sorted(function.callees):
            if callee in on_path:
                found_cycle = True
                continue
            depth, path = visit(callee, on_path)
            if depth > best:
                best, best_path = depth, path
        on_path.discard(name)
        result = (function.frame + best, [name] + best_path)
        memo[name] = result
        return result

    depth, path = visit(root, set())
    return depth, path, found_cycle


def disassemble(elf: Path) -> str:
    return subprocess.run(["objdump", "-d", "--no-show-raw-insn", "-C", str(elf)],
                          capture_output=True, text=True, check=True).stdout


def check_budgets(functions: dict[str, Function], budgets: dict[str, int]) -> list[str]:
    """Una línea por raíz; las que empiezan por «[ERROR]» pasan del presupuesto o no existen."""
    report = []
    for pattern, budget in budgets.items():
        roots = sorted(name for name in functions if re.search(pattern, name))
        if not roots:
            report.append(f"[ERROR] ninguna funcion casa con la raiz {pattern!r}")
            continue
        for root in roots:
            depth, path, cycle = worst_depth(functions, root)
            verdict = "[ERROR]" if depth > budget else "[OK]"
            chain = " -> ".join(f"{name.split('::')[-1]}({functions[name].frame})" for name in path[:8])
            note = " (con ciclos cortados)" if cycle else ""
            report.append(f"{verdict} pila {depth} B de {budget} B desde {root}{note}: {chain}")
    return report


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("elf", type=Path)
    parser.add_argument("--top", type=int, default=0, help="lista además los N marcos más grandes")
    args = parser.parse_args()
    functions = parse_disassembly(disassemble(args.elf))
    report = check_budgets(functions, BUDGETS)
    for line in report:
        print(line)
    for function in sorted(functions.values(), key=lambda f: -f.frame)[:args.top]:
        print(f"{function.frame:8d}  {function.name[:140]}")
    return 1 if any(line.startswith("[ERROR]") for line in report) else 0


if __name__ == "__main__":
    sys.exit(main())
