#!/usr/bin/env python3
"""Todo el C que compila el repo, con -Wall -Wextra -Werror (RFC-0024, regla 9; T-216).

Inventario de cada fichero `.c` del repo: quién lo compila y con qué opciones (las de su
guion, con el `-std` por defecto del gcc con el que ya compila; no se fuerza ninguno), y la
lista de lo que queda fuera con su motivo. `comprobar()`:

1. cada `.c` del repo está en el inventario o fuera con motivo: un `.c` nuevo obliga a decidir;
2. cada variante del inventario compila con `gcc <sus opciones> -Wall -Wextra -Werror -c`
   (sin enlazar: el aviso sale al compilar); las de glibc con -O, también con `_FORTIFY_SOURCE=3`,
   como las compila el gcc de Ubuntu de la CI;
3. cada orden `gcc`/`$CC` de los guiones de shell que compilan C lleva `-Werror` (los guiones
   de Python usan `WARNINGS` de aquí).

Uso: python3 scripts/repo_c.py            # comprueba (en check_repo.py)
     python3 scripts/repo_c.py --warnings   # sin -Werror: lista los avisos de cada fichero
"""
from __future__ import annotations

import os
import re
import shutil
import subprocess
import sys
from concurrent.futures import ThreadPoolExecutor
from dataclasses import dataclass
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]

# Las tres opciones de la regla. Los guiones de Python que compilan C las toman de aquí.
WARNINGS = ("-Wall", "-Wextra", "-Werror")
# El gcc de Ubuntu (el de la CI) define _FORTIFY_SOURCE=3 con -O y el de Debian no: entonces glibc
# marca `write`, `read`… con warn_unused_result y salen avisos que aquí no se veían. Cada variante
# con glibc y -O se compila también así, para que el comprobador vea lo mismo en los dos.
FORTIFY = ("-U_FORTIFY_SOURCE", "-D_FORTIFY_SOURCE=3")

@dataclass(frozen=True)
class Variant:
    file: str
    options: tuple[str, ...]
    who: str


def _v(file, options, who):
    return Variant(file, tuple(options), who)


def _inventory() -> list[Variant]:
    # T-222 borró el C que nada ejecutaba (sondas de T-006/T-019, scripts/diag/, la libc y las apps
    # C anteriores a T-029): aquí solo queda el que corre en la CI.
    inv: list[Variant] = []
    for n in ("t005_threads", "t017_exec_thread", "t018_futex_pi"):
        inv.append(_v(f"scripts/guest_probes/{n}.c", ("-O1", "-static", "-pthread"),
                      "scripts/headless/suite_threads.py (suite)"))
    inv.append(_v("scripts/guest_probes/t237_iconv.c", ("-O1",),
                  "scripts/headless/suite_glibc.py (suite; dinámico: usa la glibc de Portix)"))
    inv.append(_v("userland/c_linux/px-bench.c", ("-static", "-O2", "-pthread"),
                  "scripts/baseline.py (CI: línea base y perfil con KVM)"))
    return inv


INVENTORY = _inventory()

# Prefijo o fichero → motivo por el que no se fuerza.
OUTSIDE = {
    "userland/linux-gui/": "código de terceros (decisión del usuario, pregunta 3 de RFC-0024)",
    "legacy/": "archivo histórico: nada lo compila",
    "docs/historico/": "documentos históricos",
    "build/": "generado",
    "userland/target/": "generado",
    "scripts/guest_tests/test_pcc.c": "lo compila PCC dentro de Portix (prueba del compilador invitado)",
    "scripts/guest_tests/test_pcc2.c": "lo compila PCC dentro de Portix (prueba del compilador invitado)",
    "scripts/guest_tests/test_pcc3.c": "lo compila PCC dentro de Portix (prueba del compilador invitado)",
    "scripts/guest_tests/test_tcc.c": "lo compilan TCC y el gcc de Alpine dentro de Portix (pruebas del invitado)",
    "docs/evidencias/t178/replica_uv_spawn.c": "evidencia: se compila con las fuentes de libuv 1.50, que no están en el repo",
}

# Guiones de shell que compilan C: cada orden gcc/$CC lleva -Werror.
SCRIPTS_SHELL: tuple[str, ...] = ()   # desde T-222 ninguno (eran los de las sondas borradas)
# Guiones de Python que compilan C: cada lista [gcc, …, "-o", …] lleva AVISOS_C o -Werror.
# [T-272] La suite es el paquete scripts/headless/: entran todos sus módulos.
SCRIPTS_PY = tuple(sorted(f"scripts/headless/{p.name}" for p in (ROOT / "scripts" / "headless").glob("*.py"))) \
    + ("scripts/baseline.py",)


def _outside(rel: str) -> str | None:
    for p, reason in OUTSIDE.items():
        if rel == p or (p.endswith("/") and rel.startswith(p)):
            return reason
    return None


def files_c(root: Path = ROOT) -> list[str]:
    res = []
    for dirpath, dirnames, filenames in os.walk(root):
        rel_dir = Path(dirpath).relative_to(root).as_posix()
        dirnames[:] = [d for d in dirnames if not d.startswith(".") and d not in ("target", "node_modules")
                       and not _outside(f"{rel_dir}/{d}/".lstrip("./"))]
        for f in filenames:
            if f.endswith(".c"):
                res.append(Path(dirpath, f).relative_to(root).as_posix())
    return sorted(res)


def check_inventory(root: Path = ROOT) -> list[str]:
    errors = []
    en_inv = {v.file for v in INVENTORY}
    for rel in files_c(root):
        if rel not in en_inv and not _outside(rel):
            errors.append(f"{rel}: C que no está en el inventario de scripts/repo_c.py; añádelo "
                           "con sus opciones (o a FUERA con el motivo) (RFC-0024, regla 9; T-216)")
    for f in sorted(en_inv):
        if not (root / f).exists():
            errors.append(f"{f}: está en el inventario de scripts/repo_c.py y no existe")
    return errors


def _commands_shell(text: str) -> list[tuple[int, str]]:
    """(línea, orden) de cada gcc/$CC que compila, uniendo las continuaciones con «\\»."""
    res, acum, start = [], "", 0
    for i, line in enumerate(text.splitlines(), 1):
        s = line.split("#", 1)[0] if not line.lstrip().startswith("#") else ""
        if not acum:
            start = i
        acum += " " + s.rstrip().rstrip("\\")
        if s.rstrip().endswith("\\"):
            continue
        if re.search(r'(^|[\s;(])(gcc|"\$CC"|\$CC|\$\{CC\})\s', acum + " ") and re.search(r"\s-o\s|\.c\b", acum):
            res.append((start, acum.strip()))
        acum = ""
    return res


def check_scripts(root: Path = ROOT) -> list[str]:
    errors = []
    for g in SCRIPTS_SHELL:
        text = (root / g).read_text(encoding="utf-8")
        # compile_raw pasa las opciones comunes en el array `raw=(…)`
        m = re.search(r"^raw=\(([^)]*)\)", text, re.M)
        raw_werror = bool(m and "-Werror" in m.group(1).split())
        for line, command in _commands_shell(text):
            if "-Werror" not in command.split() and not ('"${raw[@]}"' in command and raw_werror):
                errors.append(f"{g}:{line}: compila C sin -Werror (RFC-0024, regla 9; T-216): {command[:100]}")
    return errors


def _lists_gcc(text: str) -> list[tuple[int, str]]:
    """(línea, lista) de cada lista literal que empieza por gcc: `["gcc", …]` o `[gcc, …]`."""
    res = []
    for m in re.finditer(r'\[\s*(?:"gcc"|gcc)\s*,', text):
        prof, j = 0, m.start()
        while j < len(text):
            if text[j] == "[":
                prof += 1
            elif text[j] == "]":
                prof -= 1
                if prof == 0:
                    break
            j += 1
        res.append((text.count("\n", 0, m.start()) + 1, text[m.start():j + 1]))
    return res


def check_scripts_py(root: Path = ROOT) -> list[str]:
    errors = []
    for g in SCRIPTS_PY:
        for line, items in _lists_gcc((root / g).read_text(encoding="utf-8")):
            compiles = '"-o"' in items and '"-dumpmachine"' not in items
            if compiles and "WARNINGS_C" not in items and '"-Werror"' not in items:
                errors.append(f"{g}:{line}: compila C sin -Werror (RFC-0024, regla 9; T-216): "
                               f"{' '.join(items.split())[:100]}")
    return errors


def with_optimized_glibc(v: Variant) -> bool:
    return "-nostdlib" not in v.options and any(o.startswith("-O") for o in v.options)


def _passes(warnings=WARNINGS) -> list:
    """(variante, avisos) de cada compilación: todas tal cual, y las de glibc con -O también con FORTIFY."""
    res = [(v, tuple(warnings)) for v in INVENTORY]
    res += [(v, FORTIFY + tuple(warnings)) for v in INVENTORY if with_optimized_glibc(v)]
    return res


def compile_it(v: Variant, warnings=WARNINGS, gcc: str = "gcc", root: Path = ROOT) -> tuple[int, str]:
    command = [gcc, *v.options, *warnings, "-c", "-o", os.devnull, v.file]
    r = subprocess.run(command, cwd=root, capture_output=True, text=True)
    return r.returncode, r.stderr


def check_compilation(root: Path = ROOT, warnings=WARNINGS) -> list[str]:
    gcc = shutil.which("gcc")
    if not gcc:
        return ["gcc no está instalado: no se puede comprobar el C del repo (T-216)"]
    with ThreadPoolExecutor(max_workers=os.cpu_count() or 2) as ex:
        results = list(ex.map(lambda p: (p[0], p[1], compile_it(p[0], p[1], gcc, root)), _passes(warnings)))
    errors, seen = [], set()
    for v, av, (rc, err) in results:
        if rc != 0 and (v.file, v.options) not in seen:   # un error por variante
            seen.add((v.file, v.options))
            first = next((l for l in err.splitlines() if "error" in l or "warning" in l), err.strip()[:200])
            errors.append(f"{v.file} ({' '.join(v.options)}): no compila con {' '.join(av)}: {first}")
    return errors


def check(root: Path = ROOT) -> list[str]:
    return (check_inventory(root) + check_scripts(root) + check_scripts_py(root)
            + check_compilation(root))


def main() -> int:
    if "--warnings" in sys.argv[1:]:
        gcc = shutil.which("gcc")
        total = 0
        for v, av in _passes(("-Wall", "-Wextra")):
            rc, err = compile_it(v, av, gcc)
            warnings = [l for l in err.splitlines() if ": warning:" in l or ": error:" in l]
            total += len(warnings)
            extra = " +FORTIFY" if av[:2] == FORTIFY else ""
            print(f"{len(warnings):3d}  {v.file}  [{' '.join(v.options)}{extra}]  ({v.who})")
            for a in warnings:
                print(f"       {a}")
        print(f"TOTAL avisos: {total} en {len(INVENTORY)} variantes ({len(_passes())} compilaciones)")
        return 0
    errors = check()
    for e in errors:
        print(f"[FAIL] {e}")
    if errors:
        print(f"C del repo con avisos o fuera del inventario: {len(errors)}")
        return 1
    files = len({v.file for v in INVENTORY})
    print(f"[PASS] C del repo: {files} ficheros ({len(INVENTORY)} variantes, las de glibc también con "
          f"_FORTIFY_SOURCE=3) compilan con {' '.join(WARNINGS)}; ningún .c fuera del inventario; los guiones "
          f"compilan con -Werror")
    return 0


if __name__ == "__main__":
    sys.exit(main())
