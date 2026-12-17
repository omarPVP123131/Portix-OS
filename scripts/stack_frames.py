#!/usr/bin/env python3
"""[T-244, T-251] Presupuesto de pila del núcleo: cuánto puede llegar a pedir una ruta.

Hasta T-251 la pila de núcleo de cada proceso medía 16 KiB del montón sin página de guarda:
si se desbordaba, pisaba en silencio lo que hubiera debajo. En alpha.14 (T-239) la
descompresión zstd de la raíz de la ISO llegó a pedir más de 28 KiB en una lectura desde un
proceso; lo que había debajo era el PML4 del propio proceso, y el núcleo acababa en un bucle
de #PF en `isr_14` (docs/evidencias/informe-iso/hallazgo.md). Desde T-251 cada pila tiene
28 KiB utilizables y una guarda debajo (kernel/src/process/kernel_stack.rs): desbordarse ya
no pisa nada, pero para el núcleo; estos presupuestos hacen que no llegue a pasar.

Este script lee el desensamblado del ELF del núcleo (`objdump -d`), calcula el marco de
cada función (dirección de retorno + `push` del prólogo + `sub $N,%rsp`) y el grafo de
llamadas directas, y da la peor profundidad desde unas raíces. Las llamadas indirectas
(punteros a función, `dyn`) no se ven: por eso las raíces son el punto donde entra la ruta
que se vigila, no la entrada de la llamada al sistema. Los ciclos se cortan (se cuenta cada
función una sola vez por camino) y se avisan.

`build.py` lo llama tras enlazar y falla si una raíz pasa de su presupuesto (`BUDGETS`) o si
la llamada al sistema más honda más el fallo más hondo no caben en la pila (`check_nesting`).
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
    # [T-251] Entradas de las llamadas al sistema (desde la etiqueta del ensamblador tras
    # cambiar a la pila de núcleo) y los fallos que corren en la pila del proceso (#PF y #GP
    # no tienen IST). Al cerrar T-251: 14152 B la entrada y 12248 B el #PF.
    r"^syscall_entry\.stack_ok$": 15 * 1024,
    r"^linux_syscall_dispatch$": 15 * 1024,
    r"^syscall_dispatch$": 15 * 1024,
    r"^isr_page_fault$": 13 * 1024,
    r"^isr_gp_handler$": 13 * 1024,
}

# [T-251] Pila de núcleo utilizable (kernel_stack::USABLE_SIZE: bloque de 32 KiB menos la
# guarda). Una llamada al sistema que toca memoria de usuario puede recibir un #PF en su punto
# más hondo, y el #PF corre encima en la misma pila: las dos rutas juntas deben caber.
KERNEL_STACK_USABLE = 28 * 1024
SYSCALL_ROOTS = (r"^syscall_entry\.stack_ok$", r"^linux_syscall_dispatch$", r"^syscall_dispatch$")
FAULT_ROOTS = (r"^isr_page_fault$", r"^isr_gp_handler$")

_FUNCTION = re.compile(r"^([0-9a-f]+) <(.+)>:$")
_PUSH = re.compile(r"\tpush\s+%r")
_SUB_RSP = re.compile(r"\tsub\s+\$0x([0-9a-f]+),%rsp")
_CALL = re.compile(r"\tcall\s+[0-9a-f]+ <(.+?)(\+0x[0-9a-f]+)?>\s*$")
# [T-251] Sondas de pila (`stack-probes` en kernel/x86_64-portix.json): un marco de más de
# 4 KiB baja de página en página tocando cada una, para que ninguna se salte la guarda.
# Desenrollada: `sub $0x1000,%rsp` + `movq $0x0,(%rsp)` repetidos y luego el resto.
# En bucle: `mov %rsp,%r11; sub $N,%r11`, un bucle de pasos de 4 KiB que acaba en `jne`,
# y luego el resto. Sin contarlas, `cmd_mv` (66 KiB) medía 4 KiB.
_PROBE_STEP = 0x1000
_PROBE_TOUCH = re.compile(r"\tmovq\s+\$0x0,\(%rsp\)")
_PROBE_LOOP_TARGET = re.compile(r"\tsub\s+\$0x([0-9a-f]+),%r11")
_PROBE_LOOP_END = re.compile(r"\tjne\s")
_PROLOGUE_LINES = 12        # sin contar las líneas de las sondas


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
    expect_probe_touch = False   # tras un `sub $0x1000,%rsp`: ¿es un paso de sonda?
    in_probe_loop = False        # entre `sub $N,%r11` y el `jne` del bucle de sondas
    for line in text.splitlines():
        header = _FUNCTION.match(line)
        if header:
            current = functions.setdefault(header.group(2), Function(header.group(2)))
            line_in_function = 0
            prologue_done = False
            expect_probe_touch = in_probe_loop = False
            continue
        if current is None or not line.strip():
            continue
        if not prologue_done:
            if in_probe_loop:
                in_probe_loop = not _PROBE_LOOP_END.search(line)
            elif expect_probe_touch:
                expect_probe_touch = False
                if not _PROBE_TOUCH.search(line):
                    prologue_done = True   # era un marco de 4 KiB justos, sin sonda
            elif (loop := _PROBE_LOOP_TARGET.search(line)) is not None:
                current.frame += int(loop.group(1), 16)
                in_probe_loop = True
            else:
                line_in_function += 1
                if line_in_function > _PROLOGUE_LINES:
                    prologue_done = True
                elif _PUSH.search(line):
                    current.frame += 8
                elif (sub := _SUB_RSP.search(line)) is not None:
                    size = int(sub.group(1), 16)
                    current.frame += size
                    if size == _PROBE_STEP:
                        expect_probe_touch = True
                    else:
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


def deepest(functions: dict[str, Function], patterns: tuple[str, ...]) -> tuple[int, str]:
    """La raíz más honda de las que casan con `patterns`: (bytes, nombre); (0, "") si ninguna."""
    best = (0, "")
    for pattern in patterns:
        for name in functions:
            if re.search(pattern, name):
                best = max(best, (worst_depth(functions, name)[0], name))
    return best


def check_nesting(functions: dict[str, Function], usable: int = KERNEL_STACK_USABLE) -> str:
    """[T-251] La llamada al sistema más honda con el fallo más hondo encima, contra la pila."""
    syscall, syscall_root = deepest(functions, SYSCALL_ROOTS)
    fault, fault_root = deepest(functions, FAULT_ROOTS)
    if not syscall_root or not fault_root:
        return "[ERROR] no se encuentran las raices de las llamadas al sistema o de los fallos"
    total = syscall + fault
    verdict = "[ERROR]" if total > usable else "[OK]"
    return (f"{verdict} pila {total} B de {usable} B: {syscall_root} ({syscall} B) "
            f"con {fault_root} ({fault} B) encima")


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("elf", type=Path)
    parser.add_argument("--top", type=int, default=0, help="lista además los N marcos más grandes")
    args = parser.parse_args()
    functions = parse_disassembly(disassemble(args.elf))
    report = check_budgets(functions, BUDGETS) + [check_nesting(functions)]
    for line in report:
        print(line)
    for function in sorted(functions.values(), key=lambda f: -f.frame)[:args.top]:
        print(f"{function.frame:8d}  {function.name[:140]}")
    return 1 if any(line.startswith("[ERROR]") for line in report) else 0


if __name__ == "__main__":
    sys.exit(main())
